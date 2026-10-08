//! Runs the real `linda-core/src/schedule.rs` without cargo.
//!
//! The module is compiled exactly as it ships — `mod schedule` below points at the
//! crate's own file, `mod cron` at the parser it uses, and `mod configuration` at
//! the real `parse_boolean` — and only the crate root is stand-in code: an
//! `Environment` with the three lookups the scheduler reads, the `log_*!` macros
//! (which append to a buffer a check can read), and `shim_tokio.rs`, which
//! `run.sh` links as the `tokio` crate for this binary alone.
//!
//! This binary is a **runner**, not a `--test` binary, and that is a deliberate
//! trade: `schedule.rs`'s own tests are `#[tokio::test]` and spawn real tasks, so
//! compiling the module as a test crate would pull in tests that cannot run
//! without the crate this sandbox cannot download. Everything that needs no
//! runtime is checked here — registration, zones, overrides, the report — and the
//! timing behaviour stays covered by `cargo test`, which has the real Tokio. The
//! runner prints the same `test result:` summary line so `run.sh` and the totals
//! in the documentation stay mechanical.
//!
//! What it already caught: `JobEntry::description` moving a non-`Copy` `JobTiming`
//! out of `&self`, a compile error no other offline binary compiles.

#[path = "../../crates/linda-core/src/configuration.rs"]
mod configuration;
#[path = "../../crates/linda-core/src/cron.rs"]
mod cron;
#[path = "../../crates/linda-core/src/duration.rs"]
mod duration;
#[path = "../../crates/linda-core/src/schedule.rs"]
mod schedule;

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

pub use crate::configuration::{parse_boolean, ConfigurationPropertiesError};
pub use crate::cron::{CronError, CronExpression, CronZone, SEARCH_HORIZON_DAYS};
pub use crate::duration::format_duration;
pub use crate::schedule::*;

/// Values the scheduler can read, with the same lookup rules as the real one:
/// the winning value per key, dashes and dots spelled as they are written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Environment {
    values: BTreeMap<String, String>,
}

impl Environment {
    /// An environment with no properties.
    pub fn new() -> Self {
        Self::default()
    }

    /// An environment built from `key = value` pairs.
    pub fn with(pairs: &[(&str, &str)]) -> Self {
        Self {
            values: pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    /// The value of `key`, if any source provides it.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Every property, sorted by key.
    pub fn properties(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    /// The value of `key`, or `default` when no source provides it.
    pub fn get_or(&self, key: &str, default: impl Into<String>) -> String {
        self.get(key)
            .map(str::to_owned)
            .unwrap_or_else(|| default.into())
    }
}

/// Lines the scheduler logged, kept so a check can read them.
static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Appends one formatted log line; called by the macros below.
pub fn record_log(level: &str, target: &str, message: std::fmt::Arguments<'_>) {
    if let Ok(mut logs) = LOGS.lock() {
        logs.push(format!("{level} {target} {message}"));
    }
}

/// Lines logged since the last [`clear_logs`].
pub fn logs() -> Vec<String> {
    LOGS.lock().map(|logs| logs.clone()).unwrap_or_default()
}

/// Forgets the lines logged so far, so a check reads only its own.
pub fn clear_logs() {
    if let Ok(mut logs) = LOGS.lock() {
        logs.clear();
    }
}

/// Logs a record at `DEBUG`, the shape the real macro has.
#[macro_export]
macro_rules! log_debug {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::record_log("DEBUG", $target, format_args!($($arg)+))
    };
    ($($arg:tt)+) => {
        $crate::record_log("DEBUG", module_path!(), format_args!($($arg)+))
    };
}

/// Logs a record at `INFO`, the shape the real macro has.
#[macro_export]
macro_rules! log_info {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::record_log("INFO", $target, format_args!($($arg)+))
    };
    ($($arg:tt)+) => {
        $crate::record_log("INFO", module_path!(), format_args!($($arg)+))
    };
}

/// Logs a record at `WARN`, the shape the real macro has.
#[macro_export]
macro_rules! log_warn {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::record_log("WARN", $target, format_args!($($arg)+))
    };
    ($($arg:tt)+) => {
        $crate::record_log("WARN", module_path!(), format_args!($($arg)+))
    };
}

/// An environment from `key = value` pairs.
fn env(pairs: &[(&str, &str)]) -> Environment {
    Environment::with(pairs)
}

/// The boolean a job registry hands to a handler; never called here.
fn idle() -> std::future::Ready<Result<(), String>> {
    std::future::ready(Ok(()))
}

/// Registers `name` with `timing` on a fresh scheduler.
fn scheduler_with(name: &str, timing: JobTiming) -> JobScheduler {
    let scheduler = JobScheduler::new();
    scheduler
        .schedule(name, timing, idle)
        .expect("registration");
    scheduler
}

/// The key and reason of a rejected configuration entry.
fn invalid(error: ScheduleError) -> (String, String) {
    match error {
        ScheduleError::InvalidConfiguration { key, reason } => (key, reason),
        other => panic!("expected a rejected configuration entry, got {other:?}"),
    }
}

/// A description is a snapshot: taking one must not move the cadence out of the
/// entry it came from, and taking a second one must see the same thing.
fn descriptions_are_snapshots() {
    let scheduler = scheduler_with("heartbeat", JobTiming::FixedRate(Duration::from_secs(60)));
    let first = scheduler.descriptions();
    let second = scheduler.descriptions();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].timing, second[0].timing);
    assert_eq!(first[0].timing.kind(), "fixedRate");
    assert_eq!(
        first[0].timing.cadence(),
        "fixedRate every 1m",
        "{}",
        first[0].timing.cadence()
    );
    assert_eq!(first[0].state, JobState::Scheduled);
    assert!(!first[0].overridden, "no override was applied");
    assert!(scheduler.description_of("heartbeat").is_some());
    assert!(scheduler.description_of("ghost").is_none());
}

/// A calendar job carries its expression and the clock it was read in.
fn cron_jobs_carry_their_expression_and_zone() {
    let utc = JobTiming::cron("0 0 3 * * *").expect("valid expression");
    assert_eq!(utc.kind(), "cron");
    assert_eq!(utc.period(), None);
    assert_eq!(utc.cadence(), "cron `0 0 3 * * *`");
    assert!(utc.cron_expression().expect("expression").zone().is_utc());

    let madrid =
        JobTiming::cron_in("0 30 8 * * MON-FRI", "+02:00").expect("a fixed offset is accepted");
    assert_eq!(madrid.cadence(), "cron `0 30 8 * * MON-FRI` at +02:00");
    let expression = madrid.cron_expression().expect("expression");
    assert_eq!(expression.expression(), "0 30 8 * * MON-FRI");
    assert_eq!(expression.zone().offset_seconds(), 7_200);
    assert_eq!(expression.zone().offset().as_deref(), Some("+02:00"));

    let scheduler = JobScheduler::new();
    scheduler
        .schedule_cron_in("morning_round", "0 30 8 * * MON-FRI", "+02:00", idle)
        .expect("registration");
    let description = scheduler.description_of("morning_round").expect("the job");
    assert_eq!(description.timing.kind(), "cron");
    assert_eq!(description.timing.cadence(), madrid.cadence());
}

/// A zone that is not an offset is rejected by name, and the job is not created.
fn a_zone_that_is_not_an_offset_is_rejected() {
    let error = JobTiming::cron_in("0 0 3 * * *", "Europe/Madrid").expect_err("no database");
    match error {
        CronError::InvalidZone { zone, reason } => {
            assert_eq!(zone, "Europe/Madrid");
            assert!(reason.contains("named zones"), "{reason}");
        }
        other => panic!("expected an invalid zone, got {other:?}"),
    }
    // A missing sign is a typo far more often than an intent.
    assert!(JobTiming::cron_in("0 0 3 * * *", "02:00").is_err());
    assert!(JobTiming::cron_in("0 0 3 * * *", "+15:00").is_err());

    let scheduler = JobScheduler::new();
    let error = scheduler
        .schedule_cron_in("broken", "0 0 3 * * *", "Europe/Madrid", idle)
        .expect_err("a named zone cannot be honoured");
    match error {
        ScheduleError::InvalidZone { zone, reason } => {
            assert_eq!(zone, "Europe/Madrid");
            assert!(reason.contains("named zones"), "{reason}");
        }
        other => panic!("expected an invalid zone, got {other:?}"),
    }
    assert_eq!(scheduler.job_count(), 0, "nothing was registered");

    // An expression is still rejected with the field that broke.
    let error = scheduler
        .schedule_cron("broken", "0 99 * * * *", idle)
        .expect_err("minute 99");
    match error {
        ScheduleError::InvalidCron { expression, reason } => {
            assert_eq!(expression, "0 99 * * * *");
            assert!(reason.contains("minute"), "{reason}");
        }
        other => panic!("expected an invalid expression, got {other:?}"),
    }
    assert_eq!(scheduler.job_count(), 0);
}

/// An override replaces only the fields its table sets.
fn an_override_replaces_only_what_it_sets() {
    let scheduler = JobScheduler::new();
    scheduler
        .schedule_with_initial_delay(
            "heartbeat",
            JobTiming::FixedRate(Duration::from_secs(60)),
            Duration::from_secs(5),
            idle,
        )
        .expect("registration");
    let properties = SchedulingProperties::from_environment(&env(&[(
        "scheduling.jobs.heartbeat.fixed-rate",
        "45s",
    )]))
    .expect("properties");

    let reports = scheduler
        .apply_schedules(&properties.jobs)
        .expect("a readable table");

    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].name, "heartbeat");
    assert_eq!(reports[0].outcome, ScheduleOutcome::Updated);
    assert_eq!(reports[0].outcome.as_str(), "updated");
    assert_eq!(reports[0].summary(), "heartbeat -> fixedRate every 45s");
    let description = scheduler.description_of("heartbeat").expect("the job");
    assert_eq!(
        description.timing,
        JobTiming::FixedRate(Duration::from_secs(45))
    );
    assert_eq!(
        description.initial_delay,
        Duration::from_secs(5),
        "the delay was not written, so it stays"
    );
    assert!(
        description.overridden,
        "the cadence came from configuration"
    );
    assert_eq!(description.executions, 0, "counters survive an override");
}

/// A job registered with a period can be moved to the calendar, offset included.
fn an_override_can_move_a_job_to_the_calendar() {
    let scheduler = scheduler_with(
        "morning_round",
        JobTiming::FixedRate(Duration::from_secs(3_600)),
    );
    let properties = SchedulingProperties::from_environment(&env(&[
        ("scheduling.jobs.morning_round.cron", "0 30 8 * * MON-FRI"),
        ("scheduling.jobs.morning_round.zone", "+02:00"),
        ("scheduling.jobs.morning_round.initial-delay", "2s"),
    ]))
    .expect("properties");

    let reports = scheduler
        .apply_schedules(&properties.jobs)
        .expect("a readable table");

    assert_eq!(
        reports[0].summary(),
        "morning_round -> cron `0 30 8 * * MON-FRI` at +02:00"
    );
    let description = scheduler.description_of("morning_round").expect("the job");
    assert_eq!(description.timing.kind(), "cron");
    assert_eq!(description.initial_delay, Duration::from_secs(2));
    assert!(description.overridden);
    // The instant it names is 08:30 on the wall clock, which is 06:30 UTC: the
    // calendar a reader compares against is the one the offset describes. The
    // reference is 07:31:40 UTC on Thursday 2026-10-08 (2026-10-08 is a Thursday,
    // so the weekday rule accepts it), 1h01m40s before 08:30 on that clock.
    let expression = description
        .timing
        .cron_expression()
        .expect("a cron timing carries its expression");
    assert!(expression.matches_millis(1_791_444_700_000 - 3_700_000));
    // The same instant is not 08:30 in UTC, so the zone is doing the work.
    assert!(!CronExpression::parse("0 30 8 * * MON-FRI")
        .expect("valid")
        .matches_millis(1_791_444_700_000 - 3_700_000));
}

/// `enabled = false` cancels the job, and a stale override is reported, not fatal.
fn disabling_removes_and_stale_names_are_reported() {
    let scheduler = JobScheduler::new();
    for name in ["heartbeat", "pet_inventory"] {
        scheduler
            .schedule(name, JobTiming::FixedRate(Duration::from_secs(30)), idle)
            .expect("registration");
    }
    let properties = SchedulingProperties::from_environment(&env(&[
        ("scheduling.jobs.heartbeat.enabled", "false"),
        ("scheduling.jobs.ghost.fixed-rate", "5s"),
        ("scheduling.jobs.pet_inventory.fixed-delay", "90s"),
    ]))
    .expect("properties");

    let reports = scheduler
        .apply_schedules(&properties.jobs)
        .expect("a readable table");

    // Reports keep the order of the map: names sort, which is the order jobs do.
    assert_eq!(reports.len(), 3);
    assert_eq!(reports[0].name, "ghost");
    assert_eq!(reports[0].outcome, ScheduleOutcome::NotRegistered);
    assert_eq!(reports[0].summary(), "ghost -> not registered");
    assert!(reports[0].timing.is_none());
    assert_eq!(reports[1].name, "heartbeat");
    assert_eq!(reports[1].outcome, ScheduleOutcome::Removed);
    assert_eq!(reports[1].summary(), "heartbeat -> removed");
    assert_eq!(
        reports[2].summary(),
        "pet_inventory -> fixedDelay every 90s"
    );
    assert_eq!(
        scheduler.job_count(),
        1,
        "one job was removed, none created"
    );
    assert!(scheduler.description_of("heartbeat").is_none());
    assert_eq!(
        scheduler
            .description_of("pet_inventory")
            .expect("the job")
            .timing,
        JobTiming::FixedDelay(Duration::from_secs(90))
    );

    // Disabling something that is not there is not an error either.
    let again = SchedulingProperties::from_environment(&env(&[(
        "scheduling.jobs.heartbeat.enabled",
        "false",
    )]))
    .expect("properties");
    let reports = scheduler
        .apply_schedules(&again.jobs)
        .expect("a readable table");
    assert_eq!(reports[0].outcome, ScheduleOutcome::NotRegistered);
}

/// Rescheduling is for jobs that exist: nothing is created from an override.
fn rescheduling_an_unknown_job_fails() {
    let scheduler = JobScheduler::new();
    let error = scheduler
        .reschedule(
            "ghost",
            JobTiming::FixedRate(Duration::from_secs(5)),
            Duration::ZERO,
        )
        .expect_err("no handler, no job");
    assert_eq!(error, ScheduleError::UnknownJob("ghost".to_owned()));
    assert_eq!(scheduler.job_count(), 0);

    // The public entry point for an override is the same call.
    let error = scheduler
        .reschedule_cron("ghost", "0 0 3 * * *")
        .expect_err("no handler, no job");
    assert_eq!(error, ScheduleError::UnknownJob("ghost".to_owned()));
}

/// Without a runtime the scheduler reports `NoRuntime` and leaves its jobs alone.
fn starting_without_a_runtime_is_an_error_not_a_panic() {
    let scheduler = scheduler_with("heartbeat", JobTiming::FixedRate(Duration::from_secs(30)));
    let error = scheduler.start().expect_err("the shim has no runtime");
    assert_eq!(error, ScheduleError::NoRuntime);
    assert!(!scheduler.is_running());
    assert_eq!(
        scheduler
            .description_of("heartbeat")
            .expect("the job")
            .state,
        JobState::Scheduled,
        "a job that never started stays scheduled"
    );
    // Rescheduling it is still possible: the cadence is data, not a task.
    scheduler
        .reschedule(
            "heartbeat",
            JobTiming::FixedRate(Duration::from_secs(45)),
            Duration::ZERO,
        )
        .expect("the job exists");
    assert!(
        scheduler
            .description_of("heartbeat")
            .expect("the job")
            .overridden
    );
}

/// Names and duplicates are refused where they are written.
/// The `/actuator/jobs` mapping reads three things off a description: the kind,
/// the override flag, and — through the expression — the clock. This check
/// compiles and exercises exactly those expressions, because the actuator crate
/// itself needs the web stack this sandbox cannot download.
fn the_payload_reads_a_job_the_way_the_actuator_does() {
    let scheduler = JobScheduler::new();
    scheduler
        .schedule(
            "inventory",
            JobTiming::FixedRate(Duration::from_secs(30)),
            idle,
        )
        .expect("registration");
    scheduler
        .schedule_cron_in("madrid_nightly", "0 30 8 * * MON-FRI", "+02:00", idle)
        .expect("registration");

    // What a deployment does to the cadence, and what the payload must admit.
    scheduler
        .reschedule(
            "inventory",
            JobTiming::FixedRate(Duration::from_secs(60)),
            Duration::ZERO,
        )
        .expect("reschedule");
    let inventory = scheduler.description_of("inventory").expect("the job");
    assert_eq!(inventory.timing.kind(), "fixedRate");
    assert_eq!(inventory.timing.period(), Some(Duration::from_secs(60)));
    assert!(inventory.overridden, "the cadence moved after registration");
    // The payload publishes the policy the job carries; a job registered without
    // one has `maxAttempts: 1`, which is what `no retries` means in the JSON.
    assert_eq!(inventory.retry.max_attempts, 1);
    assert_eq!(inventory.retry.backoff, Duration::ZERO);
    assert_eq!(inventory.retry.multiplier, 1);
    // No limit registered is no limit published.
    assert_eq!(inventory.timeout, None);
    // A job that never ran has nothing in flight and no runs to publish, which is
    // what `inFlight: false` and `runs: []` mean in the JSON.
    assert!(!inventory.in_flight);
    assert!(inventory.history.is_empty());
    assert_eq!(
        scheduler
            .description_of("madrid_nightly")
            .expect("job")
            .timeout,
        None
    );

    // A job registered parked publishes `paused` from the first snapshot, and the
    // state travels with the policy: the board and the detail say the same thing.
    let parked = JobScheduler::new();
    parked
        .schedule_with_settings(
            "report",
            JobTiming::FixedRate(Duration::from_secs(30)),
            JobSettings::default()
                .with_paused(true)
                .with_timeout(Duration::from_secs(15)),
            idle,
        )
        .expect("registration");
    let report = parked.description_of("report").expect("the job");
    assert_eq!(report.state.as_str(), "paused");
    assert_eq!(report.timeout, Some(Duration::from_secs(15)));
    assert!(!report.in_flight);
    assert!(report.history.is_empty());

    let madrid = scheduler.description_of("madrid_nightly").expect("the job");
    assert_eq!(madrid.timing.kind(), "cron");
    assert!(!madrid.overridden, "registered with the cadence it has");
    let zone = madrid
        .timing
        .cron_expression()
        .and_then(|expression| expression.zone().offset());
    assert_eq!(zone.as_deref(), Some("+02:00"));
    let utc_zone = JobTiming::cron("0 30 8 * * MON-FRI")
        .expect("valid expression")
        .cron_expression()
        .and_then(|expression| expression.zone().offset());
    assert_eq!(
        utc_zone, None,
        "UTC is the absence of a zone in the payload"
    );
}

/// The policy is plain arithmetic, which is what makes it checkable without a
/// runtime: no attempt waits, every later one waits the backoff grown by the
/// multiplier, and an ambitious policy saturates instead of overflowing.
fn a_retry_policy_backs_off_between_attempts() {
    assert_eq!(RetryPolicy::default(), RetryPolicy::none());
    assert!(!RetryPolicy::none().retries());
    assert_eq!(RetryPolicy::none().describe(), "no retries");

    let policy = RetryPolicy::attempts(4)
        .with_backoff(Duration::from_millis(250))
        .with_multiplier(3);
    assert_eq!(policy.delay_before(1), Duration::ZERO);
    assert_eq!(policy.delay_before(2), Duration::from_millis(250));
    assert_eq!(policy.delay_before(3), Duration::from_millis(750));
    assert_eq!(policy.delay_before(4), Duration::from_millis(2_250));
    assert_eq!(policy.describe(), "4 attempts, backoff 250ms x3");

    // A hold with no attempts to spend is not a wait at all.
    assert_eq!(
        RetryPolicy::none()
            .with_backoff(Duration::from_secs(1))
            .delay_before(9),
        Duration::ZERO
    );
    let huge = RetryPolicy::attempts(64)
        .with_backoff(Duration::from_secs(1))
        .with_multiplier(1_000_000);
    assert!(
        huge.delay_before(64) > Duration::from_secs(1),
        "the wait grows, saturated rather than wrapped"
    );

    // Registration carries the policy into the description the payload reads.
    let scheduler = JobScheduler::new();
    scheduler
        .schedule_with_settings(
            "pet_inventory",
            JobTiming::FixedDelay(Duration::from_secs(30)),
            JobSettings::default()
                .with_initial_delay(Duration::from_secs(5))
                .with_retry(policy),
            idle,
        )
        .expect("registration");
    let description = scheduler.description_of("pet_inventory").expect("the job");
    assert_eq!(description.initial_delay, Duration::from_secs(5));
    assert_eq!(description.retry, policy);
    assert!(!description.overridden);
}

/// The table moves the retry policy field by field, and a wait with nothing to
/// spend it on is refused with the key that is missing.
fn an_override_moves_the_retry_policy() {
    let scheduler = JobScheduler::new();
    scheduler
        .schedule_with_settings(
            "pet_inventory",
            JobTiming::FixedDelay(Duration::from_secs(30)),
            JobSettings::default().with_retry(RetryPolicy::attempts(2)),
            idle,
        )
        .expect("registration");

    // Only the backoff is written: the attempts the job already had are the ones
    // the report and the description must show.
    let properties = SchedulingProperties::from_environment(&env(&[(
        "scheduling.jobs.pet_inventory.backoff",
        "2s",
    )]))
    .expect("properties");
    let reports = scheduler
        .apply_schedules(&properties.jobs)
        .expect("a readable table");
    assert_eq!(
        reports[0].summary(),
        "pet_inventory -> fixedDelay every 30s (2 attempts, backoff 2s x1)"
    );
    let description = scheduler.description_of("pet_inventory").expect("the job");
    assert_eq!(description.retry.max_attempts, 2);
    assert_eq!(description.retry.backoff, Duration::from_secs(2));
    assert!(description.overridden);

    // A job that does not retry cannot be told to wait between attempts: the
    // configuration would decide nothing, so it is an error naming the key that
    // would make it mean something.
    scheduler
        .schedule("report", JobTiming::FixedRate(Duration::from_secs(5)), idle)
        .expect("registration");
    let broken =
        SchedulingProperties::from_environment(&env(&[("scheduling.jobs.report.backoff", "1s")]))
            .expect("properties");
    match scheduler.apply_schedules(&broken.jobs) {
        Err(ScheduleError::InvalidConfiguration { key, reason }) => {
            assert_eq!(key, "scheduling.jobs.report.max-attempts");
            assert!(reason.contains("above one"), "{reason}");
        }
        other => panic!("unexpected result: {other:?}"),
    }
    assert!(
        !scheduler
            .description_of("report")
            .expect("the job")
            .retry
            .retries(),
        "the refused table changed nothing"
    );

    // Rescheduling the cadence keeps the retries; only a settings-based
    // reschedule replaces them.
    let kept = scheduler
        .description_of("pet_inventory")
        .expect("the job")
        .retry;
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
            .expect("the job")
            .retry,
        kept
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
        .expect("the job")
        .retry
        .retries());
}

/// Parking, resuming and triggering a job are the operational half of the
/// scheduler, and the half this harness can run: none of them needs a live
/// runtime unless it has to spawn, and without one the answer is the documented
/// `NoRuntime` error rather than a panic.
fn a_job_can_be_parked_resumed_and_triggered() {
    let scheduler = JobScheduler::new();
    for name in ["sweep", "report"] {
        scheduler
            .schedule(name, JobTiming::FixedRate(Duration::from_secs(30)), idle)
            .expect("registration");
    }

    // Parking keeps the job registered and visible, with its counters.
    assert_eq!(scheduler.pause("sweep"), Ok(JobState::Paused));
    let parked = scheduler.description_of("sweep").expect("the job");
    assert_eq!(parked.state, JobState::Paused);
    assert_eq!(parked.state.as_str(), "paused");
    assert_eq!(scheduler.job_count(), 2, "parked is not removed");
    assert!(scheduler.cancel("ghost") == false, "no such job to remove");

    // Resuming with the scheduler stopped puts the job back on `scheduled`, which
    // is what the next `start` picks up.
    assert_eq!(scheduler.resume("sweep"), Ok(JobState::Scheduled));
    assert_eq!(
        scheduler.description_of("sweep").expect("the job").state,
        JobState::Scheduled
    );
    // Resuming something that was not parked is idempotent.
    assert_eq!(scheduler.resume("sweep"), Ok(JobState::Scheduled));
    assert_eq!(scheduler.resume("report"), Ok(JobState::Scheduled));

    // An unknown name is named in the error, never invented.
    for error in [
        scheduler.pause("ghost").expect_err("no such job"),
        scheduler.resume("ghost").expect_err("no such job"),
        scheduler.run_now("ghost").expect_err("no such job"),
    ] {
        assert_eq!(error, ScheduleError::UnknownJob("ghost".to_owned()));
    }

    // A job registered parked is visible as `paused` before anything starts, with
    // no history and nothing in flight: registration already says what the
    // deployment asked for, rather than needing a `pause` right afterwards.
    let parked_at_boot = JobScheduler::new();
    parked_at_boot
        .schedule_with_settings(
            "report",
            JobTiming::FixedRate(Duration::from_secs(30)),
            JobSettings::default().with_paused(true),
            idle,
        )
        .expect("registration");
    let description = parked_at_boot.description_of("report").expect("the job");
    assert_eq!(description.state, JobState::Paused);
    assert_eq!(description.state.as_str(), "paused");
    assert!(!description.in_flight);
    assert!(description.history.is_empty());
    // `start` on a scheduler with no runtime still refuses before touching it, and
    // a paused job is not what it refuses for.
    assert_eq!(parked_at_boot.start(), Err(ScheduleError::NoRuntime));
    assert_eq!(
        parked_at_boot.description_of("report").expect("job").state,
        JobState::Paused
    );
    assert_eq!(JobScheduler::RUNS_KEPT, 8);

    // Triggering needs a runtime and says so instead of panicking; this harness
    // has none, which is exactly the path being checked.
    assert_eq!(scheduler.run_now("sweep"), Err(ScheduleError::NoRuntime));
    assert_eq!(
        scheduler
            .description_of("sweep")
            .expect("the job")
            .executions,
        0,
        "a refused trigger ran nothing"
    );

    // The same three calls answer the same way on a scheduler that is already
    // running with no runtime behind it: pausing is still free, resuming and
    // triggering are not.
    assert_eq!(scheduler.start(), Err(ScheduleError::NoRuntime));
    assert_eq!(scheduler.pause("report"), Ok(JobState::Paused));
    assert_eq!(scheduler.resume("report"), Ok(JobState::Scheduled));
    assert_eq!(scheduler.run_now("report"), Err(ScheduleError::NoRuntime));
}

fn names_are_validated() {
    let scheduler = JobScheduler::new();
    assert_eq!(
        scheduler.schedule("   ", JobTiming::FixedRate(Duration::from_secs(1)), idle),
        Err(ScheduleError::InvalidName)
    );
    scheduler
        .schedule("report", JobTiming::FixedRate(Duration::from_secs(1)), idle)
        .expect("registration");
    assert_eq!(
        scheduler.schedule(
            "report",
            JobTiming::FixedDelay(Duration::from_secs(1)),
            idle
        ),
        Err(ScheduleError::DuplicateJob("report".to_owned()))
    );
    assert!(scheduler.cancel("report"));
    assert!(!scheduler.cancel("report"), "cancelling twice is a no-op");
    assert_eq!(scheduler.job_count(), 0);
}

/// The `scheduling.*` table is read into properties, defaults and all.
/// A report that parks a job says so, and one that leaves the state alone does not.
fn a_job_can_be_registered_parked() {
    let scheduler = JobScheduler::new();
    scheduler
        .schedule(
            "report",
            JobTiming::FixedRate(Duration::from_secs(45)),
            idle,
        )
        .expect("registration");
    scheduler
        .schedule("sweep", JobTiming::FixedRate(Duration::from_secs(45)), idle)
        .expect("registration");

    let schedules = SchedulingProperties::from_environment(&env(&[
        ("scheduling.jobs.report.paused", "true"),
        ("scheduling.jobs.report.max-attempts", "3"),
        ("scheduling.jobs.sweep.fixed-rate", "1m"),
    ]))
    .expect("properties");
    let reports = scheduler
        .apply_schedules(&schedules.jobs)
        .expect("a readable table");

    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0].name, "report");
    assert_eq!(reports[0].paused, Some(true));
    assert_eq!(
        reports[0].summary(),
        "report -> fixedRate every 45s (paused, 3 attempts)"
    );
    assert_eq!(
        scheduler.description_of("report").expect("the job").state,
        JobState::Paused
    );
    // The table said nothing about `sweep`, so it is not parked and its report
    // says nothing about pausing: an unrelated reload does not stop a cadence.
    assert_eq!(reports[1].paused, Some(false));
    assert_eq!(reports[1].summary(), "sweep -> fixedRate every 1m");
    assert_eq!(
        scheduler.description_of("sweep").expect("the job").state,
        JobState::Scheduled
    );

    // A hand-paused job is left parked by a reload that does not mention the state,
    // and a table that says `paused = false` is what hands it back.
    scheduler.pause("sweep").expect("pause by hand");
    let untouched = SchedulingProperties::from_environment(&env(&[(
        "scheduling.jobs.sweep.fixed-rate",
        "90s",
    )]))
    .expect("properties");
    let reports = scheduler
        .apply_schedules(&untouched.jobs)
        .expect("a readable table");
    assert_eq!(reports[0].paused, Some(true));
    assert_eq!(
        scheduler.description_of("sweep").expect("the job").state,
        JobState::Paused
    );

    let resumed =
        SchedulingProperties::from_environment(&env(&[("scheduling.jobs.sweep.paused", "false")]))
            .expect("properties");
    let reports = scheduler
        .apply_schedules(&resumed.jobs)
        .expect("a readable table");
    assert_eq!(reports[0].paused, Some(false));
    assert_eq!(
        scheduler.description_of("sweep").expect("the job").state,
        JobState::Scheduled
    );
    // The cadence it was rescheduled to is the one it came back to.
    assert_eq!(
        reports[0]
            .timing
            .as_ref()
            .map(JobTiming::cadence)
            .as_deref(),
        Some("fixedRate every 90s")
    );
}

fn properties_read_the_jobs_table() {
    let defaults = SchedulingProperties::from_environment(&Environment::new()).expect("defaults");
    assert_eq!(defaults, SchedulingProperties::default());
    assert!(defaults.enabled);
    assert!(defaults.drain_timeout.is_zero());
    assert!(defaults.jobs.is_empty());

    let properties = SchedulingProperties::from_environment(&env(&[
        ("scheduling.enabled", "no"),
        ("scheduling.drain-timeout", "2s"),
        ("scheduling.jobs.heartbeat.fixed-rate", "45s"),
        ("scheduling.jobs.linda.cache-sweep.fixed-delay", "90s"),
        ("scheduling.jobs.morning_round.cron", "0 30 8 * * MON-FRI"),
        ("scheduling.jobs.morning_round.zone", "+02:00"),
        ("scheduling.jobs.pet_inventory.paused", "yes"),
        ("scheduling.jobs.pet_inventory.timeout", "20s"),
        ("scheduling.jobs.pet_inventory.max-attempts", "3"),
        ("scheduling.jobs.pet_inventory.backoff", "1s"),
        ("scheduling.jobs.pet_inventory.backoff-multiplier", "2"),
        ("scheduling.jobs.legacy_report.enabled", "off"),
    ]))
    .expect("properties");

    assert!(!properties.enabled);
    assert_eq!(properties.drain_timeout, Duration::from_secs(2));
    assert_eq!(properties.jobs.len(), 5);
    assert_eq!(
        properties.jobs["heartbeat"]
            .timing
            .as_ref()
            .map(JobTiming::cadence)
            .as_deref(),
        Some("fixedRate every 45s")
    );
    // A job name with dots is not mistaken for a field: the name is everything up
    // to the last dot, and the framework's own jobs have dots in them.
    assert_eq!(
        properties.jobs["linda.cache-sweep"]
            .timing
            .as_ref()
            .map(JobTiming::cadence),
        Some("fixedDelay every 90s".to_owned())
    );
    assert_eq!(
        properties.jobs["morning_round"]
            .timing
            .as_ref()
            .map(JobTiming::cadence),
        Some("cron `0 30 8 * * MON-FRI` at +02:00".to_owned())
    );
    assert_eq!(properties.jobs["legacy_report"].enabled, Some(false));
    assert!(properties.jobs["morning_round"].initial_delay.is_none());
    assert_eq!(
        properties.jobs["pet_inventory"].timeout,
        Some(Duration::from_secs(20))
    );
    assert_eq!(properties.jobs["pet_inventory"].max_attempts, Some(3));
    assert_eq!(
        properties.jobs["pet_inventory"].backoff,
        Some(Duration::from_secs(1))
    );
    assert_eq!(properties.jobs["pet_inventory"].backoff_multiplier, Some(2));
    // A job the deployment registers parked says so in the table, and a table that
    // does not mention it says nothing at all — `None` is what leaves a job an
    // operator paused by hand parked across a reload.
    assert_eq!(properties.jobs["pet_inventory"].paused, Some(true));
    assert!(properties.jobs["heartbeat"].paused.is_none());

    // An impossible number is refused where it is written, not at the first run.
    for (field, value) in [
        ("max-attempts", "0"),
        ("max-attempts", "three"),
        ("backoff", "1w"),
        ("backoff-multiplier", "2.5"),
        // A zero limit would cut every attempt before it ran.
        ("timeout", "0s"),
        ("paused", "maybe"),
    ] {
        let key = format!("scheduling.jobs.report.{field}");
        let error = SchedulingProperties::from_environment(&env(&[(key.as_str(), value)]))
            .expect_err("the value cannot be used");
        match error {
            ScheduleError::InvalidConfiguration { key: reported, .. } => {
                assert_eq!(reported, key);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }
}

/// A malformed or misspelled entry fails the startup naming the whole key.
fn malformed_entries_name_their_key() {
    let cases: [(&[(&str, &str)], &str, &str); 9] = [
        (
            &[("scheduling.jobs.heartbeat.freq", "45s")],
            "scheduling.jobs.heartbeat.freq",
            "fixed-rate",
        ),
        (
            &[
                ("scheduling.jobs.heartbeat.fixed-rate", "45s"),
                ("scheduling.jobs.heartbeat.cron", "0 0 3 * * *"),
            ],
            "scheduling.jobs.heartbeat.cron",
            "choose one of",
        ),
        (
            &[("scheduling.jobs.heartbeat.zone", "+02:00")],
            "scheduling.jobs.heartbeat.zone",
            "applies to a `cron`",
        ),
        (
            &[("scheduling.jobs.heartbeat.fixed-rate", "5w")],
            "scheduling.jobs.heartbeat.fixed-rate",
            "unknown unit",
        ),
        (
            &[("scheduling.jobs.heartbeat.enabled", "maybe")],
            "scheduling.jobs.heartbeat.enabled",
            "bool",
        ),
        (
            &[("scheduling.jobs.heartbeat.paused", "sometimes")],
            "scheduling.jobs.heartbeat.paused",
            "bool",
        ),
        (
            &[("scheduling.jobs.heartbeat", "1m")],
            "scheduling.jobs.heartbeat",
            "scheduling.jobs.<name>.<field>",
        ),
        (
            &[("scheduling.jobs.heartbeat.cron", "0 99 * * * *")],
            "scheduling.jobs.heartbeat.cron",
            "minute",
        ),
        (
            &[
                ("scheduling.jobs.heartbeat.cron", "0 0 3 * * *"),
                ("scheduling.jobs.heartbeat.zone", "Europe/Madrid"),
            ],
            "scheduling.jobs.heartbeat.zone",
            "named zones",
        ),
    ];
    for (pairs, expected_key, expected_reason) in cases {
        let error = SchedulingProperties::from_environment(&env(pairs))
            .expect_err("the entry should be rejected");
        let (key, reason) = invalid(error);
        assert_eq!(key, expected_key, "{pairs:?}");
        assert!(
            reason.contains(expected_reason),
            "{pairs:?}: {reason} should mention {expected_reason}"
        );
    }

    // An unrelated `scheduling.*` key is still just a key.
    let properties =
        SchedulingProperties::from_environment(&env(&[("scheduling.drain-timeout", "1s")]))
            .expect("properties");
    assert!(properties.jobs.is_empty());
}

/// The modules really are the crate's own files, not a copy in the tooling.
fn the_modules_are_the_crate_sources() {
    for file in ["cron.rs", "duration.rs", "schedule.rs", "configuration.rs"] {
        let path = format!(
            "{}/crates/linda-core/src/{file}",
            env!("CARGO_MANIFEST_DIR")
        );
        assert!(std::path::Path::new(&path).is_file(), "{path}");
    }
    assert_eq!(SEARCH_HORIZON_DAYS, 2_928);
    assert_eq!(
        Environment::default().get_or("scheduling.enabled", "true"),
        "true"
    );
    assert_eq!(format_duration(Duration::from_secs(90)), "90s");
    assert_eq!(parse_duration("250ms"), Ok(Duration::from_millis(250)));
    assert_eq!(parse_boolean("enabled", "on"), Ok(true));
    assert!(logs().is_empty(), "no check logged anything yet");
}

/// Checks in the order they run; every one is a function that panics on failure.
const CHECKS: &[(&str, fn())] = &[
    ("descriptions_are_snapshots", descriptions_are_snapshots),
    (
        "cron_jobs_carry_their_expression_and_zone",
        cron_jobs_carry_their_expression_and_zone,
    ),
    (
        "a_zone_that_is_not_an_offset_is_rejected",
        a_zone_that_is_not_an_offset_is_rejected,
    ),
    (
        "an_override_replaces_only_what_it_sets",
        an_override_replaces_only_what_it_sets,
    ),
    (
        "an_override_can_move_a_job_to_the_calendar",
        an_override_can_move_a_job_to_the_calendar,
    ),
    (
        "disabling_removes_and_stale_names_are_reported",
        disabling_removes_and_stale_names_are_reported,
    ),
    (
        "rescheduling_an_unknown_job_fails",
        rescheduling_an_unknown_job_fails,
    ),
    (
        "starting_without_a_runtime_is_an_error_not_a_panic",
        starting_without_a_runtime_is_an_error_not_a_panic,
    ),
    ("names_are_validated", names_are_validated),
    (
        "a_retry_policy_backs_off_between_attempts",
        a_retry_policy_backs_off_between_attempts,
    ),
    (
        "an_override_moves_the_retry_policy",
        an_override_moves_the_retry_policy,
    ),
    (
        "a_job_can_be_parked_resumed_and_triggered",
        a_job_can_be_parked_resumed_and_triggered,
    ),
    (
        "a_job_can_be_registered_parked",
        a_job_can_be_registered_parked,
    ),
    (
        "the_payload_reads_a_job_the_way_the_actuator_does",
        the_payload_reads_a_job_the_way_the_actuator_does,
    ),
    (
        "properties_read_the_jobs_table",
        properties_read_the_jobs_table,
    ),
    (
        "malformed_entries_name_their_key",
        malformed_entries_name_their_key,
    ),
    (
        "the_modules_are_the_crate_sources",
        the_modules_are_the_crate_sources,
    ),
];

fn main() {
    // An argument filters by substring, the way `cargo test <filter>` does.
    let filter = std::env::args().nth(1);
    let selected: Vec<&(&str, fn())> = CHECKS
        .iter()
        .filter(|(name, _)| match &filter {
            Some(filter) => name.contains(filter.as_str()),
            None => true,
        })
        .collect();

    println!("running {} checks", selected.len());
    let mut passed = 0;
    let mut failed = 0;
    for (name, check) in selected {
        clear_logs();
        match std::panic::catch_unwind(check) {
            Ok(()) => {
                println!("check {name} ... ok");
                passed += 1;
            }
            Err(_) => {
                println!("check {name} ... FAILED");
                failed += 1;
            }
        }
    }
    println!();
    if failed > 0 {
        println!(
            "test result: FAILED. {passed} passed; {failed} failed; 0 ignored; 0 measured; 0 filtered out"
        );
        std::process::exit(1);
    }
    println!(
        "test result: ok. {passed} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"
    );
}

/// Lets a check assert on the lines the module logged.
#[allow(dead_code)]
fn logged_lines() -> Vec<String> {
    logs()
}
