//! Graf & Lemire (ACM JEA 2020) Static 8-bit/16-bit Xor Filter (`XorFilter8`, `XorFilter16`).
//!
//! Constructs a compact, immutable approximate membership table by peeling a
//! random 3-uniform hypergraph over `floor(1.23 * N) + 32` slots segmented into
//! three equal partitions. Achieves ~`9.84 bits/key` (`XorFilter8`, `~0.39%` FP)
//! or ~`19.68 bits/key` (`XorFilter16`, `~0.0015%` FP) with strictly 3 cache-friendly
//! array reads (`table[h0] ^ table[h1] ^ table[h2] == fp`) and zero dynamic branches.

use crate::architecture::DomainError;
use std::collections::BTreeSet;

/// Maximum seed retries during 3-hypergraph peeling before reporting an unlikely cycle.
pub const MAX_XOR_PEELING_ATTEMPTS: usize = 64;

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn keyed_hash64(key: &[u8], seed: u64) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325_u64 ^ seed;
    for &b in key {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    splitmix64(h)
}

#[inline]
fn fastrange32(word: u32, p: u32) -> usize {
    ((u64::from(word) * u64::from(p)) >> 32) as usize
}

#[inline]
fn partitioned_indices(hash: u64, block_length: usize) -> (usize, usize, usize) {
    let bl = block_length as u32;
    let r0 = hash as u32;
    let r1 = hash.rotate_left(21) as u32;
    let r2 = hash.rotate_left(42) as u32;
    let h0 = fastrange32(r0, bl);
    let h1 = block_length + fastrange32(r1, bl);
    let h2 = (2 * block_length) + fastrange32(r2, bl);
    (h0, h1, h2)
}

#[inline]
const fn fingerprint8(hash: u64) -> u8 {
    (hash ^ (hash >> 32)) as u8
}

#[inline]
const fn fingerprint16(hash: u64) -> u16 {
    (hash ^ (hash >> 32)) as u16
}

struct PeeledHypergraph {
    seed: u64,
    block_length: usize,
    key_count: usize,
    stack: Vec<(u64, usize)>,
}

/// Peels a 3-uniform hypergraph in `O(N)` time.
fn peel_hypergraph<K: AsRef<[u8]>>(keys: &[K]) -> Result<PeeledHypergraph, DomainError> {
    let mut distinct: BTreeSet<&[u8]> = BTreeSet::new();
    for k in keys {
        distinct.insert(k.as_ref());
    }
    let n = distinct.len();
    if n == 0 {
        return Ok(PeeledHypergraph {
            seed: 0x517C_C1B7_2722_0A95,
            block_length: 1,
            key_count: 0,
            stack: Vec::new(),
        });
    }

    let raw_cap = 32 + (123 * n).div_ceil(100);
    let block_length = (raw_cap / 3).max(1);
    let capacity = block_length * 3;
    if block_length > u32::MAX as usize {
        return Err(DomainError::validation(
            "xor_filter_too_large",
            "XorFilter block length exceeds 32-bit fast-range bound",
        ));
    }

    let mut base_seed = 0x7A4F_9C13_E2D1_88B5_u64;
    let mut hashes = Vec::with_capacity(n);
    let mut t2count = vec![0_u32; capacity];
    let mut t2hash = vec![0_u64; capacity];
    let mut queue = Vec::with_capacity(capacity);
    let mut stack = Vec::with_capacity(n);

    for _ in 0..MAX_XOR_PEELING_ATTEMPTS {
        base_seed = splitmix64(base_seed);
        hashes.clear();
        for &k in &distinct {
            hashes.push(keyed_hash64(k, base_seed));
        }

        // Check for unlikely 64-bit hash collision among distinct keys
        let mut sorted_check = hashes.clone();
        sorted_check.sort_unstable();
        sorted_check.dedup();
        if sorted_check.len() != n {
            continue;
        }

        t2count.fill(0);
        t2hash.fill(0);
        queue.clear();
        stack.clear();

        for &h in &hashes {
            let (h0, h1, h2) = partitioned_indices(h, block_length);
            t2count[h0] += 1;
            t2hash[h0] ^= h;
            t2count[h1] += 1;
            t2hash[h1] ^= h;
            t2count[h2] += 1;
            t2hash[h2] ^= h;
        }

        for (idx, &cnt) in t2count.iter().enumerate() {
            if cnt == 1 {
                queue.push(idx);
            }
        }

        while let Some(v) = queue.pop() {
            if t2count[v] == 1 {
                let h = t2hash[v];
                stack.push((h, v));
                let (h0, h1, h2) = partitioned_indices(h, block_length);
                for u in [h0, h1, h2] {
                    t2count[u] -= 1;
                    t2hash[u] ^= h;
                    if t2count[u] == 1 {
                        queue.push(u);
                    }
                }
            }
        }

        if stack.len() == n {
            return Ok(PeeledHypergraph {
                seed: base_seed,
                block_length,
                key_count: n,
                stack,
            });
        }
    }

    Err(DomainError::conflict(
        "xor_peeling_exhausted",
        "3-uniform hypergraph peeling failed to converge within 64 seeds",
    ))
}

/// Static 8-bit fingerprint Xor Filter (~`0.3906%` false-positive rate, ~`9.84` bits/key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XorFilter8 {
    seed: u64,
    block_length: usize,
    fingerprints: Vec<u8>,
    key_count: usize,
}

impl XorFilter8 {
    /// Builds an immutable `XorFilter8` from arbitrary byte keys (deduplicating automatically).
    pub fn build<K: AsRef<[u8]>>(keys: &[K]) -> Result<Self, DomainError> {
        let peeled = peel_hypergraph(keys)?;
        let mut fingerprints = vec![0_u8; peeled.block_length * 3];
        for (h, pivot) in peeled.stack.into_iter().rev() {
            let (h0, h1, h2) = partitioned_indices(h, peeled.block_length);
            let fp = fingerprint8(h);
            fingerprints[pivot] = fp ^ fingerprints[h0] ^ fingerprints[h1] ^ fingerprints[h2];
        }
        Ok(Self {
            seed: peeled.seed,
            block_length: peeled.block_length,
            fingerprints,
            key_count: peeled.key_count,
        })
    }

    /// Queries membership in `O(1)` using 3 partitioned lookups: `false` guarantees absence.
    pub fn may_contain(&self, key: &[u8]) -> bool {
        if self.key_count == 0 {
            return false;
        }
        let h = keyed_hash64(key, self.seed);
        let (h0, h1, h2) = partitioned_indices(h, self.block_length);
        let expected = fingerprint8(h);
        (self.fingerprints[h0] ^ self.fingerprints[h1] ^ self.fingerprints[h2]) == expected
    }

    /// Number of distinct keys indexed when the filter was constructed.
    pub const fn key_count(&self) -> usize {
        self.key_count
    }

    /// Total memory footprint of the fingerprint array in bytes.
    pub fn size_bytes(&self) -> usize {
        self.fingerprints.len()
    }

    /// Bits per distinct key (`8.0 * fingerprints.len() / key_count`).
    pub fn bits_per_key(&self) -> f64 {
        if self.key_count == 0 {
            0.0
        } else {
            (self.fingerprints.len() as f64 * 8.0) / (self.key_count as f64)
        }
    }

    /// Deterministic SplitMix64 seed that succeeded during 3-hypergraph peeling.
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Partition block length (`fingerprints.len() / 3`).
    pub const fn block_length(&self) -> usize {
        self.block_length
    }
}

/// Static 16-bit fingerprint Xor Filter (~`0.0015%` false-positive rate, ~`19.68` bits/key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XorFilter16 {
    seed: u64,
    block_length: usize,
    fingerprints: Vec<u16>,
    key_count: usize,
}

impl XorFilter16 {
    /// Builds an immutable `XorFilter16` from arbitrary byte keys (deduplicating automatically).
    pub fn build<K: AsRef<[u8]>>(keys: &[K]) -> Result<Self, DomainError> {
        let peeled = peel_hypergraph(keys)?;
        let mut fingerprints = vec![0_u16; peeled.block_length * 3];
        for (h, pivot) in peeled.stack.into_iter().rev() {
            let (h0, h1, h2) = partitioned_indices(h, peeled.block_length);
            let fp = fingerprint16(h);
            fingerprints[pivot] = fp ^ fingerprints[h0] ^ fingerprints[h1] ^ fingerprints[h2];
        }
        Ok(Self {
            seed: peeled.seed,
            block_length: peeled.block_length,
            fingerprints,
            key_count: peeled.key_count,
        })
    }

    /// Queries membership in `O(1)` using 3 partitioned `u16` lookups.
    pub fn may_contain(&self, key: &[u8]) -> bool {
        if self.key_count == 0 {
            return false;
        }
        let h = keyed_hash64(key, self.seed);
        let (h0, h1, h2) = partitioned_indices(h, self.block_length);
        let expected = fingerprint16(h);
        (self.fingerprints[h0] ^ self.fingerprints[h1] ^ self.fingerprints[h2]) == expected
    }

    /// Number of distinct keys indexed.
    pub const fn key_count(&self) -> usize {
        self.key_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xor_filter8_guarantees_zero_false_negatives_and_bounded_false_positives() {
        let keys: Vec<String> = (0..2_000).map(|i| format!("sstable:key:{i:06}")).collect();
        let filter = XorFilter8::build(&keys).expect("3-hypergraph peeling should succeed");
        assert_eq!(filter.key_count(), 2_000);
        assert!(filter.bits_per_key() < 10.5);

        // Zero false negatives across all 2,000 inserted keys
        for k in &keys {
            assert!(filter.may_contain(k.as_bytes()), "missing key {k}");
        }

        // Empirical false-positive rate around ~1/256 (~0.39%), strictly < 1.2% on 10,000 probes
        let mut false_positives = 0usize;
        for i in 10_000..20_000 {
            let probe = format!("sstable:absent:{i:06}");
            if filter.may_contain(probe.as_bytes()) {
                false_positives += 1;
            }
        }
        assert!(
            false_positives < 120,
            "unexpectedly high FP count: {false_positives}/10000"
        );
    }

    #[test]
    fn xor_filter16_deduplicates_inputs_handles_empty_set_and_achieves_ultra_low_fp() {
        let empty: Vec<&[u8]> = Vec::new();
        let empty_filter = XorFilter16::build(&empty).expect("empty XorFilter16");
        assert_eq!(empty_filter.key_count(), 0);
        assert!(!empty_filter.may_contain(b"any-key"));

        let mut dup_keys: Vec<String> = (0..500).map(|i| format!("tenant:doc:{i}")).collect();
        dup_keys.extend((0..250).map(|i| format!("tenant:doc:{i}"))); // duplicates
        let filter16 = XorFilter16::build(&dup_keys).expect("XorFilter16 build with duplicates");
        assert_eq!(filter16.key_count(), 500);
        for i in 0..500 {
            assert!(filter16.may_contain(format!("tenant:doc:{i}").as_bytes()));
        }

        let mut fp16 = 0usize;
        for i in 5_000..15_000 {
            if filter16.may_contain(format!("tenant:other:{i}").as_bytes()) {
                fp16 += 1;
            }
        }
        assert!(fp16 <= 3, "expected ~0.15 FPs out of 10k, got {fp16}");
    }
}
