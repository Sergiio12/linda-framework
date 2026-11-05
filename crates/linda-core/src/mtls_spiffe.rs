//! Zero-Trust mTLS Client Identity, SPIFFE SVID (`spiffe://`) & RFC 8705 Certificate-Bound
//! Token Verifier (`linda_core::mtls_spiffe`).
//!
//! Pure-`std` implementation for service-mesh and enterprise ingress mutual-TLS:
//! - **SPIFFE IDs** (`spiffe://<trust-domain>/<workload-path>`) validated against path
//!   traversal (`..`), uppercase domain spoofing, empty segments, and query/fragment injection.
//! - **Envoy / Reverse-Proxy `X-Forwarded-Client-Cert` (`XFCC`)** parser (`Hash=<sha256>;URI=spiffe://...`).
//! - **RFC 8705 OAuth 2.0 Mutual-TLS Client-Certificate-Bound Access Tokens (`x5t#S256`)**
//!   constant-time thumbprint binding preventing stolen Bearer JWT replay!

use crate::architecture::DomainError;

/// Validated SPIFFE Workload Identity (`spiffe://<trust-domain>/<workload-path>`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpiffeId {
    trust_domain: String,
    workload_path: String,
    full_uri: String,
}

impl SpiffeId {
    /// Parses and validates a canonical `spiffe://<trust-domain>/<workload-path>` URI.
    pub fn parse(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let trimmed = raw.as_ref().trim();
        let Some(rest) = trimmed.strip_prefix("spiffe://") else {
            return Err(DomainError::unauthorized(
                "Invalid SPIFFE ID: must start with `spiffe://`",
            ));
        };
        if trimmed.len() > 255 || rest.contains(['?', '#']) {
            return Err(DomainError::unauthorized(
                "Invalid SPIFFE ID: query, fragment, or length > 255 forbidden",
            ));
        }
        let Some((domain, path_rel)) = rest.split_once('/') else {
            return Err(DomainError::unauthorized(
                "Invalid SPIFFE ID: workload path is required after trust domain",
            ));
        };
        if !is_valid_trust_domain(domain) {
            return Err(DomainError::unauthorized(format!(
                "Invalid SPIFFE trust domain `{domain}` (must be lowercase [a-z0-9._-])"
            )));
        }
        if path_rel.is_empty() || path_rel.ends_with('/') {
            return Err(DomainError::unauthorized(
                "Invalid SPIFFE workload path: empty or trailing `/` forbidden",
            ));
        }
        for seg in path_rel.split('/') {
            if seg.is_empty()
                || seg == "."
                || seg == ".."
                || !seg
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            {
                return Err(DomainError::unauthorized(format!(
                    "Invalid SPIFFE workload path segment `{seg}`"
                )));
            }
        }
        let workload_path = format!("/{path_rel}");
        Ok(Self {
            trust_domain: domain.to_owned(),
            workload_path,
            full_uri: trimmed.to_owned(),
        })
    }

    /// Trust domain (`"prod.linda.internal"`).
    #[must_use]
    pub fn trust_domain(&self) -> &str {
        &self.trust_domain
    }

    /// Leading-slash workload path (`"/ns/payments/sa/checkout-api"`).
    #[must_use]
    pub fn workload_path(&self) -> &str {
        &self.workload_path
    }

    /// Canonical `spiffe://...` URI.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.full_uri
    }
}

/// Verified mTLS peer identity extracted from `X-Forwarded-Client-Cert` (`XFCC`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedMtlsPeer {
    pub spiffe_id: SpiffeId,
    pub cert_sha256_hex: String,
    pub x5t_s256_b64url: String,
}

/// Zero-Trust mTLS SPIFFE trust policy & RFC 8705 sender-constrained token verifier.
#[derive(Debug, Clone)]
pub struct MtlsTrustVerifier {
    trust_domain: String,
    allowed_workload_prefixes: Vec<String>,
    require_cert_bound_jwt: bool,
}

impl MtlsTrustVerifier {
    /// Creates a verifier pinned to `trust_domain` (`[a-z0-9._-]+`).
    pub fn new(
        trust_domain: impl Into<String>,
        allowed_workload_prefixes: Vec<String>,
        require_cert_bound_jwt: bool,
    ) -> Result<Self, DomainError> {
        let domain = trust_domain.into().trim().to_owned();
        if !is_valid_trust_domain(&domain) {
            return Err(DomainError::validation(
                "mtls.invalid_trust_domain",
                format!("Invalid SPIFFE `trust_domain` `{domain}`"),
            ));
        }
        let mut prefixes = Vec::with_capacity(allowed_workload_prefixes.len());
        for raw in allowed_workload_prefixes {
            let p = raw.trim().to_owned();
            if !p.is_empty() {
                if !p.starts_with('/') {
                    return Err(DomainError::validation(
                        "mtls.invalid_workload_prefix",
                        format!("Allowed SPIFFE workload prefix `{p}` must start with `/`"),
                    ));
                }
                prefixes.push(p);
            }
        }
        Ok(Self {
            trust_domain: domain,
            allowed_workload_prefixes: prefixes,
            require_cert_bound_jwt,
        })
    }

    /// Configured SPIFFE trust domain.
    #[must_use]
    pub fn trust_domain(&self) -> &str {
        &self.trust_domain
    }

    /// Whether RFC 8705 `cnf.x5t#S256` certificate-bound JWT verification is mandatory.
    #[must_use]
    pub const fn requires_cert_bound_jwt(&self) -> bool {
        self.require_cert_bound_jwt
    }

    /// Parses and verifies an Envoy/Proxy `X-Forwarded-Client-Cert` (`XFCC`) header
    /// (`By=...;Hash=<64hex>;URI=spiffe://...`) and optionally binds an RFC 8705
    /// `expected_x5t_s256` token thumbprint in constant time.
    pub fn verify_xfcc_header(
        &self,
        xfcc_raw: &str,
        expected_x5t_s256: Option<&str>,
    ) -> Result<VerifiedMtlsPeer, DomainError> {
        // Take the leaf client certificate element (first comma-separated hop if unquoted)
        let first_hop = xfcc_raw.split(',').next().unwrap_or("").trim();
        let mut hash_hex: Option<String> = None;
        let mut uri_raw: Option<String> = None;

        for part in first_hop.split(';') {
            let Some((k, v)) = part.trim().split_once('=') else {
                continue;
            };
            let clean_val = v.trim().trim_matches('"');
            if k.eq_ignore_ascii_case("Hash") {
                hash_hex = Some(clean_val.to_ascii_lowercase());
            } else if k.eq_ignore_ascii_case("URI") {
                uri_raw = Some(clean_val.to_owned());
            }
        }

        let cert_sha256_hex = hash_hex.ok_or_else(|| {
            DomainError::unauthorized("Missing `Hash` SHA-256 attribute in XFCC mTLS header")
        })?;
        let hash_bytes = decode_hex_32(&cert_sha256_hex)?;
        let x5t_s256_b64url = base64url_nopad(&hash_bytes);

        let spiffe_str = uri_raw.ok_or_else(|| {
            DomainError::unauthorized("Missing `URI` SPIFFE SVID attribute in XFCC mTLS header")
        })?;
        let spiffe_id = SpiffeId::parse(spiffe_str)?;

        if spiffe_id.trust_domain() != self.trust_domain {
            return Err(DomainError::forbidden(format!(
                "Untrusted SPIFFE trust domain `{}` (expected `{}`)",
                spiffe_id.trust_domain(),
                self.trust_domain
            )));
        }

        if !self.allowed_workload_prefixes.is_empty()
            && !self
                .allowed_workload_prefixes
                .iter()
                .any(|pref| spiffe_id.workload_path().starts_with(pref))
        {
            return Err(DomainError::forbidden(format!(
                "SPIFFE workload `{}` is not authorized by mTLS allowlist",
                spiffe_id.workload_path()
            )));
        }

        match (self.require_cert_bound_jwt, expected_x5t_s256) {
            (true, None) => {
                return Err(DomainError::unauthorized(
                    "RFC 8705 certificate-bound `x5t#S256` confirmation is required",
                ));
            }
            (_, Some(expected)) => {
                if !constant_time_eq(expected.trim().as_bytes(), x5t_s256_b64url.as_bytes()) {
                    return Err(DomainError::unauthorized(
                        "RFC 8705 `x5t#S256` thumbprint mismatch against mTLS peer certificate",
                    ));
                }
            }
            (false, None) => {}
        }

        Ok(VerifiedMtlsPeer {
            spiffe_id,
            cert_sha256_hex,
            x5t_s256_b64url,
        })
    }
}

pub(crate) fn is_valid_trust_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain.len() <= 128
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        })
}

fn decode_hex_32(hex: &str) -> Result<[u8; 32], DomainError> {
    if hex.len() != 64 {
        return Err(DomainError::unauthorized(
            "XFCC `Hash` must be a 64-character SHA-256 hex digest",
        ));
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for i in 0..32 {
        let hi = hex_nibble(bytes[2 * i])?;
        let lo = hex_nibble(bytes[2 * i + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, DomainError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(DomainError::unauthorized(
            "Invalid hex digit in XFCC `Hash`",
        )),
    }
}

fn base64url_nopad(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((bytes.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n =
            (u32::from(bytes[i]) << 16) | (u32::from(bytes[i + 1]) << 8) | u32::from(bytes[i + 2]);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
        i += 3;
    }
    let rem = bytes.len() - i;
    if rem == 1 {
        let n = u32::from(bytes[i]) << 16;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
    } else if rem == 2 {
        let n = (u32::from(bytes[i]) << 16) | (u32::from(bytes[i + 1]) << 8);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_spiffe_svid_and_blocks_traversal_uppercase_or_query_injection() {
        let id = SpiffeId::parse("spiffe://prod.linda.internal/ns/finance/sa/ledger-api").unwrap();
        assert_eq!(id.trust_domain(), "prod.linda.internal");
        assert_eq!(id.workload_path(), "/ns/finance/sa/ledger-api");

        assert!(SpiffeId::parse("https://prod.linda.internal/ns/app").is_err());
        assert!(SpiffeId::parse("spiffe://UPPER.domain/ns/app").is_err());
        assert!(SpiffeId::parse("spiffe://prod.linda.internal/ns/../admin").is_err());
        assert!(SpiffeId::parse("spiffe://prod.linda.internal/ns/app?admin=1").is_err());
        assert!(SpiffeId::parse("spiffe://prod.linda.internal/ns/app/").is_err());
    }

    #[test]
    fn verifies_envoy_xfcc_header_workload_allowlist_and_rfc8705_cert_bound_thumbprint() {
        let verifier = MtlsTrustVerifier::new(
            "prod.linda.internal",
            vec!["/ns/payments/".to_owned()],
            true,
        )
        .unwrap();

        let hash_hex = "468ed33be74eee6556d90c0149c1309e9ba61d6425303443c0748a02dd8de688";
        let xfcc = format!(
            "By=spiffe://prod.linda.internal/ns/ingress/sa/envoy;Hash={hash_hex};URI=spiffe://prod.linda.internal/ns/payments/sa/checkout"
        );
        // Compute expected Base64URL x5t#S256:
        let expected_x5t = base64url_nopad(&decode_hex_32(hash_hex).unwrap());

        let peer = verifier
            .verify_xfcc_header(&xfcc, Some(&expected_x5t))
            .expect("valid mTLS + x5t#S256");
        assert_eq!(peer.spiffe_id.workload_path(), "/ns/payments/sa/checkout");

        // Missing or mismatched x5t#S256 rejected when require_cert_bound_jwt = true:
        assert!(verifier.verify_xfcc_header(&xfcc, None).is_err());
        assert!(verifier
            .verify_xfcc_header(&xfcc, Some("tampered_x5t_thumbprint_0000000000000000000"))
            .is_err());

        // Workload outside `/ns/payments/` allowlist -> 403 Forbidden:
        let unauthorized_xfcc =
            format!("Hash={hash_hex};URI=spiffe://prod.linda.internal/ns/marketing/sa/mailer");
        assert!(verifier
            .verify_xfcc_header(&unauthorized_xfcc, Some(&expected_x5t))
            .is_err());
    }
}
