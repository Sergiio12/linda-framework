//! Axum-based web starter with a small typed route builder and OpenAPI output.

mod application;
mod middleware_ext;
mod problem;
mod sse;
pub mod telemetry;

pub use application::{OpenApiOperation, RouteDescription, WebApplication};
pub use axum::routing::{delete, get, patch, post, put};
pub use axum::serve;
pub use axum::{body, extract, http, response, Json, Router};
pub use http::StatusCode;
pub use middleware_ext::{
    attachment_download_response, authenticate_bearer_jwt, enforce_abac_policy,
    enforce_oauth_scopes, enforce_privacy_purpose, enforce_tenant_quota,
    execution_context_middleware, extract_idempotency_key, json_with_etag, require_if_match,
    slo_json_response, verify_presigned_blob_request, verify_rfc9421_request_signature,
    verify_totp_header, verify_webhook_headers, verify_websocket_upgrade_headers,
    ExecutionContextPolicy, ValidatedIdempotencyKey, CONTENT_DIGEST_HEADER, IDEMPOTENCY_KEY_HEADER,
    SIGNATURE_HEADER, SIGNATURE_INPUT_HEADER, X_LINDA_TOTP_HEADER, X_OAUTH_SCOPE_HEADER,
    X_QUOTA_REMAINING_HEADER, X_QUOTA_STATUS_HEADER, X_REQUEST_ID_HEADER, X_TENANT_ID_HEADER,
};
pub use problem::ApiError;
pub use sse::sse_batch_response;
pub use telemetry::{trace_requests, with_otlp_traces_route};

/// Axum's complete HTTP response type.
pub type HttpResponse = axum::response::Response;
