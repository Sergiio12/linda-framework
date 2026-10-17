//! Runs the real `linda-core/src/context.rs` without cargo.
//!
//! Every module below points at the crate's own file: the context is compiled
//! exactly as it ships, together with the configuration layer, the refresh
//! engine, the event bus, and the scheduler it owns. Only the crate root is
//! stand-in code — the names those modules import from it — plus `thiserror`,
//! `parking_lot`, `tempfile`, and `toml`, the registry crates this sandbox cannot
//! download.
//!
//! This binary is a **runner**, not a `--test` binary, for the same reason
//! `scheduler_tests` is: the context's own tests are `#[tokio::test]` and spawn
//! real tasks, so compiling it as a test crate would pull in tests that cannot run
//! here. What is checked instead is everything that needs no runtime: registering
//! jobs, applying `scheduling.jobs.*` overrides through the context, failing a
//! startup on a malformed table, refusing to start without a runtime, and
//! registering the configuration watch job only when an interval is configured.
//! The runner prints the same `test result:` summary line as the other binaries so
//! the totals in the documentation stay mechanical.

#[path = "../../crates/linda-core/src/conditions.rs"]
mod conditions;
#[path = "../../crates/linda-core/src/configuration.rs"]
mod configuration;
#[path = "../../crates/linda-core/src/context.rs"]
mod context;
#[path = "../../crates/linda-core/src/cron.rs"]
mod cron;
#[path = "../../crates/linda-core/src/dependency.rs"]
mod dependency;
#[path = "../../crates/linda-core/src/dotenv.rs"]
mod dotenv;
#[path = "../../crates/linda-core/src/duration.rs"]
mod duration;
#[path = "../../crates/linda-core/src/endpoints.rs"]
mod endpoints;
#[path = "../../crates/linda-core/src/environment.rs"]
mod environment;
#[path = "../../crates/linda-core/src/event.rs"]
mod event;
#[path = "../../crates/linda-core/src/exchange.rs"]
mod exchange;
#[path = "../../crates/linda-core/src/logging.rs"]
mod logging;
#[path = "../../crates/linda-core/src/mappings.rs"]
mod mappings;
#[path = "../../crates/linda-core/src/metrics.rs"]
mod metrics;
#[path = "../../crates/linda-core/src/property_sources.rs"]
mod property_sources;
#[path = "../../crates/linda-core/src/refresh.rs"]
mod refresh;
#[path = "../../crates/linda-core/src/schedule.rs"]
mod schedule;
#[path = "../../crates/linda-core/src/startup.rs"]
mod startup;

pub use conditions::*;
pub use configuration::{parse_boolean, ConfigurationProperties, ConfigurationPropertiesError};
pub use context::{
    ApplicationContext, BeanDefinition, BeanScope, ConfigurationPropertiesBinding,
    ConfigurationRefresh, ContextError, ContextPhase, CONFIGURATION_WATCH_JOB,
};
pub use cron::{CronError, CronExpression, CronZone, SEARCH_HORIZON_DAYS};
pub use dependency::{DependencyError, DependencyGraph};
pub use dotenv::DotEnvError;
// `schedule.rs` re-exports the two duration helpers, so the glob below and this
// explicit list name the same functions; the explicit one wins, as in the crate.
pub use duration::{format_duration, parse_duration};
pub use endpoints::{
    normalize_base_path, EndpointError, EndpointExposure, EndpointInfo, EndpointRoute,
    EndpointSettings, ACTUATOR_ENDPOINTS, BASE_PATH_PROPERTY, DEFAULT_BASE_PATH,
    EXPOSURE_EXCLUDE_PROPERTY, EXPOSURE_INCLUDE_PROPERTY,
};
pub use environment::{Environment, EnvironmentBuilder, EnvironmentError};
pub use event::*;
pub use exchange::{
    duration_iso8601, duration_micros, format_timestamp, format_timestamp_of, is_sensitive_header,
    masked_header_value, millis_of_system_time, now_millis, ExchangeRecorder, HttpExchange,
};
// The `log_*!` macros live in `logging.rs` behind `#[macro_export]`, which places
// them at the root of whatever crate compiles them: this one.
pub use logging::*;
pub use mappings::{split_methods, MappingEntry, MappingOrigin, Mappings, RouteMapping};
pub use metrics::{
    parse_metric_tags, MetricAvailableTag, MetricBucket, MetricError, MetricKind,
    MetricMeasurement, MetricSettings, MetricSnapshot, MetricTagError, MetricsRegistry,
    COMMON_TAGS_PREFIX, DEFAULT_MAX_URI_TAGS, MAX_URI_TAGS_PROPERTY, METRICS_PREFIX, TAG_PARAMETER,
};
pub use property_sources::*;
pub use refresh::*;
pub use schedule::*;
pub use startup::{StartupRecorder, StartupStep, DEFAULT_STARTUP_CAPACITY};

use std::time::Duration;

/// The result a job handler returns; never called here.
fn idle() -> std::future::Ready<Result<(), String>> {
    std::future::ready(Ok(()))
}

/// An environment with one job registered, the setup every override check needs.
fn context_with_registered_job(environment: Environment) -> ApplicationContext {
    let context = ApplicationContext::new(environment);
    context
        .scheduler()
        .schedule(
            "report",
            JobTiming::FixedRate(Duration::from_millis(10)),
            idle,
        )
        .expect("registration");
    context
}

/// The context applies `scheduling.jobs.*` itself, and says what each entry did.
fn a_context_applies_the_job_overrides_from_configuration() {
    let context = context_with_registered_job(
        EnvironmentBuilder::new()
            .property("scheduling.jobs.report.fixed-rate", "45s")
            .property("scheduling.jobs.report.timeout", "20s")
            .property("scheduling.jobs.report.max-attempts", "3")
            .property("scheduling.jobs.report.backoff", "1s")
            .property("scheduling.jobs.ghost.fixed-rate", "5s")
            .build(),
    );

    let reports = context.apply_schedules().expect("the table is well formed");

    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0].name, "ghost");
    assert_eq!(reports[0].summary(), "ghost -> not registered");
    assert_eq!(
        reports[1].summary(),
        "report -> fixedRate every 45s (3 attempts, backoff 1s x1, timeout 20s)"
    );
    let report = context
        .scheduler()
        .description_of("report")
        .expect("the job is registered");
    assert_eq!(report.timing.period(), Some(Duration::from_secs(45)));
    assert_eq!(report.timeout, Some(Duration::from_secs(20)));
    assert_eq!(report.retry.max_attempts, 3);
    assert_eq!(report.retry.backoff, Duration::from_secs(1));
    assert_eq!(report.retry.multiplier, 1);
    assert!(report.overridden, "the cadence moved after registration");
}

/// A table that cannot be read fails the startup with the whole key, and leaves
/// the context configurable — a half-started application is worse than a refusal.
fn a_malformed_override_fails_the_startup() {
    let context = context_with_registered_job(
        EnvironmentBuilder::new()
            .property("scheduling.jobs.report.fixed-rate", "5w")
            .build(),
    );

    match context.start() {
        Err(ContextError::Scheduling(ScheduleError::InvalidConfiguration { key, reason })) => {
            assert_eq!(key, "scheduling.jobs.report.fixed-rate");
            // The reason is the duration parser's own, so the message says which
            // spelling was rejected and what the accepted units are.
            assert!(reason.contains("unknown unit `w`"), "{reason}");
        }
        other => panic!("unexpected result: {other:?}"),
    }
    assert_eq!(context.phase(), ContextPhase::Configuring);
    assert!(!context.scheduler().is_running());

    // A wait between attempts that a job has no attempts to spend is refused the
    // same way, because the configuration would decide nothing.
    let waiting = context_with_registered_job(
        EnvironmentBuilder::new()
            .property("scheduling.jobs.report.backoff", "1s")
            .build(),
    );
    match waiting.start() {
        Err(ContextError::Scheduling(ScheduleError::InvalidConfiguration { key, .. })) => {
            assert_eq!(key, "scheduling.jobs.report.max-attempts");
        }
        other => panic!("unexpected result: {other:?}"),
    }
    assert_eq!(waiting.phase(), ContextPhase::Configuring);
}

/// `scheduling.enabled = false` is what lets an application start where no
/// runtime exists: the jobs stay registered and visible, they just never run.
fn a_disabled_scheduler_starts_without_a_runtime() {
    let context = context_with_registered_job(
        EnvironmentBuilder::new()
            .property("scheduling.enabled", "false")
            .build(),
    );

    context
        .start()
        .expect("a disabled scheduler needs no runtime");

    assert_eq!(context.phase(), ContextPhase::Running);
    assert!(!context.scheduler().is_running());
    assert_eq!(
        context.scheduler().descriptions()[0].state,
        JobState::Scheduled
    );
}

/// With jobs registered and the scheduler enabled, the missing runtime is what
/// stops the startup, and it stops it before the phase moves.
fn a_missing_runtime_leaves_the_context_configuring() {
    let context = context_with_registered_job(EnvironmentBuilder::new().build());

    match context.start() {
        Err(ContextError::Scheduling(ScheduleError::NoRuntime)) => {}
        other => panic!("unexpected result: {other:?}"),
    }
    assert_eq!(context.phase(), ContextPhase::Configuring);
    assert!(!context.scheduler().is_running());
}

/// Automatic reload is opt-in: without `configuration.refresh-interval` nothing
/// is registered, and with one the watch job is visible like any other.
fn watching_configuration_registers_the_watch_job_only_when_asked() {
    let directory = std::env::temp_dir();

    let quiet = ApplicationContext::new(EnvironmentBuilder::new().build());
    let timing = quiet
        .watch_configuration(ConfigurationSources::new(&directory).with_variables(Vec::new()))
        .expect("no interval is not an error");
    assert_eq!(timing, None);
    assert!(quiet
        .scheduler()
        .description_of(CONFIGURATION_WATCH_JOB)
        .is_none());

    let scheduled = ApplicationContext::new(
        EnvironmentBuilder::new()
            .property("configuration.refresh-interval", "5s")
            .build(),
    );
    let timing = scheduled
        .watch_configuration(ConfigurationSources::new(&directory).with_variables(Vec::new()))
        .expect("the interval is well formed")
        .expect("a configured interval registers a job");
    assert_eq!(timing, JobTiming::FixedDelay(Duration::from_secs(5)));
    let job = scheduled
        .scheduler()
        .description_of(CONFIGURATION_WATCH_JOB)
        .expect("the watch job is registered");
    assert_eq!(job.timing.period(), Some(Duration::from_secs(5)));
}

/// Every check, with the name its failure is reported under.
const CHECKS: &[(&str, fn())] = &[
    (
        "a_context_applies_the_job_overrides_from_configuration",
        a_context_applies_the_job_overrides_from_configuration,
    ),
    (
        "a_malformed_override_fails_the_startup",
        a_malformed_override_fails_the_startup,
    ),
    (
        "a_disabled_scheduler_starts_without_a_runtime",
        a_disabled_scheduler_starts_without_a_runtime,
    ),
    (
        "a_missing_runtime_leaves_the_context_configuring",
        a_missing_runtime_leaves_the_context_configuring,
    ),
    (
        "watching_configuration_registers_the_watch_job_only_when_asked",
        watching_configuration_registers_the_watch_job_only_when_asked,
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
