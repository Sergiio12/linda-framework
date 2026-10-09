//! Hot configuration refresh.
//!
//! Long-running services need to pick up edited configuration files without a
//! restart. This module models that operation as a pure function over two
//! [`Environment`] snapshots: [`ConfigurationSources`] remembers *where* the
//! configuration came from, [`Reload`] pairs the freshly built environment with a
//! [`RefreshReport`] describing every property that was added, updated, or
//! removed, and [`EnvironmentChangeEvent`] is the event an application context
//! publishes so listeners can react, mirroring Spring Cloud's
//! `EnvironmentChangeEvent`.
//!
//! Reloading can also be automatic: [`ConfigurationWatcher`] polls the sources and
//! compares a [`ConfigurationSignature`] — size, modification time, and a content
//! checksum per file — so it only rebuilds the environment when a file really
//! changed, which is what `configuration.refresh-interval` (see
//! [`RefreshProperties`]) turns on for a running context. The checksum is what
//! makes detection exact: a same-size edit written within the timestamp
//! granularity of the filesystem still moves the signature.
//!
//! Reports never leak secrets: keys that [`crate::is_sensitive`] recognises are
//! rendered as [`crate::MASKED_VALUE`] by [`PropertyChange::display_previous`],
//! [`PropertyChange::display_current`], [`PropertyChange::to_json`], and
//! [`RefreshReport::display_lines`].
//!
//! ```
//! use linda_core::{ConfigurationSources, Environment, EnvironmentBuilder};
//!
//! let previous = EnvironmentBuilder::new().property("server.port", "8080").build();
//! let current = EnvironmentBuilder::new().property("server.port", "9090").build();
//! let report = linda_core::RefreshReport::between(&previous, &current);
//! assert_eq!(report.changed_keys(), vec!["server.port"]);
//! assert_eq!(report.summary(), "1 property changed (0 added, 1 updated, 0 removed)");
//! ```

use crate::property_sources::{is_sensitive, masked_value, push_json_string};
use crate::Environment;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use thiserror::Error;

/// Records where an application reads its configuration from.
///
/// The sources mirror what [`Environment::from_directory`] reads: the base
/// `application.toml`, one `application-<profile>.toml` per active profile, the
/// `.env` file of the directory, then `LINDA_*` variables. Keeping the directory
/// and the profile list means the configuration can be rebuilt later with
/// [`ConfigurationSources::load`] and compared with
/// [`ConfigurationSources::reload`].
///
/// A `.env` that selects a profile contributes that profile too, so
/// [`ConfigurationSources::signature`] watches the files a reload would actually
/// read.
///
/// By default variables are read from the process environment when a reload
/// happens; [`ConfigurationSources::with_variables`] pins a fixed set instead,
/// which keeps tests independent from whatever the test runner exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigurationSources {
    directory: PathBuf,
    profiles: Vec<String>,
    variables: Option<Vec<(String, String)>>,
}

impl ConfigurationSources {
    /// Watches `directory` with no profile selected yet.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            profiles: Vec::new(),
            variables: None,
        }
    }

    /// Adds profiles whose `application-<profile>.toml` files are loaded.
    ///
    /// Profiles accumulate in order, exactly like
    /// [`crate::EnvironmentBuilder::profile`], so the last one has the highest
    /// precedence.
    pub fn with_profiles(mut self, profiles: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.profiles.extend(profiles.into_iter().map(Into::into));
        self
    }

    /// Reads `variables` instead of the process environment.
    ///
    /// Only variables with the `LINDA_` prefix are used, and `LINDA_PROFILE` is
    /// honoured, so a pinned set behaves like a real environment.
    pub fn with_variables(mut self, variables: impl IntoIterator<Item = (String, String)>) -> Self {
        self.variables = Some(variables.into_iter().collect());
        self
    }

    /// Directory holding `application.toml` and its profile variants.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Profiles loaded after the base file, in increasing precedence.
    pub fn profiles(&self) -> &[String] {
        &self.profiles
    }

    /// Whether a reload reads the process environment for `LINDA_*` variables.
    pub fn uses_process_environment(&self) -> bool {
        self.variables.is_none()
    }

    /// Every profile that a load reads: the declared ones plus `LINDA_PROFILE`.
    ///
    /// `LINDA_PROFILE` may itself be overridden by the variable set, so the list
    /// reflects what [`ConfigurationSources::load`] will read — which is also what
    /// [`ConfigurationSources::signature`] watches. The `.env` file of the
    /// directory is the last place the name is looked for, exactly where
    /// [`Environment::from_directory`] puts it: after a real variable.
    ///
    /// A `.env` that cannot be read is ignored here rather than reported, because
    /// this method cannot fail; [`ConfigurationSources::load`] and
    /// [`ConfigurationSources::signature`] report it.
    pub fn effective_profiles(&self) -> Vec<String> {
        let mut profiles = self.profiles.clone();
        let profile_list = match &self.variables {
            Some(variables) => variables
                .iter()
                .find(|(name, _)| name == "LINDA_PROFILE")
                .map(|(_, value)| value.clone()),
            None => std::env::var("LINDA_PROFILE").ok(),
        }
        .or_else(|| {
            self.dotenv_variables()
                .ok()
                .and_then(|dotenv| dotenv.get("LINDA_PROFILE").cloned())
        });
        if let Some(profile_list) = profile_list {
            for profile in profile_list
                .split(',')
                .map(str::trim)
                .filter(|profile| !profile.is_empty())
            {
                if !profiles.iter().any(|known| known == profile) {
                    profiles.push(profile.to_owned());
                }
            }
        }
        profiles
    }

    /// Reads the `.env` file of the source directory, when it exists.
    fn dotenv_variables(
        &self,
    ) -> Result<std::collections::BTreeMap<String, String>, crate::EnvironmentError> {
        let path = self.directory.join(".env");
        crate::dotenv::read_if_exists(&path)
            .map_err(|source| crate::EnvironmentError::DotEnv { path, source })
    }

    /// Captures a cheap fingerprint of every file a reload would read.
    ///
    /// The signature records the length and modification time of
    /// `application.toml`, one `application-<profile>.toml` per effective profile,
    /// and the `.env` file of the directory, with `None` for absent files.
    /// Comparing it before reloading lets a watcher skip the work when nothing
    /// moved, and it never fails for a missing file — only for metadata that cannot
    /// be read at all, which a reload would fail on too.
    ///
    /// `.env` is stamped from its bytes, without parsing it: a file with a broken
    /// line still moves the signature when it is fixed, which is what makes the
    /// watcher reload instead of dying, and the parse error is reported by
    /// [`ConfigurationSources::load`] where the caller can act on it.
    pub fn signature(&self) -> Result<ConfigurationSignature, crate::EnvironmentError> {
        let mut entries = Vec::new();
        let mut paths = vec![self.directory.join("application.toml")];
        for profile in self.effective_profiles() {
            paths.push(self.directory.join(format!("application-{profile}.toml")));
        }
        // `.env` is watched last: it is where a profile name may come from, so a
        // change there can add or remove profile files on the next signature.
        paths.push(self.directory.join(".env"));
        for path in paths {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_owned)
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            let stamp = match std::fs::read(&path) {
                Ok(contents) => Some(FileStamp {
                    length: contents.len() as u64,
                    modified: std::fs::metadata(&path)
                        .ok()
                        .and_then(|metadata| metadata.modified().ok()),
                    checksum: checksum(&contents),
                }),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(source) => {
                    return Err(crate::EnvironmentError::Io {
                        path: path.clone(),
                        source,
                    })
                }
            };
            entries.push(SourceStamp { name, stamp });
        }
        Ok(ConfigurationSignature { entries })
    }

    /// Builds an environment from the configuration files and variables.
    pub fn load(&self) -> Result<Environment, crate::EnvironmentError> {
        let variables = match &self.variables {
            Some(variables) => variables.clone(),
            None => std::env::vars().collect(),
        };
        Environment::from_directory_with_variables(
            &self.directory,
            self.profiles.clone(),
            variables,
        )
    }

    /// Reloads the configuration and compares it with `current`.
    ///
    /// The returned [`Reload`] carries both the freshly built environment — which
    /// the caller installs — and the diff against `current`, so a refresh is one
    /// filesystem read plus one pass over the winning values.
    pub fn reload(&self, current: &Environment) -> Result<Reload, crate::EnvironmentError> {
        let environment = self.load()?;
        let report = RefreshReport::between(current, &environment);
        Ok(Reload {
            environment,
            report,
        })
    }
}

/// A freshly loaded environment next to what changed since the last one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reload {
    /// Environment built from the current contents of every source.
    pub environment: Environment,
    /// Properties added, updated, or removed relative to the previous snapshot.
    pub report: RefreshReport,
}

impl Reload {
    /// Splits the reload into its two halves.
    pub fn into_parts(self) -> (Environment, RefreshReport) {
        (self.environment, self.report)
    }
}

/// FNV-1a hash of `contents`, used by [`FileStamp`] to detect same-size edits.
fn checksum(contents: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in contents {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Length, modification time, and content checksum of one configuration file.
///
/// The checksum is an FNV-1a hash of the bytes, cheap enough to compute on every
/// poll and exact enough to catch an edit that keeps the size and lands in the
/// same timestamp tick — the one case a metadata-only fingerprint misses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    /// Size in bytes.
    pub length: u64,
    /// Last modification time, when the platform reports one.
    pub modified: Option<SystemTime>,
    /// FNV-1a hash of the file contents.
    pub checksum: u64,
}

/// Stamp of one source: the file name and its [`FileStamp`], `None` when absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceStamp {
    /// File name, such as `application-dev.toml`.
    pub name: String,
    /// Current stamp, or `None` when the file does not exist.
    pub stamp: Option<FileStamp>,
}

/// Fingerprint of every file a reload would read.
///
/// Two signatures compare equal when the same files exist with the same size,
/// modification time, and content, so an unchanged project is skipped without
/// parsing any TOML and a rewritten file is never missed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigurationSignature {
    entries: Vec<SourceStamp>,
}

impl ConfigurationSignature {
    /// One entry per candidate file, in load order.
    pub fn entries(&self) -> &[SourceStamp] {
        &self.entries
    }

    /// Files that currently exist, with their stamps.
    pub fn files(&self) -> Vec<(&str, FileStamp)> {
        self.entries
            .iter()
            .filter_map(|entry| entry.stamp.map(|stamp| (entry.name.as_str(), stamp)))
            .collect()
    }

    /// Whether every candidate file is absent.
    pub fn is_empty(&self) -> bool {
        self.entries.iter().all(|entry| entry.stamp.is_none())
    }
}

/// What one [`ConfigurationWatcher::poll`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// The files look exactly as they did on the previous successful poll.
    Unchanged,
    /// The files moved, so the configuration was read again.
    ///
    /// The report may be empty — a comment or whitespace change does not alter any
    /// winning value — and the caller decides whether installing the environment
    /// is worth it. A watcher driven by a scheduled job skips the swap in that
    /// case, so listeners are not woken for an edit that changed nothing.
    Reloaded(Reload),
}

impl RefreshOutcome {
    /// Whether the sources moved since the previous poll.
    pub fn is_reloaded(&self) -> bool {
        matches!(self, Self::Reloaded(_))
    }

    /// The reload, when there was one.
    pub fn reload(&self) -> Option<&Reload> {
        match self {
            Self::Unchanged => None,
            Self::Reloaded(reload) => Some(reload),
        }
    }
}

/// What a watcher-driven job should do after one poll.
///
/// [`ConfigurationWatcher::tick`] classifies a poll into these three cases so the
/// job that runs on a timer only has to install what is worth installing: a poll
/// with no changes, a file that moved without changing any winning value, and a
/// real reload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchedRefresh {
    /// The files look exactly as they did on the previous poll.
    Idle,
    /// The files moved, but no winning value changed: nothing to install.
    NoEffectiveChange,
    /// The configuration changed and should be installed.
    Reload(Reload),
}

impl WatchedRefresh {
    /// Whether the caller should install the environment and publish the event.
    pub fn should_install(&self) -> bool {
        matches!(self, Self::Reload(_))
    }

    /// The reload to install, when there is one.
    pub fn reload(&self) -> Option<&Reload> {
        match self {
            Self::Idle | Self::NoEffectiveChange => None,
            Self::Reload(reload) => Some(reload),
        }
    }
}

/// Polls [`ConfigurationSources`] and reloads only when the files moved.
///
/// ```no_run
/// use std::time::Duration;
/// use linda_core::{ConfigurationSources, ConfigurationWatcher};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let sources = ConfigurationSources::new(".").with_profiles(["dev"]);
/// let environment = sources.load()?;
/// let mut watcher = ConfigurationWatcher::new(sources)?;
/// // Later, from a scheduled job:
/// if let Some(reload) = watcher.poll(&environment)?.reload() {
///     println!("{}", reload.report.summary());
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct ConfigurationWatcher {
    sources: ConfigurationSources,
    signature: ConfigurationSignature,
    polls: u64,
    reloads: u64,
}

impl ConfigurationWatcher {
    /// Creates a watcher primed with the current signature of `sources`.
    ///
    /// Priming means the first [`ConfigurationWatcher::poll`] only reports a
    /// change when the files moved after the watcher was created, so an
    /// application does not reload the configuration it just loaded.
    pub fn new(sources: ConfigurationSources) -> Result<Self, crate::EnvironmentError> {
        let signature = sources.signature()?;
        Ok(Self {
            sources,
            signature,
            polls: 0,
            reloads: 0,
        })
    }

    /// The sources this watcher reads.
    pub fn sources(&self) -> &ConfigurationSources {
        &self.sources
    }

    /// Signature captured by the previous successful poll.
    pub fn signature(&self) -> &ConfigurationSignature {
        &self.signature
    }

    /// How many times [`ConfigurationWatcher::poll`] ran.
    pub fn polls(&self) -> u64 {
        self.polls
    }

    /// How many polls found changed files and reloaded successfully.
    pub fn reloads(&self) -> u64 {
        self.reloads
    }

    /// Reloads only when the files changed, and compares against `current`.
    ///
    /// A failed reload (a malformed file, an unreadable directory) returns the
    /// error and keeps the previous signature, so the next poll retries instead of
    /// silently skipping the change.
    pub fn poll(
        &mut self,
        current: &Environment,
    ) -> Result<RefreshOutcome, crate::EnvironmentError> {
        self.polls += 1;
        let signature = self.sources.signature()?;
        if signature == self.signature {
            return Ok(RefreshOutcome::Unchanged);
        }
        let reload = self.sources.reload(current)?;
        self.signature = self.sources.signature()?;
        self.reloads += 1;
        Ok(RefreshOutcome::Reloaded(reload))
    }

    /// Polls and classifies in one step, which is what a scheduled job does.
    ///
    /// The difference from [`ConfigurationWatcher::poll`] is the third case: a file
    /// that moved without changing any winning value — a comment, a re-ordered
    /// table — becomes [`WatchedRefresh::NoEffectiveChange`] instead of a reload
    /// with an empty report, so the job never wakes listeners for an edit that
    /// changed nothing.
    pub fn tick(
        &mut self,
        current: &Environment,
    ) -> Result<WatchedRefresh, crate::EnvironmentError> {
        Ok(match self.poll(current)? {
            RefreshOutcome::Unchanged => WatchedRefresh::Idle,
            RefreshOutcome::Reloaded(reload) => {
                if reload.report.is_empty() {
                    WatchedRefresh::NoEffectiveChange
                } else {
                    WatchedRefresh::Reload(reload)
                }
            }
        })
    }
}

/// `configuration.*` properties that drive automatic reloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshProperties {
    /// How often the sources are polled; `None` keeps automatic reload off.
    pub interval: Option<Duration>,
}

impl RefreshProperties {
    /// Property that turns automatic reload on and sets its period.
    pub const INTERVAL_KEY: &'static str = "configuration.refresh-interval";

    /// Reads `configuration.*` from `environment`, keeping the defaults for absent
    /// keys.
    ///
    /// `configuration.refresh-interval` takes the same spellings as the scheduler
    /// (`250ms`, `30s`, `2m`, …). `0` disables automatic reload explicitly, and a
    /// malformed value fails the startup instead of being ignored.
    pub fn from_environment(environment: &Environment) -> Result<Self, RefreshError> {
        let Some(spelling) = environment.get(Self::INTERVAL_KEY) else {
            return Ok(Self::default());
        };
        let interval = crate::parse_duration(spelling).map_err(|reason| {
            RefreshError::InvalidConfiguration {
                key: Self::INTERVAL_KEY.to_owned(),
                reason,
            }
        })?;
        Ok(Self {
            interval: (interval > Duration::ZERO).then_some(interval),
        })
    }

    /// Whether automatic reload is on.
    pub fn is_enabled(&self) -> bool {
        self.interval.is_some()
    }
}

/// Errors raised while configuring automatic configuration reload.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RefreshError {
    #[error("invalid configuration property `{key}`: {reason}")]
    InvalidConfiguration {
        /// Property that carries the malformed value.
        key: String,
        /// Why the value was rejected.
        reason: String,
    },
}

/// How a property changed between two environments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PropertyChangeKind {
    /// The key is only present in the new environment.
    Added,
    /// The key exists in both environments with different winning values.
    Updated,
    /// The key disappeared from every source.
    Removed,
}

impl PropertyChangeKind {
    /// Stable lowercase name used in reports and JSON payloads.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Updated => "updated",
            Self::Removed => "removed",
        }
    }
}

impl std::fmt::Display for PropertyChangeKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Outcome of re-binding one configuration struct during a refresh.
///
/// A struct whose values no longer satisfy its binding keeps the instance it had
/// and reports the reason here, so a refresh never hides a prefix that needs
/// fixing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebindReport {
    /// Rust type name of the configuration struct.
    pub type_name: &'static str,
    /// Binding error message, `None` when the struct was re-bound.
    pub error: Option<String>,
}

impl RebindReport {
    /// Records a successful re-binding.
    pub fn rebound(type_name: &'static str) -> Self {
        Self {
            type_name,
            error: None,
        }
    }

    /// Records a re-binding that failed with `error`.
    pub fn failed(type_name: &'static str, error: impl Into<String>) -> Self {
        Self {
            type_name,
            error: Some(error.into()),
        }
    }

    /// Whether the struct was re-bound from the new environment.
    pub fn succeeded(&self) -> bool {
        self.error.is_none()
    }
}

/// One property that changed between two environments.
///
/// `origin` names the source of the new value; for a removed property it names
/// the source that used to provide it, so the report always explains where the
/// value came from. Values are stored raw and masked on the way out by
/// [`PropertyChange::display_previous`], [`PropertyChange::display_current`], and
/// [`PropertyChange::to_json`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyChange {
    /// Fully qualified property name.
    pub key: String,
    /// Winning value before the reload, `None` when the key was absent.
    pub previous: Option<String>,
    /// Winning value after the reload, `None` when the key disappeared.
    pub current: Option<String>,
    /// Source of the new value, or of the old one for a removal.
    pub origin: Option<String>,
}

impl PropertyChange {
    /// Classifies this change from the values it carries.
    pub fn kind(&self) -> PropertyChangeKind {
        match (&self.previous, &self.current) {
            (None, Some(_)) => PropertyChangeKind::Added,
            (Some(_), None) => PropertyChangeKind::Removed,
            _ => PropertyChangeKind::Updated,
        }
    }

    /// Whether the key looks like a secret and is masked in reports.
    pub fn is_sensitive(&self) -> bool {
        is_sensitive(&self.key)
    }

    /// Previous value, masked when the key is sensitive.
    pub fn display_previous(&self) -> Option<String> {
        self.previous
            .as_deref()
            .map(|value| masked_value(&self.key, value))
    }

    /// Current value, masked when the key is sensitive.
    pub fn display_current(&self) -> Option<String> {
        self.current
            .as_deref()
            .map(|value| masked_value(&self.key, value))
    }

    /// One-line `+`/`~`/`-` rendering used by terminals and logs.
    pub fn display_line(&self) -> String {
        let marker = match self.kind() {
            PropertyChangeKind::Added => '+',
            PropertyChangeKind::Updated => '~',
            PropertyChangeKind::Removed => '-',
        };
        let rendered = match (self.display_previous(), self.display_current()) {
            (None, Some(current)) => current,
            (Some(previous), None) => previous,
            (Some(previous), Some(current)) => format!("{previous} -> {current}"),
            (None, None) => String::new(),
        };
        match &self.origin {
            Some(origin) => format!("{marker} {}: {rendered} ({origin})", self.key),
            None => format!("{marker} {}: {rendered}", self.key),
        }
    }

    /// Appends this change to `json` as an object literal.
    pub fn write_json(&self, json: &mut String) {
        json.push_str("{\"key\":");
        push_json_string(json, &self.key);
        json.push_str(",\"kind\":");
        push_json_string(json, self.kind().as_str());
        json.push_str(",\"previous\":");
        match self.display_previous() {
            Some(value) => push_json_string(json, &value),
            None => json.push_str("null"),
        }
        json.push_str(",\"current\":");
        match self.display_current() {
            Some(value) => push_json_string(json, &value),
            None => json.push_str("null"),
        }
        json.push_str(",\"origin\":");
        match &self.origin {
            Some(origin) => push_json_string(json, origin),
            None => json.push_str("null"),
        }
        json.push('}');
    }

    /// JSON object describing this change, with secrets masked.
    pub fn to_json(&self) -> String {
        let mut json = String::new();
        self.write_json(&mut json);
        json
    }
}

/// Everything that changed during one configuration refresh.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefreshReport {
    changes: Vec<PropertyChange>,
    previous_profiles: Vec<String>,
    active_profiles: Vec<String>,
}

impl RefreshReport {
    /// An empty report, used when a refresh finds nothing to do.
    pub fn new() -> Self {
        Self::default()
    }

    /// Diffs the winning values of `previous` and `current`.
    ///
    /// Only properties that survive into the effective configuration are
    /// compared, so a value that was overridden by a higher-precedence source
    /// both before and after the reload is not reported. Changes are ordered by
    /// key, which keeps reports stable enough to assert on and to diff in logs.
    pub fn between(previous: &Environment, current: &Environment) -> Self {
        let before = previous.properties();
        let after = current.properties();
        let mut changes = Vec::new();
        for (key, value) in after {
            match before.get(key) {
                Some(previous_value) if previous_value == value => {}
                Some(previous_value) => changes.push(PropertyChange {
                    key: key.clone(),
                    previous: Some(previous_value.clone()),
                    current: Some(value.clone()),
                    origin: current.origin(key).map(str::to_owned),
                }),
                None => changes.push(PropertyChange {
                    key: key.clone(),
                    previous: None,
                    current: Some(value.clone()),
                    origin: current.origin(key).map(str::to_owned),
                }),
            }
        }
        for (key, value) in before {
            if !after.contains_key(key) {
                changes.push(PropertyChange {
                    key: key.clone(),
                    previous: Some(value.clone()),
                    current: None,
                    origin: previous.origin(key).map(str::to_owned),
                });
            }
        }
        changes.sort_by(|left, right| left.key.cmp(&right.key));
        Self {
            changes,
            previous_profiles: previous.active_profiles().to_vec(),
            active_profiles: current.active_profiles().to_vec(),
        }
    }

    /// Every change, ordered by property name.
    pub fn changes(&self) -> &[PropertyChange] {
        &self.changes
    }

    /// Whether the reload left the effective configuration untouched.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// How many properties changed.
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    /// Names of every changed property, ordered by name.
    pub fn changed_keys(&self) -> Vec<&str> {
        self.changes
            .iter()
            .map(|change| change.key.as_str())
            .collect()
    }

    /// Changes of one kind, ordered by property name.
    pub fn matching(&self, kind: PropertyChangeKind) -> Vec<&PropertyChange> {
        self.changes
            .iter()
            .filter(|change| change.kind() == kind)
            .collect()
    }

    /// Profiles that were active before the reload.
    pub fn previous_profiles(&self) -> &[String] {
        &self.previous_profiles
    }

    /// Profiles that are active after the reload.
    pub fn active_profiles(&self) -> &[String] {
        &self.active_profiles
    }

    /// Whether the profile list itself changed.
    pub fn profiles_changed(&self) -> bool {
        self.previous_profiles != self.active_profiles
    }

    /// Whether any sensitive key changed.
    pub fn has_sensitive_changes(&self) -> bool {
        self.changes.iter().any(PropertyChange::is_sensitive)
    }

    /// Counts of `(added, updated, removed)` changes.
    pub fn counts(&self) -> (usize, usize, usize) {
        let mut counts = (0, 0, 0);
        for change in &self.changes {
            match change.kind() {
                PropertyChangeKind::Added => counts.0 += 1,
                PropertyChangeKind::Updated => counts.1 += 1,
                PropertyChangeKind::Removed => counts.2 += 1,
            }
        }
        counts
    }

    /// One-line summary such as `2 properties changed (1 added, 1 updated, 0 removed)`.
    pub fn summary(&self) -> String {
        if self.changes.is_empty() {
            return "no configuration changes".to_owned();
        }
        let (added, updated, removed) = self.counts();
        let noun = if self.changes.len() == 1 {
            "property changed"
        } else {
            "properties changed"
        };
        format!(
            "{} {noun} ({added} added, {updated} updated, {removed} removed)",
            self.changes.len()
        )
    }

    /// One line per change, with secrets masked.
    pub fn display_lines(&self) -> Vec<String> {
        let mut lines = self
            .changes
            .iter()
            .map(PropertyChange::display_line)
            .collect::<Vec<_>>();
        if self.profiles_changed() {
            lines.push(format!(
                "~ profiles: {} -> {}",
                self.previous_profiles.join(","),
                self.active_profiles.join(",")
            ));
        }
        lines
    }

    /// Builds the event an application context publishes after reloading.
    pub fn event(&self) -> EnvironmentChangeEvent {
        EnvironmentChangeEvent {
            report: self.clone(),
        }
    }

    /// Serialises this report with the same field names the actuator uses.
    pub fn to_json(&self) -> String {
        self.to_json_with_rebinds(&[])
    }

    /// Serialises this report plus the re-binding outcomes of a refresh.
    ///
    /// The payload adds `rebound` and `rebindErrors` to the report fields, which
    /// is the body `/actuator/refresh` returns.
    pub fn to_json_with_rebinds(&self, rebinds: &[RebindReport]) -> String {
        let mut json = String::from("{\"changedKeys\":[");
        for (index, key) in self.changed_keys().iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            push_json_string(&mut json, key);
        }
        json.push_str("],\"changes\":[");
        for (index, change) in self.changes.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            change.write_json(&mut json);
        }
        json.push_str("],\"profilesChanged\":");
        json.push_str(if self.profiles_changed() {
            "true"
        } else {
            "false"
        });
        json.push_str(",\"previousProfiles\":[");
        for (index, profile) in self.previous_profiles.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            push_json_string(&mut json, profile);
        }
        json.push_str("],\"activeProfiles\":[");
        for (index, profile) in self.active_profiles.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            push_json_string(&mut json, profile);
        }
        json.push_str("],\"rebound\":[");
        for (index, rebind) in rebinds
            .iter()
            .filter(|rebind| rebind.succeeded())
            .enumerate()
        {
            if index > 0 {
                json.push(',');
            }
            push_json_string(&mut json, rebind.type_name);
        }
        json.push_str("],\"rebindErrors\":{");
        for (index, rebind) in rebinds
            .iter()
            .filter(|rebind| !rebind.succeeded())
            .enumerate()
        {
            if index > 0 {
                json.push(',');
            }
            push_json_string(&mut json, rebind.type_name);
            json.push(':');
            push_json_string(&mut json, rebind.error.as_deref().unwrap_or_default());
        }
        json.push_str("}}");
        json
    }
}

/// Published on the context event bus after a successful refresh.
///
/// Listeners receive the full [`RefreshReport`], so a component can re-apply
/// derived state — logging levels, pool sizes, feature flags — without reading
/// the filesystem itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentChangeEvent {
    report: RefreshReport,
}

impl EnvironmentChangeEvent {
    /// Wraps a report in an event.
    pub fn new(report: RefreshReport) -> Self {
        Self { report }
    }

    /// The report this event carries.
    pub fn report(&self) -> &RefreshReport {
        &self.report
    }

    /// Names of every changed property.
    pub fn changed_keys(&self) -> Vec<&str> {
        self.report.changed_keys()
    }

    /// Whether the event carries no property changes.
    pub fn is_empty(&self) -> bool {
        self.report.is_empty()
    }
}

impl std::fmt::Display for EnvironmentChangeEvent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.report.summary())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EnvironmentBuilder, MASKED_VALUE};
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    static DIRECTORY_COUNTER: AtomicU32 = AtomicU32::new(0);

    /// Creates a unique temporary directory for a test, without a dev-dependency
    /// on `tempfile`: the module stays compilable on its own, which keeps the
    /// refresh engine testable in environments without a crate registry.
    fn temporary_directory(label: &str) -> PathBuf {
        let counter = DIRECTORY_COUNTER.fetch_add(1, Ordering::SeqCst);
        let directory = std::env::temp_dir().join(format!(
            "linda-refresh-{label}-{}-{counter}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).expect("create temporary directory");
        directory
    }

    fn write_file(directory: &Path, name: &str, contents: &str) {
        fs::write(directory.join(name), contents).expect("write configuration file");
    }

    #[test]
    fn diff_classifies_additions_updates_and_removals() {
        let previous = EnvironmentBuilder::new()
            .property("keep", "same")
            .property("edit", "before")
            .property("drop", "gone")
            .build();
        let current = EnvironmentBuilder::new()
            .property("keep", "same")
            .property("edit", "after")
            .property("fresh", "new")
            .build();

        let report = RefreshReport::between(&previous, &current);

        assert_eq!(report.len(), 3);
        assert_eq!(report.changed_keys(), vec!["drop", "edit", "fresh"]);
        assert_eq!(
            report.matching(PropertyChangeKind::Added).len(),
            1,
            "only `fresh` was added"
        );
        assert_eq!(
            report.matching(PropertyChangeKind::Updated).len(),
            1,
            "only `edit` was updated"
        );
        assert_eq!(
            report.matching(PropertyChangeKind::Removed).len(),
            1,
            "only `drop` was removed"
        );
        assert_eq!(
            report.summary(),
            "3 properties changed (1 added, 1 updated, 1 removed)"
        );
        assert_eq!(report.counts(), (1, 1, 1));
    }

    #[test]
    fn identical_environments_produce_an_empty_report() {
        let environment = EnvironmentBuilder::new()
            .property("server.port", "8080")
            .build();

        let report = RefreshReport::between(&environment, &environment);

        assert!(report.is_empty());
        assert_eq!(report.len(), 0);
        assert_eq!(report.summary(), "no configuration changes");
        assert_eq!(
            report.to_json(),
            "{\"changedKeys\":[],\"changes\":[],\"profilesChanged\":false,\
             \"previousProfiles\":[],\"activeProfiles\":[],\"rebound\":[],\"rebindErrors\":{}}"
        );
    }

    #[test]
    fn reports_name_the_source_of_the_new_value() {
        let directory = temporary_directory("origins");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        let sources = ConfigurationSources::new(&directory).with_variables(Vec::new());

        let before = sources.load().expect("load base file");
        write_file(&directory, "application.toml", "server.port = 9090\n");
        let reload = sources.reload(&before).expect("reload base file");

        let change = &reload.report.changes()[0];
        assert_eq!(change.key, "server.port");
        assert_eq!(change.kind(), PropertyChangeKind::Updated);
        assert_eq!(change.previous.as_deref(), Some("8000"));
        assert_eq!(change.current.as_deref(), Some("9090"));
        assert_eq!(change.origin.as_deref(), Some("application.toml"));
        assert_eq!(
            change.display_line(),
            "~ server.port: 8000 -> 9090 (application.toml)"
        );
        assert_eq!(reload.environment.get("server.port"), Some("9090"));

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn removed_properties_keep_the_origin_that_used_to_provide_them() {
        let directory = temporary_directory("removal");
        write_file(
            &directory,
            "application.toml",
            "database.url = \"file.db\"\n",
        );
        write_file(
            &directory,
            "application-dev.toml",
            "debug.traces = \"on\"\n",
        );
        let sources = ConfigurationSources::new(&directory)
            .with_profiles(["dev"])
            .with_variables(Vec::new());

        let before = sources.load().expect("load base and profile files");
        write_file(
            &directory,
            "application-dev.toml",
            "debug.traces = \"off\"\n",
        );
        write_file(&directory, "application.toml", "# emptied\n");
        let reload = sources.reload(&before).expect("reload");

        let removed = reload.report.matching(PropertyChangeKind::Removed);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].key, "database.url");
        assert_eq!(removed[0].origin.as_deref(), Some("application.toml"));
        assert_eq!(
            removed[0].display_line(),
            "- database.url: file.db (application.toml)"
        );
        assert!(!reload.environment.contains("database.url"));

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn reload_sees_profile_files_and_pinned_variables() {
        let directory = temporary_directory("profiles");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        write_file(&directory, "application-dev.toml", "server.port = 8080\n");
        let sources = ConfigurationSources::new(&directory)
            .with_profiles(["dev"])
            .with_variables([("LINDA_SERVER_PORT".to_owned(), "9090".to_owned())]);

        let environment = sources.load().expect("load every source");

        assert_eq!(environment.active_profiles(), ["dev".to_owned()]);
        assert_eq!(environment.get("server.port"), Some("9090"));
        assert_eq!(environment.origin("server.port"), Some("linda.environment"));
        assert!(!sources.uses_process_environment());
        assert_eq!(sources.directory(), directory.as_path());
        assert_eq!(sources.profiles(), ["dev".to_owned()]);

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn profile_changes_are_reported_next_to_property_changes() {
        let directory = temporary_directory("profile-switch");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        write_file(&directory, "application-dev.toml", "server.port = 8080\n");
        let base = ConfigurationSources::new(&directory).with_variables(Vec::new());
        let development = ConfigurationSources::new(&directory)
            .with_profiles(["dev"])
            .with_variables(Vec::new());

        let before = base.load().expect("load base file");
        let reload = development
            .reload(&before)
            .expect("reload with the profile");

        assert!(reload.report.profiles_changed());
        assert_eq!(reload.report.previous_profiles(), &[] as &[String]);
        assert_eq!(reload.report.active_profiles(), ["dev".to_owned()]);
        assert_eq!(reload.report.changed_keys(), vec!["server.port"]);
        assert_eq!(
            reload.report.display_lines().last().expect("profile line"),
            "~ profiles:  -> dev"
        );

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn sensitive_values_are_masked_in_lines_and_json() {
        let previous = EnvironmentBuilder::new()
            .property("database.password", "s3cret")
            .build();
        let current = EnvironmentBuilder::new()
            .property("database.password", "hunter2")
            .build();

        let report = RefreshReport::between(&previous, &current);
        let change = &report.changes()[0];

        assert!(change.is_sensitive());
        assert!(report.has_sensitive_changes());
        assert_eq!(change.display_previous(), Some(MASKED_VALUE.to_owned()));
        assert_eq!(change.display_current(), Some(MASKED_VALUE.to_owned()));
        assert_eq!(
            change.to_json(),
            "{\"key\":\"database.password\",\"kind\":\"updated\",\
             \"previous\":\"****\",\"current\":\"****\",\"origin\":\"linda.programmatic\"}"
        );
        assert!(!report.to_json().contains("hunter2"));
        assert!(!report.to_json().contains("s3cret"));
        assert_eq!(
            report.display_lines()[0],
            "~ database.password: **** -> **** (linda.programmatic)"
        );
    }

    #[test]
    fn json_escapes_keys_and_reports_every_kind() {
        let previous = EnvironmentBuilder::new()
            .property("quote\"key", "old\nline")
            .build();
        let current = EnvironmentBuilder::new()
            .property("quote\"key", "new\tvalue")
            .property("added.key", "1")
            .build();

        let json = RefreshReport::between(&previous, &current).to_json();

        assert!(json.starts_with("{\"changedKeys\":[\"added.key\",\"quote\\\"key\"],"));
        assert!(json.contains("\"previous\":\"old\\nline\""));
        assert!(json.contains("\"current\":\"new\\tvalue\""));
        assert!(json.contains("\"kind\":\"added\""));
        assert!(json.contains("\"profilesChanged\":false"));
        assert!(json.ends_with("\"activeProfiles\":[],\"rebound\":[],\"rebindErrors\":{}}"));
    }

    #[test]
    fn json_carries_rebound_types_and_binding_failures() {
        let previous = EnvironmentBuilder::new()
            .property("server.port", "8000")
            .build();
        let current = EnvironmentBuilder::new()
            .property("server.port", "8080")
            .build();
        let report = RefreshReport::between(&previous, &current);

        let clean = report.to_json_with_rebinds(&[
            RebindReport::rebound("ServerProperties"),
            RebindReport::rebound("DatabaseProperties"),
        ]);
        assert!(clean.contains("\"rebound\":[\"ServerProperties\",\"DatabaseProperties\"]"));
        assert!(clean.contains("\"rebindErrors\":{}"));
        assert!(clean.ends_with("\"rebindErrors\":{}}"));

        let failing = report.to_json_with_rebinds(&[
            RebindReport::rebound("ServerProperties"),
            RebindReport::failed(
                "QueueProperties",
                "missing configuration property `queue.url`",
            ),
        ]);
        assert!(failing.contains("\"rebound\":[\"ServerProperties\"]"));
        assert!(failing.contains(
            "\"rebindErrors\":{\"QueueProperties\":\"missing configuration property `queue.url`\"}"
        ));
        assert!(failing.contains("\"changedKeys\":[\"server.port\"]"));

        // The plain report keeps the same trailing fields with no re-bindings.
        assert!(report
            .to_json()
            .contains("\"rebound\":[],\"rebindErrors\":{}"));
    }

    #[test]
    fn rebind_reports_describe_success_and_failure() {
        let rebound = RebindReport::rebound("ServerProperties");
        assert!(rebound.succeeded());
        assert_eq!(rebound.error, None);

        let failed = RebindReport::failed("QueueProperties", "unset");
        assert!(!failed.succeeded());
        assert_eq!(failed.error.as_deref(), Some("unset"));
        assert_eq!(failed.type_name, "QueueProperties");
    }

    #[test]
    fn events_wrap_the_report_for_listeners() {
        let previous = EnvironmentBuilder::new()
            .property("feature.flag", "off")
            .build();
        let current = EnvironmentBuilder::new()
            .property("feature.flag", "on")
            .build();

        let report = RefreshReport::between(&previous, &current);
        let event = report.event();

        assert_eq!(event.changed_keys(), vec!["feature.flag"]);
        assert!(!event.is_empty());
        assert_eq!(event.report(), &report);
        assert_eq!(
            event.to_string(),
            "1 property changed (0 added, 1 updated, 0 removed)"
        );

        let empty = RefreshReport::new().event();
        assert!(empty.is_empty());
        assert_eq!(empty.changed_keys(), Vec::<&str>::new());
    }

    #[test]
    fn properties_parse_the_interval_and_can_disable_it() {
        let environment = EnvironmentBuilder::new().build();
        let properties = RefreshProperties::from_environment(&environment).expect("default");
        assert_eq!(properties.interval, None);
        assert!(!properties.is_enabled());

        let environment = EnvironmentBuilder::new()
            .property(RefreshProperties::INTERVAL_KEY, "5s")
            .build();
        let properties = RefreshProperties::from_environment(&environment).expect("interval");
        assert_eq!(properties.interval, Some(Duration::from_secs(5)));
        assert!(properties.is_enabled());

        // `0` is the explicit "off" spelling, so a project can disable the feature
        // per profile without deleting the key.
        let environment = EnvironmentBuilder::new()
            .property(RefreshProperties::INTERVAL_KEY, "0ms")
            .build();
        assert_eq!(
            RefreshProperties::from_environment(&environment)
                .expect("disabled")
                .interval,
            None
        );

        let environment = EnvironmentBuilder::new()
            .property(RefreshProperties::INTERVAL_KEY, "soon")
            .build();
        let error = RefreshProperties::from_environment(&environment).expect_err("invalid");
        assert_eq!(
            error,
            RefreshError::InvalidConfiguration {
                key: RefreshProperties::INTERVAL_KEY.to_owned(),
                reason: "`soon` is missing a numeric value".to_owned(),
            }
        );
    }

    #[test]
    fn effective_profiles_merge_the_declared_list_with_linda_profile() {
        let sources = ConfigurationSources::new(".")
            .with_profiles(["dev"])
            .with_variables([("LINDA_PROFILE".to_owned(), "local,prod".to_owned())]);
        assert_eq!(
            sources.effective_profiles(),
            vec!["dev".to_owned(), "local".to_owned(), "prod".to_owned()]
        );

        // A profile declared twice is watched once.
        let sources = ConfigurationSources::new(".")
            .with_profiles(["dev"])
            .with_variables([("LINDA_PROFILE".to_owned(), "dev".to_owned())]);
        assert_eq!(sources.effective_profiles(), vec!["dev".to_owned()]);
    }

    #[test]
    fn the_signature_tracks_the_files_a_reload_reads() {
        let directory = temporary_directory("signature");
        let sources = ConfigurationSources::new(&directory)
            .with_profiles(["dev"])
            .with_variables(Vec::new());

        let missing = sources.signature().expect("signature");
        assert!(missing.is_empty());
        assert_eq!(
            missing
                .entries()
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            vec!["application.toml", "application-dev.toml", ".env"]
        );
        assert!(missing.files().is_empty());

        write_file(&directory, "application.toml", "server.port = 8000\n");
        let base = sources.signature().expect("signature");
        assert_ne!(base, missing, "a new file must change the signature");
        assert_eq!(base.files().len(), 1);
        assert_eq!(base.files()[0].0, "application.toml");
        assert_eq!(
            base.files()[0].1.length,
            "server.port = 8000\n".len() as u64
        );

        // Same content, same length, and no modification: the signature is stable.
        assert_eq!(sources.signature().expect("signature"), base);

        // A different length is always detected, whatever the clock resolution is.
        write_file(
            &directory,
            "application-dev.toml",
            "logging.level = \"debug\"\n",
        );
        let with_profile = sources.signature().expect("signature");
        assert_ne!(with_profile, base);
        assert_eq!(with_profile.files().len(), 2);

        // Same size, same second: only the checksum notices, which is why the
        // stamp carries one.
        let before = sources.signature().expect("signature");
        write_file(&directory, "application.toml", "server.port = 9090\n");
        let after = sources.signature().expect("signature");
        assert_eq!(
            after.files()[0].1.length,
            before.files()[0].1.length,
            "the edit keeps the file size"
        );
        assert_ne!(after, before, "a same-size edit must move the signature");
        assert_ne!(after.files()[0].1.checksum, before.files()[0].1.checksum);

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn a_dotenv_file_is_watched_and_supplies_the_profile() {
        let directory = temporary_directory("dotenv");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        write_file(
            &directory,
            "application-dev.toml",
            "feature.enabled = true\n",
        );
        write_file(
            &directory,
            ".env",
            "LINDA_PROFILE=dev\nLINDA_SERVER_PORT=9000\n",
        );
        let sources = ConfigurationSources::new(&directory).with_variables(Vec::new());

        // The profile comes from `.env`, so `application-dev.toml` is part of what
        // a reload reads and the signature watches it.
        assert_eq!(sources.effective_profiles(), ["dev".to_owned()]);
        let signature = sources.signature().expect("signature");
        assert_eq!(
            signature
                .entries()
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            vec!["application.toml", "application-dev.toml", ".env"]
        );
        assert_eq!(
            signature.files().len(),
            3,
            "every file that exists is stamped"
        );

        let environment = sources.load().expect("load with `.env`");
        assert_eq!(environment.active_profiles(), ["dev".to_owned()]);
        assert_eq!(environment.get("server.port"), Some("9000"));
        assert_eq!(environment.origin("server.port"), Some(".env"));
        assert_eq!(environment.get_bool("feature.enabled"), Some(true));

        // Editing only `.env` moves the signature, and the reload reports the
        // property it changed.
        write_file(
            &directory,
            ".env",
            "LINDA_PROFILE=dev\nLINDA_SERVER_PORT=9100\n",
        );
        assert_ne!(sources.signature().expect("signature"), signature);
        let reload = sources.reload(&environment).expect("reload");
        assert_eq!(reload.report.changed_keys(), vec!["server.port"]);
        assert_eq!(reload.environment.get("server.port"), Some("9100"));

        // Dropping the file falls back to the TOML values. The profile went with
        // it — `.env` was the only place that named `dev` — so `application-dev.toml`
        // stops being read and the report says so.
        fs::remove_file(directory.join(".env")).expect("remove `.env`");
        let reload = sources.reload(&reload.environment).expect("reload");
        assert_eq!(
            reload.report.changed_keys(),
            vec!["feature.enabled", "server.port"]
        );
        let port = reload
            .report
            .changes()
            .iter()
            .find(|change| change.key == "server.port")
            .expect("the port change");
        assert_eq!(
            port.origin.as_deref(),
            Some("application.toml"),
            "the report names the source the value comes from now"
        );
        let feature = reload
            .report
            .changes()
            .iter()
            .find(|change| change.key == "feature.enabled")
            .expect("the profile-only key went away with the profile");
        assert_eq!(feature.kind(), PropertyChangeKind::Removed);
        assert_eq!(feature.origin.as_deref(), Some("application-dev.toml"));
        assert_eq!(reload.environment.get("server.port"), Some("8000"));
        assert_eq!(
            reload.environment.origin("server.port"),
            Some("application.toml")
        );
        assert!(
            reload.environment.active_profiles().is_empty(),
            "the profile was named by the file that went away"
        );

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn a_broken_dotenv_fails_the_load_and_still_moves_the_signature() {
        let directory = temporary_directory("broken-dotenv");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        write_file(&directory, ".env", "this line names nothing\n");
        let sources = ConfigurationSources::new(&directory)
            .with_profiles(["dev"])
            .with_variables(Vec::new());

        // The profiles a caller declared are still reported: the method cannot
        // fail, so it does not guess from a file it cannot parse.
        assert_eq!(sources.effective_profiles(), ["dev".to_owned()]);

        let load_error = sources.load().expect_err("the line has no `=`");
        assert!(matches!(
            load_error,
            crate::EnvironmentError::DotEnv { ref path, .. } if path.ends_with(".env")
        ));
        assert!(load_error.to_string().contains("expected `NAME=value`"));

        // The signature is about the files, not their contents: the broken file is
        // stamped like any other, so fixing it is noticed and the next reload
        // succeeds instead of the watcher giving up.
        let broken = sources.signature().expect("the file exists");
        assert_eq!(broken.files().len(), 2);
        write_file(&directory, ".env", "LINDA_SERVER_PORT=9000\n");
        let fixed = sources.signature().expect("the file exists");
        assert_ne!(fixed, broken);
        assert_eq!(
            sources
                .load()
                .expect("the fixed file loads")
                .get("server.port"),
            Some("9000")
        );

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn a_watcher_reports_the_first_run_as_unchanged() {
        let directory = temporary_directory("watch-first");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        let sources = ConfigurationSources::new(&directory).with_variables(Vec::new());
        let environment = sources.load().expect("load");
        let mut watcher = ConfigurationWatcher::new(sources).expect("watcher");

        let outcome = watcher.poll(&environment).expect("poll");

        assert_eq!(outcome, RefreshOutcome::Unchanged);
        assert!(!outcome.is_reloaded());
        assert!(outcome.reload().is_none());
        assert_eq!(watcher.polls(), 1);
        assert_eq!(watcher.reloads(), 0);
        assert_eq!(watcher.sources().directory(), directory.as_path());

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn a_watcher_reloads_only_after_the_files_moved() {
        let directory = temporary_directory("watch-change");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        let sources = ConfigurationSources::new(&directory).with_variables(Vec::new());
        let environment = sources.load().expect("load");
        let mut watcher = ConfigurationWatcher::new(sources).expect("watcher");
        assert!(!watcher
            .poll(&environment)
            .expect("first poll")
            .is_reloaded());

        write_file(&directory, "application.toml", "server.port = 9090\n");
        let outcome = watcher.poll(&environment).expect("second poll");

        let reload = outcome.reload().expect("a reload");
        assert_eq!(reload.report.changed_keys(), vec!["server.port"]);
        assert_eq!(reload.environment.get("server.port"), Some("9090"));
        assert_eq!(watcher.reloads(), 1);

        // The same files polled again are unchanged, and the value the caller still
        // holds is the one the report was computed against.
        assert!(!watcher
            .poll(&environment)
            .expect("third poll")
            .is_reloaded());
        assert_eq!(environment.get("server.port"), Some("8000"));

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn a_comment_only_edit_counts_as_a_reload_without_changes() {
        let directory = temporary_directory("watch-comment");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        let sources = ConfigurationSources::new(&directory).with_variables(Vec::new());
        let environment = sources.load().expect("load");
        let mut watcher = ConfigurationWatcher::new(sources).expect("watcher");

        // Same values, one more comment: the file moved, so the watcher reads it
        // again, and the empty report is what tells the caller to skip the swap.
        write_file(
            &directory,
            "application.toml",
            "# explained\nserver.port = 8000\n",
        );
        let reload = watcher.poll(&environment).expect("poll").reload().cloned();

        let reload = reload.expect("a reload");
        assert!(reload.report.is_empty());
        assert_eq!(reload.environment.get("server.port"), Some("8000"));

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn tick_classifies_idle_touched_and_reloaded() {
        let directory = temporary_directory("watch-tick");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        let sources = ConfigurationSources::new(&directory).with_variables(Vec::new());
        let environment = sources.load().expect("load");
        let mut watcher = ConfigurationWatcher::new(sources).expect("watcher");

        let idle = watcher.tick(&environment).expect("tick");
        assert_eq!(idle, WatchedRefresh::Idle);
        assert!(!idle.should_install());
        assert!(idle.reload().is_none());

        // A comment moves the file but not the configuration.
        write_file(
            &directory,
            "application.toml",
            "# noted\nserver.port = 8000\n",
        );
        let touched = watcher.tick(&environment).expect("tick");
        assert_eq!(touched, WatchedRefresh::NoEffectiveChange);
        assert!(!touched.should_install());

        // A real edit asks for the environment to be installed.
        write_file(&directory, "application.toml", "server.port = 8080\n");
        let reloaded = watcher.tick(&environment).expect("tick");
        assert!(reloaded.should_install());
        let reload = reloaded.reload().expect("a reload");
        assert_eq!(reload.report.changed_keys(), vec!["server.port"]);
        assert_eq!(reload.environment.get("server.port"), Some("8080"));
        assert_eq!(watcher.polls(), 3);
        assert_eq!(watcher.reloads(), 2, "both moved polls read the files");

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn a_failed_reload_retries_on_the_next_poll() {
        let directory = temporary_directory("watch-retry");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        let sources = ConfigurationSources::new(&directory).with_variables(Vec::new());
        let environment = sources.load().expect("load");
        let mut watcher = ConfigurationWatcher::new(sources).expect("watcher");

        write_file(&directory, "application.toml", "server.port = [broken\n");
        assert!(watcher.poll(&environment).is_err());
        assert_eq!(watcher.reloads(), 0, "a failed load is not a reload");
        assert_eq!(watcher.polls(), 1);

        // The signature was not updated, so the fixed file is still seen as a change.
        write_file(&directory, "application.toml", "server.port = 8080\n");
        let reload = watcher.poll(&environment).expect("poll").reload().cloned();
        assert_eq!(
            reload.expect("a reload").report.changed_keys(),
            vec!["server.port"]
        );
        assert_eq!(watcher.reloads(), 1);

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }

    #[test]
    fn reload_splits_into_environment_and_report() {
        let directory = temporary_directory("split");
        write_file(&directory, "application.toml", "server.port = 8000\n");
        let sources = ConfigurationSources::new(&directory).with_variables(Vec::new());
        let before = sources.load().expect("load base file");
        write_file(&directory, "application.toml", "server.port = 8001\n");

        let (environment, report) = sources.reload(&before).expect("reload").into_parts();

        assert_eq!(environment.get("server.port"), Some("8001"));
        assert_eq!(report.changed_keys(), vec!["server.port"]);

        fs::remove_dir_all(&directory).expect("clean temporary directory");
    }
}
