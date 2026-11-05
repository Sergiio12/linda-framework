//! Enterprise GDPR / ISO 27701 Privacy Consent, Legal Basis & Right-to-Erasure
//! Governance (`linda_core::gdpr_privacy`).
//!
//! Models GDPR Articles 6, 7, and 17 as pure Clean Architecture Domain contracts:
//! - [`LegalBasis`]: `Consent`, `Contract`, `LegalObligation`, `VitalInterests`, `PublicTask`, `LegitimateInterests`.
//! - [`ConsentGrant`]: versioned, tenant-scoped consent receipts with expiration and explicit revocation.
//! - [`ErasureRequest`] & [`ErasureState`]: Right-to-Erasure (`Art. 17`) lifecycle with legal-hold exemptions (`Art. 17(3)(b)/(e)`).
//! - [`PrivacyGovernancePort`] & [`InMemoryPrivacyRegistry`]: blocks purpose-bound personal data processing
//!   whenever consent is absent/expired/revoked or an erasure tombstone is active.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Default retention horizon in days when not overridden (`365` days).
pub const DEFAULT_PRIVACY_RETENTION_DAYS: u32 = 365;

/// Lawful bases for processing personal data under GDPR Article 6(1)(a)-(f).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegalBasis {
    /// Art. 6(1)(a): Explicit, informed, revocable data-subject consent.
    Consent,
    /// Art. 6(1)(b): Necessary for performance of a contract with the data subject.
    Contract,
    /// Art. 6(1)(c): Necessary for compliance with a statutory legal obligation.
    LegalObligation,
    /// Art. 6(1)(d): Necessary to protect vital interests of a natural person.
    VitalInterests,
    /// Art. 6(1)(e): Public-interest task or official authority.
    PublicTask,
    /// Art. 6(1)(f): Legitimate interests pursued by the controller.
    LegitimateInterests,
}

impl LegalBasis {
    /// Canonical storage/audit token (`CONSENT`, `CONTRACT`, `LEGAL_OBLIGATION`, ...).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Consent => "CONSENT",
            Self::Contract => "CONTRACT",
            Self::LegalObligation => "LEGAL_OBLIGATION",
            Self::VitalInterests => "VITAL_INTERESTS",
            Self::PublicTask => "PUBLIC_TASK",
            Self::LegitimateInterests => "LEGITIMATE_INTERESTS",
        }
    }
}

/// Validated personal-data processing purpose identifier (`[a-z0-9._-]`, `1..=64` chars).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProcessingPurpose(String);

impl ProcessingPurpose {
    /// Validates a processing purpose slug (e.g. `"billing"`, `"marketing.email"`, `"telemetry"`).
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.len() > 64
            || !trimmed.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
            })
        {
            return Err(DomainError::validation(
                "privacy.purpose.invalid",
                format!("Invalid GDPR processing purpose `{trimmed}` (expected `[a-z0-9._-]`, 1..=64 chars)"),
            ));
        }
        Ok(Self(trimmed.to_owned()))
    }

    /// Returns the canonical purpose slug.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Immutable or revocable GDPR Article 7 consent / legal-basis record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentGrant {
    /// Tenant boundary owning the controller relationship.
    pub tenant_id: String,
    /// Pseudonymous or canonical data-subject identifier.
    pub subject_id: String,
    /// Specific purpose for which processing is authorized.
    pub purpose: ProcessingPurpose,
    /// GDPR Art. 6(1) lawful basis.
    pub legal_basis: LegalBasis,
    /// Privacy-notice version acknowledged by the data subject (e.g. `"2026-10-v2"`).
    pub policy_version: String,
    /// Unix timestamp (seconds) when granted.
    pub granted_at_secs: u64,
    /// Optional Unix timestamp (seconds) when consent automatically expires.
    pub expires_at_secs: Option<u64>,
    /// Optional Unix timestamp (seconds) when consent was withdrawn (`Art. 7(3)`).
    pub revoked_at_secs: Option<u64>,
}

impl ConsentGrant {
    /// Returns `true` if this grant is active (not revoked and not expired) at `now_secs`.
    #[must_use]
    pub const fn is_active_at(&self, now_secs: u64) -> bool {
        if self.revoked_at_secs.is_some() {
            return false;
        }
        match self.expires_at_secs {
            Some(exp) => now_secs < exp,
            None => true,
        }
    }
}

/// Lifecycle state of a GDPR Article 17 Right-to-Erasure ("Right to be Forgotten") request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErasureState {
    /// Queued for downstream crypto-shredding / tombstone purge.
    Pending,
    /// Personal data erased across primary & replica stores at `completed_at_secs`.
    Completed { completed_at_secs: u64 },
    /// Exempt from immediate deletion due to statutory/litigation legal hold (`Art. 17(3)`).
    RetainedByLegalHold { reason: String },
}

/// GDPR Article 17 erasure request tracked per `(tenant_id, subject_id)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasureRequest {
    /// Tenant identifier.
    pub tenant_id: String,
    /// Data subject identifier.
    pub subject_id: String,
    /// Unix timestamp (seconds) when requested.
    pub requested_at_secs: u64,
    /// Current erasure disposition.
    pub state: ErasureState,
}

/// Clean Architecture port for GDPR consent verification and Art. 17 erasure governance.
pub trait PrivacyGovernancePort: Send + Sync {
    /// Records or updates a [`ConsentGrant`] for `(tenant_id, subject_id, purpose)`.
    fn record_grant(&self, grant: ConsentGrant) -> Result<(), DomainError>;

    /// Withdraws consent (`Art. 7(3)`) for `(tenant_id, subject_id, purpose)` at `now_secs`.
    fn revoke_purpose(
        &self,
        tenant_id: &str,
        subject_id: &str,
        purpose: &ProcessingPurpose,
        now_secs: u64,
    ) -> Result<bool, DomainError>;

    /// Verifies that `(tenant_id, subject_id)` has an active [`LegalBasis`] for `purpose` at `now_secs`
    /// and is NOT subject to a pending/completed Art. 17 erasure block.
    fn require_lawful_basis(
        &self,
        tenant_id: &str,
        subject_id: &str,
        purpose: &ProcessingPurpose,
        now_secs: u64,
    ) -> Result<LegalBasis, DomainError>;

    /// Submits a GDPR Art. 17 Right-to-Erasure request, revoking active `Consent`-based grants.
    fn request_erasure(
        &self,
        tenant_id: &str,
        subject_id: &str,
        now_secs: u64,
    ) -> Result<ErasureRequest, DomainError>;
}

type ConsentKey = (String, String, String);
type SubjectKey = (String, String);

#[derive(Debug)]
struct PrivacyState {
    default_retention_days: u32,
    strict_consent: bool,
    grants: BTreeMap<ConsentKey, ConsentGrant>,
    erasures: BTreeMap<SubjectKey, ErasureRequest>,
}

/// Thread-safe in-memory GDPR / ISO 27701 privacy governance registry.
#[derive(Debug)]
pub struct InMemoryPrivacyRegistry {
    state: RwLock<PrivacyState>,
}

impl Default for InMemoryPrivacyRegistry {
    fn default() -> Self {
        Self::new(DEFAULT_PRIVACY_RETENTION_DAYS, true)
    }
}

impl InMemoryPrivacyRegistry {
    /// Creates a privacy governance registry with `default_retention_days` and `strict_consent`.
    #[must_use]
    pub fn new(default_retention_days: u32, strict_consent: bool) -> Self {
        Self {
            state: RwLock::new(PrivacyState {
                default_retention_days: default_retention_days.max(1),
                strict_consent,
                grants: BTreeMap::new(),
                erasures: BTreeMap::new(),
            }),
        }
    }

    /// Configured default retention horizon in days.
    #[must_use]
    pub fn default_retention_days(&self) -> u32 {
        self.state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .default_retention_days
    }

    /// Places a statutory/litigation legal hold (`Art. 17(3)(b)/(e)`) on an erasure request.
    pub fn place_legal_hold(
        &self,
        tenant_id: &str,
        subject_id: &str,
        reason: impl Into<String>,
    ) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = (tenant_id.trim().to_owned(), subject_id.trim().to_owned());
        let req = guard.erasures.get_mut(&key).ok_or_else(|| {
            DomainError::not_found("erasure_request", "No erasure request found for subject")
        })?;
        req.state = ErasureState::RetainedByLegalHold {
            reason: reason.into(),
        };
        Ok(())
    }

    /// Marks an Art. 17 erasure request as completed once downstream stores have been purged.
    pub fn complete_erasure(
        &self,
        tenant_id: &str,
        subject_id: &str,
        completed_at_secs: u64,
    ) -> Result<ErasureRequest, DomainError> {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = (tenant_id.trim().to_owned(), subject_id.trim().to_owned());
        let req = guard.erasures.get_mut(&key).ok_or_else(|| {
            DomainError::not_found("erasure_request", "No erasure request found for subject")
        })?;
        if matches!(req.state, ErasureState::RetainedByLegalHold { .. }) {
            return Err(DomainError::conflict(
                "privacy.erasure.legal_hold",
                "Cannot complete erasure while GDPR Art. 17(3) legal hold is active",
            ));
        }
        req.state = ErasureState::Completed { completed_at_secs };
        Ok(req.clone())
    }
}

impl PrivacyGovernancePort for InMemoryPrivacyRegistry {
    fn record_grant(&self, grant: ConsentGrant) -> Result<(), DomainError> {
        if grant.tenant_id.trim().is_empty() || grant.subject_id.trim().is_empty() {
            return Err(DomainError::validation(
                "privacy.subject.empty",
                "`tenant_id` and `subject_id` must be non-empty",
            ));
        }
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let subj_key = (
            grant.tenant_id.trim().to_owned(),
            grant.subject_id.trim().to_owned(),
        );
        if guard.erasures.contains_key(&subj_key) {
            return Err(DomainError::conflict(
                "privacy.subject.erased",
                "Cannot record new consent for a subject with an active GDPR Art. 17 erasure record",
            ));
        }
        let key = (subj_key.0, subj_key.1, grant.purpose.as_str().to_owned());
        guard.grants.insert(key, grant);
        Ok(())
    }

    fn revoke_purpose(
        &self,
        tenant_id: &str,
        subject_id: &str,
        purpose: &ProcessingPurpose,
        now_secs: u64,
    ) -> Result<bool, DomainError> {
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = (
            tenant_id.trim().to_owned(),
            subject_id.trim().to_owned(),
            purpose.as_str().to_owned(),
        );
        if let Some(grant) = guard.grants.get_mut(&key) {
            grant.revoked_at_secs = Some(now_secs);
            return Ok(true);
        }
        Ok(false)
    }

    fn require_lawful_basis(
        &self,
        tenant_id: &str,
        subject_id: &str,
        purpose: &ProcessingPurpose,
        now_secs: u64,
    ) -> Result<LegalBasis, DomainError> {
        let guard = self
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let subj_key = (tenant_id.trim().to_owned(), subject_id.trim().to_owned());
        if guard.erasures.contains_key(&subj_key) {
            return Err(DomainError::forbidden(
                "GDPR Art. 17 erasure restriction blocks personal-data processing for subject",
            ));
        }
        let key = (subj_key.0, subj_key.1, purpose.as_str().to_owned());
        match guard.grants.get(&key) {
            Some(grant) if grant.is_active_at(now_secs) => Ok(grant.legal_basis),
            Some(_) => Err(DomainError::forbidden(format!(
                "GDPR consent for purpose `{}` has expired or been withdrawn",
                purpose.as_str()
            ))),
            None if !guard.strict_consent => Ok(LegalBasis::LegitimateInterests),
            None => Err(DomainError::forbidden(format!(
                "Missing lawful GDPR basis for purpose `{}`",
                purpose.as_str()
            ))),
        }
    }

    fn request_erasure(
        &self,
        tenant_id: &str,
        subject_id: &str,
        now_secs: u64,
    ) -> Result<ErasureRequest, DomainError> {
        let t = tenant_id.trim();
        let s = subject_id.trim();
        if t.is_empty() || s.is_empty() {
            return Err(DomainError::validation(
                "privacy.subject.empty",
                "`tenant_id` and `subject_id` must be non-empty",
            ));
        }
        let mut guard = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for ((gt, gs, _), grant) in &mut guard.grants {
            if gt == t && gs == s && grant.revoked_at_secs.is_none() {
                grant.revoked_at_secs = Some(now_secs);
            }
        }
        let req = ErasureRequest {
            tenant_id: t.to_owned(),
            subject_id: s.to_owned(),
            requested_at_secs: now_secs,
            state: ErasureState::Pending,
        };
        guard
            .erasures
            .insert((t.to_owned(), s.to_owned()), req.clone());
        Ok(req)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_purpose_bound_consent_expiration_and_revocation() {
        let registry = InMemoryPrivacyRegistry::new(365, true);
        let mkt = ProcessingPurpose::parse("marketing.email").unwrap();
        let billing = ProcessingPurpose::parse("billing").unwrap();

        assert!(registry
            .require_lawful_basis("acme", "usr-42", &mkt, 1_000)
            .is_err());

        registry
            .record_grant(ConsentGrant {
                tenant_id: "acme".into(),
                subject_id: "usr-42".into(),
                purpose: mkt.clone(),
                legal_basis: LegalBasis::Consent,
                policy_version: "2026-v1".into(),
                granted_at_secs: 900,
                expires_at_secs: Some(2_000),
                revoked_at_secs: None,
            })
            .unwrap();

        assert_eq!(
            registry
                .require_lawful_basis("acme", "usr-42", &mkt, 1_500)
                .unwrap(),
            LegalBasis::Consent
        );
        // Purpose isolation: marketing consent NEVER authorizes billing!
        assert!(registry
            .require_lawful_basis("acme", "usr-42", &billing, 1_500)
            .is_err());
        // Expired at t=2_000:
        assert!(registry
            .require_lawful_basis("acme", "usr-42", &mkt, 2_000)
            .is_err());

        assert!(registry
            .revoke_purpose("acme", "usr-42", &mkt, 1_600)
            .unwrap());
        assert!(registry
            .require_lawful_basis("acme", "usr-42", &mkt, 1_601)
            .is_err());
    }

    #[test]
    fn right_to_erasure_blocks_processing_and_honors_art17_legal_hold() {
        let registry = InMemoryPrivacyRegistry::default();
        let analytics = ProcessingPurpose::parse("analytics").unwrap();
        registry
            .record_grant(ConsentGrant {
                tenant_id: "acme".into(),
                subject_id: "usr-99".into(),
                purpose: analytics.clone(),
                legal_basis: LegalBasis::Consent,
                policy_version: "2026-v1".into(),
                granted_at_secs: 100,
                expires_at_secs: None,
                revoked_at_secs: None,
            })
            .unwrap();

        let req = registry.request_erasure("acme", "usr-99", 500).unwrap();
        assert_eq!(req.state, ErasureState::Pending);
        assert!(registry
            .require_lawful_basis("acme", "usr-99", &analytics, 501)
            .is_err());

        registry
            .place_legal_hold("acme", "usr-99", "Tax audit statutory hold (7 years)")
            .unwrap();
        assert!(registry.complete_erasure("acme", "usr-99", 600).is_err());
    }
}
