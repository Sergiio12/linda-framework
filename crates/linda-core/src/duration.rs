//! Duration parsing for configuration values.
//!
//! `#[scheduled(fixed_rate = "5s")]`, `scheduling.drain-timeout`, and
//! `configuration.refresh-interval` all accept the same spelling: a number with
//! an optional `ms`, `s`, `m`, `h`, or `d` unit, or bare seconds. Keeping the
//! parser in its own module lets configuration code reuse it without pulling in
//! the scheduler.
//!
//! ```
//! use std::time::Duration;
//!
//! assert_eq!(linda_core::parse_duration("250ms"), Ok(Duration::from_millis(250)));
//! assert_eq!(linda_core::parse_duration("2m"), Ok(Duration::from_secs(120)));
//! assert_eq!(linda_core::format_duration(Duration::from_secs(7_200)), "2h");
//! ```

use std::fmt::Write;
use std::time::Duration;

/// Parses `"500ms"`, `"5s"`, `"2m"`, `"1h"`, `"1d"`, or a bare number as seconds.
///
/// The same spelling is accepted by `#[scheduled(fixed_rate = "5s")]`, which
/// validates the literal at compile time and emits the millisecond value directly.
pub fn parse_duration(text: &str) -> Result<Duration, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("duration cannot be empty".to_owned());
    }
    let split = text.find(|character: char| !character.is_ascii_digit() && character != '.');
    let (number, unit) = match split {
        Some(index) => text.split_at(index),
        None => (text, "s"),
    };
    let number = number.trim();
    let unit = unit.trim().to_ascii_lowercase();
    if number.is_empty() {
        return Err(format!("`{text}` is missing a numeric value"));
    }
    let value = number
        .parse::<f64>()
        .map_err(|_| format!("`{number}` is not a number"))?;
    if !value.is_finite() || value < 0.0 {
        return Err(format!("`{value}` must be a non-negative number"));
    }
    let millis = match unit.as_str() {
        "" | "s" => value * 1_000.0,
        "ms" => value,
        "m" => value * 60_000.0,
        "h" => value * 3_600_000.0,
        "d" => value * 86_400_000.0,
        other => return Err(format!("unknown unit `{other}`; use ms, s, m, h, or d")),
    };
    Ok(Duration::from_millis(millis.round() as u64))
}

/// Renders a duration as the shortest of `1d`, `2h`, `5m`, `30s`, `250ms`.
pub fn format_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis == 0 {
        return "0ms".to_owned();
    }
    let mut formatted = String::new();
    if millis.is_multiple_of(86_400_000) {
        let _ = write!(formatted, "{}d", millis / 86_400_000);
    } else if millis.is_multiple_of(3_600_000) {
        let _ = write!(formatted, "{}h", millis / 3_600_000);
    } else if millis.is_multiple_of(60_000) {
        let _ = write!(formatted, "{}m", millis / 60_000);
    } else if millis.is_multiple_of(1_000) {
        let _ = write!(formatted, "{}s", millis / 1_000);
    } else {
        let _ = write!(formatted, "{millis}ms");
    }
    formatted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_durations() {
        assert_eq!(parse_duration("500ms"), Ok(Duration::from_millis(500)));
        assert_eq!(parse_duration("5s"), Ok(Duration::from_secs(5)));
        assert_eq!(parse_duration("5"), Ok(Duration::from_secs(5)));
        assert_eq!(parse_duration(" 2m "), Ok(Duration::from_secs(120)));
        assert_eq!(parse_duration("1h"), Ok(Duration::from_secs(3_600)));
        assert_eq!(parse_duration("1d"), Ok(Duration::from_secs(86_400)));
        assert_eq!(parse_duration("0"), Ok(Duration::ZERO));
        assert!(parse_duration("").is_err());
        assert!(parse_duration("ms").is_err());
        assert!(parse_duration("5w").is_err());
        assert!(parse_duration("-5s").is_err());

        assert_eq!(format_duration(Duration::from_millis(250)), "250ms");
        assert_eq!(format_duration(Duration::from_secs(30)), "30s");
        assert_eq!(format_duration(Duration::from_secs(120)), "2m");
        assert_eq!(format_duration(Duration::from_secs(7_200)), "2h");
        assert_eq!(format_duration(Duration::from_secs(172_800)), "2d");
        assert_eq!(format_duration(Duration::ZERO), "0ms");
    }

    /// The parser is shared configuration vocabulary, so the spellings that are
    /// rejected matter as much as the accepted ones.
    #[test]
    fn documents_every_accepted_spelling() {
        assert_eq!(parse_duration("1"), Ok(Duration::from_secs(1)));
        assert_eq!(parse_duration("0.5s"), Ok(Duration::from_millis(500)));
        assert_eq!(parse_duration("1.5m"), Ok(Duration::from_secs(90)));
        assert!(parse_duration(" ").is_err());
        assert!(parse_duration("s5").is_err());
        assert!(parse_duration("inf").is_err());
        assert!(parse_duration("-1ms").is_err());
    }
}
