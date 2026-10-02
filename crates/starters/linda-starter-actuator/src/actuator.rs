use crate::{HealthCheck, HealthRegistry, HealthReport, HealthStatus, MetricsRegistry};
use axum::extract::State;
use axum::http::header::CONTENT_TYPE;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use std::error::Error;
use tracing_subscriber::EnvFilter;

/// Actuator state exposing health and Prometheus-compatible metrics endpoints.
#[derive(Clone, Default)]
pub struct Actuator {
    health: HealthRegistry,
    metrics: MetricsRegistry,
}

impl Actuator {
    /// Creates an actuator with empty health and metric registries.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the shared health registry.
    pub fn health_registry(&self) -> &HealthRegistry {
        &self.health
    }

    /// Returns the shared metrics registry.
    pub fn metrics_registry(&self) -> &MetricsRegistry {
        &self.metrics
    }

    /// Registers a health check and returns this actuator for builder-style setup.
    pub fn with_health_check<C>(self, check: C) -> Result<Self, crate::HealthError>
    where
        C: HealthCheck,
    {
        self.health.register(check)?;
        Ok(self)
    }

    /// Creates routes at `/actuator/health` and `/actuator/prometheus`.
    pub fn router(&self) -> Router {
        Router::new()
            .route("/actuator/health", get(health_endpoint))
            .route("/actuator/prometheus", get(metrics_endpoint))
            .with_state(self.clone())
    }
}

async fn health_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let report: HealthReport = actuator.health.report().await;
    let status = if report.status == HealthStatus::Up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(report))
}

async fn metrics_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        actuator.metrics.render_prometheus(),
    )
}

/// Initializes a formatted `tracing` subscriber using `RUST_LOG` or `info`.
pub fn init_tracing() -> Result<(), Box<dyn Error + Send + Sync>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::util::SubscriberInitExt::try_init(
        tracing_subscriber::fmt().with_env_filter(filter),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_endpoint_returns_up_by_default() {
        let response = Actuator::new()
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator/health")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn prometheus_endpoint_exposes_registered_metrics() {
        let actuator = Actuator::new();
        actuator
            .metrics_registry()
            .increment("linda_jobs_total")
            .expect("counter");
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator/prometheus")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        assert!(String::from_utf8_lossy(&body).contains("linda_jobs_total 1"));
    }
}
