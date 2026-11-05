//! Deficit Round-Robin (`DRR`) / Weighted Fair Queuing (`WFQ`) Multi-Tenant Scheduler
//! (`linda_core::fair_scheduler`).
//!
//! Isolates noisy-neighbor tenants in shared pools: each tenant receives a configurable
//! cost quantum (`1..=10_000`) and bounded queue depth (`1..=65_536`), dispatching active
//! tenants in $O(1)$ per step while idle tenants consume zero CPU cycles.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

/// Ticket returned when [`DeficitRoundRobinScheduler`] dispatches a tenant work item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FairDispatchTicket<T> {
    pub tenant_id: String,
    pub cost_units: u32,
    pub remaining_deficit: u32,
    pub payload: T,
}

/// Telemetry snapshot of the multi-tenant fair scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FairSchedulerSnapshot {
    pub active_tenants: usize,
    pub queued_items: usize,
    pub dispatched_total: u64,
    pub rejected_backpressure_total: u64,
}

/// Clean Architecture port for weighted multi-tenant work scheduling.
pub trait FairQueuePort<T>: Send + Sync {
    fn set_tenant_quantum(&self, tenant_id: &str, quantum: u32) -> Result<(), DomainError>;
    fn enqueue(&self, tenant_id: &str, payload: T, cost_units: u32) -> Result<(), DomainError>;
    fn dispatch_next(&self) -> Option<FairDispatchTicket<T>>;
    fn snapshot(&self) -> FairSchedulerSnapshot;
}

struct TenantLane<T> {
    quantum: u32,
    deficit: u32,
    active: bool,
    queue: VecDeque<(u32, T)>,
}

struct DrrInner<T> {
    lanes: BTreeMap<String, TenantLane<T>>,
    active_ring: VecDeque<String>,
    current_tenant: Option<String>,
    queued_items: usize,
    dispatched_total: u64,
    rejected_backpressure_total: u64,
}

fn validate_tenant_slug(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(DomainError::validation(
            "drr.invalid_tenant",
            "Tenant ID must be 1..=64 ASCII [A-Za-z0-9_.-] characters",
        ));
    }
    Ok(trimmed.to_owned())
}

/// Thread-safe Deficit Round-Robin (`DRR`) scheduler isolating noisy-neighbor tenants.
pub struct DeficitRoundRobinScheduler<T> {
    default_quantum: u32,
    max_per_tenant_depth: usize,
    inner: Mutex<DrrInner<T>>,
}

impl<T> DeficitRoundRobinScheduler<T> {
    pub fn new(default_quantum: u32, max_per_tenant_depth: usize) -> Result<Self, DomainError> {
        if !(1..=10_000).contains(&default_quantum) {
            return Err(DomainError::validation(
                "drr.invalid_quantum",
                "default_quantum must be in 1..=10000",
            ));
        }
        if !(1..=65_536).contains(&max_per_tenant_depth) {
            return Err(DomainError::validation(
                "drr.invalid_depth",
                "max_per_tenant_depth must be in 1..=65536",
            ));
        }
        Ok(Self {
            default_quantum,
            max_per_tenant_depth,
            inner: Mutex::new(DrrInner {
                lanes: BTreeMap::new(),
                active_ring: VecDeque::new(),
                current_tenant: None,
                queued_items: 0,
                dispatched_total: 0,
                rejected_backpressure_total: 0,
            }),
        })
    }

    #[must_use]
    pub const fn default_quantum(&self) -> u32 {
        self.default_quantum
    }

    #[must_use]
    pub const fn max_per_tenant_depth(&self) -> usize {
        self.max_per_tenant_depth
    }
}

impl<T: Send> FairQueuePort<T> for DeficitRoundRobinScheduler<T> {
    fn set_tenant_quantum(&self, tenant_id: &str, quantum: u32) -> Result<(), DomainError> {
        let tid = validate_tenant_slug(tenant_id)?;
        if !(1..=10_000).contains(&quantum) {
            return Err(DomainError::validation(
                "drr.invalid_quantum",
                "tenant quantum must be in 1..=10000",
            ));
        }
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let lane = guard.lanes.entry(tid).or_insert_with(|| TenantLane {
            quantum,
            deficit: 0,
            active: false,
            queue: VecDeque::new(),
        });
        lane.quantum = quantum;
        Ok(())
    }

    fn enqueue(&self, tenant_id: &str, payload: T, cost_units: u32) -> Result<(), DomainError> {
        let tid = validate_tenant_slug(tenant_id)?;
        if !(1..=10_000).contains(&cost_units) {
            return Err(DomainError::validation(
                "drr.invalid_cost",
                "cost_units must be in 1..=10000",
            ));
        }
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let default_q = self.default_quantum;
        let max_depth = self.max_per_tenant_depth;

        let activate = {
            let lane = guard
                .lanes
                .entry(tid.clone())
                .or_insert_with(|| TenantLane {
                    quantum: default_q,
                    deficit: 0,
                    active: false,
                    queue: VecDeque::new(),
                });
            if lane.queue.len() >= max_depth {
                guard.rejected_backpressure_total += 1;
                return Err(DomainError::rate_limited(format!(
                    "Tenant `{tid}` exceeded fair queue depth cap ({max_depth})"
                )));
            }
            lane.queue.push_back((cost_units, payload));
            if !lane.active {
                lane.active = true;
                lane.deficit = 0;
                true
            } else {
                false
            }
        };
        guard.queued_items += 1;
        if activate {
            guard.active_ring.push_back(tid);
        }
        Ok(())
    }

    fn dispatch_next(&self) -> Option<FairDispatchTicket<T>> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.queued_items == 0 {
            return None;
        }

        loop {
            if let Some(cur_id) = guard.current_tenant.clone() {
                if let Some(lane) = guard.lanes.get_mut(&cur_id) {
                    if let Some(&(cost, _)) = lane.queue.front() {
                        if cost <= lane.deficit {
                            let (c, payload) = lane.queue.pop_front()?;
                            lane.deficit -= c;
                            let rem = lane.deficit;
                            let empty = lane.queue.is_empty();
                            if empty {
                                lane.active = false;
                                lane.deficit = 0;
                                guard.current_tenant = None;
                            }
                            guard.queued_items -= 1;
                            guard.dispatched_total += 1;
                            return Some(FairDispatchTicket {
                                tenant_id: cur_id,
                                cost_units: c,
                                remaining_deficit: rem,
                                payload,
                            });
                        }
                        // Insufficient deficit for head item: rotate tenant to back of active ring.
                        guard.active_ring.push_back(cur_id);
                        guard.current_tenant = None;
                    } else {
                        lane.active = false;
                        lane.deficit = 0;
                        guard.current_tenant = None;
                    }
                } else {
                    guard.current_tenant = None;
                }
            }

            let next_id = guard.active_ring.pop_front()?;
            if let Some(lane) = guard.lanes.get_mut(&next_id) {
                if lane.queue.is_empty() {
                    lane.active = false;
                    lane.deficit = 0;
                    continue;
                }
                lane.deficit = lane.deficit.saturating_add(lane.quantum);
                guard.current_tenant = Some(next_id);
            }
        }
    }

    fn snapshot(&self) -> FairSchedulerSnapshot {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let active_tenants = guard.active_ring.len() + usize::from(guard.current_tenant.is_some());
        FairSchedulerSnapshot {
            active_tenants,
            queued_items: guard.queued_items,
            dispatched_total: guard.dispatched_total,
            rejected_backpressure_total: guard.rejected_backpressure_total,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolates_noisy_neighbor_burst_and_interleaves_weighted_tenants_fairly() {
        let sched = DeficitRoundRobinScheduler::<&'static str>::new(100, 32).expect("valid drr");
        sched.set_tenant_quantum("enterprise-vip", 200).unwrap();

        for _ in 0..10 {
            sched.enqueue("noisy-free", "noisy-job", 100).unwrap();
        }
        for _ in 0..4 {
            sched.enqueue("enterprise-vip", "vip-job", 100).unwrap();
        }

        // Round 1: noisy-free gets quantum 100 (1 item), enterprise-vip gets quantum 200 (2 items).
        let t1 = sched.dispatch_next().unwrap();
        let t2 = sched.dispatch_next().unwrap();
        let t3 = sched.dispatch_next().unwrap();
        assert_eq!(t1.tenant_id, "noisy-free");
        assert_eq!(t2.tenant_id, "enterprise-vip");
        assert_eq!(t3.tenant_id, "enterprise-vip");
    }

    #[test]
    fn enforces_per_tenant_depth_cap_without_blocking_other_tenants() {
        let sched = DeficitRoundRobinScheduler::<u32>::new(50, 2).expect("valid drr");
        sched.enqueue("tenant-a", 1, 25).unwrap();
        sched.enqueue("tenant-a", 2, 25).unwrap();
        assert!(sched.enqueue("tenant-a", 3, 25).is_err());

        // Healthy tenant-b is completely unaffected by tenant-a saturation!
        sched.enqueue("tenant-b", 99, 25).unwrap();
        assert_eq!(sched.snapshot().rejected_backpressure_total, 1);
        assert_eq!(sched.snapshot().active_tenants, 2);
    }
}
