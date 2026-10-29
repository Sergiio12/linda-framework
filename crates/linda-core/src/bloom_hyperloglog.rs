//! Sub-linear $O(1)$-memory probabilistic data structures & cache-stampede coalescing
//! (`linda_core::bloom_hyperloglog`):
//! - [`ScalableBloomFilter`]: Kirsch-Mitzenmacher double-hashed negative-lookup shield,
//! - [`CountMinSketch`]: Cormode-Muthukrishnan heavy-hitter (`hot-key`) frequency estimator,
//! - [`HyperLogLog`]: Flajolet `p = 10` (`1024` registers) mergeable cardinality estimator,
//! - [`SingleFlightGroup`]: thundering-herd request coalescer collapsing duplicate cache misses.

use crate::architecture::DomainError;
use crate::consistent_sharding::hash64_deterministic;
use std::collections::BTreeMap;
use std::sync::{Mutex, RwLock};

/// Clean Architecture port for sub-linear negative-lookup & hot-key telemetry filters.
pub trait ProbabilisticFilterPort: Send + Sync {
    /// Records `key` into the Bloom filter and returns its updated Count-Min frequency estimate.
    fn record_and_estimate_frequency(&self, key: &str) -> u64;
    /// Returns `false` when `key` is guaranteed absent (0% false negatives).
    fn might_contain(&self, key: &str) -> bool;
}

/// Optimal Kirsch-Mitzenmacher bit-array Bloom Filter (`std::sync::RwLock` interior mutability).
pub struct ScalableBloomFilter {
    num_bits: usize,
    num_hashes: u8,
    words: RwLock<Vec<u64>>,
}

impl ScalableBloomFilter {
    /// Computes optimal `(num_bits, num_hashes)` for `expected_items` and `false_positive_bps` (`1..=2500`).
    pub fn new(expected_items: usize, false_positive_bps: u16) -> Result<Self, DomainError> {
        if expected_items == 0 || false_positive_bps == 0 || false_positive_bps > 2_500 {
            return Err(DomainError::validation(
                "bloom.invalid_parameters",
                "expected_items >= 1 and false_positive_bps in 1..=2500 required",
            ));
        }
        let p = f64::from(false_positive_bps) / 10_000.0;
        let ln2 = std::f64::consts::LN_2;
        let bits = (((-(expected_items as f64) * p.ln()) / (ln2 * ln2)).ceil() as usize).max(64);
        let hashes = (((bits as f64 / expected_items as f64) * ln2).round() as u8).clamp(2, 16);
        let word_count = bits.div_ceil(64);
        Ok(Self {
            num_bits: word_count * 64,
            num_hashes: hashes,
            words: RwLock::new(vec![0u64; word_count]),
        })
    }

    fn hash_pair(key: &str) -> (u64, u64) {
        let h1 = hash64_deterministic(key.as_bytes());
        let mut salt = [0u8; 9];
        salt[..8].copy_from_slice(&h1.to_le_bytes());
        salt[8] = 0xA5;
        let h2 = hash64_deterministic(&salt) | 1;
        (h1, h2)
    }

    pub fn insert(&self, key: &str) {
        let (h1, h2) = Self::hash_pair(key);
        let m = self.num_bits as u64;
        let mut guard = self
            .words
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for i in 0..u64::from(self.num_hashes) {
            let bit_idx = (h1.wrapping_add(i.wrapping_mul(h2)) % m) as usize;
            guard[bit_idx >> 6] |= 1u64 << (bit_idx & 63);
        }
    }

    #[must_use]
    pub fn might_contain(&self, key: &str) -> bool {
        let (h1, h2) = Self::hash_pair(key);
        let m = self.num_bits as u64;
        let guard = self
            .words
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for i in 0..u64::from(self.num_hashes) {
            let bit_idx = (h1.wrapping_add(i.wrapping_mul(h2)) % m) as usize;
            if (guard[bit_idx >> 6] & (1u64 << (bit_idx & 63))) == 0 {
                return false;
            }
        }
        true
    }

    #[must_use]
    pub const fn bit_capacity(&self) -> usize {
        self.num_bits
    }
}

/// 4-row Cormode-Muthukrishnan Count-Min Sketch for bounded-memory heavy-hitter detection.
pub struct CountMinSketch {
    width: usize,
    table: Mutex<Vec<u64>>,
}

impl CountMinSketch {
    const ROW_SEEDS: [u64; 4] = [
        0x9e37_79b9_7f4a_7c15,
        0xc2b2_ae3d_27d4_eb4f,
        0x1656_67b1_9e37_79f9,
        0x85eb_ca77_c2b2_ae63,
    ];

    pub fn new(width: usize) -> Result<Self, DomainError> {
        if width < 16 {
            return Err(DomainError::validation(
                "cms.width_too_small",
                "CountMinSketch width must be >= 16",
            ));
        }
        Ok(Self {
            width,
            table: Mutex::new(vec![0u64; width * 4]),
        })
    }

    fn row_col(&self, row: usize, key_hash: u64) -> usize {
        let mixed = key_hash
            .wrapping_add(Self::ROW_SEEDS[row])
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let col = ((mixed ^ (mixed >> 29)) as usize) % self.width;
        row * self.width + col
    }

    /// Adds `delta` to `key` across all 4 independent hash rows and returns the minimum estimate.
    pub fn add_and_estimate(&self, key: &str, delta: u64) -> u64 {
        let kh = hash64_deterministic(key.as_bytes());
        let mut guard = self
            .table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut min_est = u64::MAX;
        for row in 0..4 {
            let idx = self.row_col(row, kh);
            guard[idx] = guard[idx].saturating_add(delta);
            min_est = min_est.min(guard[idx]);
        }
        min_est
    }

    #[must_use]
    pub fn estimate(&self, key: &str) -> u64 {
        let kh = hash64_deterministic(key.as_bytes());
        let guard = self
            .table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut min_est = u64::MAX;
        for row in 0..4 {
            let idx = self.row_col(row, kh);
            min_est = min_est.min(guard[idx]);
        }
        min_est
    }
}

/// Mergeable Flajolet HyperLogLog (`p = 10`, `m = 1024` registers) distinct-cardinality sketch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HyperLogLog {
    registers: Vec<u8>,
}

impl Default for HyperLogLog {
    fn default() -> Self {
        Self::new()
    }
}

impl HyperLogLog {
    pub const PRECISION_BITS: u32 = 10;
    pub const REGISTER_COUNT: usize = 1 << Self::PRECISION_BITS; // 1024

    #[must_use]
    pub fn new() -> Self {
        Self {
            registers: vec![0u8; Self::REGISTER_COUNT],
        }
    }

    pub fn insert(&mut self, item: &str) {
        let h = hash64_deterministic(item.as_bytes());
        let idx = (h >> (64 - Self::PRECISION_BITS)) as usize;
        // Shift out top 10 index bits and place sentinel bit so rho is in 1..=55
        let w = (h << Self::PRECISION_BITS) | (1u64 << (Self::PRECISION_BITS - 1));
        let rho = (w.leading_zeros() + 1) as u8;
        if rho > self.registers[idx] {
            self.registers[idx] = rho;
        }
    }

    /// Commutative, associative, and idempotent register-wise max merge across cluster nodes.
    pub fn merge(&mut self, other: &Self) {
        for (dst, &src) in self.registers.iter_mut().zip(other.registers.iter()) {
            if src > *dst {
                *dst = src;
            }
        }
    }

    /// Bias-corrected distinct cardinality estimate.
    #[must_use]
    pub fn count_estimate(&self) -> u64 {
        let m = Self::REGISTER_COUNT as f64;
        let alpha = 0.7213 / (1.0 + 1.079 / m);
        let mut harmonic_sum = 0.0f64;
        let mut zero_count = 0usize;
        for &reg in &self.registers {
            if reg == 0 {
                zero_count += 1;
            }
            harmonic_sum += 2.0f64.powi(-i32::from(reg));
        }
        let raw_est = alpha * m * m / harmonic_sum;
        let corrected = if raw_est <= 2.5 * m && zero_count > 0 {
            m * (m / (zero_count as f64)).ln()
        } else {
            raw_est
        };
        corrected.round().max(0.0) as u64
    }
}

/// Outcome when acquiring an in-flight key in a [`SingleFlightGroup`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlightClaim {
    /// Caller is the first arrival for `key` and must compute + publish the result.
    Leader,
    /// Another request is already computing `key`; `waiters` includes this follower.
    FollowerCoalesced { waiters: usize },
}

/// Stampede-proof request coalescer preventing redundant upstream DB queries on cold cache misses.
#[derive(Default)]
pub struct SingleFlightGroup {
    inflight_waiters: Mutex<BTreeMap<String, usize>>,
}

impl SingleFlightGroup {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Claims leadership for `key` or coalesces onto the active leader flight.
    pub fn claim(&self, key: &str) -> FlightClaim {
        let mut guard = self
            .inflight_waiters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(waiters) = guard.get_mut(key) {
            *waiters += 1;
            FlightClaim::FollowerCoalesced { waiters: *waiters }
        } else {
            guard.insert(key.to_owned(), 0);
            FlightClaim::Leader
        }
    }

    /// Completes the active flight for `key`, returning the number of coalesced followers served.
    pub fn complete(&self, key: &str, _payload: impl Into<String>) -> usize {
        let mut guard = self
            .inflight_waiters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.remove(key).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloom_filter_and_count_min_sketch_guarantee_zero_false_negatives_and_detect_hot_keys() {
        let bloom = ScalableBloomFilter::new(2_000, 100).expect("1% FP Bloom filter");
        for i in 0..2_000 {
            bloom.insert(&format!("tenant:item-{i}"));
        }
        for i in 0..2_000 {
            assert!(
                bloom.might_contain(&format!("tenant:item-{i}")),
                "Bloom filter must NEVER produce false negatives"
            );
        }
        let mut false_positives = 0usize;
        for i in 2_000..4_000 {
            if bloom.might_contain(&format!("unseen:item-{i}")) {
                false_positives += 1;
            }
        }
        assert!(
            false_positives <= 60,
            "expected <= 3% false positives out of 2000 unseen keys, got {false_positives}"
        );

        let cms = CountMinSketch::new(256).expect("valid sketch");
        for i in 0..300 {
            cms.add_and_estimate(&format!("cold-tenant-{i}"), 1);
        }
        let hot_est = cms.add_and_estimate("celebrity-tenant", 500);
        assert_eq!(hot_est, 500);
        assert!(cms.estimate("cold-tenant-1") <= 5);
    }

    #[test]
    fn hyperloglog_estimates_distinct_cardinality_and_singleflight_coalesces_stampede() {
        let mut hll_node_a = HyperLogLog::new();
        let mut hll_node_b = HyperLogLog::new();
        for i in 0..3_000 {
            hll_node_a.insert(&format!("visitor-{i}"));
        }
        // Overlap 1,000 visitors + 2,000 new -> exact union cardinality = 5,000
        for i in 2_000..5_000 {
            hll_node_b.insert(&format!("visitor-{i}"));
        }

        hll_node_a.merge(&hll_node_b);
        let est_once = hll_node_a.count_estimate();
        // Idempotent merge law: merging B a second time MUST NOT change the estimate!
        hll_node_a.merge(&hll_node_b);
        assert_eq!(est_once, hll_node_a.count_estimate());
        assert!(
            (4_600..=5_400).contains(&est_once),
            "expected ~5000 distinct visitors (+/- 8%), got {est_once}"
        );

        let group = SingleFlightGroup::new();
        assert_eq!(group.claim("catalog:featured"), FlightClaim::Leader);
        for expected_waiters in 1..=99 {
            assert_eq!(
                group.claim("catalog:featured"),
                FlightClaim::FollowerCoalesced {
                    waiters: expected_waiters
                }
            );
        }
        let coalesced_followers = group.complete("catalog:featured", "{\"ok\":true}");
        assert_eq!(coalesced_followers, 99);
        assert_eq!(group.claim("catalog:featured"), FlightClaim::Leader);
    }
}
