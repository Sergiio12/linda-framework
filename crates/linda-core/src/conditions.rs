//! Startup record of the conditions that gated conditional configuration.
//!
//! Linda evaluates conditions at runtime (`configure_if`, profile-gated beans),
//! so the result of each evaluation can be kept and reported afterwards. The
//! report lives on the [`crate::ApplicationContext`] and `/actuator/conditions`
//! exposes it, the same way Spring Boot exposes its condition evaluation report.
//!
//! ```no_run
//! # use linda_core::ApplicationContext;
//! # fn run(context: &ApplicationContext) {
//! for entry in context.conditions().entries() {
//!     println!("{}: {} ({})", entry.name, entry.matched, entry.message);
//! }
//! # }
//! ```

use parking_lot::RwLock;

/// Outcome of one condition evaluation.
///
/// `name` identifies what was evaluated (an auto-configuration name, a bean, or
/// the condition itself), `condition` describes the requirement, and `message`
/// the observed state that decided the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionEntry {
    /// What the evaluation belongs to: a configuration or bean name.
    pub name: String,
    /// Requirement being checked, e.g. ``property `cache.enabled` equals `true` ``.
    pub condition: String,
    /// Whether the requirement held.
    pub matched: bool,
    /// Observed state, e.g. ``property `cache.enabled` is not set``.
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

/// Ordered, cloneable record of evaluated conditions.
///
/// Clones share the same entries, so a report can be handed to components and to
/// the actuator while configuration code keeps appending to it. Entries keep
/// evaluation order, which is deterministic because configurations run in
/// registration order.
#[derive(Debug, Default, Clone)]
pub struct ConditionsReport {
    entries: std::sync::Arc<RwLock<Vec<ConditionEntry>>>,
}

impl ConditionsReport {
    /// Creates an empty report.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one evaluation and returns the entry it stored.
    pub fn record(
        &self,
        name: impl Into<String>,
        condition: impl Into<String>,
        matched: bool,
        message: impl Into<String>,
    ) -> ConditionEntry {
        let entry = ConditionEntry::new(name, condition, matched, message);
        self.entries.write().push(entry.clone());
        entry
    }

    /// Records a prepared entry.
    pub fn record_entry(&self, entry: ConditionEntry) -> ConditionEntry {
        self.entries.write().push(entry.clone());
        entry
    }

    /// Every evaluation, in order.
    pub fn entries(&self) -> Vec<ConditionEntry> {
        self.entries.read().clone()
    }

    /// Evaluations whose requirement held.
    pub fn positive_matches(&self) -> Vec<ConditionEntry> {
        self.entries
            .read()
            .iter()
            .filter(|entry| entry.matched)
            .cloned()
            .collect()
    }

    /// Evaluations whose requirement did not hold.
    pub fn negative_matches(&self) -> Vec<ConditionEntry> {
        self.entries
            .read()
            .iter()
            .filter(|entry| !entry.matched)
            .cloned()
            .collect()
    }

    /// Number of evaluations recorded so far.
    pub fn len(&self) -> usize {
        self.entries.read().len()
    }

    /// Whether nothing has been evaluated yet.
    pub fn is_empty(&self) -> bool {
        self.entries.read().is_empty()
    }

    /// Removes every entry, so a test or a hot-reload can start over.
    pub fn clear(&self) {
        self.entries.write().clear();
    }
}

/// Renders profile requirements the way `/actuator/conditions` reports them.
///
/// Both the registration helpers in [`crate::ApplicationContext`] and
/// `linda_autoconfigure::ProfileCondition` use it, so an entry looks the same
/// whichever path gated the bean.
pub fn describe_profiles(profiles: &[&str]) -> String {
    let expressions = profiles
        .iter()
        .map(|profile| format!("\"{profile}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!("profile any([{expressions}])")
}

/// Renders the observation that accompanies a profile condition, e.g.
/// `active profiles are [dev, local]`.
///
/// Single source of the wording, so `/actuator/conditions` explains a profile
/// gate the same way whichever path recorded it.
pub fn observe_active_profiles(environment: &crate::Environment) -> String {
    format!(
        "active profiles are {}",
        describe_active_profiles(environment)
    )
}

/// Renders the active profiles for diagnostics, e.g. `[dev, local]`.
pub fn describe_active_profiles(environment: &crate::Environment) -> String {
    let profiles = environment.active_profiles();
    if profiles.is_empty() {
        "no active profile".to_owned()
    } else {
        format!("[{}]", profiles.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_entries_in_evaluation_order() {
        let report = ConditionsReport::new();
        assert!(report.is_empty());

        report.record(
            "audit-trail",
            "property `audit.enabled` equals `true`",
            true,
            "",
        );
        report.record(
            "cache",
            "profile any([\"dev\"])",
            false,
            "active profiles are [prod]",
        );

        assert_eq!(report.len(), 2);
        let entries = report.entries();
        assert_eq!(entries[0].name, "audit-trail");
        assert_eq!(entries[1].name, "cache");
        assert!(entries[0].matched);
        assert!(!entries[1].matched);
    }

    #[test]
    fn separates_positive_and_negative_matches() {
        let report = ConditionsReport::new();
        report.record("a", "condition a", true, "matched");
        report.record("b", "condition b", false, "did not match");
        report.record("c", "condition c", true, "matched");

        let positive = report.positive_matches();
        let negative = report.negative_matches();
        assert_eq!(
            positive.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["a", "c"]
        );
        assert_eq!(
            negative.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["b"]
        );
        assert_eq!(positive.len() + negative.len(), report.len());
    }

    #[test]
    fn clones_share_entries_and_clear_resets_them() {
        let report = ConditionsReport::new();
        let observer = report.clone();
        report.record("a", "condition a", true, "matched");

        assert_eq!(observer.len(), 1);
        observer.clear();
        assert!(report.is_empty());
    }

    #[test]
    fn renders_profile_requirements_and_observations() {
        assert_eq!(describe_profiles(&["dev"]), "profile any([\"dev\"])");
        assert_eq!(
            describe_profiles(&["dev", "!prod"]),
            "profile any([\"dev\", \"!prod\"])"
        );

        let none = crate::Environment::default();
        assert_eq!(describe_active_profiles(&none), "no active profile");
        let dev = crate::EnvironmentBuilder::new()
            .profile("dev")
            .profile("local")
            .build();
        assert_eq!(describe_active_profiles(&dev), "[dev, local]");
    }

    #[test]
    fn entry_falls_back_to_the_condition_when_no_message_is_available() {
        let entry = ConditionEntry::new("a", "condition a", true, "");
        assert_eq!(entry.report(), "condition a");

        let entry = ConditionEntry::new("a", "condition a", false, "observed state");
        assert_eq!(entry.report(), "observed state");
    }
}
