//! Pure-`std` RFC 6238 TOTP & RFC 4226 HOTP Multi-Factor Authentication (MFA),
//! RFC 4648 Base32 secret encoding, `otpauth://` provisioning URIs, replay-resistant
//! step guards, and HMAC-SHA256 hashed single-use recovery codes (`linda_core::totp_mfa`).

use crate::architecture::DomainError;
use crate::security_policy::constant_time_eq;
use crate::webhook::hmac_sha256;
use crate::websocket_frame::sha1_rfc6455;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, RwLock};

/// Default RFC 6238 TOTP time-step duration (`30` seconds).
pub const DEFAULT_TOTP_PERIOD_SECS: u64 = 30;

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// HMAC digest algorithm for RFC 6238 TOTP (`SHA1` default for Microsoft/Google Authenticator,
/// or `SHA256` for high-assurance hardware tokens).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TotpAlgorithm {
    #[default]
    Sha1,
    Sha256,
}

impl TotpAlgorithm {
    /// Canonical `otpauth://` `algorithm=` parameter name.
    pub const fn as_otpauth_param(self) -> &'static str {
        match self {
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
        }
    }
}

/// Immutable TOTP verification configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TotpConfig {
    pub algorithm: TotpAlgorithm,
    pub digits: u8,
    pub period_secs: u64,
    pub skew_steps: u8,
}

impl Default for TotpConfig {
    fn default() -> Self {
        Self {
            algorithm: TotpAlgorithm::Sha1,
            digits: 6,
            period_secs: DEFAULT_TOTP_PERIOD_SECS,
            skew_steps: 1,
        }
    }
}

impl TotpConfig {
    /// Validates `digits` (`6..=8`), `period_secs` (`15..=120`), and `skew_steps` (`0..=2`).
    pub fn new(
        algorithm: TotpAlgorithm,
        digits: u8,
        period_secs: u64,
        skew_steps: u8,
    ) -> Result<Self, DomainError> {
        if !(6..=8).contains(&digits) {
            return Err(DomainError::validation(
                "mfa.invalid_digits",
                "TOTP digits must be in 6..=8",
            ));
        }
        if !(15..=120).contains(&period_secs) {
            return Err(DomainError::validation(
                "mfa.invalid_period",
                "TOTP period_secs must be in 15..=120",
            ));
        }
        if skew_steps > 2 {
            return Err(DomainError::validation(
                "mfa.excessive_skew",
                "TOTP skew_steps must be <= 2",
            ));
        }
        Ok(Self {
            algorithm,
            digits,
            period_secs,
            skew_steps,
        })
    }
}

/// Encodes raw secret bytes into uppercase RFC 4648 Base32 without `=` padding
/// (the canonical format expected by `otpauth://` URIs).
pub fn base32_encode_unpadded(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity((raw.len() * 8).div_ceil(5));
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    for &byte in raw {
        buffer = (buffer << 8) | u32::from(byte);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1F) as usize;
            out.push(BASE32_ALPHABET[idx] as char);
        }
    }
    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1F) as usize;
        out.push(BASE32_ALPHABET[idx] as char);
    }
    out
}

/// Decodes an RFC 4648 Base32 secret (case-insensitive, tolerating optional `=`, spaces, or `-`).
pub fn base32_decode(encoded: &str) -> Result<Vec<u8>, DomainError> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;

    for ch in encoded.bytes() {
        if matches!(ch, b'=' | b' ' | b'-') {
            continue;
        }
        let val: u8 = match ch.to_ascii_uppercase() {
            b'A'..=b'Z' => ch.to_ascii_uppercase() - b'A',
            b'2'..=b'7' => 26 + (ch - b'2'),
            _ => {
                return Err(DomainError::validation(
                    "mfa.invalid_base32",
                    "Base32 secret contains characters outside A-Z and 2-7",
                ));
            }
        };
        buffer = (buffer << 5) | u32::from(val);
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xFF) as u8);
        }
    }
    if out.is_empty() {
        return Err(DomainError::validation(
            "mfa.empty_secret",
            "Base32 TOTP secret cannot be empty",
        ));
    }
    Ok(out)
}

/// Clean Architecture port preventing reuse of a verified TOTP time-step within its window
/// (RFC 6238 §5.2 one-time invariant).
pub trait MfaReplayGuard: Send + Sync {
    /// Atomically claims `time_step` for `subject_id`; fails if a step `>= time_step` was already used.
    fn claim_step(&self, subject_id: &str, time_step: u64) -> Result<(), DomainError>;
}

/// Thread-safe in-memory [`MfaReplayGuard`] tracking monotonically advancing TOTP steps per subject.
#[derive(Default)]
pub struct InMemoryMfaReplayGuard {
    last_steps: RwLock<BTreeMap<String, u64>>,
}

impl InMemoryMfaReplayGuard {
    pub fn new() -> Self {
        Self::default()
    }
}

impl MfaReplayGuard for InMemoryMfaReplayGuard {
    fn claim_step(&self, subject_id: &str, time_step: u64) -> Result<(), DomainError> {
        let mut guard = self
            .last_steps
            .write()
            .map_err(|_| DomainError::conflict("mfa.lock_poisoned", "MFA replay lock poisoned"))?;
        if let Some(&prev) = guard.get(subject_id) {
            if time_step <= prev {
                return Err(DomainError::unauthorized(
                    "TOTP code has already been used in this or a newer time window",
                ));
            }
        }
        guard.insert(subject_id.to_owned(), time_step);
        Ok(())
    }
}

/// RFC 6238 TOTP & RFC 4226 HOTP authenticator bound to a shared secret.
pub struct TotpAuthenticator {
    secret: Vec<u8>,
    config: TotpConfig,
}

impl std::fmt::Debug for TotpAuthenticator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TotpAuthenticator")
            .field("secret", &"[REDACTED]")
            .field("config", &self.config)
            .finish()
    }
}

impl TotpAuthenticator {
    /// Constructs a [`TotpAuthenticator`] requiring at least `10` bytes (`80` bits) of key material per RFC 4226 §4.
    pub fn new(secret: impl Into<Vec<u8>>, config: TotpConfig) -> Result<Self, DomainError> {
        let bytes = secret.into();
        if bytes.len() < 10 {
            return Err(DomainError::validation(
                "mfa.weak_secret",
                "TOTP shared secret must be at least 10 bytes (80 bits; 20 bytes / 160 bits recommended)",
            ));
        }
        Ok(Self {
            secret: bytes,
            config,
        })
    }

    /// Constructs a [`TotpAuthenticator`] from an RFC 4648 Base32 secret string.
    pub fn from_base32(base32_secret: &str, config: TotpConfig) -> Result<Self, DomainError> {
        let bytes = base32_decode(base32_secret)?;
        Self::new(bytes, config)
    }

    /// Underlying [`TotpConfig`].
    pub const fn config(&self) -> TotpConfig {
        self.config
    }

    /// Generates the RFC 4226 HOTP code for `counter`.
    pub fn generate_hotp(&self, counter: u64) -> String {
        let counter_bytes = counter.to_be_bytes();
        let mac: Vec<u8> = match self.config.algorithm {
            TotpAlgorithm::Sha1 => hmac_sha1(&self.secret, &counter_bytes).to_vec(),
            TotpAlgorithm::Sha256 => hmac_sha256(&self.secret, &counter_bytes).to_vec(),
        };
        let offset = (mac[mac.len() - 1] & 0x0f) as usize;
        let binary = ((u32::from(mac[offset]) & 0x7f) << 24)
            | (u32::from(mac[offset + 1]) << 16)
            | (u32::from(mac[offset + 2]) << 8)
            | u32::from(mac[offset + 3]);
        let modulus = 10u32.pow(u32::from(self.config.digits));
        let otp = binary % modulus;
        format!("{otp:0width$}", width = usize::from(self.config.digits))
    }

    /// Generates the RFC 6238 TOTP code at Unix timestamp `unix_secs`.
    pub fn generate_at(&self, unix_secs: u64) -> String {
        let step = unix_secs / self.config.period_secs;
        self.generate_hotp(step)
    }

    /// Verifies `candidate_code` in constant time across `[step - skew, step + skew]`,
    /// returning the matched `time_step` on success.
    pub fn verify_at(&self, candidate_code: &str, unix_secs: u64) -> Result<u64, DomainError> {
        let trimmed = candidate_code.trim();
        if trimmed.len() != usize::from(self.config.digits)
            || !trimmed.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(DomainError::unauthorized("Malformed or invalid TOTP code"));
        }
        let current_step = unix_secs / self.config.period_secs;
        let skew = u64::from(self.config.skew_steps);
        let min_step = current_step.saturating_sub(skew);
        let max_step = current_step.saturating_add(skew);

        let mut matched_step: Option<u64> = None;
        for step in min_step..=max_step {
            let expected = self.generate_hotp(step);
            if constant_time_eq(expected.as_bytes(), trimmed.as_bytes()) {
                matched_step = Some(step);
            }
        }
        matched_step.ok_or_else(|| DomainError::unauthorized("Invalid or expired TOTP code"))
    }

    /// Verifies `candidate_code` AND atomically claims the time-step in `replay_guard`.
    pub fn verify_once(
        &self,
        subject_id: &str,
        candidate_code: &str,
        unix_secs: u64,
        replay_guard: &dyn MfaReplayGuard,
    ) -> Result<u64, DomainError> {
        let step = self.verify_at(candidate_code, unix_secs)?;
        replay_guard.claim_step(subject_id, step)?;
        Ok(step)
    }

    /// Builds a Key Uri Format `otpauth://totp/<issuer>:<account>?secret=...` URI
    /// ready to be rendered as a QR code via `linda_core::qr` for Windows 10 / mobile authenticators.
    pub fn otpauth_uri(&self, issuer: &str, account_name: &str) -> Result<String, DomainError> {
        let iss = issuer.trim();
        let acc = account_name.trim();
        if iss.is_empty() || acc.is_empty() || iss.contains(':') {
            return Err(DomainError::validation(
                "mfa.invalid_otpauth_label",
                "Issuer and account_name must be non-empty and issuer must not contain `:`",
            ));
        }
        let secret_b32 = base32_encode_unpadded(&self.secret);
        let enc_iss = percent_encode_uri_component(iss);
        let enc_acc = percent_encode_uri_component(acc);
        Ok(format!(
            "otpauth://totp/{enc_iss}:{enc_acc}?secret={secret_b32}&issuer={enc_iss}&algorithm={}&digits={}&period={}",
            self.config.algorithm.as_otpauth_param(),
            self.config.digits,
            self.config.period_secs
        ))
    }
}

/// Single-use MFA backup recovery codes stored only as keyed `HMAC-SHA256` digests.
pub struct RecoveryCodeSet {
    pepper_key: Vec<u8>,
    remaining_digests_hex: Mutex<BTreeSet<String>>,
}

impl RecoveryCodeSet {
    /// Hashes each plaintext recovery code under `pepper_key` (`>= 16` bytes) and discards plaintext.
    pub fn from_plaintext_codes<I, S>(pepper_key: &[u8], codes: I) -> Result<Self, DomainError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        if pepper_key.len() < 16 {
            return Err(DomainError::validation(
                "mfa.weak_recovery_pepper",
                "Recovery code pepper key must be at least 16 bytes",
            ));
        }
        let mut set = BTreeSet::new();
        for code in codes {
            let norm = normalize_recovery_code(code.as_ref());
            if norm.len() < 8 {
                return Err(DomainError::validation(
                    "mfa.short_recovery_code",
                    "Each recovery code must contain at least 8 alphanumeric characters",
                ));
            }
            set.insert(hash_recovery_code(pepper_key, &norm));
        }
        Ok(Self {
            pepper_key: pepper_key.to_vec(),
            remaining_digests_hex: Mutex::new(set),
        })
    }

    /// Verifies and burns a single-use recovery code, returning remaining unused code count.
    pub fn redeem(&self, candidate: &str) -> Result<usize, DomainError> {
        let norm = normalize_recovery_code(candidate);
        let digest = hash_recovery_code(&self.pepper_key, &norm);
        let mut guard = self
            .remaining_digests_hex
            .lock()
            .map_err(|_| DomainError::conflict("mfa.lock_poisoned", "Recovery lock poisoned"))?;
        let matched = guard
            .iter()
            .find(|stored| constant_time_eq(stored.as_bytes(), digest.as_bytes()))
            .cloned();
        match matched {
            Some(key) => {
                guard.remove(&key);
                Ok(guard.len())
            }
            None => Err(DomainError::unauthorized(
                "Invalid or already-redeemed recovery code",
            )),
        }
    }
}

fn normalize_recovery_code(raw: &str) -> String {
    raw.bytes()
        .filter(|b| b.is_ascii_alphanumeric())
        .map(|b| (b.to_ascii_uppercase()) as char)
        .collect()
}

fn hash_recovery_code(pepper: &[u8], normalized: &str) -> String {
    let mac = hmac_sha256(
        pepper,
        format!("linda-mfa-recovery:{normalized}").as_bytes(),
    );
    let mut hex = String::with_capacity(64);
    for b in mac {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    const BLOCK_LEN: usize = 64;
    let mut k_block = [0u8; BLOCK_LEN];
    if key.len() > BLOCK_LEN {
        let hashed = sha1_rfc6455(key);
        k_block[..20].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = Vec::with_capacity(BLOCK_LEN + message.len());
    let mut opad = Vec::with_capacity(BLOCK_LEN + 20);
    for &kb in &k_block {
        ipad.push(kb ^ 0x36);
        opad.push(kb ^ 0x5c);
    }
    ipad.extend_from_slice(message);
    let inner = sha1_rfc6455(&ipad);
    opad.extend_from_slice(&inner);
    sha1_rfc6455(&opad)
}

fn percent_encode_uri_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_official_rfc6238_appendix_b_sha1_and_sha256_vectors() {
        let sha1_cfg = TotpConfig::new(TotpAlgorithm::Sha1, 8, 30, 0).unwrap();
        let sha1_auth = TotpAuthenticator::new(b"12345678901234567890".to_vec(), sha1_cfg).unwrap();
        assert_eq!(sha1_auth.generate_at(59), "94287082");
        assert_eq!(sha1_auth.generate_at(1_111_111_109), "07081804");
        assert_eq!(sha1_auth.generate_at(1_234_567_890), "89005924");

        let sha256_cfg = TotpConfig::new(TotpAlgorithm::Sha256, 8, 30, 0).unwrap();
        let sha256_auth =
            TotpAuthenticator::new(b"12345678901234567890123456789012".to_vec(), sha256_cfg)
                .unwrap();
        assert_eq!(sha256_auth.generate_at(59), "46119246");
        assert_eq!(sha256_auth.generate_at(1_111_111_109), "68084774");
        assert_eq!(sha256_auth.generate_at(1_234_567_890), "91819424");
    }

    #[test]
    fn enforces_replay_guard_base32_otpauth_uri_and_single_use_recovery_codes() {
        let raw_secret = b"LindaEnterpriseMfaKey!";
        let b32 = base32_encode_unpadded(raw_secret);
        let auth = TotpAuthenticator::from_base32(&b32, TotpConfig::default()).unwrap();
        assert!(format!("{auth:?}").contains("[REDACTED]"));

        let uri = auth.otpauth_uri("Linda Cloud", "ada@linda.dev").unwrap();
        assert!(uri.starts_with("otpauth://totp/Linda%20Cloud:ada%40linda.dev?secret="));

        let guard = InMemoryMfaReplayGuard::new();
        let code = auth.generate_at(1_760_000_010);
        let step = auth
            .verify_once("usr-42", &code, 1_760_000_015, &guard)
            .unwrap();
        assert_eq!(step, 1_760_000_010 / 30);
        // Replaying the exact same OTP in the same 30s window must fail
        assert!(auth
            .verify_once("usr-42", &code, 1_760_000_020, &guard)
            .is_err());

        let recovery = RecoveryCodeSet::from_plaintext_codes(
            b"recovery_pepper_key_0123456789",
            ["ABCD-1234-EFGH", "WXYZ-9876-JKLM"],
        )
        .unwrap();
        assert_eq!(recovery.redeem("abcd 1234 efgh").unwrap(), 1);
        assert!(recovery.redeem("ABCD-1234-EFGH").is_err());
    }
}
