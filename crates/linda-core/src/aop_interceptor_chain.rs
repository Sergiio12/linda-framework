//! Zero-Reflection Typed Around-Advice Interceptor Chain & Phased Parallel IoC Startup Planner.
//!
//! Surpasses Java Spring AOP (`ProxyFactory` / CGLIB / ByteBuddy dynamic proxies) and
//! Spring `SmartLifecycle` single-threaded initialization:
//! - **Zero runtime reflection or bytecode generation**: stack-indexed [`NextCursor`] executes
//!   ordered [`AroundInterceptor`]s without 60-frame reflective call stacks or self-invocation traps.
//! - **Phased Parallel Topological Waves**: computes Kahn dependency waves grouped by
//!   `(phase, depth)` so independent beans start concurrently and stop in exact reverse order.

use crate::architecture::DomainError;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Trace record captured for each interceptor hop in [`TypedAroundChain`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterceptorTraceEntry {
    pub advice_name: String,
    pub order: i32,
    pub short_circuited: bool,
    pub succeeded: bool,
}

/// Narrow Single-Responsibility port for deterministic Around Advice (replaces Spring `@Around`).
pub trait AroundInterceptor<Req, Res>: Send + Sync {
    /// Stable human-readable name used for deterministic tie-breaking and telemetry.
    fn advice_name(&self) -> &str;

    /// Precedence order: lower values wrap outermost (matching Spring `@Order`).
    fn order(&self) -> i32 {
        0
    }

    /// Wraps downstream execution via `cursor.proceed(request)`.
    fn intercept(&self, request: Req, cursor: NextCursor<'_, Req, Res>)
        -> Result<Res, DomainError>;
}

/// Stack-allocated cursor advancing through sorted interceptors into the target handler.
pub struct NextCursor<'a, Req, Res> {
    interceptors: &'a [Arc<dyn AroundInterceptor<Req, Res>>],
    index: usize,
    target: &'a dyn Fn(Req) -> Result<Res, DomainError>,
    trace: &'a Mutex<Vec<InterceptorTraceEntry>>,
    proceeded_flag: Option<&'a AtomicBool>,
}

impl<'a, Req, Res> NextCursor<'a, Req, Res> {
    /// Invokes the next interceptor in precedence order, or the target closure at the tail.
    pub fn proceed(self, request: Req) -> Result<Res, DomainError> {
        if let Some(flag) = self.proceeded_flag {
            flag.store(true, Ordering::Relaxed);
        }
        dispatch_interceptor_at(
            self.interceptors,
            self.index,
            request,
            self.target,
            self.trace,
        )
    }
}

fn dispatch_interceptor_at<Req, Res>(
    interceptors: &[Arc<dyn AroundInterceptor<Req, Res>>],
    index: usize,
    request: Req,
    target: &dyn Fn(Req) -> Result<Res, DomainError>,
    trace: &Mutex<Vec<InterceptorTraceEntry>>,
) -> Result<Res, DomainError> {
    let Some(advice) = interceptors.get(index) else {
        return target(request);
    };

    let slot_index = reserve_trace_slot(trace, advice.advice_name(), advice.order());
    let proceeded = AtomicBool::new(false);
    let next_cursor = NextCursor {
        interceptors,
        index: index + 1,
        target,
        trace,
        proceeded_flag: Some(&proceeded),
    };

    let outcome = advice.intercept(request, next_cursor);
    finalize_trace_slot(
        trace,
        slot_index,
        !proceeded.load(Ordering::Relaxed),
        outcome.is_ok(),
    );
    outcome
}

fn reserve_trace_slot(
    trace: &Mutex<Vec<InterceptorTraceEntry>>,
    advice_name: &str,
    order: i32,
) -> usize {
    let mut entries = trace.lock().unwrap_or_else(PoisonError::into_inner);
    let slot_index = entries.len();
    entries.push(InterceptorTraceEntry {
        advice_name: advice_name.to_owned(),
        order,
        short_circuited: false,
        succeeded: false,
    });
    slot_index
}

fn finalize_trace_slot(
    trace: &Mutex<Vec<InterceptorTraceEntry>>,
    slot_index: usize,
    short_circuited: bool,
    succeeded: bool,
) {
    let mut entries = trace.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = entries.get_mut(slot_index) {
        entry.short_circuited = short_circuited;
        entry.succeeded = succeeded;
    }
}

/// Immutable, thread-safe Around Advice pipeline for a `(Req, Res)` use case.
pub struct TypedAroundChain<Req, Res> {
    interceptors: Vec<Arc<dyn AroundInterceptor<Req, Res>>>,
}

impl<Req, Res> Default for TypedAroundChain<Req, Res> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Req, Res> TypedAroundChain<Req, Res> {
    pub const fn new() -> Self {
        Self {
            interceptors: Vec::new(),
        }
    }

    /// Registers an interceptor and maintains deterministic `(order, advice_name)` precedence.
    pub fn with_interceptor(mut self, interceptor: Arc<dyn AroundInterceptor<Req, Res>>) -> Self {
        self.interceptors.push(interceptor);
        self.interceptors
            .sort_by(|left, right| match left.order().cmp(&right.order()) {
                std::cmp::Ordering::Equal => left.advice_name().cmp(right.advice_name()),
                non_equal => non_equal,
            });
        self
    }

    pub fn len(&self) -> usize {
        self.interceptors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.interceptors.is_empty()
    }

    /// Executes all registered interceptors around `target` and returns the hop trace.
    pub fn execute_with_trace<F>(
        &self,
        request: Req,
        target: F,
    ) -> (Result<Res, DomainError>, Vec<InterceptorTraceEntry>)
    where
        F: Fn(Req) -> Result<Res, DomainError>,
    {
        let trace = Mutex::new(Vec::with_capacity(self.interceptors.len()));
        let result = dispatch_interceptor_at(&self.interceptors, 0, request, &target, &trace);
        let recorded = trace.into_inner().unwrap_or_else(PoisonError::into_inner);
        (result, recorded)
    }
}

/// Declarative lifecycle specification for a managed component (replaces Spring `SmartLifecycle`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleComponentSpec {
    pub name: String,
    pub phase: i32,
    pub dependencies: Vec<String>,
}

impl LifecycleComponentSpec {
    pub fn new(
        name: impl Into<String>,
        phase: i32,
        dependencies: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self, DomainError> {
        let trimmed = name.into().trim().to_owned();
        if trimmed.is_empty() {
            return Err(DomainError::validation(
                "lifecycle_component_name",
                "component name must not be empty",
            ));
        }
        let mut unique_deps = BTreeSet::new();
        for raw_dep in dependencies {
            let dep = raw_dep.into().trim().to_owned();
            if dep == trimmed {
                return Err(DomainError::validation(
                    "lifecycle_self_dependency",
                    format!("component '{trimmed}' cannot depend on itself"),
                ));
            }
            if !dep.is_empty() {
                unique_deps.insert(dep);
            }
        }
        Ok(Self {
            name: trimmed,
            phase,
            dependencies: unique_deps.into_iter().collect(),
        })
    }
}

/// Parallelizable startup wave where all `parallel_components` have satisfied dependencies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupWave {
    pub wave_index: usize,
    pub phase: i32,
    pub parallel_components: Vec<String>,
}

type DependencyTables = (BTreeMap<String, usize>, BTreeMap<String, Vec<String>>);

/// Computes deterministic parallel startup and reverse graceful-shutdown waves.
#[derive(Debug, Clone, Default)]
pub struct PhasedParallelStartupPlanner {
    specs: BTreeMap<String, LifecycleComponentSpec>,
}

impl PhasedParallelStartupPlanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, spec: LifecycleComponentSpec) -> Result<(), DomainError> {
        if self.specs.contains_key(&spec.name) {
            return Err(DomainError::conflict(
                "duplicate_lifecycle_component",
                format!("component '{}' is already registered", spec.name),
            ));
        }
        self.specs.insert(spec.name.clone(), spec);
        Ok(())
    }

    /// Computes topological Kahn waves grouped by earliest `phase` so independent beans boot concurrently.
    pub fn plan_startup_waves(&self) -> Result<Vec<StartupWave>, DomainError> {
        let (mut indegree, dependents) = self.build_dependency_tables()?;
        let mut ready = collect_zero_indegree_nodes(&indegree);
        let mut waves = Vec::new();
        let mut scheduled_count = 0usize;

        while !ready.is_empty() {
            let current_phase = self.lowest_ready_phase(&ready);
            let wave_members: Vec<String> = ready
                .iter()
                .filter(|name| self.specs[*name].phase == current_phase)
                .cloned()
                .collect();

            for member in &wave_members {
                ready.remove(member);
                release_dependents(member, &dependents, &mut indegree, &mut ready);
            }

            scheduled_count += wave_members.len();
            waves.push(StartupWave {
                wave_index: waves.len(),
                phase: current_phase,
                parallel_components: wave_members,
            });
        }

        if scheduled_count != self.specs.len() {
            return Err(DomainError::conflict(
                "lifecycle_dependency_cycle",
                "circular dependency detected while planning startup waves",
            ));
        }
        Ok(waves)
    }

    /// Reverses startup waves and intra-wave component order for deterministic graceful shutdown.
    pub fn plan_shutdown_waves(startup_waves: &[StartupWave]) -> Vec<StartupWave> {
        startup_waves
            .iter()
            .rev()
            .enumerate()
            .map(|(shutdown_index, wave)| {
                let mut reversed_members = wave.parallel_components.clone();
                reversed_members.reverse();
                StartupWave {
                    wave_index: shutdown_index,
                    phase: wave.phase,
                    parallel_components: reversed_members,
                }
            })
            .collect()
    }

    fn build_dependency_tables(&self) -> Result<DependencyTables, DomainError> {
        let mut indegree: BTreeMap<String, usize> =
            self.specs.keys().map(|name| (name.clone(), 0)).collect();
        let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();

        for spec in self.specs.values() {
            for dependency in &spec.dependencies {
                if !self.specs.contains_key(dependency) {
                    return Err(DomainError::not_found(
                        "missing_lifecycle_dependency",
                        format!(
                            "component '{}' requires unregistered dependency '{dependency}'",
                            spec.name
                        ),
                    ));
                }
                if let Some(count) = indegree.get_mut(&spec.name) {
                    *count += 1;
                }
                dependents
                    .entry(dependency.clone())
                    .or_default()
                    .push(spec.name.clone());
            }
        }
        Ok((indegree, dependents))
    }

    fn lowest_ready_phase(&self, ready: &BTreeSet<String>) -> i32 {
        ready
            .iter()
            .filter_map(|name| self.specs.get(name).map(|spec| spec.phase))
            .min()
            .unwrap_or(0)
    }
}

fn collect_zero_indegree_nodes(indegree: &BTreeMap<String, usize>) -> BTreeSet<String> {
    indegree
        .iter()
        .filter(|&(_name, &count)| count == 0)
        .map(|(name, _count)| name.clone())
        .collect()
}

fn release_dependents(
    completed_node: &str,
    dependents: &BTreeMap<String, Vec<String>>,
    indegree: &mut BTreeMap<String, usize>,
    ready: &mut BTreeSet<String>,
) {
    let Some(children) = dependents.get(completed_node) else {
        return;
    };
    for child in children {
        if let Some(count) = indegree.get_mut(child) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                ready.insert(child.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct HeaderTagAdvice {
        name: &'static str,
        order: i32,
        prefix: &'static str,
    }

    impl AroundInterceptor<String, String> for HeaderTagAdvice {
        fn advice_name(&self) -> &str {
            self.name
        }

        fn order(&self) -> i32 {
            self.order
        }

        fn intercept(
            &self,
            request: String,
            cursor: NextCursor<'_, String, String>,
        ) -> Result<String, DomainError> {
            let mutated = format!("{}:{request}", self.prefix);
            let downstream = cursor.proceed(mutated)?;
            Ok(format!("{downstream}:{}", self.prefix))
        }
    }

    struct ShortCircuitCacheAdvice;

    impl AroundInterceptor<String, String> for ShortCircuitCacheAdvice {
        fn advice_name(&self) -> &str {
            "cache-short-circuit"
        }

        fn order(&self) -> i32 {
            10
        }

        fn intercept(
            &self,
            request: String,
            cursor: NextCursor<'_, String, String>,
        ) -> Result<String, DomainError> {
            if request.contains("cached-key") {
                return Ok("CACHE_HIT".to_owned());
            }
            cursor.proceed(request)
        }
    }

    #[test]
    fn executes_around_interceptors_in_deterministic_order_and_supports_short_circuit() {
        let chain = TypedAroundChain::new()
            .with_interceptor(Arc::new(HeaderTagAdvice {
                name: "tx-boundary",
                order: 20,
                prefix: "TX",
            }))
            .with_interceptor(Arc::new(HeaderTagAdvice {
                name: "security-context",
                order: -10,
                prefix: "SEC",
            }))
            .with_interceptor(Arc::new(ShortCircuitCacheAdvice));

        let (miss_res, miss_trace) =
            chain.execute_with_trace("live-query".to_owned(), |req| Ok(format!("CORE({req})")));
        assert_eq!(miss_res.unwrap(), "CORE(TX:SEC:live-query):TX:SEC");
        assert_eq!(miss_trace.len(), 3);
        assert_eq!(miss_trace[0].advice_name, "security-context");
        assert!(!miss_trace[0].short_circuited);
        assert_eq!(miss_trace[1].advice_name, "cache-short-circuit");
        assert!(!miss_trace[1].short_circuited);
        assert_eq!(miss_trace[2].advice_name, "tx-boundary");

        let (hit_res, hit_trace) = chain.execute_with_trace("cached-key".to_owned(), |_req| {
            unreachable!("short-circuit")
        });
        assert_eq!(hit_res.unwrap(), "CACHE_HIT:SEC");
        assert_eq!(hit_trace.len(), 2);
        assert_eq!(hit_trace[1].advice_name, "cache-short-circuit");
        assert!(hit_trace[1].short_circuited);
    }

    #[test]
    fn plans_phased_parallel_startup_waves_and_exact_reverse_graceful_shutdown() {
        let mut planner = PhasedParallelStartupPlanner::new();
        planner
            .register(
                LifecycleComponentSpec::new("postgres-pool", -100, Vec::<&str>::new()).unwrap(),
            )
            .unwrap();
        planner
            .register(LifecycleComponentSpec::new("redis-cache", -100, Vec::<&str>::new()).unwrap())
            .unwrap();
        planner
            .register(LifecycleComponentSpec::new("order-repo", 0, ["postgres-pool"]).unwrap())
            .unwrap();
        planner
            .register(
                LifecycleComponentSpec::new("inventory-repo", 0, ["postgres-pool", "redis-cache"])
                    .unwrap(),
            )
            .unwrap();
        planner
            .register(
                LifecycleComponentSpec::new("http-ingress", 100, ["order-repo", "inventory-repo"])
                    .unwrap(),
            )
            .unwrap();

        let waves = planner
            .plan_startup_waves()
            .expect("acyclic parallel waves");
        assert_eq!(waves.len(), 3);
        assert_eq!(waves[0].phase, -100);
        assert_eq!(
            waves[0].parallel_components,
            vec!["postgres-pool".to_owned(), "redis-cache".to_owned()]
        );
        assert_eq!(waves[1].phase, 0);
        assert_eq!(
            waves[1].parallel_components,
            vec!["inventory-repo".to_owned(), "order-repo".to_owned()]
        );
        assert_eq!(waves[2].phase, 100);
        assert_eq!(
            waves[2].parallel_components,
            vec!["http-ingress".to_owned()]
        );

        let shutdown = PhasedParallelStartupPlanner::plan_shutdown_waves(&waves);
        assert_eq!(
            shutdown[0].parallel_components,
            vec!["http-ingress".to_owned()]
        );
        assert_eq!(
            shutdown[2].parallel_components,
            vec!["redis-cache".to_owned(), "postgres-pool".to_owned()]
        );

        let mut cyclic = PhasedParallelStartupPlanner::new();
        cyclic
            .register(LifecycleComponentSpec::new("a", 0, ["b"]).unwrap())
            .unwrap();
        cyclic
            .register(LifecycleComponentSpec::new("b", 0, ["a"]).unwrap())
            .unwrap();
        assert!(cyclic.plan_startup_waves().is_err());
    }
}
