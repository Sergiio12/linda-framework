//! Axum HTTP middleware for W3C Trace Context (`traceparent` / `tracestate`)
//! extraction, propagation, and OpenTelemetry span recording.

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{HeaderName, HeaderValue, CONTENT_TYPE};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use linda_core::telemetry::{
    SpanContext, SpanKind, SpanStatus, Tracer, TRACEPARENT_HEADER, TRACESTATE_HEADER,
};

/// Wraps `router` with W3C `traceparent` extraction/injection and records an
/// OpenTelemetry `Server` span per HTTP request in `tracer`.
pub fn trace_requests(router: Router, tracer: Tracer) -> Router {
    router.layer(middleware::from_fn(move |request: Request, next: Next| {
        let tracer = tracer.clone();
        async move { handle_traced_request(request, next, tracer).await }
    }))
}

/// Mounts a read-only GET route returning buffered spans in **OTLP/HTTP JSON**
/// (`ExportTraceServiceRequest`) format for diagnostics or pull-based scraping.
pub fn with_otlp_traces_route(router: Router, path: &str, tracer: Tracer) -> Router {
    router.route(
        path,
        get(move || {
            let tracer = tracer.clone();
            async move {
                let payload = tracer.render_otlp_traces_json();
                ([(CONTENT_TYPE, "application/json")], payload).into_response()
            }
        }),
    )
}

async fn handle_traced_request(request: Request<Body>, next: Next, tracer: Tracer) -> Response {
    let incoming_parent = request
        .headers()
        .get(TRACEPARENT_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| SpanContext::parse_traceparent(raw).ok())
        .map(|ctx| {
            if let Some(ts) = request
                .headers()
                .get(TRACESTATE_HEADER)
                .and_then(|v| v.to_str().ok())
            {
                ctx.with_tracestate(ts)
            } else {
                ctx
            }
        });

    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    let span_name = format!("{method} {path}");

    let mut span = tracer.start_span(span_name, SpanKind::Server, incoming_parent.as_ref());
    span.set_attribute("http.request.method", method);
    span.set_attribute("url.path", path);
    let outbound_traceparent = span.context().to_traceparent();

    let mut response = next.run(request).await;
    let status = response.status();
    span.set_attribute("http.response.status_code", i64::from(status.as_u16()));
    if status.is_server_error() {
        span.set_status(SpanStatus::Error {
            message: format!("HTTP {}", status.as_u16()),
        });
    } else {
        span.set_status(SpanStatus::Ok);
    }
    span.end();

    if let Ok(value) = HeaderValue::from_str(&outbound_traceparent) {
        response
            .headers_mut()
            .insert(HeaderName::from_static(TRACEPARENT_HEADER), value);
    }
    response
}
