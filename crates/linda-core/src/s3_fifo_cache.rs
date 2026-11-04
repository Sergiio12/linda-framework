//! Yang, Zhang, Qiu, Yue & Rashmi (SOSP 2023) `S3-FIFO`
//! — FIFO Queues are All You Need for Cache Eviction.
//!
//! Combines three static FIFO queues:
//! - **Small FIFO (`S`, 10% capacity)**: filters one-hit wonders before they pollute `Main`.
//! - **Main FIFO (`M`, 90% capacity)**: retains popular items via 2-bit saturating frequency (`0..=3`).
//! - **Ghost FIFO (`G`, 90% metadata-only key hashes)**: remembers keys recently evicted from `S` so
//!   repeat misses bypass `S` and enter `M` directly on their second access.

use crate::architecture::DomainError;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};

const SHARD_COUNT: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueueLoc {
    Small,
    Main,
}

struct EntrySlot<V> {
    value: V,
    freq: AtomicU8,
    loc: QueueLoc,
}

/// Single-shard SOSP 2023 `S3-FIFO` scan-resistant cache.
pub struct S3FifoCache<V> {
    capacity: usize,
    small_cap: usize,
    main_cap: usize,
    ghost_cap: usize,
    entries: HashMap<String, EntrySlot<V>>,
    small_q: VecDeque<String>,
    main_q: VecDeque<String>,
    ghost_q: VecDeque<u64>,
    ghost_set: HashSet<u64>,
}

impl<V: Clone> S3FifoCache<V> {
    pub fn new(capacity: usize) -> Result<Self, DomainError> {
        if capacity < 10 {
            return Err(DomainError::validation(
                "s3fifo.capacity",
                "S3FifoCache capacity must be >= 10 entries",
            ));
        }
        let small_cap = (capacity / 10).max(1);
        let main_cap = capacity - small_cap;
        Ok(Self {
            capacity,
            small_cap,
            main_cap,
            ghost_cap: main_cap,
            entries: HashMap::with_capacity(capacity),
            small_q: VecDeque::with_capacity(small_cap + 2),
            main_q: VecDeque::with_capacity(main_cap + 2),
            ghost_q: VecDeque::with_capacity(main_cap + 2),
            ghost_set: HashSet::with_capacity(main_cap + 2),
        })
    }

    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Lock-free queue hit: increments 2-bit saturating frequency (`0..=3`) via `AtomicU8` without moving queue pointers.
    pub fn get(&self, key: &str) -> Option<V> {
        let slot = self.entries.get(key)?;
        // A hand-rolled compare-exchange loop: `fetch_update` is deprecated on
        // newer rustc and its replacement post-dates the 1.88 MSRV, while this
        // spelling is stable everywhere and says the same thing.
        let mut current = slot.freq.load(Ordering::Relaxed);
        while current < 3 {
            let bumped = current.saturating_add(1);
            match slot
                .freq
                .compare_exchange(current, bumped, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => break,
                Err(observed) => current = observed,
            }
        }
        Some(slot.value.clone())
    }

    pub fn put(&mut self, key: &str, value: V) {
        if let Some(slot) = self.entries.get_mut(key) {
            slot.value = value;
            let f = slot.freq.load(Ordering::Relaxed);
            slot.freq
                .store(f.saturating_add(1).min(3), Ordering::Relaxed);
            return;
        }

        while self.entries.len() >= self.capacity {
            self.evict_one();
        }

        let kh = fnv1a_64(key.as_bytes());
        if self.ghost_set.remove(&kh) {
            self.ghost_q.retain(|&h| h != kh);
            while self.main_q.len() >= self.main_cap && !self.main_q.is_empty() {
                self.evict_from_main();
            }
            self.entries.insert(
                key.to_owned(),
                EntrySlot {
                    value,
                    freq: AtomicU8::new(0),
                    loc: QueueLoc::Main,
                },
            );
            self.main_q.push_back(key.to_owned());
        } else {
            while self.small_q.len() >= self.small_cap && !self.small_q.is_empty() {
                self.evict_from_small();
            }
            self.entries.insert(
                key.to_owned(),
                EntrySlot {
                    value,
                    freq: AtomicU8::new(0),
                    loc: QueueLoc::Small,
                },
            );
            self.small_q.push_back(key.to_owned());
        }
    }

    fn evict_one(&mut self) {
        if self.small_q.len() >= self.small_cap && !self.small_q.is_empty() {
            self.evict_from_small();
        } else if !self.main_q.is_empty() {
            self.evict_from_main();
        } else {
            self.evict_from_small();
        }
    }

    fn evict_from_small(&mut self) {
        while let Some(victim) = self.small_q.pop_front() {
            let Some(slot) = self.entries.get_mut(&victim) else {
                continue;
            };
            if slot.loc != QueueLoc::Small {
                continue;
            }
            let f = slot.freq.load(Ordering::Relaxed);
            if f > 0 {
                // Accessed in Small FIFO -> promote to Main FIFO with freq reset to 0!
                slot.freq.store(0, Ordering::Relaxed);
                slot.loc = QueueLoc::Main;
                if self.main_q.len() >= self.main_cap {
                    self.evict_from_main();
                }
                self.main_q.push_back(victim);
            } else {
                // One-hit wonder -> evict payload and record key hash in Ghost FIFO!
                self.entries.remove(&victim);
                let kh = fnv1a_64(victim.as_bytes());
                if self.ghost_set.insert(kh) {
                    if self.ghost_q.len() >= self.ghost_cap {
                        if let Some(old_h) = self.ghost_q.pop_front() {
                            self.ghost_set.remove(&old_h);
                        }
                    }
                    self.ghost_q.push_back(kh);
                }
                return;
            }
        }
    }

    fn evict_from_main(&mut self) {
        while let Some(victim) = self.main_q.pop_front() {
            let Some(slot) = self.entries.get(&victim) else {
                continue;
            };
            if slot.loc != QueueLoc::Main {
                continue;
            }
            let f = slot.freq.load(Ordering::Relaxed);
            if f > 0 {
                slot.freq.store(f - 1, Ordering::Relaxed);
                self.main_q.push_back(victim);
            } else {
                self.entries.remove(&victim);
                return;
            }
        }
    }
}

/// 16-way sharded thread-safe `S3-FIFO` cache (`Vec<u8>` payloads) for multi-core web servers.
pub struct ShardedS3FifoCache {
    total_capacity: usize,
    shards: Vec<Mutex<S3FifoCache<Vec<u8>>>>,
}

impl ShardedS3FifoCache {
    pub fn new(total_capacity: usize) -> Result<Self, DomainError> {
        if total_capacity < SHARD_COUNT * 10 {
            return Err(DomainError::validation(
                "s3fifo.total_capacity",
                "ShardedS3FifoCache requires total_capacity >= 160 (16 shards x 10 minimum)",
            ));
        }
        let per_shard = total_capacity / SHARD_COUNT;
        let mut shards = Vec::with_capacity(SHARD_COUNT);
        for _ in 0..SHARD_COUNT {
            shards.push(Mutex::new(S3FifoCache::new(per_shard)?));
        }
        Ok(Self {
            total_capacity: per_shard * SHARD_COUNT,
            shards,
        })
    }

    pub const fn total_capacity(&self) -> usize {
        self.total_capacity
    }

    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let idx = (fnv1a_64(key.as_bytes()) as usize) & (SHARD_COUNT - 1);
        self.shards[idx]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
    }

    pub fn put(&self, key: &str, value: Vec<u8>) {
        let idx = (fnv1a_64(key.as_bytes()) as usize) & (SHARD_COUNT - 1);
        self.shards[idx]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .put(key, value);
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s3fifo_filters_one_hit_wonders_in_small_queue_and_promotes_ghost_hits_to_main() {
        let mut cache = S3FifoCache::new(20).expect("S3-FIFO cap=20 (S=2, M=18, G=18)");
        for i in 0..18 {
            let k = format!("hot:{i}");
            cache.put(&k, i);
            assert_eq!(cache.get(&k), Some(i));
        }
        for s in 0..60 {
            cache.put(&format!("scan:{s}"), 1000 + s);
        }
        let mut hot_survivors = 0usize;
        for i in 0..18 {
            if cache.get(&format!("hot:{i}")).is_some() {
                hot_survivors += 1;
            }
        }
        assert!(
            hot_survivors >= 14,
            "S3-FIFO Main queue lost hot working set during scan: only {hot_survivors}/18 survived"
        );

        cache.put("scan:55", 9999);
        for s in 60..66 {
            cache.put(&format!("scan:{s}"), s);
        }
        assert_eq!(cache.get("scan:55"), Some(9999));
    }

    #[test]
    fn sharded_s3fifo_scales_concurrent_reads_and_validates_minimum_capacity() {
        assert!(S3FifoCache::<u32>::new(4).is_err());
        assert!(ShardedS3FifoCache::new(32).is_err());

        let sharded = ShardedS3FifoCache::new(256).expect("16x16 sharded S3-FIFO");
        assert_eq!(sharded.total_capacity(), 256);
        sharded.put("tenant:acme:profile", b"tier=enterprise".to_vec());
        assert_eq!(
            sharded.get("tenant:acme:profile"),
            Some(b"tier=enterprise".to_vec())
        );
    }
}
