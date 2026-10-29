//! Axum middleware applying [`SecurityHeadersPolicy`] to outgoing HTTP responses.

use axum::body::Body;
use axum::extract::State;
use axum::http::header::{HeaderName, HeaderValue};
use axum::http::Request;
use axum::middleware::Next;
use axum::response::Response;
use linda_core::SecurityHeadersPolicy;
use std::sync::Arc;

/// Applies OWASP response security headers unless already explicitly set by a handler.
pub async fn security_headers(
    State(policy): State<Arc<SecurityHeadersPolicy>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name_str, val_str) in policy.headers() {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(name_str.as_bytes()),
            HeaderValue::from_str(val_str),
        ) {
            headers.entry(name).or_insert(val);
        }
    }
    response
}

/// Wraps an Axum [`Router`](axum::Router) with [`SecurityHeadersPolicy`].
pub fn with_security_headers(router: axum::Router, policy: SecurityHeadersPolicy) -> axum::Router {
    router.layer(axum::middleware::from_fn_with_state(
        Arc::new(policy),
        security_headers,
    ))
}
