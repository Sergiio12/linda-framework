use crate::{Claims, Rbac, TokenService};
use axum::body::Body;
use axum::extract::State;
use axum::http::header::AUTHORIZATION;
use axum::http::{Request, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use std::sync::Arc;

/// Axum middleware state that validates a JWT and authorizes its role claims.
#[derive(Clone)]
pub struct JwtRbacPolicy {
    token_service: Arc<TokenService>,
    authorization: Rbac,
}

impl JwtRbacPolicy {
    /// Combines a token verifier with an any-of role policy.
    pub fn new(token_service: Arc<TokenService>, authorization: Rbac) -> Self {
        Self {
            token_service,
            authorization,
        }
    }
}

/// Validates a `Bearer` JWT and stores the claims in request extensions.
///
/// Install it with `axum::middleware::from_fn_with_state(Arc::new(service), jwt_auth)`.
pub async fn jwt_auth(
    State(service): State<Arc<TokenService>>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, StatusCode> {
    let claims = extract_claims(&request, &service)?;
    request.extensions_mut().insert(claims);
    Ok(next.run(request).await)
}

/// Validates a `Bearer` JWT, enforces the configured role policy, and stores claims.
///
/// This combined middleware avoids relying on Tower layer ordering when both
/// authentication and authorization are required on a route.
pub async fn jwt_rbac_auth(
    State(policy): State<JwtRbacPolicy>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, StatusCode> {
    let claims = extract_claims(&request, &policy.token_service)?;
    policy
        .authorization
        .authorize(claims.roles.iter().map(String::as_str))
        .map_err(|_| StatusCode::FORBIDDEN)?;
    request.extensions_mut().insert(claims);
    Ok(next.run(request).await)
}

/// Validates a `Bearer` JWT and returns RFC 6750 `WWW-Authenticate` + RFC 9457 `ProblemDetails` on `401`.
pub async fn jwt_problem_auth(
    State(service): State<Arc<TokenService>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    match extract_claims(&request, &service) {
        Ok(claims) => {
            request.extensions_mut().insert(claims);
            next.run(request).await
        }
        Err(_) => bearer_problem_response(
            StatusCode::UNAUTHORIZED,
            "Unauthorized",
            "Missing, malformed, or expired Bearer token",
            request.uri().path(),
            Some("invalid_token"),
        ),
    }
}

/// Validates a `Bearer` JWT + RBAC policy and returns RFC 6750 + RFC 9457 `ProblemDetails` on `401`/`403`.
pub async fn jwt_rbac_problem_auth(
    State(policy): State<JwtRbacPolicy>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let Ok(claims) = extract_claims(&request, &policy.token_service) else {
        return bearer_problem_response(
            StatusCode::UNAUTHORIZED,
            "Unauthorized",
            "Missing, malformed, or expired Bearer token",
            request.uri().path(),
            Some("invalid_token"),
        );
    };
    if policy
        .authorization
        .authorize(claims.roles.iter().map(String::as_str))
        .is_err()
    {
        return bearer_problem_response(
            StatusCode::FORBIDDEN,
            "Forbidden",
            "Authenticated principal lacks required role permissions",
            request.uri().path(),
            Some("insufficient_scope"),
        );
    }
    request.extensions_mut().insert(claims);
    next.run(request).await
}

fn bearer_problem_response(
    status: StatusCode,
    title: &str,
    detail: &str,
    instance: &str,
    oauth_error: Option<&str>,
) -> Response {
    let mut response = crate::api_key::problem_response(status, title, detail, instance);
    let challenge = linda_core::format_bearer_challenge("linda", oauth_error, Some(detail));
    if let Ok(header_val) = axum::http::HeaderValue::from_str(&challenge) {
        response
            .headers_mut()
            .insert(axum::http::header::WWW_AUTHENTICATE, header_val);
    }
    response
}

fn extract_claims(request: &Request<Body>, service: &TokenService) -> Result<Claims, StatusCode> {
    let mut authorization_headers = request.headers().get_all(AUTHORIZATION).iter();
    let authorization_header = authorization_headers
        .next()
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if authorization_headers.next().is_some() {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let token = authorization_header
        .to_str()
        .ok()
        .and_then(parse_bearer_token)
        .ok_or(StatusCode::UNAUTHORIZED)?;
    service.verify(token).map_err(|_| StatusCode::UNAUTHORIZED)
}

fn parse_bearer_token(value: &str) -> Option<&str> {
    let mut parts = value.split_ascii_whitespace();
    match (parts.next(), parts.next(), parts.next()) {
        (Some(scheme), Some(token), None) if scheme.eq_ignore_ascii_case("Bearer") => Some(token),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Extension;
    use axum::routing::get;
    use axum::{Json, Router};
    use http::Request as HttpRequest;
    use std::time::Duration;
    use tower::ServiceExt;

    async fn who_am_i(Extension(claims): Extension<Claims>) -> Json<Claims> {
        Json(claims)
    }

    #[test]
    fn bearer_scheme_is_case_insensitive_and_requires_one_token() {
        assert_eq!(
            parse_bearer_token("bearer token-value"),
            Some("token-value")
        );
        assert_eq!(parse_bearer_token("Bearer"), None);
        assert_eq!(parse_bearer_token("Basic token-value"), None);
        assert_eq!(parse_bearer_token("Bearer token extra"), None);
    }

    #[tokio::test]
    async fn bearer_middleware_rejects_missing_token_and_accepts_valid_token() {
        let service =
            Arc::new(TokenService::new(b"a sufficiently long test secret value").expect("service"));
        let router = Router::new().route("/private", get(who_am_i)).route_layer(
            axum::middleware::from_fn_with_state(Arc::clone(&service), jwt_auth),
        );

        let denied = router
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/private")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);

        let token = service
            .issue("user-1", ["reader"], Duration::from_secs(60))
            .expect("issue token");
        let accepted = router
            .oneshot(
                HttpRequest::builder()
                    .uri("/private")
                    .header(AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(accepted.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn bearer_middleware_rejects_duplicate_authorization_headers() {
        let service =
            Arc::new(TokenService::new(b"a sufficiently long test secret value").expect("service"));
        let router = Router::new().route("/private", get(who_am_i)).route_layer(
            axum::middleware::from_fn_with_state(Arc::clone(&service), jwt_auth),
        );
        let token = service
            .issue("user-1", ["reader"], Duration::from_secs(60))
            .expect("issue token");
        let mut request = HttpRequest::builder()
            .uri("/private")
            .body(Body::empty())
            .expect("request");
        request.headers_mut().append(
            AUTHORIZATION,
            http::HeaderValue::try_from(format!("Bearer {token}")).expect("valid bearer header"),
        );
        request.headers_mut().append(
            AUTHORIZATION,
            http::HeaderValue::from_static("Basic ambiguous-value"),
        );

        let response = router.oneshot(request).await.expect("response");

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn jwt_rbac_middleware_distinguishes_unauthenticated_and_forbidden() {
        let service =
            Arc::new(TokenService::new(b"a sufficiently long test secret value").expect("service"));
        let policy =
            JwtRbacPolicy::new(Arc::clone(&service), Rbac::require_any(["admin", "editor"]));
        let router = Router::new()
            .route("/private", get(who_am_i))
            .route_layer(axum::middleware::from_fn_with_state(policy, jwt_rbac_auth));

        let unauthenticated = router
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/private")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

        let reader_token = service
            .issue("user-1", ["reader"], Duration::from_secs(60))
            .expect("issue reader token");
        let forbidden = router
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/private")
                    .header(AUTHORIZATION, format!("Bearer {reader_token}"))
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        let admin_token = service
            .issue("user-2", ["admin"], Duration::from_secs(60))
            .expect("issue admin token");
        let accepted = router
            .oneshot(
                HttpRequest::builder()
                    .uri("/private")
                    .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(accepted.status(), StatusCode::OK);
    }
}
