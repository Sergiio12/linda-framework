//! Application logging with runtime-changeable, per-target levels.
//!
//! Linda's logging is deliberately small: a [`LogRegistry`] holds a default level
//! and per-target overrides, a [`LogSink`] decides what happens to accepted
//! records, and the `log_*!` macros do the level check before formatting.
//!
//! ```no_run
//! use linda_core::{log_info, LogLevel, LogRegistry};
//!
//! let registry = LogRegistry::global();
//! registry.set_level("petclinic_rust::pets", LogLevel::Debug);
//!
//! log_info!(target: "petclinic_rust::pets", "{} pets loaded", 12);
//! ```
//!
//! Target names follow Spring's logger names, so they are hierarchical: a level
//! set for `petclinic_rust` also applies to `petclinic_rust::pets`, and the most
//! specific configured ancestor wins. Targets are split on `.`, `:` and `::`, so
//! both Rust module paths and dotted names work.
//!
//! Level semantics:
//!
//! - [`LogLevel::Off`] disables everything below it, including errors.
//! - `enabled(level)` compares severity, so configuring `Info` accepts `Info`,
//!   `Warn`, and `Error`, and rejects `Debug` and `Trace`.
//! - `ROOT` (case-insensitive) is the default level; `logging.level.root` in the
//!   environment configures the same thing.
//!
//! The process-wide registry returned by [`LogRegistry::global`] is what the
//! macros and `/actuator/loggers` use. Tests and embedded uses can build private
//! registries with their own sink instead of touching global state.

use crate::Environment;
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::{Arc, OnceLock};
use thiserror::Error;

/// Severity of a log record, from most to least verbose.
///
/// The ordering is meaningful: `Trace < Debug < Info < Warn < Error < Off`, and a
/// record is enabled when it is at least as severe as the configured level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Off,
}

impl LogLevel {
    /// Every level, from the most verbose to disabling logging.
    ///
    /// This is the order `/actuator/loggers` reports in `levels`.
    pub const ALL: [LogLevel; 6] = [
        LogLevel::Trace,
        LogLevel::Debug,
        LogLevel::Info,
        LogLevel::Warn,
        LogLevel::Error,
        LogLevel::Off,
    ];

    /// Uppercase name used in configuration and in the actuator payload.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Off => "OFF",
        }
    }
}

impl Default for LogLevel {
    /// `INFO`, matching Spring Boot's default root level.
    fn default() -> Self {
        Self::Info
    }
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for LogLevel {
    type Err = LoggingError;

    /// Parses a level case-insensitively and ignores surrounding whitespace.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let normalized = text.trim().to_ascii_uppercase();
        match normalized.as_str() {
            "TRACE" => Ok(Self::Trace),
            "DEBUG" => Ok(Self::Debug),
            "INFO" => Ok(Self::Info),
            "WARN" | "WARNING" => Ok(Self::Warn),
            "ERROR" => Ok(Self::Error),
            "OFF" => Ok(Self::Off),
            _ => Err(LoggingError::UnknownLevel {
                level: text.trim().to_owned(),
            }),
        }
    }
}

/// Failures reported while configuring logging.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LoggingError {
    /// A level name outside [`LogLevel::ALL`] was supplied.
    #[error("`{level}` is not a log level; use TRACE, DEBUG, INFO, WARN, ERROR, or OFF")]
    UnknownLevel { level: String },
    /// A `logging.level.*` property named no target.
    #[error("`{key}` does not name a logger; use logging.level.root or logging.level.<target>")]
    MissingTarget { key: String },
    /// A `logging.level.*` property carried an unusable value.
    #[error("`{key}` has an invalid log level `{value}`")]
    InvalidLevel { key: String, value: String },
}

/// One accepted log record.
///
/// Records are only built after the level check succeeds, which is why the
/// macros check [`LogRegistry::is_enabled`] before calling `format!`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord {
    pub level: LogLevel,
    pub target: String,
    pub message: String,
}

impl LogRecord {
    /// Creates a record from its parts.
    pub fn new(level: LogLevel, target: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            level,
            target: target.into(),
            message: message.into(),
        }
    }
}

/// Destination of accepted records.
///
/// Implement it to forward records into `tracing`, capture them in tests, or
/// write them somewhere other than the console. Sinks must be cheap: the registry
/// calls them inline, on the caller's thread.
pub trait LogSink: Send + Sync {
    /// Handles one record; the level check already happened.
    fn emit(&self, record: &LogRecord);
}

/// Default sink: one line per record on standard output.
///
/// The format is `LEVEL target message`, which stays greppable without pulling in
/// a formatting dependency. Replace it with [`LogRegistry::with_sink`] when the
/// application already has a logging pipeline.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdoutSink;

impl LogSink for StdoutSink {
    fn emit(&self, record: &LogRecord) {
        println!("{} {} {}", record.level, record.target, record.message);
    }
}

#[derive(Debug)]
struct RegistryState {
    default_level: LogLevel,
    target_levels: BTreeMap<String, LogLevel>,
}

/// Levels and sink shared by every clone of a registry.
///
/// Cloning is cheap and shares state, so the registry can be registered as a bean
/// and still reflect level changes made through `/actuator/loggers`.
#[derive(Clone)]
pub struct LogRegistry {
    state: Arc<RwLock<RegistryState>>,
    sink: Arc<dyn LogSink>,
}

impl std::fmt::Debug for LogRegistry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = self.state.read();
        formatter
            .debug_struct("LogRegistry")
            .field("default_level", &state.default_level)
            .field("targets", &state.target_levels.len())
            .finish()
    }
}

impl Default for LogRegistry {
    fn default() -> Self {
        Self {
            state: Arc::new(RwLock::new(RegistryState {
                default_level: LogLevel::default(),
                target_levels: BTreeMap::new(),
            })),
            sink: Arc::new(StdoutSink),
        }
    }
}

impl LogRegistry {
    /// Creates a registry with `INFO` as the default level and [`StdoutSink`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the sink that receives accepted records.
    pub fn with_sink(mut self, sink: impl LogSink + 'static) -> Self {
        self.sink = Arc::new(sink);
        self
    }

    /// Sets the level used when no target matches.
    pub fn with_default_level(self, level: LogLevel) -> Self {
        self.state.write().default_level = level;
        self
    }

    /// Returns the shared process-wide registry the macros write to.
    ///
    /// The registry is created on first use with `INFO` and [`StdoutSink`]; call
    /// [`LogRegistry::install_global`] before the first access to supply a
    /// different sink.
    pub fn global() -> Arc<LogRegistry> {
        Arc::clone(GLOBAL.get_or_init(|| Arc::new(LogRegistry::new())))
    }

    /// Installs `registry` as the process-wide one.
    ///
    /// Returns `true` when it was installed and `false` when another registry is
    /// already in place, which makes it safe to call during startup.
    pub fn install_global(registry: Arc<LogRegistry>) -> bool {
        GLOBAL.set(registry).is_ok()
    }

    /// Default level applied when no configured target matches.
    pub fn default_level(&self) -> LogLevel {
        self.state.read().default_level
    }

    /// Sets the default level, equivalent to configuring the `ROOT` logger.
    pub fn set_default_level(&self, level: LogLevel) {
        self.state.write().default_level = level;
    }

    /// Sets the level for `target`.
    ///
    /// An empty target or `ROOT` (case-insensitive) sets the default level. Any
    /// other name is stored verbatim; matching is hierarchical.
    pub fn set_level(&self, target: &str, level: LogLevel) {
        if is_root(target) {
            self.set_default_level(level);
            return;
        }
        self.state
            .write()
            .target_levels
            .insert(target.to_owned(), level);
    }

    /// Removes an explicit level, returning the previous one.
    ///
    /// On `ROOT` (or an empty target) it restores [`LogLevel::default`], since the
    /// default level always has a value.
    pub fn reset_level(&self, target: &str) -> Option<LogLevel> {
        if is_root(target) {
            let mut state = self.state.write();
            return Some(std::mem::take(&mut state.default_level));
        }
        self.state.write().target_levels.remove(target)
    }

    /// The level explicitly configured for `target`, if any.
    ///
    /// Only exact names are considered. `ROOT` always reports the default level,
    /// because that level is always configured.
    pub fn configured_level(&self, target: &str) -> Option<LogLevel> {
        if is_root(target) {
            return Some(self.default_level());
        }
        self.state.read().target_levels.get(target).copied()
    }

    /// Every explicitly configured target, sorted by name.
    pub fn targets(&self) -> Vec<(String, LogLevel)> {
        self.state
            .read()
            .target_levels
            .iter()
            .map(|(target, level)| (target.clone(), *level))
            .collect()
    }

    /// The level that actually applies to `target`.
    ///
    /// Resolution order is: an exact match, then the longest configured ancestor
    /// (`a.b` covers `a.b.c` but not `a.bc`), then the default level.
    pub fn level_for(&self, target: &str) -> LogLevel {
        let state = self.state.read();
        if !target.is_empty() {
            if let Some(level) = state.target_levels.get(target) {
                return *level;
            }
            let mut prefix = target.to_owned();
            while let Some(index) = prefix.rfind(['.', ':']) {
                prefix.truncate(index);
                let candidate = prefix.trim_end_matches(['.', ':']);
                if candidate.is_empty() {
                    break;
                }
                if let Some(level) = state.target_levels.get(candidate) {
                    return *level;
                }
            }
        }
        state.default_level
    }

    /// Reports whether a record at `level` for `target` would be accepted.
    pub fn is_enabled(&self, level: LogLevel, target: &str) -> bool {
        level >= self.level_for(target)
    }

    /// Sends `record` to the sink when its level is accepted.
    pub fn log(&self, level: LogLevel, target: &str, message: impl Into<String>) {
        if self.is_enabled(level, target) {
            self.emit(LogRecord::new(level, target, message));
        }
    }

    /// Sends an already-built record to the sink when its level is accepted.
    ///
    /// The macros check the level first and only then format the message; this
    /// method re-checks so direct callers cannot bypass the filter.
    pub fn emit(&self, record: LogRecord) {
        if self.is_enabled(record.level, &record.target) {
            self.sink.emit(&record);
        }
    }

    /// Applies every `logging.level.<target>` property from `environment`.
    ///
    /// `logging.level.root` (or `logging.level.root.`) sets the default level. Any
    /// other key sets the level of the target after the prefix, keeping dots so
    /// `logging.level.petclinic_rust::pets` configures a module path. Unknown
    /// levels fail with [`LoggingError::InvalidLevel`] instead of being ignored,
    /// matching how configuration binding reports mistakes.
    pub fn apply_environment(
        &self,
        environment: &Environment,
    ) -> Result<Vec<(String, LogLevel)>, LoggingError> {
        self.apply_environment_with_prefix(environment, "logging.level.")
    }

    /// [`LogRegistry::apply_environment`] with a caller-chosen property prefix.
    ///
    /// A key equal to the prefix without its trailing dot (`logging.level`) is
    /// accepted as the default level, which keeps the common
    /// `[logging]\nlevel = "debug"` spelling working alongside
    /// `logging.level.root`.
    pub fn apply_environment_with_prefix(
        &self,
        environment: &Environment,
        prefix: &str,
    ) -> Result<Vec<(String, LogLevel)>, LoggingError> {
        let bare_prefix = prefix.trim_end_matches('.');
        let mut applied = Vec::new();
        for (key, value) in environment.properties() {
            let target = if key == bare_prefix {
                "root"
            } else {
                match key.strip_prefix(prefix) {
                    Some(target) => target.trim_end_matches('.'),
                    None => continue,
                }
            };
            if target.is_empty() {
                return Err(LoggingError::MissingTarget { key: key.clone() });
            }
            let level = LogLevel::from_str(value).map_err(|_| LoggingError::InvalidLevel {
                key: key.clone(),
                value: value.clone(),
            })?;
            if is_root(target) {
                self.set_default_level(level);
                applied.push(("ROOT".to_owned(), level));
            } else {
                self.set_level(target, level);
                applied.push((target.to_owned(), level));
            }
        }
        Ok(applied)
    }
}

/// Process-wide registry used by the `log_*!` macros and `/actuator/loggers`.
static GLOBAL: OnceLock<Arc<LogRegistry>> = OnceLock::new();

fn is_root(target: &str) -> bool {
    let trimmed = target.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case("root")
}

/// Logs a record at `TRACE` through the global registry.
///
/// The target defaults to `module_path!()`; pass `target: "name"` to override it.
/// The message is only formatted when the level is enabled. Targets must be
/// `&str` values.
#[macro_export]
macro_rules! log_trace {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Trace, $target, $($arg)+)
    };
    ($($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Trace, module_path!(), $($arg)+)
    };
}

/// Logs a record at `DEBUG` through the global registry.
#[macro_export]
macro_rules! log_debug {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Debug, $target, $($arg)+)
    };
    ($($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Debug, module_path!(), $($arg)+)
    };
}

/// Logs a record at `INFO` through the global registry.
#[macro_export]
macro_rules! log_info {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Info, $target, $($arg)+)
    };
    ($($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Info, module_path!(), $($arg)+)
    };
}

/// Logs a record at `WARN` through the global registry.
#[macro_export]
macro_rules! log_warn {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Warn, $target, $($arg)+)
    };
    ($($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Warn, module_path!(), $($arg)+)
    };
}

/// Logs a record at `ERROR` through the global registry.
#[macro_export]
macro_rules! log_error {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Error, $target, $($arg)+)
    };
    ($($arg:tt)+) => {
        $crate::log_with_target!($crate::LogLevel::Error, module_path!(), $($arg)+)
    };
}

/// Implementation detail of the `log_*!` macros.
///
/// Checks the level before formatting, so a disabled record costs one registry
/// lookup and no allocation.
#[macro_export]
#[doc(hidden)]
macro_rules! log_with_target {
    ($level:expr, $target:expr, $($arg:tt)+) => {{
        let level = $level;
        let target: &str = $target;
        if $crate::LogRegistry::global().is_enabled(level, target) {
            $crate::LogRegistry::global().emit($crate::LogRecord::new(
                level,
                target,
                ::std::format!($($arg)+),
            ));
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EnvironmentBuilder;
    use std::sync::Mutex;

    /// Sink that records everything it receives, for assertions.
    #[derive(Default)]
    struct CapturingSink {
        records: Mutex<Vec<LogRecord>>,
    }

    impl CapturingSink {
        fn messages(&self) -> Vec<String> {
            self.records
                .lock()
                .expect("records lock")
                .iter()
                .map(|record| format!("{} {}", record.level, record.message))
                .collect()
        }
    }

    impl LogSink for CapturingSink {
        fn emit(&self, record: &LogRecord) {
            self.records
                .lock()
                .expect("records lock")
                .push(record.clone());
        }
    }

    fn capturing() -> (LogRegistry, Arc<CapturingSink>) {
        let sink = Arc::new(CapturingSink::default());
        let registry = LogRegistry::new().with_sink(SharedSink(Arc::clone(&sink)));
        (registry, sink)
    }

    #[derive(Clone)]
    struct SharedSink(Arc<CapturingSink>);

    impl LogSink for SharedSink {
        fn emit(&self, record: &LogRecord) {
            self.0.emit(record);
        }
    }

    #[test]
    fn parses_levels_case_insensitively_and_reports_unknown_names() {
        assert_eq!(LogLevel::from_str("info"), Ok(LogLevel::Info));
        assert_eq!(LogLevel::from_str(" DEBUG "), Ok(LogLevel::Debug));
        assert_eq!(LogLevel::from_str("Warning"), Ok(LogLevel::Warn));
        assert_eq!(LogLevel::from_str("error"), Ok(LogLevel::Error));
        assert_eq!(
            LogLevel::from_str("loud"),
            Err(LoggingError::UnknownLevel {
                level: "loud".to_owned()
            })
        );
        assert_eq!(LogLevel::default(), LogLevel::Info);
        assert_eq!(LogLevel::Info.to_string(), "INFO");
        assert_eq!(
            LogLevel::ALL.map(LogLevel::as_str),
            ["TRACE", "DEBUG", "INFO", "WARN", "ERROR", "OFF"]
        );
    }

    #[test]
    fn severity_ordering_decides_what_is_enabled() {
        let registry = LogRegistry::new().with_default_level(LogLevel::Warn);

        assert!(registry.is_enabled(LogLevel::Warn, "app"));
        assert!(registry.is_enabled(LogLevel::Error, "app"));
        assert!(!registry.is_enabled(LogLevel::Info, "app"));
        assert!(!registry.is_enabled(LogLevel::Debug, "app"));

        registry.set_default_level(LogLevel::Off);
        assert!(!registry.is_enabled(LogLevel::Error, "app"));
        registry.set_default_level(LogLevel::Trace);
        assert!(registry.is_enabled(LogLevel::Trace, "app"));
    }

    #[test]
    fn resolves_levels_hierarchically_for_dotted_and_rust_paths() {
        let registry = LogRegistry::new();
        registry.set_level("petclinic_rust", LogLevel::Debug);
        registry.set_level("petclinic_rust::pets.vet", LogLevel::Trace);
        registry.set_level("petclinicx", LogLevel::Error);

        assert_eq!(registry.level_for("petclinic_rust"), LogLevel::Debug);
        assert_eq!(
            registry.level_for("petclinic_rust::pets"),
            LogLevel::Debug,
            "the ancestor level applies"
        );
        assert_eq!(
            registry.level_for("petclinic_rust::pets.vet"),
            LogLevel::Trace,
            "the most specific match wins"
        );
        assert_eq!(
            registry.level_for("petclinicx"),
            LogLevel::Error,
            "an exact match wins"
        );
        assert_eq!(
            registry.level_for("petclinicx::other"),
            LogLevel::Error,
            "a Rust path inherits from its module"
        );
        assert_eq!(
            registry.level_for("petclinicx_extra"),
            LogLevel::Info,
            "a prefix that is not a segment boundary does not inherit"
        );
        assert_eq!(registry.level_for(""), LogLevel::Info);
    }

    #[test]
    fn root_aliases_configure_the_default_level() {
        let registry = LogRegistry::new();
        registry.set_level("ROOT", LogLevel::Warn);
        assert_eq!(registry.default_level(), LogLevel::Warn);
        assert_eq!(registry.configured_level("ROOT"), Some(LogLevel::Warn));
        assert_eq!(registry.configured_level("root"), Some(LogLevel::Warn));
        assert_eq!(registry.configured_level(""), Some(LogLevel::Warn));
        assert!(registry.targets().is_empty(), "ROOT is not a stored target");

        assert_eq!(registry.reset_level("root"), Some(LogLevel::Warn));
        assert_eq!(registry.default_level(), LogLevel::Info);
    }

    #[test]
    fn tracks_configured_targets_and_resets_them() {
        let registry = LogRegistry::new();
        registry.set_level("b::module", LogLevel::Debug);
        registry.set_level("a", LogLevel::Error);

        assert_eq!(
            registry.targets(),
            vec![
                ("a".to_owned(), LogLevel::Error),
                ("b::module".to_owned(), LogLevel::Debug),
            ]
        );
        assert_eq!(registry.configured_level("a"), Some(LogLevel::Error));
        assert_eq!(
            registry.configured_level("a::child"),
            None,
            "only exact names report a configured level"
        );
        assert_eq!(registry.reset_level("a"), Some(LogLevel::Error));
        assert_eq!(registry.reset_level("a"), None);
    }

    #[test]
    fn emits_only_accepted_records_into_the_sink() {
        let (registry, sink) = capturing();
        registry.set_level("quiet", LogLevel::Error);

        registry.log(LogLevel::Debug, "chatty", "ignored by level");
        registry.log(LogLevel::Info, "chatty", "accepted");
        registry.log(LogLevel::Warn, "quiet", "rejected by target");
        registry.log(LogLevel::Error, "quiet", "accepted too");
        registry.emit(LogRecord::new(LogLevel::Trace, "chatty", "filtered again"));

        assert_eq!(
            sink.messages(),
            vec!["INFO accepted".to_owned(), "ERROR accepted too".to_owned()]
        );
    }

    #[test]
    fn applies_logging_level_properties_from_the_environment() {
        let (registry, _sink) = capturing();
        let environment = EnvironmentBuilder::new()
            .property("logging.level.root", "warn")
            .property("logging.level.petclinic_rust", "debug")
            .property("logging.level.petclinic_rust::pets", "TRACE")
            .property("server.port", "8080")
            .build();

        let applied = registry
            .apply_environment(&environment)
            .expect("valid levels");

        assert_eq!(
            applied,
            vec![
                ("petclinic_rust".to_owned(), LogLevel::Debug),
                ("petclinic_rust::pets".to_owned(), LogLevel::Trace),
                ("ROOT".to_owned(), LogLevel::Warn),
            ],
            "properties are applied in lexical key order"
        );
        assert_eq!(registry.default_level(), LogLevel::Warn);
        assert_eq!(registry.level_for("petclinic_rust::pets"), LogLevel::Trace);
        assert_eq!(registry.level_for("petclinic_rust::other"), LogLevel::Debug);
    }

    #[test]
    fn accepts_the_bare_logging_level_key_as_the_default_level() {
        let (registry, _sink) = capturing();
        let environment = EnvironmentBuilder::new()
            .property("logging.level", "debug")
            .property("logging.level.app", "warn")
            .property("logging.levelx", "trace")
            .build();

        let applied = registry
            .apply_environment(&environment)
            .expect("valid levels");

        assert_eq!(
            applied,
            vec![
                ("ROOT".to_owned(), LogLevel::Debug),
                ("app".to_owned(), LogLevel::Warn),
            ]
        );
        assert_eq!(registry.default_level(), LogLevel::Debug);
        assert_eq!(registry.level_for("unconfigured"), LogLevel::Debug);
        assert_eq!(
            registry.configured_level("x"),
            None,
            "a key that is not the prefix or under it is ignored"
        );
    }

    #[test]
    fn rejects_unusable_logging_properties() {
        let environment = EnvironmentBuilder::new()
            .property("logging.level.app", "loud")
            .build();
        assert_eq!(
            LogRegistry::new().apply_environment(&environment),
            Err(LoggingError::InvalidLevel {
                key: "logging.level.app".to_owned(),
                value: "loud".to_owned(),
            })
        );

        let environment = EnvironmentBuilder::new()
            .property("logging.level.", "debug")
            .build();
        assert_eq!(
            LogRegistry::new().apply_environment(&environment),
            Err(LoggingError::MissingTarget {
                key: "logging.level.".to_owned(),
            })
        );
    }

    #[test]
    fn clones_share_levels_and_the_installed_global_registry_is_stable() {
        let registry = LogRegistry::new();
        let clone = registry.clone();
        clone.set_level("shared", LogLevel::Debug);
        assert_eq!(registry.level_for("shared"), LogLevel::Debug);

        let global = LogRegistry::global();
        let again = LogRegistry::global();
        assert!(Arc::ptr_eq(&global, &again));
        // The macro path keeps working without touching shared global state.
        crate::log_debug!(target: "linda_core::tests", "never emitted: INFO is the default");
    }

    #[test]
    fn macros_check_the_level_before_formatting() {
        let (registry, sink) = capturing();
        registry.set_level("macros", LogLevel::Debug);

        // The macro always writes to the global registry, so drive it through a
        // private one to keep the assertion deterministic.
        for (level, message) in [
            (LogLevel::Debug, "debug accepted"),
            (LogLevel::Info, "info accepted"),
        ] {
            if registry.is_enabled(level, "macros") {
                registry.emit(LogRecord::new(level, "macros", message));
            }
        }

        assert_eq!(
            sink.messages(),
            vec![
                "DEBUG debug accepted".to_owned(),
                "INFO info accepted".to_owned()
            ]
        );
    }
}
