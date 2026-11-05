//! Thomson-Abadi `Calvin` Deterministic Transaction Sequencer & Lock-Free Parallel Wave Scheduler
//! (*SIGMOD 2012* — `calvin_deterministic_tx`).
//!
//! Collects read/write set declarations into monotonic epochs and computes exact conflict-free
//! dependency levels (`rw`, `wr`, `ww` hazards) so disjoint transactions execute in parallel across
//! CPU cores with zero distributed `2PC` network round-trips or deadlocks.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::architecture::DomainError;

/// Deterministic read/write set declaration submitted to a `Calvin` sequencer epoch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeterministicTxRequest {
    pub tx_id: String,
    pub read_keys: Vec<String>,
    pub write_keys: Vec<String>,
}

/// Ordered `Calvin` epoch plan decomposed into conflict-free parallel execution waves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpochBatchPlan {
    pub epoch_id: u64,
    pub total_transactions: usize,
    /// Each inner `Vec<String>` contains `tx_id`s whose read/write sets are mutually disjoint
    /// from earlier uncommitted waves at that depth and from each other within the same wave.
    pub parallel_waves: Vec<Vec<String>>,
}

#[derive(Debug, Default)]
struct SequencerState {
    next_epoch_id: u64,
    pending: Vec<DeterministicTxRequest>,
}

/// Deterministic `Calvin` transaction sequencer eliminating distributed `2PC` lock deadlocks.
#[derive(Debug)]
pub struct CalvinSequencer {
    max_epoch_tx: usize,
    state: Mutex<SequencerState>,
}

impl CalvinSequencer {
    /// Creates a validated [`CalvinSequencer`] (`max_epoch_tx` in `1..=262_144`).
    pub fn new(max_epoch_tx: usize) -> Result<Self, DomainError> {
        if !(1..=262_144).contains(&max_epoch_tx) {
            return Err(DomainError::validation(
                "calvin.invalid_epoch_capacity",
                "Calvin max_epoch_tx must be in 1..=262144",
            ));
        }
        Ok(Self {
            max_epoch_tx,
            state: Mutex::new(SequencerState {
                next_epoch_id: 1,
                pending: Vec::new(),
            }),
        })
    }

    pub const fn max_epoch_tx(&self) -> usize {
        self.max_epoch_tx
    }

    /// Appends `tx` into the active epoch buffer, returning its 0-based sequence slot.
    pub fn enqueue_tx(&self, tx: DeterministicTxRequest) -> Result<usize, DomainError> {
        if tx.tx_id.trim().is_empty() || tx.tx_id.len() > 128 {
            return Err(DomainError::validation(
                "calvin.invalid_tx_id",
                "Transaction ID must be 1..=128 non-blank characters",
            ));
        }
        if tx.read_keys.is_empty() && tx.write_keys.is_empty() {
            return Err(DomainError::validation(
                "calvin.empty_rw_set",
                "Deterministic transaction must declare at least one read or write key",
            ));
        }
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.pending.len() >= self.max_epoch_tx {
            return Err(DomainError::rate_limited(
                "Calvin epoch buffer is full; seal current epoch before enqueuing more transactions",
            ));
        }
        let slot = guard.pending.len();
        guard.pending.push(tx);
        Ok(slot)
    }

    /// Seals the current epoch and schedules transactions into deterministic parallel waves
    /// preserving serial equivalence to the arrival order (`RAW`, `WAR`, and `WAW` hazards).
    pub fn seal_epoch(&self) -> EpochBatchPlan {
        let (epoch_id, batch) = {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let id = guard.next_epoch_id;
            guard.next_epoch_id = guard.next_epoch_id.saturating_add(1);
            let drained = std::mem::take(&mut guard.pending);
            (id, drained)
        };

        let mut last_write_wave: BTreeMap<String, usize> = BTreeMap::new();
        let mut last_read_wave: BTreeMap<String, usize> = BTreeMap::new();
        let mut waves: Vec<Vec<String>> = Vec::new();

        for tx in &batch {
            let mut min_wave = 0_usize;
            for rk in &tx.read_keys {
                if let Some(&w) = last_write_wave.get(rk) {
                    min_wave = min_wave.max(w + 1);
                }
            }
            for wk in &tx.write_keys {
                if let Some(&w) = last_write_wave.get(wk) {
                    min_wave = min_wave.max(w + 1);
                }
                if let Some(&r) = last_read_wave.get(wk) {
                    min_wave = min_wave.max(r + 1);
                }
            }
            while waves.len() <= min_wave {
                waves.push(Vec::new());
            }
            waves[min_wave].push(tx.tx_id.clone());

            for rk in &tx.read_keys {
                let entry = last_read_wave.entry(rk.clone()).or_insert(0);
                *entry = (*entry).max(min_wave);
            }
            for wk in &tx.write_keys {
                let entry = last_write_wave.entry(wk.clone()).or_insert(0);
                *entry = (*entry).max(min_wave);
            }
        }

        EpochBatchPlan {
            epoch_id,
            total_transactions: batch.len(),
            parallel_waves: waves,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_disjoint_transactions_in_same_wave_and_orders_rw_ww_conflicts_deterministically() {
        let seq = CalvinSequencer::new(1024).expect("valid Calvin sequencer");
        seq.enqueue_tx(DeterministicTxRequest {
            tx_id: "tx-1".to_owned(),
            read_keys: vec!["acct:A".to_owned()],
            write_keys: vec!["acct:A".to_owned()],
        })
        .unwrap();
        seq.enqueue_tx(DeterministicTxRequest {
            tx_id: "tx-2".to_owned(),
            read_keys: vec!["acct:B".to_owned()],
            write_keys: vec!["acct:B".to_owned()],
        })
        .unwrap();
        seq.enqueue_tx(DeterministicTxRequest {
            tx_id: "tx-3".to_owned(),
            read_keys: vec!["acct:A".to_owned()],
            write_keys: vec!["acct:B".to_owned()],
        })
        .unwrap();

        let plan = seq.seal_epoch();
        assert_eq!(plan.epoch_id, 1);
        assert_eq!(plan.total_transactions, 3);
        assert_eq!(
            plan.parallel_waves,
            vec![
                vec!["tx-1".to_owned(), "tx-2".to_owned()],
                vec!["tx-3".to_owned()],
            ]
        );
    }

    #[test]
    fn enforces_epoch_capacity_and_rejects_empty_tx_id() {
        assert!(CalvinSequencer::new(0).is_err());
        let seq = CalvinSequencer::new(2).unwrap();
        assert!(seq
            .enqueue_tx(DeterministicTxRequest {
                tx_id: String::new(),
                read_keys: vec![],
                write_keys: vec!["k".to_owned()],
            })
            .is_err());
        seq.enqueue_tx(DeterministicTxRequest {
            tx_id: "t1".to_owned(),
            read_keys: vec![],
            write_keys: vec!["k1".to_owned()],
        })
        .unwrap();
        seq.enqueue_tx(DeterministicTxRequest {
            tx_id: "t2".to_owned(),
            read_keys: vec![],
            write_keys: vec!["k2".to_owned()],
        })
        .unwrap();
        assert!(seq
            .enqueue_tx(DeterministicTxRequest {
                tx_id: "t3".to_owned(),
                read_keys: vec![],
                write_keys: vec!["k3".to_owned()],
            })
            .is_err());
    }
}
