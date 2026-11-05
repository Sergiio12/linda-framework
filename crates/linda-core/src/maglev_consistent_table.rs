//! Eisenbud et al. (Google NSDI 2016) `Maglev` $O(1)$ Permutation Lookup Table Load Balancer.
//!
//! Populates a prime-sized table $M$ via per-backend coprime linear permutations
//! $\text{entry}[i][j] = (\text{offset}_i + j \cdot \text{skip}_i) \bmod M$, delivering single
//! cache-line $O(1)$ flow routing, `<= 1/M` load skew, and minimal disruption on backend drain/restore.

use crate::architecture::DomainError;
use std::collections::BTreeSet;
use std::sync::{PoisonError, RwLock};

/// Default prime lookup table size (`65,537` — Fermat prime $F_4 = 2^{16} + 1$).
pub const DEFAULT_MAGLEV_PRIME_M: usize = 65_537;

/// Immutable Google `Maglev` $O(1)$ permutation routing table.
#[derive(Clone, Debug)]
pub struct MaglevLookupTable {
    table_size: usize,
    backends: Vec<String>,
    slots: Vec<u16>,
}

impl MaglevLookupTable {
    /// Builds a `Maglev` lookup table of prime size `table_size` (`>= 17`) across `backends`.
    pub fn build(table_size: usize, backends: &[String]) -> Result<Self, DomainError> {
        if !(17..=1_048_583).contains(&table_size) || !is_prime(table_size) {
            return Err(DomainError::validation(
                "maglev.table_size",
                "Maglev table_size M must be a prime integer in 17..=1048583 (e.g. 65537)",
            ));
        }
        let mut unique = BTreeSet::new();
        for b in backends {
            let trimmed = b.trim();
            if trimmed.is_empty() {
                return Err(DomainError::validation(
                    "maglev.backends",
                    "Backend endpoint identifier must be non-empty",
                ));
            }
            unique.insert(trimmed.to_owned());
        }
        let sorted_backends: Vec<String> = unique.into_iter().collect();
        let n = sorted_backends.len();
        if n == 0 || n >= table_size || n > usize::from(u16::MAX - 1) {
            return Err(DomainError::validation(
                "maglev.backends",
                "Active Maglev backend count must be in 1..<table_size",
            ));
        }

        // Precompute (offset_i, skip_i) coprime parameters per backend (NSDI 2016 §3.4 Eq. 1)
        let mut offsets = Vec::with_capacity(n);
        let mut skips = Vec::with_capacity(n);
        for b in &sorted_backends {
            let h1 = mix64_seeded(b.as_bytes(), 0x9E37_79B9_7F4A_7C15) as usize;
            let h2 = mix64_seeded(b.as_bytes(), 0xBF58_476D_1CE4_E5B9) as usize;
            offsets.push(h1 % table_size);
            skips.push((h2 % (table_size - 1)) + 1);
        }

        let mut next = vec![0_usize; n];
        let mut slots = vec![u16::MAX; table_size];
        let mut populated = 0_usize;

        while populated < table_size {
            for i in 0..n {
                let mut c = (offsets[i] + next[i] * skips[i]) % table_size;
                while slots[c] != u16::MAX {
                    next[i] += 1;
                    c = (offsets[i] + next[i] * skips[i]) % table_size;
                }
                slots[c] = i as u16;
                next[i] += 1;
                populated += 1;
                if populated == table_size {
                    break;
                }
            }
        }

        Ok(Self {
            table_size,
            backends: sorted_backends,
            slots,
        })
    }

    pub const fn table_size(&self) -> usize {
        self.table_size
    }

    pub fn backend_count(&self) -> usize {
        self.backends.len()
    }

    /// Routes `flow_key` in $O(1)$ via a single prime-modulo array lookup.
    pub fn lookup(&self, flow_key: &[u8]) -> &str {
        let h = mix64_seeded(flow_key, 0x94D0_49BB_1331_11EB) as usize;
        let idx = self.slots[h % self.table_size] as usize;
        &self.backends[idx]
    }
}

struct RouterState {
    all_backends: BTreeSet<String>,
    drained_backends: BTreeSet<String>,
    table: MaglevLookupTable,
}

/// Thread-safe `Maglev` router supporting zero-downtime `drain_backend` & `restore_backend` rebuilds.
pub struct ConcurrentMaglevRouter {
    table_size: usize,
    state: RwLock<RouterState>,
}

impl ConcurrentMaglevRouter {
    pub fn new(table_size: usize, backends: &[String]) -> Result<Self, DomainError> {
        let table = MaglevLookupTable::build(table_size, backends)?;
        let all_backends: BTreeSet<String> = backends.iter().map(|b| b.trim().to_owned()).collect();
        Ok(Self {
            table_size,
            state: RwLock::new(RouterState {
                all_backends,
                drained_backends: BTreeSet::new(),
                table,
            }),
        })
    }

    pub const fn table_size(&self) -> usize {
        self.table_size
    }

    pub fn active_backend_count(&self) -> usize {
        self.state
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .table
            .backend_count()
    }

    pub fn lookup(&self, flow_key: &[u8]) -> String {
        self.state
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .table
            .lookup(flow_key)
            .to_owned()
    }

    /// Drains `backend` from the active `Maglev` permutation ring while keeping >= 1 healthy node.
    pub fn drain_backend(&self, backend: &str) -> Result<bool, DomainError> {
        let target = backend.trim();
        let mut guard = self.state.write().unwrap_or_else(PoisonError::into_inner);
        if !guard.all_backends.contains(target) || guard.drained_backends.contains(target) {
            return Ok(false);
        }
        let active: Vec<String> = guard
            .all_backends
            .iter()
            .filter(|b| b.as_str() != target && !guard.drained_backends.contains(*b))
            .cloned()
            .collect();
        if active.is_empty() {
            return Err(DomainError::conflict(
                "maglev.drain",
                "Cannot drain the last remaining healthy Maglev backend",
            ));
        }
        let rebuilt = MaglevLookupTable::build(self.table_size, &active)?;
        guard.drained_backends.insert(target.to_owned());
        guard.table = rebuilt;
        Ok(true)
    }

    /// Restores a previously drained `backend` (or registers a new node) and rebuilds the ring.
    pub fn restore_backend(&self, backend: &str) -> Result<bool, DomainError> {
        let target = backend.trim();
        if target.is_empty() {
            return Err(DomainError::validation(
                "maglev.backend",
                "Backend identifier cannot be empty",
            ));
        }
        let mut guard = self.state.write().unwrap_or_else(PoisonError::into_inner);
        let was_drained = guard.drained_backends.remove(target);
        let is_new = guard.all_backends.insert(target.to_owned());
        if !was_drained && !is_new {
            return Ok(false);
        }
        let active: Vec<String> = guard
            .all_backends
            .iter()
            .filter(|b| !guard.drained_backends.contains(*b))
            .cloned()
            .collect();
        guard.table = MaglevLookupTable::build(self.table_size, &active)?;
        Ok(true)
    }
}

fn is_prime(n: usize) -> bool {
    if n < 2 {
        return false;
    }
    if n == 2 || n == 3 {
        return true;
    }
    if n.is_multiple_of(2) || n.is_multiple_of(3) {
        return false;
    }
    let mut d = 5_usize;
    while d.saturating_mul(d) <= n {
        if n.is_multiple_of(d) || n.is_multiple_of(d + 2) {
            return false;
        }
        d += 6;
    }
    true
}

fn mix64_seeded(bytes: &[u8], seed: u64) -> u64 {
    let mut h = seed ^ 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn maglev_populates_prime_table_with_uniform_balance_and_minimal_churn_disruption() {
        let backends: Vec<String> = (0..4).map(|i| format!("10.0.0.{}:8080", i + 1)).collect();
        let table = MaglevLookupTable::build(997, &backends).expect("prime M=997 Maglev table");
        assert_eq!(table.table_size(), 997);
        assert_eq!(table.backend_count(), 4);

        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for flow_id in 0..4_000_u32 {
            let key = format!("flow:{flow_id}");
            let chosen = table.lookup(key.as_bytes()).to_owned();
            *counts.entry(chosen).or_insert(0) += 1;
        }
        assert_eq!(counts.len(), 4);
        for (b, &c) in &counts {
            assert!(
                (850..=1_150).contains(&c),
                "backend {b} received skewed share {c}"
            );
        }

        // Remove 1 of 4 backends: >= 85% of surviving flows stay pinned to the exact same backend!
        let reduced = backends[..3].to_vec();
        let table_after = MaglevLookupTable::build(997, &reduced).expect("rebuild 3 backends");
        let mut preserved = 0usize;
        let mut surviving_total = 0usize;
        for flow_id in 0..4_000_u32 {
            let key = format!("flow:{flow_id}");
            let before = table.lookup(key.as_bytes());
            if before != "10.0.0.4:8080" {
                surviving_total += 1;
                if table_after.lookup(key.as_bytes()) == before {
                    preserved += 1;
                }
            }
        }
        let ratio = preserved as f64 / surviving_total as f64;
        assert!(
            ratio >= 0.85,
            "Maglev minimal disruption violated: preserved ratio {ratio:.3}"
        );
    }

    #[test]
    fn concurrent_maglev_router_drains_restores_and_rejects_composite_table_size() {
        let backends = vec![
            "node-a".to_owned(),
            "node-b".to_owned(),
            "node-c".to_owned(),
        ];
        // Composite M=1000 must fail prime validation
        assert!(ConcurrentMaglevRouter::new(1_000, &backends).is_err());

        let router =
            ConcurrentMaglevRouter::new(257, &backends).expect("prime M=257 concurrent Maglev");
        assert_eq!(router.active_backend_count(), 3);
        assert!(router.drain_backend("node-b").expect("drain node-b"));
        assert_eq!(router.active_backend_count(), 2);
        for i in 0..200_u32 {
            assert_ne!(router.lookup(format!("req:{i}").as_bytes()), "node-b");
        }
        assert!(router.restore_backend("node-b").expect("restore node-b"));
        assert_eq!(router.active_backend_count(), 3);
    }
}
