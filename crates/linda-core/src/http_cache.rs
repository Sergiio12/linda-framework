//! Pure-`std` RFC 9110 HTTP `ETag`, `If-None-Match` (`304 Not Modified`),
//! `If-Match` (`412 Precondition Failed` optimistic concurrency), and
//! `Cache-Control` policy builders (`linda_core::http_cache`).

use crate::webhook::sha256;
use std::fmt;

/// RFC 9110 §8.8.3 HTTP Entity Tag (`"opaque"` strong validator or `W/"opaque"` weak validator).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntityTag {
    weak: bool,
    tag: String,
}

impl EntityTag {
    /// Creates a strong `ETag` (`"<tag>"`), stripping surrounding quotes if supplied.
    pub fn strong(tag: impl Into<String>) -> Self {
        Self {
            weak: false,
            tag: sanitize_etag_token(&tag.into()),
        }
    }

    /// Creates a weak `ETag` (`W/"<tag>"`), stripping surrounding quotes if supplied.
    pub fn weak(tag: impl Into<String>) -> Self {
        Self {
            weak: true,
            tag: sanitize_etag_token(&tag.into()),
        }
    }

    /// Computes a deterministic strong `ETag` from raw response bytes using the
    /// first 128 bits (`32` hex chars) of FIPS 180-4 SHA-256.
    #[must_use]
    pub fn from_payload_sha256(payload: &[u8]) -> Self {
        let digest = sha256(payload);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut tag = String::with_capacity(32);
        for &b in &digest[..16] {
            tag.push(HEX[(b >> 4) as usize] as char);
            tag.push(HEX[(b & 0x0f) as usize] as char);
        }
        Self { weak: false, tag }
    }

    /// Computes a strong `ETag` representing an aggregate root's optimistic version (`"v<version>-<id>"`).
    #[must_use]
    pub fn from_aggregate_version(aggregate_id: &str, version: u64) -> Self {
        Self::strong(format!("v{version}-{}", sanitize_etag_token(aggregate_id)))
    }

    /// Parses a single RFC 9110 `entity-tag` (`"abc"` or `W/"abc"`).
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let (weak, rest) = if let Some(after_w) = trimmed.strip_prefix("W/") {
            (true, after_w.trim())
        } else {
            (false, trimmed)
        };
        let inner = rest.strip_prefix('"')?.strip_suffix('"')?;
        if inner.bytes().any(|b| b == b'"' || b < 0x21 || b == 0x7f) {
            return None;
        }
        Some(Self {
            weak,
            tag: inner.to_owned(),
        })
    }

    pub const fn is_weak(&self) -> bool {
        self.weak
    }

    pub fn opaque_tag(&self) -> &str {
        &self.tag
    }

    /// RFC 9110 §8.8.3.2 strong comparison: both tags must be strong and byte-identical.
    #[must_use]
    pub fn strong_eq(&self, other: &Self) -> bool {
        !self.weak && !other.weak && self.tag == other.tag
    }

    /// RFC 9110 §8.8.3.2 weak comparison: opaque tags match regardless of `W/` prefix.
    #[must_use]
    pub fn weak_eq(&self, other: &Self) -> bool {
        self.tag == other.tag
    }

    /// Formats as a valid HTTP `ETag` header value (`"..."` or `W/"..."`).
    #[must_use]
    pub fn to_header_value(&self) -> String {
        if self.weak {
            format!("W/\"{}\"", self.tag)
        } else {
            format!("\"{}\"", self.tag)
        }
    }
}

impl fmt::Display for EntityTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_header_value())
    }
}

fn sanitize_etag_token(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .chars()
        .filter(|c| c.is_ascii_graphic() && *c != '"' && *c != '\\')
        .collect()
}

/// Evaluates RFC 9110 §13.1.2 `If-None-Match` using **weak comparison**.
///
/// Returns `true` when the client already holds a fresh representation (`304 Not Modified`).
#[must_use]
pub fn matches_if_none_match(header_value: &str, current: &EntityTag) -> bool {
    let trimmed = header_value.trim();
    if trimmed == "*" {
        return true;
    }
    split_etag_list(trimmed)
        .into_iter()
        .filter_map(EntityTag::parse)
        .any(|candidate| candidate.weak_eq(current))
}

/// Evaluates RFC 9110 §13.1.1 `If-Match` using **strong comparison**.
///
/// Returns `true` when the precondition holds and the mutation may proceed;
/// returns `false` when optimistic concurrency fails (`412 Precondition Failed`).
#[must_use]
pub fn satisfies_if_match(header_value: &str, current: &EntityTag) -> bool {
    let trimmed = header_value.trim();
    if trimmed == "*" {
        return true;
    }
    split_etag_list(trimmed)
        .into_iter()
        .filter_map(EntityTag::parse)
        .any(|candidate| candidate.strong_eq(current))
}

fn split_etag_list(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_quotes = false;
    let mut start = 0;
    for (idx, b) in raw.bytes().enumerate() {
        if b == b'"' {
            in_quotes = !in_quotes;
        } else if b == b',' && !in_quotes {
            let item = raw[start..idx].trim();
            if !item.is_empty() {
                out.push(item);
            }
            start = idx + 1;
        }
    }
    let tail = raw[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

/// Declarative RFC 9111 `Cache-Control` response header builder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheControlPolicy {
    directive: String,
}

impl CacheControlPolicy {
    /// Sensitive or dynamic responses that must never be stored (`no-store`).
    #[must_use]
    pub fn no_store() -> Self {
        Self {
            directive: "no-store".to_owned(),
        }
    }

    /// Per-user/authenticated cacheable response (`private, no-cache` or `private, max-age=N`).
    #[must_use]
    pub fn private_max_age(max_age_secs: u64) -> Self {
        Self {
            directive: format!("private, max-age={max_age_secs}, must-revalidate"),
        }
    }

    /// Public cacheable representation with optional `stale-while-revalidate` window.
    #[must_use]
    pub fn public_max_age(max_age_secs: u64, stale_while_revalidate_secs: Option<u64>) -> Self {
        let directive = match stale_while_revalidate_secs {
            Some(swr) => format!("public, max-age={max_age_secs}, stale-while-revalidate={swr}"),
            None => format!("public, max-age={max_age_secs}"),
        };
        Self { directive }
    }

    pub fn as_str(&self) -> &str {
        &self.directive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_rfc9110_if_none_match_weak_and_if_match_strong_preconditions() {
        let strong_v3 = EntityTag::from_aggregate_version("ord-55", 3);
        assert_eq!(strong_v3.to_header_value(), "\"v3-ord-55\"");

        // If-None-Match uses weak comparison: W/"v3-ord-55" matches strong "v3-ord-55" -> 304!
        assert!(matches_if_none_match(
            "\"v1-ord-55\", W/\"v3-ord-55\"",
            &strong_v3
        ));
        assert!(!matches_if_none_match("\"v2-ord-55\"", &strong_v3));
        assert!(matches_if_none_match("*", &strong_v3));

        // If-Match uses strong comparison: W/"v3-ord-55" MUST NOT satisfy optimistic lock!
        assert!(!satisfies_if_match("W/\"v3-ord-55\"", &strong_v3));
        assert!(satisfies_if_match(
            "\"v2-ord-55\", \"v3-ord-55\"",
            &strong_v3
        ));

        let payload_etag = EntityTag::from_payload_sha256(br#"{"status":"UP"}"#);
        assert_eq!(payload_etag.opaque_tag().len(), 32);
        assert_eq!(
            CacheControlPolicy::public_max_age(60, Some(120)).as_str(),
            "public, max-age=60, stale-while-revalidate=120"
        );
    }
}
