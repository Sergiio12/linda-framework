//! Deep-Space Delay-Tolerant Networking (`IETF RFC 9171 BPv7`), `CCSDS 132.0-B-3 AOS` Transfer Frames & `CCSDS 508.0-B-1 CDM` Conjunction Avoidance.
//!
//! Pure-`std`, zero-allocation-free-panic domain engines for cislunar/deep-space networks and orbital flight safety:
//! 1. [`Rfc9171Bpv7BundlePrimaryAndHopBlockEngine`]: `IETF RFC 9171` (`CCSDS 734.20-O-1`) `BPv7` bundle wire
//!    framing (`0x9F` CBOR indefinite array marker, version `7`), Castagnoli `CRC-32C` (`0x82F63B78`) primary-block
//!    integrity, DTN Epoch (`2000-01-01T00:00:00Z`) millisecond lifetime expiry, and `Hop Count` loop breaker.
//! 2. [`CcsdsAos132TransferFrameVirtualChannelGuard`]: `CCSDS 132.0-B-3` `AOS` (`Advanced Orbiting Systems`)
//!    `6-byte` Primary Header (`TFVN = 01`, `8-bit SCID`, `6-bit VCID`, `24-bit` modulo-$2^{24}$ `VCFC` gap & replay
//!    tracker).
//! 3. [`Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine`]: `CCSDS 508.0-B-1` `Conjunction Data Message` (`CDM`)
//!    collision probability $P_c$ (`ppb`, NASA CARA `Red >= 100_000 ppb` = $10^{-4}$ threshold) and minimum-fuel
//!    prograde/retrograde $\Delta v$ (`mm/s`) debris-avoidance burn planner within onboard propellant limits.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// `IETF RFC 9171` `BPv7` CBOR indefinite-length array opening byte (`0x9F`) and closing break byte (`0xFF`).
pub const BPV7_CBOR_OPEN_ARRAY: u8 = 0x9F;
/// `IETF RFC 9171` `BPv7` CBOR break stop code (`0xFF`).
pub const BPV7_CBOR_BREAK_STOP: u8 = 0xFF;
/// `IETF RFC 9171` Bundle Protocol Version `7`.
pub const BPV7_PROTOCOL_VERSION: u8 = 7;
/// Castagnoli `CRC-32C` reflected generator polynomial (`0x82F63B78`, `RFC 9171` `CRC Type = 2`).
pub const BPV7_CRC32C_REFLECTED_POLY: u32 = 0x82F6_3B78;
/// `CCSDS 132.0-B-3` `AOS` Transfer Frame Version Number (`0b01` = Version 2).
pub const CCSDS_AOS_TFVN_V2: u8 = 0b01;
/// `CCSDS 132.0-B-3` 24-bit Virtual Channel Frame Count (`VCFC`) modulus (`16_777_216`).
pub const CCSDS_AOS_VCFC_MODULUS: u32 = 1 << 24;
/// NASA CARA / ESA Space Debris Office `Red` Conjunction Collision Probability threshold (`1e-4` = `100_000 ppb`).
pub const CDM_RED_COLLISION_PROB_PPB: u64 = 100_000;
/// NASA CARA `Amber` Screening Watch Conjunction Collision Probability threshold (`1e-5` = `10_000 ppb`).
pub const CDM_AMBER_COLLISION_PROB_PPB: u64 = 10_000;

/// Domain error for `RFC 9171 BPv7`, `CCSDS 132.0-B-3 AOS`, and `CCSDS 508.0-B-1 CDM` engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceDtnConjunctionError {
    MalformedBpv7Wire(&'static str),
    Bpv7Crc32cMismatch {
        expected: u32,
        computed: u32,
    },
    Bpv7BundleLifetimeExpired {
        creation_dtn_ms: u64,
        lifetime_ms: u64,
        now_dtn_ms: u64,
    },
    Bpv7HopLimitExceeded {
        hop_count: u16,
        hop_limit: u16,
    },
    InvalidCcsdsAosHeader(&'static str),
    AosVirtualChannelReplayDetected {
        vcid: u8,
        received_vcfc: u32,
        last_vcfc: u32,
    },
    PropellantBudgetInsufficient {
        required_delta_v_mm_s: u32,
        available_delta_v_mm_s: u32,
    },
}

impl fmt::Display for SpaceDtnConjunctionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedBpv7Wire(msg) => write!(f, "malformed RFC 9171 BPv7 bundle: {msg}"),
            Self::Bpv7Crc32cMismatch { expected, computed } => write!(
                f,
                "RFC 9171 BPv7 CRC-32C mismatch: expected 0x{expected:08X}, computed 0x{computed:08X}"
            ),
            Self::Bpv7BundleLifetimeExpired {
                creation_dtn_ms,
                lifetime_ms,
                now_dtn_ms,
            } => write!(
                f,
                "BPv7 bundle expired at DTN+{now_dtn_ms} ms (created {creation_dtn_ms} ms, lifetime {lifetime_ms} ms)"
            ),
            Self::Bpv7HopLimitExceeded {
                hop_count,
                hop_limit,
            } => write!(
                f,
                "BPv7 Hop Count extension block {hop_count} >= limit {hop_limit}"
            ),
            Self::InvalidCcsdsAosHeader(msg) => write!(f, "invalid CCSDS 132.0-B-3 AOS frame: {msg}"),
            Self::AosVirtualChannelReplayDetected {
                vcid,
                received_vcfc,
                last_vcfc,
            } => write!(
                f,
                "CCSDS AOS VCID {vcid} frame replay: VCFC {received_vcfc} (last {last_vcfc})"
            ),
            Self::PropellantBudgetInsufficient {
                required_delta_v_mm_s,
                available_delta_v_mm_s,
            } => write!(
                f,
                "CDM avoidance burn {required_delta_v_mm_s} mm/s exceeds hydrazine budget {available_delta_v_mm_s} mm/s"
            ),
        }
    }
}

impl Error for SpaceDtnConjunctionError {}

/// Computes exact reflected Castagnoli `CRC-32C` (`0x82F63B78`) mandated by `IETF RFC 9171` (`CRC Type = 2`).
#[must_use]
pub fn compute_bpv7_crc32c(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ BPV7_CRC32C_REFLECTED_POLY;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Decoded `RFC 9171 BPv7` Primary + Hop Count + Payload representation after forward-hop increment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedBpv7Bundle {
    pub destination_ipn_node: u32,
    pub source_ipn_node: u32,
    pub creation_dtn_ms: u64,
    pub lifetime_ms: u64,
    pub hop_limit: u16,
    pub updated_hop_count: u16,
    pub payload: Vec<u8>,
}

/// `IETF RFC 9171` (`BPv7`) Bundle Primary Block `CRC-32C`, DTN Epoch Lifetime & Hop-Count Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rfc9171Bpv7BundlePrimaryAndHopBlockEngine;

impl Rfc9171Bpv7BundlePrimaryAndHopBlockEngine {
    /// Encodes a deterministic `BPv7` `ipn:` bundle (`0x9F ... 0xFF`) protected by Castagnoli `CRC-32C`.
    #[must_use]
    pub fn encode_ipn_bundle(
        destination_ipn_node: u32,
        source_ipn_node: u32,
        creation_dtn_ms: u64,
        lifetime_ms: u64,
        hop_limit: u16,
        hop_count: u16,
        payload: &[u8],
    ) -> Vec<u8> {
        let mut wire = Vec::with_capacity(36 + payload.len());
        wire.push(BPV7_CBOR_OPEN_ARRAY);
        wire.push(BPV7_PROTOCOL_VERSION);
        wire.extend_from_slice(&destination_ipn_node.to_be_bytes());
        wire.extend_from_slice(&source_ipn_node.to_be_bytes());
        wire.extend_from_slice(&creation_dtn_ms.to_be_bytes());
        wire.extend_from_slice(&lifetime_ms.to_be_bytes());
        wire.extend_from_slice(&hop_limit.to_be_bytes());
        wire.extend_from_slice(&hop_count.to_be_bytes());
        wire.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        wire.extend_from_slice(payload);
        let crc = compute_bpv7_crc32c(&wire[1..]);
        wire.extend_from_slice(&crc.to_be_bytes());
        wire.push(BPV7_CBOR_BREAK_STOP);
        wire
    }

    /// Validates `BPv7` `0x9F/0xFF` markers, `CRC-32C` integrity, DTN Epoch lifetime, and increments `Hop Count`.
    pub fn verify_and_forward_bundle(
        wire: &[u8],
        now_dtn_ms: u64,
    ) -> Result<VerifiedBpv7Bundle, SpaceDtnConjunctionError> {
        if wire.len() < 37 {
            return Err(SpaceDtnConjunctionError::MalformedBpv7Wire(
                "bundle shorter than 37-byte BPv7 envelope",
            ));
        }
        if wire[0] != BPV7_CBOR_OPEN_ARRAY || wire[wire.len() - 1] != BPV7_CBOR_BREAK_STOP {
            return Err(SpaceDtnConjunctionError::MalformedBpv7Wire(
                "missing 0x9F/0xFF CBOR indefinite bundle delimiters",
            ));
        }
        if wire[1] != BPV7_PROTOCOL_VERSION {
            return Err(SpaceDtnConjunctionError::MalformedBpv7Wire(
                "unsupported Bundle Protocol version (expected BPv7 = 7)",
            ));
        }
        let crc_offset = wire.len() - 5;
        let expected_crc = u32::from_be_bytes([
            wire[crc_offset],
            wire[crc_offset + 1],
            wire[crc_offset + 2],
            wire[crc_offset + 3],
        ]);
        let computed_crc = compute_bpv7_crc32c(&wire[1..crc_offset]);
        if expected_crc != computed_crc {
            return Err(SpaceDtnConjunctionError::Bpv7Crc32cMismatch {
                expected: expected_crc,
                computed: computed_crc,
            });
        }

        let destination_ipn_node = u32::from_be_bytes([wire[2], wire[3], wire[4], wire[5]]);
        let source_ipn_node = u32::from_be_bytes([wire[6], wire[7], wire[8], wire[9]]);
        let creation_dtn_ms = u64::from_be_bytes([
            wire[10], wire[11], wire[12], wire[13], wire[14], wire[15], wire[16], wire[17],
        ]);
        let lifetime_ms = u64::from_be_bytes([
            wire[18], wire[19], wire[20], wire[21], wire[22], wire[23], wire[24], wire[25],
        ]);
        let hop_limit = u16::from_be_bytes([wire[26], wire[27]]);
        let hop_count = u16::from_be_bytes([wire[28], wire[29]]);
        let payload_len = usize::from(u16::from_be_bytes([wire[30], wire[31]]));
        if 32 + payload_len != crc_offset {
            return Err(SpaceDtnConjunctionError::MalformedBpv7Wire(
                "payload length disagrees with BPv7 CRC boundary",
            ));
        }

        if creation_dtn_ms > 0 && now_dtn_ms >= creation_dtn_ms.saturating_add(lifetime_ms) {
            return Err(SpaceDtnConjunctionError::Bpv7BundleLifetimeExpired {
                creation_dtn_ms,
                lifetime_ms,
                now_dtn_ms,
            });
        }
        let updated_hop_count = hop_count.saturating_add(1);
        if updated_hop_count > hop_limit {
            return Err(SpaceDtnConjunctionError::Bpv7HopLimitExceeded {
                hop_count: updated_hop_count,
                hop_limit,
            });
        }

        Ok(VerifiedBpv7Bundle {
            destination_ipn_node,
            source_ipn_node,
            creation_dtn_ms,
            lifetime_ms,
            hop_limit,
            updated_hop_count,
            payload: wire[32..crc_offset].to_vec(),
        })
    }
}

/// `CCSDS 132.0-B-3` `AOS` (`Advanced Orbiting Systems`) `6-byte` Primary Header & Modulo-$2^{24}$ `VCFC` Guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CcsdsAos132TransferFrameVirtualChannelGuard {
    expected_scid: u8,
    last_vcfc_by_vcid: BTreeMap<u8, u32>,
}

impl CcsdsAos132TransferFrameVirtualChannelGuard {
    /// Creates an `AOS` ground-station receiver bound to 8-bit `Spacecraft ID` (`CCSDS 132.0-B-3` `MCID = TFVN(2) + SCID(8)`).
    #[must_use]
    pub const fn new(expected_scid: u8) -> Self {
        Self {
            expected_scid,
            last_vcfc_by_vcid: BTreeMap::new(),
        }
    }

    /// Encodes a `6-byte` `CCSDS 132.0-B-3` `AOS` Transfer Frame Primary Header (`TFVN(2) | SCID(8) | VCID(6)` + `VCFC(24)` + `Signaling(8)`).
    #[must_use]
    pub fn encode_primary_header(
        scid_8bit: u8,
        vcid_6bit: u8,
        vcfc_24bit: u32,
        replay_flag: bool,
    ) -> [u8; 6] {
        let word0 = ((u16::from(CCSDS_AOS_TFVN_V2) & 0x03) << 14)
            | (u16::from(scid_8bit) << 6)
            | u16::from(vcid_6bit & 0x3F);
        let b01 = word0.to_be_bytes();
        let vcfc = vcfc_24bit & 0x00FF_FFFF;
        let signaling = if replay_flag { 0x80_u8 } else { 0x00_u8 };
        [
            b01[0],
            b01[1],
            ((vcfc >> 16) & 0xFF) as u8,
            ((vcfc >> 8) & 0xFF) as u8,
            (vcfc & 0xFF) as u8,
            signaling,
        ]
    }

    /// Validates `TFVN = 01`, `SCID`, anti-replay `VCFC`, and returns `(vcid, dropped_frames_gap)`.
    pub fn ingest_aos_header(
        &mut self,
        header: &[u8; 6],
    ) -> Result<(u8, u32), SpaceDtnConjunctionError> {
        let word0 = u16::from_be_bytes([header[0], header[1]]);
        let tfvn = ((word0 >> 14) & 0x03) as u8;
        if tfvn != CCSDS_AOS_TFVN_V2 {
            return Err(SpaceDtnConjunctionError::InvalidCcsdsAosHeader(
                "AOS TFVN != 01 (CCSDS 132.0-B-3)",
            ));
        }
        let scid = ((word0 >> 6) & 0xFF) as u8;
        if scid != self.expected_scid {
            return Err(SpaceDtnConjunctionError::InvalidCcsdsAosHeader(
                "AOS Spacecraft ID mismatch",
            ));
        }
        let vcid = (word0 & 0x3F) as u8;
        let vcfc =
            (u32::from(header[2]) << 16) | (u32::from(header[3]) << 8) | u32::from(header[4]);
        let replay_flag = (header[5] & 0x80) != 0;

        if let Some(&prev) = self.last_vcfc_by_vcid.get(&vcid) {
            let delta = (vcfc + CCSDS_AOS_VCFC_MODULUS - prev) % CCSDS_AOS_VCFC_MODULUS;
            if !replay_flag && (delta == 0 || delta > (CCSDS_AOS_VCFC_MODULUS / 2)) {
                return Err(SpaceDtnConjunctionError::AosVirtualChannelReplayDetected {
                    vcid,
                    received_vcfc: vcfc,
                    last_vcfc: prev,
                });
            }
            self.last_vcfc_by_vcid.insert(vcid, vcfc);
            Ok((vcid, delta.saturating_sub(1)))
        } else {
            self.last_vcfc_by_vcid.insert(vcid, vcfc);
            Ok((vcid, 0))
        }
    }
}

/// `CCSDS 508.0-B-1` Conjunction Screening Verdict & Collision Avoidance Burn Action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConjunctionActionVerdict {
    NominalGreenNoBurnRequired,
    AmberHighInterestTaskRadarTracking,
    ExecuteRedDebrisAvoidanceBurn { prograde_delta_v_mm_s: u32 },
}

/// `CCSDS 508.0-B-1` `Conjunction Data Message` (`CDM`) Collision Probability $P_c$ & $\Delta v$ Planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine {
    target_miss_clearance_m: u32,
    available_delta_v_budget_mm_s: u32,
}

impl Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine {
    /// Creates a spacecraft collision-avoidance planner (e.g. `target_clearance = 2000 m`, `budget = 1500 mm/s`).
    #[must_use]
    pub const fn new(target_miss_clearance_m: u32, available_delta_v_budget_mm_s: u32) -> Self {
        Self {
            target_miss_clearance_m,
            available_delta_v_budget_mm_s,
        }
    }

    /// Evaluates a `CDM` (`time_to_tca_secs`, `miss_distance_m`, `collision_prob_ppb`) and computes avoidance $\Delta v$.
    ///
    /// Uses Clohessy-Wiltshire secular along-track drift approximation $\Delta x \approx 3 \cdot \Delta v \cdot \Delta t$,
    /// so required $\Delta v_{\text{mm/s}} = \lceil 1000 \cdot \Delta d_m / (3 \cdot \Delta t_s) \rceil$.
    pub fn evaluate_cdm(
        &self,
        time_to_tca_secs: u64,
        predicted_miss_distance_m: u32,
        collision_prob_ppb: u64,
    ) -> Result<ConjunctionActionVerdict, SpaceDtnConjunctionError> {
        if collision_prob_ppb >= CDM_RED_COLLISION_PROB_PPB {
            let deficit_m = u64::from(
                self.target_miss_clearance_m
                    .saturating_sub(predicted_miss_distance_m)
                    .max(100),
            );
            let denom = 3_u64.saturating_mul(time_to_tca_secs.max(60));
            let required_mm_s = (deficit_m.saturating_mul(1_000).div_ceil(denom)).max(10) as u32;
            if required_mm_s > self.available_delta_v_budget_mm_s {
                return Err(SpaceDtnConjunctionError::PropellantBudgetInsufficient {
                    required_delta_v_mm_s: required_mm_s,
                    available_delta_v_mm_s: self.available_delta_v_budget_mm_s,
                });
            }
            Ok(ConjunctionActionVerdict::ExecuteRedDebrisAvoidanceBurn {
                prograde_delta_v_mm_s: required_mm_s,
            })
        } else if collision_prob_ppb >= CDM_AMBER_COLLISION_PROB_PPB {
            Ok(ConjunctionActionVerdict::AmberHighInterestTaskRadarTracking)
        } else {
            Ok(ConjunctionActionVerdict::NominalGreenNoBurnRequired)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bpv7_crc32c_matches_rfc3720_iscsi_castagnoli_check_value() {
        // Canonical ASCII "123456789" CRC-32C check value is 0xE3069283.
        assert_eq!(compute_bpv7_crc32c(b"123456789"), 0xE306_9283);
    }

    #[test]
    fn bpv7_encodes_verifies_crc32c_and_increments_hop_count() {
        let wire = Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::encode_ipn_bundle(
            42_001,
            10_005,
            800_000_000,
            60_000,
            16,
            2,
            b"MARS-ROVER-TELEM",
        );
        let decoded = Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::verify_and_forward_bundle(
            &wire,
            800_025_000,
        )
        .expect("valid BPv7 bundle");
        assert_eq!(decoded.destination_ipn_node, 42_001);
        assert_eq!(decoded.updated_hop_count, 3);
        assert_eq!(decoded.payload, b"MARS-ROVER-TELEM");
    }

    #[test]
    fn bpv7_rejects_bit_flip_crc_corruption() {
        let mut wire = Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::encode_ipn_bundle(
            42_001,
            10_005,
            800_000_000,
            60_000,
            16,
            0,
            b"CMD-EXEC",
        );
        wire[33] ^= 0x04;
        assert!(matches!(
            Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::verify_and_forward_bundle(
                &wire,
                800_001_000
            ),
            Err(SpaceDtnConjunctionError::Bpv7Crc32cMismatch { .. })
        ));
    }

    #[test]
    fn bpv7_enforces_dtn_epoch_lifetime_and_hop_count_ceiling() {
        let wire = Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::encode_ipn_bundle(
            100, 200, 50_000, 10_000, 4, 4, b"PING",
        );
        assert!(matches!(
            Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::verify_and_forward_bundle(&wire, 60_000),
            Err(SpaceDtnConjunctionError::Bpv7BundleLifetimeExpired { .. })
        ));
        assert!(matches!(
            Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::verify_and_forward_bundle(&wire, 55_000),
            Err(SpaceDtnConjunctionError::Bpv7HopLimitExceeded { .. })
        ));
    }

    #[test]
    fn ccsds_aos_tracks_24bit_wraparound_gap_and_blocks_replay() {
        let mut guard = CcsdsAos132TransferFrameVirtualChannelGuard::new(0xA5);
        let h0 = CcsdsAos132TransferFrameVirtualChannelGuard::encode_primary_header(
            0xA5,
            7,
            0x00FF_FFFE,
            false,
        );
        let h1 = CcsdsAos132TransferFrameVirtualChannelGuard::encode_primary_header(
            0xA5,
            7,
            0x0000_0001,
            false,
        );
        assert_eq!(guard.ingest_aos_header(&h0), Ok((7, 0)));
        // 0xFFFFFE -> 0xFFFFFF (missed) -> 0x000000 (missed) -> 0x000001 => 2 dropped frames
        assert_eq!(guard.ingest_aos_header(&h1), Ok((7, 2)));
        assert!(matches!(
            guard.ingest_aos_header(&h1),
            Err(SpaceDtnConjunctionError::AosVirtualChannelReplayDetected { .. })
        ));
    }

    #[test]
    fn ccsds_508_cdm_plans_minimum_fuel_red_burn_at_1e_minus_4_pc() {
        let engine = Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine::new(2_000, 500);
        // Pc = 2.5e-4 (250_000 ppb >= 100_000), miss = 200 m -> deficit = 1800 m, dt = 7200 s (2 h)
        // dv = ceil(1_800_000 / 21_600) = 84 mm/s
        assert_eq!(
            engine.evaluate_cdm(7_200, 200, 250_000),
            Ok(ConjunctionActionVerdict::ExecuteRedDebrisAvoidanceBurn {
                prograde_delta_v_mm_s: 84
            })
        );
    }

    #[test]
    fn ccsds_508_cdm_classifies_amber_and_green_conjunctions() {
        let engine = Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine::new(2_000, 500);
        assert_eq!(
            engine.evaluate_cdm(14_400, 850, 25_000),
            Ok(ConjunctionActionVerdict::AmberHighInterestTaskRadarTracking)
        );
        assert_eq!(
            engine.evaluate_cdm(14_400, 4_500, 500),
            Ok(ConjunctionActionVerdict::NominalGreenNoBurnRequired)
        );
    }

    #[test]
    fn ccsds_508_cdm_flags_propellant_exhaustion_on_late_conjunction() {
        let engine = Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine::new(5_000, 100);
        assert!(matches!(
            engine.evaluate_cdm(120, 50, 500_000),
            Err(SpaceDtnConjunctionError::PropellantBudgetInsufficient { .. })
        ));
    }
}
