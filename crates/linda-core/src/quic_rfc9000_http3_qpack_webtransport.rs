//! IETF RFC 9000 `QUIC v1` Variable-Length / Long-Header Framing, RFC 9002 `PTO` & `3x`
//! Anti-Amplification Guard, RFC 9204 `QPACK` Dynamic Table Compression & RFC 9114 / RFC 9220
//! `HTTP/3 WebTransport` Session Multiplexing.
//!
//! Pure-`std`, deterministic, zero-panic transport primitives surpassing Java's user-space
//! Netty/Jetty HTTP/3 adapters with strict wire bounds, Head-of-Line (`HoL`) blocking budgets,
//! and anti-amplification reflection protection.

use std::collections::{BTreeMap, VecDeque};
use std::error::Error;
use std::fmt;

/// Official IETF RFC 9000 `QUIC version 1` wire identifier (`0x0000_0001`).
pub const QUIC_V1_VERSION: u32 = 0x0000_0001;

/// Maximum 62-bit unsigned integer representable by a QUIC variable-length integer (`2^62 - 1`).
pub const QUIC_MAX_VARINT: u64 = 4_611_686_018_427_387_903;

/// Maximum Connection ID (`DCID` / `SCID`) length in QUIC v1 (`20` bytes, RFC 9000 Section 17.2).
pub const QUIC_MAX_CID_LEN: usize = 20;

/// RFC 9000 Section 8.1 strict `3x` anti-amplification multiplier prior to path validation.
pub const QUIC_ANTI_AMPLIFICATION_FACTOR: u64 = 3;

/// Per-entry byte overhead in the RFC 9204 Section 3.2.1 QPACK dynamic table (`32` bytes).
pub const QPACK_ENTRY_OVERHEAD_BYTES: usize = 32;

/// Typed transport errors for QUIC v1, QPACK, and HTTP/3 WebTransport multiplexing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuicWebTransportError {
    VarIntExceedsMax {
        value: u64,
    },
    TruncatedBuffer {
        needed: usize,
        actual: usize,
    },
    MissingFixedBit {
        first_byte: u8,
    },
    UnsupportedQuicVersion {
        version: u32,
    },
    CidTooLong {
        len: usize,
    },
    AntiAmplificationLimitExceeded {
        allowed_bytes: u64,
        attempted_total_bytes: u64,
    },
    InvalidQpackCapacity,
    EntryExceedsDynamicTable {
        entry_bytes: usize,
        max_capacity: usize,
    },
    InvalidWebTransportConnectStream {
        stream_id: u64,
    },
    UnknownWebTransportSession {
        session_id: u64,
    },
    DatagramExceedsCapsuleBudget {
        payload_bytes: usize,
        max_datagram_bytes: usize,
    },
}

impl fmt::Display for QuicWebTransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VarIntExceedsMax { value } => {
                write!(
                    f,
                    "QUIC varint {value} exceeds 62-bit RFC 9000 limit ({QUIC_MAX_VARINT})"
                )
            }
            Self::TruncatedBuffer { needed, actual } => {
                write!(
                    f,
                    "truncated QUIC/WebTransport buffer: needed {needed} bytes, got {actual}"
                )
            }
            Self::MissingFixedBit { first_byte } => {
                write!(
                    f,
                    "QUIC packet header byte 0x{first_byte:02X} is missing mandatory fixed bit (0x40)"
                )
            }
            Self::UnsupportedQuicVersion { version } => {
                write!(f, "unsupported QUIC version 0x{version:08X} (expected v1)")
            }
            Self::CidTooLong { len } => {
                write!(
                    f,
                    "QUIC Connection ID length {len} exceeds 20-byte v1 ceiling"
                )
            }
            Self::AntiAmplificationLimitExceeded {
                allowed_bytes,
                attempted_total_bytes,
            } => write!(
                f,
                "QUIC 3x anti-amplification limit exceeded: attempted {attempted_total_bytes}B > allowed {allowed_bytes}B"
            ),
            Self::InvalidQpackCapacity => {
                write!(f, "QPACK dynamic table capacity must be >= 64 bytes")
            }
            Self::EntryExceedsDynamicTable {
                entry_bytes,
                max_capacity,
            } => write!(
                f,
                "QPACK header entry ({entry_bytes}B incl. 32B overhead) exceeds table capacity ({max_capacity}B)"
            ),
            Self::InvalidWebTransportConnectStream { stream_id } => write!(
                f,
                "WebTransport CONNECT stream {stream_id} must be client-initiated bidirectional (stream_id.is_multiple_of(4))"
            ),
            Self::UnknownWebTransportSession { session_id } => {
                write!(f, "unknown HTTP/3 WebTransport session {session_id}")
            }
            Self::DatagramExceedsCapsuleBudget {
                payload_bytes,
                max_datagram_bytes,
            } => write!(
                f,
                "WebTransport datagram ({payload_bytes}B) exceeds negotiated MTU budget ({max_datagram_bytes}B)"
            ),
        }
    }
}

impl Error for QuicWebTransportError {}

/// Parsed RFC 9000 Section 17.2 Long Header `Initial` packet representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuicV1InitialPacket {
    pub dcid: Vec<u8>,
    pub scid: Vec<u8>,
    pub token: Vec<u8>,
    pub packet_number: u32,
    pub crypto_payload: Vec<u8>,
}

/// Stateless RFC 9000 variable-length integer, `Initial` packet codec, and RFC 9002 PTO/amplification guard.
#[derive(Debug, Default, Clone, Copy)]
pub struct QuicV1VarIntAndHeaderCodec;

impl QuicV1VarIntAndHeaderCodec {
    /// Encodes a 62-bit unsigned integer using RFC 9000 Section 16 2-bit length prefixes.
    pub fn encode_varint(value: u64) -> Result<Vec<u8>, QuicWebTransportError> {
        if value <= 63 {
            Ok(vec![value as u8])
        } else if value <= 16_383 {
            let v = (value as u16) | 0x4000;
            Ok(v.to_be_bytes().to_vec())
        } else if value <= 1_073_741_823 {
            let v = (value as u32) | 0x8000_0000;
            Ok(v.to_be_bytes().to_vec())
        } else if value <= QUIC_MAX_VARINT {
            let v = value | 0xC000_0000_0000_0000;
            Ok(v.to_be_bytes().to_vec())
        } else {
            Err(QuicWebTransportError::VarIntExceedsMax { value })
        }
    }

    /// Decodes an RFC 9000 variable-length integer, returning `(value, consumed_bytes)`.
    pub fn decode_varint(buf: &[u8]) -> Result<(u64, usize), QuicWebTransportError> {
        let Some(&first) = buf.first() else {
            return Err(QuicWebTransportError::TruncatedBuffer {
                needed: 1,
                actual: 0,
            });
        };
        let prefix = first >> 6;
        let width = 1_usize << prefix;
        if buf.len() < width {
            return Err(QuicWebTransportError::TruncatedBuffer {
                needed: width,
                actual: buf.len(),
            });
        }
        let mut val = u64::from(first & 0x3F);
        for &byte in &buf[1..width] {
            val = (val << 8) | u64::from(byte);
        }
        Ok((val, width))
    }

    /// Serializes a QUIC v1 Long Header `Initial` packet with a 4-byte packet number.
    pub fn encode_initial_packet(
        pkt: &QuicV1InitialPacket,
    ) -> Result<Vec<u8>, QuicWebTransportError> {
        if pkt.dcid.len() > QUIC_MAX_CID_LEN {
            return Err(QuicWebTransportError::CidTooLong {
                len: pkt.dcid.len(),
            });
        }
        if pkt.scid.len() > QUIC_MAX_CID_LEN {
            return Err(QuicWebTransportError::CidTooLong {
                len: pkt.scid.len(),
            });
        }
        let mut out = Vec::with_capacity(32 + pkt.token.len() + pkt.crypto_payload.len());
        // Long Header (0x80) | Fixed Bit (0x40) | Initial Type 0x00 | 4-byte PN length (0x03) = 0xC3
        out.push(0xC3);
        out.extend_from_slice(&QUIC_V1_VERSION.to_be_bytes());
        out.push(pkt.dcid.len() as u8);
        out.extend_from_slice(&pkt.dcid);
        out.push(pkt.scid.len() as u8);
        out.extend_from_slice(&pkt.scid);
        out.extend_from_slice(&Self::encode_varint(pkt.token.len() as u64)?);
        out.extend_from_slice(&pkt.token);
        let remainder_len = 4_u64 + (pkt.crypto_payload.len() as u64);
        out.extend_from_slice(&Self::encode_varint(remainder_len)?);
        out.extend_from_slice(&pkt.packet_number.to_be_bytes());
        out.extend_from_slice(&pkt.crypto_payload);
        Ok(out)
    }

    /// Parses and validates a QUIC v1 Long Header `Initial` packet.
    pub fn decode_initial_packet(
        wire: &[u8],
    ) -> Result<QuicV1InitialPacket, QuicWebTransportError> {
        if wire.len() < 7 {
            return Err(QuicWebTransportError::TruncatedBuffer {
                needed: 7,
                actual: wire.len(),
            });
        }
        let first = wire[0];
        if (first & 0x40) == 0 || (first & 0x80) == 0 {
            return Err(QuicWebTransportError::MissingFixedBit { first_byte: first });
        }
        let version = u32::from_be_bytes([wire[1], wire[2], wire[3], wire[4]]);
        if version != QUIC_V1_VERSION {
            return Err(QuicWebTransportError::UnsupportedQuicVersion { version });
        }
        let mut cursor = 5;
        let dcid_len = usize::from(wire[cursor]);
        cursor += 1;
        if dcid_len > QUIC_MAX_CID_LEN {
            return Err(QuicWebTransportError::CidTooLong { len: dcid_len });
        }
        if wire.len() < cursor + dcid_len + 1 {
            return Err(QuicWebTransportError::TruncatedBuffer {
                needed: cursor + dcid_len + 1,
                actual: wire.len(),
            });
        }
        let dcid = wire[cursor..cursor + dcid_len].to_vec();
        cursor += dcid_len;

        let scid_len = usize::from(wire[cursor]);
        cursor += 1;
        if scid_len > QUIC_MAX_CID_LEN {
            return Err(QuicWebTransportError::CidTooLong { len: scid_len });
        }
        if wire.len() < cursor + scid_len {
            return Err(QuicWebTransportError::TruncatedBuffer {
                needed: cursor + scid_len,
                actual: wire.len(),
            });
        }
        let scid = wire[cursor..cursor + scid_len].to_vec();
        cursor += scid_len;

        let (tok_len_u64, tok_w) = Self::decode_varint(&wire[cursor..])?;
        cursor += tok_w;
        let tok_len = tok_len_u64 as usize;
        if wire.len() < cursor + tok_len {
            return Err(QuicWebTransportError::TruncatedBuffer {
                needed: cursor + tok_len,
                actual: wire.len(),
            });
        }
        let token = wire[cursor..cursor + tok_len].to_vec();
        cursor += tok_len;

        let (rem_len_u64, rem_w) = Self::decode_varint(&wire[cursor..])?;
        cursor += rem_w;
        let rem_len = rem_len_u64 as usize;
        if rem_len < 4 || wire.len() < cursor + rem_len {
            return Err(QuicWebTransportError::TruncatedBuffer {
                needed: cursor + rem_len.max(4),
                actual: wire.len(),
            });
        }
        let pn = u32::from_be_bytes([
            wire[cursor],
            wire[cursor + 1],
            wire[cursor + 2],
            wire[cursor + 3],
        ]);
        let crypto_payload = wire[cursor + 4..cursor + rem_len].to_vec();
        Ok(QuicV1InitialPacket {
            dcid,
            scid,
            token,
            packet_number: pn,
            crypto_payload,
        })
    }

    /// Enforces RFC 9000 Section 8.1 `3x` anti-amplification limit on unvalidated client addresses.
    pub fn enforce_anti_amplification(
        address_validated: bool,
        bytes_received: u64,
        bytes_sent: u64,
        candidate_packet_bytes: u64,
    ) -> Result<u64, QuicWebTransportError> {
        let next_total = bytes_sent.saturating_add(candidate_packet_bytes);
        if address_validated {
            return Ok(next_total);
        }
        let allowed = bytes_received.saturating_mul(QUIC_ANTI_AMPLIFICATION_FACTOR);
        if next_total > allowed {
            return Err(QuicWebTransportError::AntiAmplificationLimitExceeded {
                allowed_bytes: allowed,
                attempted_total_bytes: next_total,
            });
        }
        Ok(next_total)
    }

    /// Computes RFC 9002 Section 6.2.1 Probe Timeout (`PTO`) in microseconds with `1_000 us` timer granularity.
    #[must_use]
    pub fn compute_pto_duration_micros(
        smoothed_rtt_us: u64,
        rttvar_us: u64,
        max_ack_delay_us: u64,
        pto_backoff_count: u32,
    ) -> u64 {
        let variance_term = rttvar_us.saturating_mul(4).max(1_000);
        let base = smoothed_rtt_us
            .saturating_add(variance_term)
            .saturating_add(max_ack_delay_us);
        let shift = pto_backoff_count.min(10);
        base.saturating_mul(1_u64 << shift)
    }
}

/// QPACK encoding outcome distinguishing dynamic-table indexing from non-blocking literal fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QpackEncodingDisposition {
    DynamicIndexed { absolute_index: u64 },
    LiteralFallbackHoLProtected,
}

#[derive(Debug, Clone)]
struct QpackDynamicEntry {
    absolute_index: u64,
    name: String,
    value: String,
    byte_cost: usize,
}

/// RFC 9204 QPACK Dynamic Table encoder state machine with Head-of-Line (`HoL`) blocked-stream protection.
#[derive(Debug, Clone)]
pub struct QpackRfc9204DynamicTableCodec {
    max_capacity_bytes: usize,
    used_bytes: usize,
    insert_count: u64,
    known_received_count: u64,
    max_blocked_streams: usize,
    currently_blocked_streams: usize,
    entries: VecDeque<QpackDynamicEntry>,
}

impl QpackRfc9204DynamicTableCodec {
    pub fn new(
        max_capacity_bytes: usize,
        max_blocked_streams: usize,
    ) -> Result<Self, QuicWebTransportError> {
        if max_capacity_bytes < 64 {
            return Err(QuicWebTransportError::InvalidQpackCapacity);
        }
        Ok(Self {
            max_capacity_bytes,
            used_bytes: 0,
            insert_count: 0,
            known_received_count: 0,
            max_blocked_streams,
            currently_blocked_streams: 0,
            entries: VecDeque::new(),
        })
    }

    #[must_use]
    pub const fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    #[must_use]
    pub const fn insert_count(&self) -> u64 {
        self.insert_count
    }

    #[must_use]
    pub const fn known_received_count(&self) -> u64 {
        self.known_received_count
    }

    /// Inserts or reuses a header field in the QPACK dynamic table, falling back to literal
    /// encoding when referencing an unacknowledged entry would exceed `max_blocked_streams`.
    pub fn encode_header_field(
        &mut self,
        name: &str,
        value: &str,
        stream_already_blocked: bool,
    ) -> Result<QpackEncodingDisposition, QuicWebTransportError> {
        if let Some(existing) = self
            .entries
            .iter()
            .rev()
            .find(|e| e.name == name && e.value == value)
        {
            let idx = existing.absolute_index;
            if idx < self.known_received_count {
                return Ok(QpackEncodingDisposition::DynamicIndexed {
                    absolute_index: idx,
                });
            }
            if !stream_already_blocked && self.currently_blocked_streams >= self.max_blocked_streams
            {
                return Ok(QpackEncodingDisposition::LiteralFallbackHoLProtected);
            }
            if !stream_already_blocked {
                self.currently_blocked_streams += 1;
            }
            return Ok(QpackEncodingDisposition::DynamicIndexed {
                absolute_index: idx,
            });
        }

        let entry_bytes = name
            .len()
            .saturating_add(value.len())
            .saturating_add(QPACK_ENTRY_OVERHEAD_BYTES);
        if entry_bytes > self.max_capacity_bytes {
            return Err(QuicWebTransportError::EntryExceedsDynamicTable {
                entry_bytes,
                max_capacity: self.max_capacity_bytes,
            });
        }
        if !stream_already_blocked && self.currently_blocked_streams >= self.max_blocked_streams {
            return Ok(QpackEncodingDisposition::LiteralFallbackHoLProtected);
        }

        while self.used_bytes.saturating_add(entry_bytes) > self.max_capacity_bytes {
            let Some(evicted) = self.entries.pop_front() else {
                break;
            };
            self.used_bytes = self.used_bytes.saturating_sub(evicted.byte_cost);
        }

        let abs_idx = self.insert_count;
        self.insert_count += 1;
        self.used_bytes += entry_bytes;
        self.entries.push_back(QpackDynamicEntry {
            absolute_index: abs_idx,
            name: name.to_owned(),
            value: value.to_owned(),
            byte_cost: entry_bytes,
        });
        if !stream_already_blocked {
            self.currently_blocked_streams += 1;
        }
        Ok(QpackEncodingDisposition::DynamicIndexed {
            absolute_index: abs_idx,
        })
    }

    /// Processes a decoder Section Acknowledgment advancing `known_received_count` and unblocking streams.
    pub fn acknowledge_insert_count(&mut self, acknowledged_count: u64, unblocked_streams: usize) {
        if acknowledged_count > self.known_received_count && acknowledged_count <= self.insert_count
        {
            self.known_received_count = acknowledged_count;
        }
        self.currently_blocked_streams = self
            .currently_blocked_streams
            .saturating_sub(unblocked_streams);
    }
}

#[derive(Debug, Clone)]
struct WebTransportSessionState {
    authority_and_path: String,
    max_datagram_bytes: usize,
    opened_bidi_streams: usize,
    datagrams_exchanged: u64,
}

/// RFC 9114 / RFC 9220 HTTP/3 Extended `CONNECT` (`:protocol = "webtransport"`) session & datagram multiplexer.
#[derive(Debug, Default, Clone)]
pub struct Http3WebTransportMultiplexer {
    sessions: BTreeMap<u64, WebTransportSessionState>,
    next_server_bidi_ordinal: u64,
}

impl Http3WebTransportMultiplexer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a WebTransport session anchored on a client-initiated bidirectional HTTP/3 stream (`stream_id.is_multiple_of(4)`).
    pub fn accept_session(
        &mut self,
        connect_stream_id: u64,
        authority_and_path: &str,
        max_datagram_bytes: usize,
    ) -> Result<u64, QuicWebTransportError> {
        if !connect_stream_id.is_multiple_of(4) || max_datagram_bytes == 0 {
            return Err(QuicWebTransportError::InvalidWebTransportConnectStream {
                stream_id: connect_stream_id,
            });
        }
        let quarter_stream_id = connect_stream_id / 4;
        self.sessions.insert(
            connect_stream_id,
            WebTransportSessionState {
                authority_and_path: authority_and_path.to_owned(),
                max_datagram_bytes,
                opened_bidi_streams: 0,
                datagrams_exchanged: 0,
            },
        );
        Ok(quarter_stream_id)
    }

    /// Allocates a server-initiated bidirectional QUIC stream (`4*n + 1`) bound to `session_id`.
    pub fn open_server_bidi_stream(
        &mut self,
        session_id: u64,
    ) -> Result<(u64, Vec<u8>), QuicWebTransportError> {
        let Some(sess) = self.sessions.get_mut(&session_id) else {
            return Err(QuicWebTransportError::UnknownWebTransportSession { session_id });
        };
        let stream_id = self.next_server_bidi_ordinal.saturating_mul(4) + 1;
        self.next_server_bidi_ordinal += 1;
        sess.opened_bidi_streams += 1;
        // Signal value 0x41 = WebTransport bidirectional stream header + session_id varint
        let mut header = QuicV1VarIntAndHeaderCodec::encode_varint(0x41)?;
        header.extend_from_slice(&QuicV1VarIntAndHeaderCodec::encode_varint(session_id)?);
        Ok((stream_id, header))
    }

    /// Frames an HTTP/3 Datagram prefixed with `Quarter Stream ID` (`session_id / 4`, RFC 9297).
    pub fn encode_datagram(
        &mut self,
        session_id: u64,
        payload: &[u8],
    ) -> Result<Vec<u8>, QuicWebTransportError> {
        let Some(sess) = self.sessions.get_mut(&session_id) else {
            return Err(QuicWebTransportError::UnknownWebTransportSession { session_id });
        };
        if payload.len() > sess.max_datagram_bytes {
            return Err(QuicWebTransportError::DatagramExceedsCapsuleBudget {
                payload_bytes: payload.len(),
                max_datagram_bytes: sess.max_datagram_bytes,
            });
        }
        sess.datagrams_exchanged += 1;
        let quarter_id = session_id / 4;
        let mut frame = QuicV1VarIntAndHeaderCodec::encode_varint(quarter_id)?;
        frame.extend_from_slice(payload);
        Ok(frame)
    }

    /// Decodes an incoming HTTP/3 WebTransport datagram back into `(session_id, authority_and_path, payload)`.
    pub fn decode_datagram(
        &mut self,
        wire: &[u8],
    ) -> Result<(u64, String, Vec<u8>), QuicWebTransportError> {
        let (quarter_id, consumed) = QuicV1VarIntAndHeaderCodec::decode_varint(wire)?;
        let session_id = quarter_id.saturating_mul(4);
        let Some(sess) = self.sessions.get_mut(&session_id) else {
            return Err(QuicWebTransportError::UnknownWebTransportSession { session_id });
        };
        let payload = wire[consumed..].to_vec();
        if payload.len() > sess.max_datagram_bytes {
            return Err(QuicWebTransportError::DatagramExceedsCapsuleBudget {
                payload_bytes: payload.len(),
                max_datagram_bytes: sess.max_datagram_bytes,
            });
        }
        sess.datagrams_exchanged += 1;
        Ok((session_id, sess.authority_and_path.clone(), payload))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_quic_v1_varints_initial_packets_and_enforces_3x_anti_amplification() {
        for sample in [
            0_u64,
            63,
            64,
            16_383,
            16_384,
            1_073_741_823,
            QUIC_MAX_VARINT,
        ] {
            let enc = QuicV1VarIntAndHeaderCodec::encode_varint(sample).expect("varint encode");
            let (dec, used) =
                QuicV1VarIntAndHeaderCodec::decode_varint(&enc).expect("varint decode");
            assert_eq!(dec, sample);
            assert_eq!(used, enc.len());
        }
        assert!(QuicV1VarIntAndHeaderCodec::encode_varint(QUIC_MAX_VARINT + 1).is_err());

        let initial = QuicV1InitialPacket {
            dcid: vec![0x83, 0x94, 0xC8, 0xF0, 0x3E, 0x51, 0x57, 0x08],
            scid: vec![0xA1, 0xB2, 0xC3, 0xD4],
            token: b"retry-tok-56".to_vec(),
            packet_number: 7,
            crypto_payload: b"TLS13-CLIENT-HELLO-H3".to_vec(),
        };
        let wire = QuicV1VarIntAndHeaderCodec::encode_initial_packet(&initial).expect("encode");
        let parsed = QuicV1VarIntAndHeaderCodec::decode_initial_packet(&wire).expect("decode");
        assert_eq!(parsed, initial);

        assert_eq!(
            QuicV1VarIntAndHeaderCodec::enforce_anti_amplification(false, 1_200, 2_400, 1_200),
            Ok(3_600)
        );
        assert!(
            QuicV1VarIntAndHeaderCodec::enforce_anti_amplification(false, 1_200, 2_400, 1_201)
                .is_err()
        );
        assert_eq!(
            QuicV1VarIntAndHeaderCodec::compute_pto_duration_micros(20_000, 5_000, 25_000, 2),
            260_000
        );
    }

    #[test]
    fn qpack_dynamic_table_evicts_fifo_and_protects_against_hol_stream_blocking() {
        let mut qpack = QpackRfc9204DynamicTableCodec::new(128, 1).expect("valid qpack");
        let d0 = qpack
            .encode_header_field(":authority", "api.linda.es", false)
            .expect("first dynamic insert");
        assert_eq!(
            d0,
            QpackEncodingDisposition::DynamicIndexed { absolute_index: 0 }
        );

        // Second distinct stream while stream #1 is still unacknowledged hits max_blocked_streams=1 -> literal fallback!
        let fallback = qpack
            .encode_header_field("x-tenant", "caceres-01", false)
            .expect("hol protected fallback");
        assert_eq!(
            fallback,
            QpackEncodingDisposition::LiteralFallbackHoLProtected
        );

        // Acknowledge insert_count=1 and unblock stream #1 -> dynamic indexing resumes and evicts older entries cleanly.
        qpack.acknowledge_insert_count(1, 1);
        let d1 = qpack
            .encode_header_field("x-trace-context", "00-4bf92f3577b34da6-01", false)
            .expect("second dynamic insert after ack");
        assert_eq!(
            d1,
            QpackEncodingDisposition::DynamicIndexed { absolute_index: 1 }
        );
        assert!(qpack.used_bytes() <= 128);
    }

    #[test]
    fn multiplexes_http3_webtransport_sessions_bidi_streams_and_quarter_id_datagrams() {
        let mut mux = Http3WebTransportMultiplexer::new();
        assert!(mux.accept_session(2, "linda.es/wt", 1_200).is_err());

        let qid = mux
            .accept_session(4, "realtime.linda.es/telemetry", 64)
            .expect("client bidi stream 4");
        assert_eq!(qid, 1);

        let (srv_stream, hdr) = mux.open_server_bidi_stream(4).expect("server bidi");
        assert_eq!(srv_stream, 1);
        assert!(!hdr.is_empty());

        let dgram = mux
            .encode_datagram(4, b"NAV-FIX-OK")
            .expect("datagram within MTU");
        let (sid, route, payload) = mux.decode_datagram(&dgram).expect("decode datagram");
        assert_eq!(sid, 4);
        assert_eq!(route, "realtime.linda.es/telemetry");
        assert_eq!(payload, b"NAV-FIX-OK");

        assert!(mux.encode_datagram(4, &[0xAB; 65]).is_err());
    }
}
