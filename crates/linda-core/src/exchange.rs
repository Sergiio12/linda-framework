//! A bounded record of the HTTP exchanges an application has served.
//!
//! Linda's counterpart of Spring Boot's `/actuator/httpexchanges`: the actuator
//! layer built on this calls [`ExchangeRecorder::record`] after every response, and
//! the endpoint reads [`ExchangeRecorder::exchanges`] back.
//!
//! ```no_run
//! use linda_core::{ExchangeRecorder, HttpExchange};
//!
//! let recorder = ExchangeRecorder::new(100);
//! recorder.record(
//!     HttpExchange::now("GET", "/pets?species=cat", 200, 1_500)
//!         .with_request_header("accept", "application/json")
//!         .with_response_header("content-type", "application/json"),
//! );
//! assert_eq!(recorder.exchanges()[0].status, 200);
//! ```
//!
//! Nothing here depends on an HTTP stack: an exchange is plain data, so the
//! recorder can be shared by any server and its behaviour is testable on its own.
//! Recording is a ring buffer — the newest exchange never fails to be stored
//! because the buffer is full; the oldest one makes room and is counted in
//! [`ExchangeRecorder::dropped`] instead.
//!
//! Headers are the one part of an exchange that routinely carries credentials, so
//! they are masked on the way in ([`HttpExchange::with_request_header`] and
//! friends), exactly like configuration values elsewhere in the framework: the
//! recorder never holds a value it would have to remember not to print.

use crate::property_sources::{is_sensitive, MASKED_VALUE};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Header names masked whatever [`is_sensitive`] says.
///
/// A session cookie and a bearer token are credentials even though the names
/// `cookie` and `authorization` contain none of the markers, so the two lists are
/// consulted together.
const SENSITIVE_HEADERS: [&str; 5] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
];

/// Whether a header name carries a credential that must not be reported.
pub fn is_sensitive_header(name: &str) -> bool {
    let normalized = name.to_ascii_lowercase();
    is_sensitive(&normalized) || SENSITIVE_HEADERS.contains(&normalized.as_str())
}

/// The value to report for a header, masked when its name looks like a credential.
pub fn masked_header_value(name: &str, value: &str) -> String {
    if is_sensitive_header(name) {
        MASKED_VALUE.to_owned()
    } else {
        value.to_owned()
    }
}

/// One request and the response it produced.
///
/// Everything is plain data and the timestamps are integers, so an exchange can be
/// compared, serialized, or stored anywhere without an HTTP stack in sight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpExchange {
    /// Start of the exchange, as milliseconds since the Unix epoch.
    pub timestamp_millis: u64,
    /// HTTP method, as received (`GET`).
    pub method: String,
    /// Request target: the path and its query string (`/pets?species=cat`).
    pub uri: String,
    /// Status code of the response.
    pub status: u16,
    /// How long the exchange took, in microseconds.
    pub duration_micros: u64,
    /// Request headers, in the order they were added, credentials masked.
    pub request_headers: Vec<(String, String)>,
    /// Response headers, in the order they were added, credentials masked.
    pub response_headers: Vec<(String, String)>,
}

impl HttpExchange {
    /// Builds an exchange from the parts a server always has.
    ///
    /// `duration_micros` is the whole exchange — from the request being read to the
    /// response being handed back — which is what a client waits for.
    pub fn new(
        method: impl Into<String>,
        uri: impl Into<String>,
        status: u16,
        duration_micros: u64,
    ) -> Self {
        Self::at(now_millis(), method, uri, status, duration_micros)
    }

    /// [`HttpExchange::new`] with the current instant.
    pub fn now(
        method: impl Into<String>,
        uri: impl Into<String>,
        status: u16,
        duration_micros: u64,
    ) -> Self {
        Self::new(method, uri, status, duration_micros)
    }

    /// [`HttpExchange::new`] with an explicit timestamp, for tests and replays.
    pub fn at(
        timestamp_millis: u64,
        method: impl Into<String>,
        uri: impl Into<String>,
        status: u16,
        duration_micros: u64,
    ) -> Self {
        Self {
            timestamp_millis,
            method: method.into(),
            uri: uri.into(),
            status,
            duration_micros,
            request_headers: Vec::new(),
            response_headers: Vec::new(),
        }
    }

    /// Adds a request header, masking its value when the name looks sensitive.
    pub fn with_request_header(
        mut self,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        let name = name.into();
        let value = masked_header_value(&name, &value.into());
        self.request_headers.push((name, value));
        self
    }

    /// Adds a response header, masking its value when the name looks sensitive.
    pub fn with_response_header(
        mut self,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        let name = name.into();
        let value = masked_header_value(&name, &value.into());
        self.response_headers.push((name, value));
        self
    }

    /// Duration in milliseconds, with the sub-millisecond part kept as a fraction.
    ///
    /// `1_500` microseconds are `1.5` milliseconds, which is the number a client
    /// thinks in; the integer microseconds stay available in
    /// [`HttpExchange::duration_micros`].
    pub fn duration_millis(&self) -> f64 {
        self.duration_micros as f64 / 1_000.0
    }

    /// Duration as an ISO-8601 duration, the shape Spring Boot reports.
    ///
    /// Microseconds are the smallest unit, so `1_500` becomes `PT0.0015S` and a
    /// whole second becomes `PT1S`; that keeps the value exact rather than rounding
    /// a fast endpoint to `PT0S`.
    pub fn duration_iso8601(&self) -> String {
        duration_iso8601(self.duration_micros)
    }

    /// Whether the response status is a client or server error.
    pub fn is_error(&self) -> bool {
        !(200..400).contains(&self.status)
    }

    /// [`format_timestamp`] of [`HttpExchange::timestamp_millis`].
    pub fn timestamp(&self) -> String {
        format_timestamp(self.timestamp_millis)
    }

    /// The method and target as one label, for a table (`GET /pets?species=cat`).
    pub fn label(&self) -> String {
        format!("{} {}", self.method, self.uri)
    }
}

/// Milliseconds since the Unix epoch.
///
/// A clock before the epoch — only reachable with a set system clock — reports `0`
/// rather than panicking: a diagnostic endpoint must not be the thing that breaks
/// an application.
pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

/// Milliseconds since the Unix epoch for a [`SystemTime`], saturating at the epoch.
///
/// A [`SystemTime`] before 1970 cannot be published as a "millis" field with the
/// shape the rest of the payload uses, so it is reported as `0`; the ISO-8601
/// variant keeps the real instant, because it is a string.
pub fn millis_of_system_time(moment: std::time::SystemTime) -> u64 {
    match moment.duration_since(std::time::UNIX_EPOCH) {
        Ok(elapsed) => elapsed.as_millis().min(u64::MAX as u128) as u64,
        Err(_) => 0,
    }
}

/// [`format_timestamp`] for a [`SystemTime`].
pub fn format_timestamp_of(moment: std::time::SystemTime) -> String {
    // An instant before the epoch keeps its sign here so the string is not a
    // different date than the one the caller passed.
    let millis = match moment.duration_since(std::time::UNIX_EPOCH) {
        Ok(elapsed) => elapsed.as_millis().min(i64::MAX as u128) as i64,
        Err(error) => -(error.duration().as_millis().min(i64::MAX as u128) as i64),
    };
    if millis >= 0 {
        format_timestamp(millis as u64)
    } else {
        format!(
            "-{}",
            format_timestamp((-millis) as u64).trim_start_matches('-')
        )
    }
}

/// Formats milliseconds since the Unix epoch as an ISO-8601 UTC timestamp.
///
/// The shape is the one Spring Boot reports and the one every log aggregator
/// parses: `2026-10-08T07:31:44.123Z`. The date comes from the civil calendar
/// algorithm for days since the epoch, so leap years are handled without a lookup
/// table, and the fraction is always three digits.
pub fn format_timestamp(millis: u64) -> String {
    const MILLIS_PER_DAY: u64 = 86_400_000;
    let days = (millis / MILLIS_PER_DAY) as i64;
    let rest = millis % MILLIS_PER_DAY;
    let (year, month, day) = civil_from_days(days);
    let hour = rest / 3_600_000;
    let minute = (rest % 3_600_000) / 60_000;
    let second = (rest % 60_000) / 1_000;
    let fraction = rest % 1_000;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{fraction:03}Z")
}

/// Days since 1970-01-01 as a `(year, month, day)` civil date.
///
/// Howard Hinnant's `civil_from_days`: the epoch sits on a 400-year cycle boundary,
/// so shifting by 719 468 days lands the computation in a March-based year where
/// the leap day is the last day of the year.
fn civil_from_days(days: i64) -> (i64, u64, u64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    // January and February belong to the previous March-based year.
    let year = year_of_era as i64 + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

/// Keeps the last `capacity` exchanges, newest last.
///
/// Cloning is cheap and shares state, so the recorder can live in the actuator
/// layer and in the endpoint that reads it at the same time.
#[derive(Clone)]
pub struct ExchangeRecorder {
    state: Arc<RecorderState>,
}

struct RecorderState {
    capacity: usize,
    exchanges: parking_lot::Mutex<VecDeque<HttpExchange>>,
    /// Exchanges evicted because the buffer was full; the record is never partial.
    dropped: AtomicU64,
}

impl std::fmt::Debug for ExchangeRecorder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExchangeRecorder")
            .field("capacity", &self.capacity())
            .field("len", &self.len())
            .field("dropped", &self.dropped())
            .finish()
    }
}

impl ExchangeRecorder {
    /// Creates a recorder that keeps at most `capacity` exchanges.
    ///
    /// A capacity of `0` records nothing, which is a valid way to switch the
    /// endpoint off without removing the layer.
    pub fn new(capacity: usize) -> Self {
        Self {
            state: Arc::new(RecorderState {
                capacity,
                exchanges: parking_lot::Mutex::new(VecDeque::with_capacity(capacity.min(4_096))),
                dropped: AtomicU64::new(0),
            }),
        }
    }

    /// Stores one exchange, making room by dropping the oldest when full.
    pub fn record(&self, exchange: HttpExchange) {
        if self.state.capacity == 0 {
            return;
        }
        let mut exchanges = self.state.exchanges.lock();
        if exchanges.len() == self.state.capacity {
            exchanges.pop_front();
            self.state.dropped.fetch_add(1, Ordering::Relaxed);
        }
        exchanges.push_back(exchange);
    }

    /// Stores an exchange built from its parts, in one call.
    pub fn record_parts(
        &self,
        method: impl Into<String>,
        uri: impl Into<String>,
        status: u16,
        duration_micros: u64,
    ) -> HttpExchange {
        let exchange = HttpExchange::new(method, uri, status, duration_micros);
        self.record(exchange.clone());
        exchange
    }

    /// Every exchange kept, oldest first.
    pub fn exchanges(&self) -> Vec<HttpExchange> {
        self.state.exchanges.lock().iter().cloned().collect()
    }

    /// The `limit` most recent exchanges, newest first.
    ///
    /// This is the order an operator reads: the last request is the one being
    /// investigated, and `limit` bounds what a single response carries.
    pub fn latest(&self, limit: usize) -> Vec<HttpExchange> {
        let exchanges = self.state.exchanges.lock();
        exchanges.iter().rev().take(limit).cloned().collect()
    }

    /// How many exchanges are kept right now.
    pub fn len(&self) -> usize {
        self.state.exchanges.lock().len()
    }

    /// Reports whether nothing is kept.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The most this recorder ever keeps.
    pub fn capacity(&self) -> usize {
        self.state.capacity
    }

    /// How many exchanges were dropped to make room since it was created.
    pub fn dropped(&self) -> u64 {
        self.state.dropped.load(Ordering::Relaxed)
    }

    /// Forgets every exchange, keeping the dropped counter.
    pub fn clear(&self) {
        self.state.exchanges.lock().clear();
    }

    /// How many of the kept exchanges were errors, and how many were not.
    ///
    /// The two numbers summarise a recorder for a footer or a health check without
    /// shipping every exchange through the wire.
    pub fn error_counts(&self) -> (usize, usize) {
        let exchanges = self.state.exchanges.lock();
        let errors = exchanges
            .iter()
            .filter(|exchange| exchange.is_error())
            .count();
        (errors, exchanges.len() - errors)
    }
}

impl Default for ExchangeRecorder {
    /// A recorder for 100 exchanges, enough for a panel and small enough to hold.
    fn default() -> Self {
        Self::new(100)
    }
}

/// Turns a duration into microseconds, saturating instead of wrapping.
///
/// An exchange longer than 584 000 years is not a case worth failing on.
/// Renders a duration in microseconds as an ISO-8601 duration.
///
/// `1_500` becomes `PT0.0015S`, a whole second `PT1S`, and `61_000_000` `PT61S`:
/// the smallest unit is the microsecond, so a fast step is not rounded away to
/// `PT0S`. Both `/actuator/httpexchanges` and `/actuator/startup` report their
/// durations this way, and they share this one function so they cannot disagree.
pub fn duration_iso8601(micros: u64) -> String {
    let seconds = micros / 1_000_000;
    let fraction = micros % 1_000_000;
    if fraction == 0 {
        return format!("PT{seconds}S");
    }
    let fraction = format!("{fraction:06}").trim_end_matches('0').to_owned();
    if seconds == 0 {
        return format!("PT0.{fraction}S");
    }
    format!("PT{seconds}.{fraction}S")
}

pub fn duration_micros(duration: Duration) -> u64 {
    duration.as_micros().min(u64::MAX as u128) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange(status: u16) -> HttpExchange {
        HttpExchange::at(1_700_000_000_000, "GET", "/pets", status, 1_500)
    }

    #[test]
    fn the_iso_duration_keeps_microseconds_and_drops_trailing_zeroes() {
        for (micros, expected) in [
            (0, "PT0S"),
            (1, "PT0.000001S"),
            (1_500, "PT0.0015S"),
            (12_345, "PT0.012345S"),
            (100_000, "PT0.1S"),
            (999_999, "PT0.999999S"),
            (1_000_000, "PT1S"),
            (1_500_000, "PT1.5S"),
            (61_000_000, "PT61S"),
        ] {
            assert_eq!(duration_iso8601(micros), expected, "{micros} us");
        }
        // The method and the free function are the same rendering.
        let exchange = HttpExchange::at(1, "GET", "/pets", 200, 1_500);
        assert_eq!(exchange.duration_iso8601(), duration_iso8601(1_500));
    }

    #[test]
    fn an_exchange_is_plain_data() {
        let exchange = HttpExchange::at(42, "POST", "/pets", 201, 900)
            .with_request_header("content-type", "application/json")
            .with_response_header("location", "/pets/7");

        assert_eq!(exchange.timestamp_millis, 42);
        assert_eq!(exchange.method, "POST");
        assert_eq!(exchange.uri, "/pets");
        assert_eq!(exchange.status, 201);
        assert_eq!(exchange.duration_micros, 900);
        assert_eq!(
            exchange.request_headers,
            vec![("content-type".to_owned(), "application/json".to_owned())]
        );
        assert_eq!(
            exchange.response_headers,
            vec![("location".to_owned(), "/pets/7".to_owned())]
        );
        assert_eq!(exchange.label(), "POST /pets");
        assert!(!exchange.is_error(), "201 is a success");
        assert_eq!(exchange.duration_millis(), 0.9);
    }

    #[test]
    fn errors_are_the_status_codes_a_client_would_complain_about() {
        for status in [200, 201, 204, 301, 304, 399] {
            assert!(!exchange(status).is_error(), "{status} is not an error");
        }
        for status in [400, 401, 404, 422, 500, 503] {
            assert!(exchange(status).is_error(), "{status} is an error");
        }
    }

    #[test]
    fn headers_with_credentials_are_masked_on_the_way_in() {
        let exchange = HttpExchange::at(1, "GET", "/", 200, 10)
            .with_request_header("authorization", "Bearer abc123")
            .with_request_header("cookie", "session=xyz")
            .with_request_header("x-api-key", "k-9")
            .with_request_header("proxy-authorization", "Basic dXNlcg==")
            .with_request_header("Authorization", "Bearer otra")
            .with_request_header("x-session-token", "t-1")
            .with_request_header("accept", "application/json")
            .with_response_header("set-cookie", "session=xyz; HttpOnly")
            .with_response_header("content-type", "application/json");

        assert_eq!(
            exchange.request_headers,
            vec![
                ("authorization".to_owned(), MASKED_VALUE.to_owned()),
                ("cookie".to_owned(), MASKED_VALUE.to_owned()),
                ("x-api-key".to_owned(), MASKED_VALUE.to_owned()),
                ("proxy-authorization".to_owned(), MASKED_VALUE.to_owned()),
                // Case does not matter: the name is matched lowercased.
                ("Authorization".to_owned(), MASKED_VALUE.to_owned()),
                // The configuration markers still apply to header names.
                ("x-session-token".to_owned(), MASKED_VALUE.to_owned()),
                ("accept".to_owned(), "application/json".to_owned()),
            ]
        );
        assert_eq!(
            exchange.response_headers,
            vec![
                ("set-cookie".to_owned(), MASKED_VALUE.to_owned()),
                ("content-type".to_owned(), "application/json".to_owned()),
            ]
        );
        assert!(is_sensitive_header("Set-Cookie"));
        assert!(is_sensitive_header("X-Secret"));
        assert!(!is_sensitive_header("content-length"));
        assert_eq!(masked_header_value("content-length", "12"), "12");
    }

    #[test]
    fn a_write_only_field_never_appears_masked_by_accident() {
        // `with_*_header` takes anything that converts; a value that happens to look
        // like a mask is kept as it is when the name is harmless.
        let exchange = HttpExchange::at(1, "GET", "/", 200, 0)
            .with_request_header("x-note", MASKED_VALUE.to_owned());
        assert_eq!(
            exchange.request_headers,
            vec![("x-note".to_owned(), MASKED_VALUE.to_owned())],
            "the value was already the mask, and that is what it stays"
        );
    }

    #[test]
    fn durations_are_reported_the_way_spring_boot_does() {
        for (micros, expected) in [
            (0, "PT0S"),
            (1, "PT0.000001S"),
            (1_500, "PT0.0015S"),
            (12_345, "PT0.012345S"),
            (1_000_000, "PT1S"),
            (1_500_000, "PT1.5S"),
            (61_000_000, "PT61S"),
        ] {
            let exchange = HttpExchange::at(0, "GET", "/", 200, micros);
            assert_eq!(exchange.duration_iso8601(), expected, "{micros} us");
        }
    }

    #[test]
    fn timestamps_are_iso_8601_in_utc() {
        for (millis, expected) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (1, "1970-01-01T00:00:00.001Z"),
            (999, "1970-01-01T00:00:00.999Z"),
            (1_000, "1970-01-01T00:00:01.000Z"),
            (86_399_999, "1970-01-01T23:59:59.999Z"),
            (86_400_000, "1970-01-02T00:00:00.000Z"),
            // A leap day, the case a hand-rolled 365-day calendar gets wrong.
            (1_709_164_800_000, "2024-02-29T00:00:00.000Z"),
            // A century that is not a leap year.
            (4_102_444_800_000, "2100-01-01T00:00:00.000Z"),
            // The Instant the rest of the suite uses.
            (1_700_000_000_000, "2023-11-14T22:13:20.000Z"),
        ] {
            assert_eq!(format_timestamp(millis), expected, "{millis} ms");
        }
        // A day that starts a month, checked against the system clock's answer.
        assert_eq!(
            format_timestamp(1_725_177_599_000),
            "2024-09-01T07:59:59.000Z"
        );
        assert_eq!(
            format_timestamp(1_732_000_000_000),
            "2024-11-19T07:06:40.000Z"
        );
    }

    #[test]
    fn an_exchange_reports_its_own_timestamp() {
        let exchange = HttpExchange::at(1_700_000_000_123, "GET", "/", 200, 0);
        assert_eq!(exchange.timestamp(), "2023-11-14T22:13:20.123Z");
    }

    #[test]
    fn a_recorder_keeps_the_last_exchanges_in_order() {
        let recorder = ExchangeRecorder::new(3);
        for index in 0..5 {
            recorder.record_parts("GET", format!("/pets/{index}"), 200, index * 100);
        }

        let kept = recorder.exchanges();
        assert_eq!(kept.len(), 3);
        assert_eq!(
            kept.iter()
                .map(|exchange| exchange.uri.as_str())
                .collect::<Vec<_>>(),
            vec!["/pets/2", "/pets/3", "/pets/4"],
            "oldest first, and the two oldest made room"
        );
        assert_eq!(recorder.dropped(), 2);
        assert_eq!(recorder.len(), 3);
        assert!(!recorder.is_empty());
        assert_eq!(recorder.capacity(), 3);

        // The panel reads the other way round and bounds the answer.
        assert_eq!(
            recorder
                .latest(2)
                .iter()
                .map(|exchange| exchange.uri.as_str())
                .collect::<Vec<_>>(),
            vec!["/pets/4", "/pets/3"]
        );
        assert_eq!(recorder.latest(99).len(), 3, "asking for more returns all");
    }

    #[test]
    fn recording_is_never_partial_and_zero_capacity_records_nothing() {
        let recorder = ExchangeRecorder::new(2);
        recorder.record(exchange(500));
        recorder.record(exchange(200));
        recorder.record(exchange(404));

        // The head of the buffer gave way, but every stored exchange is whole.
        let kept = recorder.exchanges();
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().all(|exchange| exchange.uri == "/pets"));
        assert!(kept
            .iter()
            .all(|exchange| exchange.duration_micros == 1_500));

        let off = ExchangeRecorder::new(0);
        off.record(exchange(200));
        assert!(off.is_empty());
        assert_eq!(off.dropped(), 0, "nothing was dropped: nothing was taken");
    }

    #[test]
    fn clearing_keeps_the_counters_honest() {
        let recorder = ExchangeRecorder::new(2);
        for _ in 0..4 {
            recorder.record(exchange(200));
        }
        assert_eq!(recorder.dropped(), 2);

        recorder.clear();

        assert!(recorder.is_empty());
        assert_eq!(
            recorder.dropped(),
            2,
            "the dropped count is history, not a gauge"
        );
        recorder.record(exchange(500));
        assert_eq!(recorder.len(), 1);
    }

    #[test]
    fn summary_counts_separate_errors_from_successes() {
        let recorder = ExchangeRecorder::new(10);
        for status in [200, 201, 204, 404, 500] {
            recorder.record(exchange(status));
        }
        assert_eq!(recorder.error_counts(), (2, 3));

        recorder.clear();
        recorder.record(exchange(301));
        assert_eq!(recorder.error_counts(), (0, 1));
    }

    #[test]
    fn cloning_shares_one_buffer() {
        let recorder = ExchangeRecorder::new(4);
        let clone = recorder.clone();

        clone.record(exchange(200));

        assert_eq!(recorder.len(), 1, "the clone is the same recorder");
        assert_eq!(recorder.exchanges(), clone.exchanges());
        assert_eq!(recorder.capacity(), clone.capacity());
    }

    #[test]
    fn timestamps_are_milliseconds_since_the_epoch() {
        let before = now_millis();
        let exchange = HttpExchange::now("GET", "/", 200, 0);
        let after = now_millis();

        assert!(exchange.timestamp_millis >= before);
        assert!(exchange.timestamp_millis <= after);
        // The epoch itself is 1970, so any real clock is far past it.
        assert!(before > 1_600_000_000_000, "the sandbox clock is set");
    }

    #[test]
    fn durations_from_an_instant_saturate_instead_of_wrapping() {
        assert_eq!(duration_micros(Duration::from_micros(1_500)), 1_500);
        assert_eq!(duration_micros(Duration::from_secs(2)), 2_000_000);
        assert_eq!(duration_micros(Duration::from_secs(u64::MAX)), u64::MAX);
    }

    #[test]
    fn the_default_recorder_is_the_one_a_panel_wants() {
        let recorder = ExchangeRecorder::default();
        assert_eq!(recorder.capacity(), 100);
        assert!(recorder.is_empty());
        assert_eq!(recorder.dropped(), 0);
        // `Debug` reports the state without walking the buffer.
        let rendered = format!("{recorder:?}");
        assert!(rendered.contains("capacity: 100"), "{rendered}");
    }
}
