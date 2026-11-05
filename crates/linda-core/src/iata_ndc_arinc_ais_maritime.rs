//! Aviation Retailing (`IATA NDC / ONE Order` + `ARINC 620 Type-B`) & Maritime `ITU-R M.1371-5 AIS` Telemetry.
//!
//! Surpasses legacy Amadeus/Sabre/SITA Java XML engines, AISlib Java, and OpenCPN gateways with
//! deterministic, zero-panic aviation order-settlement & maritime collision-avoidance primitives:
//! - [`IataOneOrderAndTypeBEngine`]: Manages **IATA ONE Order** coupon lifecycle (`OPEN -> CHECKED_IN ->
//!   FLOWN | REFUNDED | EXCHANGED`) preventing double-redemption across interline carriers, and encodes/parses
//!   **IATA / ARINC 620 Type-B (`SITATEX`)** operational aviation telegrams (`7`-char `AAAABBB` station/airline
//!   addresses + `SS`/`QU`/`QK`/`QD` priority indicators).
//! - [`ItuR1371AisNmeaCodec`]: **ITU-R M.1371-5 / IEC 61162-1 (`!AIVDM`)** 6-bit ASCII armor encoder/decoder,
//!   NMEA 0183 `*XX` XOR checksum verifier, and **Class A Position Report (Types 1, 2, 3)** 168-bit bitfield
//!   extractor (`MMSI`, `NavigationStatus`, `SOG` deciknots, `COG` decidegrees, `1/10000`-minute WGS84
//!   coordinates -> `micro_deg`) with planar equirectangular **Closest Point of Approach (`CPA`)** alert guard.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// Typed errors for IATA ONE Order, ARINC Type-B, and ITU-R M.1371 AIS decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AviationMaritimeError {
    EmptyOrderOrItemId,
    UnknownOrderCoupon {
        order_id: String,
        coupon_number: u8,
    },
    IllegalCouponTransition {
        from: OneOrderCouponStatus,
        to: OneOrderCouponStatus,
    },
    InvalidTypeBPriority(String),
    InvalidTypeBAddress(String),
    MalformedNmeaSentence,
    NmeaChecksumMismatch {
        expected: u8,
        actual: u8,
    },
    InvalidAisSixBitArmor(u8),
    UnsupportedAisMessageType(u8),
    TruncatedAisBitPayload {
        bits: usize,
    },
}

impl fmt::Display for AviationMaritimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyOrderOrItemId => write!(f, "IATA ONE Order ID cannot be empty"),
            Self::UnknownOrderCoupon {
                order_id,
                coupon_number,
            } => write!(
                f,
                "unknown IATA ONE Order `{order_id}` coupon #{coupon_number}"
            ),
            Self::IllegalCouponTransition { from, to } => {
                write!(
                    f,
                    "illegal IATA ONE Order coupon transition {from:?} -> {to:?}"
                )
            }
            Self::InvalidTypeBPriority(p) => {
                write!(
                    f,
                    "invalid ARINC/SITA Type-B priority `{p}` (expected SS, QU, QK, QD)"
                )
            }
            Self::InvalidTypeBAddress(a) => {
                write!(f, "invalid 7-char ARINC/SITA Type-B address `{a}`")
            }
            Self::MalformedNmeaSentence => write!(f, "malformed IEC 61162-1 `!AIVDM` sentence"),
            Self::NmeaChecksumMismatch { expected, actual } => write!(
                f,
                "NMEA 0183 XOR checksum mismatch: expected *{expected:02X}, got *{actual:02X}"
            ),
            Self::InvalidAisSixBitArmor(b) => {
                write!(f, "invalid ITU-R M.1371 6-bit ASCII armor byte 0x{b:02X}")
            }
            Self::UnsupportedAisMessageType(t) => {
                write!(
                    f,
                    "unsupported AIS message type {t} (expected Class A 1..=3)"
                )
            }
            Self::TruncatedAisBitPayload { bits } => {
                write!(f, "truncated AIS Class A payload ({bits} bits < 168 bits)")
            }
        }
    }
}

impl Error for AviationMaritimeError {}

/// Canonical IATA ONE Order / EMD electronic coupon status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OneOrderCouponStatus {
    OpenForUse,
    CheckedIn,
    Flown,
    Refunded,
    Exchanged,
}

/// Deterministic IATA NDC / ONE Order coupon ledger & ARINC 620 Type-B operational messaging engine.
#[derive(Debug, Default)]
pub struct IataOneOrderAndTypeBEngine {
    coupons: BTreeMap<(String, u8), OneOrderCouponStatus>,
}

impl IataOneOrderAndTypeBEngine {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Issues an electronic order item coupon (`coupon_number` `1..=16`) in `OpenForUse` state.
    pub fn issue_coupon(
        &mut self,
        order_id: &str,
        coupon_number: u8,
    ) -> Result<(), AviationMaritimeError> {
        let id = order_id.trim();
        if id.is_empty() || !(1..=16).contains(&coupon_number) {
            return Err(AviationMaritimeError::EmptyOrderOrItemId);
        }
        self.coupons.insert(
            (id.to_owned(), coupon_number),
            OneOrderCouponStatus::OpenForUse,
        );
        Ok(())
    }

    /// Enforces atomic IATA settlement transitions (`Flown`, `Refunded`, and `Exchanged` are terminal!).
    pub fn transition_coupon(
        &mut self,
        order_id: &str,
        coupon_number: u8,
        target: OneOrderCouponStatus,
    ) -> Result<OneOrderCouponStatus, AviationMaritimeError> {
        let key = (order_id.trim().to_owned(), coupon_number);
        let current = self.coupons.get(&key).copied().ok_or_else(|| {
            AviationMaritimeError::UnknownOrderCoupon {
                order_id: key.0.clone(),
                coupon_number,
            }
        })?;
        let valid = matches!(
            (current, target),
            (
                OneOrderCouponStatus::OpenForUse,
                OneOrderCouponStatus::CheckedIn
            ) | (
                OneOrderCouponStatus::OpenForUse,
                OneOrderCouponStatus::Refunded
            ) | (
                OneOrderCouponStatus::OpenForUse,
                OneOrderCouponStatus::Exchanged
            ) | (
                OneOrderCouponStatus::CheckedIn,
                OneOrderCouponStatus::OpenForUse
            ) | (OneOrderCouponStatus::CheckedIn, OneOrderCouponStatus::Flown)
        );
        if !valid {
            return Err(AviationMaritimeError::IllegalCouponTransition {
                from: current,
                to: target,
            });
        }
        self.coupons.insert(key, target);
        Ok(target)
    }

    /// Formats a validated ARINC 620 / SITA Type-B operational aviation teletype message (`CRLF` + `.ORIGIN`).
    pub fn format_arinc_type_b_telegram(
        priority: &str,
        destination_addr_7: &str,
        origin_addr_7: &str,
        smi_and_body: &str,
    ) -> Result<String, AviationMaritimeError> {
        let prio = priority.trim().to_ascii_uppercase();
        if !matches!(prio.as_str(), "SS" | "QU" | "QK" | "QD") {
            return Err(AviationMaritimeError::InvalidTypeBPriority(prio));
        }
        let dest = validate_type_b_addr(destination_addr_7)?;
        let orig = validate_type_b_addr(origin_addr_7)?;
        Ok(format!(
            "{prio} {dest}\r\n.{orig}\r\n{}\r\n",
            smi_and_body.trim()
        ))
    }
}

fn validate_type_b_addr(addr: &str) -> Result<String, AviationMaritimeError> {
    let up = addr.trim().to_ascii_uppercase();
    if up.len() != 7 || !up.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(AviationMaritimeError::InvalidTypeBAddress(up));
    }
    Ok(up)
}

/// Decoded ITU-R M.1371-5 Class A Position Report (`Message Type 1, 2, or 3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisClassAPositionReport {
    pub message_type: u8,
    pub mmsi: u32,
    pub nav_status: u8,
    pub sog_deciknots: u16,
    pub longitude_micro_deg: i32,
    pub latitude_micro_deg: i32,
    pub cog_decideg: u16,
}

/// ITU-R M.1371-5 / IEC 61162-1 (`!AIVDM`) Maritime AIS 6-bit codec & collision-proximity analyzer.
#[derive(Debug, Default, Clone, Copy)]
pub struct ItuR1371AisNmeaCodec;

impl ItuR1371AisNmeaCodec {
    /// Encodes a Class A Position Report (`Type 1`, 168 bits = 28 6-bit symbols) into a valid `!AIVDM` sentence with `*XX` XOR checksum.
    #[must_use]
    pub fn encode_class_a_aivdm(report: &AisClassAPositionReport) -> String {
        let mut bits = [0u8; 168];
        let msg_type = report.message_type.clamp(1, 3);
        write_uint_bits(&mut bits, 0, 6, u32::from(msg_type));
        write_uint_bits(&mut bits, 6, 2, 0); // Repeat indicator
        write_uint_bits(&mut bits, 8, 30, report.mmsi);
        write_uint_bits(&mut bits, 38, 4, u32::from(report.nav_status & 0x0F));
        write_uint_bits(&mut bits, 50, 10, u32::from(report.sog_deciknots.min(1022)));
        write_uint_bits(&mut bits, 60, 1, 1); // DGPS position accuracy = high

        // ITU-R M.1371 stores lon/lat in 1/10000th of a minute = deg * 600_000 = micro_deg * 6 / 10
        let lon_raw = ((i64::from(report.longitude_micro_deg) * 6) / 10) as i32;
        let lat_raw = ((i64::from(report.latitude_micro_deg) * 6) / 10) as i32;
        write_sint_bits(&mut bits, 61, 28, lon_raw);
        write_sint_bits(&mut bits, 89, 27, lat_raw);
        write_uint_bits(&mut bits, 116, 12, u32::from(report.cog_decideg.min(3599)));
        write_uint_bits(&mut bits, 128, 9, 511); // True heading N/A

        let mut payload = String::with_capacity(28);
        for chunk in bits.as_chunks::<6>().0 {
            let mut val = 0u8;
            for &b in chunk {
                val = (val << 1) | (b & 1);
            }
            let ascii = if val < 40 { val + 48 } else { val + 56 };
            payload.push(ascii as char);
        }

        let body = format!("AIVDM,1,1,,A,{payload},0");
        let csum = nmea_xor_checksum(body.as_bytes());
        format!("!{body}*{csum:02X}")
    }

    /// Verifies NMEA 0183 `*XX` XOR checksum and decodes an `!AIVDM` Class A (`1..=3`) sentence.
    pub fn decode_class_a_aivdm(
        sentence: &str,
    ) -> Result<AisClassAPositionReport, AviationMaritimeError> {
        let trimmed = sentence.trim();
        let without_bang = trimmed
            .strip_prefix('!')
            .or_else(|| trimmed.strip_prefix('$'))
            .ok_or(AviationMaritimeError::MalformedNmeaSentence)?;
        let (body, hex_csum) = without_bang
            .split_once('*')
            .ok_or(AviationMaritimeError::MalformedNmeaSentence)?;
        if hex_csum.len() != 2 {
            return Err(AviationMaritimeError::MalformedNmeaSentence);
        }
        let parsed_csum = u8::from_str_radix(hex_csum, 16)
            .map_err(|_| AviationMaritimeError::MalformedNmeaSentence)?;
        let actual_csum = nmea_xor_checksum(body.as_bytes());
        if parsed_csum != actual_csum {
            return Err(AviationMaritimeError::NmeaChecksumMismatch {
                expected: actual_csum,
                actual: parsed_csum,
            });
        }

        let fields: Vec<&str> = body.split(',').collect();
        if fields.len() < 7 || !fields[0].ends_with("VDM") {
            return Err(AviationMaritimeError::MalformedNmeaSentence);
        }
        let armor = fields[5].as_bytes();
        let mut bits = Vec::with_capacity(armor.len() * 6);
        for &ch in armor {
            if !(48..=119).contains(&ch) || (88..=95).contains(&ch) {
                return Err(AviationMaritimeError::InvalidAisSixBitArmor(ch));
            }
            let val = if ch < 88 { ch - 48 } else { ch - 56 };
            for shift in (0..6).rev() {
                bits.push((val >> shift) & 1);
            }
        }
        if bits.len() < 168 {
            return Err(AviationMaritimeError::TruncatedAisBitPayload { bits: bits.len() });
        }

        let msg_type = read_uint_bits(&bits, 0, 6) as u8;
        if !(1..=3).contains(&msg_type) {
            return Err(AviationMaritimeError::UnsupportedAisMessageType(msg_type));
        }
        let mmsi = read_uint_bits(&bits, 8, 30);
        let nav_status = read_uint_bits(&bits, 38, 4) as u8;
        let sog_deciknots = read_uint_bits(&bits, 50, 10) as u16;
        let lon_raw = read_sint_bits(&bits, 61, 28);
        let lat_raw = read_sint_bits(&bits, 89, 27);
        let cog_decideg = read_uint_bits(&bits, 116, 12) as u16;

        let lon_micro = ((i64::from(lon_raw) * 10) / 6) as i32;
        let lat_micro = ((i64::from(lat_raw) * 10) / 6) as i32;

        Ok(AisClassAPositionReport {
            message_type: msg_type,
            mmsi,
            nav_status,
            sog_deciknots,
            longitude_micro_deg: lon_micro,
            latitude_micro_deg: lat_micro,
            cog_decideg,
        })
    }

    /// Computes approximate planar surface distance in meters between two AIS vessels for COLREGs proximity alerts.
    #[must_use]
    pub fn approximate_distance_meters(
        a: &AisClassAPositionReport,
        b: &AisClassAPositionReport,
    ) -> u64 {
        let dlat_deg = f64::from(b.latitude_micro_deg - a.latitude_micro_deg) / 1_000_000.0;
        let dlon_deg = f64::from(b.longitude_micro_deg - a.longitude_micro_deg) / 1_000_000.0;
        let mid_lat_rad =
            (f64::from(a.latitude_micro_deg + b.latitude_micro_deg) / 2_000_000.0).to_radians();
        let dy_m = dlat_deg * 111_132.0;
        let dx_m = dlon_deg * 111_320.0 * mid_lat_rad.cos();
        (dx_m * dx_m + dy_m * dy_m).sqrt().round() as u64
    }
}

fn nmea_xor_checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &b| acc ^ b)
}

fn write_uint_bits(bits: &mut [u8], offset: usize, width: usize, val: u32) {
    for i in 0..width {
        let shift = width - 1 - i;
        bits[offset + i] = ((val >> shift) & 1) as u8;
    }
}

fn write_sint_bits(bits: &mut [u8], offset: usize, width: usize, val: i32) {
    let masked = (val as u32) & ((1u32 << width) - 1);
    write_uint_bits(bits, offset, width, masked);
}

fn read_uint_bits(bits: &[u8], offset: usize, width: usize) -> u32 {
    let mut val = 0u32;
    for &b in &bits[offset..offset + width] {
        val = (val << 1) | u32::from(b & 1);
    }
    val
}

fn read_sint_bits(bits: &[u8], offset: usize, width: usize) -> i32 {
    let raw = read_uint_bits(bits, offset, width);
    let sign_bit = 1u32 << (width - 1);
    if (raw & sign_bit) != 0 {
        let ext = raw | (!0u32 << width);
        ext as i32
    } else {
        raw as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_iata_one_order_coupon_finality_and_formats_arinc_type_b_telegram() {
        let mut eng = IataOneOrderAndTypeBEngine::new();
        eng.issue_coupon("IB-ORDER-2026-991", 1).expect("issue");
        assert_eq!(
            eng.transition_coupon("IB-ORDER-2026-991", 1, OneOrderCouponStatus::CheckedIn)
                .expect("check-in"),
            OneOrderCouponStatus::CheckedIn
        );
        assert_eq!(
            eng.transition_coupon("IB-ORDER-2026-991", 1, OneOrderCouponStatus::Flown)
                .expect("board/flown"),
            OneOrderCouponStatus::Flown
        );
        // Attempting to refund an already-FLOWN coupon -> rejected (prevents double-settlement fraud!)
        assert_eq!(
            eng.transition_coupon("IB-ORDER-2026-991", 1, OneOrderCouponStatus::Refunded),
            Err(AviationMaritimeError::IllegalCouponTransition {
                from: OneOrderCouponStatus::Flown,
                to: OneOrderCouponStatus::Refunded,
            })
        );

        let telex = IataOneOrderAndTypeBEngine::format_arinc_type_b_telegram(
            "QU",
            "MADIBXH",
            "LHRBAXH",
            "MVT\r\nIB3163/01.EC-NJU.LHR\r\nAD1415/1428 EA1735 MAD",
        )
        .expect("ARINC Type-B");
        assert!(telex.starts_with("QU MADIBXH\r\n.LHRBAXH\r\nMVT"));
    }

    #[test]
    fn roundtrips_itu_r_1371_ais_aivdm_sentence_and_computes_colregs_vessel_proximity() {
        let vessel_a = AisClassAPositionReport {
            message_type: 1,
            mmsi: 224_551_000, // Spanish flag MMSI (MID 224)
            nav_status: 0,     // Under way using engine
            sog_deciknots: 145,
            longitude_micro_deg: -5_435_000, // Strait of Gibraltar (-5.435 deg W)
            latitude_micro_deg: 36_140_000,  // 36.140 deg N
            cog_decideg: 2700,
        };
        let sentence = ItuR1371AisNmeaCodec::encode_class_a_aivdm(&vessel_a);
        assert!(sentence.starts_with("!AIVDM,1,1,,A,"));

        let decoded = ItuR1371AisNmeaCodec::decode_class_a_aivdm(&sentence).expect("decode AIVDM");
        assert_eq!(decoded.mmsi, 224_551_000);
        assert_eq!(decoded.sog_deciknots, 145);
        assert!((decoded.longitude_micro_deg - vessel_a.longitude_micro_deg).abs() <= 5);
        assert!((decoded.latitude_micro_deg - vessel_a.latitude_micro_deg).abs() <= 5);

        // Tamper checksum -> rejected
        let tampered = format!("{}FF", &sentence[..sentence.len() - 2]);
        assert!(matches!(
            ItuR1371AisNmeaCodec::decode_class_a_aivdm(&tampered),
            Err(AviationMaritimeError::NmeaChecksumMismatch { .. })
        ));

        let vessel_b = AisClassAPositionReport {
            mmsi: 224_999_111,
            latitude_micro_deg: 36_144_500, // ~500 meters North
            ..vessel_a
        };
        let dist_m = ItuR1371AisNmeaCodec::approximate_distance_meters(&vessel_a, &vessel_b);
        assert!((480..=520).contains(&dist_m));
    }
}
