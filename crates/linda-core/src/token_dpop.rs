//! RFC 9449 OAuth 2.0 Demonstrating Proof-of-Possession (`DPoP`) Sender-Constrained Tokens
//! & Anti-Replay Guard (`token_dpop`).
//!
//! Protects API access tokens against replay, exfiltration, and MitM proxy leakage by verifying:
//! - Exact HTTP method (`htm`) and query/fragment-stripped target URI (`htu`, RFC 9449 §4.2).
//! - Constant-time `ath` (`BASE64URL(SHA-256(access_token_ascii))`) token binding.
//! - Constant-time `cnf.jkt` (RFC 7638 JWK SHA-256 thumbprint) sender public-key binding.
//! - Fresh `iat` window (`±max_clock_skew_secs`) and bounded FIFO `jti` anti-replay set.

use crate::architecture::DomainError;
use crate::webhook::sha256;
use std::collections::{BTreeSet, VecDeque};
use std::sync::Mutex;

const B64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode_nopad(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() * 4).div_ceil(3));
    let mut chunks = bytes.chunks_exact(3);
    for chunk in &mut chunks {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(B64URL_ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(B64URL_ALPHABET[((n >> 12) & 63) as usize] as char);
        out.push(B64URL_ALPHABET[((n >> 6) & 63) as usize] as char);
        out.push(B64URL_ALPHABET[(n & 63) as usize] as char);
    }
    let rem = chunks.remainder();
    if rem.len() == 1 {
        let n = u32::from(rem[0]) << 16;
        out.push(B64URL_ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(B64URL_ALPHABET[((n >> 12) & 63) as usize] as char);
    } else if rem.len() == 2 {
        let n = (u32::from(rem[0]) << 16) | (u32::from(rem[1]) << 8);
        out.push(B64URL_ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(B64URL_ALPHABET[((n >> 12) & 63) as usize] as char);
        out.push(B64URL_ALPHABET[((n >> 6) & 63) as usize] as char);
    }
    out
}

fn constant_time_eq_str(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let mut diff = ab.len() ^ bb.len();
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= usize::from(x ^ y);
    }
    diff == 0
}

/// Parsed RFC 9449 `DPoP` proof claims presented with a sender-constrained HTTP request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DpopProofClaims {
    /// Unique proof identifier (`jti`, non-empty, max 128 ASCII chars).
    pub jti: String,
    /// HTTP method (`htm`, e.g. `"POST"`).
    pub htm: String,
    /// Target HTTP URI (`htu`, e.g. `"https://api.linda.internal/api/v1/orders"`).
    pub htu: String,
    /// Issued-at UNIX timestamp in seconds (`iat`).
    pub iat_secs: u64,
    /// Optional Base64URL-encoded SHA-256 hash of the bound access token (`ath`).
    pub ath: Option<String>,
    /// RFC 7638 SHA-256 thumbprint of the presenter's public JWK (`jkt`).
    pub jkt_thumbprint: String,
}

/// Expected request context against which a `DPoP` proof is verified.
#[derive(Clone, Copy, Debug)]
pub struct DpopRequestExpectation<'a> {
    pub method: &'a str,
    pub uri: &'a str,
    pub access_token: Option<&'a str>,
    pub expected_jkt: Option<&'a str>,
    pub now_secs: u64,
}

/// Validation policy for [`DpopVerifier`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DpopValidationPolicy {
    /// Allowed clock skew around `now_secs` (`1..=900` seconds).
    pub max_clock_skew_secs: u64,
    /// Bounded `jti` anti-replay window capacity (`64..=1_000_000`).
    pub replay_cache_capacity: usize,
}

impl Default for DpopValidationPolicy {
    fn default() -> Self {
        Self {
            max_clock_skew_secs: 60,
            replay_cache_capacity: 16_384,
        }
    }
}

#[derive(Default, Debug)]
struct ReplayWindow {
    order: VecDeque<String>,
    seen: BTreeSet<String>,
}

/// Thread-safe RFC 9449 `DPoP` proof verifier and `jti` replay detector.
#[derive(Debug)]
pub struct DpopVerifier {
    policy: DpopValidationPolicy,
    replay: Mutex<ReplayWindow>,
}

impl DpopVerifier {
    /// Creates a new [`DpopVerifier`] after validating policy bounds.
    pub fn new(policy: DpopValidationPolicy) -> Result<Self, DomainError> {
        if !(1..=900).contains(&policy.max_clock_skew_secs) {
            return Err(DomainError::validation(
                "invalid_dpop_clock_skew",
                "max_clock_skew_secs must be in 1..=900 seconds",
            ));
        }
        if !(64..=1_000_000).contains(&policy.replay_cache_capacity) {
            return Err(DomainError::validation(
                "invalid_dpop_replay_capacity",
                "replay_cache_capacity must be in 64..=1_000_000",
            ));
        }
        Ok(Self {
            policy,
            replay: Mutex::new(ReplayWindow::default()),
        })
    }

    /// Active validation policy.
    #[must_use]
    pub const fn policy(&self) -> DpopValidationPolicy {
        self.policy
    }

    /// Computes RFC 9449 `ath` (`BASE64URL_NOPAD(SHA-256(ASCII(access_token)))`).
    #[must_use]
    pub fn compute_access_token_hash(access_token: &str) -> String {
        let digest = sha256(access_token.as_bytes());
        base64url_encode_nopad(&digest)
    }

    /// Normalizes an HTTP target URI per RFC 9449 §4.2 (lowercases scheme/host, strips `?query`
    /// and `#fragment`).
    pub fn normalize_htu(raw_uri: &str) -> Result<String, DomainError> {
        let trimmed = raw_uri.trim();
        let without_frag = trimmed.split('#').next().unwrap_or("");
        let without_query = without_frag.split('?').next().unwrap_or("");
        let Some((scheme, rest)) = without_query.split_once("://") else {
            return Err(DomainError::validation(
                "invalid_dpop_htu",
                "DPoP htu must include explicit http:// or https:// scheme",
            ));
        };
        let scheme_lc = scheme.to_ascii_lowercase();
        if scheme_lc != "https" && scheme_lc != "http" {
            return Err(DomainError::validation(
                "invalid_dpop_htu_scheme",
                "DPoP htu scheme must be http or https",
            ));
        }
        let (authority, path) = match rest.find('/') {
            Some(slash) => (&rest[..slash], &rest[slash..]),
            None => (rest, "/"),
        };
        if authority.is_empty() || authority.chars().any(char::is_whitespace) {
            return Err(DomainError::validation(
                "invalid_dpop_htu_authority",
                "DPoP htu authority must be non-empty without whitespace",
            ));
        }
        Ok(format!(
            "{scheme_lc}://{}{path}",
            authority.to_ascii_lowercase()
        ))
    }

    /// Verifies a `DPoP` proof against [`DpopRequestExpectation`].
    pub fn verify_expectation(
        &self,
        proof: &DpopProofClaims,
        expectation: DpopRequestExpectation<'_>,
    ) -> Result<(), DomainError> {
        let jti = proof.jti.trim();
        if jti.is_empty() || jti.len() > 128 || !jti.is_ascii() {
            return Err(DomainError::unauthorized(
                "DPoP jti claim must be 1..=128 ASCII characters",
            ));
        }
        if proof.jkt_thumbprint.trim().is_empty() {
            return Err(DomainError::unauthorized(
                "DPoP proof is missing public JWK thumbprint (jkt)",
            ));
        }
        if !proof
            .htm
            .trim()
            .eq_ignore_ascii_case(expectation.method.trim())
        {
            return Err(DomainError::unauthorized(
                "DPoP htm claim does not match HTTP request method",
            ));
        }

        let norm_proof_htu = Self::normalize_htu(&proof.htu)?;
        let norm_req_htu = Self::normalize_htu(expectation.uri)?;
        if !constant_time_eq_str(&norm_proof_htu, &norm_req_htu) {
            return Err(DomainError::unauthorized(
                "DPoP htu claim does not match target HTTP URI",
            ));
        }

        let skew = expectation.now_secs.abs_diff(proof.iat_secs);
        if skew > self.policy.max_clock_skew_secs {
            return Err(DomainError::unauthorized(
                "DPoP iat timestamp is outside the permitted freshness window",
            ));
        }

        if let Some(token) = expectation.access_token {
            let expected_ath = Self::compute_access_token_hash(token);
            let Some(presented_ath) = proof.ath.as_deref() else {
                return Err(DomainError::unauthorized(
                    "DPoP ath claim is required when an access token is presented",
                ));
            };
            if !constant_time_eq_str(presented_ath, &expected_ath) {
                return Err(DomainError::unauthorized(
                    "DPoP ath hash does not match presented access token",
                ));
            }
        }

        if let Some(expected_jkt) = expectation.expected_jkt {
            if !constant_time_eq_str(proof.jkt_thumbprint.trim(), expected_jkt.trim()) {
                return Err(DomainError::unauthorized(
                    "DPoP JWK thumbprint does not match token cnf.jkt binding",
                ));
            }
        }

        // Anti-replay check & insertion under single lock
        let mut guard = self
            .replay
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !guard.seen.insert(jti.to_owned()) {
            return Err(DomainError::conflict(
                "dpop_jti_replayed",
                "DPoP proof jti has already been consumed within the replay window",
            ));
        }
        guard.order.push_back(jti.to_owned());
        while guard.order.len() > self.policy.replay_cache_capacity {
            if let Some(evicted) = guard.order.pop_front() {
                guard.seen.remove(&evicted);
            }
        }
        Ok(())
    }

    /// Convenience wrapper verifying a `DPoP` proof against method, URI, optional token/jkt, and `now_secs`.
    pub fn verify_proof(
        &self,
        proof: &DpopProofClaims,
        expected_method: &str,
        expected_uri: &str,
        access_token: Option<&str>,
        expected_jkt: Option<&str>,
        now_secs: u64,
    ) -> Result<(), DomainError> {
        self.verify_expectation(
            proof,
            DpopRequestExpectation {
                method: expected_method,
                uri: expected_uri,
                access_token,
                expected_jkt,
                now_secs,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpop_verifier_normalizes_htu_validates_ath_and_jkt_and_blocks_jti_replay() {
        let verifier = DpopVerifier::new(DpopValidationPolicy {
            max_clock_skew_secs: 60,
            replay_cache_capacity: 128,
        })
        .expect("valid dpop verifier");

        let token = "eyJhbGciOiJFUzI1NiJ9.access-payload.sig";
        let ath = DpopVerifier::compute_access_token_hash(token);
        let jkt = "0ZcOCORZNYy-DWpqq30jZyJGHTN0d2HglBV3uiguA4I";

        let proof = DpopProofClaims {
            jti: "dpop-nonce-0001".to_owned(),
            htm: "POST".to_owned(),
            htu: "https://API.Linda.Internal/api/v1/transfers".to_owned(),
            iat_secs: 1_730_000_000,
            ath: Some(ath),
            jkt_thumbprint: jkt.to_owned(),
        };

        // Incoming URL includes query & fragment which RFC 9449 §4.2 strips before matching `htu`
        verifier
            .verify_proof(
                &proof,
                "post",
                "https://api.linda.internal/api/v1/transfers?dry_run=false#frag",
                Some(token),
                Some(jkt),
                1_730_000_010,
            )
            .expect("first presentation succeeds");

        // Exact same `jti` replayed -> Conflict error!
        let replay_err = verifier
            .verify_proof(
                &proof,
                "POST",
                "https://api.linda.internal/api/v1/transfers",
                Some(token),
                Some(jkt),
                1_730_000_011,
            )
            .unwrap_err();
        assert_eq!(replay_err.code(), "dpop_jti_replayed");
    }

    #[test]
    fn dpop_verifier_rejects_method_mismatch_stale_iat_and_tampered_ath() {
        assert!(DpopVerifier::new(DpopValidationPolicy {
            max_clock_skew_secs: 0,
            replay_cache_capacity: 128,
        })
        .is_err());

        let verifier = DpopVerifier::new(DpopValidationPolicy::default()).unwrap();
        let base = DpopProofClaims {
            jti: "jti-fresh-1".to_owned(),
            htm: "DELETE".to_owned(),
            htu: "https://api.linda.internal/api/v1/orders/42".to_owned(),
            iat_secs: 1_730_000_000,
            ath: Some(DpopVerifier::compute_access_token_hash("tok-good")),
            jkt_thumbprint: "jkt-1234567890abcdef".to_owned(),
        };

        // Wrong HTTP method (`GET` vs `DELETE`)
        assert!(verifier
            .verify_proof(
                &base,
                "GET",
                "https://api.linda.internal/api/v1/orders/42",
                Some("tok-good"),
                None,
                1_730_000_000,
            )
            .is_err());

        // Stale `iat` outside ±60s window
        assert!(verifier
            .verify_proof(
                &base,
                "DELETE",
                "https://api.linda.internal/api/v1/orders/42",
                Some("tok-good"),
                None,
                1_730_000_500,
            )
            .is_err());

        // Stolen proof presented with a different access token (`ath` mismatch)
        assert!(verifier
            .verify_proof(
                &base,
                "DELETE",
                "https://api.linda.internal/api/v1/orders/42",
                Some("tok-attacker"),
                None,
                1_730_000_000,
            )
            .is_err());
    }
}
