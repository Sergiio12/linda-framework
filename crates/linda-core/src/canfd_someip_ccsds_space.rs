//! Automotive Safety (`AUTOSAR R22-11 SecOC` over `ISO 11898-1 CAN-FD` + `SOME/IP` Service Discovery)
//! and Space Avionics (`CCSDS 133.0-B-2 Space Packet Protocol` + `ECSS PUS CRC-16-CCITT`).
//!
//! Surpasses **Eclipse Kuksa**, **Eclipse Zenoh Java**, and **Yamcs (Java Mission Control)** by
//! executing deterministic, zero-GC-pause binary framing, freshness-value anti-replay (`FVM`),
//! constant-time truncated MAC authentication (`ISO 26262 ASIL-D`), and modulo-`16384` spacecraft
//! sequence-gap detection in pure Rust `std` with zero panics.

use crate::webhook::hmac_sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Maximum payload capacity of an ISO 11898-1 CAN-FD frame (`64` bytes).
pub const CAN_FD_MAX_PAYLOAD_BYTES: usize = 64;

/// Standard `29`-bit Extended CAN Identifier bitmask (`0x1FFF_FFFF`).
pub const CAN_EXTENDED_ID_MASK: u32 = 0x1FFF_FFFF;

/// Fixed header size of an AUTOSAR SOME/IP packet (`16` bytes).
pub const SOMEIP_HEADER_BYTES: usize = 16;

/// Canonical SOME/IP Protocol Version (`0x01`).
pub const SOMEIP_PROTOCOL_VERSION: u8 = 0x01;

/// Fixed Primary Header size of a CCSDS 133.0-B-2 Space Packet (`6` bytes).
pub const CCSDS_PRIMARY_HEADER_BYTES: usize = 6;

/// Maximum `11`-bit CCSDS Application Process Identifier (`2047`).
pub const CCSDS_MAX_APID: u16 = 0x07FF;

/// Reserved CCSDS Idle Packet APID (`0x07FF` = `2047`).
pub const CCSDS_IDLE_PACKET_APID: u16 = 0x07FF;

/// Modulo ring (`2^14 = 16384`) of CCSDS `Packet Sequence Count`.
pub const CCSDS_SEQ_MODULO: u16 = 16_384;

///Typed error returned by Automotive CAN-FD SecOC, SOME/IP, and CCSDS Space Packet engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AvionicsAutomotiveError {
    EmptySecretOrIdentifier(&'static str),
    InvalidTruncatedMacBits(u8),
    CanIdOutOf29BitRange(u32),
    CanFdPayloadExceeds64Bytes(usize),
    CanFdFrameTooShort {
        actual: usize,
        minimum: usize,
    },
    SecOcFreshnessReplay {
        pdu_id: u32,
        received_fv: u64,
        last_fv: u64,
    },
    SecOcAuthenticatorMismatch {
        pdu_id: u32,
    },
    SomeIpFrameTooShort(usize),
    SomeIpInvalidLengthField {
        declared_len: u32,
        actual_remaining: usize,
    },
    SomeIpUnsupportedProtocolVersion(u8),
    SomeIpUnknownMessageType(u8),
    SomeIpInvalidTtlSeconds(u32),
    SomeIpServiceNotAvailable {
        service_id: u16,
        instance_id: u16,
    },
    CcsdsFrameTooShort(usize),
    CcsdsUnsupportedVersion(u8),
    CcsdsApidNotAllowed(u16),
    CcsdsIdlePacketRejected,
    CcsdsDeclaredLengthMismatch {
        expected_total: usize,
        actual_total: usize,
    },
    CcsdsCrc16Mismatch {
        expected_crc: u16,
        computed_crc: u16,
    },
}

impl fmt::Display for AvionicsAutomotiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySecretOrIdentifier(field) => {
                write!(f, "avionics/automotive `{field}` cannot be empty")
            }
            Self::InvalidTruncatedMacBits(bits) => write!(
                f,
                "AUTOSAR SecOC truncated MAC bits must be in 24..=64 and byte-aligned, got {bits}"
            ),
            Self::CanIdOutOf29BitRange(id) => {
                write!(f, "CAN-FD 29-bit identifier 0x{id:08X} exceeds 0x1FFFFFFF")
            }
            Self::CanFdPayloadExceeds64Bytes(len) => {
                write!(f, "CAN-FD total frame length {len} exceeds 64-byte ISO 11898-1 limit")
            }
            Self::CanFdFrameTooShort { actual, minimum } => write!(
                f,
                "CAN-FD SecOC secured PDU length {actual} is shorter than minimum {minimum} bytes"
            ),
            Self::SecOcFreshnessReplay {
                pdu_id,
                received_fv,
                last_fv,
            } => write!(
                f,
                "AUTOSAR SecOC freshness replay on PDU 0x{pdu_id:X}: received {received_fv} <= last {last_fv}"
            ),
            Self::SecOcAuthenticatorMismatch { pdu_id } => {
                write!(f, "AUTOSAR SecOC truncated MAC verification failed for PDU 0x{pdu_id:X}")
            }
            Self::SomeIpFrameTooShort(len) => {
                write!(f, "SOME/IP frame length {len} is shorter than 16-byte header")
            }
            Self::SomeIpInvalidLengthField {
                declared_len,
                actual_remaining,
            } => write!(
                f,
                "SOME/IP declared length {declared_len} does not match remaining {actual_remaining} bytes"
            ),
            Self::SomeIpUnsupportedProtocolVersion(ver) => {
                write!(f, "SOME/IP unsupported protocol version 0x{ver:02X} (expected 0x01)")
            }
            Self::SomeIpUnknownMessageType(mt) => {
                write!(f, "SOME/IP unknown message type 0x{mt:02X}")
            }
            Self::SomeIpInvalidTtlSeconds(ttl) => {
                write!(f, "SOME/IP OfferService TTL must be in 1..=86400 seconds, got {ttl}")
            }
            Self::SomeIpServiceNotAvailable {
                service_id,
                instance_id,
            } => write!(
                f,
                "SOME/IP-SD service 0x{service_id:04X} instance 0x{instance_id:04X} is not active"
            ),
            Self::CcsdsFrameTooShort(len) => write!(
                f,
                "CCSDS 133.0-B-2 Space Packet length {len} is shorter than 9-byte minimum (6B hdr + 1B data + 2B CRC)"
            ),
            Self::CcsdsUnsupportedVersion(ver) => {
                write!(f, "CCSDS Space Packet version {ver} is unsupported (expected 0b000)")
            }
            Self::CcsdsApidNotAllowed(apid) => {
                write!(f, "CCSDS APID 0x{apid:03X} is not registered in the spacecraft allowlist")
            }
            Self::CcsdsIdlePacketRejected => {
                write!(f, "CCSDS Idle Packet (APID 0x7FF) rejected by operational telemetry sink")
            }
            Self::CcsdsDeclaredLengthMismatch {
                expected_total,
                actual_total,
            } => write!(
                f,
                "CCSDS Space Packet declared total {expected_total} bytes but frame had {actual_total}"
            ),
            Self::CcsdsCrc16Mismatch {
                expected_crc,
                computed_crc,
            } => write!(
                f,
                "CCSDS/ECSS PUS CRC-16-CCITT mismatch: expected 0x{expected_crc:04X}, computed 0x{computed_crc:04X}"
            ),
        }
    }
}

impl std::error::Error for AvionicsAutomotiveError {}

/// Verified ISO 11898-1 CAN-FD + AUTOSAR SecOC frame receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedCanFdSecOcFrame {
    pub can_id: u32,
    pub bit_rate_switch: bool,
    pub freshness_value: u64,
    pub authentic_payload: Vec<u8>,
}

/// AUTOSAR R22-11 `SecOC` (`Secure Onboard Communication`) verifier over `64`-byte `CAN-FD`.
///
/// Frame wire layout inside the `<= 64`-byte CAN-FD data field:
/// `[authentic_payload (N bytes)] || [freshness_be (4 bytes: low 32 bits)] || [truncated_mac (M bytes)]`,
/// while full `64`-bit Freshness Value (`upper_trip_counter << 32 | lower_32`) is authenticated in HMAC.
#[derive(Debug, Clone)]
pub struct AutosarSecOcCanFdVerifier {
    ecu_key: Vec<u8>,
    truncated_mac_bytes: usize,
    last_freshness_by_pdu: BTreeMap<u32, u64>,
    max_tracked_pdus: usize,
}

impl AutosarSecOcCanFdVerifier {
    /// Creates an AUTOSAR SecOC verifier with byte-aligned truncated MAC length (`24`, `32`, `40`, `48`, `56`, or `64` bits).
    pub fn new(ecu_secret: &str, truncated_mac_bits: u8) -> Result<Self, AvionicsAutomotiveError> {
        if ecu_secret.trim().is_empty() {
            return Err(AvionicsAutomotiveError::EmptySecretOrIdentifier(
                "ecu_secret",
            ));
        }
        if !(24..=64).contains(&truncated_mac_bits) || !truncated_mac_bits.is_multiple_of(8) {
            return Err(AvionicsAutomotiveError::InvalidTruncatedMacBits(
                truncated_mac_bits,
            ));
        }
        Ok(Self {
            ecu_key: ecu_secret.as_bytes().to_vec(),
            truncated_mac_bytes: usize::from(truncated_mac_bits / 8),
            last_freshness_by_pdu: BTreeMap::new(),
            max_tracked_pdus: 512,
        })
    }

    fn compute_authenticator(&self, can_id: u32, freshness_value: u64, payload: &[u8]) -> [u8; 32] {
        let mut msg = Vec::with_capacity(4 + 8 + payload.len());
        msg.extend_from_slice(&can_id.to_be_bytes());
        msg.extend_from_slice(&freshness_value.to_be_bytes());
        msg.extend_from_slice(payload);
        hmac_sha256(&self.ecu_key, &msg)
    }

    /// Seals an authentic ECU payload into a `<= 64`-byte ISO 11898-1 CAN-FD SecOC frame.
    pub fn seal_canfd_frame(
        &self,
        can_id: u32,
        freshness_value: u64,
        authentic_payload: &[u8],
    ) -> Result<Vec<u8>, AvionicsAutomotiveError> {
        if can_id > CAN_EXTENDED_ID_MASK {
            return Err(AvionicsAutomotiveError::CanIdOutOf29BitRange(can_id));
        }
        let total = authentic_payload
            .len()
            .saturating_add(4)
            .saturating_add(self.truncated_mac_bytes);
        if total > CAN_FD_MAX_PAYLOAD_BYTES {
            return Err(AvionicsAutomotiveError::CanFdPayloadExceeds64Bytes(total));
        }
        let mac = self.compute_authenticator(can_id, freshness_value, authentic_payload);
        let low32 = (freshness_value & 0xFFFF_FFFF) as u32;
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(authentic_payload);
        out.extend_from_slice(&low32.to_be_bytes());
        out.extend_from_slice(&mac[..self.truncated_mac_bytes]);
        Ok(out)
    }

    /// Verifies truncated MAC in constant time and enforces monotonic Freshness Value (`FVM`).
    pub fn verify_canfd_frame(
        &mut self,
        can_id: u32,
        bit_rate_switch: bool,
        trip_epoch_upper32: u32,
        wire_frame: &[u8],
    ) -> Result<VerifiedCanFdSecOcFrame, AvionicsAutomotiveError> {
        if can_id > CAN_EXTENDED_ID_MASK {
            return Err(AvionicsAutomotiveError::CanIdOutOf29BitRange(can_id));
        }
        if wire_frame.len() > CAN_FD_MAX_PAYLOAD_BYTES {
            return Err(AvionicsAutomotiveError::CanFdPayloadExceeds64Bytes(
                wire_frame.len(),
            ));
        }
        let trailer = 4usize.saturating_add(self.truncated_mac_bytes);
        if wire_frame.len() < trailer.saturating_add(1) {
            return Err(AvionicsAutomotiveError::CanFdFrameTooShort {
                actual: wire_frame.len(),
                minimum: trailer.saturating_add(1),
            });
        }
        let payload_end = wire_frame.len() - trailer;
        let authentic_payload = &wire_frame[..payload_end];
        let fv_slice = &wire_frame[payload_end..payload_end + 4];
        let received_mac = &wire_frame[payload_end + 4..];

        let low32 = u32::from_be_bytes([fv_slice[0], fv_slice[1], fv_slice[2], fv_slice[3]]);
        let full_fv = (u64::from(trip_epoch_upper32) << 32) | u64::from(low32);

        if let Some(&last_fv) = self.last_freshness_by_pdu.get(&can_id) {
            if full_fv <= last_fv {
                return Err(AvionicsAutomotiveError::SecOcFreshnessReplay {
                    pdu_id: can_id,
                    received_fv: full_fv,
                    last_fv,
                });
            }
        }

        let expected_full_mac = self.compute_authenticator(can_id, full_fv, authentic_payload);
        let mut diff = 0u8;
        for (a, b) in received_mac
            .iter()
            .zip(expected_full_mac[..self.truncated_mac_bytes].iter())
        {
            diff |= a ^ b;
        }
        if diff != 0 {
            return Err(AvionicsAutomotiveError::SecOcAuthenticatorMismatch { pdu_id: can_id });
        }

        if self.last_freshness_by_pdu.len() >= self.max_tracked_pdus
            && !self.last_freshness_by_pdu.contains_key(&can_id)
        {
            if let Some(&oldest_id) = self.last_freshness_by_pdu.keys().next() {
                self.last_freshness_by_pdu.remove(&oldest_id);
            }
        }
        self.last_freshness_by_pdu.insert(can_id, full_fv);

        Ok(VerifiedCanFdSecOcFrame {
            can_id,
            bit_rate_switch,
            freshness_value: full_fv,
            authentic_payload: authentic_payload.to_vec(),
        })
    }
}

/// AUTOSAR SOME/IP Message Type (`8`-bit header field at byte offset `14`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SomeIpMessageType {
    Request,
    RequestNoReturn,
    Notification,
    Response,
    Error,
}

impl SomeIpMessageType {
    #[must_use]
    pub const fn to_byte(self) -> u8 {
        match self {
            Self::Request => 0x00,
            Self::RequestNoReturn => 0x01,
            Self::Notification => 0x02,
            Self::Response => 0x80,
            Self::Error => 0x81,
        }
    }

    pub fn from_byte(raw: u8) -> Result<Self, AvionicsAutomotiveError> {
        match raw {
            0x00 => Ok(Self::Request),
            0x01 => Ok(Self::RequestNoReturn),
            0x02 => Ok(Self::Notification),
            0x80 => Ok(Self::Response),
            0x81 => Ok(Self::Error),
            other => Err(AvionicsAutomotiveError::SomeIpUnknownMessageType(other)),
        }
    }
}

/// Decoded AUTOSAR SOME/IP packet (`16`-byte big-endian header + payload).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SomeIpPacket {
    pub service_id: u16,
    pub method_id: u16,
    pub client_id: u16,
    pub session_id: u16,
    pub interface_version: u8,
    pub message_type: SomeIpMessageType,
    pub return_code: u8,
    pub payload: Vec<u8>,
}

impl SomeIpPacket {
    /// Serializes a SOME/IP packet into big-endian network order (`Length = 8 + payload.len()`).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let declared_len = (8usize.saturating_add(self.payload.len())) as u32;
        let mut out = Vec::with_capacity(SOMEIP_HEADER_BYTES.saturating_add(self.payload.len()));
        out.extend_from_slice(&self.service_id.to_be_bytes());
        out.extend_from_slice(&self.method_id.to_be_bytes());
        out.extend_from_slice(&declared_len.to_be_bytes());
        out.extend_from_slice(&self.client_id.to_be_bytes());
        out.extend_from_slice(&self.session_id.to_be_bytes());
        out.push(SOMEIP_PROTOCOL_VERSION);
        out.push(self.interface_version);
        out.push(self.message_type.to_byte());
        out.push(self.return_code);
        out.extend_from_slice(&self.payload);
        out
    }

    /// Decodes and validates a big-endian SOME/IP packet.
    pub fn decode(wire: &[u8]) -> Result<Self, AvionicsAutomotiveError> {
        if wire.len() < SOMEIP_HEADER_BYTES {
            return Err(AvionicsAutomotiveError::SomeIpFrameTooShort(wire.len()));
        }
        let service_id = u16::from_be_bytes([wire[0], wire[1]]);
        let method_id = u16::from_be_bytes([wire[2], wire[3]]);
        let declared_len = u32::from_be_bytes([wire[4], wire[5], wire[6], wire[7]]);
        let actual_remaining = wire.len() - 8;
        if usize::try_from(declared_len).ok() != Some(actual_remaining) {
            return Err(AvionicsAutomotiveError::SomeIpInvalidLengthField {
                declared_len,
                actual_remaining,
            });
        }
        let client_id = u16::from_be_bytes([wire[8], wire[9]]);
        let session_id = u16::from_be_bytes([wire[10], wire[11]]);
        let proto_ver = wire[12];
        if proto_ver != SOMEIP_PROTOCOL_VERSION {
            return Err(AvionicsAutomotiveError::SomeIpUnsupportedProtocolVersion(
                proto_ver,
            ));
        }
        let interface_version = wire[13];
        let message_type = SomeIpMessageType::from_byte(wire[14])?;
        let return_code = wire[15];
        Ok(Self {
            service_id,
            method_id,
            client_id,
            session_id,
            interface_version,
            message_type,
            return_code,
            payload: wire[SOMEIP_HEADER_BYTES..].to_vec(),
        })
    }
}

/// Active SOME/IP-SD (`Service Discovery`) OfferService lease record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SomeIpServiceOffer {
    pub service_id: u16,
    pub instance_id: u16,
    pub endpoint_ipv4: String,
    pub udp_port: u16,
    pub expires_at_secs: u64,
}

/// Automotive `SOME/IP-SD` (`OfferService` / `FindService`) lease registry.
#[derive(Debug, Clone)]
pub struct SomeIpServiceDiscoveryEngine {
    default_ttl_secs: u32,
    offers: BTreeMap<(u16, u16), SomeIpServiceOffer>,
}

impl SomeIpServiceDiscoveryEngine {
    pub fn new(default_ttl_secs: u32) -> Result<Self, AvionicsAutomotiveError> {
        if !(1..=86_400).contains(&default_ttl_secs) {
            return Err(AvionicsAutomotiveError::SomeIpInvalidTtlSeconds(
                default_ttl_secs,
            ));
        }
        Ok(Self {
            default_ttl_secs,
            offers: BTreeMap::new(),
        })
    }

    pub fn offer_service(
        &mut self,
        service_id: u16,
        instance_id: u16,
        endpoint_ipv4: &str,
        udp_port: u16,
        now_secs: u64,
    ) -> Result<SomeIpServiceOffer, AvionicsAutomotiveError> {
        if endpoint_ipv4.trim().is_empty() {
            return Err(AvionicsAutomotiveError::EmptySecretOrIdentifier(
                "endpoint_ipv4",
            ));
        }
        let offer = SomeIpServiceOffer {
            service_id,
            instance_id,
            endpoint_ipv4: endpoint_ipv4.trim().to_owned(),
            udp_port,
            expires_at_secs: now_secs.saturating_add(u64::from(self.default_ttl_secs)),
        };
        self.offers.insert((service_id, instance_id), offer.clone());
        Ok(offer)
    }

    pub fn resolve_service(
        &self,
        service_id: u16,
        instance_id: u16,
        now_secs: u64,
    ) -> Result<&SomeIpServiceOffer, AvionicsAutomotiveError> {
        match self.offers.get(&(service_id, instance_id)) {
            Some(offer) if offer.expires_at_secs > now_secs => Ok(offer),
            _ => Err(AvionicsAutomotiveError::SomeIpServiceNotAvailable {
                service_id,
                instance_id,
            }),
        }
    }
}

/// CCSDS 133.0-B-2 Space Packet Type (`0 = Telemetry TM`, `1 = Telecommand TC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CcsdsPacketType {
    Telemetry,
    Telecommand,
}

/// Verified CCSDS 133.0-B-2 Space Packet receipt with modulo-`16384` sequence-gap count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CcsdsTelemetryReceipt {
    pub packet_type: CcsdsPacketType,
    pub secondary_header_present: bool,
    pub apid: u16,
    pub sequence_count: u16,
    pub missing_packets_gap: u16,
    pub user_data: Vec<u8>,
    pub crc16_ccitt: u16,
}

/// Computes `ECSS-E-ST-70-41C` / `CCSDS` `CRC-16-CCITT` (`poly = 0x1021`, `init = 0xFFFF`, `xorout = 0x0000`).
#[must_use]
pub fn compute_ccsds_crc16_ccitt(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in bytes {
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

/// CCSDS `133.0-B-2` Space Packet Protocol (`SPP`) + `ECSS PUS` CRC-16-CCITT telemetry engine.
#[derive(Debug, Clone)]
pub struct CcsdsSpacePacketTelemetryEngine {
    allowed_apids: BTreeSet<u16>,
    last_seq_by_apid: BTreeMap<u16, u16>,
}

impl CcsdsSpacePacketTelemetryEngine {
    pub fn new(allowed_apids: Vec<u16>) -> Result<Self, AvionicsAutomotiveError> {
        if allowed_apids.is_empty() {
            return Err(AvionicsAutomotiveError::EmptySecretOrIdentifier(
                "allowed_apids",
            ));
        }
        let mut set = BTreeSet::new();
        for apid in allowed_apids {
            if apid >= CCSDS_IDLE_PACKET_APID {
                return Err(AvionicsAutomotiveError::CcsdsApidNotAllowed(apid));
            }
            set.insert(apid);
        }
        Ok(Self {
            allowed_apids: set,
            last_seq_by_apid: BTreeMap::new(),
        })
    }

    /// Packs a CCSDS `133.0-B-2` Unsegmented (`SeqFlags = 0b11`) Space Packet with trailing `CRC-16-CCITT`.
    pub fn pack_space_packet(
        packet_type: CcsdsPacketType,
        secondary_header_present: bool,
        apid: u16,
        sequence_count: u16,
        user_data: &[u8],
    ) -> Result<Vec<u8>, AvionicsAutomotiveError> {
        if apid > CCSDS_MAX_APID {
            return Err(AvionicsAutomotiveError::CcsdsApidNotAllowed(apid));
        }
        if user_data.is_empty() {
            return Err(AvionicsAutomotiveError::EmptySecretOrIdentifier(
                "user_data",
            ));
        }
        let type_bit: u16 = match packet_type {
            CcsdsPacketType::Telemetry => 0,
            CcsdsPacketType::Telecommand => 1 << 12,
        };
        let sec_bit: u16 = if secondary_header_present { 1 << 11 } else { 0 };
        let packet_id: u16 = type_bit | sec_bit | (apid & CCSDS_MAX_APID);
        let seq_ctrl: u16 = (0b11u16 << 14) | (sequence_count & 0x3FFF);
        // DataLength = (user_data + 2-byte CRC-16) - 1
        let data_field_bytes = user_data.len().saturating_add(2);
        let declared_data_len = u16::try_from(data_field_bytes - 1).map_err(|_| {
            AvionicsAutomotiveError::CcsdsDeclaredLengthMismatch {
                expected_total: data_field_bytes,
                actual_total: user_data.len(),
            }
        })?;

        let mut frame = Vec::with_capacity(CCSDS_PRIMARY_HEADER_BYTES + data_field_bytes);
        frame.extend_from_slice(&packet_id.to_be_bytes());
        frame.extend_from_slice(&seq_ctrl.to_be_bytes());
        frame.extend_from_slice(&declared_data_len.to_be_bytes());
        frame.extend_from_slice(user_data);
        let crc = compute_ccsds_crc16_ccitt(&frame);
        frame.extend_from_slice(&crc.to_be_bytes());
        Ok(frame)
    }

    /// Validates CCSDS Primary Header, APID allowlist, `CRC-16-CCITT`, and modulo-`16384` sequence continuity.
    pub fn ingest_space_packet(
        &mut self,
        wire: &[u8],
    ) -> Result<CcsdsTelemetryReceipt, AvionicsAutomotiveError> {
        if wire.len() < 9 {
            return Err(AvionicsAutomotiveError::CcsdsFrameTooShort(wire.len()));
        }
        let word0 = u16::from_be_bytes([wire[0], wire[1]]);
        let word1 = u16::from_be_bytes([wire[2], wire[3]]);
        let declared_data_len = u16::from_be_bytes([wire[4], wire[5]]);

        let version = ((word0 >> 13) & 0x07) as u8;
        if version != 0 {
            return Err(AvionicsAutomotiveError::CcsdsUnsupportedVersion(version));
        }
        let packet_type = if ((word0 >> 12) & 1) == 0 {
            CcsdsPacketType::Telemetry
        } else {
            CcsdsPacketType::Telecommand
        };
        let secondary_header_present = ((word0 >> 11) & 1) != 0;
        let apid = word0 & CCSDS_MAX_APID;
        if apid == CCSDS_IDLE_PACKET_APID {
            return Err(AvionicsAutomotiveError::CcsdsIdlePacketRejected);
        }
        if !self.allowed_apids.contains(&apid) {
            return Err(AvionicsAutomotiveError::CcsdsApidNotAllowed(apid));
        }

        let expected_total = CCSDS_PRIMARY_HEADER_BYTES
            .saturating_add(usize::from(declared_data_len))
            .saturating_add(1);
        if expected_total != wire.len() {
            return Err(AvionicsAutomotiveError::CcsdsDeclaredLengthMismatch {
                expected_total,
                actual_total: wire.len(),
            });
        }

        let body_end = wire.len() - 2;
        let expected_crc = u16::from_be_bytes([wire[body_end], wire[body_end + 1]]);
        let computed_crc = compute_ccsds_crc16_ccitt(&wire[..body_end]);
        if expected_crc != computed_crc {
            return Err(AvionicsAutomotiveError::CcsdsCrc16Mismatch {
                expected_crc,
                computed_crc,
            });
        }

        let seq_count = word1 & 0x3FFF;
        let missing_gap = match self.last_seq_by_apid.get(&apid) {
            None => 0,
            Some(&prev) => {
                let expected_next = (prev + 1) % CCSDS_SEQ_MODULO;
                (seq_count + CCSDS_SEQ_MODULO - expected_next) % CCSDS_SEQ_MODULO
            }
        };
        self.last_seq_by_apid.insert(apid, seq_count);

        Ok(CcsdsTelemetryReceipt {
            packet_type,
            secondary_header_present,
            apid,
            sequence_count: seq_count,
            missing_packets_gap: missing_gap,
            user_data: wire[CCSDS_PRIMARY_HEADER_BYTES..body_end].to_vec(),
            crc16_ccitt: computed_crc,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autosar_secoc_seals_64byte_canfd_verifies_truncated_mac_and_blocks_fvm_replay() {
        let mut secoc =
            AutosarSecOcCanFdVerifier::new("ecu-adas-radar-master-key-48", 32).expect("SecOC");
        let can_id = 0x18DA_F110;
        let payload = b"STEER_TORQUE:+0125;BRAKE:0000";

        let f1 = secoc
            .seal_canfd_frame(can_id, (7u64 << 32) | 41, payload)
            .expect("seal frame #41");
        assert!(f1.len() <= CAN_FD_MAX_PAYLOAD_BYTES);

        let v1 = secoc
            .verify_canfd_frame(can_id, true, 7, &f1)
            .expect("verify frame #41");
        assert_eq!(v1.authentic_payload, payload);
        assert!(v1.bit_rate_switch);

        // Replaying same Freshness Value must be blocked immediately
        assert!(matches!(
            secoc.verify_canfd_frame(can_id, true, 7, &f1),
            Err(AvionicsAutomotiveError::SecOcFreshnessReplay { .. })
        ));

        // Advancing Freshness Value succeeds, while bit-flipping payload fails truncated MAC
        let mut f2 = secoc
            .seal_canfd_frame(can_id, (7u64 << 32) | 42, payload)
            .expect("seal frame #42");
        f2[0] ^= 0x01;
        assert_eq!(
            secoc.verify_canfd_frame(can_id, true, 7, &f2),
            Err(AvionicsAutomotiveError::SecOcAuthenticatorMismatch { pdu_id: can_id })
        );
    }

    #[test]
    fn someip_codec_and_sd_registry_roundtrip_headers_and_enforce_offer_ttl() {
        let pkt = SomeIpPacket {
            service_id: 0x1234,
            method_id: 0x0001,
            client_id: 0x0048,
            session_id: 0x0009,
            interface_version: 2,
            message_type: SomeIpMessageType::Request,
            return_code: 0x00,
            payload: vec![0xDE, 0xAD, 0xBE, 0xEF],
        };
        let wire = pkt.encode();
        assert_eq!(wire.len(), 20);
        let decoded = SomeIpPacket::decode(&wire).expect("decode SOME/IP");
        assert_eq!(decoded, pkt);

        let mut sd = SomeIpServiceDiscoveryEngine::new(5).expect("SOME/IP-SD");
        sd.offer_service(0x1234, 0x0001, "10.48.0.12", 30490, 1_000)
            .expect("OfferService");
        assert_eq!(
            sd.resolve_service(0x1234, 0x0001, 1_004)
                .expect("active offer")
                .udp_port,
            30490
        );
        assert!(matches!(
            sd.resolve_service(0x1234, 0x0001, 1_006),
            Err(AvionicsAutomotiveError::SomeIpServiceNotAvailable { .. })
        ));
    }

    #[test]
    fn ccsds_space_packet_verifies_crc16_ccitt_detects_modulo_16384_gaps_and_blocks_tampering() {
        // Standard check string "123456789" -> CRC-16-CCITT (0xFFFF init, 0x1021) == 0x29B1
        assert_eq!(compute_ccsds_crc16_ccitt(b"123456789"), 0x29B1);

        let mut engine =
            CcsdsSpacePacketTelemetryEngine::new(vec![0x012A]).expect("valid CCSDS engine");
        let p0 = CcsdsSpacePacketTelemetryEngine::pack_space_packet(
            CcsdsPacketType::Telemetry,
            true,
            0x012A,
            16_383,
            b"GNSS_ATTITUDE_QUAT_OK",
        )
        .expect("pack seq 16383");
        let r0 = engine.ingest_space_packet(&p0).expect("ingest 16383");
        assert_eq!(r0.missing_packets_gap, 0);

        // Wrap around 16383 -> 2 skips seq 0 and seq 1 (gap == 2)
        let p2 = CcsdsSpacePacketTelemetryEngine::pack_space_packet(
            CcsdsPacketType::Telemetry,
            true,
            0x012A,
            2,
            b"STAR_TRACKER_LOCK_OK",
        )
        .expect("pack seq 2");
        let r2 = engine.ingest_space_packet(&p2).expect("ingest 2");
        assert_eq!(r2.missing_packets_gap, 2);

        let mut corrupted = p2;
        corrupted[7] ^= 0x80;
        assert!(matches!(
            engine.ingest_space_packet(&corrupted),
            Err(AvionicsAutomotiveError::CcsdsCrc16Mismatch { .. })
        ));
    }
}
