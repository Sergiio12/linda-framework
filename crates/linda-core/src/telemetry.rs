//! W3C Trace Context (`traceparent` / `tracestate`) and OpenTelemetry OTLP/JSON
//! span collection without external runtime dependencies.
//!
//! Designed so Linda services can propagate distributed traces across HTTP,
//! messaging outboxes, and background jobs on Windows 10, Linux, and macOS, and
//! export completed spans directly to any OpenTelemetry Collector
//! (`/v1/traces` OTLP/HTTP JSON, e.g. Jaeger, Grafana Tempo, or .NET Aspire
//! Dashboard on Windows 10).

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Standard W3C Trace Context header name (`00-<trace_id>-<span_id>-<flags>`).
pub const TRACEPARENT_HEADER: &str = "traceparent";
/// Standard W3C Trace Context vendor state header name.
pub const TRACESTATE_HEADER: &str = "tracestate";
/// Supported W3C Trace Context specification version (`00`).
pub const TRACEPARENT_VERSION: u8 = 0x00;

/// 128-bit W3C Trace Identifier (guaranteed non-zero).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TraceId([u8; 16]);

impl TraceId {
    /// Wraps raw bytes, returning `None` if all 16 bytes are zero (forbidden by W3C).
    pub const fn from_bytes(bytes: [u8; 16]) -> Option<Self> {
        let mut i = 0;
        let mut non_zero = false;
        while i < 16 {
            if bytes[i] != 0 {
                non_zero = true;
            }
            i += 1;
        }
        if non_zero {
            Some(Self(bytes))
        } else {
            None
        }
    }

    /// Parses a 32-character lowercase hex string per W3C Trace Context.
    pub fn parse_hex(hex: &str) -> Result<Self, TraceParseError> {
        if hex.len() != 32 {
            return Err(TraceParseError::InvalidTraceIdLength(hex.len()));
        }
        let mut out = [0u8; 16];
        decode_lowercase_hex(hex.as_bytes(), &mut out)
            .ok_or(TraceParseError::InvalidHexCharacters)?;
        Self::from_bytes(out).ok_or(TraceParseError::AllZeroTraceId)
    }

    /// Raw 16-byte representation.
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Lowercase 32-character hex representation.
    pub fn to_hex(&self) -> String {
        encode_lowercase_hex(&self.0)
    }
}

impl fmt::Debug for TraceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TraceId({})", self.to_hex())
    }
}

impl fmt::Display for TraceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// 64-bit W3C Span Identifier (guaranteed non-zero).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SpanId([u8; 8]);

impl SpanId {
    /// Wraps raw bytes, returning `None` if all 8 bytes are zero (forbidden by W3C).
    pub const fn from_bytes(bytes: [u8; 8]) -> Option<Self> {
        let mut i = 0;
        let mut non_zero = false;
        while i < 8 {
            if bytes[i] != 0 {
                non_zero = true;
            }
            i += 1;
        }
        if non_zero {
            Some(Self(bytes))
        } else {
            None
        }
    }

    /// Parses a 16-character lowercase hex string per W3C Trace Context.
    pub fn parse_hex(hex: &str) -> Result<Self, TraceParseError> {
        if hex.len() != 16 {
            return Err(TraceParseError::InvalidSpanIdLength(hex.len()));
        }
        let mut out = [0u8; 8];
        decode_lowercase_hex(hex.as_bytes(), &mut out)
            .ok_or(TraceParseError::InvalidHexCharacters)?;
        Self::from_bytes(out).ok_or(TraceParseError::AllZeroSpanId)
    }

    /// Raw 8-byte representation.
    pub const fn as_bytes(&self) -> &[u8; 8] {
        &self.0
    }

    /// Lowercase 16-character hex representation.
    pub fn to_hex(&self) -> String {
        encode_lowercase_hex(&self.0)
    }
}

impl fmt::Debug for SpanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SpanId({})", self.to_hex())
    }
}

impl fmt::Display for SpanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// 8-bit W3C trace flags (`0x01` = sampled).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TraceFlags(u8);

impl TraceFlags {
    /// Not sampled (`0x00`).
    pub const NONE: Self = Self(0x00);
    /// Sampled (`0x01`).
    pub const SAMPLED: Self = Self(0x01);

    /// Wraps a raw flag byte.
    pub const fn from_byte(byte: u8) -> Self {
        Self(byte)
    }

    /// Returns `true` when the `sampled` bit (`0x01`) is set.
    pub const fn is_sampled(self) -> bool {
        (self.0 & 0x01) != 0
    }

    /// Raw byte value.
    pub const fn as_byte(self) -> u8 {
        self.0
    }
}

/// Errors returned when parsing a W3C `traceparent` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceParseError {
    InvalidSegmentCount(usize),
    UnsupportedVersion(String),
    InvalidTraceIdLength(usize),
    InvalidSpanIdLength(usize),
    InvalidFlagsLength(usize),
    InvalidHexCharacters,
    AllZeroTraceId,
    AllZeroSpanId,
}

impl fmt::Display for TraceParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSegmentCount(n) => {
                write!(f, "traceparent expected 4 `-`-separated fields, found {n}")
            }
            Self::UnsupportedVersion(v) => write!(f, "unsupported traceparent version `{v}`"),
            Self::InvalidTraceIdLength(n) => {
                write!(f, "trace_id must be 32 hex chars, found {n}")
            }
            Self::InvalidSpanIdLength(n) => {
                write!(f, "span_id must be 16 hex chars, found {n}")
            }
            Self::InvalidFlagsLength(n) => {
                write!(f, "trace_flags must be 2 hex chars, found {n}")
            }
            Self::InvalidHexCharacters => {
                f.write_str("traceparent contains non-lowercase-hex characters")
            }
            Self::AllZeroTraceId => f.write_str("trace_id must not be all zeros"),
            Self::AllZeroSpanId => f.write_str("span_id must not be all zeros"),
        }
    }
}

impl std::error::Error for TraceParseError {}

/// Immutable W3C [`SpanContext`] propagated across process boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanContext {
    pub trace_id: TraceId,
    pub span_id: SpanId,
    pub trace_flags: TraceFlags,
    pub tracestate: Option<String>,
}

impl SpanContext {
    /// Parses a W3C `traceparent` header (`00-<trace_id>-<span_id>-<flags>`).
    pub fn parse_traceparent(header: &str) -> Result<Self, TraceParseError> {
        let trimmed = header.trim();
        let parts: Vec<&str> = trimmed.split('-').collect();
        if parts.len() != 4 {
            return Err(TraceParseError::InvalidSegmentCount(parts.len()));
        }
        if parts[0].len() != 2 {
            return Err(TraceParseError::UnsupportedVersion(parts[0].to_string()));
        }
        let mut ver = [0u8; 1];
        decode_lowercase_hex(parts[0].as_bytes(), &mut ver)
            .ok_or(TraceParseError::InvalidHexCharacters)?;
        if ver[0] == 0xff || ver[0] != TRACEPARENT_VERSION {
            return Err(TraceParseError::UnsupportedVersion(parts[0].to_string()));
        }
        let trace_id = TraceId::parse_hex(parts[1])?;
        let span_id = SpanId::parse_hex(parts[2])?;
        if parts[3].len() != 2 {
            return Err(TraceParseError::InvalidFlagsLength(parts[3].len()));
        }
        let mut flags = [0u8; 1];
        decode_lowercase_hex(parts[3].as_bytes(), &mut flags)
            .ok_or(TraceParseError::InvalidHexCharacters)?;

        Ok(Self {
            trace_id,
            span_id,
            trace_flags: TraceFlags::from_byte(flags[0]),
            tracestate: None,
        })
    }

    /// Attaches an optional W3C `tracestate` header value.
    pub fn with_tracestate(mut self, state: impl Into<String>) -> Self {
        let s = state.into();
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            self.tracestate = Some(trimmed.to_string());
        }
        self
    }

    /// Formats as a canonical W3C `traceparent` header value.
    pub fn to_traceparent(&self) -> String {
        format!(
            "00-{}-{}-{:02x}",
            self.trace_id.to_hex(),
            self.span_id.to_hex(),
            self.trace_flags.as_byte()
        )
    }
}

/// OpenTelemetry span classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanKind {
    Internal = 1,
    Server = 2,
    Client = 3,
    Producer = 4,
    Consumer = 5,
}

impl SpanKind {
    /// Numeric OTLP `SpanKind` enum value.
    pub const fn otlp_code(self) -> u8 {
        self as u8
    }
}

/// OpenTelemetry span completion status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpanStatus {
    Unset,
    Ok,
    Error { message: String },
}

impl SpanStatus {
    /// Numeric OTLP `StatusCode` (`0` = Unset, `1` = Ok, `2` = Error).
    pub const fn otlp_code(&self) -> u8 {
        match self {
            Self::Unset => 0,
            Self::Ok => 1,
            Self::Error { .. } => 2,
        }
    }
}

/// Strongly typed OpenTelemetry span attribute value.
#[derive(Debug, Clone, PartialEq)]
pub enum SpanAttributeValue {
    String(String),
    Int(i64),
    Bool(bool),
    Float(f64),
}

impl From<&str> for SpanAttributeValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<String> for SpanAttributeValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<i64> for SpanAttributeValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<bool> for SpanAttributeValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<f64> for SpanAttributeValue {
    fn from(value: f64) -> Self {
        Self::Float(value)
    }
}

/// Completed OpenTelemetry span record stored in [`Tracer`].
#[derive(Debug, Clone, PartialEq)]
pub struct SpanData {
    pub name: String,
    pub context: SpanContext,
    pub parent_span_id: Option<SpanId>,
    pub kind: SpanKind,
    pub start_unix_nanos: u64,
    pub end_unix_nanos: u64,
    pub attributes: Vec<(String, SpanAttributeValue)>,
    pub status: SpanStatus,
}

impl SpanData {
    /// Measured wall-clock duration of the span.
    pub fn duration(&self) -> Duration {
        Duration::from_nanos(self.end_unix_nanos.saturating_sub(self.start_unix_nanos))
    }
}

/// Lock-free SplitMix64-based ID generator seeded from process/time entropy.
struct IdGenerator {
    counter: AtomicU64,
    seed: u64,
}

impl IdGenerator {
    fn new() -> Self {
        let now_nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        let pid = u64::from(std::process::id());
        let seed = mix64(now_nanos ^ pid.rotate_left(32) ^ 0xd1b5_4a32_d192_ed03);
        Self {
            counter: AtomicU64::new(1),
            seed,
        }
    }

    fn next_trace_id(&self) -> TraceId {
        let seq = self.counter.fetch_add(1, Ordering::Relaxed);
        let hi = mix64(
            self.seed
                .wrapping_add(seq.wrapping_mul(0x9e37_79b9_7f4a_7c15)),
        );
        let lo = mix64(hi ^ seq.rotate_left(17) ^ 0xbf58_476d_1ce4_e5b9);
        let mut bytes = [0u8; 16];
        bytes[..8].copy_from_slice(&hi.to_be_bytes());
        bytes[8..].copy_from_slice(&lo.to_be_bytes());
        if bytes == [0u8; 16] {
            bytes[15] = 1;
        }
        TraceId(bytes)
    }

    fn next_span_id(&self) -> SpanId {
        let seq = self.counter.fetch_add(1, Ordering::Relaxed);
        let mut val = mix64(self.seed ^ seq.wrapping_mul(0x94d0_49bb_1331_11eb));
        if val == 0 {
            val = 1;
        }
        SpanId(val.to_be_bytes())
    }
}

const fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Bounded in-process OpenTelemetry tracer and OTLP/JSON exporter.
#[derive(Clone)]
pub struct Tracer {
    service_name: Arc<str>,
    service_version: Arc<str>,
    max_spans: usize,
    ids: Arc<IdGenerator>,
    completed: Arc<Mutex<VecDeque<SpanData>>>,
    dropped_spans: Arc<AtomicU64>,
}

impl fmt::Debug for Tracer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tracer")
            .field("service_name", &self.service_name)
            .field("service_version", &self.service_version)
            .field("max_spans", &self.max_spans)
            .finish()
    }
}

impl Tracer {
    /// Creates a new [`Tracer`] retaining up to `max_spans` completed spans in memory.
    pub fn new(
        service_name: impl Into<String>,
        service_version: impl Into<String>,
        max_spans: usize,
    ) -> Self {
        Self {
            service_name: Arc::from(service_name.into()),
            service_version: Arc::from(service_version.into()),
            max_spans: max_spans.max(1),
            ids: Arc::new(IdGenerator::new()),
            completed: Arc::new(Mutex::new(VecDeque::with_capacity(max_spans.min(1024)))),
            dropped_spans: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Service name attached to `service.name` in OTLP resource attributes.
    pub fn service_name(&self) -> &str {
        &self.service_name
    }

    /// Starts a new root span or child span inheriting `parent` when provided.
    pub fn start_span(
        &self,
        name: impl Into<String>,
        kind: SpanKind,
        parent: Option<&SpanContext>,
    ) -> ActiveSpan {
        let span_id = self.ids.next_span_id();
        let (trace_id, parent_span_id, trace_flags, tracestate) = match parent {
            Some(p) => (
                p.trace_id,
                Some(p.span_id),
                p.trace_flags,
                p.tracestate.clone(),
            ),
            None => (self.ids.next_trace_id(), None, TraceFlags::SAMPLED, None),
        };
        ActiveSpan {
            tracer: self.clone(),
            name: name.into(),
            context: SpanContext {
                trace_id,
                span_id,
                trace_flags,
                tracestate,
            },
            parent_span_id,
            kind,
            start_unix_nanos: unix_time_nanos(),
            attributes: Vec::new(),
            status: SpanStatus::Unset,
            finished: false,
        }
    }

    /// Snapshot of currently buffered completed spans in chronological order.
    pub fn completed_spans(&self) -> Vec<SpanData> {
        let guard = self.completed.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().cloned().collect()
    }

    /// Drains all buffered spans for batch OTLP export.
    pub fn drain_spans(&self) -> Vec<SpanData> {
        let mut guard = self.completed.lock().unwrap_or_else(|e| e.into_inner());
        guard.drain(..).collect()
    }

    /// Number of oldest spans evicted when the ring buffer reached `max_spans`.
    pub fn dropped_spans(&self) -> u64 {
        self.dropped_spans.load(Ordering::Acquire)
    }

    /// Renders buffered spans as an OpenTelemetry **OTLP/HTTP JSON** payload
    /// (`ExportTraceServiceRequest`, `/v1/traces`).
    pub fn render_otlp_traces_json(&self) -> String {
        let spans = self.completed_spans();
        render_otlp_payload(&self.service_name, &self.service_version, &spans)
    }

    fn record(&self, span: SpanData) {
        if !span.context.trace_flags.is_sampled() {
            return;
        }
        let mut guard = self.completed.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= self.max_spans {
            guard.pop_front();
            self.dropped_spans.fetch_add(1, Ordering::AcqRel);
        }
        guard.push_back(span);
    }
}

/// RAII span handle that records itself in [`Tracer`] on [`ActiveSpan::end`] or [`Drop`].
pub struct ActiveSpan {
    tracer: Tracer,
    name: String,
    context: SpanContext,
    parent_span_id: Option<SpanId>,
    kind: SpanKind,
    start_unix_nanos: u64,
    attributes: Vec<(String, SpanAttributeValue)>,
    status: SpanStatus,
    finished: bool,
}

impl ActiveSpan {
    /// Immutable [`SpanContext`] for W3C `traceparent` propagation to downstream calls.
    pub fn context(&self) -> &SpanContext {
        &self.context
    }

    /// Attaches a typed key-value attribute to the span.
    pub fn set_attribute(&mut self, key: impl Into<String>, value: impl Into<SpanAttributeValue>) {
        self.attributes.push((key.into(), value.into()));
    }

    /// Marks the span status (`Ok` or `Error`).
    pub fn set_status(&mut self, status: SpanStatus) {
        self.status = status;
    }

    /// Explicitly finishes and records the span.
    pub fn end(mut self) {
        self.finish_inner();
    }

    fn finish_inner(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let end_nanos = unix_time_nanos().max(self.start_unix_nanos);
        let data = SpanData {
            name: std::mem::take(&mut self.name),
            context: self.context.clone(),
            parent_span_id: self.parent_span_id,
            kind: self.kind,
            start_unix_nanos: self.start_unix_nanos,
            end_unix_nanos: end_nanos,
            attributes: std::mem::take(&mut self.attributes),
            status: self.status.clone(),
        };
        self.tracer.record(data);
    }
}

impl Drop for ActiveSpan {
    fn drop(&mut self) {
        self.finish_inner();
    }
}

fn unix_time_nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

fn render_otlp_payload(service_name: &str, service_version: &str, spans: &[SpanData]) -> String {
    let mut out = String::from("{\"resourceSpans\":[{\"resource\":{\"attributes\":[");
    out.push_str("{\"key\":\"service.name\",\"value\":{\"stringValue\":");
    push_json_str(&mut out, service_name);
    out.push_str("}},{\"key\":\"service.version\",\"value\":{\"stringValue\":");
    push_json_str(&mut out, service_version);
    out.push_str("}},{\"key\":\"telemetry.sdk.name\",\"value\":{\"stringValue\":\"linda-core\"}}");
    out.push_str("]},\"scopeSpans\":[{\"scope\":{\"name\":\"linda.telemetry\",\"version\":");
    push_json_str(&mut out, service_version);
    out.push_str("},\"spans\":[");

    for (idx, span) in spans.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"traceId\":\"");
        out.push_str(&span.context.trace_id.to_hex());
        out.push_str("\",\"spanId\":\"");
        out.push_str(&span.context.span_id.to_hex());
        out.push('"');
        if let Some(parent) = span.parent_span_id {
            out.push_str(",\"parentSpanId\":\"");
            out.push_str(&parent.to_hex());
            out.push('"');
        }
        out.push_str(",\"name\":");
        push_json_str(&mut out, &span.name);
        out.push_str(&format!(
            ",\"kind\":{},\"startTimeUnixNano\":\"{}\",\"endTimeUnixNano\":\"{}\",\"attributes\":[",
            span.kind.otlp_code(),
            span.start_unix_nanos,
            span.end_unix_nanos
        ));
        for (a_idx, (k, v)) in span.attributes.iter().enumerate() {
            if a_idx > 0 {
                out.push(',');
            }
            out.push_str("{\"key\":");
            push_json_str(&mut out, k);
            out.push_str(",\"value\":");
            match v {
                SpanAttributeValue::String(s) => {
                    out.push_str("{\"stringValue\":");
                    push_json_str(&mut out, s);
                    out.push('}');
                }
                SpanAttributeValue::Int(n) => {
                    out.push_str(&format!("{{\"intValue\":\"{n}\"}}"));
                }
                SpanAttributeValue::Bool(b) => {
                    out.push_str(&format!("{{\"boolValue\":{b}}}"));
                }
                SpanAttributeValue::Float(fl) => {
                    let safe = if fl.is_finite() { *fl } else { 0.0 };
                    out.push_str(&format!("{{\"doubleValue\":{safe}}}"));
                }
            }
            out.push('}');
        }
        out.push_str("],\"status\":{\"code\":");
        out.push_str(&span.status.otlp_code().to_string());
        if let SpanStatus::Error { message } = &span.status {
            out.push_str(",\"message\":");
            push_json_str(&mut out, message);
        }
        out.push_str("}}");
    }

    out.push_str("]}]}]}");
    out
}

fn push_json_str(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn decode_lowercase_hex(src: &[u8], dst: &mut [u8]) -> Option<()> {
    if src.len() != dst.len() * 2 {
        return None;
    }
    for (i, slot) in dst.iter_mut().enumerate() {
        let hi = hex_nibble_lower(src[i * 2])?;
        let lo = hex_nibble_lower(src[i * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Some(())
}

const fn hex_nibble_lower(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

fn encode_lowercase_hex(bytes: &[u8]) -> String {
    const LUT: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(LUT[(b >> 4) as usize] as char);
        out.push(LUT[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_round_trips_w3c_traceparent_strictly() {
        let raw = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let ctx = SpanContext::parse_traceparent(raw).expect("valid W3C traceparent");
        assert!(ctx.trace_flags.is_sampled());
        assert_eq!(ctx.to_traceparent(), raw);

        // Reject all-zero trace_id, all-zero span_id, uppercase hex, and bad version.
        assert_eq!(
            SpanContext::parse_traceparent(
                "00-00000000000000000000000000000000-00f067aa0ba902b7-01"
            ),
            Err(TraceParseError::AllZeroTraceId)
        );
        assert_eq!(
            SpanContext::parse_traceparent(
                "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01"
            ),
            Err(TraceParseError::AllZeroSpanId)
        );
        assert_eq!(
            SpanContext::parse_traceparent(
                "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01"
            ),
            Err(TraceParseError::InvalidHexCharacters)
        );
        assert!(matches!(
            SpanContext::parse_traceparent(
                "ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"
            ),
            Err(TraceParseError::UnsupportedVersion(_))
        ));
    }

    #[test]
    fn tracer_links_parent_child_spans_and_exports_valid_otlp_json() {
        let tracer = Tracer::new("billing-api", "0.1.0", 2);
        let incoming = SpanContext::parse_traceparent(
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
        )
        .unwrap();

        let mut server_span =
            tracer.start_span("POST /api/v1/invoices", SpanKind::Server, Some(&incoming));
        server_span.set_attribute("http.request.method", "POST");
        server_span.set_attribute("http.response.status_code", 201_i64);
        let child_parent = server_span.context().clone();
        {
            let mut db_span =
                tracer.start_span("INSERT invoices", SpanKind::Client, Some(&child_parent));
            db_span.set_attribute("db.system", "postgresql");
            db_span.set_status(SpanStatus::Ok);
        }
        server_span.set_status(SpanStatus::Ok);
        server_span.end();

        let spans = tracer.completed_spans();
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].context.trace_id, incoming.trace_id);
        assert_eq!(spans[0].parent_span_id, Some(child_parent.span_id));
        assert_eq!(spans[1].parent_span_id, Some(incoming.span_id));

        let otlp = tracer.render_otlp_traces_json();
        assert!(otlp.contains("\"resourceSpans\""));
        assert!(otlp.contains("\"service.name\""));
        assert!(otlp.contains("\"billing-api\""));
        assert!(otlp.contains("\"traceId\":\"4bf92f3577b34da6a3ce929d0e0e4736\""));

        // Ring buffer cap evicts oldest when full.
        tracer.start_span("extra", SpanKind::Internal, None).end();
        assert_eq!(tracer.completed_spans().len(), 2);
        assert_eq!(tracer.dropped_spans(), 1);
    }
}
