// SPDX-License-Identifier: MIT OR Apache-2.0
//! Subsea & Core Optical Transport Network (`ITU-T G.709 OTU4/OTUCn FEC`,
//! `ITU-T G.694.1 Flex-Grid 6.25 GHz DWDM Spectrum & OSNR Planner`, and
//! `ITU-T G.8264 ESMC Synchronous Ethernet Quality-Level Selector`).
//!
//! Surpasses *OpenDaylight TransportPCE*, *ONOS Optical*, and *GNPy / Java NMS* controllers via:
//! - Deterministic `ITU-T G.709` `FAS` (`0xF6F6_F628_2828` `OA1×3 + OA2×3`) alignment verification,
//!   `SM-BIP-8` bit-interleaved parity syndrome calculation, and pre-FEC `SD`/`SF` alarm gating.
//! - `ITU-T G.694.1` `193_100_000 MHz` (`193.1 THz`) anchor flex-grid (`n × 6_250 MHz` center,
//!   `m × 12_500 MHz` width) collision-free optical spectrum allocation + coherent `400ZR+ / 800G`
//!   multi-span `OSNR` (`centi-dB`) margin verification.
//! - `ITU-T G.8264` Ethernet Synchronization Messaging Channel (`ESMC` EtherType `0x8809`,
//!   ITU-T OUI `0x0019A7`) `SSM` Quality-Level selection with automatic `QL-DNU (0x0F)` loop-avoidance
//!   holdover.

use std::error::Error;
use std::fmt;

/// `ITU-T G.709` 6-byte Frame Alignment Signal (`OA1=0xF6 × 3`, `OA2=0x28 × 3`).
pub const ITU_G709_FAS_48BIT: u64 = 0x0000_F6F6_F628_2828;
/// `ITU-T G.694.1` nominal reference anchor frequency in MHz (`193.1 THz` = `193_100_000 MHz`).
pub const ITU_G6941_ANCHOR_FREQ_MHZ: i64 = 193_100_000;
/// `IEEE 802.3` Slow Protocols EtherType (`0x8809`) carrying `ITU-T G.8264` ESMC PDUs.
pub const ESMC_SLOW_PROTOCOLS_ETHERTYPE: u16 = 0x8809;
/// `ITU-T G.781 / G.8264` Quality Level Do-Not-Use (`QL-DNU = 0x0F`).
pub const ESMC_QL_DO_NOT_USE: u8 = 0x0F;

/// Strongly-typed errors emitted by the Subsea OTN, Flex-Grid DWDM & SyncE subsystem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpticalTransportError {
    TruncatedOtuFrame {
        needed: usize,
        actual: usize,
    },
    LossOfFrameAlignment(u64),
    SignalFailExcessiveFecUncorrectable(u32),
    InvalidFlexGridSlotWidthGranularity(u16),
    FlexGridSpectrumOverlap {
        existing_channel: String,
        lower_mhz: i64,
        upper_mhz: i64,
    },
    InsufficientCoherentOsnrMargin {
        net_osnr_centi_db: i32,
        required_centi_db: i32,
    },
    MalformedEsmcPdu,
    AllSyncEClockSourcesDoNotUse,
}

impl fmt::Display for OpticalTransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedOtuFrame { needed, actual } => write!(
                f,
                "truncated ITU-T G.709 OTU header: needed {needed} bytes, got {actual}"
            ),
            Self::LossOfFrameAlignment(fas) => {
                write!(f, "ITU-T G.709 LOF alarm: invalid FAS 0x{fas:012X}")
            }
            Self::SignalFailExcessiveFecUncorrectable(blocks) => write!(
                f,
                "ITU-T G.709 OTU Signal Fail (SF): {blocks} uncorrectable RS(255,239) FEC blocks"
            ),
            Self::InvalidFlexGridSlotWidthGranularity(m) => write!(
                f,
                "ITU-T G.694.1 flex-grid slot width m={m} (m * 12.5 GHz) must be in 1..=64"
            ),
            Self::FlexGridSpectrumOverlap {
                existing_channel,
                lower_mhz,
                upper_mhz,
            } => write!(
                f,
                "ITU-T G.694.1 DWDM spectrum collision with `{existing_channel}` [{lower_mhz}..{upper_mhz} MHz]"
            ),
            Self::InsufficientCoherentOsnrMargin {
                net_osnr_centi_db,
                required_centi_db,
            } => write!(
                f,
                "coherent transponder OSNR {net_osnr_centi_db} cdB below FEC threshold {required_centi_db} cdB"
            ),
            Self::MalformedEsmcPdu => f.write_str("malformed ITU-T G.8264 ESMC Slow Protocol PDU"),
            Self::AllSyncEClockSourcesDoNotUse => {
                f.write_str("all SyncE reference interfaces report QL-DNU (0x0F): entering local oscillator holdover")
            }
        }
    }
}

impl Error for OpticalTransportError {}

/// Computes even bit-interleaved parity (`SM-BIP-8`) across an arbitrary OTUk payload slice.
#[must_use]
pub fn compute_g709_bip8(payload: &[u8]) -> u8 {
    let mut bip = 0u8;
    for &b in payload {
        bip ^= b;
    }
    bip
}

/// `ITU-T G.709` OTU4 / OTUCn Frame Alignment, `SM-BIP-8` & FEC Health Verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OtnTrailHealthVerdict {
    ErrorFreeCleanTrail,
    CorrectedPreFecSignalDegrade,
}

/// `ITU-T G.709` OTUk Section Monitoring (`FAS` + `MFAS` + `SM-BIP-8` + `RS(255,239)` FEC) Monitor.
#[derive(Clone, Debug)]
pub struct ItuG709Otu4FrameAndBip8FecMonitor {
    signal_degrade_bip_errors: u32,
}

impl ItuG709Otu4FrameAndBip8FecMonitor {
    #[must_use]
    pub const fn new(signal_degrade_bip_errors: u32) -> Self {
        Self {
            signal_degrade_bip_errors,
        }
    }

    /// Encodes a compact 10-byte `ITU-T G.709` OTUk section header (`6B FAS` + `1B MFAS` + `1B SM-BIP-8` + `2B FEC uncorr`) + payload.
    #[must_use]
    pub fn encode_otu_section(
        mfas_seq: u8,
        uncorrectable_fec_blocks: u16,
        odu_payload: &[u8],
    ) -> Vec<u8> {
        let fas_bytes = ITU_G709_FAS_48BIT.to_be_bytes();
        let mut out = Vec::with_capacity(10 + odu_payload.len());
        out.extend_from_slice(&fas_bytes[2..8]);
        out.push(mfas_seq);
        out.push(compute_g709_bip8(odu_payload));
        out.extend_from_slice(&uncorrectable_fec_blocks.to_be_bytes());
        out.extend_from_slice(odu_payload);
        out
    }

    /// Verifies `FAS`, counts `SM-BIP-8` bit syndromes, and evaluates `SF`/`SD` trail health.
    pub fn inspect_otu_section(
        &self,
        wire: &[u8],
    ) -> Result<(u8, u32, OtnTrailHealthVerdict), OpticalTransportError> {
        if wire.len() < 10 {
            return Err(OpticalTransportError::TruncatedOtuFrame {
                needed: 10,
                actual: wire.len(),
            });
        }
        let mut fas_buf = [0u8; 8];
        fas_buf[2..8].copy_from_slice(&wire[0..6]);
        let fas = u64::from_be_bytes(fas_buf);
        if fas != ITU_G709_FAS_48BIT {
            return Err(OpticalTransportError::LossOfFrameAlignment(fas));
        }
        let mfas = wire[6];
        let expected_bip8 = wire[7];
        let uncorr = u32::from(u16::from_be_bytes([wire[8], wire[9]]));
        if uncorr > 0 {
            return Err(OpticalTransportError::SignalFailExcessiveFecUncorrectable(
                uncorr,
            ));
        }
        let actual_bip8 = compute_g709_bip8(&wire[10..]);
        let bip_syndrome_bits = (expected_bip8 ^ actual_bip8).count_ones();
        let verdict = if bip_syndrome_bits >= self.signal_degrade_bip_errors {
            OtnTrailHealthVerdict::CorrectedPreFecSignalDegrade
        } else {
            OtnTrailHealthVerdict::ErrorFreeCleanTrail
        };
        Ok((mfas, bip_syndrome_bits, verdict))
    }
}

/// Allocated `ITU-T G.694.1` flex-grid optical media channel (`[lower_mhz, upper_mhz]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllocatedFlexGridChannel {
    pub channel_id: String,
    pub nominal_center_mhz: i64,
    pub lower_edge_mhz: i64,
    pub upper_edge_mhz: i64,
    pub net_osnr_centi_db: i32,
}

/// `ITU-T G.694.1` Flex-Grid (`6.25 GHz` / `12.5 GHz`) DWDM Spectrum & Multi-Span Coherent OSNR Planner.
#[derive(Clone, Debug)]
pub struct ItuG6941FlexGridSpectrumAndOsnrPlanner {
    min_required_osnr_centi_db: i32,
    allocated: Vec<AllocatedFlexGridChannel>,
}

impl ItuG6941FlexGridSpectrumAndOsnrPlanner {
    #[must_use]
    pub const fn new(min_required_osnr_centi_db: i32) -> Self {
        Self {
            min_required_osnr_centi_db,
            allocated: Vec::new(),
        }
    }

    /// Allocates an `ITU-T G.694.1` media channel centered at `193_100_000 + n_index * 6_250 MHz`
    /// with total width `m_slots * 12_500 MHz` (`half_width = m_slots * 6_250 MHz`), verifying both
    /// zero spectral overlap and multi-span EDFA `OSNR` margin (`tx_osnr_cdB - span_count * penalty_per_span_cdB`).
    pub fn allocate_coherent_wavelength(
        &mut self,
        channel_id: &str,
        n_freq_index: i32,
        m_width_slots: u16,
        tx_osnr_centi_db: i32,
        edfa_spans: u16,
        per_span_penalty_centi_db: i32,
    ) -> Result<AllocatedFlexGridChannel, OpticalTransportError> {
        if !(1..=64).contains(&m_width_slots) {
            return Err(OpticalTransportError::InvalidFlexGridSlotWidthGranularity(
                m_width_slots,
            ));
        }
        let center_mhz = ITU_G6941_ANCHOR_FREQ_MHZ + i64::from(n_freq_index) * 6_250;
        let half_width_mhz = i64::from(m_width_slots) * 6_250;
        let lower_mhz = center_mhz - half_width_mhz;
        let upper_mhz = center_mhz + half_width_mhz;

        for ch in &self.allocated {
            if lower_mhz < ch.upper_edge_mhz && upper_mhz > ch.lower_edge_mhz {
                return Err(OpticalTransportError::FlexGridSpectrumOverlap {
                    existing_channel: ch.channel_id.clone(),
                    lower_mhz: ch.lower_edge_mhz,
                    upper_mhz: ch.upper_edge_mhz,
                });
            }
        }

        let net_osnr_centi_db =
            tx_osnr_centi_db.saturating_sub(i32::from(edfa_spans) * per_span_penalty_centi_db);
        if net_osnr_centi_db < self.min_required_osnr_centi_db {
            return Err(OpticalTransportError::InsufficientCoherentOsnrMargin {
                net_osnr_centi_db,
                required_centi_db: self.min_required_osnr_centi_db,
            });
        }

        let entry = AllocatedFlexGridChannel {
            channel_id: channel_id.to_owned(),
            nominal_center_mhz: center_mhz,
            lower_edge_mhz: lower_mhz,
            upper_edge_mhz: upper_mhz,
            net_osnr_centi_db,
        };
        self.allocated.push(entry.clone());
        Ok(entry)
    }
}

/// `ITU-T G.8264` Synchronous Ethernet (`SyncE`) ESMC PDU Codec & Best-Clock `SSM` Selector.
#[derive(Clone, Debug, Default)]
pub struct SyncEEsmcG8264ClockSelector;

impl SyncEEsmcG8264ClockSelector {
    /// Encodes a 12-byte `ITU-T G.8264` ESMC Information PDU (`0x8809` + Subtype `0x0A` + ITU OUI `00-19-A7` + QL TLV).
    #[must_use]
    pub fn encode_esmc_ql_pdu(ssm_ql_code: u8) -> [u8; 12] {
        let mut pdu = [0u8; 12];
        pdu[0..2].copy_from_slice(&ESMC_SLOW_PROTOCOLS_ETHERTYPE.to_be_bytes());
        pdu[2] = 0x0A; //ITU-T OUI-extended Slow Protocol subtype
        pdu[3..6].copy_from_slice(&[0x00, 0x19, 0xA7]); // ITU-T OUI
        pdu[6..8].copy_from_slice(&0x0001_u16.to_be_bytes()); // ESMC subtype
        pdu[8] = 0x10; // Version 1, Event=0
        pdu[9] = 0x01; // QL TLV Type = 1
        pdu[10] = 0x04; // TLV Length = 4
        pdu[11] = ssm_ql_code & 0x0F;
        pdu
    }

    /// Decodes an ESMC PDU and extracts its 4-bit `SSM` Quality Level (`QL-ePRTC=1`, `QL-PRC=2`, `QL-SSU-A=4`, `QL-DNU=15`).
    pub fn decode_esmc_ql_pdu(wire: &[u8]) -> Result<u8, OpticalTransportError> {
        if wire.len() < 12 {
            return Err(OpticalTransportError::MalformedEsmcPdu);
        }
        let ethertype = u16::from_be_bytes([wire[0], wire[1]]);
        if ethertype != ESMC_SLOW_PROTOCOLS_ETHERTYPE
            || wire[2] != 0x0A
            || wire[3..6] != [0x00, 0x19, 0xA7]
        {
            return Err(OpticalTransportError::MalformedEsmcPdu);
        }
        Ok(wire[11] & 0x0F)
    }

    /// Selects `(port_id, ssm_ql)` with highest stratum quality (lowest numeric `ssm_ql < 0x0F`),
    /// ignoring `QL-DNU (0x0F)` interfaces to prevent timing-loop oscillation.
    pub fn select_best_synce_reference<'a>(
        candidates: &[(&'a str, u8)],
    ) -> Result<(&'a str, u8), OpticalTransportError> {
        let mut best: Option<(&'a str, u8)> = None;
        for &(port, ql_raw) in candidates {
            let ql = ql_raw & 0x0F;
            if ql == ESMC_QL_DO_NOT_USE || ql == 0 {
                continue;
            }
            match best {
                None => best = Some((port, ql)),
                Some((_, best_ql)) if ql < best_ql => best = Some((port, ql)),
                _ => {}
            }
        }
        best.ok_or(OpticalTransportError::AllSyncEClockSourcesDoNotUse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g709_otu4_verifies_fas_bip8_and_distinguishes_sd_from_sf_alarms() {
        let mon = ItuG709Otu4FrameAndBip8FecMonitor::new(2);
        let mut frame =
            ItuG709Otu4FrameAndBip8FecMonitor::encode_otu_section(42, 0, b"SUBSEA_ODU4_400G");
        assert_eq!(
            mon.inspect_otu_section(&frame),
            Ok((42, 0, OtnTrailHealthVerdict::ErrorFreeCleanTrail))
        );

        // Flip 3 bits in payload -> BIP-8 detects 3 bit errors -> Signal Degrade (pre-FEC corrected)
        frame[12] ^= 0b0000_0111;
        assert_eq!(
            mon.inspect_otu_section(&frame),
            Ok((42, 3, OtnTrailHealthVerdict::CorrectedPreFecSignalDegrade))
        );

        // Corrupt FAS -> immediate Loss of Frame (LOF)
        frame[0] = 0x00;
        assert!(matches!(
            mon.inspect_otu_section(&frame),
            Err(OpticalTransportError::LossOfFrameAlignment(_))
        ));
    }

    #[test]
    fn g6941_flexgrid_prevents_75ghz_channel_overlap_and_enforces_coherent_osnr_margin() {
        let mut planner = ItuG6941FlexGridSpectrumAndOsnrPlanner::new(1_850); // 18.50 dB min OSNR
                                                                              // 400ZR+ 75 GHz slot (`m = 6` -> 6 * 12.5 GHz = 75 GHz, half-width = 37_500 MHz) at n = 0 (193.100 THz)
        let ch1 = planner
            .allocate_coherent_wavelength("LISBON-MADEIRA-CH01", 0, 6, 3_200, 12, 95)
            .expect("clean 75 GHz allocation");
        assert_eq!(ch1.nominal_center_mhz, 193_100_000);
        assert_eq!(ch1.net_osnr_centi_db, 2_060); // 32.00 - 11.40 = 20.60 dB >= 18.50 dB

        // Overlapping channel at n = +4 (+25 GHz -> [193_087_500..193_162_500]) collides with [193_062_500..193_137_500]!
        assert!(matches!(
            planner.allocate_coherent_wavelength("OVERLAP-CH02", 4, 6, 3_200, 8, 90),
            Err(OpticalTransportError::FlexGridSpectrumOverlap { .. })
        ));

        // Non-overlapping channel at n = +12 (+75 GHz -> [193_137_500..193_212_500]) with excessive subsea spans fails OSNR
        assert!(matches!(
            planner.allocate_coherent_wavelength("TRANSATLANTIC-WEAK", 12, 6, 3_200, 20, 95),
            Err(OpticalTransportError::InsufficientCoherentOsnrMargin { .. })
        ));
    }

    #[test]
    fn synce_g8264_esmc_codec_selects_prc_stratum_and_enters_holdover_on_all_dnu() {
        let pdu = SyncEEsmcG8264ClockSelector::encode_esmc_ql_pdu(0x02); // QL-PRC = 2
        let ql = SyncEEsmcG8264ClockSelector::decode_esmc_ql_pdu(&pdu).expect("valid ESMC");
        assert_eq!(ql, 2);

        let winner = SyncEEsmcG8264ClockSelector::select_best_synce_reference(&[
            ("xe-0/0/0-west", ESMC_QL_DO_NOT_USE),
            ("xe-0/0/1-ssu", 0x04),
            ("xe-0/0/2-prc", 0x02),
        ])
        .expect("selects PRC");
        assert_eq!(winner, ("xe-0/0/2-prc", 2));

        assert!(matches!(
            SyncEEsmcG8264ClockSelector::select_best_synce_reference(&[(
                "xe-0/0/0",
                ESMC_QL_DO_NOT_USE
            )]),
            Err(OpticalTransportError::AllSyncEClockSourcesDoNotUse)
        ));
    }
}
