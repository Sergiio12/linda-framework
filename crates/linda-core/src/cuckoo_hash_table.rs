//! Pagh & Rodler (ESA 2001) / Li, Andersen, Kaminsky & Freedman (EuroSys 2014 `MemC3` / `libcuckoo`)
//! — 4-Way Associative Bucketized Cuckoo Hash Table with Deterministic Worst-Case $O(1)$ Lookups.
//!
//! Guarantees that `get()` inspects at most 2 cache-line buckets (`8` slots total) in the
//! worst case while sustaining >87–95% load factors via shortest-augmenting-path BFS Cuckoo
//! displacements that never corrupt existing entries when full.

use crate::architecture::DomainError;
use std::collections::VecDeque;
use std::sync::{PoisonError, RwLock};

/// Associativity ways per cache-line Cuckoo bucket.
pub const CUCKOO_TABLE_WAYS: usize = 4;
const CUCKOO_CONCURRENT_SHARDS: usize = 16;
const MAX_BFS_VISITED_BUCKETS: usize = 512;

#[derive(Clone)]
struct CuckooEntry<V> {
    key: String,
    value: V,
}

#[derive(Clone)]
struct CuckooBucket<V> {
    slots: [Option<CuckooEntry<V>>; CUCKOO_TABLE_WAYS],
}

impl<V> Default for CuckooBucket<V> {
    fn default() -> Self {
        Self {
            slots: [None, None, None, None],
        }
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn hash_pair(key: &str, mask: usize) -> (usize, usize) {
    let mut h1 = 0xCBF2_9CE4_8422_2325_u64;
    let mut h2 = 0x8422_2325_CBF2_9CE4_u64;
    for &b in key.as_bytes() {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0100_0000_01B3);
        h2 = h2
            .wrapping_add(u64::from(b))
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    let b1 = (splitmix64(h1) as usize) & mask;
    let mut b2 = (splitmix64(h2 ^ 0xD6E8_FEB8_6659_FD93) as usize) & mask;
    if b2 == b1 {
        b2 = (b1 ^ 1) & mask;
    }
    (b1, b2)
}

#[derive(Clone, Copy)]
struct BfsNode {
    bucket: usize,
    slot_in_parent: usize,
    parent_idx: Option<usize>,
}

/// Single-shard 4-way associative bucketized Cuckoo Hash Table.
pub struct BucketizedCuckooMap<V> {
    buckets: Vec<CuckooBucket<V>>,
    mask: usize,
    len: usize,
}

impl<V: Clone> BucketizedCuckooMap<V> {
    pub fn with_bucket_count(bucket_count: usize) -> Result<Self, DomainError> {
        if !(4..=1_048_576).contains(&bucket_count) || !bucket_count.is_power_of_two() {
            return Err(DomainError::validation(
                "cuckoo_bucket_count",
                "Cuckoo bucket_count must be a power of two in 4..=1_048_576",
            ));
        }
        Ok(Self {
            buckets: (0..bucket_count).map(|_| CuckooBucket::default()).collect(),
            mask: bucket_count - 1,
            len: 0,
        })
    }

    pub fn bucket_count(&self) -> usize {
        self.buckets.len()
    }

    pub fn slot_capacity(&self) -> usize {
        self.buckets.len() * CUCKOO_TABLE_WAYS
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn load_factor(&self) -> f64 {
        self.len as f64 / self.slot_capacity() as f64
    }

    /// Deterministic worst-case $O(1)$ lookup inspecting at most 2 buckets (`8` slots).
    pub fn get(&self, key: &str) -> Option<V> {
        if key.is_empty() {
            return None;
        }
        let (b1, b2) = hash_pair(key, self.mask);
        for slot in self.buckets[b1].slots.iter().flatten() {
            if slot.key == key {
                return Some(slot.value.clone());
            }
        }
        for slot in self.buckets[b2].slots.iter().flatten() {
            if slot.key == key {
                return Some(slot.value.clone());
            }
        }
        None
    }

    pub fn remove(&mut self, key: &str) -> Option<V> {
        if key.is_empty() {
            return None;
        }
        let (b1, b2) = hash_pair(key, self.mask);
        for bucket_idx in [b1, b2] {
            for slot in &mut self.buckets[bucket_idx].slots {
                if slot.as_ref().is_some_and(|e| e.key == key) {
                    self.len -= 1;
                    return slot.take().map(|e| e.value);
                }
            }
        }
        None
    }

    /// Inserts or updates `(key, value)` using EuroSys 2014 shortest-path BFS Cuckoo displacement.
    pub fn insert(&mut self, key: &str, value: V) -> Result<Option<V>, DomainError> {
        if key.is_empty() {
            return Err(DomainError::validation(
                "cuckoo_key",
                "Cuckoo table key must not be empty",
            ));
        }
        let (b1, b2) = hash_pair(key, self.mask);

        // 1. Update existing key in-place if present in either candidate bucket.
        for bucket_idx in [b1, b2] {
            for entry in self.buckets[bucket_idx].slots.iter_mut().flatten() {
                if entry.key == key {
                    let prev = std::mem::replace(&mut entry.value, value);
                    return Ok(Some(prev));
                }
            }
        }

        // 2. Direct placement if either candidate bucket has a free slot.
        for bucket_idx in [b1, b2] {
            for slot in &mut self.buckets[bucket_idx].slots {
                if slot.is_none() {
                    *slot = Some(CuckooEntry {
                        key: key.to_owned(),
                        value,
                    });
                    self.len += 1;
                    return Ok(None);
                }
            }
        }

        // 3. Atomic BFS shortest augmenting path search (never mutates until free slot found).
        let mut nodes = Vec::with_capacity(64);
        let mut queue = VecDeque::with_capacity(64);
        let mut visited = vec![false; self.buckets.len()];
        for root_bucket in [b1, b2] {
            if !visited[root_bucket] {
                visited[root_bucket] = true;
                let idx = nodes.len();
                nodes.push(BfsNode {
                    bucket: root_bucket,
                    slot_in_parent: 0,
                    parent_idx: None,
                });
                queue.push_back(idx);
            }
        }

        let mut found_free: Option<(usize, usize)> = None;
        while let Some(curr_node_idx) = queue.pop_front() {
            let curr_bucket = nodes[curr_node_idx].bucket;
            for way in 0..CUCKOO_TABLE_WAYS {
                let occupant = self.buckets[curr_bucket].slots[way]
                    .as_ref()
                    .expect("occupied during BFS");
                let (ob1, ob2) = hash_pair(&occupant.key, self.mask);
                let alt_bucket = if curr_bucket == ob1 { ob2 } else { ob1 };
                if let Some(free_way) = self.buckets[alt_bucket]
                    .slots
                    .iter()
                    .position(Option::is_none)
                {
                    let leaf_idx = nodes.len();
                    nodes.push(BfsNode {
                        bucket: alt_bucket,
                        slot_in_parent: way,
                        parent_idx: Some(curr_node_idx),
                    });
                    found_free = Some((leaf_idx, free_way));
                    break;
                }
                if !visited[alt_bucket] && nodes.len() < MAX_BFS_VISITED_BUCKETS {
                    visited[alt_bucket] = true;
                    let next_idx = nodes.len();
                    nodes.push(BfsNode {
                        bucket: alt_bucket,
                        slot_in_parent: way,
                        parent_idx: Some(curr_node_idx),
                    });
                    queue.push_back(next_idx);
                }
            }
            if found_free.is_some() {
                break;
            }
        }

        let Some((mut trace_idx, mut target_way)) = found_free else {
            return Err(DomainError::conflict(
                "cuckoo_table_full",
                "Cuckoo hash table displacement bound reached; increase bucket_count",
            ));
        };

        // Shift entries backward from the discovered empty slot to the root bucket!
        while let Some(parent_idx) = nodes[trace_idx].parent_idx {
            let dst_bucket = nodes[trace_idx].bucket;
            let src_bucket = nodes[parent_idx].bucket;
            let src_way = nodes[trace_idx].slot_in_parent;
            let moved = self.buckets[src_bucket].slots[src_way].take();
            self.buckets[dst_bucket].slots[target_way] = moved;
            target_way = src_way;
            trace_idx = parent_idx;
        }

        let root_bucket = nodes[trace_idx].bucket;
        self.buckets[root_bucket].slots[target_way] = Some(CuckooEntry {
            key: key.to_owned(),
            value,
        });
        self.len += 1;
        Ok(None)
    }
}

/// 16-shard thread-safe `ConcurrentCuckooTable` (`Vec<u8>` values) with bounded 2-bucket worst-case reads.
pub struct ConcurrentCuckooTable {
    shards: Vec<RwLock<BucketizedCuckooMap<Vec<u8>>>>,
    buckets_per_shard: usize,
}

impl ConcurrentCuckooTable {
    pub fn new(buckets_per_shard: usize) -> Result<Self, DomainError> {
        let mut shards = Vec::with_capacity(CUCKOO_CONCURRENT_SHARDS);
        for _ in 0..CUCKOO_CONCURRENT_SHARDS {
            shards.push(RwLock::new(BucketizedCuckooMap::with_bucket_count(
                buckets_per_shard,
            )?));
        }
        Ok(Self {
            shards,
            buckets_per_shard,
        })
    }

    pub const fn shard_count(&self) -> usize {
        CUCKOO_CONCURRENT_SHARDS
    }

    pub const fn buckets_per_shard(&self) -> usize {
        self.buckets_per_shard
    }

    pub const fn total_slot_capacity(&self) -> usize {
        CUCKOO_CONCURRENT_SHARDS * self.buckets_per_shard * CUCKOO_TABLE_WAYS
    }

    fn shard_index(key: &str) -> usize {
        let mut h = 0x517C_C1B7_2722_0A95_u64;
        for &b in key.as_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3);
        }
        (splitmix64(h) as usize) & (CUCKOO_CONCURRENT_SHARDS - 1)
    }

    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        if key.is_empty() {
            return None;
        }
        let idx = Self::shard_index(key);
        self.shards[idx]
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
    }

    pub fn insert(&self, key: &str, value: Vec<u8>) -> Result<Option<Vec<u8>>, DomainError> {
        if key.is_empty() {
            return Err(DomainError::validation(
                "cuckoo_key",
                "Cuckoo table key must not be empty",
            ));
        }
        let idx = Self::shard_index(key);
        self.shards[idx]
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucketized_cuckoo_map_sustains_high_load_factor_with_two_bucket_worst_case_lookup() {
        let mut map =
            BucketizedCuckooMap::with_bucket_count(64).expect("64 buckets x 4 ways = 256 slots");
        assert_eq!(map.slot_capacity(), 256);

        // Insert 224 distinct keys (87.5% load factor!) with zero collisions lost
        for i in 0..224_u32 {
            assert_eq!(
                map.insert(&format!("session-key-{i}"), i).expect("insert"),
                None
            );
        }
        assert_eq!(map.len(), 224);
        assert!(map.load_factor() >= 0.87);

        for i in 0..224_u32 {
            assert_eq!(map.get(&format!("session-key-{i}")), Some(i));
        }
        assert_eq!(map.remove("session-key-42"), Some(42));
        assert_eq!(map.get("session-key-42"), None);
    }

    #[test]
    fn concurrent_cuckoo_table_validates_power_of_two_buckets_and_updates_in_place() {
        assert!(BucketizedCuckooMap::<u32>::with_bucket_count(30).is_err());
        let table =
            ConcurrentCuckooTable::new(16).expect("16 shards x 16 buckets x 4 ways = 1024 slots");
        assert_eq!(table.total_slot_capacity(), 1_024);
        assert_eq!(
            table.insert("jwt:jti:abc", b"active".to_vec()).unwrap(),
            None
        );
        assert_eq!(
            table.insert("jwt:jti:abc", b"revoked".to_vec()).unwrap(),
            Some(b"active".to_vec())
        );
        assert_eq!(table.get("jwt:jti:abc"), Some(b"revoked".to_vec()));
    }
}
