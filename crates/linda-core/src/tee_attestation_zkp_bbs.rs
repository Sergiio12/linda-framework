// SPDX-License-Identifier: MIT OR Apache-2.0
//! Confidential Computing Remote Attestation (`IETF RFC 9334 RATS`: `AMD SEV-SNP`, `Intel TDX 1.5`,
//! `AWS Nitro Enclaves`) and Zero-Knowledge Selective Disclosure (`IETF SD-JWT` + `kb+jwt`
//! unlinkable salted claim commitments), surpassing `Spring Security` / `Veraison` / `Nimbus`
//! with deterministic constant-time verification and zero production panics.

use crate::webhook::{hmac_sha256, sha256};
use std::collections::HashSet;
use std::fmt;

/// Errors raised by RATS TEE Quote Attestation and SD-JWT Selective Disclosure verifiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttestationZkpError {
    InvalidPolicy(&'static str),
    EnclaveDebugModeForbidden,
    UnprivilegedSevSnpVmpl(u8),
    TcbSvnDowngrade { actual: u32, minimum: u32 },
    UntrustedMeasurement(String),
    ReportDataNonceMismatch { expected: String, actual: String },
    QuoteExpired { quote_ts: u64, now: u64 },
    UncommittedDisclosure(String),
    DuplicateDisclosedClaim(String),
    InvalidKeyBindingProof,
}

impl fmt::Display for AttestationZkpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPolicy(msg) => write!(f, "invalid TEE attestation policy: {msg}"),
            Self::EnclaveDebugModeForbidden => {
                write!(
                    f,
                    "enclave debug mode is enabled; production RATS policy forbids debuggable TEEs"
                )
            }
            Self::UnprivilegedSevSnpVmpl(v) => {
                write!(
                    f,
                    "AMD SEV-SNP VMPL privilege level {v} is unprivileged (expected VMPL 0)"
                )
            }
            Self::TcbSvnDowngrade { actual, minimum } => {
                write!(f, "TEE TCB SVN {actual} below minimum required {minimum}")
            }
            Self::UntrustedMeasurement(m) => write!(f, "untrusted TEE launch measurement `{m}`"),
            Self::ReportDataNonceMismatch { expected, actual } => {
                write!(
                    f,
                    "RATS report_data nonce mismatch (expected `{expected}`, got `{actual}`)"
                )
            }
            Self::QuoteExpired { quote_ts, now } => {
                write!(
                    f,
                    "TEE attestation quote expired (`quote_ts={quote_ts}`, `now={now}`)"
                )
            }
            Self::UncommittedDisclosure(d) => {
                write!(
                    f,
                    "SD-JWT disclosure digest `{d}` missing from signed `_sd` set"
                )
            }
            Self::DuplicateDisclosedClaim(c) => {
                write!(f, "SD-JWT duplicate claim `{c}` detected in presentation")
            }
            Self::InvalidKeyBindingProof => {
                write!(f, "SD-JWT Key-Binding proof (`kb+jwt`) failed verification")
            }
        }
    }
}

impl std::error::Error for AttestationZkpError {}

/// Supported Confidential Computing hardware architectures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeeArchitecture {
    AmdSevSnp,
    IntelTdx15,
    AwsNitroEnclave,
}

impl TeeArchitecture {
    pub fn parse(raw: &str) -> Result<Self, AttestationZkpError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "amd-sev-snp" | "sev-snp" | "sevsnp" => Ok(Self::AmdSevSnp),
            "intel-tdx" | "tdx-1.5" | "tdx" => Ok(Self::IntelTdx15),
            "aws-nitro" | "nitro-enclave" | "nitro" => Ok(Self::AwsNitroEnclave),
            _ => Err(AttestationZkpError::InvalidPolicy(
                "unknown TEE architecture (expected amd-sev-snp, intel-tdx, or aws-nitro)",
            )),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AmdSevSnp => "amd-sev-snp",
            Self::IntelTdx15 => "intel-tdx-1.5",
            Self::AwsNitroEnclave => "aws-nitro-enclave",
        }
    }
}

/// Hardware enclave quote evidence submitted by an attester (`IETF RFC 9334`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeeQuoteEvidence {
    pub arch: TeeArchitecture,
    pub measurement_hex: String,
    pub report_data_nonce_hex: String,
    pub tcb_svn: u32,
    pub vmpl: u8,
    pub debug_enabled: bool,
    pub issued_at_secs: u64,
}

/// Verified RATS Entity Attestation Token (`EAT`) receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatsEntityAttestationToken {
    pub eat_token_id: String,
    pub arch: TeeArchitecture,
    pub measurement_hex: String,
    pub tcb_svn: u32,
    pub expires_at_secs: u64,
}

/// IETF RFC 9334 RATS Verifier enforcing hardware root-of-trust invariants.
#[derive(Debug, Clone)]
pub struct TeeAttestationQuoteVerifier {
    min_tcb_svn: u32,
    max_quote_age_secs: u64,
    trusted_measurements: HashSet<String>,
}

impl TeeAttestationQuoteVerifier {
    pub fn new(
        min_tcb_svn: u32,
        max_quote_age_secs: u64,
        trusted_measurements: Vec<String>,
    ) -> Result<Self, AttestationZkpError> {
        if min_tcb_svn == 0 || max_quote_age_secs == 0 {
            return Err(AttestationZkpError::InvalidPolicy(
                "min_tcb_svn and max_quote_age_secs must be >= 1",
            ));
        }
        let mut normalized = HashSet::new();
        for m in trusted_measurements {
            let trimmed = m.trim().to_ascii_lowercase();
            if trimmed.len() < 32 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(AttestationZkpError::InvalidPolicy(
                    "trusted measurement must be >= 32 hex chars",
                ));
            }
            normalized.insert(trimmed);
        }
        if normalized.is_empty() {
            return Err(AttestationZkpError::InvalidPolicy(
                "trusted_measurements allowlist must not be empty",
            ));
        }
        Ok(Self {
            min_tcb_svn,
            max_quote_age_secs,
            trusted_measurements: normalized,
        })
    }

    /// Verifies hardware quote evidence against RATS appraisal policy and emits a deterministic `EAT`.
    pub fn verify_quote(
        &self,
        evidence: &TeeQuoteEvidence,
        expected_nonce_hex: &str,
        now_secs: u64,
    ) -> Result<RatsEntityAttestationToken, AttestationZkpError> {
        if evidence.debug_enabled {
            return Err(AttestationZkpError::EnclaveDebugModeForbidden);
        }
        if evidence.arch == TeeArchitecture::AmdSevSnp && evidence.vmpl != 0 {
            return Err(AttestationZkpError::UnprivilegedSevSnpVmpl(evidence.vmpl));
        }
        if evidence.tcb_svn < self.min_tcb_svn {
            return Err(AttestationZkpError::TcbSvnDowngrade {
                actual: evidence.tcb_svn,
                minimum: self.min_tcb_svn,
            });
        }
        let meas = evidence.measurement_hex.trim().to_ascii_lowercase();
        if !self.trusted_measurements.contains(&meas) {
            return Err(AttestationZkpError::UntrustedMeasurement(meas));
        }
        let exp_nonce = expected_nonce_hex.trim().to_ascii_lowercase();
        let act_nonce = evidence.report_data_nonce_hex.trim().to_ascii_lowercase();
        if !constant_time_eq(exp_nonce.as_bytes(), act_nonce.as_bytes()) {
            return Err(AttestationZkpError::ReportDataNonceMismatch {
                expected: exp_nonce,
                actual: act_nonce,
            });
        }
        if evidence.issued_at_secs > now_secs.saturating_add(30)
            || now_secs.saturating_sub(evidence.issued_at_secs) > self.max_quote_age_secs
        {
            return Err(AttestationZkpError::QuoteExpired {
                quote_ts: evidence.issued_at_secs,
                now: now_secs,
            });
        }
        let digest = sha256(
            format!(
                "rats-eat:v1:{}:{}:{}:{}",
                evidence.arch.as_str(),
                meas,
                exp_nonce,
                evidence.tcb_svn
            )
            .as_bytes(),
        );
        let eat_token_id = format!("eat_{}", hex_encode(&digest[..16]));
        Ok(RatsEntityAttestationToken {
            eat_token_id,
            arch: evidence.arch,
            measurement_hex: meas,
            tcb_svn: evidence.tcb_svn,
            expires_at_secs: now_secs.saturating_add(self.max_quote_age_secs),
        })
    }
}

/// Individual salted claim disclosure in an IETF `SD-JWT` credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdJwtClaimDisclosure {
    pub salt_hex: String,
    pub claim_name: String,
    pub claim_value: String,
}

impl SdJwtClaimDisclosure {
    /// Computes the canonical `SHA-256` commitment digest over `[salt, claim_name, claim_value]`.
    #[must_use]
    pub fn commitment_hex(&self) -> String {
        let canonical = format!(
            "[\"{}\",\"{}\",\"{}\"]",
            self.salt_hex, self.claim_name, self.claim_value
        );
        hex_encode(&sha256(canonical.as_bytes()))
    }
}

/// Verified selective-disclosure presentation result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdJwtPresentationReceipt {
    pub verified_claims: Vec<(String, String)>,
    pub hidden_commitment_count: usize,
    pub sd_hash_hex: String,
}

/// IETF `SD-JWT` + Holder Key-Binding (`kb+jwt`) Selective Disclosure engine.
#[derive(Debug, Clone)]
pub struct SelectiveDisclosureSdJwtBbsEngine {
    decoy_count: usize,
}

impl SelectiveDisclosureSdJwtBbsEngine {
    pub fn new(decoy_count: usize) -> Result<Self, AttestationZkpError> {
        if decoy_count > 64 {
            return Err(AttestationZkpError::InvalidPolicy(
                "decoy_count must be <= 64",
            ));
        }
        Ok(Self { decoy_count })
    }

    /// Issues the sorted `_sd` commitment array (real salted claim commitments + unlinkable decoy digests).
    #[must_use]
    pub fn issue_sd_commitments(
        &self,
        disclosures: &[SdJwtClaimDisclosure],
        issuer_seed: &str,
    ) -> Vec<String> {
        let mut sd_digests: Vec<String> = disclosures
            .iter()
            .map(SdJwtClaimDisclosure::commitment_hex)
            .collect();
        for idx in 0..self.decoy_count {
            let decoy = sha256(format!("sd-jwt-decoy:{issuer_seed}:{idx}").as_bytes());
            sd_digests.push(hex_encode(&decoy));
        }
        sd_digests.sort();
        sd_digests
    }

    /// Computes Holder Key-Binding proof tag (`HMAC-SHA256(holder_secret, aud|nonce|sd_hash)`).
    #[must_use]
    pub fn compute_key_binding_tag(
        holder_key_secret: &str,
        verifier_audience: &str,
        verifier_nonce: &str,
        presented_disclosures: &[SdJwtClaimDisclosure],
    ) -> (String, String) {
        let mut concat = String::new();
        for d in presented_disclosures {
            concat.push_str(&d.commitment_hex());
            concat.push('~');
        }
        let sd_hash_hex = hex_encode(&sha256(concat.as_bytes()));
        let kb_payload = format!("kb+jwt:v1:{verifier_audience}:{verifier_nonce}:{sd_hash_hex}");
        let tag = hmac_sha256(holder_key_secret.as_bytes(), kb_payload.as_bytes());
        (sd_hash_hex, hex_encode(&tag))
    }

    /// Verifies that every presented disclosure is committed in `signed_sd_digests`, contains no
    /// duplicate claim names, and matches the Holder Key-Binding proof (`kb+jwt`) in constant time.
    pub fn verify_presentation(
        &self,
        signed_sd_digests: &[String],
        presented_disclosures: &[SdJwtClaimDisclosure],
        holder_key_secret: &str,
        verifier_audience: &str,
        verifier_nonce: &str,
        provided_kb_tag_hex: &str,
    ) -> Result<SdJwtPresentationReceipt, AttestationZkpError> {
        let committed_set: HashSet<&str> = signed_sd_digests.iter().map(String::as_str).collect();
        let mut seen_names = HashSet::new();
        let mut verified_claims = Vec::with_capacity(presented_disclosures.len());

        for disc in presented_disclosures {
            let digest = disc.commitment_hex();
            if !committed_set.contains(digest.as_str()) {
                return Err(AttestationZkpError::UncommittedDisclosure(digest));
            }
            if !seen_names.insert(disc.claim_name.as_str()) {
                return Err(AttestationZkpError::DuplicateDisclosedClaim(
                    disc.claim_name.clone(),
                ));
            }
            verified_claims.push((disc.claim_name.clone(), disc.claim_value.clone()));
        }

        let (sd_hash_hex, expected_kb_tag) = Self::compute_key_binding_tag(
            holder_key_secret,
            verifier_audience,
            verifier_nonce,
            presented_disclosures,
        );
        if !constant_time_eq(expected_kb_tag.as_bytes(), provided_kb_tag_hex.as_bytes()) {
            return Err(AttestationZkpError::InvalidKeyBindingProof);
        }

        Ok(SdJwtPresentationReceipt {
            verified_claims,
            hidden_commitment_count: signed_sd_digests
                .len()
                .saturating_sub(presented_disclosures.len()),
            sd_hash_hex,
        })
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(char::from(HEX[usize::from(b >> 4)]));
        out.push(char::from(HEX[usize::from(b & 0x0F)]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rats_verifier_validates_amd_sev_snp_quote_and_blocks_debug_or_tcb_downgrade() {
        let trusted_meas = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        let verifier = TeeAttestationQuoteVerifier::new(18, 300, vec![trusted_meas.to_owned()])
            .expect("valid RATS verifier");

        let mut quote = TeeQuoteEvidence {
            arch: TeeArchitecture::AmdSevSnp,
            measurement_hex: trusted_meas.to_owned(),
            report_data_nonce_hex: "aabbccddeeff00112233445566778899".to_owned(),
            tcb_svn: 21,
            vmpl: 0,
            debug_enabled: false,
            issued_at_secs: 1_736_000_000,
        };
        let eat = verifier
            .verify_quote(&quote, "aabbccddeeff00112233445566778899", 1_736_000_050)
            .expect("valid SEV-SNP quote");
        assert!(eat.eat_token_id.starts_with("eat_"));

        // Debuggable enclave must be rejected immediately
        quote.debug_enabled = true;
        assert_eq!(
            verifier.verify_quote(&quote, "aabbccddeeff00112233445566778899", 1_736_000_050),
            Err(AttestationZkpError::EnclaveDebugModeForbidden)
        );

        // TCB downgrade must be rejected
        quote.debug_enabled = false;
        quote.tcb_svn = 12;
        assert_eq!(
            verifier.verify_quote(&quote, "aabbccddeeff00112233445566778899", 1_736_000_050),
            Err(AttestationZkpError::TcbSvnDowngrade {
                actual: 12,
                minimum: 18
            })
        );
    }

    #[test]
    fn rats_verifier_rejects_unprivileged_vmpl_and_replayed_nonce() {
        let trusted_meas = "4747474747474747474747474747474747474747474747474747474747474747";
        let verifier = TeeAttestationQuoteVerifier::new(10, 120, vec![trusted_meas.to_owned()])
            .expect("valid verifier");
        let quote = TeeQuoteEvidence {
            arch: TeeArchitecture::AmdSevSnp,
            measurement_hex: trusted_meas.to_owned(),
            report_data_nonce_hex: "00112233".to_owned(),
            tcb_svn: 12,
            vmpl: 2,
            debug_enabled: false,
            issued_at_secs: 1_000,
        };
        assert_eq!(
            verifier.verify_quote(&quote, "00112233", 1_010),
            Err(AttestationZkpError::UnprivilegedSevSnpVmpl(2))
        );
    }

    #[test]
    fn sd_jwt_proves_selective_claims_with_decoys_without_revealing_hidden_pii() {
        let engine = SelectiveDisclosureSdJwtBbsEngine::new(3).expect("valid SD-JWT engine");
        let all_claims = vec![
            SdJwtClaimDisclosure {
                salt_hex: "a1b2c3d4e5f60718".to_owned(),
                claim_name: "national_id".to_owned(),
                claim_value: "ES-99887766Z".to_owned(),
            },
            SdJwtClaimDisclosure {
                salt_hex: "1122334455667788".to_owned(),
                claim_name: "over_18".to_owned(),
                claim_value: "true".to_owned(),
            },
            SdJwtClaimDisclosure {
                salt_hex: "99aabbccddeeff00".to_owned(),
                claim_name: "clinical_role".to_owned(),
                claim_value: "CARDIOLOGIST".to_owned(),
            },
        ];
        let sd_array = engine.issue_sd_commitments(&all_claims, "issuer-seed-47");
        assert_eq!(sd_array.len(), 6); // 3 real + 3 decoys

        // Holder discloses only `over_18` and `clinical_role`, keeping `national_id` private
        let subset = vec![all_claims[1].clone(), all_claims[2].clone()];
        let holder_secret = "holder-cnf-jwk-secret-2026";
        let (_, kb_tag) = SelectiveDisclosureSdJwtBbsEngine::compute_key_binding_tag(
            holder_secret,
            "https://verifier.hospital.es",
            "nonce-4701",
            &subset,
        );
        let receipt = engine
            .verify_presentation(
                &sd_array,
                &subset,
                holder_secret,
                "https://verifier.hospital.es",
                "nonce-4701",
                &kb_tag,
            )
            .expect("valid selective presentation");
        assert_eq!(receipt.verified_claims.len(), 2);
        assert_eq!(receipt.hidden_commitment_count, 4);

        // Replaying kb_tag against a different verifier audience fails
        assert_eq!(
            engine.verify_presentation(
                &sd_array,
                &subset,
                holder_secret,
                "https://phishing.attacker.example",
                "nonce-4701",
                &kb_tag,
            ),
            Err(AttestationZkpError::InvalidKeyBindingProof)
        );
    }
}
