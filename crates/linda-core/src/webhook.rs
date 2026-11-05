//! Zero-dependency FIPS 180-4 SHA-256, RFC 2104 HMAC-SHA256, and replay-safe
//! Standard Webhooks (`v1,<hex>`) signer and constant-time verifier with
//! zero-downtime dual-secret rotation.
//!
//! Canonical signed payload follows Standard Webhooks:
//! `"{webhook_id}.{webhook_timestamp}.{raw_body_bytes}"`.

use crate::security_policy::constant_time_eq;
use std::fmt;

/// Default maximum clock skew (`5` minutes = `300` seconds) tolerated on inbound webhooks.
pub const DEFAULT_WEBHOOK_TOLERANCE_SECS: u64 = 300;

/// Minimum signing secret length (`16` bytes = `128` bits) enforced for HMAC-SHA256 keys.
pub const MIN_WEBHOOK_SECRET_BYTES: usize = 16;

/// Header names used by outbound and inbound signed webhooks.
pub const WEBHOOK_ID_HEADER: &str = "webhook-id";
pub const WEBHOOK_TIMESTAMP_HEADER: &str = "webhook-timestamp";
pub const WEBHOOK_SIGNATURE_HEADER: &str = "webhook-signature";

/// Errors raised during webhook key setup, signing, or inbound verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebhookError {
    /// Signing secret is shorter than [`MIN_WEBHOOK_SECRET_BYTES`].
    SecretTooShort {
        min_bytes: usize,
        actual_bytes: usize,
    },
    /// `webhook-id` header is empty or contains `.` / control characters.
    InvalidWebhookId,
    /// `webhook-timestamp` header is missing or not a valid Unix second integer.
    InvalidTimestampHeader,
    /// `webhook-timestamp` lies outside `now_secs ± tolerance_secs` (replay protection).
    TimestampExpired {
        timestamp_secs: u64,
        now_secs: u64,
        tolerance_secs: u64,
    },
    /// `webhook-signature` header has no valid `v1,<64-hex>` entry.
    MalformedSignatureHeader,
    /// Constant-time HMAC-SHA256 comparison failed against all configured secrets.
    SignatureMismatch,
}

impl fmt::Display for WebhookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SecretTooShort {
                min_bytes,
                actual_bytes,
            } => write!(
                f,
                "webhook signing secret must be at least {min_bytes} bytes, got {actual_bytes}"
            ),
            Self::InvalidWebhookId => write!(f, "invalid or empty `webhook-id`"),
            Self::InvalidTimestampHeader => {
                write!(f, "invalid `webhook-timestamp` Unix seconds header")
            }
            Self::TimestampExpired {
                timestamp_secs,
                now_secs,
                tolerance_secs,
            } => write!(
                f,
                "webhook timestamp {timestamp_secs} outside replay window ({now_secs} +/- {tolerance_secs}s)"
            ),
            Self::MalformedSignatureHeader => {
                write!(f, "malformed `webhook-signature` header (expected `v1,<hex>`)")
            }
            Self::SignatureMismatch => write!(f, "webhook HMAC-SHA256 signature verification failed"),
        }
    }
}

impl std::error::Error for WebhookError {}

/// Outbound signed webhook header bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedWebhookHeaders {
    pub webhook_id: String,
    pub webhook_timestamp: String,
    /// Formatted `v1,<lowercase_hex_hmac_sha256>`.
    pub webhook_signature: String,
}

/// Outbound webhook HMAC-SHA256 signer.
#[derive(Clone)]
pub struct WebhookSigner {
    secret: Vec<u8>,
}

impl fmt::Debug for WebhookSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookSigner")
            .field("secret", &"<redacted>")
            .finish()
    }
}

impl WebhookSigner {
    /// Creates a validated HMAC-SHA256 signer (`secret.len() >= 16`).
    pub fn new(secret: impl AsRef<[u8]>) -> Result<Self, WebhookError> {
        let bytes = secret.as_ref();
        if bytes.len() < MIN_WEBHOOK_SECRET_BYTES {
            return Err(WebhookError::SecretTooShort {
                min_bytes: MIN_WEBHOOK_SECRET_BYTES,
                actual_bytes: bytes.len(),
            });
        }
        Ok(Self {
            secret: bytes.to_vec(),
        })
    }

    /// Signs `(webhook_id, timestamp_secs, body)` and returns canonical headers.
    pub fn sign(
        &self,
        webhook_id: &str,
        timestamp_secs: u64,
        body: &[u8],
    ) -> Result<SignedWebhookHeaders, WebhookError> {
        validate_webhook_id(webhook_id)?;
        let ts_str = timestamp_secs.to_string();
        let mac = compute_webhook_mac(&self.secret, webhook_id, &ts_str, body);
        Ok(SignedWebhookHeaders {
            webhook_id: webhook_id.to_owned(),
            webhook_timestamp: ts_str,
            webhook_signature: format!("v1,{}", hex_encode(&mac)),
        })
    }
}

/// Which key matched a verified inbound webhook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebhookKeyMatch {
    /// Matched the primary active secret.
    Active,
    /// Matched a retiring rotation secret (safe to log key-migration telemetry).
    Retiring,
}

/// Replay-safe, constant-time inbound webhook verifier supporting dual-key rotation.
#[derive(Clone)]
pub struct WebhookVerifier {
    active_secret: Vec<u8>,
    retiring_secret: Option<Vec<u8>>,
    tolerance_secs: u64,
}

impl fmt::Debug for WebhookVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookVerifier")
            .field("has_retiring_secret", &self.retiring_secret.is_some())
            .field("tolerance_secs", &self.tolerance_secs)
            .finish()
    }
}

impl WebhookVerifier {
    /// Creates a verifier with an active secret and [`DEFAULT_WEBHOOK_TOLERANCE_SECS`] (`300s`).
    pub fn new(active_secret: impl AsRef<[u8]>) -> Result<Self, WebhookError> {
        let bytes = active_secret.as_ref();
        if bytes.len() < MIN_WEBHOOK_SECRET_BYTES {
            return Err(WebhookError::SecretTooShort {
                min_bytes: MIN_WEBHOOK_SECRET_BYTES,
                actual_bytes: bytes.len(),
            });
        }
        Ok(Self {
            active_secret: bytes.to_vec(),
            retiring_secret: None,
            tolerance_secs: DEFAULT_WEBHOOK_TOLERANCE_SECS,
        })
    }

    /// Attaches a secondary retiring secret accepted during zero-downtime key rotation.
    pub fn with_retiring_secret(
        mut self,
        retiring_secret: impl AsRef<[u8]>,
    ) -> Result<Self, WebhookError> {
        let bytes = retiring_secret.as_ref();
        if bytes.len() < MIN_WEBHOOK_SECRET_BYTES {
            return Err(WebhookError::SecretTooShort {
                min_bytes: MIN_WEBHOOK_SECRET_BYTES,
                actual_bytes: bytes.len(),
            });
        }
        self.retiring_secret = Some(bytes.to_vec());
        Ok(self)
    }

    /// Configures the replay tolerance window in seconds.
    pub const fn with_tolerance_secs(mut self, tolerance_secs: u64) -> Self {
        self.tolerance_secs = tolerance_secs;
        self
    }

    /// Verifies replay freshness and constant-time HMAC-SHA256 authenticity.
    ///
    /// Multiple space-delimited signatures in `signature_header` (e.g.
    /// `"v1,aaa... v1,bbb..."` sent during rotation) are supported.
    pub fn verify(
        &self,
        webhook_id: &str,
        timestamp_header: &str,
        signature_header: &str,
        body: &[u8],
        now_secs: u64,
    ) -> Result<WebhookKeyMatch, WebhookError> {
        validate_webhook_id(webhook_id)?;
        let ts_clean = timestamp_header.trim();
        let timestamp_secs = ts_clean
            .parse::<u64>()
            .map_err(|_| WebhookError::InvalidTimestampHeader)?;

        let delta = now_secs.abs_diff(timestamp_secs);
        if delta > self.tolerance_secs {
            return Err(WebhookError::TimestampExpired {
                timestamp_secs,
                now_secs,
                tolerance_secs: self.tolerance_secs,
            });
        }

        let candidates = parse_v1_signatures(signature_header)?;
        let expected_active = compute_webhook_mac(&self.active_secret, webhook_id, ts_clean, body);
        let expected_retiring = self
            .retiring_secret
            .as_deref()
            .map(|sec| compute_webhook_mac(sec, webhook_id, ts_clean, body));

        let mut matched_active = false;
        let mut matched_retiring = false;
        for candidate in &candidates {
            if constant_time_eq(candidate, &expected_active) {
                matched_active = true;
            }
            if let Some(ret) = &expected_retiring {
                if constant_time_eq(candidate, ret) {
                    matched_retiring = true;
                }
            }
        }

        if matched_active {
            Ok(WebhookKeyMatch::Active)
        } else if matched_retiring {
            Ok(WebhookKeyMatch::Retiring)
        } else {
            Err(WebhookError::SignatureMismatch)
        }
    }
}

fn validate_webhook_id(id: &str) -> Result<(), WebhookError> {
    if id.is_empty()
        || id.len() > 128
        || id
            .bytes()
            .any(|b| b == b'.' || b.is_ascii_whitespace() || b.is_ascii_control())
    {
        return Err(WebhookError::InvalidWebhookId);
    }
    Ok(())
}

fn parse_v1_signatures(header: &str) -> Result<Vec<[u8; 32]>, WebhookError> {
    let mut out = Vec::new();
    for token in header.split_whitespace() {
        if let Some(hex_part) = token.strip_prefix("v1,") {
            let decoded = hex_decode_32(hex_part)?;
            out.push(decoded);
        }
    }
    if out.is_empty() {
        return Err(WebhookError::MalformedSignatureHeader);
    }
    Ok(out)
}

fn compute_webhook_mac(secret: &[u8], id: &str, ts: &str, body: &[u8]) -> [u8; 32] {
    let mut message = Vec::with_capacity(id.len() + ts.len() + body.len() + 2);
    message.extend_from_slice(id.as_bytes());
    message.push(b'.');
    message.extend_from_slice(ts.as_bytes());
    message.push(b'.');
    message.extend_from_slice(body);
    hmac_sha256(secret, &message)
}

/// Pure-`std` FIPS 180-4 SHA-256 digest (`32` bytes).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0_u32; 64];
        for (i, word_bytes) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([word_bytes[0], word_bytes[1], word_bytes[2], word_bytes[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut digest = [0_u8; 32];
    for (idx, word) in state.iter().enumerate() {
        digest[idx * 4..(idx + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// Pure-`std` RFC 2104 HMAC-SHA256 (`32` bytes).
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut key_block = [0_u8; 64];
    if key.len() > 64 {
        let hashed = sha256(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36_u8; 64];
    let mut opad = [0x5c_u8; 64];
    for i in 0..64 {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Vec::with_capacity(64 + message.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(message);
    let inner_digest = sha256(&inner);

    let mut outer = [0_u8; 96];
    outer[..64].copy_from_slice(&opad);
    outer[64..].copy_from_slice(&inner_digest);
    sha256(&outer)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode_32(hex: &str) -> Result<[u8; 32], WebhookError> {
    if hex.len() != 64 {
        return Err(WebhookError::MalformedSignatureHeader);
    }
    let mut out = [0_u8; 32];
    let bytes = hex.as_bytes();
    for i in 0..32 {
        let hi = nibble(bytes[i * 2])?;
        let lo = nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn nibble(b: u8) -> Result<u8, WebhookError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(WebhookError::MalformedSignatureHeader),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_and_hmac_sha256_match_official_nist_fips180_and_rfc4231_vectors() {
        // NIST FIPS 180-4 vector: SHA-256("abc")
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // RFC 4231 Test Case 2: HMAC-SHA256("Jefe", "what do ya want for nothing?")
        assert_eq!(
            hex_encode(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn webhook_signer_and_verifier_enforce_replay_window_and_dual_secret_rotation() {
        let old_secret = b"whsec_old_rotation_secret_key_0001";
        let new_secret = b"whsec_new_primary_secret_key_0002";

        let old_signer = WebhookSigner::new(old_secret).expect("old signer");
        let verifier = WebhookVerifier::new(new_secret)
            .expect("verifier")
            .with_retiring_secret(old_secret)
            .expect("retiring")
            .with_tolerance_secs(300);

        let payload = br#"{"event":"invoice.paid","amount_cents":19900}"#;
        let headers = old_signer
            .sign("msg_29Oct2026_01", 1_760_000_000, payload)
            .expect("sign");

        // Retiring key matches cleanly within tolerance
        let matched = verifier
            .verify(
                &headers.webhook_id,
                &headers.webhook_timestamp,
                &headers.webhook_signature,
                payload,
                1_760_000_120,
            )
            .expect("valid retiring signature");
        assert_eq!(matched, WebhookKeyMatch::Retiring);

        // Replay outside 300s window is rejected
        let replay = verifier.verify(
            &headers.webhook_id,
            &headers.webhook_timestamp,
            &headers.webhook_signature,
            payload,
            1_760_000_600,
        );
        assert!(matches!(replay, Err(WebhookError::TimestampExpired { .. })));

        // Payload tampering fails constant-time MAC check
        let tampered = verifier.verify(
            &headers.webhook_id,
            &headers.webhook_timestamp,
            &headers.webhook_signature,
            br#"{"event":"invoice.paid","amount_cents":999999}"#,
            1_760_000_120,
        );
        assert_eq!(tampered, Err(WebhookError::SignatureMismatch));
    }
}
