//! GDPR / PCI-DSS PII masking and deterministic HMAC-SHA256 blind indexing
//! (`linda_core::pii_redaction`).
//!
//! Enables Clean Architecture Domain and Infrastructure layers to:
//! 1. Compute domain-separated, deterministic HMAC-SHA256 blind indexes
//!    ([`BlindIndexHasher`]) so encrypted PII columns (`email`, `tax_id`, `iban`,
//!    `phone`) remain searchable with standard SQL `B-Tree` equality indexes across
//!    all 6 supported database engines without storing searchable plaintext.
//! 2. Mask emails, payment card numbers (PAN), IBANs, phone numbers, and sensitive
//!    JSON object fields before writing to logs, audit metadata, or HTTP error payloads.

use crate::architecture::DomainError;
use crate::security_policy::constant_time_eq;
use crate::webhook::hmac_sha256;
use std::fmt;

/// Minimum HMAC key length (`128 bits`) required by [`BlindIndexHasher`].
pub const MIN_BLIND_INDEX_KEY_BYTES: usize = 16;

/// Domain-separated HMAC-SHA256 blind-index generator with zero-downtime key rotation.
#[derive(Clone)]
pub struct BlindIndexHasher {
    active_key_id: String,
    active_secret: Vec<u8>,
    retiring_keys: Vec<(String, Vec<u8>)>,
}

impl fmt::Debug for BlindIndexHasher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BlindIndexHasher")
            .field("active_key_id", &self.active_key_id)
            .field("retiring_key_count", &self.retiring_keys.len())
            .finish()
    }
}

impl BlindIndexHasher {
    /// Creates a blind-index hasher tagged with `key_id` (e.g. `"v1"`).
    pub fn new(key_id: impl Into<String>, secret: impl AsRef<[u8]>) -> Result<Self, DomainError> {
        let kid = validate_key_id(key_id.into())?;
        let bytes = secret.as_ref();
        if bytes.len() < MIN_BLIND_INDEX_KEY_BYTES {
            return Err(DomainError::validation(
                "pii.blind_index_key_too_short",
                format!("blind-index HMAC key must be at least {MIN_BLIND_INDEX_KEY_BYTES} bytes"),
            ));
        }
        Ok(Self {
            active_key_id: kid,
            active_secret: bytes.to_vec(),
            retiring_keys: Vec::new(),
        })
    }

    /// Adds a retiring `(key_id, secret)` pair so `WHERE col_bidx IN (?, ?)` queries
    /// continue matching historical rows while background re-indexing runs.
    pub fn with_retiring_key(
        mut self,
        key_id: impl Into<String>,
        secret: impl AsRef<[u8]>,
    ) -> Result<Self, DomainError> {
        let kid = validate_key_id(key_id.into())?;
        let bytes = secret.as_ref();
        if bytes.len() < MIN_BLIND_INDEX_KEY_BYTES {
            return Err(DomainError::validation(
                "pii.blind_index_key_too_short",
                format!(
                    "retiring blind-index HMAC key must be at least {MIN_BLIND_INDEX_KEY_BYTES} bytes"
                ),
            ));
        }
        self.retiring_keys.push((kid, bytes.to_vec()));
        Ok(self)
    }

    /// Computes canonical blind-index token `bidx_<kid>_<32hex>` for `(column_domain, raw_value)`.
    ///
    /// Normalizes `raw_value` via `trim()` + ASCII lowercase so case variations
    /// (`"Ada@Example.COM "` vs `"ada@example.com"`) resolve to the exact same token.
    pub fn compute_blind_index(&self, column_domain: &str, raw_value: &str) -> String {
        compute_token(
            &self.active_key_id,
            &self.active_secret,
            column_domain,
            raw_value,
        )
    }

    /// Computes candidate blind-index tokens across the active key AND all retiring keys
    /// for `WHERE <col>_bidx IN (...)` lookups during key rotation.
    pub fn candidate_blind_indexes(&self, column_domain: &str, raw_value: &str) -> Vec<String> {
        let mut out = Vec::with_capacity(1 + self.retiring_keys.len());
        out.push(self.compute_blind_index(column_domain, raw_value));
        for (kid, secret) in &self.retiring_keys {
            out.push(compute_token(kid, secret, column_domain, raw_value));
        }
        out
    }

    /// Constant-time verification checking whether `stored_token` matches `raw_value`
    /// under either the active or any retiring key.
    pub fn matches_blind_index(
        &self,
        column_domain: &str,
        raw_value: &str,
        stored_token: &str,
    ) -> bool {
        let candidates = self.candidate_blind_indexes(column_domain, raw_value);
        let mut matched = false;
        for c in &candidates {
            matched |= constant_time_eq(c.as_bytes(), stored_token.trim().as_bytes());
        }
        matched
    }
}

fn validate_key_id(raw: String) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 16
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(DomainError::validation(
            "pii.invalid_key_id",
            "blind-index key_id must be 1..=16 ASCII alphanumeric or `-` characters",
        ));
    }
    Ok(trimmed.to_owned())
}

fn compute_token(key_id: &str, secret: &[u8], column_domain: &str, raw_value: &str) -> String {
    let domain = column_domain.trim().to_ascii_lowercase();
    let normalized = raw_value.trim().to_ascii_lowercase();
    let message = format!(
        "linda-bidx:{}:{}:{}:{}",
        domain.len(),
        domain,
        normalized.len(),
        normalized
    );
    let mac = hmac_sha256(secret, message.as_bytes());
    // 128-bit truncated HMAC (`32` hex chars) prevents rainbow tables while keeping SQL B-Tree keys compact.
    let mut hex = String::with_capacity(32);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &b in &mac[..16] {
        hex.push(HEX[(b >> 4) as usize] as char);
        hex.push(HEX[(b & 0x0f) as usize] as char);
    }
    format!("bidx_{key_id}_{hex}")
}

/// Masks an email address keeping only the first character of the local part and the domain
/// (e.g. `"sergio@example.es"` -> `"s***@example.es"`).
pub fn mask_email(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((local, domain)) = trimmed.split_once('@') else {
        return "[REDACTED_EMAIL]".to_owned();
    };
    if local.is_empty() || domain.is_empty() {
        return "[REDACTED_EMAIL]".to_owned();
    }
    let first = local.chars().next().unwrap_or('*');
    format!("{first}***@{domain}")
}

/// Masks a payment card / PAN keeping only the trailing 4 digits (`"****-****-****-4242"`).
pub fn mask_payment_card(raw: &str) -> String {
    let digits: Vec<char> = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 12 {
        return "[REDACTED_PAN]".to_owned();
    }
    let tail: String = digits[digits.len() - 4..].iter().collect();
    format!("****-****-****-{tail}")
}

/// Masks an IBAN keeping country code (`2` chars) and trailing `4` characters
/// (e.g. `"ES91 2100 0418 4502 0005 1332"` -> `"ES** **** **** **** **** 1332"`).
pub fn mask_iban(raw: &str) -> String {
    let compact: Vec<char> = raw.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if compact.len() < 10 {
        return "[REDACTED_IBAN]".to_owned();
    }
    let country: String = compact[..2].iter().collect::<String>().to_ascii_uppercase();
    let tail: String = compact[compact.len() - 4..].iter().collect();
    format!("{country}** **** **** {tail}")
}

/// Masks a phone number keeping country prefix `+` (if present) and trailing `2` digits.
pub fn mask_phone(raw: &str) -> String {
    let trimmed = raw.trim();
    let has_plus = trimmed.starts_with('+');
    let digits: Vec<char> = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 6 {
        return "[REDACTED_PHONE]".to_owned();
    }
    let tail: String = digits[digits.len() - 2..].iter().collect();
    if has_plus {
        format!("+***-***-**{tail}")
    } else {
        format!("***-***-**{tail}")
    }
}

/// Scans a JSON payload and replaces string/scalar values of sensitive PII or secret keys
/// (`password`, `secret`, `token`, `ssn`, `tax_id`, `iban`, `card_number`, `cvv`, `authorization`,
/// `api_key`, etc.) with `"[REDACTED]"` while keeping valid JSON structure intact.
pub fn redact_sensitive_json_fields(json: &str) -> String {
    let bytes = json.as_bytes();
    let mut out = String::with_capacity(json.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'"' {
            let Some((raw_str, unescaped, next_idx)) = scan_json_string(json, i) else {
                out.push_str(&json[i..]);
                break;
            };
            // Check whether this quoted string is an object key followed by `:`
            let mut ws = next_idx;
            while ws < bytes.len() && bytes[ws].is_ascii_whitespace() {
                ws += 1;
            }
            if ws < bytes.len() && bytes[ws] == b':' && is_sensitive_pii_or_secret_key(&unescaped) {
                out.push_str(raw_str);
                out.push_str(&json[next_idx..=ws]);
                let mut val_start = ws + 1;
                while val_start < bytes.len() && bytes[val_start].is_ascii_whitespace() {
                    out.push(bytes[val_start] as char);
                    val_start += 1;
                }
                if val_start < bytes.len() {
                    if bytes[val_start] == b'"' {
                        if let Some((_, _, after_val)) = scan_json_string(json, val_start) {
                            out.push_str("\"[REDACTED]\"");
                            i = after_val;
                            continue;
                        }
                    } else if matches!(bytes[val_start], b'0'..=b'9' | b'-') {
                        let mut end_num = val_start;
                        while end_num < bytes.len()
                            && matches!(
                                bytes[end_num],
                                b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'
                            )
                        {
                            end_num += 1;
                        }
                        out.push_str("\"[REDACTED]\"");
                        i = end_num;
                        continue;
                    } else if json[val_start..].starts_with("true")
                        && is_json_token_boundary(bytes.get(val_start + 4).copied())
                    {
                        out.push_str("\"[REDACTED]\"");
                        i = val_start + 4;
                        continue;
                    } else if json[val_start..].starts_with("false")
                        && is_json_token_boundary(bytes.get(val_start + 5).copied())
                    {
                        out.push_str("\"[REDACTED]\"");
                        i = val_start + 5;
                        continue;
                    } else if json[val_start..].starts_with("null")
                        && is_json_token_boundary(bytes.get(val_start + 4).copied())
                    {
                        out.push_str("null");
                        i = val_start + 4;
                        continue;
                    } else if matches!(bytes[val_start], b'[' | b'{') {
                        if let Some(after_container) = scan_balanced_json_container(json, val_start)
                        {
                            out.push_str("\"[REDACTED]\"");
                            i = after_container;
                            continue;
                        }
                    }
                }
                // Truncated or malformed value after sensitive key: advance without duplicating key.
                i = val_start;
                continue;
            }
            out.push_str(raw_str);
            i = next_idx;
        } else if let Some(ch) = json.get(i..).and_then(|s| s.chars().next()) {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn is_json_token_boundary(next_byte: Option<u8>) -> bool {
    match next_byte {
        None => true,
        Some(b) => b.is_ascii_whitespace() || matches!(b, b',' | b'}' | b']'),
    }
}

fn scan_balanced_json_container(src: &str, start_idx: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let open = *bytes.get(start_idx)?;
    let close = match open {
        b'[' => b']',
        b'{' => b'}',
        _ => return None,
    };
    let mut depth = 0usize;
    let mut i = start_idx;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let (_, _, after_str) = scan_json_string(src, i)?;
            i = after_str;
            continue;
        }
        if bytes[i] == open {
            depth += 1;
        } else if bytes[i] == close {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
        let ch = src.get(i..)?.chars().next()?;
        i += ch.len_utf8();
    }
    None
}

fn scan_json_string(src: &str, start_quote: usize) -> Option<(&str, String, usize)> {
    let bytes = src.as_bytes();
    if bytes.get(start_quote).copied() != Some(b'"') {
        return None;
    }
    let mut unescaped = String::new();
    let mut i = start_quote + 1;
    while i < bytes.len() {
        let ch = src[i..].chars().next()?;
        i += ch.len_utf8();
        if ch == '\\' {
            let esc = src.get(i..)?.chars().next()?;
            i += esc.len_utf8();
            unescaped.push(esc);
        } else if ch == '"' {
            return Some((&src[start_quote..i], unescaped, i));
        } else {
            unescaped.push(ch);
        }
    }
    None
}

fn is_sensitive_pii_or_secret_key(key: &str) -> bool {
    let k = key.trim().to_ascii_lowercase().replace('-', "_");
    matches!(
        k.as_str(),
        "password"
            | "passwd"
            | "pwd"
            | "secret"
            | "client_secret"
            | "token"
            | "access_token"
            | "refresh_token"
            | "id_token"
            | "api_key"
            | "apikey"
            | "authorization"
            | "ssn"
            | "tax_id"
            | "nif"
            | "dni"
            | "iban"
            | "card_number"
            | "pan"
            | "cvv"
            | "cvc"
            | "pin"
            | "credentials"
            | "private_key"
            | "client_key"
            | "session_secret"
            | "jwt_secret"
            | "cookie"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blind_index_hasher_separates_domains_normalizes_case_and_rotates_keys() {
        let v1 = BlindIndexHasher::new("v1", "blind-index-master-secret-v1-0001").unwrap();
        let email_idx_a = v1.compute_blind_index("users.email", "  Sergio@Linda.DEV ");
        let email_idx_b = v1.compute_blind_index("users.email", "sergio@linda.dev");
        let other_col = v1.compute_blind_index("suppliers.email", "sergio@linda.dev");

        assert_eq!(email_idx_a, email_idx_b);
        assert!(email_idx_a.starts_with("bidx_v1_"));
        // Same value in a different column domain yields a distinct token
        assert_ne!(email_idx_a, other_col);

        let v2 = BlindIndexHasher::new("v2", "blind-index-master-secret-v2-9999")
            .unwrap()
            .with_retiring_key("v1", "blind-index-master-secret-v1-0001")
            .unwrap();
        assert_eq!(
            v2.candidate_blind_indexes("users.email", "sergio@linda.dev")
                .len(),
            2
        );
        assert!(v2.matches_blind_index("users.email", "SERGIO@LINDA.DEV", &email_idx_a));
        assert!(!v2.matches_blind_index("users.email", "intruder@linda.dev", &email_idx_a));
    }

    #[test]
    fn masks_email_pan_iban_phone_and_sensitive_json_keys_without_breaking_json() {
        assert_eq!(mask_email("ada.lovelace@example.org"), "a***@example.org");
        assert_eq!(
            mask_payment_card("4111 1111 1111 4242"),
            "****-****-****-4242"
        );
        assert_eq!(
            mask_iban("ES91 2100 0418 4502 0005 1332"),
            "ES** **** **** 1332"
        );
        assert_eq!(mask_phone("+34 600 123 489"), "+***-***-**89");

        let raw_json = r#"{"user":"ada","password":"s3cr3t!\"quote","payment":{"card_number":"4111111111114242","cvv":987,"currency":"EUR"}}"#;
        let scrubbed = redact_sensitive_json_fields(raw_json);
        assert!(!scrubbed.contains("s3cr3t"));
        assert!(!scrubbed.contains("4111111111114242"));
        assert!(!scrubbed.contains("987"));
        assert!(scrubbed.contains(r#""user":"ada""#));
        assert!(scrubbed.contains(r#""currency":"EUR""#));
        assert!(scrubbed.contains(r#""password":"[REDACTED]""#));
        assert!(scrubbed.contains(r#""cvv":"[REDACTED]""#));
    }

    #[test]
    fn redacts_null_boolean_array_and_object_sensitive_json_values_without_duplicating_keys() {
        let raw_json = r#"{"password": null, "token": true, "secret": ["k1", "k2"], "api_key": {"nested": "top-secret"}, "user": "NIÑO"}"#;
        let scrubbed = redact_sensitive_json_fields(raw_json);

        assert!(
            !scrubbed.contains(r#""password": "password""#),
            "must never duplicate sensitive key on null value: {scrubbed}"
        );
        assert!(scrubbed.contains(r#""password": null"#), "got: {scrubbed}");
        assert!(
            scrubbed.contains(r#""token": "[REDACTED]""#),
            "got: {scrubbed}"
        );
        assert!(!scrubbed.contains("k1"), "array secret leaked: {scrubbed}");
        assert!(
            !scrubbed.contains("top-secret"),
            "object secret leaked: {scrubbed}"
        );
        assert!(scrubbed.contains(r#""user": "NIÑO""#), "got: {scrubbed}");

        let truncated = r#"{"password": "#;
        let scrubbed_trunc = redact_sensitive_json_fields(truncated);
        assert_eq!(scrubbed_trunc, r#"{"password": "#);
    }
}
