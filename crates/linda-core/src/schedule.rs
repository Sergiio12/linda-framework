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
//! - `schedule_with_initial_delay` postpones the first run, and
//!   [`JobSettings::with_retry`] lets a failing run be attempted again after a
//!   [`RetryPolicy`] backoff before the cadence moves on.
//!
//! A job's cadence can be read from configuration instead of code:
//! `[scheduling.jobs.<name>]` carries `fixed-rate`, `fixed-delay`, `cron`, `zone`,
//! `initial-delay`, and `enabled`, and [`JobScheduler::apply_schedules`] replaces
//! what the job was registered with, field by field, keeping its counters. That is
//! how a deployment changes an hour without a recompilation, and how a cron
//! expression gets its offset: `zone = "+02:00"` reads the same fields on another
//! clock (see [`CronZone`](crate::cron::CronZone)).
//!
//! Counters (`executions`, `failures`, `last_error`, `last_duration`) never reset;
//! `/actuator/jobs` exposes them so operators can see whether work is happening.

use crate::cron::{CronError, CronExpression, CronZone};
use crate::duration::format_duration;
use crate::Environment;
use parking_lot::RwLock;
use std::collections::{BTreeMap, VecDeque};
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
    /// Runs at the instants the expression names, read on the expression's clock
    /// (UTC unless it was parsed in a zone).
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

    /// Reads a cron expression in `zone`: the same fields on another clock.
    ///
    /// `zone` is a fixed offset — `"+02:00"`, `"-03:30"`, `"UTC"` — because the
    /// framework carries no time zone database; a named zone such as
    /// `"Europe/Madrid"` is rejected with that reason instead of being guessed.
    ///
    /// ```no_run
    /// # use linda_core::JobTiming;
    /// # fn example() -> Result<(), linda_core::CronError> {
    /// let mornings = JobTiming::cron_in("0 30 8 * * MON-FRI", "+02:00")?;
    /// # let _ = mornings;
    /// # Ok(())
    /// # }
    /// ```
    pub fn cron_in(expression: impl AsRef<str>, zone: impl AsRef<str>) -> Result<Self, CronError> {
        let zone = CronZone::parse(zone)?;
        CronExpression::parse_in(expression.as_ref(), zone).map(Self::Cron)
    }

    /// How the cadence reads in a log line or an error message:
    /// `fixedRate every 30s`, or `cron` with its expression and its offset.
    pub fn cadence(&self) -> String {
        match self {
            Self::Cron(expression) => match expression.zone().offset() {
                Some(offset) => format!("cron `{}` at {offset}", expression.expression()),
                None => format!("cron `{}`", expression.expression()),
            },
            timing => format!(
                "{} every {}",
                timing.kind(),
                format_duration(timing.period().unwrap_or_default())
            ),
        }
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

/// How many times a failing run is attempted, and how long to wait in between.
///
/// The policy is per job and per cycle: a cycle attempts the run, and only when it
/// fails does the scheduler wait `backoff` and try again, up to `max_attempts`
/// times. Attempts are bounded, so a job that keeps failing cannot keep a process
/// from draining, and every attempt is a run of its own for the counters — that is
/// what `executions` and `failures` count, and what `/actuator/jobs` publishes.
///
/// The default is [`RetryPolicy::none`]: one attempt, which is what a job that was
/// registered without a policy keeps.
///
/// ```
/// use linda_core::RetryPolicy;
/// use std::time::Duration;
///
/// let policy = RetryPolicy::attempts(3)
///     .with_backoff(Duration::from_millis(500))
///     .with_multiplier(2);
/// assert_eq!(policy.delay_before(1), Duration::ZERO);
/// assert_eq!(policy.delay_before(2), Duration::from_millis(500));
/// assert_eq!(policy.delay_before(3), Duration::from_secs(1));
/// assert_eq!(policy.describe(), "3 attempts, backoff 500ms x2");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Total attempts one cycle is allowed, at least one.
    pub max_attempts: u32,
    /// Wait before the second attempt.
    pub backoff: Duration,
    /// Factor the wait grows by after every further failure, at least one.
    pub multiplier: u32,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self::none()
    }
}

impl RetryPolicy {
    /// One attempt: a failure ends the cycle, which is the default.
    pub const fn none() -> Self {
        Self {
            max_attempts: 1,
            backoff: Duration::ZERO,
            multiplier: 1,
        }
    }

    /// A policy that tries `max_attempts` times, with no wait in between.
    ///
    /// Zero is read as one: a policy must allow at least the first attempt.
    pub const fn attempts(max_attempts: u32) -> Self {
        Self {
            max_attempts: if max_attempts == 0 { 1 } else { max_attempts },
            backoff: Duration::ZERO,
            multiplier: 1,
        }
    }

    /// Sets the wait before the second attempt.
    pub const fn with_backoff(self, backoff: Duration) -> Self {
        Self { backoff, ..self }
    }

    /// Sets the factor the wait grows by; zero is read as one, so the wait never
    /// disappears because of a malformed policy.
    pub const fn with_multiplier(self, multiplier: u32) -> Self {
        Self {
            multiplier: if multiplier == 0 { 1 } else { multiplier },
            ..self
        }
    }

    /// Whether this policy attempts a failed run again.
    pub const fn retries(self) -> bool {
        self.max_attempts > 1
    }

    /// The wait before `attempt`, counted from one.
    ///
    /// The first attempt waits none, and so does every attempt of a policy that
    /// does not retry: there is no following attempt to wait for. The wait beyond
    /// that grows geometrically (`backoff * multiplier^(attempt - 2)`) and
    /// saturates instead of overflowing, so an ambitious policy slows a job down
    /// rather than panicking.
    pub fn delay_before(self, attempt: u32) -> Duration {
        if attempt <= 1 || !self.retries() || self.backoff.is_zero() {
            return Duration::ZERO;
        }
        let factor = self.multiplier.saturating_pow(attempt - 2).max(1);
        self.backoff.saturating_mul(factor)
    }

    /// One line for a log or a report: `3 attempts, backoff 500ms x2`, or
    /// `no retries`.
    pub fn describe(self) -> String {
        if !self.retries() {
            return "no retries".to_owned();
        }
        let mut line = format!("{} attempts", self.max_attempts);
        if !self.backoff.is_zero() {
            line.push_str(&format!(
                ", backoff {} x{}",
                format_duration(self.backoff),
                self.multiplier
            ));
        }
        line
    }
}

/// Everything a registration can set besides the cadence.
///
/// ```
/// use linda_core::{JobSettings, RetryPolicy};
/// use std::time::Duration;
///
/// let settings = JobSettings::default()
///     .with_initial_delay(Duration::from_secs(5))
///     .with_timeout(Duration::from_secs(30))
///     .with_paused(true)
///     .with_retry(RetryPolicy::attempts(3).with_backoff(Duration::from_secs(1)));
/// assert_eq!(settings.initial_delay, Duration::from_secs(5));
/// assert_eq!(settings.timeout, Some(Duration::from_secs(30)));
/// assert!(settings.paused);
/// assert!(settings.retry.retries());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JobSettings {
    /// Delay before the first run; `0ms` starts as soon as the job is spawned.
    pub initial_delay: Duration,
    /// How long one attempt is allowed to take; `None` lets it take as long as it
    /// needs.
    pub timeout: Option<Duration>,
    /// What happens when a run fails.
    pub retry: RetryPolicy,
    /// Whether the job is registered parked: visible, counted, and not cycling
    /// until [`JobScheduler::resume`] hands it back its cadence.
    pub paused: bool,
}

impl JobSettings {
    /// Postpones the first run.
    pub const fn with_initial_delay(self, initial_delay: Duration) -> Self {
        Self {
            initial_delay,
            ..self
        }
    }

    /// Limits how long one attempt may take.
    ///
    /// An attempt that outlives the limit is cut, counted as a failure whose error
    /// reads `timed out after <limit>` and — like any other failure — subject to
    /// the [`RetryPolicy`]. The limit is per attempt, not per cycle: three attempts
    /// of thirty seconds are allowed to take ninety.
    pub const fn with_timeout(self, timeout: Duration) -> Self {
        Self {
            timeout: Some(timeout),
            ..self
        }
    }

    /// Sets what happens when a run fails.
    pub const fn with_retry(self, retry: RetryPolicy) -> Self {
        Self { retry, ..self }
    }

    /// Registers the job parked.
    ///
    /// The job is registered, listed and counted like any other — it simply does
    /// not cycle until it is resumed, which is the shape of a job an operator
    /// starts by hand. Nothing else about it changes: `run_now` still runs it once,
    /// and `resume` puts it back on the cadence its timing describes.
    pub const fn with_paused(self, paused: bool) -> Self {
        Self { paused, ..self }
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
    /// Parked by [`JobScheduler::pause`]: registered and visible, with its counters
    /// intact, but its cycles do not run until [`JobScheduler::resume`] puts it
    /// back.
    Paused,
}

impl JobState {
    /// Lowercase state name used by the actuator payload.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Running => "running",
            Self::Draining => "draining",
            Self::Stopped => "stopped",
            Self::Paused => "paused",
        }
    }
}

/// One finished attempt, as the history of a job keeps it.
///
/// An attempt is a run, so this is what a reader of «what happened to this job?»
/// wants: when it started, how long it took, and the error it ended with. The
/// history is a ring of the most recent runs — newest first — bounded by
/// [`JobScheduler::RUNS_KEPT`], because a scheduler that lives for weeks cannot
/// keep every run in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRun {
    /// Wall clock at which the attempt started.
    pub started: SystemTime,
    /// How long the attempt took, cut by the timeout included.
    pub duration: Duration,
    /// Message of the failure; `None` when the attempt succeeded.
    pub error: Option<String>,
}

/// Snapshot of one job for logs and introspection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobDescription {
    pub name: String,
    pub timing: JobTiming,
    pub initial_delay: Duration,
    /// How long one attempt may take, as it stands in the entry; `None` means no
    /// limit.
    pub timeout: Option<Duration>,
    /// What happens when a run fails, as it stands in the entry: an override or a
    /// reschedule may have replaced the policy the job was registered with.
    pub retry: RetryPolicy,
    pub state: JobState,
    /// Whether an attempt of this job is executing right now.
    ///
    /// Different from the scheduler-wide gauge a drain waits on: this one names
    /// the job, which is what a board shows beside its row.
    pub in_flight: bool,
    /// Runs started, whether they succeeded or failed.
    pub executions: u64,
    /// Runs that returned an error.
    pub failures: u64,
    /// Message of the most recent failure; cleared by the next success.
    pub last_error: Option<String>,
    /// Wall-clock duration of the most recent run.
    pub last_duration: Option<Duration>,
    /// The most recent runs, newest first, at most [`JobScheduler::RUNS_KEPT`].
    pub history: Vec<JobRun>,
    /// Whether the cadence was replaced after registration, by a
    /// `scheduling.jobs.<name>.*` override or by [`JobScheduler::reschedule`].
    pub overridden: bool,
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
    /// A zone written for a job is not a fixed offset from UTC.
    #[error("`{zone}` is not a valid zone: {reason}")]
    InvalidZone { zone: String, reason: String },
    /// An override or a reschedule named a job that was never registered.
    #[error("no job named `{0}` is registered")]
    UnknownJob(String),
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
///
/// A `[scheduling.jobs.<name>]` table reprograms one job without touching code:
/// the scheduler replaces only the fields the table sets and keeps the job's
/// counters, so a deployment can move `heartbeat` from `1m` to `45s`, or pin the
/// offset of a calendar job, by editing configuration.
///
/// ```toml
/// [scheduling]
/// enabled = true
/// drain-timeout = "2s"
///
/// [scheduling.jobs.heartbeat]
/// fixed-rate = "45s"
///
/// [scheduling.jobs.morning_round]
/// cron = "0 30 8 * * MON-FRI"
/// zone = "+02:00"
///
/// [scheduling.jobs.pet_inventory]
/// max-attempts = 3
/// backoff = "1s"
/// backoff-multiplier = 2
///
/// [scheduling.jobs.legacy_report]
/// enabled = false
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulingProperties {
    /// Whether the context starts the scheduler (`scheduling.enabled`, `true` by default).
    pub enabled: bool,
    /// Grace period for in-flight runs (`scheduling.drain-timeout`, `0ms` by default).
    pub drain_timeout: Duration,
    /// One override per job name, read from `scheduling.jobs.<name>.*`.
    pub jobs: BTreeMap<String, JobSchedule>,
}

/// One job's override, read from `scheduling.jobs.<name>.*`.
///
/// Every field is optional: the ones a table does not set keep the value the job
/// was registered with, so `initial-delay` can be retuned without restating the
/// cadence, and the other way round.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobSchedule {
    /// Replacement cadence; `None` leaves the registered one in place.
    pub timing: Option<JobTiming>,
    /// Replacement first-run delay.
    pub initial_delay: Option<Duration>,
    /// Replacement limit for one attempt.
    pub timeout: Option<Duration>,
    /// Replacement attempts per cycle; `None` keeps the registered policy's.
    pub max_attempts: Option<u32>,
    /// Replacement wait before the second attempt.
    pub backoff: Option<Duration>,
    /// Replacement factor the backoff grows by.
    pub backoff_multiplier: Option<u32>,
    /// `false` cancels the job; `None` leaves it registered.
    pub enabled: Option<bool>,
    /// `true` parks the job — or registers it parked — while `false` hands a
    /// parked job back its cadence. `None` leaves the state alone, so a job an
    /// operator paused by hand is not unpaused by an unrelated reload.
    pub paused: Option<bool>,
}

/// What applying one override did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleOutcome {
    /// The cadence, the first-run delay, or both were replaced.
    Updated,
    /// `enabled = false` removed the job.
    Removed,
    /// The override named a job that is not registered in this build.
    NotRegistered,
}

impl ScheduleOutcome {
    /// `"updated"`, `"removed"`, or `"notRegistered"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Updated => "updated",
            Self::Removed => "removed",
            Self::NotRegistered => "notRegistered",
        }
    }
}

/// What one entry of [`JobScheduler::apply_schedules`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleReport {
    /// The job the override named.
    pub name: String,
    /// What applying it did.
    pub outcome: ScheduleOutcome,
    /// Cadence in force after the call; `None` when no job carries that name.
    pub timing: Option<JobTiming>,
    /// First-run delay in force after the call.
    pub initial_delay: Option<Duration>,
    /// Attempt limit in force after the call.
    pub timeout: Option<Duration>,
    /// Retry policy in force after the call.
    pub retry: Option<RetryPolicy>,
    /// Whether the job ended up parked; `None` when no job carries that name.
    pub paused: Option<bool>,
}

impl ScheduleReport {
    /// One line for a log: `heartbeat -> fixedRate every 45s`,
    /// `pet_inventory -> fixedDelay every 30s (3 attempts, backoff 1s x2, timeout 20s)`,
    /// `legacy_report -> removed`, `ghost -> not registered`.
    ///
    /// The retry policy is only spelled out when the job has one: a line that
    /// always said `no retries` would be noise in the common case.
    pub fn summary(&self) -> String {
        match self.outcome {
            ScheduleOutcome::Removed => format!("{} -> removed", self.name),
            ScheduleOutcome::NotRegistered => format!("{} -> not registered", self.name),
            ScheduleOutcome::Updated => match &self.timing {
                Some(timing) => {
                    let mut line = format!("{} -> {}", self.name, timing.cadence());
                    let mut details: Vec<String> = Vec::new();
                    if self.paused == Some(true) {
                        // Parked is a state, not a cadence: it is spelled out so a
                        // line that rescheduled a job also says it is not cycling.
                        details.push("paused".to_owned());
                    }
                    if let Some(retry) = self.retry.filter(|retry| retry.retries()) {
                        details.push(retry.describe());
                    }
                    if let Some(timeout) = self.timeout {
                        details.push(format!("timeout {}", format_duration(timeout)));
                    }
                    if !details.is_empty() {
                        line.push_str(&format!(" ({})", details.join(", ")));
                    }
                    line
                }
                None => format!("{} -> updated", self.name),
            },
        }
    }
}

impl Default for SchedulingProperties {
    fn default() -> Self {
        Self {
            enabled: true,
            drain_timeout: Duration::ZERO,
            jobs: BTreeMap::new(),
        }
    }
}

impl SchedulingProperties {
    /// Property that turns the scheduler on or off.
    pub const ENABLED_KEY: &'static str = "scheduling.enabled";
    /// Property that bounds a graceful shutdown.
    pub const DRAIN_TIMEOUT_KEY: &'static str = "scheduling.drain-timeout";
    /// Prefix one job's override lives under: `scheduling.jobs.<name>.<field>`.
    pub const JOBS_PREFIX: &'static str = "scheduling.jobs.";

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
        properties.jobs = Self::read_jobs(environment)?;
        Ok(properties)
    }

    /// One override per job, grouped from the `scheduling.jobs.<name>.<field>`
    /// keys the environment carries.
    ///
    /// The name is everything up to the last dot, so a job called
    /// `linda.cache-sweep` can be reprogrammed like any other.
    fn read_jobs(
        environment: &Environment,
    ) -> Result<BTreeMap<String, JobSchedule>, ScheduleError> {
        let mut fields: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (key, value) in environment.properties() {
            let Some(rest) = key.strip_prefix(Self::JOBS_PREFIX) else {
                continue;
            };
            let Some((name, field)) = rest.rsplit_once('.') else {
                return Err(ScheduleError::InvalidConfiguration {
                    key: key.clone(),
                    reason: "a job override is written `scheduling.jobs.<name>.<field>`".to_owned(),
                });
            };
            if name.trim().is_empty() || field.trim().is_empty() {
                return Err(ScheduleError::InvalidConfiguration {
                    key: key.clone(),
                    reason: "a job override is written `scheduling.jobs.<name>.<field>`".to_owned(),
                });
            }
            fields
                .entry(name.to_owned())
                .or_default()
                .insert(field.to_owned(), value.clone());
        }
        let mut jobs = BTreeMap::new();
        for (name, fields) in fields {
            jobs.insert(name.clone(), JobSchedule::read(&name, &fields)?);
        }
        Ok(jobs)
    }
}

impl JobSchedule {
    /// Field names one override accepts.
    pub const FIXED_RATE_FIELD: &'static str = "fixed-rate";
    pub const FIXED_DELAY_FIELD: &'static str = "fixed-delay";
    pub const CRON_FIELD: &'static str = "cron";
    pub const ZONE_FIELD: &'static str = "zone";
    pub const INITIAL_DELAY_FIELD: &'static str = "initial-delay";
    pub const TIMEOUT_FIELD: &'static str = "timeout";
    pub const MAX_ATTEMPTS_FIELD: &'static str = "max-attempts";
    pub const BACKOFF_FIELD: &'static str = "backoff";
    pub const BACKOFF_MULTIPLIER_FIELD: &'static str = "backoff-multiplier";
    pub const ENABLED_FIELD: &'static str = "enabled";
    pub const PAUSED_FIELD: &'static str = "paused";

    /// Reads one job's override from the fields found under its prefix.
    ///
    /// Unknown fields and malformed values fail the startup naming the whole key,
    /// the same way `scheduling.drain-timeout` does: a typo in configuration is
    /// reported where it is written rather than silently keeping a cadence the
    /// deployment did not ask for.
    fn read(name: &str, fields: &BTreeMap<String, String>) -> Result<Self, ScheduleError> {
        let key = |field: &str| format!("{}{name}.{field}", SchedulingProperties::JOBS_PREFIX);
        let invalid = |field: &str, reason: String| ScheduleError::InvalidConfiguration {
            key: key(field),
            reason,
        };
        for field in fields.keys() {
            let known = matches!(
                field.as_str(),
                Self::FIXED_RATE_FIELD
                    | Self::FIXED_DELAY_FIELD
                    | Self::CRON_FIELD
                    | Self::ZONE_FIELD
                    | Self::INITIAL_DELAY_FIELD
                    | Self::TIMEOUT_FIELD
                    | Self::MAX_ATTEMPTS_FIELD
                    | Self::BACKOFF_FIELD
                    | Self::BACKOFF_MULTIPLIER_FIELD
                    | Self::ENABLED_FIELD
                    | Self::PAUSED_FIELD
            );
            if !known {
                return Err(invalid(
                    field,
                    "a job override sets fixed-rate, fixed-delay, cron, zone, initial-delay, \
                     timeout, max-attempts, backoff, backoff-multiplier, enabled, or paused"
                        .to_owned(),
                ));
            }
        }
        let fixed_rate = fields.get(Self::FIXED_RATE_FIELD);
        let fixed_delay = fields.get(Self::FIXED_DELAY_FIELD);
        let cron = fields.get(Self::CRON_FIELD);
        let zone = fields.get(Self::ZONE_FIELD);
        let cadences = [fixed_rate.is_some(), fixed_delay.is_some(), cron.is_some()];
        if cadences.iter().filter(|chosen| **chosen).count() > 1 {
            return Err(invalid(
                Self::CRON_FIELD,
                "choose one of `fixed-rate`, `fixed-delay`, or `cron`".to_owned(),
            ));
        }
        if zone.is_some() && cron.is_none() {
            return Err(invalid(
                Self::ZONE_FIELD,
                "`zone` applies to a `cron` expression; a fixed period has no calendar".to_owned(),
            ));
        }
        let timing = match (fixed_rate, fixed_delay, cron) {
            (Some(spelling), _, _) => {
                let period = parse_duration(spelling)
                    .map_err(|reason| invalid(Self::FIXED_RATE_FIELD, reason))?;
                Some(JobTiming::FixedRate(period))
            }
            (_, Some(spelling), _) => {
                let period = parse_duration(spelling)
                    .map_err(|reason| invalid(Self::FIXED_DELAY_FIELD, reason))?;
                Some(JobTiming::FixedDelay(period))
            }
            (_, _, Some(expression)) => {
                let zone = match zone {
                    Some(spelling) => CronZone::parse(spelling)
                        .map_err(|error| invalid(Self::ZONE_FIELD, error.to_string()))?,
                    None => CronZone::UTC,
                };
                let parsed = CronExpression::parse_in(expression, zone)
                    .map_err(|error| invalid(Self::CRON_FIELD, error.to_string()))?;
                Some(JobTiming::Cron(parsed))
            }
            (None, None, None) => None,
        };
        let initial_delay = match fields.get(Self::INITIAL_DELAY_FIELD) {
            Some(spelling) => {
                let delay = parse_duration(spelling)
                    .map_err(|reason| invalid(Self::INITIAL_DELAY_FIELD, reason))?;
                Some(delay)
            }
            None => None,
        };
        let timeout = match fields.get(Self::TIMEOUT_FIELD) {
            Some(spelling) => {
                let timeout = parse_duration(spelling)
                    .map_err(|reason| invalid(Self::TIMEOUT_FIELD, reason))?;
                // A zero limit would cut every attempt at the first poll, so it is
                // refused instead of read as `no limit`.
                if timeout.is_zero() {
                    return Err(invalid(
                        Self::TIMEOUT_FIELD,
                        "the timeout must be greater than zero".to_owned(),
                    ));
                }
                Some(timeout)
            }
            None => None,
        };
        let enabled = match fields.get(Self::ENABLED_FIELD) {
            Some(spelling) => {
                let enabled = crate::parse_boolean(&key(Self::ENABLED_FIELD), spelling)
                    .map_err(|error| invalid(Self::ENABLED_FIELD, error.to_string()))?;
                Some(enabled)
            }
            None => None,
        };
        let paused = match fields.get(Self::PAUSED_FIELD) {
            Some(spelling) => Some(
                crate::parse_boolean(&key(Self::PAUSED_FIELD), spelling)
                    .map_err(|error| invalid(Self::PAUSED_FIELD, error.to_string()))?,
            ),
            None => None,
        };
        let max_attempts = match fields.get(Self::MAX_ATTEMPTS_FIELD) {
            Some(spelling) => Some(parse_count(
                &key(Self::MAX_ATTEMPTS_FIELD),
                spelling,
                "attempts",
            )?),
            None => None,
        };
        let backoff = match fields.get(Self::BACKOFF_FIELD) {
            Some(spelling) => {
                let backoff = parse_duration(spelling)
                    .map_err(|reason| invalid(Self::BACKOFF_FIELD, reason))?;
                Some(backoff)
            }
            None => None,
        };
        let backoff_multiplier = match fields.get(Self::BACKOFF_MULTIPLIER_FIELD) {
            Some(spelling) => Some(parse_count(
                &key(Self::BACKOFF_MULTIPLIER_FIELD),
                spelling,
                "a multiplier",
            )?),
            None => None,
        };
        Ok(Self {
            timing,
            initial_delay,
            timeout,
            max_attempts,
            backoff,
            backoff_multiplier,
            enabled,
            paused,
        })
    }
}

/// Reads a positive whole number — `max-attempts`, `backoff-multiplier` — naming
/// the whole key and what was expected.
fn parse_count(key: &str, spelling: &str, expected: &str) -> Result<u32, ScheduleError> {
    let invalid = |reason: String| ScheduleError::InvalidConfiguration {
        key: key.to_owned(),
        reason,
    };
    let value = spelling
        .trim()
        .parse::<u32>()
        .map_err(|_| invalid(format!("`{spelling}` is not {expected}")))?;
    if value == 0 {
        return Err(invalid(format!("{expected} starts at one")));
    }
    Ok(value)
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
/// What one attempt counts itself in: the scheduler-wide gauge a drain waits on,
/// and the job's own, which the board publishes as `inFlight`.
struct AttemptGauges {
    scheduler: Arc<AtomicUsize>,
    job: Arc<AtomicUsize>,
}

struct InFlightRun {
    scheduler: Arc<AtomicUsize>,
    job: Arc<AtomicUsize>,
}

impl InFlightRun {
    fn start(gauges: &AttemptGauges) -> Self {
        gauges.scheduler.fetch_add(1, Ordering::SeqCst);
        gauges.job.fetch_add(1, Ordering::SeqCst);
        Self {
            scheduler: Arc::clone(&gauges.scheduler),
            job: Arc::clone(&gauges.job),
        }
    }
}

impl Drop for InFlightRun {
    fn drop(&mut self) {
        self.scheduler.fetch_sub(1, Ordering::SeqCst);
        self.job.fetch_sub(1, Ordering::SeqCst);
    }
}

struct JobEntry {
    timing: JobTiming,
    initial_delay: Duration,
    timeout: Option<Duration>,
    retry: RetryPolicy,
    state: JobState,
    executions: u64,
    failures: u64,
    last_error: Option<String>,
    last_duration: Option<Duration>,
    /// Attempts of this job executing right now; the board publishes it as
    /// `inFlight`.
    in_flight: Arc<AtomicUsize>,
    /// Most recent runs, newest first, bounded by [`JobScheduler::RUNS_KEPT`].
    history: VecDeque<JobRun>,
    handler: JobHandler,
    abort: Option<tokio::task::AbortHandle>,
    /// Set by [`JobScheduler::reschedule`]; reported by `/actuator/jobs` so a
    /// cadence that came from configuration is not mistaken for the one in code.
    overridden: bool,
}

impl JobEntry {
    fn description(&self, name: &str) -> JobDescription {
        JobDescription {
            name: name.to_owned(),
            // Cloned, not moved: the entry keeps its cadence, and the snapshot is
            // free to outlive the borrow.
            timing: self.timing.clone(),
            initial_delay: self.initial_delay,
            timeout: self.timeout,
            retry: self.retry,
            state: self.state,
            in_flight: self.in_flight.load(Ordering::SeqCst) > 0,
            executions: self.executions,
            failures: self.failures,
            last_error: self.last_error.clone(),
            last_duration: self.last_duration,
            history: self.history.iter().cloned().collect(),
            overridden: self.overridden,
        }
    }

    /// Remembers one finished attempt, dropping the oldest when the ring is full.
    fn record_run(&mut self, run: JobRun) {
        self.history.push_front(run);
        self.history.truncate(JobScheduler::RUNS_KEPT);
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
        let timing = Self::cron_timing(expression, None)?;
        self.schedule(name, timing, job)
    }

    /// [`JobScheduler::schedule_cron`] in `zone`, a fixed offset from UTC.
    ///
    /// ```no_run
    /// # use linda_core::JobScheduler;
    /// # fn example() -> Result<(), linda_core::ScheduleError> {
    /// let scheduler = JobScheduler::new();
    /// scheduler.schedule_cron_in("morning_round", "0 30 8 * * MON-FRI", "+02:00", || async {
    ///     Ok(())
    /// })?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn schedule_cron_in<F, Fut>(
        &self,
        name: impl Into<String>,
        expression: &str,
        zone: &str,
        job: F,
    ) -> Result<(), ScheduleError>
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        let timing = Self::cron_timing(expression, Some(zone))?;
        self.schedule(name, timing, job)
    }

    /// Reads a cron timing, carrying the zone and the expression into the error so
    /// the message tells which of the two could not be read.
    fn cron_timing(expression: &str, zone: Option<&str>) -> Result<JobTiming, ScheduleError> {
        let parsed = match zone {
            Some(zone) => JobTiming::cron_in(expression, zone),
            None => JobTiming::cron(expression),
        };
        parsed.map_err(|error| match error {
            CronError::InvalidZone { zone, reason } => ScheduleError::InvalidZone { zone, reason },
            other => ScheduleError::InvalidCron {
                expression: expression.to_owned(),
                reason: other.to_string(),
            },
        })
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
        self.schedule_with_settings(
            name,
            timing,
            JobSettings::default().with_initial_delay(initial_delay),
            job,
        )
    }

    /// Registers `job` with a cadence and every setting a registration can
    /// carry, which is how a job gets a [`RetryPolicy`] without going through
    /// configuration.
    ///
    /// ```no_run
    /// # use linda_core::{JobScheduler, JobTiming, JobSettings, RetryPolicy};
    /// # use std::time::Duration;
    /// # fn example() -> Result<(), linda_core::ScheduleError> {
    /// let scheduler = JobScheduler::new();
    /// let settings = JobSettings::default()
    ///     .with_initial_delay(Duration::from_secs(5))
    ///     .with_retry(RetryPolicy::attempts(3).with_backoff(Duration::from_secs(1)));
    /// scheduler.schedule_with_settings(
    ///     "pet_inventory",
    ///     JobTiming::FixedDelay(Duration::from_secs(30)),
    ///     settings,
    ///     || async { Ok(()) },
    /// )?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn schedule_with_settings<F, Fut>(
        &self,
        name: impl Into<String>,
        timing: JobTiming,
        settings: JobSettings,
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
                initial_delay: settings.initial_delay,
                timeout: settings.timeout,
                retry: settings.retry,
                // A job registered parked is visible from the first snapshot, which
                // is the difference between «start it paused» and «start it and
                // pause it before anyone looks».
                state: if settings.paused {
                    JobState::Paused
                } else {
                    JobState::Scheduled
                },
                executions: 0,
                failures: 0,
                last_error: None,
                last_duration: None,
                in_flight: Arc::new(AtomicUsize::new(0)),
                history: VecDeque::new(),
                handler,
                abort: None,
                overridden: false,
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

    /// How many finished runs of each job the history keeps.
    ///
    /// A ring, not a log: the newest run is first and the oldest falls off, so the
    /// memory a long-lived scheduler spends on history is bounded by this number
    /// times the number of jobs. Configuration and the board read the same runs;
    /// keeping every one of them would be a database, which this is not.
    pub const RUNS_KEPT: usize = 8;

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

    /// Parks a job: its cycles stop, and it stays registered and visible in
    /// `/actuator/jobs` as `paused` with its counters intact.
    ///
    /// `pause` stops the **cadence**, not a run that is in flight, exactly like
    /// `cancel`: a run already executing finishes (or is waited for by a drain),
    /// because cutting it in half would be `cancel`'s job. Calling `start` on the
    /// scheduler afterwards does not wake a paused job — [`JobScheduler::resume`]
    /// does — which is what makes the state survive a restart of the whole
    /// scheduler. An unknown name fails with [`ScheduleError::UnknownJob`].
    ///
    /// ```no_run
    /// # use linda_core::JobScheduler;
    /// # use std::time::Duration;
    /// # fn example(scheduler: &JobScheduler) -> Result<(), linda_core::ScheduleError> {
    /// scheduler.schedule("sweep", linda_core::JobTiming::FixedRate(Duration::from_secs(60)), || async {
    ///     Ok(())
    /// })?;
    /// scheduler.pause("sweep")?;   // visible y en reposo
    /// scheduler.resume("sweep")?;  // vuelve a su cadencia
    /// # Ok(())
    /// # }
    /// ```
    pub fn pause(&self, name: &str) -> Result<JobState, ScheduleError> {
        let mut jobs = self.jobs.write();
        let Some(entry) = jobs.get_mut(name) else {
            return Err(ScheduleError::UnknownJob(name.to_owned()));
        };
        if let Some(abort) = entry.abort.take() {
            abort.abort();
        }
        entry.state = JobState::Paused;
        Ok(JobState::Paused)
    }

    /// Puts a paused job back on its cadence, returning the state it is in after
    /// the call.
    ///
    /// A job that was not paused is left alone, so the call is idempotent: with the
    /// scheduler running the job is respawned (a missing runtime is
    /// [`ScheduleError::NoRuntime`]), and with the scheduler stopped it goes back to
    /// `scheduled` and the next [`JobScheduler::start`] picks it up.
    pub fn resume(&self, name: &str) -> Result<JobState, ScheduleError> {
        {
            let mut jobs = self.jobs.write();
            let Some(entry) = jobs.get_mut(name) else {
                return Err(ScheduleError::UnknownJob(name.to_owned()));
            };
            if entry.state != JobState::Paused {
                return Ok(entry.state);
            }
            entry.state = JobState::Scheduled;
        }
        if self.is_running() {
            self.spawn(name)?;
        }
        Ok(self
            .description_of(name)
            .map(|job| job.state)
            .unwrap_or(JobState::Stopped))
    }

    /// Runs a job once, right now, outside its cadence.
    ///
    /// This is the «run the sweep now» an operator asks for: the handler runs as a
    /// detached task, with the same attempts, timeout and counters as a scheduled
    /// cycle, and the job's own cadence is untouched. A paused job may be run this
    /// way — that is often the point, testing a fix without unpausing it. Needs a
    /// Tokio runtime ([`ScheduleError::NoRuntime`]) and an existing job
    /// ([`ScheduleError::UnknownJob`]).
    pub fn run_now(&self, name: &str) -> Result<(), ScheduleError> {
        let (handler, retry, timeout, gauges) = {
            let jobs = self.jobs.read();
            let Some(entry) = jobs.get(name) else {
                return Err(ScheduleError::UnknownJob(name.to_owned()));
            };
            (
                Arc::clone(&entry.handler),
                entry.retry,
                entry.timeout,
                AttemptGauges {
                    scheduler: Arc::clone(&self.in_flight),
                    job: Arc::clone(&entry.in_flight),
                },
            )
        };
        if tokio::runtime::Handle::try_current().is_err() {
            return Err(ScheduleError::NoRuntime);
        }
        let jobs = Arc::clone(&self.jobs);
        let running = Arc::clone(&self.running);
        let job_name = name.to_owned();
        crate::log_debug!(
            target: "linda::scheduling",
            "job `{job_name}` triggered to run now"
        );
        tokio::spawn(async move {
            run_cycle(
                &handler, retry, timeout, &job_name, &jobs, &gauges, &running,
            )
            .await;
        });
        Ok(())
    }

    /// Replaces the cadence of a registered job, keeping its counters.
    ///
    /// The job keeps its name, executions, failures, last error, and last
    /// duration. A running job is stopped and spawned again with the new timing,
    /// so the change applies from the next cycle; a job that has not started gets
    /// the new cadence in place. An unknown name fails with
    /// [`ScheduleError::UnknownJob`] — nothing is created here, because a job
    /// without a handler would never do anything.
    ///
    /// ```no_run
    /// # use linda_core::{JobScheduler, JobTiming};
    /// # use std::time::Duration;
    /// # fn example() -> Result<(), linda_core::ScheduleError> {
    /// let scheduler = JobScheduler::new();
    /// scheduler.schedule("heartbeat", JobTiming::FixedRate(Duration::from_secs(60)), || async {
    ///     Ok(())
    /// })?;
    /// // A deployment moves it to every 45 seconds without a recompilation.
    /// scheduler.reschedule("heartbeat", JobTiming::FixedRate(Duration::from_secs(45)), Duration::ZERO)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn reschedule(
        &self,
        name: &str,
        timing: JobTiming,
        initial_delay: Duration,
    ) -> Result<(), ScheduleError> {
        // The retry policy is not what this call is about, so the entry keeps the
        // one it has: moving a cadence should not quietly stop the retries — and,
        // for the same reason, it should not quietly unpark a parked job.
        let Some(current) = self.description_of(name) else {
            return Err(ScheduleError::UnknownJob(name.to_owned()));
        };
        let paused = current.state == JobState::Paused;
        self.reschedule_with_settings(
            name,
            timing,
            JobSettings {
                initial_delay,
                timeout: current.timeout,
                retry: current.retry,
                paused,
            },
        )
    }

    /// [`JobScheduler::reschedule`] with every setting, so a retry policy can be
    /// replaced without restating the cadence.
    pub fn reschedule_with_settings(
        &self,
        name: &str,
        timing: JobTiming,
        settings: JobSettings,
    ) -> Result<(), ScheduleError> {
        let (was_running, was_paused) = {
            let mut jobs = self.jobs.write();
            let Some(entry) = jobs.get_mut(name) else {
                return Err(ScheduleError::UnknownJob(name.to_owned()));
            };
            entry.timing = timing;
            entry.initial_delay = settings.initial_delay;
            entry.timeout = settings.timeout;
            entry.retry = settings.retry;
            entry.overridden = true;
            // The running task holds the cadence it was spawned with, so it is
            // aborted and respawned; its counters live in the entry and survive.
            let was_running = match entry.abort.take() {
                Some(abort) => {
                    abort.abort();
                    entry.state = JobState::Scheduled;
                    true
                }
                None => false,
            };
            let was_paused = entry.state == JobState::Paused;
            if settings.paused {
                // A reschedule that parks the job leaves it parked: `resume` — or a
                // later override that no longer parks it — is the way back.
                entry.state = JobState::Paused;
            } else if was_paused {
                // The schedule no longer parks the job, so it is handed back to its
                // cadence; the state is the only thing a stopped scheduler needs,
                // and a running one respawns below.
                entry.state = JobState::Scheduled;
            }
            (was_running, was_paused)
        };
        // A job that was cycling is respawned with its new cadence, and one that was
        // parked is respawned because the schedule just unparked it; with the
        // scheduler stopped there is nothing to spawn, and `start` picks it up.
        if self.is_running() && !settings.paused && (was_running || was_paused) {
            self.spawn(name)?;
        }
        Ok(())
    }

    /// [`JobScheduler::reschedule`] for a cron expression, read in UTC.
    ///
    /// The first-run delay is the one the job already had: moving a job to the
    /// calendar should not silently reset how long it waits before its first run.
    /// An unknown name fails with [`ScheduleError::UnknownJob`] before the
    /// expression is even read.
    pub fn reschedule_cron(&self, name: &str, expression: &str) -> Result<(), ScheduleError> {
        self.reschedule_cron_in_or_utc(name, expression, None)
    }

    /// [`JobScheduler::reschedule_cron`] in `zone`, a fixed offset from UTC.
    pub fn reschedule_cron_in(
        &self,
        name: &str,
        expression: &str,
        zone: &str,
    ) -> Result<(), ScheduleError> {
        self.reschedule_cron_in_or_utc(name, expression, Some(zone))
    }

    fn reschedule_cron_in_or_utc(
        &self,
        name: &str,
        expression: &str,
        zone: Option<&str>,
    ) -> Result<(), ScheduleError> {
        let Some(current) = self.description_of(name) else {
            return Err(ScheduleError::UnknownJob(name.to_owned()));
        };
        let timing = Self::cron_timing(expression, zone)?;
        self.reschedule(name, timing, current.initial_delay)
    }

    /// Applies one override per job, reporting what each did.
    ///
    /// Fields an entry does not set keep the value the job was registered with,
    /// so a table that only retunes `initial-delay` leaves the cadence alone. An
    /// entry with `enabled = false` cancels the job, and a name that is not
    /// registered is reported as
    /// [`NotRegistered`](ScheduleOutcome::NotRegistered) instead of failing: the
    /// job may belong to another build, and a stale override should not stop an
    /// application from starting. The report is in name order, which is the order
    /// `/actuator/jobs` lists jobs in.
    ///
    /// Fails with [`ScheduleError::InvalidConfiguration`] when an entry writes a
    /// backoff for a job that ends up with a single attempt: the wait would never
    /// be used, and a configuration that does nothing is reported where it is
    /// written. Every other malformed table is refused earlier, while the
    /// properties are read.
    pub fn apply_schedules(
        &self,
        schedules: &BTreeMap<String, JobSchedule>,
    ) -> Result<Vec<ScheduleReport>, ScheduleError> {
        let mut reports = Vec::with_capacity(schedules.len());
        for (name, schedule) in schedules {
            if schedule.enabled == Some(false) {
                reports.push(ScheduleReport {
                    name: name.clone(),
                    outcome: if self.cancel(name) {
                        ScheduleOutcome::Removed
                    } else {
                        ScheduleOutcome::NotRegistered
                    },
                    timing: None,
                    initial_delay: None,
                    timeout: None,
                    retry: None,
                    paused: None,
                });
                continue;
            }
            let Some(current) = self.description_of(name) else {
                reports.push(ScheduleReport {
                    name: name.clone(),
                    outcome: ScheduleOutcome::NotRegistered,
                    timing: None,
                    initial_delay: None,
                    timeout: None,
                    retry: None,
                    paused: None,
                });
                continue;
            };
            let timing = schedule.timing.clone().unwrap_or(current.timing);
            let initial_delay = schedule.initial_delay.unwrap_or(current.initial_delay);
            let timeout = schedule.timeout.or(current.timeout);
            // A table that does not mention `paused` leaves the job as it stands: a
            // hand-paused job stays parked across a reload, and a running one keeps
            // running.
            let paused = schedule.paused.unwrap_or(current.state == JobState::Paused);
            let retry = RetryPolicy {
                max_attempts: schedule.max_attempts.unwrap_or(current.retry.max_attempts),
                backoff: schedule.backoff.unwrap_or(current.retry.backoff),
                multiplier: schedule
                    .backoff_multiplier
                    .unwrap_or(current.retry.multiplier),
            };
            // A wait an entry wrote with no attempts to spend it on does nothing
            // at all, so it is refused here — where the merged policy is known,
            // which is what makes retuning only the backoff of a job that already
            // retries work — instead of being ignored silently.
            if (schedule.backoff.is_some() || schedule.backoff_multiplier.is_some())
                && !retry.retries()
            {
                return Err(ScheduleError::InvalidConfiguration {
                    key: format!(
                        "{}{name}.{}",
                        SchedulingProperties::JOBS_PREFIX,
                        JobSchedule::MAX_ATTEMPTS_FIELD
                    ),
                    reason: "`backoff` and `backoff-multiplier` need `max-attempts` above one"
                        .to_owned(),
                });
            }
            let outcome = match self.reschedule_with_settings(
                name,
                timing,
                JobSettings {
                    initial_delay,
                    timeout,
                    retry,
                    paused,
                },
            ) {
                Ok(()) => ScheduleOutcome::Updated,
                // The job disappeared between the two locks; not registered is
                // the honest answer.
                Err(_) => ScheduleOutcome::NotRegistered,
            };
            let after = self.description_of(name);
            reports.push(ScheduleReport {
                name: name.clone(),
                outcome,
                timing: after.as_ref().map(|job| job.timing.clone()),
                initial_delay: after.as_ref().map(|job| job.initial_delay),
                timeout: after.as_ref().and_then(|job| job.timeout),
                // Read before `retry` consumes the snapshot: the parked state and
                // the policy describe the same job.
                paused: after.as_ref().map(|job| job.state == JobState::Paused),
                retry: after.map(|job| job.retry),
            });
        }
        Ok(reports)
    }

    /// Snapshot of one job, or `None` when no job carries that name.
    pub fn description_of(&self, name: &str) -> Option<JobDescription> {
        self.jobs
            .read()
            .get(name)
            .map(|entry| entry.description(name))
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
        // Spawning needs a runtime; checking here — and not only in `start` —
        // keeps `reschedule` and a late `schedule` from panicking when they are
        // called after the runtime is gone.
        if tokio::runtime::Handle::try_current().is_err() {
            return Err(ScheduleError::NoRuntime);
        }
        let handler = {
            let mut jobs = self.jobs.write();
            let Some(entry) = jobs.get_mut(name) else {
                return Ok(());
            };
            if entry.abort.is_some() || entry.state == JobState::Paused {
                // A paused job keeps its parked state: `resume` is what puts it
                // back, not a scheduler-wide start.
                return Ok(());
            }
            entry.state = JobState::Running;
            (
                entry.timing.clone(),
                entry.initial_delay,
                entry.timeout,
                entry.retry,
                Arc::clone(&entry.handler),
                Arc::clone(&entry.in_flight),
            )
        };
        let (timing, initial_delay, timeout, retry, handler, job_in_flight) = handler;
        let jobs = Arc::clone(&self.jobs);
        let running = Arc::clone(&self.running);
        let gauges = AttemptGauges {
            scheduler: Arc::clone(&self.in_flight),
            job: job_in_flight,
        };
        let job_name = name.to_owned();
        // `spawn` is the only fallible step; it panics only outside a runtime,
        // which `start` already checked with `Handle::try_current`.
        let handle = tokio::spawn(async move {
            if !initial_delay.is_zero() {
                tokio::time::sleep(initial_delay).await;
            }
            let mut first_cycle = true;
            while running.load(Ordering::SeqCst) {
                // A calendar job waits for its next instant before the first run:
                // the expression names the instants, and starting the process at
                // 14:00 does not make 03:00 "now". The fixed timings keep running
                // immediately, which is what a period means when it has no origin
                // on the calendar; `initial_delay` was already applied above.
                if first_cycle {
                    first_cycle = false;
                    if let JobTiming::Cron(expression) = &timing {
                        let Some(wait) = wait_until_next(expression) else {
                            stop_without_next_occurrence(&jobs, &job_name, expression);
                            break;
                        };
                        if wait.is_zero() {
                            tokio::task::yield_now().await;
                        } else {
                            tokio::time::sleep(wait).await;
                        }
                    }
                }
                // A cycle is one or more attempts: the first one, and every retry
                // the policy allows after a failure. The whole cycle is timed, so a
                // fixed rate still measures from the start of the first attempt.
                let elapsed = run_cycle(
                    &handler, retry, timeout, &job_name, &jobs, &gauges, &running,
                )
                .await;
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
                    JobTiming::Cron(expression) => match wait_until_next(expression) {
                        Some(wait) => wait,
                        None => {
                            stop_without_next_occurrence(&jobs, &job_name, expression);
                            break;
                        }
                    },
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

/// Runs one cycle of a job — its first attempt and every retry the policy allows —
/// and returns how long the whole cycle took.
///
/// Every attempt is a run: the counters move per attempt, because an attempt that
/// was cut by the timeout or by a failure really ran, and the cadence is measured
/// from the start of the first one, so the backoff eats into the period instead of
/// pushing the next cycle.
async fn run_cycle(
    handler: &JobHandler,
    retry: RetryPolicy,
    timeout: Option<Duration>,
    job_name: &str,
    jobs: &RwLock<BTreeMap<String, JobEntry>>,
    gauges: &AttemptGauges,
    running: &AtomicBool,
) -> Duration {
    let cycle_started = Instant::now();
    let mut attempt = 1;
    loop {
        let started = Instant::now();
        let started_at = SystemTime::now();
        let result = {
            // The guard lives inside the future, so a run that is cut by the
            // timeout stops counting as in flight exactly when it is dropped.
            let _run = InFlightRun::start(gauges);
            let run = handler();
            match timeout {
                Some(limit) => match tokio::time::timeout(limit, run).await {
                    Ok(result) => result,
                    Err(_) => Err(format!("timed out after {}", format_duration(limit))),
                },
                None => run.await,
            }
        };
        let attempt_elapsed = started.elapsed();
        {
            let mut jobs = jobs.write();
            if let Some(entry) = jobs.get_mut(job_name) {
                entry.executions = entry.executions.saturating_add(1);
                entry.last_duration = Some(attempt_elapsed);
                match &result {
                    Ok(()) => entry.last_error = None,
                    Err(error) => {
                        entry.failures = entry.failures.saturating_add(1);
                        entry.last_error = Some(error.clone());
                    }
                }
                // The run is remembered as it ended, which is the same instant the
                // counters move: the history is the counters, one run at a time.
                entry.record_run(JobRun {
                    started: started_at,
                    duration: attempt_elapsed,
                    // Borrowed, not consumed: the retry loop still has to read it.
                    error: result.as_ref().err().cloned(),
                });
            }
        }
        match result {
            Ok(()) => break,
            Err(error) => {
                // Attempts are bounded and the stop flag is honoured between them,
                // so a job that keeps failing cannot keep a drain from finishing or
                // a stop from taking effect.
                if attempt >= retry.max_attempts || !running.load(Ordering::SeqCst) {
                    break;
                }
                let backoff = retry.delay_before(attempt + 1);
                crate::log_warn!(
                    target: "linda::scheduling",
                    "job `{job_name}` failed on attempt {attempt} of {}: \
                     {error}; retrying in {}",
                    retry.max_attempts,
                    format_duration(backoff)
                );
                if backoff.is_zero() {
                    tokio::task::yield_now().await;
                } else {
                    tokio::time::sleep(backoff).await;
                }
                attempt += 1;
            }
        }
    }
    cycle_started.elapsed()
}

/// The gap between now and the expression's next instant; `None` when the
/// expression has no next occurrence at all.
fn wait_until_next(expression: &CronExpression) -> Option<Duration> {
    let now = SystemTime::now();
    expression
        .next_after(now)
        .map(|next| next.duration_since(now).unwrap_or(Duration::ZERO))
}

/// Marks a job stopped because its expression can never fire again — the 30th of
/// February — instead of spinning on a search that will find nothing.
fn stop_without_next_occurrence(
    jobs: &RwLock<BTreeMap<String, JobEntry>>,
    job_name: &str,
    expression: &CronExpression,
) {
    crate::log_warn!(
        target: "linda::scheduling",
        "job `{job_name}` stopped: `{}` has no next occurrence",
        expression.expression()
    );
    if let Some(entry) = jobs.write().get_mut(job_name) {
        entry.state = JobState::Stopped;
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
    fn a_zone_moves_a_calendar_job_to_another_clock() {
        let madrid = JobTiming::cron_in("0 30 8 * * MON-FRI", "+02:00").expect("an offset");
        assert_eq!(madrid.kind(), "cron");
        assert_eq!(madrid.period(), None);
        assert_eq!(madrid.cadence(), "cron `0 30 8 * * MON-FRI` at +02:00");
        let expression = madrid.cron_expression().expect("expression");
        assert_eq!(expression.zone().offset_seconds(), 7_200);
        assert_eq!(expression.zone().offset().as_deref(), Some("+02:00"));
        // 07:31:40 UTC on Thursday 2026-10-08 is 1h01m40s after 06:30, which is
        // 08:30 on a +02:00 clock — the instant the expression names.
        assert!(expression.matches_millis(1_791_444_700_000 - 3_700_000));
        // The same instant is not 08:30 in UTC, so the zone is doing the work.
        assert!(!CronExpression::parse("0 30 8 * * MON-FRI")
            .expect("valid")
            .matches_millis(1_791_444_700_000 - 3_700_000));

        let scheduler = JobScheduler::new();
        scheduler
            .schedule_cron_in("morning_round", "0 30 8 * * MON-FRI", "+02:00", || async {
                Ok(())
            })
            .expect("registration");
        assert_eq!(
            scheduler
                .description_of("morning_round")
                .expect("the job")
                .timing
                .cadence(),
            madrid.cadence()
        );

        // A zone that is not a fixed offset cannot be honoured, and says so with
        // its own error instead of being read as UTC.
        let error = scheduler
            .schedule_cron_in("broken", "0 0 3 * * *", "Europe/Madrid", || async {
                Ok(())
            })
            .expect_err("no time zone database");
        match error {
            ScheduleError::InvalidZone { zone, reason } => {
                assert_eq!(zone, "Europe/Madrid");
                assert!(reason.contains("named zones"), "{reason}");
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
    fn an_override_replaces_only_the_fields_it_sets() {
        use crate::EnvironmentBuilder;

        let scheduler = JobScheduler::new();
        scheduler
            .schedule_with_initial_delay(
                "heartbeat",
                JobTiming::FixedRate(Duration::from_secs(60)),
                Duration::from_secs(5),
                || async { Ok(()) },
            )
            .expect("registration");
        let properties = SchedulingProperties::from_environment(
            &EnvironmentBuilder::new()
                .property("scheduling.jobs.heartbeat.fixed-rate", "45s")
                .property("scheduling.jobs.ghost.fixed-rate", "5s")
                .build(),
        )
        .expect("properties");

        let reports = scheduler
            .apply_schedules(&properties.jobs)
            .expect("a readable table");

        // Reports follow the map's order, which is the order jobs are listed in.
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].name, "ghost");
        assert_eq!(reports[0].outcome, ScheduleOutcome::NotRegistered);
        assert_eq!(reports[0].summary(), "ghost -> not registered");
        assert_eq!(reports[1].summary(), "heartbeat -> fixedRate every 45s");

        // The cadence moved, the first-run delay did not, and the counters are the
        // job's own: an override reprograms, it does not re-register.
        let description = scheduler.description_of("heartbeat").expect("the job");
        assert_eq!(
            description.timing,
            JobTiming::FixedRate(Duration::from_secs(45))
        );
        assert_eq!(description.initial_delay, Duration::from_secs(5));
        assert!(description.overridden);
        assert_eq!(description.executions, 0);
        assert!(description.failures == 0);
    }

    #[test]
    fn disabling_removes_the_job_and_missing_names_are_reported() {
        use crate::EnvironmentBuilder;

        let scheduler = JobScheduler::new();
        for name in ["heartbeat", "pet_inventory"] {
            scheduler
                .schedule(
                    name,
                    JobTiming::FixedRate(Duration::from_secs(30)),
                    || async { Ok(()) },
                )
                .expect("registration");
        }
        let properties = SchedulingProperties::from_environment(
            &EnvironmentBuilder::new()
                .property("scheduling.jobs.heartbeat.enabled", "off")
                .property("scheduling.jobs.linda.cache-sweep.fixed-delay", "90s")
                .build(),
        )
        .expect("properties");

        let reports = scheduler
            .apply_schedules(&properties.jobs)
            .expect("a readable table");

        assert_eq!(
            reports[0].summary(),
            "heartbeat -> removed",
            "a name with no dot before the field is still a job name"
        );
        assert_eq!(reports[0].outcome, ScheduleOutcome::Removed);
        assert_eq!(reports[1].summary(), "linda.cache-sweep -> not registered");
        assert!(!scheduler.cancel("heartbeat"), "it was already cancelled");
        assert_eq!(scheduler.job_count(), 1);
        assert_eq!(
            scheduler
                .description_of("pet_inventory")
                .expect("the job")
                .timing,
            JobTiming::FixedRate(Duration::from_secs(30))
        );
    }

    #[test]
    fn reads_the_jobs_table_and_refuses_malformed_entries() {
        use crate::EnvironmentBuilder;

        let environment = EnvironmentBuilder::new()
            .property("scheduling.jobs.heartbeat.fixed-rate", "45s")
            .property("scheduling.jobs.morning_round.cron", "0 30 8 * * MON-FRI")
            .property("scheduling.jobs.morning_round.zone", "+02:00")
            .property("scheduling.jobs.legacy_report.enabled", "false")
            .build();
        let properties = SchedulingProperties::from_environment(&environment).expect("properties");
        assert_eq!(properties.jobs.len(), 3);
        assert_eq!(
            properties.jobs["morning_round"]
                .timing
                .as_ref()
                .map(JobTiming::cadence),
            Some("cron `0 30 8 * * MON-FRI` at +02:00".to_owned())
        );
        assert_eq!(properties.jobs["legacy_report"].enabled, Some(false));

        // A malformed entry fails the startup naming the whole key, the same way
        // `scheduling.drain-timeout` does.
        for (pair, expected_key, expected_reason) in [
            (
                ("scheduling.jobs.heartbeat.freq", "45s"),
                "scheduling.jobs.heartbeat.freq",
                "fixed-rate",
            ),
            (
                ("scheduling.jobs.heartbeat.zone", "+02:00"),
                "scheduling.jobs.heartbeat.zone",
                "applies to a `cron`",
            ),
            (
                ("scheduling.jobs.heartbeat.cron", "0 99 * * * *"),
                "scheduling.jobs.heartbeat.cron",
                "minute",
            ),
            (
                ("scheduling.jobs.heartbeat", "1m"),
                "scheduling.jobs.heartbeat",
                "scheduling.jobs.<name>.<field>",
            ),
        ] {
            let error = SchedulingProperties::from_environment(
                &EnvironmentBuilder::new().property(pair.0, pair.1).build(),
            )
            .expect_err("the entry should be rejected");
            match error {
                ScheduleError::InvalidConfiguration { key, reason } => {
                    assert_eq!(key, expected_key);
                    assert!(reason.contains(expected_reason), "{reason}");
                }
                other => panic!("unexpected error: {other:?}"),
            }
        }
    }

    #[test]
    fn rescheduling_needs_the_job_to_exist() {
        let scheduler = JobScheduler::new();
        assert_eq!(
            scheduler.reschedule(
                "ghost",
                JobTiming::FixedRate(Duration::from_secs(5)),
                Duration::ZERO
            ),
            Err(ScheduleError::UnknownJob("ghost".to_owned()))
        );
        assert_eq!(
            scheduler.reschedule_cron("ghost", "0 0 3 * * *"),
            Err(ScheduleError::UnknownJob("ghost".to_owned()))
        );
        assert_eq!(
            scheduler.job_count(),
            0,
            "nothing is created from an override"
        );
    }

    #[test]
    fn a_retry_policy_backs_off_geometrically_and_saturates() {
        let policy = RetryPolicy::attempts(3)
            .with_backoff(Duration::from_millis(500))
            .with_multiplier(2);
        assert!(policy.retries());
        assert_eq!(policy.delay_before(1), Duration::ZERO);
        assert_eq!(policy.delay_before(2), Duration::from_millis(500));
        assert_eq!(policy.delay_before(3), Duration::from_secs(1));
        assert_eq!(policy.describe(), "3 attempts, backoff 500ms x2");

        // A policy with no attempts to spend has no delay and says so.
        assert_eq!(RetryPolicy::none().describe(), "no retries");
        assert!(!RetryPolicy::none().retries());
        assert_eq!(RetryPolicy::none().delay_before(4), Duration::ZERO);
        assert_eq!(RetryPolicy::default(), RetryPolicy::none());
        // Zero is read as one rather than as «never run» or «never wait».
        assert_eq!(RetryPolicy::attempts(0).max_attempts, 1);
        assert_eq!(RetryPolicy::attempts(2).with_multiplier(0).multiplier, 1);

        // An ambitious policy slows the job down instead of overflowing: the
        // factor saturates at `u32::MAX`, so the wait stops growing there.
        let huge = RetryPolicy::attempts(200)
            .with_backoff(Duration::from_secs(1))
            .with_multiplier(1_000_000);
        assert!(huge.delay_before(200) > Duration::from_secs(1));
        assert_eq!(huge.delay_before(200), Duration::from_secs(u32::MAX as u64));
    }

    #[test]
    fn reads_the_retry_fields_and_refuses_impossible_ones() {
        use crate::EnvironmentBuilder;

        let properties = SchedulingProperties::from_environment(
            &EnvironmentBuilder::new()
                .property("scheduling.jobs.pet_inventory.max-attempts", "3")
                .property("scheduling.jobs.pet_inventory.backoff", "1s")
                .property("scheduling.jobs.pet_inventory.backoff-multiplier", "2")
                .build(),
        )
        .expect("properties");
        let schedule = &properties.jobs["pet_inventory"];
        assert_eq!(schedule.max_attempts, Some(3));
        assert_eq!(schedule.backoff, Some(Duration::from_secs(1)));
        assert_eq!(schedule.backoff_multiplier, Some(2));

        // Zero attempts, a zero multiplier and a word where a number belongs are
        // all refused where they are written.
        for (key, value, expected) in [
            ("max-attempts", "0", "starts at one"),
            ("max-attempts", "three", "not attempts"),
            ("backoff-multiplier", "0", "starts at one"),
            ("backoff-multiplier", "2.5", "not a multiplier"),
        ] {
            let key = format!("scheduling.jobs.report.{key}");
            let error = SchedulingProperties::from_environment(
                &EnvironmentBuilder::new()
                    .property(key.clone(), value)
                    .build(),
            )
            .expect_err("the value cannot be used");
            match error {
                ScheduleError::InvalidConfiguration {
                    key: reported,
                    reason,
                } => {
                    assert_eq!(reported, key);
                    assert!(reason.contains(expected), "{reason}");
                }
                other => panic!("unexpected error: {other:?}"),
            }
        }
    }

    #[test]
    fn an_override_moves_the_retry_policy_and_keeps_it_when_only_the_cadence_moves() {
        use crate::EnvironmentBuilder;

        let scheduler = JobScheduler::new();
        scheduler
            .schedule_with_settings(
                "pet_inventory",
                JobTiming::FixedDelay(Duration::from_secs(30)),
                JobSettings::default().with_retry(RetryPolicy::attempts(2)),
                || async { Ok(()) },
            )
            .expect("registration");
        assert_eq!(
            scheduler
                .description_of("pet_inventory")
                .expect("job")
                .retry,
            RetryPolicy::attempts(2)
        );

        // Retuning only the backoff inherits the attempts the job already had; the
        // summary says the policy in force, not what the table wrote.
        let properties = SchedulingProperties::from_environment(
            &EnvironmentBuilder::new()
                .property("scheduling.jobs.pet_inventory.backoff", "2s")
                .build(),
        )
        .expect("properties");
        let reports = scheduler
            .apply_schedules(&properties.jobs)
            .expect("a readable table");
        assert_eq!(
            reports[0].summary(),
            "pet_inventory -> fixedDelay every 30s (2 attempts, backoff 2s x1)"
        );
        let retry = scheduler
            .description_of("pet_inventory")
            .expect("job")
            .retry;
        assert_eq!(retry.max_attempts, 2);
        assert_eq!(retry.backoff, Duration::from_secs(2));

        // A backoff with nothing to spend it on is a configuration that does
        // nothing: it is reported with the key that is missing, and the job keeps
        // the policy it had.
        let broken = SchedulingProperties::from_environment(
            &EnvironmentBuilder::new()
                .property("scheduling.jobs.report.backoff", "1s")
                .build(),
        )
        .expect("properties");
        scheduler
            .schedule(
                "report",
                JobTiming::FixedRate(Duration::from_secs(5)),
                || async { Ok(()) },
            )
            .expect("registration");
        match scheduler.apply_schedules(&broken.jobs) {
            Err(ScheduleError::InvalidConfiguration { key, reason }) => {
                assert_eq!(key, "scheduling.jobs.report.max-attempts");
                assert!(reason.contains("above one"), "{reason}");
            }
            other => panic!("unexpected result: {other:?}"),
        }
        assert!(!scheduler
            .description_of("report")
            .expect("job")
            .retry
            .retries());

        // A reschedule of the cadence alone leaves the retries alone too.
        scheduler
            .reschedule(
                "pet_inventory",
                JobTiming::FixedDelay(Duration::from_secs(45)),
                Duration::ZERO,
            )
            .expect("reschedule");
        assert_eq!(
            scheduler
                .description_of("pet_inventory")
                .expect("job")
                .retry,
            retry
        );
        scheduler
            .reschedule_with_settings(
                "pet_inventory",
                JobTiming::FixedDelay(Duration::from_secs(45)),
                JobSettings::default(),
            )
            .expect("reschedule with settings");
        assert!(!scheduler
            .description_of("pet_inventory")
            .expect("job")
            .retry
            .retries());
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
    async fn a_calendar_job_waits_for_its_instant_instead_of_running_at_boot() {
        let scheduler = JobScheduler::new();
        // The 29th of February at 03:00 is years away, so the first cycle is a wait
        // and not a run; an expression one minute away would race the test.
        scheduler
            .schedule_cron("leap_night", "0 0 3 29 2 *", || async { Ok(()) })
            .expect("registration");
        // An expression that can never fire stops its job before the first run.
        scheduler
            .schedule_cron("impossible", "0 0 0 30 2 *", || async { Ok(()) })
            .expect("registration");

        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 2).await;

        let leap = scheduler.description_of("leap_night").expect("the job");
        assert_eq!(leap.executions, 0, "the calendar decides when it runs");
        assert_eq!(
            leap.state,
            JobState::Running,
            "it is scheduled, not stopped"
        );
        let impossible = scheduler.description_of("impossible").expect("the job");
        assert_eq!(impossible.executions, 0);
        assert_eq!(
            impossible.state,
            JobState::Stopped,
            "nothing can match, so the job stops instead of spinning"
        );

        scheduler.shutdown();
    }

    #[tokio::test]
    async fn the_history_keeps_the_most_recent_runs_newest_first() {
        let scheduler = JobScheduler::new();
        let runs = Arc::new(AtomicUsize::new(0));
        {
            let runs = Arc::clone(&runs);
            scheduler
                .schedule("tick", JobTiming::FixedRate(TICK), move || {
                    let runs = Arc::clone(&runs);
                    async move {
                        let attempt = runs.fetch_add(1, Ordering::SeqCst) + 1;
                        // Every second run fails, so the history has to keep both
                        // kinds apart and remember which error belonged to which run.
                        if attempt.is_multiple_of(2) {
                            Err(format!("attempt {attempt} failed"))
                        } else {
                            Ok(())
                        }
                    }
                })
                .expect("registration");
        }
        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 5).await;
        scheduler.shutdown();

        let history = scheduler.description_of("tick").expect("the job").history;
        assert!(history.len() >= 2, "the runs were recorded: {history:?}");
        assert!(history.len() <= JobScheduler::RUNS_KEPT);
        // Newest first: the last run the counters saw is the one at the front.
        assert!(history[0].started >= history[1].started);
        // Every second run fails in this handler, so neighbouring runs always
        // disagree about having failed: the history kept each one's own error.
        for pair in history.windows(2) {
            assert_ne!(pair[0].error.is_some(), pair[1].error.is_some(), "{pair:?}");
        }
        assert!(history.iter().any(|run| run.error.is_some()));
        assert!(history.iter().any(|run| run.error.is_none()));
    }

    #[tokio::test]
    async fn the_history_is_a_ring_bounded_by_runs_kept() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule("tick", JobTiming::FixedRate(TICK), || async { Ok(()) })
            .expect("registration");
        scheduler.start().expect("start");
        tokio::time::sleep(TICK * (JobScheduler::RUNS_KEPT as u32 + 10)).await;
        scheduler.shutdown();

        let description = scheduler.description_of("tick").expect("the job");
        assert!(description.executions > JobScheduler::RUNS_KEPT as u64);
        // The ring is full and no fuller: the oldest runs fell off, so a scheduler
        // that lives for weeks does not grow a log in memory.
        assert_eq!(description.history.len(), JobScheduler::RUNS_KEPT);
        assert_eq!(description.history[0].error, None);
    }

    #[tokio::test]
    async fn a_job_registered_paused_never_cycles_until_it_is_resumed() {
        let scheduler = JobScheduler::new();
        let runs = Arc::new(AtomicUsize::new(0));
        {
            let runs = Arc::clone(&runs);
            scheduler
                .schedule_with_settings(
                    "report",
                    JobTiming::FixedRate(TICK),
                    JobSettings::default().with_paused(true),
                    move || {
                        let runs = Arc::clone(&runs);
                        async move {
                            runs.fetch_add(1, Ordering::SeqCst);
                            Ok(())
                        }
                    },
                )
                .expect("registration");
        }

        // Visible and parked before anything starts: a snapshot taken at boot
        // already says what the deployment asked for.
        assert_eq!(
            scheduler.description_of("report").expect("job").state,
            JobState::Paused
        );

        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 4).await;
        assert_eq!(
            runs.load(Ordering::SeqCst),
            0,
            "a parked job does not start"
        );

        // `run_now` still runs it once, and `resume` is what puts it back on its
        // cadence — registered parked is the same state `pause` leaves.
        scheduler.run_now("report").expect("trigger");
        tokio::time::sleep(TICK * 2).await;
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert_eq!(scheduler.resume("report"), Ok(JobState::Running));
        tokio::time::sleep(TICK * 3).await;
        assert!(runs.load(Ordering::SeqCst) > 1, "resumed");
        scheduler.shutdown();
    }

    #[tokio::test]
    async fn rescheduling_hands_a_parks_decision_to_the_new_settings() {
        let scheduler = JobScheduler::new();
        let runs = Arc::new(AtomicUsize::new(0));
        let counting = {
            let runs = Arc::clone(&runs);
            move || {
                let runs = Arc::clone(&runs);
                async move {
                    runs.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            }
        };
        scheduler
            .schedule("tick", JobTiming::FixedRate(TICK), counting)
            .expect("registration");
        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 3).await;
        assert!(runs.load(Ordering::SeqCst) >= 1);

        // A reschedule that parks the job stops the cadence and leaves it parked …
        scheduler
            .reschedule_with_settings(
                "tick",
                JobTiming::FixedRate(TICK),
                JobSettings::default().with_paused(true),
            )
            .expect("park by reschedule");
        assert_eq!(
            scheduler.description_of("tick").expect("job").state,
            JobState::Paused
        );
        tokio::time::sleep(TICK * 3).await;
        let parked = scheduler.description_of("tick").expect("job").executions;
        tokio::time::sleep(TICK * 3).await;
        assert_eq!(
            scheduler.description_of("tick").expect("job").executions,
            parked,
            "the cadence stopped"
        );
        assert!(parked >= 1, "the counters it already had are kept");

        // … and new settings that no longer park it are what hand it back; a
        // plain `reschedule` keeps the park, as it keeps the retries.
        scheduler
            .reschedule_with_settings("tick", JobTiming::FixedRate(TICK), JobSettings::default())
            .expect("unpark by reschedule");
        assert_eq!(
            scheduler.description_of("tick").expect("job").state,
            JobState::Running
        );
        tokio::time::sleep(TICK * 3).await;
        assert!(
            scheduler.description_of("tick").expect("job").executions > parked,
            "the cadence came back"
        );
        scheduler.shutdown();
    }

    #[tokio::test]
    async fn in_flight_counts_the_attempt_of_this_job_only() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule("slow", JobTiming::FixedRate(TICK * 100), || async {
                tokio::time::sleep(TICK * 6).await;
                Ok(())
            })
            .expect("registration");
        scheduler
            .schedule("quick", JobTiming::FixedRate(TICK * 100), || async {
                Ok(())
            })
            .expect("registration");

        assert!(!scheduler.description_of("slow").expect("job").in_flight);
        scheduler.run_now("slow").expect("trigger");
        tokio::time::sleep(TICK).await;

        // The gauge names the job: the one whose attempt is running says so, the
        // one that is idle does not, and the scheduler-wide count has the same one.
        assert!(scheduler.description_of("slow").expect("job").in_flight);
        assert!(!scheduler.description_of("quick").expect("job").in_flight);
        assert_eq!(scheduler.in_flight(), 1);

        tokio::time::sleep(TICK * 8).await;
        assert!(!scheduler.description_of("slow").expect("job").in_flight);
        assert_eq!(scheduler.in_flight(), 0);
        assert_eq!(
            scheduler.description_of("slow").expect("job").history.len(),
            1
        );
    }

    #[tokio::test]
    async fn an_attempt_that_outlives_its_limit_is_cut_and_retried() {
        let scheduler = JobScheduler::new();
        let runs = Arc::new(AtomicUsize::new(0));
        {
            let runs = Arc::clone(&runs);
            scheduler
                .schedule_with_settings(
                    "slow",
                    JobTiming::FixedRate(Duration::from_secs(30)),
                    JobSettings::default()
                        .with_timeout(TICK)
                        .with_retry(RetryPolicy::attempts(2)),
                    move || {
                        let runs = Arc::clone(&runs);
                        async move {
                            runs.fetch_add(1, Ordering::SeqCst);
                            // Far longer than the limit, so every attempt is cut.
                            tokio::time::sleep(TICK * 20).await;
                            Ok(())
                        }
                    },
                )
                .expect("registration");
        }

        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 6).await;

        // Two attempts, both cut: the timeout is a failure like any other, so the
        // policy is what decides whether there is a second one.
        let description = scheduler.description_of("slow").expect("the job");
        assert_eq!(description.executions, 2);
        assert_eq!(description.failures, 2);
        assert!(
            description
                .last_error
                .as_deref()
                .is_some_and(|error| error.contains("timed out after")),
            "{:?}",
            description.last_error
        );
        assert_eq!(runs.load(Ordering::SeqCst), 2);
        scheduler.shutdown();
    }

    #[tokio::test]
    async fn a_job_can_be_parked_and_resumed_while_the_scheduler_runs() {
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
        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 4).await;
        let before = runs.load(Ordering::SeqCst);
        assert!(before >= 1, "the cadence was running");

        assert_eq!(scheduler.pause("tick"), Ok(JobState::Paused));
        assert_eq!(
            scheduler.description_of("tick").expect("job").state,
            JobState::Paused
        );
        // A cycle that was already in flight when the job was parked is allowed to
        // land (that is what `pause` not being `cancel` means), so the reading that
        // must not move is taken after it has.
        tokio::time::sleep(TICK * 3).await;
        let parked = runs.load(Ordering::SeqCst);
        let parked_counters = scheduler.description_of("tick").expect("job").executions;
        tokio::time::sleep(TICK * 4).await;
        assert_eq!(
            runs.load(Ordering::SeqCst),
            parked,
            "a parked job runs no cycles, and its counters stay put"
        );
        assert_eq!(
            scheduler.description_of("tick").expect("job").executions,
            parked_counters
        );

        assert_eq!(scheduler.resume("tick"), Ok(JobState::Running));
        tokio::time::sleep(TICK * 4).await;
        assert!(
            runs.load(Ordering::SeqCst) > parked,
            "resuming puts the cadence back"
        );
        assert!(
            scheduler.description_of("tick").expect("job").executions >= parked_counters,
            "the counters were never reset"
        );
        scheduler.shutdown();
    }

    #[tokio::test]
    async fn run_now_runs_a_parked_job_without_unparking_it() {
        let scheduler = JobScheduler::new();
        let runs = Arc::new(AtomicUsize::new(0));
        {
            let runs = Arc::clone(&runs);
            scheduler
                .schedule("sweep", JobTiming::FixedRate(TICK), move || {
                    let runs = Arc::clone(&runs);
                    async move {
                        runs.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    }
                })
                .expect("registration");
        }
        scheduler.start().expect("start");
        scheduler.pause("sweep").expect("pause");
        // Parked first, and read after the cycle that was in flight has landed: from
        // here on nothing may move the counters except the trigger itself.
        tokio::time::sleep(TICK * 3).await;
        let parked = runs.load(Ordering::SeqCst);

        scheduler.run_now("sweep").expect("trigger");
        tokio::time::sleep(TICK * 3).await;

        // The trigger ran the handler once, through the same counters as a cycle,
        // and left the job parked: that is the «run it now, keep it off the
        // cadence» an operator asks for.
        assert_eq!(runs.load(Ordering::SeqCst), parked + 1);
        let description = scheduler.description_of("sweep").expect("the job");
        // The counter is a `u64`; the atomic the test reads is a `usize`.
        assert_eq!(description.executions, parked as u64 + 1);
        assert_eq!(description.failures, 0);
        assert_eq!(description.state, JobState::Paused);
        tokio::time::sleep(TICK * 3).await;
        assert_eq!(runs.load(Ordering::SeqCst), parked + 1, "still parked");
        scheduler.shutdown();
    }

    #[tokio::test]
    async fn starting_the_scheduler_leaves_a_parked_job_parked() {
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
        scheduler.pause("tick").expect("pause");

        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 4).await;

        // `resume` is what puts a parked job back, not a scheduler-wide start:
        // parking is a decision about the job, not about the runtime.
        assert_eq!(runs.load(Ordering::SeqCst), 0);
        assert_eq!(
            scheduler.description_of("tick").expect("job").state,
            JobState::Paused
        );
        scheduler.shutdown();
    }

    #[tokio::test]
    async fn a_failing_run_is_retried_before_the_cadence_moves() {
        let scheduler = JobScheduler::new();
        let runs = Arc::new(AtomicUsize::new(0));
        {
            let runs = Arc::clone(&runs);
            scheduler
                .schedule_with_settings(
                    "flaky",
                    JobTiming::FixedRate(Duration::from_secs(30)),
                    JobSettings::default().with_retry(RetryPolicy::attempts(3).with_backoff(TICK)),
                    move || {
                        let runs = Arc::clone(&runs);
                        async move {
                            // Fails twice and succeeds on the third attempt, which
                            // is the one that ends the cycle.
                            if runs.fetch_add(1, Ordering::SeqCst) < 2 {
                                Err(String::from("not yet"))
                            } else {
                                Ok(())
                            }
                        }
                    },
                )
                .expect("registration");
        }

        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 8).await;

        // Three attempts inside the first cycle — the period is thirty seconds, so
        // nothing else had a chance to run — and the success cleared the error.
        let description = scheduler.description_of("flaky").expect("the job");
        assert_eq!(description.executions, 3, "every attempt really ran");
        assert_eq!(description.failures, 2);
        assert_eq!(description.last_error, None);
        assert_eq!(description.state, JobState::Running);
        scheduler.shutdown();
    }

    #[tokio::test]
    async fn retries_stop_at_the_policy_and_every_attempt_is_counted() {
        let scheduler = JobScheduler::new();
        scheduler
            .schedule_with_settings(
                "broken",
                JobTiming::FixedRate(Duration::from_secs(30)),
                JobSettings::default().with_retry(RetryPolicy::attempts(2)),
                || async { Err(String::from("still broken")) },
            )
            .expect("registration");

        scheduler.start().expect("start");
        tokio::time::sleep(TICK * 8).await;

        // The policy bounds the attempts, so the cycle ends after the second one
        // and the next one waits for the period: without a bound, a job that keeps
        // failing would run back to back for ever.
        let description = scheduler.description_of("broken").expect("the job");
        assert_eq!(description.executions, 2);
        assert_eq!(description.failures, 2);
        assert_eq!(description.last_error.as_deref(), Some("still broken"));
        scheduler.shutdown();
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
        let maximum = (elapsed.as_millis() / (TICK * 3).as_millis()) as u64 + 1;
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
