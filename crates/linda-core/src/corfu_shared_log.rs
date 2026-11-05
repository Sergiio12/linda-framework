//! Balakrishnan, Malkhi, Prabhakaran, Wobber, Wei & Davis (NSDI 2012) `CORFU`
//! — Shared Flash Log Sequencer, Striped Replica Projection & Non-Blocking Hole-Filling.
//!
//! Decouples log-order assignment ($O(1)$ atomic token sequencing) from flash I/O
//! bandwidth via deterministic stripe projection and write-once hole-filling so
//! stalled writers never block state-machine replication (`SMR`) readers.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

/// State of a physical slot inside the `CORFU` global shared log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogSlotStatus {
    Unwritten,
    Written(Vec<u8>),
    HoleFilled,
    Trimmed,
}

/// Deterministic striped projection mapping a logical `log_offset` to physical flash units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplicaProjectionTarget {
    pub log_offset: u64,
    pub stripe_index: usize,
    pub replica_flash_units: Vec<usize>,
}

#[derive(Clone, Debug)]
enum SealedSlot {
    Written(Vec<u8>),
    HoleFilled,
}

#[derive(Default)]
struct SharedLogStorage {
    trim_watermark: u64,
    slots: BTreeMap<u64, SealedSlot>,
}

/// Thread-safe NSDI 2012 `CORFU` shared log sequencer & striped state-machine log.
pub struct CorfuSharedLogEngine {
    stripe_width: usize,
    replication_factor: usize,
    flash_unit_count: usize,
    next_token: AtomicU64,
    storage: RwLock<SharedLogStorage>,
}

impl CorfuSharedLogEngine {
    pub fn new(
        stripe_width: usize,
        replication_factor: usize,
        flash_unit_count: usize,
    ) -> Result<Self, DomainError> {
        if stripe_width == 0 || stripe_width > 4_096 {
            return Err(DomainError::validation(
                "corfu_stripe_width",
                "CORFU stripe_width must be in 1..=4096",
            ));
        }
        if replication_factor == 0 || replication_factor > 15 {
            return Err(DomainError::validation(
                "corfu_replication_factor",
                "CORFU replication_factor must be in 1..=15",
            ));
        }
        let min_units = stripe_width.saturating_mul(replication_factor);
        if flash_unit_count < min_units {
            return Err(DomainError::validation(
                "corfu_flash_unit_count",
                "CORFU flash_unit_count must be >= stripe_width * replication_factor",
            ));
        }

        Ok(Self {
            stripe_width,
            replication_factor,
            flash_unit_count,
            next_token: AtomicU64::new(0),
            storage: RwLock::new(SharedLogStorage::default()),
        })
    }

    pub const fn stripe_width(&self) -> usize {
        self.stripe_width
    }

    pub const fn replication_factor(&self) -> usize {
        self.replication_factor
    }

    pub const fn flash_unit_count(&self) -> usize {
        self.flash_unit_count
    }

    pub fn next_unissued_offset(&self) -> u64 {
        self.next_token.load(Ordering::SeqCst)
    }

    /// Issues `batch_count` contiguous global log offsets in $O(1)$ via atomic fetch-add.
    pub fn claim_append_tokens(&self, batch_count: u64) -> Result<u64, DomainError> {
        if batch_count == 0 || batch_count > 1_048_576 {
            return Err(DomainError::validation(
                "corfu_batch_count",
                "CORFU token batch_count must be in 1..=1_048_576",
            ));
        }
        Ok(self.next_token.fetch_add(batch_count, Ordering::SeqCst))
    }

    /// Maps `log_offset` deterministically to its stripe and chain of flash replica units.
    pub fn project_offset(&self, log_offset: u64) -> ReplicaProjectionTarget {
        let stripe_index = (log_offset % self.stripe_width as u64) as usize;
        let base_unit = stripe_index * self.replication_factor;
        let replica_flash_units = (0..self.replication_factor)
            .map(|r| (base_unit + r) % self.flash_unit_count)
            .collect();
        ReplicaProjectionTarget {
            log_offset,
            stripe_index,
            replica_flash_units,
        }
    }

    /// Seals `log_offset` with `payload` enforcing the `CORFU` write-once safety invariant.
    pub fn write_at_offset(&self, log_offset: u64, payload: Vec<u8>) -> Result<(), DomainError> {
        if payload.is_empty() {
            return Err(DomainError::validation(
                "corfu_payload",
                "CORFU log payload must not be empty",
            ));
        }
        if log_offset >= self.next_token.load(Ordering::SeqCst) {
            return Err(DomainError::validation(
                "corfu_unissued_offset",
                "cannot write to an unsequenced CORFU log offset",
            ));
        }
        let mut guard = self.storage.write().unwrap_or_else(PoisonError::into_inner);
        if log_offset < guard.trim_watermark {
            return Err(DomainError::conflict(
                "corfu_trimmed",
                "CORFU log offset precedes the active prefix trim watermark",
            ));
        }
        if guard.slots.contains_key(&log_offset) {
            return Err(DomainError::conflict(
                "corfu_write_once",
                "CORFU log slot is write-once and has already been written or hole-filled",
            ));
        }
        guard.slots.insert(log_offset, SealedSlot::Written(payload));
        Ok(())
    }

    /// Marks an unwritten `log_offset` as a no-op hole so readers never stall on crashed writers.
    pub fn fill_hole_at_offset(&self, log_offset: u64) -> Result<bool, DomainError> {
        if log_offset >= self.next_token.load(Ordering::SeqCst) {
            return Err(DomainError::validation(
                "corfu_unissued_offset",
                "cannot hole-fill an unsequenced CORFU log offset",
            ));
        }
        let mut guard = self.storage.write().unwrap_or_else(PoisonError::into_inner);
        if log_offset < guard.trim_watermark || guard.slots.contains_key(&log_offset) {
            return Ok(false);
        }
        guard.slots.insert(log_offset, SealedSlot::HoleFilled);
        Ok(true)
    }

    pub fn read_slot(&self, log_offset: u64) -> LogSlotStatus {
        let guard = self.storage.read().unwrap_or_else(PoisonError::into_inner);
        if log_offset < guard.trim_watermark {
            return LogSlotStatus::Trimmed;
        }
        match guard.slots.get(&log_offset) {
            None => LogSlotStatus::Unwritten,
            Some(SealedSlot::Written(bytes)) => LogSlotStatus::Written(bytes.clone()),
            Some(SealedSlot::HoleFilled) => LogSlotStatus::HoleFilled,
        }
    }

    /// Monotonically advances the GC prefix trim watermark and reclaims sealed slots `< watermark`.
    pub fn trim_prefix_before(&self, trim_watermark_offset: u64) -> usize {
        let mut guard = self.storage.write().unwrap_or_else(PoisonError::into_inner);
        if trim_watermark_offset <= guard.trim_watermark {
            return 0;
        }
        guard.trim_watermark = trim_watermark_offset;
        let remaining = guard.slots.split_off(&trim_watermark_offset);
        let reclaimed = guard.slots.len();
        guard.slots = remaining;
        reclaimed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corfu_sequences_batches_projects_stripes_and_unblocks_readers_via_hole_filling() {
        let corfu = CorfuSharedLogEngine::new(4, 3, 12)
            .expect("4 stripes x 3 replicas across 12 flash units");
        let base = corfu.claim_append_tokens(3).expect("claim offsets 0..3");
        assert_eq!(base, 0);

        let proj1 = corfu.project_offset(1);
        assert_eq!(proj1.stripe_index, 1);
        assert_eq!(proj1.replica_flash_units, vec![3, 4, 5]);

        corfu
            .write_at_offset(0, b"tx-0".to_vec())
            .expect("write slot 0");
        corfu
            .write_at_offset(2, b"tx-2".to_vec())
            .expect("write slot 2");
        assert_eq!(corfu.read_slot(1), LogSlotStatus::Unwritten);

        // Crashed writer at slot 1 -> reader fills hole atomically so SMR replay advances to slot 2!
        assert!(corfu.fill_hole_at_offset(1).expect("fill hole at 1"));
        assert_eq!(corfu.read_slot(1), LogSlotStatus::HoleFilled);
        // Once hole-filled, late zombie writer at slot 1 is rejected (`write-once` CORFU invariant)
        assert!(corfu.write_at_offset(1, b"late-zombie".to_vec()).is_err());
        assert_eq!(corfu.read_slot(2), LogSlotStatus::Written(b"tx-2".to_vec()));
    }

    #[test]
    fn corfu_enforces_monotonic_prefix_trim_and_validates_cluster_geometry() {
        let corfu = CorfuSharedLogEngine::new(2, 2, 4).expect("2x2 CORFU");
        let _ = corfu.claim_append_tokens(4).unwrap();
        corfu.write_at_offset(0, b"a".to_vec()).unwrap();
        corfu.write_at_offset(1, b"b".to_vec()).unwrap();
        corfu.write_at_offset(2, b"c".to_vec()).unwrap();

        let trimmed = corfu.trim_prefix_before(2);
        assert_eq!(trimmed, 2);
        assert_eq!(corfu.read_slot(0), LogSlotStatus::Trimmed);
        assert_eq!(corfu.read_slot(1), LogSlotStatus::Trimmed);
        assert_eq!(corfu.read_slot(2), LogSlotStatus::Written(b"c".to_vec()));

        assert!(CorfuSharedLogEngine::new(0, 2, 4).is_err());
        assert!(CorfuSharedLogEngine::new(4, 3, 6).is_err());
    }
}
