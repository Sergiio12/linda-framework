use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use thiserror::Error;

/// Immutable configuration values and active profiles for an application.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Environment {
    /// Every value a source provided, in application order, so `/actuator/env`
    /// can report the override chain of a key.
    layers: crate::property_sources::PropertyLayers,
    /// Winning value per key, resolved when the environment is built.
    properties: BTreeMap<String, String>,
    active_profiles: Vec<String>,
}

impl Environment {
    /// Creates an environment with no properties or active profiles.
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads `application.toml`, each selected profile file, then `LINDA_*`
    /// variables. Later sources override earlier ones. Nested tables become
    /// dotted keys, strings retain their contents, arrays become comma-separated
    /// values, and profile names are limited to ASCII letters, digits, hyphens,
    /// underscores, and dots.
    pub fn from_directory(
        directory: impl AsRef<Path>,
        profiles: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self, EnvironmentError> {
        Self::from_directory_with_environment(
            directory.as_ref(),
            profiles,
            env::vars().collect::<Vec<_>>(),
        )
    }

    /// Loads the same files as [`Environment::from_directory`] from an explicit
    /// variable list instead of the process environment.
    ///
    /// Only `LINDA_*` variables are used, and `LINDA_PROFILE` selects profiles.
    /// Passing the variables makes a reload reproducible in tests and lets
    /// [`crate::ConfigurationSources`] rebuild an environment without reading the
    /// process environment twice.
    pub fn from_directory_with_variables(
        directory: impl AsRef<Path>,
        profiles: impl IntoIterator<Item = impl Into<String>>,
        variables: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, EnvironmentError> {
        Self::from_directory_with_environment(directory.as_ref(), profiles, variables)
    }

    fn from_directory_with_environment(
        directory: &Path,
        profiles: impl IntoIterator<Item = impl Into<String>>,
        variables: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, EnvironmentError> {
        let variables = variables.into_iter().collect::<Vec<_>>();
        let dotenv = load_dotenv(directory)?;
        let mut builder = EnvironmentBuilder::new();
        for profile in profiles {
            builder = builder.profile(profile);
        }
        // A `LINDA_PROFILE` in the real environment wins over the one in `.env`,
        // like every other value, but either selects the profile files.
        let profile_list = variables
            .iter()
            .find(|(name, _)| name.as_str() == "LINDA_PROFILE")
            .map(|(_, profile_list)| profile_list)
            .or_else(|| dotenv.get("LINDA_PROFILE"));
        if let Some(profile_list) = profile_list {
            for profile in profile_list
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                builder = builder.profile(profile);
            }
        }
        let base = directory.join("application.toml");
        builder = builder.load_if_exists(base)?;
        let selected_profiles = builder.active_profiles.clone();
        for profile in selected_profiles {
            validate_profile_name(&profile)?;
            let profile_path = directory.join(format!("application-{profile}.toml"));
            builder = builder.load_if_exists(profile_path)?;
        }
        builder = builder.load_dotenv(dotenv, &variables);
        builder.load_prefixed_environment_from(variables);
        Ok(builder.build())
    }

    /// Loads only variables with the `LINDA_` prefix.
    pub fn from_environment() -> Self {
        let mut builder = EnvironmentBuilder::new();
        if let Ok(profile_list) = env::var("LINDA_PROFILE") {
            for profile in profile_list
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
            {
                builder = builder.profile(profile);
            }
        }
        builder.load_prefixed_environment();
        builder.build()
    }

    /// Returns the raw property value.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.properties.get(key).map(String::as_str)
    }

    /// Returns `true` when the property exists.
    pub fn contains(&self, key: &str) -> bool {
        self.properties.contains_key(key)
    }

    /// Returns the property or an owned default value.
    pub fn get_or(&self, key: &str, default: impl Into<String>) -> String {
        self.get(key).map_or_else(|| default.into(), str::to_owned)
    }

    /// Parses a property as a boolean, returning `None` when absent or invalid.
    ///
    /// `true`/`1`/`yes`/`on` and `false`/`0`/`no`/`off` are accepted without
    /// case sensitivity. Generated `bool` bindings use the same spellings.
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key)
            .and_then(|value| crate::parse_boolean(key, value).ok())
    }

    /// Parses a property using its `FromStr` implementation.
    pub fn get_parse<T>(&self, key: &str) -> Option<T>
    where
        T: FromStr,
    {
        self.get(key)?.parse().ok()
    }

    /// Returns the active profiles in configured order.
    pub fn active_profiles(&self) -> &[String] {
        &self.active_profiles
    }

    /// Reports whether one profile expression matches the active profiles.
    ///
    /// Three forms are accepted:
    ///
    /// - `"dev"` matches when `dev` is active;
    /// - `"!dev"` negates, matching whenever `dev` is *not* active;
    /// - `"default"` matches when no profile is active, like Spring Boot.
    ///
    /// Matching is exact and case-sensitive, and leading/trailing whitespace is
    /// ignored. An empty expression never matches.
    pub fn has_profile(&self, profile: &str) -> bool {
        let profile = profile.trim();
        if profile.is_empty() {
            return false;
        }
        if let Some(negated) = profile.strip_prefix('!') {
            // `!` on an empty name is not a valid negation and never matches.
            return !negated.trim().is_empty() && !self.has_profile(negated);
        }
        if profile == "default" {
            return self.active_profiles.is_empty();
        }
        self.active_profiles.iter().any(|active| active == profile)
    }

    /// Reports whether **any** expression in `profiles` matches (OR semantics).
    ///
    /// This mirrors `@Profile({"a", "b"})` in Spring. An empty list places no
    /// restriction and matches everything, so a caller can pass the profiles a
    /// conditional bean declares without special-casing the empty case.
    pub fn matches_any_profile(&self, profiles: &[&str]) -> bool {
        profiles.is_empty() || profiles.iter().any(|profile| self.has_profile(profile))
    }

    /// Reports whether **every** expression in `profiles` matches (AND semantics).
    ///
    /// An empty list matches everything, for the same reason as
    /// [`Environment::matches_any_profile`].
    pub fn matches_all_profiles(&self, profiles: &[&str]) -> bool {
        profiles.iter().all(|profile| self.has_profile(profile))
    }

    /// Returns all properties in lexical key order.
    pub fn properties(&self) -> &BTreeMap<String, String> {
        &self.properties
    }

    /// Source that provided the winning value of `key`, when it is known.
    pub fn origin(&self, key: &str) -> Option<&str> {
        self.layers.origin(key)
    }

    /// Every value a key received, lowest precedence first.
    ///
    /// Each entry is `(source, value)`, in the order the sources were applied,
    /// which is what lets a caller see which file a value came from and what it
    /// overrode.
    pub fn value_history(&self, key: &str) -> &[(String, String)] {
        self.layers.history(key)
    }

    /// Sources in the order they were applied, lowest precedence first.
    ///
    /// Reverse the list to get the precedence order `/actuator/env` reports.
    pub fn source_order(&self) -> &[String] {
        self.layers.source_order()
    }

    /// Effective configuration grouped by source, highest precedence first.
    ///
    /// Every source reports its own values, so an overridden key appears once
    /// per source that set it, exactly like Spring Boot's `propertySources`;
    /// [`crate::PropertySources::get`] returns the winning value for a key.
    pub fn property_sources(&self) -> crate::PropertySources {
        self.layers.property_sources()
    }

    /// The `LINDA_*` variable that sets `property`, or `None` when no name can.
    ///
    /// The rule is the inverse of the one this module applies when it reads
    /// variables: dots become `__`, the name is uppercased, and `LINDA_` is
    /// prefixed. Only a property that survives that trip can be set from a
    /// variable, so a key with an underscore (`logging.max_size` — `_` means a
    /// dot), an uppercase letter or a non-ASCII one, a key that starts with
    /// anything but a letter, or the reserved name `profile` has no name and
    /// returns `None` instead of a variable that would set something else.
    pub fn variable_name_for(property: &str) -> Option<String> {
        let first = property.chars().next()?;
        let representable = first.is_ascii_lowercase()
            && property.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '.'
                    || character == '-'
            });
        if !representable || property == "profile" {
            // `LINDA_PROFILE` carries the active profile list, not a property.
            return None;
        }
        Some(format!(
            "LINDA_{}",
            property.replace('.', "__").to_ascii_uppercase()
        ))
    }

    /// Renders the effective configuration as a `.env` document that reproduces
    /// it, one `LINDA_*` line per property in key order.
    ///
    /// `include_secrets` decides what happens to credential-shaped values: with
    /// `false` they are written masked, which makes the result readable but not
    /// faithful, and [`DotenvExport`] reports both that and the properties that
    /// have no variable name (see [`Environment::variable_name_for`]) so a caller
    /// can warn instead of pretending the copy is exact.
    ///
    /// The active profiles are not written: the values a profile file provides are
    /// already flattened into the document, and re-selecting the profile would
    /// only re-read the same files.
    pub fn to_dotenv(&self, include_secrets: bool) -> DotenvExport {
        let mut content = String::new();
        let mut skipped = Vec::new();
        let mut masked = Vec::new();
        for (key, value) in &self.properties {
            let Some(name) = Self::variable_name_for(key) else {
                skipped.push(key.clone());
                continue;
            };
            let sensitive = crate::is_sensitive(key);
            let value = if sensitive && !include_secrets {
                masked.push(key.clone());
                crate::MASKED_VALUE
            } else {
                value.as_str()
            };
            content.push_str(&name);
            content.push('=');
            content.push_str(&crate::dotenv::quote(value));
            content.push('\n');
        }
        DotenvExport {
            content,
            skipped,
            masked,
        }
    }

    /// Reports whether `prefix` owns nested keys.
    ///
    /// A nested key is a property that starts with `prefix` followed by a dot,
    /// which is how a flattened TOML table such as `[server.tls]` appears in the
    /// environment. An empty prefix matches any property. Trailing dots in
    /// `prefix` are ignored.
    pub fn contains_prefix(&self, prefix: &str) -> bool {
        let prefix = prefix.trim().trim_end_matches('.');
        if prefix.is_empty() {
            return !self.properties.is_empty();
        }
        let needle = format!("{prefix}.");
        self.properties.keys().any(|key| key.starts_with(&needle))
    }
}

/// Mutable builder for layered application configuration.
#[derive(Debug, Clone, Default)]
pub struct EnvironmentBuilder {
    /// Every value a source provided, in application order.
    layers: crate::property_sources::PropertyLayers,
    active_profiles: Vec<String>,
}

impl EnvironmentBuilder {
    /// Creates an empty builder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces a property, attributed to
    /// [`PROGRAMMATIC_SOURCE`](crate::PROGRAMMATIC_SOURCE).
    pub fn property(mut self, key: impl Into<String>, value: impl ToString) -> Self {
        self.layers.record(
            crate::property_sources::PROGRAMMATIC_SOURCE,
            key,
            value.to_string(),
        );
        self
    }

    /// Appends a profile unless it is already active.
    ///
    /// Profile names are validated when an environment is loaded from a directory;
    /// this builder method does not reject invalid names, so pass only trusted
    /// values when building an environment by hand.
    pub fn profile(mut self, profile: impl Into<String>) -> Self {
        let profile = profile.into();
        if !self.active_profiles.contains(&profile) {
            self.active_profiles.push(profile);
        }
        self
    }

    /// Loads a TOML configuration file, flattening nested tables into dotted keys.
    ///
    /// The file name becomes the origin of the properties it provides.
    pub fn load_file(mut self, path: impl AsRef<Path>) -> Result<Self, EnvironmentError> {
        let path = path.as_ref();
        let content = fs::read_to_string(path).map_err(|source| EnvironmentError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        self.load_toml_str(path.to_path_buf(), &content)?;
        Ok(self)
    }

    /// Loads a TOML file when it exists; an absent optional file is ignored.
    pub fn load_if_exists(mut self, path: impl AsRef<Path>) -> Result<Self, EnvironmentError> {
        let path = path.as_ref();
        match fs::read_to_string(path) {
            Ok(content) => self.load_toml_str(path.to_path_buf(), &content)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(EnvironmentError::Io {
                    path: path.to_path_buf(),
                    source,
                })
            }
        }
        Ok(self)
    }

    /// Loads TOML already in memory, using `path` as the origin of its values.
    ///
    /// The counterpart of [`EnvironmentBuilder::load_file`] for callers that hold
    /// the document themselves — generated configuration, a bundled default, or a
    /// test fixture — so a source keeps a readable name without touching the
    /// filesystem.
    pub fn load_str(
        mut self,
        path: impl Into<PathBuf>,
        content: &str,
    ) -> Result<Self, EnvironmentError> {
        self.load_toml_str(path.into(), content)?;
        Ok(self)
    }

    fn load_toml_str(&mut self, path: PathBuf, content: &str) -> Result<(), EnvironmentError> {
        let value = content
            .parse::<toml::Value>()
            .map_err(|source| EnvironmentError::Toml {
                path: path.clone(),
                source: Box::new(source),
            })?;
        let mut loaded = BTreeMap::new();
        flatten_value(String::new(), &value, &mut loaded);
        let source = source_name(&path);
        for (key, value) in loaded {
            self.layers.record(&source, key, value);
        }
        Ok(())
    }

    /// Applies variables read from a `.env` file, attributed to
    /// [`DOTENV_SOURCE`](crate::property_sources::DOTENV_SOURCE).
    ///
    /// Only `LINDA_*` names become properties, exactly like the process
    /// environment; any other name in the file is there for the application to
    /// read as a variable. A name that `overridden` already defines is skipped, so
    /// exporting `LINDA_DATABASE_URL` still beats the file.
    pub fn load_dotenv(
        mut self,
        variables: impl IntoIterator<Item = (String, String)>,
        overridden: &[(String, String)],
    ) -> Self {
        for (name, value) in variables {
            if name == "LINDA_PROFILE" || overridden.iter().any(|(other, _)| other.as_str() == name)
            {
                continue;
            }
            if let Some(property) = name.strip_prefix("LINDA_") {
                self.layers.record(
                    crate::property_sources::DOTENV_SOURCE,
                    property_from_variable(property),
                    value,
                );
            }
        }
        self
    }

    fn load_prefixed_environment(&mut self) {
        self.load_prefixed_environment_from(env::vars());
    }

    fn load_prefixed_environment_from(
        &mut self,
        variables: impl IntoIterator<Item = (String, String)>,
    ) {
        for (key, value) in variables {
            if key == "LINDA_PROFILE" {
                for profile in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                    if !self
                        .active_profiles
                        .iter()
                        .any(|existing| existing.as_str() == profile)
                    {
                        self.active_profiles.push(profile.to_owned());
                    }
                }
            } else if let Some(property) = key.strip_prefix("LINDA_") {
                self.layers.record(
                    crate::property_sources::ENVIRONMENT_SOURCE,
                    property_from_variable(property),
                    value,
                );
            }
        }
    }

    /// Consumes the builder and creates an immutable environment.
    ///
    /// The last value recorded for a key wins, which is what makes later sources
    /// (profile files, then `LINDA_*` variables) override earlier ones.
    pub fn build(self) -> Environment {
        Environment {
            properties: self.layers.winners(),
            layers: self.layers,
            active_profiles: self.active_profiles,
        }
    }
}

/// Name reported as the origin of a loaded file: its file name, or the full path
/// when the file name cannot be read.
fn source_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Maps a `LINDA_` variable name to the property it sets.
///
/// Both `LINDA_DATABASE_URL` and `LINDA_DATABASE__URL` name `database.url`: a
/// double underscore marks a literal dot and a single one a dot separator, so the
/// shell form and the readable form agree.
fn property_from_variable(name: &str) -> String {
    name.to_ascii_lowercase()
        .replace("__", ".")
        .replace('_', ".")
}

/// Reads `<directory>/.env` when it exists.
fn load_dotenv(directory: &Path) -> Result<BTreeMap<String, String>, EnvironmentError> {
    let path = directory.join(".env");
    crate::dotenv::read_if_exists(&path).map_err(|source| EnvironmentError::DotEnv { path, source })
}

fn validate_profile_name(profile: &str) -> Result<(), EnvironmentError> {
    if profile.is_empty()
        || profile == "."
        || profile == ".."
        || !profile
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
    {
        return Err(EnvironmentError::InvalidProfile {
            profile: profile.to_owned(),
        });
    }
    Ok(())
}

fn flatten_value(prefix: String, value: &toml::Value, output: &mut BTreeMap<String, String>) {
    match value {
        toml::Value::Table(table) => {
            for (key, value) in table {
                let child = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten_value(child, value, output);
            }
        }
        toml::Value::Array(values) => {
            output.insert(
                prefix,
                values
                    .iter()
                    .map(toml_value_to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        _ => {
            output.insert(prefix, toml_value_to_string(value));
        }
    }
}

fn toml_value_to_string(value: &toml::Value) -> String {
    match value {
        toml::Value::String(value) => value.clone(),
        _ => value.to_string(),
    }
}

/// What [`Environment::to_dotenv`] produced, and what it could not express.
///
/// A `.env` document cannot hold every configuration: a property whose name has
/// no variable form, or a credential left masked, is a deliberate gap. The report
/// names them so a caller can say so out loud — silently writing a file that
/// changes the configuration would be worse than not writing one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DotenvExport {
    /// The `.env` lines, one per exported property, in key order.
    pub content: String,
    /// Properties with no `LINDA_*` name, in key order.
    pub skipped: Vec<String>,
    /// Properties written masked because they look like credentials.
    pub masked: Vec<String>,
}

impl DotenvExport {
    /// Reports whether the document reproduces the environment exactly.
    pub fn is_lossless(&self) -> bool {
        self.skipped.is_empty() && self.masked.is_empty()
    }

    /// Number of exported properties.
    pub fn exported(&self) -> usize {
        self.content.lines().count()
    }
}

/// Environment-loading errors include the source file for actionable diagnostics.
#[derive(Debug, Error)]
pub enum EnvironmentError {
    #[error("invalid profile name `{profile}`: use ASCII letters, digits, `.`, `_`, or `-`")]
    InvalidProfile { profile: String },
    #[error("failed to read configuration file `{path:?}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid TOML in configuration file `{path:?}`: {source}")]
    Toml {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("invalid `.env` file `{path:?}`: {source}")]
    DotEnv {
        path: PathBuf,
        #[source]
        source: crate::DotEnvError,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flattens_toml_and_overrides_base_with_profile() {
        let directory = tempfile::tempdir().expect("temporary directory");
        fs::write(
            directory.path().join("application.toml"),
            "[server]\nport = 8000\n[feature]\nenabled = false\n",
        )
        .expect("write base config");
        fs::write(
            directory.path().join("application-dev.toml"),
            "[server]\nport = 8080\n",
        )
        .expect("write profile config");
        let environment =
            Environment::from_directory(directory.path(), ["dev"]).expect("load environment");
        assert_eq!(environment.get_parse::<u16>("server.port"), Some(8080));
        assert_eq!(environment.get_bool("feature.enabled"), Some(false));
        assert!(environment.active_profiles().contains(&String::from("dev")));
    }

    /// `load_str` gives in-memory TOML a source name, which is what the CLI and
    /// the tests use to attribute values without writing files.
    #[test]
    fn load_str_keeps_the_given_origin() {
        let environment = EnvironmentBuilder::new()
            .load_str("bundled-defaults.toml", "server.port = 8000\n")
            .expect("valid TOML")
            .property("feature.debug", "true")
            .build();

        assert_eq!(environment.get("server.port"), Some("8000"));
        assert_eq!(
            environment.origin("server.port"),
            Some("bundled-defaults.toml")
        );
        assert_eq!(
            environment.origin("feature.debug"),
            Some("linda.programmatic")
        );
        assert_eq!(
            environment.source_order(),
            &[
                "bundled-defaults.toml".to_owned(),
                "linda.programmatic".to_owned()
            ]
        );
    }

    /// Flattening keeps quotes and backslashes of the original TOML string.
    #[test]
    fn preserves_toml_string_contents_when_flattening() {
        let mut builder = EnvironmentBuilder::new();
        builder
            .load_toml_str(
                PathBuf::from("inline.toml"),
                r#"message = 'say "hello" and \\path'
tags = ["one", "two"]
count = 4
"#,
            )
            .expect("valid inline TOML");
        let environment = builder.build();

        assert_eq!(
            environment.get("message"),
            Some(r#"say "hello" and \\path"#)
        );
        assert_eq!(environment.get("tags"), Some("one,two"));
        assert_eq!(environment.get("count"), Some("4"));
    }

    #[test]
    fn matches_profile_expressions() {
        let environment = EnvironmentBuilder::new()
            .profile("dev")
            .profile("local")
            .build();

        assert!(environment.has_profile("dev"));
        assert!(environment.has_profile(" local "));
        assert!(!environment.has_profile("prod"));
        assert!(environment.has_profile("!prod"));
        assert!(!environment.has_profile("!dev"));
        assert!(!environment.has_profile(""));
        assert!(!environment.has_profile("!"));
        assert!(
            !environment.has_profile("DEV"),
            "matching is case-sensitive"
        );

        assert!(environment.matches_any_profile(&["prod", "dev"]));
        assert!(!environment.matches_any_profile(&["prod", "staging"]));
        assert!(
            environment.matches_any_profile(&[]),
            "empty list is no restriction"
        );
        assert!(environment.matches_all_profiles(&["dev", "!prod"]));
        assert!(!environment.matches_all_profiles(&["dev", "prod"]));
        assert!(environment.matches_all_profiles(&[]));
    }

    #[test]
    fn the_default_profile_matches_only_without_active_profiles() {
        let environment = EnvironmentBuilder::new().build();
        assert!(environment.has_profile("default"));
        assert!(environment.matches_any_profile(&["default", "dev"]));

        let environment = EnvironmentBuilder::new().profile("dev").build();
        assert!(!environment.has_profile("default"));
        assert!(!environment.matches_all_profiles(&["dev", "default"]));
    }

    #[test]
    fn rejects_profile_names_that_can_escape_the_configuration_directory() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let error = Environment::from_directory(directory.path(), ["../../outside"])
            .expect_err("path traversal profile must be rejected");

        assert!(matches!(
            error,
            EnvironmentError::InvalidProfile { profile } if profile == "../../outside"
        ));
    }

    #[test]
    fn directory_loading_applies_profiles_and_environment_overrides_in_layer_order() {
        let directory = tempfile::tempdir().expect("temporary directory");
        fs::write(
            directory.path().join("application.toml"),
            "[server]\nport = 8080\n[feature]\nenabled = false\n",
        )
        .expect("write base config");
        fs::write(
            directory.path().join("application-dev.toml"),
            "[server]\nport = 8500\n",
        )
        .expect("write development config");
        fs::write(
            directory.path().join("application-prod.toml"),
            "[server]\nport = 9090\n[feature]\nenabled = false\n",
        )
        .expect("write production config");

        let environment = Environment::from_directory_with_environment(
            directory.path(),
            ["dev"],
            [
                ("LINDA_PROFILE".to_owned(), "prod".to_owned()),
                ("LINDA_SERVER__PORT".to_owned(), "10000".to_owned()),
                ("LINDA_FEATURE_ENABLED".to_owned(), "true".to_owned()),
            ],
        )
        .expect("load layered environment");

        assert_eq!(
            environment.active_profiles(),
            &["dev".to_owned(), "prod".to_owned()]
        );
        assert_eq!(environment.get_parse::<u16>("server.port"), Some(10000));
        assert_eq!(environment.get_bool("feature.enabled"), Some(true));
    }

    #[test]
    fn prefixed_environment_overrides_properties_and_normalizes_names() {
        let mut builder = EnvironmentBuilder::new()
            .property("server.port", "8080")
            .property("feature.enabled", "false")
            .profile("dev");
        builder.load_prefixed_environment_from([
            ("LINDA_SERVER__PORT".to_owned(), "9090".to_owned()),
            ("LINDA_FEATURE_ENABLED".to_owned(), "true".to_owned()),
            ("LINDA_PROFILE".to_owned(), "dev, prod".to_owned()),
            ("APP_DEBUG".to_owned(), "true".to_owned()),
        ]);

        let environment = builder.build();
        assert_eq!(environment.get_parse::<u16>("server.port"), Some(9090));
        assert_eq!(environment.get_bool("feature.enabled"), Some(true));
        assert_eq!(environment.get("app.debug"), None);
        assert_eq!(
            environment.active_profiles(),
            &["dev".to_owned(), "prod".to_owned()]
        );
    }

    #[test]
    fn detects_nested_prefixes() {
        let environment = EnvironmentBuilder::new()
            .property("server.address", "0.0.0.0:8080")
            .property("server.tls.enabled", "true")
            .property("serverless", "false")
            .build();

        assert!(environment.contains_prefix("server"));
        assert!(environment.contains_prefix("server.tls"));
        assert!(environment.contains_prefix(" server.tls. "));
        assert!(!environment.contains_prefix("service"));
        assert!(!environment.contains_prefix("server.address"));
        assert!(environment.contains_prefix(""));
        assert!(!Environment::new().contains_prefix(""));
    }

    #[test]
    fn parses_boolean_spellings_and_defaults() {
        let environment = EnvironmentBuilder::new()
            .property("one", "yes")
            .property("zero", "0")
            .build();
        assert_eq!(environment.get_bool("one"), Some(true));
        assert_eq!(environment.get_bool("zero"), Some(false));
        assert_eq!(environment.get_or("absent", "fallback"), "fallback");
    }

    #[test]
    fn records_the_origin_of_every_property() {
        let mut builder = EnvironmentBuilder::new();
        builder
            .load_toml_str(
                PathBuf::from("application.toml"),
                "server.port = 8000\ndatabase.url = \"file.db\"\n",
            )
            .expect("base file");
        builder
            .load_toml_str(
                PathBuf::from("application-dev.toml"),
                "server.port = 8080\n",
            )
            .expect("profile file");
        builder = builder.property("feature.debug", "true");
        builder.load_prefixed_environment_from([(
            "LINDA_DATABASE_PASSWORD".to_owned(),
            "s3cret".to_owned(),
        )]);
        let environment = builder.build();

        assert_eq!(
            environment.origin("server.port"),
            Some("application-dev.toml")
        );
        assert_eq!(environment.origin("database.url"), Some("application.toml"));
        assert_eq!(
            environment.origin("feature.debug"),
            Some("linda.programmatic")
        );
        assert_eq!(
            environment.origin("database.password"),
            Some("linda.environment")
        );
        assert_eq!(environment.origin("absent"), None);
        assert_eq!(
            environment.source_order(),
            &[
                "application.toml".to_owned(),
                "application-dev.toml".to_owned(),
                "linda.programmatic".to_owned(),
                "linda.environment".to_owned(),
            ]
        );
    }

    #[test]
    fn property_sources_follow_precedence_and_mask_credentials() {
        let mut builder = EnvironmentBuilder::new();
        builder
            .load_toml_str(PathBuf::from("application.toml"), "server.port = 8000\n")
            .expect("base file");
        builder
            .load_toml_str(
                PathBuf::from("application-dev.toml"),
                "server.port = 8080\n",
            )
            .expect("profile file");
        builder
            .load_prefixed_environment_from([("LINDA_SERVER_PORT".to_owned(), "9090".to_owned())]);
        let environment = builder.build();

        let sources = environment.property_sources();

        assert_eq!(
            sources.names(),
            vec![
                "linda.environment",
                "application-dev.toml",
                "application.toml"
            ]
        );
        // Every source reports its own value, so the override chain is visible.
        assert_eq!(sources.total(), 3);
        let value = sources.get("server.port").expect("server.port");
        assert_eq!(value.value, "9090");
        assert_eq!(value.origin, "linda.environment");
        assert_eq!(
            sources
                .source("application-dev.toml")
                .expect("profile source")
                .properties["server.port"]
                .value,
            "8080"
        );
        // The environment itself keeps the winning value and the full history.
        assert_eq!(environment.get("server.port"), Some("9090"));
        assert_eq!(
            environment.value_history("server.port").to_vec(),
            vec![
                ("application.toml".to_owned(), "8000".to_owned()),
                ("application-dev.toml".to_owned(), "8080".to_owned()),
                ("linda.environment".to_owned(), "9090".to_owned()),
            ]
        );
        assert!(environment.value_history("absent").is_empty());
        assert_eq!(
            sources.to_json(environment.active_profiles()),
            "{\"activeProfiles\":[],\"propertySources\":[{".to_owned()
                + "\"name\":\"linda.environment\",\"properties\":{\"server.port\":"
                + "{\"value\":\"9090\",\"origin\":\"linda.environment\"}}},"
                + "{\"name\":\"application-dev.toml\",\"properties\":{\"server.port\":"
                + "{\"value\":\"8080\",\"origin\":\"application-dev.toml\"}}},"
                + "{\"name\":\"application.toml\",\"properties\":{\"server.port\":"
                + "{\"value\":\"8000\",\"origin\":\"application.toml\"}}}]}"
        );
    }

    #[test]
    fn masked_credentials_never_reach_the_property_sources() {
        let environment = EnvironmentBuilder::new()
            .property("database.password", "s3cret")
            .property("server.address", "0.0.0.0:8080")
            .build();

        let sources = environment.property_sources();
        let json = sources.to_json(&[]);

        assert_eq!(
            sources.get("database.password").expect("password").value,
            "****"
        );
        assert!(!json.contains("s3cret"));
        assert!(json.contains("\"server.address\":{\"value\":\"0.0.0.0:8080\""));
    }

    /// Writes a directory with the files the `.env` tests care about.
    fn checkout(files: &[(&str, &str)]) -> tempfile::TempDir {
        let directory = tempfile::tempdir().expect("temporary directory");
        for (name, content) in files {
            fs::write(directory.path().join(name), content).expect("write configuration file");
        }
        directory
    }

    #[test]
    fn an_exported_dotenv_reproduces_the_environment() {
        let directory = checkout(&[
            (
                "application.toml",
                "[application]\nname = \"demo\"\n\n[cache]\ndefault-ttl = \"30s\"\n\n[database]\nurl = \"sqlite://file.db\"\npassword = \"s3cret\"\n\n[logging]\nlevel = \"info\"\n",
            ),
            (
                ".env",
                "LINDA_SERVER__ADDRESS=\"0.0.0.0:9000\"\nLINDA_NOTE=\"hash # and = signs, \\\"quotes\\\" and \\\\slashes\"\n",
            ),
        ]);
        let environment = Environment::from_directory_with_variables(
            directory.path(),
            Vec::<String>::new(),
            Vec::<(String, String)>::new(),
        )
        .expect("load environment");

        // With secrets included the copy is exact, so the only gaps are the keys
        // that have no variable form.
        let export = environment.to_dotenv(true);
        assert!(export.masked.is_empty());
        assert!(
            export.skipped.is_empty(),
            "every key of this fixture is representable, skipped: {:?}",
            export.skipped
        );
        assert!(export.is_lossless());
        assert_eq!(export.exported(), environment.properties().len());

        // The document is a `.env` the reader understands, and applying it to a
        // fresh builder reproduces every winning value.
        let variables = crate::dotenv::parse(&export.content).expect("valid `.env`");
        let rebuilt = EnvironmentBuilder::new()
            .load_dotenv(variables, &[])
            .build();
        assert_eq!(
            rebuilt.properties(),
            environment.properties(),
            "the export round trips through the reader"
        );
        assert_eq!(
            rebuilt.origin("note"),
            Some(crate::property_sources::DOTENV_SOURCE)
        );

        // Masked by default: the credential never reaches the document, and the
        // report names what it hid.
        let masked = environment.to_dotenv(false);
        assert!(!masked.content.contains("s3cret"));
        assert!(masked.content.contains("LINDA_DATABASE__PASSWORD=\"****\""));
        assert_eq!(masked.masked, vec!["database.password".to_owned()]);
        assert!(!masked.is_lossless());

        fs::remove_dir_all(directory.path()).expect("clean temporary directory");
    }

    #[test]
    fn the_export_names_what_it_cannot_express() {
        let environment = EnvironmentBuilder::new()
            .property("server.address", "0.0.0.0:8080")
            .property("cache.default-ttl", "30s")
            .property("logging.max_size", "1024")
            .property("Feature.enabled", "true")
            .property("profile", "dev")
            .build();

        let export = environment.to_dotenv(true);

        // The hyphens survive: `-` is a TOML key and a readable variable name.
        assert!(export.content.contains("LINDA_CACHE__DEFAULT-TTL=\"30s\""));
        assert!(export
            .content
            .contains("LINDA_SERVER__ADDRESS=\"0.0.0.0:8080\""));
        assert_eq!(
            export.skipped,
            vec![
                "Feature.enabled".to_owned(),
                "logging.max_size".to_owned(),
                "profile".to_owned(),
            ],
            "an underscore means a dot, an uppercase key would come back lowercase, and `profile` is reserved"
        );
        assert!(!export.is_lossless());
        assert_eq!(export.exported(), 2);

        // Each skipped key is skipped for a reason, and the name of the reason is
        // the name the variable would have to have.
        assert_eq!(
            Environment::variable_name_for("server.address").as_deref(),
            Some("LINDA_SERVER__ADDRESS")
        );
        assert_eq!(
            Environment::variable_name_for("cache.default-ttl").as_deref(),
            Some("LINDA_CACHE__DEFAULT-TTL")
        );
        assert_eq!(Environment::variable_name_for("logging.max_size"), None);
        assert_eq!(Environment::variable_name_for("Feature.enabled"), None);
        assert_eq!(Environment::variable_name_for("ñ.ready"), None);
        assert_eq!(Environment::variable_name_for("profile"), None);
        assert_eq!(Environment::variable_name_for(""), None);
    }

    #[test]
    fn a_dotenv_file_overrides_the_configuration_files() {
        let directory = checkout(&[
            (
                "application.toml",
                "[server]\nport = 8000\n[feature]\nenabled = false\n",
            ),
            (
                ".env",
                "# what this checkout needs\nLINDA_SERVER_PORT=9000\nLINDA_DATABASE__URL=postgres://local\n",
            ),
        ]);

        let environment = Environment::from_directory_with_variables(
            directory.path(),
            Vec::<String>::new(),
            Vec::<(String, String)>::new(),
        )
        .expect("load environment");

        assert_eq!(environment.get_parse::<u16>("server.port"), Some(9000));
        assert_eq!(environment.origin("server.port"), Some(".env"));
        assert_eq!(environment.get("database.url"), Some("postgres://local"));
        // A file the checkout does not change keeps the value from the TOML.
        assert_eq!(environment.get_bool("feature.enabled"), Some(false));
        assert_eq!(
            environment.source_order(),
            ["application.toml".to_owned(), ".env".to_owned()].as_slice()
        );
    }

    #[test]
    fn a_dotenv_file_selects_the_profile_files_it_overrides() {
        let directory = checkout(&[
            ("application.toml", "[server]\nport = 8000\n"),
            ("application-dev.toml", "[feature]\nenabled = true\n"),
            (".env", "LINDA_PROFILE=dev\nLINDA_SERVER_PORT=9000\n"),
        ]);

        let environment = Environment::from_directory_with_variables(
            directory.path(),
            Vec::<String>::new(),
            Vec::<(String, String)>::new(),
        )
        .expect("load environment");

        assert_eq!(environment.active_profiles(), ["dev".to_owned()]);
        // The profile file is read because of `.env`, and `.env` still wins over
        // it: variables are variables, wherever the file that holds them is.
        assert_eq!(environment.get_parse::<u16>("server.port"), Some(9000));
        assert_eq!(environment.get_bool("feature.enabled"), Some(true));
    }

    #[test]
    fn an_exported_variable_still_outranks_a_dotenv_file() {
        let directory = checkout(&[(".env", "LINDA_DATABASE__URL=sqlite::memory:\n")]);

        let environment = Environment::from_directory_with_variables(
            directory.path(),
            Vec::<String>::new(),
            vec![(
                "LINDA_DATABASE__URL".to_owned(),
                "postgres://real".to_owned(),
            )],
        )
        .expect("load environment");

        assert_eq!(environment.get("database.url"), Some("postgres://real"));
        assert_eq!(
            environment.origin("database.url"),
            Some("linda.environment")
        );
    }

    #[test]
    fn an_unreadable_dotenv_reports_the_file() {
        let directory = checkout(&[(".env", "this line names nothing\n")]);

        let error = Environment::from_directory_with_variables(
            directory.path(),
            Vec::<String>::new(),
            Vec::<(String, String)>::new(),
        )
        .expect_err("the line has no `=`");

        assert!(matches!(error, EnvironmentError::DotEnv { .. }));
        assert!(error.to_string().contains(".env"));
        assert!(error.to_string().contains("expected `NAME=value`"));
    }
}
