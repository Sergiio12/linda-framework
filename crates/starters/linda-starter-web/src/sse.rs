//! Axum HTTP response helpers for WHATWG Server-Sent Events (`text/event-stream`).

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, Response, StatusCode};
use linda_core::SseEvent;

/// Serializes a batch or replay slice of [`SseEvent`]s into an HTTP `text/event-stream`
/// response with proxy-buffering disabled (`X-Accel-Buffering: no`, `Cache-Control: no-cache`).
pub fn sse_batch_response<I>(events: I) -> Response<Body>
where
    I: IntoIterator<Item = SseEvent>,
{
    let mut payload = String::new();
    for event in events {
        payload.push_str(&event.to_wire_frame());
    }
    if payload.is_empty() {
        payload = SseEvent::keep_alive().to_wire_frame();
    }
    let mut response = Response::new(Body::from(payload));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream; charset=utf-8"),
    );
    response.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static("no-cache, no-transform"),
    );
    response
        .headers_mut()
        .insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}
