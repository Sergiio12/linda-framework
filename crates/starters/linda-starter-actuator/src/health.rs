use async_trait::async_trait;
use linda_core::health::HealthGroup;
use parking_lot::RwLock;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::task::JoinSet;

const DEFAULT_HEALTH_CHECK_TIMEOUT: Duration = Duration::from_secs(5);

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
#[derive(Clone)]
pub struct HealthRegistry {
    checks: Arc<RwLock<BTreeMap<String, Arc<dyn HealthCheck>>>>,
    timeout: Duration,
}

impl Default for HealthRegistry {
    fn default() -> Self {
        Self {
            checks: Arc::default(),
            timeout: DEFAULT_HEALTH_CHECK_TIMEOUT,
        }
    }
}

impl HealthRegistry {
    /// Creates an empty registry with a five-second timeout for each indicator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the maximum duration allowed for each health indicator.
    ///
    /// The default is five seconds. An indicator that exceeds its timeout is
    /// reported as unhealthy with a generic timeout detail.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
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

    /// Runs all indicators concurrently and builds a deterministic health report.
    pub async fn report(&self) -> HealthReport {
        let checks: Vec<(String, Arc<dyn HealthCheck>)> = self
            .checks
            .read()
            .iter()
            .map(|(name, check)| (name.clone(), Arc::clone(check)))
            .collect();
        let timeout = self.timeout;
        let mut tasks = JoinSet::new();
        let mut task_names = HashMap::new();
        for (name, check) in checks {
            let task_name = name.clone();
            let task = tasks.spawn(async move {
                let result = match tokio::time::timeout(timeout, check.check()).await {
                    Ok(result) => result,
                    Err(_) => Err(String::from("health check timed out")),
                };
                (task_name, result)
            });
            task_names.insert(task.id(), name);
        }

        let mut components = BTreeMap::new();
        let mut healthy = true;
        while let Some(result) = tasks.join_next_with_id().await {
            let (name, check_result) = match result {
                Ok((task_id, (name, check_result))) => {
                    task_names.remove(&task_id);
                    (name, check_result)
                }
                Err(error) => {
                    let task_id = error.id();
                    let name = task_names
                        .remove(&task_id)
                        .unwrap_or_else(|| format!("health-check-task-{task_id:?}"));
                    components.insert(
                        name,
                        ComponentHealth {
                            status: HealthStatus::Down,
                            details: Some("health check task failed".to_owned()),
                        },
                    );
                    healthy = false;
                    continue;
                }
            };
            let component = match check_result {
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

/// Narrows a report to the indicators one health group reports.
///
/// The status is decided by the group's own components, not by the aggregate: a
/// group that reports nothing — `liveness` — is `UP` while the process answers,
/// which is exactly the difference between a probe that restarts a container and
/// one that takes it out of the load balancer. A component the group names but the
/// registry does not have is simply absent; the registry a deployment runs with is
/// not known when its configuration is written.
pub fn group_report(group: &HealthGroup, report: &HealthReport) -> HealthReport {
    let components = report
        .components
        .iter()
        .filter(|(name, _)| group.selects(name.as_str()))
        .map(|(name, component)| (name.clone(), component.clone()))
        .collect::<BTreeMap<String, ComponentHealth>>();
    let status = if components
        .values()
        .any(|component| component.status == HealthStatus::Down)
    {
        HealthStatus::Down
    } else {
        HealthStatus::Up
    };
    HealthReport { status, components }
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

    struct CoordinatedCheck {
        name: &'static str,
        barrier: Arc<tokio::sync::Barrier>,
    }

    #[async_trait]
    impl HealthCheck for CoordinatedCheck {
        fn name(&self) -> &'static str {
            self.name
        }

        async fn check(&self) -> Result<(), String> {
            let _ = self.barrier.wait().await;
            Ok(())
        }
    }

    struct HangingCheck;

    #[async_trait]
    impl HealthCheck for HangingCheck {
        fn name(&self) -> &'static str {
            "hanging"
        }

        async fn check(&self) -> Result<(), String> {
            std::future::pending().await
        }
    }

    #[tokio::test]
    async fn times_out_hanging_health_indicators() {
        let registry = HealthRegistry::new().with_timeout(std::time::Duration::from_millis(20));
        registry
            .register(HangingCheck)
            .expect("register hanging health check");

        let report = tokio::time::timeout(Duration::from_secs(1), registry.report())
            .await
            .expect("health check timeout should bound the report");

        assert_eq!(report.status, HealthStatus::Down);
        assert_eq!(
            report.components["hanging"].details.as_deref(),
            Some("health check timed out")
        );
    }

    #[tokio::test]
    async fn runs_health_indicators_concurrently() {
        let registry = HealthRegistry::new();
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        registry
            .register(CoordinatedCheck {
                name: "database",
                barrier: Arc::clone(&barrier),
            })
            .expect("register database health check");
        registry
            .register(CoordinatedCheck {
                name: "cache",
                barrier,
            })
            .expect("register cache health check");

        let report = tokio::time::timeout(std::time::Duration::from_secs(2), registry.report())
            .await
            .expect("health indicators should run concurrently");

        assert_eq!(report.status, HealthStatus::Up);
        assert_eq!(report.components.len(), 2);
    }

    struct PanickingCheck;

    #[async_trait]
    impl HealthCheck for PanickingCheck {
        fn name(&self) -> &'static str {
            "panicking"
        }

        async fn check(&self) -> Result<(), String> {
            panic!("sensitive panic payload")
        }
    }

    #[tokio::test]
    async fn turns_panicking_indicators_into_a_safe_down_report() {
        let registry = HealthRegistry::new();
        registry
            .register(PanickingCheck)
            .expect("register panicking health check");

        let report = registry.report().await;

        assert_eq!(report.status, HealthStatus::Down);
        assert_eq!(
            report.components["panicking"].details.as_deref(),
            Some("health check task failed")
        );
    }

    #[test]
    fn a_group_report_holds_only_what_the_group_selects() {
        let report = HealthReport {
            status: HealthStatus::Down,
            components: [
                (
                    "sqlite".to_owned(),
                    ComponentHealth {
                        status: HealthStatus::Up,
                        details: None,
                    },
                ),
                (
                    "cache".to_owned(),
                    ComponentHealth {
                        status: HealthStatus::Down,
                        details: Some("offline".to_owned()),
                    },
                ),
            ]
            .into_iter()
            .collect(),
        };

        // Everything, which is what `readiness` reports.
        let readiness = group_report(&HealthGroup::new("readiness").with_everything(), &report);
        assert_eq!(readiness.status, HealthStatus::Down);
        assert_eq!(readiness.components.len(), 2);

        // Nothing, which is `liveness`: up while the process answers, whatever a
        // dependency is doing.
        let liveness = group_report(&HealthGroup::new("liveness"), &report);
        assert_eq!(liveness.status, HealthStatus::Up);
        assert!(liveness.components.is_empty());

        // One dependency, which is what a probe of its own asks for: the group is
        // up because the component it reports is up, and the details travel with it
        // for whoever asked.
        let database = group_report(
            &HealthGroup::new("database").with_include("sqlite"),
            &report,
        );
        assert_eq!(database.status, HealthStatus::Up);
        assert_eq!(database.components.len(), 1);
        assert!(database.components.contains_key("sqlite"));

        // A dependency that is down decides the group, and a name nobody
        // registered is simply not there.
        let cache = group_report(&HealthGroup::new("cache").with_include("cache"), &report);
        assert_eq!(cache.status, HealthStatus::Down);
        assert_eq!(
            cache.components["cache"].details.as_deref(),
            Some("offline")
        );
        let ghost = group_report(&HealthGroup::new("ghost").with_include("ghost"), &report);
        assert_eq!(ghost.status, HealthStatus::Up);
        assert!(ghost.components.is_empty());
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
