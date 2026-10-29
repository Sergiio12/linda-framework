//! Clean Architecture object/blob storage port, Windows 10 NTFS-safe object keys,
//! SHA-256 content addressing, and HMAC-SHA256 presigned URL verification
//! (`linda_core::blob_storage`).

use crate::architecture::DomainError;
use crate::http_cache::EntityTag;
use crate::security_policy::constant_time_eq;
use crate::webhook::{hmac_sha256, sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::RwLock;

/// Maximum UTF-8 byte length permitted in a [`BlobObjectKey`].
pub const MAX_BLOB_KEY_BYTES: usize = 512;

/// Default maximum payload size (`64 MiB`) accepted by [`InMemoryBlobStore`].
pub const DEFAULT_MAX_BLOB_OBJECT_BYTES: usize = 64 * 1024 * 1024;

/// Minimum secret byte length (`128 bits`) required by [`PresignedBlobSigner`].
pub const MIN_BLOB_SIGNING_SECRET_BYTES: usize = 16;

/// Validated hierarchical object key safe across S3/GCS/Azure Blob and Windows 10 NTFS.
///
/// Rejects path traversal (`..`, `.`), backslashes (`\`), NTFS Alternate Data Stream
/// colons (`:`), trailing dots or spaces on path segments, and Win32 reserved DOS
/// device stems (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlobObjectKey(String);

impl BlobObjectKey {
    /// Parses and validates an object key such as `"tenants/acme/invoices/inv-2026-01.pdf"`.
    pub fn parse(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let s = raw.as_ref();
        if s.is_empty() {
            return Err(DomainError::validation(
                "blob.key_empty",
                "blob object key must not be empty",
            ));
        }
        if s.len() > MAX_BLOB_KEY_BYTES {
            return Err(DomainError::validation(
                "blob.key_too_long",
                format!(
                    "blob object key length {} exceeds maximum {} bytes",
                    s.len(),
                    MAX_BLOB_KEY_BYTES
                ),
            ));
        }
        if s.starts_with('/') || s.ends_with('/') {
            return Err(DomainError::validation(
                "blob.key_leading_or_trailing_slash",
                "blob object key must not start or end with `/`",
            ));
        }
        for ch in s.chars() {
            if ch.is_control() || matches!(ch, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                return Err(DomainError::validation(
                    "blob.key_unsafe_character",
                    format!("blob object key contains unsafe filesystem character `{ch}`"),
                ));
            }
        }
        for segment in s.split('/') {
            if segment.is_empty() || segment == "." || segment == ".." {
                return Err(DomainError::validation(
                    "blob.key_traversal",
                    "blob object key must not contain empty, `.`, or `..` segments",
                ));
            }
            if segment.ends_with('.') || segment.ends_with(' ') {
                return Err(DomainError::validation(
                    "blob.key_ntfs_trailing_dot_or_space",
                    "blob object key segment must not end with `.` or space (unsafe on Windows 10 NTFS)",
                ));
            }
            let stem = segment.split('.').next().unwrap_or(segment);
            if is_reserved_ntfs_stem(stem) {
                return Err(DomainError::validation(
                    "blob.key_reserved_ntfs_device",
                    format!(
                        "blob object key segment `{segment}` uses reserved Windows 10 DOS device stem"
                    ),
                ));
            }
        }
        Ok(Self(s.to_owned()))
    }

    /// Canonical `/`-delimited object key string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BlobObjectKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_reserved_ntfs_stem(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Write payload passed to [`BlobStoragePort::put_object`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobPutRequest {
    pub key: BlobObjectKey,
    pub content_type: String,
    pub bytes: Vec<u8>,
    pub expected_sha256_hex: Option<String>,
    pub uploaded_at_millis: u64,
}

impl BlobPutRequest {
    /// Creates an upload request for `key` with explicit MIME `content_type`.
    pub fn new(
        key: BlobObjectKey,
        content_type: impl Into<String>,
        bytes: Vec<u8>,
        uploaded_at_millis: u64,
    ) -> Self {
        let ct = content_type.into();
        Self {
            key,
            content_type: if ct.trim().is_empty() {
                "application/octet-stream".to_owned()
            } else {
                ct.trim().to_owned()
            },
            bytes,
            expected_sha256_hex: None,
            uploaded_at_millis,
        }
    }

    /// Requires the uploaded payload to match `sha256_hex` (`64` hex characters).
    pub fn with_expected_sha256(mut self, sha256_hex: impl Into<String>) -> Self {
        self.expected_sha256_hex = Some(sha256_hex.into().trim().to_ascii_lowercase());
        self
    }
}

/// Content-addressed metadata returned by [`BlobStoragePort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobMetadata {
    pub key: BlobObjectKey,
    pub content_type: String,
    pub size_bytes: usize,
    pub sha256_hex: String,
    pub etag: EntityTag,
    pub uploaded_at_millis: u64,
}

/// Retrieved object metadata and raw bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBlob {
    pub metadata: BlobMetadata,
    pub bytes: Vec<u8>,
}

/// Clean Architecture outbound port for object / file / attachment storage.
pub trait BlobStoragePort: Send + Sync {
    /// Stores `request` after verifying size limits and optional SHA-256 checksum.
    fn put_object(&self, request: BlobPutRequest) -> Result<BlobMetadata, DomainError>;

    /// Fetches object metadata without transferring payload bytes.
    fn head_object(&self, key: &BlobObjectKey) -> Result<Option<BlobMetadata>, DomainError>;

    /// Fetches both metadata and payload bytes for `key`.
    fn get_object(&self, key: &BlobObjectKey) -> Result<Option<StoredBlob>, DomainError>;

    /// Deletes `key`, returning `true` when an existing object was removed.
    fn delete_object(&self, key: &BlobObjectKey) -> Result<bool, DomainError>;

    /// Lists object metadata sorted lexicographically under `prefix` up to `limit`.
    fn list_prefix(&self, prefix: &str, limit: usize) -> Result<Vec<BlobMetadata>, DomainError>;
}

/// Thread-safe in-memory [`BlobStoragePort`] enforcing payload size budgets and SHA-256 digests.
pub struct InMemoryBlobStore {
    max_object_bytes: usize,
    objects: RwLock<BTreeMap<BlobObjectKey, StoredBlob>>,
}

impl Default for InMemoryBlobStore {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_BLOB_OBJECT_BYTES)
    }
}

impl InMemoryBlobStore {
    /// Creates an empty blob store rejecting payloads larger than `max_object_bytes`.
    pub const fn new(max_object_bytes: usize) -> Self {
        Self {
            max_object_bytes,
            objects: RwLock::new(BTreeMap::new()),
        }
    }

    /// Configured maximum object size in bytes.
    pub const fn max_object_bytes(&self) -> usize {
        self.max_object_bytes
    }

    /// Total stored objects.
    pub fn len(&self) -> usize {
        self.objects.read().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Returns `true` when no objects are stored.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl BlobStoragePort for InMemoryBlobStore {
    fn put_object(&self, request: BlobPutRequest) -> Result<BlobMetadata, DomainError> {
        if request.bytes.len() > self.max_object_bytes {
            return Err(DomainError::validation(
                "blob.payload_too_large",
                format!(
                    "blob payload size {} exceeds maximum {} bytes",
                    request.bytes.len(),
                    self.max_object_bytes
                ),
            ));
        }
        let digest_hex = hex_lower(&sha256(&request.bytes));
        if let Some(expected) = &request.expected_sha256_hex {
            if !constant_time_eq(digest_hex.as_bytes(), expected.as_bytes()) {
                return Err(DomainError::validation(
                    "blob.checksum_mismatch",
                    "uploaded blob SHA-256 digest did not match expected_sha256_hex",
                ));
            }
        }
        let etag = EntityTag::from_payload_sha256(&request.bytes);
        let metadata = BlobMetadata {
            key: request.key.clone(),
            content_type: request.content_type,
            size_bytes: request.bytes.len(),
            sha256_hex: digest_hex,
            etag,
            uploaded_at_millis: request.uploaded_at_millis,
        };
        let stored = StoredBlob {
            metadata: metadata.clone(),
            bytes: request.bytes,
        };
        let mut guard = self.objects.write().unwrap_or_else(|e| e.into_inner());
        guard.insert(request.key, stored);
        Ok(metadata)
    }

    fn head_object(&self, key: &BlobObjectKey) -> Result<Option<BlobMetadata>, DomainError> {
        let guard = self.objects.read().unwrap_or_else(|e| e.into_inner());
        Ok(guard.get(key).map(|o| o.metadata.clone()))
    }

    fn get_object(&self, key: &BlobObjectKey) -> Result<Option<StoredBlob>, DomainError> {
        let guard = self.objects.read().unwrap_or_else(|e| e.into_inner());
        Ok(guard.get(key).cloned())
    }

    fn delete_object(&self, key: &BlobObjectKey) -> Result<bool, DomainError> {
        let mut guard = self.objects.write().unwrap_or_else(|e| e.into_inner());
        Ok(guard.remove(key).is_some())
    }

    fn list_prefix(&self, prefix: &str, limit: usize) -> Result<Vec<BlobMetadata>, DomainError> {
        let cap = limit.max(1);
        let guard = self.objects.read().unwrap_or_else(|e| e.into_inner());
        Ok(guard
            .iter()
            .filter(|(k, _)| k.as_str().starts_with(prefix))
            .take(cap)
            .map(|(_, v)| v.metadata.clone())
            .collect())
    }
}

/// Query parameters emitted for an expiring HMAC-SHA256 presigned blob operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedBlobUrlParams {
    pub expires_at_secs: u64,
    pub signature_hex: String,
}

impl SignedBlobUrlParams {
    /// Formats `expires=<ts>&sig=<hex>` suitable for appending to a download/upload URL.
    pub fn to_query_string(&self) -> String {
        format!(
            "expires={}&sig={}",
            self.expires_at_secs, self.signature_hex
        )
    }
}

/// Pure-`std` HMAC-SHA256 signer and constant-time verifier for expiring blob URLs.
#[derive(Clone)]
pub struct PresignedBlobSigner {
    active_secret: Vec<u8>,
    retiring_secret: Option<Vec<u8>>,
}

impl fmt::Debug for PresignedBlobSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PresignedBlobSigner")
            .field("active_secret", &"[REDACTED]")
            .field("has_retiring_secret", &self.retiring_secret.is_some())
            .finish()
    }
}

impl PresignedBlobSigner {
    /// Creates a presigned URL signer requiring at least [`MIN_BLOB_SIGNING_SECRET_BYTES`].
    pub fn new(secret: impl AsRef<[u8]>) -> Result<Self, DomainError> {
        let bytes = secret.as_ref();
        if bytes.len() < MIN_BLOB_SIGNING_SECRET_BYTES {
            return Err(DomainError::validation(
                "blob.signing_secret_too_short",
                format!(
                    "blob signing secret must be at least {} bytes",
                    MIN_BLOB_SIGNING_SECRET_BYTES
                ),
            ));
        }
        Ok(Self {
            active_secret: bytes.to_vec(),
            retiring_secret: None,
        })
    }

    /// Registers a retiring secret accepted during zero-downtime key rotation.
    pub fn with_retiring_secret(mut self, secret: impl AsRef<[u8]>) -> Result<Self, DomainError> {
        let bytes = secret.as_ref();
        if bytes.len() < MIN_BLOB_SIGNING_SECRET_BYTES {
            return Err(DomainError::validation(
                "blob.signing_secret_too_short",
                format!(
                    "retiring blob signing secret must be at least {} bytes",
                    MIN_BLOB_SIGNING_SECRET_BYTES
                ),
            ));
        }
        self.retiring_secret = Some(bytes.to_vec());
        Ok(self)
    }

    /// Signs `(http_method, key, expires_at_secs)` with the active secret.
    pub fn sign_query_params(
        &self,
        http_method: &str,
        key: &BlobObjectKey,
        expires_at_secs: u64,
    ) -> SignedBlobUrlParams {
        let canonical = canonical_presign_payload(http_method, key.as_str(), expires_at_secs);
        let mac = hmac_sha256(&self.active_secret, canonical.as_bytes());
        SignedBlobUrlParams {
            expires_at_secs,
            signature_hex: hex_lower(&mac),
        }
    }

    /// Verifies signature authenticity and expiration (`now_secs <= expires_at_secs`) in constant time.
    pub fn verify_signed_query(
        &self,
        http_method: &str,
        key: &BlobObjectKey,
        expires_at_secs: u64,
        signature_hex: &str,
        now_secs: u64,
    ) -> Result<(), DomainError> {
        if now_secs > expires_at_secs {
            return Err(DomainError::forbidden("presigned blob URL has expired"));
        }
        let canonical = canonical_presign_payload(http_method, key.as_str(), expires_at_secs);
        let candidate = signature_hex.trim().to_ascii_lowercase();
        let active_hex = hex_lower(&hmac_sha256(&self.active_secret, canonical.as_bytes()));
        let mut matched = constant_time_eq(active_hex.as_bytes(), candidate.as_bytes());
        if let Some(prev) = &self.retiring_secret {
            let prev_hex = hex_lower(&hmac_sha256(prev, canonical.as_bytes()));
            matched |= constant_time_eq(prev_hex.as_bytes(), candidate.as_bytes());
        }
        if !matched {
            return Err(DomainError::forbidden(
                "presigned blob URL signature is invalid",
            ));
        }
        Ok(())
    }
}

fn canonical_presign_payload(http_method: &str, object_key: &str, expires_at_secs: u64) -> String {
    format!(
        "linda-blob-v1\n{}\n{}\n{}",
        http_method.trim().to_ascii_uppercase(),
        object_key,
        expires_at_secs
    )
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_object_key_blocks_traversal_ads_and_windows10_dos_devices() {
        let valid = BlobObjectKey::parse("tenants/acme/reports/2026-q4.pdf").expect("valid key");
        assert_eq!(valid.as_str(), "tenants/acme/reports/2026-q4.pdf");

        for unsafe_key in [
            "",
            "/leading/slash.txt",
            "trailing/slash/",
            "tenants/../secrets.toml",
            r"windows\backslash.pdf",
            "ntfs:ads_stream",
            "tenants/NUL.pdf",
            "tenants/com1/data.bin",
            "tenants/trailingdot./file.txt",
        ] {
            assert!(
                BlobObjectKey::parse(unsafe_key).is_err(),
                "expected `{unsafe_key}` to be rejected"
            );
        }
    }

    #[test]
    fn blob_store_verifies_sha256_budgets_and_presigned_urls_with_key_rotation() {
        let store = InMemoryBlobStore::new(32);
        let key = BlobObjectKey::parse("invoices/inv-01.txt").expect("key");
        let payload = b"total=199.95 EUR".to_vec();
        let expected_sha = hex_lower(&sha256(&payload));

        let meta = store
            .put_object(
                BlobPutRequest::new(
                    key.clone(),
                    "text/plain",
                    payload.clone(),
                    1_700_000_000_000,
                )
                .with_expected_sha256(&expected_sha),
            )
            .expect("put valid blob");
        assert_eq!(meta.size_bytes, payload.len());
        assert_eq!(meta.sha256_hex, expected_sha);
        assert_eq!(store.list_prefix("invoices/", 10).unwrap().len(), 1);

        //Tampered checksum or oversize upload rejected
        assert!(store
            .put_object(
                BlobPutRequest::new(key.clone(), "text/plain", b"tampered".to_vec(), 1)
                    .with_expected_sha256(&expected_sha),
            )
            .is_err());
        assert!(store
            .put_object(BlobPutRequest::new(
                key.clone(),
                "text/plain",
                vec![0u8; 64],
                1
            ))
            .is_err());

        // Presigned URL verification + key rotation + expiry
        let old_signer = PresignedBlobSigner::new("old-signing-secret-0123456789").unwrap();
        let rotated = PresignedBlobSigner::new("new-signing-secret-9876543210")
            .unwrap()
            .with_retiring_secret("old-signing-secret-0123456789")
            .unwrap();
        let signed = old_signer.sign_query_params("GET", &key, 2_000);
        assert!(rotated
            .verify_signed_query(
                "GET",
                &key,
                signed.expires_at_secs,
                &signed.signature_hex,
                1_999
            )
            .is_ok());
        // Method mismatch & expiry both fail
        assert!(rotated
            .verify_signed_query(
                "PUT",
                &key,
                signed.expires_at_secs,
                &signed.signature_hex,
                1_999
            )
            .is_err());
        assert!(rotated
            .verify_signed_query(
                "GET",
                &key,
                signed.expires_at_secs,
                &signed.signature_hex,
                2_001
            )
            .is_err());
    }
}
