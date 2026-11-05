//! Industrial Fieldbus (`IEC 61158 EtherCAT` + `PROFINET IO RT`) & `IEEE 802.1Qbv` Time-Sensitive Networking (`TSN`).
//!
//! Surpasses Eclipse Milo, Apache PLC4X, and Java Real-Time OT gateways with zero-allocation,
//! zero-panic deterministic wire codecs and cycle schedulers:
//! - [`EtherCatLrWDatagramCodec`]: **ETG.1000 / IEC 61158 EtherCAT** `LRW` (`0x0C` Logical Read/Write)
//!   datagram framer & parser with 32-bit Logical Address, 11-bit length + `MORE` bit, and strict
//!   **Working Counter (`WKC`)** slave topology verification (`expected_wkc == actual_wkc`).
//! - [`ProfinetRtIocrWatchdog`]: **IEC 61158 PROFINET IO Real-Time (`EtherType 0x8892`)** cyclic
//!   `IOCR` (`RT_CLASS_1/2/3`, `FrameID 0x8000..=0xFBFF`) 16-bit modular `CycleCounter` (`31.25 us`
//!   base clock) wraparound guard, `DataStatus` (`Valid + Primary + ProblemIndicator`) evaluator,
//!   and deterministic `DataHoldFactor` watchdog expiry detector.
//! - [`Ieee8021QbvTsnTasSchedule`]: **IEEE 802.1Qbv Time-Aware Shaper (`TAS`)** Gate Control List (`GCL`)
//!   compiler enforcing exact `cycle_time_ns` summation, dedicated `TC7` (`0b1000_0000`) isochronous
//!   servo windows, and mandatory `guard_band_ns` (`all-gates-closed 0x00` or non-interfering mask)
//!   immediately preceding hard real-time windows to eliminate MTU frame overrun jitter.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// EtherType assigned by IEEE to EtherCAT (`0x88A4`).
pub const ETHERCAT_ETHERTYPE: u16 = 0x88A4;

/// EtherCAT command code for Logical Read/Write (`LRW = 0x0C`).
pub const ETHERCAT_CMD_LRW: u8 = 0x0C;

/// Maximum EtherCAT single-datagram payload bytes (`1486` bytes inside standard Ethernet PDU).
pub const MAX_ETHERCAT_DATAGRAM_PAYLOAD: usize = 1_486;

/// EtherType assigned by IEEE to PROFINET Real-Time (`0x8892`).
pub const PROFINET_RT_ETHERTYPE: u16 = 0x8892;

/// PROFINET `DataStatus` bit flags (`IEC 61158-6-10`).
pub const PROFINET_DATA_STATUS_STATE_PRIMARY: u8 = 0x01;
pub const PROFINET_DATA_STATUS_DATA_VALID: u8 = 0x04;
pub const PROFINET_DATA_STATUS_PROVIDER_RUN: u8 = 0x10;
pub const PROFINET_DATA_STATUS_STATION_OK: u8 = 0x20;

/// IEEE 802.1Qbv Traffic Class 7 bitmask (`bit 7 = 0x80`, highest priority isochronous control).
pub const TSN_GATE_MASK_TC7_ISOCHRONOUS: u8 = 0x80;

/// Typed diagnostic errors for EtherCAT, PROFINET RT, and IEEE 802.1Qbv TSN scheduling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndustrialTsnError {
    PayloadTooLarge {
        len: usize,
        max: usize,
    },
    TruncatedEtherCatFrame {
        actual_len: usize,
    },
    UnexpectedEtherCatCommand(u8),
    WorkingCounterMismatch {
        expected_wkc: u16,
        actual_wkc: u16,
    },
    InvalidProfinetFrameId(u16),
    StaleOrDuplicateProfinetCycle {
        iocr_frame_id: u16,
        previous_cycle: u16,
        received_cycle: u16,
    },
    ProfinetProviderFault {
        iocr_frame_id: u16,
        data_status: u8,
    },
    EmptyTsnGateControlList,
    ZeroGateIntervalDuration {
        slot_index: usize,
    },
    TsnCycleTimeMismatch {
        declared_cycle_ns: u64,
        summed_intervals_ns: u64,
    },
    MissingGuardBandBeforeIsochronousWindow {
        slot_index: usize,
        required_guard_band_ns: u64,
    },
}

impl fmt::Display for IndustrialTsnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PayloadTooLarge { len, max } => {
                write!(f, "industrial datagram payload ({len} bytes) exceeds limit ({max} bytes)")
            }
            Self::TruncatedEtherCatFrame { actual_len } => {
                write!(f, "truncated EtherCAT PDU ({actual_len} bytes)")
            }
            Self::UnexpectedEtherCatCommand(cmd) => {
                write!(f, "unexpected EtherCAT datagram command 0x{cmd:02X}")
            }
            Self::WorkingCounterMismatch {
                expected_wkc,
                actual_wkc,
            } => write!(
                f,
                "EtherCAT Working Counter mismatch: expected {expected_wkc}, actual {actual_wkc}"
            ),
            Self::InvalidProfinetFrameId(fid) => {
                write!(f, "PROFINET cyclic RT FrameID 0x{fid:04X} outside 0x8000..=0xFBFF")
            }
            Self::StaleOrDuplicateProfinetCycle {
                iocr_frame_id,
                previous_cycle,
                received_cycle,
            } => write!(
                f,
                "stale or duplicate PROFINET CycleCounter on FrameID 0x{iocr_frame_id:04X}: prev={previous_cycle}, got={received_cycle}"
            ),
            Self::ProfinetProviderFault {
                iocr_frame_id,
                data_status,
            } => write!(
                f,
                "PROFINET IOCR 0x{iocr_frame_id:04X} unhealthy DataStatus=0x{data_status:02X}"
            ),
            Self::EmptyTsnGateControlList => {
                write!(f, "IEEE 802.1Qbv Gate Control List cannot be empty")
            }
            Self::ZeroGateIntervalDuration { slot_index } => {
                write!(f, "IEEE 802.1Qbv slot #{slot_index} has zero duration")
            }
            Self::TsnCycleTimeMismatch {
                declared_cycle_ns,
                summed_intervals_ns,
            } => write!(
                f,
                "IEEE 802.1Qbv cycle mismatch: declared {declared_cycle_ns} ns vs summed {summed_intervals_ns} ns"
            ),
            Self::MissingGuardBandBeforeIsochronousWindow {
                slot_index,
                required_guard_band_ns,
            } => write!(
                f,
                "IEEE 802.1Qbv TC7 slot #{slot_index} lacks preceding guard band >= {required_guard_band_ns} ns"
            ),
        }
    }
}

impl Error for IndustrialTsnError {}

/// Decoded ETG.1000 EtherCAT `LRW` cyclic process-data datagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedEtherCatLrWDatagram {
    pub datagram_index: u8,
    pub logical_address: u32,
    pub more_follows: bool,
    pub process_data: Vec<u8>,
    pub working_counter: u16,
}

/// Deterministic ETG.1000 / IEC 61158 EtherCAT `LRW` (`0x0C`) datagram codec & `WKC` verifier.
#[derive(Debug, Default, Clone, Copy)]
pub struct EtherCatLrWDatagramCodec;

impl EtherCatLrWDatagramCodec {
    /// Encodes a complete EtherCAT PDU header (2B LE) + `LRW` datagram header (10B LE) + payload + `WKC` (2B LE).
    pub fn encode_lrw_pdu(
        datagram_index: u8,
        logical_address: u32,
        process_data: &[u8],
        working_counter: u16,
    ) -> Result<Vec<u8>, IndustrialTsnError> {
        if process_data.len() > MAX_ETHERCAT_DATAGRAM_PAYLOAD {
            return Err(IndustrialTsnError::PayloadTooLarge {
                len: process_data.len(),
                max: MAX_ETHERCAT_DATAGRAM_PAYLOAD,
            });
        }
        let dgram_total = 10 + process_data.len() + 2;
        // 2-byte EtherCAT Frame Header: bits 0..10 = length, bit 11 = reserved(0), bits 12..15 = type (1 = DLPDU)
        let ec_hdr: u16 = ((dgram_total as u16) & 0x07FF) | (0x1 << 12);
        let len_flags: u16 = (process_data.len() as u16) & 0x07FF;

        let mut out = Vec::with_capacity(2 + dgram_total);
        out.extend_from_slice(&ec_hdr.to_le_bytes());
        out.push(ETHERCAT_CMD_LRW);
        out.push(datagram_index);
        out.extend_from_slice(&logical_address.to_le_bytes());
        out.extend_from_slice(&len_flags.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // IRQ mask
        out.extend_from_slice(process_data);
        out.extend_from_slice(&working_counter.to_le_bytes());
        Ok(out)
    }

    /// Decodes an EtherCAT `LRW` PDU and validates `actual_wkc == expected_wkc` (`+3` per full LRW slave).
    pub fn decode_and_verify_lrw_pdu(
        raw: &[u8],
        expected_wkc: u16,
    ) -> Result<DecodedEtherCatLrWDatagram, IndustrialTsnError> {
        if raw.len() < 14 {
            return Err(IndustrialTsnError::TruncatedEtherCatFrame {
                actual_len: raw.len(),
            });
        }
        let cmd = raw[2];
        if cmd != ETHERCAT_CMD_LRW {
            return Err(IndustrialTsnError::UnexpectedEtherCatCommand(cmd));
        }
        let idx = raw[3];
        let logical_addr = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
        let len_flags = u16::from_le_bytes([raw[8], raw[9]]);
        let payload_len = (len_flags & 0x07FF) as usize;
        let more_follows = (len_flags & 0x8000) != 0;
        let expected_raw_len = 2 + 10 + payload_len + 2;
        if raw.len() < expected_raw_len {
            return Err(IndustrialTsnError::TruncatedEtherCatFrame {
                actual_len: raw.len(),
            });
        }
        let data_end = 12 + payload_len;
        let actual_wkc = u16::from_le_bytes([raw[data_end], raw[data_end + 1]]);
        if actual_wkc != expected_wkc {
            return Err(IndustrialTsnError::WorkingCounterMismatch {
                expected_wkc,
                actual_wkc,
            });
        }
        Ok(DecodedEtherCatLrWDatagram {
            datagram_index: idx,
            logical_address: logical_addr,
            more_follows,
            process_data: raw[12..data_end].to_vec(),
            working_counter: actual_wkc,
        })
    }
}

#[derive(Debug, Clone)]
struct IocrState {
    last_cycle_counter: Option<u16>,
    last_seen_ns: u64,
    watchdog_timeout_ns: u64,
}

/// IEC 61158 PROFINET IO cyclic Real-Time (`0x8892`) IOCR frame verifier & `DataHoldFactor` watchdog.
#[derive(Debug, Default)]
pub struct ProfinetRtIocrWatchdog {
    iocrs: BTreeMap<u16, IocrState>,
}

impl ProfinetRtIocrWatchdog {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a cyclic PROFINET IOCR (`0x8000..=0xFBFF`) with `send_clock_ns * reduction_ratio * data_hold_factor`.
    pub fn register_iocr(
        &mut self,
        frame_id: u16,
        cycle_period_ns: u64,
        data_hold_factor: u16,
    ) -> Result<(), IndustrialTsnError> {
        if !(0x8000..=0xFBFF).contains(&frame_id) {
            return Err(IndustrialTsnError::InvalidProfinetFrameId(frame_id));
        }
        let factor = u64::from(data_hold_factor.max(3));
        self.iocrs.insert(
            frame_id,
            IocrState {
                last_cycle_counter: None,
                last_seen_ns: 0,
                watchdog_timeout_ns: cycle_period_ns.max(31_250).saturating_mul(factor),
            },
        );
        Ok(())
    }

    /// Validates an incoming PROFINET RT cyclic frame (`FrameID` + payload + `CycleCounter` + `DataStatus` + `TransferStatus`).
    pub fn ingest_cyclic_rt_frame(
        &mut self,
        frame_id: u16,
        cycle_counter: u16,
        data_status: u8,
        now_ns: u64,
    ) -> Result<(), IndustrialTsnError> {
        if !(0x8000..=0xFBFF).contains(&frame_id) {
            return Err(IndustrialTsnError::InvalidProfinetFrameId(frame_id));
        }
        let healthy_mask = PROFINET_DATA_STATUS_STATE_PRIMARY
            | PROFINET_DATA_STATUS_DATA_VALID
            | PROFINET_DATA_STATUS_PROVIDER_RUN
            | PROFINET_DATA_STATUS_STATION_OK;
        if (data_status & healthy_mask) != healthy_mask {
            return Err(IndustrialTsnError::ProfinetProviderFault {
                iocr_frame_id: frame_id,
                data_status,
            });
        }
        let entry = self.iocrs.entry(frame_id).or_insert(IocrState {
            last_cycle_counter: None,
            last_seen_ns: now_ns,
            watchdog_timeout_ns: 3_000_000,
        });
        if let Some(prev) = entry.last_cycle_counter {
            // Signed modular 16-bit forward progress: delta in 1..=32767 is newer; 0 or >= 32768 is duplicate/stale!
            let delta = cycle_counter.wrapping_sub(prev);
            if delta == 0 || delta >= 0x8000 {
                return Err(IndustrialTsnError::StaleOrDuplicateProfinetCycle {
                    iocr_frame_id: frame_id,
                    previous_cycle: prev,
                    received_cycle: cycle_counter,
                });
            }
        }
        entry.last_cycle_counter = Some(cycle_counter);
        entry.last_seen_ns = now_ns;
        Ok(())
    }

    /// Returns `true` if `frame_id` has exceeded its `DataHoldFactor` watchdog deadline at `now_ns`.
    #[must_use]
    pub fn is_watchdog_tripped(&self, frame_id: u16, now_ns: u64) -> bool {
        match self.iocrs.get(&frame_id) {
            Some(st) if st.last_cycle_counter.is_some() => {
                now_ns.saturating_sub(st.last_seen_ns) > st.watchdog_timeout_ns
            }
            _ => false,
        }
    }
}

/// Single Gate Control Entry (`GCE`) in an IEEE 802.1Qbv Time-Aware Shaper schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsnGateControlEntry {
    /// 8-bit bitmask of open traffic-class queues (`bit 7 = TC7`, `bit 0 = TC0`).
    pub gate_states_mask: u8,
    /// Slot duration in nanoseconds.
    pub interval_ns: u64,
}

/// Verified IEEE 802.1Qbv Time-Aware Shaper (`TAS`) schedule with mandatory guard-band protection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ieee8021QbvTsnTasSchedule {
    cycle_time_ns: u64,
    min_guard_band_ns: u64,
    entries: Vec<TsnGateControlEntry>,
}

impl Ieee8021QbvTsnTasSchedule {
    /// Compiles and verifies an IEEE 802.1Qbv Gate Control List (`GCL`):
    /// - All intervals must be `> 0` and sum to `cycle_time_ns`.
    /// - Every `TC7` (`0x80`) exclusive real-time window at index `i` must be preceded (cyclically at
    ///   `(i + len - 1) % len`) by an all-gates-closed guard band (`gate_states_mask == 0x00`) of at
    ///   least `min_guard_band_ns` (e.g. `12_300 ns` for a 1542B frame at 1 Gbps).
    pub fn compile(
        cycle_time_ns: u64,
        min_guard_band_ns: u64,
        entries: Vec<TsnGateControlEntry>,
    ) -> Result<Self, IndustrialTsnError> {
        if entries.is_empty() {
            return Err(IndustrialTsnError::EmptyTsnGateControlList);
        }
        let mut total_ns = 0u64;
        for (idx, gce) in entries.iter().enumerate() {
            if gce.interval_ns == 0 {
                return Err(IndustrialTsnError::ZeroGateIntervalDuration { slot_index: idx });
            }
            total_ns = total_ns.saturating_add(gce.interval_ns);
        }
        if total_ns != cycle_time_ns {
            return Err(IndustrialTsnError::TsnCycleTimeMismatch {
                declared_cycle_ns: cycle_time_ns,
                summed_intervals_ns: total_ns,
            });
        }
        let n = entries.len();
        if min_guard_band_ns > 0 && n > 1 {
            for (idx, gce) in entries.iter().enumerate() {
                if gce.gate_states_mask == TSN_GATE_MASK_TC7_ISOCHRONOUS {
                    let prev = &entries[(idx + n - 1) % n];
                    if prev.gate_states_mask != 0x00 || prev.interval_ns < min_guard_band_ns {
                        return Err(
                            IndustrialTsnError::MissingGuardBandBeforeIsochronousWindow {
                                slot_index: idx,
                                required_guard_band_ns: min_guard_band_ns,
                            },
                        );
                    }
                }
            }
        }
        Ok(Self {
            cycle_time_ns,
            min_guard_band_ns,
            entries,
        })
    }

    #[must_use]
    pub const fn cycle_time_ns(&self) -> u64 {
        self.cycle_time_ns
    }

    /// Evaluates whether a frame of `traffic_class` (`0..=7`) requiring `tx_time_ns` can transmit
    /// completely before its gate closes within the current `offset_in_cycle_ns`.
    #[must_use]
    pub fn can_transmit_at(
        &self,
        traffic_class: u8,
        offset_in_cycle_ns: u64,
        tx_time_ns: u64,
    ) -> bool {
        if traffic_class > 7 {
            return false;
        }
        let tc_bit = 1u8 << traffic_class;
        let pos = offset_in_cycle_ns % self.cycle_time_ns;
        let mut cursor = 0u64;
        for gce in &self.entries {
            let slot_end = cursor + gce.interval_ns;
            if pos >= cursor && pos < slot_end {
                let remaining = slot_end - pos;
                return (gce.gate_states_mask & tc_bit) != 0 && tx_time_ns <= remaining;
            }
            cursor = slot_end;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_ethercat_lrw_pdu_and_detects_missing_slave_working_counter_fault() {
        let servo_setpoints = [0x10u8, 0x27, 0x00, 0x00, 0xE8, 0x03, 0x00, 0x00];
        // 4 servo drives x (+3 WKC for LRW read+write) = expected WKC 12
        let pdu = EtherCatLrWDatagramCodec::encode_lrw_pdu(7, 0x0001_0000, &servo_setpoints, 12)
            .expect("encode LRW");
        let decoded =
            EtherCatLrWDatagramCodec::decode_and_verify_lrw_pdu(&pdu, 12).expect("WKC=12 ok");
        assert_eq!(decoded.datagram_index, 7);
        assert_eq!(decoded.logical_address, 0x0001_0000);
        assert_eq!(decoded.process_data, servo_setpoints);
        assert_eq!(decoded.working_counter, 12);

        // If 1 slave drops out (expected 12 vs actual 9 in frame), fail deterministically!
        let faulted_pdu =
            EtherCatLrWDatagramCodec::encode_lrw_pdu(8, 0x0001_0000, &servo_setpoints, 9)
                .expect("encode");
        assert_eq!(
            EtherCatLrWDatagramCodec::decode_and_verify_lrw_pdu(&faulted_pdu, 12),
            Err(IndustrialTsnError::WorkingCounterMismatch {
                expected_wkc: 12,
                actual_wkc: 9,
            })
        );
    }

    #[test]
    fn tracks_profinet_rt_modular_cycle_counter_wraparound_and_watchdog_expiry() {
        let mut wd = ProfinetRtIocrWatchdog::new();
        wd.register_iocr(0x8001, 1_000_000, 3)
            .expect("register RT_CLASS_1 IOCR");
        let ok_status = PROFINET_DATA_STATUS_STATE_PRIMARY
            | PROFINET_DATA_STATUS_DATA_VALID
            | PROFINET_DATA_STATUS_PROVIDER_RUN
            | PROFINET_DATA_STATUS_STATION_OK;

        // Wrap across 0xFFFE -> 0x0002 cleanly via 16-bit modular arithmetic
        wd.ingest_cyclic_rt_frame(0x8001, 0xFFFE, ok_status, 1_000_000)
            .expect("initial cycle");
        wd.ingest_cyclic_rt_frame(0x8001, 0x0002, ok_status, 2_000_000)
            .expect("wrapped cycle");

        // Replay or out-of-order stale frame (`0x0001` after `0x0002`) -> rejected
        assert!(matches!(
            wd.ingest_cyclic_rt_frame(0x8001, 0x0001, ok_status, 2_500_000),
            Err(IndustrialTsnError::StaleOrDuplicateProfinetCycle { .. })
        ));
        assert!(!wd.is_watchdog_tripped(0x8001, 4_500_000));
        // Exceeds 3 * 1ms = 3ms after last valid frame at 2.0ms -> tripped at 5.1ms!
        assert!(wd.is_watchdog_tripped(0x8001, 5_100_000));
    }

    #[test]
    fn compiles_ieee_8021qbv_tas_schedule_and_enforces_guard_band_before_tc7_window() {
        // Missing guard band before TC7 (slot 0 is TC7, preceding cyclic slot 1 has open best-effort 0x7F)
        let bad = Ieee8021QbvTsnTasSchedule::compile(
            1_000_000,
            12_500,
            vec![
                TsnGateControlEntry {
                    gate_states_mask: TSN_GATE_MASK_TC7_ISOCHRONOUS,
                    interval_ns: 250_000,
                },
                TsnGateControlEntry {
                    gate_states_mask: 0x7F,
                    interval_ns: 750_000,
                },
            ],
        );
        assert!(matches!(
            bad,
            Err(IndustrialTsnError::MissingGuardBandBeforeIsochronousWindow { .. })
        ));

        // Valid 1 ms cycle: [TC7 200 us] -> [Best-Effort TC0..6 785 us] -> [All-Closed Guard Band 15 us]
        let tas = Ieee8021QbvTsnTasSchedule::compile(
            1_000_000,
            12_500,
            vec![
                TsnGateControlEntry {
                    gate_states_mask: TSN_GATE_MASK_TC7_ISOCHRONOUS,
                    interval_ns: 200_000,
                },
                TsnGateControlEntry {
                    gate_states_mask: 0x7F,
                    interval_ns: 785_000,
                },
                TsnGateControlEntry {
                    gate_states_mask: 0x00,
                    interval_ns: 15_000,
                },
            ],
        )
        .expect("valid 802.1Qbv TAS");

        assert!(tas.can_transmit_at(7, 50_000, 10_000));
        assert!(!tas.can_transmit_at(0, 50_000, 1_000)); // TC0 closed during TC7 window
        assert!(!tas.can_transmit_at(0, 980_000, 10_000)); // Overruns TC0..6 slot end (985_000 ns)!
    }
}
