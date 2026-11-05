//! Pure-`std` RFC 7519 Compact JWT (`HS256`), RFC 4648 §5 Base64URL codec,
//! `alg: "none"` mitigation, `kid` key rotation, and Clean Architecture
//! [`ExecutionContext`] hydration (`linda_core::jwt_compact`).
//!
//! Built directly atop [`crate::webhook::hmac_sha256`] and
//! [`crate::security_policy::constant_time_eq`] with zero external C/Rust
//! dependencies so services, CLI utilities, and Windows 10 edge agents can
//! mint and validate HS256 Bearer tokens without OpenSSL or external crates.

use crate::architecture::ExecutionContext;
use crate::security_policy::constant_time_eq;
use crate::webhook::hmac_sha256;
use std::collections::BTreeMap;
use std::fmt;

/// Minimum HS256 secret key length in bytes mandated by RFC 7518 §3.2 (`256` bits).
pub const MIN_HS256_SECRET_BYTES: usize = 32;

const BASE64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Encodes `input` using RFC 4648 §5 URL-safe Base64 without `=` padding, as required by JWS (RFC 7515).
#[must_use]
pub fn base64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= input.len() {
        let n =
            (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8) | u32::from(input[i + 2]);
        out.push(BASE64URL_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(BASE64URL_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(BASE64URL_ALPHABET[((n >> 6) & 0x3f) as usize] as char);
        out.push(BASE64URL_ALPHABET[(n & 0x3f) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = u32::from(input[i]) << 16;
        out.push(BASE64URL_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(BASE64URL_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
    } else if rem == 2 {
        let n = (u32::from(input[i]) << 16) | (u32::from(input[i + 1]) << 8);
        out.push(BASE64URL_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(BASE64URL_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(BASE64URL_ALPHABET[((n >> 6) & 0x3f) as usize] as char);
    }
    out
}

/// Decodes RFC 4648 §5 Base64URL (unpadded) bytes, rejecting invalid characters,
/// illegal trailing lengths (`len % 4 == 1`), and non-zero unused trailing bits.
pub fn base64url_decode(encoded: &str) -> Result<Vec<u8>, JwtCompactError> {
    let bytes = encoded.as_bytes();
    if bytes.len() % 4 == 1 {
        return Err(JwtCompactError::InvalidBase64Url);
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let a = b64url_val(bytes[i])?;
        let b = b64url_val(bytes[i + 1])?;
        let c = b64url_val(bytes[i + 2])?;
        let d = b64url_val(bytes[i + 3])?;
        let n = (u32::from(a) << 18) | (u32::from(b) << 12) | (u32::from(c) << 6) | u32::from(d);
        out.push(((n >> 16) & 0xff) as u8);
        out.push(((n >> 8) & 0xff) as u8);
        out.push((n & 0xff) as u8);
        i += 4;
    }
    let rem = bytes.len() - i;
    if rem == 2 {
        let a = b64url_val(bytes[i])?;
        let b = b64url_val(bytes[i + 1])?;
        if (b & 0x0f) != 0 {
            return Err(JwtCompactError::InvalidBase64Url);
        }
        out.push((a << 2) | (b >> 4));
    } else if rem == 3 {
        let a = b64url_val(bytes[i])?;
        let b = b64url_val(bytes[i + 1])?;
        let c = b64url_val(bytes[i + 2])?;
        if (c & 0x03) != 0 {
            return Err(JwtCompactError::InvalidBase64Url);
        }
        let n = (u32::from(a) << 12) | (u32::from(b) << 6) | u32::from(c);
        out.push(((n >> 10) & 0xff) as u8);
        out.push(((n >> 2) & 0xff) as u8);
    }
    Ok(out)
}

#[inline]
const fn b64url_val(byte: u8) -> Result<u8, JwtCompactError> {
    match byte {
        b'A'..=b'Z' => Ok(byte - b'A'),
        b'a'..=b'z' => Ok(byte - b'a' + 26),
        b'0'..=b'9' => Ok(byte - b'0' + 52),
        b'-' => Ok(62),
        b'_' => Ok(63),
        _ => Err(JwtCompactError::InvalidBase64Url),
    }
}

/// Errors raised during compact JWT issuance or verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JwtCompactError {
    SecretTooShort {
        actual: usize,
    },
    MalformedToken,
    InvalidBase64Url,
    InvalidJson(&'static str),
    UnsupportedAlgorithm(String),
    UnknownKeyId(String),
    SignatureMismatch,
    TokenExpired {
        exp: u64,
        now: u64,
    },
    TokenNotYetValid {
        nbf: u64,
        now: u64,
    },
    IssuerMismatch {
        expected: String,
        actual: Option<String>,
    },
    AudienceMismatch {
        expected: String,
        actual: Option<String>,
    },
}

impl fmt::Display for JwtCompactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SecretTooShort { actual } => write!(
                f,
                "HS256 secret must be at least {MIN_HS256_SECRET_BYTES} bytes (got {actual})"
            ),
            Self::MalformedToken => f.write_str("compact JWT must have 3 dot-separated segments"),
            Self::InvalidBase64Url => f.write_str("invalid RFC 4648 Base64URL encoding"),
            Self::InvalidJson(msg) => write!(f, "invalid JWT JSON structure: {msg}"),
            Self::UnsupportedAlgorithm(alg) => {
                write!(
                    f,
                    "unsupported or forbidden JWS algorithm `{alg}` (expected `HS256`)"
                )
            }
            Self::UnknownKeyId(kid) => write!(f, "unknown JWS `kid` `{kid}`"),
            Self::SignatureMismatch => f.write_str("JWT HMAC-SHA256 signature verification failed"),
            Self::TokenExpired { exp, now } => {
                write!(f, "JWT expired at `{exp}` (current epoch `{now}`)")
            }
            Self::TokenNotYetValid { nbf, now } => {
                write!(f, "JWT not valid before `{nbf}` (current epoch `{now}`)")
            }
            Self::IssuerMismatch { expected, actual } => {
                write!(
                    f,
                    "JWT issuer mismatch: expected `{expected}`, got `{actual:?}`"
                )
            }
            Self::AudienceMismatch { expected, actual } => {
                write!(
                    f,
                    "JWT audience mismatch: expected `{expected}`, got `{actual:?}`"
                )
            }
        }
    }
}

impl std::error::Error for JwtCompactError {}

/// Standard & multi-tenant Clean Architecture JWT claims (`RFC 7519`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactJwtClaims {
    pub sub: String,
    pub exp: u64,
    pub iat: Option<u64>,
    pub nbf: Option<u64>,
    pub iss: Option<String>,
    pub aud: Option<String>,
    pub jti: Option<String>,
    pub tenant_id: Option<String>,
    pub roles: Vec<String>,
}

impl CompactJwtClaims {
    pub fn new(sub: impl Into<String>, exp: u64) -> Self {
        Self {
            sub: sub.into(),
            exp,
            iat: None,
            nbf: None,
            iss: None,
            aud: None,
            jti: None,
            tenant_id: None,
            roles: Vec::new(),
        }
    }

    pub fn with_issued_at(mut self, iat: u64) -> Self {
        self.iat = Some(iat);
        self
    }

    pub fn with_not_before(mut self, nbf: u64) -> Self {
        self.nbf = Some(nbf);
        self
    }

    pub fn with_issuer(mut self, iss: impl Into<String>) -> Self {
        self.iss = Some(iss.into());
        self
    }

    pub fn with_audience(mut self, aud: impl Into<String>) -> Self {
        self.aud = Some(aud.into());
        self
    }

    pub fn with_tenant(mut self, tenant_id: impl Into<String>) -> Self {
        self.tenant_id = Some(tenant_id.into());
        self
    }

    pub fn with_roles<I, S>(mut self, roles: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.roles = roles.into_iter().map(Into::into).collect();
        self
    }

    /// Hydrates a Clean Architecture [`ExecutionContext`] from verified claims.
    pub fn into_execution_context(&self, correlation_id: impl Into<String>) -> ExecutionContext {
        let mut ctx = ExecutionContext::new(correlation_id)
            .with_actor(&self.sub)
            .with_roles(self.roles.iter().cloned());
        if let Some(tenant) = &self.tenant_id {
            ctx = ctx.with_tenant(tenant);
        }
        ctx
    }

    fn to_json(&self) -> String {
        let mut out = format!(
            "{{\"sub\":\"{}\",\"exp\":{}",
            escape_json(&self.sub),
            self.exp
        );
        if let Some(iat) = self.iat {
            out.push_str(&format!(",\"iat\":{iat}"));
        }
        if let Some(nbf) = self.nbf {
            out.push_str(&format!(",\"nbf\":{nbf}"));
        }
        if let Some(iss) = &self.iss {
            out.push_str(&format!(",\"iss\":\"{}\"", escape_json(iss)));
        }
        if let Some(aud) = &self.aud {
            out.push_str(&format!(",\"aud\":\"{}\"", escape_json(aud)));
        }
        if let Some(jti) = &self.jti {
            out.push_str(&format!(",\"jti\":\"{}\"", escape_json(jti)));
        }
        if let Some(tenant) = &self.tenant_id {
            out.push_str(&format!(",\"tenant_id\":\"{}\"", escape_json(tenant)));
        }
        if !self.roles.is_empty() {
            out.push_str(",\"roles\":[");
            for (idx, r) in self.roles.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                out.push('"');
                out.push_str(&escape_json(r));
                out.push('"');
            }
            out.push(']');
        }
        out.push('}');
        out
    }
}

/// Zero-dependency HS256 JWT issuer and verifier with `kid` key rotation and `alg: "none"` guard.
#[derive(Clone)]
pub struct Hs256JwtCodec {
    active_kid: String,
    active_secret: Vec<u8>,
    verification_keys: BTreeMap<String, Vec<u8>>,
    leeway_seconds: u64,
    expected_issuer: Option<String>,
    expected_audience: Option<String>,
}

impl fmt::Debug for Hs256JwtCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hs256JwtCodec")
            .field("active_kid", &self.active_kid)
            .field("active_secret", &"[REDACTED]")
            .field(
                "verification_kids",
                &self.verification_keys.keys().collect::<Vec<_>>(),
            )
            .field("leeway_seconds", &self.leeway_seconds)
            .finish()
    }
}

impl Hs256JwtCodec {
    /// Creates an HS256 JWT codec with active key ID `"primary"` and a `>= 32`-byte secret.
    pub fn new(secret: impl AsRef<[u8]>) -> Result<Self, JwtCompactError> {
        Self::with_kid("primary", secret)
    }

    /// Creates an HS256 JWT codec with an explicit `kid` header identifier.
    pub fn with_kid(
        kid: impl Into<String>,
        secret: impl AsRef<[u8]>,
    ) -> Result<Self, JwtCompactError> {
        let bytes = secret.as_ref();
        if bytes.len() < MIN_HS256_SECRET_BYTES {
            return Err(JwtCompactError::SecretTooShort {
                actual: bytes.len(),
            });
        }
        let kid = kid.into();
        let mut verification_keys = BTreeMap::new();
        verification_keys.insert(kid.clone(), bytes.to_vec());
        Ok(Self {
            active_kid: kid,
            active_secret: bytes.to_vec(),
            verification_keys,
            leeway_seconds: 0,
            expected_issuer: None,
            expected_audience: None,
        })
    }

    /// Registers an additional retired/secondary secret for seamless `kid` key rollover.
    pub fn with_verification_key(
        mut self,
        kid: impl Into<String>,
        secret: impl AsRef<[u8]>,
    ) -> Result<Self, JwtCompactError> {
        let bytes = secret.as_ref();
        if bytes.len() < MIN_HS256_SECRET_BYTES {
            return Err(JwtCompactError::SecretTooShort {
                actual: bytes.len(),
            });
        }
        self.verification_keys.insert(kid.into(), bytes.to_vec());
        Ok(self)
    }

    pub const fn with_leeway_seconds(mut self, leeway_seconds: u64) -> Self {
        self.leeway_seconds = leeway_seconds;
        self
    }

    pub fn with_expected_issuer(mut self, issuer: impl Into<String>) -> Self {
        self.expected_issuer = Some(issuer.into());
        self
    }

    pub fn with_expected_audience(mut self, audience: impl Into<String>) -> Self {
        self.expected_audience = Some(audience.into());
        self
    }

    /// Signs `claims` into a compact `header.payload.signature` JWS string.
    pub fn encode(&self, claims: &CompactJwtClaims) -> String {
        let header_json = format!(
            "{{\"alg\":\"HS256\",\"typ\":\"JWT\",\"kid\":\"{}\"}}",
            escape_json(&self.active_kid)
        );
        let h_b64 = base64url_encode(header_json.as_bytes());
        let p_b64 = base64url_encode(claims.to_json().as_bytes());
        let signing_input = format!("{h_b64}.{p_b64}");
        let mac = hmac_sha256(&self.active_secret, signing_input.as_bytes());
        let s_b64 = base64url_encode(&mac);
        format!("{signing_input}.{s_b64}")
    }

    /// Verifies compact JWS syntax, `alg == "HS256"`, constant-time HMAC-SHA256, `exp`, `nbf`, `iss`, and `aud`.
    pub fn verify(
        &self,
        compact_token: &str,
        now_epoch_seconds: u64,
    ) -> Result<CompactJwtClaims, JwtCompactError> {
        let mut parts = compact_token.trim().split('.');
        let (Some(h_b64), Some(p_b64), Some(s_b64), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(JwtCompactError::MalformedToken);
        };
        if h_b64.is_empty() || p_b64.is_empty() || s_b64.is_empty() {
            return Err(JwtCompactError::MalformedToken);
        }

        let header_bytes = base64url_decode(h_b64)?;
        let header_str = std::str::from_utf8(&header_bytes)
            .map_err(|_| JwtCompactError::InvalidJson("header is not valid UTF-8"))?;
        let header_fields = parse_flat_json_object(header_str)?;

        let alg = match header_fields.get("alg") {
            Some(JsonField::Str(s)) => s.as_str(),
            _ => {
                return Err(JwtCompactError::InvalidJson(
                    "missing `alg` string in header",
                ))
            }
        };
        if alg != "HS256" {
            return Err(JwtCompactError::UnsupportedAlgorithm(alg.to_owned()));
        }

        let secret = match header_fields.get("kid") {
            Some(JsonField::Str(kid)) => self
                .verification_keys
                .get(kid)
                .ok_or_else(|| JwtCompactError::UnknownKeyId(kid.clone()))?,
            None => &self.active_secret,
            _ => return Err(JwtCompactError::InvalidJson("invalid `kid` header type")),
        };

        let provided_sig = base64url_decode(s_b64)?;
        let signing_input = format!("{h_b64}.{p_b64}");
        let expected_sig = hmac_sha256(secret, signing_input.as_bytes());
        if !constant_time_eq(&expected_sig, &provided_sig) {
            return Err(JwtCompactError::SignatureMismatch);
        }

        let payload_bytes = base64url_decode(p_b64)?;
        let payload_str = std::str::from_utf8(&payload_bytes)
            .map_err(|_| JwtCompactError::InvalidJson("payload is not valid UTF-8"))?;
        let fields = parse_flat_json_object(payload_str)?;

        let sub = match fields.get("sub") {
            Some(JsonField::Str(s)) if !s.is_empty() => s.clone(),
            _ => {
                return Err(JwtCompactError::InvalidJson(
                    "missing non-empty `sub` claim",
                ))
            }
        };
        let exp = match fields.get("exp") {
            Some(JsonField::Uint(n)) => *n,
            _ => return Err(JwtCompactError::InvalidJson("missing numeric `exp` claim")),
        };
        if now_epoch_seconds > exp.saturating_add(self.leeway_seconds) {
            return Err(JwtCompactError::TokenExpired {
                exp,
                now: now_epoch_seconds,
            });
        }
        let nbf = match fields.get("nbf") {
            Some(JsonField::Uint(n)) => {
                if now_epoch_seconds.saturating_add(self.leeway_seconds) < *n {
                    return Err(JwtCompactError::TokenNotYetValid {
                        nbf: *n,
                        now: now_epoch_seconds,
                    });
                }
                Some(*n)
            }
            None => None,
            _ => return Err(JwtCompactError::InvalidJson("`nbf` must be an integer")),
        };
        let iat = match fields.get("iat") {
            Some(JsonField::Uint(n)) => Some(*n),
            None => None,
            _ => return Err(JwtCompactError::InvalidJson("`iat` must be an integer")),
        };
        let iss = optional_str(&fields, "iss")?;
        let aud = optional_str(&fields, "aud")?;
        let jti = optional_str(&fields, "jti")?;
        let tenant_id = optional_str(&fields, "tenant_id")?;
        let roles = match fields.get("roles") {
            Some(JsonField::StrArray(arr)) => arr.clone(),
            None => Vec::new(),
            _ => {
                return Err(JwtCompactError::InvalidJson(
                    "`roles` must be a string array",
                ))
            }
        };

        if let Some(expected_iss) = &self.expected_issuer {
            if iss.as_deref() != Some(expected_iss.as_str()) {
                return Err(JwtCompactError::IssuerMismatch {
                    expected: expected_iss.clone(),
                    actual: iss,
                });
            }
        }
        if let Some(expected_aud) = &self.expected_audience {
            if aud.as_deref() != Some(expected_aud.as_str()) {
                return Err(JwtCompactError::AudienceMismatch {
                    expected: expected_aud.clone(),
                    actual: aud,
                });
            }
        }

        Ok(CompactJwtClaims {
            sub,
            exp,
            iat,
            nbf,
            iss,
            aud,
            jti,
            tenant_id,
            roles,
        })
    }
}

fn optional_str(
    fields: &BTreeMap<String, JsonField>,
    key: &'static str,
) -> Result<Option<String>, JwtCompactError> {
    match fields.get(key) {
        Some(JsonField::Str(s)) => Ok(Some(s.clone())),
        None => Ok(None),
        _ => Err(JwtCompactError::InvalidJson(key)),
    }
}

fn escape_json(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone)]
enum JsonField {
    Str(String),
    Uint(u64),
    StrArray(Vec<String>),
    Other,
}

fn parse_flat_json_object(src: &str) -> Result<BTreeMap<String, JsonField>, JwtCompactError> {
    let bytes = src.trim().as_bytes();
    if bytes.first() != Some(&b'{') || bytes.last() != Some(&b'}') {
        return Err(JwtCompactError::InvalidJson("expected JSON object `{...}`"));
    }
    let mut map = BTreeMap::new();
    let mut idx = 1;
    let end = bytes.len() - 1;
    skip_ws(bytes, &mut idx, end);
    if idx == end {
        return Ok(map);
    }

    loop {
        skip_ws(bytes, &mut idx, end);
        let key = parse_json_string(bytes, &mut idx, end)?;
        skip_ws(bytes, &mut idx, end);
        if bytes.get(idx) != Some(&b':') {
            return Err(JwtCompactError::InvalidJson(
                "expected `:` after object key",
            ));
        }
        idx += 1;
        skip_ws(bytes, &mut idx, end);
        let val = parse_json_value(bytes, &mut idx, end)?;
        map.insert(key, val);
        skip_ws(bytes, &mut idx, end);
        if idx == end {
            break;
        }
        if bytes.get(idx) != Some(&b',') {
            return Err(JwtCompactError::InvalidJson(
                "expected `,` or `}` in object",
            ));
        }
        idx += 1;
    }
    Ok(map)
}

fn skip_ws(bytes: &[u8], idx: &mut usize, end: usize) {
    while *idx < end && matches!(bytes[*idx], b' ' | b'\t' | b'\r' | b'\n') {
        *idx += 1;
    }
}

fn parse_json_string(bytes: &[u8], idx: &mut usize, end: usize) -> Result<String, JwtCompactError> {
    if bytes.get(*idx) != Some(&b'"') {
        return Err(JwtCompactError::InvalidJson(
            "expected `\"` starting string",
        ));
    }
    *idx += 1;
    let start_slice = &bytes[*idx..end];
    let mut out = String::new();
    let mut chars = std::str::from_utf8(start_slice)
        .map_err(|_| JwtCompactError::InvalidJson("invalid UTF-8"))?
        .char_indices();

    while let Some((offset, ch)) = chars.next() {
        if ch == '"' {
            *idx += offset + 1;
            return Ok(out);
        }
        if ch == '\\' {
            let (_, esc) = chars
                .next()
                .ok_or(JwtCompactError::InvalidJson("unterminated string escape"))?;
            match esc {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                _ => return Err(JwtCompactError::InvalidJson("unsupported string escape")),
            }
        } else {
            out.push(ch);
        }
    }
    Err(JwtCompactError::InvalidJson("unterminated string literal"))
}

fn parse_json_value(
    bytes: &[u8],
    idx: &mut usize,
    end: usize,
) -> Result<JsonField, JwtCompactError> {
    let Some(&b) = bytes.get(*idx) else {
        return Err(JwtCompactError::InvalidJson("unexpected end of JSON value"));
    };
    if b == b'"' {
        return Ok(JsonField::Str(parse_json_string(bytes, idx, end)?));
    }
    if b.is_ascii_digit() {
        let start = *idx;
        while *idx < end && bytes[*idx].is_ascii_digit() {
            *idx += 1;
        }
        let s = std::str::from_utf8(&bytes[start..*idx])
            .map_err(|_| JwtCompactError::InvalidJson("invalid integer"))?;
        let n: u64 = s
            .parse()
            .map_err(|_| JwtCompactError::InvalidJson("integer overflow"))?;
        return Ok(JsonField::Uint(n));
    }
    if b == b'[' {
        *idx += 1;
        skip_ws(bytes, idx, end);
        let mut items = Vec::new();
        if bytes.get(*idx) == Some(&b']') {
            *idx += 1;
            return Ok(JsonField::StrArray(items));
        }
        loop {
            skip_ws(bytes, idx, end);
            items.push(parse_json_string(bytes, idx, end)?);
            skip_ws(bytes, idx, end);
            match bytes.get(*idx) {
                Some(&b']') => {
                    *idx += 1;
                    return Ok(JsonField::StrArray(items));
                }
                Some(&b',') => {
                    *idx += 1;
                }
                _ => return Err(JwtCompactError::InvalidJson("expected `,` or `]` in array")),
            }
        }
    }
    // Skip boolean/null literals gracefully
    for literal in [b"true".as_slice(), b"false".as_slice(), b"null".as_slice()] {
        if bytes[*idx..end].starts_with(literal) {
            *idx += literal.len();
            return Ok(JsonField::Other);
        }
    }
    Err(JwtCompactError::InvalidJson(
        "unsupported nested JSON token",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_verifies_rotates_kid_and_hydrates_clean_execution_context() {
        let old_codec =
            Hs256JwtCodec::with_kid("key-2026-q3", b"retired-256-bit-signing-secret-0001").unwrap();
        let active_codec =
            Hs256JwtCodec::with_kid("key-2026-q4", b"active--256-bit-signing-secret-0002")
                .unwrap()
                .with_verification_key("key-2026-q3", b"retired-256-bit-signing-secret-0001")
                .unwrap()
                .with_expected_issuer("linda-auth");

        let claims = CompactJwtClaims::new("usr-42", 2_000_000_000)
            .with_issued_at(1_999_990_000)
            .with_issuer("linda-auth")
            .with_tenant("hospital-central")
            .with_roles(["VET", "ADMIN"]);

        // Tokens minted with both retired and active keys verify seamlessly during rotation
        let legacy_jwt = old_codec.encode(&claims);
        let fresh_jwt = active_codec.encode(&claims);

        let verified_legacy = active_codec.verify(&legacy_jwt, 1_999_995_000).unwrap();
        let verified_fresh = active_codec.verify(&fresh_jwt, 1_999_995_000).unwrap();
        assert_eq!(verified_legacy, claims);
        assert_eq!(verified_fresh, claims);

        let ctx = verified_fresh.into_execution_context("req-jwt-1");
        assert_eq!(ctx.actor(), Some("usr-42"));
        assert_eq!(ctx.tenant(), Some("hospital-central"));
        assert_eq!(ctx.roles(), &["VET".to_owned(), "ADMIN".to_owned()]);
    }

    #[test]
    fn blocks_alg_none_tampering_short_secrets_and_expired_tokens() {
        assert!(matches!(
            Hs256JwtCodec::new(b"too-short"),
            Err(JwtCompactError::SecretTooShort { .. })
        ));
        let codec = Hs256JwtCodec::new(b"0123456789abcdef0123456789abcdef").unwrap();

        // Craft an `alg: "none"` token -> must be explicitly blocked!
        let none_hdr = base64url_encode(br#"{"alg":"none","typ":"JWT"}"#);
        let payload = base64url_encode(br#"{"sub":"attacker","exp":9999999999}"#);
        let forged = format!("{none_hdr}.{payload}.aa");
        assert_eq!(
            codec.verify(&forged, 1_000),
            Err(JwtCompactError::UnsupportedAlgorithm("none".to_owned()))
        );

        // Expired token rejected unless covered by leeway
        let token = codec.encode(&CompactJwtClaims::new("u1", 1_000));
        assert!(matches!(
            codec.verify(&token, 1_005),
            Err(JwtCompactError::TokenExpired { .. })
        ));
        assert!(codec.with_leeway_seconds(10).verify(&token, 1_005).is_ok());
    }
}
