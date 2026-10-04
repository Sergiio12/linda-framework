//! Health, metrics and tracing integration starter.

mod actuator;
mod health;
mod metrics;
#[cfg(feature = "sqlx")]
mod sqlx_health;

pub use actuator::{
    init_tracing, Actuator, HTTP_REQUEST_DURATION_SECONDS_METRIC, HTTP_REQUESTS_TOTAL_METRIC,
};
pub use health::{
    ComponentHealth, HealthCheck, HealthError, HealthRegistry, HealthReport, HealthStatus,
};
pub use metrics::{MetricError, MetricsRegistry};
#[cfg(feature = "sqlx")]
pub use sqlx_health::SqliteHealthCheck;
