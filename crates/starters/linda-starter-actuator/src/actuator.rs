use crate::{
    HealthCheck, HealthRegistry, HealthReport, HealthStatus, InfoError, InfoRegistry, MetricError,
    MetricsRegistry,
};
use axum::extract::{Path, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::StatusCode;
use axum::middleware::{from_fn_with_state, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use std::error::Error;
use std::time::{Duration, Instant};
use tracing_subscriber::EnvFilter;

/// Prometheus counter name recorded by [`Actuator::instrument_router`].
pub const HTTP_REQUESTS_TOTAL_METRIC: &str = "linda_http_requests_total";

/// Prometheus histogram name recorded by [`Actuator::instrument_router`].
pub const HTTP_REQUEST_DURATION_SECONDS_METRIC: &str = "linda_http_request_duration_seconds";

/// Actuator state exposing health, info, and metrics endpoints.
#[derive(Clone, Default)]
pub struct Actuator {
    health: HealthRegistry,
    metrics: MetricsRegistry,
    info: InfoRegistry,
    expose_health_details: bool,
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

    /// Returns the shared `/actuator/info` registry.
    pub fn info_registry(&self) -> &InfoRegistry {
        &self.info
    }

    /// Adds one `/actuator/info` entry and returns this actuator.
    ///
    /// Dotted keys create nested objects, so `with_info("app.name", "petclinic")`
    /// is served as `{"app":{"name":"petclinic"}}`. Conflicting keys are reported
    /// without changing the registry.
    pub fn with_info(self, key: &str, value: impl Into<String>) -> Result<Self, InfoError> {
        self.info.insert(key, value)?;
        Ok(self)
    }

    /// Controls whether `/actuator/health` includes diagnostic error messages.
    ///
    /// Details are hidden by default because health-check errors may contain
    /// internal addresses or secrets. Enable them only when endpoint access is
    /// restricted to trusted clients.
    pub fn expose_health_details(mut self, expose: bool) -> Self {
        self.expose_health_details = expose;
        self
    }

    /// Sets the timeout applied independently to each registered health check.
    pub fn with_health_timeout(mut self, timeout: Duration) -> Self {
        self.health = self.health.with_timeout(timeout);
        self
    }

    /// Registers a health check and returns this actuator for builder-style setup.
    pub fn with_health_check<C>(self, check: C) -> Result<Self, crate::HealthError>
    where
        C: HealthCheck,
    {
        self.health.register(check)?;
        Ok(self)
    }

    /// Creates the health, info, and metrics routes.
    ///
    /// `/actuator/metrics` and `/actuator/metrics/{name}` serve the JSON shape
    /// used by Spring Boot, while `/actuator/prometheus` keeps the Prometheus
    /// text format.
    pub fn router(&self) -> Router {
        Router::new()
            .route("/actuator/health", get(health_endpoint))
            .route("/actuator/health/liveness", get(liveness_endpoint))
            .route("/actuator/health/readiness", get(health_endpoint))
            .route("/actuator/info", get(info_endpoint))
            .route("/actuator/metrics", get(metrics_index_endpoint))
            .route("/actuator/metrics/:name", get(metric_endpoint))
            .route("/actuator/prometheus", get(metrics_endpoint))
            .with_state(self.clone())
    }

    /// Wraps a fully assembled application router with HTTP request metrics.
    ///
    /// The layer counts every response, including `404` responses, and records
    /// request duration in seconds. Apply it once after adding or merging routes.
    /// The two built-in metric names are reserved, and a conflicting metric type
    /// is reported before the router is wrapped.
    pub fn instrument_router(&self, router: Router) -> Result<Router, MetricError> {
        self.metrics.register_http_metrics(
            HTTP_REQUESTS_TOTAL_METRIC,
            HTTP_REQUEST_DURATION_SECONDS_METRIC,
        )?;
        Ok(router.layer(from_fn_with_state(
            self.metrics.clone(),
            record_http_metrics,
        )))
    }
}

async fn record_http_metrics(
    State(metrics): State<MetricsRegistry>,
    request: Request,
    next: Next,
) -> Response {
    let started = Instant::now();
    let response = next.run(request).await;
    let _ = metrics.increment(HTTP_REQUESTS_TOTAL_METRIC);
    let _ = metrics.observe(
        HTTP_REQUEST_DURATION_SECONDS_METRIC,
        started.elapsed().as_secs_f64(),
    );
    response
}

async fn liveness_endpoint() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(HealthReport {
            status: HealthStatus::Up,
            components: Default::default(),
        }),
    )
}

async fn health_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let mut report: HealthReport = actuator.health.report().await;
    let status = if report.status == HealthStatus::Up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    if !actuator.expose_health_details {
        for component in report.components.values_mut() {
            component.details = None;
        }
    }
    (status, Json(report))
}

/// Names response of `/actuator/metrics`.
#[derive(Debug, Serialize)]
struct MetricNames {
    names: Vec<String>,
}

/// Error body returned for an unknown metric name.
#[derive(Debug, Serialize)]
struct UnknownMetric<'a> {
    error: &'a str,
    name: &'a str,
}

async fn info_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    (StatusCode::OK, Json(actuator.info.snapshot()))
}

async fn metrics_index_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(MetricNames {
            names: actuator.metrics.names(),
        }),
    )
}

async fn metric_endpoint(
    State(actuator): State<Actuator>,
    Path(name): Path<String>,
) -> Response {
    match actuator.metrics.metric(&name) {
        Some(metric) => (StatusCode::OK, Json(metric)).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(UnknownMetric {
                error: "unknown metric",
                name: &name,
            }),
        )
            .into_response(),
    }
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

    struct UnhealthyDatabase;

    #[async_trait::async_trait]
    impl HealthCheck for UnhealthyDatabase {
        fn name(&self) -> &'static str {
            "database"
        }

        async fn check(&self) -> Result<(), String> {
            Err("private-db.internal:5432 password=example".to_owned())
        }
    }

    async fn get_health(actuator: &Actuator) -> (StatusCode, String) {
        get_endpoint(actuator, "/actuator/health").await
    }

    async fn get_endpoint(actuator: &Actuator, path: &str) -> (StatusCode, String) {
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri(path)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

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
    async fn health_endpoint_hides_diagnostic_details_by_default() {
        let actuator = Actuator::new();
        actuator
            .health_registry()
            .register(UnhealthyDatabase)
            .expect("register health check");

        let (status, body) = get_health(&actuator).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(!body.contains("private-db.internal"));
        assert!(!body.contains("password=example"));
        assert!(!body.contains("details"));
    }

    #[tokio::test]
    async fn health_endpoint_exposes_details_only_when_enabled() {
        let actuator = Actuator::new().expose_health_details(true);
        actuator
            .health_registry()
            .register(UnhealthyDatabase)
            .expect("register health check");

        let (status, body) = get_health(&actuator).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains("private-db.internal:5432 password=example"));
    }

    #[tokio::test]
    async fn liveness_stays_up_while_readiness_reports_dependency_failure() {
        let actuator = Actuator::new()
            .with_health_check(UnhealthyDatabase)
            .expect("register database health check");

        let (liveness_status, liveness_body) =
            get_endpoint(&actuator, "/actuator/health/liveness").await;
        let (readiness_status, _) = get_endpoint(&actuator, "/actuator/health/readiness").await;

        assert_eq!(liveness_status, StatusCode::OK);
        assert!(liveness_body.contains("\"status\":\"UP\""));
        assert_eq!(readiness_status, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn instrumented_router_records_request_count_and_duration() {
        let actuator = Actuator::new();
        let application = Router::new().route("/ok", get(|| async { "ok" }));
        let application = actuator
            .instrument_router(application)
            .expect("instrument application router");
        let response = application
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/ok")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let missing = application
            .oneshot(
                Request::builder()
                    .uri("/missing")
                    .body(Body::empty())
                    .expect("missing request"),
            )
            .await
            .expect("missing response");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        let rendered = actuator.metrics_registry().render_prometheus();
        assert!(rendered.contains("linda_http_requests_total 2\n"));
        assert!(rendered.contains("linda_http_request_duration_seconds_count 2\n"));
        assert!(rendered.contains("linda_http_request_duration_seconds_bucket{le=\"+Inf\"} 2\n"));
    }

    #[test]
    fn rejects_conflicting_http_metric_types_without_partial_registration() {
        let actuator = Actuator::new();
        actuator
            .metrics_registry()
            .set_gauge(HTTP_REQUEST_DURATION_SECONDS_METRIC, 1.0)
            .expect("register conflicting gauge");

        let result = actuator.instrument_router(Router::new());

        assert!(matches!(
            result,
            Err(MetricError::TypeConflict(name))
                if name == HTTP_REQUEST_DURATION_SECONDS_METRIC
        ));
        assert!(!actuator
            .metrics_registry()
            .render_prometheus()
            .contains(HTTP_REQUESTS_TOTAL_METRIC));
    }

    #[tokio::test]
    async fn prometheus_endpoint_exposes_registered_metrics() {
        let actuator = Actuator::new();
        actuator
            .metrics_registry()
            .increment("linda_jobs_total")
            .expect("counter");
        actuator
            .metrics_registry()
            .observe("linda_job_duration_seconds", 0.125)
            .expect("histogram observation");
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
        let body = String::from_utf8_lossy(&body);
        assert!(body.contains("linda_jobs_total 1"));
        assert!(body.contains("# TYPE linda_job_duration_seconds histogram"));
        assert!(body.contains("linda_job_duration_seconds_bucket{le=\"0.25\"} 1"));
    }

    #[tokio::test]
    async fn info_endpoint_serves_nested_entries_and_starts_empty() {
        let empty = Actuator::new();
        let (status, body) = get_endpoint(&empty, "/actuator/info").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "{}");

        let actuator = Actuator::new()
            .with_info("app.name", "petclinic")
            .expect("insert application name")
            .with_info("app.version", "0.1.0")
            .expect("insert application version")
            .with_info("region", "madrid")
            .expect("insert region");

        let (status, body) = get_endpoint(&actuator, "/actuator/info").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"app\":{\"name\":\"petclinic\",\"version\":\"0.1.0\"},\"region\":\"madrid\"}"
        );
    }

    #[tokio::test]
    async fn metrics_endpoint_lists_names_and_serves_spring_style_measurements() {
        let actuator = Actuator::new()
            .with_info("app.name", "petclinic")
            .expect("insert application name");
        actuator
            .metrics_registry()
            .add("linda_jobs_total", 3)
            .expect("counter");
        actuator
            .metrics_registry()
            .set_gauge("linda_queue_depth", 7.5)
            .expect("gauge");
        actuator
            .metrics_registry()
            .observe("linda_job_duration_seconds", 0.125)
            .expect("histogram observation");

        let (status, body) = get_endpoint(&actuator, "/actuator/metrics").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"names\":[\"linda_job_duration_seconds\",\"linda_jobs_total\",\"linda_queue_depth\"]}"
        );

        let (status, body) = get_endpoint(&actuator, "/actuator/metrics/linda_jobs_total").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"name\":\"linda_jobs_total\",\"kind\":\"counter\",\"measurements\":[{\"statistic\":\"COUNT\",\"value\":3.0}]}"
        );

        let (status, body) = get_endpoint(&actuator, "/actuator/metrics/linda_queue_depth").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"name\":\"linda_queue_depth\",\"kind\":\"gauge\",\"measurements\":[{\"statistic\":\"VALUE\",\"value\":7.5}]}"
        );

        let (status, body) =
            get_endpoint(&actuator, "/actuator/metrics/linda_job_duration_seconds").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"name\":\"linda_job_duration_seconds\",\"kind\":\"histogram\",\"measurements\":[{\"statistic\":\"COUNT\",\"value\":1.0},{\"statistic\":\"TOTAL_TIME\",\"value\":0.125},{\"statistic\":\"MAX\",\"value\":0.125}],\"buckets\":[{\"le\":0.005,\"count\":0},{\"le\":0.01,\"count\":0},{\"le\":0.025,\"count\":0},{\"le\":0.05,\"count\":0},{\"le\":0.1,\"count\":0},{\"le\":0.25,\"count\":1},{\"le\":0.5,\"count\":1},{\"le\":1.0,\"count\":1},{\"le\":2.5,\"count\":1},{\"le\":5.0,\"count\":1},{\"le\":10.0,\"count\":1},{\"count\":1}]}"
        );
    }

    #[tokio::test]
    async fn metric_endpoint_reports_unknown_names_without_leaking_the_registry() {
        let actuator = Actuator::new();
        actuator
            .metrics_registry()
            .increment("linda_jobs_total")
            .expect("counter");

        let (status, body) = get_endpoint(&actuator, "/actuator/metrics/linda_missing").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            body,
            "{\"error\":\"unknown metric\",\"name\":\"linda_missing\"}"
        );
        assert!(!body.contains("linda_jobs_total"));
    }
}
