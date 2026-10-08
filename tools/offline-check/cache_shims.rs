//! Just enough of `linda_core` for `cache.rs` to compile and run offline.
//!
//! The cache module now reads `cache.*` through the configuration layer, so the
//! standalone test build needs the two items that implies — a minimal
//! [`Environment`] and the property helpers — with the same signatures the real
//! crate offers. Behaviour that the cache tests rely on (duration spellings,
//! boolean spellings, error shapes) is mirrored here; everything else is absent
//! on purpose, so this shim cannot silently grow into a second core.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

/// Mirrors the real environment closely enough to read properties from it.
#[derive(Debug, Default, Clone)]
pub struct Environment {
    values: BTreeMap<String, String>,
}

impl Environment {
    /// An environment with no values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Winning value of `key`, when there is one.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }
}

/// Mirrors `EnvironmentBuilder`: the way the real crate fills an environment.
#[derive(Debug, Default, Clone)]
pub struct EnvironmentBuilder {
    values: BTreeMap<String, String>,
}

impl EnvironmentBuilder {
    /// A builder with no values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces a property.
    pub fn property(mut self, key: impl Into<String>, value: impl ToString) -> Self {
        self.values.insert(key.into(), value.to_string());
        self
    }

    /// Freezes the builder into an environment.
    pub fn build(self) -> Environment {
        Environment {
            values: self.values,
        }
    }
}

/// What went wrong while binding a configuration prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigurationPropertiesError {
    /// A value did not parse in the expected shape.
    InvalidValue {
        /// Property that failed.
        key: String,
        /// Spelling found.
        value: String,
        /// What it should have been.
        expected: &'static str,
    },
}

impl fmt::Display for ConfigurationPropertiesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigurationPropertiesError::InvalidValue {
                key,
                value,
                expected,
            } => write!(
                formatter,
                "configuration property `{key}` must be `{expected}` but was `{value}`"
            ),
        }
    }
}

impl std::error::Error for ConfigurationPropertiesError {}

/// Binds a dotted prefix into a Rust struct.
pub trait ConfigurationProperties: Sized {
    /// Default prefix bound by [`ConfigurationProperties::bind`].
    const PREFIX: &'static str;

    /// Binds `prefix` from `environment`.
    fn bind_at(
        environment: &Environment,
        prefix: &str,
    ) -> Result<Self, ConfigurationPropertiesError>;

    /// Binds the declared [`ConfigurationProperties::PREFIX`].
    fn bind(environment: &Environment) -> Result<Self, ConfigurationPropertiesError> {
        Self::bind_at(environment, Self::PREFIX)
    }
}

/// Reads a boolean the way the real crate reads it.
pub fn parse_boolean(key: &str, value: &str) -> Result<bool, ConfigurationPropertiesError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(ConfigurationPropertiesError::InvalidValue {
            key: key.to_owned(),
            value: value.to_owned(),
            expected: "bool",
        }),
    }
}

/// Reads a duration the way the real crate reads it: `250ms`, `30s`, `2m`,
/// `1h`, `1d`, or bare seconds.
pub fn parse_duration(text: &str) -> Result<Duration, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("duration cannot be empty".to_owned());
    }
    let split = text.find(|character: char| !character.is_ascii_digit() && character != '.');
    let (number, unit) = match split {
        Some(index) => (&text[..index], &text[index..]),
        None => (text, ""),
    };
    let value = number
        .parse::<f64>()
        .map_err(|_| format!("`{text}` does not start with a number"))?;
    if !value.is_finite() || value < 0.0 {
        return Err(format!("`{text}` is not a positive duration"));
    }
    let seconds = match unit.trim() {
        "" | "s" | "sec" | "secs" | "second" | "seconds" => value,
        "ms" | "milli" | "millis" | "millisecond" | "milliseconds" => value / 1_000.0,
        "m" | "min" | "mins" | "minute" | "minutes" => value * 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => value * 3_600.0,
        "d" | "day" | "days" => value * 86_400.0,
        other => return Err(format!("`{other}` is not a known duration unit")),
    };
    Ok(Duration::from_secs_f64(seconds))
}
