//! Active-Active Multi-Region Conflict-Free Replicated Data Types (`linda_core::crdt_state`):
//! - [`GCounter`] & [`PnCounter`]: Grow-only and Positive-Negative convergent counters,
//! - [`LwwRegister<T>`]: Last-Writer-Wins Register with deterministic `(HlcTimestamp, replica_id)` order,
//! - [`OrSet`]: Shapiro et al. **Observed-Remove Set** (`add`-wins under concurrent `add || remove`).
//!
//! Every state merge satisfies the join-semilattice laws:
//! 1. **Commutativity**: $A \sqcup B = B \sqcup A$
//! 2. **Associativity**: $(A \sqcup B) \sqcup C = A \sqcup (B \sqcup C)$
//! 3. **Idempotence**: $A \sqcup A = A$

use crate::hlc_snowflake::HlcTimestamp;
use std::collections::{BTreeMap, BTreeSet};

/// Clean Architecture port for replicating convergent CRDT state deltas across regions.
pub trait CrdtReplicationPort: Send + Sync {
    /// Returns the local active-active region/replica identifier.
    fn replica_id(&self) -> &str;
}

/// Convergent Grow-Only Distributed Counter (`GCounter`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GCounter {
    slots: BTreeMap<String, u64>,
}

impl GCounter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn increment(&mut self, replica_id: &str, delta: u64) {
        let entry = self.slots.entry(replica_id.trim().to_owned()).or_insert(0);
        *entry = entry.saturating_add(delta);
    }

    #[must_use]
    pub fn value(&self) -> u64 {
        self.slots
            .values()
            .fold(0u64, |acc, &v| acc.saturating_add(v))
    }

    pub fn merge(&mut self, other: &Self) {
        for (rep, &val) in &other.slots {
            let entry = self.slots.entry(rep.clone()).or_insert(0);
            if val > *entry {
                *entry = val;
            }
        }
    }
}

/// Convergent Positive-Negative Distributed Counter (`PnCounter`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PnCounter {
    increments: GCounter,
    decrements: GCounter,
}

impl PnCounter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn increment(&mut self, replica_id: &str, delta: u64) {
        self.increments.increment(replica_id, delta);
    }

    pub fn decrement(&mut self, replica_id: &str, delta: u64) {
        self.decrements.increment(replica_id, delta);
    }

    #[must_use]
    pub fn value(&self) -> i128 {
        i128::from(self.increments.value()) - i128::from(self.decrements.value())
    }

    pub fn merge(&mut self, other: &Self) {
        self.increments.merge(&other.increments);
        self.decrements.merge(&other.decrements);
    }
}

/// Deterministic Last-Writer-Wins Register ordered by `(HlcTimestamp, replica_id)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LwwRegister<T: Clone + PartialEq + Eq> {
    value: T,
    timestamp: HlcTimestamp,
    replica_id: String,
}

impl<T: Clone + PartialEq + Eq> LwwRegister<T> {
    pub fn new(value: T, timestamp: HlcTimestamp, replica_id: impl Into<String>) -> Self {
        Self {
            value,
            timestamp,
            replica_id: replica_id.into(),
        }
    }

    #[must_use]
    pub fn get(&self) -> &T {
        &self.value
    }

    #[must_use]
    pub const fn timestamp(&self) -> HlcTimestamp {
        self.timestamp
    }

    /// Updates or merges a remote write if `(remote_ts, remote_replica) > (self.timestamp, self.replica_id)`.
    pub fn assign(&mut self, next_val: T, ts: HlcTimestamp, replica_id: &str) {
        if (ts, replica_id) > (self.timestamp, self.replica_id.as_str()) {
            self.value = next_val;
            self.timestamp = ts;
            self.replica_id = replica_id.to_owned();
        }
    }

    pub fn merge(&mut self, other: &Self) {
        self.assign(other.value.clone(), other.timestamp, &other.replica_id);
    }
}

/// Unique causal birth tag `(replica_id, monotonic_seq)` for [`OrSet`].
pub type OrTag = (String, u64);

/// Observed-Remove Set (`OrSet`) supporting multi-region active-active `add` and `remove`
/// with `add`-wins semantics under concurrent operations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrSet {
    replica_seq: BTreeMap<String, u64>,
    entries: BTreeMap<String, BTreeSet<OrTag>>,
    tombstones: BTreeSet<OrTag>,
}

impl OrSet {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `element` tagged with a fresh `(replica_id, seq)` dot.
    pub fn add(&mut self, replica_id: &str, element: impl Into<String>) {
        let rep = replica_id.trim().to_owned();
        let next_seq = {
            let slot = self.replica_seq.entry(rep.clone()).or_insert(0);
            *slot += 1;
            *slot
        };
        let tag = (rep, next_seq);
        self.entries.entry(element.into()).or_default().insert(tag);
    }

    /// Removes all currently observed birth tags for `element` without tombstoning unseen concurrent adds.
    pub fn remove(&mut self, element: &str) {
        if let Some(observed_tags) = self.entries.remove(element) {
            for tag in observed_tags {
                self.tombstones.insert(tag);
            }
        }
    }

    /// Commutative, associative, idempotent state merge across regions.
    pub fn merge(&mut self, other: &Self) {
        for (rep, &seq) in &other.replica_seq {
            let entry = self.replica_seq.entry(rep.clone()).or_insert(0);
            if seq > *entry {
                *entry = seq;
            }
        }
        for dead in &other.tombstones {
            self.tombstones.insert(dead.clone());
        }
        for (elem, tags) in &other.entries {
            let dst = self.entries.entry(elem.clone()).or_default();
            for tag in tags {
                if !self.tombstones.contains(tag) {
                    dst.insert(tag.clone());
                }
            }
        }
        let dead_ref = &self.tombstones;
        self.entries.retain(|_, tags| {
            tags.retain(|t| !dead_ref.contains(t));
            !tags.is_empty()
        });
    }

    #[must_use]
    pub fn contains(&self, element: &str) -> bool {
        self.entries.get(element).is_some_and(|s| !s.is_empty())
    }

    #[must_use]
    pub fn elements(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pn_counter_and_lww_register_satisfy_commutative_associative_idempotent_lattice_laws() {
        let mut eu = PnCounter::new();
        let mut us = PnCounter::new();
        let mut ap = PnCounter::new();

        eu.increment("eu-west", 100);
        eu.decrement("eu-west", 15);
        us.increment("us-east", 50);
        ap.decrement("ap-south", 10);

        let mut left = eu.clone();
        left.merge(&us);
        left.merge(&ap);

        let mut right = ap.clone();
        right.merge(&eu);
        right.merge(&us);
        // Idempotence
        right.merge(&eu);

        assert_eq!(left, right);
        assert_eq!(left.value(), 125);

        let t1 = HlcTimestamp {
            wall_ms: 1_000,
            logical: 0,
            node_id: 1,
        };
        let mut reg_a = LwwRegister::new("v1-eu", t1, "region-eu");
        let reg_b = LwwRegister::new("v1-us", t1, "region-us");
        reg_a.merge(&reg_b);
        assert_eq!(reg_a.get(), &"v1-us");
    }

    #[test]
    fn orset_preserves_concurrent_add_over_remove_across_active_active_regions() {
        let mut region_a = OrSet::new();
        region_a.add("eu", "sku-laptop");
        region_a.add("eu", "sku-mouse");

        // Replicate initial cart to Region B
        let mut region_b = region_a.clone();

        // Concurrent divergence:
        // - Region A removes "sku-laptop" (observes tag ("eu", 1))
        // - Concurrently, Region B re-adds "sku-laptop" (mints fresh tag ("us", 1)) and removes "sku-mouse"
        region_a.remove("sku-laptop");
        region_b.add("us", "sku-laptop");
        region_b.remove("sku-mouse");

        let mut merged_ab = region_a.clone();
        merged_ab.merge(&region_b);

        let mut merged_ba = region_b.clone();
        merged_ba.merge(&region_a);
        merged_ba.merge(&region_a); // idempotence

        assert_eq!(merged_ab.elements(), merged_ba.elements());
        assert!(
            merged_ab.contains("sku-laptop"),
            "concurrent add in Region B must survive Region A remove"
        );
        assert!(!merged_ab.contains("sku-mouse"));
    }
}
