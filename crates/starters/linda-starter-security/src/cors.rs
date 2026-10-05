use crate::url_safety::has_authority_userinfo;
use http::header::{HeaderName, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use http::Method;
use thiserror::Error;
use tower_http::cors::{AllowHeaders, AllowMethods, AllowOrigin, CorsLayer};

/// Explicit allow-list CORS configuration.
#[derive(Debug, Clone)]
pub struct CorsPolicy {
    origins: Vec<HeaderValue>,
    methods: Vec<Method>,
    headers: Vec<HeaderName>,
    allow_credentials: bool,
}

impl Default for CorsPolicy {
    fn default() -> Self {
        Self {
            origins: Vec::new(),
            methods: vec![
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ],
            headers: vec![AUTHORIZATION, CONTENT_TYPE],
            allow_credentials: false,
        }
    }
}

impl CorsPolicy {
    /// Creates a deny-by-default policy with common API methods and headers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an allowed HTTP or HTTPS origin, such as `https://app.example.com`.
    ///
    /// Paths, query strings, fragments, credentials, and wildcard origins are
    /// rejected. A trailing slash is normalized to the browser's origin form.
    pub fn allow_origin(mut self, origin: &str) -> Result<Self, SecurityError> {
        let invalid_origin = || SecurityError::InvalidOrigin(origin.to_owned());
        let parsed = url::Url::parse(origin).map_err(|_| invalid_origin())?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.host_str().is_none()
            || has_authority_userinfo(origin)
            || has_authority_userinfo(parsed.as_str())
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.path() != "/"
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(invalid_origin());
        }
        let normalized_origin = parsed.origin().ascii_serialization();
        self.origins
            .push(HeaderValue::from_str(&normalized_origin).map_err(|_| invalid_origin())?);
        Ok(self)
    }

    /// Adds an allowed HTTP method.
    pub fn allow_method(mut self, method: &str) -> Result<Self, SecurityError> {
        self.methods.push(
            Method::from_bytes(method.as_bytes())
                .map_err(|_| SecurityError::InvalidMethod(method.to_owned()))?,
        );
        Ok(self)
    }

    /// Adds an allowed request header.
    pub fn allow_header(mut self, header: &str) -> Result<Self, SecurityError> {
        self.headers.push(
            HeaderName::from_bytes(header.as_bytes())
                .map_err(|_| SecurityError::InvalidHeader(header.to_owned()))?,
        );
        Ok(self)
    }

    /// Controls whether the browser may send credentials.
    pub fn allow_credentials(mut self, allow: bool) -> Self {
        self.allow_credentials = allow;
        self
    }

    /// Converts the policy into a Tower HTTP CORS layer.
    pub fn layer(self) -> CorsLayer {
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(self.origins))
            .allow_methods(AllowMethods::list(self.methods))
            .allow_headers(AllowHeaders::list(self.headers))
            .allow_credentials(self.allow_credentials)
    }
}

/// Invalid security configuration supplied to a starter.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SecurityError {
    #[error("invalid CORS origin `{0}`")]
    InvalidOrigin(String),
    #[error("invalid CORS method `{0}`")]
    InvalidMethod(String),
    #[error("invalid CORS header `{0}`")]
    InvalidHeader(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::routing::get;
    use axum::Router;
    use http::header::{
        ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_REQUEST_METHOD,
        ORIGIN,
    };
    use http::Request;
    use tower::ServiceExt;

    #[test]
    fn creates_a_layer_for_an_explicit_origin() {
        let policy = CorsPolicy::new()
            .allow_origin("https://example.test")
            .expect("valid origin")
            .allow_credentials(true);
        let _layer = policy.layer();
    }

    #[test]
    fn rejects_invalid_cors_values() {
        assert!(CorsPolicy::new().allow_origin("bad\norigin").is_err());
        assert!(CorsPolicy::new().allow_header("Bad Header").is_err());
    }

    #[test]
    fn rejects_wildcard_and_non_origin_urls() {
        for origin in [
            "*",
            "null",
            "ftp://app.example.test",
            "https://app.example.test/path",
            "https://user:password@app.example.test",
            "https://@app.example.test",
            "https://app.example.test?query=1",
            "https://app.example.test#fragment",
        ] {
            assert!(
                CorsPolicy::new().allow_origin(origin).is_err(),
                "expected invalid origin to be rejected: {origin}"
            );
        }
    }

    #[tokio::test]
    async fn cors_layer_answers_preflight_for_an_allowed_origin() {
        let layer = CorsPolicy::new()
            .allow_origin("https://app.example.test/")
            .expect("valid origin")
            .layer();
        let router = Router::new()
            .route("/resource", get(|| async { "ok" }))
            .layer(layer);
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/resource")
                    .header(ORIGIN, "https://app.example.test")
                    .header(ACCESS_CONTROL_REQUEST_METHOD, "GET")
                    .body(Body::empty())
                    .expect("preflight request"),
            )
            .await
            .expect("preflight response");

        assert_eq!(
            response
                .headers()
                .get(ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|value| value.to_str().ok()),
            Some("https://app.example.test")
        );
    }

    #[tokio::test]
    async fn cors_layer_allows_patch_preflight_by_default() {
        let layer = CorsPolicy::new()
            .allow_origin("https://app.example.test")
            .expect("valid origin")
            .layer();
        let router = Router::new()
            .route("/resource", get(|| async { "ok" }))
            .layer(layer);
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/resource")
                    .header(ORIGIN, "https://app.example.test")
                    .header(ACCESS_CONTROL_REQUEST_METHOD, "PATCH")
                    .body(Body::empty())
                    .expect("PATCH preflight request"),
            )
            .await
            .expect("PATCH preflight response");

        assert_eq!(response.status(), http::StatusCode::OK);
        let allowed_methods = response
            .headers()
            .get(ACCESS_CONTROL_ALLOW_METHODS)
            .and_then(|value| value.to_str().ok())
            .expect("allowed-methods response header");
        assert!(
            allowed_methods
                .split(',')
                .any(|method| method.trim() == "PATCH"),
            "PATCH missing from allowed methods: {allowed_methods}"
        );
    }
}
