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
    ComponentHealth, HealthCheck, HealthError, HealthRegistry, HealthReport, HealthStatus,
};
pub use info::{InfoEntry, InfoError, InfoRegistry};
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
