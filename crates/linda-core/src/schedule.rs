//! Background jobs with fixed-rate, fixed-delay, or cron timing.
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
//! - `Cron(expression)` runs at the instants the expression names — "every weekday
//!   at 08:30", "at 03:00 on the 1st" — which a period cannot express. After each
//!   run the scheduler asks the expression for the next instant strictly after
//!   *now*, so a long run skips the occurrences it missed instead of firing them
//!   back to back, and an expression that can never fire again stops the job with
//!   a warning instead of spinning.
//! - `schedule_with_initial_delay` postpones the first run.
//!
//! Counters (`executions`, `failures`, `last_error`, `last_duration`) never reset;
//! `/actuator/jobs` exposes them so operators can see whether work is happening.

use crate::cron::{CronError, CronExpression};
use crate::Environment;
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use thiserror::Error;

pub use crate::duration::parse_duration;

/// Runs one unit of scheduled work, reporting a human-readable failure message.
pub type JobFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

type JobHandler = Arc<dyn Fn() -> JobFuture + Send + Sync>;

/// How a job decides when to run again.
///
/// A cron timing carries its parsed [`CronExpression`], so the payload can echo
/// the expression as it was written and say which instant comes next; the fixed
/// timings carry a [`Duration`] and are cheaper to compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobTiming {
    /// Runs every period, measured from the start of the previous run.
    FixedRate(Duration),
    /// Runs every period, measured from the end of the previous run.
    FixedDelay(Duration),
    /// Runs at the instants the expression names, evaluated at UTC.
    Cron(CronExpression),
}

impl JobTiming {
    /// Reads a cron expression: `JobTiming::cron("0 0 3 * * *")?`.
    ///
    /// The expression is parsed here rather than when the job runs, so a typo
    /// fails where it is written instead of at the first occurrence.
    pub fn cron(expression: impl AsRef<str>) -> Result<Self, CronError> {
        CronExpression::parse(expression.as_ref()).map(Self::Cron)
    }

    /// The configured period; `None` for a cron timing, which has none.
    pub fn period(&self) -> Option<Duration> {
        match self {
            Self::FixedRate(period) | Self::FixedDelay(period) => Some(*period),
            Self::Cron(_) => None,
        }
    }

    /// `"fixedRate"`, `"fixedDelay"`, or `"cron"`, matching the actuator payload.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::FixedRate(_) => "fixedRate",
            Self::FixedDelay(_) => "fixedDelay",
            Self::Cron(_) => "cron",
        }
    }

    /// The expression of a cron timing, as it was written.
    pub fn cron_expression(&self) -> Option<&CronExpression> {
        match self {
            Self::Cron(expression) => Some(expression),
            _ => None,
        }
    }

    /// The next instant this timing fires after `after`.
    ///
    /// For a cron timing this is the next occurrence the expression names — `None`
    /// when it can never fire again — and for the fixed timings it is `after` plus
    /// the period, which is the cadence they promise.
    pub fn next_after(&self, after: SystemTime) -> Option<SystemTime> {
        match self {
            Self::FixedRate(period) | Self::FixedDelay(period) => after.checked_add(*period),
            Self::Cron(expression) => expression.next_after(after),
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
    /// A drain is waiting for the current run to finish before stopping the job.
    Draining,
    /// Aborted by `shutdown`; counters stay available for introspection.
    Stopped,
}

impl JobState {
    /// Lowercase state name used by the actuator payload.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Running => "running",
            Self::Draining => "draining",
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
    /// A `scheduling.*` property could not be used.
    #[error("`{key}` is invalid: {reason}")]
    InvalidConfiguration { key: String, reason: String },
    /// A cron expression written for a job could not be read.
    #[error("`{expression}` is not a valid cron expression: {reason}")]
    InvalidCron { expression: String, reason: String },
}

/// Environment-driven scheduler settings, read from `scheduling.*`.
///
/// ```toml
/// [scheduling]
/// enabled = true
/// drain-timeout = "5s"
/// ```
///
/// `enabled = false` keeps jobs registered — `/actuator/jobs` still lists them as
/// `scheduled` — but [`JobScheduler::start`] is not called, so nothing runs. The
/// drain timeout bounds how long a graceful shutdown waits for in-flight runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedulingProperties {
    /// Whether the context starts the scheduler (`scheduling.enabled`, `true` by default).
    pub enabled: bool,
    /// Grace period for in-flight runs (`scheduling.drain-timeout`, `0ms` by default).
    pub drain_timeout: Duration,
}

impl Default for SchedulingProperties {
    fn default() -> Self {
        Self {
            enabled: true,
            drain_timeout: Duration::ZERO,
        }
    }
}

impl SchedulingProperties {
    /// Property that turns the scheduler on or off.
    pub const ENABLED_KEY: &'static str = "scheduling.enabled";
    /// Property that bounds a graceful shutdown.
    pub const DRAIN_TIMEOUT_KEY: &'static str = "scheduling.drain-timeout";

    /// Reads `scheduling.*` from `environment`, keeping the defaults for absent keys.
    ///
    /// Durations use the same spelling as `#[scheduled(fixed_rate = "5s")]`, so
    /// `250ms`, `30s`, `2m`, `1h`, `1d`, and bare seconds all work. A malformed
    /// value fails the startup instead of being ignored.
    pub fn from_environment(environment: &Environment) -> Result<Self, ScheduleError> {
        let mut properties = Self::default();
        if let Some(spelling) = environment.get(Self::ENABLED_KEY) {
            properties.enabled =
                crate::parse_boolean(Self::ENABLED_KEY, spelling).map_err(|error| {
                    ScheduleError::InvalidConfiguration {
                        key: Self::ENABLED_KEY.to_owned(),
                        reason: error.to_string(),
                    }
                })?;
        }
        if let Some(spelling) = environment.get(Self::DRAIN_TIMEOUT_KEY) {
            properties.drain_timeout =
                parse_duration(spelling).map_err(|reason| ScheduleError::InvalidConfiguration {
                    key: Self::DRAIN_TIMEOUT_KEY.to_owned(),
                    reason,
                })?;
        }
        Ok(properties)
    }
}

/// Outcome of a graceful scheduler shutdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShutdownReport {
    /// Runs already executing when the drain started that finished in time.
    pub drained: usize,
    /// Runs still executing at the deadline, aborted to let the process exit.
    pub aborted: usize,
}

impl ShutdownReport {
    /// Whether every in-flight run finished on its own.
    pub fn is_clean(self) -> bool {
        self.aborted == 0
    }
}

/// How often a draining scheduler checks whether runs finished.
const DRAIN_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Counts a run as in flight and releases the slot when the run ends, which
/// includes being dropped while the handler is still awaiting: `shutdown` and
/// `cancel` abort the task, and code after an `.await` never runs then.
struct InFlightRun(Arc<AtomicUsize>);

impl InFlightRun {
    fn start(counter: Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter)
    }
}

impl Drop for InFlightRun {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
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
    /// Runs executing right now; a drain waits for this to reach zero.
    in_flight: Arc<AtomicUsize>,
    /// Drain deadline in milliseconds, applied by `SchedulingProperties`.
    drain_timeout_millis: Arc<AtomicU64>,
}

impl std::fmt::Debug for JobScheduler {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("JobScheduler")
            .field("jobs", &self.job_count())
            .field("running", &self.is_running())
            .field("drain_timeout", &self.drain_timeout())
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

    /// Registers a job that runs at the instants `expression` names.
    ///
    /// The same thing as `schedule(name, JobTiming::cron(expression)?, job)` with
    /// the expression in the error message when it does not parse:
    ///
    /// ```no_run
    /// # use linda_core::JobScheduler;
    /// # fn example() -> Result<(), linda_core::ScheduleError> {
    /// let scheduler = JobScheduler::new();
    /// scheduler.schedule_cron("nightly", "0 0 3 * * *", || async {
    ///     println!("three in the morning");
    ///     Ok(())
    /// })?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn schedule_cron<F, Fut>(
        &self,
        name: impl Into<String>,
        expression: &str,
        job: F,
    ) -> Result<(), ScheduleError>
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        let timing = JobTiming::cron(expression).map_err(|error| ScheduleError::InvalidCron {
            expression: expression.to_owned(),
            reason: error.to_string(),
        })?;
        self.schedule(name, timing, job)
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
            if matches!(entry.state, JobState::Running | JobState::Draining) {
                entry.state = JobState::Stopped;
            }
        }
    }

    /// Sets how long [`JobScheduler::drain`] waits for in-flight runs.
    ///
    /// The context applies `scheduling.drain-timeout` at `start`, so applications
    /// usually configure this from the environment instead of calling it.
    pub fn set_drain_timeout(&self, timeout: Duration) {
        self.drain_timeout_millis
            .store(timeout.as_millis() as u64, Ordering::SeqCst);
    }

    /// Grace period used by [`JobScheduler::drain`].
    pub fn drain_timeout(&self) -> Duration {
        Duration::from_millis(self.drain_timeout_millis.load(Ordering::SeqCst))
    }

    /// Runs currently executing.
    ///
    /// An aborted run releases its slot as soon as the runtime drops it, so the
    /// count returns to zero after [`JobScheduler::shutdown`] too.
    pub fn in_flight(&self) -> usize {
        self.in_flight.load(Ordering::SeqCst)
    }

    /// Stops scheduling, lets running jobs finish, then aborts whatever is left.
    ///
    /// Uses the configured [`JobScheduler::drain_timeout`]; it is `0ms` by default,
    /// which makes this equivalent to [`JobScheduler::shutdown`].
    pub async fn drain(&self) -> ShutdownReport {
        self.drain_with_timeout(self.drain_timeout()).await
    }

    /// [`JobScheduler::drain`] with an explicit deadline.
    ///
    /// No new run starts after this call, running jobs are marked
    /// [`JobState::Draining`], and the report separates runs that finished in time
    /// from the ones aborted at the deadline. Always leaves the scheduler stopped,
    /// so `close` / `shutdown` afterwards are safe no-ops.
    pub async fn drain_with_timeout(&self, timeout: Duration) -> ShutdownReport {
        self.running.store(false, Ordering::SeqCst);
        for entry in self.jobs.write().values_mut() {
            if entry.state == JobState::Running {
                entry.state = JobState::Draining;
            }
        }
        let pending = self.in_flight();
        let deadline = Instant::now() + timeout;
        loop {
            let in_flight = self.in_flight();
            if in_flight == 0 {
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            tokio::time::sleep(remaining.min(DRAIN_POLL_INTERVAL)).await;
        }
        let aborted = self.in_flight();
        self.shutdown();
        let report = ShutdownReport {
            drained: pending.saturating_sub(aborted),
            aborted,
        };
        crate::log_debug!(
            target: "linda::scheduling",
            "scheduler drained: {} run(s) completed, {} aborted",
            report.drained,
            report.aborted
        );
        report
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
            (
                entry.timing.clone(),
                entry.initial_delay,
                Arc::clone(&entry.handler),
            )
        };
        let (timing, initial_delay, handler) = handler;
        let jobs = Arc::clone(&self.jobs);
        let running = Arc::clone(&self.running);
        let in_flight = Arc::clone(&self.in_flight);
        let job_name = name.to_owned();
        // `spawn` is the only fallible step; it panics only outside a runtime,
        // which `start` already checked with `Handle::try_current`.
        let handle = tokio::spawn(async move {
            if !initial_delay.is_zero() {
                tokio::time::sleep(initial_delay).await;
            }
            while running.load(Ordering::SeqCst) {
                let started = Instant::now();
                let result = {
                    let _run = InFlightRun::start(Arc::clone(&in_flight));
                    handler().await
                };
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
                let wait = match &timing {
                    // Fixed rate measures from the start of the run, so an
                    // overrun shorter than the period keeps the cadence.
                    JobTiming::FixedRate(period) => period.saturating_sub(elapsed),
                    JobTiming::FixedDelay(period) => *period,
                    // Cron names instants on the calendar, so the wait is the gap
                    // between now and the next one. Asking for the next instant
                    // after *now* (rather than advancing the previous one) is what
                    // makes a long run skip the occurrences it missed instead of
                    // firing them back to back.
                    JobTiming::Cron(expression) => {
                        let now = SystemTime::now();
                        match expression.next_after(now) {
                            Some(next) => next.duration_since(now).unwrap_or(Duration::ZERO),
                            None => {
                                // An expression that can never fire again — the
                                // 30th of February — stops its job instead of
                                // spinning on a search that will find nothing.
                                crate::log_warn!(
                                    target: "linda::scheduling",
                                    "job `{job_name}` stopped: `{}` has no next occurrence",
                                    expression.expression()
                                );
                                if let Some(entry) = jobs.write().get_mut(&job_name) {
                                    entry.state = JobState::Stopped;
                                }
                                break;
                            }
                        }
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    const TICK: Duration = Duration::from_millis(10);

    #[test]
    fn a_cron_timing_has_no_period_and_echoes_its_expression() {
        let nightly = JobTiming::cron("0 0 3 * * *").expect("valid expression");
        assert_eq!(nightly.kind(), "cron");
        assert_eq!(nightly.period(), None);
        assert_eq!(
            nightly
                .cron_expression()
                .map(|expression| expression.expression()),
            Some("0 0 3 * * *")
        );

        let rate = JobTiming::FixedRate(Duration::from_secs(30));
        assert_eq!(rate.kind(), "fixedRate");
        assert_eq!(rate.period(), Some(Duration::from_secs(30)));
        assert!(rate.cron_expression().is_none());

        // A typo is rejected where it is written, with the field in the message.
        let error = JobTiming::cron("0 99 * * * *").expect_err("minute 99");
        assert!(error.to_string().contains("minute"), "{error}");
    }

    #[test]
    fn the_next_run_is_the_expression_for_cron_and_the_period_for_the_rest() {
        let base = std::time::UNIX_EPOCH + Duration::from_secs(1_791_444_700);
        let rate = JobTiming::FixedRate(Duration::from_secs(30));
        assert_eq!(
            rate.next_after(base),
            Some(base + Duration::from_secs(30)),
            "a fixed timing promises its period"
        );

        // 07:31:40 UTC on 2026-10-08 is a Thursday; the next quarter hour is 07:45.
        let quarter = JobTiming::cron("0 */15 * * * *").expect("valid expression");
        let next = quarter.next_after(base).expect("an occurrence");
        assert_eq!(
            next.duration_since(base).expect("after"),
            Duration::from_secs(13 * 60 + 20)
        );
    }

    #[test]
    fn a_cron_job_is_registered_under_its_name() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule_cron("nightly", "0 0 3 * * *", || async { Ok(()) })
            .expect("registration");

        let descriptions = scheduler.descriptions();
        assert_eq!(descriptions.len(), 1);
        assert_eq!(descriptions[0].timing.kind(), "cron");
        assert_eq!(
            descriptions[0]
                .timing
                .cron_expression()
                .map(|expression| expression.expression()),
            Some("0 0 3 * * *")
        );

        // The expression that does not parse names itself and the field it broke.
        let error = scheduler
            .schedule_cron("broken", "0 0 3 * * FUNDAY", || async { Ok(()) })
            .expect_err("FUNDAY is not a weekday");
        match error {
            ScheduleError::InvalidCron { expression, reason } => {
                assert_eq!(expression, "0 0 3 * * FUNDAY");
                assert!(reason.contains("day-of-week"), "{reason}");
            }
            other => panic!("unexpected error: {other:?}"),
        }
        assert_eq!(
            scheduler.job_count(),
            1,
            "the broken job was not registered"
        );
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
    fn reads_scheduling_properties_and_keeps_defaults() {
        use crate::EnvironmentBuilder;

        let defaults = SchedulingProperties::from_environment(&EnvironmentBuilder::new().build())
            .expect("defaults");
        assert_eq!(defaults, SchedulingProperties::default());
        assert!(defaults.enabled);
        assert!(defaults.drain_timeout.is_zero());

        let environment = EnvironmentBuilder::new()
            .property("scheduling.enabled", "off")
            .property("scheduling.drain-timeout", "2m")
            .build();
        let properties = SchedulingProperties::from_environment(&environment).expect("properties");
        assert!(!properties.enabled);
        assert_eq!(properties.drain_timeout, Duration::from_secs(120));

        let bad_duration = EnvironmentBuilder::new()
            .property("scheduling.drain-timeout", "5w")
            .build();
        assert_eq!(
            SchedulingProperties::from_environment(&bad_duration),
            Err(ScheduleError::InvalidConfiguration {
                key: "scheduling.drain-timeout".to_owned(),
                reason: "unknown unit `w`; use ms, s, m, h, or d".to_owned(),
            })
        );

        let bad_flag = EnvironmentBuilder::new()
            .property("scheduling.enabled", "maybe")
            .build();
        assert!(matches!(
            SchedulingProperties::from_environment(&bad_flag),
            Err(ScheduleError::InvalidConfiguration { key, .. })
                if key == "scheduling.enabled"
        ));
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
    async fn drains_in_flight_runs_before_stopping() {
        let scheduler = JobScheduler::new();
        let finished = Arc::new(AtomicBool::new(false));
        {
            let finished = Arc::clone(&finished);
            scheduler
                .schedule(
                    "slow",
                    JobTiming::FixedRate(Duration::from_secs(30)),
                    move || {
                        let finished = Arc::clone(&finished);
                        async move {
                            tokio::time::sleep(Duration::from_millis(60)).await;
                            finished.store(true, Ordering::SeqCst);
                            Ok(())
                        }
                    },
                )
                .expect("registration");
        }
        scheduler.set_drain_timeout(Duration::from_secs(1));
        assert_eq!(scheduler.drain_timeout(), Duration::from_secs(1));
        scheduler.start().expect("start");

        tokio::time::sleep(TICK).await;
        assert_eq!(
            scheduler.in_flight(),
            1,
            "the first run is already executing"
        );

        let report = scheduler.drain().await;
        assert_eq!(
            report,
            ShutdownReport {
                drained: 1,
                aborted: 0
            }
        );
        assert!(report.is_clean());
        assert!(
            finished.load(Ordering::SeqCst),
            "the run was allowed to finish"
        );
        assert!(!scheduler.is_running());
        assert_eq!(scheduler.in_flight(), 0);
        assert_eq!(scheduler.descriptions()[0].state, JobState::Stopped);
        assert_eq!(scheduler.descriptions()[0].executions, 1);
    }

    #[tokio::test]
    async fn aborts_runs_that_outlive_the_drain_timeout() {
        let scheduler = JobScheduler::new();
        let finished = Arc::new(AtomicBool::new(false));
        {
            let finished = Arc::clone(&finished);
            scheduler
                .schedule(
                    "stuck",
                    JobTiming::FixedRate(Duration::from_secs(30)),
                    move || {
                        let finished = Arc::clone(&finished);
                        async move {
                            tokio::time::sleep(Duration::from_secs(30)).await;
                            finished.store(true, Ordering::SeqCst);
                            Ok(())
                        }
                    },
                )
                .expect("registration");
        }
        scheduler.start().expect("start");
        tokio::time::sleep(TICK).await;

        let report = scheduler
            .drain_with_timeout(Duration::from_millis(20))
            .await;

        assert_eq!(
            report,
            ShutdownReport {
                drained: 0,
                aborted: 1
            }
        );
        assert!(!report.is_clean());
        assert!(!finished.load(Ordering::SeqCst), "the run was cut short");
        assert_eq!(scheduler.descriptions()[0].executions, 0);
        assert_eq!(scheduler.descriptions()[0].state, JobState::Stopped);

        // A drained scheduler never starts another run.
        tokio::time::sleep(TICK * 2).await;
        assert_eq!(scheduler.descriptions()[0].executions, 0);
        assert_eq!(scheduler.in_flight(), 0);
    }

    #[tokio::test]
    async fn marks_jobs_as_draining_while_the_grace_period_runs() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule(
                "slow",
                JobTiming::FixedRate(Duration::from_secs(30)),
                || async {
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    Ok(())
                },
            )
            .expect("registration");
        scheduler.start().expect("start");
        tokio::time::sleep(TICK).await;

        let draining = tokio::spawn({
            let scheduler = scheduler.clone();
            async move { scheduler.drain_with_timeout(Duration::from_secs(1)).await }
        });
        tokio::time::sleep(TICK).await;

        assert_eq!(scheduler.descriptions()[0].state, JobState::Draining);
        assert!(!scheduler.is_running());

        let report = draining.await.expect("drain task");
        assert_eq!(report.drained, 1);
        assert_eq!(scheduler.descriptions()[0].state, JobState::Stopped);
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
            .schedule_with_initial_delay("later", JobTiming::FixedRate(TICK), TICK * 5, || async {
                Ok(())
            })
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
        assert_eq!(
            description.last_error, None,
            "a later success clears the error"
        );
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
