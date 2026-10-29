//! Axum middleware enforcing constant-time API key authentication via [`ApiKeyRing`].

use axum::body::Body;
use axum::extract::State;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, Request, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use linda_core::{render_security_problem_json, ApiKeyRing, VerifiedApiKey};
use std::sync::Arc;

/// Validates the configured API key header (`x-api-key` by default) in constant time.
///
/// On success, inserts [`VerifiedApiKey`] into request extensions for downstream handlers.
/// On failure, returns `401 Unauthorized` with an RFC 9457 `application/problem+json` body.
pub async fn api_key_auth(
    State(ring): State<Arc<ApiKeyRing>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let path = request.uri().path().to_owned();
    let mut matching_headers = request.headers().get_all(ring.header_name()).iter();
    let Some(raw_header) = matching_headers.next() else {
        return problem_response(
            StatusCode::UNAUTHORIZED,
            "Unauthorized",
            "Missing required API key header",
            &path,
        );
    };
    if matching_headers.next().is_some() {
        return problem_response(
            StatusCode::UNAUTHORIZED,
            "Unauthorized",
            "Multiple API key headers are not permitted",
            &path,
        );
    }

    let Some(verified) = ring.verify(raw_header.as_bytes()) else {
        return problem_response(
            StatusCode::UNAUTHORIZED,
            "Unauthorized",
            "Invalid or expired API key",
            &path,
        );
    };

    request.extensions_mut().insert(verified);
    next.run(request).await
}

pub(crate) fn problem_response(
    status: StatusCode,
    title: &str,
    detail: &str,
    instance: &str,
) -> Response {
    let body = render_security_problem_json(status.as_u16(), title, detail, Some(instance));
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    response.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/problem+json"),
    );
    response
}
