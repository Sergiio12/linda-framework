use async_trait::async_trait;
use parking_lot::RwLock;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use thiserror::Error;

/// Aggregate service health state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HealthStatus {
    Up,
    Down,
}

/// Asynchronous health indicator contract.
#[async_trait]
pub trait HealthCheck: Send + Sync + 'static {
    /// Stable component identifier used in actuator output.
    fn name(&self) -> &'static str;

    /// Returns `Ok(())` when healthy and a diagnostic message otherwise.
    ///
    /// `HealthRegistry::report` retains failure details. The HTTP actuator hides
    /// them by default; keep diagnostic messages non-sensitive regardless.
    async fn check(&self) -> Result<(), String>;
}

/// Per-component health details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComponentHealth {
    pub status: HealthStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

/// Complete health response for `/actuator/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HealthReport {
    pub status: HealthStatus,
    pub components: BTreeMap<String, ComponentHealth>,
}

/// Concurrent registry of named health indicators.
#[derive(Clone, Default)]
pub struct HealthRegistry {
    checks: Arc<RwLock<BTreeMap<String, Arc<dyn HealthCheck>>>>,
}

impl HealthRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a health indicator. Names must be unique.
    pub fn register<C>(&self, check: C) -> Result<(), HealthError>
    where
        C: HealthCheck,
    {
        self.register_arc(Arc::new(check))
    }

    /// Registers a shared health indicator. Names must be unique.
    pub fn register_arc(&self, check: Arc<dyn HealthCheck>) -> Result<(), HealthError> {
        let name = check.name().to_owned();
        let mut checks = self.checks.write();
        if checks.contains_key(&name) {
            return Err(HealthError::DuplicateIndicator(name));
        }
        checks.insert(name, check);
        Ok(())
    }

    /// Runs all indicators and builds a deterministic health report.
    pub async fn report(&self) -> HealthReport {
        let checks: Vec<(String, Arc<dyn HealthCheck>)> = self
            .checks
            .read()
            .iter()
            .map(|(name, check)| (name.clone(), Arc::clone(check)))
            .collect();
        let mut components = BTreeMap::new();
        let mut healthy = true;
        for (name, check) in checks {
            let component = match check.check().await {
                Ok(()) => ComponentHealth {
                    status: HealthStatus::Up,
                    details: None,
                },
                Err(details) => {
                    healthy = false;
                    ComponentHealth {
                        status: HealthStatus::Down,
                        details: Some(details),
                    }
                }
            };
            components.insert(name, component);
        }
        HealthReport {
            status: if healthy {
                HealthStatus::Up
            } else {
                HealthStatus::Down
            },
            components,
        }
    }
}

/// Registry-level health configuration errors.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum HealthError {
    #[error("health indicator `{0}` is already registered")]
    DuplicateIndicator(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;

    struct StaticCheck {
        name: &'static str,
        result: Result<(), &'static str>,
    }

    #[async_trait]
    impl HealthCheck for StaticCheck {
        fn name(&self) -> &'static str {
            self.name
        }

        async fn check(&self) -> Result<(), String> {
            self.result.map_err(str::to_owned)
        }
    }

    #[tokio::test]
    async fn reports_up_and_down_components() {
        let registry = HealthRegistry::new();
        registry
            .register(StaticCheck {
                name: "database",
                result: Ok(()),
            })
            .expect("register healthy indicator");
        registry
            .register(StaticCheck {
                name: "cache",
                result: Err("offline"),
            })
            .expect("register unhealthy indicator");
        let report = registry.report().await;
        assert_eq!(report.status, HealthStatus::Down);
        assert_eq!(report.components["database"].status, HealthStatus::Up);
        assert_eq!(
            report.components["cache"].details.as_deref(),
            Some("offline")
        );
    }
}
