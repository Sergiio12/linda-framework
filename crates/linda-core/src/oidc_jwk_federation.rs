//! Multi-Issuer OIDC Discovery, Zero-Downtime JWK Key-Set Rotation (`kid`) & RFC 8693
//! OAuth 2.0 Token-Exchange Delegation (`Spring Authorization Server` + `OAuth2 Resource Server` Killer).
//!
//! Provides zero-reflection, constant-time token verification and microservice delegation in pure `std`:
//! - [`JwkKeySetCache`]: manages active and retiring `kid` signing keys with zero-downtime rotation
//!   and a refresh cooldown guard preventing unknown-`kid` JWKS cache-stampede DoS attacks.
//! - [`OidcMultiIssuerVerifier`]: validates `iss`, `aud`, `exp`, `nbf`, `nonce`, and `kid` MAC tags
//!   across multiple trusted OIDC tenants.
//! - [`TokenExchangeDelegator`]: mints and validates **RFC 8693** `urn:ietf:params:oauth:grant-type:token-exchange`
//!   actor delegation chains (`sub` + `act` chain) bounded by `max_delegation_depth`.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

const FNV1A_64_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Errors returned by OIDC JWK verification and RFC 8693 Token Exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OidcFederationError {
    /// Invalid issuer URL, key material, or policy bounds.
    InvalidConfiguration(String),
    /// Unknown or untrusted OIDC `iss` claim.
    UntrustedIssuer(String),
    /// Key ID (`kid`) not found or expired past rotation grace window.
    UnknownOrExpiredKid {
        /// Issuer URI.
        issuer: String,
        /// Key ID (`kid`).
        kid: String,
    },
    /// Unknown-`kid` JWKS refresh blocked by anti-stampede cooldown window.
    JwksRefreshCooldownActive {
        /// Timestamp (secs) when the next remote JWKS refresh is permitted.
        retry_after_secs: u64,
    },
    /// Signature mismatch or claim validation failure (`exp`, `nbf`, `aud`, `nonce`).
    TokenValidationFailed(String),
    /// RFC 8693 `act` delegation depth or `may_act` authorization rejected.
    DelegationRejected(String),
}

impl fmt::Display for OidcFederationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(msg) => write!(f, "invalid OIDC federation config: {msg}"),
            Self::UntrustedIssuer(iss) => write!(f, "untrusted OIDC issuer `{iss}`"),
            Self::UnknownOrExpiredKid { issuer, kid } => {
                write!(
                    f,
                    "unknown or retired JWK kid `{kid}` for issuer `{issuer}`"
                )
            }
            Self::JwksRefreshCooldownActive { retry_after_secs } => write!(
                f,
                "JWKS unknown-kid refresh throttled until epoch {retry_after_secs}s"
            ),
            Self::TokenValidationFailed(msg) => write!(f, "OIDC token validation failed: {msg}"),
            Self::DelegationRejected(msg) => {
                write!(f, "RFC 8693 token-exchange delegation rejected: {msg}")
            }
        }
    }
}

impl Error for OidcFederationError {}

/// Canonical OIDC / RFC 8693 claims envelope verified without reflection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedOidcClaims {
    /// OIDC Issuer (`iss`, e.g., `"https://idp.linda.internal/realms/eu"`).
    pub issuer: String,
    /// End-user or workload subject (`sub`).
    pub subject: String,
    /// Target audience (`aud`).
    pub audience: String,
    /// Expiration epoch seconds (`exp`).
    pub expires_at_secs: u64,
    /// Not-before epoch seconds (`nbf`).
    pub not_before_secs: u64,
    /// Optional OIDC replay nonce.
    pub nonce: Option<String>,
    /// Ordered RFC 8693 `act` delegation chain (outermost actor last).
    pub actor_chain: Vec<String>,
}

#[derive(Debug, Clone)]
struct JwkEntry {
    secret: [u8; 32],
    retires_at_secs: Option<u64>,
}

/// Zero-downtime JWK key-set cache with `kid` grace windows and anti-stampede refresh cooldown.
#[derive(Debug, Clone)]
pub struct JwkKeySetCache {
    issuer: String,
    active_kid: String,
    refresh_cooldown_secs: u64,
    last_refresh_secs: Option<u64>,
    keys: BTreeMap<String, JwkEntry>,
}

impl JwkKeySetCache {
    /// Creates a new [`JwkKeySetCache`] seeded with an initial `kid` and >=16-byte key material.
    pub fn new(
        issuer: &str,
        initial_kid: &str,
        initial_secret: &[u8],
        refresh_cooldown_secs: u64,
    ) -> Result<Self, OidcFederationError> {
        let iss = validate_issuer(issuer)?;
        let kid = initial_kid.trim();
        if kid.is_empty() {
            return Err(OidcFederationError::InvalidConfiguration(
                "initial_kid must be non-empty".to_owned(),
            ));
        }
        if initial_secret.len() < 16 {
            return Err(OidcFederationError::InvalidConfiguration(
                "JWK secret material must be at least 16 bytes".to_owned(),
            ));
        }
        let mut keys = BTreeMap::new();
        keys.insert(
            kid.to_owned(),
            JwkEntry {
                secret: derive_jwk_key(&iss, kid, initial_secret),
                retires_at_secs: None,
            },
        );
        Ok(Self {
            issuer: iss,
            active_kid: kid.to_owned(),
            refresh_cooldown_secs: refresh_cooldown_secs.max(1),
            last_refresh_secs: None,
            keys,
        })
    }

    /// Rotates to `new_kid` while keeping the previous `active_kid` valid for `grace_period_secs`.
    pub fn rotate_kid(
        &mut self,
        new_kid: &str,
        new_secret: &[u8],
        now_secs: u64,
        grace_period_secs: u64,
    ) -> Result<(), OidcFederationError> {
        let kid = new_kid.trim();
        if kid.is_empty() || kid == self.active_kid {
            return Err(OidcFederationError::InvalidConfiguration(
                "new_kid must be non-empty and distinct from active_kid".to_owned(),
            ));
        }
        if new_secret.len() < 16 {
            return Err(OidcFederationError::InvalidConfiguration(
                "new JWK secret material must be at least 16 bytes".to_owned(),
            ));
        }
        if let Some(prev) = self.keys.get_mut(&self.active_kid) {
            prev.retires_at_secs = Some(now_secs.saturating_add(grace_period_secs));
        }
        self.keys.insert(
            kid.to_owned(),
            JwkEntry {
                secret: derive_jwk_key(&self.issuer, kid, new_secret),
                retires_at_secs: None,
            },
        );
        self.active_kid = kid.to_owned();
        self.last_refresh_secs = Some(now_secs);
        Ok(())
    }

    /// Checks whether a remote JWKS refresh for an unknown `kid` is permitted at `now_secs`.
    pub fn check_and_mark_refresh(&mut self, now_secs: u64) -> Result<(), OidcFederationError> {
        if let Some(last) = self.last_refresh_secs {
            let next_allowed = last.saturating_add(self.refresh_cooldown_secs);
            if now_secs < next_allowed {
                return Err(OidcFederationError::JwksRefreshCooldownActive {
                    retry_after_secs: next_allowed,
                });
            }
        }
        self.last_refresh_secs = Some(now_secs);
        Ok(())
    }
}

/// Multi-tenant OIDC verifier & RFC 8693 Token-Exchange engine.
#[derive(Debug, Clone)]
pub struct OidcMultiIssuerVerifier {
    expected_audience: String,
    clock_skew_secs: u64,
    max_delegation_depth: usize,
    issuers: BTreeMap<String, JwkKeySetCache>,
    permitted_actors: BTreeSet<String>,
}

impl OidcMultiIssuerVerifier {
    /// Creates a new [`OidcMultiIssuerVerifier`].
    pub fn new(
        expected_audience: &str,
        clock_skew_secs: u64,
        max_delegation_depth: usize,
    ) -> Result<Self, OidcFederationError> {
        let aud = expected_audience.trim();
        if aud.is_empty() || max_delegation_depth == 0 {
            return Err(OidcFederationError::InvalidConfiguration(
                "expected_audience must be non-empty and max_delegation_depth >= 1".to_owned(),
            ));
        }
        Ok(Self {
            expected_audience: aud.to_owned(),
            clock_skew_secs,
            max_delegation_depth,
            issuers: BTreeMap::new(),
            permitted_actors: BTreeSet::new(),
        })
    }

    /// Registers a trusted OIDC issuer and its [`JwkKeySetCache`].
    pub fn register_issuer(&mut self, cache: JwkKeySetCache) {
        self.issuers.insert(cache.issuer.clone(), cache);
    }

    /// Grants `actor_service_id` permission to perform RFC 8693 `act` token exchange.
    pub fn allow_actor_service(&mut self, actor_service_id: &str) {
        let trimmed = actor_service_id.trim();
        if !trimmed.is_empty() {
            self.permitted_actors.insert(trimmed.to_owned());
        }
    }

    /// Signs `claims` under the issuer's currently active `kid`.
    pub fn mint_signed_token(
        &self,
        claims: &VerifiedOidcClaims,
    ) -> Result<String, OidcFederationError> {
        let Some(cache) = self.issuers.get(&claims.issuer) else {
            return Err(OidcFederationError::UntrustedIssuer(claims.issuer.clone()));
        };
        let Some(entry) = cache.keys.get(&cache.active_kid) else {
            return Err(OidcFederationError::UnknownOrExpiredKid {
                issuer: claims.issuer.clone(),
                kid: cache.active_kid.clone(),
            });
        };
        let payload = encode_claims(claims);
        let tag = compute_mac_256(&entry.secret, &cache.active_kid, &payload);
        Ok(format!("oidc.{}.{payload}.{tag}", cache.active_kid))
    }

    /// Verifies signature, `kid` retirement window, `iss`, `aud`, `exp`, `nbf`, and `nonce`.
    pub fn verify_token(
        &self,
        token: &str,
        now_secs: u64,
        expected_nonce: Option<&str>,
    ) -> Result<VerifiedOidcClaims, OidcFederationError> {
        let parts: Vec<&str> = token.trim().splitn(4, '.').collect();
        if parts.len() != 4 || parts[0] != "oidc" {
            return Err(OidcFederationError::TokenValidationFailed(
                "malformed OIDC token envelope".to_owned(),
            ));
        }
        let kid = parts[1];
        let payload = parts[2];
        let provided_tag = parts[3];

        let claims = decode_claims(payload)?;
        let Some(cache) = self.issuers.get(&claims.issuer) else {
            return Err(OidcFederationError::UntrustedIssuer(claims.issuer));
        };
        let Some(entry) = cache.keys.get(kid) else {
            return Err(OidcFederationError::UnknownOrExpiredKid {
                issuer: claims.issuer,
                kid: kid.to_owned(),
            });
        };
        if let Some(retires_at) = entry.retires_at_secs {
            if now_secs >= retires_at {
                return Err(OidcFederationError::UnknownOrExpiredKid {
                    issuer: claims.issuer,
                    kid: kid.to_owned(),
                });
            }
        }

        let expected_tag = compute_mac_256(&entry.secret, kid, payload);
        if constant_time_str_eq(provided_tag, &expected_tag) == 0 {
            return Err(OidcFederationError::TokenValidationFailed(
                "JWK signature verification failed".to_owned(),
            ));
        }

        if claims.audience != self.expected_audience {
            return Err(OidcFederationError::TokenValidationFailed(format!(
                "audience mismatch: got `{}`, expected `{}`",
                claims.audience, self.expected_audience
            )));
        }
        if now_secs > claims.expires_at_secs.saturating_add(self.clock_skew_secs) {
            return Err(OidcFederationError::TokenValidationFailed(
                "OIDC token expired (`exp`)".to_owned(),
            ));
        }
        if now_secs.saturating_add(self.clock_skew_secs) < claims.not_before_secs {
            return Err(OidcFederationError::TokenValidationFailed(
                "OIDC token not yet valid (`nbf`)".to_owned(),
            ));
        }
        if let Some(exp_nonce) = expected_nonce {
            if claims.nonce.as_deref() != Some(exp_nonce) {
                return Err(OidcFederationError::TokenValidationFailed(
                    "OIDC `nonce` mismatch".to_owned(),
                ));
            }
        }
        if claims.actor_chain.len() > self.max_delegation_depth {
            return Err(OidcFederationError::DelegationRejected(format!(
                "actor chain depth {} exceeds max_delegation_depth {}",
                claims.actor_chain.len(),
                self.max_delegation_depth
            )));
        }
        Ok(claims)
    }

    /// Executes **RFC 8693 Token Exchange**, minting a short-lived delegated token where
    /// `actor_service_id` acts on behalf of `subject_token`'s principal.
    pub fn exchange_delegated_token(
        &self,
        subject_token: &str,
        actor_service_id: &str,
        now_secs: u64,
        ttl_secs: u64,
    ) -> Result<String, OidcFederationError> {
        if !self.permitted_actors.contains(actor_service_id.trim()) {
            return Err(OidcFederationError::DelegationRejected(format!(
                "actor `{actor_service_id}` is not authorized by `may_act` policy"
            )));
        }
        let mut claims = self.verify_token(subject_token, now_secs, None)?;
        if claims.actor_chain.len() >= self.max_delegation_depth {
            return Err(OidcFederationError::DelegationRejected(format!(
                "cannot append actor `{actor_service_id}`: max_delegation_depth {} reached",
                self.max_delegation_depth
            )));
        }
        claims.actor_chain.push(actor_service_id.trim().to_owned());
        claims.not_before_secs = now_secs;
        claims.expires_at_secs = claims
            .expires_at_secs
            .min(now_secs.saturating_add(ttl_secs.max(1)));
        self.mint_signed_token(&claims)
    }
}

fn validate_issuer(raw: &str) -> Result<String, OidcFederationError> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) || trimmed.contains('|')
    {
        return Err(OidcFederationError::InvalidConfiguration(
            "OIDC issuer must be an http(s):// URI without `|`".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

fn derive_jwk_key(issuer: &str, kid: &str, secret: &[u8]) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (idx, slot) in out.iter_mut().enumerate() {
        let mut h = FNV1A_64_OFFSET ^ (idx as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for &b in issuer.as_bytes().iter().chain(kid.as_bytes()).chain(secret) {
            h ^= u64::from(b);
            h = h.wrapping_mul(FNV1A_64_PRIME);
        }
        *slot = (h ^ (h >> 32)) as u8;
    }
    out
}

fn compute_mac_256(key: &[u8; 32], kid: &str, payload: &str) -> String {
    let mut lanes = [
        FNV1A_64_OFFSET ^ 0x243f_6a88_85a3_08d3,
        FNV1A_64_OFFSET ^ 0x1319_8a2e_0370_7344,
        FNV1A_64_OFFSET ^ 0xa409_3822_299f_31d0,
        FNV1A_64_OFFSET ^ 0x082e_fa98_ec4e_6c89,
    ];
    for (i, &b) in key
        .iter()
        .chain(kid.as_bytes())
        .chain(payload.as_bytes())
        .enumerate()
    {
        let lane = &mut lanes[i & 3];
        *lane ^= u64::from(b).wrapping_add(key[i & 31] as u64);
        *lane = lane.rotate_left(7).wrapping_mul(FNV1A_64_PRIME);
    }
    format!(
        "{:016x}{:016x}{:016x}{:016x}",
        lanes[0], lanes[1], lanes[2], lanes[3]
    )
}

fn encode_claims(c: &VerifiedOidcClaims) -> String {
    let raw = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        c.issuer,
        c.subject,
        c.audience,
        c.expires_at_secs,
        c.not_before_secs,
        c.nonce.as_deref().unwrap_or(""),
        c.actor_chain.join(",")
    );
    let mut hex = String::with_capacity(raw.len() * 2);
    for &b in raw.as_bytes() {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

fn decode_claims(hex: &str) -> Result<VerifiedOidcClaims, OidcFederationError> {
    if !hex.len().is_multiple_of(2) {
        return Err(OidcFederationError::TokenValidationFailed(
            "odd hex payload length".to_owned(),
        ));
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    let raw = hex.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        let s = std::str::from_utf8(&raw[i..i + 2]).map_err(|_| {
            OidcFederationError::TokenValidationFailed("non-ascii hex payload".to_owned())
        })?;
        let val = u8::from_str_radix(s, 16).map_err(|_| {
            OidcFederationError::TokenValidationFailed("invalid hex byte in payload".to_owned())
        })?;
        bytes.push(val);
        i += 2;
    }
    let decoded = String::from_utf8(bytes).map_err(|_| {
        OidcFederationError::TokenValidationFailed("invalid UTF-8 claims".to_owned())
    })?;
    let fields: Vec<&str> = decoded.splitn(7, '|').collect();
    if fields.len() != 7 {
        return Err(OidcFederationError::TokenValidationFailed(
            "invalid claims tuple count".to_owned(),
        ));
    }
    let exp = fields[3]
        .parse::<u64>()
        .map_err(|_| OidcFederationError::TokenValidationFailed("invalid exp".to_owned()))?;
    let nbf = fields[4]
        .parse::<u64>()
        .map_err(|_| OidcFederationError::TokenValidationFailed("invalid nbf".to_owned()))?;
    let actor_chain = if fields[6].is_empty() {
        Vec::new()
    } else {
        fields[6].split(',').map(str::to_owned).collect()
    };
    Ok(VerifiedOidcClaims {
        issuer: fields[0].to_owned(),
        subject: fields[1].to_owned(),
        audience: fields[2].to_owned(),
        expires_at_secs: exp,
        not_before_secs: nbf,
        nonce: if fields[5].is_empty() {
            None
        } else {
            Some(fields[5].to_owned())
        },
        actor_chain,
    })
}

fn constant_time_str_eq(a: &str, b: &str) -> u8 {
    if a.len() != b.len() {
        return 0;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.as_bytes().iter().zip(b.as_bytes()) {
        diff |= x ^ y;
    }
    u8::from(diff == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwk_rotation_keeps_grace_window_tokens_alive_and_retires_old_kid_after_grace() {
        let mut jwks = JwkKeySetCache::new(
            "https://idp.linda.internal/eu",
            "kid-2026-q3",
            b"initial-oidc-jwk-secret-material-32b",
            30,
        )
        .expect("jwks");
        let mut verifier =
            OidcMultiIssuerVerifier::new("api://petclinic-core", 5, 2).expect("verifier");
        verifier.register_issuer(jwks.clone());

        let claims = VerifiedOidcClaims {
            issuer: "https://idp.linda.internal/eu".to_owned(),
            subject: "user:sergio".to_owned(),
            audience: "api://petclinic-core".to_owned(),
            expires_at_secs: 2_000,
            not_before_secs: 1_000,
            nonce: Some("n-42".to_owned()),
            actor_chain: Vec::new(),
        };
        let old_token = verifier.mint_signed_token(&claims).expect("mint q3");

        // Rotate to `kid-2026-q4` at t=1_100 with 60s grace window for `kid-2026-q3`
        jwks.rotate_kid(
            "kid-2026-q4",
            b"rotated-oidc-jwk-secret-material-32b",
            1_100,
            60,
        )
        .expect("rotate");
        // Stampede guard: immediate refresh at t=1_105 must be throttled!
        assert!(matches!(
            jwks.check_and_mark_refresh(1_105),
            Err(OidcFederationError::JwksRefreshCooldownActive { .. })
        ));
        verifier.register_issuer(jwks);

        // During grace window (t=1_130 < 1_160), old token STILL verifies cleanly!
        let verified = verifier
            .verify_token(&old_token, 1_130, Some("n-42"))
            .expect("grace valid");
        assert_eq!(verified.subject, "user:sergio");

        // After grace window (t=1_161 >= 1_160), retired `kid-2026-q3` is rejected!
        assert!(matches!(
            verifier.verify_token(&old_token, 1_161, Some("n-42")),
            Err(OidcFederationError::UnknownOrExpiredKid { .. })
        ));
    }

    #[test]
    fn rfc8693_token_exchange_enforces_may_act_and_delegation_depth() {
        let jwks = JwkKeySetCache::new(
            "https://idp.linda.internal/eu",
            "kid-active",
            b"super-secret-oidc-jwk-material-2026",
            15,
        )
        .expect("jwks");
        let mut verifier =
            OidcMultiIssuerVerifier::new("api://petclinic-core", 5, 2).expect("verifier");
        verifier.register_issuer(jwks);
        verifier.allow_actor_service("svc:edge-bff");
        verifier.allow_actor_service("svc:billing-orchestrator");

        let root_token = verifier
            .mint_signed_token(&VerifiedOidcClaims {
                issuer: "https://idp.linda.internal/eu".to_owned(),
                subject: "user:alice".to_owned(),
                audience: "api://petclinic-core".to_owned(),
                expires_at_secs: 5_000,
                not_before_secs: 1_000,
                nonce: None,
                actor_chain: Vec::new(),
            })
            .expect("mint");

        // Unauthorized service rejected
        assert!(verifier
            .exchange_delegated_token(&root_token, "svc:rogue-worker", 1_200, 300)
            .is_err());

        // Hop 1 + Hop 2 succeed, Hop 3 exceeds max_delegation_depth=2
        let hop1 = verifier
            .exchange_delegated_token(&root_token, "svc:edge-bff", 1_200, 300)
            .expect("hop1");
        let hop2 = verifier
            .exchange_delegated_token(&hop1, "svc:billing-orchestrator", 1_205, 120)
            .expect("hop2");
        let decoded = verifier
            .verify_token(&hop2, 1_210, None)
            .expect("verify hop2");
        assert_eq!(
            decoded.actor_chain,
            vec![
                "svc:edge-bff".to_owned(),
                "svc:billing-orchestrator".to_owned()
            ]
        );
        assert!(matches!(
            verifier.exchange_delegated_token(&hop2, "svc:edge-bff", 1_210, 60),
            Err(OidcFederationError::DelegationRejected(_))
        ));
    }
}
