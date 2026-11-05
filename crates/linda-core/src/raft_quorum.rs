//! Ongaro-Ousterhout **Raft Consensus Quorum**, **Pre-Vote (§9.6) Anti-Disruption**,
//! Log-Replication Majority Commit & **Linearizable `ReadIndex` Quorum Barrier**
//! (`linda_core::raft_quorum`).
//!
//! Enables strong consistency for metadata coordinators, shard-map leaders, and
//! configuration control planes without split-brain or unnecessary log writes on reads.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

/// Role of a Raft consensus node in the active term.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaftRole {
    Follower,
    PreCandidate,
    Candidate,
    Leader,
}

/// Replicated Raft log entry metadata (`1`-indexed per Ongaro-Ousterhout §5.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntryTermIndex {
    pub index: u64,
    pub term: u64,
    pub payload_len: usize,
}

/// Decision returned on a `PreVote` or `RequestVote` RPC evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoteDecision {
    pub term: u64,
    pub vote_granted: bool,
}

/// Clean Architecture port for Raft consensus leadership & linearizable read barriers.
pub trait RaftQuorumPort: Send + Sync {
    fn role(&self) -> RaftRole;
    fn current_term(&self) -> u64;
    fn commit_index(&self) -> u64;
    fn quorum_size(&self) -> usize;
    fn known_leader(&self) -> Option<String>;
}

struct ReadBarrier {
    target_commit_index: u64,
    acks: BTreeSet<String>,
}

struct RaftState {
    current_term: u64,
    role: RaftRole,
    voted_for: Option<String>,
    known_leader: Option<String>,
    votes_granted: BTreeSet<String>,
    log: Vec<LogEntryTermIndex>,
    commit_index: u64,
    peer_match_index: BTreeMap<String, u64>,
    next_read_seq: u64,
    pending_reads: BTreeMap<u64, ReadBarrier>,
}

/// Thread-safe Raft Quorum state machine with Pre-Vote (§9.6), Figure-8 safe commit advancement,
/// and `ReadIndex` linearizable quorum heartbeat barriers.
pub struct RaftNodeEngine {
    local_id: String,
    peers: BTreeSet<String>,
    quorum: usize,
    state: RwLock<RaftState>,
}

impl RaftNodeEngine {
    pub fn new(local_id: impl Into<String>, peers: Vec<String>) -> Result<Self, DomainError> {
        let lid = local_id.into().trim().to_owned();
        if lid.is_empty() {
            return Err(DomainError::validation(
                "raft.empty_node_id",
                "Raft local_id must not be empty",
            ));
        }
        let mut peer_set = BTreeSet::new();
        for p in peers {
            let trimmed = p.trim();
            if trimmed.is_empty() {
                return Err(DomainError::validation(
                    "raft.empty_peer_id",
                    "Raft peer_id must not be empty",
                ));
            }
            if trimmed != lid {
                peer_set.insert(trimmed.to_owned());
            }
        }
        let cluster_size = 1 + peer_set.len();
        let quorum = (cluster_size / 2) + 1;
        Ok(Self {
            local_id: lid,
            peers: peer_set,
            quorum,
            state: RwLock::new(RaftState {
                current_term: 0,
                role: RaftRole::Follower,
                voted_for: None,
                known_leader: None,
                votes_granted: BTreeSet::new(),
                log: Vec::new(),
                commit_index: 0,
                peer_match_index: BTreeMap::new(),
                next_read_seq: 1,
                pending_reads: BTreeMap::new(),
            }),
        })
    }

    /// Evaluates a Raft §9.6 `PreVote` request without incrementing `current_term`,
    /// rejecting partitioned candidates whenever `leader_lease_active` holds.
    #[must_use]
    pub fn evaluate_pre_vote(
        &self,
        candidate_id: &str,
        next_term: u64,
        last_log_index: u64,
        last_log_term: u64,
        leader_lease_active: bool,
    ) -> VoteDecision {
        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if leader_lease_active || candidate_id.trim().is_empty() || next_term < guard.current_term {
            return VoteDecision {
                term: guard.current_term,
                vote_granted: false,
            };
        }
        let (local_last_idx, local_last_term) =
            guard.log.last().map_or((0, 0), |e| (e.index, e.term));
        let log_up_to_date = last_log_term > local_last_term
            || (last_log_term == local_last_term && last_log_index >= local_last_idx);
        VoteDecision {
            term: guard.current_term,
            vote_granted: log_up_to_date,
        }
    }

    /// Starts a new election term (`current_term + 1`) and transitions to `Candidate`
    /// (or immediately `Leader` on a single-node quorum).
    pub fn start_election(&self) -> u64 {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.current_term = guard.current_term.saturating_add(1);
        guard.voted_for = Some(self.local_id.clone());
        guard.votes_granted.clear();
        guard.votes_granted.insert(self.local_id.clone());
        if guard.votes_granted.len() >= self.quorum {
            self.promote_locked(&mut guard);
        } else {
            guard.role = RaftRole::Candidate;
            guard.known_leader = None;
        }
        guard.current_term
    }

    /// Records a peer vote for `term`, promoting this node to `Leader` once `quorum` is reached.
    pub fn record_vote_grant(&self, term: u64, voter_id: &str) -> RaftRole {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.role == RaftRole::Candidate
            && guard.current_term == term
            && self.peers.contains(voter_id.trim())
        {
            guard.votes_granted.insert(voter_id.trim().to_owned());
            if guard.votes_granted.len() >= self.quorum {
                self.promote_locked(&mut guard);
            }
        }
        guard.role
    }

    /// Appends a new replicated command entry on the active `Leader`.
    pub fn propose_command(&self, payload_len: usize) -> Result<LogEntryTermIndex, DomainError> {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.role != RaftRole::Leader {
            return Err(DomainError::conflict(
                "raft.not_leader",
                "Cannot propose Raft log command on a non-leader node",
            ));
        }
        let next_idx = (guard.log.len() as u64) + 1;
        let entry = LogEntryTermIndex {
            index: next_idx,
            term: guard.current_term,
            payload_len,
        };
        guard.log.push(entry.clone());
        if self.quorum == 1 {
            guard.commit_index = next_idx;
        }
        Ok(entry)
    }

    /// Updates a follower's replicated `match_index` and advances `commit_index` once a majority
    /// quorum holds an entry from `current_term` (Ongaro-Ousterhout §5.4.2 / Figure 8).
    pub fn record_peer_match_index(
        &self,
        peer_id: &str,
        match_index: u64,
    ) -> Result<u64, DomainError> {
        let pid = peer_id.trim();
        if !self.peers.contains(pid) {
            return Err(DomainError::validation(
                "raft.unknown_peer",
                format!("Unknown Raft peer `{pid}`"),
            ));
        }
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.role != RaftRole::Leader {
            return Err(DomainError::conflict(
                "raft.not_leader",
                "Only the Raft leader tracks follower match_index",
            ));
        }
        let last_local = guard.log.len() as u64;
        let clamped = match_index.min(last_local);
        let slot = guard.peer_match_index.entry(pid.to_owned()).or_insert(0);
        if clamped > *slot {
            *slot = clamped;
        }

        let mut indices: Vec<u64> = Vec::with_capacity(1 + self.peers.len());
        indices.push(last_local);
        for p in &self.peers {
            indices.push(guard.peer_match_index.get(p).copied().unwrap_or(0));
        }
        indices.sort_unstable_by(|a, b| b.cmp(a));
        let majority_idx = indices[self.quorum - 1];
        if majority_idx > guard.commit_index {
            if let Some(entry) = guard.log.get((majority_idx - 1) as usize) {
                if entry.term == guard.current_term {
                    guard.commit_index = majority_idx;
                }
            }
        }
        Ok(guard.commit_index)
    }

    /// Initiates a linearizable `ReadIndex` barrier (`§6.4`), returning `(request_seq, target_commit_index)`
    /// without writing a no-op entry to the Raft log.
    pub fn issue_read_index(&self) -> Result<(u64, u64), DomainError> {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.role != RaftRole::Leader {
            return Err(DomainError::conflict(
                "raft.not_leader",
                "Linearizable ReadIndex requires active Raft leadership",
            ));
        }
        let seq = guard.next_read_seq;
        guard.next_read_seq += 1;
        let target = guard.commit_index;
        if self.quorum > 1 {
            let mut acks = BTreeSet::new();
            acks.insert(self.local_id.clone());
            guard.pending_reads.insert(
                seq,
                ReadBarrier {
                    target_commit_index: target,
                    acks,
                },
            );
        }
        Ok((seq, target))
    }

    /// Records a heartbeat acknowledgement for `request_seq`, returning `Some(target_commit_index)`
    /// as soon as a quorum confirms this node is still the authoritative leader.
    pub fn ack_read_heartbeat(
        &self,
        request_seq: u64,
        peer_id: &str,
    ) -> Result<Option<u64>, DomainError> {
        let pid = peer_id.trim();
        if !self.peers.contains(pid) {
            return Err(DomainError::validation(
                "raft.unknown_peer",
                format!("Unknown Raft peer `{pid}`"),
            ));
        }
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(barrier) = guard.pending_reads.get_mut(&request_seq) else {
            return Ok(None);
        };
        barrier.acks.insert(pid.to_owned());
        if barrier.acks.len() >= self.quorum {
            let done = guard
                .pending_reads
                .remove(&request_seq)
                .map(|b| b.target_commit_index);
            Ok(done)
        } else {
            Ok(None)
        }
    }

    #[must_use]
    pub fn local_id(&self) -> &str {
        &self.local_id
    }

    fn promote_locked(&self, guard: &mut RaftState) {
        guard.role = RaftRole::Leader;
        guard.known_leader = Some(self.local_id.clone());
        guard.peer_match_index.clear();
        for p in &self.peers {
            guard.peer_match_index.insert(p.clone(), 0);
        }
    }
}

impl RaftQuorumPort for RaftNodeEngine {
    fn role(&self) -> RaftRole {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .role
    }

    fn current_term(&self) -> u64 {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .current_term
    }

    fn commit_index(&self) -> u64 {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .commit_index
    }

    fn quorum_size(&self) -> usize {
        self.quorum
    }

    fn known_leader(&self) -> Option<String> {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .known_leader
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raft_elects_leader_replicates_quorum_commit_and_serves_linearizable_read_index() {
        let node = RaftNodeEngine::new(
            "n1",
            vec![
                "n2".to_owned(),
                "n3".to_owned(),
                "n4".to_owned(),
                "n5".to_owned(),
            ],
        )
        .expect("5-node Raft cluster");
        assert_eq!(node.quorum_size(), 3);
        assert_eq!(node.role(), RaftRole::Follower);

        let term = node.start_election();
        assert_eq!(term, 1);
        assert_eq!(node.role(), RaftRole::Candidate);
        assert_eq!(node.record_vote_grant(1, "n2"), RaftRole::Candidate);
        assert_eq!(node.record_vote_grant(1, "n3"), RaftRole::Leader);
        assert_eq!(node.known_leader().as_deref(), Some("n1"));

        let e1 = node.propose_command(128).unwrap();
        let e2 = node.propose_command(256).unwrap();
        assert_eq!((e1.index, e2.index), (1, 2));
        assert_eq!(node.commit_index(), 0);

        assert_eq!(node.record_peer_match_index("n2", 2).unwrap(), 0);
        assert_eq!(node.record_peer_match_index("n4", 2).unwrap(), 2);
        assert_eq!(node.commit_index(), 2);

        let (req_seq, target_read_idx) = node.issue_read_index().unwrap();
        assert_eq!(target_read_idx, 2);
        assert_eq!(node.ack_read_heartbeat(req_seq, "n2").unwrap(), None);
        assert_eq!(node.ack_read_heartbeat(req_seq, "n5").unwrap(), Some(2));
    }

    #[test]
    fn raft_pre_vote_blocks_disruptive_partitioned_candidate_when_leader_lease_active() {
        let node = RaftNodeEngine::new("n1", vec!["n2".to_owned(), "n3".to_owned()]).unwrap();
        let denied = node.evaluate_pre_vote("n3", 99, 10, 5, true);
        assert!(!denied.vote_granted);
        assert_eq!(node.current_term(), 0);

        let granted = node.evaluate_pre_vote("n3", 1, 0, 0, false);
        assert!(granted.vote_granted);
    }
}
