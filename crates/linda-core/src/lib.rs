//! Core primitives for Linda: a type-keyed singleton container, application
//! lifecycle, dependency validation, and layered configuration.

mod context;
mod dependency;
mod environment;

pub use context::{
    ApplicationContext, BeanDefinition, BeanScope, ContextError, ContextPhase,
};
pub use dependency::{DependencyError, DependencyGraph};
pub use environment::{Environment, EnvironmentBuilder, EnvironmentError};
