//! LSM-Tree MVCC MemTable & SSTable Fence-Pointer Sparse Index (`linda_core::lsm_memtable`).
//!
//! Provides write-optimized Multi-Version Concurrency Control (`MVCC`) in-memory storage
//! ordered by `(key ASC, seq_no DESC)` for point-in-time snapshot reads (`get_at_snapshot`),
//! delete tombstones, byte-budget enforcement, and immutable flush into sorted SSTable blocks
//! indexed by min/max fence pointers for $O(\log B)$ binary block routing.

use std::cmp::{Ordering, Reverse};
use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::architecture::DomainError;

/// Versioned record inside an [`MvccMemTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MvccEntry {
    pub key: Vec<u8>,
    pub seq_no: u64,
    /// `Some(bytes)` for a live value, `None` for an MVCC deletion tombstone.
    pub value: Option<Vec<u8>>,
}

/// Min/max fence-pointer metadata describing one flushed SSTable data block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsTableBlockMeta {
    pub block_index: usize,
    pub min_key: Vec<u8>,
    pub max_key: Vec<u8>,
    pub entry_count: usize,
}

/// Sparse SSTable fence-pointer index routing point lookups to the exact data block in $O(\log B)$.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsTableSparseIndex {
    blocks: Vec<SsTableBlockMeta>,
}

impl SsTableSparseIndex {
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    #[must_use]
    pub fn blocks(&self) -> &[SsTableBlockMeta] {
        &self.blocks
    }

    /// Binary-searches the sorted fence-pointer blocks containing `probe_key`.
    #[must_use]
    pub fn route_key(&self, probe_key: &[u8]) -> Option<&SsTableBlockMeta> {
        let idx = self
            .blocks
            .binary_search_by(|blk| {
                if probe_key < blk.min_key.as_slice() {
                    Ordering::Greater
                } else if probe_key > blk.max_key.as_slice() {
                    Ordering::Less
                } else {
                    Ordering::Equal
                }
            })
            .ok()?;
        self.blocks.get(idx)
    }
}

/// Clean Architecture port for MVCC LSM MemTable mutations, snapshot reads, and SSTable flush.
pub trait LsmStoragePort: Send + Sync {
    fn put(&self, key: &[u8], value: &[u8]) -> Result<u64, DomainError>;
    fn delete_tombstone(&self, key: &[u8]) -> Result<u64, DomainError>;
    fn get_at_snapshot(&self, key: &[u8], snapshot_seq: u64) -> Option<Vec<u8>>;
    fn flush_sstable_index(
        &self,
        entries_per_block: usize,
    ) -> Result<SsTableSparseIndex, DomainError>;
}

type MvccEntryMap = BTreeMap<(Vec<u8>, Reverse<u64>), Option<Vec<u8>>>;

struct MemTableState {
    next_seq: u64,
    approx_bytes: usize,
    entries: MvccEntryMap,
}

/// Thread-safe MVCC LSM MemTable with monotonic sequence numbers and byte-budget tracking.
pub struct MvccMemTable {
    max_bytes: usize,
    state: Mutex<MemTableState>,
}

impl MvccMemTable {
    pub fn new(max_bytes: usize) -> Result<Self, DomainError> {
        if max_bytes < 256 {
            return Err(DomainError::validation(
                "lsm.invalid_max_bytes",
                "LSM MvccMemTable max_bytes must be at least 256 bytes",
            ));
        }
        Ok(Self {
            max_bytes,
            state: Mutex::new(MemTableState {
                next_seq: 1,
                approx_bytes: 0,
                entries: BTreeMap::new(),
            }),
        })
    }

    #[must_use]
    pub const fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    #[must_use]
    pub fn approx_bytes(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .approx_bytes
    }

    fn write_entry(&self, key: &[u8], value: Option<Vec<u8>>) -> Result<u64, DomainError> {
        if key.is_empty() {
            return Err(DomainError::validation(
                "lsm.empty_key",
                "LSM MemTable key must not be empty",
            ));
        }
        let val_bytes = value.as_ref().map_or(0, Vec::len);
        let entry_footprint = key.len().saturating_add(val_bytes).saturating_add(24);
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.approx_bytes.saturating_add(entry_footprint) > self.max_bytes {
            return Err(DomainError::conflict(
                "lsm.memtable_full",
                "MvccMemTable reached byte budget; SSTable flush required",
            ));
        }
        let seq = guard.next_seq;
        guard.next_seq = guard.next_seq.saturating_add(1);
        guard.approx_bytes = guard.approx_bytes.saturating_add(entry_footprint);
        guard.entries.insert((key.to_vec(), Reverse(seq)), value);
        Ok(seq)
    }
}

impl LsmStoragePort for MvccMemTable {
    fn put(&self, key: &[u8], value: &[u8]) -> Result<u64, DomainError> {
        self.write_entry(key, Some(value.to_vec()))
    }

    fn delete_tombstone(&self, key: &[u8]) -> Result<u64, DomainError> {
        self.write_entry(key, None)
    }

    fn get_at_snapshot(&self, key: &[u8], snapshot_seq: u64) -> Option<Vec<u8>> {
        let guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let start = (key.to_vec(), Reverse(snapshot_seq));
        let end = (key.to_vec(), Reverse(0));
        let (_, maybe_val) = guard.entries.range(start..=end).next()?;
        maybe_val.clone()
    }

    fn flush_sstable_index(
        &self,
        entries_per_block: usize,
    ) -> Result<SsTableSparseIndex, DomainError> {
        if entries_per_block == 0 {
            return Err(DomainError::validation(
                "lsm.invalid_block_size",
                "SSTable entries_per_block must be greater than zero",
            ));
        }
        let guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let mut distinct_keys: Vec<Vec<u8>> = Vec::new();
        for (k, _) in guard.entries.keys() {
            if distinct_keys.last().map(Vec::as_slice) != Some(k.as_slice()) {
                distinct_keys.push(k.clone());
            }
        }

        let mut blocks = Vec::new();
        for (block_index, chunk) in distinct_keys.chunks(entries_per_block).enumerate() {
            if let (Some(first), Some(last)) = (chunk.first(), chunk.last()) {
                blocks.push(SsTableBlockMeta {
                    block_index,
                    min_key: first.clone(),
                    max_key: last.clone(),
                    entry_count: chunk.len(),
                });
            }
        }
        Ok(SsTableSparseIndex { blocks })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mvcc_memtable_provides_snapshot_isolation_and_respects_tombstones() {
        let mem = MvccMemTable::new(65_536).expect("valid memtable");
        let s1 = mem.put(b"acct:42", b"100.00").unwrap();
        let s2 = mem.put(b"acct:42", b"250.00").unwrap();
        let s3 = mem.delete_tombstone(b"acct:42").unwrap();

        assert_eq!(
            mem.get_at_snapshot(b"acct:42", s1),
            Some(b"100.00".to_vec())
        );
        assert_eq!(
            mem.get_at_snapshot(b"acct:42", s2),
            Some(b"250.00".to_vec())
        );
        assert_eq!(mem.get_at_snapshot(b"acct:42", s3), None);
        assert!(mem.approx_bytes() > 0);
    }

    #[test]
    fn flushes_memtable_into_sstable_sparse_fence_index_for_binary_block_lookup() {
        let mem = MvccMemTable::new(65_536).unwrap();
        for k in ["k:01", "k:02", "k:03", "k:04", "k:05"] {
            mem.put(k.as_bytes(), b"payload").unwrap();
        }
        let idx = mem.flush_sstable_index(2).expect("sstable flush");
        assert_eq!(idx.block_count(), 3);
        let blk = idx.route_key(b"k:03").expect("routed block");
        assert_eq!(blk.block_index, 1);
        assert_eq!(idx.route_key(b"k:99"), None);
    }
}
