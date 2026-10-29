//! Columnar Roaring-Style Hybrid Bitmap Index, ZoneMap Pruning & Frame-of-Reference (`FoR`)
//! Delta Bit-Packing (`columnar_bitpack`).
//!
//! Pure-`std`, zero-`unsafe` OLAP/HTAP storage primitives:
//! - [`ContainerBitmap`]: 16-bit chunked bitmap index partitioning `u32` row IDs into sparse
//!   sorted array containers (`<= 4096` items) and dense `65536`-bit (`[u64; 1024]`) bitset
//!   containers with automatic promotion/demotion and fast `bit_and` / `bit_or` / `and_not`.
//! - [`ZoneMapSummary`]: per-stripe `(min_value, max_value, null_count, row_count)` statistics
//!   enabling O(1) stripe skipping before decompression.
//! - [`ForDeltaCodec`]: Frame-of-Reference + ZigZag Delta bit-packer compressing `i64` columns
//!   into minimal `bit_width` (`0..=64`) byte buffers.

use crate::architecture::DomainError;
use std::collections::BTreeMap;

/// Cardinality threshold above which a 16-bit chunk promotes from a sorted `Vec<u16>` to a
/// 65,536-bit `[u64; 1024]` bitset (8 KiB, matching Roaring Bitmap's canonical crossover).
pub const BITMAP_ARRAY_MAX_LEN: usize = 4096;

#[derive(Clone, Debug)]
enum ChunkContainer {
    Array(Vec<u16>),
    Bitset(Box<[u64; 1024]>),
}

impl ChunkContainer {
    fn contains(&self, low: u16) -> bool {
        match self {
            Self::Array(arr) => arr.binary_search(&low).is_ok(),
            Self::Bitset(words) => {
                let idx = usize::from(low >> 6);
                let mask = 1u64 << (low & 63);
                (words[idx] & mask) != 0
            }
        }
    }

    fn cardinality(&self) -> u64 {
        match self {
            Self::Array(arr) => arr.len() as u64,
            Self::Bitset(words) => words.iter().map(|w| u64::from(w.count_ones())).sum(),
        }
    }

    fn to_bitset(&self) -> Box<[u64; 1024]> {
        match self {
            Self::Bitset(b) => b.clone(),
            Self::Array(arr) => {
                let mut words = Box::new([0u64; 1024]);
                for &low in arr {
                    words[usize::from(low >> 6)] |= 1u64 << (low & 63);
                }
                words
            }
        }
    }

    fn from_bitset_normalized(words: Box<[u64; 1024]>) -> Option<Self> {
        let pop: usize = words.iter().map(|w| w.count_ones() as usize).sum();
        if pop == 0 {
            None
        } else if pop <= BITMAP_ARRAY_MAX_LEN {
            let mut arr = Vec::with_capacity(pop);
            for (word_idx, &word) in words.iter().enumerate() {
                let mut w = word;
                while w != 0 {
                    let bit = w.trailing_zeros() as usize;
                    if let Ok(val) = u16::try_from((word_idx << 6) | bit) {
                        arr.push(val);
                    }
                    w &= w - 1;
                }
            }
            Some(Self::Array(arr))
        } else {
            Some(Self::Bitset(words))
        }
    }

    fn insert(&mut self, low: u16) -> bool {
        match self {
            Self::Array(arr) => match arr.binary_search(&low) {
                Ok(_) => false,
                Err(pos) => {
                    arr.insert(pos, low);
                    if arr.len() > BITMAP_ARRAY_MAX_LEN {
                        let words = self.to_bitset();
                        *self = Self::Bitset(words);
                    }
                    true
                }
            },
            Self::Bitset(words) => {
                let idx = usize::from(low >> 6);
                let mask = 1u64 << (low & 63);
                if (words[idx] & mask) != 0 {
                    false
                } else {
                    words[idx] |= mask;
                    true
                }
            }
        }
    }

    fn remove(&mut self, low: u16) -> (bool, bool) {
        match self {
            Self::Array(arr) => match arr.binary_search(&low) {
                Ok(pos) => {
                    arr.remove(pos);
                    (true, arr.is_empty())
                }
                Err(_) => (false, false),
            },
            Self::Bitset(words) => {
                let idx = usize::from(low >> 6);
                let mask = 1u64 << (low & 63);
                if (words[idx] & mask) == 0 {
                    return (false, false);
                }
                words[idx] &= !mask;
                let pop: usize = words.iter().map(|w| w.count_ones() as usize).sum();
                if pop == 0 {
                    (true, true)
                } else {
                    if pop <= BITMAP_ARRAY_MAX_LEN {
                        if let Some(demoted) = Self::from_bitset_normalized(words.clone()) {
                            *self = demoted;
                        }
                    }
                    (true, false)
                }
            }
        }
    }
}

/// Sparse/Dense hybrid 32-bit integer bitmap index.
#[derive(Clone, Debug, Default)]
pub struct ContainerBitmap {
    chunks: BTreeMap<u16, ChunkContainer>,
}

impl ContainerBitmap {
    /// Creates an empty hybrid bitmap.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts `row_id`, returning `true` if newly added.
    pub fn insert(&mut self, row_id: u32) -> bool {
        let high = (row_id >> 16) as u16;
        let low = (row_id & 0xFFFF) as u16;
        if let Some(chunk) = self.chunks.get_mut(&high) {
            chunk.insert(low)
        } else {
            self.chunks.insert(high, ChunkContainer::Array(vec![low]));
            true
        }
    }

    /// Removes `row_id`, returning `true` if it was present.
    pub fn remove(&mut self, row_id: u32) -> bool {
        let high = (row_id >> 16) as u16;
        let low = (row_id & 0xFFFF) as u16;
        let Some(chunk) = self.chunks.get_mut(&high) else {
            return false;
        };
        let (removed, empty) = chunk.remove(low);
        if empty {
            self.chunks.remove(&high);
        }
        removed
    }

    /// Checks whether `row_id` is present in the bitmap.
    #[must_use]
    pub fn contains(&self, row_id: u32) -> bool {
        let high = (row_id >> 16) as u16;
        let low = (row_id & 0xFFFF) as u16;
        self.chunks.get(&high).is_some_and(|c| c.contains(low))
    }

    /// Total set bits across all sparse and dense containers.
    #[must_use]
    pub fn cardinality(&self) -> u64 {
        self.chunks.values().map(ChunkContainer::cardinality).sum()
    }

    /// Number of active 16-bit chunks using dense `[u64; 1024]` bitsets.
    #[must_use]
    pub fn dense_chunk_count(&self) -> usize {
        self.chunks
            .values()
            .filter(|c| matches!(c, ChunkContainer::Bitset(_)))
            .count()
    }

    /// Computes the intersection (`self & other`).
    #[must_use]
    pub fn bit_and(&self, other: &Self) -> Self {
        let mut out = BTreeMap::new();
        for (&high, left) in &self.chunks {
            let Some(right) = other.chunks.get(&high) else {
                continue;
            };
            let mut words = left.to_bitset();
            let rhs = right.to_bitset();
            for (w, r) in words.iter_mut().zip(rhs.iter()) {
                *w &= *r;
            }
            if let Some(norm) = ChunkContainer::from_bitset_normalized(words) {
                out.insert(high, norm);
            }
        }
        Self { chunks: out }
    }

    /// Computes the union (`self | other`).
    #[must_use]
    pub fn bit_or(&self, other: &Self) -> Self {
        let mut out = self.chunks.clone();
        for (&high, right) in &other.chunks {
            if let Some(left) = out.get(&high) {
                let mut words = left.to_bitset();
                let rhs = right.to_bitset();
                for (w, r) in words.iter_mut().zip(rhs.iter()) {
                    *w |= *r;
                }
                if let Some(norm) = ChunkContainer::from_bitset_normalized(words) {
                    out.insert(high, norm);
                }
            } else {
                out.insert(high, right.clone());
            }
        }
        Self { chunks: out }
    }

    /// Computes the difference (`self \ other`).
    #[must_use]
    pub fn and_not(&self, other: &Self) -> Self {
        let mut out = BTreeMap::new();
        for (&high, left) in &self.chunks {
            if let Some(right) = other.chunks.get(&high) {
                let mut words = left.to_bitset();
                let rhs = right.to_bitset();
                for (w, r) in words.iter_mut().zip(rhs.iter()) {
                    *w &= !*r;
                }
                if let Some(norm) = ChunkContainer::from_bitset_normalized(words) {
                    out.insert(high, norm);
                }
            } else {
                out.insert(high, left.clone());
            }
        }
        Self { chunks: out }
    }
}

/// Per-stripe min/max/null ZoneMap metadata for predicate pushdown & stripe skipping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneMapSummary {
    pub min_value: i64,
    pub max_value: i64,
    pub null_count: u32,
    pub row_count: u32,
}

impl ZoneMapSummary {
    /// Returns `true` if `col = target` cannot possibly match any row in this stripe.
    #[must_use]
    pub const fn can_prune_eq(&self, target: i64) -> bool {
        self.row_count == 0 || target < self.min_value || target > self.max_value
    }

    /// Returns `true` if `col BETWEEN low_inclusive AND high_inclusive` cannot match this stripe.
    #[must_use]
    pub const fn can_prune_range(&self, low_inclusive: i64, high_inclusive: i64) -> bool {
        self.row_count == 0 || high_inclusive < self.min_value || low_inclusive > self.max_value
    }
}

/// Compressed columnar stripe produced by [`ForDeltaCodec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedColumnStripe {
    pub zone_map: ZoneMapSummary,
    pub base_value: i64,
    pub bit_width: u8,
    pub payload: Vec<u8>,
}

#[inline]
const fn zigzag_encode(val: i128) -> u64 {
    let shifted = (val << 1) ^ (val >> 127);
    shifted as u64
}

#[inline]
const fn zigzag_decode(encoded: u64) -> i128 {
    let u = encoded as u128;
    ((u >> 1) as i128) ^ -((u & 1) as i128)
}

/// Frame-of-Reference (`FoR`) + ZigZag Delta bit-packing codec for analytical `i64` columns.
pub struct ForDeltaCodec;

impl ForDeltaCodec {
    /// Compresses a non-empty `values` slice using ZigZag delta encoding + tight bit-packing.
    pub fn encode(values: &[i64]) -> Result<PackedColumnStripe, DomainError> {
        if values.is_empty() {
            return Err(DomainError::validation(
                "empty_column_stripe",
                "columnar stripe cannot encode an empty slice",
            ));
        }
        let row_count = u32::try_from(values.len()).map_err(|_| {
            DomainError::validation("column_stripe_too_large", "stripe exceeds u32::MAX rows")
        })?;
        let base_value = values[0];
        let mut min_value = base_value;
        let mut max_value = base_value;
        let mut deltas = Vec::with_capacity(values.len().saturating_sub(1));
        let mut max_zz = 0u64;

        let mut prev = base_value;
        for &v in &values[1..] {
            if v < min_value {
                min_value = v;
            }
            if v > max_value {
                max_value = v;
            }
            let diff = i128::from(v) - i128::from(prev);
            if diff < i128::from(i64::MIN) || diff > i128::from(i64::MAX) {
                return Err(DomainError::validation(
                    "column_delta_overflow",
                    "adjacent delta overflows 64-bit ZigZag range",
                ));
            }
            let zz = zigzag_encode(diff);
            if zz > max_zz {
                max_zz = zz;
            }
            deltas.push(zz);
            prev = v;
        }

        let bit_width = if max_zz == 0 {
            0u8
        } else {
            (64 - max_zz.leading_zeros()) as u8
        };

        let mut payload = Vec::new();
        if bit_width > 0 && !deltas.is_empty() {
            let total_bits = deltas.len() * usize::from(bit_width);
            payload.resize(total_bits.div_ceil(8), 0u8);
            let mut bit_pos = 0usize;
            for zz in deltas {
                for b in 0..usize::from(bit_width) {
                    if ((zz >> b) & 1) == 1 {
                        let byte_idx = (bit_pos + b) >> 3;
                        let bit_in_byte = (bit_pos + b) & 7;
                        payload[byte_idx] |= 1u8 << bit_in_byte;
                    }
                }
                bit_pos += usize::from(bit_width);
            }
        }

        Ok(PackedColumnStripe {
            zone_map: ZoneMapSummary {
                min_value,
                max_value,
                null_count: 0,
                row_count,
            },
            base_value,
            bit_width,
            payload,
        })
    }

    /// Decompresses a [`PackedColumnStripe`] back into exact `i64` values.
    pub fn decode(stripe: &PackedColumnStripe) -> Result<Vec<i64>, DomainError> {
        if stripe.zone_map.row_count == 0 {
            return Err(DomainError::validation(
                "empty_column_stripe",
                "packed stripe reports zero rows",
            ));
        }
        if stripe.bit_width > 64 {
            return Err(DomainError::validation(
                "invalid_bit_width",
                "packed stripe bit_width must be <= 64",
            ));
        }
        let n = stripe.zone_map.row_count as usize;
        let mut out = Vec::with_capacity(n);
        out.push(stripe.base_value);
        if n == 1 {
            return Ok(out);
        }
        if stripe.bit_width == 0 {
            out.resize(n, stripe.base_value);
            return Ok(out);
        }

        let delta_count = n - 1;
        let expected_bytes = (delta_count * usize::from(stripe.bit_width)).div_ceil(8);
        if stripe.payload.len() < expected_bytes {
            return Err(DomainError::validation(
                "truncated_column_stripe",
                "packed stripe payload is shorter than expected bit-packed deltas",
            ));
        }

        let mut prev = i128::from(stripe.base_value);
        let mut bit_pos = 0usize;
        for _ in 0..delta_count {
            let mut zz = 0u64;
            for b in 0..usize::from(stripe.bit_width) {
                let byte_idx = (bit_pos + b) >> 3;
                let bit_in_byte = (bit_pos + b) & 7;
                if ((stripe.payload[byte_idx] >> bit_in_byte) & 1) == 1 {
                    zz |= 1u64 << b;
                }
            }
            bit_pos += usize::from(stripe.bit_width);
            prev += zigzag_decode(zz);
            let val = i64::try_from(prev).map_err(|_| {
                DomainError::validation(
                    "column_value_overflow",
                    "reconstructed delta value overflows i64",
                )
            })?;
            out.push(val);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_bitmap_promotes_to_dense_demotes_to_sparse_and_evaluates_set_algebra() {
        let mut bm_a = ContainerBitmap::new();
        for id in 0..4_100u32 {
            assert!(bm_a.insert(id));
        }
        assert!(!bm_a.insert(42));
        assert_eq!(bm_a.cardinality(), 4_100);
        assert_eq!(bm_a.dense_chunk_count(), 1);
        assert!(bm_a.contains(4_099));
        assert!(!bm_a.contains(9_999));

        let mut bm_b = ContainerBitmap::new();
        for id in [10u32, 42, 4_099, 70_000, 70_005] {
            bm_b.insert(id);
        }
        assert_eq!(bm_b.dense_chunk_count(), 0);

        let inter = bm_a.bit_and(&bm_b);
        assert_eq!(inter.cardinality(), 3);
        assert!(inter.contains(10) && inter.contains(42) && inter.contains(4_099));
        assert!(!inter.contains(70_000));

        let uni = bm_a.bit_or(&bm_b);
        assert_eq!(uni.cardinality(), 4_102);
        assert!(uni.contains(70_005));

        let diff = bm_b.and_not(&bm_a);
        assert_eq!(diff.cardinality(), 2);
        assert!(diff.contains(70_000) && diff.contains(70_005));

        // Demote back to sparse array once cardinality drops to <= 4096
        for id in 4_090..4_100u32 {
            assert!(bm_a.remove(id));
        }
        assert_eq!(bm_a.cardinality(), 4_090);
        assert_eq!(bm_a.dense_chunk_count(), 0);
    }

    #[test]
    fn for_delta_codec_packs_monotonic_and_oscillating_series_and_prunes_via_zonemap() {
        assert!(ForDeltaCodec::encode(&[]).is_err());

        let series: Vec<i64> = (0..256)
            .map(|i| 1_730_000_000_000i64 + i * 10 + ((i % 3) - 1))
            .collect();
        let stripe = ForDeltaCodec::encode(&series).expect("encode succeeds");
        assert!(
            stripe.bit_width <= 6,
            "expected tiny delta bit_width, got {}",
            stripe.bit_width
        );
        assert!(
            stripe.payload.len() < series.len() * 8 / 4,
            "expected >4x compression ratio"
        );
        assert!(!stripe.zone_map.can_prune_eq(series[100]));
        assert!(stripe.zone_map.can_prune_eq(1_000));
        assert!(!stripe.zone_map.can_prune_range(0, 1_729_999_999_999));
        assert!(stripe.zone_map.can_prune_range(0, 1_729_999_999_998));

        let decoded = ForDeltaCodec::decode(&stripe).expect("decode succeeds");
        assert_eq!(decoded, series);

        // Constant series packs into bit_width == 0 with zero payload bytes
        let constants = vec![999_999i64; 128];
        let const_stripe = ForDeltaCodec::encode(&constants).expect("constant encode");
        assert_eq!(const_stripe.bit_width, 0);
        assert!(const_stripe.payload.is_empty());
        assert_eq!(
            ForDeltaCodec::decode(&const_stripe).expect("constant decode"),
            constants
        );
    }
}
