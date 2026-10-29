//! Structured RFC-8259 JSONL log sink and Windows 10 Event Viewer (`eventcreate.exe` /
//! PowerShell `Application` log) operational bridge with automatic credential scrubbing.
//!
//! Extends [`crate::logging::LogSink`] following the Open/Closed Principle without
//! coupling core `LogRegistry` filtering to serialization or OS-specific transports.

use crate::architecture::{redact_connection_url, Clock, SystemClock};
use crate::logging::{LogLevel, LogRecord, LogSink};
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

/// Scrubs connection URLs (`postgres://`, `mysql://`, `mariadb://`, `mssql://`,
/// `oracle://`, `redis://`, `rediss://`) and ADO.NET `Password=...;` / `Pwd=...;`
/// segments embedded inside free-form log messages.
pub fn scrub_embedded_secrets(message: &str) -> String {
    let mut tokens_out = Vec::new();
    for word in message.split_whitespace() {
        let trimmed =
            word.trim_matches(|c: char| matches!(c, ',' | '(' | ')' | '[' | ']' | '"' | '\''));
        if is_connection_token(trimmed) {
            let redacted = redact_connection_url(trimmed);
            tokens_out.push(word.replace(trimmed, &redacted));
        } else {
            tokens_out.push(redact_ado_kv_in_token(word));
        }
    }
    if tokens_out.is_empty() {
        String::new()
    } else {
        tokens_out.join(" ")
    }
}

fn is_connection_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    [
        "postgres://",
        "postgresql://",
        "mysql://",
        "mariadb://",
        "mssql://",
        "sqlserver://",
        "oracle://",
        "redis://",
        "rediss://",
    ]
    .iter()
    .any(|scheme| lower.starts_with(scheme))
}

fn redact_ado_kv_in_token(token: &str) -> String {
    if !token.contains('=') {
        return token.to_owned();
    }
    let mut parts = Vec::new();
    for segment in token.split(';') {
        if let Some((k, _v)) = segment.split_once('=') {
            let lower_k = k.trim().to_ascii_lowercase();
            if matches!(
                lower_k.as_str(),
                "password" | "pwd" | "secret" | "apikey" | "api_key" | "token"
            ) {
                parts.push(format!("{k}=***"));
                continue;
            }
        }
        parts.push(segment.to_owned());
    }
    parts.join(";")
}

/// RFC-8259 newline-delimited JSON (`JSONL`) [`LogSink`] with credential redaction.
pub struct JsonLineSink {
    service_name: String,
    environment_name: String,
    redact_secrets: bool,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for JsonLineSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JsonLineSink")
            .field("service_name", &self.service_name)
            .field("environment_name", &self.environment_name)
            .field("redact_secrets", &self.redact_secrets)
            .finish()
    }
}

impl JsonLineSink {
    /// Creates a structured JSONL sink writing to standard output.
    pub fn stdout(service_name: impl Into<String>, environment_name: impl Into<String>) -> Self {
        Self::with_writer(service_name, environment_name, Box::new(io::stdout()))
    }

    /// Creates a structured JSONL sink writing to a custom thread-safe [`Write`] target.
    pub fn with_writer(
        service_name: impl Into<String>,
        environment_name: impl Into<String>,
        writer: Box<dyn Write + Send>,
    ) -> Self {
        Self {
            service_name: service_name.into(),
            environment_name: environment_name.into(),
            redact_secrets: true,
            writer: Arc::new(Mutex::new(writer)),
            clock: Arc::new(SystemClock),
        }
    }

    /// Overrides the clock used for `timestampMillis` (useful in deterministic tests).
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Enables or disables automatic secret scrubbing (`true` by default).
    pub const fn with_secret_redaction(mut self, enabled: bool) -> Self {
        self.redact_secrets = enabled;
        self
    }

    /// Formats one [`LogRecord`] as a single JSON object (without trailing newline).
    pub fn format_json_line(&self, record: &LogRecord) -> String {
        let ts = self.clock.now_millis();
        let clean_msg = if self.redact_secrets {
            scrub_embedded_secrets(&record.message)
        } else {
            record.message.clone()
        };
        format!(
            "{{\"timestampMillis\":{},\"level\":\"{}\",\"service\":\"{}\",\"environment\":\"{}\",\"target\":\"{}\",\"message\":\"{}\"}}",
            ts,
            record.level.as_str(),
            escape_json(&self.service_name),
            escape_json(&self.environment_name),
            escape_json(&record.target),
            escape_json(&clean_msg),
        )
    }
}

impl LogSink for JsonLineSink {
    fn emit(&self, record: &LogRecord) {
        let mut line = self.format_json_line(record);
        line.push('\n');
        let mut guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard.write_all(line.as_bytes());
    }
}

/// Canonical severity categories accepted by Windows 10 `eventcreate.exe` and Event Viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsEventSeverity {
    Information,
    Warning,
    Error,
}

impl WindowsEventSeverity {
    /// Flag value expected by `eventcreate.exe /T <TYPE>` on Windows 10.
    pub const fn eventcreate_flag(self) -> &'static str {
        match self {
            Self::Information => "INFORMATION",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
        }
    }

    /// `-EntryType` value expected by Windows PowerShell 5.1 `Write-EventLog`.
    pub const fn powershell_entry_type(self) -> &'static str {
        match self {
            Self::Information => "Information",
            Self::Warning => "Warning",
            Self::Error => "Error",
        }
    }
}

/// Sanitized Windows 10 Application Event Log entry ready for `eventcreate.exe` or PowerShell.
///
/// Note on Windows 10 `eventcreate.exe`: `/ID` strictly enforces `1..=1000`
/// (`100` = Information, `200` = Warning, `500` = Error) and `/D` descriptions
/// are capped to keep Win32 command-line invocation well below `32_767` UTF-16 code units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsEventLogEntry {
    pub source: String,
    pub severity: WindowsEventSeverity,
    /// Validated `1..=1000` event identifier compatible with `eventcreate.exe`.
    pub event_id: u16,
    pub description: String,
}

impl WindowsEventLogEntry {
    /// Maximum UTF-8 byte length emitted into `/D` to stay safely under Windows 10 limits.
    pub const MAX_DESCRIPTION_BYTES: usize = 4_096;

    /// Maps a [`LogRecord`] to a sanitized Windows 10 Application Event Log entry.
    /// Returns `None` when `record.level` is [`LogLevel::Off`].
    pub fn from_record(source: &str, record: &LogRecord) -> Option<Self> {
        let (severity, event_id) = match record.level {
            LogLevel::Trace | LogLevel::Debug | LogLevel::Info => {
                (WindowsEventSeverity::Information, 100)
            }
            LogLevel::Warn => (WindowsEventSeverity::Warning, 200),
            LogLevel::Error => (WindowsEventSeverity::Error, 500),
            LogLevel::Off => return None,
        };

        let clean_source: String = source
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .take(64)
            .collect();
        let source = if clean_source.is_empty() {
            "LindaFramework".to_owned()
        } else {
            clean_source
        };

        let scrubbed = scrub_embedded_secrets(&record.message);
        let formatted = format!("[{}] {}", record.target, scrubbed.replace('\0', ""));
        let description = truncate_utf8(&formatted, Self::MAX_DESCRIPTION_BYTES);

        Some(Self {
            source,
            severity,
            event_id,
            description,
        })
    }

    /// Exact argument list for `std::process::Command::new("eventcreate.exe")` on Windows 10.
    pub fn to_eventcreate_args(&self) -> Vec<String> {
        vec![
            "/T".to_owned(),
            self.severity.eventcreate_flag().to_owned(),
            "/ID".to_owned(),
            self.event_id.to_string(),
            "/L".to_owned(),
            "APPLICATION".to_owned(),
            "/SO".to_owned(),
            self.source.clone(),
            "/D".to_owned(),
            self.description.clone(),
        ]
    }

    /// Generates an ASCII-only Windows PowerShell 5.1 snippet registering the event source
    /// (requires Administrator once) and writing the entry to the `Application` log.
    pub fn to_powershell_script(&self) -> String {
        let src = escape_ps_single_quoted(&self.source);
        let msg = escape_ps_single_quoted(&self.description);
        format!(
            "if (-not [System.Diagnostics.EventLog]::SourceExists('{src}')) {{ New-EventLog -LogName Application -Source '{src}' }}\nWrite-EventLog -LogName Application -Source '{src}' -EventId {} -EntryType {} -Message '{msg}'\n",
            self.event_id,
            self.severity.powershell_entry_type(),
        )
    }

    /// Emits this entry to the Windows 10 Application Event Log when compiled on Windows.
    #[cfg(windows)]
    pub fn emit_native(&self) -> io::Result<()> {
        let status = std::process::Command::new("eventcreate.exe")
            .args(self.to_eventcreate_args())
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "eventcreate.exe exited with status {status}"
            )))
        }
    }
}

fn truncate_utf8(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].to_owned()
}

fn escape_ps_single_quoted(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch == '\'' {
            out.push_str("''");
        } else if ch.is_ascii() && !ch.is_ascii_control() {
            out.push(ch);
        } else if ch == '\n' || ch == '\t' {
            out.push(' ');
        } else {
            out.push('?');
        }
    }
    out
}

fn escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::FixedClock;
    use crate::logging::LogRegistry;

    #[derive(Clone, Default)]
    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn json_line_sink_formats_valid_jsonl_and_redacts_urls_and_ado_passwords() {
        let buf = SharedBuffer::default();
        let sink = JsonLineSink::with_writer("billing-api", "prod", Box::new(buf.clone()))
            .with_clock(Arc::new(FixedClock::new(1_730_000_000_123)));
        let registry = LogRegistry::new().with_sink(sink);

        registry.log(
            LogLevel::Error,
            "billing::db",
            "Failed connecting to postgres://admin:SuperSecret123@db.internal:5432/orders and Server=tcp:sql.local;Password=WinPass99;TrustServerCertificate=True",
        );

        let raw = String::from_utf8(buf.0.lock().unwrap().clone()).expect("utf8");
        assert!(raw.ends_with('\n'));
        assert!(raw.contains("\"timestampMillis\":1730000000123"), "{raw}");
        assert!(raw.contains("\"level\":\"ERROR\""), "{raw}");
        assert!(raw.contains("\"service\":\"billing-api\""), "{raw}");
        assert!(
            !raw.contains("SuperSecret123"),
            "URL password leaked: {raw}"
        );
        assert!(!raw.contains("WinPass99"), "ADO.NET password leaked: {raw}");
        assert!(raw.contains("Password=***"), "{raw}");
    }

    #[test]
    fn windows_event_log_entry_enforces_eventcreate_id_bounds_and_ascii_ps1_safety() {
        let record = LogRecord::new(
            LogLevel::Warn,
            "linda::security",
            "Rejected token from Bob's client on redis://default:TopSecret@10.0.0.5:6379",
        );
        let entry = WindowsEventLogEntry::from_record("orders-service", &record).expect("entry");
        assert_eq!(entry.severity, WindowsEventSeverity::Warning);
        assert!((1..=1000).contains(&entry.event_id));
        assert!(!entry.description.contains("TopSecret"));

        let args = entry.to_eventcreate_args();
        assert_eq!(args[0], "/T");
        assert_eq!(args[1], "WARNING");
        assert_eq!(args[3], "200");
        assert_eq!(args[7], "orders-service");

        let ps1 = entry.to_powershell_script();
        assert!(
            ps1.is_ascii(),
            "PowerShell 5.1 snippet must remain pure ASCII"
        );
        assert!(
            ps1.contains("Bob''s client"),
            "single quotes must be doubled: {ps1}"
        );
    }
}
