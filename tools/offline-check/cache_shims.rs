//! Just enough of the `linda_core` crate root for the modules that read
//! configuration to compile and run offline.
//!
//! Two test binaries build on it: `cache_tests.rs` (the real `cache` module) and
//! `autoconfigure_tests.rs` (the real `linda-autoconfigure` crate, which adds the
//! context machinery in `autoconfigure_shims.rs`). The pieces here — a minimal
//! [`Environment`] with the profile rules, the property helpers, and the binding
//! trait — keep the signatures the real crate offers. Behaviour the tests rely on
//! (duration spellings, boolean spellings, profile matching, error shapes) is
//! mirrored; everything else is absent on purpose, so this shim cannot silently
//! grow into a second core.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

/// Mirrors the real environment closely enough to read properties and profiles.
#[derive(Debug, Default, Clone)]
pub struct Environment {
    values: BTreeMap<String, String>,
    active_profiles: Vec<String>,
}

impl Environment {
    /// An environment with no values and no active profile.
    pub fn new() -> Self {
        Self::default()
    }

    /// Winning value of `key`, when there is one.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Every property, in lexical key order.
    pub fn properties(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    /// Reads `key` as a boolean, with the same spellings the real crate accepts.
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        let value = self.get(key)?.trim().to_ascii_lowercase();
        match value.as_str() {
            "true" | "1" | "yes" | "on" => Some(true),
            "false" | "0" | "no" | "off" => Some(false),
            _ => None,
        }
    }

    /// Profiles active in this environment, in the order they were added.
    pub fn active_profiles(&self) -> &[String] {
        &self.active_profiles
    }

    /// Reports whether one profile expression matches, with `!profile` and
    /// `default` behaving exactly like the real environment.
    pub fn has_profile(&self, profile: &str) -> bool {
        let profile = profile.trim();
        if profile.is_empty() {
            return false;
        }
        if let Some(negated) = profile.strip_prefix('!') {
            return !negated.trim().is_empty() && !self.has_profile(negated);
        }
        if profile == "default" {
            return self.active_profiles.is_empty();
        }
        self.active_profiles.iter().any(|active| active == profile)
    }

    /// OR semantics; an empty list matches everything.
    pub fn matches_any_profile(&self, profiles: &[&str]) -> bool {
        profiles.is_empty() || profiles.iter().any(|profile| self.has_profile(profile))
    }

    /// AND semantics; an empty list matches everything.
    pub fn matches_all_profiles(&self, profiles: &[&str]) -> bool {
        profiles.iter().all(|profile| self.has_profile(profile))
    }
}

/// Mirrors `EnvironmentBuilder`: the way the real crate fills an environment.
#[derive(Debug, Default, Clone)]
pub struct EnvironmentBuilder {
    values: BTreeMap<String, String>,
    profiles: Vec<String>,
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

    /// Appends a profile unless it is already active.
    pub fn profile(mut self, profile: impl Into<String>) -> Self {
        let profile = profile.into();
        if !self.profiles.contains(&profile) {
            self.profiles.push(profile);
        }
        self
    }

    /// Freezes the builder into an environment.
    pub fn build(self) -> Environment {
        Environment {
            values: self.values,
            active_profiles: self.profiles,
        }
    }
}

/// What went wrong while binding a configuration prefix.
///
/// The three variants mirror `linda-core`'s own enum: `cache.rs` only builds
/// `InvalidValue`, but its tests match on the error and would stop covering
/// the other spellings of failure if the stand-in carried fewer of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigurationPropertiesError {
    /// A property the prefix declares was absent from the environment.
    MissingProperty {
        /// Property that was not found.
        key: String,
    },
    /// A value did not parse in the expected shape.
    InvalidValue {
        /// Property that failed.
        key: String,
        /// Spelling found.
        value: String,
        /// What it should have been.
        expected: &'static str,
    },
    /// A property was read as a single value where a table was required.
    ExpectedObject {
        /// Property that was read with the wrong shape.
        key: String,
    },
}

impl fmt::Display for ConfigurationPropertiesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigurationPropertiesError::MissingProperty { key } => {
                write!(formatter, "missing configuration property `{key}`")
            }
            ConfigurationPropertiesError::InvalidValue {
                key,
                value,
                expected,
            } => write!(
                formatter,
                "configuration property `{key}` must be `{expected}` but was `{value}`"
            ),
            ConfigurationPropertiesError::ExpectedObject { key } => write!(
                formatter,
                "configuration property `{key}` must be a table, not a single value"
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
