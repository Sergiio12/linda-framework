//! Health, metrics and tracing integration starter.

mod actuator;
mod health;
mod info;
mod metrics;
#[cfg(feature = "mysql")]
mod mysql_health;
#[cfg(feature = "postgres")]
mod postgres_health;
#[cfg(feature = "sqlx")]
mod sqlx_health;
mod uptime;

pub use actuator::{
    init_tracing, Actuator, HTTP_REQUESTS_TOTAL_METRIC, HTTP_REQUEST_DURATION_SECONDS_METRIC,
};
pub use health::{
    group_report, ComponentHealth, HealthCheck, HealthError, HealthRegistry, HealthReport,
    HealthStatus,
};
// The groups and their configuration live in `linda-core`, so the actuator and an
// application read the same types; they are re-exported here to keep the starter's
// public surface in one place.
pub use info::{InfoEntry, InfoError, InfoRegistry};
pub use linda_core::health::{
    HealthGroup, HealthGroupError, HealthGroups, HealthSettings, GROUP_PREFIX, HEALTH_PREFIX,
    LIVENESS_GROUP, READINESS_GROUP, SHOW_COMPONENTS_PROPERTY, SHOW_DETAILS_PROPERTY,
};
pub use metrics::{
    MetricBucket, MetricError, MetricKind, MetricMeasurement, MetricSnapshot, MetricsRegistry,
};
#[cfg(feature = "mysql")]
pub use mysql_health::MySqlHealthCheck;
#[cfg(feature = "postgres")]
pub use postgres_health::PostgresHealthCheck;
#[cfg(feature = "sqlx")]
pub use sqlx_health::SqliteHealthCheck;
pub use uptime::{format_uptime, UptimeHealthCheck};
