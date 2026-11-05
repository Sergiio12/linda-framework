use crate::{
    group_report, HealthCheck, HealthRegistry, HealthReport, HealthStatus, InfoError, InfoRegistry,
};
use axum::extract::{Path, Query, RawQuery, Request, State};
use axum::http::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE, HOST};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{from_fn_with_state, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use linda_core::cache::{CacheDescription, CacheManager};
use linda_core::endpoints::{EndpointError, EndpointExposure, EndpointSettings};
pub use linda_core::endpoints::{EndpointInfo, ACTUATOR_ENDPOINTS};
use linda_core::health::{HealthGroup, HealthGroupError, HealthSettings};
use linda_core::mappings::{MappingOrigin, Mappings, RouteMapping};
use linda_core::metrics::{parse_metric_tags, MetricError, MetricSettings, MetricsRegistry};
use linda_core::qr::{encode as encode_qr, local_ipv4, reachable_url};
use linda_core::{
    duration_iso8601, duration_micros, format_timestamp, json_string_literal, masked_value,
    ApplicationContext, BeanDefinition, ConfigurationPropertiesBinding, ConfigurationSources,
    Environment, ExchangeRecorder, HttpExchange, LogLevel, LogRegistry, StartupRecorder,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing_subscriber::EnvFilter;

/// Tag carrying the HTTP method of an instrumented request.
pub const HTTP_METHOD_TAG: &str = "method";
/// Tag carrying the route template an instrumented request matched.
///
/// The template (`/pets/:id`) and not the URI: a path parameter would otherwise make
/// every value of it a series of its own.
pub const HTTP_URI_TAG: &str = "uri";
/// Tag carrying the status an instrumented request answered with.
pub const HTTP_STATUS_TAG: &str = "status";
/// Value of [`HTTP_URI_TAG`] for what cannot be told apart: a request that matched no
/// route, and one whose template overflowed the limit of distinct templates.
pub const HTTP_OTHER_URI: &str = "none";
/// How many distinct route templates [`Actuator::instrument_router`] tags by
/// default; Spring Boot's `management.metrics.web.server.max-uri-tags`.
pub use linda_core::metrics::DEFAULT_MAX_URI_TAGS;

/// Prometheus counter name recorded by [`Actuator::instrument_router`].
pub const HTTP_REQUESTS_TOTAL_METRIC: &str = "linda_http_requests_total";

/// Prometheus histogram name recorded by [`Actuator::instrument_router`].
pub const HTTP_REQUEST_DURATION_SECONDS_METRIC: &str = "linda_http_request_duration_seconds";

/// Prometheus counter incremented by every `DELETE /actuator/caches/{name}`.
pub const CACHE_CLEARS_TOTAL_METRIC: &str = "linda_cache_clears_total";

/// Prometheus counter incremented by every `/actuator/refresh` call.
pub const CONFIG_REFRESH_TOTAL_METRIC: &str = "linda_config_refresh_total";

/// Actuator state exposing health, info, metrics, and introspection endpoints.
///
/// `Default` is written out instead of derived because the HTTP metric URI limit
/// defaults to [`DEFAULT_MAX_URI_TAGS`], and its `0` means something (no `uri` tag)
/// rather than «unset».
#[derive(Clone)]
pub struct Actuator {
    health: HealthRegistry,
    metrics: MetricsRegistry,
    info: InfoRegistry,
    application_context: Option<ApplicationContext>,
    /// Registry backing `/actuator/loggers`; `None` means the global one.
    log_registry: Option<Arc<LogRegistry>>,
    /// Sources `/actuator/refresh` reloads; `None` disables the endpoint.
    configuration_sources: Option<ConfigurationSources>,
    /// URL `/actuator/qr` draws; `None` falls back to `server.address`.
    qr_url: Option<String>,
    /// Cache manager of `/actuator/caches`; `None` falls back to the context.
    cache_manager: Option<Arc<CacheManager>>,
    /// Recorder behind `/actuator/httpexchanges`; `None` records nothing.
    exchanges: Option<ExchangeRecorder>,
    /// Timeline behind `/actuator/startup`; `None` records nothing.
    startup: Option<StartupRecorder>,
    /// Routes of the application, published next to the actuator's own.
    routes: Vec<RouteMapping>,
    /// Where the endpoints live and which of them are served.
    endpoints: EndpointSettings,
    active_profiles: Vec<String>,
    /// The health groups and what a health report shows.
    health_settings: HealthSettings,
    /// How many distinct route templates the HTTP metrics tag by their `uri`;
    /// `0` leaves the tag out, which is Spring's `max-uri-tags = 0`.
    http_metric_uri_limit: usize,
}

impl Default for Actuator {
    fn default() -> Self {
        Self {
            health: HealthRegistry::default(),
            metrics: MetricsRegistry::default(),
            info: InfoRegistry::default(),
            application_context: None,
            log_registry: None,
            configuration_sources: None,
            qr_url: None,
            cache_manager: None,
            exchanges: None,
            startup: None,
            routes: Vec::new(),
            endpoints: EndpointSettings::default(),
            active_profiles: Vec::new(),
            health_settings: HealthSettings::default(),
            http_metric_uri_limit: DEFAULT_MAX_URI_TAGS,
        }
    }
}

impl Actuator {
    /// Creates an actuator with empty health and metric registries.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the shared health registry.
    pub fn health_registry(&self) -> &HealthRegistry {
        &self.health
    }

    /// Returns the shared metrics registry.
    pub fn metrics_registry(&self) -> &MetricsRegistry {
        &self.metrics
    }

    /// Returns the shared `/actuator/info` registry.
    pub fn info_registry(&self) -> &InfoRegistry {
        &self.info
    }

    /// Attaches an application context for `/actuator/beans` and `/actuator/configprops`.
    ///
    /// The context is read when those endpoints are called, so beans registered
    /// before or after this builder call are both visible. Without a context the
    /// endpoints answer with empty collections instead of failing, which keeps
    /// Actuator usable in applications that do not build a context.
    ///
    /// A [`MetricsRegistry`] bean is adopted here — the metrics auto-configuration
    /// registers one, and an application may register its own — so the numbers the
    /// application records and the numbers these endpoints serve are the same
    /// series, the way Spring Boot's actuator serves the context's `MeterRegistry`.
    /// An explicit [`Actuator::with_metrics_registry`] afterwards wins.
    pub fn with_application_context(mut self, context: ApplicationContext) -> Self {
        if let Ok(bean) = context.get::<MetricsRegistry>() {
            self.metrics = bean.as_ref().clone();
        }
        self.application_context = Some(context);
        self
    }

    /// Uses `registry` for the metrics endpoints instead of the actuator's own.
    ///
    /// A registry is a handle: the one passed in keeps the series it already
    /// records, so an application that measured something during its startup finds
    /// that series in `/actuator/metrics` and in the Prometheus document. Without
    /// this call the actuator adopts the registry of the attached context, or keeps
    /// a private one when neither exists.
    pub fn with_metrics_registry(mut self, registry: MetricsRegistry) -> Self {
        self.metrics = registry;
        self
    }

    /// Attaches the configuration sources `/actuator/refresh` reloads.
    ///
    /// Without them the endpoint answers `501 Not Implemented`, the way Spring
    /// Boot Cloud answers when refresh is disabled, and every other endpoint keeps
    /// serving the environment the context was created with.
    pub fn with_configuration_sources(mut self, sources: ConfigurationSources) -> Self {
        self.configuration_sources = Some(sources);
        self
    }

    /// Configuration sources reloaded by `/actuator/refresh`, when attached.
    pub fn configuration_sources(&self) -> Option<&ConfigurationSources> {
        self.configuration_sources.as_ref()
    }

    /// Sets the URL `/actuator/qr` draws, for applications that know their public
    /// address.
    ///
    /// Without it the endpoint builds one from `server.address` in the attached
    /// context, replacing a wildcard or loopback host with the address this
    /// machine is reachable at: the same rewrite `cargo linda run --qr` prints,
    /// so a phone on the same network can scan what the dashboard shows.
    pub fn with_qr_url(mut self, url: impl Into<String>) -> Self {
        self.qr_url = Some(url.into());
        self
    }

    /// URL `/actuator/qr` draws, when one was configured explicitly.
    pub fn qr_url(&self) -> Option<&str> {
        self.qr_url.as_deref()
    }

    /// Uses `manager` for `/actuator/caches` instead of the context's.
    ///
    /// An application that registers its [`CacheManager`] as a bean needs nothing
    /// else: the endpoint reads it from the attached context. Pass the manager
    /// here for an application that keeps it outside the container, or to expose
    /// a manager built for a test.
    pub fn with_cache_manager(mut self, manager: Arc<CacheManager>) -> Self {
        self.cache_manager = Some(manager);
        self
    }

    /// The cache manager `/actuator/caches` reads: the attached one, or the
    /// context's bean.
    /// Moves every endpoint under another base path.
    ///
    /// The default is `/actuator`. An empty value or `/` serves the endpoints at
    /// the root (`/health`, `/info`, …). A path that cannot prefix a route —
    /// whitespace, `?`, `#`, or a `..` segment — is rejected with an
    /// [`EndpointError`] naming the value, so a typo fails the startup instead of
    /// moving the endpoints somewhere nobody can guess.
    pub fn with_management_base_path(self, base_path: &str) -> Result<Self, EndpointError> {
        Ok(Self {
            endpoints: self.endpoints.with_base_path(base_path)?,
            ..self
        })
    }

    /// Serves only the endpoints the exposure policy allows.
    ///
    /// Without this call every endpoint is served. [`EndpointExposure::all`] keeps
    /// that behaviour, an include list narrows it to what it names, an exclude
    /// list removes what it names, and a `*` stands for every endpoint in either
    /// list — exclude wins, like Spring Boot.
    pub fn with_endpoint_exposure(mut self, exposure: EndpointExposure) -> Self {
        self.endpoints = self.endpoints.with_exposure(exposure);
        self
    }

    /// Reads `management.endpoints.web.*` from `environment`.
    ///
    /// This is the whole integration with the configuration files:
    /// `base-path` moves the endpoints, `exposure.include` narrows them, and
    /// `exposure.exclude` removes them. A missing property keeps the default, and
    /// a base path that cannot prefix a route fails with the value in the message.
    pub fn with_management_environment(
        self,
        environment: &Environment,
    ) -> Result<Self, EndpointError> {
        Ok(Self {
            endpoints: EndpointSettings::from_environment(environment)?,
            ..self
        })
    }

    /// Where the endpoints live and which of them are served.
    pub fn endpoint_settings(&self) -> &EndpointSettings {
        &self.endpoints
    }

    /// Prefix the endpoints live under; empty means the root.
    pub fn management_base_path(&self) -> &str {
        self.endpoints.base_path()
    }

    /// The exposure policy in effect.
    pub fn endpoint_exposure(&self) -> &EndpointExposure {
        self.endpoints.exposure()
    }

    /// Whether the endpoint called `id` is served.
    pub fn exposes(&self, id: &str) -> bool {
        self.endpoints.is_exposed(id)
    }

    /// Publishes the application's routes in `/actuator/mappings`.
    ///
    /// `routes` takes anything that names a path and a method, so a controller's
    /// metadata is enough: `with_routes(PetController::linda_route_descriptions()
    /// .into_iter().map(|route| RouteMapping::new(route.path, route.method)))`.
    /// The actuator's own routes are added when the endpoint answers, from
    /// [`linda_core::endpoints::ACTUATOR_ENDPOINTS`], so they cannot be forgotten.
    pub fn with_routes(mut self, routes: impl IntoIterator<Item = RouteMapping>) -> Self {
        self.routes.extend(routes);
        self
    }

    /// The application's routes, in registration order.
    pub fn routes(&self) -> &[RouteMapping] {
        &self.routes
    }

    /// The mappings table this actuator publishes: the application's routes plus
    /// its own exposed endpoints.
    ///
    /// The health rows are the groups: the endpoint table declares the aggregate and
    /// the two standard probes, and a group added in configuration is one route more
    /// — so the rows are rebuilt from the group table instead of trusting a table
    /// fixed at compile time. The document answers «what does this server answer?»,
    /// and a configured probe is one of the answers.
    pub fn mappings(&self) -> Mappings {
        let mappings =
            Mappings::from_routes(self.routes.clone()).with_actuator_endpoints(&self.endpoints);
        if !self.endpoints.is_exposed("health") {
            return mappings;
        }
        // The health routes are the groups: the table declares the aggregate and the
        // two standard probes, and a deployment that replaced its group set would
        // leave those rows describing paths nobody answers — so the rows are rebuilt
        // from the groups this application actually serves. A group added in
        // configuration is one more row of the `health` endpoint, because this
        // document answers what the server responds and the server responds it.
        mappings.without_endpoint("health").with_routes(
            std::iter::once(self.endpoints.path_of("/health"))
                .chain(
                    self.health_settings
                        .group_names()
                        .into_iter()
                        .map(|name| self.endpoints.path_of(&format!("/health/{name}"))),
                )
                .map(|path| RouteMapping::from_actuator(path, "GET", "health")),
        )
    }

    /// Starts keeping a startup timeline of `capacity` steps.
    ///
    /// The application records the steps — on the returned recorder, with
    /// [`StartupRecorder::record_step`] where it knows the boundaries of its own
    /// work — and `/actuator/startup` serves them. Without this call the endpoint
    /// answers `404` saying how to turn it on, like `/actuator/httpexchanges`
    /// without a recorder.
    pub fn with_startup_recording(mut self, capacity: usize) -> Self {
        self.startup = Some(StartupRecorder::new(capacity));
        self
    }

    /// Uses `recorder` for `/actuator/startup`.
    ///
    /// Pass the same recorder the application writes its steps to: cloning shares
    /// the timeline, so both see the same steps.
    pub fn with_startup_recorder(mut self, recorder: StartupRecorder) -> Self {
        self.startup = Some(recorder);
        self
    }

    /// The recorder behind `/actuator/startup`, when one was installed.
    pub fn startup_recorder(&self) -> Option<&StartupRecorder> {
        self.startup.as_ref()
    }

    /// Starts recording the last `capacity` HTTP exchanges.
    ///
    /// Recording is on the router through [`Actuator::record_exchanges`], which the
    /// application applies to its own routes; without this call the endpoint
    /// answers `404` and the layer is a no-op.
    pub fn with_exchange_recording(mut self, capacity: usize) -> Self {
        self.exchanges = Some(ExchangeRecorder::new(capacity));
        self
    }

    /// Records into a recorder the application also holds.
    ///
    /// This is how a test or a second reader gets at the same exchanges: the
    /// recorder is shared, not copied.
    pub fn with_exchange_recorder(mut self, recorder: ExchangeRecorder) -> Self {
        self.exchanges = Some(recorder);
        self
    }

    /// The exchange recorder, when recording is on.
    pub fn exchange_recorder(&self) -> Option<&ExchangeRecorder> {
        self.exchanges.as_ref()
    }

    pub fn cache_manager(&self) -> Option<Arc<CacheManager>> {
        if let Some(manager) = &self.cache_manager {
            return Some(Arc::clone(manager));
        }
        self.application_context
            .as_ref()?
            .get::<CacheManager>()
            .ok()
    }

    /// URL the QR endpoint encodes: the configured one, or the server address.
    pub fn qr_target(&self) -> Option<String> {
        if let Some(url) = self.qr_url.as_deref() {
            return Some(url.to_owned());
        }
        let environment = self.application_context.as_ref()?.environment();
        let address = environment.get("server.address")?;
        Some(reachable_url(&format!("http://{address}"), local_ipv4()))
    }

    /// Uses `registry` for `/actuator/loggers` instead of the global one.
    ///
    /// [`LogRegistry::global`] is shared with the `log_*!` macros, so the default
    /// already reflects what the application logs. Pass a private registry in
    /// tests, or to expose a registry whose sink differs from the console.
    pub fn with_log_registry(mut self, registry: LogRegistry) -> Self {
        self.log_registry = Some(Arc::new(registry));
        self
    }

    /// The registry `/actuator/loggers` reads and writes.
    pub fn log_registry(&self) -> Arc<LogRegistry> {
        self.log_registry
            .clone()
            .unwrap_or_else(LogRegistry::global)
    }

    /// Reports the given profiles as `spring.profiles` in `/actuator/info`.
    ///
    /// Values are taken as-is and joined with commas, matching how
    /// `Environment` stores multi-value properties.
    pub fn with_active_profiles(
        mut self,
        profiles: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.active_profiles = profiles.into_iter().map(Into::into).collect();
        self
    }

    /// Active profiles reported by `/actuator/info`.
    pub fn active_profiles(&self) -> &[String] {
        &self.active_profiles
    }

    /// Registers the built-in uptime health indicator.
    ///
    /// The component is named `uptime` and always reports `UP`; its value is
    /// also published as `spring.uptime` in `/actuator/info`. Calling this twice
    /// is rejected by [`crate::HealthRegistry`] like any duplicate component.
    pub fn with_uptime_health_check(self) -> Result<Self, crate::HealthError> {
        self.with_health_check(crate::UptimeHealthCheck::new())
    }

    /// Returns the attached application context, when there is one.
    pub fn application_context(&self) -> Option<&ApplicationContext> {
        self.application_context.as_ref()
    }

    /// Adds one `/actuator/info` entry and returns this actuator.
    ///
    /// Dotted keys create nested objects, so `with_info("app.name", "petclinic")`
    /// is served as `{"app":{"name":"petclinic"}}`. Conflicting keys are reported
    /// without changing the registry.
    pub fn with_info(self, key: &str, value: impl Into<String>) -> Result<Self, InfoError> {
        self.info.insert(key, value)?;
        Ok(self)
    }

    /// Controls whether the health reports include diagnostic error messages.
    ///
    /// Details are hidden by default because health-check errors may contain
    /// internal addresses or secrets. Enable them only when endpoint access is
    /// restricted to trusted clients. A group may override this for itself with
    /// [`HealthGroup::with_show_details`].
    pub fn expose_health_details(mut self, expose: bool) -> Self {
        self.health_settings = self.health_settings.with_show_details(expose);
        self
    }

    /// Uses `settings` for the health endpoint: its groups and what a report shows.
    ///
    /// The defaults are the two probes — `liveness`, which reports nothing, and
    /// `readiness`, which reports every indicator — with details hidden and
    /// components listed.
    pub fn with_health_settings(mut self, settings: HealthSettings) -> Self {
        self.health_settings = settings;
        self
    }

    /// Reads `management.endpoint.health.*` from `environment`.
    ///
    /// The groups and the two switches live there, so a deployment can add a probe
    /// for its own dependencies — `[management.endpoint.health.group.database]
    /// include = "sqlite"` becomes `/actuator/health/database` — and decide what a
    /// report shows without a recompilation. A malformed value fails the startup
    /// with the key that carried it.
    pub fn with_health_environment(
        mut self,
        environment: &Environment,
    ) -> Result<Self, HealthGroupError> {
        self.health_settings = HealthSettings::from_environment(environment)?;
        Ok(self)
    }

    /// Sets how many distinct route templates the HTTP metrics tag by their `uri`.
    ///
    /// Past the limit a request is counted under `uri="none"`, the way Spring Boot
    /// does it: the point of the tag is to answer «which route is slow?», and an
    /// unbounded label turns that answer into a leak. `0` leaves the tag out
    /// entirely, which is also Spring's meaning for `max-uri-tags = 0`.
    pub fn with_http_metric_uri_limit(mut self, limit: usize) -> Self {
        self.http_metric_uri_limit = limit;
        self
    }

    /// Applies `management.metrics.*` — Spring Boot's `MetricsProperties`.
    ///
    /// The common tags go to the registry the actuator records through, so the HTTP
    /// meters and anything the application records share them, and the `max-uri-tags`
    /// property sets the limit the `uri` tag respects. Call it before building the
    /// router: the limit is read when the meters are installed.
    ///
    /// ```no_run
    /// # use linda_starter_actuator::Actuator;
    /// # use linda_core::Environment;
    /// # fn configure(environment: &Environment) -> Result<(), Box<dyn std::error::Error>> {
    /// let actuator = Actuator::new().with_metric_environment(environment)?;
    /// # let _ = actuator;
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_metric_environment(
        mut self,
        environment: &Environment,
    ) -> Result<Self, linda_core::metrics::MetricError> {
        let settings = MetricSettings::from_environment(environment)?;
        self.metrics = self
            .metrics
            .with_common_tags(settings.common_tags().to_vec())?;
        self.http_metric_uri_limit = settings.max_uri_tags();
        Ok(self)
    }

    /// Adds one health group, refusing a name that is already taken.
    pub fn with_health_group(mut self, group: HealthGroup) -> Result<Self, HealthGroupError> {
        self.health_settings = self.health_settings.with_group(group)?;
        Ok(self)
    }

    /// The health groups and switches in effect.
    pub fn health_settings(&self) -> &HealthSettings {
        &self.health_settings
    }

    /// Sets the timeout applied independently to each registered health check.
    pub fn with_health_timeout(mut self, timeout: Duration) -> Self {
        self.health = self.health.with_timeout(timeout);
        self
    }

    /// Registers a health check and returns this actuator for builder-style setup.
    pub fn with_health_check<C>(self, check: C) -> Result<Self, crate::HealthError>
    where
        C: HealthCheck,
    {
        self.health.register(check)?;
        Ok(self)
    }

    /// Creates the health, info, metrics, and introspection routes.
    ///
    /// `/actuator/metrics` and `/actuator/metrics/{name}` serve the JSON shape
    /// used by Spring Boot, while `/actuator/prometheus` keeps the Prometheus
    /// text format. `/actuator/beans` and `/actuator/configprops` describe the
    /// attached application context.
    ///
    /// The routes are built from the [`EndpointSettings`] the builder holds: the
    /// management base path prefixes all of them, and an endpoint the exposure
    /// policy leaves out is **not registered at all**, so it answers `404` the way
    /// Spring Boot does. The index at the base path is always served — it is the
    /// only way to find out that an endpoint exists and is turned off, so hiding
    /// it behind an include list would leave a client with nothing to read.
    pub fn router(&self) -> Router {
        let settings = &self.endpoints;
        let index = if settings.base_path().is_empty() {
            "/".to_owned()
        } else {
            settings.base_path().to_owned()
        };
        let mut router = Router::new().route(&index, get(index_endpoint));
        if settings.is_exposed("health") {
            router = router.route(&settings.path_of("/health"), get(health_endpoint));
            // One static route per group, so the paths stay literal — the two probes
            // included — and a request for a group nobody configured falls through to
            // the router's own `404` like any other path that is not a route.
            for name in self.health_settings.group_names() {
                let group = name.to_owned();
                let path = settings.path_of(&format!("/health/{group}"));
                router = router.route(
                    &path,
                    get(move |State(actuator): State<Actuator>| {
                        let group = group.clone();
                        async move { health_group_endpoint(actuator, &group).await }
                    }),
                );
            }
        }
        if settings.is_exposed("info") {
            router = router.route(&settings.path_of("/info"), get(info_endpoint));
        }
        if settings.is_exposed("metrics") {
            router = router
                .route(&settings.path_of("/metrics"), get(metrics_index_endpoint))
                .route(&settings.path_of("/metrics/:name"), get(metric_endpoint));
        }
        if settings.is_exposed("prometheus") {
            router = router.route(&settings.path_of("/prometheus"), get(metrics_endpoint));
        }
        if settings.is_exposed("beans") {
            router = router.route(&settings.path_of("/beans"), get(beans_endpoint));
        }
        if settings.is_exposed("conditions") {
            router = router.route(&settings.path_of("/conditions"), get(conditions_endpoint));
        }
        if settings.is_exposed("configprops") {
            router = router.route(&settings.path_of("/configprops"), get(configprops_endpoint));
        }
        if settings.is_exposed("env") {
            router = router.route(&settings.path_of("/env"), get(env_endpoint));
        }
        if settings.is_exposed("refresh") {
            router = router.route(&settings.path_of("/refresh"), post(refresh_endpoint));
        }
        if settings.is_exposed("caches") {
            router = router
                .route(&settings.path_of("/caches"), get(caches_endpoint))
                .route(
                    &settings.path_of("/caches/:name"),
                    delete(clear_cache_endpoint),
                );
        }
        if settings.is_exposed("events") {
            router = router.route(&settings.path_of("/events"), get(events_endpoint));
        }
        if settings.is_exposed("jobs") {
            router = router
                .route(&settings.path_of("/jobs"), get(jobs_endpoint))
                .route(&settings.path_of("/jobs/:name"), get(job_endpoint))
                .route(&settings.path_of("/jobs/:name/run"), post(run_job_endpoint))
                .route(
                    &settings.path_of("/jobs/:name/pause"),
                    post(pause_job_endpoint),
                )
                .route(
                    &settings.path_of("/jobs/:name/resume"),
                    post(resume_job_endpoint),
                );
        }
        if settings.is_exposed("loggers") {
            router = router
                .route(&settings.path_of("/loggers"), get(loggers_endpoint))
                .route(
                    &settings.path_of("/loggers/:name"),
                    get(logger_endpoint).post(configure_logger_endpoint),
                );
        }
        if settings.is_exposed("logfile") {
            router = router.route(&settings.path_of("/logfile"), get(logfile_endpoint));
        }
        if settings.is_exposed("httpexchanges") {
            router = router.route(
                &settings.path_of("/httpexchanges"),
                get(httpexchanges_endpoint),
            );
        }
        if settings.is_exposed("mappings") {
            router = router.route(&settings.path_of("/mappings"), get(mappings_endpoint));
        }
        if settings.is_exposed("startup") {
            router = router.route(&settings.path_of("/startup"), get(startup_endpoint));
        }
        if settings.is_exposed("qr") {
            router = router.route(&settings.path_of("/qr"), get(qr_endpoint));
        }
        router.with_state(self.clone())
    }

    /// Documents what the application publishes: one entry per known endpoint.
    ///
    /// Every endpoint is described, exposed or not, with the path relative to
    /// [`Actuator::management_base_path`]. The table is
    /// [`linda_core::endpoints::ACTUATOR_ENDPOINTS`], re-exported here because the
    /// routes are built from it.
    pub fn endpoints(&self) -> &'static [EndpointInfo] {
        ACTUATOR_ENDPOINTS
    }

    /// Wraps a router so every response is recorded for `/actuator/httpexchanges`.
    ///
    /// Without a recorder — no [`Actuator::with_exchange_recording`] — the router
    /// comes back untouched, so calling this is always safe. The layer sees the
    /// request before it is routed, which is what makes it count `404` responses
    /// too: an exchange is recorded whether or not a handler matched.
    pub fn record_exchanges(&self, router: Router) -> Router {
        match &self.exchanges {
            Some(recorder) => {
                router.layer(from_fn_with_state(recorder.clone(), record_http_exchange))
            }
            None => router,
        }
    }

    /// Wraps a fully assembled application router with HTTP request metrics.
    ///
    /// The layer counts every response, including `404` responses, and records
    /// request duration in seconds. Apply it once after adding or merging routes.
    /// The two built-in metric names are reserved, and a conflicting metric type
    /// is reported before the router is wrapped.
    pub fn instrument_router(&self, router: Router) -> Result<Router, MetricError> {
        self.metrics.register_http_metrics(
            HTTP_REQUESTS_TOTAL_METRIC,
            HTTP_REQUEST_DURATION_SECONDS_METRIC,
        )?;
        Ok(router.layer(from_fn_with_state(
            HttpMetrics {
                registry: self.metrics.clone(),
                uri_limit: self.http_metric_uri_limit,
                uris: Arc::new(RwLock::new(BTreeSet::new())),
            },
            record_http_metrics,
        )))
    }
}

/// Query of `/actuator/startup`.
#[derive(Debug, Deserialize)]
struct StartupQuery {
    /// How many of the most recent steps to return; all of them when absent.
    #[serde(default)]
    limit: Option<usize>,
}

/// Query of `/actuator/mappings`.
#[derive(Debug, Deserialize)]
struct MappingsQuery {
    /// `application` or `actuator` to see one side only; absent means both.
    #[serde(default)]
    origin: Option<String>,
}

/// Serves every path the server answers, grouped by path and publisher.
///
/// The document comes from [`Mappings::mappings_json`], so the table, the grouping,
/// and the payload are one thing (and are tested together in `linda-core`, where
/// they need no web stack). `?origin=application|actuator` narrows it to one side,
/// which is what an operator checking their own routes wants; anything else answers
/// `400` naming the value instead of quietly returning everything.
async fn mappings_endpoint(
    State(actuator): State<Actuator>,
    Query(query): Query<MappingsQuery>,
) -> Response {
    let origin = match query.origin.as_deref() {
        None => None,
        Some(value) => match MappingOrigin::parse(value) {
            Some(origin) => Some(origin),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    [(CONTENT_TYPE, "application/json")],
                    Json(serde_json::json!({
                        "error": "unknown origin",
                        "origin": value,
                        "expected": ["application", "actuator"],
                    })),
                )
                    .into_response();
            }
        },
    };
    let document = actuator
        .mappings()
        .mappings_json(&actuator.endpoints, origin);
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, "application/json"),
            (CACHE_CONTROL, "no-store"),
        ],
        document,
    )
        .into_response()
}

/// Serves the startup timeline, oldest step first.
///
/// A timeline is read forward, so the steps come in the order they happened; the
/// endpoint's own `?limit=` selects from the end, because the last steps of a
/// startup are the ones that decided how long it took. Each step carries its name,
/// when it was recorded, its duration in microseconds and milliseconds, the
/// ISO-8601 rendering, and its details as an object — keys are unique here, unlike
/// HTTP headers, which is why `/actuator/httpexchanges` uses pairs and this does
/// not.
///
/// The payload says what it is: `totalDurationMicros` is the sum of the steps that
/// were **recorded**, not the time the process took to come up — the difference is
/// the work nobody measured — and `dropped` counts the steps a full buffer lost.
/// Without a recorder — no [`Actuator::with_startup_recording`] — the endpoint
/// answers `404` explaining how to install one.
async fn startup_endpoint(
    State(actuator): State<Actuator>,
    Query(query): Query<StartupQuery>,
) -> Response {
    let Some(recorder) = actuator.startup_recorder() else {
        return (
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, "application/json")],
            "{\"message\":\"no startup timeline: call `Actuator::with_startup_recording` and record steps on it\"}",
        )
            .into_response();
    };
    let steps = match query.limit {
        Some(limit) => recorder.last(limit),
        None => recorder.steps(),
    };
    let steps = steps
        .into_iter()
        .enumerate()
        .map(|(index, step)| {
            // Borrow what the document needs before any field is moved.
            let timestamp = format_timestamp(step.timestamp_millis);
            let time_taken = duration_iso8601(step.duration_micros);
            let duration_millis = step.duration_millis();
            let details = step
                .details
                .iter()
                .cloned()
                .collect::<BTreeMap<String, String>>();
            serde_json::json!({
                "index": index,
                "name": step.name,
                "timestamp": timestamp,
                "timestampMillis": step.timestamp_millis,
                "durationMicros": step.duration_micros,
                "durationMillis": duration_millis,
                "timeTaken": time_taken,
                "details": details,
            })
        })
        .collect::<Vec<_>>();
    let total = recorder.total_duration_micros();
    let started_at = recorder.started_at_millis();
    (
        StatusCode::OK,
        [(CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({
            "capacity": recorder.capacity(),
            "recorded": recorder.len(),
            "dropped": recorder.dropped(),
            "startedAt": format_timestamp(started_at),
            "startedAtMillis": started_at,
            "totalDurationMicros": total,
            "totalDurationMillis": total as f64 / 1_000.0,
            "returned": steps.len(),
            "steps": steps,
        })),
    )
        .into_response()
}

/// Serves the endpoint index: what exists, where, and whether it is exposed.
///
/// The document comes from [`EndpointSettings::index_json`], so the policy, the
/// registry, and the payload live in one place (and are tested together in
/// `linda-core`, where they need no web stack). This handler only decides what
/// `href` is built from: the request's `Host` header, with `X-Forwarded-Proto`
/// when a proxy set it, so the links are right behind a load balancer.
async fn index_endpoint(State(actuator): State<Actuator>, headers: HeaderMap) -> Response {
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("http");
    let host = headers.get(HOST).and_then(|value| value.to_str().ok());
    let document = actuator.endpoint_settings().index_json(host, scheme);
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, "application/json"),
            (CACHE_CONTROL, "no-store"),
        ],
        document,
    )
        .into_response()
}

/// Stores one exchange after the response is ready.
///
/// Headers are read on both sides and masked by [`HttpExchange`] itself, so a
/// credential never reaches the recorder, and the duration covers the whole
/// exchange — everything a client waits for.
async fn record_http_exchange(
    State(recorder): State<ExchangeRecorder>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().to_string();
    let uri = request
        .uri()
        .path_and_query()
        .map(|target| target.as_str().to_owned())
        .unwrap_or_else(|| request.uri().path().to_owned());
    let request_headers = request
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_owned(),
                value.to_str().unwrap_or_default().to_owned(),
            )
        })
        .collect::<Vec<_>>();
    let started = Instant::now();
    let response = next.run(request).await;
    let mut exchange = HttpExchange::new(
        method,
        uri,
        response.status().as_u16(),
        duration_micros(started.elapsed()),
    );
    for (name, value) in request_headers {
        exchange = exchange.with_request_header(name, value);
    }
    for (name, value) in response.headers().iter() {
        exchange = exchange.with_response_header(name.as_str(), value.to_str().unwrap_or_default());
    }
    recorder.record(exchange);
    response
}

/// What the HTTP metrics middleware needs: the registry it records into, and the
/// bounded set of route templates it is allowed to label with.
#[derive(Clone)]
struct HttpMetrics {
    registry: MetricsRegistry,
    /// `0` leaves the `uri` tag out; otherwise how many templates are distinct
    /// enough to be worth a series.
    uri_limit: usize,
    /// Templates seen so far, so the limit counts distinct routes and not requests.
    uris: Arc<RwLock<BTreeSet<String>>>,
}

async fn record_http_metrics(
    State(metrics): State<HttpMetrics>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().as_str().to_owned();
    let uri = uri_tag(&metrics, &request);
    let started = Instant::now();
    let response = next.run(request).await;
    let status = response.status().as_u16().to_string();

    let mut tags: Vec<(String, String)> = vec![
        (HTTP_METHOD_TAG.to_owned(), method),
        (HTTP_STATUS_TAG.to_owned(), status),
    ];
    if let Some(uri) = uri {
        tags.push((HTTP_URI_TAG.to_owned(), uri));
    }
    let _ = metrics
        .registry
        .add_with(HTTP_REQUESTS_TOTAL_METRIC, 1, tags.clone());
    let _ = metrics.registry.observe_with(
        HTTP_REQUEST_DURATION_SECONDS_METRIC,
        started.elapsed().as_secs_f64(),
        tags,
    );
    response
}

/// The `uri` tag of one request: its matched route template, or `none`.
///
/// The template comes from the router (`MatchedPath`), which is what makes
/// `/pets/:id` one series instead of one per pet id. A request that matched no route
/// — a `404` — has no template, and neither has one whose template arrived after the
/// limit was reached: both are `none`, which keeps the number of series bounded by
/// configuration rather than by traffic.
fn uri_tag(metrics: &HttpMetrics, request: &Request) -> Option<String> {
    if metrics.uri_limit == 0 {
        return None;
    }
    let Some(matched) = request
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .map(|matched| matched.as_str().to_owned())
    else {
        return Some(HTTP_OTHER_URI.to_owned());
    };
    {
        let known = metrics.uris.read();
        if known.contains(&matched) {
            return Some(matched);
        }
        if known.len() >= metrics.uri_limit {
            return Some(HTTP_OTHER_URI.to_owned());
        }
    }
    let mut known = metrics.uris.write();
    if known.contains(&matched) {
        return Some(matched);
    }
    if known.len() < metrics.uri_limit {
        known.insert(matched.clone());
        return Some(matched);
    }
    Some(HTTP_OTHER_URI.to_owned())
}

/// The aggregate report: every indicator, and `503` when one of them is down.
///
/// This is what `/actuator/health` has always answered. A probe asks a narrower
/// question, which is what the groups under it are for, so this document also
/// names them: the probes are routes, and a client that wants to read them should
/// not have to guess their paths. The field is additive — a reader that only
/// looks at `status` keeps working — and it is what the dashboard footer uses to
/// show one chip per probe.
async fn health_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let settings = actuator.health_settings();
    let mut report: HealthReport = actuator.health.report().await;
    let status = health_status_code(report.status);
    let groups = settings.group_names();
    shape_report(
        &mut report,
        settings.show_details(),
        settings.show_components(),
    );
    let mut payload = match serde_json::to_value(&report) {
        Ok(payload) => payload,
        // The shape is fixed strings and strings, so this arm is for a report that
        // cannot be serialized at all: it is answered with the status alone instead
        // of an empty body.
        Err(_) => serde_json::json!({ "status": report.status }),
    };
    if let Some(object) = payload.as_object_mut() {
        object.insert("groups".to_owned(), serde_json::json!(groups));
    }
    (status, Json(payload))
}

/// One health group: the indicators it reports, and `503` when one of them is down.
///
/// `liveness` reports nothing, so it stays `UP` while the process answers — the
/// difference between a probe that restarts a container and one that takes it out of
/// the load balancer. The route only exists for a configured group, so the not-found
/// branch is a guard against a table that changed under the router rather than a
/// path a client can reach by guessing.
async fn health_group_endpoint(actuator: Actuator, name: &str) -> Response {
    let settings = actuator.health_settings();
    let Some(group) = settings.group(name) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": format!("no health group named `{name}` is registered"),
                "groups": settings.group_names(),
            })),
        )
            .into_response();
    };
    let report = group_report(group, &actuator.health_registry().report().await);
    let status = health_status_code(report.status);
    let mut report = report;
    shape_report(
        &mut report,
        settings.details_of(group),
        settings.show_components(),
    );
    (status, Json(report)).into_response()
}

/// `503` for anything but `UP`, which is what a probe acts on.
fn health_status_code(status: HealthStatus) -> StatusCode {
    if status == HealthStatus::Up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

/// Applies what the endpoint shows: diagnostics and the component list.
///
/// Both are decided by configuration, so they are applied to the copy a response
/// serializes instead of to the registry's own report.
fn shape_report(report: &mut HealthReport, show_details: bool, show_components: bool) {
    if !show_details {
        for component in report.components.values_mut() {
            component.details = None;
        }
    }
    if !show_components {
        report.components.clear();
    }
}

/// Error body returned for an unknown metric name.
#[derive(Debug, Serialize)]
struct UnknownMetric<'a> {
    error: &'a str,
    name: &'a str,
}

/// Serialized bean metadata served by `/actuator/beans`.
#[derive(Debug, Serialize)]
struct BeanDescription {
    name: String,
    #[serde(rename = "type")]
    type_name: &'static str,
    scope: &'static str,
    dependencies: Vec<String>,
}

/// Bean list response of `/actuator/beans`.
#[derive(Debug, Serialize)]
struct BeansResponse {
    beans: Vec<BeanDescription>,
}

/// One bound configuration struct in `/actuator/configprops`.
#[derive(Debug, Serialize)]
struct ConfigurationPropertiesDescription {
    prefix: String,
    #[serde(rename = "type")]
    type_name: &'static str,
    properties: BTreeMap<String, String>,
}

/// Counters of one cache in `/actuator/caches`.
#[derive(Debug, Serialize)]
struct CacheStatisticsJson {
    hits: u64,
    misses: u64,
    puts: u64,
    evictions: u64,
    expirations: u64,
    removals: u64,
    clears: u64,
    /// Lookups answered either way, which is what a hit ratio is measured over.
    requests: u64,
    #[serde(rename = "hitRatio")]
    hit_ratio: Option<f64>,
}

/// One cache in `/actuator/caches`.
#[derive(Debug, Serialize)]
struct CacheDescriptionJson {
    name: String,
    #[serde(rename = "valueType")]
    value_type: &'static str,
    entries: usize,
    #[serde(rename = "ttlSeconds")]
    ttl_seconds: Option<f64>,
    #[serde(rename = "maxEntries")]
    max_entries: Option<usize>,
    statistics: CacheStatisticsJson,
}

/// Response of `/actuator/caches`.
#[derive(Debug, Serialize)]
struct CachesResponse {
    caches: Vec<CacheDescriptionJson>,
}

/// Response of `/actuator/configprops`.
#[derive(Debug, Serialize)]
struct ConfigurationPropertiesResponse {
    prefixes: Vec<ConfigurationPropertiesDescription>,
}

/// One event type in `/actuator/events`.
#[derive(Debug, Serialize)]
struct EventDescription {
    #[serde(rename = "type")]
    type_name: &'static str,
    listeners: usize,
    publications: u64,
}

/// Response of `/actuator/events`.
#[derive(Debug, Serialize)]
struct EventsResponse {
    events: Vec<EventDescription>,
}

/// One scheduled job in `/actuator/jobs`.
#[derive(Debug, Serialize)]
struct JobDescription {
    name: String,
    /// `fixedRate`, `fixedDelay`, or `cron`.
    timing: &'static str,
    /// Whether the cadence in force is not the one the job was registered with,
    /// because a `scheduling.jobs.<name>.*` override or a reschedule moved it.
    overridden: bool,
    /// The period of a fixed timing; `null` for a cron job, which has none.
    #[serde(rename = "intervalMillis")]
    interval_millis: Option<u64>,
    /// The expression of a cron job, as it was written; `null` otherwise.
    cron: Option<String>,
    /// The clock a calendar job reads as `+HH:MM`; `null` when it reads UTC and
    /// for the fixed timings, which have no calendar. `nextRun` is an instant
    /// either way, so the offset is what says which wall clock matches the
    /// fields — without it, `0 30 8 * * MON-FRI` is ambiguous.
    zone: Option<String>,
    /// How long one attempt may take, in milliseconds; `null` means no limit.
    #[serde(rename = "timeoutMillis")]
    timeout_millis: Option<u64>,
    /// Attempts one cycle is allowed; `1` means a failing run is not tried again.
    #[serde(rename = "maxAttempts")]
    max_attempts: u32,
    /// Wait before the second attempt, in milliseconds; `0` when there is none.
    #[serde(rename = "backoffMillis")]
    backoff_millis: u64,
    /// Factor the wait grows by after every further failure; `1` keeps it fixed.
    #[serde(rename = "backoffMultiplier")]
    backoff_multiplier: u32,
    /// Next instant a cron job fires, ISO-8601; `null` for the fixed timings,
    /// whose next run depends on the previous one.
    #[serde(rename = "nextRun")]
    next_run: Option<String>,
    #[serde(rename = "nextRunMillis")]
    next_run_millis: Option<u64>,
    #[serde(rename = "initialDelayMillis")]
    initial_delay_millis: u64,
    /// `scheduled`, `running`, `paused`, `draining`, or `stopped`.
    state: &'static str,
    /// Whether an attempt of this job is executing right now.
    #[serde(rename = "inFlight")]
    in_flight: bool,
    executions: u64,
    failures: u64,
    #[serde(rename = "lastDurationMillis")]
    last_duration_millis: Option<u64>,
    #[serde(rename = "lastError")]
    last_error: Option<String>,
    /// The most recent runs, newest first, bounded by `JobScheduler::RUNS_KEPT`.
    runs: Vec<JobRunDescription>,
}

/// One finished run of a job, as `/actuator/jobs` publishes it.
#[derive(Debug, Serialize)]
struct JobRunDescription {
    /// Instant the attempt started, ISO-8601.
    #[serde(rename = "started")]
    started: String,
    #[serde(rename = "startedMillis")]
    started_millis: u64,
    #[serde(rename = "durationMillis")]
    duration_millis: u64,
    /// Message of the failure; `null` when the attempt succeeded.
    error: Option<String>,
}

/// Response of `/actuator/jobs`.
#[derive(Debug, Serialize)]
struct JobsResponse {
    jobs: Vec<JobDescription>,
}

/// One condition evaluation inside `/actuator/conditions`.
#[derive(Debug, Serialize)]
struct ConditionMatch {
    /// Requirement that was checked; empty for unconditional configuration.
    condition: String,
    /// Observed state that decided the outcome.
    message: String,
}

/// One application context inside `/actuator/conditions`.
#[derive(Debug, Serialize)]
struct ConditionsContext {
    #[serde(rename = "positiveMatches")]
    positive_matches: BTreeMap<String, Vec<ConditionMatch>>,
    #[serde(rename = "negativeMatches")]
    negative_matches: BTreeMap<String, Vec<ConditionMatch>>,
    #[serde(rename = "unconditionalClasses")]
    unconditional_classes: Vec<String>,
}

/// Response of `/actuator/conditions`, mirroring Spring Boot's shape.
#[derive(Debug, Serialize)]
struct ConditionsResponse {
    contexts: BTreeMap<String, ConditionsContext>,
}

/// One logger in `/actuator/loggers`.
///
/// `configuredLevel` is `null` when the level is inherited, matching Spring
/// Boot's payload; `effectiveLevel` is what actually filters records.
#[derive(Debug, Serialize)]
struct LoggerDescription {
    #[serde(rename = "configuredLevel")]
    configured_level: Option<&'static str>,
    #[serde(rename = "effectiveLevel")]
    effective_level: &'static str,
}

/// Response of `/actuator/loggers`.
#[derive(Debug, Serialize)]
struct LoggersResponse {
    levels: Vec<&'static str>,
    loggers: BTreeMap<String, LoggerDescription>,
}

/// Request body of `POST /actuator/loggers/{name}`; `null` clears the level.
#[derive(Debug, Default, Deserialize)]
struct ConfigureLoggerRequest {
    #[serde(rename = "configuredLevel", default)]
    configured_level: Option<String>,
}

async fn beans_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let beans = actuator
        .application_context()
        .map(|context| {
            context
                .definitions()
                .into_iter()
                .map(bean_description)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    (StatusCode::OK, Json(BeansResponse { beans }))
}

async fn configprops_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let prefixes = match actuator.application_context() {
        Some(context) => context
            .configuration_properties()
            .into_iter()
            .map(|binding| configuration_description(&binding, context.environment().properties()))
            .collect::<Vec<_>>(),
        None => Vec::new(),
    };
    (
        StatusCode::OK,
        Json(ConfigurationPropertiesResponse { prefixes }),
    )
}

/// Lists the caches of the attached manager with their size and counters.
///
/// This is Linda's counterpart of Spring Boot's `/actuator/caches`, shaped like
/// the other Linda endpoints (`{"caches":[...]}`). Without a manager — no bean in
/// the context and no [`Actuator::with_cache_manager`] — the list is empty
/// instead of failing, the way `/actuator/beans` behaves.
async fn caches_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let caches = actuator
        .cache_manager()
        .map(|manager| {
            manager
                .descriptions()
                .into_iter()
                .map(cache_description)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    (StatusCode::OK, Json(CachesResponse { caches }))
}

/// Empties one cache and counts the call, mirroring `DELETE /actuator/caches/{name}`.
///
/// Clearing is an action, so an actuator without a manager answers `501` instead
/// of pretending the cache was emptied; an unknown name is a `404` that names it.
async fn clear_cache_endpoint(
    State(actuator): State<Actuator>,
    Path(name): Path<String>,
) -> Response {
    let Some(manager) = actuator.cache_manager() else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            [(CONTENT_TYPE, "application/json")],
            "{\"message\":\"no cache manager is attached to the actuator\"}",
        )
            .into_response();
    };
    if !manager.clear(&name) {
        return (
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, "application/json")],
            format!(
                "{{\"message\":{}}}",
                json_string_literal(&format!("cache `{name}` does not exist"))
            ),
        )
            .into_response();
    }
    // Counting is best effort: a metric name owned by another type must not hide
    // a cache that is already empty.
    let _ = actuator
        .metrics_registry()
        .increment(CACHE_CLEARS_TOTAL_METRIC);
    (StatusCode::NO_CONTENT, "").into_response()
}

/// Reports the effective configuration grouped by the source that provided it.
///
/// The environment records where each value came from, so the response mirrors
/// Spring Boot's `propertySources` with the variables, the profile files, the
/// base file, and the values set from code, highest precedence first, plus an
/// `origin` per value. Grouping and masking live in [`linda_core::PropertySources`].
async fn env_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let body = match actuator.application_context() {
        Some(context) => {
            let environment = context.environment();
            environment
                .property_sources()
                .to_json(environment.active_profiles())
        }
        // No context means no configuration to report, which mirrors the empty
        // collections of `/actuator/beans` and `/actuator/configprops`.
        None => "{\"activeProfiles\":[],\"propertySources\":[]}".to_owned(),
    };
    (StatusCode::OK, [(CONTENT_TYPE, "application/json")], body)
}

/// Reloads the configuration files and reports what changed.
///
/// This is Linda's counterpart of Spring Cloud's `/actuator/refresh`: the
/// environment is rebuilt from the attached [`ConfigurationSources`], the winning
/// values are compared with the running ones, configuration properties are
/// re-bound, and [`linda_core::EnvironmentChangeEvent`] reaches the listeners.
/// The response is the refresh payload of
/// [`linda_core::ConfigurationRefresh::to_json`] prefixed with `refreshed`.
///
/// Without configuration sources the endpoint answers `501 Not Implemented`
/// instead of pretending a reload happened, and a reload that fails (a malformed
/// file, for instance) answers `500` leaving the previous environment in place.
async fn refresh_endpoint(State(actuator): State<Actuator>) -> Response {
    let (Some(context), Some(sources)) = (
        actuator.application_context(),
        actuator.configuration_sources(),
    ) else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            [(CONTENT_TYPE, "application/json")],
            "{\"message\":\"no configuration sources are attached to the actuator\"}",
        )
            .into_response();
    };
    match context.refresh_configuration(sources) {
        Ok(refresh) => {
            // Counting is best effort: a metric name owned by another metric type
            // must not hide a reload that already happened.
            let _ = actuator
                .metrics_registry()
                .increment(CONFIG_REFRESH_TOTAL_METRIC);
            let payload = refresh.to_json();
            let body = format!("{{\"refreshed\":true,{}", &payload[1..]);
            (StatusCode::OK, [(CONTENT_TYPE, "application/json")], body).into_response()
        }
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(CONTENT_TYPE, "application/json")],
            format!(
                "{{\"refreshed\":false,\"error\":{}}}",
                json_string_literal(&error.to_string())
            ),
        )
            .into_response(),
    }
}

/// Lists every event type the context bus has seen, with live listener counts.
///
/// This endpoint is a Linda extension: Spring Boot has no equivalent, and the
/// numbers come from [`EventBus::published_events`](linda_core::EventBus::published_events).
/// Without an attached context it serves an empty list.
async fn events_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let events = actuator
        .application_context()
        .map(|context| {
            context
                .event_bus()
                .published_events()
                .into_iter()
                .map(|description| EventDescription {
                    type_name: description.type_name,
                    listeners: description.listeners,
                    publications: description.publications,
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    (StatusCode::OK, Json(EventsResponse { events }))
}

/// Reports the conditions evaluated while configuring the application.
///
/// `condition` is the requirement, `message` the observed state, and entries are
/// grouped by the name they were recorded under (an auto-configuration, a bean, or
/// the condition type). Without an attached context the report is empty.
///
/// Spring Boot's payload also carries `unconditionalClasses`; Linda always leaves it
/// empty because every reported evaluation went through a condition — an
/// unconditional configuration shows up as a positive match with no requirement.
async fn conditions_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let mut positive_matches = BTreeMap::new();
    let mut negative_matches = BTreeMap::new();
    if let Some(context) = actuator.application_context() {
        let report = context.conditions();
        for entry in report.positive_matches() {
            let matched = condition_match(&entry);
            positive_matches
                .entry(entry.name)
                .or_insert_with(Vec::new)
                .push(matched);
        }
        for entry in report.negative_matches() {
            let matched = condition_match(&entry);
            negative_matches
                .entry(entry.name)
                .or_insert_with(Vec::new)
                .push(matched);
        }
    }
    let context = ConditionsContext {
        positive_matches,
        negative_matches,
        unconditional_classes: Vec::new(),
    };
    (
        StatusCode::OK,
        Json(ConditionsResponse {
            contexts: BTreeMap::from([("application".to_owned(), context)]),
        }),
    )
}

fn condition_match(entry: &linda_core::ConditionEntry) -> ConditionMatch {
    ConditionMatch {
        condition: entry.condition.clone(),
        message: entry.message.clone(),
    }
}

/// Lists every level and the configured loggers, plus `ROOT`.
///
/// The names are the registry targets, which may be Rust module paths. Only
/// explicitly configured targets appear, plus `ROOT` for the default level, and
/// the map is sorted by name.
async fn loggers_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let registry = actuator.log_registry();
    let mut loggers = BTreeMap::new();
    loggers.insert("ROOT".to_owned(), logger_description(&registry, "ROOT"));
    for (target, _) in registry.targets() {
        loggers.insert(target.clone(), logger_description(&registry, &target));
    }
    (
        StatusCode::OK,
        Json(LoggersResponse {
            levels: LogLevel::ALL.iter().map(|level| level.as_str()).collect(),
            loggers,
        }),
    )
}

/// Serves one logger, configured or not.
///
/// Unlike Spring Boot, an unknown name is not a 404: Linda resolves any target
/// through the hierarchy and reports its effective level, which is more useful
/// when targets are module paths created lazily by the macros.
async fn logger_endpoint(
    State(actuator): State<Actuator>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    let registry = actuator.log_registry();
    (StatusCode::OK, Json(logger_description(&registry, &name)))
}

/// Query of `/actuator/logfile`.
#[derive(Debug, Deserialize)]
struct LogfileQuery {
    /// How many trailing lines to return; the tail when absent.
    #[serde(default)]
    lines: Option<usize>,
    /// `json` or `text`; the `Accept` header decides when absent.
    #[serde(default)]
    format: Option<String>,
}

/// What `/actuator/logfile` returns as JSON.
#[derive(Debug, Serialize)]
struct LogfileResponse {
    path: String,
    /// Size of the file on disk, in bytes.
    size: u64,
    /// Lines the file holds, as far as this response read it.
    lines: usize,
    /// Lines in `content`.
    returned: usize,
    /// Whether `content` leaves older lines out, by request or by size.
    truncated: bool,
    content: String,
}

/// Bytes of the log file a response will carry when no `lines` is asked for.
///
/// A log file grows without bound, and an endpoint that streams it whole is one
/// `curl` away from filling a terminal; the tail plus the counters is what is
/// actually read, and `?lines=<n>` overrides the cap.
const LOGFILE_LIMIT_BYTES: usize = 1024 * 1024;

/// Serves the log file the registry writes to, as text or as JSON.
///
/// `GET /actuator/logfile` returns the tail of the file — at most
/// [`LOGFILE_LIMIT_BYTES`] unless `?lines=<n>` asks for exactly the last `n`
/// lines — and `Accept: application/json` (or `?format=json`) adds the path, the
/// size, and whether anything was left out. Without a file — no
/// `logging.file.name` and no `install_file_sink` — it answers `404`, like
/// `/actuator/qr` without a URL.
/// Reads the tail of a log file without loading the whole file into memory.
fn read_log_tail(path: &std::path::Path) -> std::io::Result<(u64, String, usize)> {
    use std::collections::VecDeque;
    use std::fs::File;
    use std::io::Read;

    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    const WINDOW: usize = LOGFILE_LIMIT_BYTES + 64 * 1024;
    let mut tail: VecDeque<u8> = VecDeque::with_capacity(WINDOW);
    let mut buffer = [0u8; 64 * 1024];
    let mut newlines: u64 = 0;
    let mut last_byte: Option<u8> = None;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        for &byte in &buffer[..read] {
            if byte == b'\n' {
                newlines += 1;
            }
            last_byte = Some(byte);
            tail.push_back(byte);
            if tail.len() > WINDOW {
                tail.pop_front();
            }
        }
    }
    let total_lines = if size == 0 {
        0
    } else if last_byte == Some(b'\n') {
        newlines as usize
    } else {
        newlines as usize + 1
    };
    let bytes: Vec<u8> = tail.into_iter().collect();
    Ok((
        size,
        String::from_utf8_lossy(&bytes).into_owned(),
        total_lines,
    ))
}

async fn logfile_endpoint(
    State(actuator): State<Actuator>,
    Query(query): Query<LogfileQuery>,
    headers: HeaderMap,
) -> Response {
    // An explicit `format` decides on its own; the header only speaks when the
    // query string is silent, exactly like `/actuator/qr`.
    let format = query
        .format
        .as_deref()
        .map(|format| format.to_ascii_lowercase());
    let wants_json = match format.as_deref() {
        Some("json") => true,
        Some(_) => false,
        None => headers
            .get(ACCEPT)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|accept| accept.contains("application/json")),
    };
    let Some(path) = actuator.log_registry().log_file() else {
        return (
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, "application/json")],
            "{\"message\":\"no log file: set `logging.file.name` or call `LogRegistry::install_file_sink`\"}",
        )
            .into_response();
    };
    let (size, contents, total_lines) = match read_log_tail(&path) {
        Ok(value) => value,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "message": format!("cannot read the log file: {error}"),
                    "path": path.display().to_string(),
                })),
            )
                .into_response()
        }
    };
    let (content, returned, _total, truncated) = tail_lines(&contents, query.lines);
    if wants_json {
        return (
            StatusCode::OK,
            [(CACHE_CONTROL, "no-store")],
            Json(LogfileResponse {
                path: path.display().to_string(),
                size,
                lines: total_lines,
                returned,
                truncated,
                content,
            }),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, "text/plain; charset=utf-8"),
            (CACHE_CONTROL, "no-store"),
        ],
        content,
    )
        .into_response()
}

/// The last `lines` lines of `contents`, or its tail within the size cap.
///
/// Returns the text, how many lines it holds, how many lines the file holds, and
/// whether anything was left out. A `lines` of `0` is an empty body, which is a
/// valid way to ask for just the counters.
fn tail_lines(contents: &str, lines: Option<usize>) -> (String, usize, usize, bool) {
    let total = contents.lines().count();
    if let Some(wanted) = lines {
        if wanted >= total {
            return (contents.to_owned(), total, total, false);
        }
        let kept = contents
            .lines()
            .skip(total - wanted)
            .collect::<Vec<_>>()
            .join("\n");
        let returned = wanted.min(total);
        let kept = if returned == 0 {
            kept
        } else {
            format!("{kept}\n")
        };
        return (kept, returned, total, true);
    }
    if contents.len() <= LOGFILE_LIMIT_BYTES {
        return (contents.to_owned(), total, total, false);
    }
    // Cut at the first line break inside the window, so the body starts where a
    // line starts and no record arrives half-written.
    let window = &contents[contents.len() - LOGFILE_LIMIT_BYTES..];
    let kept = match window.find('\n') {
        Some(index) => &window[index + 1..],
        None => window,
    };
    let count = kept.lines().count();
    (kept.to_owned(), count, total, true)
}

/// Query of `/actuator/httpexchanges`.
#[derive(Debug, Deserialize)]
struct HttpExchangesQuery {
    /// How many recent exchanges to return; 50 when absent.
    #[serde(default)]
    limit: Option<usize>,
}

/// How many exchanges the endpoint returns without a `limit`.
const HTTP_EXCHANGES_DEFAULT_LIMIT: usize = 50;

/// Serves the recorded exchanges, newest first.
///
/// The names follow Spring Boot's `/actuator/httpexchanges`: `timestamp`,
/// `timeTaken` (an ISO-8601 duration), `method`, `uri`, and the status of the
/// response. Linda adds the millisecond and microsecond numbers — `timestampMillis`
/// and `durationMicros` — so a client does not have to parse the strings, and
/// reports the recorder's own state (`capacity`, `recorded`, `dropped`, `errors`)
/// because a bounded buffer that silently lost exchanges would be misleading.
///
/// Headers travel as ordered `{"name","value"}` pairs, not as an object: HTTP
/// allows the same name twice, and a map would keep only one of them. Values whose
/// name looks like a credential arrive already masked.
///
/// Without a recorder — no [`Actuator::with_exchange_recording`], or a
/// `record_exchanges` that was never applied — the endpoint answers `404` saying
/// how to turn it on, like `/actuator/qr` without an address.
async fn httpexchanges_endpoint(
    State(actuator): State<Actuator>,
    Query(query): Query<HttpExchangesQuery>,
) -> Response {
    let Some(recorder) = actuator.exchange_recorder() else {
        return (
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, "application/json")],
            "{\"message\":\"no exchange recording: call `Actuator::with_exchange_recording` and apply `record_exchanges` to the router\"}",
        )
            .into_response();
    };
    let limit = query.limit.unwrap_or(HTTP_EXCHANGES_DEFAULT_LIMIT);
    let (errors, successes) = recorder.error_counts();
    let mut exchanges = Vec::with_capacity(limit.min(recorder.len()));
    for exchange in recorder.latest(limit) {
        // Read what needs a borrow first: the fields below are moved into the
        // document, and a partially moved exchange can no longer be borrowed whole.
        let timestamp = exchange.timestamp();
        let time_taken = exchange.duration_iso8601();
        let duration_millis = exchange.duration_millis();
        let is_error = exchange.is_error();
        let request_headers = header_pairs(&exchange.request_headers);
        let response_headers = header_pairs(&exchange.response_headers);
        exchanges.push(serde_json::json!({
            "timestamp": timestamp,
            "timestampMillis": exchange.timestamp_millis,
            "method": exchange.method,
            "uri": exchange.uri,
            "status": exchange.status,
            "error": is_error,
            "timeTaken": time_taken,
            "durationMillis": duration_millis,
            "durationMicros": exchange.duration_micros,
            "requestHeaders": request_headers,
            "responseHeaders": response_headers,
        }));
    }
    (
        StatusCode::OK,
        [(CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({
            "capacity": recorder.capacity(),
            "recorded": recorder.len(),
            "dropped": recorder.dropped(),
            "errors": errors,
            "successes": successes,
            "returned": exchanges.len(),
            "exchanges": exchanges,
        })),
    )
        .into_response()
}

/// Headers as ordered `{"name","value"}` pairs.
fn header_pairs(headers: &[(String, String)]) -> Vec<serde_json::Value> {
    headers
        .iter()
        .map(|(name, value)| serde_json::json!({ "name": name, "value": value }))
        .collect()
}

/// Changes the level of one logger, or clears it when `configuredLevel` is null.
///
/// Answers `204 No Content` on success and `400` with `{"error":..., "level":...}`
/// when the level is not one of `TRACE`, `DEBUG`, `INFO`, `WARN`, `ERROR`, or
/// `OFF`. `ROOT` configures the default level, and clearing it restores `INFO`.
async fn configure_logger_endpoint(
    State(actuator): State<Actuator>,
    Path(name): Path<String>,
    payload: Result<Json<ConfigureLoggerRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode, (StatusCode, Json<serde_json::Value>)> {
    let Json(payload) = payload.map_err(|rejection| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "invalid request body",
                "message": rejection.body_text(),
            })),
        )
    })?;
    let registry = actuator.log_registry();
    match payload.configured_level {
        None => {
            registry.reset_level(&name);
        }
        Some(level) => match level.parse::<LogLevel>() {
            Ok(level) => registry.set_level(&name, level),
            Err(_) => {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({
                        "error": "unknown log level",
                        "level": level,
                        "levels": LogLevel::ALL.map(|level| level.as_str()),
                    })),
                ))
            }
        },
    }
    Ok(StatusCode::NO_CONTENT)
}

fn logger_description(registry: &LogRegistry, name: &str) -> LoggerDescription {
    LoggerDescription {
        configured_level: registry.configured_level(name).map(LogLevel::as_str),
        effective_level: registry.level_for(name).as_str(),
    }
}

/// Lists the jobs registered on the context scheduler.
///
/// This endpoint is a Linda extension; Spring Boot leaves scheduling
/// introspection to Quartz. Without an attached context it serves an empty list.
async fn jobs_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    let jobs = actuator
        .application_context()
        .map(|context| {
            context
                .scheduler()
                .descriptions()
                .into_iter()
                .map(job_description)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    (StatusCode::OK, Json(JobsResponse { jobs }))
}

/// What an operator asked a job to do; every one of them answers with the job as
/// it stands after the call, so a client can update its row without a second read.
type JobAction = (StatusCode, Json<serde_json::Value>);

/// Fails an action with the same shape the other Linda endpoints use: an `error`
/// explaining what could not be done.
fn job_action_error(status: StatusCode, error: String) -> JobAction {
    (status, Json(serde_json::json!({ "error": error })))
}

/// Runs the action against the context scheduler and reads the job back.
///
/// Without a context there is no scheduler to act on, which is `501` — the same
/// answer `/actuator/caches/{name}` gives without a cache manager. An unknown name
/// is `404`, and a missing Tokio runtime is a `500` naming that reason rather than
/// a panic.
fn job_action(
    actuator: &Actuator,
    name: &str,
    action: impl Fn(&linda_core::JobScheduler) -> Result<(), linda_core::ScheduleError>,
) -> JobAction {
    let Some(context) = actuator.application_context() else {
        return job_action_error(
            StatusCode::NOT_IMPLEMENTED,
            "no application context".to_owned(),
        );
    };
    let scheduler = context.scheduler();
    if let Err(error) = action(scheduler) {
        let status = match error {
            linda_core::ScheduleError::UnknownJob(_) => StatusCode::NOT_FOUND,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        return job_action_error(status, error.to_string());
    }
    match scheduler.description_of(name) {
        Some(description) => (
            StatusCode::OK,
            Json(
                serde_json::to_value(job_description(description))
                    .unwrap_or_else(|_| serde_json::json!({ "name": name })),
            ),
        ),
        // The job was cancelled between the action and the read; `202` is the
        // honest answer, because the action did happen.
        None => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({ "name": name, "state": "removed" })),
        ),
    }
}

/// `GET /actuator/jobs/{name}`: the same row the listing publishes, one job.
///
/// The listing is a board; this is the read an operator does about one job, and it
/// is answered from the same snapshot, so a row cannot disagree with the detail.
/// An unknown name is a `404` naming it, and no context a `501` — the same answers
/// the control routes give.
async fn job_endpoint(State(actuator): State<Actuator>, Path(name): Path<String>) -> JobAction {
    let Some(context) = actuator.application_context() else {
        return job_action_error(
            StatusCode::NOT_IMPLEMENTED,
            "no application context".to_owned(),
        );
    };
    match context.scheduler().description_of(&name) {
        Some(description) => (
            StatusCode::OK,
            Json(
                serde_json::to_value(job_description(description))
                    .unwrap_or_else(|_| serde_json::json!({ "name": name })),
            ),
        ),
        None => job_action_error(
            StatusCode::NOT_FOUND,
            format!("no job named `{name}` is registered"),
        ),
    }
}

/// `POST /actuator/jobs/{name}/run`: runs the job once, outside its cadence.
async fn run_job_endpoint(State(actuator): State<Actuator>, Path(name): Path<String>) -> JobAction {
    job_action(&actuator, &name, |scheduler| scheduler.run_now(&name))
}

/// `POST /actuator/jobs/{name}/pause`: parks the job, keeping it visible.
async fn pause_job_endpoint(
    State(actuator): State<Actuator>,
    Path(name): Path<String>,
) -> JobAction {
    job_action(&actuator, &name, |scheduler| {
        scheduler.pause(&name).map(|_| ())
    })
}

/// `POST /actuator/jobs/{name}/resume`: puts a parked job back on its cadence.
async fn resume_job_endpoint(
    State(actuator): State<Actuator>,
    Path(name): Path<String>,
) -> JobAction {
    job_action(&actuator, &name, |scheduler| {
        scheduler.resume(&name).map(|_| ())
    })
}

fn job_description(job: linda_core::JobDescription) -> JobDescription {
    // A cron job answers "when does this run next?" with the expression's next
    // occurrence, which is a fact about the expression rather than about the job's
    // history; the fixed timings do not publish it, because their next run is
    // measured from the previous one and is not known from a snapshot.
    let next_run = job
        .timing
        .cron_expression()
        .and_then(|expression| expression.next_after(std::time::SystemTime::now()));
    JobDescription {
        name: job.name,
        timing: job.timing.kind(),
        overridden: job.overridden,
        interval_millis: job.timing.period().map(|period| period.as_millis() as u64),
        cron: job
            .timing
            .cron_expression()
            .map(|expression| expression.expression().to_owned()),
        zone: job
            .timing
            .cron_expression()
            .and_then(|expression| expression.zone().offset()),
        timeout_millis: job.timeout.map(|timeout| timeout.as_millis() as u64),
        max_attempts: job.retry.max_attempts,
        backoff_millis: job.retry.backoff.as_millis() as u64,
        backoff_multiplier: job.retry.multiplier,
        next_run: next_run.map(linda_core::exchange::format_timestamp_of),
        next_run_millis: next_run.map(linda_core::exchange::millis_of_system_time),
        initial_delay_millis: job.initial_delay.as_millis() as u64,
        state: job.state.as_str(),
        in_flight: job.in_flight,
        executions: job.executions,
        failures: job.failures,
        last_duration_millis: job
            .last_duration
            .map(|duration| duration.as_millis() as u64),
        last_error: job.last_error,
        runs: job.history.iter().map(job_run_description).collect(),
    }
}

/// Renders one run of the history: the instant in both spellings, like `nextRun`,
/// so a client can read the date without parsing it.
fn job_run_description(run: &linda_core::JobRun) -> JobRunDescription {
    JobRunDescription {
        started: linda_core::exchange::format_timestamp_of(run.started),
        started_millis: linda_core::exchange::millis_of_system_time(run.started),
        duration_millis: run.duration.as_millis() as u64,
        error: run.error.clone(),
    }
}

fn bean_description(definition: BeanDefinition) -> BeanDescription {
    BeanDescription {
        name: definition.name,
        type_name: definition.type_name,
        scope: "singleton",
        dependencies: definition.dependencies,
    }
}

/// Renders one binding: every environment key under its prefix, masked when the
/// key looks like a credential. A root-level binding (empty prefix) reports the
/// whole environment, which is what a prefix-less struct consumes.
/// Turns one core description into the payload `/actuator/caches` serves.
fn cache_description(description: CacheDescription) -> CacheDescriptionJson {
    let statistics = description.statistics;
    CacheDescriptionJson {
        name: description.name,
        value_type: description.value_type,
        entries: description.entries,
        ttl_seconds: description.ttl.map(|ttl| ttl.as_secs_f64()),
        max_entries: description.max_entries,
        statistics: CacheStatisticsJson {
            hits: statistics.hits,
            misses: statistics.misses,
            puts: statistics.puts,
            evictions: statistics.evictions,
            expirations: statistics.expirations,
            removals: statistics.removals,
            clears: statistics.clears,
            requests: statistics.requests(),
            hit_ratio: statistics.hit_ratio(),
        },
    }
}

fn configuration_description(
    binding: &ConfigurationPropertiesBinding,
    properties: &BTreeMap<String, String>,
) -> ConfigurationPropertiesDescription {
    let expected = if binding.prefix.is_empty() {
        String::new()
    } else {
        format!("{}.", binding.prefix)
    };
    let properties = properties
        .iter()
        .filter(|(key, _)| expected.is_empty() || key.starts_with(&expected))
        .map(|(key, value)| (key.clone(), masked_value(key, value)))
        .collect();
    ConfigurationPropertiesDescription {
        prefix: binding.prefix.clone(),
        type_name: binding.type_name,
        properties,
    }
}

async fn info_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(
            actuator
                .info
                .snapshot_with_spring(&actuator.active_profiles),
        ),
    )
}

async fn metrics_index_endpoint(State(actuator): State<Actuator>) -> Response {
    (
        StatusCode::OK,
        [(CONTENT_TYPE, "application/json")],
        actuator.metrics.names_json(),
    )
        .into_response()
}

async fn metric_endpoint(
    State(actuator): State<Actuator>,
    Path(name): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    let tags = match parse_metric_tags(query.as_deref().unwrap_or_default()) {
        Ok(tags) => tags,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                [(CONTENT_TYPE, "application/json")],
                Json(serde_json::json!({
                    "error": error.to_string(),
                    "query": query,
                    "expected": "tag=key:value, once per key",
                })),
            )
                .into_response();
        }
    };
    // A filter that matches no series and a name nobody registered are the same
    // answer: «nothing measures that», which is the `404` Spring Boot returns too.
    match actuator.metrics.metric_with(&name, &tags) {
        Some(metric) => (
            StatusCode::OK,
            [(CONTENT_TYPE, "application/json")],
            metric.to_json(),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(UnknownMetric {
                error: "unknown metric",
                name: &name,
            }),
        )
            .into_response(),
    }
}

async fn metrics_endpoint(State(actuator): State<Actuator>) -> impl IntoResponse {
    (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        actuator.metrics.render_prometheus(),
    )
}

/// Query string of `/actuator/qr`: `format` picks the rendering — `svg` (the
/// default), `png` for a raster image, or `json` for the document plus the
/// address it encodes.
#[derive(Debug, Deserialize)]
struct QrQuery {
    #[serde(default)]
    format: Option<String>,
}

/// Draws the URL of [`Actuator::qr_target`] as an image.
///
/// The response is an SVG by default, so a dashboard can point an `<img>` at it
/// and a browser shows it without any client-side encoder. `format=png` serves
/// the raster rendering instead — what an API client, a beacon, or a print
/// pipeline wants — and `format=json`, or an `Accept: application/json` header,
/// returns the SVG next to the address it encodes, which is what a caption or an
/// offline copy needs. An explicit `format` wins over the `Accept` header, and an
/// unknown one falls back to the SVG. A missing target is a `404` — there is
/// nothing to draw — while an unencodable URL is the only `500`, because it means
/// the address is too long for the supported versions.
async fn qr_endpoint(
    State(actuator): State<Actuator>,
    Query(query): Query<QrQuery>,
    headers: HeaderMap,
) -> Response {
    let format = query
        .format
        .as_deref()
        .map(|format| format.to_ascii_lowercase());
    // An explicit `format` decides on its own; the header only speaks when the
    // query string is silent.
    let wants_json = match format.as_deref() {
        Some("json") => true,
        Some(_) => false,
        None => headers
            .get(ACCEPT)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|accept| accept.contains("application/json")),
    };
    let wants_png = format.as_deref() == Some("png");
    let Some(url) = actuator.qr_target() else {
        return (
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, "application/json")],
            "{\"message\":\"no qr target: call `Actuator::with_qr_url` or set `server.address`\"}",
        )
            .into_response();
    };
    match encode_qr(&url) {
        Ok(code) => {
            let svg = code.to_svg_with_title(8, false, &url);
            if wants_png {
                (
                    StatusCode::OK,
                    [(CONTENT_TYPE, "image/png"), (CACHE_CONTROL, "no-store")],
                    code.to_png(8, false),
                )
                    .into_response()
            } else if wants_json {
                (
                    StatusCode::OK,
                    [(CONTENT_TYPE, "application/json")],
                    format!(
                        "{{\"url\":{},\"svg\":{}}}",
                        json_string_literal(&url),
                        json_string_literal(&svg)
                    ),
                )
                    .into_response()
            } else {
                (
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
                        (CACHE_CONTROL, "no-store"),
                    ],
                    svg,
                )
                    .into_response()
            }
        }
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(CONTENT_TYPE, "application/json")],
            format!(
                "{{\"error\":{},\"url\":{}}}",
                json_string_literal(&error.to_string()),
                json_string_literal(&url)
            ),
        )
            .into_response(),
    }
}

/// Initializes a formatted `tracing` subscriber using `RUST_LOG` or `info`.
pub fn init_tracing() -> Result<(), Box<dyn Error + Send + Sync>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::util::SubscriberInitExt::try_init(
        tracing_subscriber::fmt().with_env_filter(filter),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http::Request;
    use http_body_util::BodyExt;
    use linda_core::health::HealthGroups;
    use linda_core::StartupStep;
    use tower::ServiceExt;

    struct UnhealthyDatabase;

    #[async_trait::async_trait]
    impl HealthCheck for UnhealthyDatabase {
        fn name(&self) -> &'static str {
            "database"
        }

        async fn check(&self) -> Result<(), String> {
            Err("private-db.internal:5432 password=example".to_owned())
        }
    }

    /// The other half of a group: an indicator that answers `UP`.
    struct HealthyCache;

    #[async_trait::async_trait]
    impl HealthCheck for HealthyCache {
        fn name(&self) -> &'static str {
            "cache"
        }

        async fn check(&self) -> Result<(), String> {
            Ok(())
        }
    }

    async fn get_health(actuator: &Actuator) -> (StatusCode, String) {
        get_endpoint(actuator, "/actuator/health").await
    }

    /// Sends a request with `method` through the actuator router, no body.
    async fn request_endpoint(
        actuator: &Actuator,
        method: &str,
        path: &str,
    ) -> (StatusCode, String) {
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    /// Sends a `DELETE` through the actuator router, mirroring `get_endpoint`.
    async fn delete_endpoint(actuator: &Actuator, path: &str) -> (StatusCode, String) {
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(path)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    /// Posts a JSON body through the actuator router, mirroring `get_endpoint`.
    async fn post_endpoint(
        actuator: &Actuator,
        path: &str,
        body: serde_json::Value,
    ) -> (StatusCode, String) {
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .expect("request"),
            )
            .await
            .expect("response");
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    async fn get_endpoint(actuator: &Actuator, path: &str) -> (StatusCode, String) {
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri(path)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn health_endpoint_returns_up_by_default() {
        let response = Actuator::new()
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator/health")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn health_endpoint_hides_diagnostic_details_by_default() {
        let actuator = Actuator::new();
        actuator
            .health_registry()
            .register(UnhealthyDatabase)
            .expect("register health check");

        let (status, body) = get_health(&actuator).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(!body.contains("private-db.internal"));
        assert!(!body.contains("password=example"));
        assert!(!body.contains("details"));
    }

    #[tokio::test]
    async fn health_endpoint_exposes_details_only_when_enabled() {
        let actuator = Actuator::new().expose_health_details(true);
        actuator
            .health_registry()
            .register(UnhealthyDatabase)
            .expect("register health check");

        let (status, body) = get_health(&actuator).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains("private-db.internal:5432 password=example"));
    }

    #[tokio::test]
    async fn liveness_stays_up_while_readiness_reports_dependency_failure() {
        let actuator = Actuator::new()
            .with_health_check(UnhealthyDatabase)
            .expect("register database health check");

        let (liveness_status, liveness_body) =
            get_endpoint(&actuator, "/actuator/health/liveness").await;
        let (readiness_status, _) = get_endpoint(&actuator, "/actuator/health/readiness").await;

        assert_eq!(liveness_status, StatusCode::OK);
        assert!(liveness_body.contains("\"status\":\"UP\""));
        assert_eq!(readiness_status, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn the_aggregate_announces_the_groups_named_under_it() {
        let (status, body) = get_health(&Actuator::new()).await;

        assert_eq!(status, StatusCode::OK);
        // The two standard probes, so the names of the routes a client can read
        // travel with the report itself instead of being guessed.
        assert!(
            body.contains("\"groups\":[\"liveness\",\"readiness\"]"),
            "{body}"
        );
    }

    #[tokio::test]
    async fn a_group_reports_only_the_indicators_it_includes() {
        let actuator = Actuator::new()
            .with_health_check(HealthyCache)
            .expect("register cache health check")
            .with_health_check(UnhealthyDatabase)
            .expect("register database health check")
            .with_health_group(HealthGroup::new("cache").with_include("cache"))
            .expect("register cache group");

        let (aggregate_status, aggregate_body) = get_health(&actuator).await;
        let (group_status, group_body) = get_endpoint(&actuator, "/actuator/health/cache").await;

        // The application as a whole is down because of the database, and the probe
        // that only asks about the cache is not.
        assert_eq!(aggregate_status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(aggregate_body.contains("\"database\""));
        assert_eq!(group_status, StatusCode::OK);
        assert!(group_body.contains("\"status\":\"UP\""));
        assert!(group_body.contains("\"cache\""));
        assert!(!group_body.contains("\"database\""), "{group_body}");
    }

    #[tokio::test]
    async fn a_group_broken_by_one_of_its_indicators_answers_503() {
        let actuator = Actuator::new()
            .with_health_check(UnhealthyDatabase)
            .expect("register database health check")
            .with_health_group(HealthGroup::new("database").with_include("database"))
            .expect("register database group");

        let (status, body) = get_endpoint(&actuator, "/actuator/health/database").await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains("\"status\":\"DOWN\""));
    }

    #[tokio::test]
    async fn a_group_keeps_its_details_hidden_until_they_are_enabled() {
        let actuator = Actuator::new()
            .with_health_check(UnhealthyDatabase)
            .expect("register database health check")
            .with_health_group(
                HealthGroup::new("database")
                    .with_include("database")
                    .with_show_details(true),
            )
            .expect("register database group");

        let (_, detailed) = get_endpoint(&actuator, "/actuator/health/database").await;
        let (_, aggregate) = get_health(&actuator).await;

        // A probe may show its diagnostics even when the aggregate hides them, which
        // is the point of deciding it per group.
        assert!(detailed.contains("private-db.internal:5432"), "{detailed}");
        assert!(!aggregate.contains("private-db.internal:5432"));
    }

    #[tokio::test]
    async fn a_group_without_components_shows_nothing_but_its_status() {
        let actuator = Actuator::new()
            .with_health_check(UnhealthyDatabase)
            .expect("register database health check")
            // The switches come first: `with_health_settings` replaces the whole
            // configuration, groups included.
            .with_health_settings(HealthSettings::default().with_show_components(false))
            .with_health_group(HealthGroup::new("database").with_include("database"))
            .expect("register database group");

        let (status, body) = get_endpoint(&actuator, "/actuator/health/database").await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body, "{\"status\":\"DOWN\",\"components\":{}}");
    }

    #[tokio::test]
    async fn a_group_nobody_configured_is_not_a_route() {
        let (status, _) = get_endpoint(&Actuator::new(), "/actuator/health/ghost").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn instrumented_router_records_request_count_and_duration() {
        let actuator = Actuator::new();
        let application = Router::new().route("/ok", get(|| async { "ok" }));
        let application = actuator
            .instrument_router(application)
            .expect("instrument application router");
        let response = application
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/ok")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let missing = application
            .oneshot(
                Request::builder()
                    .uri("/missing")
                    .body(Body::empty())
                    .expect("missing request"),
            )
            .await
            .expect("missing response");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        let rendered = actuator.metrics_registry().render_prometheus();
        // The route template of the request that matched, and `none` for the one
        // that matched nothing — every request is counted, and the label says which
        // question the count answers.
        assert!(
            rendered.contains(
                "linda_http_requests_total{method=\"GET\",status=\"200\",uri=\"/ok\"} 1\n"
            ),
            "{rendered}"
        );
        assert!(
            rendered.contains(
                "linda_http_requests_total{method=\"GET\",status=\"404\",uri=\"none\"} 1\n"
            ),
            "{rendered}"
        );
        assert!(rendered.contains(
            "linda_http_request_duration_seconds_count{method=\"GET\",status=\"200\",uri=\"/ok\"} 1\n"
        ));
        assert!(rendered.contains("linda_http_request_duration_seconds_bucket{method=\"GET\",status=\"200\",uri=\"/ok\",le=\"+Inf\"} 1\n"));
    }

    #[tokio::test]
    async fn the_http_metric_labels_stop_at_the_configured_uri_limit() {
        let actuator = Actuator::new().with_http_metric_uri_limit(1);
        let application = Router::new()
            .route("/one", get(|| async { "one" }))
            .route("/two", get(|| async { "two" }));
        let application = actuator
            .instrument_router(application)
            .expect("instrument application router");
        for path in ["/one", "/two", "/two"] {
            let response = application
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(path)
                        .body(Body::empty())
                        .expect("request"),
                )
                .await
                .expect("response");
            assert_eq!(response.status(), StatusCode::OK);
        }

        // The first template took the only slot; the rest is one series, so a route
        // that appears later cannot grow the label without bound.
        let all = actuator
            .metrics_registry()
            .metric(HTTP_REQUESTS_TOTAL_METRIC)
            .expect("the counter");
        assert_eq!(all.measurements[0].value, 3.0);
        assert!(all.available_tags.iter().any(|tag| tag.tag == HTTP_URI_TAG
            && tag.values == vec!["/one".to_owned(), HTTP_OTHER_URI.to_owned()]));
    }

    #[tokio::test]
    async fn the_http_metric_uri_tag_can_be_turned_off() {
        let actuator = Actuator::new().with_http_metric_uri_limit(0);
        let application = Router::new().route("/ok", get(|| async { "ok" }));
        let application = actuator
            .instrument_router(application)
            .expect("instrument application router");
        application
            .oneshot(
                Request::builder()
                    .uri("/ok")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        let rendered = actuator.metrics_registry().render_prometheus();
        assert!(
            rendered.contains("linda_http_requests_total{method=\"GET\",status=\"200\"} 1\n"),
            "{rendered}"
        );
        assert!(!rendered.contains("uri="));
    }

    #[test]
    fn rejects_conflicting_http_metric_types_without_partial_registration() {
        let actuator = Actuator::new();
        actuator
            .metrics_registry()
            .set_gauge(HTTP_REQUEST_DURATION_SECONDS_METRIC, 1.0)
            .expect("register conflicting gauge");

        let result = actuator.instrument_router(Router::new());

        assert!(matches!(
            result,
            Err(MetricError::TypeConflict(name))
                if name == HTTP_REQUEST_DURATION_SECONDS_METRIC
        ));
        assert!(!actuator
            .metrics_registry()
            .render_prometheus()
            .contains(HTTP_REQUESTS_TOTAL_METRIC));
    }

    #[tokio::test]
    async fn prometheus_endpoint_exposes_registered_metrics() {
        let actuator = Actuator::new();
        actuator
            .metrics_registry()
            .increment("linda_jobs_total")
            .expect("counter");
        actuator
            .metrics_registry()
            .observe("linda_job_duration_seconds", 0.125)
            .expect("histogram observation");
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator/prometheus")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        let body = String::from_utf8_lossy(&body);
        assert!(body.contains("linda_jobs_total 1"));
        assert!(body.contains("# TYPE linda_job_duration_seconds histogram"));
        assert!(body.contains("linda_job_duration_seconds_bucket{le=\"0.25\"} 1"));
        assert!(
            body.contains("linda_job_duration_seconds_created 0"),
            "histograms carry an OpenMetrics creation timestamp"
        );
        assert!(body.contains("linda_job_duration_seconds_sum 0.125"));
    }

    #[tokio::test]
    async fn info_endpoint_serves_nested_entries_and_the_spring_section() {
        let actuator = Actuator::new()
            .with_info("app.name", "petclinic")
            .expect("insert application name")
            .with_info("app.version", "0.1.0")
            .expect("insert application version")
            .with_info("region", "madrid")
            .expect("insert region")
            .with_active_profiles(["dev", "local"]);

        let (status, body) = get_endpoint(&actuator, "/actuator/info").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.starts_with(
            "{\"app\":{\"name\":\"petclinic\",\"version\":\"0.1.0\"},\"region\":\"madrid\",\"spring\":{"
        ));
        assert!(body.contains("\"profiles\":\"dev,local\""));
        assert!(body.contains("\"uptime\":\"0\""));
        let start_time = body
            .split("\"start-time\":\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("start-time entry");
        let start_time = start_time.parse::<u64>().expect("numeric start time");
        assert!(start_time > 1_600_000_000_000, "epoch milliseconds");
    }

    #[tokio::test]
    async fn info_endpoint_still_reports_spring_without_user_entries() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/info").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"spring\":{"));
        assert!(body.contains("\"profiles\":\"\""));
    }

    #[tokio::test]
    async fn registers_the_uptime_health_indicator() {
        let actuator = Actuator::new()
            .with_uptime_health_check()
            .expect("register uptime health check")
            .with_active_profiles(["prod"]);

        let (status, body) = get_endpoint(&actuator, "/actuator/health").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"uptime\":"));

        let (status, body) = get_endpoint(&actuator, "/actuator/info").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"profiles\":\"prod\""));
    }

    #[tokio::test]
    async fn metrics_endpoint_lists_names_and_serves_spring_style_measurements() {
        let actuator = Actuator::new()
            .with_info("app.name", "petclinic")
            .expect("insert application name");
        actuator
            .metrics_registry()
            .add("linda_jobs_total", 3)
            .expect("counter");
        actuator
            .metrics_registry()
            .set_gauge("linda_queue_depth", 7.5)
            .expect("gauge");
        actuator
            .metrics_registry()
            .observe("linda_job_duration_seconds", 0.125)
            .expect("histogram observation");

        let (status, body) = get_endpoint(&actuator, "/actuator/metrics").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"names\":[\"linda_job_duration_seconds\",\"linda_jobs_total\",\"linda_queue_depth\"]}"
        );

        let (status, body) = get_endpoint(&actuator, "/actuator/metrics/linda_jobs_total").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"name\":\"linda_jobs_total\",\"kind\":\"counter\",\"measurements\":[{\"statistic\":\"COUNT\",\"value\":3.0}]}"
        );

        let (status, body) = get_endpoint(&actuator, "/actuator/metrics/linda_queue_depth").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"name\":\"linda_queue_depth\",\"kind\":\"gauge\",\"measurements\":[{\"statistic\":\"VALUE\",\"value\":7.5}]}"
        );

        let (status, body) =
            get_endpoint(&actuator, "/actuator/metrics/linda_job_duration_seconds").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"name\":\"linda_job_duration_seconds\",\"kind\":\"histogram\",\"measurements\":[{\"statistic\":\"COUNT\",\"value\":1.0},{\"statistic\":\"TOTAL_TIME\",\"value\":0.125},{\"statistic\":\"MAX\",\"value\":0.125}],\"buckets\":[{\"le\":0.005,\"count\":0},{\"le\":0.01,\"count\":0},{\"le\":0.025,\"count\":0},{\"le\":0.05,\"count\":0},{\"le\":0.1,\"count\":0},{\"le\":0.25,\"count\":1},{\"le\":0.5,\"count\":1},{\"le\":1.0,\"count\":1},{\"le\":2.5,\"count\":1},{\"le\":5.0,\"count\":1},{\"le\":10.0,\"count\":1},{\"count\":1}]}"
        );
    }

    #[tokio::test]
    async fn beans_endpoint_describes_the_attached_application_context() {
        let context = ApplicationContext::new(linda_core::Environment::default());
        context
            .register_named::<String>("pet_repository", String::from("pets"))
            .expect("register repository");
        context
            .register_with_dependencies::<u8>("pet_service", 1, ["pet_repository"])
            .expect("register service");
        context.start().expect("start context");
        let actuator = Actuator::new().with_application_context(context);

        let (status, body) = get_endpoint(&actuator, "/actuator/beans").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"beans\":[{\"name\":\"pet_repository\",\"type\":\"alloc::string::String\",\"scope\":\"singleton\",\"dependencies\":[]},{\"name\":\"pet_service\",\"type\":\"u8\",\"scope\":\"singleton\",\"dependencies\":[\"pet_repository\"]}]}"
        );
    }

    #[tokio::test]
    async fn beans_endpoint_is_empty_without_an_application_context() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/beans").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "{\"beans\":[]}");
        assert!(actuator.application_context().is_none());
    }

    #[tokio::test]
    async fn caches_endpoint_describes_every_cache_of_the_context() {
        use linda_core::cache::CacheOptions;
        use std::time::Duration;

        let context = ApplicationContext::new(linda_core::Environment::default());
        let manager = context
            .register(
                CacheManager::new()
                    .with_default_options(CacheOptions::new().with_ttl(Duration::from_secs(60))),
            )
            .expect("register the manager");
        let pets = manager
            .cache_with_options::<String>(
                "pets",
                CacheOptions::new()
                    .with_ttl(Duration::from_secs(60))
                    .with_max_entries(4),
            )
            .expect("cache");
        pets.put("all", "luna".to_owned());
        assert_eq!(pets.get("all").as_deref(), Some("luna"));
        assert_eq!(pets.get("one"), None);

        let actuator = Actuator::new().with_application_context(context);
        let (status, body) = get_endpoint(&actuator, "/actuator/caches").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"name\":\"pets\""), "{body}");
        assert!(body.contains("\"entries\":1"), "{body}");
        assert!(body.contains("\"ttlSeconds\":60.0"), "{body}");
        assert!(body.contains("\"maxEntries\":4"), "{body}");
        assert!(body.contains("\"hits\":1"), "{body}");
        assert!(body.contains("\"misses\":1"), "{body}");
        assert!(body.contains("\"requests\":2"), "{body}");
        assert!(body.contains("\"hitRatio\":0.5"), "{body}");
    }

    #[tokio::test]
    async fn caches_endpoint_is_empty_without_a_manager() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/caches").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "{\"caches\":[]}");
        assert!(actuator.cache_manager().is_none());
    }

    #[tokio::test]
    async fn clearing_a_cache_empties_it_and_counts_the_call() {
        let manager = Arc::new(CacheManager::new());
        manager
            .cache::<String>("pets")
            .expect("cache")
            .put("all", "luna".to_owned());
        let actuator = Actuator::new().with_cache_manager(Arc::clone(&manager));

        let (status, body) = delete_endpoint(&actuator, "/actuator/caches/pets").await;

        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(body, "");
        assert!(manager.get::<String>("pets").expect("cache").is_empty());
        let counter = actuator
            .metrics_registry()
            .snapshot()
            .into_iter()
            .find(|metric| metric.name == CACHE_CLEARS_TOTAL_METRIC)
            .expect("the clear is counted");
        assert!(format!("{counter:?}").contains("1.0"), "{counter:?}");
    }

    #[tokio::test]
    async fn clearing_an_unknown_cache_names_it() {
        let actuator = Actuator::new().with_cache_manager(Arc::new(CacheManager::new()));

        let (status, body) = delete_endpoint(&actuator, "/actuator/caches/absent").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("cache `absent` does not exist"), "{body}");
    }

    #[tokio::test]
    async fn clearing_a_cache_without_a_manager_is_not_implemented() {
        let actuator = Actuator::new();

        let (status, body) = delete_endpoint(&actuator, "/actuator/caches/pets").await;

        assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
        assert!(body.contains("no cache manager"), "{body}");
    }

    #[tokio::test]
    async fn configprops_endpoint_lists_bound_prefixes_and_masks_credentials() {
        use linda_core::{
            ConfigurationProperties, ConfigurationPropertiesError, EnvironmentBuilder,
        };

        struct DatabaseProperties;

        impl ConfigurationProperties for DatabaseProperties {
            const PREFIX: &'static str = "database";

            fn bind_at(
                _environment: &linda_core::Environment,
                _prefix: &str,
            ) -> Result<Self, ConfigurationPropertiesError> {
                Ok(Self)
            }
        }

        struct CacheProperties;

        impl ConfigurationProperties for CacheProperties {
            const PREFIX: &'static str = "cache";

            fn bind_at(
                _environment: &linda_core::Environment,
                _prefix: &str,
            ) -> Result<Self, ConfigurationPropertiesError> {
                Ok(Self)
            }
        }

        let environment = EnvironmentBuilder::new()
            .property("database.url", "postgres://linda@db:5432/linda")
            .property("database.password", "s3cret")
            .property("database.api-key", "abc")
            .property("cache.ttl-seconds", "60")
            .property("server.address", "0.0.0.0:8080")
            .build();
        let context = ApplicationContext::new(environment);
        context
            .register_configuration_properties::<CacheProperties>()
            .expect("bind cache properties");
        context
            .register_configuration_properties::<DatabaseProperties>()
            .expect("bind database properties");
        let actuator = Actuator::new().with_application_context(context);

        let (status, body) = get_endpoint(&actuator, "/actuator/configprops").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"prefix\":\"cache\""));
        assert!(body.contains("\"cache.ttl-seconds\":\"60\""));
        assert!(body.contains("\"database.url\":\"postgres://linda@db:5432/linda\""));
        assert!(body.contains("\"database.password\":\"****\""));
        assert!(body.contains("\"database.api-key\":\"****\""));
        assert!(!body.contains("s3cret"));
        assert!(!body.contains("server.address"));
    }

    #[tokio::test]
    async fn configprops_endpoint_is_empty_without_an_application_context() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/configprops").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "{\"prefixes\":[]}");
    }

    #[tokio::test]
    async fn env_endpoint_attributes_and_masks_properties() {
        use linda_core::EnvironmentBuilder;

        let environment = EnvironmentBuilder::new()
            .profile("dev")
            .property("server.port", "8080")
            .property("database.password", "s3cret")
            .build();
        let context = ApplicationContext::new(environment);
        let actuator = Actuator::new().with_application_context(context);

        let (status, body) = get_endpoint(&actuator, "/actuator/env").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"activeProfiles\":[\"dev\"]"));
        assert!(body.contains("\"name\":\"linda.programmatic\""));
        assert!(
            body.contains("\"server.port\":{\"value\":\"8080\",\"origin\":\"linda.programmatic\"}")
        );
        assert!(body.contains(
            "\"database.password\":{\"value\":\"****\",\"origin\":\"linda.programmatic\"}"
        ));
        assert!(!body.contains("s3cret"));
    }

    /// Configuration files are reported as separate sources, highest precedence
    /// first, which is what turns `/actuator/env` into an origin report.
    #[tokio::test]
    async fn env_endpoint_lists_configuration_files_in_precedence_order() {
        use std::fs;

        let directory = tempfile::tempdir().expect("temporary directory");
        fs::write(
            directory.path().join("application.toml"),
            "server.port = 8000\ndatabase.url = \"file.db\"\n",
        )
        .expect("write base config");
        fs::write(
            directory.path().join("application-dev.toml"),
            "server.port = 8080\n",
        )
        .expect("write profile config");
        let environment = linda_core::Environment::from_directory(directory.path(), ["dev"])
            .expect("environment");
        let context = ApplicationContext::new(environment);
        let actuator = Actuator::new().with_application_context(context);

        let (status, body) = get_endpoint(&actuator, "/actuator/env").await;

        assert_eq!(status, StatusCode::OK);
        let profile = body
            .find("\"name\":\"application-dev.toml\"")
            .expect("profile source");
        let base = body
            .find("\"name\":\"application.toml\"")
            .expect("base source");
        assert!(profile < base, "profile file must come first: {body}");
        assert!(body
            .contains("\"server.port\":{\"value\":\"8080\",\"origin\":\"application-dev.toml\"}"));
        assert!(body
            .contains("\"database.url\":{\"value\":\"file.db\",\"origin\":\"application.toml\"}"));
    }

    #[tokio::test]
    async fn env_endpoint_is_empty_without_an_application_context() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/env").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "{\"activeProfiles\":[],\"propertySources\":[]}");
    }

    #[tokio::test]
    async fn qr_endpoint_draws_the_configured_url_as_svg() {
        let actuator = Actuator::new().with_qr_url("http://192.168.1.20:8080");

        let (status, body) = get_endpoint(&actuator, "/actuator/qr").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(body.contains("<title>http://192.168.1.20:8080</title>"));
        assert!(body.ends_with("</svg>"));
        // One subpath per dark module, so the code is not an empty frame.
        assert!(body.matches("h8v8h-8z").count() > 100);
    }

    #[tokio::test]
    async fn qr_endpoint_answers_json_with_the_document_and_its_target() {
        let actuator = Actuator::new().with_qr_url("http://192.168.1.20:8080");

        let (status, body) = get_endpoint(&actuator, "/actuator/qr?format=json").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"url\":\"http://192.168.1.20:8080\""));
        // The escaped document travels with the address, so a client can inline it.
        assert!(body.contains("\"svg\":\"<svg xmlns=\\\"http://www.w3.org/2000/svg\\\""));
        assert!(body.contains("<title>http://192.168.1.20:8080</title>"));
    }

    #[tokio::test]
    async fn qr_endpoint_serves_a_png_when_asked() {
        let actuator = Actuator::new().with_qr_url("http://192.168.1.20:8080");

        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator/qr?format=png")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(
            response.headers().get(CONTENT_TYPE).expect("content type"),
            "image/png"
        );
        assert_eq!(
            response
                .headers()
                .get(CACHE_CONTROL)
                .expect("cache control"),
            "no-store"
        );
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        // Signature, then IHDR: the header of a well-formed PNG.
        assert_eq!(
            &body[..8],
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
        );
        assert_eq!(&body[12..16], b"IHDR");
        assert!(body.len() > 100, "a raster of a QR code is not empty");
    }

    #[tokio::test]
    async fn qr_endpoint_lets_the_query_string_win_over_the_accept_header() {
        let actuator = Actuator::new().with_qr_url("http://192.168.1.20:8080");

        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator/qr?format=png")
                    .header("accept", "application/json")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(
            response.headers().get(CONTENT_TYPE).expect("content type"),
            "image/png"
        );
    }

    #[tokio::test]
    async fn qr_endpoint_honours_an_accept_header_for_json() {
        let actuator = Actuator::new().with_qr_url("http://192.168.1.20:8080");

        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator/qr")
                    .header("accept", "application/json")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(CONTENT_TYPE).expect("content type"),
            "application/json"
        );
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        assert!(String::from_utf8_lossy(&body).contains("\"url\":\"http://192.168.1.20:8080\""));
    }

    #[tokio::test]
    async fn qr_endpoint_serves_an_uncached_svg_image_by_default() {
        let actuator = Actuator::new().with_qr_url("http://192.168.1.20:8080");

        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator/qr")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(
            response.headers().get(CONTENT_TYPE).expect("content type"),
            "image/svg+xml; charset=utf-8"
        );
        // The address behind the symbol can change with a reload, so the image
        // must not be reused from a cache.
        assert_eq!(
            response
                .headers()
                .get(CACHE_CONTROL)
                .expect("cache control"),
            "no-store"
        );
    }

    #[tokio::test]
    async fn qr_endpoint_falls_back_to_the_server_address_of_the_context() {
        use linda_core::EnvironmentBuilder;

        let environment = EnvironmentBuilder::new()
            .property("server.address", "127.0.0.1:9090")
            .build();
        let actuator =
            Actuator::new().with_application_context(ApplicationContext::new(environment));

        let (status, body) = get_endpoint(&actuator, "/actuator/qr").await;

        assert_eq!(status, StatusCode::OK);
        // A loopback host is rewritten to one other devices can reach, so the
        // port is what the test can pin down.
        assert!(body.contains("<title>http://"));
        assert!(body.contains(":9090</title>"));
    }

    #[tokio::test]
    async fn qr_endpoint_reports_a_missing_target() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/qr").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("no qr target"));
        assert!(actuator.qr_url().is_none());
    }

    #[tokio::test]
    /// Refresh is opt-in: without configuration sources the endpoint says so
    /// instead of pretending the configuration was reloaded.
    async fn refresh_endpoint_answers_not_implemented_without_configuration_sources() {
        let actuator = Actuator::new();

        let (status, body) =
            post_endpoint(&actuator, "/actuator/refresh", serde_json::json!({})).await;

        assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
        assert!(body.contains("no configuration sources"));

        // A context without sources behaves the same way.
        let actuator = Actuator::new().with_application_context(ApplicationContext::default());
        let (status, _) =
            post_endpoint(&actuator, "/actuator/refresh", serde_json::json!({})).await;
        assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
    }

    /// The whole point of the endpoint: edited files reach the running
    /// environment, the report explains the diff, and the reload is counted.
    #[tokio::test]
    async fn refresh_endpoint_reloads_files_and_reports_the_diff() {
        use std::fs;

        let directory = tempfile::tempdir().expect("temporary directory");
        let config = directory.path().join("application.toml");
        fs::write(
            &config,
            "server.port = 8000\ndatabase.password = \"s3cret\"\n",
        )
        .expect("write base config");
        let sources = ConfigurationSources::new(directory.path()).with_variables(Vec::new());
        let environment = sources.load().expect("initial environment");
        let context = ApplicationContext::new(environment);
        let actuator = Actuator::new()
            .with_application_context(context.clone())
            .with_configuration_sources(sources);

        fs::write(
            &config,
            "server.port = 8080\ndatabase.password = \"s3cret\"\n",
        )
        .expect("rewrite base config");
        let (status, body) =
            post_endpoint(&actuator, "/actuator/refresh", serde_json::json!({})).await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.starts_with("{\"refreshed\":true,"));
        assert!(body.contains("\"changedKeys\":[\"server.port\"]"));
        assert!(body.contains("\"previous\":\"8000\""));
        assert!(body.contains("\"current\":\"8080\""));
        assert!(body.contains("\"origin\":\"application.toml\""));
        assert!(body.contains("\"profilesChanged\":false"));
        // Secrets never reach the payload, even when the key was re-read.
        assert!(!body.contains("s3cret"));

        // Later calls read the reloaded environment.
        assert_eq!(context.environment().get("server.port"), Some("8080"));
        let (status, environment_body) = get_endpoint(&actuator, "/actuator/env").await;
        assert_eq!(status, StatusCode::OK);
        assert!(environment_body.contains("\"8080\""));

        let (status, metrics) =
            get_endpoint(&actuator, "/actuator/metrics/linda_config_refresh_total").await;
        assert_eq!(status, StatusCode::OK);
        assert!(metrics.contains("\"statistic\":\"COUNT\",\"value\":1.0"));
    }

    /// Re-binding is what makes a refresh useful for typed configuration: the bean
    /// registered through the context answers with the values from the new file.
    #[tokio::test]
    async fn refresh_endpoint_rebinds_configuration_properties() {
        use linda_core::{ConfigurationProperties, ConfigurationPropertiesError, Environment};
        use std::fs;

        struct ServerProperties {
            port: u16,
        }

        impl ConfigurationProperties for ServerProperties {
            const PREFIX: &'static str = "server";

            fn bind_at(
                environment: &Environment,
                prefix: &str,
            ) -> Result<Self, ConfigurationPropertiesError> {
                let key = Self::property_key(prefix, "port");
                let value = environment
                    .get(&key)
                    .ok_or_else(|| ConfigurationPropertiesError::MissingProperty {
                        key: key.clone(),
                    })?
                    .to_owned();
                let port = value.parse::<u16>().map_err(|_| {
                    ConfigurationPropertiesError::InvalidValue {
                        key,
                        value,
                        expected: "u16",
                    }
                })?;
                Ok(Self { port })
            }
        }

        let directory = tempfile::tempdir().expect("temporary directory");
        let config = directory.path().join("application.toml");
        fs::write(&config, "server.port = 8000\n").expect("write base config");
        let sources = ConfigurationSources::new(directory.path()).with_variables(Vec::new());
        let context = ApplicationContext::new(sources.load().expect("environment"));
        context
            .register_configuration_properties::<ServerProperties>()
            .expect("bind configuration properties");
        let actuator = Actuator::new()
            .with_application_context(context.clone())
            .with_configuration_sources(sources);

        assert_eq!(context.get::<ServerProperties>().expect("bean").port, 8000);
        fs::write(&config, "server.port = 9090\n").expect("rewrite base config");
        let (status, body) =
            post_endpoint(&actuator, "/actuator/refresh", serde_json::json!({})).await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"rebound\":[\""), "{body}");
        assert!(body.contains("ServerProperties\"]"), "{body}");
        assert!(body.contains("\"rebindErrors\":{}"), "{body}");
        assert_eq!(context.get::<ServerProperties>().expect("bean").port, 9090);
    }

    /// A file that no longer parses must not disturb the running application.
    #[tokio::test]
    async fn refresh_endpoint_keeps_the_environment_when_reloading_fails() {
        use std::fs;

        let directory = tempfile::tempdir().expect("temporary directory");
        let config = directory.path().join("application.toml");
        fs::write(&config, "server.port = 8000\n").expect("write base config");
        let sources = ConfigurationSources::new(directory.path()).with_variables(Vec::new());
        let context = ApplicationContext::new(sources.load().expect("environment"));
        let actuator = Actuator::new()
            .with_application_context(context.clone())
            .with_configuration_sources(sources);

        fs::write(&config, "server.port = [unterminated\n").expect("break base config");
        let (status, body) =
            post_endpoint(&actuator, "/actuator/refresh", serde_json::json!({})).await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(body.starts_with("{\"refreshed\":false,"));
        assert!(body.contains("\"error\":\""));
        // The previous value survives, and no refresh was counted.
        assert_eq!(context.environment().get("server.port"), Some("8000"));
        let (status, _) =
            get_endpoint(&actuator, "/actuator/metrics/linda_config_refresh_total").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn events_endpoint_reports_types_with_listeners_and_publications() {
        #[derive(Debug)]
        struct PetCreated;

        #[derive(Debug)]
        struct PetDeleted;

        let context = ApplicationContext::new(linda_core::Environment::default());
        let subscription = context.on_event::<PetCreated>(|_| {});
        let other = context.on_event::<PetCreated>(|_| {});
        context.publish_event(PetDeleted);
        context.publish_event(PetCreated);
        let actuator = Actuator::new().with_application_context(context);

        let (status, body) = get_endpoint(&actuator, "/actuator/events").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"type\":\""), "{body}");
        assert!(body.contains("PetCreated\""), "{body}");
        assert!(body.contains("PetDeleted\""), "{body}");
        assert!(
            body.contains("\"listeners\":2,\"publications\":1"),
            "{body}"
        );
        assert!(
            body.contains("\"listeners\":0,\"publications\":1"),
            "{body}"
        );
        drop((subscription, other));
    }

    #[tokio::test]
    async fn events_endpoint_is_empty_without_an_application_context() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/events").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "{\"events\":[]}");
    }

    #[tokio::test]
    async fn jobs_endpoint_describes_the_context_scheduler() {
        use linda_core::JobTiming;
        use std::time::Duration;

        let context = ApplicationContext::new(linda_core::Environment::default());
        context
            .scheduler()
            .schedule(
                "inventory",
                JobTiming::FixedRate(Duration::from_secs(30)),
                || async { Ok(()) },
            )
            .expect("register rate job");
        context
            .scheduler()
            .schedule_with_settings(
                "cleanup",
                JobTiming::FixedDelay(Duration::from_secs(120)),
                linda_core::JobSettings::default()
                    .with_initial_delay(Duration::from_secs(5))
                    .with_timeout(Duration::from_secs(20))
                    .with_retry(
                        linda_core::RetryPolicy::attempts(3)
                            .with_backoff(Duration::from_secs(1))
                            .with_multiplier(2),
                    ),
                || async { Ok(()) },
            )
            .expect("register delay job");
        context
            .scheduler()
            .schedule_cron("nightly", "0 30 8 * * MON-FRI", || async { Ok(()) })
            .expect("register calendar job");
        context
            .scheduler()
            .schedule_cron_in("madrid_nightly", "0 30 8 * * MON-FRI", "+02:00", || async {
                Ok(())
            })
            .expect("register local calendar job");
        // A deployment retunes a cadence without a recompilation; the payload says
        // so instead of pretending the job was registered that way.
        context
            .scheduler()
            .reschedule(
                "inventory",
                JobTiming::FixedRate(Duration::from_secs(60)),
                Duration::ZERO,
            )
            .expect("retune the rate job");
        let actuator = Actuator::new().with_application_context(context);

        let (status, body) = get_endpoint(&actuator, "/actuator/jobs").await;

        assert_eq!(status, StatusCode::OK);
        // The fixed jobs publish their period and no cron fields; the calendar jobs
        // publish `intervalMillis: null` (they have no period), the expression as it
        // was written, and the instant they run next. Jobs are listed by name.
        assert!(
            body.starts_with(
                "{\"jobs\":[{\"name\":\"cleanup\",\"timing\":\"fixedDelay\",\
                 \"overridden\":false,\"intervalMillis\":120000,\"cron\":null,\"zone\":null,\
                 \"timeoutMillis\":20000,\"maxAttempts\":3,\"backoffMillis\":1000,\"backoffMultiplier\":2,\
                 \"nextRun\":null,\"nextRunMillis\":null,\"initialDelayMillis\":5000,\
                 \"state\":\"scheduled\",\"inFlight\":false,\"executions\":0,\"failures\":0,\
                 \"lastDurationMillis\":null,\"lastError\":null,\"runs\":[]},\
                 {\"name\":\"inventory\",\"timing\":\"fixedRate\",\"overridden\":true,\
                 \"intervalMillis\":60000,\"cron\":null,\"zone\":null,\"timeoutMillis\":null,\"maxAttempts\":1,\
                 \"backoffMillis\":0,\"backoffMultiplier\":1,\"nextRun\":null,\
                 \"nextRunMillis\":null,\"initialDelayMillis\":0,\"state\":\"scheduled\",\
                 \"inFlight\":false,\"executions\":0,\"failures\":0,\"lastDurationMillis\":null,\
                 \"lastError\":null,\"runs\":[]},"
            ),
            "{body}"
        );
        // The same fields on another clock: `madrid_nightly` reads `+02:00`, so its
        // next run is 08:30 there, which is 06:30 Z — the instant, not a local time.
        let madrid = &body[body
            .find("\"name\":\"madrid_nightly\"")
            .expect("the local job")..];
        assert!(madrid.contains("\"zone\":\"+02:00\""), "{madrid}");
        assert!(
            madrid.contains("\"cron\":\"0 30 8 * * MON-FRI\""),
            "{madrid}"
        );
        assert!(madrid.contains("T06:30:00.000Z"), "{madrid}");
        let nightly = &body[body.find("\"name\":\"nightly\"").expect("the calendar job")..];
        assert!(nightly.contains("\"timing\":\"cron\""), "{nightly}");
        assert!(nightly.contains("\"intervalMillis\":null"), "{nightly}");
        // UTC is the absence of an offset, so `nextRun` and the fields agree.
        assert!(nightly.contains("\"zone\":null"), "{nightly}");
        assert!(
            nightly.contains("\"cron\":\"0 30 8 * * MON-FRI\""),
            "{nightly}"
        );
        // 08:30 on a weekday, published as both an ISO-8601 string and millis.
        assert!(nightly.contains("T08:30:00.000Z"), "{nightly}");
        assert!(
            body.ends_with("\"lastError\":null,\"runs\":[]}]}"),
            "{body}"
        );
    }

    #[tokio::test]
    async fn jobs_endpoint_is_empty_without_an_application_context() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/jobs").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "{\"jobs\":[]}");
    }

    #[tokio::test]
    async fn pausing_resuming_and_running_a_job_are_answered_with_the_job() {
        use linda_core::JobTiming;
        use std::time::Duration;

        let context = ApplicationContext::new(linda_core::Environment::default());
        context
            .scheduler()
            .schedule(
                "sweep",
                JobTiming::FixedRate(Duration::from_secs(30)),
                || async { Ok(()) },
            )
            .expect("register job");
        // The context is not started: no runtime is involved, which is what makes
        // pause and resume checkable in an in-process test.
        let actuator = Actuator::new().with_application_context(context.clone());

        let (status, body) = post_endpoint(
            &actuator,
            "/actuator/jobs/sweep/pause",
            serde_json::json!(null),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"name\":\"sweep\""), "{body}");
        assert!(body.contains("\"state\":\"paused\""), "{body}");
        // Parked, not gone: the job is still listed, with its counters.
        let (_, listing) = get_endpoint(&actuator, "/actuator/jobs").await;
        assert!(listing.contains("\"state\":\"paused\""), "{listing}");

        let (status, body) = post_endpoint(
            &actuator,
            "/actuator/jobs/sweep/resume",
            serde_json::json!(null),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"state\":\"scheduled\""), "{body}");

        // Triggering runs the job out of cadence without unparking it. The test is
        // inside a runtime, so the run really is spawned here — which is why the
        // answer has to be the job, not a `500`; the runtime-less path (a `500`
        // naming the missing runtime) is what the offline runner checks, where
        // there is no executor to spawn on.
        let (status, body) = post_endpoint(
            &actuator,
            "/actuator/jobs/sweep/run",
            serde_json::json!(null),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"name\":\"sweep\""), "{body}");
        assert!(body.contains("\"state\":\"scheduled\""), "{body}");
    }

    #[tokio::test]
    async fn one_job_can_be_read_on_its_own_route() {
        use linda_core::JobTiming;
        use std::time::Duration;

        let context = ApplicationContext::new(linda_core::Environment::default());
        context
            .scheduler()
            .schedule_with_settings(
                "sweep",
                JobTiming::FixedRate(Duration::from_secs(30)),
                linda_core::JobSettings::default().with_timeout(Duration::from_secs(5)),
                || async { Ok(()) },
            )
            .expect("register job");
        let actuator = Actuator::new().with_application_context(context);

        let (status, body) = get_endpoint(&actuator, "/actuator/jobs/sweep").await;
        assert_eq!(status, StatusCode::OK);
        // The detail is the same row the listing publishes, field for field: one
        // snapshot, one shape, no second definition to drift.
        let (_, listing) = get_endpoint(&actuator, "/actuator/jobs").await;
        let detail: serde_json::Value = serde_json::from_str(&body).expect("json");
        let listing: serde_json::Value = serde_json::from_str(&listing).expect("json");
        assert_eq!(detail, listing["jobs"][0], "{body}");
        assert_eq!(detail["name"], "sweep");
        assert_eq!(detail["timeoutMillis"], 5000);
        assert_eq!(detail["inFlight"], false);
        assert_eq!(detail["runs"], serde_json::json!([]));

        // An unknown name is the same `404` the control routes give, and a backend
        // without a scheduler is the same `501`.
        let (status, body) = get_endpoint(&actuator, "/actuator/jobs/ghost").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(
            body.contains("no job named `ghost` is registered"),
            "{body}"
        );

        let (status, body) = get_endpoint(&Actuator::new(), "/actuator/jobs/ghost").await;
        assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
        assert!(body.contains("no application context"), "{body}");
    }

    #[tokio::test]
    async fn controlling_an_unknown_job_is_a_not_found_naming_it() {
        let context = ApplicationContext::new(linda_core::Environment::default());
        let actuator = Actuator::new().with_application_context(context);

        for action in ["run", "pause", "resume"] {
            let path = format!("/actuator/jobs/ghost/{action}");
            let (status, body) = post_endpoint(&actuator, &path, serde_json::json!(null)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{action}: {body}");
            assert!(
                body.contains("no job named `ghost` is registered"),
                "{body}"
            );
        }
    }

    #[tokio::test]
    async fn controlling_jobs_without_a_context_is_not_implemented() {
        let actuator = Actuator::new();

        let (status, body) = post_endpoint(
            &actuator,
            "/actuator/jobs/sweep/pause",
            serde_json::json!(null),
        )
        .await;

        assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
        assert!(body.contains("no application context"), "{body}");
    }

    #[tokio::test]
    async fn conditions_endpoint_groups_evaluations_by_name() {
        use linda_autoconfigure::{configure_if_named, record_unconditional, PropertyCondition};
        use linda_core::EnvironmentBuilder;

        let environment = EnvironmentBuilder::new()
            .property("cache.enabled", "true")
            .build();
        let context = ApplicationContext::new(environment);
        configure_if_named(
            "linda.cache",
            &PropertyCondition::equals("cache.enabled", "true"),
            &context,
            |context| {
                context.register(String::from("cache"))?;
                Ok(())
            },
        )
        .expect("cache configuration");
        configure_if_named(
            "linda.queue",
            &PropertyCondition::present("queue.url"),
            &context,
            |context| {
                context.register(1_u8)?;
                Ok(())
            },
        )
        .expect("queue configuration");
        record_unconditional("linda.web", &context);
        let actuator = Actuator::new().with_application_context(context);

        let (status, body) = get_endpoint(&actuator, "/actuator/conditions").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"contexts\":{\"application\":{\"positiveMatches\":{\
             \"linda.cache\":[{\"condition\":\"property `cache.enabled` equals `true`\",\
             \"message\":\"property `cache.enabled` is `true`\"}],\
             \"linda.web\":[{\"condition\":\"\",\
             \"message\":\"no condition; always applied\"}]},\
             \"negativeMatches\":{\"linda.queue\":[{\"condition\":\"property `queue.url` is set\",\
             \"message\":\"property `queue.url` is not set\"}]},\
             \"unconditionalClasses\":[]}}}"
        );
    }

    #[tokio::test]
    async fn conditions_endpoint_is_empty_without_a_context() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/conditions").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"contexts\":{\"application\":{\"positiveMatches\":{},\"negativeMatches\":{},\
             \"unconditionalClasses\":[]}}}"
        );
    }

    /// Sends a `GET` carrying a `Host` header, the way a browser or a proxy does.
    async fn get_with_host(actuator: &Actuator, path: &str, host: &str) -> (StatusCode, String) {
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri(path)
                    .header(HOST, host)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    /// One entry of the index, as the tests read it.
    fn index_entry<'a>(document: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
        document["endpoints"]
            .as_array()
            .expect("endpoints array")
            .iter()
            .find(|endpoint| endpoint["id"] == id)
            .unwrap_or_else(|| panic!("{id} is missing from the index"))
    }

    #[tokio::test]
    async fn mappings_endpoint_publishes_the_application_and_the_actuator() {
        let actuator = Actuator::new().with_routes([
            RouteMapping::new("/api/v1/pets", "GET"),
            RouteMapping::new("/api/v1/pets", "POST"),
            RouteMapping::new("/api/v1/pets/:id", "DELETE"),
        ]);

        let (status, body) = get_endpoint(&actuator, "/actuator/mappings").await;

        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["basePath"], "/actuator");
        assert_eq!(document["origin"], serde_json::Value::Null);
        assert_eq!(document["routesByOrigin"]["application"], 3);
        assert!(
            document["routesByOrigin"]["actuator"]
                .as_u64()
                .expect("actuator routes")
                > 10,
            "the actuator publishes its own routes too: {body}"
        );
        assert_eq!(
            document["total"].as_u64().expect("total"),
            3 + document["routesByOrigin"]["actuator"]
                .as_u64()
                .expect("actuator routes")
        );

        let mappings = document["mappings"].as_array().expect("mappings");
        let pets = mappings
            .iter()
            .find(|entry| entry["path"] == "/api/v1/pets")
            .expect("the collection route");
        assert_eq!(pets["methods"], serde_json::json!(["GET", "POST"]));
        assert_eq!(pets["origin"], "application");
        assert_eq!(pets["endpoint"], serde_json::Value::Null);
        let single = mappings
            .iter()
            .find(|entry| entry["path"] == "/api/v1/pets/:id")
            .expect("the item route");
        assert_eq!(single["methods"], serde_json::json!(["DELETE"]));

        // The endpoint that is answering is a mapping like any other, and so is the
        // index: a table that hid them would not be the table of what is served.
        let health = mappings
            .iter()
            .find(|entry| entry["path"] == "/actuator/health")
            .expect("health");
        assert_eq!(health["origin"], "actuator");
        assert_eq!(health["endpoint"], "health");
        assert!(mappings
            .iter()
            .any(|entry| entry["path"] == "/actuator" && entry["endpoint"] == "index"));
        assert!(mappings.iter().any(|entry| entry["endpoint"] == "mappings"));
    }

    #[tokio::test]
    async fn a_health_group_is_a_row_of_the_route_table() {
        let actuator = Actuator::new()
            .with_health_group(HealthGroup::new("database").with_include("sqlite"))
            .expect("register database group");

        let (_, body) = get_endpoint(&actuator, "/actuator/mappings").await;

        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        let mappings = document["mappings"].as_array().expect("mappings");
        let probe = mappings
            .iter()
            .find(|entry| entry["path"] == "/actuator/health/database")
            .expect("the configured probe is a row of the server's routes");
        assert_eq!(probe["methods"], serde_json::json!(["GET"]));
        assert_eq!(probe["origin"], "actuator");
        assert_eq!(probe["endpoint"], "health");
        // The two standard probes keep their rows: a group added in configuration
        // extends the set instead of replacing it.
        assert!(mappings
            .iter()
            .any(|entry| entry["path"] == "/actuator/health/liveness"));
    }

    #[tokio::test]
    async fn a_group_set_without_the_standard_probes_publishes_no_row_for_them() {
        let actuator = Actuator::new()
            .with_health_settings(HealthSettings::default().with_groups(HealthGroups::empty()));

        let (_, body) = get_endpoint(&actuator, "/actuator/mappings").await;

        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        let mappings = document["mappings"].as_array().expect("mappings");
        // The document describes what the server answers, so a probe that is not
        // served is not in it; the aggregate is, because that route is still there.
        assert!(mappings
            .iter()
            .any(|entry| entry["path"] == "/actuator/health"));
        assert!(!mappings
            .iter()
            .any(|entry| entry["path"] == "/actuator/health/liveness"));
        assert!(!mappings
            .iter()
            .any(|entry| entry["path"] == "/actuator/health/readiness"));
    }

    #[tokio::test]
    async fn mappings_endpoint_takes_one_origin_and_rejects_anything_else() {
        let actuator = Actuator::new().with_routes([RouteMapping::new("/pets", "GET")]);

        let (status, body) = get_endpoint(&actuator, "/actuator/mappings?origin=application").await;
        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["origin"], "application");
        assert_eq!(document["returned"], 1);
        assert_eq!(document["mappings"][0]["path"], "/pets");
        assert!(document["routesByOrigin"]["actuator"].as_u64().unwrap() > 0);

        let (status, body) = get_endpoint(&actuator, "/actuator/mappings?origin=framework").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["error"], "unknown origin");
        assert_eq!(document["origin"], "framework");
    }

    #[tokio::test]
    async fn mappings_follow_the_base_path_and_the_exposure() {
        let actuator = Actuator::new()
            .with_routes([RouteMapping::new("/pets", "GET")])
            .with_management_base_path("/manage")
            .expect("valid base path")
            .with_endpoint_exposure(EndpointExposure::from_patterns(
                Some("mappings,health"),
                None,
            ));

        let (status, body) = get_endpoint(&actuator, "/manage/mappings").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["basePath"], "/manage");
        // Only mappings, health, and the index are served, so only they are mappings.
        assert_eq!(document["routesByOrigin"]["actuator"], 1 + 1 + 3);
        let mappings = document["mappings"].as_array().expect("mappings");
        assert!(mappings
            .iter()
            .any(|entry| entry["path"] == "/manage/mappings"));
        assert!(mappings
            .iter()
            .any(|entry| entry["path"] == "/manage/health/readiness"));
        assert!(!mappings.iter().any(|entry| entry["path"] == "/manage/env"));
    }

    #[tokio::test]
    async fn startup_endpoint_answers_not_found_without_a_recorder() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/startup").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("with_startup_recording"), "{body}");
    }

    #[tokio::test]
    async fn startup_endpoint_serves_the_timeline_oldest_first() {
        let recorder = StartupRecorder::new(8);
        recorder.record(
            StartupStep::at("environment", 1_700_000_000_000, 1_500).with_detail("profiles", "dev"),
        );
        recorder.record(StartupStep::at("database", 1_700_000_000_100, 9_000));
        recorder.record(StartupStep::at("router", 1_700_000_000_200, 300));
        let actuator = Actuator::new().with_startup_recorder(recorder.clone());

        let (status, body) = get_endpoint(&actuator, "/actuator/startup").await;

        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["capacity"], 8);
        assert_eq!(document["recorded"], 3);
        assert_eq!(document["dropped"], 0);
        assert_eq!(document["startedAtMillis"], recorder.started_at_millis());
        assert_eq!(document["totalDurationMicros"], 10_800);
        assert_eq!(document["totalDurationMillis"], 10.8);
        assert_eq!(document["returned"], 3);

        let steps = document["steps"].as_array().expect("steps");
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0]["index"], 0);
        assert_eq!(steps[0]["name"], "environment");
        assert_eq!(steps[0]["timestamp"], "2023-11-14T22:13:20.000Z");
        assert_eq!(steps[0]["durationMicros"], 1_500);
        assert_eq!(steps[0]["durationMillis"], 1.5);
        assert_eq!(steps[0]["timeTaken"], "PT0.0015S");
        assert_eq!(steps[0]["details"]["profiles"], "dev");
        assert_eq!(steps[1]["name"], "database", "the order is the timeline");
        assert_eq!(steps[2]["name"], "router");
    }

    #[tokio::test]
    async fn startup_endpoint_takes_the_last_steps_with_a_limit() {
        let recorder = StartupRecorder::new(8);
        for index in 0..5 {
            recorder.record(StartupStep::at(
                format!("step-{index}"),
                1_700_000_000_000,
                100,
            ));
        }
        let actuator = Actuator::new().with_startup_recorder(recorder);

        let (status, body) = get_endpoint(&actuator, "/actuator/startup?limit=2").await;

        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["recorded"], 5, "the timeline is whole");
        assert_eq!(document["returned"], 2);
        let steps = document["steps"].as_array().expect("steps");
        assert_eq!(steps[0]["name"], "step-3", "the tail, oldest first");
        assert_eq!(steps[1]["name"], "step-4");
        assert_eq!(
            document["totalDurationMicros"], 500,
            "the sum counts every step"
        );
    }

    #[tokio::test]
    async fn a_startup_recorder_is_optional_and_shared() {
        let recorder = StartupRecorder::new(4);
        let actuator = Actuator::new().with_startup_recording(4);
        assert!(actuator.startup_recorder().is_some());
        assert!(Actuator::new().startup_recorder().is_none());

        // The application writes on its clone and the endpoint reads it back.
        let actuator = actuator.with_startup_recorder(recorder.clone());
        recorder.record_step("environment", Duration::from_millis(2));
        let (status, body) = get_endpoint(&actuator, "/actuator/startup").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"name\":\"environment\""), "{body}");
    }

    #[tokio::test]
    async fn index_lists_every_endpoint_with_an_absolute_href() {
        let actuator = Actuator::new();

        let (status, body) = get_with_host(&actuator, "/actuator", "api.example.com:8080").await;

        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["basePath"], "/actuator");
        assert_eq!(document["total"], ACTUATOR_ENDPOINTS.len());
        assert_eq!(
            document["exposed"], document["total"],
            "everything is exposed by default"
        );
        assert_eq!(document["exposure"]["include"], serde_json::Value::Null);
        assert_eq!(
            document["endpoints"].as_array().expect("array").len(),
            ACTUATOR_ENDPOINTS.len()
        );

        let health = index_entry(&document, "health");
        assert_eq!(health["path"], "/actuator/health");
        assert_eq!(
            health["href"],
            "http://api.example.com:8080/actuator/health"
        );
        assert_eq!(health["methods"], "GET");
        assert_eq!(health["enabled"], true);
        assert!(health["description"]
            .as_str()
            .expect("description")
            .contains("readiness"));

        let refresh = index_entry(&document, "refresh");
        assert_eq!(refresh["methods"], "POST");
        assert_eq!(index_entry(&document, "caches")["methods"], "GET, DELETE");
    }

    #[tokio::test]
    async fn index_without_a_host_publishes_relative_paths() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator").await;

        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(index_entry(&document, "beans")["href"], "/actuator/beans");
    }

    #[tokio::test]
    async fn index_honours_the_forwarded_protocol() {
        let actuator = Actuator::new();
        let response = actuator
            .router()
            .oneshot(
                Request::builder()
                    .uri("/actuator")
                    .header(HOST, "pets.example.com")
                    .header("x-forwarded-proto", "https")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        let document: serde_json::Value =
            serde_json::from_str(&String::from_utf8_lossy(&body)).expect("json");

        assert_eq!(
            index_entry(&document, "health")["href"],
            "https://pets.example.com/actuator/health"
        );
    }

    #[tokio::test]
    async fn management_base_path_moves_every_endpoint() {
        let actuator = Actuator::new()
            .with_management_base_path("/manage")
            .expect("valid base path");

        assert_eq!(actuator.management_base_path(), "/manage");
        let (status, _) = get_endpoint(&actuator, "/manage/health").await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = get_endpoint(&actuator, "/api/v1/pets").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = get_endpoint(&actuator, "/actuator/health").await;
        assert_eq!(status, StatusCode::NOT_FOUND, "the old path is gone");
        let (status, _) = get_endpoint(&actuator, "/actuator").await;
        assert_eq!(status, StatusCode::NOT_FOUND, "and so is the old index");
        let (status, body) = get_endpoint(&actuator, "/manage").await;
        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["basePath"], "/manage");
        assert_eq!(index_entry(&document, "health")["path"], "/manage/health");
    }

    #[tokio::test]
    async fn a_bad_base_path_is_rejected_with_the_value_in_the_message() {
        let error = Actuator::new()
            .with_management_base_path("/act uator")
            .err()
            .expect("a path with a space cannot prefix a route");

        let message = error.to_string();
        assert!(message.contains("/act uator"), "{message}");
        assert!(message.contains("whitespace"), "{message}");
    }

    #[tokio::test]
    async fn an_include_list_serves_only_the_endpoints_it_names() {
        let actuator = Actuator::new()
            .with_endpoint_exposure(EndpointExposure::from_patterns(Some("health,info"), None));

        let (status, _) = get_endpoint(&actuator, "/actuator/health").await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = get_endpoint(&actuator, "/actuator/info").await;
        assert_eq!(status, StatusCode::OK);
        for endpoint in ["/actuator/beans", "/actuator/metrics", "/actuator/env"] {
            let (status, _) = get_endpoint(&actuator, endpoint).await;
            assert_eq!(
                status,
                StatusCode::NOT_FOUND,
                "{endpoint} is not in the list"
            );
        }

        // The index still answers: it is how a client learns what is on.
        let (status, body) = get_endpoint(&actuator, "/actuator").await;
        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["exposed"], 2);
        assert_eq!(document["exposure"]["include"], "health,info");
        assert_eq!(index_entry(&document, "beans")["enabled"], false);
        assert_eq!(index_entry(&document, "beans")["path"], "/actuator/beans");
        assert_eq!(index_entry(&document, "health")["enabled"], true);
    }

    #[tokio::test]
    async fn an_exclude_list_wins_over_the_include_list() {
        let actuator = Actuator::new().with_endpoint_exposure(EndpointExposure::from_patterns(
            Some("health,info,beans"),
            Some("beans"),
        ));

        let (status, _) = get_endpoint(&actuator, "/actuator/health").await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = get_endpoint(&actuator, "/actuator/beans").await;
        assert_eq!(status, StatusCode::NOT_FOUND, "exclude wins");
        let (status, body) = get_endpoint(&actuator, "/actuator").await;
        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["exposed"], 2);
        assert_eq!(document["exposure"]["exclude"], "beans");
    }

    #[tokio::test]
    async fn an_empty_include_list_serves_nothing_but_still_explains_itself() {
        let actuator =
            Actuator::new().with_endpoint_exposure(EndpointExposure::from_patterns(Some(""), None));

        for endpoint in ["/actuator/health", "/actuator/info", "/actuator/metrics"] {
            let (status, _) = get_endpoint(&actuator, endpoint).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
        }
        let (status, body) = get_endpoint(&actuator, "/actuator").await;
        assert_eq!(status, StatusCode::OK);
        let document: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(document["exposed"], 0);
        assert_eq!(document["total"], ACTUATOR_ENDPOINTS.len());
    }

    #[tokio::test]
    async fn the_management_properties_drive_the_base_path_and_the_exposure() {
        let directory = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            directory.path().join("application.toml"),
            "[management.endpoints.web]\nbase-path = \"/manage\"\n\
             exposure.include = \"health,info\"\n",
        )
        .expect("write");
        let environment = linda_core::Environment::from_directory(directory.path(), ["dev"])
            .expect("environment");

        let actuator = Actuator::new()
            .with_management_environment(&environment)
            .expect("valid properties");

        assert_eq!(actuator.management_base_path(), "/manage");
        let (status, _) = get_endpoint(&actuator, "/manage/health").await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = get_endpoint(&actuator, "/manage/beans").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(!actuator.exposes("beans"));
        assert!(actuator.exposes("info"));
    }

    #[tokio::test]
    async fn the_management_properties_reject_a_base_path_that_cannot_prefix_a_route() {
        let directory = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            directory.path().join("application.toml"),
            "[management.endpoints.web]\nbase-path = \"/manage/../secrets\"\n",
        )
        .expect("write");
        let environment = linda_core::Environment::from_directory(directory.path(), ["dev"])
            .expect("environment");

        let error = Actuator::new()
            .with_management_environment(&environment)
            .err()
            .expect("the property is invalid");

        assert!(error.to_string().contains("/manage/../secrets"), "{error}");
    }

    #[tokio::test]
    async fn every_endpoint_the_index_serves_has_a_route_behind_it() {
        let actuator = Actuator::new();

        // Every declared route, not only the endpoint's first path: the table is
        // what `/actuator/mappings` publishes, so a route the router does not
        // register would be a lie there. The panic is the point — a registry entry
        // with no route, or a route missing from the registry, fails here instead
        // of surprising a client in production.
        let needs_configuration = ["qr", "logfile", "httpexchanges", "startup"];
        for endpoint in ACTUATOR_ENDPOINTS {
            for route in endpoint.routes {
                let path = actuator.endpoint_settings().path_of(route.path);
                if route.path.contains(':') {
                    // A parameterized path cannot be probed for a body, so it is
                    // probed with a method it does not accept: the router answers
                    // `405` when the path is registered and `404` when it is not.
                    let method = if route.methods.contains("POST") {
                        "DELETE"
                    } else {
                        "POST"
                    };
                    let (status, _) = request_endpoint(&actuator, method, &path).await;
                    assert_eq!(
                        status,
                        StatusCode::METHOD_NOT_ALLOWED,
                        "{path} is not registered"
                    );
                    continue;
                }
                let (status, _) = get_endpoint(&actuator, &path).await;
                if needs_configuration.contains(&endpoint.id) {
                    assert_eq!(
                        status,
                        StatusCode::NOT_FOUND,
                        "{} needs configuration",
                        endpoint.id
                    );
                } else {
                    assert_ne!(
                        status,
                        StatusCode::NOT_FOUND,
                        "{path} is listed but its route is not registered"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn httpexchanges_endpoint_answers_not_found_without_recording() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/httpexchanges").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("with_exchange_recording"), "{body}");
        assert!(body.contains("record_exchanges"), "{body}");

        // Without a recorder the layer is a no-op: the router comes back usable.
        let router =
            actuator.record_exchanges(Router::new().route("/pets", get(|| async { "pets" })));
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/pets")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn recorded_exchanges_are_served_newest_first() {
        use linda_core::ExchangeRecorder;

        // The application holds the recorder too, which is how a test — or a
        // second endpoint — reads the same exchanges the layer stored.
        let recorder = ExchangeRecorder::new(10);
        let actuator = Actuator::new().with_exchange_recorder(recorder.clone());
        let router = actuator.record_exchanges(
            Router::new()
                .route("/pets", get(|| async { "pets" }))
                .route(
                    "/missing",
                    get(|| async { (StatusCode::NOT_FOUND, "gone") }),
                ),
        );

        for uri in ["/pets", "/pets?species=cat", "/missing"] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("authorization", "Bearer abc123")
                        .body(Body::empty())
                        .expect("request"),
                )
                .await
                .expect("response");
            assert!(response.status().is_success() || response.status() == StatusCode::NOT_FOUND);
        }

        assert_eq!(recorder.len(), 3, "one exchange per response, 404 included");
        let (errors, successes) = recorder.error_counts();
        assert_eq!((errors, successes), (1, 2));

        let (status, body) = get_endpoint(&actuator, "/actuator/httpexchanges").await;
        assert_eq!(status, StatusCode::OK);
        let payload: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(payload["capacity"], 10);
        assert_eq!(payload["recorded"], 3);
        assert_eq!(payload["dropped"], 0);
        assert_eq!(payload["errors"], 1);
        assert_eq!(payload["successes"], 2);
        assert_eq!(payload["returned"], 3);

        let exchanges = payload["exchanges"].as_array().expect("exchanges");
        assert_eq!(exchanges.len(), 3);
        assert_eq!(exchanges[0]["uri"], "/missing", "newest first");
        assert_eq!(exchanges[0]["status"], 404);
        assert_eq!(exchanges[0]["error"], true);
        assert_eq!(exchanges[1]["uri"], "/pets?species=cat");
        assert_eq!(exchanges[2]["uri"], "/pets");
        // The method, the duration in both shapes, and the timestamp are all there.
        assert_eq!(exchanges[2]["method"], "GET");
        assert!(exchanges[2]["timeTaken"]
            .as_str()
            .expect("timeTaken")
            .starts_with("PT"));
        assert!(exchanges[2]["durationMicros"].as_u64().expect("micros") > 0);
        assert!(exchanges[2]["timestampMillis"].as_u64().expect("millis") > 0);
        assert_eq!(
            exchanges[2]["timestamp"].as_str().expect("timestamp").len(),
            24,
            "an ISO-8601 timestamp: 2026-10-08T07:31:44.123Z"
        );
        // Headers travel as ordered pairs, and the credential is masked.
        let headers = exchanges[2]["requestHeaders"].as_array().expect("headers");
        assert!(headers.iter().any(|header| {
            header["name"] == "authorization" && header["value"] == linda_core::MASKED_VALUE
        }));
        assert!(
            !body.contains("abc123"),
            "the token never leaves the recorder"
        );

        // `limit` bounds the answer without hiding the counters.
        let (_, body) = get_endpoint(&actuator, "/actuator/httpexchanges?limit=1").await;
        let payload: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(payload["returned"], 1);
        assert_eq!(payload["recorded"], 3);
        assert_eq!(payload["exchanges"][0]["uri"], "/missing");
    }

    #[tokio::test]
    async fn a_bounded_recorder_reports_what_it_dropped() {
        let actuator = Actuator::new().with_exchange_recording(2);
        let router = actuator.record_exchanges(
            Router::new()
                .route("/a", get(|| async { "a" }))
                .route("/b", get(|| async { "b" }))
                .route("/c", get(|| async { "c" })),
        );
        for uri in ["/a", "/b", "/c"] {
            router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .body(Body::empty())
                        .expect("request"),
                )
                .await
                .expect("response");
        }

        let (status, body) = get_endpoint(&actuator, "/actuator/httpexchanges").await;
        assert_eq!(status, StatusCode::OK);
        let payload: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(payload["capacity"], 2);
        assert_eq!(payload["recorded"], 2);
        assert_eq!(payload["dropped"], 1, "the endpoint says what it lost");
        let exchanges = payload["exchanges"].as_array().expect("exchanges");
        assert_eq!(exchanges[0]["uri"], "/c");
        assert_eq!(exchanges[1]["uri"], "/b");
    }

    #[tokio::test]
    async fn logfile_endpoint_answers_not_found_without_a_file() {
        let actuator = Actuator::new();

        let (status, body) = get_endpoint(&actuator, "/actuator/logfile").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(
            body.contains("logging.file.name"),
            "the message says how: {body}"
        );
        assert!(body.contains("install_file_sink"));
    }

    #[tokio::test]
    async fn logfile_endpoint_serves_the_tail_as_text_and_as_json() {
        use linda_core::{FileSinkOptions, LogRegistry};

        let directory = std::env::temp_dir().join(format!(
            "linda-logfile-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("temporary directory");
        let path = directory.join("app.log");
        std::fs::write(&path, "INFO app one\nWARN app two\nERROR app three\n")
            .expect("seed the log file");
        let registry = LogRegistry::new();
        registry
            .install_file_sink(&path, FileSinkOptions::default())
            .expect("a file sink the endpoint can report");
        let actuator = Actuator::new().with_log_registry(registry);

        let (status, body) = get_endpoint(&actuator, "/actuator/logfile").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "INFO app one\nWARN app two\nERROR app three\n");

        // `?lines=` is a tail, and the JSON says what was left out.
        let (status, body) = get_endpoint(&actuator, "/actuator/logfile?lines=2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "WARN app two\nERROR app three\n");

        let (status, body) = get_endpoint(&actuator, "/actuator/logfile?format=json").await;
        assert_eq!(status, StatusCode::OK);
        let payload: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(payload["path"], path.display().to_string());
        assert_eq!(payload["lines"], 3);
        assert_eq!(payload["returned"], 3);
        assert_eq!(payload["truncated"], false);
        assert_eq!(payload["size"], 42, "13 + 13 + 16 bytes of records");
        assert!(payload["content"]
            .as_str()
            .expect("content")
            .ends_with("ERROR app three\n"));

        let (status, body) = get_endpoint(&actuator, "/actuator/logfile?lines=1&format=json").await;
        assert_eq!(status, StatusCode::OK);
        let payload: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(payload["returned"], 1);
        assert_eq!(payload["truncated"], true);
        assert_eq!(payload["content"], "ERROR app three\n");

        // A file that cannot be read is a `500` that names it, not an empty `200`.
        std::fs::remove_file(&path).expect("remove the log file");
        let (status, body) = get_endpoint(&actuator, "/actuator/logfile").await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(body.contains("cannot read the log file"), "{body}");
        std::fs::remove_dir_all(&directory).expect("clean the directory");
    }

    #[test]
    fn tail_lines_keeps_the_end_of_a_large_file() {
        // Under the cap, everything travels and nothing is truncated.
        let small = "a\nb\nc\n";
        assert_eq!(tail_lines(small, None), (small.to_owned(), 3, 3, false));
        assert_eq!(
            tail_lines(small, Some(2)),
            ("b\nc\n".to_owned(), 2, 3, true)
        );
        assert_eq!(
            tail_lines(small, Some(0)),
            (String::new(), 0, 3, true),
            "zero lines is an empty body, not the whole file"
        );
        assert_eq!(
            tail_lines(small, Some(9)),
            (small.to_owned(), 3, 3, false),
            "asking for more lines than there are returns them all"
        );

        // Over the cap, the answer is the tail and says so; the first line of the
        // window is dropped whole, never split mid-line.
        let line = "x".repeat(99) + "\n";
        let big = line.repeat(LOGFILE_LIMIT_BYTES / line.len() + 10);
        let (content, returned, total, truncated) = tail_lines(&big, None);
        assert!(truncated);
        assert!(content.len() <= LOGFILE_LIMIT_BYTES);
        assert_eq!(returned, content.lines().count());
        assert_eq!(total, big.lines().count());
        assert!(total > returned);
        assert!(
            content.starts_with('x'),
            "the window starts on a line boundary"
        );
        assert!(content.ends_with('\n'));
    }

    #[tokio::test]
    async fn loggers_endpoint_lists_levels_root_and_configured_targets() {
        use linda_core::{LogLevel, LogRegistry};

        let registry = LogRegistry::new();
        registry.set_level("petclinic_rust::pets", LogLevel::Debug);
        let actuator = Actuator::new().with_log_registry(registry);

        let (status, body) = get_endpoint(&actuator, "/actuator/loggers").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"levels\":[\"TRACE\",\"DEBUG\",\"INFO\",\"WARN\",\"ERROR\",\"OFF\"],\
             \"loggers\":{\"ROOT\":{\"configuredLevel\":\"INFO\",\"effectiveLevel\":\"INFO\"},\
             \"petclinic_rust::pets\":{\"configuredLevel\":\"DEBUG\",\"effectiveLevel\":\"DEBUG\"}}}"
        );
        assert!(actuator.application_context().is_none());
    }

    #[tokio::test]
    async fn logger_endpoint_reports_effective_levels_through_the_hierarchy() {
        use linda_core::{LogLevel, LogRegistry};

        let registry = LogRegistry::new();
        registry.set_level("petclinic_rust", LogLevel::Debug);
        let actuator = Actuator::new().with_log_registry(registry);

        let (status, body) = get_endpoint(&actuator, "/actuator/loggers/ROOT").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"configuredLevel\":\"INFO\",\"effectiveLevel\":\"INFO\"}"
        );

        let (status, body) = get_endpoint(&actuator, "/actuator/loggers/petclinic_rust").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"configuredLevel\":\"DEBUG\",\"effectiveLevel\":\"DEBUG\"}"
        );

        let (status, body) =
            get_endpoint(&actuator, "/actuator/loggers/petclinic_rust::pets").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"configuredLevel\":null,\"effectiveLevel\":\"DEBUG\"}"
        );
    }

    #[tokio::test]
    async fn configuring_a_logger_changes_the_level_and_clearing_restores_it() {
        use linda_core::LogRegistry;

        let actuator = Actuator::new().with_log_registry(LogRegistry::new());

        let (status, body) = post_endpoint(
            &actuator,
            "/actuator/loggers/petclinic_rust::pets",
            serde_json::json!({ "configuredLevel": "trace" }),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(body, "");

        let (status, body) =
            get_endpoint(&actuator, "/actuator/loggers/petclinic_rust::pets").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"configuredLevel\":\"TRACE\",\"effectiveLevel\":\"TRACE\"}"
        );

        let (status, _) = post_endpoint(
            &actuator,
            "/actuator/loggers/petclinic_rust::pets",
            serde_json::json!({ "configuredLevel": serde_json::Value::Null }),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (status, body) =
            get_endpoint(&actuator, "/actuator/loggers/petclinic_rust::pets").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"configuredLevel\":null,\"effectiveLevel\":\"INFO\"}"
        );
    }

    #[tokio::test]
    async fn configuring_root_sets_and_resets_the_default_level() {
        use linda_core::LogRegistry;

        let actuator = Actuator::new().with_log_registry(LogRegistry::new());

        let (status, _) = post_endpoint(
            &actuator,
            "/actuator/loggers/ROOT",
            serde_json::json!({ "configuredLevel": "WARN" }),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (status, body) = get_endpoint(&actuator, "/actuator/loggers/ROOT").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"configuredLevel\":\"WARN\",\"effectiveLevel\":\"WARN\"}"
        );

        let (status, _) = post_endpoint(
            &actuator,
            "/actuator/loggers/root",
            serde_json::json!({ "configuredLevel": serde_json::Value::Null }),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(
            actuator.log_registry().default_level(),
            linda_core::LogLevel::Info
        );
    }

    #[tokio::test]
    async fn rejects_unknown_log_levels_without_changing_the_registry() {
        use linda_core::LogRegistry;

        let actuator = Actuator::new().with_log_registry(LogRegistry::new());

        let (status, body) = post_endpoint(
            &actuator,
            "/actuator/loggers/app",
            serde_json::json!({ "configuredLevel": "LOUD" }),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("\"error\":\"unknown log level\""));
        assert!(body.contains("\"level\":\"LOUD\""));
        assert_eq!(actuator.log_registry().configured_level("app"), None);

        // A body without the field is treated like `null`: it clears the level.
        let (status, _) =
            post_endpoint(&actuator, "/actuator/loggers/app", serde_json::json!({})).await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        // A body that is valid JSON but not an object is rejected outright.
        let (status, body) = post_endpoint(
            &actuator,
            "/actuator/loggers/app",
            serde_json::json!("LOUD"),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("\"error\":\"invalid request body\""));
    }

    /// The rule itself is tested in `linda_core`; this checks that the actuator
    /// endpoints use it, so a value never leaves the process unmasked.
    #[test]
    fn masks_credential_shaped_keys_without_touching_other_values() {
        assert_eq!(masked_value("database.password", "s3cret"), "****");
        assert_eq!(masked_value("auth.refresh-Token", "abc"), "****");
        assert_eq!(masked_value("cloud.credentials", "abc"), "****");
        assert_eq!(masked_value("cloud.private-key", "abc"), "****");
        assert_eq!(
            masked_value("server.address", "0.0.0.0:8080"),
            "0.0.0.0:8080"
        );
        assert_eq!(masked_value("keyring.name", "demo"), "demo");
    }

    #[tokio::test]
    async fn metric_endpoint_filters_and_describes_the_tags_of_a_metric() {
        let actuator = Actuator::new();
        actuator
            .metrics_registry()
            .add_with("linda_requests_total", 2, [("route", "/pets")])
            .expect("counter series");
        actuator
            .metrics_registry()
            .add_with("linda_requests_total", 1, [("route", "/pets/:id")])
            .expect("counter series");

        // Without a filter the document aggregates the series and says which tags
        // they carry, so a reader can drill down without guessing the keys.
        let (status, body) =
            get_endpoint(&actuator, "/actuator/metrics/linda_requests_total").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            "{\"name\":\"linda_requests_total\",\"kind\":\"counter\",\
             \"measurements\":[{\"statistic\":\"COUNT\",\"value\":3.0}],\
             \"availableTags\":[{\"tag\":\"route\",\"values\":[\"/pets\",\"/pets/:id\"]}]}"
        );

        // `?tag=key:value` narrows it, percent escapes and all.
        let (status, body) = get_endpoint(
            &actuator,
            "/actuator/metrics/linda_requests_total?tag=route:%2Fpets",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"value\":2.0"), "{body}");
        assert!(body.contains("\"values\":[\"/pets\"]"), "{body}");

        // A filter nobody satisfies is the same answer as a name nobody registered.
        let (status, _) = get_endpoint(
            &actuator,
            "/actuator/metrics/linda_requests_total?tag=route:/ghost",
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        // A filter that cannot be read is named instead of being ignored.
        for malformed in [
            "?tag=route",
            "?tag=with%20space:value",
            "?tag=route:/pets&tag=route:/pets/:id",
        ] {
            let (status, body) = get_endpoint(
                &actuator,
                &format!("/actuator/metrics/linda_requests_total{malformed}"),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{malformed}: {body}");
            assert!(body.contains("\"expected\""), "{body}");
        }
    }

    #[tokio::test]
    async fn metric_endpoint_reports_unknown_names_without_leaking_the_registry() {
        let actuator = Actuator::new();
        actuator
            .metrics_registry()
            .increment("linda_jobs_total")
            .expect("counter");

        let (status, body) = get_endpoint(&actuator, "/actuator/metrics/linda_missing").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            body,
            "{\"error\":\"unknown metric\",\"name\":\"linda_missing\"}"
        );
        assert!(!body.contains("linda_jobs_total"));
    }
}
