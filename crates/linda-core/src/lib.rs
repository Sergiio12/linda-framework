//! Core primitives for Linda: a type-keyed singleton container, application
//! lifecycle, dependency validation, and layered configuration.

mod conditions;
mod configuration;
mod context;
mod dependency;
mod environment;
mod event;
mod logging;
mod schedule;

pub use conditions::{
    describe_active_profiles, describe_profiles, ConditionEntry, ConditionsReport,
};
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
pub use logging::{LogLevel, LogRecord, LogRegistry, LogSink, LoggingError, StdoutSink};
pub use schedule::{
    format_duration, parse_duration, JobDescription, JobFuture, JobScheduler, JobState, JobTiming,
    ScheduleError, SchedulingProperties, ShutdownReport,
};
