//! Fan, Andersen, Kaminsky & Mitzenmacher (CoNEXT 2014) Deletable Cuckoo Filter.
//!
//! Uses 4-way set-associative 16-bit fingerprint buckets (`[u16; 4]`) and partial-key
//! cuckoo hashing (`i2 = i1 ^ hash(fingerprint)`) so dynamic keys can be inserted,
//! queried in at most two cache lines, and **deleted** with zero false negatives.

use crate::architecture::DomainError;
use std::sync::RwLock;

/// Slots per Cuckoo bucket (`4`-way set associative, `8` bytes per bucket).
pub const CUCKOO_BUCKET_WAYS: usize = 4;

const MAX_CUCKOO_KICKS: usize = 500;

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
fn hash_item_and_fp(item: &[u8]) -> (u64, u16) {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in item {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    let mixed = splitmix64(h);
    let raw_fp = ((mixed >> 48) as u16) ^ ((mixed >> 32) as u16);
    let fp = if raw_fp == 0 { 1 } else { raw_fp };
    (mixed, fp)
}

#[inline]
fn alt_bucket_index(bucket_idx: usize, fp: u16, bucket_mask: usize) -> usize {
    let fp_hash = splitmix64(u64::from(fp).wrapping_mul(0x5BD1_E995_5BD1_E995)) as usize;
    // Ensure non-zero offset when bucket_mask > 0 so i2 != i1 whenever possible
    let offset = (fp_hash & bucket_mask).max(usize::from(bucket_mask > 0));
    (bucket_idx ^ offset) & bucket_mask
}

#[derive(Debug)]
struct CuckooState {
    buckets: Vec<[u16; CUCKOO_BUCKET_WAYS]>,
    victim: Option<(usize, u16)>,
    count: usize,
    kick_rng: u64,
}

/// Thread-safe dynamic membership filter supporting `O(1)` insert, lookup, and **deletion**.
#[derive(Debug)]
pub struct CuckooFilter {
    bucket_count: usize,
    bucket_mask: usize,
    state: RwLock<CuckooState>,
}

impl CuckooFilter {
    pub fn new(expected_capacity: usize) -> Result<Self, DomainError> {
        if !(16..=16_777_216).contains(&expected_capacity) {
            return Err(DomainError::validation(
                "invalid_cuckoo_capacity",
                "CuckooFilter `expected_capacity` must be in 16..=16777216",
            ));
        }
        let bucket_count = expected_capacity
            .div_ceil(CUCKOO_BUCKET_WAYS)
            .next_power_of_two()
            .max(4);
        Ok(Self {
            bucket_count,
            bucket_mask: bucket_count - 1,
            state: RwLock::new(CuckooState {
                buckets: vec![[0_u16; CUCKOO_BUCKET_WAYS]; bucket_count],
                victim: None,
                count: 0,
                kick_rng: 0x243F_6A88_85A3_08D3,
            }),
        })
    }

    pub const fn bucket_count(&self) -> usize {
        self.bucket_count
    }

    /// Inserts `item`, returning `Ok(true)` if stored or `Ok(false)` if the filter is saturated.
    pub fn insert(&self, item: &[u8]) -> Result<bool, DomainError> {
        if item.is_empty() {
            return Err(DomainError::validation(
                "empty_cuckoo_item",
                "CuckooFilter item must be non-empty",
            ));
        }
        let (h, fp) = hash_item_and_fp(item);
        let i1 = (h as usize) & self.bucket_mask;
        let i2 = alt_bucket_index(i1, fp, self.bucket_mask);

        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        for idx in [i1, i2] {
            if let Some(slot) = guard.buckets[idx].iter_mut().find(|s| **s == 0) {
                *slot = fp;
                guard.count += 1;
                return Ok(true);
            }
        }

        if guard.victim.is_some() {
            return Ok(false);
        }

        let mut cur_idx = if (h & 1) == 0 { i1 } else { i2 };
        let mut cur_fp = fp;
        for _ in 0..MAX_CUCKOO_KICKS {
            guard.kick_rng = splitmix64(guard.kick_rng);
            let way = (guard.kick_rng as usize) % CUCKOO_BUCKET_WAYS;
            std::mem::swap(&mut guard.buckets[cur_idx][way], &mut cur_fp);
            cur_idx = alt_bucket_index(cur_idx, cur_fp, self.bucket_mask);
            if let Some(slot) = guard.buckets[cur_idx].iter_mut().find(|s| **s == 0) {
                *slot = cur_fp;
                guard.count += 1;
                return Ok(true);
            }
        }

        guard.victim = Some((cur_idx, cur_fp));
        guard.count += 1;
        Ok(true)
    }

    /// Queries membership in `O(1)` (`<= 2` bucket probes + victim check) with zero false negatives.
    pub fn contains(&self, item: &[u8]) -> bool {
        if item.is_empty() {
            return false;
        }
        let (h, fp) = hash_item_and_fp(item);
        let i1 = (h as usize) & self.bucket_mask;
        let i2 = alt_bucket_index(i1, fp, self.bucket_mask);

        let guard = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.buckets[i1].contains(&fp) || guard.buckets[i2].contains(&fp) {
            return true;
        }
        matches!(guard.victim, Some((v_idx, v_fp)) if v_fp == fp && (v_idx == i1 || v_idx == i2))
    }

    /// Deletes one matching fingerprint of `item`, returning `true` if removed.
    pub fn delete(&self, item: &[u8]) -> bool {
        if item.is_empty() {
            return false;
        }
        let (h, fp) = hash_item_and_fp(item);
        let i1 = (h as usize) & self.bucket_mask;
        let i2 = alt_bucket_index(i1, fp, self.bucket_mask);

        let mut guard = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for idx in [i1, i2] {
            if let Some(slot) = guard.buckets[idx].iter_mut().find(|s| **s == fp) {
                *slot = 0;
                guard.count -= 1;
                return true;
            }
        }
        if matches!(guard.victim, Some((v_idx, v_fp)) if v_fp == fp && (v_idx == i1 || v_idx == i2))
        {
            guard.victim = None;
            guard.count -= 1;
            return true;
        }
        false
    }

    pub fn len(&self) -> usize {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .count
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn load_factor(&self) -> f64 {
        let total_slots = (self.bucket_count * CUCKOO_BUCKET_WAYS) as f64;
        (self.len() as f64) / total_slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuckoo_filter_supports_dynamic_insert_lookup_and_exact_deletion_under_high_load() {
        let cf = CuckooFilter::new(4_096).expect("valid cuckoo filter");
        for id in 0_u32..3_200 {
            let token = format!("jti:revoked:{id:06}");
            assert!(cf.insert(token.as_bytes()).expect("insert succeeded"));
        }
        assert_eq!(cf.len(), 3_200);
        assert!(cf.load_factor() > 0.70);

        for id in 0_u32..3_200 {
            let token = format!("jti:revoked:{id:06}");
            assert!(
                cf.contains(token.as_bytes()),
                "zero false negatives violated for {token}"
            );
        }

        // Delete half the revoked tokens (e.g., after natural JWT exp cleanup)
        for id in 0_u32..1_600 {
            let token = format!("jti:revoked:{id:06}");
            assert!(cf.delete(token.as_bytes()), "expected deletion of {token}");
            assert!(!cf.contains(token.as_bytes()));
        }
        assert_eq!(cf.len(), 1_600);

        // Remaining half must still have 0% false negatives
        for id in 1_600_u32..3_200 {
            let token = format!("jti:revoked:{id:06}");
            assert!(cf.contains(token.as_bytes()));
        }
    }

    #[test]
    fn partial_key_cuckoo_kicks_relocate_collisions_and_report_load_factor_saturation() {
        let cf = CuckooFilter::new(64).expect("small filter");
        let mut inserted = 0_usize;
        for id in 0_u32..200 {
            if cf
                .insert(format!("collide:{id}").as_bytes())
                .unwrap_or(false)
            {
                inserted += 1;
            } else {
                break;
            }
        }
        assert!(
            inserted >= 50,
            "4-way cuckoo buckets should achieve high occupancy: {inserted}"
        );
        assert!(CuckooFilter::new(4).is_err());
    }
}
