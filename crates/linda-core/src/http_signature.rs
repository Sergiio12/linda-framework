//! Pure-`std` RFC 9421 HTTP Message Signatures & RFC 9530 `Content-Digest`
//! (`linda_core::http_signature`).
//!
//! Protects Open Banking (FAPI 2.0 / PSD3), B2B gateways, and Zero-Trust
//! service-to-service HTTP calls against verb/URI/header/body tampering:
//! - Computes and verifies RFC 9530 `Content-Digest: sha-256=:<base64>:` structured byte sequences.
//! - Builds canonical RFC 9421 §2.5 `@signature-params` signature bases covering
//!   `("@method" "@path" "content-digest")` plus optional custom headers (such as `"x-tenant-id"`).
//! - Signs and verifies `Signature-Input` + `Signature` (`sig1=:<base64>:`) with `hmac-sha256`,
//!   key rotation (`keyid`), and bounded clock-skew enforcement.

use crate::architecture::DomainError;
use crate::security_policy::constant_time_eq;
use crate::webhook::{hmac_sha256, sha256};
use std::collections::BTreeMap;
use std::fmt;

/// Minimum `hmac-sha256` shared key length (`32` bytes = `256` bits).
pub const MIN_RFC9421_SECRET_BYTES: usize = 32;

/// Default maximum clock skew for RFC 9421 `created` timestamps (`300` seconds).
pub const DEFAULT_RFC9421_MAX_SKEW_SECS: u64 = 300;

const STD_B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes `input` using RFC 4648 §4 standard Base64 with `=` padding (required by RFC 8941 / RFC 9421 `:...:` byte sequences).
#[must_use]
pub fn base64_std_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= input.len() {
        let n =
            (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8) | u32::from(input[i + 2]);
        out.push(STD_B64_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(STD_B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(STD_B64_ALPHABET[((n >> 6) & 0x3f) as usize] as char);
        out.push(STD_B64_ALPHABET[(n & 0x3f) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = u32::from(input[i]) << 16;
        out.push(STD_B64_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(STD_B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push_str("==");
    } else if rem == 2 {
        let n = (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8);
        out.push(STD_B64_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(STD_B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(STD_B64_ALPHABET[((n >> 6) & 0x3f) as usize] as char);
        out.push('=');
    }
    out
}

/// Computes an RFC 9530 `Content-Digest` header value (`sha-256=:<base64>:`).
#[must_use]
pub fn compute_content_digest_sha256(body: &[u8]) -> String {
    let digest = sha256(body);
    format!("sha-256=:{}:", base64_std_encode(&digest))
}

/// Verifies an incoming RFC 9530 `Content-Digest` header against `body` in constant time.
pub fn verify_content_digest_sha256(header_value: &str, body: &[u8]) -> Result<(), DomainError> {
    let expected = compute_content_digest_sha256(body);
    if !constant_time_eq(header_value.trim().as_bytes(), expected.as_bytes()) {
        return Err(DomainError::unauthorized(
            "RFC 9530 `Content-Digest` header does not match HTTP payload SHA-256",
        ));
    }
    Ok(())
}

/// Generated RFC 9421 + RFC 9530 outbound HTTP headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedHttpMessageHeaders {
    /// `Content-Digest: sha-256=:<base64>:`
    pub content_digest: String,
    /// `Signature-Input: sig1=("@method" "@path" "content-digest" ...);created=...;keyid="...";alg="hmac-sha256"`
    pub signature_input: String,
    /// `Signature: sig1=:<base64>:`
    pub signature: String,
}

/// RFC 9421 `hmac-sha256` signer and multi-key (`keyid`) verifier.
#[derive(Clone)]
pub struct HttpMessageSigner {
    active_key_id: String,
    keys: BTreeMap<String, Vec<u8>>,
    max_skew_secs: u64,
}

impl fmt::Debug for HttpMessageSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpMessageSigner")
            .field("active_key_id", &self.active_key_id)
            .field("key_count", &self.keys.len())
            .field("max_skew_secs", &self.max_skew_secs)
            .finish()
    }
}

impl HttpMessageSigner {
    /// Creates an RFC 9421 signer/verifier with primary `(key_id, secret)`.
    pub fn new(key_id: impl Into<String>, secret: impl AsRef<[u8]>) -> Result<Self, DomainError> {
        let key_id = key_id.into();
        if key_id.trim().is_empty() || key_id.contains('"') || key_id.len() > 64 {
            return Err(DomainError::validation(
                "http_sig.key_id.invalid",
                "RFC 9421 `keyid` must be 1..=64 ASCII chars without double quotes",
            ));
        }
        let secret_bytes = secret.as_ref().to_vec();
        if secret_bytes.len() < MIN_RFC9421_SECRET_BYTES {
            return Err(DomainError::validation(
                "http_sig.secret.too_short",
                format!(
                    "RFC 9421 `hmac-sha256` secret must be at least {MIN_RFC9421_SECRET_BYTES} bytes"
                ),
            ));
        }
        let mut keys = BTreeMap::new();
        keys.insert(key_id.clone(), secret_bytes);
        Ok(Self {
            active_key_id: key_id,
            keys,
            max_skew_secs: DEFAULT_RFC9421_MAX_SKEW_SECS,
        })
    }

    /// Registers an additional retiring/secondary verification key for zero-downtime key rotation.
    pub fn with_verification_key(
        mut self,
        key_id: impl Into<String>,
        secret: impl AsRef<[u8]>,
    ) -> Result<Self, DomainError> {
        let key_id = key_id.into();
        let secret_bytes = secret.as_ref().to_vec();
        if key_id.trim().is_empty() || secret_bytes.len() < MIN_RFC9421_SECRET_BYTES {
            return Err(DomainError::validation(
                "http_sig.secondary_key.invalid",
                "Invalid secondary RFC 9421 keyid or secret length",
            ));
        }
        self.keys.insert(key_id, secret_bytes);
        Ok(self)
    }

    /// Overrides the maximum allowed `created` timestamp skew in seconds.
    #[must_use]
    pub const fn with_max_skew_secs(mut self, max_skew_secs: u64) -> Self {
        self.max_skew_secs = max_skew_secs;
        self
    }

    /// Signs `(method, path, extra_headers, body)` at `created_secs` per RFC 9421 §2.5.
    pub fn sign_request(
        &self,
        method: &str,
        path: &str,
        extra_headers: &[(&str, &str)],
        body: &[u8],
        created_secs: u64,
    ) -> SignedHttpMessageHeaders {
        let content_digest = compute_content_digest_sha256(body);
        let mut components = vec![
            ("@method".to_owned(), method.trim().to_ascii_uppercase()),
            ("@path".to_owned(), path.trim().to_owned()),
            ("content-digest".to_owned(), content_digest.clone()),
        ];
        for &(k, v) in extra_headers {
            components.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
        }

        let covered_list: String = components
            .iter()
            .map(|(k, _)| format!("\"{k}\""))
            .collect::<Vec<_>>()
            .join(" ");
        let sig_params = format!(
            "({covered_list});created={created_secs};keyid=\"{}\";alg=\"hmac-sha256\"",
            self.active_key_id
        );
        let sig_base = build_signature_base(&components, &sig_params);
        let secret = self
            .keys
            .get(&self.active_key_id)
            .map_or(&[][..], Vec::as_slice);
        let mac = hmac_sha256(secret, sig_base.as_bytes());
        let b64_sig = base64_std_encode(&mac);

        SignedHttpMessageHeaders {
            content_digest,
            signature_input: format!("sig1={sig_params}"),
            signature: format!("sig1=:{b64_sig}:"),
        }
    }

    /// Verifies RFC 9530 `Content-Digest` + RFC 9421 `Signature-Input` & `Signature` at `now_secs`,
    /// returning the authenticated `keyid` on success.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_request(
        &self,
        method: &str,
        path: &str,
        headers_lower: &BTreeMap<String, String>,
        content_digest_hdr: &str,
        signature_input_hdr: &str,
        signature_hdr: &str,
        body: &[u8],
        now_secs: u64,
    ) -> Result<String, DomainError> {
        verify_content_digest_sha256(content_digest_hdr, body)?;

        let (label, sig_params) = signature_input_hdr
            .trim()
            .split_once('=')
            .ok_or_else(|| DomainError::unauthorized("Malformed RFC 9421 `Signature-Input`"))?;
        let expected_sig_prefix = format!("{label}=:");
        let provided_b64 = signature_hdr
            .trim()
            .strip_prefix(&expected_sig_prefix)
            .and_then(|s| s.strip_suffix(':'))
            .ok_or_else(|| {
                DomainError::unauthorized("Malformed RFC 9421 `Signature` byte sequence")
            })?;

        let (covered_raw, params_tail) = sig_params
            .strip_prefix('(')
            .and_then(|s| s.split_once(')'))
            .ok_or_else(|| {
                DomainError::unauthorized("Missing covered component list in `Signature-Input`")
            })?;

        let mut created_secs: Option<u64> = None;
        let mut key_id: Option<String> = None;
        let mut alg_ok = false;

        for part in params_tail.split(';').filter(|p| !p.is_empty()) {
            if let Some(val) = part.strip_prefix("created=") {
                created_secs = val.parse::<u64>().ok();
            } else if let Some(val) = part.strip_prefix("keyid=") {
                key_id = Some(val.trim_matches('"').to_owned());
            } else if let Some(val) = part.strip_prefix("alg=") {
                alg_ok = val.trim_matches('"').eq_ignore_ascii_case("hmac-sha256");
            }
        }

        if !alg_ok {
            return Err(DomainError::unauthorized(
                "Unsupported or missing RFC 9421 `alg` (expected `hmac-sha256`)",
            ));
        }
        let created = created_secs
            .ok_or_else(|| DomainError::unauthorized("Missing RFC 9421 `created` parameter"))?;
        if created.abs_diff(now_secs) > self.max_skew_secs {
            return Err(DomainError::unauthorized(
                "RFC 9421 HTTP signature `created` timestamp outside allowed clock-skew window",
            ));
        }
        let kid = key_id
            .ok_or_else(|| DomainError::unauthorized("Missing RFC 9421 `keyid` parameter"))?;
        let secret = self
            .keys
            .get(&kid)
            .ok_or_else(|| DomainError::unauthorized("Unknown RFC 9421 `keyid`"))?;

        let mut components = Vec::new();
        for token in covered_raw.split_whitespace() {
            let comp_name = token.trim_matches('"');
            let comp_val = match comp_name {
                "@method" => method.trim().to_ascii_uppercase(),
                "@path" => path.trim().to_owned(),
                "content-digest" => content_digest_hdr.trim().to_owned(),
                other => headers_lower.get(other).cloned().ok_or_else(|| {
                    DomainError::unauthorized(format!(
                        "Missing covered HTTP header `{other}` required by `Signature-Input`"
                    ))
                })?,
            };
            components.push((comp_name.to_owned(), comp_val));
        }
        // Require minimum `@method`, `@path`, and `content-digest` coverage against replay/verb tampering
        let has_method = components.iter().any(|(k, _)| k == "@method");
        let has_path = components.iter().any(|(k, _)| k == "@path");
        let has_digest = components.iter().any(|(k, _)| k == "content-digest");
        if !(has_method && has_path && has_digest) {
            return Err(DomainError::unauthorized(
                "RFC 9421 policy requires `@method`, `@path`, and `content-digest` in covered components",
            ));
        }

        let sig_base = build_signature_base(&components, sig_params);
        let expected_b64 = base64_std_encode(&hmac_sha256(secret, sig_base.as_bytes()));
        if !constant_time_eq(provided_b64.as_bytes(), expected_b64.as_bytes()) {
            return Err(DomainError::unauthorized(
                "RFC 9421 HTTP message signature verification failed",
            ));
        }
        Ok(kid)
    }
}

fn build_signature_base(components: &[(String, String)], sig_params: &str) -> String {
    let mut base = String::new();
    for (name, val) in components {
        base.push('"');
        base.push_str(name);
        base.push_str("\": ");
        base.push_str(val);
        base.push('\n');
    }
    base.push_str("\"@signature-params\": ");
    base.push_str(sig_params);
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_and_verifies_rfc9421_request_and_blocks_method_path_or_body_tampering() {
        let signer = HttpMessageSigner::new(
            "bank-partner-2026-q4",
            b"0123456789abcdef0123456789abcdef_secret_key",
        )
        .unwrap();
        let body = br#"{"amount_cents":125000,"currency":"EUR"}"#;
        let signed = signer.sign_request(
            "POST",
            "/api/v1/payments",
            &[("x-tenant-id", "iberbank")],
            body,
            1_760_000_100,
        );
        assert!(signed.content_digest.starts_with("sha-256=:"));
        assert!(signed
            .signature_input
            .contains("keyid=\"bank-partner-2026-q4\""));

        let mut hdrs = BTreeMap::new();
        hdrs.insert("x-tenant-id".to_owned(), "iberbank".to_owned());

        let verified_kid = signer
            .verify_request(
                "POST",
                "/api/v1/payments",
                &hdrs,
                &signed.content_digest,
                &signed.signature_input,
                &signed.signature,
                body,
                1_760_000_120,
            )
            .expect("valid RFC 9421 signature");
        assert_eq!(verified_kid, "bank-partner-2026-q4");

        // Verb tampering (`PUT` instead of `POST`) must fail:
        assert!(signer
            .verify_request(
                "PUT",
                "/api/v1/payments",
                &hdrs,
                &signed.content_digest,
                &signed.signature_input,
                &signed.signature,
                body,
                1_760_000_120,
            )
            .is_err());

        // Body tampering must fail via RFC 9530 Content-Digest:
        assert!(signer
            .verify_request(
                "POST",
                "/api/v1/payments",
                &hdrs,
                &signed.content_digest,
                &signed.signature_input,
                &signed.signature,
                br#"{"amount_cents":9999999,"currency":"EUR"}"#,
                1_760_000_120,
            )
            .is_err());
    }

    #[test]
    fn enforces_clock_skew_and_supports_secondary_key_rotation() {
        let old_key = b"old_partner_signing_key_32_bytes_minimum!";
        let new_key = b"new_partner_signing_key_32_bytes_minimum!";

        let old_signer = HttpMessageSigner::new("k-2026-09", old_key).unwrap();
        let verifier = HttpMessageSigner::new("k-2026-10", new_key)
            .unwrap()
            .with_verification_key("k-2026-09", old_key)
            .unwrap()
            .with_max_skew_secs(60);

        let signed = old_signer.sign_request("GET", "/api/v1/accounts", &[], b"", 1_000);
        let hdrs = BTreeMap::new();
        assert_eq!(
            verifier
                .verify_request(
                    "GET",
                    "/api/v1/accounts",
                    &hdrs,
                    &signed.content_digest,
                    &signed.signature_input,
                    &signed.signature,
                    b"",
                    1_045,
                )
                .unwrap(),
            "k-2026-09"
        );
        // Replay past 60s skew window fails:
        assert!(verifier
            .verify_request(
                "GET",
                "/api/v1/accounts",
                &hdrs,
                &signed.content_digest,
                &signed.signature_input,
                &signed.signature,
                b"",
                1_090,
            )
            .is_err());
    }
}
