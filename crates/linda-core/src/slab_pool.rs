//! Zero-Fragmentation Generation-Indexed Slab Object Pool (`linda_core::slab_pool`).
//!
//! Pre-allocates contiguous reusable slots guarded by 32-bit ABA-proof generation
//! counters, eliminating allocator contention on hot request/buffer paths and catching
//! stale or double-freed handles deterministically.

use crate::architecture::DomainError;
use std::sync::Mutex;

/// Opaque generation-checked handle into a [`SlabObjectPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SlabHandle {
    slot_idx: u32,
    generation: u32,
}

impl SlabHandle {
    #[must_use]
    pub const fn slot_index(self) -> u32 {
        self.slot_idx
    }

    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

/// Telemetry snapshot for a [`SlabObjectPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlabPoolStats {
    pub capacity: usize,
    pub in_use: usize,
    pub free_slots: usize,
    pub peak_in_use: usize,
    pub stale_handle_rejections: u64,
}

/// Clean Architecture port for bounded generation-safe slab object pooling.
pub trait ObjectPoolPort<T>: Send + Sync {
    fn acquire(&self, initial: T) -> Result<SlabHandle, DomainError>;
    fn release(&self, handle: SlabHandle) -> Result<T, DomainError>;
    fn stats(&self) -> SlabPoolStats;
}

struct SlabEntry<T> {
    generation: u32,
    value: Option<T>,
}

struct SlabInner<T> {
    entries: Vec<SlabEntry<T>>,
    free_stack: Vec<u32>,
    in_use: usize,
    peak_in_use: usize,
    stale_handle_rejections: u64,
}

/// Thread-safe contiguous slab allocator with O(1) free-list and ABA generation protection.
pub struct SlabObjectPool<T> {
    capacity: usize,
    inner: Mutex<SlabInner<T>>,
}

impl<T> SlabObjectPool<T> {
    pub fn new(capacity: usize) -> Result<Self, DomainError> {
        if !(1..=65_536).contains(&capacity) {
            return Err(DomainError::validation(
                "slab.invalid_capacity",
                "SlabObjectPool capacity must be in 1..=65536",
            ));
        }
        let mut entries = Vec::with_capacity(capacity);
        let mut free_stack = Vec::with_capacity(capacity);
        for idx in (0..capacity).rev() {
            free_stack.push(idx as u32);
        }
        for _ in 0..capacity {
            entries.push(SlabEntry {
                generation: 1,
                value: None,
            });
        }
        Ok(Self {
            capacity,
            inner: Mutex::new(SlabInner {
                entries,
                free_stack,
                in_use: 0,
                peak_in_use: 0,
                stale_handle_rejections: 0,
            }),
        })
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn with_slot_mut<R, F>(&self, handle: SlabHandle, f: F) -> Result<R, DomainError>
    where
        F: FnOnce(&mut T) -> R,
    {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let idx = handle.slot_idx as usize;
        let valid = guard
            .entries
            .get(idx)
            .is_some_and(|e| e.generation == handle.generation && e.value.is_some());
        if !valid {
            guard.stale_handle_rejections += 1;
            return Err(DomainError::conflict(
                "slab.stale_handle",
                "SlabHandle generation mismatch or already released",
            ));
        }
        let Some(val) = guard.entries[idx].value.as_mut() else {
            return Err(DomainError::conflict(
                "slab.stale_handle",
                "SlabHandle slot value already vacant",
            ));
        };
        Ok(f(val))
    }
}

impl<T: Send> ObjectPoolPort<T> for SlabObjectPool<T> {
    fn acquire(&self, initial: T) -> Result<SlabHandle, DomainError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(slot_idx) = guard.free_stack.pop() else {
            return Err(DomainError::rate_limited(format!(
                "SlabObjectPool capacity ({}) exhausted",
                self.capacity
            )));
        };
        let entry = &mut guard.entries[slot_idx as usize];
        entry.value = Some(initial);
        let generation = entry.generation;
        guard.in_use += 1;
        if guard.in_use > guard.peak_in_use {
            guard.peak_in_use = guard.in_use;
        }
        Ok(SlabHandle {
            slot_idx,
            generation,
        })
    }

    fn release(&self, handle: SlabHandle) -> Result<T, DomainError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let idx = handle.slot_idx as usize;
        let valid = guard
            .entries
            .get(idx)
            .is_some_and(|e| e.generation == handle.generation && e.value.is_some());
        if !valid {
            guard.stale_handle_rejections += 1;
            return Err(DomainError::conflict(
                "slab.stale_handle",
                "SlabHandle generation mismatch or double release",
            ));
        }
        let entry = &mut guard.entries[idx];
        let Some(val) = entry.value.take() else {
            return Err(DomainError::conflict(
                "slab.stale_handle",
                "SlabHandle slot value already released",
            ));
        };
        entry.generation = entry.generation.wrapping_add(1).max(1);
        guard.in_use -= 1;
        guard.free_stack.push(handle.slot_idx);
        Ok(val)
    }

    fn stats(&self) -> SlabPoolStats {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        SlabPoolStats {
            capacity: self.capacity,
            in_use: guard.in_use,
            free_slots: guard.free_stack.len(),
            peak_in_use: guard.peak_in_use,
            stale_handle_rejections: guard.stale_handle_rejections,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_freed_slots_bumps_aba_generation_and_rejects_stale_handles() {
        let pool = SlabObjectPool::<Vec<u8>>::new(4).expect("valid slab");
        let h1 = pool.acquire(vec![1, 2, 3]).unwrap();
        pool.with_slot_mut(h1, |buf| buf.push(4)).unwrap();

        let reclaimed = pool.release(h1).unwrap();
        assert_eq!(reclaimed, vec![1, 2, 3, 4]);

        // Re-acquiring the same slot increments its generation so stale `h1` is rejected!
        let h2 = pool.acquire(vec![9]).unwrap();
        assert_eq!(h1.slot_index(), h2.slot_index());
        assert_ne!(h1.generation(), h2.generation());
        assert!(pool.with_slot_mut(h1, |_| ()).is_err());
        assert!(pool.release(h1).is_err());
        assert_eq!(pool.stats().stale_handle_rejections, 2);
    }

    #[test]
    fn enforces_bounded_slab_capacity_and_tracks_peak_occupancy() {
        let pool = SlabObjectPool::<u64>::new(2).expect("valid slab");
        let a = pool.acquire(10).unwrap();
        let _b = pool.acquire(20).unwrap();
        assert!(pool.acquire(30).is_err());
        pool.release(a).unwrap();
        let stats = pool.stats();
        assert_eq!(stats.capacity, 2);
        assert_eq!(stats.in_use, 1);
        assert_eq!(stats.peak_in_use, 2);
    }
}
