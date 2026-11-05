use crate::{
    ApplicationClosed, ApplicationStarted, ConfigurationProperties, ConfigurationPropertiesError,
    ConfigurationSources, ConfigurationWatcher, DependencyError, DependencyGraph, Environment,
    EventBus, EventSubscription, JobScheduler, JobTiming, RebindReport, RefreshProperties,
    RefreshReport, Reload, ScheduleReport, SchedulingProperties, WatchedRefresh,
};
use parking_lot::{Mutex, RwLock};
use std::any::{type_name, Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use thiserror::Error;

/// Job name used by [`ApplicationContext::watch_configuration`].
pub const CONFIGURATION_WATCH_JOB: &str = "linda.configuration-watch";

/// Lifecycle phase of an application context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextPhase {
    /// Beans may be registered and dependencies may be wired.
    Configuring,
    /// The dependency graph has been validated and registrations are frozen.
    Running,
    /// The context has been stopped and cannot be started again.
    Stopped,
}

/// Currently Linda contexts create singleton beans only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeanScope {
    Singleton,
}

/// Public metadata for a registered bean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeanDefinition {
    pub name: String,
    pub type_name: &'static str,
    pub scope: BeanScope,
    pub dependencies: Vec<String>,
}

impl BeanDefinition {
    fn new<T: Any>(name: String, dependencies: Vec<String>) -> Self {
        Self {
            name,
            type_name: type_name::<T>(),
            scope: BeanScope::Singleton,
            dependencies,
        }
    }
}

struct NamedBean {
    type_id: TypeId,
    value: Arc<dyn Any + Send + Sync>,
}

#[derive(Default)]
struct Registry {
    beans: HashMap<TypeId, Arc<dyn Any + Send + Sync>>,
    named_beans: BTreeMap<String, NamedBean>,
    definitions: BTreeMap<String, BeanDefinition>,
    configuration_properties: BTreeMap<String, ConfigurationPropertiesBinding>,
    /// One re-binding function per configuration struct, so a refresh can build
    /// the value again from a new environment without the caller naming the type.
    rebinders: BTreeMap<&'static str, RebindFn>,
    graph: DependencyGraph,
    phase: Option<ContextPhase>,
}

/// Builds a configuration struct from an environment snapshot.
///
/// Returns the concrete type id next to the type-erased value, because the
/// registry stores type defaults under [`TypeId`] and the re-binding function is
/// the only place that still knows the concrete type.
type RebindFn =
    fn(&Environment) -> Result<(TypeId, Arc<dyn Any + Send + Sync>), ConfigurationPropertiesError>;

fn rebind_configuration<T>(
    environment: &Environment,
) -> Result<(TypeId, Arc<dyn Any + Send + Sync>), ConfigurationPropertiesError>
where
    T: ConfigurationProperties + Any + Send + Sync,
{
    let value = T::bind(environment)?;
    Ok((TypeId::of::<T>(), Arc::new(value)))
}

/// Metadata for a configuration struct bound through the context.
///
/// The prefix and the Rust type name travel together so introspection remains
/// accurate even when prefixes are shared or empty (a root-level binding).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigurationPropertiesBinding {
    pub prefix: String,
    pub type_name: &'static str,
    pub bean_name: String,
}

struct ContextInner {
    /// Current environment; refreshed in place so running applications can pick
    /// edited configuration files up through `/actuator/refresh`.
    environment: RwLock<Arc<Environment>>,
    registry: RwLock<Registry>,
    events: EventBus,
    scheduler: JobScheduler,
    conditions: crate::ConditionsReport,
}

/// A cloneable application context containing type-resolved and named singletons.
///
/// Each concrete type may have one default registration and any number of
/// explicitly named registrations. When no default exists, type-based lookup
/// requires exactly one matching named bean.
///
/// Registration is explicit and allowed only before [`ApplicationContext::start`].
/// This keeps startup order deterministic and avoids hidden runtime field injection.
#[derive(Clone)]
pub struct ApplicationContext {
    inner: Arc<ContextInner>,
}

impl Default for ApplicationContext {
    fn default() -> Self {
        Self::new(Environment::default())
    }
}

impl ApplicationContext {
    /// Creates an empty context using the supplied immutable environment.
    pub fn new(environment: Environment) -> Self {
        let registry = Registry {
            phase: Some(ContextPhase::Configuring),
            ..Registry::default()
        };
        Self {
            inner: Arc::new(ContextInner {
                environment: RwLock::new(Arc::new(environment)),
                registry: RwLock::new(registry),
                events: EventBus::new(),
                scheduler: JobScheduler::new(),
                conditions: crate::ConditionsReport::new(),
            }),
        }
    }

    /// Returns the job scheduler shared by every clone of this context.
    ///
    /// Register jobs with [`JobScheduler::schedule`]; [`ApplicationContext::start`]
    /// spawns them on the current Tokio runtime and
    /// [`ApplicationContext::close`] aborts them. The shared scheduler is also what
    /// `/actuator/jobs` introspects.
    pub fn scheduler(&self) -> &JobScheduler {
        &self.inner.scheduler
    }

    /// Returns the record of conditions evaluated while configuring this context.
    ///
    /// `configure_if`, the profile-gated registration helpers, and any code that
    /// fills the report directly append to it; `/actuator/conditions` reads it.
    /// Clones of the context share the same report.
    pub fn conditions(&self) -> &crate::ConditionsReport {
        &self.inner.conditions
    }

    /// Returns the event bus shared by every clone of this context.
    ///
    /// The bus is independent from the bean registry: it can be used before
    /// [`ApplicationContext::start`] while still configuring, and it survives the
    /// transition to `Stopped` until [`ApplicationContext::close`] clears it.
    pub fn event_bus(&self) -> &EventBus {
        &self.inner.events
    }

    /// Subscribes to events of type `E` and returns a handle that unsubscribes on drop.
    ///
    /// Handlers run synchronously inside [`ApplicationContext::publish_event`], in
    /// subscription order, and may subscribe, publish, or read the context.
    pub fn on_event<E>(&self, handler: impl Fn(&E) + Send + Sync + 'static) -> EventSubscription
    where
        E: 'static,
    {
        self.inner.events.subscribe(handler)
    }

    /// Publishes an event to every listener of its exact type.
    ///
    /// Returns how many listeners were invoked. The context also publishes
    /// [`ApplicationStarted`] from [`ApplicationContext::start`] and
    /// [`ApplicationClosed`] from [`ApplicationContext::close`].
    pub fn publish_event<E: 'static>(&self, event: E) -> usize {
        self.inner.events.publish(event)
    }

    /// Returns the environment shared by this context.
    ///
    /// The snapshot is read through a lock so
    /// [`ApplicationContext::refresh_configuration`] can install a new one while
    /// the application runs; each call returns the environment that is current at
    /// that moment.
    pub fn environment(&self) -> Arc<Environment> {
        self.inner.environment.read().clone()
    }

    /// Returns the current lifecycle phase.
    pub fn phase(&self) -> ContextPhase {
        self.inner
            .registry
            .read()
            .phase
            .unwrap_or(ContextPhase::Stopped)
    }

    /// Registers the unique type-default singleton named after its Rust type.
    pub fn register<T>(&self, value: T) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.register_arc(Arc::new(value))
    }

    /// Registers an existing `Arc` as the unique type-default singleton.
    pub fn register_arc<T>(&self, value: Arc<T>) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let name = type_name::<T>().to_owned();
        self.register_bean(name, value, Vec::new(), true)
    }

    /// Registers a type-default singleton only when the active profiles match.
    ///
    /// Returns `Ok(None)` without touching the registry when
    /// [`Environment::matches_any_profile`] is false, so a profile-gated bean can
    /// be declared next to the always-present ones. Profile matching happens
    /// before the phase check, which means a skipped registration is not an error
    /// even on a running context.
    pub fn register_if_profile<T>(
        &self,
        profiles: &[&str],
        value: T,
    ) -> Result<Option<Arc<T>>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let matched = self.matches_profiles(profiles);
        self.record_profile_gate(std::any::type_name::<T>(), profiles, matched);
        if !matched {
            return Ok(None);
        }
        self.register(value).map(Some)
    }

    /// Registers a named singleton with dependencies only when the profiles match.
    ///
    /// The named counterpart of [`ApplicationContext::register_if_profile`];
    /// see it for the matching rules.
    pub fn register_named_if_profile<T>(
        &self,
        name: impl Into<String>,
        profiles: &[&str],
        value: T,
        dependencies: Vec<String>,
    ) -> Result<Option<Arc<T>>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let name = name.into();
        let matched = self.matches_profiles(profiles);
        self.record_profile_gate(name.clone(), profiles, matched);
        if !matched {
            return Ok(None);
        }
        self.register_named_arc(name, Arc::new(value), dependencies)
            .map(Some)
    }

    /// Registers an existing `Arc` as a named singleton only when the profiles match.
    ///
    /// Useful for components built with `from_context`, which already own their
    /// `Arc` before registration.
    pub fn register_named_arc_if_profile<T>(
        &self,
        name: impl Into<String>,
        profiles: &[&str],
        value: Arc<T>,
        dependencies: Vec<String>,
    ) -> Result<Option<Arc<T>>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let name = name.into();
        let matched = self.matches_profiles(profiles);
        self.record_profile_gate(name.clone(), profiles, matched);
        if !matched {
            return Ok(None);
        }
        self.register_named_arc(name, value, dependencies).map(Some)
    }

    /// Reports whether the context environment satisfies any profile expression.
    pub fn matches_profiles(&self, profiles: &[&str]) -> bool {
        self.environment().matches_any_profile(profiles)
    }

    /// Records a profile-gated registration on the conditions report.
    ///
    /// The `register_*_if_profile` helpers call it, so `/actuator/conditions`
    /// explains profile-gated beans the same way it explains `configure_if`.
    fn record_profile_gate(&self, name: impl Into<String>, profiles: &[&str], matched: bool) {
        self.inner.conditions.record(
            name,
            crate::describe_profiles(profiles),
            matched,
            crate::observe_active_profiles(&self.environment()),
        );
    }

    /// Registers a singleton with an explicit dependency list.
    ///
    /// Each dependency is the name passed to `register_named` (or the Rust type
    /// name used by `register`). Dependencies are validated at `start()`.
    pub fn register_with_dependencies<T>(
        &self,
        name: impl Into<String>,
        value: T,
        dependencies: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.register_named_arc(
            name.into(),
            Arc::new(value),
            dependencies.into_iter().map(Into::into).collect(),
        )
    }

    /// Registers a singleton under a stable, application-chosen name.
    /// Multiple named beans may share a concrete type.
    pub fn register_named<T>(
        &self,
        name: impl Into<String>,
        value: T,
    ) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.register_named_arc(name.into(), Arc::new(value), Vec::new())
    }

    /// Registers an existing `Arc` under a stable, application-chosen name.
    /// Multiple named beans may share a concrete type.
    pub fn register_named_arc<T>(
        &self,
        name: impl Into<String>,
        value: Arc<T>,
        dependencies: Vec<String>,
    ) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.register_bean(name.into(), value, dependencies, false)
    }

    fn register_bean<T>(
        &self,
        name: String,
        value: Arc<T>,
        dependencies: Vec<String>,
        register_by_type: bool,
    ) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let type_id = TypeId::of::<T>();
        let mut registry = self.inner.registry.write();
        match registry.phase.unwrap_or(ContextPhase::Stopped) {
            ContextPhase::Configuring => {}
            ContextPhase::Running => return Err(ContextError::ContextFrozen),
            ContextPhase::Stopped => return Err(ContextError::ContextStopped),
        }
        if register_by_type
            && (registry.beans.contains_key(&type_id)
                || registry
                    .named_beans
                    .values()
                    .any(|bean| bean.type_id == type_id))
        {
            return Err(ContextError::DuplicateType {
                type_name: type_name::<T>(),
            });
        }
        if registry.named_beans.contains_key(&name) {
            return Err(ContextError::DuplicateName { name });
        }

        for dependency in &dependencies {
            registry
                .graph
                .add_dependency(name.clone(), dependency.clone());
        }
        registry.graph.add_node(name.clone());
        registry.definitions.insert(
            name.clone(),
            BeanDefinition::new::<T>(name.clone(), dependencies),
        );
        registry.named_beans.insert(
            name,
            NamedBean {
                type_id,
                value: value.clone(),
            },
        );
        if register_by_type {
            registry.beans.insert(type_id, value.clone());
        }
        Ok(value)
    }

    /// Resolves a singleton by concrete type.
    ///
    /// A value registered with [`ApplicationContext::register`] takes
    /// precedence. Without one, exactly one named bean of this type must exist.
    pub fn get<T>(&self) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.resolve_by_type()
    }

    /// Resolves a singleton when type lookup is unambiguous.
    ///
    /// Returns `None` when no matching bean exists or multiple named beans make
    /// type-based lookup ambiguous. Use [`ApplicationContext::get_all_named`]
    /// to inspect all matching registrations.
    pub fn get_optional<T>(&self) -> Option<Arc<T>>
    where
        T: Any + Send + Sync,
    {
        self.resolve_by_type().ok()
    }

    /// Resolves a named singleton, returning `None` if it is missing or has a different type.
    pub fn get_optional_named<T>(&self, name: &str) -> Option<Arc<T>>
    where
        T: Any + Send + Sync,
    {
        self.get_named(name).ok()
    }

    /// Resolves a singleton by its explicit registration name and concrete type.
    pub fn get_named<T>(&self, name: &str) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let bean = self
            .inner
            .registry
            .read()
            .named_beans
            .get(name)
            .map(|bean| bean.value.clone())
            .ok_or_else(|| ContextError::NamedBeanNotFound {
                name: name.to_owned(),
            })?;
        downcast_bean(name, bean)
    }

    /// Returns all registrations of a concrete type in stable name order.
    ///
    /// The type-default registration, when present, is included under its Rust
    /// type name, along with all explicitly named registrations.
    pub fn get_all_named<T>(&self) -> Vec<(String, Arc<T>)>
    where
        T: Any + Send + Sync,
    {
        let registry = self.inner.registry.read();
        registry
            .named_beans
            .iter()
            .filter(|(_, bean)| bean.type_id == TypeId::of::<T>())
            .filter_map(|(name, bean)| {
                bean.value
                    .clone()
                    .downcast::<T>()
                    .ok()
                    .map(|value| (name.clone(), value))
            })
            .collect()
    }

    /// Returns every registration of a concrete type in stable name order.
    ///
    /// This includes the type-default bean and any explicitly named beans. Use
    /// [`ApplicationContext::get_all_named`] when the registration names are needed.
    pub fn get_all<T>(&self) -> Vec<Arc<T>>
    where
        T: Any + Send + Sync,
    {
        self.get_all_named::<T>()
            .into_iter()
            .map(|(_, bean)| bean)
            .collect()
    }

    fn resolve_by_type<T>(&self) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let registry = self.inner.registry.read();
        let type_id = TypeId::of::<T>();
        if let Some(bean) = registry.beans.get(&type_id) {
            return downcast_bean(type_name::<T>(), bean.clone());
        }

        let matches = registry
            .named_beans
            .iter()
            .filter(|(_, bean)| bean.type_id == type_id)
            .collect::<Vec<_>>();
        if matches.is_empty() {
            return Err(ContextError::BeanNotFound {
                type_name: type_name::<T>(),
            });
        }
        if matches.len() == 1 {
            let (name, bean) = matches[0];
            return downcast_bean(name, bean.value.clone());
        }
        Err(ContextError::AmbiguousBean {
            type_name: type_name::<T>(),
            names: matches.iter().map(|(name, _)| name.to_string()).collect(),
        })
    }

    /// Returns whether a bean of the given concrete type is registered.
    pub fn contains<T>(&self) -> bool
    where
        T: Any + Send + Sync,
    {
        let registry = self.inner.registry.read();
        let type_id = TypeId::of::<T>();
        registry.beans.contains_key(&type_id)
            || registry
                .named_beans
                .values()
                .any(|bean| bean.type_id == type_id)
    }

    /// Returns a stable snapshot of all bean definitions.
    pub fn definitions(&self) -> Vec<BeanDefinition> {
        self.inner
            .registry
            .read()
            .definitions
            .values()
            .cloned()
            .collect()
    }

    /// Binds typed configuration properties and registers them as a bean.
    ///
    /// This is the Rust counterpart of enabling `@ConfigurationProperties` in
    /// Spring Boot: the struct declares its prefix and fields, and the context
    /// binds it from its own [`Environment`] before registering the value under
    /// its concrete type. Binding failures keep the context unchanged.
    pub fn register_configuration_properties<T>(&self) -> Result<Arc<T>, ContextError>
    where
        T: ConfigurationProperties + Any + Send + Sync,
    {
        let value = T::bind(&self.environment()).map_err(ContextError::ConfigurationProperties)?;
        let registered = self.register(value)?;
        let type_name = type_name::<T>();
        self.inner.registry.write().configuration_properties.insert(
            type_name.to_owned(),
            ConfigurationPropertiesBinding {
                prefix: T::PREFIX.to_owned(),
                type_name,
                bean_name: type_name.to_owned(),
            },
        );
        self.inner
            .registry
            .write()
            .rebinders
            .insert(type_name, rebind_configuration::<T>);
        Ok(registered)
    }

    /// Returns metadata for every configuration struct bound through this context.
    ///
    /// Entries are sorted by type name, which is also the bean name used by
    /// [`ApplicationContext::register_configuration_properties`]. The values
    /// themselves live in [`ApplicationContext::environment`]; this metadata lets
    /// administration endpoints such as `/actuator/configprops` list the bound
    /// prefixes without duplicating configuration state.
    pub fn configuration_properties(&self) -> Vec<ConfigurationPropertiesBinding> {
        self.inner
            .registry
            .read()
            .configuration_properties
            .values()
            .cloned()
            .collect()
    }

    /// Reloads the configuration from `sources` and installs the result.
    ///
    /// This is the runtime half of Linda's configuration story: the environment is
    /// rebuilt from the files and variables named by `sources`, the winning values
    /// are compared with the ones in place, every configuration struct registered
    /// with [`ApplicationContext::register_configuration_properties`] is re-bound
    /// from the new snapshot, and [`crate::EnvironmentChangeEvent`] is published on
    /// the context bus. The returned [`ConfigurationRefresh`] describes both the
    /// property changes and the re-binding outcomes.
    ///
    /// The environment in place is left untouched when reloading fails, so a
    /// malformed file never half-applies, and re-binding a struct that no longer
    /// validates is reported instead of aborting the refresh.
    pub fn refresh_configuration(
        &self,
        sources: &ConfigurationSources,
    ) -> Result<ConfigurationRefresh, ContextError> {
        let reload = sources.reload(&self.environment())?;
        Ok(self.apply_reload(reload))
    }

    /// Installs a [`Reload`] produced elsewhere, such as by a
    /// [`ConfigurationWatcher`].
    ///
    /// The environment replaces the running one, configuration structs are
    /// re-bound, and [`crate::EnvironmentChangeEvent`] is published — the same
    /// steps [`ApplicationContext::refresh_configuration`] performs after reading
    /// the sources, exposed so a caller that already holds a reload does not read
    /// the files twice.
    pub fn apply_reload(&self, reload: Reload) -> ConfigurationRefresh {
        let (environment, report) = reload.into_parts();
        *self.inner.environment.write() = Arc::new(environment);
        let rebinds = self.rebind_configuration_properties();
        crate::log_debug!(
            target: "linda::context",
            "configuration refreshed: {}",
            report.summary()
        );
        // Published after the swap and the re-bindings, so a listener observes a
        // context that already serves the new values.
        self.publish_event(report.event());
        ConfigurationRefresh { report, rebinds }
    }

    /// Applies the `scheduling.jobs.*` overrides to the registered jobs.
    ///
    /// The context applies them on its own in [`ApplicationContext::start`], so an
    /// application that only configures jobs through `application.toml` never calls
    /// this. Calling it explicitly is what a reload needs — and what a runtime that
    /// reprogrammed a job wants to undo: the table is the source of truth again.
    ///
    /// Returns one report per entry, in name order (see
    /// [`JobScheduler::apply_schedules`]). A malformed table fails with
    /// [`crate::ScheduleError::InvalidConfiguration`] naming the whole key — as
    /// does a `backoff` written for a job that ends up with a single attempt — and
    /// a table that is fine but names jobs this build does not have reports them
    /// as not registered rather than failing.
    ///
    /// ```no_run
    /// # fn example(context: linda_core::ApplicationContext) -> Result<(), linda_core::ScheduleError> {
    /// for report in context.apply_schedules()? {
    ///     println!("{}", report.summary());
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn apply_schedules(&self) -> Result<Vec<ScheduleReport>, crate::ScheduleError> {
        let properties = SchedulingProperties::from_environment(&self.environment())?;
        self.inner
            .scheduler
            .set_drain_timeout(properties.drain_timeout);
        self.inner.scheduler.apply_schedules(&properties.jobs)
    }

    /// Starts watching `sources` and reloading when their files change.
    ///
    /// The poll period comes from `configuration.refresh-interval` (see
    /// [`RefreshProperties`]), so the feature is opt-in from configuration and can
    /// be turned back off with `0` in a profile file. When an interval is set the
    /// job [`CONFIGURATION_WATCH_JOB`] is registered on the context scheduler, so
    /// it starts with [`ApplicationContext::start`], appears in `/actuator/jobs`
    /// like any other job, and stops with the context.
    ///
    /// A poll that finds the same signature does nothing at all. A poll that finds
    /// moved files always re-reads them, but only swaps the environment — and only
    /// publishes [`crate::EnvironmentChangeEvent`] — when a winning value actually
    /// changed, so a re-formatted file is not reported as a configuration change.
    /// A reload that fails is warned about and retried on the next tick.
    ///
    /// Returns the registered timing, or `None` when no interval is configured.
    pub fn watch_configuration(
        &self,
        sources: ConfigurationSources,
    ) -> Result<Option<JobTiming>, ContextError> {
        let properties = RefreshProperties::from_environment(&self.environment())?;
        let Some(interval) = properties.interval else {
            return Ok(None);
        };
        let watcher = Arc::new(Mutex::new(ConfigurationWatcher::new(sources)?));
        let timing = JobTiming::FixedDelay(interval);
        let context = self.clone();
        // The cadence is registered as a copy: the caller gets the timing back and
        // the running job keeps its own.
        self.inner
            .scheduler
            .schedule(CONFIGURATION_WATCH_JOB, timing.clone(), move || {
                let context = context.clone();
                let watcher = watcher.clone();
                async move {
                    let action = watcher
                        .lock()
                        .tick(&context.environment())
                        .map_err(|error| error.to_string())?;
                    match action {
                        WatchedRefresh::Idle => {}
                        // The files moved but no winning value did: installing the
                        // same configuration would only wake listeners.
                        WatchedRefresh::NoEffectiveChange => crate::log_debug!(
                            target: "linda::context",
                            "configuration watch found no effective change"
                        ),
                        WatchedRefresh::Reload(reload) => {
                            let summary = reload.report.summary();
                            context.apply_reload(reload);
                            crate::log_info!(
                                target: "linda::context",
                                "configuration reloaded by watch: {summary}"
                            );
                            // A reload can reprogram jobs, which is how an edit to
                            // `scheduling.jobs.*` moves a cadence without a
                            // restart. A table that cannot be read does not undo
                            // the reload: it is warned about and the cadences in
                            // place keep running.
                            match context.apply_schedules() {
                                Ok(reports) if !reports.is_empty() => crate::log_info!(
                                    target: "linda::context",
                                    "scheduling overrides applied: {}",
                                    reports
                                        .iter()
                                        .map(ScheduleReport::summary)
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                ),
                                Ok(_) => {}
                                Err(error) => crate::log_warn!(
                                    target: "linda::context",
                                    "scheduling overrides could not be applied: {error}"
                                ),
                            }
                        }
                    }
                    Ok(())
                }
            })?;
        Ok(Some(timing))
    }

    /// Re-binds every configuration struct registered through this context.
    ///
    /// Called by [`ApplicationContext::refresh_configuration`]. Binding replaces
    /// the registered instance, so components that already resolved the bean keep
    /// the values they captured and should resolve it again — or read
    /// [`ApplicationContext::environment`] — to observe the new configuration.
    fn rebind_configuration_properties(&self) -> Vec<RebindReport> {
        let environment = self.environment();
        let rebinders = {
            let registry = self.inner.registry.read();
            registry
                .rebinders
                .iter()
                .map(|(type_name, rebind)| (*type_name, *rebind))
                .collect::<Vec<_>>()
        };
        let mut rebinds = Vec::with_capacity(rebinders.len());
        for (type_name, rebind) in rebinders {
            match rebind(&environment) {
                Ok((type_id, value)) => {
                    let mut registry = self.inner.registry.write();
                    registry.beans.insert(type_id, value.clone());
                    if let Some(bean) = registry.named_beans.get_mut(type_name) {
                        bean.value = value;
                    }
                    drop(registry);
                    rebinds.push(RebindReport::rebound(type_name));
                }
                Err(error) => rebinds.push(RebindReport::failed(type_name, error.to_string())),
            }
        }
        rebinds
    }

    /// Validates dependencies and cycles, then freezes bean registration.
    ///
    /// The returned order lists dependencies before the beans that depend on
    /// them. Calling `start()` on an already running context is idempotent.
    pub fn start(&self) -> Result<Vec<String>, ContextError> {
        let order = {
            let registry = self.inner.registry.read();
            match registry.phase.unwrap_or(ContextPhase::Stopped) {
                ContextPhase::Running => {
                    return registry.graph.topological_order().map_err(Into::into)
                }
                ContextPhase::Stopped => return Err(ContextError::ContextStopped),
                ContextPhase::Configuring => {}
            }

            for definition in registry.definitions.values() {
                for dependency in &definition.dependencies {
                    if !registry.definitions.contains_key(dependency) {
                        return Err(ContextError::MissingDependency {
                            bean: definition.name.clone(),
                            dependency: dependency.clone(),
                        });
                    }
                }
            }
            registry.graph.topological_order()?
        };
        // `scheduling.*` properties decide whether jobs run and how long a
        // graceful shutdown waits; a malformed value fails the startup here.
        let scheduling = crate::SchedulingProperties::from_environment(&self.environment())?;
        self.inner
            .scheduler
            .set_drain_timeout(scheduling.drain_timeout);
        // `scheduling.jobs.*` replaces what jobs were registered with before any of
        // them runs, so a deployment's cadence is the one in force from the first
        // cycle.
        for report in self.inner.scheduler.apply_schedules(&scheduling.jobs)? {
            crate::log_debug!(
                target: "linda::context",
                "scheduling override {}",
                report.summary()
            );
        }
        // Start jobs before flipping the phase: a missing Tokio runtime leaves
        // the context configurable instead of half-started.
        if scheduling.enabled
            && self.inner.scheduler.job_count() > 0
            && !self.inner.scheduler.is_running()
        {
            self.inner.scheduler.start()?;
        }
        {
            let mut registry = self.inner.registry.write();
            if registry.phase == Some(ContextPhase::Stopped) {
                return Err(ContextError::ContextStopped);
            }
            registry.phase = Some(ContextPhase::Running);
        }
        // Publish after releasing the registry lock: handlers are user code and
        // may freely read the context, resolve beans, or subscribe.
        crate::log_debug!(
            target: "linda::context",
            "application context started with {} bean(s)",
            order.len()
        );
        self.publish_event(ApplicationStarted::now(
            self.environment().active_profiles().to_vec(),
        ));
        Ok(order)
    }

    /// Drains in-flight job runs, then closes the context.
    ///
    /// Jobs stop being rescheduled and their running executions get up to
    /// `scheduling.drain-timeout` (`0ms` by default, which aborts immediately) to
    /// finish before being aborted; the returned [`crate::ShutdownReport`] tells
    /// how many runs completed and how many were cut short. [`ApplicationClosed`]
    /// is then published by [`ApplicationContext::close`] exactly once, so
    /// listeners observe the context already quiescent.
    ///
    /// ```no_run
    /// # async fn run(context: linda_core::ApplicationContext) {
    /// let report = context.shutdown().await;
    /// assert!(report.is_clean());
    /// # }
    /// ```
    pub async fn shutdown(&self) -> crate::ShutdownReport {
        let report = self.inner.scheduler.drain().await;
        self.close();
        report
    }

    /// Stops the context, publishes [`ApplicationClosed`], and clears the event bus.
    ///
    /// This operation is idempotent: only the first call transitions the context
    /// and publishes the event; later calls do nothing. Starting a stopped context
    /// is still rejected with [`ContextError::ContextStopped`]; build a new
    /// context instead of reopening a closed one.
    pub fn close(&self) {
        let was_stopped = {
            let mut registry = self.inner.registry.write();
            let previous = registry.phase.unwrap_or(ContextPhase::Stopped);
            registry.phase = Some(ContextPhase::Stopped);
            previous == ContextPhase::Stopped
        };
        if was_stopped {
            return;
        }
        crate::log_debug!(target: "linda::context", "closing the application context");
        self.publish_event(ApplicationClosed::now());
        self.inner.scheduler.shutdown();
        self.inner.events.clear();
    }
}

fn downcast_bean<T>(name: &str, value: Arc<dyn Any + Send + Sync>) -> Result<Arc<T>, ContextError>
where
    T: Any + Send + Sync,
{
    value
        .downcast::<T>()
        .map_err(|_| ContextError::BeanTypeMismatch {
            name: name.to_owned(),
            expected_type: type_name::<T>(),
        })
}

/// Result of [`ApplicationContext::refresh_configuration`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigurationRefresh {
    /// Property-level diff between the previous and the new environment.
    pub report: RefreshReport,
    /// One entry per configuration struct registered through the context.
    pub rebinds: Vec<RebindReport>,
}

impl ConfigurationRefresh {
    /// Type names re-bound successfully, in registration order.
    pub fn rebound(&self) -> Vec<&'static str> {
        self.rebinds
            .iter()
            .filter(|rebind| rebind.succeeded())
            .map(|rebind| rebind.type_name)
            .collect()
    }

    /// Type name and error of every struct that could not be re-bound.
    pub fn failures(&self) -> Vec<(&'static str, &str)> {
        self.rebinds
            .iter()
            .filter_map(|rebind| {
                rebind
                    .error
                    .as_deref()
                    .map(|error| (rebind.type_name, error))
            })
            .collect()
    }

    /// Whether every configuration struct was re-bound.
    pub fn is_clean(&self) -> bool {
        self.rebinds.iter().all(RebindReport::succeeded)
    }

    /// Serialises the refresh for administration endpoints.
    ///
    /// The payload is the [`RefreshReport`] object plus `rebound` and
    /// `rebindErrors`, which is what `/actuator/refresh` returns.
    pub fn to_json(&self) -> String {
        self.report.to_json_with_rebinds(&self.rebinds)
    }
}

/// Errors raised while configuring or resolving an application context.
///
/// The enum is not `PartialEq`: a configuration refresh can fail because a file
/// could not be read, and `std::io::Error` is not comparable. Tests match on the
/// variant with `matches!` instead.
#[derive(Debug, Error)]
pub enum ContextError {
    #[error("a bean of type `{type_name}` is already registered")]
    DuplicateType { type_name: &'static str },
    #[error("a bean named `{name}` is already registered")]
    DuplicateName { name: String },
    #[error("no bean of type `{type_name}` is registered")]
    BeanNotFound { type_name: &'static str },
    #[error("no bean named `{name}` is registered")]
    NamedBeanNotFound { name: String },
    #[error("bean `{name}` cannot be resolved as type `{expected_type}`")]
    BeanTypeMismatch {
        name: String,
        expected_type: &'static str,
    },
    #[error("type `{type_name}` has multiple named beans; select one of {names:?}")]
    AmbiguousBean {
        type_name: &'static str,
        names: Vec<String>,
    },
    #[error("bean registration is frozen because the context has started")]
    ContextFrozen,
    #[error("the application context has stopped")]
    ContextStopped,
    #[error("bean `{bean}` depends on unregistered bean `{dependency}`")]
    MissingDependency { bean: String, dependency: String },
    #[error(transparent)]
    ConfigurationProperties(#[from] ConfigurationPropertiesError),
    #[error(transparent)]
    Dependency(#[from] DependencyError),
    #[error("scheduled jobs could not start: {0}")]
    Scheduling(#[from] crate::ScheduleError),
    #[error("configuration refresh failed: {0}")]
    Refresh(#[from] crate::EnvironmentError),
    #[error("automatic configuration reload could not be configured: {0}")]
    RefreshConfiguration(#[from] crate::RefreshError),
    #[error("logging could not be configured: {0}")]
    Logging(#[from] crate::LoggingError),
    #[error("metrics could not be configured: {0}")]
    Metrics(#[from] crate::MetricError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EnvironmentBuilder;

    #[derive(Debug)]
    struct GreetingProperties {
        message: String,
    }

    impl ConfigurationProperties for GreetingProperties {
        const PREFIX: &'static str = "greeting";

        fn bind_at(
            environment: &Environment,
            prefix: &str,
        ) -> Result<Self, ConfigurationPropertiesError> {
            let key = Self::property_key(prefix, "message");
            let message = environment
                .get(&key)
                .ok_or(ConfigurationPropertiesError::MissingProperty { key })?;
            Ok(Self {
                message: message.to_owned(),
            })
        }
    }

    #[test]
    fn registers_bound_configuration_properties_as_a_bean() {
        let environment = EnvironmentBuilder::new()
            .property("greeting.message", "hello linda")
            .build();
        let context = ApplicationContext::new(environment);

        let registered = context
            .register_configuration_properties::<GreetingProperties>()
            .expect("bind greeting properties");
        let resolved = context
            .get::<GreetingProperties>()
            .expect("resolve greeting properties");

        assert_eq!(registered.message, "hello linda");
        assert_eq!(resolved.message, "hello linda");
    }

    #[test]
    fn reports_binding_failures_without_registering_a_bean() {
        let context = ApplicationContext::default();

        let error = context
            .register_configuration_properties::<GreetingProperties>()
            .expect_err("reject a missing property");

        assert!(matches!(
            error,
            ContextError::ConfigurationProperties(ConfigurationPropertiesError::MissingProperty {
                key
            }) if key == "greeting.message"
        ));
        assert!(context.get_optional::<GreetingProperties>().is_none());
    }

    #[test]
    fn records_configuration_property_bindings() {
        let environment = EnvironmentBuilder::new()
            .property("greeting.message", "hello linda")
            .build();
        let context = ApplicationContext::new(environment);
        assert!(context.configuration_properties().is_empty());

        context
            .register_configuration_properties::<GreetingProperties>()
            .expect("bind greeting properties");

        assert_eq!(
            context.configuration_properties(),
            vec![ConfigurationPropertiesBinding {
                prefix: "greeting".to_owned(),
                type_name: std::any::type_name::<GreetingProperties>(),
                bean_name: std::any::type_name::<GreetingProperties>().to_owned(),
            }]
        );
    }

    #[test]
    fn does_not_record_failed_configuration_bindings() {
        let context = ApplicationContext::default();

        context
            .register_configuration_properties::<GreetingProperties>()
            .expect_err("reject a missing property");

        assert!(context.configuration_properties().is_empty());
        assert!(context.definitions().is_empty());
    }

    #[test]
    fn registers_and_resolves_singletons() {
        let context = ApplicationContext::default();
        let registered = context.register(String::from("linda")).expect("register");
        let resolved = context.get::<String>().expect("resolve");
        let named = context
            .get_named::<String>(std::any::type_name::<String>())
            .expect("resolve registered type name");
        assert!(Arc::ptr_eq(&registered, &resolved));
        assert!(Arc::ptr_eq(&registered, &named));
        assert_eq!(resolved.as_str(), "linda");
    }

    #[test]
    fn rejects_duplicate_types_and_freezes_after_start() {
        let context = ApplicationContext::default();
        context.register(4_u32).expect("first registration");
        assert!(matches!(
            context.register(5_u32),
            Err(ContextError::DuplicateType { .. })
        ));
        context.start().expect("start");
        assert!(matches!(
            context.register(true),
            Err(ContextError::ContextFrozen)
        ));
    }

    #[test]
    fn resolves_named_beans_and_reports_missing_names_or_wrong_types() {
        let context = ApplicationContext::default();
        context
            .register_named("primary-port", 8080_u16)
            .expect("register named bean");

        let port = context
            .get_named::<u16>("primary-port")
            .expect("resolve named bean");
        assert_eq!(*port, 8080);
        assert!(matches!(
            context.get_named::<String>("primary-port"),
            Err(ContextError::BeanTypeMismatch { name, expected_type })
                if name == "primary-port" && expected_type == std::any::type_name::<String>()
        ));
        assert!(matches!(
            context.get_named::<u16>("missing"),
            Err(ContextError::NamedBeanNotFound { name }) if name == "missing"
        ));
    }

    #[test]
    fn optional_named_lookup_resolves_matches_and_returns_none_for_missing_or_wrong_types() {
        let context = ApplicationContext::default();
        context
            .register_named("named-label", String::from("Linda"))
            .expect("register named bean");

        assert_eq!(
            context
                .get_optional_named::<String>("named-label")
                .expect("named bean")
                .as_str(),
            "Linda"
        );
        assert!(context.get_optional_named::<String>("missing").is_none());
        assert!(context.get_optional_named::<u32>("named-label").is_none());
    }

    #[test]
    fn resolves_multiple_named_beans_of_the_same_type_and_reports_ambiguity() {
        let context = ApplicationContext::default();
        context
            .register_named("secondary", 2_u32)
            .expect("register secondary bean");
        context
            .register_named("primary", 1_u32)
            .expect("register primary bean");

        let named = context.get_all_named::<u32>();
        assert_eq!(
            named
                .iter()
                .map(|(name, bean)| (name.as_str(), **bean))
                .collect::<Vec<_>>(),
            vec![("primary", 1_u32), ("secondary", 2_u32)]
        );
        assert!(matches!(
            context.get::<u32>(),
            Err(ContextError::AmbiguousBean { type_name, names })
                if type_name == std::any::type_name::<u32>()
                    && names == vec!["primary".to_owned(), "secondary".to_owned()]
        ));
        assert!(context.get_optional::<u32>().is_none());
    }

    #[test]
    fn resolves_all_type_registrations_in_stable_name_order() {
        let context = ApplicationContext::default();
        context
            .register_named("secondary", 2_u32)
            .expect("register secondary bean");
        context
            .register_named("primary", 1_u32)
            .expect("register primary bean");

        let all = context.get_all::<u32>();

        assert_eq!(
            all.iter().map(|bean| **bean).collect::<Vec<_>>(),
            vec![1_u32, 2_u32]
        );
    }

    #[test]
    fn type_registered_bean_remains_default_beside_named_alternatives() {
        let context = ApplicationContext::default();
        let primary = context.register(8080_u16).expect("register type default");
        context
            .register_named("admin-port", 9090_u16)
            .expect("register named alternative");

        assert!(Arc::ptr_eq(
            &context.get::<u16>().expect("type default"),
            &primary
        ));
        assert_eq!(
            *context
                .get_named::<u16>("admin-port")
                .expect("named alternative"),
            9090
        );
        assert_eq!(context.get_all_named::<u16>().len(), 2);
        let all = context.get_all::<u16>();
        assert_eq!(all.len(), 2);
        assert!(all.iter().any(|bean| **bean == 8080));
        assert!(all.iter().any(|bean| **bean == 9090));
    }

    #[test]
    fn validates_named_dependencies_before_starting() {
        let context = ApplicationContext::default();
        context
            .register_with_dependencies("service", String::from("ok"), ["repository"])
            .expect("service registration");
        assert!(matches!(
            context.start(),
            Err(ContextError::MissingDependency { .. })
        ));
    }

    #[test]
    fn start_publishes_application_started_with_the_active_profiles() {
        let environment = EnvironmentBuilder::new().profile("dev").build();
        let context = ApplicationContext::new(environment);
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let _subscription = {
            let seen = Arc::clone(&seen);
            context.on_event::<ApplicationStarted>(move |event| {
                seen.lock()
                    .expect("seen lock")
                    .extend(event.profiles.clone());
            })
        };

        context.start().expect("start");
        context.start().expect("start is idempotent");

        assert_eq!(*seen.lock().expect("seen lock"), vec!["dev".to_owned()]);
        assert_eq!(
            context
                .event_bus()
                .publication_count::<ApplicationStarted>(),
            1
        );
    }

    #[test]
    fn close_publishes_application_closed_once_and_clears_listeners() {
        let context = ApplicationContext::default();
        let closed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let _subscription = {
            let closed = Arc::clone(&closed);
            context.on_event::<ApplicationClosed>(move |_| {
                closed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            })
        };

        context.start().expect("start");
        context.close();
        context.close();

        assert_eq!(closed.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(context.event_bus().listener_count::<ApplicationClosed>(), 0);
        // The counter survives the bus cleanup so introspection still reports it.
        assert_eq!(
            context.event_bus().publication_count::<ApplicationClosed>(),
            1
        );
    }

    #[test]
    fn registers_profile_gated_beans_only_for_matching_profiles() {
        let environment = EnvironmentBuilder::new().profile("dev").build();
        let context = ApplicationContext::new(environment);

        let dev = context
            .register_if_profile(&["dev"], String::from("dev-seeder"))
            .expect("dev registration");
        assert_eq!(dev.as_deref(), Some(&String::from("dev-seeder")));

        let production = context
            .register_named_if_profile::<u8>("prod_metrics", &["prod", "!dev"], 1, Vec::new())
            .expect("skipped registration is not an error");
        assert!(production.is_none());
        assert!(!context.contains::<u8>());
        assert_eq!(context.definitions().len(), 1);

        // A skipped registration succeeds even after the context is frozen.
        context.start().expect("start with a registered bean");
        let after_start = context
            .register_named_if_profile::<u16>("late", &["prod"], 2, Vec::new())
            .expect("profile check happens before the phase check");
        assert!(after_start.is_none());
        assert!(matches!(
            context.register_named_if_profile::<u16>("late", &["dev"], 3, Vec::new()),
            Err(ContextError::ContextFrozen)
        ));
    }

    #[test]
    fn profile_gated_named_arcs_report_the_registered_name() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().profile("test").build());
        let registered = context
            .register_named_arc_if_profile(
                "seeder",
                &["test"],
                Arc::new(String::from("seed")),
                Vec::new(),
            )
            .expect("registration");
        assert!(registered.is_some());

        let skipped = context
            .register_named_arc_if_profile("other", &[], Arc::new(0_u8), Vec::new())
            .expect("an empty profile list registers");
        assert!(skipped.is_some(), "an empty list places no restriction");
        assert!(context.matches_profiles(&["test", "!prod"]));
        assert!(!context.matches_profiles(&["prod"]));
    }

    #[test]
    fn refuses_to_start_jobs_without_a_runtime_and_stays_configurable() {
        let context = ApplicationContext::default();
        context
            .scheduler()
            .schedule(
                "report",
                crate::JobTiming::FixedRate(std::time::Duration::from_millis(10)),
                || async { Ok(()) },
            )
            .expect("register job");

        assert!(matches!(
            context.start(),
            Err(ContextError::Scheduling(crate::ScheduleError::NoRuntime))
        ));
        assert_eq!(context.phase(), ContextPhase::Configuring);
        assert!(!context.scheduler().is_running());
    }

    #[test]
    fn profile_gated_registrations_are_recorded_on_the_report() {
        let environment = EnvironmentBuilder::new().profile("dev").build();
        let context = ApplicationContext::new(environment);

        // A match and a skip, one named and one by type.
        let registered = context
            .register_named_if_profile("demo_dataset", &["dev", "!prod"], 1_u8, Vec::new())
            .expect("named profile gate");
        assert!(registered.is_some());
        let skipped = context
            .register_if_profile(&["prod"], String::from("production only"))
            .expect("type profile gate");
        assert!(skipped.is_none());

        let entries = context.conditions().entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "demo_dataset");
        assert!(entries[0].matched);
        assert_eq!(entries[0].condition, "profile any([\"dev\", \"!prod\"])");
        assert_eq!(entries[0].message, "active profiles are [dev]");
        assert_eq!(entries[1].name, "alloc::string::String");
        assert!(!entries[1].matched);
        assert_eq!(entries[1].condition, "profile any([\"prod\"])");
    }

    #[tokio::test]
    async fn starts_jobs_with_the_context_and_stops_them_on_close() {
        let context = ApplicationContext::default();
        context
            .scheduler()
            .schedule(
                "report",
                crate::JobTiming::FixedRate(std::time::Duration::from_millis(10)),
                || async { Ok(()) },
            )
            .expect("register job");

        context.start().expect("start");
        assert!(context.scheduler().is_running());
        tokio::time::sleep(std::time::Duration::from_millis(35)).await;
        assert!(context.scheduler().descriptions()[0].executions >= 1);

        context.close();
        assert!(!context.scheduler().is_running());
        assert_eq!(
            context.scheduler().descriptions()[0].state,
            crate::JobState::Stopped
        );
    }

    #[tokio::test]
    async fn start_applies_the_job_overrides_from_configuration() {
        let environment = EnvironmentBuilder::new()
            .property("scheduling.jobs.report.fixed-rate", "45s")
            .property("scheduling.jobs.report.timeout", "20s")
            .property("scheduling.jobs.ghost.fixed-rate", "5s")
            .build();
        let context = ApplicationContext::new(environment);
        context
            .scheduler()
            .schedule(
                "report",
                crate::JobTiming::FixedRate(std::time::Duration::from_millis(10)),
                || async { Ok(()) },
            )
            .expect("register job");

        context.start().expect("start");

        // The cadence in force is the one configuration wrote, and the job knows
        // it was reprogrammed rather than registered that way.
        let description = context
            .scheduler()
            .description_of("report")
            .expect("the job");
        assert_eq!(
            description.timing,
            crate::JobTiming::FixedRate(std::time::Duration::from_secs(45))
        );
        assert_eq!(
            description.timeout,
            Some(std::time::Duration::from_secs(20))
        );
        assert!(description.overridden);
        // The override was applied before the job was spawned: a fixed rate runs
        // its first cycle immediately, but the 10 ms cadence it was registered
        // with never fires a second time, so 30 ms is not enough for another.
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        assert_eq!(
            context
                .scheduler()
                .description_of("report")
                .unwrap()
                .executions,
            1
        );

        // Calling it again reports the same table, including the name no job has.
        let reports = context.apply_schedules().expect("overrides");
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].summary(), "ghost -> not registered");
        assert_eq!(
            reports[1].summary(),
            "report -> fixedRate every 45s (timeout 20s)"
        );

        // A malformed table is an error, not a silent no-op.
        let broken = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("scheduling.jobs.report.fixed-rate", "5w")
                .build(),
        );
        match broken.apply_schedules() {
            Err(crate::ScheduleError::InvalidConfiguration { key, .. }) => {
                assert_eq!(key, "scheduling.jobs.report.fixed-rate");
            }
            other => panic!("unexpected result: {other:?}"),
        }

        context.close();
    }

    #[tokio::test]
    async fn disabling_scheduling_keeps_jobs_registered_but_not_running() {
        let environment = EnvironmentBuilder::new()
            .property("scheduling.enabled", "false")
            .build();
        let context = ApplicationContext::new(environment);
        context
            .scheduler()
            .schedule(
                "report",
                crate::JobTiming::FixedRate(std::time::Duration::from_millis(10)),
                || async { Ok(()) },
            )
            .expect("register job");

        context.start().expect("start");

        // `enabled = false` is not an error: the job is registered and visible,
        // it just never runs.
        assert!(!context.scheduler().is_running());
        assert_eq!(
            context.scheduler().descriptions()[0].state,
            crate::JobState::Scheduled
        );
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        assert_eq!(context.scheduler().descriptions()[0].executions, 0);

        let report = context.shutdown().await;
        assert!(report.is_clean(), "nothing was in flight");
        assert_eq!(report.drained, 0);
        assert_eq!(context.phase(), ContextPhase::Stopped);
    }

    #[tokio::test]
    async fn shutdown_drains_jobs_within_the_configured_timeout() {
        let environment = EnvironmentBuilder::new()
            .property("scheduling.drain-timeout", "1s")
            .build();
        let context = ApplicationContext::new(environment);
        let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let finished = Arc::clone(&finished);
            context
                .scheduler()
                .schedule(
                    "slow",
                    crate::JobTiming::FixedRate(std::time::Duration::from_secs(30)),
                    move || {
                        let finished = Arc::clone(&finished);
                        async move {
                            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                            finished.store(true, std::sync::atomic::Ordering::SeqCst);
                            Ok(())
                        }
                    },
                )
                .expect("register job");
        }

        context.start().expect("start");
        assert_eq!(
            context.scheduler().drain_timeout(),
            std::time::Duration::from_secs(1)
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let report = context.shutdown().await;

        assert!(
            report.is_clean(),
            "the run finished inside the grace period"
        );
        assert_eq!(
            report,
            crate::ShutdownReport {
                drained: 1,
                aborted: 0
            }
        );
        assert!(finished.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(context.phase(), ContextPhase::Stopped);
        assert_eq!(
            context.scheduler().descriptions()[0].state,
            crate::JobState::Stopped
        );
    }

    #[test]
    fn invalid_scheduling_properties_fail_the_startup() {
        let environment = EnvironmentBuilder::new()
            .property("scheduling.drain-timeout", "5w")
            .build();
        let context = ApplicationContext::new(environment);

        assert!(matches!(
            context.start(),
            Err(ContextError::Scheduling(
                crate::ScheduleError::InvalidConfiguration { key, .. }
            )) if key == "scheduling.drain-timeout"
        ));
        assert_eq!(context.phase(), ContextPhase::Configuring);
    }

    #[test]
    fn publishes_typed_events_through_the_context_bus() {
        #[derive(Debug, PartialEq, Eq)]
        struct PetRenamed {
            name: String,
        }

        let context = ApplicationContext::default();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let subscription = {
            let seen = Arc::clone(&seen);
            context.on_event::<PetRenamed>(move |event| {
                seen.lock().expect("seen lock").push(event.name.clone());
            })
        };
        assert_eq!(context.event_bus().listener_count::<PetRenamed>(), 1);

        let invoked = context.publish_event(PetRenamed {
            name: "Aurora".to_owned(),
        });
        drop(subscription);
        let ignored = context.publish_event(PetRenamed {
            name: "Bruno".to_owned(),
        });

        assert_eq!(invoked, 1);
        assert_eq!(ignored, 0);
        assert_eq!(*seen.lock().expect("seen lock"), vec!["Aurora".to_owned()]);
    }

    #[test]
    fn stops_idempotently_and_rejects_registration() {
        let context = ApplicationContext::default();
        context.close();
        context.close();
        assert_eq!(context.phase(), ContextPhase::Stopped);
        assert!(matches!(
            context.register(()),
            Err(ContextError::ContextStopped)
        ));
    }

    /// Interval used by the watch tests: short enough to run several ticks.
    const WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);

    /// Creates a unique temporary directory, without a dev-dependency on
    /// `tempfile`, following the tests of the refresh engine.
    fn temporary_directory(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static DIRECTORY_COUNTER: AtomicU32 = AtomicU32::new(0);
        let counter = DIRECTORY_COUNTER.fetch_add(1, Ordering::SeqCst);
        let directory = std::env::temp_dir().join(format!(
            "linda-context-{label}-{}-{counter}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("create temporary directory");
        directory
    }

    fn write_config(directory: &std::path::Path, contents: &str) {
        std::fs::write(directory.join("application.toml"), contents)
            .expect("write configuration file");
    }

    #[test]
    fn watch_configuration_registers_the_job_it_was_asked_for() {
        let directory = temporary_directory("watch");
        write_config(
            &directory,
            "configuration.refresh-interval = \"2s\"\nserver.port = 8000\n",
        );
        let environment = Environment::from_directory(&directory, ["dev"]).expect("load");
        let context = ApplicationContext::new(environment);
        let sources = ConfigurationSources::new(directory.clone()).with_profiles(["dev"]);

        let timing = context
            .watch_configuration(sources)
            .expect("register the watch");

        let expected = JobTiming::FixedDelay(std::time::Duration::from_secs(2));
        assert_eq!(timing, Some(expected.clone()));
        let descriptions = context.scheduler().descriptions();
        assert_eq!(descriptions.len(), 1);
        assert_eq!(descriptions[0].name, CONFIGURATION_WATCH_JOB);
        assert_eq!(descriptions[0].timing, expected);
        // Registered, not started: the context starts it like any other job.
        assert_eq!(descriptions[0].state, crate::JobState::Scheduled);
    }

    #[test]
    fn watch_configuration_is_off_without_an_interval() {
        let context = ApplicationContext::default();

        assert_eq!(
            context
                .watch_configuration(ConfigurationSources::new("."))
                .expect("no interval is not an error"),
            None
        );
        assert!(context.scheduler().descriptions().is_empty());
    }

    #[test]
    fn watch_configuration_rejects_an_unusable_interval() {
        let environment = EnvironmentBuilder::new()
            .property("configuration.refresh-interval", "soon")
            .build();
        let context = ApplicationContext::new(environment);

        let error = context
            .watch_configuration(ConfigurationSources::new("."))
            .expect_err("reject `soon`");

        assert!(matches!(error, ContextError::RefreshConfiguration(_)));
    }

    #[tokio::test]
    async fn the_watch_reloads_an_edited_file_by_itself() {
        let directory = temporary_directory("reload");
        write_config(
            &directory,
            "configuration.refresh-interval = \"20ms\"\nserver.port = 8000\n",
        );
        let environment = Environment::from_directory(&directory, ["dev"]).expect("load");
        let context = ApplicationContext::new(environment);
        let sources = ConfigurationSources::new(directory.clone()).with_profiles(["dev"]);
        assert_eq!(
            context
                .watch_configuration(sources)
                .expect("register the watch"),
            Some(JobTiming::FixedDelay(WATCH_INTERVAL))
        );

        // A standard mutex on purpose: the listener only needs a counter and the
        // `expect` on a poisoned lock keeps the assertion readable.
        let reloads = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = Arc::clone(&reloads);
        let subscription = context.on_event::<crate::EnvironmentChangeEvent>(move |event| {
            seen.lock()
                .expect("seen lock")
                .extend(event.report().changed_keys().into_iter().map(str::to_owned));
        });

        context.start().expect("start");
        // Same byte length as the previous value, so only the checksum notices.
        write_config(
            &directory,
            "configuration.refresh-interval = \"20ms\"\nserver.port = 9000\n",
        );
        tokio::time::sleep(WATCH_INTERVAL * 8).await;

        assert_eq!(context.environment().get("server.port"), Some("9000"));
        assert_eq!(
            *reloads.lock().expect("seen lock"),
            vec!["server.port".to_owned()]
        );
        let descriptions = context.scheduler().descriptions();
        assert!(descriptions
            .iter()
            .any(|job| job.name == CONFIGURATION_WATCH_JOB && job.executions >= 1));

        context.close();
        drop(subscription);
    }
}
