//! Core primitives for Linda: a type-keyed singleton container, application
//! lifecycle, dependency validation, and layered configuration.

mod configuration;
mod context;
mod dependency;
mod environment;

pub use configuration::{ConfigurationProperties, ConfigurationPropertiesError};
pub use context::{
    ApplicationContext, BeanDefinition, BeanScope, ConfigurationPropertiesBinding, ContextError,
    ContextPhase,
};
pub use dependency::{DependencyError, DependencyGraph};
pub use environment::{Environment, EnvironmentBuilder, EnvironmentError};
