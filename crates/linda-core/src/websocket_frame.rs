//! Pure-`std` RFC 6455 WebSocket handshake (`Sec-WebSocket-Accept`), Cross-Site
//! WebSocket Hijacking (CSWSH) `Origin` guard, binary/text frame codec, and
//! Clean Architecture topic pub/sub hub (`linda_core::websocket_frame`).

use crate::architecture::DomainError;
use std::collections::{BTreeMap, VecDeque};
use std::sync::RwLock;

/// Canonical RFC 6455 §4.2.2 GUID concatenated with `Sec-WebSocket-Key`.
pub const WEBSOCKET_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Required `Sec-WebSocket-Version` header value per RFC 6455.
pub const WEBSOCKET_VERSION: &str = "13";

/// Default maximum inbound WebSocket frame payload (`1 MiB`) to prevent memory DoS.
pub const DEFAULT_MAX_WS_FRAME_BYTES: usize = 1024 * 1024;

/// RFC 6455 frame opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsOpcode {
    Continuation,
    Text,
    Binary,
    Close,
    Ping,
    Pong,
}

impl WsOpcode {
    /// Parses a 4-bit opcode nibble.
    pub fn from_nibble(nibble: u8) -> Result<Self, DomainError> {
        match nibble & 0x0f {
            0x0 => Ok(Self::Continuation),
            0x1 => Ok(Self::Text),
            0x2 => Ok(Self::Binary),
            0x8 => Ok(Self::Close),
            0x9 => Ok(Self::Ping),
            0xA => Ok(Self::Pong),
            other => Err(DomainError::validation(
                "ws.unsupported_opcode",
                format!("unsupported or reserved RFC 6455 opcode `0x{other:x}`"),
            )),
        }
    }

    /// Wire 4-bit opcode nibble.
    pub const fn as_nibble(self) -> u8 {
        match self {
            Self::Continuation => 0x0,
            Self::Text => 0x1,
            Self::Binary => 0x2,
            Self::Close => 0x8,
            Self::Ping => 0x9,
            Self::Pong => 0xA,
        }
    }

    /// Control frames (`Close`, `Ping`, `Pong`) must not be fragmented and have `<= 125` bytes.
    pub const fn is_control(self) -> bool {
        matches!(self, Self::Close | Self::Ping | Self::Pong)
    }
}

/// Decoded or outbound RFC 6455 WebSocket frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsFrame {
    pub fin: bool,
    pub opcode: WsOpcode,
    pub payload: Vec<u8>,
}

impl WsFrame {
    /// Creates an unfragmented UTF-8 text frame.
    pub fn text(message: impl Into<String>) -> Self {
        Self {
            fin: true,
            opcode: WsOpcode::Text,
            payload: message.into().into_bytes(),
        }
    }

    /// Creates an unfragmented binary frame.
    pub fn binary(bytes: Vec<u8>) -> Self {
        Self {
            fin: true,
            opcode: WsOpcode::Binary,
            payload: bytes,
        }
    }

    /// Creates a `Pong` control frame echoing `payload` (`<= 125` bytes).
    pub fn pong(payload: Vec<u8>) -> Result<Self, DomainError> {
        if payload.len() > 125 {
            return Err(DomainError::validation(
                "ws.control_frame_too_large",
                "RFC 6455 control frame payload must not exceed 125 bytes",
            ));
        }
        Ok(Self {
            fin: true,
            opcode: WsOpcode::Pong,
            payload,
        })
    }

    /// Encodes a server-to-client (unmasked) or client-to-server (masked) wire frame.
    pub fn encode(&self, mask_key: Option<[u8; 4]>) -> Result<Vec<u8>, DomainError> {
        if self.opcode.is_control() && (!self.fin || self.payload.len() > 125) {
            return Err(DomainError::validation(
                "ws.invalid_control_frame",
                "RFC 6455 control frames must have FIN=1 and payload <= 125 bytes",
            ));
        }
        let mut out = Vec::with_capacity(14 + self.payload.len());
        let first = (if self.fin { 0x80 } else { 0x00 }) | self.opcode.as_nibble();
        out.push(first);

        let mask_bit = if mask_key.is_some() { 0x80 } else { 0x00 };
        let len = self.payload.len();
        if len <= 125 {
            out.push(mask_bit | (len as u8));
        } else if len <= 65_535 {
            out.push(mask_bit | 126);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            out.push(mask_bit | 127);
            out.extend_from_slice(&(len as u64).to_be_bytes());
        }

        if let Some(mask) = mask_key {
            out.extend_from_slice(&mask);
            for (idx, &b) in self.payload.iter().enumerate() {
                out.push(b ^ mask[idx & 3]);
            }
        } else {
            out.extend_from_slice(&self.payload);
        }
        Ok(out)
    }

    /// Decodes a single wire frame from `buf`, returning `(frame, consumed_bytes)`.
    ///
    /// When `require_client_mask` is `true` (RFC 6455 §5.1 server receiving from client),
    /// unmasked frames are rejected immediately.
    pub fn decode(
        buf: &[u8],
        require_client_mask: bool,
        max_payload_bytes: usize,
    ) -> Result<(Self, usize), DomainError> {
        if buf.len() < 2 {
            return Err(DomainError::validation(
                "ws.incomplete_header",
                "incomplete WebSocket frame header",
            ));
        }
        let b0 = buf[0];
        let b1 = buf[1];
        if (b0 & 0x70) != 0 {
            return Err(DomainError::validation(
                "ws.nonzero_rsv_bits",
                "RFC 6455 RSV1..RSV3 bits must be zero when no extension is negotiated",
            ));
        }
        let fin = (b0 & 0x80) != 0;
        let opcode = WsOpcode::from_nibble(b0 & 0x0f)?;
        let masked = (b1 & 0x80) != 0;
        if require_client_mask && !masked {
            return Err(DomainError::validation(
                "ws.unmasked_client_frame",
                "RFC 6455 requires client-to-server frames to be masked",
            ));
        }

        let mut cursor = 2usize;
        let len_code = (b1 & 0x7f) as usize;
        let payload_len = if len_code <= 125 {
            len_code
        } else if len_code == 126 {
            if buf.len() < cursor + 2 {
                return Err(DomainError::validation(
                    "ws.incomplete_length",
                    "incomplete 16-bit extended payload length",
                ));
            }
            let n = u16::from_be_bytes([buf[cursor], buf[cursor + 1]]) as usize;
            cursor += 2;
            n
        } else {
            if buf.len() < cursor + 8 {
                return Err(DomainError::validation(
                    "ws.incomplete_length",
                    "incomplete 64-bit extended payload length",
                ));
            }
            let mut raw8 = [0u8; 8];
            raw8.copy_from_slice(&buf[cursor..cursor + 8]);
            cursor += 8;
            let n64 = u64::from_be_bytes(raw8);
            usize::try_from(n64).map_err(|_| {
                DomainError::validation("ws.frame_too_large", "frame length overflows usize")
            })?
        };

        if opcode.is_control() && (!fin || payload_len > 125) {
            return Err(DomainError::validation(
                "ws.invalid_control_frame",
                "control frames must not be fragmented or exceed 125 bytes",
            ));
        }
        if payload_len > max_payload_bytes {
            return Err(DomainError::validation(
                "ws.frame_too_large",
                format!(
                    "WebSocket frame payload {} exceeds maximum {} bytes",
                    payload_len, max_payload_bytes
                ),
            ));
        }

        let mask = if masked {
            if buf.len() < cursor + 4 {
                return Err(DomainError::validation(
                    "ws.incomplete_mask",
                    "incomplete 4-byte masking key",
                ));
            }
            let m = [
                buf[cursor],
                buf[cursor + 1],
                buf[cursor + 2],
                buf[cursor + 3],
            ];
            cursor += 4;
            Some(m)
        } else {
            None
        };

        if buf.len() < cursor + payload_len {
            return Err(DomainError::validation(
                "ws.incomplete_payload",
                "incomplete WebSocket frame payload",
            ));
        }

        let mut payload = buf[cursor..cursor + payload_len].to_vec();
        if let Some(m) = mask {
            for (idx, byte) in payload.iter_mut().enumerate() {
                *byte ^= m[idx & 3];
            }
        }
        if opcode == WsOpcode::Text && std::str::from_utf8(&payload).is_err() {
            return Err(DomainError::validation(
                "ws.invalid_utf8_text",
                "RFC 6455 text frame payload must be valid UTF-8",
            ));
        }

        Ok((
            Self {
                fin,
                opcode,
                payload,
            },
            cursor + payload_len,
        ))
    }
}

/// Validates `Sec-WebSocket-Key` (must be non-empty Base64 encoding 16 bytes) and
/// computes RFC 6455 §4.2.2 `Sec-WebSocket-Accept` (`Base64(SHA-1(key + GUID))`).
pub fn compute_websocket_accept(sec_websocket_key: &str) -> Result<String, DomainError> {
    let trimmed = sec_websocket_key.trim();
    if trimmed.len() != 24 || !trimmed.ends_with("==") {
        return Err(DomainError::validation(
            "ws.invalid_sec_websocket_key",
            "`Sec-WebSocket-Key` must be a 24-character Base64 value encoding 16 random bytes",
        ));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    {
        return Err(DomainError::validation(
            "ws.invalid_sec_websocket_key",
            "`Sec-WebSocket-Key` contains non-Base64 characters",
        ));
    }
    let mut concat = Vec::with_capacity(trimmed.len() + WEBSOCKET_GUID.len());
    concat.extend_from_slice(trimmed.as_bytes());
    concat.extend_from_slice(WEBSOCKET_GUID.as_bytes());
    let digest = sha1_rfc6455(&concat);
    Ok(base64_standard_encode(&digest))
}

/// Validates Cross-Site WebSocket Hijacking (CSWSH) `Origin` against `allowed_origins`.
///
/// When `allowed_origins` is non-empty, `origin_header` must be present and match
/// one of the configured origins case-insensitively.
pub fn validate_websocket_origin(
    origin_header: Option<&str>,
    allowed_origins: &[&str],
) -> Result<(), DomainError> {
    if allowed_origins.is_empty() {
        return Ok(());
    }
    let Some(raw) = origin_header.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(DomainError::forbidden(
            "missing `Origin` header on WebSocket upgrade",
        ));
    };
    let ok = allowed_origins
        .iter()
        .any(|allowed| allowed.trim().eq_ignore_ascii_case(raw));
    if !ok {
        return Err(DomainError::forbidden(format!(
            "WebSocket `Origin` `{raw}` is not in the allowed origins list"
        )));
    }
    Ok(())
}

/// Envelope published to a tenant-scoped real-time WebSocket topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsTopicMessage {
    pub sequence: u64,
    pub tenant: String,
    pub topic: String,
    pub payload_json: String,
}

/// Clean Architecture outbound port for publishing and replaying WebSocket topic messages.
pub trait WebSocketHubPort: Send + Sync {
    /// Publishes `payload_json` to `(tenant, topic)`, returning the assigned sequence number.
    fn publish_to_topic(
        &self,
        tenant: &str,
        topic: &str,
        payload_json: String,
    ) -> Result<WsTopicMessage, DomainError>;

    /// Reads buffered messages on `(tenant, topic)` strictly newer than `after_sequence`.
    fn drain_since(
        &self,
        tenant: &str,
        topic: &str,
        after_sequence: u64,
    ) -> Result<Vec<WsTopicMessage>, DomainError>;
}

type TopicKey = (String, String);
type TopicRingBuffer = (u64, VecDeque<WsTopicMessage>);

/// Bounded in-memory tenant-isolated [`WebSocketHubPort`].
pub struct InMemoryWebSocketHub {
    max_per_topic: usize,
    channels: RwLock<BTreeMap<TopicKey, TopicRingBuffer>>,
}

impl Default for InMemoryWebSocketHub {
    fn default() -> Self {
        Self::new(128)
    }
}

impl InMemoryWebSocketHub {
    /// Creates a hub retaining up to `max_per_topic` messages per `(tenant, topic)` pair.
    pub const fn new(max_per_topic: usize) -> Self {
        Self {
            max_per_topic: if max_per_topic == 0 { 1 } else { max_per_topic },
            channels: RwLock::new(BTreeMap::new()),
        }
    }
}

impl WebSocketHubPort for InMemoryWebSocketHub {
    fn publish_to_topic(
        &self,
        tenant: &str,
        topic: &str,
        payload_json: String,
    ) -> Result<WsTopicMessage, DomainError> {
        let t = tenant.trim();
        let tp = topic.trim();
        if t.is_empty() || tp.is_empty() {
            return Err(DomainError::validation(
                "ws.empty_topic",
                "tenant and topic must not be empty",
            ));
        }
        let mut guard = self.channels.write().unwrap_or_else(|e| e.into_inner());
        let (seq, ring) = guard
            .entry((t.to_owned(), tp.to_owned()))
            .or_insert_with(|| (0, VecDeque::new()));
        *seq += 1;
        let msg = WsTopicMessage {
            sequence: *seq,
            tenant: t.to_owned(),
            topic: tp.to_owned(),
            payload_json,
        };
        if ring.len() >= self.max_per_topic {
            ring.pop_front();
        }
        ring.push_back(msg.clone());
        Ok(msg)
    }

    fn drain_since(
        &self,
        tenant: &str,
        topic: &str,
        after_sequence: u64,
    ) -> Result<Vec<WsTopicMessage>, DomainError> {
        let guard = self.channels.read().unwrap_or_else(|e| e.into_inner());
        let key = (tenant.trim().to_owned(), topic.trim().to_owned());
        Ok(guard
            .get(&key)
            .map(|(_, ring)| {
                ring.iter()
                    .filter(|m| m.sequence > after_sequence)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default())
    }
}

/// Pure-`std` FIPS 180-4 SHA-1 used exclusively for RFC 6455 `Sec-WebSocket-Accept`.
pub(crate) fn sha1_rfc6455(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let mut a = h0;
        let mut b = h1;
        let mut c = h2;
        let mut d = h3;
        let mut e = h4;

        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn base64_standard_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_rfc6455_test_vector_and_enforces_cswsh_origin_policy() {
        // Exact RFC 6455 Section 4.2.2 test vector!
        let accept = compute_websocket_accept("dGhlIHNhbXBsZSBub25jZQ==").expect("rfc6455 vector");
        assert_eq!(accept, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");

        assert!(compute_websocket_accept("too-short").is_err());
        assert!(validate_websocket_origin(
            Some("https://app.linda.dev"),
            &["https://app.linda.dev"]
        )
        .is_ok());
        assert!(validate_websocket_origin(
            Some("https://evil.example"),
            &["https://app.linda.dev"]
        )
        .is_err());
        assert!(validate_websocket_origin(None, &["https://app.linda.dev"]).is_err());
    }

    #[test]
    fn encodes_decodes_masked_frames_and_isolates_tenant_topics() {
        let orig = WsFrame::text("{\"status\":\"paid\",\"amount\":250}");
        let wire = orig.encode(Some([0x37, 0xfa, 0x21, 0x3d])).expect("encode");
        let (decoded, used) =
            WsFrame::decode(&wire, true, DEFAULT_MAX_WS_FRAME_BYTES).expect("decode masked");
        assert_eq!(used, wire.len());
        assert_eq!(decoded, orig);

        // Unmasked client frame rejected when require_client_mask = true
        let unmasked = orig.encode(None).expect("encode unmasked");
        assert!(WsFrame::decode(&unmasked, true, DEFAULT_MAX_WS_FRAME_BYTES).is_err());

        let hub = InMemoryWebSocketHub::new(2);
        hub.publish_to_topic("acme", "orders", "{\"id\":1}".to_owned())
            .unwrap();
        hub.publish_to_topic("acme", "orders", "{\"id\":2}".to_owned())
            .unwrap();
        hub.publish_to_topic("other", "orders", "{\"id\":99}".to_owned())
            .unwrap();

        let acme_msgs = hub.drain_since("acme", "orders", 1).unwrap();
        assert_eq!(acme_msgs.len(), 1);
        assert_eq!(acme_msgs[0].sequence, 2);
    }
}
