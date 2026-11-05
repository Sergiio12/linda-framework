//! Nuclear Safety Instrumentation & Particle Accelerator Control (`IEC 61513` / `IEEE Std 603`
//! `2-out-of-4` Reactor Protection System Voter, `EPICS v7 pvAccess` Wire Codec, and `ICRP 103`
//! ALARA Occupational Radiation Dosimetry Sievert Guard).
//!
//! Designed with Clean Architecture, SOLID single-responsibility primitives, deterministic integer
//! arithmetic, and zero panics in production code (`AUD-07`).

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// `EPICS v7 pvAccess` (`pva`) protocol magic byte (`0xCA`).
pub const EPICS_PVA_MAGIC: u8 = 0xCA;

/// `EPICS v7 pvAccess` wire protocol version (`2`).
pub const EPICS_PVA_VERSION_V2: u8 = 0x02;

/// `EPICS v7 pvAccess` application command code for `CMD_GET` (`0x0A`).
pub const EPICS_PVA_CMD_GET: u8 = 0x0A;

/// `EPICS v7 pvAccess` application command code for `CMD_PUT` (`0x0D`).
pub const EPICS_PVA_CMD_PUT: u8 = 0x0D;

/// `ICRP Publication 103` recommended annual occupational effective dose ceiling (`20,000 uSv` = `20 mSv`).
pub const ICRP103_ANNUAL_OCCUPATIONAL_LIMIT_USV: u64 = 20_000;

/// Domain error returned by Nuclear RPS, EPICS pvAccess, and ICRP 103 Dosimetry components.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NuclearControlError {
    /// Two or more RPS channels are bypassed simultaneously, violating `IEC 61513` Single-Failure Criterion.
    ExcessiveChannelBypasses { bypassed_count: usize },
    /// Invalid RPS trip setpoint configuration.
    InvalidReactorSetpoint(&'static str),
    /// Malformed or truncated `EPICS pvAccess` wire header.
    InvalidEpicsPvaHeader(&'static str),
    /// Unexpected `EPICS pvAccess` magic byte (`!= 0xCA`) or version (`!= 2`).
    UnsupportedEpicsPvaMagicOrVersion { magic: u8, version: u8 },
    /// `EPICS` Access Security Group (`ASG`) rejected a mutating `CMD_PUT` on an interlocked beamline channel.
    EpicsAsgWriteInterlockDenied { asg_role: String, pv_name: String },
    /// Empty radiation worker badge identifier.
    EmptyWorkerBadgeId,
    /// Acute or annual occupational radiation dose limit exceeded (`ICRP 103` / `ALARA` interlock).
    OccupationalDoseLimitExceeded {
        badge_id: String,
        cumulative_usv: u64,
        limit_usv: u64,
    },
}

impl fmt::Display for NuclearControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExcessiveChannelBypasses { bypassed_count } => write!(
                f,
                "IEC 61513 single-failure violation: {bypassed_count} RPS channels bypassed (max 1)"
            ),
            Self::InvalidReactorSetpoint(msg) => write!(f, "invalid reactor trip setpoint: {msg}"),
            Self::InvalidEpicsPvaHeader(msg) => write!(f, "invalid EPICS pvAccess header: {msg}"),
            Self::UnsupportedEpicsPvaMagicOrVersion { magic, version } => write!(
                f,
                "unsupported EPICS pvAccess magic 0x{magic:02X} or version {version}"
            ),
            Self::EpicsAsgWriteInterlockDenied { asg_role, pv_name } => write!(
                f,
                "EPICS ASG role `{asg_role}` denied CMD_PUT write to interlocked PV `{pv_name}`"
            ),
            Self::EmptyWorkerBadgeId => f.write_str("worker dosimeter badge_id cannot be empty"),
            Self::OccupationalDoseLimitExceeded {
                badge_id,
                cumulative_usv,
                limit_usv,
            } => write!(
                f,
                "ICRP 103 dose ceiling exceeded for `{badge_id}`: {cumulative_usv} uSv > {limit_usv} uSv"
            ),
        }
    }
}

impl Error for NuclearControlError {}

/// Single division measurement channel feeding the `IEC 61513` 4-division Reactor Protection System.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RpsDivisionChannelSample {
    /// Neutron flux in tenths of percent Rated Thermal Power (`1000` = `100.0 %RTP`).
    pub neutron_flux_deci_pct_rtp: u32,
    /// Reactor coolant core-exit temperature in tenths of degrees Celsius (`3250` = `325.0 C`).
    pub core_exit_temp_deci_c: u32,
    /// Maintenance bypass switch state (at most 1 of 4 divisions may be bypassed, degrading `2oo4` to `2oo3`).
    pub maintenance_bypassed: bool,
}

/// Deterministic Safety Class 1E voting outcome of `Iec61513TwoOutOfFourReactorTripVoter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactorProtectionVerdict {
    /// Fewer than 2 divisions demand a trip and all 4 divisions are active (`2oo4`).
    NominalCoreOperation,
    /// Maintenance bypass active (`2oo3` degraded mode) or single-channel half-trip alarm (`1oo4`).
    SingleChannelAlertOrDegraded2oo3,
    /// Coincidence threshold (`>= 2` tripped divisions) reached: de-energize CRDMs for immediate SCRAM!
    ReactorScramControlRodDrop,
}

/// `IEC 61513` / `IEEE Std 603` Safety Class 1E `2-out-of-4` (`2oo4`) Reactor Protection System (`RPS`) Voter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Iec61513TwoOutOfFourReactorTripVoter {
    max_flux_deci_pct_rtp: u32,
    max_core_exit_temp_deci_c: u32,
}

impl Iec61513TwoOutOfFourReactorTripVoter {
    /// Creates a `2oo4` reactor trip voter with high-flux (`%RTP * 10`) and high-temperature (`C * 10`) trip setpoints.
    pub fn new(
        max_flux_deci_pct_rtp: u32,
        max_core_exit_temp_deci_c: u32,
    ) -> Result<Self, NuclearControlError> {
        if !(1..=1_500).contains(&max_flux_deci_pct_rtp) {
            return Err(NuclearControlError::InvalidReactorSetpoint(
                "neutron flux trip setpoint must be within 1..=1500 (0.1%..=150.0% RTP)",
            ));
        }
        if !(1_000..=6_500).contains(&max_core_exit_temp_deci_c) {
            return Err(NuclearControlError::InvalidReactorSetpoint(
                "core-exit temperature trip setpoint must be within 100.0 C..=650.0 C",
            ));
        }
        Ok(Self {
            max_flux_deci_pct_rtp,
            max_core_exit_temp_deci_c,
        })
    }

    /// Evaluates 4 galvanically isolated RPS divisions under `2oo4` coincidence (auto-degrading to `2oo3` on 1 bypass).
    pub fn evaluate_four_divisions(
        &self,
        divisions: &[RpsDivisionChannelSample; 4],
    ) -> Result<(usize, ReactorProtectionVerdict), NuclearControlError> {
        let bypassed_count = divisions.iter().filter(|d| d.maintenance_bypassed).count();
        if bypassed_count >= 2 {
            return Err(NuclearControlError::ExcessiveChannelBypasses { bypassed_count });
        }

        let mut tripped_divisions = 0_usize;
        for div in divisions.iter().filter(|d| !d.maintenance_bypassed) {
            if div.neutron_flux_deci_pct_rtp >= self.max_flux_deci_pct_rtp
                || div.core_exit_temp_deci_c >= self.max_core_exit_temp_deci_c
            {
                tripped_divisions += 1;
            }
        }

        let verdict = if tripped_divisions >= 2 {
            ReactorProtectionVerdict::ReactorScramControlRodDrop
        } else if tripped_divisions == 1 || bypassed_count == 1 {
            ReactorProtectionVerdict::SingleChannelAlertOrDegraded2oo3
        } else {
            ReactorProtectionVerdict::NominalCoreOperation
        };
        Ok((tripped_divisions, verdict))
    }
}

/// Parsed `EPICS v7 pvAccess` (`pva`) 8-byte message header + channel request metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedEpicsPvaRequest {
    pub command: u8,
    pub request_id: u32,
    pub pv_name: String,
    pub setpoint_micro_tesla: i64,
}

/// `EPICS v7 pvAccess` deterministic wire codec and Access Security Group (`ASG`) beamline interlock guard.
#[derive(Debug, Clone)]
pub struct EpicsPvAccessWireGuard {
    authorized_put_roles: BTreeSet<String>,
}

impl EpicsPvAccessWireGuard {
    /// Creates an `EPICS pvAccess` wire guard granting `CMD_PUT` write privilege only to `authorized_roles`.
    #[must_use]
    pub fn new(authorized_roles: &[&str]) -> Self {
        let authorized_put_roles = authorized_roles
            .iter()
            .map(|r| r.trim().to_owned())
            .filter(|r| !r.is_empty())
            .collect();
        Self {
            authorized_put_roles,
        }
    }

    /// Encodes a deterministic `EPICS pvAccess` v2 big-endian application frame (`8-byte` header + payload).
    pub fn encode_pva_frame(
        command: u8,
        request_id: u32,
        pv_name: &str,
        setpoint_micro_tesla: i64,
    ) -> Result<Vec<u8>, NuclearControlError> {
        let pv_bytes = pv_name.trim().as_bytes();
        if pv_bytes.is_empty() || pv_bytes.len() > 127 {
            return Err(NuclearControlError::InvalidEpicsPvaHeader(
                "EPICS PV name must be 1..=127 ASCII bytes",
            ));
        }
        let payload_len = 4 + 1 + pv_bytes.len() + 8;
        let mut out = Vec::with_capacity(8 + payload_len);
        out.push(EPICS_PVA_MAGIC);
        out.push(EPICS_PVA_VERSION_V2);
        out.push(0x80); // Bit 7 = Big-Endian server/application message flag
        out.push(command);
        out.extend_from_slice(&(payload_len as u32).to_be_bytes());
        out.extend_from_slice(&request_id.to_be_bytes());
        out.push(pv_bytes.len() as u8);
        out.extend_from_slice(pv_bytes);
        out.extend_from_slice(&setpoint_micro_tesla.to_be_bytes());
        Ok(out)
    }

    /// Verifies `EPICS pvAccess` framing and enforces `ASG` write authorization on `CMD_PUT` (`0x0D`).
    pub fn decode_and_authorize(
        &self,
        wire: &[u8],
        asg_role: &str,
    ) -> Result<DecodedEpicsPvaRequest, NuclearControlError> {
        if wire.len() < 8 + 4 + 1 + 8 {
            return Err(NuclearControlError::InvalidEpicsPvaHeader(
                "frame shorter than minimum 21-byte pvAccess request",
            ));
        }
        let magic = wire[0];
        let version = wire[1];
        if magic != EPICS_PVA_MAGIC || version != EPICS_PVA_VERSION_V2 {
            return Err(NuclearControlError::UnsupportedEpicsPvaMagicOrVersion { magic, version });
        }
        let command = wire[3];
        let declared_len = u32::from_be_bytes([wire[4], wire[5], wire[6], wire[7]]) as usize;
        if wire.len() != 8 + declared_len {
            return Err(NuclearControlError::InvalidEpicsPvaHeader(
                "pvAccess payload_size header mismatch",
            ));
        }
        let request_id = u32::from_be_bytes([wire[8], wire[9], wire[10], wire[11]]);
        let name_len = wire[12] as usize;
        if name_len == 0 || 13 + name_len + 8 != wire.len() {
            return Err(NuclearControlError::InvalidEpicsPvaHeader(
                "pvAccess PV string length out of bounds",
            ));
        }
        let pv_name = std::str::from_utf8(&wire[13..13 + name_len])
            .map_err(|_| NuclearControlError::InvalidEpicsPvaHeader("non-UTF8 PV name"))?
            .to_owned();
        let sp_idx = 13 + name_len;
        let setpoint_micro_tesla = i64::from_be_bytes([
            wire[sp_idx],
            wire[sp_idx + 1],
            wire[sp_idx + 2],
            wire[sp_idx + 3],
            wire[sp_idx + 4],
            wire[sp_idx + 5],
            wire[sp_idx + 6],
            wire[sp_idx + 7],
        ]);

        if command == EPICS_PVA_CMD_PUT && !self.authorized_put_roles.contains(asg_role.trim()) {
            return Err(NuclearControlError::EpicsAsgWriteInterlockDenied {
                asg_role: asg_role.trim().to_owned(),
                pv_name,
            });
        }

        Ok(DecodedEpicsPvaRequest {
            command,
            request_id,
            pv_name,
            setpoint_micro_tesla,
        })
    }
}

/// `ICRP Publication 103` radiation type weighting factor ($w_R$).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadiationParticleKind {
    /// Gamma / X-ray photons and beta electrons ($w_R = 1$).
    GammaOrBetaPhoton,
    /// High-energy accelerator protons and charged pions ($w_R = 2$).
    ProtonBeam,
    /// Alpha particles, fission fragments, and ~1 MeV fast neutrons ($w_R = 20$).
    FastNeutronOrAlpha,
}

impl RadiationParticleKind {
    /// Returns the `ICRP 103` Table 2 dimensionless radiation weighting factor $w_R$.
    #[must_use]
    pub const fn icrp103_weighting_factor(self) -> u64 {
        match self {
            Self::GammaOrBetaPhoton => 1,
            Self::ProtonBeam => 2,
            Self::FastNeutronOrAlpha => 20,
        }
    }
}

/// `ICRP 103` ALARA Occupational Radiation Dosimetry Ledger tracking cumulative micro-Sieverts ($\mu\text{Sv}$).
#[derive(Debug, Clone)]
pub struct Icrp103AlaraDosimetrySievertLedger {
    annual_limit_usv: u64,
    acute_shift_limit_usv: u64,
    worker_cumulative_usv: BTreeMap<String, u64>,
}

impl Icrp103AlaraDosimetrySievertLedger {
    /// Creates an occupational dosimetry ledger enforcing both per-shift ALARA and annual `ICRP 103` limits.
    #[must_use]
    pub fn new(annual_limit_usv: u64, acute_shift_limit_usv: u64) -> Self {
        Self {
            annual_limit_usv: annual_limit_usv.max(100),
            acute_shift_limit_usv: acute_shift_limit_usv.max(10),
            worker_cumulative_usv: BTreeMap::new(),
        }
    }

    /// Converts absorbed physical dose in micro-Gray ($\mu\text{Gy}$) into equivalent dose $H_T$ ($\mu\text{Sv}$) and updates worker ledger.
    pub fn record_absorbed_exposure(
        &mut self,
        badge_id: &str,
        particle: RadiationParticleKind,
        absorbed_micro_gray: u64,
    ) -> Result<u64, NuclearControlError> {
        let trimmed = badge_id.trim();
        if trimmed.is_empty() {
            return Err(NuclearControlError::EmptyWorkerBadgeId);
        }
        let delta_usv = absorbed_micro_gray.saturating_mul(particle.icrp103_weighting_factor());
        if delta_usv > self.acute_shift_limit_usv {
            return Err(NuclearControlError::OccupationalDoseLimitExceeded {
                badge_id: trimmed.to_owned(),
                cumulative_usv: delta_usv,
                limit_usv: self.acute_shift_limit_usv,
            });
        }
        let current = self
            .worker_cumulative_usv
            .get(trimmed)
            .copied()
            .unwrap_or(0);
        let updated = current.saturating_add(delta_usv);
        if updated > self.annual_limit_usv {
            return Err(NuclearControlError::OccupationalDoseLimitExceeded {
                badge_id: trimmed.to_owned(),
                cumulative_usv: updated,
                limit_usv: self.annual_limit_usv,
            });
        }
        self.worker_cumulative_usv
            .insert(trimmed.to_owned(), updated);
        Ok(updated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iec61513_2oo4_voter_trips_on_two_channels_degrades_to_2oo3_and_blocks_dual_bypass() {
        let voter = Iec61513TwoOutOfFourReactorTripVoter::new(1_090, 3_450)
            .expect("109.0% RTP and 345.0 C trip setpoints");
        let nominal = [RpsDivisionChannelSample {
            neutron_flux_deci_pct_rtp: 1_000,
            core_exit_temp_deci_c: 3_180,
            maintenance_bypassed: false,
        }; 4];
        assert_eq!(
            voter.evaluate_four_divisions(&nominal),
            Ok((0, ReactorProtectionVerdict::NominalCoreOperation))
        );

        let mut two_high_flux = nominal;
        two_high_flux[0].neutron_flux_deci_pct_rtp = 1_105;
        two_high_flux[2].core_exit_temp_deci_c = 3_480;
        assert_eq!(
            voter.evaluate_four_divisions(&two_high_flux),
            Ok((2, ReactorProtectionVerdict::ReactorScramControlRodDrop))
        );

        let mut dual_bypass = nominal;
        dual_bypass[0].maintenance_bypassed = true;
        dual_bypass[1].maintenance_bypassed = true;
        assert_eq!(
            voter.evaluate_four_divisions(&dual_bypass),
            Err(NuclearControlError::ExcessiveChannelBypasses { bypassed_count: 2 })
        );
    }

    #[test]
    fn epics_pvaccess_verifies_0xca_framing_and_enforces_asg_beamline_put_interlock() {
        let guard = EpicsPvAccessWireGuard::new(&["MCR_CHIEF_OPERATOR", "MPS_SAFETY_PLC"]);
        let put_frame = EpicsPvAccessWireGuard::encode_pva_frame(
            EPICS_PVA_CMD_PUT,
            77,
            "CERN:LHC:DIPOLE:MB_A12:BFIELD",
            8_330_000,
        )
        .expect("valid EPICS pvAccess frame");
        let decoded = guard
            .decode_and_authorize(&put_frame, "MCR_CHIEF_OPERATOR")
            .expect("authorized operator");
        assert_eq!(decoded.request_id, 77);
        assert_eq!(decoded.setpoint_micro_tesla, 8_330_000);

        assert!(matches!(
            guard.decode_and_authorize(&put_frame, "GUEST_READONLY"),
            Err(NuclearControlError::EpicsAsgWriteInterlockDenied { .. })
        ));
    }

    #[test]
    fn icrp103_dosimetry_applies_fast_neutron_wr20_and_enforces_alara_sievert_limits() {
        let mut ledger =
            Icrp103AlaraDosimetrySievertLedger::new(ICRP103_ANNUAL_OCCUPATIONAL_LIMIT_USV, 2_000);
        // 50 uGy fast neutrons * w_R(20) = 1,000 uSv (1.0 mSv)
        assert_eq!(
            ledger.record_absorbed_exposure(
                "RAD-TECH-04",
                RadiationParticleKind::FastNeutronOrAlpha,
                50
            ),
            Ok(1_000)
        );
        // Acute spike 150 uGy * 20 = 3,000 uSv > 2,000 uSv shift limit -> immediate interlock!
        assert!(matches!(
            ledger.record_absorbed_exposure(
                "RAD-TECH-04",
                RadiationParticleKind::FastNeutronOrAlpha,
                150
            ),
            Err(NuclearControlError::OccupationalDoseLimitExceeded { .. })
        ));
    }
}
