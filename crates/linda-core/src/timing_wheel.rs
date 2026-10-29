//! Varghese-Lauck $O(1)$ Hierarchical / Hashed Wheel Timer (`linda_core::timing_wheel`).
//!
//! Schedules, cancels, and expires millions of request timeouts, retry backoffs, and
//! session heartbeats in $O(1)$ amortized time without binary-heap pointer chasing.

use crate::architecture::DomainError;
use std::collections::BTreeSet;
use std::sync::Mutex;

/// Opaque handle identifying a scheduled timer entry in [`HashedTimingWheel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimerTaskId(pub u64);

/// Clean Architecture port for deterministic $O(1)$ deadline scheduling.
pub trait TimerSchedulerPort<T>: Send + Sync {
    fn schedule_after(&self, delay_ms: u64, payload: T) -> Result<TimerTaskId, DomainError>;
    fn cancel(&self, task_id: TimerTaskId) -> bool;
}

struct WheelEntry<T> {
    id: TimerTaskId,
    deadline_ms: u64,
    remaining_rounds: u64,
    payload: T,
}

struct WheelState<T> {
    current_tick: u64,
    start_ms: u64,
    next_id: u64,
    buckets: Vec<Vec<WheelEntry<T>>>,
    scheduled_ids: BTreeSet<TimerTaskId>,
    cancelled: BTreeSet<TimerTaskId>,
    active_count: usize,
}

/// Power-of-two Hashed Wheel Timer (`tick_ms >= 1`, `wheel_slots` power of two in `16..=4096`).
pub struct HashedTimingWheel<T> {
    tick_ms: u64,
    wheel_slots: usize,
    slot_mask: usize,
    state: Mutex<WheelState<T>>,
}

impl<T> HashedTimingWheel<T> {
    pub fn new(tick_ms: u64, wheel_slots: usize, start_ms: u64) -> Result<Self, DomainError> {
        if tick_ms == 0 || !(16..=4_096).contains(&wheel_slots) || !wheel_slots.is_power_of_two() {
            return Err(DomainError::validation(
                "wheel.invalid_parameters",
                "tick_ms >= 1 and power-of-two wheel_slots in 16..=4096 required",
            ));
        }
        let mut buckets = Vec::with_capacity(wheel_slots);
        for _ in 0..wheel_slots {
            buckets.push(Vec::new());
        }
        Ok(Self {
            tick_ms,
            wheel_slots,
            slot_mask: wheel_slots - 1,
            state: Mutex::new(WheelState {
                current_tick: 0,
                start_ms,
                next_id: 1,
                buckets,
                scheduled_ids: BTreeSet::new(),
                cancelled: BTreeSet::new(),
                active_count: 0,
            }),
        })
    }

    pub fn schedule_at(&self, deadline_ms: u64, payload: T) -> Result<TimerTaskId, DomainError> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let id = TimerTaskId(guard.next_id);
        guard.next_id += 1;

        let raw_ticks = deadline_ms
            .saturating_sub(guard.start_ms)
            .div_ceil(self.tick_ms);
        let target_tick = raw_ticks.max(guard.current_tick + 1);
        let slot = (target_tick as usize) & self.slot_mask;
        let remaining_rounds = (target_tick - guard.current_tick - 1) / (self.wheel_slots as u64);

        guard.buckets[slot].push(WheelEntry {
            id,
            deadline_ms,
            remaining_rounds,
            payload,
        });
        guard.scheduled_ids.insert(id);
        guard.active_count += 1;
        Ok(id)
    }

    pub fn cancel_task(&self, task_id: TimerTaskId) -> bool {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !guard.scheduled_ids.remove(&task_id) {
            return false;
        }
        guard.cancelled.insert(task_id);
        guard.active_count = guard.active_count.saturating_sub(1);
        true
    }

    /// Advances the wheel clock to `now_ms`, draining all expired `(TimerTaskId, T)` payloads
    /// ordered by `(deadline_ms, TimerTaskId)`.
    pub fn advance_to(&self, now_ms: u64) -> Vec<(TimerTaskId, T)> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let target_tick = now_ms.saturating_sub(guard.start_ms) / self.tick_ms;
        if target_tick <= guard.current_tick {
            return Vec::new();
        }

        let mut fired_with_deadline: Vec<(u64, TimerTaskId, T)> = Vec::new();
        let ticks_delta = target_tick - guard.current_tick;
        let slots_u64 = self.wheel_slots as u64;

        // O(wheel_slots) fast-forward when jumping across multiple full wheel revolutions!
        if ticks_delta > slots_u64 {
            let full_revs = (ticks_delta - 1) / slots_u64;
            for _ in 0..full_revs {
                for step in 1..=slots_u64 {
                    let slot = ((guard.current_tick + step) as usize) & self.slot_mask;
                    let old_entries = std::mem::take(&mut guard.buckets[slot]);
                    for mut entry in old_entries {
                        if guard.cancelled.remove(&entry.id) {
                            continue;
                        }
                        if entry.remaining_rounds == 0 {
                            guard.scheduled_ids.remove(&entry.id);
                            guard.active_count = guard.active_count.saturating_sub(1);
                            fired_with_deadline.push((entry.deadline_ms, entry.id, entry.payload));
                        } else {
                            entry.remaining_rounds -= 1;
                            guard.buckets[slot].push(entry);
                        }
                    }
                }
                guard.current_tick += slots_u64;
                if guard.active_count == 0 {
                    guard.current_tick = target_tick;
                    break;
                }
            }
        }

        while guard.current_tick < target_tick {
            guard.current_tick += 1;
            let slot = (guard.current_tick as usize) & self.slot_mask;
            let old_entries = std::mem::take(&mut guard.buckets[slot]);
            for mut entry in old_entries {
                if guard.cancelled.remove(&entry.id) {
                    continue;
                }
                if entry.remaining_rounds == 0 {
                    guard.scheduled_ids.remove(&entry.id);
                    guard.active_count = guard.active_count.saturating_sub(1);
                    fired_with_deadline.push((entry.deadline_ms, entry.id, entry.payload));
                } else {
                    entry.remaining_rounds -= 1;
                    guard.buckets[slot].push(entry);
                }
            }
        }

        fired_with_deadline.sort_by_key(|(dl, id, _)| (*dl, *id));
        fired_with_deadline
            .into_iter()
            .map(|(_, id, payload)| (id, payload))
            .collect()
    }

    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .active_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_wheel_schedules_and_fires_single_and_multi_round_deadlines_in_order() {
        let wheel = HashedTimingWheel::new(10, 16, 1_000).expect("valid wheel");
        let id_multi = wheel.schedule_at(1_350, "multi-round-350ms").unwrap();
        let id_short = wheel.schedule_at(1_025, "short-25ms").unwrap();
        let id_mid = wheel.schedule_at(1_160, "one-full-round-160ms").unwrap();

        assert_eq!(wheel.pending_count(), 3);
        assert!(wheel.advance_to(1_015).is_empty());

        let fired_1 = wheel.advance_to(1_030);
        assert_eq!(fired_1, vec![(id_short, "short-25ms")]);

        let fired_2 = wheel.advance_to(1_200);
        assert_eq!(fired_2, vec![(id_mid, "one-full-round-160ms")]);

        let fired_3 = wheel.advance_to(1_360);
        assert_eq!(fired_3, vec![(id_multi, "multi-round-350ms")]);
        assert_eq!(wheel.pending_count(), 0);
    }

    #[test]
    fn timing_wheel_cancels_tasks_and_handles_large_idle_time_jumps() {
        let wheel = HashedTimingWheel::new(5, 64, 0).expect("valid wheel");
        let t1 = wheel.schedule_at(50, 101u32).unwrap();
        let t2 = wheel.schedule_at(5_000, 202u32).unwrap();

        assert!(wheel.cancel_task(t1));
        assert!(!wheel.cancel_task(t1));

        let expired = wheel.advance_to(10_000);
        assert_eq!(expired, vec![(t2, 202u32)]);
        assert_eq!(wheel.pending_count(), 0);
        assert!(HashedTimingWheel::<u8>::new(10, 15, 0).is_err());
    }
}
