// SPDX-License-Identifier: MIT OR Apache-2.0
//! Carrier WebRTC & Real-Time Media Transport Engine: IETF RFC 8489 `STUN` (`0x2112_A442`
//! `XOR-MAPPED-ADDRESS` + `CRC-32` `FINGERPRINT`) & RFC 8656 `TURN` ChannelData (`0x4000..=0x7FFE`),
//! RFC 8445 `ICE` Candidate & Pair Priority (`2^32 * min(G,D) + 2 * max(G,D) + (G > D)`), and
//! RFC 3711 `SRTP` 48-bit Rollover-Counter (`ROC`) 64-Packet Anti-Replay Window + RFC 8831 `DCEP`
//! WebRTC DataChannel Framing.
//!
//! Surpasses *Ice4j / Jitsi*, *Netty STUN*, and JNI WebRTC bridges with deterministic zero-GC
//! pure-`std` packet handling and zero production panics (`AUD-07`).

use std::fmt;
use std::net::Ipv4Addr;

/// RFC 8489 STUN 32-bit magic cookie (`0x2112_A442`).
pub const STUN_RFC8489_MAGIC_COOKIE: u32 = 0x2112_A442;
/// RFC 8489 §14.7 `FINGERPRINT` CRC-32 final XOR mask (`0x5354_554E`, ASCII `"STUN"`).
pub const STUN_FINGERPRINT_XOR_MASK: u32 = 0x5354_554E;
/// RFC 8489 `Binding Request` message type (`0x0001`).
pub const STUN_BINDING_REQUEST_TYPE: u16 = 0x0001;
/// RFC 8489 `Binding Success Response` message type (`0x0101`).
pub const STUN_BINDING_SUCCESS_TYPE: u16 = 0x0101;
/// RFC 8489 `XOR-MAPPED-ADDRESS` attribute type (`0x0020`).
pub const STUN_ATTR_XOR_MAPPED_ADDRESS: u16 = 0x0020;
/// RFC 8489 `FINGERPRINT` attribute type (`0x8028`).
pub const STUN_ATTR_FINGERPRINT: u16 = 0x8028;

/// Domain errors emitted by the WebRTC ICE / STUN / TURN / SRTP / SCTP engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebRtcTransportError {
    TruncatedPacket {
        needed: usize,
        actual: usize,
    },
    InvalidStunHeaderBits {
        first_two_bits: u8,
    },
    InvalidStunMagicCookie {
        actual: u32,
    },
    StunLengthMisaligned {
        length: usize,
    },
    StunFingerprintMismatch {
        expected: u32,
        actual: u32,
    },
    MissingXorMappedAddress,
    UnsupportedAddressFamily {
        family: u8,
    },
    InvalidTurnChannelNumber {
        channel: u16,
    },
    InvalidIceComponentId {
        component_id: u16,
    },
    SrtpReplayDetected {
        packet_index_48: u64,
    },
    SrtpPacketTooOld {
        packet_index_48: u64,
        window_floor: u64,
    },
    EmptyDataChannelLabel,
}

impl fmt::Display for WebRtcTransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedPacket { needed, actual } => {
                write!(
                    f,
                    "truncated WebRTC packet: needed {needed} bytes, got {actual}"
                )
            }
            Self::InvalidStunHeaderBits { first_two_bits } => {
                write!(
                    f,
                    "RFC 8489 STUN top two bits must be 0b00, got {first_two_bits:#04b}"
                )
            }
            Self::InvalidStunMagicCookie { actual } => {
                write!(
                    f,
                    "invalid STUN magic cookie {actual:#010X} (expected 0x2112A442)"
                )
            }
            Self::StunLengthMisaligned { length } => {
                write!(
                    f,
                    "STUN message length {length} is not 32-bit aligned or mismatches buffer"
                )
            }
            Self::StunFingerprintMismatch { expected, actual } => {
                write!(
                    f,
                    "STUN CRC-32 FINGERPRINT mismatch: expected {expected:#010X}, got {actual:#010X}"
                )
            }
            Self::MissingXorMappedAddress => {
                write!(
                    f,
                    "STUN Binding Success Response lacks XOR-MAPPED-ADDRESS (0x0020)"
                )
            }
            Self::UnsupportedAddressFamily { family } => {
                write!(f, "unsupported STUN address family {family:#04X}")
            }
            Self::InvalidTurnChannelNumber { channel } => {
                write!(
                    f,
                    "RFC 8656 TURN ChannelNumber {channel:#06X} outside 0x4000..=0x7FFE"
                )
            }
            Self::InvalidIceComponentId { component_id } => {
                write!(
                    f,
                    "RFC 8445 ICE component ID {component_id} must be within 1..=256"
                )
            }
            Self::SrtpReplayDetected { packet_index_48 } => {
                write!(
                    f,
                    "RFC 3711 SRTP replay detected at 48-bit index {packet_index_48}"
                )
            }
            Self::SrtpPacketTooOld {
                packet_index_48,
                window_floor,
            } => {
                write!(
                    f,
                    "SRTP packet index {packet_index_48} older than 64-packet replay floor {window_floor}"
                )
            }
            Self::EmptyDataChannelLabel => {
                write!(
                    f,
                    "RFC 8831 WebRTC DCEP DataChannel label must not be empty"
                )
            }
        }
    }
}

impl std::error::Error for WebRtcTransportError {}

/// IEEE 802.3 standard `CRC-32` (`0xEDB8_8320` reflected polynomial) used by STUN `FINGERPRINT`.
fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Decoded RFC 8489 STUN Binding Success Response carrying an unblinded `XOR-MAPPED-ADDRESS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedStunBindingSuccess {
    pub transaction_id: [u8; 12],
    pub reflexive_ipv4: Ipv4Addr,
    pub reflexive_port: u16,
    pub fingerprint_verified: bool,
}

/// Codec for IETF RFC 8489 STUN (`XOR-MAPPED-ADDRESS` + `FINGERPRINT`) and RFC 8656 TURN `ChannelData`.
#[derive(Debug, Clone, Default)]
pub struct StunTurnRfc8489Codec;

impl StunTurnRfc8489Codec {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Encodes a STUN `Binding Success Response` (`0x0101`) with `XOR-MAPPED-ADDRESS` (`0x0020`)
    /// and trailing `FINGERPRINT` (`0x8028`, `CRC-32 ^ 0x5354_554E`).
    #[must_use]
    pub fn encode_binding_success_ipv4(
        transaction_id: [u8; 12],
        reflexive_ip: Ipv4Addr,
        reflexive_port: u16,
    ) -> Vec<u8> {
        // Attributes: XOR-MAPPED-ADDRESS (4 hdr + 8 val = 12 B) + FINGERPRINT (4 hdr + 4 val = 8 B) = 20 B
        let msg_len: u16 = 20;
        let mut wire = Vec::with_capacity(40);
        wire.extend_from_slice(&STUN_BINDING_SUCCESS_TYPE.to_be_bytes());
        wire.extend_from_slice(&msg_len.to_be_bytes());
        wire.extend_from_slice(&STUN_RFC8489_MAGIC_COOKIE.to_be_bytes());
        wire.extend_from_slice(&transaction_id);

        // XOR-MAPPED-ADDRESS (0x0020), len=8, reserved=0x00, family=0x01 (IPv4)
        let x_port = reflexive_port ^ ((STUN_RFC8489_MAGIC_COOKIE >> 16) as u16);
        let x_addr = u32::from(reflexive_ip) ^ STUN_RFC8489_MAGIC_COOKIE;
        wire.extend_from_slice(&STUN_ATTR_XOR_MAPPED_ADDRESS.to_be_bytes());
        wire.extend_from_slice(&8_u16.to_be_bytes());
        wire.push(0x00);
        wire.push(0x01);
        wire.extend_from_slice(&x_port.to_be_bytes());
        wire.extend_from_slice(&x_addr.to_be_bytes());

        // Compute FINGERPRINT over message up to FINGERPRINT attribute (header length already = 20)
        let fp = crc32_ieee(&wire) ^ STUN_FINGERPRINT_XOR_MASK;
        wire.extend_from_slice(&STUN_ATTR_FINGERPRINT.to_be_bytes());
        wire.extend_from_slice(&4_u16.to_be_bytes());
        wire.extend_from_slice(&fp.to_be_bytes());
        wire
    }

    /// Verifies STUN header invariants, `FINGERPRINT` (`0x8028`), and decodes `XOR-MAPPED-ADDRESS`.
    pub fn decode_binding_success_ipv4(
        wire: &[u8],
    ) -> Result<DecodedStunBindingSuccess, WebRtcTransportError> {
        if wire.len() < 20 {
            return Err(WebRtcTransportError::TruncatedPacket {
                needed: 20,
                actual: wire.len(),
            });
        }
        let top_bits = wire[0] >> 6;
        if top_bits != 0 {
            return Err(WebRtcTransportError::InvalidStunHeaderBits {
                first_two_bits: top_bits,
            });
        }
        let msg_len = usize::from(u16::from_be_bytes([wire[2], wire[3]]));
        if (msg_len & 0x03) != 0 || 20 + msg_len != wire.len() {
            return Err(WebRtcTransportError::StunLengthMisaligned { length: msg_len });
        }
        let cookie = u32::from_be_bytes([wire[4], wire[5], wire[6], wire[7]]);
        if cookie != STUN_RFC8489_MAGIC_COOKIE {
            return Err(WebRtcTransportError::InvalidStunMagicCookie { actual: cookie });
        }
        let mut tx_id = [0_u8; 12];
        tx_id.copy_from_slice(&wire[8..20]);

        let mut offset = 20_usize;
        let mut mapped: Option<(Ipv4Addr, u16)> = None;
        let mut fp_ok = false;

        while offset + 4 <= wire.len() {
            let attr_type = u16::from_be_bytes([wire[offset], wire[offset + 1]]);
            let attr_len = usize::from(u16::from_be_bytes([wire[offset + 2], wire[offset + 3]]));
            let val_start = offset + 4;
            let val_end = val_start.saturating_add(attr_len);
            if val_end > wire.len() {
                return Err(WebRtcTransportError::TruncatedPacket {
                    needed: val_end,
                    actual: wire.len(),
                });
            }
            if attr_type == STUN_ATTR_XOR_MAPPED_ADDRESS {
                if attr_len < 8 {
                    return Err(WebRtcTransportError::TruncatedPacket {
                        needed: 8,
                        actual: attr_len,
                    });
                }
                let family = wire[val_start + 1];
                if family != 0x01 {
                    return Err(WebRtcTransportError::UnsupportedAddressFamily { family });
                }
                let x_port = u16::from_be_bytes([wire[val_start + 2], wire[val_start + 3]]);
                let x_ip = u32::from_be_bytes([
                    wire[val_start + 4],
                    wire[val_start + 5],
                    wire[val_start + 6],
                    wire[val_start + 7],
                ]);
                let port = x_port ^ ((STUN_RFC8489_MAGIC_COOKIE >> 16) as u16);
                let ip = Ipv4Addr::from(x_ip ^ STUN_RFC8489_MAGIC_COOKIE);
                mapped = Some((ip, port));
            } else if attr_type == STUN_ATTR_FINGERPRINT {
                if attr_len != 4 {
                    return Err(WebRtcTransportError::TruncatedPacket {
                        needed: 4,
                        actual: attr_len,
                    });
                }
                let actual_fp = u32::from_be_bytes([
                    wire[val_start],
                    wire[val_start + 1],
                    wire[val_start + 2],
                    wire[val_start + 3],
                ]);
                let expected_fp = crc32_ieee(&wire[..offset]) ^ STUN_FINGERPRINT_XOR_MASK;
                if actual_fp != expected_fp {
                    return Err(WebRtcTransportError::StunFingerprintMismatch {
                        expected: expected_fp,
                        actual: actual_fp,
                    });
                }
                fp_ok = true;
            }
            let padded_len = (attr_len + 3) & !3;
            offset = val_start.saturating_add(padded_len);
        }

        let Some((reflexive_ipv4, reflexive_port)) = mapped else {
            return Err(WebRtcTransportError::MissingXorMappedAddress);
        };
        Ok(DecodedStunBindingSuccess {
            transaction_id: tx_id,
            reflexive_ipv4,
            reflexive_port,
            fingerprint_verified: fp_ok,
        })
    }

    /// Encodes an RFC 8656 TURN `ChannelData` message (`0x4000..=0x7FFE`, 4-byte aligned on stream transports).
    pub fn encode_turn_channel_data(
        channel_number: u16,
        payload: &[u8],
    ) -> Result<Vec<u8>, WebRtcTransportError> {
        if !(0x4000..=0x7FFE).contains(&channel_number) {
            return Err(WebRtcTransportError::InvalidTurnChannelNumber {
                channel: channel_number,
            });
        }
        let len_u16 =
            u16::try_from(payload.len()).map_err(|_| WebRtcTransportError::TruncatedPacket {
                needed: payload.len(),
                actual: usize::from(u16::MAX),
            })?;
        let padded = (payload.len() + 3) & !3;
        let mut out = Vec::with_capacity(4 + padded);
        out.extend_from_slice(&channel_number.to_be_bytes());
        out.extend_from_slice(&len_u16.to_be_bytes());
        out.extend_from_slice(payload);
        out.resize(4 + padded, 0);
        Ok(out)
    }

    /// Decodes an RFC 8656 TURN `ChannelData` frame into `(channel_number, payload_slice)`.
    pub fn decode_turn_channel_data(wire: &[u8]) -> Result<(u16, &[u8]), WebRtcTransportError> {
        if wire.len() < 4 {
            return Err(WebRtcTransportError::TruncatedPacket {
                needed: 4,
                actual: wire.len(),
            });
        }
        let ch = u16::from_be_bytes([wire[0], wire[1]]);
        if !(0x4000..=0x7FFE).contains(&ch) {
            return Err(WebRtcTransportError::InvalidTurnChannelNumber { channel: ch });
        }
        let len = usize::from(u16::from_be_bytes([wire[2], wire[3]]));
        if 4 + len > wire.len() {
            return Err(WebRtcTransportError::TruncatedPacket {
                needed: 4 + len,
                actual: wire.len(),
            });
        }
        Ok((ch, &wire[4..4 + len]))
    }
}

/// RFC 8445 §5.1.2.1 ICE candidate category with recommended type preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IceCandidateKind {
    Host,
    PeerReflexive,
    ServerReflexive,
    Relayed,
}

impl IceCandidateKind {
    #[must_use]
    pub const fn type_preference(self) -> u32 {
        match self {
            Self::Host => 126,
            Self::PeerReflexive => 110,
            Self::ServerReflexive => 100,
            Self::Relayed => 0,
        }
    }
}

/// RFC 8445 ICE candidate & candidate-pair priority calculator and nomination engine.
#[derive(Debug, Clone, Copy, Default)]
pub struct IceRfc8445ConnectivityEngine {
    controlling_role: bool,
}

impl IceRfc8445ConnectivityEngine {
    #[must_use]
    pub const fn new(controlling_role: bool) -> Self {
        Self { controlling_role }
    }

    /// Computes RFC 8445 §5.1.2.1 candidate priority:
    /// `(2^24) * type_pref + (2^8) * local_pref + (256 - component_id)`.
    pub fn candidate_priority(
        kind: IceCandidateKind,
        local_pref: u16,
        component_id: u16,
    ) -> Result<u32, WebRtcTransportError> {
        if !(1..=256).contains(&component_id) {
            return Err(WebRtcTransportError::InvalidIceComponentId { component_id });
        }
        let p = (kind.type_preference() << 24)
            | (u32::from(local_pref) << 8)
            | u32::from(256 - component_id);
        Ok(p)
    }

    /// Computes RFC 8445 §6.1.2.3 64-bit candidate-pair priority:
    /// `2^32 * MIN(G, D) + 2 * MAX(G, D) + (G > D ? 1 : 0)`.
    #[must_use]
    pub fn pair_priority(&self, local_prio: u32, remote_prio: u32) -> u64 {
        let (g, d) = if self.controlling_role {
            (u64::from(local_prio), u64::from(remote_prio))
        } else {
            (u64::from(remote_prio), u64::from(local_prio))
        };
        let min_gd = g.min(d);
        let max_gd = g.max(d);
        let tie = u64::from(g > d);
        (min_gd << 32) + (max_gd << 1) + tie
    }
}

/// RFC 3711 SRTP 48-bit rollover-counter (`ROC || SEQ`) 64-packet sliding-window replay guard
/// paired with RFC 8831 WebRTC DataChannel Establishment Protocol (`DCEP`) framing.
#[derive(Debug, Clone)]
pub struct SrtpReplayWindowAndSctpDataChannel {
    roc: u32,
    highest_seq_initialized: bool,
    s_l: u16,
    highest_index_48: u64,
    replay_bitmap_64: u64,
}

impl Default for SrtpReplayWindowAndSctpDataChannel {
    fn default() -> Self {
        Self::new()
    }
}

impl SrtpReplayWindowAndSctpDataChannel {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            roc: 0,
            highest_seq_initialized: false,
            s_l: 0,
            highest_index_48: 0,
            replay_bitmap_64: 0,
        }
    }

    /// Estimates the RFC 3711 Appendix A 48-bit SRTP packet index `i = 2^16 * v + SEQ` and
    /// enforces the 64-packet sliding anti-replay window before committing state.
    pub fn accept_srtp_sequence(&mut self, seq: u16) -> Result<u64, WebRtcTransportError> {
        if !self.highest_seq_initialized {
            self.highest_seq_initialized = true;
            self.s_l = seq;
            let idx = (u64::from(self.roc) << 16) | u64::from(seq);
            self.highest_index_48 = idx;
            self.replay_bitmap_64 = 1;
            return Ok(idx);
        }

        // RFC 3711 §3.3.1 rollover estimation (`v`)
        let v: u32 = if self.s_l < 32_768 {
            if u32::from(seq) > u32::from(self.s_l) + 32_768 {
                self.roc.wrapping_sub(1)
            } else {
                self.roc
            }
        } else if u32::from(self.s_l) - 32_768 > u32::from(seq) {
            self.roc.saturating_add(1)
        } else {
            self.roc
        };

        let idx = (u64::from(v) << 16) | u64::from(seq);
        if idx > self.highest_index_48 {
            let delta = idx - self.highest_index_48;
            if delta >= 64 {
                self.replay_bitmap_64 = 1;
            } else {
                self.replay_bitmap_64 = (self.replay_bitmap_64 << delta) | 1;
            }
            self.highest_index_48 = idx;
            self.roc = v;
            self.s_l = seq;
            Ok(idx)
        } else {
            let diff = self.highest_index_48 - idx;
            if diff >= 64 {
                return Err(WebRtcTransportError::SrtpPacketTooOld {
                    packet_index_48: idx,
                    window_floor: self.highest_index_48.saturating_sub(63),
                });
            }
            let mask = 1_u64 << diff;
            if (self.replay_bitmap_64 & mask) != 0 {
                return Err(WebRtcTransportError::SrtpReplayDetected {
                    packet_index_48: idx,
                });
            }
            self.replay_bitmap_64 |= mask;
            Ok(idx)
        }
    }

    #[must_use]
    pub const fn rollover_counter(&self) -> u32 {
        self.roc
    }

    /// Encodes an RFC 8832 WebRTC `DATA_CHANNEL_OPEN` (`0x03`) DCEP control message (`PPID = 50`).
    pub fn encode_dcep_open_message(
        channel_type: u8,
        priority: u16,
        reliability_param: u32,
        label: &str,
        subprotocol: &str,
    ) -> Result<Vec<u8>, WebRtcTransportError> {
        let lbl = label.trim();
        if lbl.is_empty() {
            return Err(WebRtcTransportError::EmptyDataChannelLabel);
        }
        let lbl_bytes = lbl.as_bytes();
        let proto_bytes = subprotocol.trim().as_bytes();
        let lbl_len =
            u16::try_from(lbl_bytes.len()).map_err(|_| WebRtcTransportError::TruncatedPacket {
                needed: lbl_bytes.len(),
                actual: usize::from(u16::MAX),
            })?;
        let proto_len = u16::try_from(proto_bytes.len()).map_err(|_| {
            WebRtcTransportError::TruncatedPacket {
                needed: proto_bytes.len(),
                actual: usize::from(u16::MAX),
            }
        })?;
        let mut msg = Vec::with_capacity(12 + lbl_bytes.len() + proto_bytes.len());
        msg.push(0x03); // DATA_CHANNEL_OPEN
        msg.push(channel_type);
        msg.extend_from_slice(&priority.to_be_bytes());
        msg.extend_from_slice(&reliability_param.to_be_bytes());
        msg.extend_from_slice(&lbl_len.to_be_bytes());
        msg.extend_from_slice(&proto_len.to_be_bytes());
        msg.extend_from_slice(lbl_bytes);
        msg.extend_from_slice(proto_bytes);
        Ok(msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stun_rfc8489_xor_mapped_address_and_crc32_fingerprint_roundtrip_and_tamper_rejection() {
        let tx = *b"LINDA_WEBRTC";
        let ip = Ipv4Addr::new(203, 0, 113, 57);
        let mut wire = StunTurnRfc8489Codec::encode_binding_success_ipv4(tx, ip, 54_321);
        let decoded =
            StunTurnRfc8489Codec::decode_binding_success_ipv4(&wire).expect("valid STUN 0x0101");
        assert_eq!(decoded.transaction_id, tx);
        assert_eq!(decoded.reflexive_ipv4, ip);
        assert_eq!(decoded.reflexive_port, 54_321);
        assert!(decoded.fingerprint_verified);

        wire[26] ^= 0x01;
        assert!(matches!(
            StunTurnRfc8489Codec::decode_binding_success_ipv4(&wire),
            Err(WebRtcTransportError::StunFingerprintMismatch { .. })
        ));

        let turn = StunTurnRfc8489Codec::encode_turn_channel_data(0x4001, b"OPUS_FRAME")
            .expect("valid TURN channel");
        assert_eq!(turn.len() % 4, 0);
        let (ch, body) =
            StunTurnRfc8489Codec::decode_turn_channel_data(&turn).expect("decode TURN");
        assert_eq!(ch, 0x4001);
        assert_eq!(body, b"OPUS_FRAME");
        assert!(StunTurnRfc8489Codec::encode_turn_channel_data(0x3FFF, b"bad").is_err());
    }

    #[test]
    fn computes_rfc8445_ice_candidate_and_pair_priorities_symmetrically() {
        let host_p =
            IceRfc8445ConnectivityEngine::candidate_priority(IceCandidateKind::Host, 65_535, 1)
                .expect("host RTP");
        let relay_p =
            IceRfc8445ConnectivityEngine::candidate_priority(IceCandidateKind::Relayed, 65_535, 1)
                .expect("relay RTP");
        assert!(host_p > relay_p);

        let controlling = IceRfc8445ConnectivityEngine::new(true);
        let controlled = IceRfc8445ConnectivityEngine::new(false);
        assert_eq!(
            controlling.pair_priority(host_p, relay_p),
            controlled.pair_priority(relay_p, host_p)
        );
        assert!(
            IceRfc8445ConnectivityEngine::candidate_priority(IceCandidateKind::Host, 100, 0)
                .is_err()
        );
    }

    #[test]
    fn tracks_srtp_48bit_roc_rollover_rejects_replays_and_encodes_dcep_open() {
        let mut srtp = SrtpReplayWindowAndSctpDataChannel::new();
        assert_eq!(srtp.accept_srtp_sequence(65_534), Ok(65_534));
        assert_eq!(srtp.accept_srtp_sequence(65_535), Ok(65_535));
        // Sequence wraps 65535 -> 0 -> ROC increments to 1 (`0x0001_0000` = 65536)
        assert_eq!(srtp.accept_srtp_sequence(0), Ok(65_536));
        assert_eq!(srtp.rollover_counter(), 1);
        // Out-of-order late packet `65533` still inside 64-packet window succeeds once, then replays fail!
        assert_eq!(srtp.accept_srtp_sequence(65_533), Ok(65_533));
        assert!(matches!(
            srtp.accept_srtp_sequence(65_533),
            Err(WebRtcTransportError::SrtpReplayDetected {
                packet_index_48: 65_533
            })
        ));

        let dcep = SrtpReplayWindowAndSctpDataChannel::encode_dcep_open_message(
            0x82,
            256,
            2,
            "telemetry-bus",
            "json",
        )
        .expect("valid DCEP open");
        assert_eq!(dcep[0], 0x03);
        assert!(
            SrtpReplayWindowAndSctpDataChannel::encode_dcep_open_message(0x00, 256, 0, "  ", "")
                .is_err()
        );
    }
}
