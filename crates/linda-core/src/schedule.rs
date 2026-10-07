//! Background jobs with fixed-rate or fixed-delay timing.
//!
//! [`JobScheduler`] is the Rust counterpart of Spring's `@Scheduled`: register a
//! named job with a [`JobTiming`], call [`JobScheduler::start`] to spawn it on the
//! current Tokio runtime, and `shutdown` (or close the application context) to
//! stop every job.
//!
//! ```no_run
//! use linda_core::{JobScheduler, JobTiming};
//! use std::time::Duration;
//!
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! let scheduler = JobScheduler::new();
//! scheduler.schedule("heartbeat", JobTiming::FixedRate(Duration::from_secs(30)), || async {
//!     println!("tick");
//!     Ok(())
//! })?;
//! scheduler.start()?;
//! # Ok(())
//! # }
//! ```
//!
//! Timing semantics:
//!
//! - `FixedRate(period)` starts the next run `period` after the previous run
//!   *started*, so overruns compress the following gap instead of drifting; an
//!   overrun longer than the period runs again immediately.
//! - `FixedDelay(delay)` waits `delay` after the previous run *finished*, which is
//!   the safer choice for jobs that talk to shared resources.
//! - `schedule_with_initial_delay` postpones the first run.
//!
//! Counters (`executions`, `failures`, `last_error`, `last_duration`) never reset;
//! `/actuator/jobs` exposes them so operators can see whether work is happening.

use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::fmt::Write as FmtWrite;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;

/// Runs one unit of scheduled work, reporting a human-readable failure message.
pub type JobFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

type JobHandler = Arc<dyn Fn() -> JobFuture + Send + Sync>;

/// How a job decides when to run again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobTiming {
    /// Runs every period, measured from the start of the previous run.
    FixedRate(Duration),
    /// Runs every period, measured from the end of the previous run.
    FixedDelay(Duration),
}

impl JobTiming {
    /// The configured period, whichever variant is used.
    pub fn period(&self) -> Duration {
        match self {
            Self::FixedRate(period) | Self::FixedDelay(period) => *period,
        }
    }

    /// `"fixedRate"` or `"fixedDelay"`, matching the actuator payload.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::FixedRate(_) => "fixedRate",
            Self::FixedDelay(_) => "fixedDelay",
        }
    }
}

/// Lifecycle of a registered job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    /// Registered but the scheduler has not been started.
    Scheduled,
    /// Spawned and waiting for its next run (or running right now).
    Running,
    /// Aborted by `shutdown`; counters stay available for introspection.
    Stopped,
}

impl JobState {
    /// Lowercase state name used by the actuator payload.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Running => "running",
            Self::Stopped => "stopped",
        }
    }
}

/// Snapshot of one job for logs and introspection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobDescription {
    pub name: String,
    pub timing: JobTiming,
    pub initial_delay: Duration,
    pub state: JobState,
    /// Runs started, whether they succeeded or failed.
    pub executions: u64,
    /// Runs that returned an error.
    pub failures: u64,
    /// Message of the most recent failure; cleared by the next success.
    pub last_error: Option<String>,
    /// Wall-clock duration of the most recent run.
    pub last_duration: Option<Duration>,
}

/// Failures reported by [`JobScheduler`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ScheduleError {
    /// A job with the same name is already registered.
    #[error("a job named `{0}` is already registered")]
    DuplicateJob(String),
    /// Job names must not be blank.
    #[error("job names must not be empty")]
    InvalidName,
    /// The scheduler needs a Tokio runtime to spawn jobs.
    #[error("starting scheduled jobs requires a running Tokio runtime")]
    NoRuntime,
}

struct JobEntry {
    timing: JobTiming,
    initial_delay: Duration,
    state: JobState,
    executions: u64,
    failures: u64,
    last_error: Option<String>,
    last_duration: Option<Duration>,
    handler: JobHandler,
    abort: Option<tokio::task::AbortHandle>,
}

impl JobEntry {
    fn description(&self, name: &str) -> JobDescription {
        JobDescription {
            name: name.to_owned(),
            timing: self.timing,
            initial_delay: self.initial_delay,
            state: self.state,
            executions: self.executions,
            failures: self.failures,
            last_error: self.last_error.clone(),
            last_duration: self.last_duration,
        }
    }
}

/// Registry and runner for named background jobs.
///
/// Clones share the same jobs and counters, so the scheduler can be handed to
/// components and to the actuator while a single copy controls the lifecycle.
#[derive(Clone, Default)]
pub struct JobScheduler {
    jobs: Arc<RwLock<BTreeMap<String, JobEntry>>>,
    running: Arc<AtomicBool>,
}

impl std::fmt::Debug for JobScheduler {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("JobScheduler")
            .field("jobs", &self.job_count())
            .field("running", &self.is_running())
            .finish()
    }
}

impl JobScheduler {
    /// Creates an empty scheduler.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `job` under `name`; the first run happens immediately once started.
    pub fn schedule<F, Fut>(
        &self,
        name: impl Into<String>,
        timing: JobTiming,
        job: F,
    ) -> Result<(), ScheduleError>
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        self.schedule_with_initial_delay(name, timing, Duration::ZERO, job)
    }

    /// Registers `job`, postponing its first run by `initial_delay`.
    ///
    /// If the scheduler is already running the job is spawned immediately, so
    /// jobs may be added by listeners or by configuration code after `start()`.
    pub fn schedule_with_initial_delay<F, Fut>(
        &self,
        name: impl Into<String>,
        timing: JobTiming,
        initial_delay: Duration,
        job: F,
    ) -> Result<(), ScheduleError>
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(ScheduleError::InvalidName);
        }
        let handler: JobHandler = Arc::new(move || Box::pin(job()));
        let mut jobs = self.jobs.write();
        if jobs.contains_key(&name) {
            return Err(ScheduleError::DuplicateJob(name));
        }
        jobs.insert(
            name.clone(),
            JobEntry {
                timing,
                initial_delay,
                state: JobState::Scheduled,
                executions: 0,
                failures: 0,
                last_error: None,
                last_duration: None,
                handler,
                abort: None,
            },
        );
        drop(jobs);
        if self.is_running() {
            self.spawn(&name)?;
        }
        Ok(())
    }

    /// Spawns every registered job on the current Tokio runtime.
    ///
    /// Returns how many jobs are running after the call. Calling `start` twice is
    /// idempotent: already-running jobs are left untouched. Fails with
    /// [`ScheduleError::NoRuntime`] when there is no runtime to spawn on, leaving
    /// the scheduler stopped so the caller can retry.
    pub fn start(&self) -> Result<usize, ScheduleError> {
        if tokio::runtime::Handle::try_current().is_err() {
            return Err(ScheduleError::NoRuntime);
        }
        self.running.store(true, Ordering::SeqCst);
        let names = self
            .jobs
            .read()
            .iter()
            .filter(|(_, entry)| entry.abort.is_none())
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();
        for name in names {
            self.spawn(&name)?;
        }
        Ok(self.job_count())
    }

    /// Aborts every job. Idempotent; counters remain readable afterwards.
    pub fn shutdown(&self) {
        self.running.store(false, Ordering::SeqCst);
        let mut jobs = self.jobs.write();
        for entry in jobs.values_mut() {
            if let Some(abort) = entry.abort.take() {
                abort.abort();
            }
            if entry.state == JobState::Running {
                entry.state = JobState::Stopped;
            }
        }
    }

    /// Cancels one job, aborting it when it is running.
    ///
    /// Returns `false` when no job has that name. Counters disappear with it,
    /// since the name is no longer registered.
    pub fn cancel(&self, name: &str) -> bool {
        let Some(mut entry) = self.jobs.write().remove(name) else {
            return false;
        };
        if let Some(abort) = entry.abort.take() {
            abort.abort();
        }
        true
    }

    /// Whether `start` has been called and `shutdown` has not.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Number of registered jobs, running or not.
    pub fn job_count(&self) -> usize {
        self.jobs.read().len()
    }

    /// Snapshot of every job, sorted by name.
    pub fn descriptions(&self) -> Vec<JobDescription> {
        self.jobs
            .read()
            .iter()
            .map(|(name, entry)| entry.description(name))
            .collect()
    }

    fn spawn(&self, name: &str) -> Result<(), ScheduleError> {
        let handler = {
            let mut jobs = self.jobs.write();
            let Some(entry) = jobs.get_mut(name) else {
                return Ok(());
            };
            if entry.abort.is_some() {
                return Ok(());
            }
            entry.state = JobState::Running;
            (entry.timing, entry.initial_delay, Arc::clone(&entry.handler))
        };
        let (timing, initial_delay, handler) = handler;
        let jobs = Arc::clone(&self.jobs);
        let running = Arc::clone(&self.running);
        let job_name = name.to_owned();
        // `spawn` is the only fallible step; it panics only outside a runtime,
        // which `start` already checked with `Handle::try_current`.
        let handle = tokio::spawn(async move {
            if !initial_delay.is_zero() {
                tokio::time::sleep(initial_delay).await;
            }
            while running.load(Ordering::SeqCst) {
                let started = Instant::now();
                let result = handler().await;
                let elapsed = started.elapsed();
                {
                    let mut jobs = jobs.write();
                    if let Some(entry) = jobs.get_mut(&job_name) {
                        entry.executions = entry.executions.saturating_add(1);
                        entry.last_duration = Some(elapsed);
                        match result {
                            Ok(()) => entry.last_error = None,
                            Err(error) => {
                                entry.failures = entry.failures.saturating_add(1);
                                entry.last_error = Some(error);
                            }
                        }
                    }
                }
                if !running.load(Ordering::SeqCst) {
                    break;
                }
                let period = timing.period();
                let wait = match timing {
                    // Fixed rate measures from the start of the run, so an
                    // overrun shorter than the period keeps the cadence.
                    JobTiming::FixedRate(_) => period.saturating_sub(elapsed),
                    JobTiming::FixedDelay(_) => period,
                };
                if wait.is_zero() {
                    tokio::task::yield_now().await;
                } else {
                    tokio::time::sleep(wait).await;
                }
            }
        });
        if let Some(entry) = self.jobs.write().get_mut(name) {
            entry.abort = Some(handle.abort_handle());
        }
        Ok(())
    }
}

/// Parses `"500ms"`, `"5s"`, `"2m"`, `"1h"`, `"1d"`, or a bare number as seconds.
///
/// The same spelling is accepted by `#[scheduled(fixed_rate = "5s")]`, which
/// validates the literal at compile time and emits the millisecond value directly.
pub fn parse_duration(text: &str) -> Result<Duration, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("duration cannot be empty".to_owned());
    }
    let split = text.find(|character: char| !character.is_ascii_digit() && character != '.');
    let (number, unit) = match split {
        Some(index) => text.split_at(index),
        None => (text, "s"),
    };
    let number = number.trim();
    let unit = unit.trim().to_ascii_lowercase();
    if number.is_empty() {
        return Err(format!("`{text}` is missing a numeric value"));
    }
    let value = number
        .parse::<f64>()
        .map_err(|_| format!("`{number}` is not a number"))?;
    if !value.is_finite() || value < 0.0 {
        return Err(format!("`{value}` must be a non-negative number"));
    }
    let millis = match unit.as_str() {
        "" | "s" => value * 1_000.0,
        "ms" => value,
        "m" => value * 60_000.0,
        "h" => value * 3_600_000.0,
        "d" => value * 86_400_000.0,
        other => {
            return Err(format!(
                "unknown unit `{other}`; use ms, s, m, h, or d"
            ))
        }
    };
    Ok(Duration::from_millis(millis.round() as u64))
}

/// Renders a duration as the shortest of `1d`, `2h`, `5m`, `30s`, `250ms`.
pub fn format_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis == 0 {
        return "0ms".to_owned();
    }
    let mut formatted = String::new();
    if millis % 86_400_000 == 0 {
        let _ = write!(formatted, "{}d", millis / 86_400_000);
    } else if millis % 3_600_000 == 0 {
        let _ = write!(formatted, "{}h", millis / 3_600_000);
    } else if millis % 60_000 == 0 {
        let _ = write!(formatted, "{}m", millis / 60_000);
    } else if millis % 1_000 == 0 {
        let _ = write!(formatted, "{}s", millis / 1_000);
    } else {
        let _ = write!(formatted, "{millis}ms");
    }
    formatted
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    const TICK: Duration = Duration::from_millis(10);

    #[test]
    fn parses_and_formats_durations() {
        assert_eq!(parse_duration("500ms"), Ok(Duration::from_millis(500)));
        assert_eq!(parse_duration("5s"), Ok(Duration::from_secs(5)));
        assert_eq!(parse_duration("5"), Ok(Duration::from_secs(5)));
        assert_eq!(parse_duration(" 2m "), Ok(Duration::from_secs(120)));
        assert_eq!(parse_duration("1h"), Ok(Duration::from_secs(3_600)));
        assert_eq!(parse_duration("1d"), Ok(Duration::from_secs(86_400)));
        assert_eq!(parse_duration("0"), Ok(Duration::ZERO));
        assert!(parse_duration("").is_err());
        assert!(parse_duration("ms").is_err());
        assert!(parse_duration("5w").is_err());
        assert!(parse_duration("-5s").is_err());

        assert_eq!(format_duration(Duration::from_millis(250)), "250ms");
        assert_eq!(format_duration(Duration::from_secs(30)), "30s");
        assert_eq!(format_duration(Duration::from_secs(120)), "2m");
        assert_eq!(format_duration(Duration::from_secs(7_200)), "2h");
        assert_eq!(format_duration(Duration::from_secs(172_800)), "2d");
        assert_eq!(format_duration(Duration::ZERO), "0ms");
    }

    #[test]
    fn rejects_duplicate_and_blank_names() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule("report", JobTiming::FixedRate(TICK), || async { Ok(()) })
            .expect("first registration");
        assert_eq!(
            scheduler.schedule("report", JobTiming::FixedDelay(TICK), || async { Ok(()) }),
            Err(ScheduleError::DuplicateJob("report".to_owned()))
        );
        assert_eq!(
            scheduler.schedule("   ", JobTiming::FixedRate(TICK), || async { Ok(()) }),
            Err(ScheduleError::InvalidName)
        );
        assert_eq!(scheduler.job_count(), 1);
    }

    #[test]
    fn reports_descriptions_before_starting() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule_with_initial_delay(
                "cleanup",
                JobTiming::FixedDelay(Duration::from_secs(30)),
                Duration::from_secs(5),
                || async { Ok(()) },
            )
            .expect("registration");

        let descriptions = scheduler.descriptions();
        assert_eq!(descriptions.len(), 1);
        assert_eq!(descriptions[0].name, "cleanup");
        assert_eq!(descriptions[0].state, JobState::Scheduled);
        assert_eq!(descriptions[0].timing.kind(), "fixedDelay");
        assert_eq!(descriptions[0].executions, 0);
        assert_eq!(descriptions[0].initial_delay, Duration::from_secs(5));
        assert!(!scheduler.is_running());
    }

    #[test]
    fn starting_without_a_runtime_fails_and_stays_stopped() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule("report", JobTiming::FixedRate(TICK), || async { Ok(()) })
            .expect("registration");
        assert_eq!(scheduler.start(), Err(ScheduleError::NoRuntime));
        assert!(!scheduler.is_running());
        assert_eq!(scheduler.descriptions()[0].state, JobState::Scheduled);
    }

    #[tokio::test]
    async fn fixed_rate_runs_repeatedly_and_counts_successes() {
        let scheduler = JobScheduler::new();
        let runs = Arc::new(AtomicUsize::new(0));
        {
            let runs = Arc::clone(&runs);
            scheduler
                .schedule("tick", JobTiming::FixedRate(TICK), move || {
                    let runs = Arc::clone(&runs);
                    async move {
                        runs.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    }
                })
                .expect("registration");
        }

        assert_eq!(scheduler.start().expect("start"), 1);
        assert!(scheduler.is_running());
        tokio::time::sleep(TICK * 5).await;
        scheduler.shutdown();

        let executions = scheduler.descriptions()[0].executions;
        assert!(executions >= 2, "expected repeated runs, saw {executions}");
        assert_eq!(runs.load(Ordering::SeqCst) as u64, executions);
        assert_eq!(scheduler.descriptions()[0].state, JobState::Stopped);
        assert!(!scheduler.is_running());
        assert!(scheduler.descriptions()[0].last_duration.is_some());

        let after_shutdown = scheduler.descriptions()[0].executions;
        tokio::time::sleep(TICK * 3).await;
        assert_eq!(scheduler.descriptions()[0].executions, after_shutdown);
    }

    #[tokio::test]
    async fn fixed_delay_waits_after_each_run() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule("slow", JobTiming::FixedDelay(TICK * 2), || async {
                tokio::time::sleep(TICK).await;
                Ok(())
            })
            .expect("registration");

        let started = Instant::now();
        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 8).await;
        scheduler.shutdown();
        let elapsed = started.elapsed();

        let executions = scheduler.descriptions()[0].executions;
        // Each cycle costs at least the run plus the delay, so a fixed-delay job
        // cannot run more often than `elapsed / (run + delay)`.
        let maximum = (elapsed.as_millis() / (TICK * 3).as_millis() as u128) as u64 + 1;
        assert!(
            executions <= maximum,
            "fixed delay ran {executions} times in {elapsed:?}"
        );
    }

    #[tokio::test]
    async fn initial_delay_postpones_the_first_run() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule_with_initial_delay(
                "later",
                JobTiming::FixedRate(TICK),
                TICK * 5,
                || async { Ok(()) },
            )
            .expect("registration");

        scheduler.start().expect("start");
        tokio::time::sleep(TICK).await;
        assert_eq!(scheduler.descriptions()[0].executions, 0);

        tokio::time::sleep(TICK * 6).await;
        scheduler.shutdown();
        assert!(scheduler.descriptions()[0].executions >= 1);
    }

    #[tokio::test]
    async fn failures_are_counted_and_cleared_by_the_next_success() {
        let scheduler = JobScheduler::new();
        let attempt = Arc::new(AtomicUsize::new(0));
        {
            let attempt = Arc::clone(&attempt);
            scheduler
                .schedule("flaky", JobTiming::FixedRate(TICK), move || {
                    let attempt = Arc::clone(&attempt);
                    async move {
                        if attempt.fetch_add(1, Ordering::SeqCst) == 0 {
                            Err("database unavailable".to_owned())
                        } else {
                            Ok(())
                        }
                    }
                })
                .expect("registration");
        }

        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 6).await;
        scheduler.shutdown();

        let description = &scheduler.descriptions()[0];
        assert!(description.executions >= 2);
        assert_eq!(description.failures, 1);
        assert_eq!(description.last_error, None, "a later success clears the error");
    }

    #[tokio::test]
    async fn records_the_last_error_while_it_persists() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule("broken", JobTiming::FixedRate(TICK), || async {
                Err("boom".to_owned())
            })
            .expect("registration");

        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 4).await;
        scheduler.shutdown();

        let description = &scheduler.descriptions()[0];
        assert!(description.failures >= 1);
        assert_eq!(description.failures, description.executions);
        assert_eq!(description.last_error.as_deref(), Some("boom"));
    }

    #[tokio::test]
    async fn jobs_added_while_running_start_immediately() {
        let scheduler = JobScheduler::new();
        scheduler.start().expect("start with no jobs");
        assert!(scheduler.is_running());

        scheduler
            .schedule("late", JobTiming::FixedRate(TICK), || async { Ok(()) })
            .expect("registration");
        tokio::time::sleep(TICK * 3).await;

        assert_eq!(scheduler.descriptions()[0].state, JobState::Running);
        assert!(scheduler.descriptions()[0].executions >= 1);
        scheduler.shutdown();
        assert!(scheduler.descriptions()[0].state == JobState::Stopped);
    }

    #[tokio::test]
    async fn cancelling_removes_the_job_and_its_counters() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule("temporary", JobTiming::FixedRate(TICK), || async { Ok(()) })
            .expect("registration");
        scheduler.start().expect("start");

        assert!(scheduler.cancel("temporary"));
        assert!(!scheduler.cancel("temporary"));
        assert_eq!(scheduler.job_count(), 0);
        assert!(scheduler.descriptions().is_empty());
        scheduler.shutdown();
    }

    #[tokio::test]
    async fn clones_share_jobs_and_lifecycle() {
        let scheduler = JobScheduler::new();
        let clone = scheduler.clone();
        clone
            .schedule("shared", JobTiming::FixedRate(TICK), || async { Ok(()) })
            .expect("registration");

        assert_eq!(scheduler.job_count(), 1);
        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 3).await;
        assert!(clone.descriptions()[0].executions >= 1);
        clone.shutdown();
        assert!(!scheduler.is_running());
    }
}
