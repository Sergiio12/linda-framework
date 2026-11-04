//! Axum HTTP rate-limiting middleware backed by [`KeyedRateLimiter`](linda_core::KeyedRateLimiter).

use crate::api_key::problem_response;
use axum::body::Body;
use axum::extract::State;
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, Request, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use linda_core::{KeyedRateLimiter, RateLimitDecision};
use std::sync::Arc;

/// Configuration and shared state for [`http_rate_limit`].
#[derive(Clone)]
pub struct HttpRateLimitPolicy {
    limiter: Arc<KeyedRateLimiter>,
    trust_proxy_headers: bool,
}

impl HttpRateLimitPolicy {
    /// Creates an HTTP rate-limiting policy from a [`KeyedRateLimiter`].
    ///
    /// Proxy headers (`x-forwarded-for`, `x-real-ip`) are ignored by default to prevent
    /// header spoofing unless explicitly enabled via [`Self::with_trusted_proxy_headers`].
    pub fn new(limiter: Arc<KeyedRateLimiter>) -> Self {
        Self {
            limiter,
            trust_proxy_headers: false,
        }
    }

    /// Trusts `x-forwarded-for` / `x-real-ip` when running behind a verified reverse proxy.
    pub fn with_trusted_proxy_headers(mut self, trust: bool) -> Self {
        self.trust_proxy_headers = trust;
        self
    }

    fn extract_bucket_key(&self, request: &Request<Body>) -> String {
        if self.trust_proxy_headers {
            if let Some(xff) = request
                .headers()
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
            {
                if let Some(first_ip) = xff.split(',').next().map(str::trim) {
                    if !first_ip.is_empty() {
                        return format!("ip:{first_ip}");
                    }
                }
            }
            if let Some(real_ip) = request
                .headers()
                .get("x-real-ip")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
            {
                if !real_ip.is_empty() {
                    return format!("ip:{real_ip}");
                }
            }
        }
        format!("route:{} {}", request.method(), request.uri().path())
    }
}

/// Enforces token-bucket rate limits and emits `429 Too Many Requests` + `Retry-After`
/// + RFC 9457 `application/problem+json` when exhausted.
pub async fn http_rate_limit(
    State(policy): State<HttpRateLimitPolicy>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let key = policy.extract_bucket_key(&request);
    match policy.limiter.check_key(&key) {
        RateLimitDecision::Allowed {
            remaining_tokens: remaining,
        } => {
            let mut response = next.run(request).await;
            if let Ok(val) = HeaderValue::from_str(&remaining.to_string()) {
                response.headers_mut().insert("x-ratelimit-remaining", val);
            }
            response
        }
        RateLimitDecision::Throttled { retry_after } => {
            let secs = retry_after.as_secs().max(1);
            let mut response = problem_response(
                StatusCode::TOO_MANY_REQUESTS,
                "Too Many Requests",
                "Rate limit exceeded; retry after the advertised backoff window",
                request.uri().path(),
            );
            if let Ok(val) = HeaderValue::from_str(&secs.to_string()) {
                response.headers_mut().insert(RETRY_AFTER, val);
            }
            response
                .headers_mut()
                .insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
            response
        }
    }
}
