//! Cahill-Rohm-Fekete Serializable Snapshot Isolation (`SSI`, ACM TODS 2009) Conflict Manager
//! (`ssi_serializable`).
//!
//! Tracks `SIREAD` predicate/key locks and detects write-skew / dangerous consecutive
//! $T_1 \xrightarrow{rw} T_2 \xrightarrow{rw} T_3$ antidependency pivots without blocking readers.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// Lifecycle state of an MVCC + SSI transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SsiTxState {
    Active { start_ts: u64 },
    Committed { start_ts: u64, commit_ts: u64 },
    Aborted,
}

#[derive(Debug)]
struct TxRecord {
    state: SsiTxState,
    read_keys: BTreeSet<String>,
    write_keys: BTreeSet<String>,
    in_conflicts: BTreeSet<u64>,
    out_conflicts: BTreeSet<u64>,
}

#[derive(Debug, Default)]
struct SsiInner {
    clock_ts: u64,
    next_tx_id: u64,
    active_count: usize,
    txs: BTreeMap<u64, TxRecord>,
    siread_holders: BTreeMap<String, BTreeSet<u64>>,
    active_writers: BTreeMap<String, u64>,
    latest_committed_write: BTreeMap<String, (u64, u64)>, // key -> (writer_tx_id, commit_ts)
}

/// Non-blocking Serializable Snapshot Isolation (`SSI`) conflict detector.
#[derive(Debug)]
pub struct SsiConflictManager {
    max_active_tx: usize,
    inner: Mutex<SsiInner>,
}

impl SsiConflictManager {
    /// Creates a new [`SsiConflictManager`] bounded by `max_active_tx` (`4..=262_144`).
    pub fn new(max_active_tx: usize) -> Result<Self, DomainError> {
        if !(4..=262_144).contains(&max_active_tx) {
            return Err(DomainError::validation(
                "invalid_ssi_max_active_tx",
                "max_active_tx must be in 4..=262_144",
            ));
        }
        Ok(Self {
            max_active_tx,
            inner: Mutex::new(SsiInner::default()),
        })
    }

    #[must_use]
    pub const fn max_active_tx(&self) -> usize {
        self.max_active_tx
    }

    /// Starts a new snapshot transaction and returns `(tx_id, start_ts)`.
    pub fn begin_tx(&self) -> Result<(u64, u64), DomainError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.active_count >= self.max_active_tx {
            return Err(DomainError::rate_limited(
                "maximum concurrent SSI transactions exceeded",
            ));
        }
        guard.next_tx_id = guard.next_tx_id.saturating_add(1);
        guard.clock_ts = guard.clock_ts.saturating_add(1);
        let tx_id = guard.next_tx_id;
        let start_ts = guard.clock_ts;
        guard.active_count += 1;
        guard.txs.insert(
            tx_id,
            TxRecord {
                state: SsiTxState::Active { start_ts },
                read_keys: BTreeSet::new(),
                write_keys: BTreeSet::new(),
                in_conflicts: BTreeSet::new(),
                out_conflicts: BTreeSet::new(),
            },
        );
        Ok((tx_id, start_ts))
    }

    /// Inspects the current [`SsiTxState`] of `tx_id`.
    #[must_use]
    pub fn tx_state(&self, tx_id: u64) -> Option<SsiTxState> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .txs
            .get(&tx_id)
            .map(|r| r.state)
    }

    /// Records a snapshot read (`SIREAD` lock) on `resource_key` by `tx_id`.
    pub fn record_read(&self, tx_id: u64, resource_key: &str) -> Result<(), DomainError> {
        if resource_key.trim().is_empty() {
            return Err(DomainError::validation(
                "empty_ssi_key",
                "resource_key must be non-empty",
            ));
        }
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let reader_start_ts = match guard.txs.get(&tx_id).map(|t| t.state) {
            Some(SsiTxState::Active { start_ts }) => start_ts,
            _ => {
                return Err(DomainError::conflict(
                    "ssi_inactive_tx",
                    format!("transaction {tx_id} is not active"),
                ))
            }
        };

        guard
            .siread_holders
            .entry(resource_key.to_owned())
            .or_default()
            .insert(tx_id);
        if let Some(tx) = guard.txs.get_mut(&tx_id) {
            tx.read_keys.insert(resource_key.to_owned());
        }

        // 1. Concurrent active writer on `resource_key` => `tx_id --rw--> writer`
        if let Some(&writer_id) = guard.active_writers.get(resource_key) {
            if writer_id != tx_id {
                Self::add_rw_edge(&mut guard, tx_id, writer_id);
            }
        }
        // 2. Committed writer whose `commit_ts > reader_start_ts` (invisible to reader's snapshot!)
        if let Some(&(writer_id, commit_ts)) = guard.latest_committed_write.get(resource_key) {
            if writer_id != tx_id && commit_ts > reader_start_ts {
                Self::add_rw_edge(&mut guard, tx_id, writer_id);
            }
        }
        Ok(())
    }

    /// Records an MVCC write on `resource_key` by `tx_id`, rejecting First-Committer-Wins
    /// write-write conflicts immediately and wiring `rw`-antidependencies against concurrent readers.
    pub fn record_write(&self, tx_id: u64, resource_key: &str) -> Result<(), DomainError> {
        if resource_key.trim().is_empty() {
            return Err(DomainError::validation(
                "empty_ssi_key",
                "resource_key must be non-empty",
            ));
        }
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let writer_start_ts = match guard.txs.get(&tx_id).map(|t| t.state) {
            Some(SsiTxState::Active { start_ts }) => start_ts,
            _ => {
                return Err(DomainError::conflict(
                    "ssi_inactive_tx",
                    format!("transaction {tx_id} is not active"),
                ))
            }
        };

        // First-Writer / First-Committer-Wins check
        if let Some(&other_writer) = guard.active_writers.get(resource_key) {
            if other_writer != tx_id {
                Self::abort_locked(&mut guard, tx_id);
                return Err(DomainError::conflict(
                    "ssi_write_write_conflict",
                    format!("concurrent write-write conflict on `{resource_key}` with tx {other_writer}"),
                ));
            }
        }
        if let Some(&(committed_writer, commit_ts)) = guard.latest_committed_write.get(resource_key)
        {
            if committed_writer != tx_id && commit_ts > writer_start_ts {
                Self::abort_locked(&mut guard, tx_id);
                return Err(DomainError::conflict(
                    "ssi_write_write_conflict",
                    format!("first-committer-wins conflict on `{resource_key}`"),
                ));
            }
        }

        guard.active_writers.insert(resource_key.to_owned(), tx_id);
        if let Some(tx) = guard.txs.get_mut(&tx_id) {
            tx.write_keys.insert(resource_key.to_owned());
        }

        // Inspect all SIREAD holders on `resource_key` whose snapshot did not observe `tx_id`
        let readers: Vec<u64> = guard
            .siread_holders
            .get(resource_key)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default();
        for reader_id in readers {
            if reader_id == tx_id {
                continue;
            }
            let overlaps = match guard.txs.get(&reader_id).map(|r| r.state) {
                Some(SsiTxState::Active { .. }) => true,
                Some(SsiTxState::Committed { commit_ts, .. }) => commit_ts > writer_start_ts,
                _ => false,
            };
            if overlaps {
                Self::add_rw_edge(&mut guard, reader_id, tx_id);
            }
        }
        Ok(())
    }

    /// Attempts to commit `tx_id`, aborting with `ssi_serialization_failure` (`40001` semantics)
    /// if `tx_id` completes a dangerous $T_1 \xrightarrow{rw} T_2 \xrightarrow{rw} T_3$ structure.
    pub fn commit_tx(&self, tx_id: u64) -> Result<u64, DomainError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let start_ts = match guard.txs.get(&tx_id).map(|t| t.state) {
            Some(SsiTxState::Active { start_ts }) => start_ts,
            _ => {
                return Err(DomainError::conflict(
                    "ssi_inactive_tx",
                    format!("transaction {tx_id} is not active"),
                ))
            }
        };

        // Cahill-Rohm-Fekete dangerous structure test:
        // Case A: `tx_id` itself is the pivot (`T1 --rw--> tx_id --rw--> T3`) where `T3` already committed!
        // (In a 2-tx write skew `T1 <-> T2`, T1 commits first while T2 is Active; when T2 tries to commit,
        // `T1` is Committed in `T2.out_conflicts` and `T2.in_conflicts` is non-empty -> T2 aborts!)
        let (in_set, out_set, write_keys) = {
            let rec = &guard.txs[&tx_id];
            (
                rec.in_conflicts.clone(),
                rec.out_conflicts.clone(),
                rec.write_keys.clone(),
            )
        };

        let self_is_dangerous_pivot = !in_set.is_empty()
            && out_set.iter().any(|&t3| {
                matches!(
                    guard.txs.get(&t3).map(|r| r.state),
                    Some(SsiTxState::Committed { .. })
                )
            });

        // Case B: An already-committed `T_mid` in `in_set` (`T1 --rw--> T_mid --rw--> tx_id`) where `T1` is also committed!
        let predecessor_is_dangerous_pivot = in_set.iter().any(|&t_mid| {
            let Some(mid_rec) = guard.txs.get(&t_mid) else {
                return false;
            };
            if !matches!(mid_rec.state, SsiTxState::Committed { .. }) {
                return false;
            }
            mid_rec.in_conflicts.iter().any(|&t1| {
                t1 == tx_id
                    || matches!(
                        guard.txs.get(&t1).map(|r| r.state),
                        Some(SsiTxState::Committed { .. })
                    )
            })
        });

        if self_is_dangerous_pivot || predecessor_is_dangerous_pivot {
            Self::abort_locked(&mut guard, tx_id);
            return Err(DomainError::conflict(
                "ssi_serialization_failure",
                format!(
                    "SQLSTATE 40001: could not serialize access due to read/write dependencies among transactions (tx {tx_id})"
                ),
            ));
        }

        guard.clock_ts = guard.clock_ts.saturating_add(1);
        let commit_ts = guard.clock_ts;
        for key in write_keys {
            guard.active_writers.remove(&key);
            guard.latest_committed_write.insert(key, (tx_id, commit_ts));
        }
        guard.active_count = guard.active_count.saturating_sub(1);
        if let Some(rec) = guard.txs.get_mut(&tx_id) {
            rec.state = SsiTxState::Committed {
                start_ts,
                commit_ts,
            };
        }
        Ok(commit_ts)
    }

    fn add_rw_edge(guard: &mut SsiInner, reader_id: u64, writer_id: u64) {
        if let Some(r) = guard.txs.get_mut(&reader_id) {
            r.out_conflicts.insert(writer_id);
        }
        if let Some(w) = guard.txs.get_mut(&writer_id) {
            w.in_conflicts.insert(reader_id);
        }
    }

    fn abort_locked(guard: &mut SsiInner, tx_id: u64) {
        let Some(rec) = guard.txs.get_mut(&tx_id) else {
            return;
        };
        if !matches!(rec.state, SsiTxState::Active { .. }) {
            return;
        }
        rec.state = SsiTxState::Aborted;
        let writes: Vec<String> = rec.write_keys.iter().cloned().collect();
        let reads: Vec<String> = rec.read_keys.iter().cloned().collect();
        let in_peers: Vec<u64> = rec.in_conflicts.iter().copied().collect();
        let out_peers: Vec<u64> = rec.out_conflicts.iter().copied().collect();
        rec.in_conflicts.clear();
        rec.out_conflicts.clear();

        guard.active_count = guard.active_count.saturating_sub(1);
        for k in writes {
            if guard.active_writers.get(&k) == Some(&tx_id) {
                guard.active_writers.remove(&k);
            }
        }
        for k in reads {
            if let Some(holders) = guard.siread_holders.get_mut(&k) {
                holders.remove(&tx_id);
            }
        }
        for p in in_peers {
            if let Some(peer) = guard.txs.get_mut(&p) {
                peer.out_conflicts.remove(&tx_id);
            }
        }
        for p in out_peers {
            if let Some(peer) = guard.txs.get_mut(&p) {
                peer.in_conflicts.remove(&tx_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssi_detects_classic_two_doctor_on_call_write_skew_anomaly_and_aborts_second_committer() {
        let ssi = SsiConflictManager::new(1024).expect("valid ssi manager");
        let (tx1, _) = ssi.begin_tx().expect("tx1");
        let (tx2, _) = ssi.begin_tx().expect("tx2");

        // Classic write-skew: both doctors read on-call roster {alice, bob} and each removes self
        ssi.record_read(tx1, "oncall:alice").unwrap();
        ssi.record_read(tx1, "oncall:bob").unwrap();
        ssi.record_read(tx2, "oncall:alice").unwrap();
        ssi.record_read(tx2, "oncall:bob").unwrap();

        ssi.record_write(tx1, "oncall:alice").unwrap();
        ssi.record_write(tx2, "oncall:bob").unwrap();

        // T1 commits cleanly; T2 now forms a dangerous rw-antidependency cycle/pivot and MUST abort!
        let c1 = ssi.commit_tx(tx1).expect("first doctor commits");
        assert!(c1 >= 1);
        let err = ssi
            .commit_tx(tx2)
            .expect_err("write-skew must trigger 40001 serialization failure");
        assert_eq!(err.code(), "ssi_serialization_failure");
    }

    #[test]
    fn ssi_allows_disjoint_concurrent_transactions_and_enforces_first_writer_wins() {
        let ssi = SsiConflictManager::new(64).expect("valid ssi");
        let (t1, _) = ssi.begin_tx().unwrap();
        let (t2, _) = ssi.begin_tx().unwrap();
        ssi.record_read(t1, "acct:1").unwrap();
        ssi.record_write(t1, "acct:1").unwrap();
        ssi.record_read(t2, "acct:2").unwrap();
        ssi.record_write(t2, "acct:2").unwrap();
        assert!(ssi.commit_tx(t1).is_ok());
        assert!(ssi.commit_tx(t2).is_ok());

        let (w1, _) = ssi.begin_tx().unwrap();
        let (w2, _) = ssi.begin_tx().unwrap();
        ssi.record_write(w1, "hot:key").unwrap();
        let ww = ssi
            .record_write(w2, "hot:key")
            .expect_err("concurrent write-write conflict");
        assert_eq!(ww.code(), "ssi_write_write_conflict");
        assert!(SsiConflictManager::new(1).is_err());
    }
}
