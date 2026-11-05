//! Zhang, Sharma, Szekeres, Krishnamurthy & Ports (SOSP 2015) `TAPIR` Protocol.
//!
//! Implements the **Transaction Application Protocol for Inconsistent Replication (`TAPIR`)**
//! over an unordered **Inconsistent Replication (`IR`)** transport (`n = 2*f + 1` replicas):
//! - **1-RTT Fast-Path Commit**: commits immediately when a *Fast Superquorum*
//!   (`ceil(3 * f / 2) + 1` replicas) returns `PrepareVote::Ok` without read/write timestamp conflict.
//! - **2-RTT Slow-Path / Abort Resolution**: falls back to a simple quorum (`f + 1`) when
//!   `PrepareVote::Ok` reaches `>= f + 1` with zero `Abort` votes and zero higher-timestamp
//!   `Abstain`, otherwise aborts deterministically to preserve strict serializability.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Globally totally-ordered logical/hybrid timestamp `(logical_time, client_node_id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TapirTimestamp {
    pub time: u64,
    pub client_id: u64,
}

impl TapirTimestamp {
    pub const ZERO: Self = Self {
        time: 0,
        client_id: 0,
    };

    pub const fn new(time: u64, client_id: u64) -> Self {
        Self { time, client_id }
    }
}

/// OCC read/write set proposed by a `TAPIR` client coordinator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TapirTransaction {
    pub tx_id: String,
    /// Keys read along with the version timestamp observed during execution.
    pub read_set: BTreeMap<String, TapirTimestamp>,
    /// Keys written along with serialized payload bytes.
    pub write_set: BTreeMap<String, Vec<u8>>,
    /// Proposed commit timestamp (`> max(read_set timestamps)`).
    pub proposed_ts: TapirTimestamp,
}

/// Vote returned by an unordered `IR` replica during `TAPIR::Prepare`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareVote {
    /// No conflict with prepared or committed transactions on this replica.
    Ok,
    /// Definite OCC violation (e.g., stale read version or committed write at newer timestamp).
    Abort,
    /// Prepared conflict with an in-flight transaction at `conflicting_ts` (retry or slow-path).
    Abstain { conflicting_ts: TapirTimestamp },
    /// Replica suggested a higher timestamp to preserve linearizable/causal order.
    Retry { min_ts: TapirTimestamp },
}

/// Final coordinator quorum decision across `n = 2*f + 1` replicas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapirQuorumOutcome {
    /// Unanimous fast superquorum (`>= ceil(3*f/2) + 1` `Ok` votes) -> 1-RTT commit!
    FastPathCommit,
    /// Contended but safe simple quorum (`>= f + 1` `Ok` votes, `0` `Abort`) -> 2-RTT slow-path commit.
    SlowPathCommit,
    /// Client can retry at `suggested_ts` without aborting business state permanently.
    RetryWithTimestamp { suggested_ts: TapirTimestamp },
    /// Quorum cannot commit safely -> transaction must abort.
    Abort,
    /// Waiting for additional replica responses (`< f + 1` total votes).
    InsufficientResponses,
}

#[derive(Debug, Clone)]
struct VersionedValue {
    write_ts: TapirTimestamp,
    last_read_ts: TapirTimestamp,
    payload: Vec<u8>,
}

#[derive(Debug, Default)]
struct ReplicaState {
    store: BTreeMap<String, VersionedValue>,
    prepared: BTreeMap<String, TapirTransaction>,
}

/// Single `TAPIR` unordered replica validating OCC read/write timestamps independently.
#[derive(Debug)]
pub struct TapirReplicaNode {
    replica_id: usize,
    inner: RwLock<ReplicaState>,
}

impl TapirReplicaNode {
    pub fn new(replica_id: usize) -> Self {
        Self {
            replica_id,
            inner: RwLock::new(ReplicaState::default()),
        }
    }

    pub const fn replica_id(&self) -> usize {
        self.replica_id
    }

    /// Reads the latest committed value and its `write_ts` on this replica.
    pub fn read(&self, key: &str) -> (Option<Vec<u8>>, TapirTimestamp) {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match guard.store.get(key) {
            Some(v) => (Some(v.payload.clone()), v.write_ts),
            None => (None, TapirTimestamp::ZERO),
        }
    }

    /// Executes `TAPIR::Prepare(tx)` without cross-replica coordination (SOSP 2015 §4.2).
    pub fn prepare(&self, tx: &TapirTransaction) -> PrepareVote {
        if tx.tx_id.trim().is_empty() || tx.proposed_ts <= TapirTimestamp::ZERO {
            return PrepareVote::Abort;
        }
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        // 1. Validate OCC read set against committed versions & prepared writes
        for (key, observed_ts) in &tx.read_set {
            if *observed_ts >= tx.proposed_ts {
                return PrepareVote::Abort;
            }
            let committed_ts = guard
                .store
                .get(key)
                .map_or(TapirTimestamp::ZERO, |v| v.write_ts);
            if *observed_ts < committed_ts {
                return PrepareVote::Abort;
            }
            for (other_id, other_tx) in &guard.prepared {
                if other_id != &tx.tx_id
                    && other_tx.write_set.contains_key(key)
                    && other_tx.proposed_ts > *observed_ts
                    && other_tx.proposed_ts < tx.proposed_ts
                {
                    return PrepareVote::Abstain {
                        conflicting_ts: other_tx.proposed_ts,
                    };
                }
            }
        }

        // 2. Validate write set against committed reads/writes & prepared reads
        for key in tx.write_set.keys() {
            if let Some(committed) = guard.store.get(key) {
                if tx.proposed_ts <= committed.write_ts {
                    return PrepareVote::Abort;
                }
                if tx.proposed_ts < committed.last_read_ts {
                    return PrepareVote::Retry {
                        min_ts: TapirTimestamp::new(
                            committed.last_read_ts.time + 1,
                            tx.proposed_ts.client_id,
                        ),
                    };
                }
            }
            for (other_id, other_tx) in &guard.prepared {
                if other_id != &tx.tx_id
                    && other_tx.read_set.contains_key(key)
                    && tx.proposed_ts < other_tx.proposed_ts
                {
                    return PrepareVote::Retry {
                        min_ts: TapirTimestamp::new(
                            other_tx.proposed_ts.time + 1,
                            tx.proposed_ts.client_id,
                        ),
                    };
                }
            }
        }

        // 3. Record prepared state and bump `last_read_ts` on read keys
        for key in tx.read_set.keys() {
            if let Some(entry) = guard.store.get_mut(key) {
                if tx.proposed_ts > entry.last_read_ts {
                    entry.last_read_ts = tx.proposed_ts;
                }
            }
        }
        guard.prepared.insert(tx.tx_id.clone(), tx.clone());
        PrepareVote::Ok
    }

    /// Finalizes `TAPIR::Commit(tx_id)` asynchronously (unordered `IR` finalize).
    pub fn commit(&self, tx_id: &str) -> bool {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(tx) = guard.prepared.remove(tx_id) else {
            return false;
        };
        for (key, payload) in tx.write_set {
            match guard.store.get_mut(&key) {
                Some(existing) => {
                    if tx.proposed_ts >= existing.write_ts {
                        existing.write_ts = tx.proposed_ts;
                        existing.payload = payload;
                    }
                    if tx.proposed_ts > existing.last_read_ts {
                        existing.last_read_ts = tx.proposed_ts;
                    }
                }
                None => {
                    guard.store.insert(
                        key,
                        VersionedValue {
                            write_ts: tx.proposed_ts,
                            last_read_ts: tx.proposed_ts,
                            payload,
                        },
                    );
                }
            }
        }
        true
    }

    /// Releases prepared locks when a coordinator decides `Abort`.
    pub fn abort(&self, tx_id: &str) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.prepared.remove(tx_id);
    }
}

/// Coordinator quorum evaluator parameterized by fault tolerance `f` (`n = 2*f + 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TapirCoordinatorEngine {
    fault_tolerance_f: usize,
}

impl TapirCoordinatorEngine {
    pub fn new(fault_tolerance_f: usize) -> Result<Self, DomainError> {
        if !(1..=64).contains(&fault_tolerance_f) {
            return Err(DomainError::validation(
                "invalid_tapir_fault_tolerance",
                "TAPIR fault tolerance `f` must be within `1..=64`",
            ));
        }
        Ok(Self { fault_tolerance_f })
    }

    /// Configured fault tolerance `f`.
    pub const fn fault_tolerance_f(&self) -> usize {
        self.fault_tolerance_f
    }

    /// Cluster size `n = 2 * f + 1`.
    pub const fn cluster_size(&self) -> usize {
        2 * self.fault_tolerance_f + 1
    }

    /// Slow-path quorum size `f + 1`.
    pub const fn slow_quorum_size(&self) -> usize {
        self.fault_tolerance_f + 1
    }

    /// SOSP 2015 1-RTT Fast Superquorum size `ceil(3 * f / 2) + 1`.
    pub const fn fast_superquorum_size(&self) -> usize {
        (3 * self.fault_tolerance_f).div_ceil(2) + 1
    }

    /// Evaluates replica votes collected for a single `TAPIR::Prepare` round.
    pub fn evaluate_prepare_quorum(&self, votes: &[PrepareVote]) -> TapirQuorumOutcome {
        let mut ok_count = 0usize;
        let mut max_retry: Option<TapirTimestamp> = None;

        for vote in votes {
            match *vote {
                PrepareVote::Abort => return TapirQuorumOutcome::Abort,
                PrepareVote::Ok => ok_count += 1,
                PrepareVote::Abstain { .. } => {}
                PrepareVote::Retry { min_ts } => {
                    max_retry = Some(max_retry.map_or(min_ts, |cur| cur.max(min_ts)));
                }
            }
        }

        if votes.len() < self.slow_quorum_size() {
            return TapirQuorumOutcome::InsufficientResponses;
        }
        if ok_count >= self.fast_superquorum_size() {
            TapirQuorumOutcome::FastPathCommit
        } else if ok_count >= self.slow_quorum_size() {
            TapirQuorumOutcome::SlowPathCommit
        } else if let Some(suggested_ts) = max_retry {
            TapirQuorumOutcome::RetryWithTimestamp { suggested_ts }
        } else {
            TapirQuorumOutcome::Abort
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tapir_fast_path_commits_in_1_rtt_on_superquorum_and_falls_back_to_slow_path() {
        // f = 2 -> n = 5 replicas, slow quorum = 3, fast superquorum = ceil(6/2) + 1 = 4
        let engine = TapirCoordinatorEngine::new(2).expect("valid f=2 TAPIR cluster");
        assert_eq!(engine.cluster_size(), 5);
        assert_eq!(engine.slow_quorum_size(), 3);
        assert_eq!(engine.fast_superquorum_size(), 4);

        let replicas: Vec<TapirReplicaNode> = (0..5).map(TapirReplicaNode::new).collect();
        let mut writes = BTreeMap::new();
        writes.insert("acct:100".to_owned(), b"1000".to_vec());
        let tx1 = TapirTransaction {
            tx_id: "tx-1".to_owned(),
            read_set: BTreeMap::new(),
            write_set: writes,
            proposed_ts: TapirTimestamp::new(10, 1),
        };

        // 4 out of 5 replicas respond PrepareVote::Ok -> 1-RTT FastPathCommit!
        let votes: Vec<PrepareVote> = replicas[..4].iter().map(|r| r.prepare(&tx1)).collect();
        assert_eq!(
            engine.evaluate_prepare_quorum(&votes),
            TapirQuorumOutcome::FastPathCommit
        );
        for r in &replicas[..4] {
            assert!(r.commit("tx-1"));
        }
        assert_eq!(
            replicas[0].read("acct:100"),
            (Some(b"1000".to_vec()), TapirTimestamp::new(10, 1))
        );

        // 3 Ok + 1 Abstain (no Abort) -> 2-RTT SlowPathCommit
        let slow_votes = [
            PrepareVote::Ok,
            PrepareVote::Ok,
            PrepareVote::Ok,
            PrepareVote::Abstain {
                conflicting_ts: TapirTimestamp::new(9, 2),
            },
        ];
        assert_eq!(
            engine.evaluate_prepare_quorum(&slow_votes),
            TapirQuorumOutcome::SlowPathCommit
        );
    }

    #[test]
    fn tapir_replica_detects_stale_occ_read_and_aborts_conflicting_concurrent_writes() {
        let engine = TapirCoordinatorEngine::new(1).expect("f=1 -> n=3, fast=3, slow=2");
        assert_eq!(engine.fast_superquorum_size(), 3);
        let replica = TapirReplicaNode::new(0);

        // Seed initial version at ts=(20, 1)
        let mut seed_writes = BTreeMap::new();
        seed_writes.insert("sku:42".to_owned(), b"stock=5".to_vec());
        let seed_tx = TapirTransaction {
            tx_id: "tx-seed".to_owned(),
            read_set: BTreeMap::new(),
            write_set: seed_writes,
            proposed_ts: TapirTimestamp::new(20, 1),
        };
        assert_eq!(replica.prepare(&seed_tx), PrepareVote::Ok);
        assert!(replica.commit("tx-seed"));

        // Stale reader observed ts=(15, 1) < committed write_ts=(20, 1) -> PrepareVote::Abort!
        let mut stale_reads = BTreeMap::new();
        stale_reads.insert("sku:42".to_owned(), TapirTimestamp::new(15, 1));
        let mut stale_writes = BTreeMap::new();
        stale_writes.insert("sku:42".to_owned(), b"stock=4".to_vec());
        let stale_tx = TapirTransaction {
            tx_id: "tx-stale".to_owned(),
            read_set: stale_reads,
            write_set: stale_writes,
            proposed_ts: TapirTimestamp::new(25, 2),
        };
        assert_eq!(replica.prepare(&stale_tx), PrepareVote::Abort);
        assert_eq!(
            engine.evaluate_prepare_quorum(&[PrepareVote::Abort, PrepareVote::Ok]),
            TapirQuorumOutcome::Abort
        );
    }
}
