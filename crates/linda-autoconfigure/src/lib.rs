//! Runtime conditional configuration helpers.
//!
//! Every [`configure_if`] evaluation is recorded on the context, so
//! `ApplicationContext::conditions()` and `/actuator/conditions` can explain why a
//! piece of configuration was applied or skipped.
//!
//! ```
//! use linda_autoconfigure::{configure_if_named, PropertyCondition};
//! # use linda_core::{ApplicationContext, ContextError, EnvironmentBuilder};
//! # fn configure(context: &ApplicationContext) -> Result<(), ContextError> {
//! configure_if_named(
//!     "cache",
//!     &PropertyCondition::equals("cache.enabled", "true"),
//!     context,
//!     |context| {
//!         context.register(String::from("cache"))?;
//!         Ok(())
//!     },
//! )?;
//!
//! let report = context.conditions();
//! assert_eq!(report.entries()[0].name, "cache");
//! # Ok(())
//! # }
//! # let context = ApplicationContext::new(EnvironmentBuilder::new().build());
//! # configure(&context).expect("configuration");
//! ```

use linda_core::{
    ApplicationContext, CacheManager, CacheProperties, ConditionEntry, Environment, JobTiming,
};
use std::any::type_name;
use std::marker::PhantomData;
use std::sync::Arc;

/// A condition evaluated against the active application context.
pub trait Condition {
    /// Returns whether the associated configuration should be applied.
    fn matches(&self, context: &ApplicationContext) -> bool;

    /// Human-readable requirement, e.g. ``property `x` equals `true` ``.
    ///
    /// `/actuator/conditions` reports it next to the outcome; the default names
    /// the condition type, so custom conditions stay usable without overriding it.
    fn description(&self) -> String
    where
        Self: Sized,
    {
        condition_type_name::<Self>()
    }

    /// Observed state that decided [`Condition::matches`], when the condition can
    /// explain itself.
    fn observation(&self, context: &ApplicationContext) -> Option<String>
    where
        Self: Sized,
    {
        let _ = context;
        None
    }
}

/// Short, stable label for a condition type, used when it does not describe itself.
fn condition_type_name<C>() -> String {
    let full = type_name::<C>();
    let short = full.rsplit("::").next().unwrap_or(full);
    // Generic conditions read better without their bracketed parameters.
    short.split('<').next().unwrap_or(short).to_owned()
}

/// Renders profile requirements and observations exactly like the context does,
/// so a `ProfileCondition` entry reads like a profile-gated bean entry.
fn profile_requirement(profiles: &[String]) -> String {
    let expressions = profiles.iter().map(String::as_str).collect::<Vec<_>>();
    linda_core::describe_profiles(&expressions)
}

/// Matches a property against an exact value.
#[derive(Debug, Clone)]
pub struct PropertyCondition {
    name: String,
    expected: Option<String>,
    match_if_missing: bool,
}

impl PropertyCondition {
    /// Creates a property condition that matches one exact string value.
    pub fn equals(name: impl Into<String>, expected: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            expected: Some(expected.into()),
            match_if_missing: false,
        }
    }

    /// Creates a condition that matches when the property is present.
    pub fn present(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            expected: None,
            match_if_missing: false,
        }
    }

    /// Configures the condition's result when the property is absent.
    pub fn match_if_missing(mut self, match_if_missing: bool) -> Self {
        self.match_if_missing = match_if_missing;
        self
    }

    /// Evaluates this condition directly against an environment.
    pub fn matches_environment(&self, environment: &Environment) -> bool {
        match environment.get(&self.name) {
            Some(value) => match self.expected.as_ref() {
                Some(expected) => value == expected.as_str(),
                None => true,
            },
            None => self.match_if_missing,
        }
    }
}

impl Condition for PropertyCondition {
    fn matches(&self, context: &ApplicationContext) -> bool {
        self.matches_environment(&context.environment())
    }

    fn description(&self) -> String {
        match self.expected.as_ref() {
            Some(expected) => format!("property `{}` equals `{expected}`", self.name),
            None => format!("property `{}` is set", self.name),
        }
    }

    fn observation(&self, context: &ApplicationContext) -> Option<String> {
        let observed = match context.environment().get(&self.name) {
            Some(value) => format!("property `{}` is `{value}`", self.name),
            None if self.match_if_missing => {
                format!("property `{}` is not set, which matches", self.name)
            }
            None => format!("property `{}` is not set", self.name),
        };
        Some(observed)
    }
}

/// Matches when the active profiles satisfy the configured expressions.
///
/// `any` mirrors Spring's `@Profile({"a", "b"})` (OR), `all` requires every
/// expression, and `not` is shorthand for a single negated profile. Expressions
/// follow [`Environment::has_profile`]: `"dev"`, `"!prod"`, or `"default"`.
#[derive(Debug, Clone)]
pub struct ProfileCondition {
    profiles: Vec<String>,
    match_all: bool,
}

impl ProfileCondition {
    /// Matches when **any** expression matches.
    pub fn any(profiles: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            profiles: profiles.into_iter().map(Into::into).collect(),
            match_all: false,
        }
    }

    /// Matches when **every** expression matches.
    pub fn all(profiles: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            profiles: profiles.into_iter().map(Into::into).collect(),
            match_all: true,
        }
    }

    /// Matches when `profile` is not active.
    pub fn not(profile: impl Into<String>) -> Self {
        Self::any([format!("!{}", profile.into())])
    }

    /// The configured expressions, in declaration order.
    pub fn profiles(&self) -> &[String] {
        &self.profiles
    }

    /// Whether every expression must hold instead of any of them.
    pub fn requires_all(&self) -> bool {
        self.match_all
    }

    /// Evaluates this condition directly against an environment.
    pub fn matches_environment(&self, environment: &Environment) -> bool {
        let expressions = self.profiles.iter().map(String::as_str).collect::<Vec<_>>();
        if self.match_all {
            environment.matches_all_profiles(&expressions)
        } else {
            environment.matches_any_profile(&expressions)
        }
    }
}

impl Condition for ProfileCondition {
    fn matches(&self, context: &ApplicationContext) -> bool {
        self.matches_environment(&context.environment())
    }

    fn description(&self) -> String {
        // `all` spells out the conjunction; `any` is the shape the context uses
        // for profile-gated registrations, so both agree by default.
        let requirement = profile_requirement(&self.profiles);
        if self.match_all {
            requirement.replace("profile any(", "profile all(")
        } else {
            requirement
        }
    }

    fn observation(&self, context: &ApplicationContext) -> Option<String> {
        Some(linda_core::observe_active_profiles(&context.environment()))
    }
}

/// Matches when a component of type `T` is not yet registered.
#[derive(Debug, Clone, Copy, Default)]
pub struct MissingComponentCondition<T>(PhantomData<fn() -> T>);

impl<T> MissingComponentCondition<T> {
    /// Creates a missing-component condition.
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> Condition for MissingComponentCondition<T>
where
    T: Send + Sync + 'static,
{
    fn matches(&self, context: &ApplicationContext) -> bool {
        !context.contains::<T>()
    }

    fn description(&self) -> String {
        format!("missing component `{}`", type_name::<T>())
    }

    fn observation(&self, context: &ApplicationContext) -> Option<String> {
        Some(if context.contains::<T>() {
            format!("component `{}` is already registered", type_name::<T>())
        } else {
            format!("component `{}` is not registered", type_name::<T>())
        })
    }
}

/// Object-safe view of a condition, used to report heterogeneous condition lists.
///
/// Every [`Condition`] implements it through a blanket implementation, so an
/// auto-configuration can return its requirements as `Box<dyn DescribedCondition>`
/// and the framework can still describe and explain them.
pub trait DescribedCondition: Send + Sync {
    /// Returns whether the requirement holds.
    ///
    /// Named differently from [`Condition::matches`] on purpose: a concrete
    /// condition implements both traits, so sharing the name would make
    /// `condition.matches(&context)` ambiguous at every call site while both
    /// traits are in scope.
    fn evaluate(&self, context: &ApplicationContext) -> bool;

    /// Human-readable requirement, same text as [`Condition::description`].
    fn describe(&self) -> String;

    /// Observed state that decided [`DescribedCondition::evaluate`], when the
    /// condition explains itself.
    fn observe(&self, context: &ApplicationContext) -> Option<String>;
}

impl<C> DescribedCondition for C
where
    C: Condition + Send + Sync,
{
    fn evaluate(&self, context: &ApplicationContext) -> bool {
        Condition::matches(self, context)
    }

    fn describe(&self) -> String {
        Condition::description(self)
    }

    fn observe(&self, context: &ApplicationContext) -> Option<String> {
        Condition::observation(self, context)
    }
}

/// A named auto-configuration that can register defaults into a context.
///
/// Conditions are declared separately from `configure`, so the framework can
/// evaluate them, explain them, and only then run the configuration:
///
/// ```
/// use linda_autoconfigure::{apply, AutoConfiguration, ProfileCondition};
/// use linda_core::{ApplicationContext, ContextError, EnvironmentBuilder};
///
/// struct AuditTrail;
///
/// impl AutoConfiguration for AuditTrail {
///     fn name(&self) -> &'static str {
///         "petclinic.audit-trail"
///     }
///
///     fn conditions(&self) -> Vec<Box<dyn linda_autoconfigure::DescribedCondition>> {
///         vec![Box::new(ProfileCondition::any(["dev"]))]
///     }
///
///     fn configure(&self, context: &ApplicationContext) -> Result<(), ContextError> {
///         context.register(String::from("audit trail"))?;
///         Ok(())
///     }
/// }
///
/// let context = ApplicationContext::new(EnvironmentBuilder::new().profile("dev").build());
/// assert!(apply(&AuditTrail, &context)?);
/// assert!(context.contains::<String>());
/// # Ok::<(), ContextError>(())
/// ```
pub trait AutoConfiguration: Send + Sync {
    /// Stable name used in diagnostics and in `/actuator/conditions`.
    fn name(&self) -> &'static str;

    /// Requirements that must all hold for this configuration to apply.
    ///
    /// Returning an empty list makes the configuration unconditional.
    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        Vec::new()
    }

    /// Applies configuration when its conditions are satisfied.
    ///
    /// Called by [`apply`] after the conditions matched, so implementations
    /// usually register beans and nothing else.
    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError>;
}

/// Evaluates an auto-configuration and runs it when every condition holds.
///
/// Each condition is recorded on the context under the configuration's name, so
/// `/actuator/conditions` shows exactly which requirement skipped it. Returns
/// whether the configuration ran; a configuration with no conditions always runs
/// and is recorded as a positive match. The record is written before `configure`
/// runs, so a failing configuration still leaves a trace.
pub fn apply(
    configuration: &dyn AutoConfiguration,
    context: &ApplicationContext,
) -> Result<bool, linda_core::ContextError> {
    let name = configuration.name();
    let conditions = configuration.conditions();
    let mut matched = true;
    for condition in &conditions {
        let holds = condition.evaluate(context);
        let message = condition
            .observe(context)
            .unwrap_or_else(|| condition.describe());
        context
            .conditions()
            .record(name, condition.describe(), holds, message);
        matched &= holds;
    }
    if conditions.is_empty() {
        record_unconditional(name, context);
    }
    if matched {
        configuration.configure(context)?;
    }
    Ok(matched)
}

/// Evaluates a condition and invokes a registration closure only when matched.
///
/// The outcome is recorded on the context as a [`ConditionEntry`] named after the
/// condition type, so `/actuator/conditions` lists it without extra wiring. Use
/// [`configure_if_named`] when the entry should carry the configuration's name.
pub fn configure_if<C, F>(
    condition: &C,
    context: &ApplicationContext,
    configure: F,
) -> Result<bool, linda_core::ContextError>
where
    C: Condition,
    F: FnOnce(&ApplicationContext) -> Result<(), linda_core::ContextError>,
{
    configure_if_named(condition_type_name::<C>(), condition, context, configure)
}

/// [`configure_if`] with an explicit name for the report entry.
///
/// The name is what `/actuator/conditions` groups the evaluation under — an
/// auto-configuration name, a bean name, or any stable label:
///
/// ```no_run
/// # use linda_autoconfigure::{configure_if_named, ProfileCondition};
/// # use linda_core::{ApplicationContext, ContextError};
/// # fn configure(context: &ApplicationContext) -> Result<(), ContextError> {
/// configure_if_named(
///     "petclinic.audit-trail",
///     &ProfileCondition::any(["dev"]),
///     context,
///     |context| context.register(String::from("audit trail")),
/// )?;
/// # Ok(())
/// # }
/// ```
pub fn configure_if_named<C, F>(
    name: impl Into<String>,
    condition: &C,
    context: &ApplicationContext,
    configure: F,
) -> Result<bool, linda_core::ContextError>
where
    C: Condition,
    F: FnOnce(&ApplicationContext) -> Result<(), linda_core::ContextError>,
{
    let matched = Condition::matches(condition, context);
    let message = condition
        .observation(context)
        .unwrap_or_else(|| condition.description());
    context
        .conditions()
        .record(name.into(), condition.description(), matched, message);
    if matched {
        configure(context)?;
    }
    Ok(matched)
}

/// Reports a configuration that has no condition, so it always applies.
///
/// `configure_if` covers conditional configuration; this is the escape hatch for
/// parts of a configuration that are unconditional, and it keeps
/// `/actuator/conditions` honest about what was applied. The entry has no
/// requirement and always counts as a positive match.
pub fn record_unconditional(
    name: impl Into<String>,
    context: &ApplicationContext,
) -> ConditionEntry {
    context.conditions().record_entry(ConditionEntry::new(
        name,
        "",
        true,
        "no condition; always applied",
    ))
}

/// Registers the caches an application gets when it declares none.
///
/// Linda's counterpart of Spring Boot's `CacheAutoConfiguration`. It applies only
/// when no [`CacheManager`] is in the context, so an application that wires its own
/// manager keeps it; otherwise it binds the `[cache]` table (which puts the prefix
/// in `/actuator/configprops`) and registers a manager built from it under
/// [`CacheAutoConfiguration::MANAGER_BEAN_NAME`].
///
/// A `sweep-interval` schedules [`CacheAutoConfiguration::SWEEP_JOB_NAME`], a job
/// that calls [`CacheManager::purge_expired`] so keys nobody looks up stop holding
/// memory; the job is listed by `/actuator/jobs` and counted like any other. An
/// application that scheduled a job with that name keeps its own cadence.
///
/// ```no_run
/// # use linda_autoconfigure::{apply, CacheAutoConfiguration};
/// # use linda_core::{ApplicationContext, CacheManager, EnvironmentBuilder};
/// # fn configure(context: &ApplicationContext) -> Result<(), Box<dyn std::error::Error>> {
/// apply(&CacheAutoConfiguration, context)?;
/// let caches = context.get::<CacheManager>()?;
/// # let _ = caches;
/// # Ok(())
/// # }
/// # let context = ApplicationContext::new(EnvironmentBuilder::new().build());
/// # configure(&context).expect("configuration");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct CacheAutoConfiguration;

impl CacheAutoConfiguration {
    /// Name the manager is registered under when the configuration applies.
    pub const MANAGER_BEAN_NAME: &'static str = "cache_manager";
    /// Name of the scheduled job that drops expired entries.
    pub const SWEEP_JOB_NAME: &'static str = "linda.cache-sweep";
}

impl AutoConfiguration for CacheAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.cache"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(MissingComponentCondition::<CacheManager>::new())]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        // Properties an application bound itself are reused instead of registered
        // twice, so a caller that wants its own table keys can bind them first.
        let properties = if context.contains::<CacheProperties>() {
            context.get::<CacheProperties>()?
        } else {
            context.register_configuration_properties::<CacheProperties>()?
        };
        let manager = Arc::new(CacheManager::from_properties(&properties));
        context.register_named_arc(Self::MANAGER_BEAN_NAME, Arc::clone(&manager), Vec::new())?;
        if let Some(interval) = properties.sweep_interval() {
            let name = Self::SWEEP_JOB_NAME;
            let taken = context
                .scheduler()
                .descriptions()
                .iter()
                .any(|job| job.name == name);
            if !taken {
                context
                    .scheduler()
                    .schedule(name, JobTiming::FixedRate(interval), move || {
                        let manager = Arc::clone(&manager);
                        async move {
                            manager.purge_expired();
                            Ok(())
                        }
                    })?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linda_core::{CacheOptions, EnvironmentBuilder};

    #[test]
    fn property_condition_matches_and_honors_missing_behavior() {
        let environment = EnvironmentBuilder::new()
            .property("feature.cache", "true")
            .build();
        let context = ApplicationContext::new(environment);
        assert!(PropertyCondition::equals("feature.cache", "true").matches(&context));
        assert!(!PropertyCondition::equals("feature.cache", "false").matches(&context));
        assert!(PropertyCondition::present("feature.cache").matches(&context));
        assert!(PropertyCondition::equals("absent", "x")
            .match_if_missing(true)
            .matches(&context));
    }

    #[test]
    fn profile_condition_supports_or_and_and_semantics() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .profile("dev")
                .profile("local")
                .build(),
        );

        assert!(ProfileCondition::any(["dev", "prod"]).matches(&context));
        assert!(!ProfileCondition::any(["prod", "staging"]).matches(&context));
        assert!(ProfileCondition::all(["dev", "!prod"]).matches(&context));
        assert!(!ProfileCondition::all(["dev", "prod"]).matches(&context));
        assert!(ProfileCondition::not("prod").matches(&context));
        assert!(!ProfileCondition::not("dev").matches(&context));
        assert!(ProfileCondition::any(["dev"]).profiles() == ["dev".to_owned()]);
        assert!(ProfileCondition::all(["dev"]).requires_all());
        assert!(!ProfileCondition::any(["dev"]).requires_all());
    }

    #[test]
    fn profile_condition_gates_configuration() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().profile("dev").build());

        let applied = configure_if(&ProfileCondition::any(["dev"]), &context, |context| {
            context.register(String::from("dev bean"))?;
            Ok(())
        })
        .expect("dev configuration");
        assert!(applied);
        assert!(context.contains::<String>());

        let skipped = configure_if(&ProfileCondition::not("dev"), &context, |context| {
            context.register(1_u8)?;
            Ok(())
        })
        .expect("production configuration");
        assert!(!skipped);
        assert!(!context.contains::<u8>());
    }

    #[test]
    fn conditions_describe_themselves_and_their_observation() {
        let environment = EnvironmentBuilder::new()
            .property("cache.enabled", "false")
            .build();
        let context = ApplicationContext::new(environment);

        let property = PropertyCondition::equals("cache.enabled", "true");
        assert_eq!(
            property.description(),
            "property `cache.enabled` equals `true`"
        );
        assert_eq!(
            property.observation(&context).as_deref(),
            Some("property `cache.enabled` is `false`")
        );

        let present = PropertyCondition::present("cache.enabled");
        assert_eq!(present.description(), "property `cache.enabled` is set");
        let missing = PropertyCondition::present("cache.absent").match_if_missing(true);
        assert_eq!(
            missing.observation(&context).as_deref(),
            Some("property `cache.absent` is not set, which matches")
        );

        let environment = EnvironmentBuilder::new()
            .profile("dev")
            .profile("local")
            .build();
        let context = ApplicationContext::new(environment);
        let profile = ProfileCondition::all(["dev", "!prod"]);
        assert_eq!(profile.description(), "profile all([\"dev\", \"!prod\"])");
        // The `any` form is byte-for-byte the one profile-gated beans report.
        assert_eq!(
            ProfileCondition::any(["dev", "!prod"]).description(),
            linda_core::describe_profiles(&["dev", "!prod"])
        );
        assert_eq!(
            profile.observation(&context).as_deref(),
            Some("active profiles are [dev, local]")
        );
        assert_eq!(
            ProfileCondition::any(["dev"])
                .observation(&ApplicationContext::default())
                .as_deref(),
            Some("active profiles are no active profile")
        );

        let context = ApplicationContext::default();
        let missing_component = MissingComponentCondition::<u8>::new();
        assert!(missing_component
            .description()
            .starts_with("missing component `u8`"));
        assert!(missing_component
            .observation(&context)
            .expect("observation")
            .contains("is not registered"));
        context.register(1_u8).expect("register bean");
        assert!(missing_component
            .observation(&context)
            .expect("observation")
            .contains("is already registered"));
    }

    #[test]
    fn configure_if_records_every_evaluation_on_the_context() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().profile("dev").build());

        let applied = configure_if(&ProfileCondition::any(["dev"]), &context, |context| {
            context.register(String::from("dev bean"))?;
            Ok(())
        })
        .expect("dev configuration");
        assert!(applied);

        let skipped = configure_if(&ProfileCondition::not("dev"), &context, |context| {
            context.register(1_u8)?;
            Ok(())
        })
        .expect("production configuration");
        assert!(!skipped);

        let report = context.conditions();
        assert_eq!(report.len(), 2);
        let positive = report.positive_matches();
        let negative = report.negative_matches();
        assert_eq!(positive.len(), 1);
        assert_eq!(negative.len(), 1);
        // Without a name the entry is labelled with the condition type.
        assert_eq!(positive[0].name, "ProfileCondition");
        assert_eq!(positive[0].condition, "profile any([\"dev\"])");
        assert_eq!(positive[0].message, "active profiles are [dev]");
        assert_eq!(negative[0].condition, "profile any([\"!dev\"])");
    }

    #[test]
    fn configure_if_named_labels_entries_and_records_failures() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().build());

        let applied = configure_if_named(
            "petclinic.cache",
            &PropertyCondition::equals("cache.enabled", "true"),
            &context,
            |context| {
                context.register(String::from("cache"))?;
                Ok(())
            },
        )
        .expect("cache configuration");
        assert!(!applied);
        assert!(!context.contains::<String>());

        let entry = context.conditions().entries()[0].clone();
        assert_eq!(entry.name, "petclinic.cache");
        assert!(!entry.matched);
        assert_eq!(entry.condition, "property `cache.enabled` equals `true`");
        assert_eq!(entry.message, "property `cache.enabled` is not set");
        assert_eq!(entry.report(), entry.message);

        // The evaluation is recorded even when the configuration itself fails.
        let error = configure_if_named(
            "petclinic.broken",
            &PropertyCondition::equals("cache.enabled", "true").match_if_missing(true),
            &context,
            |_| Err(linda_core::ContextError::ContextFrozen),
        )
        .expect_err("the closure fails");
        assert!(matches!(error, linda_core::ContextError::ContextFrozen));
        assert_eq!(context.conditions().len(), 2);
        assert!(context.conditions().entries()[1].matched);
    }

    #[test]
    fn records_unconditional_configurations() {
        let context = ApplicationContext::default();
        let entry = record_unconditional("linda.web", &context);

        assert!(entry.matched);
        assert_eq!(entry.name, "linda.web");
        assert_eq!(entry.condition, "");
        assert_eq!(entry.report(), "no condition; always applied");
        assert_eq!(context.conditions().positive_matches().len(), 1);
    }

    #[test]
    fn apply_runs_configurations_whose_conditions_all_hold() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .profile("dev")
                .property("cache.enabled", "true")
                .build(),
        );

        // Two conditions, one of which does not hold: nothing is configured.
        struct Queue;
        impl AutoConfiguration for Queue {
            fn name(&self) -> &'static str {
                "linda.queue"
            }

            fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
                vec![
                    Box::new(ProfileCondition::any(["dev"])),
                    Box::new(PropertyCondition::present("queue.url")),
                ]
            }

            fn configure(
                &self,
                context: &ApplicationContext,
            ) -> Result<(), linda_core::ContextError> {
                context.register(1_u8)?;
                Ok(())
            }
        }

        assert!(!apply(&Queue, &context).expect("queue configuration"));
        assert!(!context.contains::<u8>());
        let entries = context.conditions().entries();
        assert_eq!(entries.len(), 2);
        assert!(entries[0].matched);
        assert!(!entries[1].matched);
        assert_eq!(entries[0].name, "linda.queue");
        assert_eq!(entries[0].message, "active profiles are [dev]");
        assert_eq!(entries[1].message, "property `queue.url` is not set");

        // Every condition holds: the configuration runs and both match.
        struct Cache;
        impl AutoConfiguration for Cache {
            fn name(&self) -> &'static str {
                "linda.cache"
            }

            fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
                vec![
                    Box::new(PropertyCondition::equals("cache.enabled", "true")),
                    Box::new(MissingComponentCondition::<String>::new()),
                ]
            }

            fn configure(
                &self,
                context: &ApplicationContext,
            ) -> Result<(), linda_core::ContextError> {
                context.register(String::from("cache"))?;
                Ok(())
            }
        }

        assert!(apply(&Cache, &context).expect("cache configuration"));
        assert!(context.contains::<String>());
        let entries = context.conditions().entries();
        assert_eq!(entries.len(), 4);
        assert!(entries[2].matched && entries[3].matched);
        assert_eq!(
            entries[2].condition,
            "property `cache.enabled` equals `true`"
        );
        assert!(entries[3]
            .condition
            .starts_with("missing component `alloc::string::String`"));

        // An unconditional configuration always applies and is recorded as such.
        struct Web;
        impl AutoConfiguration for Web {
            fn name(&self) -> &'static str {
                "linda.web"
            }

            fn configure(
                &self,
                context: &ApplicationContext,
            ) -> Result<(), linda_core::ContextError> {
                context.register(2_u8)?;
                Ok(())
            }
        }

        assert!(apply(&Web, &context).expect("web configuration"));
        let entry = context
            .conditions()
            .entries()
            .last()
            .cloned()
            .expect("entry");
        assert_eq!(entry.name, "linda.web");
        assert_eq!(entry.report(), "no condition; always applied");
    }

    #[test]
    fn described_conditions_expose_the_condition_trait() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().profile("prod").build());
        let condition: Box<dyn DescribedCondition> = Box::new(ProfileCondition::any(["dev"]));

        assert!(!condition.evaluate(&context));
        assert_eq!(condition.describe(), "profile any([\"dev\"])");
        assert_eq!(
            condition.observe(&context).as_deref(),
            Some("active profiles are [prod]")
        );
    }

    #[test]
    fn missing_component_condition_tracks_context_registration() {
        let context = ApplicationContext::default();
        assert!(MissingComponentCondition::<u8>::new().matches(&context));
        context.register(1_u8).expect("register bean");
        assert!(!MissingComponentCondition::<u8>::new().matches(&context));
    }

    #[test]
    fn cache_auto_configuration_registers_the_manager_and_its_sweep() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.default-ttl", "30s")
                .property("cache.max-entries", "4")
                .property("cache.sweep-interval", "1m")
                .build(),
        );

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        // The table reached the manager, which any bean can now inject by type.
        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(
            manager.default_options().ttl(),
            Some(std::time::Duration::from_secs(30))
        );
        assert_eq!(manager.default_options().max_entries(), Some(4));
        // The prefix is bound, so `/actuator/configprops` can show it.
        assert_eq!(
            context.get::<CacheProperties>().expect("properties").ttl(),
            Some(std::time::Duration::from_secs(30))
        );
        // The sweep runs on the interval the table asked for.
        let jobs = context.scheduler().descriptions();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].name, CacheAutoConfiguration::SWEEP_JOB_NAME);
        assert_eq!(
            jobs[0].timing,
            JobTiming::FixedRate(std::time::Duration::from_secs(60))
        );
        // And the decision is explained in `/actuator/conditions`.
        let entry = context
            .conditions()
            .entries()
            .into_iter()
            .find(|entry| entry.name == "linda.cache")
            .expect("condition entry");
        assert!(entry.matched);
        assert!(entry.report().contains("is not registered"), "{entry:?}");
    }

    #[test]
    fn an_application_manager_wins_over_the_default_one() {
        let context = ApplicationContext::default();
        let own = Arc::new(
            CacheManager::new().with_default_options(CacheOptions::new().with_max_entries(9)),
        );
        context
            .register_named_arc("my_cache_manager", Arc::clone(&own), Vec::new())
            .expect("register manager");

        assert!(!apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        // Nothing was replaced: the manager is the application's, and no job exists.
        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(manager.default_options().max_entries(), Some(9));
        assert!(context.scheduler().descriptions().is_empty());
        assert!(!context.contains::<CacheProperties>());
        let entry = context
            .conditions()
            .entries()
            .into_iter()
            .find(|entry| entry.name == "linda.cache")
            .expect("condition entry");
        assert!(!entry.matched);
        assert!(entry.report().contains("already registered"), "{entry:?}");
    }

    #[test]
    fn cache_auto_configuration_carries_the_name_overrides() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.default-ttl", "30s")
                .property("cache.names.pets.ttl", "5s")
                .build(),
        );

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(
            manager.cache::<u32>("pets").expect("cache").options().ttl(),
            Some(std::time::Duration::from_secs(5))
        );
        assert_eq!(
            manager
                .cache::<u32>("owners")
                .expect("cache")
                .options()
                .ttl(),
            Some(std::time::Duration::from_secs(30))
        );
    }

    #[test]
    fn cache_auto_configuration_without_a_table_still_serves_caches() {
        let context = ApplicationContext::default();

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        // No limits and no timer: the table said nothing, so nothing is assumed.
        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(manager.default_options().ttl(), None);
        assert!(context.scheduler().descriptions().is_empty());
        manager.cache::<u32>("pets").expect("cache");
        assert_eq!(
            context.get::<CacheManager>().expect("manager").names(),
            vec!["pets"]
        );
    }

    #[test]
    fn an_application_job_keeps_its_own_sweep_cadence() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.sweep-interval", "5s")
                .build(),
        );
        context
            .scheduler()
            .schedule(
                CacheAutoConfiguration::SWEEP_JOB_NAME,
                JobTiming::FixedRate(std::time::Duration::from_secs(1)),
                || async { Ok(()) },
            )
            .expect("schedule sweep");

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        // One job, the application's: the default does not fight it.
        let jobs = context.scheduler().descriptions();
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            jobs[0].timing,
            JobTiming::FixedRate(std::time::Duration::from_secs(1))
        );
    }

    #[test]
    fn bound_properties_are_reused_instead_of_registered_twice() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.default-ttl", "45s")
                .build(),
        );
        // A caller may bind the prefix itself to read the table before this runs.
        context
            .register_configuration_properties::<CacheProperties>()
            .expect("bind properties");

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        assert_eq!(
            context.get::<CacheProperties>().expect("properties").ttl(),
            Some(std::time::Duration::from_secs(45))
        );
        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(
            manager.default_options().ttl(),
            Some(std::time::Duration::from_secs(45))
        );
    }

    #[test]
    fn a_malformed_cache_table_fails_the_configuration_with_the_key() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.max-entries", "many")
                .build(),
        );

        let error = apply(&CacheAutoConfiguration, &context).expect_err("malformed table");

        match error {
            linda_core::ContextError::ConfigurationProperties(error) => {
                assert!(error.to_string().contains("cache.max-entries"), "{error}");
            }
            other => panic!("expected a binding failure, got {other}"),
        }
        // The condition was still recorded, so the failure is explained too.
        assert!(context
            .conditions()
            .entries()
            .iter()
            .any(|entry| entry.name == "linda.cache"));
        assert!(!context.contains::<CacheManager>());
    }
}
