//! Security primitives for authentication, password storage, role checks, API keys,
//! HTTP rate limiting, OWASP security headers, and CORS.

mod api_key;
mod auth;
mod cors;
mod headers;
mod jwt;
mod oauth;
mod password;
mod rate_limit;
mod rbac;
mod url_safety;

pub use api_key::api_key_auth;
pub use auth::{jwt_auth, jwt_problem_auth, jwt_rbac_auth, jwt_rbac_problem_auth, JwtRbacPolicy};
pub use cors::{CorsPolicy, SecurityError};
pub use headers::{security_headers, with_security_headers};
pub use jwt::{Claims, TokenError, TokenService};
pub use linda_core::{
    verify_pkce_s256, AbacPolicyEngine, AbacRule, ApiKeyRing, ApiKeyStatus, AttributeCondition,
    InMemoryMfaReplayGuard, InMemoryOAuthPendingStore, Ipv4Cidr, MfaReplayGuard,
    OAuthPendingSession, OAuthPendingStorePort, OAuthScopeSet, PkceCodeVerifier, PolicyDecision,
    PolicyEffect, PolicyEnginePort, PolicyEnvironment, RecoveryCodeSet, ResourceDescriptor,
    ResourceSensitivity, SecurityHeadersPolicy, TotpAlgorithm, TotpAuthenticator, TotpConfig,
    VerifiedApiKey,
};
pub use oauth::{OAuth2Error, OAuth2Flow, OAuth2Tokens, PendingAuthorization};
pub use password::{PasswordError, PasswordService};
pub use rate_limit::{http_rate_limit, HttpRateLimitPolicy};
pub use rbac::{AccessDenied, Rbac};
