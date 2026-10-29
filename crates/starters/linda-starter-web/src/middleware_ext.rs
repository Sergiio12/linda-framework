//! Clean Architecture `ExecutionContext` propagation middleware and RFC 9457
//! Standard Webhooks (`HMAC-SHA256`) verification helper for Axum routers.

use crate::problem::ApiError;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use linda_core::{
    Clock, DomainError, ExecutionContext, SystemClock, WebhookKeyMatch, WebhookVerifier,
    WEBHOOK_ID_HEADER, WEBHOOK_SIGNATURE_HEADER, WEBHOOK_TIMESTAMP_HEADER,
};
use std::sync::atomic::{AtomicU64, Ordering};

static REQUEST_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// Header carrying caller-supplied or server-generated request correlation ID.
pub const X_REQUEST_ID_HEADER: &str = "x-request-id";

/// Header carrying optional multi-tenant identifier (`<= 64` ASCII slug chars).
pub const X_TENANT_ID_HEADER: &str = "x-tenant-id";

/// Policy configuring how [`execution_context_middleware`] builds [`ExecutionContext`]s.
#[derive(Debug, Clone)]
pub struct ExecutionContextPolicy {
    /// Default request execution deadline relative to arrival time (`None` = unbounded).
    pub default_timeout_millis: Option<u64>,
    /// Whether to honor the incoming `x-tenant-id` header (`true` by default).
    pub accept_tenant_header: bool,
}

impl Default for ExecutionContextPolicy {
    fn default() -> Self {
        Self {
            default_timeout_millis: Some(30_000),
            accept_tenant_header: true,
        }
    }
}

impl ExecutionContextPolicy {
    /// Creates a policy with an explicit per-request timeout in milliseconds.
    pub const fn with_timeout_millis(timeout_millis: u64) -> Self {
        Self {
            default_timeout_millis: Some(timeout_millis),
            accept_tenant_header: true,
        }
    }
}

/// Axum middleware constructing a Clean Architecture [`ExecutionContext`] per request,
/// inserting it into `request.extensions_mut()`, and echoing `x-request-id` on the response.
pub async fn execution_context_middleware(
    State(policy): State<ExecutionContextPolicy>,
    mut request: Request,
    next: Next,
) -> Response {
    let now = SystemClock.now_millis();
    let correlation_id = extract_safe_header(request.headers(), X_REQUEST_ID_HEADER, 128)
        .unwrap_or_else(|| {
            let seq = REQUEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            format!("req-{now:x}-{seq:x}")
        });

    let mut ctx = ExecutionContext::new(correlation_id.clone()).with_started_at(now);
    if policy.accept_tenant_header {
        if let Some(tenant) = extract_safe_header(request.headers(), X_TENANT_ID_HEADER, 64) {
            ctx = ctx.with_tenant(tenant);
        }
    }
    if let Some(timeout_ms) = policy.default_timeout_millis {
        ctx = ctx.with_deadline(now.saturating_add(timeout_ms));
    }

    request.extensions_mut().insert(ctx);
    let mut response = next.run(request).await;
    if let Ok(val) = HeaderValue::from_str(&correlation_id) {
        response.headers_mut().insert(X_REQUEST_ID_HEADER, val);
    }
    response
}

/// Verifies Standard Webhooks headers (`webhook-id`, `webhook-timestamp`, `webhook-signature`)
/// on an Axum handler's [`HeaderMap`] and raw payload bytes, returning an RFC 9457 [`ApiError`]
/// (`401 Unauthorized`) on missing headers, replay expiration, or HMAC-SHA256 mismatch.
pub fn verify_webhook_headers(
    verifier: &WebhookVerifier,
    headers: &HeaderMap,
    raw_body: &[u8],
) -> Result<WebhookKeyMatch, ApiError> {
    let id = header_str(headers, WEBHOOK_ID_HEADER)?;
    let ts = header_str(headers, WEBHOOK_TIMESTAMP_HEADER)?;
    let sig = header_str(headers, WEBHOOK_SIGNATURE_HEADER)?;
    let now_secs = SystemClock.now_millis() / 1_000;

    verifier
        .verify(id, ts, sig, raw_body, now_secs)
        .map_err(|err| ApiError::new(DomainError::unauthorized(err.to_string())))
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Result<&'a str, ApiError> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            ApiError::new(DomainError::unauthorized(format!(
                "Missing or invalid required `{name}` webhook header"
            )))
        })
}

fn extract_safe_header(headers: &HeaderMap, name: &str, max_len: usize) -> Option<String> {
    let raw = headers.get(name)?.to_str().ok()?.trim();
    if raw.is_empty()
        || raw.len() > max_len
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return None;
    }
    Some(raw.to_owned())
}
