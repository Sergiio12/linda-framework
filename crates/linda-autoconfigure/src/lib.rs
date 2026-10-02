//! Runtime conditional configuration helpers.

use linda_core::{ApplicationContext, Environment};
use std::marker::PhantomData;

/// A condition evaluated against the active application context.
pub trait Condition {
    /// Returns whether the associated configuration should be applied.
    fn matches(&self, context: &ApplicationContext) -> bool;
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
        self.matches_environment(context.environment())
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
}

/// A named auto-configuration that can register defaults into a context.
pub trait AutoConfiguration: Send + Sync {
    /// Stable name used in diagnostics.
    fn name(&self) -> &'static str;

    /// Applies configuration when its conditions are satisfied.
    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError>;
}

/// Evaluates a condition and invokes a registration closure only when matched.
pub fn configure_if<C, F>(
    condition: &C,
    context: &ApplicationContext,
    configure: F,
) -> Result<bool, linda_core::ContextError>
where
    C: Condition,
    F: FnOnce(&ApplicationContext) -> Result<(), linda_core::ContextError>,
{
    if condition.matches(context) {
        configure(context)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linda_core::EnvironmentBuilder;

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
    fn missing_component_condition_tracks_context_registration() {
        let context = ApplicationContext::default();
        assert!(MissingComponentCondition::<u8>::new().matches(&context));
        context.register(1_u8).expect("register bean");
        assert!(!MissingComponentCondition::<u8>::new().matches(&context));
    }
}
