//! Health, metrics and tracing integration starter.

mod actuator;
mod health;
mod info;
#[cfg(feature = "mariadb")]
mod mariadb_health;
#[cfg(feature = "mssql")]
mod mssql_health;
#[cfg(feature = "mysql")]
mod mysql_health;
#[cfg(feature = "oracle")]
mod oracle_health;
#[cfg(feature = "postgres")]
mod postgres_health;
#[cfg(feature = "sqlx")]
mod sqlx_health;
mod uptime;

pub use actuator::{
    init_tracing, Actuator, HTTP_METHOD_TAG, HTTP_OTHER_URI, HTTP_REQUESTS_TOTAL_METRIC,
    HTTP_REQUEST_DURATION_SECONDS_METRIC, HTTP_STATUS_TAG, HTTP_URI_TAG,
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
// The registry and its documents live in `linda-core` (this crate carries no
// serializer and the registry is pure data), so they are re-exported here to keep
// the starter's public surface in one place.
pub use linda_core::metrics::{
    parse_metric_tags, MetricAvailableTag, MetricBucket, MetricError, MetricKind,
    MetricMeasurement, MetricSettings, MetricSnapshot, MetricTagError, MetricsRegistry,
    COMMON_TAGS_PREFIX, DEFAULT_MAX_URI_TAGS, MAX_URI_TAGS_PROPERTY, METRICS_PREFIX, TAG_PARAMETER,
};
#[cfg(feature = "mariadb")]
pub use mariadb_health::MariaDbHealthCheck;
#[cfg(feature = "mssql")]
pub use mssql_health::MssqlHealthCheck;
#[cfg(feature = "mysql")]
pub use mysql_health::MySqlHealthCheck;
#[cfg(feature = "oracle")]
pub use oracle_health::OracleHealthCheck;
#[cfg(feature = "postgres")]
pub use postgres_health::PostgresHealthCheck;
#[cfg(feature = "sqlx")]
pub use sqlx_health::SqliteHealthCheck;
pub use uptime::{format_uptime, UptimeHealthCheck};
