//! Security primitives for authentication, password storage, role checks and CORS.

mod auth;
mod cors;
mod jwt;
mod oauth;
mod password;
mod rbac;
mod url_safety;

pub use auth::{jwt_auth, jwt_rbac_auth, JwtRbacPolicy};
pub use cors::{CorsPolicy, SecurityError};
pub use jwt::{Claims, TokenError, TokenService};
pub use oauth::{OAuth2Error, OAuth2Flow, OAuth2Tokens, PendingAuthorization};
pub use password::{PasswordError, PasswordService};
pub use rbac::{AccessDenied, Rbac};
