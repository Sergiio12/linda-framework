//! Pure-`std` RFC 6901 JSON Pointer, RFC 6902 JSON Patch, and RFC 7396 JSON Merge Patch
//! (`linda_core::rfc6902_json_patch`).
//!
//! Provides transactional, atomic `Test`/`Add`/`Remove`/`Replace`/`Move`/`Copy` patch
//! evaluation over canonical resource attribute maps, protected-path guards (`/id`,
//! `/tenant_id`, `/version`, `/created_at`), and depth bounds against DoS payloads.

use crate::architecture::DomainError;
use std::collections::BTreeMap;

/// IANA MIME type for RFC 6902 JSON Patch documents.
pub const APPLICATION_JSON_PATCH_CONTENT_TYPE: &str = "application/json-patch+json";

/// IANA MIME type for RFC 7396 JSON Merge Patch documents.
pub const APPLICATION_MERGE_PATCH_CONTENT_TYPE: &str = "application/merge-patch+json";

/// Maximum allowed reference token depth in an RFC 6901 JSON Pointer (`16`).
pub const MAX_JSON_POINTER_DEPTH: usize = 16;

/// Validated RFC 6901 JSON Pointer (`""` root or `"/a/b/0"` with `~1` -> `/` and `~0` -> `~` decoding).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct JsonPointer {
    canonical: String,
    tokens: Vec<String>,
}

impl JsonPointer {
    /// Parses and validates an RFC 6901 pointer string.
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        if raw.is_empty() {
            return Ok(Self {
                canonical: String::new(),
                tokens: Vec::new(),
            });
        }
        if !raw.starts_with('/') {
            return Err(DomainError::validation(
                "json_pointer.missing_leading_slash",
                format!("RFC 6901 JSON Pointer `{raw}` must be empty or start with `/`"),
            ));
        }

        let mut tokens = Vec::new();
        for seg in raw[1..].split('/') {
            if tokens.len() >= MAX_JSON_POINTER_DEPTH {
                return Err(DomainError::validation(
                    "json_pointer.depth_exceeded",
                    format!("JSON Pointer exceeds max depth of {MAX_JSON_POINTER_DEPTH}"),
                ));
            }
            let decoded = decode_pointer_token(seg)?;
            tokens.push(decoded);
        }
        Ok(Self {
            canonical: raw.to_owned(),
            tokens,
        })
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.canonical
    }

    #[must_use]
    pub fn tokens(&self) -> &[String] {
        &self.tokens
    }

    /// Returns `true` if `self` equals `prefix` or is a strict descendant under `prefix`.
    #[must_use]
    pub fn starts_with_pointer(&self, prefix: &str) -> bool {
        self.canonical == prefix
            || (self.canonical.starts_with(prefix)
                && self.canonical.as_bytes().get(prefix.len()) == Some(&b'/'))
    }
}

fn decode_pointer_token(seg: &str) -> Result<String, DomainError> {
    let mut out = String::with_capacity(seg.len());
    let mut chars = seg.chars();
    while let Some(ch) = chars.next() {
        if ch == '~' {
            match chars.next() {
                Some('0') => out.push('~'),
                Some('1') => out.push('/'),
                _ => {
                    return Err(DomainError::validation(
                        "json_pointer.invalid_escape",
                        format!(
                            "Invalid `~` escape in RFC 6901 token `{seg}` (expected `~0` or `~1`)"
                        ),
                    ));
                }
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

/// Single RFC 6902 JSON Patch operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonPatchOp {
    Add {
        path: JsonPointer,
        value: String,
    },
    Remove {
        path: JsonPointer,
    },
    Replace {
        path: JsonPointer,
        value: String,
    },
    Move {
        from: JsonPointer,
        path: JsonPointer,
    },
    Copy {
        from: JsonPointer,
        path: JsonPointer,
    },
    Test {
        path: JsonPointer,
        value: String,
    },
}

impl JsonPatchOp {
    #[must_use]
    pub fn target_path(&self) -> &JsonPointer {
        match self {
            Self::Add { path, .. }
            | Self::Remove { path }
            | Self::Replace { path, .. }
            | Self::Move { path, .. }
            | Self::Copy { path, .. }
            | Self::Test { path, .. } => path,
        }
    }
}

/// Atomic sequence of RFC 6902 operations with immutable-path protection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonPatchDocument {
    ops: Vec<JsonPatchOp>,
}

impl JsonPatchDocument {
    /// Builds a bounded patch document (`1..=64` operations).
    pub fn new(ops: Vec<JsonPatchOp>) -> Result<Self, DomainError> {
        if ops.is_empty() || ops.len() > 64 {
            return Err(DomainError::validation(
                "json_patch.invalid_length",
                "RFC 6902 JSON Patch document must contain between 1 and 64 operations",
            ));
        }
        Ok(Self { ops })
    }

    #[must_use]
    pub fn operations(&self) -> &[JsonPatchOp] {
        &self.ops
    }

    /// Rejects any mutating operation (`Add`/`Remove`/`Replace`/`Move`/`Copy`) targeting `protected_prefixes`
    /// (e.g., `["/id", "/tenant_id", "/version", "/created_at"]`).
    pub fn ensure_protected_paths_untouched(
        &self,
        protected_prefixes: &[&str],
    ) -> Result<(), DomainError> {
        for op in &self.ops {
            if matches!(op, JsonPatchOp::Test { .. }) {
                continue;
            }
            let target = op.target_path();
            for &prot in protected_prefixes {
                if target.starts_with_pointer(prot) {
                    return Err(DomainError::forbidden(format!(
                        "RFC 6902 JSON Patch cannot mutate protected path `{}`",
                        target.as_str()
                    )));
                }
            }
            if let JsonPatchOp::Move { from, .. } = op {
                for &prot in protected_prefixes {
                    if from.starts_with_pointer(prot) {
                        return Err(DomainError::forbidden(format!(
                            "RFC 6902 JSON Patch cannot move protected path `{}`",
                            from.as_str()
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    /// Atomically applies all operations onto a clone of `resource` (`pointer -> scalar/JSON value`);
    /// if any `Test`, `Replace`, `Remove`, `Move`, or `Copy` fails, `resource` remains unchanged.
    pub fn apply_atomic(
        &self,
        resource: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, DomainError> {
        let mut working = resource.clone();
        for op in &self.ops {
            match op {
                JsonPatchOp::Add { path, value } => {
                    working.insert(path.as_str().to_owned(), value.clone());
                }
                JsonPatchOp::Remove { path } => {
                    if working.remove(path.as_str()).is_none() {
                        return Err(DomainError::validation(
                            "json_patch.path_not_found",
                            format!("Cannot remove non-existent path `{}`", path.as_str()),
                        ));
                    }
                }
                JsonPatchOp::Replace { path, value } => {
                    let slot = working.get_mut(path.as_str()).ok_or_else(|| {
                        DomainError::validation(
                            "json_patch.path_not_found",
                            format!("Cannot replace non-existent path `{}`", path.as_str()),
                        )
                    })?;
                    *slot = value.clone();
                }
                JsonPatchOp::Move { from, path } => {
                    if path.starts_with_pointer(from.as_str()) && path != from {
                        return Err(DomainError::validation(
                            "json_patch.cyclic_move",
                            "Cannot move a JSON Pointer into one of its own descendants",
                        ));
                    }
                    let val = working.remove(from.as_str()).ok_or_else(|| {
                        DomainError::validation(
                            "json_patch.from_not_found",
                            format!("Source path `{}` does not exist", from.as_str()),
                        )
                    })?;
                    working.insert(path.as_str().to_owned(), val);
                }
                JsonPatchOp::Copy { from, path } => {
                    let val = working.get(from.as_str()).cloned().ok_or_else(|| {
                        DomainError::validation(
                            "json_patch.from_not_found",
                            format!("Source path `{}` does not exist", from.as_str()),
                        )
                    })?;
                    working.insert(path.as_str().to_owned(), val);
                }
                JsonPatchOp::Test { path, value } => {
                    let actual = working.get(path.as_str()).ok_or_else(|| {
                        DomainError::conflict(
                            "json_patch.test_failed",
                            format!("RFC 6902 `test` failed: `{}` is missing", path.as_str()),
                        )
                    })?;
                    if actual != value {
                        return Err(DomainError::conflict(
                            "json_patch.test_failed",
                            format!(
                                "RFC 6902 `test` precondition mismatch at `{}`",
                                path.as_str()
                            ),
                        ));
                    }
                }
            }
        }
        Ok(working)
    }
}

/// Applies an RFC 7396 JSON Merge Patch delta (`Some(val)` upserts, `None` deletes key)
/// while honoring `protected_keys`.
pub fn apply_rfc7396_merge_patch_map(
    target: &BTreeMap<String, String>,
    delta: &BTreeMap<String, Option<String>>,
    protected_keys: &[&str],
) -> Result<BTreeMap<String, String>, DomainError> {
    let mut out = target.clone();
    for (k, maybe_val) in delta {
        if protected_keys.contains(&k.as_str()) {
            return Err(DomainError::forbidden(format!(
                "RFC 7396 Merge Patch cannot modify protected field `{k}`"
            )));
        }
        match maybe_val {
            Some(v) => {
                out.insert(k.clone(), v.clone());
            }
            None => {
                out.remove(k);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_rfc6901_tilde_escapes_and_applies_atomic_rfc6902_patch_with_rollback() {
        let ptr = JsonPointer::parse("/labels/env~1prod~0v2").expect("valid pointer");
        assert_eq!(ptr.tokens(), &["labels", "env/prod~v2"]);
        assert!(JsonPointer::parse("missing_slash").is_err());
        assert!(JsonPointer::parse("/bad~2escape").is_err());

        let mut base = BTreeMap::new();
        base.insert("/id".to_owned(), "ord-1".to_owned());
        base.insert("/version".to_owned(), "3".to_owned());
        base.insert("/status".to_owned(), "DRAFT".to_owned());
        base.insert("/temp_note".to_owned(), "review".to_owned());

        let doc = JsonPatchDocument::new(vec![
            JsonPatchOp::Test {
                path: JsonPointer::parse("/version").unwrap(),
                value: "3".to_owned(),
            },
            JsonPatchOp::Replace {
                path: JsonPointer::parse("/status").unwrap(),
                value: "APPROVED".to_owned(),
            },
            JsonPatchOp::Move {
                from: JsonPointer::parse("/temp_note").unwrap(),
                path: JsonPointer::parse("/audit_note").unwrap(),
            },
        ])
        .unwrap();

        doc.ensure_protected_paths_untouched(&["/id", "/tenant_id", "/version"])
            .expect("test on /version is allowed");

        let updated = doc.apply_atomic(&base).expect("atomic patch succeeds");
        assert_eq!(updated.get("/status").unwrap(), "APPROVED");
        assert_eq!(updated.get("/audit_note").unwrap(), "review");
        assert!(!updated.contains_key("/temp_note"));

        // Failing `Test` rolls back earlier operations in the same patch!
        let failing = JsonPatchDocument::new(vec![
            JsonPatchOp::Replace {
                path: JsonPointer::parse("/status").unwrap(),
                value: "CORRUPTED".to_owned(),
            },
            JsonPatchOp::Test {
                path: JsonPointer::parse("/version").unwrap(),
                value: "999".to_owned(),
            },
        ])
        .unwrap();
        assert!(failing.apply_atomic(&base).is_err());
        assert_eq!(base.get("/status").unwrap(), "DRAFT");
    }

    #[test]
    fn blocks_protected_paths_in_rfc6902_and_rfc7396_merge_patch() {
        let forbidden = JsonPatchDocument::new(vec![JsonPatchOp::Replace {
            path: JsonPointer::parse("/tenant_id").unwrap(),
            value: "other-tenant".to_owned(),
        }])
        .unwrap();
        assert!(forbidden
            .ensure_protected_paths_untouched(&["/id", "/tenant_id"])
            .is_err());

        let mut base = BTreeMap::new();
        base.insert("id".to_owned(), "1".to_owned());
        base.insert("title".to_owned(), "Old".to_owned());
        base.insert("legacy".to_owned(), "drop-me".to_owned());

        let mut delta = BTreeMap::new();
        delta.insert("title".to_owned(), Some("New".to_owned()));
        delta.insert("legacy".to_owned(), None);

        let merged = apply_rfc7396_merge_patch_map(&base, &delta, &["id"]).unwrap();
        assert_eq!(merged.get("title").unwrap(), "New");
        assert!(!merged.contains_key("legacy"));

        delta.insert("id".to_owned(), Some("2".to_owned()));
        assert!(apply_rfc7396_merge_patch_map(&base, &delta, &["id"]).is_err());
    }
}
