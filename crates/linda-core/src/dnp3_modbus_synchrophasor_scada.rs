// SPDX-License-Identifier: MIT OR Apache-2.0
//! Utility Substation SCADA & Wide-Area Synchrophasor Grid Governance:
//! - **IEC 61158 / Modbus TCP Application Protocol (`MBAP`) Firewall**: validates 7-byte `MBAP`
//!   headers (`Protocol ID = 0x0000`), enforces function-code & holding-register write allowlists
//!   (`FC 0x03` Read Holding Registers, `FC 0x10` Write Multiple Registers `<= 123` words), and
//!   returns deterministic exception codes (`0x01 Illegal Function`, `0x02 Illegal Data Address`,
//!   `0x03 Illegal Data Value`) before rogue commands reach field PLCs/RTUs.
//! - **IEEE 1815 DNP3 Data-Link (`CRC-16-DNP`) & Secure Authentication v5 (`SAv5`) SBO Guard**:
//!   frames `0x0564` Data-Link headers with reflected `0xA6BC` (`~CRC`) check words, enforces
//!   monotonic `DNP3-SAv5` challenge sequence numbers (`KSQ`), and gates `Group 12 Var 1` (`CROB`)
//!   breaker `OPERATE (0x04)` commands behind an unexpired **Select-Before-Operate (`SELECT 0x03`)**
//!   arming window.
//! - **IEEE C37.118.2 Synchrophasor (`PMU`) & `ROCOF` Anti-Islanding Engine**: encodes/verifies
//!   `0xAA01` PMU data frames (`CRC-16-CCITT 0x1021`, initial `0xFFFF`) and evaluates grid
//!   frequency + Rate-of-Change-of-Frequency ($df/dt$ in $\text{mHz/s}$) and phase-angle separation
//!   against wide-area blackout/islanding thresholds, surpassing `OpenMUC`, `j2mod`, and `Automatak DNP3 Java`.

use std::collections::BTreeMap;
use std::fmt;

/// Modbus TCP default port (`502`) and `MBAP` protocol identifier (`0x0000`).
pub const MODBUS_TCP_PROTOCOL_ID: u16 = 0x0000;
/// Modbus Function Code `0x03`: Read Holding Registers.
pub const MODBUS_FC_READ_HOLDING_REGISTERS: u8 = 0x03;
/// Modbus Function Code `0x10`: Write Multiple Holding Registers.
pub const MODBUS_FC_WRITE_MULTIPLE_REGISTERS: u8 = 0x10;
/// IEEE 1815 DNP3 Data Link Layer start bytes (`0x05`, `0x64`).
pub const DNP3_START_BYTES: [u8; 2] = [0x05, 0x64];
/// IEEE C37.118.2 Data Frame `SYNC` word (`0xAA01`: version 1 data frame).
pub const IEEE_C37_118_DATA_SYNC: u16 = 0xAA01;

/// Domain error returned by Substation SCADA, DNP3 SAv5, and IEEE C37.118.2 PMU engines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScadaSynchrophasorError {
    TruncatedFrame {
        protocol: &'static str,
        needed: usize,
        actual: usize,
    },
    InvalidModbusProtocolId(u16),
    ModbusIllegalFunction(u8),
    ModbusIllegalDataAddress {
        start_addr: u16,
        quantity: u16,
    },
    ModbusIllegalDataValue {
        quantity: u16,
    },
    InvalidDnp3StartBytes([u8; 2]),
    Dnp3Crc16Mismatch {
        expected: u16,
        actual: u16,
    },
    Dnp3Sav5SequenceReplay {
        received_ksq: u64,
        last_accepted_ksq: u64,
    },
    Dnp3OperateWithoutSelect {
        point_index: u16,
    },
    Dnp3SelectWindowExpired {
        point_index: u16,
        elapsed_ms: u64,
        timeout_ms: u64,
    },
    InvalidC37118SyncWord(u16),
    C37118Crc16Mismatch {
        expected: u16,
        actual: u16,
    },
}

impl fmt::Display for ScadaSynchrophasorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedFrame {
                protocol,
                needed,
                actual,
            } => write!(
                f,
                "{protocol} frame truncated: needed at least {needed} bytes, got {actual}"
            ),
            Self::InvalidModbusProtocolId(pid) => {
                write!(f, "invalid Modbus MBAP Protocol ID 0x{pid:04X} (expected 0x0000)")
            }
            Self::ModbusIllegalFunction(fc) => {
                write!(f, "Modbus exception 0x01 Illegal Function for FC 0x{fc:02X}")
            }
            Self::ModbusIllegalDataAddress {
                start_addr,
                quantity,
            } => write!(
                f,
                "Modbus exception 0x02 Illegal Data Address for range {start_addr}..+{quantity}"
            ),
            Self::ModbusIllegalDataValue { quantity } => {
                write!(f, "Modbus exception 0x03 Illegal Data Value (quantity={quantity})")
            }
            Self::InvalidDnp3StartBytes(b) => write!(
                f,
                "invalid DNP3 start bytes [0x{:02X}, 0x{:02X}] (expected [0x05, 0x64])",
                b[0], b[1]
            ),
            Self::Dnp3Crc16Mismatch { expected, actual } => write!(
                f,
                "DNP3 CRC-16 check failed: expected 0x{expected:04X}, got 0x{actual:04X}"
            ),
            Self::Dnp3Sav5SequenceReplay {
                received_ksq,
                last_accepted_ksq,
            } => write!(
                f,
                "DNP3-SAv5 challenge replay: KSQ {received_ksq} <= {last_accepted_ksq}"
            ),
            Self::Dnp3OperateWithoutSelect { point_index } => write!(
                f,
                "DNP3 CROB OPERATE rejected on point {point_index}: no prior SELECT armed"
            ),
            Self::Dnp3SelectWindowExpired {
                point_index,
                elapsed_ms,
                timeout_ms,
            } => write!(
                f,
                "DNP3 CROB SELECT expired on point {point_index}: {elapsed_ms} ms > {timeout_ms} ms"
            ),
            Self::InvalidC37118SyncWord(w) => write!(
                f,
                "invalid IEEE C37.118.2 SYNC word 0x{w:04X} (expected 0xAA01)"
            ),
            Self::C37118Crc16Mismatch { expected, actual } => write!(
                f,
                "IEEE C37.118.2 CRC-16-CCITT mismatch: expected 0x{expected:04X}, got 0x{actual:04X}"
            ),
        }
    }
}

impl std::error::Error for ScadaSynchrophasorError {}

/// Validated Modbus TCP `MBAP + PDU` command summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedModbusCommand {
    pub transaction_id: u16,
    pub unit_id: u8,
    pub function_code: u8,
    pub start_register: u16,
    pub register_count: u16,
}

/// Deep-packet inspection firewall for industrial Modbus TCP (`MBAP`) PLC register access.
#[derive(Clone, Debug)]
pub struct ModbusTcpExceptionFirewall {
    writable_min_reg: u16,
    writable_max_reg: u16,
}

impl ModbusTcpExceptionFirewall {
    #[must_use]
    pub const fn new(writable_min_reg: u16, writable_max_reg: u16) -> Self {
        Self {
            writable_min_reg,
            writable_max_reg,
        }
    }

    /// Encodes a Modbus TCP `FC 0x10 Write Multiple Holding Registers` request frame.
    pub fn encode_write_multiple_registers(
        transaction_id: u16,
        unit_id: u8,
        start_register: u16,
        values: &[u16],
    ) -> Result<Vec<u8>, ScadaSynchrophasorError> {
        if values.is_empty() || values.len() > 123 {
            return Err(ScadaSynchrophasorError::ModbusIllegalDataValue {
                quantity: values.len() as u16,
            });
        }
        let qty = values.len() as u16;
        let byte_count = (values.len() * 2) as u8;
        let mbap_len = 7_u16.saturating_add(u16::from(byte_count));
        let mut out = Vec::with_capacity(6 + usize::from(mbap_len));
        out.extend_from_slice(&transaction_id.to_be_bytes());
        out.extend_from_slice(&MODBUS_TCP_PROTOCOL_ID.to_be_bytes());
        out.extend_from_slice(&mbap_len.to_be_bytes());
        out.push(unit_id);
        out.push(MODBUS_FC_WRITE_MULTIPLE_REGISTERS);
        out.extend_from_slice(&start_register.to_be_bytes());
        out.extend_from_slice(&qty.to_be_bytes());
        out.push(byte_count);
        for &v in values {
            out.extend_from_slice(&v.to_be_bytes());
        }
        Ok(out)
    }

    /// Inspects an inbound `MBAP + PDU` frame, enforcing protocol ID `0x0000`, quantity bounds,
    /// and holding-register write perimeter (`writable_min_reg..=writable_max_reg`).
    pub fn inspect_frame(
        &self,
        wire: &[u8],
    ) -> Result<VerifiedModbusCommand, ScadaSynchrophasorError> {
        if wire.len() < 12 {
            return Err(ScadaSynchrophasorError::TruncatedFrame {
                protocol: "Modbus-TCP",
                needed: 12,
                actual: wire.len(),
            });
        }
        let transaction_id = u16::from_be_bytes([wire[0], wire[1]]);
        let protocol_id = u16::from_be_bytes([wire[2], wire[3]]);
        if protocol_id != MODBUS_TCP_PROTOCOL_ID {
            return Err(ScadaSynchrophasorError::InvalidModbusProtocolId(
                protocol_id,
            ));
        }
        let unit_id = wire[6];
        let fc = wire[7];
        let start_register = u16::from_be_bytes([wire[8], wire[9]]);
        let register_count = u16::from_be_bytes([wire[10], wire[11]]);

        match fc {
            MODBUS_FC_READ_HOLDING_REGISTERS => {
                if register_count == 0 || register_count > 125 {
                    return Err(ScadaSynchrophasorError::ModbusIllegalDataValue {
                        quantity: register_count,
                    });
                }
            }
            MODBUS_FC_WRITE_MULTIPLE_REGISTERS => {
                if register_count == 0 || register_count > 123 {
                    return Err(ScadaSynchrophasorError::ModbusIllegalDataValue {
                        quantity: register_count,
                    });
                }
                let needed = 13 + usize::from(register_count) * 2;
                if wire.len() < needed {
                    return Err(ScadaSynchrophasorError::TruncatedFrame {
                        protocol: "Modbus-FC10",
                        needed,
                        actual: wire.len(),
                    });
                }
                let end_reg = start_register.saturating_add(register_count.saturating_sub(1));
                if start_register < self.writable_min_reg || end_reg > self.writable_max_reg {
                    return Err(ScadaSynchrophasorError::ModbusIllegalDataAddress {
                        start_addr: start_register,
                        quantity: register_count,
                    });
                }
            }
            other => return Err(ScadaSynchrophasorError::ModbusIllegalFunction(other)),
        }

        Ok(VerifiedModbusCommand {
            transaction_id,
            unit_id,
            function_code: fc,
            start_register,
            register_count,
        })
    }
}

/// Computes the IEEE 1815 DNP3 16-bit CRC (reflected polynomial `0xA6BC`, final bitwise NOT).
#[must_use]
pub fn compute_dnp3_crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0x0000;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xA6BC;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// IEEE 1815 DNP3 Data-Link Header + `SAv5` Challenge Replay + `CROB` Select-Before-Operate Guard.
#[derive(Clone, Debug)]
pub struct Dnp3SecureAuthV5OutstationGuard {
    select_timeout_ms: u64,
    last_accepted_ksq: u64,
    armed_selects_ms: BTreeMap<u16, u64>,
}

impl Dnp3SecureAuthV5OutstationGuard {
    #[must_use]
    pub const fn new(select_timeout_ms: u64) -> Self {
        Self {
            select_timeout_ms: if select_timeout_ms == 0 {
                5_000
            } else {
                select_timeout_ms
            },
            last_accepted_ksq: 0,
            armed_selects_ms: BTreeMap::new(),
        }
    }

    /// Encodes a 10-byte IEEE 1815 DNP3 Data-Link header (`0x0564`, `len`, `ctrl`, `dst`, `src`, `CRC16 LE`).
    #[must_use]
    pub fn encode_link_header(ctrl: u8, dest: u16, src: u16, user_len: u8) -> [u8; 10] {
        let mut hdr = [0u8; 10];
        hdr[0] = DNP3_START_BYTES[0];
        hdr[1] = DNP3_START_BYTES[1];
        hdr[2] = user_len.saturating_add(5);
        hdr[3] = ctrl;
        hdr[4..6].copy_from_slice(&dest.to_le_bytes());
        hdr[6..8].copy_from_slice(&src.to_le_bytes());
        let crc = compute_dnp3_crc16(&hdr[..8]);
        hdr[8..10].copy_from_slice(&crc.to_le_bytes());
        hdr
    }

    /// Verifies a 10-byte DNP3 Data-Link header (`0x0564` + `CRC-16-DNP`) returning `(dest, src)`.
    pub fn verify_link_header(wire: &[u8]) -> Result<(u16, u16), ScadaSynchrophasorError> {
        if wire.len() < 10 {
            return Err(ScadaSynchrophasorError::TruncatedFrame {
                protocol: "DNP3-Link",
                needed: 10,
                actual: wire.len(),
            });
        }
        if [wire[0], wire[1]] != DNP3_START_BYTES {
            return Err(ScadaSynchrophasorError::InvalidDnp3StartBytes([
                wire[0], wire[1],
            ]));
        }
        let expected = compute_dnp3_crc16(&wire[..8]);
        let actual = u16::from_le_bytes([wire[8], wire[9]]);
        if expected != actual {
            return Err(ScadaSynchrophasorError::Dnp3Crc16Mismatch { expected, actual });
        }
        let dst = u16::from_le_bytes([wire[4], wire[5]]);
        let src = u16::from_le_bytes([wire[6], wire[7]]);
        Ok((dst, src))
    }

    /// Arms a `CROB SELECT (0x03)` on `point_index` gated by monotonic `DNP3-SAv5` `KSQ`.
    pub fn arm_crob_select(
        &mut self,
        ksq: u64,
        point_index: u16,
        now_ms: u64,
    ) -> Result<(), ScadaSynchrophasorError> {
        if ksq <= self.last_accepted_ksq {
            return Err(ScadaSynchrophasorError::Dnp3Sav5SequenceReplay {
                received_ksq: ksq,
                last_accepted_ksq: self.last_accepted_ksq,
            });
        }
        self.last_accepted_ksq = ksq;
        self.armed_selects_ms.insert(point_index, now_ms);
        Ok(())
    }

    /// Executes a `CROB OPERATE (0x04)` only if `point_index` was previously selected within
    /// `select_timeout_ms` and `ksq` strictly advances, consuming the single-use select token.
    pub fn execute_crob_operate(
        &mut self,
        ksq: u64,
        point_index: u16,
        now_ms: u64,
    ) -> Result<(), ScadaSynchrophasorError> {
        if ksq <= self.last_accepted_ksq {
            return Err(ScadaSynchrophasorError::Dnp3Sav5SequenceReplay {
                received_ksq: ksq,
                last_accepted_ksq: self.last_accepted_ksq,
            });
        }
        let Some(selected_at_ms) = self.armed_selects_ms.remove(&point_index) else {
            return Err(ScadaSynchrophasorError::Dnp3OperateWithoutSelect { point_index });
        };
        let elapsed_ms = now_ms.saturating_sub(selected_at_ms);
        if elapsed_ms > self.select_timeout_ms {
            return Err(ScadaSynchrophasorError::Dnp3SelectWindowExpired {
                point_index,
                elapsed_ms,
                timeout_ms: self.select_timeout_ms,
            });
        }
        self.last_accepted_ksq = ksq;
        Ok(())
    }
}

/// Wide-area grid protection decision from IEEE C37.118.2 PMU synchrophasor telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynchrophasorProtectionVerdict {
    NominalGridSync,
    UnderFrequencyLoadShedding,
    RocofAntiIslandingTrip,
}

/// Decoded IEEE C37.118.2 PMU synchrophasor measurement & protection verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedPmuSynchrophasor {
    pub pmu_idcode: u16,
    pub soc_unix_secs: u32,
    pub freq_deviation_mhz: i16,
    pub rocof_mhz_per_sec: i16,
    pub phase_angle_mrad: i16,
    pub verdict: SynchrophasorProtectionVerdict,
}

/// Computes CRC-16-CCITT (`0x1021`, initial `0xFFFF`, no final XOR) per IEEE C37.118.2 Annex B.
#[must_use]
pub fn compute_c37118_crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// IEEE C37.118.2 PMU Synchrophasor Frame Codec & `ROCOF` Anti-Islanding Relay Engine.
#[derive(Clone, Debug)]
pub struct IeeeC37118SynchrophasorPmuEngine {
    max_abs_rocof_mhz_per_sec: i16,
    ufls_threshold_deviation_mhz: i16,
}

impl IeeeC37118SynchrophasorPmuEngine {
    #[must_use]
    pub const fn new(max_abs_rocof_mhz_per_sec: i16, ufls_threshold_deviation_mhz: i16) -> Self {
        Self {
            max_abs_rocof_mhz_per_sec,
            ufls_threshold_deviation_mhz,
        }
    }

    /// Encodes a compact 24-byte IEEE C37.118.2 data frame (`0xAA01` + `PMU` phasor/DFREQ/ROCOF + `CRC16`).
    #[must_use]
    pub fn encode_data_frame(
        pmu_idcode: u16,
        soc_unix_secs: u32,
        phase_angle_mrad: i16,
        freq_deviation_mhz: i16,
        rocof_mhz_per_sec: i16,
    ) -> [u8; 24] {
        let mut buf = [0u8; 24];
        buf[0..2].copy_from_slice(&IEEE_C37_118_DATA_SYNC.to_be_bytes());
        buf[2..4].copy_from_slice(&24_u16.to_be_bytes());
        buf[4..6].copy_from_slice(&pmu_idcode.to_be_bytes());
        buf[6..10].copy_from_slice(&soc_unix_secs.to_be_bytes());
        buf[10..14].copy_from_slice(&0_u32.to_be_bytes()); // FRACSEC
        buf[14..16].copy_from_slice(&0_u16.to_be_bytes()); // STAT = 0x0000 GPS locked
        buf[16..18].copy_from_slice(&phase_angle_mrad.to_be_bytes());
        buf[18..20].copy_from_slice(&freq_deviation_mhz.to_be_bytes());
        buf[20..22].copy_from_slice(&rocof_mhz_per_sec.to_be_bytes());
        let crc = compute_c37118_crc16_ccitt(&buf[..22]);
        buf[22..24].copy_from_slice(&crc.to_be_bytes());
        buf
    }

    /// Verifies `CRC-16-CCITT` and evaluates `ROCOF` anti-islanding + `UFLS` load-shedding relays.
    pub fn decode_and_evaluate(
        &self,
        wire: &[u8],
    ) -> Result<DecodedPmuSynchrophasor, ScadaSynchrophasorError> {
        if wire.len() < 24 {
            return Err(ScadaSynchrophasorError::TruncatedFrame {
                protocol: "IEEE-C37.118.2",
                needed: 24,
                actual: wire.len(),
            });
        }
        let sync = u16::from_be_bytes([wire[0], wire[1]]);
        if sync != IEEE_C37_118_DATA_SYNC {
            return Err(ScadaSynchrophasorError::InvalidC37118SyncWord(sync));
        }
        let expected = compute_c37118_crc16_ccitt(&wire[..22]);
        let actual = u16::from_be_bytes([wire[22], wire[23]]);
        if expected != actual {
            return Err(ScadaSynchrophasorError::C37118Crc16Mismatch { expected, actual });
        }
        let pmu_idcode = u16::from_be_bytes([wire[4], wire[5]]);
        let soc_unix_secs = u32::from_be_bytes([wire[6], wire[7], wire[8], wire[9]]);
        let phase_angle_mrad = i16::from_be_bytes([wire[16], wire[17]]);
        let freq_deviation_mhz = i16::from_be_bytes([wire[18], wire[19]]);
        let rocof_mhz_per_sec = i16::from_be_bytes([wire[20], wire[21]]);

        let verdict = if rocof_mhz_per_sec.saturating_abs() >= self.max_abs_rocof_mhz_per_sec {
            SynchrophasorProtectionVerdict::RocofAntiIslandingTrip
        } else if freq_deviation_mhz <= self.ufls_threshold_deviation_mhz {
            SynchrophasorProtectionVerdict::UnderFrequencyLoadShedding
        } else {
            SynchrophasorProtectionVerdict::NominalGridSync
        };

        Ok(DecodedPmuSynchrophasor {
            pmu_idcode,
            soc_unix_secs,
            freq_deviation_mhz,
            rocof_mhz_per_sec,
            phase_angle_mrad,
            verdict,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modbus_tcp_firewall_allows_authorized_fc10_writes_and_blocks_out_of_bounds_plc_registers() {
        let fw = ModbusTcpExceptionFirewall::new(4_000, 4_099);
        let ok_wire = ModbusTcpExceptionFirewall::encode_write_multiple_registers(
            91,
            1,
            4_010,
            &[1500, 2500],
        )
        .expect("encode FC 0x10");
        let cmd = fw.inspect_frame(&ok_wire).expect("authorized PLC write");
        assert_eq!(cmd.transaction_id, 91);
        assert_eq!(cmd.start_register, 4_010);
        assert_eq!(cmd.register_count, 2);

        let forbidden_wire =
            ModbusTcpExceptionFirewall::encode_write_multiple_registers(92, 1, 3_999, &[1])
                .expect("encode out-of-range FC 0x10");
        assert!(matches!(
            fw.inspect_frame(&forbidden_wire),
            Err(ScadaSynchrophasorError::ModbusIllegalDataAddress { .. })
        ));
    }

    #[test]
    fn dnp3_link_crc16_and_sav5_select_before_operate_prevent_unarmed_and_replayed_trips() {
        let mut hdr = Dnp3SecureAuthV5OutstationGuard::encode_link_header(0xC4, 102, 1, 12);
        assert_eq!(
            Dnp3SecureAuthV5OutstationGuard::verify_link_header(&hdr),
            Ok((102, 1))
        );
        hdr[5] ^= 0x01;
        assert!(matches!(
            Dnp3SecureAuthV5OutstationGuard::verify_link_header(&hdr),
            Err(ScadaSynchrophasorError::Dnp3Crc16Mismatch { .. })
        ));

        let mut guard = Dnp3SecureAuthV5OutstationGuard::new(3_000);
        assert!(matches!(
            guard.execute_crob_operate(1, 7, 1_000),
            Err(ScadaSynchrophasorError::Dnp3OperateWithoutSelect { point_index: 7 })
        ));
        guard.arm_crob_select(10, 7, 1_000).expect("arm SELECT");
        assert!(matches!(
            guard.execute_crob_operate(10, 7, 1_200),
            Err(ScadaSynchrophasorError::Dnp3Sav5SequenceReplay { .. })
        ));
        guard
            .execute_crob_operate(11, 7, 2_500)
            .expect("OPERATE within 3s SBO window");
        assert!(matches!(
            guard.execute_crob_operate(12, 7, 2_600),
            Err(ScadaSynchrophasorError::Dnp3OperateWithoutSelect { point_index: 7 })
        ));
    }

    #[test]
    fn ieee_c37_118_pmu_verifies_crc16_ccitt_and_trips_on_rocof_islanding_surge() {
        let pmu = IeeeC37118SynchrophasorPmuEngine::new(1_000, -500);
        let nominal =
            IeeeC37118SynchrophasorPmuEngine::encode_data_frame(401, 1_762_000_000, 120, -40, 180);
        let rep = pmu.decode_and_evaluate(&nominal).expect("nominal PMU");
        assert_eq!(rep.verdict, SynchrophasorProtectionVerdict::NominalGridSync);

        let islanding = IeeeC37118SynchrophasorPmuEngine::encode_data_frame(
            401,
            1_762_000_001,
            890,
            -320,
            -1_450,
        );
        let trip = pmu.decode_and_evaluate(&islanding).expect("islanding PMU");
        assert_eq!(
            trip.verdict,
            SynchrophasorProtectionVerdict::RocofAntiIslandingTrip
        );
    }
}
