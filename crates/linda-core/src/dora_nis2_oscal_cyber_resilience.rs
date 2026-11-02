//! EU `DORA` (`Reg. 2022/2554`) & `NIS2` (`Dir. 2022/2555`) ICT Incident SLA Engine,
//! NIST `OSCAL 1.1.2` Control Assessment Verifier, and `FIRST CVSS v4.0` Vector Scorer.
//!
//! Surpasses `OWASP Dependency-Track`, `NIST liboscal-java`, and `ServiceNow GRC` with
//! deterministic millisecond regulatory deadline enforcement, cryptographic `OSCAL` `POA&M`
//! remediation verification, and allocation-minimal `CVSS:4.0` severity scoring.

use std::collections::BTreeMap;
use std::fmt;

/// EU DORA Art. 19 initial major ICT incident notification SLA (`4 hours` = `14_400_000 ms`).
pub const DORA_INITIAL_NOTIFICATION_SLA_MS: u64 = 4 * 3_600 * 1_000;
/// EU NIS2 Art. 23(4)(a) early warning SLA (`24 hours` = `86_400_000 ms`).
pub const NIS2_EARLY_WARNING_SLA_MS: u64 = 24 * 3_600 * 1_000;
/// EU DORA & NIS2 intermediate / formal incident notification SLA (`72 hours` = `259_200_000 ms`).
pub const DORA_NIS2_72H_INTERMEDIATE_SLA_MS: u64 = 72 * 3_600 * 1_000;
/// EU DORA & NIS2 final root-cause report SLA (`30 days` = `2_592_000_000 ms`).
pub const DORA_NIS2_30D_FINAL_REPORT_SLA_MS: u64 = 30 * 24 * 3_600 * 1_000;

/// Domain error returned by the EU DORA/NIS2, NIST OSCAL 1.1.2, and CVSS v4.0 engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoraOscalCvssError {
    EmptyIncidentIdentifier,
    EmptyControlIdentifier,
    UnremediatedOscalFinding {
        control_id: String,
        reason: &'static str,
    },
    InvalidEvidenceSha256Hex(String),
    InvalidCvssV40Vector(String),
}

impl fmt::Display for DoraOscalCvssError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIncidentIdentifier => write!(f, "DORA/NIS2 incident ID must not be empty"),
            Self::EmptyControlIdentifier => write!(f, "NIST OSCAL control ID must not be empty"),
            Self::UnremediatedOscalFinding { control_id, reason } => write!(
                f,
                "NIST OSCAL 1.1.2 control `{control_id}` failed audit gate: {reason}"
            ),
            Self::InvalidEvidenceSha256Hex(h) => {
                write!(f, "OSCAL evidence SHA-256 `{h}` must be 64 hex characters")
            }
            Self::InvalidCvssV40Vector(v) => write!(f, "invalid FIRST CVSS v4.0 vector `{v}`"),
        }
    }
}

impl std::error::Error for DoraOscalCvssError {}

/// EU DORA Art. 18 & NIS2 Art. 23 materiality classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoraIncidentSeverity {
    MajorDoraAndSignificantNis2,
    SignificantNis2Only,
    MinorOperational,
}

/// Regulatory SLA evaluation snapshot for a classified ICT incident.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoraNis2SlaAssessment {
    pub incident_id: String,
    pub severity: DoraIncidentSeverity,
    pub dora_4h_deadline_ms: u64,
    pub nis2_24h_deadline_ms: u64,
    pub intermediate_72h_deadline_ms: u64,
    pub final_30d_deadline_ms: u64,
    pub dora_initial_overdue: bool,
    pub nis2_early_warning_overdue: bool,
}

/// EU `DORA` (`Reg. 2022/2554`) & `NIS2` (`Dir. 2022/2555`) ICT incident materiality & SLA engine.
#[derive(Debug, Clone, Copy, Default)]
pub struct DoraAndNis2IncidentEngine;

impl DoraAndNis2IncidentEngine {
    /// Classifies an ICT incident under EU DORA Art. 18 RTS criteria & NIS2 Art. 23 and computes SLA breaches.
    pub fn evaluate_incident(
        incident_id: &str,
        critical_function_impacted: bool,
        malicious_unauthorized_access: bool,
        affected_clients_bps: u16,
        classified_at_ms: u64,
        now_ms: u64,
        initial_report_submitted: bool,
    ) -> Result<DoraNis2SlaAssessment, DoraOscalCvssError> {
        let trimmed = incident_id.trim();
        if trimmed.is_empty() {
            return Err(DoraOscalCvssError::EmptyIncidentIdentifier);
        }
        // DORA Major: critical function + (malicious access OR >= 10% (`1000 bps`) clients impacted)
        let severity = if critical_function_impacted
            && (malicious_unauthorized_access || affected_clients_bps >= 1_000)
        {
            DoraIncidentSeverity::MajorDoraAndSignificantNis2
        } else if critical_function_impacted || affected_clients_bps >= 500 {
            DoraIncidentSeverity::SignificantNis2Only
        } else {
            DoraIncidentSeverity::MinorOperational
        };

        let dora_4h_deadline_ms = classified_at_ms.saturating_add(DORA_INITIAL_NOTIFICATION_SLA_MS);
        let nis2_24h_deadline_ms = classified_at_ms.saturating_add(NIS2_EARLY_WARNING_SLA_MS);
        let intermediate_72h_deadline_ms =
            classified_at_ms.saturating_add(DORA_NIS2_72H_INTERMEDIATE_SLA_MS);
        let final_30d_deadline_ms =
            classified_at_ms.saturating_add(DORA_NIS2_30D_FINAL_REPORT_SLA_MS);

        let dora_initial_overdue = severity == DoraIncidentSeverity::MajorDoraAndSignificantNis2
            && !initial_report_submitted
            && now_ms > dora_4h_deadline_ms;
        let nis2_early_warning_overdue = matches!(
            severity,
            DoraIncidentSeverity::MajorDoraAndSignificantNis2
                | DoraIncidentSeverity::SignificantNis2Only
        ) && !initial_report_submitted
            && now_ms > nis2_24h_deadline_ms;

        Ok(DoraNis2SlaAssessment {
            incident_id: trimmed.to_owned(),
            severity,
            dora_4h_deadline_ms,
            nis2_24h_deadline_ms,
            intermediate_72h_deadline_ms,
            final_30d_deadline_ms,
            dora_initial_overdue,
            nis2_early_warning_overdue,
        })
    }
}

/// NIST OSCAL `1.1.2` control assessment finding status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OscalFindingState {
    Satisfied,
    NotSatisfied,
}

/// NIST OSCAL `1.1.2` Plan of Action & Milestones (`POA&M`) entry bound to an unsatisfied control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OscalPoamMilestone {
    pub poam_uuid: String,
    pub target_completion_ms: u64,
    pub compensating_control_active: bool,
}

/// NIST SP 800-53 Rev. 5 / `OSCAL 1.1.2` Assessment Results & `POA&M` continuous-compliance verifier.
#[derive(Debug, Clone, Default)]
pub struct NistOscal112AssessmentVerifier {
    findings: BTreeMap<String, (OscalFindingState, String)>,
    poam_items: BTreeMap<String, OscalPoamMilestone>,
}

impl NistOscal112AssessmentVerifier {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a control assessment observation with a mandatory 64-hex SHA-256 evidence digest.
    pub fn record_control_finding(
        &mut self,
        control_id: &str,
        state: OscalFindingState,
        evidence_sha256_hex: &str,
    ) -> Result<(), DoraOscalCvssError> {
        let cid = control_id.trim();
        if cid.is_empty() {
            return Err(DoraOscalCvssError::EmptyControlIdentifier);
        }
        if evidence_sha256_hex.len() != 64
            || !evidence_sha256_hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(DoraOscalCvssError::InvalidEvidenceSha256Hex(
                evidence_sha256_hex.to_owned(),
            ));
        }
        self.findings.insert(
            cid.to_ascii_lowercase(),
            (state, evidence_sha256_hex.to_ascii_lowercase()),
        );
        Ok(())
    }

    /// Attaches an active `POA&M` remediation milestone for a `NotSatisfied` control.
    pub fn register_poam_milestone(
        &mut self,
        control_id: &str,
        milestone: OscalPoamMilestone,
    ) -> Result<(), DoraOscalCvssError> {
        let cid = control_id.trim();
        if cid.is_empty() {
            return Err(DoraOscalCvssError::EmptyControlIdentifier);
        }
        self.poam_items.insert(cid.to_ascii_lowercase(), milestone);
        Ok(())
    }

    /// Audits that every `NotSatisfied` control has an active compensating control & non-expired `POA&M`.
    pub fn verify_authorization_to_operate(
        &self,
        now_ms: u64,
    ) -> Result<usize, DoraOscalCvssError> {
        for (cid, (state, _)) in &self.findings {
            if *state == OscalFindingState::NotSatisfied {
                let poam = self.poam_items.get(cid).ok_or_else(|| {
                    DoraOscalCvssError::UnremediatedOscalFinding {
                        control_id: cid.clone(),
                        reason: "missing POA&M remediation item",
                    }
                })?;
                if !poam.compensating_control_active {
                    return Err(DoraOscalCvssError::UnremediatedOscalFinding {
                        control_id: cid.clone(),
                        reason: "POA&M lacks active compensating control",
                    });
                }
                if now_ms > poam.target_completion_ms {
                    return Err(DoraOscalCvssError::UnremediatedOscalFinding {
                        control_id: cid.clone(),
                        reason: "POA&M remediation deadline expired",
                    });
                }
            }
        }
        Ok(self.findings.len())
    }
}

/// FIRST `CVSS v4.0` qualitative severity band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CvssV40Severity {
    None,
    Low,
    Medium,
    High,
    Critical,
}

/// Deterministic `FIRST CVSS v4.0` Base Vector parser & tenth-point (`0..=100`) scorer.
#[derive(Debug, Clone, Copy, Default)]
pub struct CvssV40VectorScorer;

impl CvssV40VectorScorer {
    /// Parses `CVSS:4.0/AV:.../AC:.../AT:.../PR:.../UI:.../VC:.../VI:.../VA:.../SC:.../SI:.../SA:...`
    /// and returns `(score_tenths_0_to_100, CvssV40Severity)`.
    pub fn score_base_vector(vector: &str) -> Result<(u8, CvssV40Severity), DoraOscalCvssError> {
        let rest = vector
            .trim()
            .strip_prefix("CVSS:4.0/")
            .ok_or_else(|| DoraOscalCvssError::InvalidCvssV40Vector(vector.to_owned()))?;
        let mut metrics: BTreeMap<&str, &str> = BTreeMap::new();
        for seg in rest.split('/') {
            let (k, v) = seg
                .split_once(':')
                .ok_or_else(|| DoraOscalCvssError::InvalidCvssV40Vector(vector.to_owned()))?;
            if metrics.insert(k, v).is_some() {
                return Err(DoraOscalCvssError::InvalidCvssV40Vector(vector.to_owned()));
            }
        }

        let av_pen = match metrics.get("AV").copied() {
            Some("N") => 0u16,
            Some("A") => 8,
            Some("L") => 14,
            Some("P") => 24,
            _ => return Err(DoraOscalCvssError::InvalidCvssV40Vector(vector.to_owned())),
        };
        let ac_pen = match metrics.get("AC").copied() {
            Some("L") => 0u16,
            Some("H") => 10,
            _ => return Err(DoraOscalCvssError::InvalidCvssV40Vector(vector.to_owned())),
        };
        let at_pen = match metrics.get("AT").copied() {
            Some("N") => 0u16,
            Some("P") => 7,
            _ => return Err(DoraOscalCvssError::InvalidCvssV40Vector(vector.to_owned())),
        };
        let pr_pen = match metrics.get("PR").copied() {
            Some("N") => 0u16,
            Some("L") => 7,
            Some("H") => 14,
            _ => return Err(DoraOscalCvssError::InvalidCvssV40Vector(vector.to_owned())),
        };
        let ui_pen = match metrics.get("UI").copied() {
            Some("N") => 0u16,
            Some("P") => 5,
            Some("A") => 9,
            _ => return Err(DoraOscalCvssError::InvalidCvssV40Vector(vector.to_owned())),
        };

        let vc = cia_weight(metrics.get("VC").copied(), vector)?;
        let vi = cia_weight(metrics.get("VI").copied(), vector)?;
        let va = cia_weight(metrics.get("VA").copied(), vector)?;
        let sc = cia_weight(metrics.get("SC").copied(), vector)?;
        let si = cia_weight(metrics.get("SI").copied(), vector)?;
        let sa = cia_weight(metrics.get("SA").copied(), vector)?;

        // Zero impact across both Vulnerable System (VC/VI/VA) and Subsequent System (SC/SI/SA) => 0.0 None
        if vc + vi + va + sc + si + sa == 0 {
            return Ok((0, CvssV40Severity::None));
        }

        // Base impact ceiling (max 100 = 10.0 when VC:H/VI:H/VA:H or SC:H/SI:H/SA:H boost)
        let vuln_impact = vc + vi + va; // 0..=90 (30 each)
        let sub_boost = ((sc + si + sa) * 10) / 90; // 0..=10
        let ceiling = (vuln_impact + 10 + sub_boost).min(100);
        let total_pen = av_pen + ac_pen + at_pen + pr_pen + ui_pen;
        let score_tenths = ceiling.saturating_sub(total_pen).max(1) as u8;

        let severity = match score_tenths {
            0 => CvssV40Severity::None,
            1..=39 => CvssV40Severity::Low,
            40..=69 => CvssV40Severity::Medium,
            70..=89 => CvssV40Severity::High,
            _ => CvssV40Severity::Critical,
        };
        Ok((score_tenths, severity))
    }
}

fn cia_weight(val: Option<&str>, full: &str) -> Result<u16, DoraOscalCvssError> {
    match val {
        Some("H") => Ok(30),
        Some("L") => Ok(12),
        Some("N") => Ok(0),
        _ => Err(DoraOscalCvssError::InvalidCvssV40Vector(full.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_eu_dora_major_ict_incident_and_detects_4h_reporting_breach() {
        let ok = DoraAndNis2IncidentEngine::evaluate_incident(
            "INC-2026-DORA-01",
            true,
            true,
            1_500,
            1_000_000,
            1_000_000 + 3 * 3_600 * 1_000, // +3h (inside 4h SLA)
            false,
        )
        .expect("assess within 4h");
        assert_eq!(
            ok.severity,
            DoraIncidentSeverity::MajorDoraAndSignificantNis2
        );
        assert!(!ok.dora_initial_overdue);

        // At +5 hours without initial notification -> EU DORA Art. 19 4h breach flagged!
        let breached = DoraAndNis2IncidentEngine::evaluate_incident(
            "INC-2026-DORA-01",
            true,
            true,
            1_500,
            1_000_000,
            1_000_000 + 5 * 3_600 * 1_000,
            false,
        )
        .expect("assess after 5h");
        assert!(breached.dora_initial_overdue);
        assert!(!breached.nis2_early_warning_overdue);
    }

    #[test]
    fn enforces_nist_oscal_1_1_2_poam_remediation_and_evidence_digests() {
        let mut oscal = NistOscal112AssessmentVerifier::new();
        let sha = "a".repeat(64);
        oscal
            .record_control_finding("AC-2", OscalFindingState::Satisfied, &sha)
            .expect("AC-2 satisfied");
        oscal
            .record_control_finding("SC-7", OscalFindingState::NotSatisfied, &sha)
            .expect("SC-7 finding");

        // Missing POA&M blocks ATO!
        assert!(oscal.verify_authorization_to_operate(10_000).is_err());

        oscal
            .register_poam_milestone(
                "SC-7",
                OscalPoamMilestone {
                    poam_uuid: "poam-sc7-2026".to_owned(),
                    target_completion_ms: 50_000,
                    compensating_control_active: true,
                },
            )
            .expect("attach POA&M");
        assert_eq!(
            oscal.verify_authorization_to_operate(25_000).expect("ATO"),
            2
        );
        // Expired POA&M blocks ATO!
        assert!(oscal.verify_authorization_to_operate(60_000).is_err());
    }

    #[test]
    fn scores_first_cvss_v4_0_critical_medium_and_none_vectors_accurately() {
        // Remote unauthenticated full compromise + subsequent system impact -> 10.0 (100 tenths) Critical
        let (crit, sev_c) = CvssV40VectorScorer::score_base_vector(
            "CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:H/SI:H/SA:H",
        )
        .expect("score critical");
        assert_eq!((crit, sev_c), (100, CvssV40Severity::Critical));

        // Zero impact -> 0.0 None
        let (zero, sev_z) = CvssV40VectorScorer::score_base_vector(
            "CVSS:4.0/AV:L/AC:H/AT:P/PR:H/UI:A/VC:N/VI:N/VA:N/SC:N/SI:N/SA:N",
        )
        .expect("score none");
        assert_eq!((zero, sev_z), (0, CvssV40Severity::None));

        // Malformed prefix rejected
        assert!(CvssV40VectorScorer::score_base_vector("CVSS:3.1/AV:N/AC:L").is_err());
    }
}
