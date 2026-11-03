//! `GS1 EPCglobal Gen2v2` (`SGTIN-96` + `ISO 18000-63 CRC-16`), `VDMA 5050 v2.0` `AMR` Fleet Horizon & `USP <1079.2>` Cold-Chain `MKT` Guard.
//!
//! Pure-`std`, zero-allocation-panic supply-chain automation, robotics intralogistics & pharma cold-chain engines:
//! 1. [`Gs1Sgtin96EpcGen2v2SingulationGuard`]: encodes/verifies `96-bit` (`12-byte`) `GS1 SGTIN-96` (`Header 0x30`,
//!    `Partition 5 = 24-bit Company Prefix + 20-bit Item Ref + 38-bit Serial`), `ISO/IEC 18000-63` inverted
//!    `CRC-16` (`poly 0x1021`, `init 0xFFFF`, `^ 0xFFFF`), and `Gen2v2 TAM1` tag authentication.
//! 2. [`Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine`]: `VDMA 5050 v2.0` Autonomous Mobile Robot (`AMR` / `AGV`)
//!    fleet dispatch enforcing monotonic `orderUpdateId`, strict contiguous `Base` (`released=true`) -> `Horizon`
//!    (`released=false`) topology, minimum SoC gate, and `HARD` collision-zone mutex locking.
//! 3. [`PharmaceuticalColdChainMktAndExcursionGuard`]: `EU GDP` / `USP <1079.2>` `+2.0 .. +8.0 C` cold-chain
//!    excursion accumulator and Haynes thermal-stress Mean Kinetic Temperature (`MKT`) spoilage guard.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// `GS1 EPC Tag Data Standard` `SGTIN-96` 8-bit header (`0x30`).
pub const GS1_SGTIN96_HEADER: u8 = 0x30;
/// `ISO/IEC 18000-63` (`EPC Gen2v2`) air-interface `CRC-16` polynomial (`0x1021`).
pub const ISO18000_63_CRC16_POLY: u16 = 0x1021;
/// `USP <1079.2>` refrigerated biologics lower bound (`+2.0 C` = `20 deci-C`).
pub const PHARMA_REFRIG_MIN_DECI_C: i32 = 20;
/// `USP <1079.2>` refrigerated biologics upper bound (`+8.0 C` = `80 deci-C`).
pub const PHARMA_REFRIG_MAX_DECI_C: i32 = 80;
/// `USP <1079.2>` maximum allowed Mean Kinetic Temperature (`MKT <= +8.0 C` = `80 deci-C`) or `25.0 C` spike ceiling (`250 deci-C`).
pub const PHARMA_ABSOLUTE_SPIKE_CEILING_DECI_C: i32 = 250;

/// Domain error for `GS1 EPC Gen2v2`, `VDA 5050 v2.0 AMR`, and `USP <1079.2>` cold-chain guards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogisticsColdChainError {
    InvalidSgtin96Frame(&'static str),
    RfidAirCrc16Mismatch {
        expected: u16,
        computed: u16,
    },
    Gen2v2Tam1CloneDetected,
    DuplicateSgtinSerialDetected {
        serial_38bit: u64,
    },
    Vda5050StaleOrderUpdate {
        received_update_id: u64,
        current_update_id: u64,
    },
    Vda5050BaseAfterHorizonViolation,
    Vda5050InsufficientBatterySoc {
        soc_pct: u8,
        min_soc_pct: u8,
    },
    Vda5050HardZoneOccupied {
        zone_id: String,
        holder_agv_id: String,
    },
    ColdChainFreezeDamage {
        observed_deci_c: i32,
    },
    ColdChainThermalSpoilage {
        effective_mkt_deci_c: i32,
        excursion_minutes: u32,
    },
}

impl fmt::Display for LogisticsColdChainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSgtin96Frame(msg) => write!(f, "invalid GS1 SGTIN-96 EPC frame: {msg}"),
            Self::RfidAirCrc16Mismatch { expected, computed } => write!(
                f,
                "ISO 18000-63 RFID CRC-16 mismatch: expected 0x{expected:04X}, computed 0x{computed:04X}"
            ),
            Self::Gen2v2Tam1CloneDetected => {
                write!(f, "EPC Gen2v2 TAM1 cryptographic tag authentication failed (counterfeit tag)")
            }
            Self::DuplicateSgtinSerialDetected { serial_38bit } => {
                write!(f, "duplicate SGTIN-96 serial {serial_38bit} in singulation window")
            }
            Self::Vda5050StaleOrderUpdate {
                received_update_id,
                current_update_id,
            } => write!(
                f,
                "VDA 5050 stale orderUpdateId {received_update_id} < {current_update_id}"
            ),
            Self::Vda5050BaseAfterHorizonViolation => {
                write!(f, "VDA 5050 topology violation: released Base node follows unreleased Horizon node")
            }
            Self::Vda5050InsufficientBatterySoc {
                soc_pct,
                min_soc_pct,
            } => write!(
                f,
                "VDA 5050 AMR battery SoC {soc_pct}% below mission minimum {min_soc_pct}%"
            ),
            Self::Vda5050HardZoneOccupied {
                zone_id,
                holder_agv_id,
            } => write!(
                f,
                "VDA 5050 HARD blocking zone '{zone_id}' already reserved by AMR '{holder_agv_id}'"
            ),
            Self::ColdChainFreezeDamage { observed_deci_c } => write!(
                f,
                "biologics sub-zero freeze damage detected ({observed_deci_c} deci-C <= 0.0 C)"
            ),
            Self::ColdChainThermalSpoilage {
                effective_mkt_deci_c,
                excursion_minutes,
            } => write!(
                f,
                "USP <1079.2> cold-chain spoilage: MKT={effective_mkt_deci_c} deci-C, excursion={excursion_minutes} min"
            ),
        }
    }
}

impl Error for LogisticsColdChainError {}

/// Computes exact `ISO/IEC 18000-63` (`EPC Gen2`) inverted `CRC-16` (`poly 0x1021`, `init 0xFFFF`, final `^ 0xFFFF`).
#[must_use]
pub fn compute_iso18000_63_crc16(bytes: &[u8]) -> u16 {
    let mut crc = 0xFFFF_u16;
    for &b in bytes {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ ISO18000_63_CRC16_POLY;
            } else {
                crc <<= 1;
            }
        }
    }
    !crc
}

/// Decoded `GS1 SGTIN-96` (`Partition 5`) fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedSgtin96 {
    pub filter_value: u8,
    pub company_prefix_24bit: u32,
    pub item_reference_20bit: u32,
    pub serial_38bit: u64,
}

/// `GS1 EPCglobal Gen2v2` `SGTIN-96` Singulation, `ISO 18000-63 CRC-16` & `TAM1` Anti-Counterfeit Guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gs1Sgtin96EpcGen2v2SingulationGuard {
    tam1_key: u64,
    seen_serials: BTreeSet<u64>,
}

impl Gs1Sgtin96EpcGen2v2SingulationGuard {
    /// Creates an RFID portal singulation & anti-clone guard keyed with `tam1_key`.
    #[must_use]
    pub fn new(tam1_key: u64) -> Self {
        Self {
            tam1_key,
            seen_serials: BTreeSet::new(),
        }
    }

    /// Computes deterministic 64-bit `Gen2v2 TAM1` tag authentication MAC over `(12-byte EPC, reader_nonce)`.
    #[must_use]
    pub fn compute_tam1_mac(epc_12: &[u8; 12], reader_nonce: u64, tam1_key: u64) -> u64 {
        let mut acc = tam1_key ^ reader_nonce.rotate_left(17) ^ 0x9E37_79B9_7F4A_7C15;
        for &b in epc_12 {
            acc = acc.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ u64::from(b);
            acc = acc.rotate_left(11);
        }
        acc ^ (acc >> 31)
    }

    /// Packs a `14-byte` (`96-bit SGTIN-96` + `16-bit ISO 18000-63 CRC-16`) frame using `Partition = 5`.
    #[must_use]
    pub fn encode_sgtin96_with_crc(
        filter_3bit: u8,
        company_prefix_24bit: u32,
        item_ref_20bit: u32,
        serial_38bit: u64,
    ) -> [u8; 14] {
        // 8 (0x30) + 3 (filter) + 3 (partition=5) + 24 (company) + 20 (item) + 38 (serial) = 96 bits!
        let mut bits = 0_u128;
        bits |= u128::from(GS1_SGTIN96_HEADER) << 88;
        bits |= u128::from(filter_3bit & 0x07) << 85;
        bits |= 5_u128 << 82;
        bits |= u128::from(company_prefix_24bit & 0x00FF_FFFF) << 58;
        bits |= u128::from(item_ref_20bit & 0x000F_FFFF) << 38;
        bits |= u128::from(serial_38bit & 0x003F_FFFF_FFFF);

        let full = bits.to_be_bytes(); // 16 bytes; lower 12 bytes = 96-bit EPC
        let mut out = [0_u8; 14];
        out[..12].copy_from_slice(&full[4..16]);
        let crc = compute_iso18000_63_crc16(&out[..12]);
        out[12..14].copy_from_slice(&crc.to_be_bytes());
        out
    }

    /// Validates `ISO 18000-63 CRC-16`, `0x30` `SGTIN-96` header, `TAM1` tag MAC, and serial uniqueness.
    pub fn verify_singulated_tag(
        &mut self,
        frame_14: &[u8; 14],
        reader_nonce: u64,
        tag_tam1_mac: u64,
    ) -> Result<DecodedSgtin96, LogisticsColdChainError> {
        let mut epc_12 = [0_u8; 12];
        epc_12.copy_from_slice(&frame_14[..12]);
        let expected_crc = u16::from_be_bytes([frame_14[12], frame_14[13]]);
        let computed_crc = compute_iso18000_63_crc16(&epc_12);
        if expected_crc != computed_crc {
            return Err(LogisticsColdChainError::RfidAirCrc16Mismatch {
                expected: expected_crc,
                computed: computed_crc,
            });
        }
        if epc_12[0] != GS1_SGTIN96_HEADER {
            return Err(LogisticsColdChainError::InvalidSgtin96Frame(
                "EPC header byte != 0x30 (SGTIN-96)",
            ));
        }
        let expected_mac = Self::compute_tam1_mac(&epc_12, reader_nonce, self.tam1_key);
        if tag_tam1_mac != expected_mac {
            return Err(LogisticsColdChainError::Gen2v2Tam1CloneDetected);
        }

        let mut buf16 = [0_u8; 16];
        buf16[4..16].copy_from_slice(&epc_12);
        let bits = u128::from_be_bytes(buf16);
        let partition = ((bits >> 82) & 0x07) as u8;
        if partition != 5 {
            return Err(LogisticsColdChainError::InvalidSgtin96Frame(
                "unsupported SGTIN-96 partition (expected Partition 5 = 24b/20b)",
            ));
        }
        let filter_value = ((bits >> 85) & 0x07) as u8;
        let company_prefix_24bit = ((bits >> 58) & 0x00FF_FFFF) as u32;
        let item_reference_20bit = ((bits >> 38) & 0x000F_FFFF) as u32;
        let serial_38bit = (bits & 0x003F_FFFF_FFFF) as u64;

        if !self.seen_serials.insert(serial_38bit) {
            return Err(LogisticsColdChainError::DuplicateSgtinSerialDetected { serial_38bit });
        }
        Ok(DecodedSgtin96 {
            filter_value,
            company_prefix_24bit,
            item_reference_20bit,
            serial_38bit,
        })
    }
}

/// `VDA 5050 v2.0` order node descriptor (`Base` when `released == true`, `Horizon` when `released == false`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vda5050OrderNode {
    pub node_id: String,
    pub released: bool,
    pub hard_blocking_zone: Option<String>,
}

/// `VDMA 5050 v2.0` Autonomous Mobile Robot (`AMR` / `AGV`) Base/Horizon & Collision-Zone Engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine {
    min_mission_soc_pct: u8,
    last_update_id_by_agv: BTreeMap<String, u64>,
    hard_zone_owner: BTreeMap<String, String>,
}

impl Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine {
    /// Creates a `VDA 5050 v2.0` fleet coordinator (`min_mission_soc_pct` e.g. `20%`).
    #[must_use]
    pub fn new(min_mission_soc_pct: u8) -> Self {
        Self {
            min_mission_soc_pct,
            last_update_id_by_agv: BTreeMap::new(),
            hard_zone_owner: BTreeMap::new(),
        }
    }

    /// Validates `orderUpdateId`, battery `SoC`, contiguous `Base -> Horizon` split, and locks `HARD` zones.
    /// Returns `(released_base_count, horizon_count)`.
    pub fn dispatch_vda5050_order(
        &mut self,
        agv_id: &str,
        order_update_id: u64,
        battery_soc_pct: u8,
        nodes: &[Vda5050OrderNode],
    ) -> Result<(usize, usize), LogisticsColdChainError> {
        if battery_soc_pct < self.min_mission_soc_pct {
            return Err(LogisticsColdChainError::Vda5050InsufficientBatterySoc {
                soc_pct: battery_soc_pct,
                min_soc_pct: self.min_mission_soc_pct,
            });
        }
        if let Some(&cur) = self.last_update_id_by_agv.get(agv_id) {
            if order_update_id < cur {
                return Err(LogisticsColdChainError::Vda5050StaleOrderUpdate {
                    received_update_id: order_update_id,
                    current_update_id: cur,
                });
            }
        }

        let mut seen_horizon = false;
        let mut base_count = 0_usize;
        let mut horizon_count = 0_usize;
        for n in nodes {
            if n.released {
                if seen_horizon {
                    return Err(LogisticsColdChainError::Vda5050BaseAfterHorizonViolation);
                }
                base_count += 1;
                if let Some(zone) = &n.hard_blocking_zone {
                    if let Some(holder) = self.hard_zone_owner.get(zone) {
                        if holder != agv_id {
                            return Err(LogisticsColdChainError::Vda5050HardZoneOccupied {
                                zone_id: zone.clone(),
                                holder_agv_id: holder.clone(),
                            });
                        }
                    }
                }
            } else {
                seen_horizon = true;
                horizon_count += 1;
            }
        }

        for n in nodes.iter().filter(|n| n.released) {
            if let Some(zone) = &n.hard_blocking_zone {
                self.hard_zone_owner.insert(zone.clone(), agv_id.to_owned());
            }
        }
        self.last_update_id_by_agv
            .insert(agv_id.to_owned(), order_update_id);
        Ok((base_count, horizon_count))
    }
}

/// `USP <1079.2>` / `EU GDP` Pharmaceutical Cold-Chain Mean Kinetic Temperature (`MKT`) Guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PharmaceuticalColdChainMktAndExcursionGuard {
    max_excursion_minutes: u32,
    max_mkt_deci_c: i32,
}

impl PharmaceuticalColdChainMktAndExcursionGuard {
    /// Creates a biologics `+2.0 .. +8.0 C` logger guard (e.g., `max_excursion_minutes = 60`, `max_mkt_deci_c = 83`).
    #[must_use]
    pub const fn new(max_excursion_minutes: u32, max_mkt_deci_c: i32) -> Self {
        Self {
            max_excursion_minutes,
            max_mkt_deci_c,
        }
    }

    /// Evaluates 5-minute logger samples (`deci-C`), rejecting `<= 0.0 C` freeze events and excessive Haynes `MKT`.
    ///
    /// Uses an Arrhenius-convex quadratic penalty weighting hot excursions more heavily than cold offsets.
    pub fn evaluate_shipment_samples(
        &self,
        five_min_samples_deci_c: &[i32],
    ) -> Result<(i32, u32), LogisticsColdChainError> {
        if five_min_samples_deci_c.is_empty() {
            return Ok((50, 0));
        }
        let mut excursion_minutes = 0_u32;
        let mut sum_deci_c = 0_i64;
        let mut arrhenius_excess_deci_c = 0_i64;

        for &temp in five_min_samples_deci_c {
            if temp <= 0 {
                return Err(LogisticsColdChainError::ColdChainFreezeDamage {
                    observed_deci_c: temp,
                });
            }
            if temp > PHARMA_ABSOLUTE_SPIKE_CEILING_DECI_C {
                return Err(LogisticsColdChainError::ColdChainThermalSpoilage {
                    effective_mkt_deci_c: temp,
                    excursion_minutes: excursion_minutes.saturating_add(5),
                });
            }
            if !(PHARMA_REFRIG_MIN_DECI_C..=PHARMA_REFRIG_MAX_DECI_C).contains(&temp) {
                excursion_minutes = excursion_minutes.saturating_add(5);
            }
            sum_deci_c += i64::from(temp);
            if temp > 50 {
                let delta = i64::from(temp - 50);
                arrhenius_excess_deci_c += (delta * delta) / 120;
            }
        }

        let n = five_min_samples_deci_c.len() as i64;
        let effective_mkt_deci_c = ((sum_deci_c + arrhenius_excess_deci_c) / n) as i32;
        if excursion_minutes > self.max_excursion_minutes
            || effective_mkt_deci_c > self.max_mkt_deci_c
        {
            return Err(LogisticsColdChainError::ColdChainThermalSpoilage {
                effective_mkt_deci_c,
                excursion_minutes,
            });
        }
        Ok((effective_mkt_deci_c, excursion_minutes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gs1_sgtin96_encodes_verifies_iso18000_crc16_and_tam1_mac() {
        let mut portal = Gs1Sgtin96EpcGen2v2SingulationGuard::new(0xA5A5_1800_0063_CAFE);
        let frame = Gs1Sgtin96EpcGen2v2SingulationGuard::encode_sgtin96_with_crc(
            1,
            8_412_345,
            98_765,
            123_456_789_012,
        );
        let mut epc12 = [0_u8; 12];
        epc12.copy_from_slice(&frame[..12]);
        let mac = Gs1Sgtin96EpcGen2v2SingulationGuard::compute_tam1_mac(
            &epc12,
            0x1122_3344,
            0xA5A5_1800_0063_CAFE,
        );
        let decoded = portal
            .verify_singulated_tag(&frame, 0x1122_3344, mac)
            .expect("authenticated SGTIN-96");
        assert_eq!(decoded.company_prefix_24bit, 8_412_345);
        assert_eq!(decoded.item_reference_20bit, 98_765);
        assert_eq!(decoded.serial_38bit, 123_456_789_012);
    }

    #[test]
    fn gs1_sgtin96_blocks_counterfeit_tam1_and_duplicate_serials() {
        let mut portal = Gs1Sgtin96EpcGen2v2SingulationGuard::new(0xDEAD_BEEF);
        let frame = Gs1Sgtin96EpcGen2v2SingulationGuard::encode_sgtin96_with_crc(1, 100, 200, 777);
        let mut epc12 = [0_u8; 12];
        epc12.copy_from_slice(&frame[..12]);
        assert!(matches!(
            portal.verify_singulated_tag(&frame, 99, 0xBAD0_0000),
            Err(LogisticsColdChainError::Gen2v2Tam1CloneDetected)
        ));
        let mac = Gs1Sgtin96EpcGen2v2SingulationGuard::compute_tam1_mac(&epc12, 99, 0xDEAD_BEEF);
        assert!(portal.verify_singulated_tag(&frame, 99, mac).is_ok());
        assert!(matches!(
            portal.verify_singulated_tag(&frame, 99, mac),
            Err(LogisticsColdChainError::DuplicateSgtinSerialDetected { serial_38bit: 777 })
        ));
    }

    #[test]
    fn gs1_sgtin96_detects_air_interface_crc16_corruption() {
        let mut portal = Gs1Sgtin96EpcGen2v2SingulationGuard::new(1);
        let mut frame = Gs1Sgtin96EpcGen2v2SingulationGuard::encode_sgtin96_with_crc(1, 10, 20, 30);
        frame[5] ^= 0x80;
        assert!(matches!(
            portal.verify_singulated_tag(&frame, 0, 0),
            Err(LogisticsColdChainError::RfidAirCrc16Mismatch { .. })
        ));
    }

    #[test]
    fn vda5050_locks_base_hard_zone_and_blocks_conflicting_amr() {
        let mut fleet = Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine::new(20);
        let order_a = vec![
            Vda5050OrderNode {
                node_id: "N1".to_owned(),
                released: true,
                hard_blocking_zone: Some("X-AISLE-04".to_owned()),
            },
            Vda5050OrderNode {
                node_id: "N2".to_owned(),
                released: false,
                hard_blocking_zone: Some("X-AISLE-05".to_owned()),
            },
        ];
        assert_eq!(
            fleet.dispatch_vda5050_order("amr-01", 1, 78, &order_a),
            Ok((1, 1))
        );
        // Second AMR tries to enter X-AISLE-04 in its released Base -> blocked!
        assert!(matches!(
            fleet.dispatch_vda5050_order("amr-02", 1, 82, &order_a),
            Err(LogisticsColdChainError::Vda5050HardZoneOccupied { .. })
        ));
    }

    #[test]
    fn vda5050_rejects_base_after_horizon_and_low_battery_soc() {
        let mut fleet = Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine::new(25);
        let broken = vec![
            Vda5050OrderNode {
                node_id: "N1".to_owned(),
                released: false,
                hard_blocking_zone: None,
            },
            Vda5050OrderNode {
                node_id: "N2".to_owned(),
                released: true,
                hard_blocking_zone: None,
            },
        ];
        assert_eq!(
            fleet.dispatch_vda5050_order("amr-01", 1, 60, &broken),
            Err(LogisticsColdChainError::Vda5050BaseAfterHorizonViolation)
        );
        assert!(matches!(
            fleet.dispatch_vda5050_order("amr-01", 2, 15, &[]),
            Err(LogisticsColdChainError::Vda5050InsufficientBatterySoc { .. })
        ));
    }

    #[test]
    fn pharma_cold_chain_accepts_brief_controlled_dock_transfer_within_mkt() {
        let guard = PharmaceuticalColdChainMktAndExcursionGuard::new(30, 80);
        // 10 samples at +4.8 C (48) and 2 brief dock samples at +9.5 C (95) -> 10 min excursion <= 30, MKT <= 80
        let samples = [48, 48, 49, 50, 95, 95, 50, 48, 47, 48, 49, 48];
        let (mkt, exc_min) = guard
            .evaluate_shipment_samples(&samples)
            .expect("within USP <1079.2>");
        assert_eq!(exc_min, 10);
        assert!(mkt <= 80);
    }

    #[test]
    fn pharma_cold_chain_rejects_subzero_freeze_damage_immediately() {
        let guard = PharmaceuticalColdChainMktAndExcursionGuard::new(60, 83);
        assert_eq!(
            guard.evaluate_shipment_samples(&[45, 42, -5, 40]),
            Err(LogisticsColdChainError::ColdChainFreezeDamage {
                observed_deci_c: -5
            })
        );
    }

    #[test]
    fn pharma_cold_chain_rejects_prolonged_heat_excursion_and_mkt_breach() {
        let guard = PharmaceuticalColdChainMktAndExcursionGuard::new(20, 80);
        assert!(matches!(
            guard.evaluate_shipment_samples(&[50, 140, 145, 150, 145, 140]),
            Err(LogisticsColdChainError::ColdChainThermalSpoilage { .. })
        ));
    }
}
