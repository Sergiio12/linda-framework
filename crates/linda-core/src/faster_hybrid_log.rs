//! Chandramouli, Prasaad, Kossmann, Levandoski, Hunter & Barnett (Microsoft Research SIGMOD 2018)
//! `FASTER` — Concurrent Epoch-Protected Hybrid Log (`OnDisk` / `ReadOnly` / `Mutable`) Engine.
//!
//! Partitions the logical 64-bit address space into three contiguous temperature tiers:
//! - `Mutable` (`[read_only_address .. tail_address)`): zero-copy in-place updates for hot keys.
//! - `ReadOnly` (`[head_address .. read_only_address)`): immutable fuzzy-checkpoint window where
//!   mutations perform Read-Modify-Write (`RMW`) Copy-On-Write appends at `tail_address`.
//! - `OnDisk` (`[0 .. head_address)`): cold spilled prefix served via async NVMe I/O callbacks.

use crate::architecture::DomainError;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

const RECORD_HEADER_BYTES: u64 = 16;

/// Contiguous address-space tier of a logical record in the `FASTER` HybridLog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HybridLogRegion {
    OnDisk,
    ReadOnly,
    Mutable,
}

/// Write execution path chosen by `FASTER` depending on record temperature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FasterUpsertPath {
    InPlaceMutable { logical_address: u64 },
    AppendedTail { logical_address: u64 },
}

/// Read outcome from `FASTER` HybridLog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FasterReadStatus {
    Found(Vec<u8>),
    NotFound,
    PendingAsyncDiskIo { logical_address: u64 },
}

/// Light Epoch Protection table guarding safe memory reclamation across workers.
#[derive(Default)]
pub struct EpochProtectionTable {
    global_epoch: AtomicU64,
    pinned_workers: RwLock<HashMap<usize, u64>>,
}

impl EpochProtectionTable {
    pub fn new() -> Self {
        Self {
            global_epoch: AtomicU64::new(1),
            pinned_workers: RwLock::new(HashMap::new()),
        }
    }

    pub fn current_epoch(&self) -> u64 {
        self.global_epoch.load(Ordering::SeqCst)
    }

    pub fn pin_worker(&self, worker_id: usize) -> u64 {
        let ep = self.current_epoch();
        self.pinned_workers
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(worker_id, ep);
        ep
    }

    pub fn unpin_worker(&self, worker_id: usize) {
        self.pinned_workers
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&worker_id);
    }

    pub fn bump_epoch(&self) -> u64 {
        self.global_epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn safe_reclaimable_epoch(&self) -> u64 {
        let cur = self.current_epoch();
        let guard = self
            .pinned_workers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        match guard.values().copied().min() {
            Some(min_pinned) => min_pinned.saturating_sub(1),
            None => cur.saturating_sub(1),
        }
    }
}

#[derive(Clone)]
struct InMemoryLogRecord {
    capacity: usize,
    value: Vec<u8>,
}

struct HybridLogState {
    head_address: u64,
    read_only_address: u64,
    tail_address: u64,
    hash_index: HashMap<String, u64>,
    ram_records: HashMap<u64, InMemoryLogRecord>,
}

/// Microsoft Research SIGMOD 2018 `FASTER` HybridLog key-value engine.
pub struct FasterHybridLogEngine {
    mutable_region_bytes: u64,
    readonly_region_bytes: u64,
    epochs: EpochProtectionTable,
    state: RwLock<HybridLogState>,
}

impl FasterHybridLogEngine {
    pub fn new(mutable_region_bytes: u64, readonly_region_bytes: u64) -> Result<Self, DomainError> {
        if !(32..=68_719_476_736).contains(&mutable_region_bytes) {
            return Err(DomainError::validation(
                "faster_mutable_bytes",
                "FASTER mutable_region_bytes must be in 32..=64GiB",
            ));
        }
        if !(32..=68_719_476_736).contains(&readonly_region_bytes) {
            return Err(DomainError::validation(
                "faster_readonly_bytes",
                "FASTER readonly_region_bytes must be in 32..=64GiB",
            ));
        }
        Ok(Self {
            mutable_region_bytes,
            readonly_region_bytes,
            epochs: EpochProtectionTable::new(),
            state: RwLock::new(HybridLogState {
                head_address: 0,
                read_only_address: 0,
                tail_address: 0,
                hash_index: HashMap::new(),
                ram_records: HashMap::new(),
            }),
        })
    }

    pub const fn mutable_region_bytes(&self) -> u64 {
        self.mutable_region_bytes
    }

    pub const fn readonly_region_bytes(&self) -> u64 {
        self.readonly_region_bytes
    }

    pub fn current_epoch(&self) -> u64 {
        self.epochs.current_epoch()
    }

    pub fn tail_address(&self) -> u64 {
        self.state
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .tail_address
    }

    pub fn head_address(&self) -> u64 {
        self.state
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .head_address
    }

    pub fn read_only_address(&self) -> u64 {
        self.state
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .read_only_address
    }

    pub fn region_for_address(&self, logical_address: u64) -> HybridLogRegion {
        let guard = self.state.read().unwrap_or_else(PoisonError::into_inner);
        if logical_address < guard.head_address {
            HybridLogRegion::OnDisk
        } else if logical_address < guard.read_only_address {
            HybridLogRegion::ReadOnly
        } else {
            HybridLogRegion::Mutable
        }
    }

    pub fn upsert(&self, key: &str, value: Vec<u8>) -> Result<FasterUpsertPath, DomainError> {
        if key.is_empty() || key.len() > 2_048 {
            return Err(DomainError::validation(
                "faster_key",
                "FASTER key length must be in 1..=2048 bytes",
            ));
        }
        let mut guard = self.state.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(&addr) = guard.hash_index.get(key) {
            if addr >= guard.read_only_address {
                if let Some(rec) = guard.ram_records.get_mut(&addr) {
                    if value.len() <= rec.capacity {
                        rec.value = value;
                        return Ok(FasterUpsertPath::InPlaceMutable {
                            logical_address: addr,
                        });
                    }
                }
            }
        }

        let logical_address = guard.tail_address;
        let rec_bytes = RECORD_HEADER_BYTES + key.len() as u64 + value.len() as u64;
        guard.tail_address = guard.tail_address.saturating_add(rec_bytes);
        guard.ram_records.insert(
            logical_address,
            InMemoryLogRecord {
                capacity: value.len(),
                value,
            },
        );
        guard.hash_index.insert(key.to_owned(), logical_address);

        let new_ro = guard.tail_address.saturating_sub(self.mutable_region_bytes);
        if new_ro > guard.read_only_address {
            guard.read_only_address = new_ro;
        }
        let ram_window = self
            .mutable_region_bytes
            .saturating_add(self.readonly_region_bytes);
        let new_head = guard.tail_address.saturating_sub(ram_window);
        if new_head > guard.head_address {
            guard.head_address = new_head;
            let head_cutoff = guard.head_address;
            guard.ram_records.retain(|&addr, _| addr >= head_cutoff);
        }

        Ok(FasterUpsertPath::AppendedTail { logical_address })
    }

    pub fn read(&self, key: &str) -> FasterReadStatus {
        let guard = self.state.read().unwrap_or_else(PoisonError::into_inner);
        let Some(&addr) = guard.hash_index.get(key) else {
            return FasterReadStatus::NotFound;
        };
        if addr < guard.head_address {
            return FasterReadStatus::PendingAsyncDiskIo {
                logical_address: addr,
            };
        }
        match guard.ram_records.get(&addr) {
            Some(rec) => FasterReadStatus::Found(rec.value.clone()),
            None => FasterReadStatus::PendingAsyncDiskIo {
                logical_address: addr,
            },
        }
    }

    pub fn pin_worker_epoch(&self, worker_id: usize) -> u64 {
        self.epochs.pin_worker(worker_id)
    }

    pub fn unpin_worker(&self, worker_id: usize) {
        self.epochs.unpin_worker(worker_id);
    }

    /// Fuzzy CPR checkpoint transition: shifts `read_only_address` to `tail_address` and bumps epoch.
    pub fn advance_epoch_and_shift_readonly(&self) -> u64 {
        let mut guard = self.state.write().unwrap_or_else(PoisonError::into_inner);
        guard.read_only_address = guard.tail_address;
        self.epochs.bump_epoch()
    }

    pub fn safe_reclaimable_epoch(&self) -> u64 {
        self.epochs.safe_reclaimable_epoch()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_hybrid_log_updates_mutable_records_in_place_and_copy_on_writes_readonly_records() {
        let faster = FasterHybridLogEngine::new(128, 128).expect("valid FASTER hybrid log");
        let first = faster
            .upsert("acct:hot", b"v100".to_vec())
            .expect("initial append");
        let addr0 = match first {
            FasterUpsertPath::AppendedTail { logical_address } => logical_address,
            other => panic!("expected tail append, got {other:?}"),
        };

        let second = faster
            .upsert("acct:hot", b"v200".to_vec())
            .expect("in-place hot update");
        assert_eq!(
            second,
            FasterUpsertPath::InPlaceMutable {
                logical_address: addr0
            }
        );
        assert_eq!(
            faster.read("acct:hot"),
            FasterReadStatus::Found(b"v200".to_vec())
        );

        let ep = faster.advance_epoch_and_shift_readonly();
        assert_eq!(ep, 2);
        assert_eq!(faster.region_for_address(addr0), HybridLogRegion::ReadOnly);

        let third = faster
            .upsert("acct:hot", b"v300-cow".to_vec())
            .expect("RMW copy-on-write to tail");
        match third {
            FasterUpsertPath::AppendedTail { logical_address } => {
                assert!(logical_address > addr0);
            }
            other => panic!("expected CoW tail append, got {other:?}"),
        }
        assert_eq!(
            faster.read("acct:hot"),
            FasterReadStatus::Found(b"v300-cow".to_vec())
        );
    }

    #[test]
    fn faster_spills_cold_records_to_ondisk_status_and_tracks_epoch_reclamation_safety() {
        let faster = FasterHybridLogEngine::new(64, 64).expect("64B mutable + 64B readonly");
        let pinned = faster.pin_worker_epoch(0);
        assert_eq!(pinned, 1);

        let cold = faster.upsert("cold:0", vec![b'x'; 48]).unwrap();
        let cold_addr = match cold {
            FasterUpsertPath::AppendedTail { logical_address } => logical_address,
            _ => unreachable!(),
        };
        faster.upsert("warm:1", vec![b'y'; 64]).unwrap();
        faster.upsert("hot:2", vec![b'z'; 64]).unwrap();

        assert_eq!(
            faster.region_for_address(cold_addr),
            HybridLogRegion::OnDisk
        );
        assert_eq!(
            faster.read("cold:0"),
            FasterReadStatus::PendingAsyncDiskIo {
                logical_address: cold_addr
            }
        );

        faster.advance_epoch_and_shift_readonly();
        faster.advance_epoch_and_shift_readonly();
        assert_eq!(faster.safe_reclaimable_epoch(), 0);
        faster.unpin_worker(0);
        assert!(faster.safe_reclaimable_epoch() >= 2);
        assert!(FasterHybridLogEngine::new(0, 64).is_err());
    }
}
