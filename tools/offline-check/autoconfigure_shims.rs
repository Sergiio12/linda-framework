//! Just enough of `linda_core` for `linda-autoconfigure` to compile and run
//! offline: a context with a bean registry, the condition report it records
//! into, and a scheduler that owns job names.
//!
//! The environment, the binding trait, and the property helpers come from
//! `cache_shims.rs`; this file adds what only the autoconfigure tests need. Every
//! signature is copied from `crates/linda-core/src/context.rs`,
//! `schedule.rs` and `logging.rs`, and the behaviours the tests rely on are
//! mirrored: a type takes one unnamed bean, a name takes one bean,
//! `contains`/`get` see both, binding failures surface as
//! [`ContextError::ConfigurationProperties`], logging failures as
//! [`ContextError::Logging`], and two jobs cannot share a name. One deliberate
//! difference: the real `ContextError` is not `PartialEq` (a refresh can fail
//! with a `std::io::Error`), while the shim derives it so tests can compare; the
//! real type is still the source of truth for everything else.

use crate::{ConfigurationProperties, Environment};
use std::any::{type_name, Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// A bean registered under a name, with the type it was registered as.
struct NamedBean {
    type_id: TypeId,
    value: Arc<dyn Any + Send + Sync>,
}

/// The shared state of every clone of a context.
#[derive(Default)]
struct Inner {
    environment: Environment,
    beans: RwLock<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
    named_beans: RwLock<HashMap<String, NamedBean>>,
    conditions: ConditionsReport,
    scheduler: JobScheduler,
    frozen: AtomicBool,
}

/// Mirrors `ApplicationContext`, minus the parts autoconfigure does not touch.
#[derive(Default, Clone)]
pub struct ApplicationContext {
    inner: Arc<Inner>,
}

impl fmt::Debug for ApplicationContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ApplicationContext").finish()
    }
}

impl ApplicationContext {
    /// Creates a context in its configuration phase over `environment`.
    pub fn new(environment: Environment) -> Self {
        Self {
            inner: Arc::new(Inner {
                environment,
                ..Inner::default()
            }),
        }
    }

    /// The environment this context was built with.
    pub fn environment(&self) -> &Environment {
        &self.inner.environment
    }

    /// Registers a value as the unique type-default singleton.
    pub fn register<T>(&self, value: T) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.register_arc(Arc::new(value))
    }

    /// Registers an existing `Arc` as the unique type-default singleton.
    pub fn register_arc<T>(&self, value: Arc<T>) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let name = type_name::<T>().to_owned();
        self.register_bean(name, value, true)
    }

    /// Registers a named singleton.
    pub fn register_named_arc<T>(
        &self,
        name: impl Into<String>,
        value: Arc<T>,
        _dependencies: Vec<String>,
    ) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.register_bean(name.into(), value, false)
    }

    /// Binds typed configuration properties and registers them as a bean.
    pub fn register_configuration_properties<T>(&self) -> Result<Arc<T>, ContextError>
    where
        T: ConfigurationProperties + Any + Send + Sync,
    {
        let value = T::bind(&self.environment()).map_err(ContextError::ConfigurationProperties)?;
        self.register(value)
    }

    fn register_bean<T>(
        &self,
        name: String,
        value: Arc<T>,
        by_type: bool,
    ) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        if self.inner.frozen.load(Ordering::Relaxed) {
            return Err(ContextError::ContextFrozen);
        }
        let type_id = TypeId::of::<T>();
        if by_type {
            let beans = self.inner.beans.read().unwrap();
            let named = self.inner.named_beans.read().unwrap();
            if beans.contains_key(&type_id) || named.values().any(|bean| bean.type_id == type_id) {
                return Err(ContextError::DuplicateType {
                    type_name: type_name::<T>(),
                });
            }
        }
        let mut named = self.inner.named_beans.write().unwrap();
        if named.contains_key(&name) {
            return Err(ContextError::DuplicateName { name });
        }
        named.insert(
            name,
            NamedBean {
                type_id,
                value: value.clone() as Arc<dyn Any + Send + Sync>,
            },
        );
        drop(named);
        if by_type {
            self.inner
                .beans
                .write()
                .unwrap()
                .insert(type_id, value.clone() as Arc<dyn Any + Send + Sync>);
        }
        Ok(value)
    }

    /// Resolves a singleton by concrete type, the way the real context does.
    pub fn get<T>(&self) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let type_id = TypeId::of::<T>();
        if let Some(bean) = self.inner.beans.read().unwrap().get(&type_id) {
            return downcast(type_name::<T>(), Arc::clone(bean));
        }
        let named = self.inner.named_beans.read().unwrap();
        let matches = named
            .iter()
            .filter(|(_, bean)| bean.type_id == type_id)
            .map(|(name, bean)| (name.clone(), Arc::clone(&bean.value)))
            .collect::<Vec<_>>();
        match matches.len() {
            0 => Err(ContextError::BeanNotFound {
                type_name: type_name::<T>(),
            }),
            1 => downcast(&matches[0].0, Arc::clone(&matches[0].1)),
            _ => Err(ContextError::AmbiguousBean {
                type_name: type_name::<T>(),
                names: matches.into_iter().map(|(name, _)| name).collect(),
            }),
        }
    }

    /// Returns whether a bean of the given concrete type is registered.
    pub fn contains<T>(&self) -> bool
    where
        T: Any + Send + Sync,
    {
        let type_id = TypeId::of::<T>();
        self.inner.beans.read().unwrap().contains_key(&type_id)
            || self
                .inner
                .named_beans
                .read()
                .unwrap()
                .values()
                .any(|bean| bean.type_id == type_id)
    }

    /// The condition report this context records evaluations into.
    pub fn conditions(&self) -> &ConditionsReport {
        &self.inner.conditions
    }

    /// The job scheduler this context owns.
    pub fn scheduler(&self) -> &JobScheduler {
        &self.inner.scheduler
    }
}

fn downcast<T>(name: &str, bean: Arc<dyn Any + Send + Sync>) -> Result<Arc<T>, ContextError>
where
    T: Any + Send + Sync,
{
    bean.downcast::<T>()
        .map_err(|_| ContextError::BeanTypeMismatch {
            name: name.to_owned(),
            expected_type: type_name::<T>(),
        })
}

/// Failures a context can report, named like the real ones.
#[derive(Debug, PartialEq, Eq)]
pub enum ContextError {
    /// A second unnamed bean of the same type.
    DuplicateType { type_name: &'static str },
    /// A second bean under the same name.
    DuplicateName { name: String },
    /// No bean matches the type.
    BeanNotFound { type_name: &'static str },
    /// A named bean holds another type.
    BeanTypeMismatch {
        name: String,
        expected_type: &'static str,
    },
    /// More than one named bean matches the type.
    AmbiguousBean {
        type_name: &'static str,
        names: Vec<String>,
    },
    /// The context is no longer configuring beans.
    ContextFrozen,
    /// Binding typed configuration properties failed.
    ConfigurationProperties(crate::ConfigurationPropertiesError),
    /// Scheduling a job failed.
    Scheduling(ScheduleError),
    /// Configuring logging failed.
    Logging(LoggingError),
}

impl fmt::Display for ContextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContextError::DuplicateType { type_name } => {
                write!(
                    formatter,
                    "a bean of type `{type_name}` is already registered"
                )
            }
            ContextError::DuplicateName { name } => {
                write!(formatter, "a bean named `{name}` is already registered")
            }
            ContextError::BeanNotFound { type_name } => {
                write!(formatter, "no bean of type `{type_name}` is registered")
            }
            ContextError::BeanTypeMismatch {
                name,
                expected_type,
            } => {
                write!(
                    formatter,
                    "bean `{name}` cannot be resolved as type `{expected_type}`"
                )
            }
            ContextError::AmbiguousBean { type_name, names } => write!(
                formatter,
                "{} beans of type `{type_name}` are registered: {}",
                names.len(),
                names.join(", ")
            ),
            ContextError::ContextFrozen => {
                write!(formatter, "the context is no longer configuring beans")
            }
            ContextError::ConfigurationProperties(error) => write!(formatter, "{error}"),
            ContextError::Scheduling(error) => write!(formatter, "{error}"),
            ContextError::Logging(error) => {
                write!(formatter, "logging could not be configured: {error}")
            }
        }
    }
}

impl std::error::Error for ContextError {}

impl From<ScheduleError> for ContextError {
    fn from(error: ScheduleError) -> Self {
        Self::Scheduling(error)
    }
}

impl From<LoggingError> for ContextError {
    fn from(error: LoggingError) -> Self {
        Self::Logging(error)
    }
}

/// One recorded condition evaluation, mirroring the real [`ConditionEntry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionEntry {
    /// What the evaluation belongs to.
    pub name: String,
    /// Requirement being checked.
    pub condition: String,
    /// Whether the requirement held.
    pub matched: bool,
    /// Observed state.
    pub message: String,
}

impl ConditionEntry {
    /// Creates an entry from its parts.
    pub fn new(
        name: impl Into<String>,
        condition: impl Into<String>,
        matched: bool,
        message: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            condition: condition.into(),
            matched,
            message: message.into(),
        }
    }

    /// The observed state, preferring `message` and falling back to `condition`.
    pub fn report(&self) -> &str {
        if self.message.is_empty() {
            &self.condition
        } else {
            &self.message
        }
    }
}

/// Every evaluation recorded by a context, in order.
#[derive(Default, Clone)]
pub struct ConditionsReport {
    entries: Arc<RwLock<Vec<ConditionEntry>>>,
}

impl ConditionsReport {
    /// Creates an empty report.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one evaluation and answers it back.
    pub fn record(
        &self,
        name: impl Into<String>,
        condition: impl Into<String>,
        matched: bool,
        message: impl Into<String>,
    ) -> ConditionEntry {
        self.record_entry(ConditionEntry::new(name, condition, matched, message))
    }

    /// Records a prebuilt entry.
    pub fn record_entry(&self, entry: ConditionEntry) -> ConditionEntry {
        self.entries.write().unwrap().push(entry.clone());
        entry
    }

    /// Every entry, in the order it was recorded.
    pub fn entries(&self) -> Vec<ConditionEntry> {
        self.entries.read().unwrap().clone()
    }

    /// Entries whose requirement held.
    pub fn positive_matches(&self) -> Vec<ConditionEntry> {
        self.entries()
            .into_iter()
            .filter(|entry| entry.matched)
            .collect()
    }

    /// Entries whose requirement did not hold.
    pub fn negative_matches(&self) -> Vec<ConditionEntry> {
        self.entries()
            .into_iter()
            .filter(|entry| !entry.matched)
            .collect()
    }

    /// How many evaluations were recorded.
    pub fn len(&self) -> usize {
        self.entries.read().unwrap().len()
    }

    /// Whether nothing was recorded yet.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// When a job runs, mirroring the real [`JobTiming`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobTiming {
    /// Runs every period, measured from the start of the previous run.
    FixedRate(Duration),
    /// Runs every period, measured from the end of the previous run.
    FixedDelay(Duration),
}

/// Snapshot of one job for introspection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobDescription {
    pub name: String,
    pub timing: JobTiming,
    pub initial_delay: Duration,
    pub state: JobState,
    pub executions: u64,
    pub failures: u64,
    pub last_error: Option<String>,
    pub last_duration: Option<Duration>,
}

/// Lifecycle state of one job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    /// Registered, waiting for the scheduler to be started.
    Scheduled,
    /// Running on its cadence.
    Running,
    /// Shutting down, waiting for the current run.
    Draining,
    /// Stopped.
    Stopped,
}

/// Failures reported when scheduling a job.
#[derive(Debug, PartialEq, Eq)]
pub enum ScheduleError {
    /// A job with the same name is already registered.
    DuplicateJob(String),
    /// Job names must not be blank.
    InvalidName,
    /// The scheduler needs a Tokio runtime to spawn jobs.
    NoRuntime,
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScheduleError::DuplicateJob(name) => {
                write!(formatter, "a job named `{name}` is already registered")
            }
            ScheduleError::InvalidName => write!(formatter, "job names must not be empty"),
            ScheduleError::NoRuntime => write!(
                formatter,
                "starting scheduled jobs requires a running Tokio runtime"
            ),
        }
    }
}

impl std::error::Error for ScheduleError {}

/// Owns the jobs of one context; it records them and never runs them, which is
/// all the autoconfigure tests need to see what a configuration scheduled.
#[derive(Default)]
pub struct JobScheduler {
    jobs: RwLock<Vec<JobDescription>>,
}

impl JobScheduler {
    /// Creates a scheduler with no jobs.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a job, refusing a name that is already taken.
    pub fn schedule<F, Fut>(
        &self,
        name: impl Into<String>,
        timing: JobTiming,
        _job: F,
    ) -> Result<(), ScheduleError>
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(ScheduleError::InvalidName);
        }
        let mut jobs = self.jobs.write().unwrap();
        if jobs.iter().any(|job| job.name == name) {
            return Err(ScheduleError::DuplicateJob(name));
        }
        jobs.push(JobDescription {
            name,
            timing,
            initial_delay: Duration::ZERO,
            state: JobState::Scheduled,
            executions: 0,
            failures: 0,
            last_error: None,
            last_duration: None,
        });
        Ok(())
    }

    /// Every job, in registration order.
    pub fn descriptions(&self) -> Vec<JobDescription> {
        self.jobs.read().unwrap().clone()
    }

    /// Whether the scheduler is running; this shim never starts.
    pub fn is_running(&self) -> bool {
        false
    }
}

/// Renders the same profile requirement the real crate renders.
pub fn describe_profiles(profiles: &[&str]) -> String {
    let expressions = profiles
        .iter()
        .map(|profile| format!("\"{profile}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!("profile any([{expressions}])")
}

/// Renders the same profile observation the real crate renders.
pub fn observe_active_profiles(environment: &Environment) -> String {
    format!(
        "active profiles are {}",
        describe_active_profiles(environment)
    )
}

/// Renders the active profiles for diagnostics, like the real crate does.
pub fn describe_active_profiles(environment: &Environment) -> String {
    let profiles = environment.active_profiles();
    if profiles.is_empty() {
        "no active profile".to_owned()
    } else {
        format!("[{}]", profiles.join(", "))
    }
}

/// Severity of a log record, mirroring the real [`LogLevel`].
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
    /// Every level, in the order `/actuator/loggers` reports them.
    pub const ALL: [LogLevel; 6] = [
        LogLevel::Trace,
        LogLevel::Debug,
        LogLevel::Info,
        LogLevel::Warn,
        LogLevel::Error,
        LogLevel::Off,
    ];

    /// Uppercase name used in configuration.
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

    /// Parses a level case-insensitively, ignoring surrounding whitespace.
    pub fn from_str(text: &str) -> Result<Self, LoggingError> {
        match text.trim().to_ascii_uppercase().as_str() {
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

impl Default for LogLevel {
    /// `INFO`, matching Spring Boot's default root level.
    fn default() -> Self {
        Self::Info
    }
}

impl fmt::Display for LogLevel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Failures reported while configuring logging, named like the real ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoggingError {
    /// A level name outside [`LogLevel::ALL`] was supplied.
    UnknownLevel { level: String },
    /// A `logging.level.*` property named no target.
    MissingTarget { key: String },
    /// A `logging.level.*` property carried an unusable value.
    InvalidLevel { key: String, value: String },
}

impl fmt::Display for LoggingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoggingError::UnknownLevel { level } => write!(
                formatter,
                "`{level}` is not a log level; use TRACE, DEBUG, INFO, WARN, ERROR, or OFF"
            ),
            LoggingError::MissingTarget { key } => write!(
                formatter,
                "`{key}` does not name a logger; use logging.level.root or logging.level.<target>"
            ),
            LoggingError::InvalidLevel { key, value } => {
                write!(formatter, "`{key}` has an invalid log level `{value}`")
            }
        }
    }
}

impl std::error::Error for LoggingError {}

/// Mirrors `LogRegistry`: a default level plus per-target levels.
///
/// `apply_environment` reproduces the real key handling — a bare `logging.level`
/// and `logging.level.root` both set the default, other keys keep their dots so a
/// module path works, an empty target or an unknown level is an error — because
/// that behaviour is what the auto-configuration tests assert.
#[derive(Debug)]
pub struct LogRegistry {
    default_level: RwLock<LogLevel>,
    target_levels: RwLock<std::collections::BTreeMap<String, LogLevel>>,
}

impl Default for LogRegistry {
    fn default() -> Self {
        Self {
            default_level: RwLock::new(LogLevel::default()),
            target_levels: RwLock::new(std::collections::BTreeMap::new()),
        }
    }
}

static GLOBAL_REGISTRY: std::sync::OnceLock<Arc<LogRegistry>> = std::sync::OnceLock::new();

impl LogRegistry {
    /// Creates a registry with the default level.
    pub fn new() -> Self {
        Self::default()
    }

    /// The process-wide registry the macros and the actuator share.
    pub fn global() -> Arc<LogRegistry> {
        Arc::clone(GLOBAL_REGISTRY.get_or_init(|| Arc::new(LogRegistry::new())))
    }

    /// The default level, equivalent to `ROOT`.
    pub fn default_level(&self) -> LogLevel {
        *self.default_level.read().unwrap()
    }

    /// Sets the default level.
    pub fn set_default_level(&self, level: LogLevel) {
        *self.default_level.write().unwrap() = level;
    }

    /// Sets the level of one target; `ROOT` or an empty name sets the default.
    pub fn set_level(&self, target: &str, level: LogLevel) {
        if is_root(target) {
            self.set_default_level(level);
            return;
        }
        self.target_levels
            .write()
            .unwrap()
            .insert(target.to_owned(), level);
    }

    /// Removes an explicit level, restoring the default on `ROOT`.
    pub fn reset_level(&self, target: &str) -> Option<LogLevel> {
        if is_root(target) {
            let mut level = self.default_level.write().unwrap();
            return Some(std::mem::replace(&mut *level, LogLevel::default()));
        }
        self.target_levels.write().unwrap().remove(target)
    }

    /// The level explicitly configured for `target`, when there is one.
    pub fn configured_level(&self, target: &str) -> Option<LogLevel> {
        if is_root(target) {
            return Some(self.default_level());
        }
        self.target_levels.read().unwrap().get(target).copied()
    }

    /// Every explicitly configured target, sorted by name.
    pub fn targets(&self) -> Vec<(String, LogLevel)> {
        self.target_levels
            .read()
            .unwrap()
            .iter()
            .map(|(target, level)| (target.clone(), *level))
            .collect()
    }

    /// The level that applies to `target`: exact, then longest ancestor, then default.
    pub fn level_for(&self, target: &str) -> LogLevel {
        let levels = self.target_levels.read().unwrap();
        if !target.is_empty() {
            if let Some(level) = levels.get(target) {
                return *level;
            }
            let mut prefix = target.to_owned();
            while let Some(index) = prefix.rfind(['.', ':']) {
                prefix.truncate(index);
                let candidate = prefix.trim_end_matches(['.', ':']);
                if candidate.is_empty() {
                    break;
                }
                if let Some(level) = levels.get(candidate) {
                    return *level;
                }
            }
        }
        self.default_level()
    }

    /// Applies every `logging.level.<target>` property from `environment`.
    pub fn apply_environment(
        &self,
        environment: &Environment,
    ) -> Result<Vec<(String, LogLevel)>, LoggingError> {
        let prefix = "logging.level.";
        let bare_prefix = "logging.level";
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

fn is_root(target: &str) -> bool {
    let trimmed = target.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case("root")
}
