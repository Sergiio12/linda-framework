//! Einziger-Friedman-Manes **W-TinyLFU** Scan-Resistant Multi-Tier L1 Cache
//! (`linda_core::wtinylfu_cache`).
//!
//! Combines a Window LRU + Segmented Main LRU (`Probationary` + `Protected`) with a
//! periodically halved Count-Min Frequency Sketch so full-table/analytics scans of
//! millions of one-hit-wonder keys never evict hot working-set entries.

use crate::architecture::DomainError;
use crate::consistent_sharding::hash64_deterministic;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

/// Snapshot of W-TinyLFU L1 cache telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WTinyLfuStats {
    pub hits: u64,
    pub misses: u64,
    pub rejected_admissions: u64,
    pub sketch_halvings: u64,
    pub resident_entries: usize,
}

/// Clean Architecture port for scan-resistant L1 in-memory caching.
pub trait TieredCachePort<V>: Send + Sync {
    fn get(&self, key: &str) -> Option<V>;
    fn put(&self, key: String, value: V);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SegmentKind {
    Window,
    Probationary,
    Protected,
}

struct CacheInner<V> {
    entries: BTreeMap<String, (V, SegmentKind)>,
    window_lru: VecDeque<String>,
    probationary_lru: VecDeque<String>,
    protected_lru: VecDeque<String>,
    freq_rows: [Vec<u8>; 4],
    sketch_width: usize,
    ops_since_halving: usize,
    halving_interval: usize,
    hits: u64,
    misses: u64,
    rejected_admissions: u64,
    sketch_halvings: u64,
}

impl<V> CacheInner<V> {
    const SEEDS: [u64; 4] = [
        0x9e37_79b9_7f4a_7c15,
        0xc2b2_ae3d_27d4_eb4f,
        0x1656_67b1_9e37_79f9,
        0x85eb_ca77_c2b2_ae63,
    ];

    fn record_access(&mut self, key: &str) {
        let kh = hash64_deterministic(key.as_bytes());
        for (row_idx, seed) in Self::SEEDS.iter().enumerate() {
            let mixed = kh.wrapping_add(*seed).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let col = ((mixed ^ (mixed >> 29)) as usize) % self.sketch_width;
            self.freq_rows[row_idx][col] = self.freq_rows[row_idx][col].saturating_add(1).min(15);
        }
        self.ops_since_halving += 1;
        if self.ops_since_halving >= self.halving_interval {
            for row in &mut self.freq_rows {
                for cell in row.iter_mut() {
                    *cell >>= 1;
                }
            }
            self.ops_since_halving = 0;
            self.sketch_halvings += 1;
        }
    }

    fn estimate_freq(&self, key: &str) -> u8 {
        let kh = hash64_deterministic(key.as_bytes());
        let mut min_f = u8::MAX;
        for (row_idx, seed) in Self::SEEDS.iter().enumerate() {
            let mixed = kh.wrapping_add(*seed).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let col = ((mixed ^ (mixed >> 29)) as usize) % self.sketch_width;
            min_f = min_f.min(self.freq_rows[row_idx][col]);
        }
        min_f
    }

    fn remove_from_deque(deque: &mut VecDeque<String>, key: &str) {
        if let Some(pos) = deque.iter().position(|k| k == key) {
            deque.remove(pos);
        }
    }

    fn touch_existing(&mut self, key: &str, protected_cap: usize) {
        let Some((_, seg)) = self.entries.get(key).map(|(v, s)| (v, *s)) else {
            return;
        };
        match seg {
            SegmentKind::Window => {
                Self::remove_from_deque(&mut self.window_lru, key);
                self.window_lru.push_back(key.to_owned());
            }
            SegmentKind::Protected => {
                Self::remove_from_deque(&mut self.protected_lru, key);
                self.protected_lru.push_back(key.to_owned());
            }
            SegmentKind::Probationary => {
                Self::remove_from_deque(&mut self.probationary_lru, key);
                if let Some(entry) = self.entries.get_mut(key) {
                    entry.1 = SegmentKind::Protected;
                }
                self.protected_lru.push_back(key.to_owned());
                if self.protected_lru.len() > protected_cap {
                    if let Some(demoted) = self.protected_lru.pop_front() {
                        if let Some(entry) = self.entries.get_mut(&demoted) {
                            entry.1 = SegmentKind::Probationary;
                        }
                        self.probationary_lru.push_back(demoted);
                    }
                }
            }
        }
    }
}

/// Thread-safe scan-resistant **W-TinyLFU** L1 cache (`capacity >= 4`).
pub struct WTinyLfuCache<V: Clone> {
    window_cap: usize,
    main_cap: usize,
    protected_cap: usize,
    inner: Mutex<CacheInner<V>>,
}

impl<V: Clone> WTinyLfuCache<V> {
    pub fn new(total_capacity: usize) -> Result<Self, DomainError> {
        if total_capacity < 4 {
            return Err(DomainError::validation(
                "wtinylfu.capacity_too_small",
                "WTinyLfuCache capacity must be >= 4",
            ));
        }
        let window_cap = (total_capacity / 5).max(1);
        let main_cap = (total_capacity - window_cap).max(2);
        let protected_cap = ((main_cap * 4) / 5).clamp(1, main_cap - 1);
        let sketch_width = (total_capacity * 8).max(64);
        let halving_interval = (total_capacity * 10).max(64);

        Ok(Self {
            window_cap,
            main_cap,
            protected_cap,
            inner: Mutex::new(CacheInner {
                entries: BTreeMap::new(),
                window_lru: VecDeque::with_capacity(window_cap + 1),
                probationary_lru: VecDeque::with_capacity(main_cap),
                protected_lru: VecDeque::with_capacity(protected_cap + 1),
                freq_rows: [
                    vec![0u8; sketch_width],
                    vec![0u8; sketch_width],
                    vec![0u8; sketch_width],
                    vec![0u8; sketch_width],
                ],
                sketch_width,
                ops_since_halving: 0,
                halving_interval,
                hits: 0,
                misses: 0,
                rejected_admissions: 0,
                sketch_halvings: 0,
            }),
        })
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<V> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.record_access(key);
        if let Some((val, _)) = guard.entries.get(key).cloned() {
            guard.hits += 1;
            guard.touch_existing(key, self.protected_cap);
            Some(val)
        } else {
            guard.misses += 1;
            None
        }
    }

    pub fn put(&self, key: impl Into<String>, value: V) {
        let k = key.into();
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.record_access(&k);

        if let Some(existing) = guard.entries.get_mut(&k) {
            existing.0 = value;
            guard.touch_existing(&k, self.protected_cap);
            return;
        }

        guard
            .entries
            .insert(k.clone(), (value, SegmentKind::Window));
        guard.window_lru.push_back(k);

        if guard.window_lru.len() > self.window_cap {
            if let Some(candidate) = guard.window_lru.pop_front() {
                let main_resident = guard.probationary_lru.len() + guard.protected_lru.len();
                if main_resident < self.main_cap {
                    if let Some(entry) = guard.entries.get_mut(&candidate) {
                        entry.1 = SegmentKind::Probationary;
                    }
                    guard.probationary_lru.push_back(candidate);
                } else if let Some(victim) = guard.probationary_lru.front().cloned() {
                    let cand_freq = guard.estimate_freq(&candidate);
                    let victim_freq = guard.estimate_freq(&victim);
                    if cand_freq > victim_freq {
                        guard.probationary_lru.pop_front();
                        guard.entries.remove(&victim);
                        if let Some(entry) = guard.entries.get_mut(&candidate) {
                            entry.1 = SegmentKind::Probationary;
                        }
                        guard.probationary_lru.push_back(candidate);
                    } else {
                        guard.entries.remove(&candidate);
                        guard.rejected_admissions += 1;
                    }
                }
            }
        }
    }

    #[must_use]
    pub fn stats(&self) -> WTinyLfuStats {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        WTinyLfuStats {
            hits: guard.hits,
            misses: guard.misses,
            rejected_admissions: guard.rejected_admissions,
            sketch_halvings: guard.sketch_halvings,
            resident_entries: guard.entries.len(),
        }
    }
}

impl<V: Clone + Send + Sync> TieredCachePort<V> for WTinyLfuCache<V> {
    fn get(&self, key: &str) -> Option<V> {
        Self::get(self, key)
    }

    fn put(&self, key: String, value: V) {
        Self::put(self, key, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wtinylfu_protects_hot_working_set_against_one_hit_wonder_full_table_scan() {
        let cache = WTinyLfuCache::new(16).expect("valid W-TinyLFU cache");
        for i in 0..10 {
            let k = format!("hot-key-{i}");
            cache.put(&k, i);
            for _ in 0..6 {
                assert_eq!(cache.get(&k), Some(i));
            }
        }

        for scan_id in 0..200 {
            cache.put(format!("cold-scan-{scan_id}"), 9_999);
        }

        let mut retained_hot = 0usize;
        for i in 0..10 {
            if cache.get(&format!("hot-key-{i}")) == Some(i) {
                retained_hot += 1;
            }
        }
        assert!(
            retained_hot >= 8,
            "W-TinyLFU must shield hot working set from sequential scan pollution (retained {retained_hot}/10)"
        );
        assert!(cache.stats().rejected_admissions >= 100);
        assert!(cache.stats().resident_entries <= 16);
    }

    #[test]
    fn wtinylfu_promotes_repeat_keys_and_ages_frequency_sketch_via_halving() {
        let cache = WTinyLfuCache::new(8).expect("valid W-TinyLFU cache");
        for round in 0..120 {
            let k = format!("tenant-cfg-{}", round % 6);
            cache.put(&k, round);
            let _ = cache.get(&k);
        }
        let st = cache.stats();
        assert!(
            st.sketch_halvings >= 1,
            "frequency sketch must age via periodic halving"
        );
        assert!(st.resident_entries <= 8);
        assert!(WTinyLfuCache::<u8>::new(2).is_err());
    }
}
