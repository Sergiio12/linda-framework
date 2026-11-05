//! Framework-agnostic OWASP HTTP security headers, constant-time API key ring
//! verification, and RFC 6750 / RFC 9457 authentication challenge builders.

use std::hint::black_box;

/// Compares two byte slices in constant time with respect to secret contents.
///
/// When lengths differ, the comparison still scans `left` completely using volatile-like
/// black-box barriers so secret content prefixes cannot leak via branch prediction.
#[must_use]
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let len_diff = left.len() ^ right.len();
    let max_len = left.len().max(right.len());
    let mut diff: u8 = if len_diff == 0 { 0 } else { 1 };

    for idx in 0..max_len {
        let a = if !left.is_empty() {
            left[idx % left.len()]
        } else {
            0
        };
        let b = if !right.is_empty() {
            right[idx % right.len()]
        } else {
            0
        };
        diff |= black_box(a ^ b);
    }

    black_box(len_diff == 0 && diff == 0)
}

/// Lifecycle state of an API key inside an [`ApiKeyRing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiKeyStatus {
    /// Primary active credential.
    Active,
    /// Grace-period credential scheduled for rotation.
    Retiring,
}

#[derive(Clone)]
struct ApiKeySlot {
    key_id: String,
    secret: Vec<u8>,
    status: ApiKeyStatus,
}

impl std::fmt::Debug for ApiKeySlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiKeySlot")
            .field("key_id", &self.key_id)
            .field("secret", &"[REDACTED]")
            .field("status", &self.status)
            .finish()
    }
}

/// Verified API key metadata safe for audit logs and request extensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedApiKey {
    pub key_id: String,
    pub status: ApiKeyStatus,
}

/// Constant-time, rotation-friendly API key verifier supporting zero-downtime key rollover.
#[derive(Debug, Clone, Default)]
pub struct ApiKeyRing {
    header_name: String,
    slots: Vec<ApiKeySlot>,
}

impl ApiKeyRing {
    /// Creates an empty key ring reading from `x-api-key` by default.
    pub fn new() -> Self {
        Self {
            header_name: "x-api-key".to_owned(),
            slots: Vec::new(),
        }
    }

    /// Overrides the HTTP header inspected for the API key (lowercased).
    pub fn with_header_name(mut self, header_name: impl Into<String>) -> Self {
        let normalized = header_name.into().trim().to_ascii_lowercase();
        if !normalized.is_empty() {
            self.header_name = normalized;
        }
        self
    }

    /// Header name expected in incoming HTTP requests.
    pub fn header_name(&self) -> &str {
        &self.header_name
    }

    /// Registers an active API key (`secret` must be at least 16 bytes).
    pub fn with_active_key(
        mut self,
        key_id: impl Into<String>,
        secret: impl AsRef<[u8]>,
    ) -> Result<Self, &'static str> {
        self.push_slot(key_id.into(), secret.as_ref(), ApiKeyStatus::Active)?;
        Ok(self)
    }

    /// Registers a retiring API key accepted during key rotation (`secret` >= 16 bytes).
    pub fn with_retiring_key(
        mut self,
        key_id: impl Into<String>,
        secret: impl AsRef<[u8]>,
    ) -> Result<Self, &'static str> {
        self.push_slot(key_id.into(), secret.as_ref(), ApiKeyStatus::Retiring)?;
        Ok(self)
    }

    fn push_slot(
        &mut self,
        key_id: String,
        secret: &[u8],
        status: ApiKeyStatus,
    ) -> Result<(), &'static str> {
        if key_id.trim().is_empty() {
            return Err("API key identifier cannot be empty");
        }
        if secret.len() < 16 {
            return Err("API key secret must be at least 16 bytes long");
        }
        self.slots.push(ApiKeySlot {
            key_id,
            secret: secret.to_vec(),
            status,
        });
        Ok(())
    }

    /// Evaluates `candidate` against every configured slot without early exit.
    pub fn verify(&self, candidate: &[u8]) -> Option<VerifiedApiKey> {
        if candidate.is_empty() || self.slots.is_empty() {
            return None;
        }
        let mut matched_index: Option<usize> = None;
        for (idx, slot) in self.slots.iter().enumerate() {
            let eq = constant_time_eq(&slot.secret, candidate);
            if eq && matched_index.is_none() {
                matched_index = Some(idx);
            }
        }
        matched_index.map(|idx| VerifiedApiKey {
            key_id: self.slots[idx].key_id.clone(),
            status: self.slots[idx].status,
        })
    }
}

/// OWASP-hardened HTTP response security headers profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityHeadersPolicy {
    pub content_security_policy: Option<String>,
    pub strict_transport_security: Option<String>,
    pub x_content_type_options: String,
    pub x_frame_options: String,
    pub referrer_policy: String,
    pub permissions_policy: Option<String>,
    pub cross_origin_opener_policy: Option<String>,
    pub cross_origin_resource_policy: Option<String>,
    pub cache_control: Option<String>,
}

impl Default for SecurityHeadersPolicy {
    fn default() -> Self {
        Self::strict_api()
    }
}

impl SecurityHeadersPolicy {
    /// Strict zero-trust profile for JSON/REST APIs.
    pub fn strict_api() -> Self {
        Self {
            content_security_policy: Some(
                "default-src 'none'; frame-ancestors 'none'; base-uri 'none'".to_owned(),
            ),
            strict_transport_security: Some("max-age=63072000; includeSubDomains".to_owned()),
            x_content_type_options: "nosniff".to_owned(),
            x_frame_options: "DENY".to_owned(),
            referrer_policy: "no-referrer".to_owned(),
            permissions_policy: Some(
                "accelerometer=(), camera=(), geolocation=(), microphone=(), payment=(), usb=()"
                    .to_owned(),
            ),
            cross_origin_opener_policy: Some("same-origin".to_owned()),
            cross_origin_resource_policy: Some("same-origin".to_owned()),
            cache_control: Some("no-store".to_owned()),
        }
    }

    /// Profile compatible with embedded documentation UIs (`/docs`) while blocking framing & MIME sniffing.
    pub fn interactive_docs() -> Self {
        let mut policy = Self::strict_api();
        policy.content_security_policy = Some(
            "default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'"
                .to_owned(),
        );
        policy.cache_control = None;
        policy
    }

    /// Disables `Strict-Transport-Security` (useful for plain HTTP loopback development).
    pub fn without_hsts(mut self) -> Self {
        self.strict_transport_security = None;
        self
    }

    /// Materializes `(header_name, header_value)` pairs in deterministic order.
    pub fn headers(&self) -> Vec<(&'static str, &str)> {
        let mut out = Vec::with_capacity(9);
        out.push((
            "x-content-type-options",
            self.x_content_type_options.as_str(),
        ));
        out.push(("x-frame-options", self.x_frame_options.as_str()));
        out.push(("referrer-policy", self.referrer_policy.as_str()));
        if let Some(csp) = &self.content_security_policy {
            out.push(("content-security-policy", csp.as_str()));
        }
        if let Some(hsts) = &self.strict_transport_security {
            out.push(("strict-transport-security", hsts.as_str()));
        }
        if let Some(perm) = &self.permissions_policy {
            out.push(("permissions-policy", perm.as_str()));
        }
        if let Some(coop) = &self.cross_origin_opener_policy {
            out.push(("cross-origin-opener-policy", coop.as_str()));
        }
        if let Some(corp) = &self.cross_origin_resource_policy {
            out.push(("cross-origin-resource-policy", corp.as_str()));
        }
        if let Some(cc) = &self.cache_control {
            out.push(("cache-control", cc.as_str()));
        }
        out
    }
}

/// Formats an RFC 6750 `WWW-Authenticate: Bearer ...` challenge header value.
pub fn format_bearer_challenge(
    realm: &str,
    error_code: Option<&str>,
    description: Option<&str>,
) -> String {
    let mut header = format!("Bearer realm=\"{}\"", sanitize_quoted(realm));
    if let Some(code) = error_code {
        header.push_str(&format!(", error=\"{}\"", sanitize_quoted(code)));
    }
    if let Some(desc) = description {
        header.push_str(&format!(
            ", error_description=\"{}\"",
            sanitize_quoted(desc)
        ));
    }
    header
}

/// Renders an RFC 9457 `application/problem+json` payload without external dependencies.
pub fn render_security_problem_json(
    status: u16,
    title: &str,
    detail: &str,
    instance: Option<&str>,
) -> String {
    let type_uri = match status {
        401 => "https://linda.dev/problems/unauthenticated",
        403 => "https://linda.dev/problems/forbidden",
        429 => "https://linda.dev/problems/rate-limited",
        _ => "about:blank",
    };
    let mut out = format!(
        "{{\"type\":\"{}\",\"title\":\"{}\",\"status\":{},\"detail\":\"{}\"",
        json_escape(type_uri),
        json_escape(title),
        status,
        json_escape(detail)
    );
    if let Some(inst) = instance {
        out.push_str(&format!(",\"instance\":\"{}\"", json_escape(inst)));
    }
    out.push('}');
    out
}

fn sanitize_quoted(input: &str) -> String {
    input
        .chars()
        .filter(|c| !matches!(c, '"' | '\\' | '\r' | '\n'))
        .collect()
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_distinguishes_equal_different_and_mismatched_lengths() {
        assert!(constant_time_eq(
            b"linda-secret-key-2026",
            b"linda-secret-key-2026"
        ));
        assert!(!constant_time_eq(
            b"linda-secret-key-2026",
            b"linda-secret-key-2027"
        ));
        assert!(!constant_time_eq(b"short", b"short-extended"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn api_key_ring_supports_active_and_retiring_rotation_and_redacts_debug() {
        let ring = ApiKeyRing::new()
            .with_active_key("primary-2026-10", "sk_live_0123456789abcdef")
            .unwrap()
            .with_retiring_key("legacy-2026-09", "sk_old__fedcba9876543210")
            .unwrap();

        let dbg = format!("{ring:?}");
        assert!(!dbg.contains("sk_live_"));
        assert!(dbg.contains("[REDACTED]"));

        let active = ring.verify(b"sk_live_0123456789abcdef").unwrap();
        assert_eq!(active.key_id, "primary-2026-10");
        assert_eq!(active.status, ApiKeyStatus::Active);

        let retiring = ring.verify(b"sk_old__fedcba9876543210").unwrap();
        assert_eq!(retiring.key_id, "legacy-2026-09");
        assert_eq!(retiring.status, ApiKeyStatus::Retiring);

        assert!(ring.verify(b"sk_wrong_0000000000000000").is_none());
    }

    #[test]
    fn security_headers_and_rfc6750_problem_challenges_render_cleanly() {
        let policy = SecurityHeadersPolicy::strict_api();
        let headers = policy.headers();
        assert!(headers.contains(&("x-content-type-options", "nosniff")));
        assert!(headers.contains(&("x-frame-options", "DENY")));

        let www = format_bearer_challenge(
            "linda-api",
            Some("invalid_token"),
            Some("Token signature invalid"),
        );
        assert_eq!(
            www,
            "Bearer realm=\"linda-api\", error=\"invalid_token\", error_description=\"Token signature invalid\""
        );

        let body = render_security_problem_json(
            401,
            "Unauthorized",
            "Missing or invalid Bearer token",
            Some("/api/orders"),
        );
        assert!(body.contains("\"status\":401"));
        assert!(body.contains("\"/api/orders\""));
    }
}
