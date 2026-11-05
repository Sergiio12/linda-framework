use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use linda_core::DomainError;
use serde::Serialize;
use std::fmt;

/// Presentation-layer wrapper turning a Clean Architecture [`DomainError`] into
/// an RFC 9457 `application/problem+json` Axum HTTP response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError(pub DomainError);

impl ApiError {
    /// Wraps a [`DomainError`] for HTTP serialization.
    pub const fn new(error: DomainError) -> Self {
        Self(error)
    }

    /// Underlying domain error reference.
    pub const fn domain_error(&self) -> &DomainError {
        &self.0
    }

    /// Mapped HTTP status code.
    pub fn status_code(&self) -> StatusCode {
        StatusCode::from_u16(self.0.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for ApiError {}

impl From<DomainError> for ApiError {
    fn from(error: DomainError) -> Self {
        Self(error)
    }
}

#[derive(Serialize)]
struct ProblemPayload<'a> {
    #[serde(rename = "type")]
    type_uri: &'static str,
    title: &'static str,
    status: u16,
    code: &'a str,
    detail: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    errors: Vec<FieldPayload<'a>>,
}

#[derive(Serialize)]
struct FieldPayload<'a> {
    field: &'a str,
    code: &'a str,
    message: &'a str,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let errors = self
            .0
            .fields()
            .iter()
            .map(|issue| FieldPayload {
                field: &issue.field,
                code: &issue.code,
                message: &issue.message,
            })
            .collect();
        let payload = ProblemPayload {
            type_uri: "about:blank",
            title: self.0.problem_title(),
            status: status.as_u16(),
            code: self.0.code(),
            detail: self.0.public_message(),
            errors,
        };
        let mut response = (status, Json(payload)).into_response();
        let _ = response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}
