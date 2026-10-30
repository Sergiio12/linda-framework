//! Clean Architecture priority background job queue, visibility-timeout leases,
//! exponential jitter backoff, and Dead-Letter Queue (`DLQ`) contracts (`linda_core::job_queue`).
//!
//! Complements [`crate::schedule::JobScheduler`] (calendar/interval timers) and
//! [`crate::saga::SagaOrchestrator`] with durable, worker-pull asynchronous task
//! processing:
//! - **Priority scheduling** ([`JobPriority`]): `Critical`, `High`, `Normal`, `Low`.
//! - **Crash-safe visibility leases**: workers claim jobs with a bounded `lease_duration_millis`;
//!   if a worker crashes before calling `complete` or `fail`, another worker automatically
//!   reclaims the job once `lease_expires_at_millis <= now_millis`.
//! - **Bounded exponential backoff + deterministic jitter** ([`JobRetryPolicy`]): prevents
//!   thundering-herd retry storms across worker fleets.
//! - **Dead-Letter Queue (`DeadLettered`)**: quarantines poison-pill payloads once
//!   `attempts >= max_attempts` with full `requeue_dead_letter` recovery support.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

/// Priority tier assigned to an asynchronous background job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(i32)]
pub enum JobPriority {
    Low = 0,
    #[default]
    Normal = 10,
    High = 20,
    Critical = 30,
}

impl JobPriority {
    /// Numeric priority weight stored in SQL engines (`ORDER BY priority DESC`).
    pub const fn weight(self) -> i32 {
        self as i32
    }

    /// Parses a numeric weight back into a [`JobPriority`] tier.
    pub const fn from_weight(weight: i32) -> Self {
        if weight >= 30 {
            Self::Critical
        } else if weight >= 20 {
            Self::High
        } else if weight >= 10 {
            Self::Normal
        } else {
            Self::Low
        }
    }
}

/// Lifecycle state of a queued background job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobRunState {
    Queued,
    Leased,
    RetryScheduled,
    Succeeded,
    DeadLettered,
}

impl JobRunState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Leased => "LEASED",
            Self::RetryScheduled => "RETRY_SCHEDULED",
            Self::Succeeded => "SUCCEEDED",
            Self::DeadLettered => "DEAD_LETTERED",
        }
    }
}

impl fmt::Display for JobRunState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Exponential backoff policy with deterministic FNV-1a bounded jitter (`0..=25%`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobRetryPolicy {
    pub base_delay_millis: u64,
    pub max_delay_millis: u64,
}

impl Default for JobRetryPolicy {
    fn default() -> Self {
        Self {
            base_delay_millis: 1_000,
            max_delay_millis: 300_000,
        }
    }
}

impl JobRetryPolicy {
    pub const fn new(base_delay_millis: u64, max_delay_millis: u64) -> Self {
        let base = if base_delay_millis == 0 {
            100
        } else {
            base_delay_millis
        };
        let max = if max_delay_millis < base {
            base
        } else {
            max_delay_millis
        };
        Self {
            base_delay_millis: base,
            max_delay_millis: max,
        }
    }

    /// Computes retry backoff in milliseconds for `attempt` (`1`-indexed) with
    /// deterministic `[0..25%]` jitter keyed on `(job_id, attempt)` to avoid retry storms.
    pub fn backoff_millis(&self, attempt: u32, job_id: &str) -> u64 {
        let shift = attempt.saturating_sub(1).min(20);
        let exp = self
            .base_delay_millis
            .saturating_mul(1_u64 << shift)
            .min(self.max_delay_millis);
        let quarter = exp / 4;
        if quarter == 0 {
            return exp;
        }
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in job_id.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= u64::from(attempt);
        hash = hash.wrapping_mul(0x100000001b3);
        exp.saturating_add(hash % (quarter + 1))
            .min(self.max_delay_millis)
    }
}

/// Submission descriptor for enqueueing a background job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobSpec {
    pub queue_name: String,
    pub job_type: String,
    pub payload_json: String,
    pub priority: JobPriority,
    pub max_attempts: u32,
    pub delay_millis: u64,
    pub tenant_id: Option<String>,
    pub correlation_id: String,
}

impl JobSpec {
    pub fn new(
        queue_name: impl Into<String>,
        job_type: impl Into<String>,
        payload_json: impl Into<String>,
    ) -> Self {
        Self {
            queue_name: queue_name.into(),
            job_type: job_type.into(),
            payload_json: payload_json.into(),
            priority: JobPriority::Normal,
            max_attempts: 5,
            delay_millis: 0,
            tenant_id: None,
            correlation_id: "job-uncorrelated".to_owned(),
        }
    }

    pub fn with_priority(mut self, priority: JobPriority) -> Self {
        self.priority = priority;
        self
    }

    pub fn with_max_attempts(mut self, max_attempts: u32) -> Self {
        self.max_attempts = max_attempts.max(1);
        self
    }

    pub fn with_delay_millis(mut self, delay_millis: u64) -> Self {
        self.delay_millis = delay_millis;
        self
    }

    pub fn with_tenant(mut self, tenant_id: impl Into<String>) -> Self {
        self.tenant_id = Some(tenant_id.into());
        self
    }

    pub fn with_correlation_id(mut self, correlation_id: impl Into<String>) -> Self {
        self.correlation_id = correlation_id.into();
        self
    }
}

/// Persisted representation of a background job across its lifecycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedJob {
    pub id: String,
    pub queue_name: String,
    pub job_type: String,
    pub payload_json: String,
    pub priority: JobPriority,
    pub state: JobRunState,
    pub attempts: u32,
    pub max_attempts: u32,
    pub available_at_millis: u64,
    pub lease_owner: Option<String>,
    pub lease_expires_at_millis: Option<u64>,
    pub tenant_id: Option<String>,
    pub correlation_id: String,
    pub last_error: Option<String>,
}

/// Telemetry counters describing queue health and DLQ depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueueMetricsSnapshot {
    pub queued: usize,
    pub leased: usize,
    pub retry_scheduled: usize,
    pub succeeded: usize,
    pub dead_lettered: usize,
}

/// Clean Architecture Application Port for durable background job queues.
pub trait JobQueuePort: Send + Sync {
    /// Enqueues a new job ready at `now_millis + spec.delay_millis`.
    fn enqueue(&self, spec: JobSpec, now_millis: u64) -> Result<QueuedJob, DomainError>;

    /// Atomically claims the highest-priority ready job (or expired lease) for `worker_id`.
    fn claim_next(
        &self,
        queue_name: &str,
        worker_id: &str,
        lease_duration_millis: u64,
        now_millis: u64,
    ) -> Result<Option<QueuedJob>, DomainError>;

    /// Extends an active worker lease before `lease_expires_at_millis` elapses.
    fn heartbeat(
        &self,
        job_id: &str,
        worker_id: &str,
        lease_duration_millis: u64,
        now_millis: u64,
    ) -> Result<QueuedJob, DomainError>;

    /// Marks a leased job as completed (`Succeeded`).
    fn complete(
        &self,
        job_id: &str,
        worker_id: &str,
        now_millis: u64,
    ) -> Result<QueuedJob, DomainError>;

    /// Records a worker failure, scheduling a backoff retry or quarantining into `DeadLettered`.
    fn fail(
        &self,
        job_id: &str,
        worker_id: &str,
        error_message: &str,
        retry_policy: &JobRetryPolicy,
        now_millis: u64,
    ) -> Result<QueuedJob, DomainError>;

    /// Requeues a `DeadLettered` job back to `Queued` with reset attempt counter.
    fn requeue_dead_letter(&self, job_id: &str, now_millis: u64) -> Result<QueuedJob, DomainError>;

    /// Returns point-in-time depth metrics for `queue_name`.
    fn metrics(&self, queue_name: &str) -> QueueMetricsSnapshot;
}

/// Thread-safe in-memory [`JobQueuePort`] adapter for slice tests and single-node runtimes.
pub struct InMemoryJobQueue {
    seq: AtomicU64,
    jobs: RwLock<BTreeMap<String, QueuedJob>>,
}

impl Default for InMemoryJobQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryJobQueue {
    pub const fn new() -> Self {
        Self {
            seq: AtomicU64::new(1),
            jobs: RwLock::new(BTreeMap::new()),
        }
    }
}

impl JobQueuePort for InMemoryJobQueue {
    fn enqueue(&self, spec: JobSpec, now_millis: u64) -> Result<QueuedJob, DomainError> {
        let queue_name = spec.queue_name.trim();
        let job_type = spec.job_type.trim();
        if queue_name.is_empty() || job_type.is_empty() {
            return Err(DomainError::validation(
                "JOB_INVALID_SPEC",
                "queue_name and job_type must not be empty",
            ));
        }
        let n = self.seq.fetch_add(1, Ordering::Relaxed);
        let id = format!("job-{n:08x}");
        let job = QueuedJob {
            id: id.clone(),
            queue_name: queue_name.to_owned(),
            job_type: job_type.to_owned(),
            payload_json: spec.payload_json,
            priority: spec.priority,
            state: JobRunState::Queued,
            attempts: 0,
            max_attempts: spec.max_attempts.max(1),
            available_at_millis: now_millis.saturating_add(spec.delay_millis),
            lease_owner: None,
            lease_expires_at_millis: None,
            tenant_id: spec.tenant_id,
            correlation_id: spec.correlation_id,
            last_error: None,
        };
        let mut guard = self
            .jobs
            .write()
            .map_err(|_| DomainError::infrastructure("JOB_QUEUE_POISONED", "RwLock poisoned"))?;
        guard.insert(id, job.clone());
        Ok(job)
    }

    fn claim_next(
        &self,
        queue_name: &str,
        worker_id: &str,
        lease_duration_millis: u64,
        now_millis: u64,
    ) -> Result<Option<QueuedJob>, DomainError> {
        if worker_id.trim().is_empty() {
            return Err(DomainError::validation(
                "JOB_INVALID_WORKER",
                "worker_id must not be empty",
            ));
        }
        let mut guard = self
            .jobs
            .write()
            .map_err(|_| DomainError::infrastructure("JOB_QUEUE_POISONED", "RwLock poisoned"))?;

        let candidate_id = guard
            .values()
            .filter(|job| {
                if job.queue_name != queue_name {
                    return false;
                }
                match job.state {
                    JobRunState::Queued | JobRunState::RetryScheduled => {
                        job.available_at_millis <= now_millis
                    }
                    JobRunState::Leased => job
                        .lease_expires_at_millis
                        .is_some_and(|exp| exp <= now_millis),
                    JobRunState::Succeeded | JobRunState::DeadLettered => false,
                }
            })
            .max_by(|a, b| {
                a.priority
                    .cmp(&b.priority)
                    .then_with(|| b.available_at_millis.cmp(&a.available_at_millis))
                    .then_with(|| b.id.cmp(&a.id))
            })
            .map(|j| j.id.clone());

        let Some(id) = candidate_id else {
            return Ok(None);
        };
        let Some(job) = guard.get_mut(&id) else {
            return Ok(None);
        };
        job.attempts = job.attempts.saturating_add(1);
        if job.attempts > job.max_attempts {
            job.state = JobRunState::DeadLettered;
            job.lease_owner = None;
            job.lease_expires_at_millis = None;
            job.last_error =
                Some("lease expired on final attempt; moved to dead-letter queue".to_owned());
            return Ok(None);
        }
        job.state = JobRunState::Leased;
        job.lease_owner = Some(worker_id.to_owned());
        job.lease_expires_at_millis = Some(now_millis.saturating_add(lease_duration_millis.max(1)));
        Ok(Some(job.clone()))
    }

    fn heartbeat(
        &self,
        job_id: &str,
        worker_id: &str,
        lease_duration_millis: u64,
        now_millis: u64,
    ) -> Result<QueuedJob, DomainError> {
        let mut guard = self
            .jobs
            .write()
            .map_err(|_| DomainError::infrastructure("JOB_QUEUE_POISONED", "RwLock poisoned"))?;
        let job = guard
            .get_mut(job_id)
            .ok_or_else(|| DomainError::not_found("JOB_NOT_FOUND", format!("job `{job_id}`")))?;
        if job.state != JobRunState::Leased || job.lease_owner.as_deref() != Some(worker_id) {
            return Err(DomainError::conflict(
                "JOB_LEASE_LOST",
                format!("job `{job_id}` is not currently leased by `{worker_id}`"),
            ));
        }
        job.lease_expires_at_millis = Some(now_millis.saturating_add(lease_duration_millis.max(1)));
        Ok(job.clone())
    }

    fn complete(
        &self,
        job_id: &str,
        worker_id: &str,
        _now_millis: u64,
    ) -> Result<QueuedJob, DomainError> {
        let mut guard = self
            .jobs
            .write()
            .map_err(|_| DomainError::infrastructure("JOB_QUEUE_POISONED", "RwLock poisoned"))?;
        let job = guard
            .get_mut(job_id)
            .ok_or_else(|| DomainError::not_found("JOB_NOT_FOUND", format!("job `{job_id}`")))?;
        if job.state != JobRunState::Leased || job.lease_owner.as_deref() != Some(worker_id) {
            return Err(DomainError::conflict(
                "JOB_LEASE_LOST",
                format!("job `{job_id}` is not leased by `{worker_id}`"),
            ));
        }
        job.state = JobRunState::Succeeded;
        job.lease_owner = None;
        job.lease_expires_at_millis = None;
        Ok(job.clone())
    }

    fn fail(
        &self,
        job_id: &str,
        worker_id: &str,
        error_message: &str,
        retry_policy: &JobRetryPolicy,
        now_millis: u64,
    ) -> Result<QueuedJob, DomainError> {
        let mut guard = self
            .jobs
            .write()
            .map_err(|_| DomainError::infrastructure("JOB_QUEUE_POISONED", "RwLock poisoned"))?;
        let job = guard
            .get_mut(job_id)
            .ok_or_else(|| DomainError::not_found("JOB_NOT_FOUND", format!("job `{job_id}`")))?;
        if job.state != JobRunState::Leased || job.lease_owner.as_deref() != Some(worker_id) {
            return Err(DomainError::conflict(
                "JOB_LEASE_LOST",
                format!("job `{job_id}` is not leased by `{worker_id}`"),
            ));
        }
        job.lease_owner = None;
        job.lease_expires_at_millis = None;
        job.last_error = Some(error_message.to_owned());

        if job.attempts >= job.max_attempts {
            job.state = JobRunState::DeadLettered;
        } else {
            let backoff = retry_policy.backoff_millis(job.attempts, &job.id);
            job.state = JobRunState::RetryScheduled;
            job.available_at_millis = now_millis.saturating_add(backoff);
        }
        Ok(job.clone())
    }

    fn requeue_dead_letter(&self, job_id: &str, now_millis: u64) -> Result<QueuedJob, DomainError> {
        let mut guard = self
            .jobs
            .write()
            .map_err(|_| DomainError::infrastructure("JOB_QUEUE_POISONED", "RwLock poisoned"))?;
        let job = guard
            .get_mut(job_id)
            .ok_or_else(|| DomainError::not_found("JOB_NOT_FOUND", format!("job `{job_id}`")))?;
        if job.state != JobRunState::DeadLettered {
            return Err(DomainError::conflict(
                "JOB_NOT_DEAD_LETTERED",
                format!("job `{job_id}` is in state `{}`", job.state),
            ));
        }
        job.state = JobRunState::Queued;
        job.attempts = 0;
        job.available_at_millis = now_millis;
        job.lease_owner = None;
        job.lease_expires_at_millis = None;
        Ok(job.clone())
    }

    fn metrics(&self, queue_name: &str) -> QueueMetricsSnapshot {
        let Ok(guard) = self.jobs.read() else {
            return QueueMetricsSnapshot::default();
        };
        let mut snap = QueueMetricsSnapshot::default();
        for job in guard.values().filter(|j| j.queue_name == queue_name) {
            match job.state {
                JobRunState::Queued => snap.queued += 1,
                JobRunState::Leased => snap.leased += 1,
                JobRunState::RetryScheduled => snap.retry_scheduled += 1,
                JobRunState::Succeeded => snap.succeeded += 1,
                JobRunState::DeadLettered => snap.dead_lettered += 1,
            }
        }
        snap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_scheduling_claims_critical_first_and_reclaims_expired_worker_leases() {
        let queue = InMemoryJobQueue::new();
        queue
            .enqueue(
                JobSpec::new("emails", "welcome", r#"{"u":1}"#).with_priority(JobPriority::Low),
                1_000,
            )
            .unwrap();
        let critical = queue
            .enqueue(
                JobSpec::new("emails", "password_reset", r#"{"u":2}"#)
                    .with_priority(JobPriority::Critical)
                    .with_max_attempts(3),
                1_000,
            )
            .unwrap();

        // Critical job is claimed ahead of Low priority job
        let claimed = queue
            .claim_next("emails", "worker-win10-a", 5_000, 1_000)
            .unwrap()
            .expect("claimed critical");
        assert_eq!(claimed.id, critical.id);
        assert_eq!(claimed.attempts, 1);

        // Suppose worker-win10-a crashes: after lease_duration_millis (t = 6_001), worker-win10-b reclaims it!
        let reclaimed = queue
            .claim_next("emails", "worker-win10-b", 5_000, 6_001)
            .unwrap()
            .expect("reclaimed expired lease");
        assert_eq!(reclaimed.id, critical.id);
        assert_eq!(reclaimed.attempts, 2);
        assert_eq!(reclaimed.lease_owner.as_deref(), Some("worker-win10-b"));

        // Stale worker-win10-a cannot complete a lost lease
        assert!(queue
            .complete(&critical.id, "worker-win10-a", 6_500)
            .is_err());
        let done = queue
            .complete(&critical.id, "worker-win10-b", 6_500)
            .unwrap();
        assert_eq!(done.state, JobRunState::Succeeded);
    }

    #[test]
    fn retry_backoff_and_dead_letter_quarantine_recover_via_requeue() {
        let queue = InMemoryJobQueue::new();
        let policy = JobRetryPolicy::new(500, 10_000);
        let job = queue
            .enqueue(
                JobSpec::new("webhooks", "deliver", r#"{"id":99}"#).with_max_attempts(2),
                1_000,
            )
            .unwrap();

        // Attempt 1 fails -> RetryScheduled in [500..=625] ms
        let c1 = queue
            .claim_next("webhooks", "w1", 2_000, 1_000)
            .unwrap()
            .unwrap();
        let f1 = queue
            .fail(&c1.id, "w1", "502 Bad Gateway", &policy, 1_100)
            .unwrap();
        assert_eq!(f1.state, JobRunState::RetryScheduled);
        assert!(f1.available_at_millis >= 1_600 && f1.available_at_millis <= 1_725);

        // Not visible before backoff elapses
        assert!(queue
            .claim_next("webhooks", "w1", 2_000, 1_200)
            .unwrap()
            .is_none());

        // Attempt 2 fails -> DeadLettered (attempts == max_attempts == 2)
        let c2 = queue
            .claim_next("webhooks", "w1", 2_000, 2_000)
            .unwrap()
            .unwrap();
        let dlq = queue
            .fail(&c2.id, "w1", "504 Gateway Timeout", &policy, 2_100)
            .unwrap();
        assert_eq!(dlq.state, JobRunState::DeadLettered);
        assert_eq!(queue.metrics("webhooks").dead_lettered, 1);

        // Operator requeues from DLQ -> resets attempts and succeeds
        let rq = queue.requeue_dead_letter(&job.id, 3_000).unwrap();
        assert_eq!(rq.state, JobRunState::Queued);
        assert_eq!(rq.attempts, 0);
    }
}
