use crate::{DependencyError, DependencyGraph, Environment};
use parking_lot::RwLock;
use std::any::{type_name, Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use thiserror::Error;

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

#[derive(Default)]
struct Registry {
    beans: HashMap<TypeId, Arc<dyn Any + Send + Sync>>,
    named_beans: HashMap<String, Arc<dyn Any + Send + Sync>>,
    definitions: BTreeMap<String, BeanDefinition>,
    graph: DependencyGraph,
    phase: Option<ContextPhase>,
}

struct ContextInner {
    environment: Environment,
    registry: RwLock<Registry>,
}

/// A cloneable application context containing one singleton per concrete type.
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
                environment,
                registry: RwLock::new(registry),
            }),
        }
    }

    /// Returns the environment shared by this context.
    pub fn environment(&self) -> &Environment {
        &self.inner.environment
    }

    /// Returns the current lifecycle phase.
    pub fn phase(&self) -> ContextPhase {
        self.inner
            .registry
            .read()
            .phase
            .unwrap_or(ContextPhase::Stopped)
    }

    /// Registers a value as a singleton named after its Rust type.
    pub fn register<T>(&self, value: T) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.register_arc(Arc::new(value))
    }

    /// Registers an existing `Arc` as a singleton named after its Rust type.
    pub fn register_arc<T>(&self, value: Arc<T>) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let name = type_name::<T>().to_owned();
        self.register_named_arc(name, value, Vec::new())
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
    pub fn register_named_arc<T>(
        &self,
        name: impl Into<String>,
        value: Arc<T>,
        dependencies: Vec<String>,
    ) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let name = name.into();
        let type_id = TypeId::of::<T>();
        let mut registry = self.inner.registry.write();
        match registry.phase.unwrap_or(ContextPhase::Stopped) {
            ContextPhase::Configuring => {}
            ContextPhase::Running => return Err(ContextError::ContextFrozen),
            ContextPhase::Stopped => return Err(ContextError::ContextStopped),
        }
        if registry.beans.contains_key(&type_id) {
            return Err(ContextError::DuplicateType {
                type_name: type_name::<T>(),
            });
        }
        if registry.definitions.contains_key(&name) {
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
        registry.named_beans.insert(name, value.clone());
        registry.beans.insert(type_id, value.clone());
        Ok(value)
    }

    /// Resolves a singleton by concrete type.
    pub fn get<T>(&self) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        self.get_optional::<T>().ok_or(ContextError::BeanNotFound {
            type_name: type_name::<T>(),
        })
    }

    /// Resolves a singleton, returning `None` when it has not been registered.
    pub fn get_optional<T>(&self) -> Option<Arc<T>>
    where
        T: Any + Send + Sync,
    {
        let value = self
            .inner
            .registry
            .read()
            .beans
            .get(&TypeId::of::<T>())?
            .clone();
        value.downcast::<T>().ok()
    }

    /// Resolves a singleton by its explicit registration name and concrete type.
    pub fn get_named<T>(&self, name: &str) -> Result<Arc<T>, ContextError>
    where
        T: Any + Send + Sync,
    {
        let value = self
            .inner
            .registry
            .read()
            .named_beans
            .get(name)
            .cloned()
            .ok_or_else(|| ContextError::NamedBeanNotFound {
                name: name.to_owned(),
            })?;
        value
            .downcast::<T>()
            .map_err(|_| ContextError::BeanTypeMismatch {
                name: name.to_owned(),
                expected_type: type_name::<T>(),
            })
    }

    /// Returns whether a bean of the given concrete type is registered.
    pub fn contains<T>(&self) -> bool
    where
        T: Any + Send + Sync,
    {
        self.inner
            .registry
            .read()
            .beans
            .contains_key(&TypeId::of::<T>())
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

    /// Validates dependencies and cycles, then freezes bean registration.
    ///
    /// The returned order lists dependencies before the beans that depend on
    /// them. Calling `start()` on an already running context is idempotent.
    pub fn start(&self) -> Result<Vec<String>, ContextError> {
        let mut registry = self.inner.registry.write();
        match registry.phase.unwrap_or(ContextPhase::Stopped) {
            ContextPhase::Running => return registry.graph.topological_order().map_err(Into::into),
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
        let order = registry.graph.topological_order()?;
        registry.phase = Some(ContextPhase::Running);
        Ok(order)
    }

    /// Stops the context. This operation is idempotent.
    pub fn close(&self) {
        self.inner.registry.write().phase = Some(ContextPhase::Stopped);
    }
}

/// Errors raised while configuring or resolving an application context.
#[derive(Debug, Error, PartialEq, Eq)]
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
    #[error("bean registration is frozen because the context has started")]
    ContextFrozen,
    #[error("the application context has stopped")]
    ContextStopped,
    #[error("bean `{bean}` depends on unregistered bean `{dependency}`")]
    MissingDependency { bean: String, dependency: String },
    #[error(transparent)]
    Dependency(#[from] DependencyError),
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
