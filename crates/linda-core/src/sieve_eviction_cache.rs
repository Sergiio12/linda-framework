//! Zhang, Yang, Yue, Vigfusson & Rashmi (NSDI 2024) `SIEVE` Cache Eviction (`sieve_eviction_cache`).
//!
//! Achieves **lazy promotion** (`visited = true` without mutating queue links on cache hits) and
//! **quick demotion** via a sweeping `hand` pointer over a FIFO queue, outperforming LRU/2Q/ARC
//! on Zipfian web/CDN workloads with zero tuning parameters and 16-way shard concurrency.

use crate::architecture::DomainError;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{PoisonError, RwLock};

/// Single-shard NSDI 2024 `SIEVE` cache with `O(1)` amortized eviction and atomic `visited` bits.
#[derive(Debug)]
pub struct SieveCache<V> {
    capacity: usize,
    nodes: Vec<Option<SieveSlot<V>>>,
    index: HashMap<Vec<u8>, usize>,
    head: Option<usize>,
    tail: Option<usize>,
    hand: Option<usize>,
    free_list: Vec<usize>,
}

#[derive(Debug)]
struct SieveSlot<V> {
    key: Vec<u8>,
    value: V,
    visited: AtomicBool,
    prev: Option<usize>,
    next: Option<usize>,
}

impl<V: Clone> SieveCache<V> {
    pub fn new(capacity: usize) -> Result<Self, DomainError> {
        if capacity == 0 || capacity > 16_777_216 {
            return Err(DomainError::validation(
                "invalid_sieve_capacity",
                "SieveCache capacity must be in 1..=16_777_216",
            ));
        }
        Ok(Self {
            capacity,
            nodes: Vec::with_capacity(capacity.min(1024)),
            index: HashMap::with_capacity(capacity.min(1024)),
            head: None,
            tail: None,
            hand: None,
            free_list: Vec::new(),
        })
    }

    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Reads `key` and sets `visited = true` atomically without relinking the queue!
    pub fn get(&self, key: &[u8]) -> Option<V> {
        let &slot_idx = self.index.get(key)?;
        let slot = self.nodes.get(slot_idx)?.as_ref()?;
        slot.visited.store(true, Ordering::Relaxed);
        Some(slot.value.clone())
    }

    pub fn insert(&mut self, key: Vec<u8>, value: V) -> Option<V> {
        if let Some(&slot_idx) = self.index.get(&key) {
            if let Some(Some(slot)) = self.nodes.get_mut(slot_idx) {
                slot.visited.store(true, Ordering::Relaxed);
                return Some(std::mem::replace(&mut slot.value, value));
            }
        }

        if self.index.len() >= self.capacity {
            self.evict_one();
        }

        let new_idx = if let Some(reused) = self.free_list.pop() {
            reused
        } else {
            let idx = self.nodes.len();
            self.nodes.push(None);
            idx
        };

        let old_head = self.head;
        self.nodes[new_idx] = Some(SieveSlot {
            key: key.clone(),
            value,
            visited: AtomicBool::new(false),
            prev: None,
            next: old_head,
        });
        if let Some(h) = old_head {
            if let Some(Some(h_slot)) = self.nodes.get_mut(h) {
                h_slot.prev = Some(new_idx);
            }
        } else {
            self.tail = Some(new_idx);
        }
        self.head = Some(new_idx);
        self.index.insert(key, new_idx);
        None
    }

    pub fn remove(&mut self, key: &[u8]) -> Option<V> {
        let slot_idx = self.index.remove(key)?;
        if self.hand == Some(slot_idx) {
            self.hand = self
                .nodes
                .get(slot_idx)
                .and_then(Option::as_ref)
                .and_then(|s| s.prev);
        }
        let slot = self.unlink_slot(slot_idx)?;
        self.free_list.push(slot_idx);
        Some(slot.value)
    }

    fn evict_one(&mut self) {
        let mut cursor = self.hand.or(self.tail);
        let mut steps = 0_usize;
        let max_steps = self.index.len().saturating_mul(2).saturating_add(2);

        while steps < max_steps {
            steps += 1;
            let idx = match cursor {
                Some(i) => i,
                None => match self.tail {
                    Some(t) => t,
                    None => return,
                },
            };
            let (is_visited, prev_neighbor) = match self.nodes.get(idx).and_then(Option::as_ref) {
                Some(slot) => (slot.visited.load(Ordering::Relaxed), slot.prev),
                None => return,
            };
            if is_visited {
                if let Some(Some(slot)) = self.nodes.get(idx) {
                    slot.visited.store(false, Ordering::Relaxed);
                }
                cursor = prev_neighbor;
            } else {
                // Victim found: advance `hand` toward `head` (`prev`), remove victim!
                self.hand = prev_neighbor;
                if let Some(removed) = self.unlink_slot(idx) {
                    self.index.remove(&removed.key);
                    self.free_list.push(idx);
                }
                return;
            }
        }
    }

    fn unlink_slot(&mut self, idx: usize) -> Option<SieveSlot<V>> {
        let slot = self.nodes.get_mut(idx)?.take()?;
        match slot.prev {
            Some(p) => {
                if let Some(Some(p_slot)) = self.nodes.get_mut(p) {
                    p_slot.next = slot.next;
                }
            }
            None => self.head = slot.next,
        }
        match slot.next {
            Some(n) => {
                if let Some(Some(n_slot)) = self.nodes.get_mut(n) {
                    n_slot.prev = slot.prev;
                }
            }
            None => self.tail = slot.prev,
        }
        Some(slot)
    }
}

/// 16-shard cache-line-friendly `SIEVE` byte cache for high-core-count web & storage workers.
#[derive(Debug)]
pub struct ShardedSieveCache {
    shards: [RwLock<SieveCache<Vec<u8>>>; 16],
    total_capacity: usize,
}

impl ShardedSieveCache {
    pub fn new(total_capacity: usize) -> Result<Self, DomainError> {
        if total_capacity < 16 {
            return Err(DomainError::validation(
                "invalid_sieve_capacity",
                "ShardedSieveCache capacity must be >= 16 entries",
            ));
        }
        let per_shard = total_capacity.div_ceil(16);
        let mut vec_shards = Vec::with_capacity(16);
        for _ in 0..16 {
            vec_shards.push(RwLock::new(SieveCache::new(per_shard)?));
        }
        let shards: [RwLock<SieveCache<Vec<u8>>>; 16] = vec_shards
            .try_into()
            .unwrap_or_else(|_| unreachable!("exact 16 shards"));
        Ok(Self {
            shards,
            total_capacity: per_shard * 16,
        })
    }

    pub const fn total_capacity(&self) -> usize {
        self.total_capacity
    }

    /// Read path takes **only a shared `RwLock::read()`** because `SIEVE` updates `AtomicBool`!
    pub fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        let idx = Self::shard_index(key);
        self.shards[idx]
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
    }

    pub fn insert(&self, key: Vec<u8>, value: Vec<u8>) -> Option<Vec<u8>> {
        let idx = Self::shard_index(&key);
        self.shards[idx]
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, value)
    }

    pub fn remove(&self, key: &[u8]) -> Option<Vec<u8>> {
        let idx = Self::shard_index(key);
        self.shards[idx]
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key)
    }

    pub fn len(&self) -> usize {
        self.shards
            .iter()
            .map(|s| s.read().unwrap_or_else(PoisonError::into_inner).len())
            .sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn shard_index(key: &[u8]) -> usize {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        for &b in key {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        (h as usize) & 15
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sieve_hand_retains_visited_hot_items_and_quickly_demotes_one_hit_wonders() {
        assert!(SieveCache::<u32>::new(0).is_err());
        let mut cache = SieveCache::new(3).expect("capacity 3");
        cache.insert(b"k1".to_vec(), 10);
        cache.insert(b"k2".to_vec(), 20);
        cache.insert(b"k3".to_vec(), 30);

        assert_eq!(cache.get(b"k1"), Some(10));
        assert_eq!(cache.get(b"k3"), Some(30));

        cache.insert(b"k4".to_vec(), 40);
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get(b"k2"), None, "unvisited k2 must be evicted first");
        assert_eq!(cache.get(b"k1"), Some(10));
        assert_eq!(cache.get(b"k3"), Some(30));
        assert_eq!(cache.get(b"k4"), Some(40));
    }

    #[test]
    fn sharded_sieve_cache_supports_shared_lock_reads_updates_and_removals() {
        let sharded = ShardedSieveCache::new(64).expect("64 total entries");
        for i in 0..80_u32 {
            sharded.insert(format!("route:{i}").into_bytes(), i.to_le_bytes().to_vec());
            if i < 8 {
                let _ = sharded.get(format!("route:{i}").as_bytes());
            }
        }
        assert!(sharded.len() <= sharded.total_capacity());
        assert!(!sharded.is_empty());
        sharded.insert(b"pinned".to_vec(), b"v1".to_vec());
        assert_eq!(sharded.remove(b"pinned"), Some(b"v1".to_vec()));
    }
}
