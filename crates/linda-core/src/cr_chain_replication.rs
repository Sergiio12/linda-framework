//! van Renesse & Schneider (OSDI 2004) & Terrace & Freedman (USENIX ATC 2009) `CRAQ`
//! — Chain Replication with Apportioned Queries.
//!
//! Writes enter at `Head`, propagate `Dirty(key, version, payload)` sequentially to `Tail`,
//! and become `Clean(key, version)` once `Tail` commits and ACKs upstream. Any replica in the
//! chain serves `Clean` reads locally in 0 network hops with linearizable consistency, querying
//! `Tail`'s latest committed version only when the target key has uncommitted `Dirty` writes.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, PoisonError};

/// Structural role of a replica inside a `CRAQ` linear chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainRole {
    SingleNode,
    Head,
    Middle,
    Tail,
}

/// Apportioned linearizable read decision on any `CRAQ` replica.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApportionedReadDecision {
    /// Key is `Clean` on this replica — serve immediately in 0 inter-node hops!
    ServeLocalClean { version: u64, value: Vec<u8> },
    /// Key has in-flight `Dirty` versions — poll `tail_node` for the highest committed version.
    QueryTailVersion {
        tail_node: String,
        dirty_versions: Vec<u64>,
    },
    /// Key does not exist on this replica.
    KeyNotFound,
}

#[derive(Clone, Debug)]
struct VersionSlot {
    value: Vec<u8>,
    clean: bool,
}

struct ChainState {
    nodes: Vec<String>,
    next_version: u64,
    keys: HashMap<String, BTreeMap<u64, VersionSlot>>,
}

/// Thread-safe `CRAQ` Chain Replication topology & local replica version state machine.
pub struct ChainReplicationTopology {
    state: Mutex<ChainState>,
}

impl ChainReplicationTopology {
    pub fn new(chain_nodes: &[String]) -> Result<Self, DomainError> {
        if chain_nodes.is_empty() || chain_nodes.len() > 64 {
            return Err(DomainError::validation(
                "craq.nodes",
                "CRAQ chain requires 1..=64 ordered replica nodes",
            ));
        }
        let mut seen = BTreeSet::new();
        let mut ordered = Vec::with_capacity(chain_nodes.len());
        for raw in chain_nodes {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(DomainError::validation(
                    "craq.node",
                    "CRAQ replica identifier cannot be empty",
                ));
            }
            if !seen.insert(trimmed.to_owned()) {
                return Err(DomainError::validation(
                    "craq.node",
                    format!("Duplicate CRAQ replica identifier `{trimmed}`"),
                ));
            }
            ordered.push(trimmed.to_owned());
        }

        Ok(Self {
            state: Mutex::new(ChainState {
                nodes: ordered,
                next_version: 0,
                keys: HashMap::new(),
            }),
        })
    }

    pub fn chain_len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .nodes
            .len()
    }

    pub fn role_of(&self, node_id: &str) -> Option<ChainRole> {
        let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let pos = guard.nodes.iter().position(|n| n == node_id.trim())?;
        if guard.nodes.len() == 1 {
            Some(ChainRole::SingleNode)
        } else if pos == 0 {
            Some(ChainRole::Head)
        } else if pos + 1 == guard.nodes.len() {
            Some(ChainRole::Tail)
        } else {
            Some(ChainRole::Middle)
        }
    }

    pub fn head_node(&self) -> String {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .nodes[0]
            .clone()
    }

    pub fn tail_node(&self) -> String {
        let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.nodes[guard.nodes.len() - 1].clone()
    }

    /// Stages a new `Dirty(key, version, value)` write along the chain (auto-clean on a 1-node chain).
    pub fn stage_dirty_write(&self, key: &str, value: Vec<u8>) -> Result<u64, DomainError> {
        let k = key.trim();
        if k.is_empty() {
            return Err(DomainError::validation(
                "craq.key",
                "CRAQ object key must be non-empty",
            ));
        }
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.next_version += 1;
        let ver = guard.next_version;
        let is_single = guard.nodes.len() == 1;
        let versions = guard.keys.entry(k.to_owned()).or_default();
        if is_single {
            versions.clear();
        }
        versions.insert(
            ver,
            VersionSlot {
                value,
                clean: is_single,
            },
        );
        Ok(ver)
    }

    /// Processes upstream commit ACK from `Tail` for `(key, version)`, marking it `Clean`
    /// and garbage-collecting all superseded versions `< version`.
    pub fn ack_tail_commit(&self, key: &str, version: u64) -> Result<bool, DomainError> {
        let k = key.trim();
        if k.is_empty() || version == 0 {
            return Err(DomainError::validation(
                "craq.ack",
                "CRAQ commit ACK requires non-empty key and version >= 1",
            ));
        }
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(versions) = guard.keys.get_mut(k) else {
            return Ok(false);
        };
        let Some(slot) = versions.get_mut(&version) else {
            return Ok(false);
        };
        slot.clean = true;
        versions.retain(|&v, _| v >= version);
        Ok(true)
    }

    /// Executes a `CRAQ` Apportioned Query on the local replica.
    pub fn apportioned_read(&self, key: &str) -> Result<ApportionedReadDecision, DomainError> {
        let k = key.trim();
        if k.is_empty() {
            return Err(DomainError::validation(
                "craq.key",
                "CRAQ object key must be non-empty",
            ));
        }
        let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(versions) = guard.keys.get(k) else {
            return Ok(ApportionedReadDecision::KeyNotFound);
        };
        if versions.is_empty() {
            return Ok(ApportionedReadDecision::KeyNotFound);
        }
        let dirty_versions: Vec<u64> = versions
            .iter()
            .filter_map(|(&v, s)| if !s.clean { Some(v) } else { None })
            .collect();
        if dirty_versions.is_empty() {
            let Some((&ver, slot)) = versions.iter().next_back() else {
                return Ok(ApportionedReadDecision::KeyNotFound);
            };
            return Ok(ApportionedReadDecision::ServeLocalClean {
                version: ver,
                value: slot.value.clone(),
            });
        }
        let tail_node = guard.nodes[guard.nodes.len() - 1].clone();
        Ok(ApportionedReadDecision::QueryTailVersion {
            tail_node,
            dirty_versions,
        })
    }

    /// Serves the exact value bound to `version` after polling `Tail` during a contended read.
    pub fn resolve_versioned_value(&self, key: &str, version: u64) -> Option<Vec<u8>> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys
            .get(key.trim())
            .and_then(|m| m.get(&version))
            .map(|s| s.value.clone())
    }

    /// Heals the `CRAQ` chain in $O(1)$ upon replica failure without leader election stalls.
    pub fn remove_failed_node(&self, node_id: &str) -> Result<bool, DomainError> {
        let target = node_id.trim();
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(pos) = guard.nodes.iter().position(|n| n == target) else {
            return Ok(false);
        };
        if guard.nodes.len() <= 1 {
            return Err(DomainError::conflict(
                "craq.last_survivor",
                "Cannot remove the last surviving CRAQ chain replica",
            ));
        }
        guard.nodes.remove(pos);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn craq_serves_clean_reads_locally_and_routes_dirty_keys_to_tail_version_probe() {
        let nodes = vec![
            "replica-head".to_owned(),
            "replica-mid".to_owned(),
            "replica-tail".to_owned(),
        ];
        let craq = ChainReplicationTopology::new(&nodes).expect("3-node CRAQ chain");
        assert_eq!(craq.role_of("replica-head"), Some(ChainRole::Head));
        assert_eq!(craq.role_of("replica-mid"), Some(ChainRole::Middle));
        assert_eq!(craq.role_of("replica-tail"), Some(ChainRole::Tail));

        let v1 = craq
            .stage_dirty_write("acct:42", b"bal=100".to_vec())
            .expect("stage v1");
        assert_eq!(v1, 1);

        assert_eq!(
            craq.apportioned_read("acct:42").expect("dirty read"),
            ApportionedReadDecision::QueryTailVersion {
                tail_node: "replica-tail".to_owned(),
                dirty_versions: vec![1],
            }
        );

        assert!(craq.ack_tail_commit("acct:42", v1).expect("tail ack v1"));
        assert_eq!(
            craq.apportioned_read("acct:42").expect("clean local read"),
            ApportionedReadDecision::ServeLocalClean {
                version: 1,
                value: b"bal=100".to_vec(),
            }
        );

        let v2 = craq
            .stage_dirty_write("acct:42", b"bal=250".to_vec())
            .expect("stage v2");
        assert_eq!(
            craq.resolve_versioned_value("acct:42", v1),
            Some(b"bal=100".to_vec())
        );
        assert!(craq.ack_tail_commit("acct:42", v2).expect("tail ack v2"));
        assert_eq!(craq.resolve_versioned_value("acct:42", v1), None);
    }

    #[test]
    fn craq_heals_failed_head_or_tail_without_election_and_guards_last_survivor() {
        let nodes = vec!["n1".to_owned(), "n2".to_owned(), "n3".to_owned()];
        let craq = ChainReplicationTopology::new(&nodes).expect("3-node CRAQ");
        assert!(craq.remove_failed_node("n1").expect("fail head n1"));
        assert_eq!(craq.head_node(), "n2");
        assert!(craq.remove_failed_node("n3").expect("fail tail n3"));
        assert_eq!(craq.role_of("n2"), Some(ChainRole::SingleNode));
        assert!(craq.remove_failed_node("n2").is_err());
    }
}
