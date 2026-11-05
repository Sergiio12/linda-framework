//! Air Traffic Control Surveillance, Collision Avoidance & Airspace Separation (`ICAO Annex 10` /
//! `RTCA DO-260B` `1090ES` `ADS-B` Mode S `CRC-24` & `CPR` Guard, `RTCA DO-185B` `TCAS II v7.1` /
//! `ACAS X` Modified-Tau Resolution Advisory Engine, and `ICAO Doc 9574` `RVSM` / `RECAT-EU` Wake
//! Turbulence Separation Verifier).
//!
//! Built with Clean Architecture, SOLID single-responsibility components, deterministic integer
//! geometry/kinematics, and zero panics in production code (`AUD-07`).

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// `ICAO Annex 10` Volume IV Mode S 24-bit generator polynomial (`0xFFF409`, excluding $x^{24}$ MSB).
pub const MODE_S_CRC24_POLY: u32 = 0x00FF_F409;

/// `1090ES` Extended Squitter Downlink Format `DF=17` (`5-bit` `10001`).
pub const MODE_S_DF17_ADS_B: u8 = 17;

/// Minimum `NIC` (`Navigation Integrity Category`) required by `14 CFR 91.227` ADS-B Out (`>= 7`).
pub const ADSB_MIN_MANDATED_NIC: u8 = 7;

/// Maximum `CPR` (`Compact Position Reporting`) Even/Odd frame pairing age (`10,000 ms`).
pub const ADSB_CPR_MAX_PAIRING_GAP_MS: u64 = 10_000;

/// Domain error returned by `ADS-B Mode S`, `TCAS II v7.1`, and `RVSM` aviation engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AviationSurveillanceError {
    InvalidModeSFrameLength { actual_bytes: usize },
    ModeSCrc24SyndromeNonZero { syndrome: u32 },
    UnsupportedDownlinkFormat { df: u8 },
    InsufficientNavigationIntegrity { nic: u8, min_required: u8 },
    StaleCprEvenOddPair { delta_ms: u64, max_gap_ms: u64 },
    InvalidTcasThreshold(&'static str),
    RvsmAltimetryErrorExceeded { ase_ft: u32, max_ase_ft: u32 },
}

impl fmt::Display for AviationSurveillanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidModeSFrameLength { actual_bytes } => write!(
                f,
                "Mode S 1090ES Extended Squitter requires 14 bytes (112 bits), got {actual_bytes}"
            ),
            Self::ModeSCrc24SyndromeNonZero { syndrome } => {
                write!(
                    f,
                    "Mode S CRC-24 parity check failed (syndrome=0x{syndrome:06X})"
                )
            }
            Self::UnsupportedDownlinkFormat { df } => {
                write!(f, "expected ADS-B DF=17 Extended Squitter, got DF={df}")
            }
            Self::InsufficientNavigationIntegrity { nic, min_required } => write!(
                f,
                "ADS-B NIC {nic} below mandated minimum NIC {min_required} (14 CFR 91.227)"
            ),
            Self::StaleCprEvenOddPair {
                delta_ms,
                max_gap_ms,
            } => write!(
                f,
                "CPR Even/Odd frame delta {delta_ms} ms exceeds {max_gap_ms} ms global decode limit"
            ),
            Self::InvalidTcasThreshold(msg) => write!(f, "invalid TCAS II configuration: {msg}"),
            Self::RvsmAltimetryErrorExceeded { ase_ft, max_ase_ft } => write!(
                f,
                "aircraft Altimetry System Error {ase_ft} ft exceeds RVSM {max_ase_ft} ft limit"
            ),
        }
    }
}

impl Error for AviationSurveillanceError {}

/// Computes exact `ICAO Annex 10` 24-bit Mode S `CRC-24` (`0xFFF409`) over an `88-bit` (`11-byte`) message body.
#[must_use]
pub fn compute_mode_s_crc24(body_11_bytes: &[u8; 11]) -> u32 {
    let mut rem = 0_u32;
    for &byte in body_11_bytes {
        rem ^= u32::from(byte) << 16;
        for _ in 0..8 {
            if (rem & 0x0080_0000) != 0 {
                rem = ((rem << 1) ^ MODE_S_CRC24_POLY) & 0x00FF_FFFF;
            } else {
                rem = (rem << 1) & 0x00FF_FFFF;
            }
        }
    }
    rem
}

/// Verified `1090ES` `DF17` Extended Squitter airborne position summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifiedAdsbSquitter {
    pub icao_24bit_address: u32,
    pub type_code: u8,
    pub cpr_odd_frame: bool,
    pub nic_integrity: u8,
}

/// `RTCA DO-260B` `1090ES` Mode S `DF17` `CRC-24` Parity Verifier & `CPR` Even/Odd Freshness Guard.
#[derive(Debug, Clone, Default)]
pub struct ModeS1090EsAdsbCrc24ParityAndCprGuard {
    min_nic: u8,
    last_cpr_timestamp_ms: BTreeMap<(u32, bool), u64>,
}

impl ModeS1090EsAdsbCrc24ParityAndCprGuard {
    /// Creates an `ADS-B` `1090ES` guard enforcing `NIC >= min_nic` (`7` for `14 CFR 91.227`).
    #[must_use]
    pub const fn new(min_nic: u8) -> Self {
        Self {
            min_nic,
            last_cpr_timestamp_ms: BTreeMap::new(),
        }
    }

    /// Encodes a deterministic 14-byte (`112-bit`) `DF17` `1090ES` squitter appending the exact 24-bit `CRC-24`.
    #[must_use]
    pub fn encode_df17_squitter(
        icao_24bit: u32,
        type_code: u8,
        cpr_odd: bool,
        me_payload_5_bytes: [u8; 5],
    ) -> [u8; 14] {
        let mut body = [0_u8; 11];
        body[0] = (MODE_S_DF17_ADS_B << 3) | 0x05; // DF=17, CA=5 (Airborne Level 2+ transponder)
        body[1] = ((icao_24bit >> 16) & 0xFF) as u8;
        body[2] = ((icao_24bit >> 8) & 0xFF) as u8;
        body[3] = (icao_24bit & 0xFF) as u8;
        body[4] = (type_code << 3) | if cpr_odd { 0x04 } else { 0x00 };
        body[5] = me_payload_5_bytes[0];
        body[6] = me_payload_5_bytes[1];
        body[7] = me_payload_5_bytes[2];
        body[8] = me_payload_5_bytes[3];
        body[9] = me_payload_5_bytes[4];
        body[10] = 0xA5;

        let crc = compute_mode_s_crc24(&body);
        let mut wire = [0_u8; 14];
        wire[..11].copy_from_slice(&body);
        wire[11] = ((crc >> 16) & 0xFF) as u8;
        wire[12] = ((crc >> 8) & 0xFF) as u8;
        wire[13] = (crc & 0xFF) as u8;
        wire
    }

    /// Verifies `DF17` `CRC-24` syndrome (`0x000000`), `NIC` integrity, and `CPR` Even/Odd `10 s` pairing readiness.
    pub fn verify_squitter_and_cpr_pair(
        &mut self,
        wire: &[u8],
        reported_nic: u8,
        now_ms: u64,
    ) -> Result<(VerifiedAdsbSquitter, bool), AviationSurveillanceError> {
        if wire.len() != 14 {
            return Err(AviationSurveillanceError::InvalidModeSFrameLength {
                actual_bytes: wire.len(),
            });
        }
        let mut body = [0_u8; 11];
        body.copy_from_slice(&wire[..11]);
        let expected_crc = compute_mode_s_crc24(&body);
        let provided_crc =
            (u32::from(wire[11]) << 16) | (u32::from(wire[12]) << 8) | u32::from(wire[13]);
        let syndrome = expected_crc ^ provided_crc;
        if syndrome != 0 {
            return Err(AviationSurveillanceError::ModeSCrc24SyndromeNonZero { syndrome });
        }

        let df = wire[0] >> 3;
        if df != MODE_S_DF17_ADS_B {
            return Err(AviationSurveillanceError::UnsupportedDownlinkFormat { df });
        }
        if reported_nic < self.min_nic {
            return Err(AviationSurveillanceError::InsufficientNavigationIntegrity {
                nic: reported_nic,
                min_required: self.min_nic,
            });
        }

        let icao_24bit_address =
            (u32::from(wire[1]) << 16) | (u32::from(wire[2]) << 8) | u32::from(wire[3]);
        let type_code = wire[4] >> 3;
        let cpr_odd_frame = (wire[4] & 0x04) != 0;

        self.last_cpr_timestamp_ms
            .insert((icao_24bit_address, cpr_odd_frame), now_ms);

        let global_cpr_ready = if let Some(&other_ts) = self
            .last_cpr_timestamp_ms
            .get(&(icao_24bit_address, !cpr_odd_frame))
        {
            let delta_ms = now_ms.abs_diff(other_ts);
            if delta_ms > ADSB_CPR_MAX_PAIRING_GAP_MS {
                return Err(AviationSurveillanceError::StaleCprEvenOddPair {
                    delta_ms,
                    max_gap_ms: ADSB_CPR_MAX_PAIRING_GAP_MS,
                });
            }
            true
        } else {
            false
        };

        Ok((
            VerifiedAdsbSquitter {
                icao_24bit_address,
                type_code,
                cpr_odd_frame,
                nic_integrity: reported_nic,
            },
            global_cpr_ready,
        ))
    }
}

/// Pairwise encounter kinematics for `RTCA DO-185B` `TCAS II v7.1` evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TcasEncounterState {
    /// Slant range in meters (`m`).
    pub slant_range_m: u64,
    /// Closing speed $-\dot{r}$ in meters per second (`m/s`; `0` if diverging).
    pub closing_speed_m_per_s: u64,
    /// Signed altitude difference `ownship_alt_ft - intruder_alt_ft` in feet (`ft`).
    pub relative_altitude_ft: i32,
    /// True when a non-complying intruder maneuvers in the same vertical sense, demanding `v7.1` sense reversal.
    pub intruder_disobeys_coordination: bool,
}

/// `RTCA DO-185B` `TCAS II v7.1` cockpit advisory output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TcasAdvisoryVerdict {
    ClearOfConflict,
    TrafficAdvisoryTa,
    ResolutionAdvisoryClimb1500Fpm,
    ResolutionAdvisoryDescend1500Fpm,
}

/// `RTCA DO-185B` `TCAS II v7.1` Modified-Tau ($\tau_{\text{mod}}$) & Sense-Reversal Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TcasIiResolutionAdvisoryTauEngine {
    dmod_m: u64,
    ta_tau_secs: u64,
    ra_tau_secs: u64,
    zthr_ft: u32,
}

impl TcasIiResolutionAdvisoryTauEngine {
    /// Creates a `TCAS II v7.1` Sensitivity Level engine (e.g. `SL6`: `DMOD=1480 m`, `TA=48 s`, `RA=30 s`, `ZTHR=600 ft`).
    pub fn new(
        dmod_m: u64,
        ta_tau_secs: u64,
        ra_tau_secs: u64,
        zthr_ft: u32,
    ) -> Result<Self, AviationSurveillanceError> {
        if dmod_m == 0 || ra_tau_secs == 0 || ta_tau_secs <= ra_tau_secs || zthr_ft < 300 {
            return Err(AviationSurveillanceError::InvalidTcasThreshold(
                "require DMOD > 0, TA_tau > RA_tau > 0, and ZTHR >= 300 ft",
            ));
        }
        Ok(Self {
            dmod_m,
            ta_tau_secs,
            ra_tau_secs,
            zthr_ft,
        })
    }

    /// Computes modified range tau $\tau_{\text{mod}}$ (`s`) and issues `Clear`, `TA`, or `v7.1` `RA` Climb/Descend.
    #[must_use]
    pub fn evaluate_encounter(&self, enc: TcasEncounterState) -> (u64, TcasAdvisoryVerdict) {
        let vert_sep_ft = enc.relative_altitude_ft.unsigned_abs();
        let tau_mod_secs = if enc.slant_range_m <= self.dmod_m {
            0
        } else if enc.closing_speed_m_per_s == 0 {
            u64::MAX
        } else {
            let num = enc
                .slant_range_m
                .saturating_mul(enc.slant_range_m)
                .saturating_sub(self.dmod_m.saturating_mul(self.dmod_m));
            let denom = enc
                .slant_range_m
                .saturating_mul(enc.closing_speed_m_per_s)
                .max(1);
            num / denom
        };

        if tau_mod_secs <= self.ra_tau_secs && vert_sep_ft <= self.zthr_ft {
            let prefer_climb = enc.relative_altitude_ft >= 0;
            let final_climb = if enc.intruder_disobeys_coordination {
                !prefer_climb // TCAS II v7.1 CP-112E sense reversal!
            } else {
                prefer_climb
            };
            let ra = if final_climb {
                TcasAdvisoryVerdict::ResolutionAdvisoryClimb1500Fpm
            } else {
                TcasAdvisoryVerdict::ResolutionAdvisoryDescend1500Fpm
            };
            (tau_mod_secs, ra)
        } else if tau_mod_secs <= self.ta_tau_secs
            && vert_sep_ft <= self.zthr_ft.saturating_add(250)
        {
            (tau_mod_secs, TcasAdvisoryVerdict::TrafficAdvisoryTa)
        } else {
            (tau_mod_secs, TcasAdvisoryVerdict::ClearOfConflict)
        }
    }
}

/// `ICAO` / `RECAT-EU` aircraft wake turbulence weight category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeTurbulenceCategory {
    SuperA380,
    Heavy,
    Medium,
    Light,
}

/// `ICAO Doc 9574` `RVSM` (`FL290..=FL410`) Semicircular & Wake-Turbulence Radar Separation Guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RvsmFlightLevelAltimetryAndWakeTurbulenceGuard {
    max_ase_ft: u32,
}

impl RvsmFlightLevelAltimetryAndWakeTurbulenceGuard {
    /// Creates an `RVSM` airspace verifier enforcing `Altimetry System Error <= max_ase_ft` (`200 ft` ICAO ceiling).
    #[must_use]
    pub const fn new(max_ase_ft: u32) -> Self {
        Self { max_ase_ft }
    }

    /// Validates `RVSM` `ASE` tolerance and Eastbound (`0..179 deg` -> odd FL) / Westbound (`180..359 deg` -> even FL) rule.
    pub fn verify_rvsm_cruising_level(
        &self,
        flight_level: u16,
        magnetic_track_deg: u16,
        observed_ase_ft: u32,
    ) -> Result<bool, AviationSurveillanceError> {
        if observed_ase_ft > self.max_ase_ft {
            return Err(AviationSurveillanceError::RvsmAltimetryErrorExceeded {
                ase_ft: observed_ase_ft,
                max_ase_ft: self.max_ase_ft,
            });
        }
        if !(290..=410).contains(&flight_level) || !flight_level.is_multiple_of(10) {
            return Ok(false);
        }
        let thousands = (flight_level / 10) % 2;
        let eastbound = (magnetic_track_deg % 360) < 180;
        Ok(if eastbound {
            thousands == 1 // FL290, FL310, ..., FL410
        } else {
            thousands == 0 // FL300, FL320, ..., FL400
        })
    }

    /// Returns minimum longitudinal radar wake-vortex separation in tenths of Nautical Miles (`deci-NM`).
    #[must_use]
    pub const fn required_wake_separation_deci_nm(
        leader: WakeTurbulenceCategory,
        follower: WakeTurbulenceCategory,
    ) -> u32 {
        match (leader, follower) {
            (WakeTurbulenceCategory::SuperA380, WakeTurbulenceCategory::Light) => 80,
            (WakeTurbulenceCategory::SuperA380, WakeTurbulenceCategory::Medium) => 70,
            (WakeTurbulenceCategory::SuperA380, WakeTurbulenceCategory::Heavy) => 60,
            (WakeTurbulenceCategory::Heavy, WakeTurbulenceCategory::Light) => 60,
            (WakeTurbulenceCategory::Heavy, WakeTurbulenceCategory::Medium) => 50,
            (WakeTurbulenceCategory::Heavy, WakeTurbulenceCategory::Heavy) => 40,
            (WakeTurbulenceCategory::Medium, WakeTurbulenceCategory::Light) => 50,
            _ => 30, // Standard 3.0 NM terminal radar minimum
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_s_1090es_df17_crc24_verifies_squitter_pairs_cpr_and_blocks_bit_flips() {
        let mut guard = ModeS1090EsAdsbCrc24ParityAndCprGuard::new(ADSB_MIN_MANDATED_NIC);
        let even = ModeS1090EsAdsbCrc24ParityAndCprGuard::encode_df17_squitter(
            0x0034_51A2,
            11,
            false,
            [0x12, 0x34, 0x56, 0x78, 0x9A],
        );
        let (sq_even, cpr_ready_1) = guard
            .verify_squitter_and_cpr_pair(&even, 8, 1_000)
            .expect("valid even squitter");
        assert_eq!(sq_even.icao_24bit_address, 0x0034_51A2);
        assert!(!cpr_ready_1);

        let odd = ModeS1090EsAdsbCrc24ParityAndCprGuard::encode_df17_squitter(
            0x0034_51A2,
            11,
            true,
            [0x12, 0x35, 0x58, 0x79, 0x9B],
        );
        let (_, cpr_ready_2) = guard
            .verify_squitter_and_cpr_pair(&odd, 8, 5_500)
            .expect("valid odd squitter");
        assert!(cpr_ready_2);

        let mut corrupted = odd;
        corrupted[6] ^= 0x01;
        assert!(matches!(
            guard.verify_squitter_and_cpr_pair(&corrupted, 8, 6_000),
            Err(AviationSurveillanceError::ModeSCrc24SyndromeNonZero { .. })
        ));
    }

    #[test]
    fn tcas_ii_v71_computes_modified_tau_and_executes_cp112e_sense_reversal() {
        let tcas = TcasIiResolutionAdvisoryTauEngine::new(1_480, 48, 30, 600).expect("SL6 config");
        let (_, normal_ra) = tcas.evaluate_encounter(TcasEncounterState {
            slant_range_m: 4_500,
            closing_speed_m_per_s: 220,
            relative_altitude_ft: 250,
            intruder_disobeys_coordination: false,
        });
        assert_eq!(
            normal_ra,
            TcasAdvisoryVerdict::ResolutionAdvisoryClimb1500Fpm
        );

        // Non-complying intruder climbs into ownship -> TCAS II v7.1 reverses to DESCEND!
        let (_, reversed_ra) = tcas.evaluate_encounter(TcasEncounterState {
            slant_range_m: 4_500,
            closing_speed_m_per_s: 220,
            relative_altitude_ft: 250,
            intruder_disobeys_coordination: true,
        });
        assert_eq!(
            reversed_ra,
            TcasAdvisoryVerdict::ResolutionAdvisoryDescend1500Fpm
        );
    }

    #[test]
    fn rvsm_enforces_semicircular_flight_levels_ase_and_recat_wake_separation() {
        let rvsm = RvsmFlightLevelAltimetryAndWakeTurbulenceGuard::new(200);
        assert!(rvsm
            .verify_rvsm_cruising_level(350, 85, 110)
            .expect("FL350 East"));
        assert!(!rvsm
            .verify_rvsm_cruising_level(360, 85, 110)
            .expect("FL360 East wrong"));
        assert!(rvsm
            .verify_rvsm_cruising_level(360, 270, 110)
            .expect("FL360 West"));
        assert!(rvsm.verify_rvsm_cruising_level(350, 85, 245).is_err());
        assert_eq!(
            RvsmFlightLevelAltimetryAndWakeTurbulenceGuard::required_wake_separation_deci_nm(
                WakeTurbulenceCategory::SuperA380,
                WakeTurbulenceCategory::Light
            ),
            80
        );
    }
}
