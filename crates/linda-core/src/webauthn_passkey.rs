//! Pure-`std` W3C WebAuthn Level 3 / FIDO2 Passkey Relying Party & Authenticator Verifier
//! (`linda_core::webauthn_passkey`).
//!
//! Enforces passwordless Relying Party (`rpId`) `SHA-256` hash verification, strict HTTPS /
//! `localhost` origin allowlists, single-use time-bounded Base64URL challenge consumption in
//! constant time, FIDO2 `authenticatorData` bitflags (`UP`, `UV`, `BE`, `BS`, `AT`), and
//! monotonic `signCount` hardware/software authenticator clone detection.

use crate::architecture::DomainError;
use crate::security_policy::constant_time_eq;
use crate::webhook::sha256;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Default lifetime (`300` seconds / 5 minutes) for a WebAuthn ceremony challenge.
pub const DEFAULT_WEBAUTHN_CHALLENGE_TTL_SECS: u64 = 300;

/// Minimum raw byte length of a WebAuthn `authenticatorData` buffer (`32` rpIdHash + `1` flags + `4` signCount).
pub const MIN_AUTHENTICATOR_DATA_BYTES: usize = 37;

/// W3C WebAuthn `clientDataJSON.type` ceremony discriminator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientDataCeremony {
    /// Registration (`"webauthn.create"`).
    Create,
    /// Authentication assertion (`"webauthn.get"`).
    Get,
}

impl ClientDataCeremony {
    /// Canonical W3C `clientDataJSON.type` value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Create => "webauthn.create",
            Self::Get => "webauthn.get",
        }
    }

    /// Parses `"webauthn.create"` or `"webauthn.get"`.
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "webauthn.create" => Ok(Self::Create),
            "webauthn.get" => Ok(Self::Get),
            other => Err(DomainError::unauthorized(format!(
                "Invalid WebAuthn ceremony type `{other}`"
            ))),
        }
    }
}

/// Decoded FIDO2 `authenticatorData` flags byte (byte index `32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthenticatorFlags(u8);

impl AuthenticatorFlags {
    /// Wraps raw flags byte.
    #[must_use]
    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }

    /// Bit 0 (`0x01`): User Present (`UP`).
    #[must_use]
    pub const fn user_present(self) -> bool {
        (self.0 & 0x01) != 0
    }

    /// Bit 2 (`0x04`): User Verified (`UV` — biometric / PIN).
    #[must_use]
    pub const fn user_verified(self) -> bool {
        (self.0 & 0x04) != 0
    }

    /// Bit 3 (`0x08`): Backup Eligibility (`BE` — multi-device synced passkey).
    #[must_use]
    pub const fn backup_eligible(self) -> bool {
        (self.0 & 0x08) != 0
    }

    /// Bit 4 (`0x10`): Backup State (`BS` — currently backed up).
    #[must_use]
    pub const fn backup_state(self) -> bool {
        (self.0 & 0x10) != 0
    }

    /// Bit 6 (`0x40`): Attested Credential Data included (`AT`).
    #[must_use]
    pub const fn attested_credential_data(self) -> bool {
        (self.0 & 0x40) != 0
    }
}

/// Parsed 37-byte header of a WebAuthn `authenticatorData` binary payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatorDataSummary {
    pub rp_id_hash: [u8; 32],
    pub flags: AuthenticatorFlags,
    pub sign_count: u32,
}

impl AuthenticatorDataSummary {
    /// Decodes `rpIdHash[0..32]`, `flags[32]`, and big-endian `signCount[33..37]`.
    pub fn parse_bytes(raw: &[u8]) -> Result<Self, DomainError> {
        if raw.len() < MIN_AUTHENTICATOR_DATA_BYTES {
            return Err(DomainError::validation(
                "webauthn.auth_data_short",
                format!(
                    "WebAuthn authenticatorData must be at least {MIN_AUTHENTICATOR_DATA_BYTES} bytes"
                ),
            ));
        }
        let mut rp_id_hash = [0u8; 32];
        rp_id_hash.copy_from_slice(&raw[0..32]);
        let flags = AuthenticatorFlags::from_raw(raw[32]);
        let sign_count = u32::from_be_bytes([raw[33], raw[34], raw[35], raw[36]]);
        if flags.backup_state() && !flags.backup_eligible() {
            return Err(DomainError::unauthorized(
                "Invalid WebAuthn authenticatorData: BS=1 requires BE=1",
            ));
        }
        Ok(Self {
            rp_id_hash,
            flags,
            sign_count,
        })
    }
}

/// Relying Party security policy (`rpId`, HTTPS / `localhost` origin, UV requirement, TTL).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebAuthnRpPolicy {
    rp_id: String,
    expected_origin: String,
    require_user_verification: bool,
    challenge_ttl_secs: u64,
}

impl WebAuthnRpPolicy {
    /// Validates `rp_id` (lowercase DNS label/domain) and `expected_origin` (`https://` or `http://localhost` / `http://127.0.0.1`).
    pub fn new(
        rp_id: impl Into<String>,
        expected_origin: impl Into<String>,
        require_user_verification: bool,
        challenge_ttl_secs: u64,
    ) -> Result<Self, DomainError> {
        let rp = rp_id.into().trim().to_owned();
        if rp.is_empty()
            || rp.len() > 253
            || rp.starts_with('.')
            || rp.ends_with('.')
            || !rp
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'))
        {
            return Err(DomainError::validation(
                "webauthn.invalid_rp_id",
                "WebAuthn `rp_id` must be a lowercase ASCII DNS domain (e.g. `localhost` or `login.acme.io`)",
            ));
        }

        let origin = expected_origin
            .into()
            .trim()
            .trim_end_matches('/')
            .to_owned();
        let valid_https = origin.starts_with("https://") && origin.len() > "https://".len();
        let valid_local = origin == "http://localhost"
            || origin.starts_with("http://localhost:")
            || origin == "http://127.0.0.1"
            || origin.starts_with("http://127.0.0.1:");
        if !valid_https && !valid_local {
            return Err(DomainError::validation(
                "webauthn.insecure_origin",
                "WebAuthn origin must use `https://` (or `http://localhost` / `http://127.0.0.1` for local development)",
            ));
        }
        if !matches!(challenge_ttl_secs, 30..=900) {
            return Err(DomainError::validation(
                "webauthn.invalid_ttl",
                "WebAuthn `challenge_ttl_secs` must be within `30..=900` seconds",
            ));
        }

        Ok(Self {
            rp_id: rp,
            expected_origin: origin,
            require_user_verification,
            challenge_ttl_secs,
        })
    }

    #[must_use]
    pub fn rp_id(&self) -> &str {
        &self.rp_id
    }

    #[must_use]
    pub fn expected_origin(&self) -> &str {
        &self.expected_origin
    }

    #[must_use]
    pub fn require_user_verification(&self) -> bool {
        self.require_user_verification
    }

    #[must_use]
    pub fn challenge_ttl_secs(&self) -> u64 {
        self.challenge_ttl_secs
    }

    /// Computes `SHA-256(rp_id)` for constant-time comparison with `authenticatorData.rpIdHash`.
    #[must_use]
    pub fn rp_id_hash(&self) -> [u8; 32] {
        sha256(self.rp_id.as_bytes())
    }
}

/// Stored FIDO2 / Passkey credential metadata for `(tenant_id, credential_id)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasskeyCredentialRecord {
    pub tenant_id: String,
    pub subject_id: String,
    pub credential_id: String,
    pub public_key_cose_b64: String,
    pub sign_count: u32,
    pub backup_eligible: bool,
    pub created_at_secs: u64,
    pub last_used_at_secs: Option<u64>,
}

#[derive(Debug, Clone)]
struct PendingCeremonyChallenge {
    ceremony: ClientDataCeremony,
    challenge_b64url: String,
    expires_at_secs: u64,
}

/// Clean Architecture Application Port for WebAuthn Passkey registration & assertion ceremonies.
pub trait PasskeyCeremonyPort: Send + Sync {
    /// Issues a single-use Base64URL challenge bound to `(tenant_id, subject_id, ceremony)`.
    fn issue_challenge(
        &self,
        tenant_id: &str,
        subject_id: &str,
        ceremony: ClientDataCeremony,
        challenge_b64url: &str,
        now_secs: u64,
    ) -> Result<u64, DomainError>;

    /// Verifies `Create` ceremony (`clientData` + `authenticatorData`) and stores the credential.
    #[allow(clippy::too_many_arguments)]
    fn register_passkey(
        &self,
        tenant_id: &str,
        subject_id: &str,
        credential_id: &str,
        public_key_cose_b64: &str,
        client_ceremony: ClientDataCeremony,
        client_challenge_b64url: &str,
        client_origin: &str,
        auth_data: &[u8],
        now_secs: u64,
    ) -> Result<PasskeyCredentialRecord, DomainError>;

    /// Verifies `Get` assertion ceremony, enforces `UP`/`UV` + `rpIdHash`, and advances `signCount`
    /// while rejecting cloned authenticators (`new_sign_count <= stored_sign_count`).
    #[allow(clippy::too_many_arguments)]
    fn verify_assertion(
        &self,
        tenant_id: &str,
        subject_id: &str,
        credential_id: &str,
        client_ceremony: ClientDataCeremony,
        client_challenge_b64url: &str,
        client_origin: &str,
        auth_data: &[u8],
        now_secs: u64,
    ) -> Result<PasskeyCredentialRecord, DomainError>;
}

type ChallengeKey = (String, String);
type CredentialKey = (String, String);

/// Thread-safe in-memory WebAuthn / FIDO2 Passkey ceremony verifier & credential store.
pub struct InMemoryPasskeyRegistry {
    policy: WebAuthnRpPolicy,
    challenges: RwLock<BTreeMap<ChallengeKey, PendingCeremonyChallenge>>,
    credentials: RwLock<BTreeMap<CredentialKey, PasskeyCredentialRecord>>,
}

struct CeremonyCheck<'a> {
    tenant_id: &'a str,
    subject_id: &'a str,
    expected_ceremony: ClientDataCeremony,
    actual_ceremony: ClientDataCeremony,
    client_challenge_b64url: &'a str,
    client_origin: &'a str,
    auth_data: &'a [u8],
    now_secs: u64,
}

impl InMemoryPasskeyRegistry {
    #[must_use]
    pub fn new(policy: WebAuthnRpPolicy) -> Self {
        Self {
            policy,
            challenges: RwLock::new(BTreeMap::new()),
            credentials: RwLock::new(BTreeMap::new()),
        }
    }

    #[must_use]
    pub fn policy(&self) -> &WebAuthnRpPolicy {
        &self.policy
    }

    fn consume_and_verify_common(
        &self,
        check: CeremonyCheck<'_>,
    ) -> Result<AuthenticatorDataSummary, DomainError> {
        if check.actual_ceremony != check.expected_ceremony {
            return Err(DomainError::unauthorized(
                "WebAuthn ceremony type mismatch in clientDataJSON",
            ));
        }
        let clean_origin = check.client_origin.trim().trim_end_matches('/');
        if !constant_time_eq(
            clean_origin.as_bytes(),
            self.policy.expected_origin().as_bytes(),
        ) {
            return Err(DomainError::unauthorized(format!(
                "WebAuthn origin `{clean_origin}` is not permitted by Relying Party"
            )));
        }

        let pending = {
            let mut guard = self
                .challenges
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.remove(&(
                check.tenant_id.trim().to_owned(),
                check.subject_id.trim().to_owned(),
            ))
        }
        .ok_or_else(|| {
            DomainError::unauthorized("Missing or already-consumed WebAuthn ceremony challenge")
        })?;

        if pending.ceremony != check.expected_ceremony || check.now_secs > pending.expires_at_secs {
            return Err(DomainError::unauthorized(
                "Expired or mismatched WebAuthn ceremony challenge",
            ));
        }
        if !constant_time_eq(
            check.client_challenge_b64url.trim().as_bytes(),
            pending.challenge_b64url.as_bytes(),
        ) {
            return Err(DomainError::unauthorized(
                "WebAuthn challenge verification failed",
            ));
        }

        let summary = AuthenticatorDataSummary::parse_bytes(check.auth_data)?;
        if !constant_time_eq(&summary.rp_id_hash, &self.policy.rp_id_hash()) {
            return Err(DomainError::unauthorized(
                "WebAuthn authenticatorData rpIdHash does not match Relying Party",
            ));
        }
        if !summary.flags.user_present() {
            return Err(DomainError::unauthorized(
                "WebAuthn authenticatorData missing User Present (UP) flag",
            ));
        }
        if self.policy.require_user_verification() && !summary.flags.user_verified() {
            return Err(DomainError::unauthorized(
                "WebAuthn authenticatorData missing required User Verified (UV) flag",
            ));
        }
        Ok(summary)
    }
}

impl PasskeyCeremonyPort for InMemoryPasskeyRegistry {
    fn issue_challenge(
        &self,
        tenant_id: &str,
        subject_id: &str,
        ceremony: ClientDataCeremony,
        challenge_b64url: &str,
        now_secs: u64,
    ) -> Result<u64, DomainError> {
        let ch = challenge_b64url.trim();
        if ch.len() < 16 {
            return Err(DomainError::validation(
                "webauthn.short_challenge",
                "WebAuthn challenge must be at least 16 Base64URL characters",
            ));
        }
        let exp = now_secs.saturating_add(self.policy.challenge_ttl_secs());
        let mut guard = self
            .challenges
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert(
            (tenant_id.trim().to_owned(), subject_id.trim().to_owned()),
            PendingCeremonyChallenge {
                ceremony,
                challenge_b64url: ch.to_owned(),
                expires_at_secs: exp,
            },
        );
        Ok(exp)
    }

    fn register_passkey(
        &self,
        tenant_id: &str,
        subject_id: &str,
        credential_id: &str,
        public_key_cose_b64: &str,
        client_ceremony: ClientDataCeremony,
        client_challenge_b64url: &str,
        client_origin: &str,
        auth_data: &[u8],
        now_secs: u64,
    ) -> Result<PasskeyCredentialRecord, DomainError> {
        let summary = self.consume_and_verify_common(CeremonyCheck {
            tenant_id,
            subject_id,
            expected_ceremony: ClientDataCeremony::Create,
            actual_ceremony: client_ceremony,
            client_challenge_b64url,
            client_origin,
            auth_data,
            now_secs,
        })?;
        if !summary.flags.attested_credential_data() {
            return Err(DomainError::unauthorized(
                "WebAuthn registration requires Attested Credential Data (AT) flag",
            ));
        }

        let mut creds = self
            .credentials
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = (tenant_id.trim().to_owned(), credential_id.trim().to_owned());
        if creds.contains_key(&key) {
            return Err(DomainError::conflict(
                "webauthn.duplicate_credential",
                format!("Passkey `{credential_id}` is already registered"),
            ));
        }

        let record = PasskeyCredentialRecord {
            tenant_id: key.0.clone(),
            subject_id: subject_id.trim().to_owned(),
            credential_id: key.1.clone(),
            public_key_cose_b64: public_key_cose_b64.trim().to_owned(),
            sign_count: summary.sign_count,
            backup_eligible: summary.flags.backup_eligible(),
            created_at_secs: now_secs,
            last_used_at_secs: None,
        };
        creds.insert(key, record.clone());
        Ok(record)
    }

    fn verify_assertion(
        &self,
        tenant_id: &str,
        subject_id: &str,
        credential_id: &str,
        client_ceremony: ClientDataCeremony,
        client_challenge_b64url: &str,
        client_origin: &str,
        auth_data: &[u8],
        now_secs: u64,
    ) -> Result<PasskeyCredentialRecord, DomainError> {
        let summary = self.consume_and_verify_common(CeremonyCheck {
            tenant_id,
            subject_id,
            expected_ceremony: ClientDataCeremony::Get,
            actual_ceremony: client_ceremony,
            client_challenge_b64url,
            client_origin,
            auth_data,
            now_secs,
        })?;

        let mut creds = self
            .credentials
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = (tenant_id.trim().to_owned(), credential_id.trim().to_owned());
        let record = creds
            .get_mut(&key)
            .ok_or_else(|| DomainError::unauthorized("Unknown WebAuthn passkey credential"))?;

        if record.subject_id != subject_id.trim() {
            return Err(DomainError::forbidden(
                "Passkey credential does not belong to authenticated subject",
            ));
        }

        if (record.sign_count > 0 || summary.sign_count > 0)
            && summary.sign_count <= record.sign_count
        {
            return Err(DomainError::unauthorized(
                "Potential cloned WebAuthn authenticator detected (non-monotonic signCount)",
            ));
        }

        record.sign_count = summary.sign_count;
        record.last_used_at_secs = Some(now_secs);
        Ok(record.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_auth_data(rp_id: &str, flags: u8, sign_count: u32) -> Vec<u8> {
        let mut buf = Vec::with_capacity(37);
        buf.extend_from_slice(&sha256(rp_id.as_bytes()));
        buf.push(flags);
        buf.extend_from_slice(&sign_count.to_be_bytes());
        buf
    }

    #[test]
    fn registers_passkey_verifies_assertion_and_detects_cloned_sign_count() {
        let policy = WebAuthnRpPolicy::new("login.acme.io", "https://login.acme.io", true, 300)
            .expect("valid rp policy");
        let reg = InMemoryPasskeyRegistry::new(policy);

        reg.issue_challenge(
            "acme",
            "user-1",
            ClientDataCeremony::Create,
            "Y2hhbGxlbmdlLW9uZS1zYWZl",
            1_000,
        )
        .unwrap();

        // UP (0x01) | UV (0x04) | BE (0x08) | AT (0x40) = 0x4D, initial signCount = 1
        let create_data = build_auth_data("login.acme.io", 0x4D, 1);
        let stored = reg
            .register_passkey(
                "acme",
                "user-1",
                "cred-abc",
                "pQECAyYgASFY...",
                ClientDataCeremony::Create,
                "Y2hhbGxlbmdlLW9uZS1zYWZl",
                "https://login.acme.io",
                &create_data,
                1_010,
            )
            .expect("passkey registered");
        assert!(stored.backup_eligible);
        assert_eq!(stored.sign_count, 1);

        //Assertion #1 with signCount = 2 succeeds
        reg.issue_challenge(
            "acme",
            "user-1",
            ClientDataCeremony::Get,
            "Y2hhbGxlbmdlLXR3by1zYWZl",
            1_020,
        )
        .unwrap();
        let assert_ok = build_auth_data("login.acme.io", 0x05, 2);
        let updated = reg
            .verify_assertion(
                "acme",
                "user-1",
                "cred-abc",
                ClientDataCeremony::Get,
                "Y2hhbGxlbmdlLXR3by1zYWZl",
                "https://login.acme.io",
                &assert_ok,
                1_025,
            )
            .expect("assertion verified");
        assert_eq!(updated.sign_count, 2);

        // Replayed / cloned signCount = 2 fails!
        reg.issue_challenge(
            "acme",
            "user-1",
            ClientDataCeremony::Get,
            "Y2hhbGxlbmdlLXRocmVlLXNhZmU",
            1_030,
        )
        .unwrap();
        let err = reg
            .verify_assertion(
                "acme",
                "user-1",
                "cred-abc",
                ClientDataCeremony::Get,
                "Y2hhbGxlbmdlLXRocmVlLXNhZmU",
                "https://login.acme.io",
                &assert_ok,
                1_035,
            )
            .expect_err("cloned signCount must fail");
        assert!(err.to_string().contains("signCount"), "{err}");
    }

    #[test]
    fn rejects_insecure_non_localhost_http_origin_and_rp_id_mismatch() {
        assert!(WebAuthnRpPolicy::new("acme.io", "http://acme.io", true, 300).is_err());
        assert!(WebAuthnRpPolicy::new("localhost", "http://localhost:8080", false, 300).is_ok());

        let policy = WebAuthnRpPolicy::new("acme.io", "https://acme.io", true, 60).unwrap();
        let reg = InMemoryPasskeyRegistry::new(policy);
        reg.issue_challenge(
            "acme",
            "u1",
            ClientDataCeremony::Create,
            "Y2hhbGxlbmdlLWZvdXItc2FmZQ",
            100,
        )
        .unwrap();
        let evil_rp = build_auth_data("phishing.evil.io", 0x45, 1);
        assert!(reg
            .register_passkey(
                "acme",
                "u1",
                "c1",
                "pk",
                ClientDataCeremony::Create,
                "Y2hhbGxlbmdlLWZvdXItc2FmZQ",
                "https://acme.io",
                &evil_rp,
                105
            )
            .is_err());
    }
}
