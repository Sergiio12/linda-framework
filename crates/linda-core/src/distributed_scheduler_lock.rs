//! Distributed Cron Leader-Election, Monotonic Fencing-Token Task Locks & Topological DAG
//! Job Coordinator (`ShedLock` + `Quartz Clustered` Killer).
//!
//! Eliminates duplicate `@Scheduled` executions across horizontally scaled replicas without
//! Quartz's 11-table JDBC lock contention:
//! - [`FencedTaskLockManager`]: enforces `lock_at_least_ms` (preventing clock-skew double firing
//!   when a job finishes in <1ms), `lock_at_most_ms` (automatic crash recovery), heartbeat lease
//!   extensions, and strictly monotonic `u64` fencing tokens rejecting zombie split-brain writes.
//! - [`DagWorkflowScheduler`]: validates multi-stage cron job dependencies via Kahn's algorithm,
//!   rejecting cycles and computing deterministic parallel execution waves.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::error::Error;
use std::fmt;

/// Maximum number of tracked task locks in a single [`FencedTaskLockManager`].
pub const MAX_TRACKED_TASK_LOCKS: usize = 16_384;
/// Maximum number of nodes in a [`DagWorkflowScheduler`] topology.
pub const MAX_DAG_JOB_NODES: usize = 2_048;

/// Errors produced by distributed task locks and DAG job scheduling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedulerLockError {
    /// Invalid task identifier, owner ID, or lease bounds.
    InvalidConfiguration(String),
    /// Capacity limit reached.
    CapacityExceeded(usize),
    /// Stale or unknown fencing token presented by a superseded worker.
    StaleFencingToken {
        /// Task lock name.
        task_name: String,
        /// Token presented by the zombie worker.
        presented_token: u64,
        /// Latest monotonic token issued by the lock manager.
        current_token: u64,
    },
    /// Dependency cycle detected in a scheduled DAG workflow.
    CycleDetected(Vec<String>),
}

impl fmt::Display for SchedulerLockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(msg) => {
                write!(f, "invalid scheduler lock configuration: {msg}")
            }
            Self::CapacityExceeded(cap) => {
                write!(f, "scheduler lock capacity ({cap}) exceeded")
            }
            Self::StaleFencingToken {
                task_name,
                presented_token,
                current_token,
            } => write!(
                f,
                "stale fencing token for `{task_name}`: presented {presented_token}, current is {current_token}"
            ),
            Self::CycleDetected(nodes) => {
                write!(
                    f,
                    "cycle detected in scheduled DAG involving: {}",
                    nodes.join(", ")
                )
            }
        }
    }
}

impl Error for SchedulerLockError {}

/// Outcome of attempting to acquire a distributed scheduled-task lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockAcquireOutcome {
    /// Lock granted with a strictly increasing `fencing_token`.
    Acquired {
        /// Monotonic fencing token to pass to downstream storage mutations.
        fencing_token: u64,
        /// Timestamp (ms) until which the lock cannot be stolen unless expired.
        locked_until_ms: u64,
    },
    /// Another replica currently holds the lock (or `lock_at_least_ms` hold window is still active).
    HeldByAnother {
        /// Active owner or previous owner within the minimum hold window.
        holder_id: String,
        /// Timestamp (ms) when the lock becomes eligible again.
        locked_until_ms: u64,
    },
}

#[derive(Debug, Clone)]
struct TaskLeaseRecord {
    holder_id: String,
    fencing_token: u64,
    acquired_at_ms: u64,
    min_hold_until_ms: u64,
    max_hold_until_ms: u64,
    released: bool,
}

/// Clean Architecture port for distributed scheduled-task locking with monotonic fencing.
pub trait DistributedTaskLockPort {
    /// Attempts to acquire `task_name` for `owner_id` at `now_ms`.
    fn try_acquire(
        &mut self,
        task_name: &str,
        owner_id: &str,
        now_ms: u64,
        lock_at_least_ms: u64,
        lock_at_most_ms: u64,
    ) -> Result<LockAcquireOutcome, SchedulerLockError>;

    /// Releases `task_name` while preserving `lock_at_least_ms` anti-skew protection.
    fn release(
        &mut self,
        task_name: &str,
        fencing_token: u64,
        now_ms: u64,
    ) -> Result<u64, SchedulerLockError>;

    /// Verifies that `fencing_token` is still the authoritative token for `task_name` at `now_ms`.
    fn verify_fencing_token(
        &self,
        task_name: &str,
        fencing_token: u64,
        now_ms: u64,
    ) -> Result<(), SchedulerLockError>;
}

/// Pure-`std` distributed task lock manager surpassing `ShedLock` with monotonic fencing tokens.
#[derive(Debug, Clone)]
pub struct FencedTaskLockManager {
    max_locks: usize,
    global_fencing_seq: u64,
    leases: BTreeMap<String, TaskLeaseRecord>,
}

impl Default for FencedTaskLockManager {
    fn default() -> Self {
        Self {
            max_locks: 4_096,
            global_fencing_seq: 0,
            leases: BTreeMap::new(),
        }
    }
}

impl FencedTaskLockManager {
    /// Creates a new [`FencedTaskLockManager`] bounded by `max_locks`.
    pub fn new(max_locks: usize) -> Result<Self, SchedulerLockError> {
        if max_locks == 0 || max_locks > MAX_TRACKED_TASK_LOCKS {
            return Err(SchedulerLockError::InvalidConfiguration(format!(
                "max_locks must be in 1..={MAX_TRACKED_TASK_LOCKS}, got {max_locks}"
            )));
        }
        Ok(Self {
            max_locks,
            global_fencing_seq: 0,
            leases: BTreeMap::new(),
        })
    }

    /// Extends an active lease for long-running jobs if `fencing_token` matches and has not expired.
    pub fn extend_lease(
        &mut self,
        task_name: &str,
        fencing_token: u64,
        now_ms: u64,
        additional_ms: u64,
    ) -> Result<u64, SchedulerLockError> {
        let key = validate_name("task_name", task_name)?;
        if additional_ms == 0 {
            return Err(SchedulerLockError::InvalidConfiguration(
                "additional_ms must be >= 1".to_owned(),
            ));
        }
        let Some(rec) = self.leases.get_mut(&key) else {
            return Err(SchedulerLockError::StaleFencingToken {
                task_name: key,
                presented_token: fencing_token,
                current_token: 0,
            });
        };
        if rec.fencing_token != fencing_token || rec.released || now_ms >= rec.max_hold_until_ms {
            return Err(SchedulerLockError::StaleFencingToken {
                task_name: key,
                presented_token: fencing_token,
                current_token: rec.fencing_token,
            });
        }
        rec.max_hold_until_ms = now_ms.saturating_add(additional_ms);
        Ok(rec.max_hold_until_ms)
    }
}

impl DistributedTaskLockPort for FencedTaskLockManager {
    fn try_acquire(
        &mut self,
        task_name: &str,
        owner_id: &str,
        now_ms: u64,
        lock_at_least_ms: u64,
        lock_at_most_ms: u64,
    ) -> Result<LockAcquireOutcome, SchedulerLockError> {
        let key = validate_name("task_name", task_name)?;
        let owner = validate_name("owner_id", owner_id)?;
        if lock_at_most_ms == 0 || lock_at_least_ms > lock_at_most_ms {
            return Err(SchedulerLockError::InvalidConfiguration(
                "require 0 <= lock_at_least_ms <= lock_at_most_ms and lock_at_most_ms >= 1"
                    .to_owned(),
            ));
        }

        if let Some(existing) = self.leases.get(&key) {
            let effective_until = if existing.released {
                existing.min_hold_until_ms
            } else {
                existing.max_hold_until_ms
            };
            if now_ms < effective_until {
                return Ok(LockAcquireOutcome::HeldByAnother {
                    holder_id: existing.holder_id.clone(),
                    locked_until_ms: effective_until,
                });
            }
        } else if self.leases.len() >= self.max_locks {
            return Err(SchedulerLockError::CapacityExceeded(self.max_locks));
        }

        self.global_fencing_seq = self.global_fencing_seq.saturating_add(1);
        let token = self.global_fencing_seq;
        let min_until = now_ms.saturating_add(lock_at_least_ms);
        let max_until = now_ms.saturating_add(lock_at_most_ms);

        self.leases.insert(
            key,
            TaskLeaseRecord {
                holder_id: owner,
                fencing_token: token,
                acquired_at_ms: now_ms,
                min_hold_until_ms: min_until,
                max_hold_until_ms: max_until,
                released: false,
            },
        );
        Ok(LockAcquireOutcome::Acquired {
            fencing_token: token,
            locked_until_ms: max_until,
        })
    }

    fn release(
        &mut self,
        task_name: &str,
        fencing_token: u64,
        now_ms: u64,
    ) -> Result<u64, SchedulerLockError> {
        let key = validate_name("task_name", task_name)?;
        let Some(rec) = self.leases.get_mut(&key) else {
            return Err(SchedulerLockError::StaleFencingToken {
                task_name: key,
                presented_token: fencing_token,
                current_token: 0,
            });
        };
        if rec.fencing_token != fencing_token {
            return Err(SchedulerLockError::StaleFencingToken {
                task_name: key,
                presented_token: fencing_token,
                current_token: rec.fencing_token,
            });
        }
        rec.released = true;
        let hold_until = rec.min_hold_until_ms.max(now_ms.min(rec.max_hold_until_ms));
        let _ = rec.acquired_at_ms;
        Ok(hold_until)
    }

    fn verify_fencing_token(
        &self,
        task_name: &str,
        fencing_token: u64,
        now_ms: u64,
    ) -> Result<(), SchedulerLockError> {
        let key = validate_name("task_name", task_name)?;
        let Some(rec) = self.leases.get(&key) else {
            return Err(SchedulerLockError::StaleFencingToken {
                task_name: key,
                presented_token: fencing_token,
                current_token: 0,
            });
        };
        if rec.fencing_token != fencing_token || rec.released || now_ms >= rec.max_hold_until_ms {
            return Err(SchedulerLockError::StaleFencingToken {
                task_name: key,
                presented_token: fencing_token,
                current_token: rec.fencing_token,
            });
        }
        Ok(())
    }
}

/// Topological DAG job planner for multi-step scheduled pipelines surpassing Quartz JobChaining.
#[derive(Debug, Clone, Default)]
pub struct DagWorkflowScheduler {
    jobs: BTreeSet<String>,
    dependencies: BTreeMap<String, BTreeSet<String>>,
}

impl DagWorkflowScheduler {
    /// Creates an empty [`DagWorkflowScheduler`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `job_id` and its upstream `depends_on` prerequisites.
    pub fn register_job(
        &mut self,
        job_id: &str,
        depends_on: &[&str],
    ) -> Result<(), SchedulerLockError> {
        let id = validate_name("job_id", job_id)?;
        if !self.jobs.contains(&id) && self.jobs.len() >= MAX_DAG_JOB_NODES {
            return Err(SchedulerLockError::CapacityExceeded(MAX_DAG_JOB_NODES));
        }
        let mut prereqs = BTreeSet::new();
        for raw_dep in depends_on {
            let dep = validate_name("depends_on", raw_dep)?;
            if dep == id {
                return Err(SchedulerLockError::CycleDetected(vec![id]));
            }
            self.jobs.insert(dep.clone());
            prereqs.insert(dep);
        }
        self.jobs.insert(id.clone());
        self.dependencies.entry(id).or_default().extend(prereqs);
        Ok(())
    }

    /// Computes parallelizable topological execution waves using Kahn's algorithm.
    pub fn plan_parallel_waves(&self) -> Result<Vec<Vec<String>>, SchedulerLockError> {
        let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for job in &self.jobs {
            in_degree.insert(job.clone(), 0);
        }
        for (job, deps) in &self.dependencies {
            in_degree.insert(job.clone(), deps.len());
            for dep in deps {
                dependents.entry(dep.clone()).or_default().push(job.clone());
            }
        }

        let mut ready: VecDeque<String> = in_degree
            .iter()
            .filter_map(|(k, &deg)| if deg == 0 { Some(k.clone()) } else { None })
            .collect();
        let mut visited = 0_usize;
        let mut waves = Vec::new();

        while !ready.is_empty() {
            let wave_len = ready.len();
            let mut wave = Vec::with_capacity(wave_len);
            let mut next_batch = BTreeSet::new();
            for _ in 0..wave_len {
                if let Some(node) = ready.pop_front() {
                    visited += 1;
                    if let Some(children) = dependents.get(&node) {
                        for ch in children {
                            if let Some(deg) = in_degree.get_mut(ch) {
                                *deg = deg.saturating_sub(1);
                                if *deg == 0 {
                                    next_batch.insert(ch.clone());
                                }
                            }
                        }
                    }
                    wave.push(node);
                }
            }
            for n in next_batch {
                ready.push_back(n);
            }
            waves.push(wave);
        }

        if visited != self.jobs.len() {
            let stuck: Vec<String> = in_degree
                .into_iter()
                .filter_map(|(k, deg)| if deg > 0 { Some(k) } else { None })
                .collect();
            return Err(SchedulerLockError::CycleDetected(stuck));
        }
        Ok(waves)
    }
}

fn validate_name(field: &'static str, raw: &str) -> Result<String, SchedulerLockError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(SchedulerLockError::InvalidConfiguration(format!(
            "`{field}` must be 1..=128 ASCII chars"
        )));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return Err(SchedulerLockError::InvalidConfiguration(format!(
            "`{field}` contains disallowed characters"
        )));
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fenced_task_lock_enforces_lock_at_least_and_blocks_split_brain_zombie_writes() {
        let mut mgr = FencedTaskLockManager::new(64).expect("manager");

        // Replica A acquires `nightly_settlement` at t=1_000 (at_least=5_000ms, at_most=30_000ms)
        let out_a = mgr
            .try_acquire("nightly_settlement", "replica-a", 1_000, 5_000, 30_000)
            .expect("acquire a");
        let LockAcquireOutcome::Acquired {
            fencing_token: tok_a,
            ..
        } = out_a
        else {
            panic!("expected Acquired");
        };
        assert_eq!(tok_a, 1);

        // Replica A finishes in 50ms and releases early at t=1_050; `lock_at_least_ms` holds until 6_000!
        let held_until = mgr
            .release("nightly_settlement", tok_a, 1_050)
            .expect("release");
        assert_eq!(held_until, 6_000);

        // Clock-skewed Replica B tries to fire the same cron job at t=1_200 -> blocked!
        let skew_try = mgr
            .try_acquire("nightly_settlement", "replica-b", 1_200, 5_000, 30_000)
            .expect("skew try");
        assert!(matches!(skew_try, LockAcquireOutcome::HeldByAnother { .. }));

        // Next cron window at t=60_000: Replica A stalls in GC after acquiring token 2
        let LockAcquireOutcome::Acquired {
            fencing_token: tok_stalled,
            ..
        } = mgr
            .try_acquire("nightly_settlement", "replica-a", 60_000, 5_000, 10_000)
            .expect("acquire 2")
        else {
            panic!("expected Acquired");
        };
        assert_eq!(tok_stalled, 2);

        // Lease expires at t=70_001 -> Replica B takes over with strictly higher fencing token 3!
        let LockAcquireOutcome::Acquired {
            fencing_token: tok_b,
            ..
        } = mgr
            .try_acquire("nightly_settlement", "replica-b", 70_001, 5_000, 10_000)
            .expect("takeover")
        else {
            panic!("expected takeover");
        };
        assert_eq!(tok_b, 3);

        // Zombie Replica A wakes up and attempts to commit with stale token 2 -> REJECTED!
        let err = mgr
            .verify_fencing_token("nightly_settlement", tok_stalled, 70_500)
            .expect_err("stale token must fail");
        assert!(matches!(
            err,
            SchedulerLockError::StaleFencingToken {
                presented_token: 2,
                current_token: 3,
                ..
            }
        ));
        mgr.verify_fencing_token("nightly_settlement", tok_b, 70_500)
            .expect("current token valid");
    }

    #[test]
    fn dag_workflow_scheduler_plans_parallel_waves_and_rejects_cycles() {
        let mut dag = DagWorkflowScheduler::new();
        dag.register_job("extract_orders", &[]).unwrap();
        dag.register_job("extract_payments", &[]).unwrap();
        dag.register_job("reconcile_ledger", &["extract_orders", "extract_payments"])
            .unwrap();
        dag.register_job("emit_regulatory_xml", &["reconcile_ledger"])
            .unwrap();

        let waves = dag.plan_parallel_waves().expect("valid DAG");
        assert_eq!(
            waves,
            vec![
                vec!["extract_orders".to_owned(), "extract_payments".to_owned()],
                vec!["reconcile_ledger".to_owned()],
                vec!["emit_regulatory_xml".to_owned()],
            ]
        );

        dag.register_job("extract_orders", &["emit_regulatory_xml"])
            .unwrap();
        assert!(matches!(
            dag.plan_parallel_waves(),
            Err(SchedulerLockError::CycleDetected(_))
        ));
    }
}
