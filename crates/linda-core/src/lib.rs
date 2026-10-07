//! Core primitives for Linda: a type-keyed singleton container, application
//! lifecycle, dependency validation, and layered configuration.

mod configuration;
mod context;
mod dependency;
mod environment;
mod event;

pub use configuration::{ConfigurationProperties, ConfigurationPropertiesError};
pub use context::{
    ApplicationContext, BeanDefinition, BeanScope, ConfigurationPropertiesBinding, ContextError,
    ContextPhase,
};
pub use dependency::{DependencyError, DependencyGraph};
pub use environment::{Environment, EnvironmentBuilder, EnvironmentError};
pub use event::{
    ApplicationClosed, ApplicationStarted, EventBus, EventDescription, EventListenerId,
    EventSubscription,
};
