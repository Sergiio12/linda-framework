//! Automotive Diagnostics, Ethernet Flash Reprogramming & ECU Calibration (`ISO 13400-2` `DoIP`
//! Diagnostics over IP Framing, `ISO 14229-1` `UDS` SecurityAccess `0x27` / Flash `0x34-0x36-0x37`
//! Session Engine, and `ASAM MCD-1 XCP v1.5` Calibration RAM Firewall & `DAQ` Bandwidth Guard).
//!
//! Built with Clean Architecture, SOLID single-responsibility codecs, deterministic integer state
//! machines, and zero panics in production code (`AUD-07`).

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

/// `ISO 13400-2` (`2019`) `DoIP` protocol version (`0x03`) and bitwise inverse (`0xFC`).
pub const DOIP_PROTOCOL_VERSION_2019: u8 = 0x03;
pub const DOIP_INVERSE_VERSION_2019: u8 = 0xFC;

/// `ISO 13400-2` `DoIP` Diagnostic Message payload type (`0x8001`).
pub const DOIP_PAYLOAD_DIAGNOSTIC_MESSAGE: u16 = 0x8001;

/// `ISO 14229-1` `UDS` Negative Response SID (`0x7F`) and NRC codes.
pub const UDS_NEGATIVE_RESPONSE_SID: u8 = 0x7F;
pub const UDS_NRC_SECURITY_ACCESS_DENIED: u8 = 0x33;
pub const UDS_NRC_INVALID_KEY: u8 = 0x35;
pub const UDS_NRC_EXCEEDED_NUMBER_OF_ATTEMPTS: u8 = 0x36;
pub const UDS_NRC_WRONG_BLOCK_SEQUENCE_COUNTER: u8 = 0x73;

/// `ASAM MCD-1 XCP v1.5` Packet Identifiers (`PID_RES = 0xFF`, `PID_ERR = 0xFE`).
pub const XCP_PID_RES: u8 = 0xFF;
pub const XCP_ERR_OUT_OF_RANGE: u8 = 0x22;
pub const XCP_ERR_ACCESS_LOCKED: u8 = 0x25;

/// Domain error returned by `DoIP`, `UDS`, and `ASAM XCP` automotive engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomotiveDiagXcpError {
    InvalidDoipHeader(&'static str),
    DoipVersionInverseMismatch {
        version: u8,
        inverse: u8,
    },
    UnauthorizedDoipLogicalTarget {
        target_addr: u16,
    },
    UdsNegativeResponse {
        rejected_sid: u8,
        nrc: u8,
    },
    XcpMemoryProtectionViolation {
        xcp_err_code: u8,
        address: u32,
    },
    XcpDaqBandwidthExceeded {
        requested_bytes_per_s: u64,
        max_bytes_per_s: u64,
    },
}

impl fmt::Display for AutomotiveDiagXcpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDoipHeader(msg) => write!(f, "invalid ISO 13400-2 DoIP frame: {msg}"),
            Self::DoipVersionInverseMismatch { version, inverse } => write!(
                f,
                "DoIP header version 0x{version:02X} ^ inverse 0x{inverse:02X} != 0xFF"
            ),
            Self::UnauthorizedDoipLogicalTarget { target_addr } => write!(
                f,
                "DoIP logical ECU target 0x{target_addr:04X} not in gateway routing table"
            ),
            Self::UdsNegativeResponse { rejected_sid, nrc } => write!(
                f,
                "ISO 14229 UDS negative response [0x7F, 0x{rejected_sid:02X}, 0x{nrc:02X}]"
            ),
            Self::XcpMemoryProtectionViolation {
                xcp_err_code,
                address,
            } => write!(
                f,
                "ASAM XCP error 0x{xcp_err_code:02X} on protected ECU address 0x{address:08X}"
            ),
            Self::XcpDaqBandwidthExceeded {
                requested_bytes_per_s,
                max_bytes_per_s,
            } => write!(
                f,
                "ASAM XCP DAQ rate {requested_bytes_per_s} B/s exceeds bus ceiling {max_bytes_per_s} B/s"
            ),
        }
    }
}

impl Error for AutomotiveDiagXcpError {}

/// Decoded `ISO 13400-2` `DoIP` Diagnostic Message (`0x8001`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDoipDiagFrame {
    pub source_addr: u16,
    pub target_addr: u16,
    pub uds_pdu: Vec<u8>,
}

/// `ISO 13400-2` `DoIP` (`Diagnostics over Internet Protocol`, `TCP/UDP 13400`) Codec & Gateway Router.
#[derive(Debug, Clone)]
pub struct DoipIso13400HeaderAndRoutingActivationCodec {
    allowed_ecu_targets: BTreeSet<u16>,
}

impl DoipIso13400HeaderAndRoutingActivationCodec {
    /// Creates a `DoIP` Zonal Gateway router permitting diagnostic forwarding to `ecu_targets`.
    #[must_use]
    pub fn new(ecu_targets: &[u16]) -> Self {
        Self {
            allowed_ecu_targets: ecu_targets.iter().copied().collect(),
        }
    }

    /// Encodes an `ISO 13400-2` `DoIP` `0x8001` frame (`8-byte` generic header + `SA(2)` + `TA(2)` + `UDS PDU`).
    #[must_use]
    pub fn encode_diagnostic_message(
        source_addr: u16,
        target_addr: u16,
        uds_pdu: &[u8],
    ) -> Vec<u8> {
        let payload_len = (4 + uds_pdu.len()) as u32;
        let mut out = Vec::with_capacity(8 + 4 + uds_pdu.len());
        out.push(DOIP_PROTOCOL_VERSION_2019);
        out.push(DOIP_INVERSE_VERSION_2019);
        out.extend_from_slice(&DOIP_PAYLOAD_DIAGNOSTIC_MESSAGE.to_be_bytes());
        out.extend_from_slice(&payload_len.to_be_bytes());
        out.extend_from_slice(&source_addr.to_be_bytes());
        out.extend_from_slice(&target_addr.to_be_bytes());
        out.extend_from_slice(uds_pdu);
        out
    }

    /// Validates `DoIP` `v ^ inv == 0xFF` header invariant, payload length, and ECU target routing table.
    pub fn decode_and_route(
        &self,
        wire: &[u8],
    ) -> Result<DecodedDoipDiagFrame, AutomotiveDiagXcpError> {
        if wire.len() < 13 {
            return Err(AutomotiveDiagXcpError::InvalidDoipHeader(
                "DoIP 0x8001 frame requires at least 13 bytes",
            ));
        }
        let version = wire[0];
        let inverse = wire[1];
        if (version ^ inverse) != 0xFF || version != DOIP_PROTOCOL_VERSION_2019 {
            return Err(AutomotiveDiagXcpError::DoipVersionInverseMismatch { version, inverse });
        }
        let payload_type = u16::from_be_bytes([wire[2], wire[3]]);
        if payload_type != DOIP_PAYLOAD_DIAGNOSTIC_MESSAGE {
            return Err(AutomotiveDiagXcpError::InvalidDoipHeader(
                "unsupported DoIP payload type (expected 0x8001)",
            ));
        }
        let declared_len = u32::from_be_bytes([wire[4], wire[5], wire[6], wire[7]]) as usize;
        if declared_len < 5 || 8 + declared_len != wire.len() {
            return Err(AutomotiveDiagXcpError::InvalidDoipHeader(
                "DoIP payload length mismatch",
            ));
        }
        let source_addr = u16::from_be_bytes([wire[8], wire[9]]);
        let target_addr = u16::from_be_bytes([wire[10], wire[11]]);
        if !self.allowed_ecu_targets.contains(&target_addr) {
            return Err(AutomotiveDiagXcpError::UnauthorizedDoipLogicalTarget { target_addr });
        }
        Ok(DecodedDoipDiagFrame {
            source_addr,
            target_addr,
            uds_pdu: wire[12..].to_vec(),
        })
    }
}

/// Active `ISO 14229-1` `UDS` ECU Diagnostic Session (`0x10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdsDiagnosticSession {
    Default01,
    Programming02,
    Extended03,
}

/// `ISO 14229-1` `UDS` SecurityAccess (`0x27`) & Flash Download (`0x34 / 0x36 / 0x37`) Engine.
#[derive(Debug, Clone)]
pub struct UdsIso14229SecurityAccessAndFlashSessionEngine {
    ecu_secret_mask: u32,
    session: UdsDiagnosticSession,
    security_unlocked: bool,
    active_seed: u32,
    failed_key_attempts: u8,
    expected_block_seq: u8,
    bytes_flashed: usize,
}

impl UdsIso14229SecurityAccessAndFlashSessionEngine {
    /// Creates a `UDS` ECU flash/diagnostic engine locked in `DefaultSession (0x01)`.
    #[must_use]
    pub const fn new(ecu_secret_mask: u32) -> Self {
        Self {
            ecu_secret_mask,
            session: UdsDiagnosticSession::Default01,
            security_unlocked: false,
            active_seed: 0xA5C3_5EED,
            failed_key_attempts: 0,
            expected_block_seq: 1,
            bytes_flashed: 0,
        }
    }

    /// Computes deterministic OEM Seed-to-Key transform for `0x27 SecurityAccess`.
    #[must_use]
    pub const fn compute_oem_key(seed: u32, ecu_secret_mask: u32) -> u32 {
        seed.rotate_left(7).wrapping_mul(0x9E37_79B1) ^ ecu_secret_mask
    }

    /// Processes a `UDS` request (`0x10`, `0x27`, `0x34`, `0x36`, `0x37`) and emits `SID + 0x40` positive response.
    pub fn process_uds_service(&mut self, pdu: &[u8]) -> Result<Vec<u8>, AutomotiveDiagXcpError> {
        let Some(&sid) = pdu.first() else {
            return Err(AutomotiveDiagXcpError::InvalidDoipHeader("empty UDS PDU"));
        };
        match sid {
            0x10 => {
                let sub = pdu.get(1).copied().unwrap_or(0x01);
                self.session = match sub {
                    0x02 => UdsDiagnosticSession::Programming02,
                    0x03 => UdsDiagnosticSession::Extended03,
                    _ => UdsDiagnosticSession::Default01,
                };
                if self.session == UdsDiagnosticSession::Default01 {
                    self.security_unlocked = false;
                }
                Ok(vec![0x50, sub])
            }
            0x27 => {
                if self.failed_key_attempts >= 3 {
                    return Err(AutomotiveDiagXcpError::UdsNegativeResponse {
                        rejected_sid: 0x27,
                        nrc: UDS_NRC_EXCEEDED_NUMBER_OF_ATTEMPTS,
                    });
                }
                let sub = pdu.get(1).copied().unwrap_or(0);
                if sub == 0x01 {
                    let mut resp = vec![0x67, 0x01];
                    resp.extend_from_slice(&self.active_seed.to_be_bytes());
                    Ok(resp)
                } else if sub == 0x02 && pdu.len() == 6 {
                    let provided = u32::from_be_bytes([pdu[2], pdu[3], pdu[4], pdu[5]]);
                    let expected = Self::compute_oem_key(self.active_seed, self.ecu_secret_mask);
                    if provided == expected {
                        self.security_unlocked = true;
                        self.failed_key_attempts = 0;
                        Ok(vec![0x67, 0x02])
                    } else {
                        self.failed_key_attempts += 1;
                        let nrc = if self.failed_key_attempts >= 3 {
                            UDS_NRC_EXCEEDED_NUMBER_OF_ATTEMPTS
                        } else {
                            UDS_NRC_INVALID_KEY
                        };
                        Err(AutomotiveDiagXcpError::UdsNegativeResponse {
                            rejected_sid: 0x27,
                            nrc,
                        })
                    }
                } else {
                    Err(AutomotiveDiagXcpError::UdsNegativeResponse {
                        rejected_sid: 0x27,
                        nrc: 0x13,
                    })
                }
            }
            0x34 => {
                if self.session != UdsDiagnosticSession::Programming02 || !self.security_unlocked {
                    return Err(AutomotiveDiagXcpError::UdsNegativeResponse {
                        rejected_sid: 0x34,
                        nrc: UDS_NRC_SECURITY_ACCESS_DENIED,
                    });
                }
                self.expected_block_seq = 1;
                self.bytes_flashed = 0;
                Ok(vec![0x74, 0x20, 0x04, 0x00]) // MaxBlockLength = 1024 bytes
            }
            0x36 => {
                if !self.security_unlocked || pdu.len() < 3 {
                    return Err(AutomotiveDiagXcpError::UdsNegativeResponse {
                        rejected_sid: 0x36,
                        nrc: UDS_NRC_SECURITY_ACCESS_DENIED,
                    });
                }
                let bsc = pdu[1];
                if bsc != self.expected_block_seq {
                    return Err(AutomotiveDiagXcpError::UdsNegativeResponse {
                        rejected_sid: 0x36,
                        nrc: UDS_NRC_WRONG_BLOCK_SEQUENCE_COUNTER,
                    });
                }
                self.expected_block_seq = self.expected_block_seq.wrapping_add(1);
                self.bytes_flashed = self.bytes_flashed.saturating_add(pdu.len() - 2);
                Ok(vec![0x76, bsc])
            }
            0x37 => Ok(vec![0x77, (self.bytes_flashed & 0xFF) as u8]),
            other => Err(AutomotiveDiagXcpError::UdsNegativeResponse {
                rejected_sid: other,
                nrc: 0x11, // serviceNotSupported
            }),
        }
    }
}

/// `ASAM MCD-1 XCP v1.5` ECU Calibration RAM-Segment Firewall & `DAQ` Bandwidth Guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsamXcp15CalibrationMemoryFirewallAndDaqGuard {
    cal_ram_base: u32,
    cal_ram_end_inclusive: u32,
    max_daq_bytes_per_s: u64,
}

impl AsamXcp15CalibrationMemoryFirewallAndDaqGuard {
    /// Creates an `XCP v1.5` calibration firewall allowing `SHORT_DOWNLOAD (0xED)` only inside `[cal_ram_base, cal_ram_end]`.
    #[must_use]
    pub const fn new(
        cal_ram_base: u32,
        cal_ram_end_inclusive: u32,
        max_daq_bytes_per_s: u64,
    ) -> Self {
        Self {
            cal_ram_base,
            cal_ram_end_inclusive,
            max_daq_bytes_per_s,
        }
    }

    /// Validates an `XCP` `SHORT_DOWNLOAD (0xED)` calibration write against Safety-ROM / ASIL-D code regions.
    pub fn verify_short_download(
        &self,
        target_address: u32,
        num_elements: u8,
        cal_unlocked: bool,
    ) -> Result<[u8; 1], AutomotiveDiagXcpError> {
        if !cal_unlocked {
            return Err(AutomotiveDiagXcpError::XcpMemoryProtectionViolation {
                xcp_err_code: XCP_ERR_ACCESS_LOCKED,
                address: target_address,
            });
        }
        let Some(end_addr) = target_address.checked_add(u32::from(num_elements).saturating_sub(1))
        else {
            return Err(AutomotiveDiagXcpError::XcpMemoryProtectionViolation {
                xcp_err_code: XCP_ERR_OUT_OF_RANGE,
                address: target_address,
            });
        };
        if num_elements == 0
            || target_address < self.cal_ram_base
            || end_addr > self.cal_ram_end_inclusive
        {
            return Err(AutomotiveDiagXcpError::XcpMemoryProtectionViolation {
                xcp_err_code: XCP_ERR_OUT_OF_RANGE,
                address: target_address,
            });
        }
        Ok([XCP_PID_RES])
    }

    /// Validates cyclic `XCP DAQ` (`Data Acquisition`) `ODT` throughput against CAN-FD / Automotive Ethernet budget.
    pub fn verify_daq_list_bandwidth(
        &self,
        odt_payload_bytes: u32,
        rate_hz: u32,
    ) -> Result<u64, AutomotiveDiagXcpError> {
        let bytes_per_s = u64::from(odt_payload_bytes).saturating_mul(u64::from(rate_hz));
        if bytes_per_s > self.max_daq_bytes_per_s {
            return Err(AutomotiveDiagXcpError::XcpDaqBandwidthExceeded {
                requested_bytes_per_s: bytes_per_s,
                max_bytes_per_s: self.max_daq_bytes_per_s,
            });
        }
        Ok(bytes_per_s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doip_iso13400_enforces_inverse_version_xor_and_ecu_routing_whitelist() {
        let gw = DoipIso13400HeaderAndRoutingActivationCodec::new(&[0x1010, 0x1020]);
        let wire = DoipIso13400HeaderAndRoutingActivationCodec::encode_diagnostic_message(
            0x0E80,
            0x1010,
            &[0x10, 0x02],
        );
        let decoded = gw.decode_and_route(&wire).expect("valid DoIP");
        assert_eq!(decoded.source_addr, 0x0E80);
        assert_eq!(decoded.target_addr, 0x1010);
        assert_eq!(decoded.uds_pdu, vec![0x10, 0x02]);

        let blocked = DoipIso13400HeaderAndRoutingActivationCodec::encode_diagnostic_message(
            0x0E80,
            0x9999,
            &[0x10, 0x01],
        );
        assert!(matches!(
            gw.decode_and_route(&blocked),
            Err(AutomotiveDiagXcpError::UnauthorizedDoipLogicalTarget {
                target_addr: 0x9999
            })
        ));
    }

    #[test]
    fn uds_iso14229_unlocks_seed_key_flashes_blocks_and_locks_out_brute_force() {
        let mask = 0xCAFE_D00D;
        let mut uds = UdsIso14229SecurityAccessAndFlashSessionEngine::new(mask);
        assert_eq!(
            uds.process_uds_service(&[0x10, 0x02]).expect("prog"),
            vec![0x50, 0x02]
        );

        let seed_resp = uds.process_uds_service(&[0x27, 0x01]).expect("seed");
        let seed = u32::from_be_bytes([seed_resp[2], seed_resp[3], seed_resp[4], seed_resp[5]]);
        let key = UdsIso14229SecurityAccessAndFlashSessionEngine::compute_oem_key(seed, mask);
        let mut key_req = vec![0x27, 0x02];
        key_req.extend_from_slice(&key.to_be_bytes());
        assert_eq!(
            uds.process_uds_service(&key_req).expect("unlock"),
            vec![0x67, 0x02]
        );

        let _ = uds
            .process_uds_service(&[0x34, 0x00])
            .expect("req download");
        assert_eq!(
            uds.process_uds_service(&[0x36, 0x01, 0xDE, 0xAD, 0xBE, 0xEF])
                .expect("block 1"),
            vec![0x76, 0x01]
        );
        // Out-of-order block sequence counter triggers NRC 0x73
        assert!(matches!(
            uds.process_uds_service(&[0x36, 0x05, 0x00]),
            Err(AutomotiveDiagXcpError::UdsNegativeResponse {
                rejected_sid: 0x36,
                nrc: UDS_NRC_WRONG_BLOCK_SEQUENCE_COUNTER
            })
        ));
    }

    #[test]
    fn asam_xcp_firewall_permits_cal_ram_blocks_safety_rom_and_caps_daq_rate() {
        let xcp =
            AsamXcp15CalibrationMemoryFirewallAndDaqGuard::new(0x7000_0000, 0x7000_FFFF, 500_000);
        assert_eq!(
            xcp.verify_short_download(0x7000_0100, 16, true)
                .expect("cal ram write"),
            [XCP_PID_RES]
        );
        assert!(matches!(
            xcp.verify_short_download(0x0800_0000, 4, true),
            Err(AutomotiveDiagXcpError::XcpMemoryProtectionViolation {
                xcp_err_code: XCP_ERR_OUT_OF_RANGE,
                ..
            })
        ));
        assert_eq!(
            xcp.verify_daq_list_bandwidth(250, 1_000).expect("daq"),
            250_000
        );
        assert!(xcp.verify_daq_list_bandwidth(800, 1_000).is_err());
    }
}
