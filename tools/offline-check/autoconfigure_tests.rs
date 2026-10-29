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
//! The real `metrics` module is compiled in too, because the metrics
//! auto-configuration reads `management.metrics.*` through it and registers the
//! registry it builds.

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

#[path = "../../crates/linda-core/src/metrics.rs"]
pub mod metrics;

#[path = "../../crates/linda-core/src/hardware.rs"]
pub mod hardware;

#[path = "../../crates/linda-core/src/telemetry.rs"]
pub mod telemetry;

pub use hardware::{
    CachePadded, HardwareProfile, RuntimeTuningPlan, WorkloadKind, CACHE_LINE_BYTES,
};
pub use metrics::{
    parse_metric_tags, MetricAvailableTag, MetricBucket, MetricError, MetricKind,
    MetricMeasurement, MetricSettings, MetricSnapshot, MetricTagError, MetricsRegistry,
    COMMON_TAGS_PREFIX, DEFAULT_MAX_URI_TAGS, MAX_URI_TAGS_PROPERTY, METRICS_PREFIX, TAG_PARAMETER,
};
pub use telemetry::{
    ActiveSpan, SpanAttributeValue, SpanContext, SpanData, SpanId, SpanKind, SpanStatus,
    TraceFlags, TraceId, TraceParseError, Tracer, TRACEPARENT_HEADER, TRACESTATE_HEADER,
};

/// Quotes `value` as a JSON string, with the rule `property_sources` applies: the
/// metrics documents are built with it, so the module above needs it here. Control
/// characters other than the named ones are escaped as `\uXXXX` and the four named
/// ones use their short forms, exactly like the real function does.
pub fn json_string_literal(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for character in value.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            character if (character as u32) < 0x20 => {
                quoted.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

#[path = "../../crates/linda-autoconfigure/src/lib.rs"]
pub mod autoconfigure;
