//! Moraru, Andersen & Kaminsky (SOSP 2013) `EPaxos` Leaderless Egalitarian Consensus (`epaxos_leaderless`).
//!
//! Enables any replica in any WAN region to commit non-interfering state-machine commands in
//! **1-RTT Fast Quorum** ($F = f + \lfloor \frac{f+1}{2} \rfloor + 1$), falling back to **2-RTT
//! Paxos-Accept** ($f + 1$) only when concurrent commands touch overlapping keys, and executing
//! conflicting dependency graphs deterministically via **Tarjan Strongly Connected Components (`SCC`)**.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

/// Globally unique EPaxos command slot `(replica_id, local_instance_seq)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandInstanceId {
    pub replica_id: u16,
    pub instance_seq: u64,
}

impl CommandInstanceId {
    pub const fn new(replica_id: u16, instance_seq: u64) -> Self {
        Self {
            replica_id,
            instance_seq,
        }
    }

    pub fn to_header_token(self) -> String {
        format!("r{}:i{}", self.replica_id, self.instance_seq)
    }
}

/// Reply returned by a peer replica during `PreAccept` (`Phase 1`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpaxosPreAcceptReply {
    pub responder_id: u16,
    pub proposed_seq: u64,
    pub deps: BTreeSet<CommandInstanceId>,
}

/// Quorum decision for an EPaxos command coordinator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EpaxosPhaseOutcome {
    /// Unanimous `(seq, deps)` across Fast Quorum $F$: commit immediately in **1 WAN RTT**!
    FastPathCommit {
        committed_seq: u64,
        committed_deps: BTreeSet<CommandInstanceId>,
    },
    /// Dependency divergence across Fast Quorum: run **2-RTT `Paxos-Accept`** with union attributes.
    SlowPathAcceptRequired {
        merged_seq: u64,
        merged_deps: BTreeSet<CommandInstanceId>,
    },
    /// Fewer than $F$ distinct replica responses received so far.
    InsufficientQuorum { received: usize, required: usize },
}

/// Committed command vertex ready for Tarjan SCC topological execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpaxosCommandVertex {
    pub id: CommandInstanceId,
    pub committed_seq: u64,
    pub deps: BTreeSet<CommandInstanceId>,
}

/// Leaderless Egalitarian Paxos replica coordinator & deterministic Tarjan SCC executor.
#[derive(Debug)]
pub struct EpaxosReplicaEngine {
    replica_id: u16,
    cluster_size: usize,
    state: Mutex<EpaxosLocalState>,
}

#[derive(Debug, Default)]
struct EpaxosLocalState {
    next_instance_seq: u64,
    key_latest_cmd: BTreeMap<String, (CommandInstanceId, u64)>,
}

impl EpaxosReplicaEngine {
    /// Creates an `EpaxosReplicaEngine` for `replica_id` in an odd-sized cluster ($N \in 3..=65$).
    pub fn new(replica_id: u16, cluster_size: usize) -> Result<Self, DomainError> {
        if !(3..=65).contains(&cluster_size)
            || cluster_size.is_multiple_of(2)
            || usize::from(replica_id) >= cluster_size
        {
            return Err(DomainError::validation(
                "invalid_epaxos_cluster",
                "EPaxos requires an odd cluster_size in 3..=65 and replica_id < cluster_size",
            ));
        }
        Ok(Self {
            replica_id,
            cluster_size,
            state: Mutex::new(EpaxosLocalState::default()),
        })
    }

    pub const fn replica_id(&self) -> u16 {
        self.replica_id
    }

    pub const fn cluster_size(&self) -> usize {
        self.cluster_size
    }

    pub const fn fault_tolerance_f(&self) -> usize {
        (self.cluster_size - 1) / 2
    }

    /// Optimal SOSP 2013 Fast Quorum size $F = f + \lfloor \frac{f + 1}{2} \rfloor + 1$ (including command leader).
    pub const fn fast_quorum_size(&self) -> usize {
        let f = self.fault_tolerance_f();
        f + f.div_ceil(2) + 1
    }

    /// Classic Paxos Slow-Path Accept majority $f + 1$.
    pub const fn slow_accept_quorum_size(&self) -> usize {
        self.fault_tolerance_f() + 1
    }

    /// Allocates the next local `(replica_id, instance_seq)` slot and computes initial `(seq, deps)`
    /// from interfering local key history.
    pub fn propose_command(
        &self,
        interference_keys: &[String],
    ) -> Result<(CommandInstanceId, u64, BTreeSet<CommandInstanceId>), DomainError> {
        if interference_keys.is_empty() || interference_keys.iter().any(|k| k.trim().is_empty()) {
            return Err(DomainError::validation(
                "invalid_epaxos_keys",
                "EPaxos command requires at least one non-empty interference key",
            ));
        }
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.next_instance_seq = guard.next_instance_seq.saturating_add(1);
        let cmd_id = CommandInstanceId::new(self.replica_id, guard.next_instance_seq);

        let mut max_dep_seq = 0_u64;
        let mut deps = BTreeSet::new();
        for key in interference_keys {
            if let Some(&(prev_id, prev_seq)) = guard.key_latest_cmd.get(key) {
                deps.insert(prev_id);
                if prev_seq > max_dep_seq {
                    max_dep_seq = prev_seq;
                }
            }
        }
        let seq = max_dep_seq.saturating_add(1);
        for key in interference_keys {
            guard.key_latest_cmd.insert(key.clone(), (cmd_id, seq));
        }
        Ok((cmd_id, seq, deps))
    }

    /// Evaluates `PreAccept` replies from peers (including the command leader's own vote).
    pub fn evaluate_preaccept_quorum(
        &self,
        replies: &[EpaxosPreAcceptReply],
    ) -> EpaxosPhaseOutcome {
        let required = self.fast_quorum_size();
        let mut by_replica: BTreeMap<u16, &EpaxosPreAcceptReply> = BTreeMap::new();
        for r in replies {
            if usize::from(r.responder_id) < self.cluster_size {
                by_replica.entry(r.responder_id).or_insert(r);
            }
        }
        if by_replica.len() < required {
            return EpaxosPhaseOutcome::InsufficientQuorum {
                received: by_replica.len(),
                required,
            };
        }

        let mut iter = by_replica.values().take(required);
        let Some(&first) = iter.next() else {
            return EpaxosPhaseOutcome::InsufficientQuorum {
                received: 0,
                required,
            };
        };

        let mut unanimous = true;
        let mut merged_seq = first.proposed_seq;
        let mut merged_deps = first.deps.clone();
        for &reply in iter {
            if reply.proposed_seq != first.proposed_seq || reply.deps != first.deps {
                unanimous = false;
            }
            if reply.proposed_seq > merged_seq {
                merged_seq = reply.proposed_seq;
            }
            merged_deps.extend(reply.deps.iter().copied());
        }

        if unanimous {
            EpaxosPhaseOutcome::FastPathCommit {
                committed_seq: merged_seq,
                committed_deps: merged_deps,
            }
        } else {
            EpaxosPhaseOutcome::SlowPathAcceptRequired {
                merged_seq,
                merged_deps,
            }
        }
    }

    /// Computes a replica-independent deterministic execution schedule across committed commands
    /// using **Tarjan's Strongly Connected Components (`SCC`)** + `(committed_seq, replica_id, instance_seq)` ordering.
    pub fn plan_deterministic_execution_order(
        committed: &[EpaxosCommandVertex],
    ) -> Vec<CommandInstanceId> {
        if committed.is_empty() {
            return Vec::new();
        }
        // Canonicalize vertex table independent of caller's slice order:
        let mut by_id: BTreeMap<CommandInstanceId, &EpaxosCommandVertex> = BTreeMap::new();
        for v in committed {
            by_id.insert(v.id, v);
        }
        let ids: Vec<CommandInstanceId> = by_id.keys().copied().collect();
        let id_to_idx: BTreeMap<CommandInstanceId, usize> = ids
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();

        let n = ids.len();
        let mut index_counter = 0_usize;
        let mut indices: Vec<Option<usize>> = vec![None; n];
        let mut lowlink: Vec<usize> = vec![0; n];
        let mut on_stack: Vec<bool> = vec![false; n];
        let mut stack: Vec<usize> = Vec::with_capacity(n);
        let mut sccs: Vec<Vec<CommandInstanceId>> = Vec::new();

        #[allow(clippy::too_many_arguments)]
        fn strongconnect(
            v: usize,
            ids: &[CommandInstanceId],
            by_id: &BTreeMap<CommandInstanceId, &EpaxosCommandVertex>,
            id_to_idx: &BTreeMap<CommandInstanceId, usize>,
            index_counter: &mut usize,
            indices: &mut [Option<usize>],
            lowlink: &mut [usize],
            on_stack: &mut [bool],
            stack: &mut Vec<usize>,
            sccs: &mut Vec<Vec<CommandInstanceId>>,
        ) {
            indices[v] = Some(*index_counter);
            lowlink[v] = *index_counter;
            *index_counter += 1;
            stack.push(v);
            on_stack[v] = true;

            let vertex = by_id[&ids[v]];
            for dep_id in &vertex.deps {
                let Some(&w) = id_to_idx.get(dep_id) else {
                    continue;
                };
                if indices[w].is_none() {
                    strongconnect(
                        w,
                        ids,
                        by_id,
                        id_to_idx,
                        index_counter,
                        indices,
                        lowlink,
                        on_stack,
                        stack,
                        sccs,
                    );
                    lowlink[v] = lowlink[v].min(lowlink[w]);
                } else if on_stack[w] {
                    lowlink[v] = lowlink[v].min(indices[w].unwrap_or(lowlink[v]));
                }
            }

            if Some(lowlink[v]) == indices[v] {
                let mut component = Vec::new();
                while let Some(w) = stack.pop() {
                    on_stack[w] = false;
                    component.push(ids[w]);
                    if w == v {
                        break;
                    }
                }
                // Sort commands inside each SCC by (committed_seq, replica_id, instance_seq) per SOSP 2013 §4.4:
                component.sort_by_key(|cmd_id| {
                    let vtx = by_id[cmd_id];
                    (vtx.committed_seq, cmd_id.replica_id, cmd_id.instance_seq)
                });
                sccs.push(component);
            }
        }

        for v in 0..n {
            if indices[v].is_none() {
                strongconnect(
                    v,
                    &ids,
                    &by_id,
                    &id_to_idx,
                    &mut index_counter,
                    &mut indices,
                    &mut lowlink,
                    &mut on_stack,
                    &mut stack,
                    &mut sccs,
                );
            }
        }

        // Tarjan emits sink SCCs (dependencies) BEFORE source SCCs (dependents)!
        let mut execution_order = Vec::with_capacity(n);
        for scc in sccs {
            execution_order.extend(scc);
        }
        execution_order
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epaxos_commits_non_conflicting_commands_in_1rtt_and_diverging_deps_on_2rtt_slow_path() {
        assert!(EpaxosReplicaEngine::new(0, 2).is_err());
        let r0 = EpaxosReplicaEngine::new(0, 5).expect("5-node WAN cluster (f=2, F=4)");
        assert_eq!(r0.fault_tolerance_f(), 2);
        assert_eq!(r0.fast_quorum_size(), 4);
        assert_eq!(r0.slow_accept_quorum_size(), 3);

        let (slot1, seq1, deps1) = r0
            .propose_command(&["tenant:eu:acct-1".to_owned()])
            .expect("propose cmd 1");
        assert_eq!(slot1, CommandInstanceId::new(0, 1));
        assert_eq!(seq1, 1);
        assert!(deps1.is_empty());

        let unanimous = vec![
            EpaxosPreAcceptReply {
                responder_id: 0,
                proposed_seq: 1,
                deps: BTreeSet::new(),
            },
            EpaxosPreAcceptReply {
                responder_id: 1,
                proposed_seq: 1,
                deps: BTreeSet::new(),
            },
            EpaxosPreAcceptReply {
                responder_id: 2,
                proposed_seq: 1,
                deps: BTreeSet::new(),
            },
            EpaxosPreAcceptReply {
                responder_id: 3,
                proposed_seq: 1,
                deps: BTreeSet::new(),
            },
        ];
        assert_eq!(
            r0.evaluate_preaccept_quorum(&unanimous),
            EpaxosPhaseOutcome::FastPathCommit {
                committed_seq: 1,
                committed_deps: BTreeSet::new(),
            }
        );

        let mut conflict_deps = BTreeSet::new();
        conflict_deps.insert(CommandInstanceId::new(2, 9));
        let diverging = vec![
            unanimous[0].clone(),
            unanimous[1].clone(),
            unanimous[2].clone(),
            EpaxosPreAcceptReply {
                responder_id: 4,
                proposed_seq: 5,
                deps: conflict_deps.clone(),
            },
        ];
        assert_eq!(
            r0.evaluate_preaccept_quorum(&diverging),
            EpaxosPhaseOutcome::SlowPathAcceptRequired {
                merged_seq: 5,
                merged_deps: conflict_deps,
            }
        );
    }

    #[test]
    fn tarjan_scc_produces_identical_deterministic_execution_order_under_mutual_conflict_cycles() {
        let a = CommandInstanceId::new(1, 1);
        let b = CommandInstanceId::new(2, 1);
        let c = CommandInstanceId::new(0, 1);

        let v_c = EpaxosCommandVertex {
            id: c,
            committed_seq: 1,
            deps: BTreeSet::new(),
        };
        let v_a = EpaxosCommandVertex {
            id: a,
            committed_seq: 3,
            deps: BTreeSet::from([b, c]),
        };
        let v_b = EpaxosCommandVertex {
            id: b,
            committed_seq: 2,
            deps: BTreeSet::from([a, c]),
        };

        let order_1 = EpaxosReplicaEngine::plan_deterministic_execution_order(&[
            v_a.clone(),
            v_b.clone(),
            v_c.clone(),
        ]);
        let order_2 = EpaxosReplicaEngine::plan_deterministic_execution_order(&[v_b, v_c, v_a]);

        assert_eq!(
            order_1, order_2,
            "all replicas must execute SCCs identically"
        );
        assert_eq!(order_1, vec![c, b, a]);
    }
}
