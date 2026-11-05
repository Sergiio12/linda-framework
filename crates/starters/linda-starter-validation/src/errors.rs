use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

/// One field-level validation failure. Rejected input values are never retained.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationViolation {
    /// Rust field name that failed validation.
    pub field: String,
    /// Stable machine-readable constraint identifier.
    pub code: String,
    /// Human-readable explanation that does not include the rejected value.
    pub message: String,
}

/// A collection of validation failures produced by the `Validate` trait.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ValidationErrors {
    errors: Vec<ValidationViolation>,
}

impl ValidationErrors {
    /// Creates an empty set of validation errors.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a field violation without retaining the invalid input.
    pub fn push(
        &mut self,
        field: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.errors.push(ValidationViolation {
            field: field.into(),
            code: code.into(),
            message: message.into(),
        });
    }

    /// Returns `true` when no constraints failed.
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// Returns the number of failed constraints.
    pub fn len(&self) -> usize {
        self.errors.len()
    }

    /// Iterates over violations in declaration/constraint order.
    pub fn iter(&self) -> std::slice::Iter<'_, ValidationViolation> {
        self.errors.iter()
    }

    /// Consumes these errors into an HTTP 422 problem response model.
    pub fn into_problem_details(self) -> ProblemDetails {
        ProblemDetails::new(StatusCode::UNPROCESSABLE_ENTITY, "Unprocessable Content")
            .detail("La solicitud contiene errores de validación")
            .with_errors(self.errors)
    }

    /// Converts these field violations into a Clean Architecture [`linda_core::DomainError`].
    pub fn into_domain_error(self) -> linda_core::DomainError {
        let issues = self
            .errors
            .into_iter()
            .map(|error| linda_core::FieldIssue::new(error.field, error.code, error.message))
            .collect();
        linda_core::DomainError::validation_with_fields(
            "validation.failed",
            "La solicitud contiene errores de validación",
            issues,
        )
    }
}

impl IntoIterator for ValidationErrors {
    type Item = ValidationViolation;
    type IntoIter = std::vec::IntoIter<ValidationViolation>;

    fn into_iter(self) -> Self::IntoIter {
        self.errors.into_iter()
    }
}

impl IntoResponse for ValidationErrors {
    fn into_response(self) -> Response {
        self.into_problem_details().into_response()
    }
}

/// RFC 9457 Problem Details response with optional validation extensions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProblemDetails {
    #[serde(rename = "type")]
    type_uri: String,
    title: String,
    status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    instance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    errors: Option<Vec<ValidationViolation>>,
}

impl ProblemDetails {
    /// Creates an `about:blank` problem with the supplied HTTP status and title.
    pub fn new(status: StatusCode, title: impl Into<String>) -> Self {
        Self {
            type_uri: "about:blank".to_owned(),
            title: title.into(),
            status: status.as_u16(),
            detail: None,
            instance: None,
            errors: None,
        }
    }

    /// Replaces the problem type URI.
    pub fn type_uri(mut self, type_uri: impl Into<String>) -> Self {
        self.type_uri = type_uri.into();
        self
    }

    /// Adds a human-readable detail.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Adds the request URI or another occurrence identifier.
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.instance = Some(instance.into());
        self
    }

    /// Returns the HTTP status code serialized in this problem.
    pub fn status(&self) -> u16 {
        self.status
    }

    /// Returns the title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Converts a [`linda_core::DomainError`] into an RFC 9457 Problem Details payload.
    ///
    /// Infrastructure failures intentionally emit their sanitized public message
    /// so internal SQL/network diagnostics never cross the HTTP boundary.
    pub fn from_domain_error(error: &linda_core::DomainError) -> Self {
        let status =
            StatusCode::from_u16(error.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut problem = Self::new(status, error.problem_title()).detail(error.public_message());
        if !error.fields().is_empty() {
            let violations = error
                .fields()
                .iter()
                .map(|issue| ValidationViolation {
                    field: issue.field.clone(),
                    code: issue.code.clone(),
                    message: issue.message.clone(),
                })
                .collect();
            problem = problem.with_errors(violations);
        }
        problem
    }

    fn with_errors(mut self, errors: Vec<ValidationViolation>) -> Self {
        self.errors = Some(errors);
        self
    }
}

impl From<&linda_core::DomainError> for ProblemDetails {
    fn from(error: &linda_core::DomainError) -> Self {
        Self::from_domain_error(error)
    }
}

impl From<linda_core::DomainError> for ProblemDetails {
    fn from(error: linda_core::DomainError) -> Self {
        Self::from_domain_error(&error)
    }
}

impl IntoResponse for ProblemDetails {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = (status, Json(self)).into_response();
        let _ = response.headers_mut().insert(
            axum::http::header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}
