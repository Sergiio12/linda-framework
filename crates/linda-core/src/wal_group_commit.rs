//! Castagnoli CRC32C Write-Ahead Log (`WAL`) Framing & Group-Commit Coalescer
//! (`linda_core::wal_group_commit`).
//!
//! Coalesces concurrent mutations into contiguous sequential Castagnoli CRC32C
//! (`0x82F63B78`) framed WAL batches (`magic = 0x4C57_414C` `"LWAL"`), amortizing
//! `fsync` / Windows 10 `FlushFileBuffers` overhead across dozens of callers while
//! detecting torn writes and bit-rot deterministically on recovery replay.

use std::sync::Mutex;

use crate::architecture::DomainError;

/// 4-byte ASCII magic header (`"LWAL"` = `0x4C57_414C`) prefixing every WAL frame.
pub const WAL_FRAME_MAGIC: u32 = 0x4C57_414C;

/// Fixed 20-byte binary frame header (`magic:4 | lsn:8 | crc32c:4 | payload_len:4`).
pub const WAL_FRAME_HEADER_BYTES: usize = 20;

/// Decoded header of a durable WAL record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalFrameHeader {
    pub lsn: u64,
    pub crc32c: u32,
    pub payload_len: u32,
}

impl WalFrameHeader {
    #[must_use]
    pub fn encode(&self) -> [u8; WAL_FRAME_HEADER_BYTES] {
        let mut out = [0u8; WAL_FRAME_HEADER_BYTES];
        out[0..4].copy_from_slice(&WAL_FRAME_MAGIC.to_be_bytes());
        out[4..12].copy_from_slice(&self.lsn.to_be_bytes());
        out[12..16].copy_from_slice(&self.crc32c.to_be_bytes());
        out[16..20].copy_from_slice(&self.payload_len.to_be_bytes());
        out
    }

    pub fn decode(raw: &[u8; WAL_FRAME_HEADER_BYTES]) -> Result<Self, DomainError> {
        let magic = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]);
        if magic != WAL_FRAME_MAGIC {
            return Err(DomainError::validation(
                "wal.invalid_magic",
                format!("expected WAL magic 0x{WAL_FRAME_MAGIC:08X}, got 0x{magic:08X}"),
            ));
        }
        let lsn = u64::from_be_bytes([
            raw[4], raw[5], raw[6], raw[7], raw[8], raw[9], raw[10], raw[11],
        ]);
        let crc32c = u32::from_be_bytes([raw[12], raw[13], raw[14], raw[15]]);
        let payload_len = u32::from_be_bytes([raw[16], raw[17], raw[18], raw[19]]);
        Ok(Self {
            lsn,
            crc32c,
            payload_len,
        })
    }
}

/// Coalesced group-commit WAL batch ready for a single sequential `fsync` / `FlushFileBuffers`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedWalBatch {
    pub first_lsn: u64,
    pub last_lsn: u64,
    pub record_count: usize,
    pub encoded_bytes: Vec<u8>,
}

/// Computes pure-`std` Castagnoli CRC32C (`0x82F63B78` reflected polynomial).
#[must_use]
pub fn crc32c_castagnoli(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0x82F6_3B78 & mask);
        }
    }
    !crc
}

fn frame_crc32c(lsn: u64, payload: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in lsn.to_be_bytes().iter().chain(payload.iter()) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0x82F6_3B78 & mask);
        }
    }
    !crc
}

/// Clean Architecture port for WAL append, group-commit flush, and verified recovery replay.
pub trait WalDurabilityPort: Send + Sync {
    fn stage_record(&self, payload: &[u8]) -> Result<u64, DomainError>;
    fn flush_group_commit(&self) -> Option<CommittedWalBatch>;
    fn pending_bytes(&self) -> usize;
}

struct WalStagingState {
    next_lsn: u64,
    first_staged_lsn: Option<u64>,
    last_staged_lsn: u64,
    staged_count: usize,
    buffer: Vec<u8>,
}

/// Thread-safe WAL group-commit buffer coalescing concurrent writes into sequential frames.
pub struct WalGroupCommitBuffer {
    max_batch_bytes: usize,
    max_entries: usize,
    state: Mutex<WalStagingState>,
}

impl WalGroupCommitBuffer {
    pub fn new(max_batch_bytes: usize, max_entries: usize) -> Result<Self, DomainError> {
        if max_batch_bytes < 64 {
            return Err(DomainError::validation(
                "wal.invalid_batch_bytes",
                "WAL max_batch_bytes must be at least 64 bytes",
            ));
        }
        if max_entries == 0 {
            return Err(DomainError::validation(
                "wal.invalid_max_entries",
                "WAL max_entries must be greater than zero",
            ));
        }
        Ok(Self {
            max_batch_bytes,
            max_entries,
            state: Mutex::new(WalStagingState {
                next_lsn: 1,
                first_staged_lsn: None,
                last_staged_lsn: 0,
                staged_count: 0,
                buffer: Vec::with_capacity(max_batch_bytes.min(65_536)),
            }),
        })
    }

    #[must_use]
    pub const fn max_batch_bytes(&self) -> usize {
        self.max_batch_bytes
    }

    #[must_use]
    pub const fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// Verifies and decodes a serialized WAL segment into `(lsn, payload)` pairs,
    /// rejecting truncated torn writes or CRC32C bit-rot.
    pub fn replay_verified_segment(bytes: &[u8]) -> Result<Vec<(u64, Vec<u8>)>, DomainError> {
        let mut records = Vec::new();
        let mut offset = 0usize;
        while offset < bytes.len() {
            if bytes.len() - offset < WAL_FRAME_HEADER_BYTES {
                return Err(DomainError::validation(
                    "wal.torn_header",
                    "truncated WAL frame header detected during replay",
                ));
            }
            let mut raw_hdr = [0u8; WAL_FRAME_HEADER_BYTES];
            raw_hdr.copy_from_slice(&bytes[offset..offset + WAL_FRAME_HEADER_BYTES]);
            let hdr = WalFrameHeader::decode(&raw_hdr)?;
            let payload_start = offset + WAL_FRAME_HEADER_BYTES;
            let payload_end = payload_start.saturating_add(hdr.payload_len as usize);
            if payload_end > bytes.len() {
                return Err(DomainError::validation(
                    "wal.torn_payload",
                    format!(
                        "truncated WAL frame at LSN {} (expected {} payload bytes)",
                        hdr.lsn, hdr.payload_len
                    ),
                ));
            }
            let payload = &bytes[payload_start..payload_end];
            let actual_crc = frame_crc32c(hdr.lsn, payload);
            if actual_crc != hdr.crc32c {
                return Err(DomainError::conflict(
                    "wal.crc32c_mismatch",
                    format!(
                        "CRC32C mismatch at LSN {}: expected 0x{:08X}, computed 0x{actual_crc:08X}",
                        hdr.lsn, hdr.crc32c
                    ),
                ));
            }
            records.push((hdr.lsn, payload.to_vec()));
            offset = payload_end;
        }
        Ok(records)
    }
}

impl WalDurabilityPort for WalGroupCommitBuffer {
    fn stage_record(&self, payload: &[u8]) -> Result<u64, DomainError> {
        if payload.is_empty() {
            return Err(DomainError::validation(
                "wal.empty_payload",
                "WAL record payload must not be empty",
            ));
        }
        let payload_len = u32::try_from(payload.len()).map_err(|_| {
            DomainError::validation("wal.payload_too_large", "WAL payload exceeds u32 ceiling")
        })?;
        let frame_bytes = WAL_FRAME_HEADER_BYTES.saturating_add(payload.len());
        if frame_bytes > self.max_batch_bytes {
            return Err(DomainError::validation(
                "wal.record_exceeds_batch",
                "single WAL record exceeds configured max_batch_bytes",
            ));
        }

        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.staged_count >= self.max_entries
            || guard.buffer.len().saturating_add(frame_bytes) > self.max_batch_bytes
        {
            return Err(DomainError::conflict(
                "wal.batch_full",
                "WAL group-commit buffer reached capacity; flush required",
            ));
        }

        let lsn = guard.next_lsn;
        guard.next_lsn = guard.next_lsn.saturating_add(1);
        let hdr = WalFrameHeader {
            lsn,
            crc32c: frame_crc32c(lsn, payload),
            payload_len,
        };
        guard.buffer.extend_from_slice(&hdr.encode());
        guard.buffer.extend_from_slice(payload);
        if guard.first_staged_lsn.is_none() {
            guard.first_staged_lsn = Some(lsn);
        }
        guard.last_staged_lsn = lsn;
        guard.staged_count += 1;
        Ok(lsn)
    }

    fn flush_group_commit(&self) -> Option<CommittedWalBatch> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let first_lsn = guard.first_staged_lsn.take()?;
        let last_lsn = guard.last_staged_lsn;
        let record_count = guard.staged_count;
        guard.staged_count = 0;
        let encoded_bytes = std::mem::take(&mut guard.buffer);
        Some(CommittedWalBatch {
            first_lsn,
            last_lsn,
            record_count,
            encoded_bytes,
        })
    }

    fn pending_bytes(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .buffer
            .len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_concurrent_writes_into_crc32c_group_commit_and_replays_cleanly() {
        // RFC 3720 / iSCSI standard test vector: CRC32C("123456789") == 0xE3069283.
        assert_eq!(crc32c_castagnoli(b"123456789"), 0xE306_9283);

        let wal = WalGroupCommitBuffer::new(65_536, 128).expect("valid wal");
        assert_eq!(wal.stage_record(b"PUT order:1001").unwrap(), 1);
        assert_eq!(wal.stage_record(b"PUT order:1002").unwrap(), 2);
        assert!(wal.pending_bytes() > 40);

        let batch = wal.flush_group_commit().expect("non-empty batch");
        assert_eq!(batch.first_lsn, 1);
        assert_eq!(batch.last_lsn, 2);
        assert_eq!(batch.record_count, 2);
        assert_eq!(wal.pending_bytes(), 0);

        let replayed = WalGroupCommitBuffer::replay_verified_segment(&batch.encoded_bytes).unwrap();
        assert_eq!(replayed.len(), 2);
        assert_eq!(replayed[0], (1, b"PUT order:1001".to_vec()));
        assert_eq!(replayed[1], (2, b"PUT order:1002".to_vec()));
    }

    #[test]
    fn detects_bit_rot_crc_mismatch_and_torn_frame_truncation_on_replay() {
        let wal = WalGroupCommitBuffer::new(4_096, 16).unwrap();
        wal.stage_record(b"COMMIT tx_77").unwrap();
        let mut raw = wal.flush_group_commit().unwrap().encoded_bytes;

        // Flip 1 bit in payload -> CRC32C must catch corruption!
        let last = raw.len() - 1;
        raw[last] ^= 0x01;
        assert!(WalGroupCommitBuffer::replay_verified_segment(&raw).is_err());

        // Restore bit, then truncate 2 bytes -> torn write must be rejected!
        raw[last] ^= 0x01;
        raw.truncate(raw.len() - 2);
        assert!(WalGroupCommitBuffer::replay_verified_segment(&raw).is_err());
    }
}
