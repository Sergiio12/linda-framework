//! Health groups: which indicators a probe reports on.
//!
//! Linda's counterpart of Spring Boot's `management.endpoint.health.group.*`. A
//! group is a named view of the health registry: `liveness` reports nothing but
//! its own state — the process answers, so it is alive — and `readiness` reports
//! every indicator, while an application that wants a probe of its own writes one
//! table and gets a route under `/actuator/health/<name>`:
//!
//! ```toml
//! [management.endpoint.health]
//! show-details = true
//!
//! [management.endpoint.health.group.database]
//! include = "sqlite"
//!
//! [management.endpoint.health.group.readiness]
//! include = "sqlite, uptime"
//! ```
//!
//! The selection is the whole point: a Kubernetes probe has to answer one
//! question, so a group says **which** indicators decide it. `include` names the
//! ones it reports or `*` for every one of them, `exclude` takes them away, and
//! exclude wins — an indicator named on both lists is not reported, which is the
//! rule Spring Boot applies and what keeps a leftover exclude from widening a
//! narrowed probe. A group whose `include` names an indicator that is not
//! registered simply reports fewer components; it is not an error, because the
//! registry a deployment runs with is not known when the configuration is written.
//!
//! What the endpoint shows is set the same way: `show-details` decides whether the
//! diagnostics of a failing check travel (they may name an internal address, so the
//! default is no) and `show-components` whether the report carries the component
//! list at all (`never` leaves `{"status": …}`, which is all a probe needs). Both
//! accept the Spring spellings — `always`, `never`, `true`, `false` — and refuse
//! `when-authorized` with the reason: this actuator does not know the caller's
//! roles, so a group that wants details has to be served behind the application's
//! own guard.
//!
//! A group written in the configuration **extends** the default of that name, so
//! `group.readiness.exclude` narrows the standard probe instead of starting a
//! second, empty one; `include` replaces the default list, which is how
//! `readiness` is narrowed to one dependency. Unknown fields *inside* a group fail
//! the startup with the key — a typo there would silently leave a probe with fewer
//! indicators than intended — while other `management.endpoint.health.*` keys are
//! left alone, so a configuration written for Spring Boot (`roles`, `status.*`,
//! `probes.*`) still boots.

use crate::{parse_boolean, Environment};
use std::collections::BTreeMap;
use thiserror::Error;

/// Property prefix every health setting lives under.
pub const HEALTH_PREFIX: &'static str = "management.endpoint.health";
/// Whether the reports carry the diagnostics of a failing check.
pub const SHOW_DETAILS_PROPERTY: &'static str = "management.endpoint.health.show-details";
/// Whether the reports carry the component list.
pub const SHOW_COMPONENTS_PROPERTY: &'static str = "management.endpoint.health.show-components";
/// Prefix one group's settings live under: `…group.<name>.<field>`.
pub const GROUP_PREFIX: &'static str = "management.endpoint.health.group.";
/// The group that answers "is this process alive?"; reports no indicator.
pub const LIVENESS_GROUP: &'static str = "liveness";
/// The group that answers "can this instance take traffic?"; reports every one.
pub const READINESS_GROUP: &'static str = "readiness";

const WILDCARD: &str = "*";
const INCLUDE_FIELD: &str = "include";
const EXCLUDE_FIELD: &str = "exclude";
const SHOW_DETAILS_FIELD: &str = "show-details";

/// One named view of the health registry.
///
/// Built in code with [`HealthGroup::new`] and read from configuration by
/// [`HealthSettings::from_environment`]. The selection rule lives in
/// [`HealthGroup::selects`], so the actuator only has to ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthGroup {
    name: String,
    include: Vec<String>,
    exclude: Vec<String>,
    show_details: Option<bool>,
}

impl HealthGroup {
    /// A group that reports no indicator: its state is the process answering.
    ///
    /// This is what `liveness` is: a liveness probe that consulted a dependency
    /// would restart a healthy process whenever the dependency hiccups.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            include: Vec::new(),
            exclude: Vec::new(),
            show_details: None,
        }
    }

    /// Adds an indicator to the group's report; `*` stands for every one.
    ///
    /// Calling it repeatedly adds patterns, and a group that ends up with no
    /// include pattern reports nothing.
    pub fn with_include(mut self, pattern: impl Into<String>) -> Self {
        self.include.push(pattern.into());
        self
    }

    /// Takes an indicator away from the group's report; `*` stands for every one.
    ///
    /// Exclude wins over include, so naming an indicator here is final.
    pub fn with_exclude(mut self, pattern: impl Into<String>) -> Self {
        self.exclude.push(pattern.into());
        self
    }

    /// Overrides, for this group, whether the report carries diagnostics.
    ///
    /// `None` — the default — follows the endpoint-wide `show-details`.
    pub fn with_show_details(mut self, show: bool) -> Self {
        self.show_details = Some(show);
        self
    }

    /// The same group reporting every registered indicator.
    pub fn with_everything(mut self) -> Self {
        self.include = vec![WILDCARD.to_owned()];
        self
    }

    /// Name of the group, as it appears in the route.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Patterns the group reports.
    pub fn include(&self) -> &[String] {
        &self.include
    }

    /// Patterns the group takes away.
    pub fn exclude(&self) -> &[String] {
        &self.exclude
    }

    /// This group's own answer to `show-details`, when it has one.
    pub fn show_details(&self) -> Option<bool> {
        self.show_details
    }

    /// Whether `component` belongs to the group's report.
    ///
    /// Exclude wins, an empty include list reports nothing, and `*` on its own
    /// stands for every indicator. A pattern that carries `*` anywhere else never
    /// matches — the configuration reader rejects it, and a group built in code
    /// with one simply reports less than it looks like.
    pub fn selects(&self, component: &str) -> bool {
        if self.matches(&self.exclude, component) {
            return false;
        }
        if self.include.is_empty() {
            return false;
        }
        self.matches(&self.include, component)
    }

    fn matches(&self, patterns: &[String], component: &str) -> bool {
        patterns
            .iter()
            .any(|pattern| pattern == WILDCARD || pattern == component)
    }
}

/// The named groups of one application, in the order they are served.
///
/// A `BTreeMap` for the same reason the rest of the framework uses one: the routes
/// and the documents are built from this table, so the same configuration always
/// produces the same order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HealthGroups {
    groups: BTreeMap<String, HealthGroup>,
}

impl HealthGroups {
    /// An application with no group at all.
    ///
    /// Useful for tests and for an application that assembles its own set;
    /// [`HealthGroups::defaults`] is what an application starts from.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The two probes every Linda application serves: `liveness` and `readiness`.
    pub fn defaults() -> Self {
        let mut groups = Self::empty();
        groups.replace(HealthGroup::new(LIVENESS_GROUP));
        groups.replace(HealthGroup::new(READINESS_GROUP).with_everything());
        groups
    }

    /// How many groups the application serves.
    pub fn len(&self) -> usize {
        self.groups.len()
    }

    /// Whether there is no group to serve.
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Group names, sorted, which is the order their routes are registered in.
    pub fn names(&self) -> Vec<&str> {
        self.groups.keys().map(String::as_str).collect()
    }

    /// The group called `name`, when there is one.
    pub fn get(&self, name: &str) -> Option<&HealthGroup> {
        self.groups.get(name)
    }

    /// Whether a group called `name` is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.groups.contains_key(name)
    }

    /// Adds a group, refusing a name that is already taken.
    ///
    /// A table with two groups of the same name would serve whichever one was
    /// inserted last, so the duplicate is reported and nothing changes.
    pub fn insert(&mut self, group: HealthGroup) -> Result<(), HealthGroupError> {
        if self.groups.contains_key(group.name()) {
            return Err(HealthGroupError::DuplicateGroup(group.name().to_owned()));
        }
        self.groups.insert(group.name.clone(), group);
        Ok(())
    }

    /// Adds a group, or replaces the one with the same name, returning the old one.
    ///
    /// This is how a group written in configuration extends the default it is named
    /// after.
    pub fn replace(&mut self, group: HealthGroup) -> Option<HealthGroup> {
        self.groups.insert(group.name.clone(), group)
    }

    /// Removes a group, returning it when it was there.
    pub fn remove(&mut self, name: &str) -> Option<HealthGroup> {
        self.groups.remove(name)
    }

    /// Adds a group, refusing a duplicate name.
    pub fn with_group(mut self, group: HealthGroup) -> Result<Self, HealthGroupError> {
        self.insert(group)?;
        Ok(self)
    }

    /// Every group, in name order.
    pub fn iter(&self) -> impl Iterator<Item = &HealthGroup> {
        self.groups.values()
    }
}

/// What `management.endpoint.health.*` configures.
///
/// The groups, plus the two switches that decide what a report shows. The defaults
/// are the ones the actuator serves without any configuration: the two probes,
/// details hidden, components listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthSettings {
    groups: HealthGroups,
    show_details: bool,
    show_components: bool,
}

impl Default for HealthSettings {
    fn default() -> Self {
        Self {
            groups: HealthGroups::defaults(),
            show_details: false,
            show_components: true,
        }
    }
}

impl HealthSettings {
    /// The defaults: `liveness`, `readiness`, details hidden, components listed.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads `management.endpoint.health.*` from `environment`.
    ///
    /// A malformed value fails the startup with the key that carried it, the way
    /// the rest of the configuration layer does. Other keys under the prefix are
    /// left to whoever understands them, so a Spring Boot configuration that also
    /// sets `roles` or `status.http-mapping` still boots — while an unknown field
    /// *inside* a group is refused, because silently dropping it would leave a probe
    /// reporting a different set of indicators than the one it names.
    pub fn from_environment(environment: &Environment) -> Result<Self, HealthGroupError> {
        let mut settings = Self::default();
        if let Some(spelling) = environment.get(SHOW_DETAILS_PROPERTY) {
            settings.show_details = show_flag(SHOW_DETAILS_PROPERTY, spelling)?;
        }
        if let Some(spelling) = environment.get(SHOW_COMPONENTS_PROPERTY) {
            settings.show_components = show_flag(SHOW_COMPONENTS_PROPERTY, spelling)?;
        }
        // A group is written across several keys and they arrive in key order, so
        // the fields are collected first and each group is read once.
        let mut fields: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (key, value) in environment.properties() {
            let Some(rest) = key.strip_prefix(GROUP_PREFIX) else {
                continue;
            };
            let Some((name, field)) = rest.rsplit_once('.') else {
                return Err(HealthGroupError::InvalidValue {
                    key: key.clone(),
                    reason: format!("a health group is written `{GROUP_PREFIX}<name>.<field>`"),
                });
            };
            if name.trim().is_empty() || field.trim().is_empty() {
                return Err(HealthGroupError::InvalidValue {
                    key: key.clone(),
                    reason: format!("a health group is written `{GROUP_PREFIX}<name>.<field>`"),
                });
            }
            fields
                .entry(name.to_owned())
                .or_default()
                .insert(field.to_owned(), value.clone());
        }
        for (name, fields) in fields {
            validate_group_name(&name).map_err(|reason| HealthGroupError::InvalidName {
                name: name.clone(),
                reason,
            })?;
            // The default of that name is the starting point, so a configured
            // `readiness` narrows the standard probe instead of replacing it with
            // one that reports nothing.
            let mut group = settings
                .groups
                .get(&name)
                .cloned()
                .unwrap_or_else(|| HealthGroup::new(&name));
            for (field, value) in fields {
                let key = format!("{GROUP_PREFIX}{name}.{field}");
                match field.as_str() {
                    INCLUDE_FIELD => group.include = read_patterns(&key, &value)?,
                    EXCLUDE_FIELD => group.exclude = read_patterns(&key, &value)?,
                    SHOW_DETAILS_FIELD => group.show_details = Some(show_flag(&key, &value)?),
                    other => {
                        return Err(HealthGroupError::InvalidValue {
                            key: format!("{GROUP_PREFIX}{name}.{other}"),
                            reason: format!(
                                "a health group sets `{INCLUDE_FIELD}`, `{EXCLUDE_FIELD}`, \
                                 or `{SHOW_DETAILS_FIELD}`"
                            ),
                        })
                    }
                }
            }
            settings.groups.replace(group);
        }
        Ok(settings)
    }

    /// The groups the application serves.
    pub fn groups(&self) -> &HealthGroups {
        &self.groups
    }

    /// The group called `name`, when there is one.
    pub fn group(&self, name: &str) -> Option<&HealthGroup> {
        self.groups.get(name)
    }

    /// Group names, sorted.
    pub fn group_names(&self) -> Vec<&str> {
        self.groups.names()
    }

    /// Whether reports carry the diagnostics of a failing check.
    pub fn show_details(&self) -> bool {
        self.show_details
    }

    /// Whether reports carry the component list.
    pub fn show_components(&self) -> bool {
        self.show_components
    }

    /// Whether `group`'s report carries diagnostics: its own answer, or the
    /// endpoint-wide one.
    pub fn details_of(&self, group: &HealthGroup) -> bool {
        group.show_details().unwrap_or(self.show_details)
    }

    /// Adds a group, refusing a duplicate name.
    pub fn with_group(mut self, group: HealthGroup) -> Result<Self, HealthGroupError> {
        self.groups.insert(group)?;
        Ok(self)
    }

    /// Sets whether reports carry the diagnostics of a failing check.
    pub fn with_show_details(mut self, show: bool) -> Self {
        self.show_details = show;
        self
    }

    /// Sets whether reports carry the component list.
    pub fn with_show_components(mut self, show: bool) -> Self {
        self.show_components = show;
        self
    }

    /// Serves only `groups`, replacing the table.
    pub fn with_groups(mut self, groups: HealthGroups) -> Self {
        self.groups = groups;
        self
    }
}

/// Reads a comma-separated selection list.
///
/// Surrounding spaces are noise and empty entries are ignored, like the endpoint
/// exposure lists. `*` is the only wildcard: a pattern that mixes it with anything
/// else is refused here rather than silently matching nothing at runtime.
fn read_patterns(key: &str, value: &str) -> Result<Vec<String>, HealthGroupError> {
    let mut patterns = Vec::new();
    for pattern in value.split(',') {
        let pattern = pattern.trim();
        if pattern.is_empty() {
            continue;
        }
        if pattern.contains(WILDCARD) && pattern != WILDCARD {
            return Err(HealthGroupError::InvalidValue {
                key: key.to_owned(),
                reason: format!(
                    "`{WILDCARD}` stands for every indicator, so it is a pattern on its own"
                ),
            });
        }
        patterns.push(pattern.to_owned());
    }
    Ok(patterns)
}

/// Reads an `always`/`never`/boolean switch.
///
/// `when-authorized` is refused with the reason instead of being read as `true`: it
/// means «only for a caller this actuator cannot identify», and quietly showing the
/// details to everyone is exactly what it asks not to do.
fn show_flag(key: &str, spelling: &str) -> Result<bool, HealthGroupError> {
    match spelling.trim().to_ascii_lowercase().as_str() {
        "always" => Ok(true),
        "never" => Ok(false),
        "when-authorized" => Err(HealthGroupError::InvalidValue {
            key: key.to_owned(),
            reason: "`when-authorized` needs the actuator to know the caller's roles, which it \
                     does not: serve the endpoint behind your own guard and use `always`"
                .to_owned(),
        }),
        _ => parse_boolean(key, spelling).map_err(|error| HealthGroupError::InvalidValue {
            key: key.to_owned(),
            reason: error.to_string(),
        }),
    }
}

/// Refuses a group name that cannot be a path segment.
///
/// A group becomes `/health/<name>`, so a name with a slash, a space, or a `?` would
/// either move the route or break the router; the letters, digits, `-`, and `_` of an
/// identifier are enough for every probe anyone has needed.
fn validate_group_name(name: &str) -> Result<(), String> {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return Err("a health group needs a name".to_owned());
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err("a group name starts with a letter or `_`".to_owned());
    }
    if let Some(invalid) = characters.find(|character| {
        !(character.is_ascii_alphanumeric() || *character == '-' || *character == '_')
    }) {
        return Err(format!(
            "`{invalid}` cannot be part of a group name: letters, digits, `-`, and `_` only"
        ));
    }
    Ok(())
}

/// Configuration-level health errors.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum HealthGroupError {
    /// A group name that cannot be a path segment.
    #[error("`{name}` is not a health group name: {reason}")]
    InvalidName { name: String, reason: String },
    /// A property that could not be read.
    #[error("`{key}` is invalid: {reason}")]
    InvalidValue { key: String, reason: String },
    /// Two groups with the same name.
    #[error("health group `{0}` is already registered")]
    DuplicateGroup(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EnvironmentBuilder;

    fn settings_of(properties: &[(&str, &str)]) -> HealthSettings {
        let mut builder = EnvironmentBuilder::new();
        for (key, value) in properties {
            builder = builder.property(*key, *value);
        }
        HealthSettings::from_environment(&builder.build()).expect("settings")
    }

    #[test]
    fn the_defaults_are_the_two_probes() {
        let settings = HealthSettings::new();

        assert_eq!(settings.group_names(), vec!["liveness", "readiness"]);
        assert!(!settings.show_details());
        assert!(settings.show_components());
        // Liveness consults nothing — that is what keeps a restart from being
        // caused by a dependency — and readiness consults everything.
        let liveness = settings.group(LIVENESS_GROUP).expect("liveness");
        assert!(!liveness.selects("sqlite"));
        assert!(!liveness.selects("uptime"));
        let readiness = settings.group(READINESS_GROUP).expect("readiness");
        assert!(readiness.selects("sqlite"));
        assert!(readiness.selects("uptime"));
        assert!(
            !settings.details_of(readiness),
            "details are hidden by default"
        );
    }

    #[test]
    fn a_written_group_is_served_next_to_the_defaults() {
        let settings = settings_of(&[
            ("management.endpoint.health.show-details", "true"),
            (
                "management.endpoint.health.group.database.include",
                "sqlite",
            ),
        ]);

        assert!(settings.show_details());
        assert_eq!(
            settings.group_names(),
            vec!["database", "liveness", "readiness"]
        );
        let database = settings.group("database").expect("the group");
        assert_eq!(database.include(), ["sqlite"]);
        assert!(database.selects("sqlite"));
        assert!(!database.selects("uptime"), "only what it names");
        assert!(settings.details_of(database), "the endpoint-wide switch");
    }

    #[test]
    fn exclude_wins_over_include_and_the_wildcard_selects_everything() {
        let group = HealthGroup::new("database")
            .with_include(WILDCARD)
            .with_exclude("uptime");

        assert!(group.selects("sqlite"));
        assert!(!group.selects("uptime"), "exclude is final");
        // A pattern that mixes `*` with text never matches, which the
        // configuration reader refuses and a code-built group simply ignores.
        let odd = HealthGroup::new("odd").with_include("sq*lite");
        assert!(!odd.selects("sqlite"));
    }

    #[test]
    fn a_configured_group_extends_the_default_of_its_name() {
        let settings = settings_of(&[
            (
                "management.endpoint.health.group.readiness.exclude",
                "uptime",
            ),
            (
                "management.endpoint.health.group.readiness.show-details",
                "never",
            ),
        ]);

        let readiness = settings.group(READINESS_GROUP).expect("readiness");
        assert!(readiness.selects("sqlite"), "the default include stayed");
        assert!(!readiness.selects("uptime"), "and the exclude narrowed it");
        assert_eq!(readiness.show_details(), Some(false));
        assert!(!settings.details_of(readiness));
    }

    #[test]
    fn include_replaces_the_default_list() {
        let settings = settings_of(&[(
            "management.endpoint.health.group.readiness.include",
            "sqlite",
        )]);

        let readiness = settings.group(READINESS_GROUP).expect("readiness");
        assert!(readiness.selects("sqlite"));
        assert!(
            !readiness.selects("uptime"),
            "the whole registry is no longer it"
        );
    }

    #[test]
    fn components_can_be_hidden_entirely() {
        let settings = settings_of(&[("management.endpoint.health.show-components", "never")]);

        assert!(!settings.show_components());
    }

    #[test]
    fn an_unknown_field_inside_a_group_fails_with_its_key() {
        let error = HealthSettings::from_environment(
            &EnvironmentBuilder::new()
                .property("management.endpoint.health.group.database.inclue", "sqlite")
                .build(),
        )
        .expect_err("a typo inside a group is refused");

        assert_eq!(
            error,
            HealthGroupError::InvalidValue {
                key: "management.endpoint.health.group.database.inclue".to_owned(),
                reason: "a health group sets `include`, `exclude`, or `show-details`".to_owned(),
            }
        );
        assert!(error.to_string().contains("inclue"));
    }

    #[test]
    fn other_keys_under_the_health_prefix_are_left_alone() {
        // A configuration written for Spring Boot keeps booting: the keys Linda
        // does not implement are not read, and not refused either.
        let settings = settings_of(&[
            ("management.endpoint.health.roles", "ADMIN"),
            ("management.endpoint.health.status.http-mapping.down", "500"),
        ]);

        assert_eq!(settings.group_names(), vec!["liveness", "readiness"]);
    }

    #[test]
    fn a_group_name_that_is_not_a_path_segment_is_refused() {
        for name in ["db/main", "db.main", "database name", "1db", ""] {
            let key = format!("management.endpoint.health.group.{name}.include");
            let error = HealthSettings::from_environment(
                &EnvironmentBuilder::new().property(&key, "sqlite").build(),
            )
            .expect_err(&format!("`{name}` is not a group name"));
            assert!(
                matches!(error, HealthGroupError::InvalidName { .. })
                    || matches!(error, HealthGroupError::InvalidValue { .. }),
                "{name}: {error}"
            );
        }
    }

    #[test]
    fn a_group_without_a_field_is_refused() {
        let error = HealthSettings::from_environment(
            &EnvironmentBuilder::new()
                .property("management.endpoint.health.group.database", "sqlite")
                .build(),
        )
        .expect_err("a group needs a field");

        assert!(
            error
                .to_string()
                .contains("management.endpoint.health.group.database"),
            "{error}"
        );
    }

    #[test]
    fn when_authorized_is_refused_with_the_reason() {
        for key in [SHOW_DETAILS_PROPERTY, SHOW_COMPONENTS_PROPERTY] {
            let error = HealthSettings::from_environment(
                &EnvironmentBuilder::new()
                    .property(key, "when-authorized")
                    .build(),
            )
            .expect_err("when-authorized needs roles");

            assert_eq!(
                error.to_string(),
                format!(
                "`{key}` is invalid: `when-authorized` needs the actuator to know the caller's \
                 roles, which it does not: serve the endpoint behind your own guard and use \
                 `always`"
            )
            );
        }
    }

    #[test]
    fn a_wildcard_mixed_with_a_name_is_refused() {
        let error = HealthSettings::from_environment(
            &EnvironmentBuilder::new()
                .property("management.endpoint.health.group.database.include", "sql*")
                .build(),
        )
        .expect_err("`*` is a pattern on its own");

        assert!(error.to_string().contains("`*` stands for every indicator"));
    }

    #[test]
    fn two_groups_cannot_share_a_name() {
        let mut groups = HealthGroups::defaults();

        assert_eq!(
            groups.insert(HealthGroup::new(READINESS_GROUP)),
            Err(HealthGroupError::DuplicateGroup(READINESS_GROUP.to_owned())),
            "the name is taken"
        );
        assert_eq!(groups.len(), 2, "the refused group changed nothing");
        assert!(groups.insert(HealthGroup::new("database")).is_ok());
        assert_eq!(groups.len(), 3);
        assert_eq!(groups.names(), vec!["database", "liveness", "readiness"]);
    }

    #[test]
    fn a_group_can_be_added_in_code_and_taken_away() {
        let settings = HealthSettings::new()
            .with_group(HealthGroup::new("database").with_include("sqlite"))
            .expect("a fresh name")
            .with_show_details(true);

        assert!(settings
            .group("database")
            .expect("the group")
            .selects("sqlite"));
        let mut groups = settings.groups().clone();
        assert!(groups.remove("database").is_some());
        assert_eq!(groups.names(), vec!["liveness", "readiness"]);
    }
}
