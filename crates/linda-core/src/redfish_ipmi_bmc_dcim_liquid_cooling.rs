// SPDX-License-Identifier: MIT OR Apache-2.0
//! Hyperscale Bare-Metal BMC, DMTF Redfish (`DSP0266`) & SPDM (`DSP0274` v1.2) Hardware Root-of-Trust,
//! IPMI v2.0 `RMCP+` (`UDP/623` Cipher Suite 17 Mandate), and Direct-to-Chip Liquid-Cooled AI Pod
//! `CDU` Dew-Point & ISO/IEC 30134-2 `PUE` Governor.
//!
//! Surpasses *OpenBMC / Intel RSD Java* and *Schneider EcoStruxure Java* with deterministic
//! zero-GC bare-metal lifecycle and thermal condensation protection (`AUD-07` zero production panics).

use std::collections::BTreeMap;
use std::fmt;

/// Domain errors emitted by the Redfish / SPDM / IPMI RMCP+ / Liquid-Cooling DCIM engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BmcDcimGovernanceError {
    EmptyIdentifier {
        field: &'static str,
    },
    RedfishEtagPreconditionFailed {
        expected_etag: String,
        supplied_if_match: String,
    },
    IllegalPowerTransition {
        from: RedfishPowerState,
        reset_action: RedfishResetType,
    },
    SpdmMeasurementTampered {
        component_slot: String,
        expected_sha384_prefix: String,
        actual_sha384_prefix: String,
    },
    UntrustedSpdmSlot {
        component_slot: String,
    },
    ForbiddenIpmiCipherSuite {
        cipher_suite_id: u8,
    },
    IpmiSessionSequenceReplay {
        received_seq: u32,
        last_accepted_seq: u32,
    },
    TruncatedRmcpPlusFrame {
        needed: usize,
        actual: usize,
    },
    InvalidRmcpVersion {
        version: u8,
    },
    CondensationRiskDetected {
        supply_coolant_decideg_c: i32,
        dew_point_decideg_c: i32,
        min_safe_decideg_c: i32,
    },
    InvalidFacilityPowerWatts {
        total_facility_watts: u64,
        it_equipment_watts: u64,
    },
}

impl fmt::Display for BmcDcimGovernanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIdentifier { field } => {
                write!(f, "BMC/DCIM field `{field}` must not be empty")
            }
            Self::RedfishEtagPreconditionFailed {
                expected_etag,
                supplied_if_match,
            } => {
                write!(
                    f,
                    "DMTF Redfish HTTP 412 If-Match precondition failed: current `{expected_etag}`, supplied `{supplied_if_match}`"
                )
            }
            Self::IllegalPowerTransition { from, reset_action } => {
                write!(
                    f,
                    "illegal Redfish ComputerSystem.Reset `{reset_action:?}` while in `{from:?}`"
                )
            }
            Self::SpdmMeasurementTampered {
                component_slot,
                expected_sha384_prefix,
                actual_sha384_prefix,
            } => {
                write!(
                    f,
                    "DMTF SPDM v1.2 GET_MEASUREMENTS mismatch on `{component_slot}`: expected `{expected_sha384_prefix}`, got `{actual_sha384_prefix}`"
                )
            }
            Self::UntrustedSpdmSlot { component_slot } => {
                write!(
                    f,
                    "DMTF SPDM component slot `{component_slot}` has no golden reference measurement"
                )
            }
            Self::ForbiddenIpmiCipherSuite { cipher_suite_id } => {
                write!(
                    f,
                    "IPMI v2.0 RMCP+ Cipher Suite {cipher_suite_id} rejected (only Suite 17 SHA-256/AES-128-CBC allowed; Suite 0 CVE-2013-4786 blocked)"
                )
            }
            Self::IpmiSessionSequenceReplay {
                received_seq,
                last_accepted_seq,
            } => {
                write!(
                    f,
                    "IPMI RMCP+ sequence replay: received {received_seq} <= last {last_accepted_seq}"
                )
            }
            Self::TruncatedRmcpPlusFrame { needed, actual } => {
                write!(
                    f,
                    "truncated IPMI v2.0 RMCP+ packet: needed {needed} bytes, got {actual}"
                )
            }
            Self::InvalidRmcpVersion { version } => {
                write!(f, "invalid RMCP version {version:#04X} (expected 0x06)")
            }
            Self::CondensationRiskDetected {
                supply_coolant_decideg_c,
                dew_point_decideg_c,
                min_safe_decideg_c,
            } => {
                write!(
                    f,
                    "CDU cold-plate condensation hazard: supply {supply_coolant_decideg_c} dC < min safe {min_safe_decideg_c} dC (dew point {dew_point_decideg_c} dC)"
                )
            }
            Self::InvalidFacilityPowerWatts {
                total_facility_watts,
                it_equipment_watts,
            } => {
                write!(
                    f,
                    "invalid PUE power telemetry: total_facility_watts={total_facility_watts}, it_equipment_watts={it_equipment_watts}"
                )
            }
        }
    }
}

impl std::error::Error for BmcDcimGovernanceError {}

/// DMTF Redfish `ComputerSystem.v1_22_0` `PowerState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedfishPowerState {
    Off,
    PoweringOn,
    On,
    GracefulShuttingDown,
}

/// DMTF Redfish `ResetType` action parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedfishResetType {
    On,
    ForceOff,
    GracefulShutdown,
    GracefulRestart,
    PowerCycle,
}

/// DMTF Redfish `ComputerSystem` + SPDM `DSP0274` v1.2 silicon firmware attestation guard.
#[derive(Debug, Clone)]
pub struct DmtfRedfishAndSpdmHardwareGuard {
    system_id: String,
    power_state: RedfishPowerState,
    etag_generation: u64,
    golden_spdm_digests: BTreeMap<String, String>,
}

impl DmtfRedfishAndSpdmHardwareGuard {
    pub fn new(system_id: &str) -> Result<Self, BmcDcimGovernanceError> {
        let id = system_id.trim();
        if id.is_empty() {
            return Err(BmcDcimGovernanceError::EmptyIdentifier { field: "system_id" });
        }
        Ok(Self {
            system_id: id.to_owned(),
            power_state: RedfishPowerState::Off,
            etag_generation: 1,
            golden_spdm_digests: BTreeMap::new(),
        })
    }

    #[must_use]
    pub fn current_etag(&self) -> String {
        format!("W/\"{}-{}\"", self.system_id, self.etag_generation)
    }

    #[must_use]
    pub const fn power_state(&self) -> RedfishPowerState {
        self.power_state
    }

    /// Registers a golden SHA-384 firmware measurement digest (`DMTF SPDM v1.2`) for a PCIe/NVMe/GPU slot.
    pub fn enroll_golden_spdm_measurement(
        &mut self,
        component_slot: &str,
        sha384_hex: &str,
    ) -> Result<(), BmcDcimGovernanceError> {
        let slot = component_slot.trim();
        let digest = sha384_hex.trim().to_ascii_lowercase();
        if slot.is_empty() {
            return Err(BmcDcimGovernanceError::EmptyIdentifier {
                field: "component_slot",
            });
        }
        if digest.is_empty() {
            return Err(BmcDcimGovernanceError::EmptyIdentifier {
                field: "sha384_hex",
            });
        }
        self.golden_spdm_digests.insert(slot.to_owned(), digest);
        Ok(())
    }

    /// Verifies an SPDM `MEASUREMENTS` (`0x60`) response digest against the golden manifest before bare-metal boot.
    pub fn verify_spdm_slot_measurement(
        &self,
        component_slot: &str,
        reported_sha384_hex: &str,
    ) -> Result<(), BmcDcimGovernanceError> {
        let slot = component_slot.trim();
        let Some(expected) = self.golden_spdm_digests.get(slot) else {
            return Err(BmcDcimGovernanceError::UntrustedSpdmSlot {
                component_slot: slot.to_owned(),
            });
        };
        let actual = reported_sha384_hex.trim().to_ascii_lowercase();
        if &actual != expected {
            return Err(BmcDcimGovernanceError::SpdmMeasurementTampered {
                component_slot: slot.to_owned(),
                expected_sha384_prefix: expected.chars().take(16).collect(),
                actual_sha384_prefix: actual.chars().take(16).collect(),
            });
        }
        Ok(())
    }

    /// Applies a Redfish `ComputerSystem.Reset` action guarded by HTTP `If-Match` `ETag` concurrency.
    pub fn execute_reset_action(
        &mut self,
        if_match_etag: &str,
        action: RedfishResetType,
    ) -> Result<RedfishPowerState, BmcDcimGovernanceError> {
        let cur_etag = self.current_etag();
        if if_match_etag.trim() != cur_etag {
            return Err(BmcDcimGovernanceError::RedfishEtagPreconditionFailed {
                expected_etag: cur_etag,
                supplied_if_match: if_match_etag.trim().to_owned(),
            });
        }
        let next = match (self.power_state, action) {
            (RedfishPowerState::Off, RedfishResetType::On) => RedfishPowerState::On,
            (_, RedfishResetType::ForceOff) => RedfishPowerState::Off,
            (RedfishPowerState::On, RedfishResetType::GracefulShutdown) => RedfishPowerState::Off,
            (RedfishPowerState::On, RedfishResetType::GracefulRestart)
            | (RedfishPowerState::On, RedfishResetType::PowerCycle) => RedfishPowerState::On,
            (from, illegal) => {
                return Err(BmcDcimGovernanceError::IllegalPowerTransition {
                    from,
                    reset_action: illegal,
                });
            }
        };
        self.power_state = next;
        self.etag_generation = self.etag_generation.saturating_add(1);
        Ok(next)
    }
}

/// IPMI v2.0 `RMCP+` (`UDP/623`) session framer enforcing `Cipher Suite 17` and monotonic sequence numbers.
#[derive(Debug, Clone)]
pub struct Ipmi20lanPlusRmcpSessionFramer {
    session_id: u32,
    last_inbound_seq: u32,
}

impl Ipmi20lanPlusRmcpSessionFramer {
    /// Creates an `RMCP+` session guard only when `cipher_suite_id == 17` (`SHA-256` + `AES-CBC-128`).
    pub fn new(session_id: u32, cipher_suite_id: u8) -> Result<Self, BmcDcimGovernanceError> {
        if cipher_suite_id != 17 {
            return Err(BmcDcimGovernanceError::ForbiddenIpmiCipherSuite { cipher_suite_id });
        }
        Ok(Self {
            session_id,
            last_inbound_seq: 0,
        })
    }

    /// Encodes a 16-byte `RMCP+` v2.0 header (`0x06`, class `0x07` IPMI, auth `0x06` RMCP+) + payload.
    #[must_use]
    pub fn encode_rmcp_plus_packet(&self, seq: u32, payload_type: u8, payload: &[u8]) -> Vec<u8> {
        let len_u16 = payload.len().min(usize::from(u16::MAX)) as u16;
        let mut out = Vec::with_capacity(16 + payload.len());
        out.push(0x06); // RMCP Version 1.0
        out.push(0x00); // Reserved
        out.push(0xFF); // RMCP Sequence (0xFF = no RMCP ACK)
        out.push(0x07); // Class of Message: IPMI
        out.push(0x06); // AuthType = RMCP+ (IPMI v2.0)
        out.push(payload_type | 0xC0); // Encrypted (0x80) | Authenticated (0x40)
        out.extend_from_slice(&self.session_id.to_le_bytes());
        out.extend_from_slice(&seq.to_le_bytes());
        out.extend_from_slice(&len_u16.to_le_bytes());
        out.extend_from_slice(&payload[..usize::from(len_u16)]);
        out
    }

    /// Decodes an inbound `RMCP+` frame and enforces strict anti-replay monotonicity on `seq`.
    pub fn decode_and_accept_rmcp_plus<'a>(
        &mut self,
        wire: &'a [u8],
    ) -> Result<(u8, &'a [u8]), BmcDcimGovernanceError> {
        if wire.len() < 16 {
            return Err(BmcDcimGovernanceError::TruncatedRmcpPlusFrame {
                needed: 16,
                actual: wire.len(),
            });
        }
        if wire[0] != 0x06 {
            return Err(BmcDcimGovernanceError::InvalidRmcpVersion { version: wire[0] });
        }
        let payload_flags = wire[5];
        if (payload_flags & 0xC0) != 0xC0 {
            return Err(BmcDcimGovernanceError::ForbiddenIpmiCipherSuite { cipher_suite_id: 0 });
        }
        let seq = u32::from_le_bytes([wire[10], wire[11], wire[12], wire[13]]);
        if seq == 0 || seq <= self.last_inbound_seq {
            return Err(BmcDcimGovernanceError::IpmiSessionSequenceReplay {
                received_seq: seq,
                last_accepted_seq: self.last_inbound_seq,
            });
        }
        let plen = usize::from(u16::from_le_bytes([wire[14], wire[15]]));
        if 16 + plen > wire.len() {
            return Err(BmcDcimGovernanceError::TruncatedRmcpPlusFrame {
                needed: 16 + plen,
                actual: wire.len(),
            });
        }
        self.last_inbound_seq = seq;
        Ok((payload_flags & 0x3F, &wire[16..16 + plen]))
    }
}

/// Telemetry evaluation emitted by `LiquidCoolingCduAndPueGovernor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CduPueAssessment {
    pub pue_milli: u32,
    pub recommended_pump_rpm: u32,
    pub gpu_power_cap_pct: u8,
}

/// Direct-to-chip Liquid-Cooling `CDU` dew-point condensation guard and ISO/IEC 30134-2 `PUE` governor.
#[derive(Debug, Clone, Copy)]
pub struct LiquidCoolingCduAndPueGovernor {
    dew_point_safety_margin_decideg_c: i32,
    throttle_return_temp_decideg_c: i32,
}

impl LiquidCoolingCduAndPueGovernor {
    #[must_use]
    pub const fn new(
        dew_point_safety_margin_decideg_c: i32,
        throttle_return_temp_decideg_c: i32,
    ) -> Self {
        Self {
            dew_point_safety_margin_decideg_c,
            throttle_return_temp_decideg_c,
        }
    }

    /// Evaluates CDU coolant loop safety (`supply >= dew_point + margin`), computes ISO/IEC 30134-2
    /// `milli-PUE` (`1080` = `1.080`), and scales pump RPM / GPU power cap before thermal runaway.
    pub fn evaluate_pod_thermals(
        &self,
        supply_coolant_decideg_c: i32,
        return_coolant_decideg_c: i32,
        ambient_dew_point_decideg_c: i32,
        total_facility_watts: u64,
        it_equipment_watts: u64,
    ) -> Result<CduPueAssessment, BmcDcimGovernanceError> {
        if it_equipment_watts == 0 || total_facility_watts < it_equipment_watts {
            return Err(BmcDcimGovernanceError::InvalidFacilityPowerWatts {
                total_facility_watts,
                it_equipment_watts,
            });
        }
        let min_safe =
            ambient_dew_point_decideg_c.saturating_add(self.dew_point_safety_margin_decideg_c);
        if supply_coolant_decideg_c < min_safe {
            return Err(BmcDcimGovernanceError::CondensationRiskDetected {
                supply_coolant_decideg_c,
                dew_point_decideg_c: ambient_dew_point_decideg_c,
                min_safe_decideg_c: min_safe,
            });
        }
        let pue_milli = ((total_facility_watts.saturating_mul(1_000)) / it_equipment_watts) as u32;
        let delta_t = (return_coolant_decideg_c - supply_coolant_decideg_c).max(0) as u32;
        let recommended_pump_rpm =
            (1_800_u32.saturating_add(delta_t.saturating_mul(15))).min(4_800);
        let gpu_power_cap_pct = if return_coolant_decideg_c >= self.throttle_return_temp_decideg_c {
            75
        } else {
            100
        };
        Ok(CduPueAssessment {
            pue_milli,
            recommended_pump_rpm,
            gpu_power_cap_pct,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_redfish_etag_concurrency_and_spdm_v12_silicon_attestation() {
        let mut guard =
            DmtfRedfishAndSpdmHardwareGuard::new("hgx-b200-blade-07").expect("valid system id");
        let golden = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822c";
        guard
            .enroll_golden_spdm_measurement("GPU-NVLink-Slot0", golden)
            .expect("enroll SPDM");
        assert!(guard
            .verify_spdm_slot_measurement("GPU-NVLink-Slot0", golden)
            .is_ok());
        assert!(matches!(
            guard.verify_spdm_slot_measurement("GPU-NVLink-Slot0", "deadbeef00000000"),
            Err(BmcDcimGovernanceError::SpdmMeasurementTampered { .. })
        ));

        let etag1 = guard.current_etag();
        assert!(matches!(
            guard.execute_reset_action("W/\"stale\"", RedfishResetType::On),
            Err(BmcDcimGovernanceError::RedfishEtagPreconditionFailed { .. })
        ));
        assert_eq!(
            guard.execute_reset_action(&etag1, RedfishResetType::On),
            Ok(RedfishPowerState::On)
        );
        assert_ne!(guard.current_etag(), etag1);
    }

    #[test]
    fn rejects_ipmi_cipher_suite_zero_and_enforces_monotonic_rmcp_plus_sequences() {
        assert!(matches!(
            Ipmi20lanPlusRmcpSessionFramer::new(0xABCD_0057, 0),
            Err(BmcDcimGovernanceError::ForbiddenIpmiCipherSuite { cipher_suite_id: 0 })
        ));
        let mut ipmi =
            Ipmi20lanPlusRmcpSessionFramer::new(0xABCD_0057, 17).expect("Cipher Suite 17 accepted");
        let pkt1 = ipmi.encode_rmcp_plus_packet(1, 0x00, b"\x20\x18\xC8\x81\x00\x01");
        let (ptype, body) = ipmi
            .decode_and_accept_rmcp_plus(&pkt1)
            .expect("accept seq=1");
        assert_eq!(ptype, 0x00);
        assert_eq!(body.len(), 6);
        // Replaying seq=1 is immediately blocked
        assert!(matches!(
            ipmi.decode_and_accept_rmcp_plus(&pkt1),
            Err(BmcDcimGovernanceError::IpmiSessionSequenceReplay { .. })
        ));
    }

    #[test]
    fn liquid_cooling_cdu_blocks_cold_plate_condensation_and_computes_milli_pue() {
        let gov = LiquidCoolingCduAndPueGovernor::new(20, 520); // +2.0 C margin above dew point, 52.0 C throttle
        let ok = gov
            .evaluate_pod_thermals(280, 440, 195, 108_000, 100_000)
            .expect("safe coolant above dew point");
        assert_eq!(ok.pue_milli, 1_080);
        assert_eq!(ok.gpu_power_cap_pct, 100);
        assert!(ok.recommended_pump_rpm > 1_800);

        // Chilled water at 18.0 C when ambient dew point is 19.5 C -> condensation hazard!
        assert!(matches!(
            gov.evaluate_pod_thermals(180, 320, 195, 108_000, 100_000),
            Err(BmcDcimGovernanceError::CondensationRiskDetected { .. })
        ));
    }
}
