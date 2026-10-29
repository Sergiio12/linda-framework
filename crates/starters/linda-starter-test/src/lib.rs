//! Integration-test helpers for Linda applications.

use axum::body::Body;
use http::{Method, Request, Response, StatusCode};
use http_body_util::BodyExt;
use linda_core::{ApplicationContext, Environment};
use linda_starter_web::Router;
use serde::de::DeserializeOwned;
use std::convert::Infallible;
use thiserror::Error;
use tower::ServiceExt;

mod mock_repository;

pub use linda_macros::{linda_data_test, linda_web_test};
pub use mock_repository::{MockRepository, RepositoryOperation};

/// Isolated application context wrapper for slice tests.
///
/// It dereferences to the underlying context so bean registration and
/// resolution APIs remain available directly.
#[derive(Clone, Default)]
pub struct TestContext {
    /// IoC container under test.
    pub application_context: ApplicationContext,
}

impl TestContext {
    /// Creates a test context with the default environment.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an isolated test context with a custom environment.
    pub fn with_environment(environment: Environment) -> Self {
        Self {
            application_context: ApplicationContext::new(environment),
        }
    }
}

impl std::ops::Deref for TestContext {
    type Target = ApplicationContext;

    fn deref(&self) -> &Self::Target {
        &self.application_context
    }
}

/// An in-process client for an Axum router; it does not open a network socket.
#[derive(Clone)]
pub struct TestClient {
    router: Router,
    default_headers: Vec<(http::HeaderName, http::HeaderValue)>,
}

impl TestClient {
    /// Creates a client for the supplied router.
    pub fn new(router: Router) -> Self {
        Self {
            router,
            default_headers: Vec::new(),
        }
    }

    /// Attaches a default HTTP header sent on every request unless already present.
    pub fn with_default_header(
        mut self,
        name: impl AsRef<str>,
        value: impl AsRef<str>,
    ) -> Result<Self, TestError> {
        let header_name = http::HeaderName::from_bytes(name.as_ref().as_bytes())
            .map_err(|err| TestError::Request(err.to_string()))?;
        let header_val = http::HeaderValue::from_str(value.as_ref())
            .map_err(|err| TestError::Request(err.to_string()))?;
        self.default_headers.push((header_name, header_val));
        Ok(self)
    }

    /// Configures a default `Authorization: Bearer <token>` header.
    pub fn with_bearer_token(self, token: &str) -> Result<Self, TestError> {
        self.with_default_header("authorization", format!("Bearer {}", token.trim()))
    }

    /// Configures a default `x-api-key: <secret>` header.
    pub fn with_api_key(self, secret: &str) -> Result<Self, TestError> {
        self.with_default_header("x-api-key", secret.trim())
    }

    /// Configures a default W3C `traceparent` header for distributed-tracing tests.
    pub fn with_traceparent(self, traceparent: &str) -> Result<Self, TestError> {
        self.with_default_header("traceparent", traceparent.trim())
    }

    /// Sends a request through the router in-process, applying configured default headers.
    pub async fn request(&self, mut request: Request<Body>) -> Result<Response<Body>, TestError> {
        for (name, val) in &self.default_headers {
            request
                .headers_mut()
                .entry(name.clone())
                .or_insert_with(|| val.clone());
        }
        self.router
            .clone()
            .oneshot(request)
            .await
            .map_err(|error: Infallible| match error {})
    }

    /// Sends a GET request with an empty body.
    pub async fn get(&self, uri: &str) -> Result<Response<Body>, TestError> {
        self.request(build_request(Method::GET, uri, Body::empty())?)
            .await
    }

    /// Sends a DELETE request with an empty body.
    pub async fn delete(&self, uri: &str) -> Result<Response<Body>, TestError> {
        self.request(build_request(Method::DELETE, uri, Body::empty())?)
            .await
    }

    /// Sends a JSON request using any HTTP method.
    pub async fn request_json<T: serde::Serialize>(
        &self,
        method: Method,
        uri: &str,
        value: &T,
    ) -> Result<Response<Body>, TestError> {
        let body = serde_json::to_vec(value).map_err(|error| TestError::Json(error.to_string()))?;
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .map_err(|error| TestError::Request(error.to_string()))?;
        self.request(request).await
    }

    /// Sends a JSON POST request.
    pub async fn post_json<T: serde::Serialize>(
        &self,
        uri: &str,
        value: &T,
    ) -> Result<Response<Body>, TestError> {
        self.request_json(Method::POST, uri, value).await
    }

    /// Sends a JSON PUT request.
    pub async fn put_json<T: serde::Serialize>(
        &self,
        uri: &str,
        value: &T,
    ) -> Result<Response<Body>, TestError> {
        self.request_json(Method::PUT, uri, value).await
    }

    /// Sends a JSON PATCH request.
    pub async fn patch_json<T: serde::Serialize>(
        &self,
        uri: &str,
        value: &T,
    ) -> Result<Response<Body>, TestError> {
        self.request_json(Method::PATCH, uri, value).await
    }
}

/// Consumes a response body as UTF-8 text.
pub async fn response_text(response: Response<Body>) -> Result<String, TestError> {
    let bytes = response
        .into_body()
        .collect()
        .await
        .map_err(|error| TestError::Body(error.to_string()))?
        .to_bytes();
    String::from_utf8(bytes.to_vec()).map_err(|error| TestError::Body(error.to_string()))
}

/// Consumes a response body as JSON.
pub async fn response_json<T: DeserializeOwned>(response: Response<Body>) -> Result<T, TestError> {
    let text = response_text(response).await?;
    serde_json::from_str(&text).map_err(|error| TestError::Json(error.to_string()))
}

/// Builds an HTTP request and reports invalid methods/URIs without panicking.
pub fn build_request(method: Method, uri: &str, body: Body) -> Result<Request<Body>, TestError> {
    Request::builder()
        .method(method)
        .uri(uri)
        .body(body)
        .map_err(|error| TestError::Request(error.to_string()))
}

/// In-process request and response helper errors.
#[derive(Debug, Error)]
pub enum TestError {
    #[error("could not build test request: {0}")]
    Request(String),
    #[error("could not read test response body: {0}")]
    Body(String),
    #[error("could not encode or decode test JSON: {0}")]
    Json(String),
}

/// Asserts the response status with an actionable message.
pub fn assert_status(response: &Response<Body>, expected: StatusCode) {
    assert_eq!(
        response.status(),
        expected,
        "unexpected HTTP status: {}",
        response.status()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use linda_core::EnvironmentBuilder;
    use linda_starter_web::WebApplication;

    #[test]
    fn test_context_supports_configured_slice_lifecycles() {
        let environment = EnvironmentBuilder::new()
            .profile("slice")
            .property("feature.repository", "mock")
            .build();
        let context = TestContext::with_environment(environment);
        context
            .register_named("pet_repository", 7_u64)
            .expect("register repository stub");
        context
            .register_with_dependencies("pet_service", String::from("slice"), ["pet_repository"])
            .expect("register service slice");

        let start_order = context.start().expect("start test slice");

        assert_eq!(start_order, vec!["pet_repository", "pet_service"]);
        assert_eq!(
            context.environment().get("feature.repository"),
            Some("mock")
        );
        assert_eq!(
            context.environment().active_profiles(),
            &[String::from("slice")]
        );
    }

    #[tokio::test]
    async fn requests_routes_without_opening_a_port() {
        let app = WebApplication::new().get("/hello", || async { "hello linda" });
        let client = TestClient::new(app.router());
        let response = client.get("/hello").await.expect("request");
        assert_status(&response, StatusCode::OK);
        assert_eq!(response_text(response).await.expect("body"), "hello linda");
    }

    #[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
    struct Echo {
        message: String,
    }

    async fn echo_json(axum::Json(echo): axum::Json<Echo>) -> axum::Json<Echo> {
        axum::Json(echo)
    }

    #[tokio::test]
    async fn sends_json_with_common_http_methods() {
        let router = axum::Router::new().route(
            "/echo",
            axum::routing::get(echo_json)
                .post(echo_json)
                .put(echo_json)
                .patch(echo_json)
                .delete(echo_json),
        );
        let client = TestClient::new(router);

        for method in [
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ] {
            let payload = Echo {
                message: format!("hello from {}", method.as_str()),
            };
            let response = client
                .request_json(method.clone(), "/echo", &payload)
                .await
                .unwrap_or_else(|error| panic!("{} request: {error}", method.as_str()));
            assert_status(&response, StatusCode::OK);
            assert_eq!(
                response_json::<Echo>(response).await.expect("echo JSON"),
                payload
            );
        }
    }
}
