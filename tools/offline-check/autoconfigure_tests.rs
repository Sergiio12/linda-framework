//! Runs the real `linda-autoconfigure` crate against the shims in
//! `autoconfigure_shims.rs` and `cache_shims.rs`, so its tests can run where
//! crates.io is unreachable.
//!
//! The shim modules are the crate root here: `extern crate self as linda_core`
//! makes `linda_core::ApplicationContext` (how `linda-autoconfigure` names the
//! core) resolve to this file, and the re-exports below are the items that path
//! needs. The real `cache` module is compiled in, not stubbed, because the cache
//! auto-configuration binds `CacheProperties` and registers a `CacheManager`. The
//! real `logging` module is compiled in for the same reason: the logging
//! auto-configuration applies levels and attaches a `FileSink` to `LogRegistry`.

extern crate self as linda_core;

#[path = "cache_shims.rs"]
mod environment_shims;

#[path = "autoconfigure_shims.rs"]
mod context_shims;

pub use context_shims::{
    describe_active_profiles, describe_profiles, observe_active_profiles, ApplicationContext,
    ConditionEntry, ConditionsReport, ContextError, JobDescription, JobScheduler, JobState,
    JobTiming, ScheduleError,
};

// The logging module is not stubbed: the real source compiles here, so the
// auto-configuration applies levels and attaches a log file to the same registry
// the macros and the actuator use.
#[path = "../../crates/linda-core/src/logging.rs"]
pub mod logging;

pub use environment_shims::{
    parse_boolean, parse_duration, ConfigurationProperties, ConfigurationPropertiesError,
    Environment, EnvironmentBuilder,
};
pub use logging::{
    parse_size, FileSink, FileSinkOptions, LogLevel, LogRecord, LogRegistry, LogSink, LoggingError,
    StdoutSink, TeeSink,
};

#[path = "../../crates/linda-core/src/cache.rs"]
pub mod cache;

pub use cache::{
    Cache, CacheDescription, CacheError, CacheManager, CacheOptions, CacheProperties,
    CacheStatistics, ErasedCache,
};

#[path = "../../crates/linda-autoconfigure/src/lib.rs"]
pub mod autoconfigure;
