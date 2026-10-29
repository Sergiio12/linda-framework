//! Pure-`std` OAuth 2.1 / OIDC Proof Key for Code Exchange (RFC 7636 `S256`),
//! RFC 6749 §3.3 Scope Governance, and Single-Use Authorization Session Store
//! (`linda_core::oauth_pkce`).
//!
//! Enforces modern **OAuth 2.1** security invariants out of the box:
//! - Rejects `code_challenge_method = "plain"` downgrade attacks, requiring cryptographic `S256`.
//! - Enforces RFC 7636 §4.1 verifier entropy (`43..=128` unreserved ASCII characters) and redacts `Debug`.
//! - Consumes authorization `state` tokens atomically once (`InMemoryOAuthPendingStore`) while binding
//!   `client_id` and exact `redirect_uri` to prevent authorization-code injection and mix-up attacks.

use crate::architecture::DomainError;
use crate::jwt_compact::base64url_encode;
use crate::security_policy::constant_time_eq;
use crate::webhook::sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::RwLock;

/// Minimum `code_verifier` length mandated by RFC 7636 §4.1 (`43` octets).
pub const MIN_PKCE_VERIFIER_LEN: usize = 43;

/// Maximum `code_verifier` length mandated by RFC 7636 §4.1 (`128` octets).
pub const MAX_PKCE_VERIFIER_LEN: usize = 128;

/// Maximum number of active pending OAuth authorization flows kept in memory before expired pruning.
pub const DEFAULT_MAX_PENDING_OAUTH_SESSIONS: usize = 16_384;

/// Validated RFC 7636 §4.1 `code_verifier` secret (`[A-Z] / [a-z] / [0-9] / "-" / "." / "_" / "~"`).
#[derive(Clone, PartialEq, Eq)]
pub struct PkceCodeVerifier {
    secret: String,
}

impl fmt::Debug for PkceCodeVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PkceCodeVerifier")
            .field(&"<redacted>")
            .finish()
    }
}

impl PkceCodeVerifier {
    /// Validates an RFC 7636 §4.1 `code_verifier` string.
    pub fn parse(raw: impl Into<String>) -> Result<Self, DomainError> {
        let secret = raw.into();
        let len = secret.len();
        if !(MIN_PKCE_VERIFIER_LEN..=MAX_PKCE_VERIFIER_LEN).contains(&len) {
            return Err(DomainError::validation(
                "oauth.pkce.verifier_length",
                format!(
                    "PKCE `code_verifier` length must be within {MIN_PKCE_VERIFIER_LEN}..={MAX_PKCE_VERIFIER_LEN} bytes (got {len})"
                ),
            ));
        }
        if !secret.bytes().all(is_rfc7636_unreserved) {
            return Err(DomainError::validation(
                "oauth.pkce.verifier_charset",
                "PKCE `code_verifier` contains characters outside RFC 7636 unreserved set `[A-Za-z0-9-._~]`",
            ));
        }
        Ok(Self { secret })
    }

    /// Exposes the raw ASCII verifier for outbound token exchange calls.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.secret
    }

    /// Computes the RFC 7636 §4.2 `S256` `code_challenge`: `BASE64URL-ENCODE(SHA256(ASCII(code_verifier)))`.
    #[must_use]
    pub fn compute_s256_challenge(&self) -> String {
        let digest = sha256(self.secret.as_bytes());
        base64url_encode(&digest)
    }
}

/// Verifies `raw_verifier` against `expected_s256_challenge` under OAuth 2.1 rules.
///
/// Explicitly rejects `"plain"` or unknown `challenge_method` values to prevent PKCE downgrade attacks.
pub fn verify_pkce_s256(
    raw_verifier: &str,
    expected_s256_challenge: &str,
    challenge_method: &str,
) -> Result<(), DomainError> {
    if !challenge_method.eq_ignore_ascii_case("S256") {
        return Err(DomainError::unauthorized(
            "OAuth 2.1 requires `code_challenge_method=S256`; `plain` or unknown methods are rejected",
        ));
    }
    let trimmed_challenge = expected_s256_challenge.trim();
    if trimmed_challenge.len() != 43 {
        return Err(DomainError::unauthorized(
            "Malformed PKCE `S256` `code_challenge` length",
        ));
    }
    let verifier = PkceCodeVerifier::parse(raw_verifier)
        .map_err(|_| DomainError::unauthorized("Invalid PKCE `code_verifier`"))?;
    let computed = verifier.compute_s256_challenge();
    if !constant_time_eq(computed.as_bytes(), trimmed_challenge.as_bytes()) {
        return Err(DomainError::unauthorized(
            "PKCE `S256` `code_verifier` does not match authorization `code_challenge`",
        ));
    }
    Ok(())
}

/// Validated RFC 6749 §3.3 OAuth 2.0 scope set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OAuthScopeSet {
    scopes: BTreeSet<String>,
}

impl OAuthScopeSet {
    /// Parses a space-delimited RFC 6749 §3.3 `scope` string (`scope-token = 1*( %x21 / %x23-5B / %x5D-7E )`).
    pub fn parse(space_delimited: &str) -> Result<Self, DomainError> {
        let mut scopes = BTreeSet::new();
        for token in space_delimited.split(' ').filter(|s| !s.is_empty()) {
            if !token.bytes().all(is_rfc6749_scope_char) {
                return Err(DomainError::validation(
                    "oauth.scope.invalid_token",
                    format!("OAuth2 scope token `{token}` violates RFC 6749 §3.3 syntax"),
                ));
            }
            scopes.insert(token.to_owned());
        }
        Ok(Self { scopes })
    }

    /// Returns `true` if `scope` is granted.
    #[must_use]
    pub fn contains(&self, scope: &str) -> bool {
        self.scopes.contains(scope)
    }

    /// Returns `true` if every scope in `required` is granted.
    #[must_use]
    pub fn contains_all<'a, I>(&self, required: I) -> bool
    where
        I: IntoIterator<Item = &'a str>,
    {
        required.into_iter().all(|req| self.scopes.contains(req))
    }

    /// Returns `true` if at least one scope in `candidates` is granted.
    #[must_use]
    pub fn contains_any<'a, I>(&self, candidates: I) -> bool
    where
        I: IntoIterator<Item = &'a str>,
    {
        candidates.into_iter().any(|c| self.scopes.contains(c))
    }

    /// Enforces that every scope in `required` is present, returning `403 Forbidden` otherwise.
    pub fn require_all(&self, required: &[&str]) -> Result<(), DomainError> {
        for &req in required {
            if !self.scopes.contains(req) {
                return Err(DomainError::forbidden(format!(
                    "Insufficient OAuth2 scope: missing required scope `{req}`"
                )));
            }
        }
        Ok(())
    }

    /// Formats the canonical space-delimited scope string in deterministic lexical order.
    #[must_use]
    pub fn to_space_delimited(&self) -> String {
        let mut out = String::new();
        for (idx, s) in self.scopes.iter().enumerate() {
            if idx > 0 {
                out.push(' ');
            }
            out.push_str(s);
        }
        out
    }

    /// Returns the number of distinct scopes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.scopes.len()
    }

    /// Returns `true` when no scopes are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scopes.is_empty()
    }
}

/// Pending OAuth 2.1 / OIDC authorization flow bound to a single-use CSRF `state` token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthPendingSession {
    /// Cryptographic CSRF `state` token (`>= 16` ASCII URL-safe bytes).
    pub state: String,
    /// Registered OAuth2 `client_id`.
    pub client_id: String,
    /// Exact registered `redirect_uri` (RFC 9700 / OAuth 2.1 exact string matching).
    pub redirect_uri: String,
    /// RFC 7636 `S256` `code_challenge` (`43` Base64URL chars).
    pub code_challenge_s256: String,
    /// Optional OIDC `nonce` bound to ID Token replay prevention.
    pub oidc_nonce: Option<String>,
    /// Requested OAuth2 scopes.
    pub scopes: OAuthScopeSet,
    /// Unix expiration timestamp in seconds.
    pub expires_at_secs: u64,
}

impl OAuthPendingSession {
    /// Validates and constructs a pending OAuth 2.1 authorization session.
    pub fn new(
        state: impl Into<String>,
        client_id: impl Into<String>,
        redirect_uri: impl Into<String>,
        code_challenge_s256: impl Into<String>,
        scopes: OAuthScopeSet,
        expires_at_secs: u64,
    ) -> Result<Self, DomainError> {
        let state = state.into();
        if state.len() < 16 || state.len() > 256 || !state.bytes().all(is_rfc7636_unreserved) {
            return Err(DomainError::validation(
                "oauth.state.invalid",
                "OAuth2 `state` must be 16..=256 URL-safe unreserved characters",
            ));
        }
        let client_id = client_id.into();
        if client_id.trim().is_empty() || client_id.len() > 128 {
            return Err(DomainError::validation(
                "oauth.client_id.invalid",
                "OAuth2 `client_id` must be 1..=128 characters",
            ));
        }
        let redirect_uri = redirect_uri.into();
        if !(redirect_uri.starts_with("https://")
            || redirect_uri.starts_with("http://127.0.0.1")
            || redirect_uri.starts_with("http://localhost"))
            || redirect_uri.contains('#')
        {
            return Err(DomainError::validation(
                "oauth.redirect_uri.invalid",
                "OAuth 2.1 `redirect_uri` must use `https://` (or loopback `http://127.0.0.1`/`localhost`) without URI fragments",
            ));
        }
        let code_challenge_s256 = code_challenge_s256.into();
        if code_challenge_s256.len() != 43
            || !code_challenge_s256
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(DomainError::validation(
                "oauth.pkce.challenge_invalid",
                "OAuth 2.1 `code_challenge` must be a 43-character Base64URL `S256` digest",
            ));
        }
        Ok(Self {
            state,
            client_id,
            redirect_uri,
            code_challenge_s256,
            oidc_nonce: None,
            scopes,
            expires_at_secs,
        })
    }

    /// Attaches an OpenID Connect `nonce` parameter.
    #[must_use]
    pub fn with_oidc_nonce(mut self, nonce: impl Into<String>) -> Self {
        self.oidc_nonce = Some(nonce.into());
        self
    }
}

/// Clean Architecture port for storing and atomically consuming OAuth 2.1 authorization sessions.
pub trait OAuthPendingStorePort: Send + Sync {
    /// Registers a pending authorization session, rejecting duplicate `state` tokens.
    fn register_pending(
        &self,
        session: OAuthPendingSession,
        now_secs: u64,
    ) -> Result<(), DomainError>;

    /// Atomically consumes `state` once and verifies `client_id`, exact `redirect_uri`, expiration, and PKCE `S256`.
    fn consume_and_verify(
        &self,
        state: &str,
        client_id: &str,
        redirect_uri: &str,
        code_verifier: &str,
        now_secs: u64,
    ) -> Result<OAuthPendingSession, DomainError>;
}

/// Bounded thread-safe in-memory OAuth 2.1 pending session store.
#[derive(Debug)]
pub struct InMemoryOAuthPendingStore {
    max_entries: usize,
    sessions: RwLock<BTreeMap<String, OAuthPendingSession>>,
}

impl Default for InMemoryOAuthPendingStore {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_PENDING_OAUTH_SESSIONS)
    }
}

impl InMemoryOAuthPendingStore {
    /// Creates an in-memory pending session store bounded to `max_entries`.
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(16),
            sessions: RwLock::new(BTreeMap::new()),
        }
    }
}

impl OAuthPendingStorePort for InMemoryOAuthPendingStore {
    fn register_pending(
        &self,
        session: OAuthPendingSession,
        now_secs: u64,
    ) -> Result<(), DomainError> {
        let mut guard = self
            .sessions
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.retain(|_, v| v.expires_at_secs > now_secs);
        if guard.contains_key(&session.state) {
            return Err(DomainError::conflict(
                "oauth.state.duplicate",
                "OAuth2 `state` token is already active",
            ));
        }
        if guard.len() >= self.max_entries {
            return Err(DomainError::rate_limited(
                "Pending OAuth2 authorization session capacity reached",
            ));
        }
        guard.insert(session.state.clone(), session);
        Ok(())
    }

    fn consume_and_verify(
        &self,
        state: &str,
        client_id: &str,
        redirect_uri: &str,
        code_verifier: &str,
        now_secs: u64,
    ) -> Result<OAuthPendingSession, DomainError> {
        let session = {
            let mut guard = self
                .sessions
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.remove(state).ok_or_else(|| {
                DomainError::unauthorized("Unknown or already consumed OAuth2 `state` token")
            })?
        };
        if now_secs >= session.expires_at_secs {
            return Err(DomainError::unauthorized(
                "OAuth2 authorization session has expired",
            ));
        }
        if !constant_time_eq(session.client_id.as_bytes(), client_id.as_bytes())
            || session.redirect_uri != redirect_uri
        {
            return Err(DomainError::unauthorized(
                "OAuth 2.1 `client_id` or `redirect_uri` mismatch against authorization request",
            ));
        }
        verify_pkce_s256(code_verifier, &session.code_challenge_s256, "S256")?;
        Ok(session)
    }
}

#[inline]
const fn is_rfc7636_unreserved(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~')
}

#[inline]
const fn is_rfc6749_scope_char(b: u8) -> bool {
    matches!(b, 0x21 | 0x23..=0x5B | 0x5D..=0x7E)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_official_rfc7636_appendix_b_s256_vector_and_rejects_plain_downgrade() {
        // Official RFC 7636 Appendix B test vector:
        let verifier =
            PkceCodeVerifier::parse("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        assert_eq!(format!("{verifier:?}"), "PkceCodeVerifier(\"<redacted>\")");
        let challenge = verifier.compute_s256_challenge();
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");

        verify_pkce_s256(verifier.as_str(), &challenge, "S256").expect("valid S256");
        assert!(verify_pkce_s256(verifier.as_str(), verifier.as_str(), "plain").is_err());
        assert!(PkceCodeVerifier::parse("too-short-verifier").is_err());
        assert!(PkceCodeVerifier::parse("invalid+base64/chars=========================").is_err());
    }

    #[test]
    fn pending_store_consumes_state_once_verifies_redirect_uri_and_enforces_scopes() {
        let verifier =
            PkceCodeVerifier::parse("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        let scopes = OAuthScopeSet::parse("openid orders:read orders:write").unwrap();
        assert!(scopes.contains_all(["openid", "orders:read"]));
        assert!(scopes.require_all(&["orders:write"]).is_ok());
        assert!(scopes.require_all(&["admin:purge"]).is_err());
        assert!(OAuthScopeSet::parse("bad\"quote").is_err());

        let store = InMemoryOAuthPendingStore::new(64);
        let pending = OAuthPendingSession::new(
            "csrf-state-token-987654321",
            "petclinic-web",
            "https://app.petclinic.example/callback",
            verifier.compute_s256_challenge(),
            scopes,
            2_000,
        )
        .unwrap()
        .with_oidc_nonce("nonce-abc");

        store.register_pending(pending, 1_000).unwrap();
        let verified = store
            .consume_and_verify(
                "csrf-state-token-987654321",
                "petclinic-web",
                "https://app.petclinic.example/callback",
                verifier.as_str(),
                1_500,
            )
            .expect("first consumption succeeds");
        assert_eq!(verified.oidc_nonce.as_deref(), Some("nonce-abc"));

        // Replay of the same `state` must fail immediately:
        assert!(store
            .consume_and_verify(
                "csrf-state-token-987654321",
                "petclinic-web",
                "https://app.petclinic.example/callback",
                verifier.as_str(),
                1_501,
            )
            .is_err());
    }
}
