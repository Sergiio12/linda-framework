//! Zhang, Lim, Leis, Andersen, Pavlo & Shenker (SIGMOD 2018) `SuRF` — Succinct Range Filter.
//!
//! Builds an immutable Fast Succinct Trie (`FST`) prefix-truncated table with `SuRF-Real`
//! suffix bits (`0..=16`) over sorted keys, answering both point queries (`may_contain_point`)
//! and arbitrary closed byte-lexicographic range queries (`may_contain_range(low, high)`)
//! in $O(\log N)$ with **zero false negatives**.

use crate::architecture::DomainError;
use std::cmp::Ordering;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
struct SurfLeafEntry {
    prefix: Vec<u8>,
    exact_len: bool,
    real_suffix: u16,
}

/// Succinct Range Filter (`SuRF-Real`) over sorted byte keys.
#[derive(Clone, Debug)]
pub struct SuccinctRangeFilter {
    entries: Vec<SurfLeafEntry>,
    louds_bitmap: Vec<u64>,
    suffix_bits: u8,
}

impl SuccinctRangeFilter {
    /// Builds an immutable `SuRF` filter from `keys` with `suffix_bits` (`0..=16`) real-key suffix bits per leaf.
    pub fn build<K: AsRef<[u8]>>(keys: &[K], suffix_bits: u8) -> Result<Self, DomainError> {
        if suffix_bits > 16 {
            return Err(DomainError::validation(
                "surf.suffix_bits",
                "SuRF real suffix_bits must be in 0..=16",
            ));
        }

        let mut sorted_unique = BTreeSet::new();
        for k in keys {
            let slice = k.as_ref();
            if slice.is_empty() {
                return Err(DomainError::validation(
                    "surf.key",
                    "SuRF keys must be non-empty byte slices",
                ));
            }
            sorted_unique.insert(slice.to_vec());
        }

        let deduped: Vec<Vec<u8>> = sorted_unique.into_iter().collect();
        let n = deduped.len();
        let mut entries = Vec::with_capacity(n);
        let mut louds_bitmap = vec![0_u64; n.div_ceil(32).max(1)];

        for i in 0..n {
            let prev_lcp = if i > 0 {
                longest_common_prefix(&deduped[i - 1], &deduped[i])
            } else {
                0
            };
            let next_lcp = if i + 1 < n {
                longest_common_prefix(&deduped[i], &deduped[i + 1])
            } else {
                0
            };
            let trunc_len = (prev_lcp.max(next_lcp) + 1).min(deduped[i].len());
            let exact_len = trunc_len == deduped[i].len();
            let real_suffix = if exact_len || suffix_bits == 0 {
                0
            } else {
                extract_real_suffix_bits(&deduped[i][trunc_len..], suffix_bits)
            };

            // Mark LOUDS-Sparse sibling boundary (`1` when starting a new parent prefix group)
            if i == 0 || prev_lcp + 1 < trunc_len {
                let bit_idx = i * 2;
                louds_bitmap[bit_idx / 64] |= 1_u64 << (bit_idx % 64);
            }

            entries.push(SurfLeafEntry {
                prefix: deduped[i][..trunc_len].to_vec(),
                exact_len,
                real_suffix,
            });
        }

        Ok(Self {
            entries,
            louds_bitmap,
            suffix_bits,
        })
    }

    pub fn key_count(&self) -> usize {
        self.entries.len()
    }

    pub const fn suffix_bits(&self) -> u8 {
        self.suffix_bits
    }

    /// Compact serialized size in bytes (LOUDS bitmap + truncated FST labels + packed suffix bits).
    pub fn serialized_bytes_estimate(&self) -> usize {
        let label_bytes: usize = self.entries.iter().map(|e| e.prefix.len()).sum();
        let suffix_bytes = (self.entries.len() * usize::from(self.suffix_bits)).div_ceil(8);
        self.louds_bitmap.len() * 8 + label_bytes + suffix_bytes
    }

    /// Point membership probe with **zero false negatives**.
    pub fn may_contain_point(&self, key: &[u8]) -> bool {
        if key.is_empty() || self.entries.is_empty() {
            return false;
        }
        self.entries
            .binary_search_by(|entry| cmp_bucket_to_probe(entry, key, self.suffix_bits))
            .is_ok()
    }

    /// Closed-interval `[lower_inclusive, upper_inclusive]` range probe with **zero false negatives**.
    pub fn may_contain_range(
        &self,
        lower_inclusive: &[u8],
        upper_inclusive: &[u8],
    ) -> Result<bool, DomainError> {
        if lower_inclusive.is_empty() || upper_inclusive.is_empty() {
            return Err(DomainError::validation(
                "surf.range",
                "SuRF range bounds must be non-empty",
            ));
        }
        if lower_inclusive > upper_inclusive {
            return Err(DomainError::validation(
                "surf.range",
                "lower_inclusive must be <= upper_inclusive",
            ));
        }
        if self.entries.is_empty() {
            return Ok(false);
        }

        // Find the first FST leaf bucket whose maximum compatible string is >= lower_inclusive.
        let idx = self.entries.partition_point(|entry| {
            cmp_bucket_to_probe(entry, lower_inclusive, self.suffix_bits) == Ordering::Less
        });

        if idx >= self.entries.len() {
            return Ok(false);
        }

        // That candidate bucket overlaps [lower_inclusive, upper_inclusive] iff its minimum <= upper_inclusive.
        Ok(
            cmp_bucket_to_probe(&self.entries[idx], upper_inclusive, self.suffix_bits)
                != Ordering::Greater,
        )
    }
}

fn longest_common_prefix(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

fn extract_real_suffix_bits(rem: &[u8], suffix_bits: u8) -> u16 {
    if suffix_bits == 0 || rem.is_empty() {
        return 0;
    }
    let b0 = u16::from(rem[0]);
    let b1 = rem.get(1).copied().map(u16::from).unwrap_or(0);
    let word = (b0 << 8) | b1;
    word >> (16 - suffix_bits)
}

/// Monotonic comparison of convex FST leaf bucket `entry` against byte probe `probe`:
/// - `Ordering::Less`    => every string in `entry` is strictly `< probe`
/// - `Ordering::Equal`   => `probe` falls inside `entry`'s truncated prefix + suffix bucket
/// - `Ordering::Greater` => every string in `entry` is strictly `> probe`
fn cmp_bucket_to_probe(entry: &SurfLeafEntry, probe: &[u8], suffix_bits: u8) -> Ordering {
    if entry.exact_len {
        return entry.prefix.as_slice().cmp(probe);
    }
    if !probe.starts_with(&entry.prefix) {
        return entry.prefix.as_slice().cmp(probe);
    }
    let rem = &probe[entry.prefix.len()..];
    if rem.is_empty() {
        // Every real key in `!exact_len` has at least 1 byte beyond `entry.prefix`, so `probe < bucket`.
        return Ordering::Greater;
    }
    if suffix_bits == 0 {
        return Ordering::Equal;
    }
    let probe_suffix = extract_real_suffix_bits(rem, suffix_bits);
    entry.real_suffix.cmp(&probe_suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surf_guarantees_zero_false_negatives_on_point_and_closed_range_queries() {
        let raw_keys: Vec<String> = (0..200)
            .map(|i| format!("tenant:acme:order:{:06}", i * 10))
            .collect();
        let surf = SuccinctRangeFilter::build(&raw_keys, 8).expect("build SuRF-Real 8-bit");
        assert_eq!(surf.key_count(), 200);
        assert_eq!(surf.suffix_bits(), 8);
        assert!(surf.serialized_bytes_estimate() > 0);

        for k in &raw_keys {
            assert!(
                surf.may_contain_point(k.as_bytes()),
                "false negative on present key {k}"
            );
        }
        // Range [000015, 000025] contains 000020 -> MUST return true (zero false negatives)
        assert!(surf
            .may_contain_range(b"tenant:acme:order:000015", b"tenant:acme:order:000025")
            .expect("valid range"));
    }

    #[test]
    fn surf_prunes_disjoint_gaps_and_validates_bounds_and_suffix_bits() {
        let keys = [
            b"shard:0100".as_slice(),
            b"shard:0500".as_slice(),
            b"shard:0900".as_slice(),
        ];
        let surf = SuccinctRangeFilter::build(&keys, 8).expect("build SuRF");

        // Disjoint ranges strictly before min, strictly after max, and inside wide gap [0200, 0400]
        assert!(!surf
            .may_contain_range(b"shard:0001", b"shard:0050")
            .expect("before min"));
        assert!(!surf
            .may_contain_range(b"shard:0950", b"shard:9999")
            .expect("after max"));
        assert!(!surf
            .may_contain_range(b"shard:0200", b"shard:0400")
            .expect("interior gap"));

        // Invalid suffix_bits > 16 and inverted range bounds (low > high) must fail validation
        assert!(SuccinctRangeFilter::build(&keys, 24).is_err());
        assert!(surf.may_contain_range(b"z", b"a").is_err());
    }
}
