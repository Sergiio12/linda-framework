//! Long-Range LPWAN (`LoRaWAN TS001-1.0.4/1.1` Frame `MIC` & Adaptive Data Rate `ADR`),
//! `IEEE 802.15.4z` / `FiRa` Ultra-Wideband (`UWB`) Scrambled Timestamp Sequence (`STS`) Secure
//! Ranging, and `ISO/IEC 7816-4` / `14443-4` Smartcard `APDU` Secure Channel.
//!
//! Designed with Clean Architecture, SOLID principles, deterministic integer math, and zero panics (`AUD-07`).

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// `LoRaWAN` `MHDR` byte for Confirmed Data Up (`MType = 0b100`, `Major = LoRaWAN R1 -> 0x80`).
pub const LORAWAN_MHDR_CONFIRMED_DATA_UP: u8 = 0x80;

/// Speed of light in vacuum in micrometers per nanosecond (`299,792 um/ns` ~= `0.299792458 mm/ps`).
pub const SPEED_OF_LIGHT_NM_PER_PS: u128 = 299_792;

/// `ISO/IEC 7816-4` `R-APDU` normal completion status word (`SW1-SW2 = 0x9000`).
pub const ISO7816_SW_SUCCESS: u16 = 0x9000;

/// Domain error returned by LoRaWAN, FiRa UWB STS, and ISO 7816-4 APDU components.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LpwanUwbApduError {
    /// Truncated or malformed `LoRaWAN` PHYPayload frame.
    InvalidLorawanFrame(&'static str),
    /// `LoRaWAN` `MIC` (Message Integrity Code) verification failed.
    LorawanMicMismatch,
    /// Replayed or non-monotonic `LoRaWAN` `FCntUp` uplink frame counter.
    LorawanFCntReplay {
        dev_addr: u32,
        fcnt_up: u32,
        last_fcnt: u32,
    },
    /// `IEEE 802.15.4z` UWB Scrambled Timestamp Sequence (`STS`) Figure-of-Merit below threshold (Ghost-Peak / Relay attack).
    UwbStsCorrelationTooLow {
        observed_fom_pct: u8,
        min_fom_pct: u8,
    },
    /// Non-physical negative or excessive UWB DS-TWR round-trip/reply timing.
    InvalidUwbTimingTimestamps,
    /// Malformed `ISO/IEC 7816-4` `C-APDU` command or `CLA` secure-messaging bits missing (`0x0C`).
    InvalidIso7816Apdu(&'static str),
    /// Smartcard Secure Messaging MAC or command sequence counter mismatch (`SW = 0x6982`).
    ApduSecureMessagingMacFailed,
}

impl fmt::Display for LpwanUwbApduError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLorawanFrame(msg) => write!(f, "invalid LoRaWAN PHYPayload: {msg}"),
            Self::LorawanMicMismatch => f.write_str("LoRaWAN 4-byte MIC authentication failed"),
            Self::LorawanFCntReplay {
                dev_addr,
                fcnt_up,
                last_fcnt,
            } => write!(
                f,
                "LoRaWAN DevAddr 0x{dev_addr:08X} FCntUp replay: {fcnt_up} <= {last_fcnt}"
            ),
            Self::UwbStsCorrelationTooLow {
                observed_fom_pct,
                min_fom_pct,
            } => write!(
                f,
                "FiRa UWB STS correlation FoM {observed_fom_pct}% < {min_fom_pct}% (relay/ghost-peak rejected)"
            ),
            Self::InvalidUwbTimingTimestamps => {
                f.write_str("non-physical IEEE 802.15.4z DS-TWR picosecond timestamps")
            }
            Self::InvalidIso7816Apdu(msg) => write!(f, "invalid ISO/IEC 7816-4 APDU: {msg}"),
            Self::ApduSecureMessagingMacFailed => {
                f.write_str("ISO/IEC 7816-4 Secure Messaging MAC verification failed (SW=0x6982)")
            }
        }
    }
}

impl Error for LpwanUwbApduError {}

/// Keyed SipHash-like deterministic 32-bit MAC tag for `LoRaWAN` `B0` MIC and `APDU` Secure Messaging.
#[must_use]
pub fn compute_keyed_tag32(secret: &[u8; 16], domain: u64, message: &[u8]) -> [u8; 4] {
    let mut k0 = u64::from_le_bytes([
        secret[0], secret[1], secret[2], secret[3], secret[4], secret[5], secret[6], secret[7],
    ]);
    let mut k1 = u64::from_le_bytes([
        secret[8], secret[9], secret[10], secret[11], secret[12], secret[13], secret[14],
        secret[15],
    ]);
    let mut state = k0 ^ 0x736F_6D65_7073_6575 ^ domain;
    for &b in message {
        k0 = k0.rotate_left(13) ^ u64::from(b);
        k1 = k1.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(k0);
        state = (state ^ k1)
            .rotate_left(17)
            .wrapping_mul(0xBF58_476D_1CE4_E5B9);
    }
    let tag = (state ^ (state >> 32)) as u32;
    tag.to_le_bytes()
}

/// `LoRaWAN TS001` Uplink `MIC` verifier, 32-bit `FCntUp` anti-replay tracker, and `ADR` SF/TxPower optimizer.
#[derive(Debug, Clone)]
pub struct LorawanTs001FrameMicAndAdrEngine {
    nwk_s_int_key: [u8; 16],
    dev_fcnt_up: BTreeMap<u32, u32>,
}

impl LorawanTs001FrameMicAndAdrEngine {
    /// Creates a `LoRaWAN` Network Server engine bound to a 128-bit `SNwkSIntKey` / `NwkSKey`.
    #[must_use]
    pub const fn new(nwk_s_int_key: [u8; 16]) -> Self {
        Self {
            nwk_s_int_key,
            dev_fcnt_up: BTreeMap::new(),
        }
    }

    /// Encodes a `LoRaWAN` Confirmed Data Up `PHYPayload`: `MHDR(1) || DevAddr(4 LE) || FCtrl(1) || FCnt(2 LE) || FPort(1) || FRMPayload || MIC(4)`.
    #[must_use]
    pub fn encode_uplink_frame(
        &self,
        dev_addr: u32,
        fcnt_up: u32,
        fport: u8,
        frm_payload: &[u8],
    ) -> Vec<u8> {
        let mut frame = Vec::with_capacity(9 + frm_payload.len() + 4);
        frame.push(LORAWAN_MHDR_CONFIRMED_DATA_UP);
        frame.extend_from_slice(&dev_addr.to_le_bytes());
        frame.push(0x80); // FCtrl: ADR bit enabled
        frame.extend_from_slice(&(fcnt_up as u16).to_le_bytes());
        frame.push(fport);
        frame.extend_from_slice(frm_payload);
        let domain = (u64::from(dev_addr) << 32) | u64::from(fcnt_up);
        let mic = compute_keyed_tag32(&self.nwk_s_int_key, domain, &frame);
        frame.extend_from_slice(&mic);
        frame
    }

    /// Verifies `LoRaWAN` 4-byte `MIC` and advances monotonic 32-bit `FCntUp` for `DevAddr`.
    pub fn verify_uplink_and_advance_fcnt(
        &mut self,
        wire: &[u8],
        full_fcnt_up: u32,
    ) -> Result<(u32, u8, Vec<u8>), LpwanUwbApduError> {
        if wire.len() < 13 {
            return Err(LpwanUwbApduError::InvalidLorawanFrame(
                "PHYPayload shorter than minimum 13 bytes",
            ));
        }
        let dev_addr = u32::from_le_bytes([wire[1], wire[2], wire[3], wire[4]]);
        if let Some(&last) = self.dev_fcnt_up.get(&dev_addr) {
            if full_fcnt_up <= last {
                return Err(LpwanUwbApduError::LorawanFCntReplay {
                    dev_addr,
                    fcnt_up: full_fcnt_up,
                    last_fcnt: last,
                });
            }
        }
        let body = &wire[..wire.len() - 4];
        let provided_mic = &wire[wire.len() - 4..];
        let domain = (u64::from(dev_addr) << 32) | u64::from(full_fcnt_up);
        let expected_mic = compute_keyed_tag32(&self.nwk_s_int_key, domain, body);
        let mut diff = 0_u8;
        for (a, b) in provided_mic.iter().zip(expected_mic.iter()) {
            diff |= a ^ b;
        }
        if diff != 0 {
            return Err(LpwanUwbApduError::LorawanMicMismatch);
        }
        self.dev_fcnt_up.insert(dev_addr, full_fcnt_up);
        let fport = wire[8];
        let payload = wire[9..wire.len() - 4].to_vec();
        Ok((dev_addr, fport, payload))
    }

    /// Computes `LoRaWAN` Adaptive Data Rate (`ADR`) `LinkADRReq` `(new_sf, new_tx_power_dbm)` from link SNR margin (`centi-dB`).
    #[must_use]
    pub fn recommend_adr_step(
        current_sf: u8,
        current_tx_power_dbm: i8,
        snr_margin_centi_db: i32,
    ) -> (u8, i8) {
        let mut sf = current_sf.clamp(7, 12);
        let mut tx = current_tx_power_dbm.clamp(2, 14);
        let mut steps = snr_margin_centi_db / 300; // 3.00 dB per ADR step
        while steps > 0 && sf > 7 {
            sf -= 1;
            steps -= 1;
        }
        while steps > 0 && tx > 2 {
            tx = (tx - 3).max(2);
            steps -= 1;
        }
        (sf, tx)
    }
}

/// `IEEE 802.15.4z` / `FiRa` Double-Sided Two-Way Ranging (`DS-TWR`) timing inputs in picoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DsTwrPicosecondMeasurement {
    pub round_trip_initiator_ps: u64,
    pub reply_responder_ps: u64,
    pub round_trip_responder_ps: u64,
    pub reply_initiator_ps: u64,
    /// Cryptographic `STS` Channel Impulse Response (`CIR`) main-lobe Figure-of-Merit (`0..=100%`).
    pub sts_fom_pct: u8,
}

/// `IEEE 802.15.4z` / `FiRa Consortium` Secure UWB `STS` Anti-Relay Time-of-Flight Ranging Guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FiraIeee802154zUwbStsRangingGuard {
    min_sts_fom_pct: u8,
    max_unlock_distance_mm: u64,
}

impl FiraIeee802154zUwbStsRangingGuard {
    /// Creates a `FiRa` UWB ranging guard requiring `STS` `FoM >= min_sts_fom_pct` and proximity `<= max_unlock_distance_mm`.
    #[must_use]
    pub const fn new(min_sts_fom_pct: u8, max_unlock_distance_mm: u64) -> Self {
        Self {
            min_sts_fom_pct,
            max_unlock_distance_mm,
        }
    }

    /// Computes asymmetric `DS-TWR` clock-drift-compensated Time-of-Flight (`ToF`) distance in millimeters (`mm`).
    ///
    /// AltDS-TWR formula (IEEE 802.15.4z):
    /// $\hat{T}_{\text{prop}} = \frac{T_{\text{round1}} \cdot T_{\text{round2}} - T_{\text{reply1}} \cdot T_{\text{reply2}}}{T_{\text{round1}} + T_{\text{round2}} + T_{\text{reply1}} + T_{\text{reply2}}}$
    pub fn verify_sts_and_compute_distance_mm(
        &self,
        m: DsTwrPicosecondMeasurement,
    ) -> Result<(u64, bool), LpwanUwbApduError> {
        if m.sts_fom_pct < self.min_sts_fom_pct {
            return Err(LpwanUwbApduError::UwbStsCorrelationTooLow {
                observed_fom_pct: m.sts_fom_pct,
                min_fom_pct: self.min_sts_fom_pct,
            });
        }
        let r1 = u128::from(m.round_trip_initiator_ps);
        let p1 = u128::from(m.reply_responder_ps);
        let r2 = u128::from(m.round_trip_responder_ps);
        let p2 = u128::from(m.reply_initiator_ps);

        let prod_round = r1.saturating_mul(r2);
        let prod_reply = p1.saturating_mul(p2);
        let denom = r1 + r2 + p1 + p2;
        if prod_round < prod_reply || denom == 0 {
            return Err(LpwanUwbApduError::InvalidUwbTimingTimestamps);
        }
        let tof_ps = (prod_round - prod_reply) / denom;
        // distance_mm = tof_ps * 0.299792 mm/ps = (tof_ps * 299_792) / 1_000_000
        let distance_mm = ((tof_ps.saturating_mul(SPEED_OF_LIGHT_NM_PER_PS)) / 1_000_000) as u64;
        let within_zone = distance_mm <= self.max_unlock_distance_mm;
        Ok((distance_mm, within_zone))
    }
}

/// `ISO/IEC 7816-4` / `14443-4` `T=1` Smartcard Secure Messaging (`CLA | 0x0C`) APDU Channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iso7816SmartcardApduSecureChannel {
    sm_mac_key: [u8; 16],
    command_ssc: u64,
}

impl Iso7816SmartcardApduSecureChannel {
    /// Creates an `ISO/IEC 7816-4` Secure Messaging channel initialized with a 128-bit session MAC key.
    #[must_use]
    pub const fn new(sm_mac_key: [u8; 16]) -> Self {
        Self {
            sm_mac_key,
            command_ssc: 0,
        }
    }

    /// Wraps a short `C-APDU` (`CLA | 0x0C`, `INS`, `P1`, `P2`, `Lc = data + 4`, `Data || MAC4`, `Le = 0x00`) advancing `SSC`.
    pub fn wrap_secure_capdu(
        &mut self,
        cla: u8,
        ins: u8,
        p1: u8,
        p2: u8,
        data: &[u8],
    ) -> Result<Vec<u8>, LpwanUwbApduError> {
        if data.len() > 251 {
            return Err(LpwanUwbApduError::InvalidIso7816Apdu(
                "short C-APDU data plus 4-byte SM MAC must fit within 255 bytes",
            ));
        }
        self.command_ssc = self.command_ssc.saturating_add(1);
        let sm_cla = cla | 0x0C;
        let lc = (data.len() + 4) as u8;
        let mut header_and_data = Vec::with_capacity(5 + data.len() + 5);
        header_and_data.push(sm_cla);
        header_and_data.push(ins);
        header_and_data.push(p1);
        header_and_data.push(p2);
        header_and_data.push(lc);
        header_and_data.extend_from_slice(data);
        let mac4 = compute_keyed_tag32(&self.sm_mac_key, self.command_ssc, &header_and_data);
        header_and_data.extend_from_slice(&mac4);
        header_and_data.push(0x00); // Le = 256 max response bytes
        Ok(header_and_data)
    }

    /// Verifies an incoming `ISO/IEC 7816-4` Secure Messaging `C-APDU` and emits `R-APDU` (`Payload || 0x90 0x00`).
    pub fn verify_capdu_and_build_rapdu(
        &mut self,
        capdu: &[u8],
        response_data: &[u8],
    ) -> Result<(u8, Vec<u8>), LpwanUwbApduError> {
        if capdu.len() < 10 {
            return Err(LpwanUwbApduError::InvalidIso7816Apdu(
                "Secure Messaging C-APDU shorter than 10 bytes",
            ));
        }
        if (capdu[0] & 0x0C) != 0x0C {
            return Err(LpwanUwbApduError::InvalidIso7816Apdu(
                "CLA Secure Messaging bits 0x0C not set",
            ));
        }
        let lc = capdu[4] as usize;
        if lc < 4 || capdu.len() != 5 + lc + 1 {
            return Err(LpwanUwbApduError::InvalidIso7816Apdu(
                "C-APDU Lc length mismatch",
            ));
        }
        let next_ssc = self.command_ssc.saturating_add(1);
        let signed_part = &capdu[..5 + lc - 4];
        let provided_mac = &capdu[5 + lc - 4..5 + lc];
        let expected_mac = compute_keyed_tag32(&self.sm_mac_key, next_ssc, signed_part);
        if provided_mac != expected_mac {
            return Err(LpwanUwbApduError::ApduSecureMessagingMacFailed);
        }
        self.command_ssc = next_ssc;
        let mut rapdu = Vec::with_capacity(response_data.len() + 2);
        rapdu.extend_from_slice(response_data);
        rapdu.extend_from_slice(&ISO7816_SW_SUCCESS.to_be_bytes());
        Ok((capdu[1], rapdu))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lorawan_ts001_authenticates_mic_blocks_fcnt_replay_and_optimizes_adr() {
        let key = *b"LORAWAN_NWKSKEY!";
        let mut ns = LorawanTs001FrameMicAndAdrEngine::new(key);
        let frame = ns.encode_uplink_frame(0x2601_1AB4, 1, 10, b"\x01\xF4");
        let (dev, port, pl) = ns
            .verify_uplink_and_advance_fcnt(&frame, 1)
            .expect("valid MIC");
        assert_eq!(dev, 0x2601_1AB4);
        assert_eq!(port, 10);
        assert_eq!(pl, b"\x01\xF4");

        // Replay of FCntUp = 1 rejected
        assert!(matches!(
            ns.verify_uplink_and_advance_fcnt(&frame, 1),
            Err(LpwanUwbApduError::LorawanFCntReplay { .. })
        ));

        // +12.00 dB SNR margin (4 steps): SF10 -> SF7 (3 steps) + TxPower 14 -> 11 dBm (1 step)
        assert_eq!(
            LorawanTs001FrameMicAndAdrEngine::recommend_adr_step(10, 14, 1_200),
            (7, 11)
        );
    }

    #[test]
    fn fira_802154z_uwb_computes_dstwr_tof_mm_and_blocks_low_sts_relay_attack() {
        let guard = FiraIeee802154zUwbStsRangingGuard::new(80, 2_000); // <= 2.0 m unlock zone
                                                                       // True ToF = 5,000 ps (~1.498 m): reply = 400,000 ps, round = 400,000 + 2 * 5,000 = 410,000 ps
        let m = DsTwrPicosecondMeasurement {
            round_trip_initiator_ps: 410_000,
            reply_responder_ps: 400_000,
            round_trip_responder_ps: 410_000,
            reply_initiator_ps: 400_000,
            sts_fom_pct: 94,
        };
        let (dist_mm, unlock_ok) = guard
            .verify_sts_and_compute_distance_mm(m)
            .expect("valid STS");
        assert_eq!(dist_mm, 1_498);
        assert!(unlock_ok);

        // Cicada / Ghost-Peak relay attack degrades STS FoM to 45% < 80% -> rejected!
        let mut attacked = m;
        attacked.sts_fom_pct = 45;
        assert!(matches!(
            guard.verify_sts_and_compute_distance_mm(attacked),
            Err(LpwanUwbApduError::UwbStsCorrelationTooLow { .. })
        ));
    }

    #[test]
    fn iso7816_apdu_secure_channel_authenticates_capdu_and_rejects_tampered_mac() {
        let key = *b"DESFIRE_SM_KEY60";
        let mut terminal = Iso7816SmartcardApduSecureChannel::new(key);
        let mut card = Iso7816SmartcardApduSecureChannel::new(key);

        let capdu = terminal
            .wrap_secure_capdu(0x00, 0xA4, 0x04, 0x00, b"\xA0\x00\x00\x02\x47\x10\x01")
            .expect("wrapped SELECT AID");
        let (ins, rapdu) = card
            .verify_capdu_and_build_rapdu(&capdu, b"\x6F\x04\x84\x02\x01\x01")
            .expect("verified C-APDU");
        assert_eq!(ins, 0xA4);
        assert!(rapdu.ends_with(&[0x90, 0x00]));

        let mut forged = terminal
            .wrap_secure_capdu(0x00, 0xB0, 0x00, 0x00, b"\x01\x02")
            .expect("wrapped READ BINARY");
        let last_mac_byte = forged.len() - 2;
        forged[last_mac_byte] ^= 0xFF;
        assert_eq!(
            card.verify_capdu_and_build_rapdu(&forged, b""),
            Err(LpwanUwbApduError::ApduSecureMessagingMacFailed)
        );
    }
}
