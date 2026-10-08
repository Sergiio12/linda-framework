//! Policy of the management endpoints: where they live and which ones are served.
//!
//! Spring Boot moves its management endpoints with
//! `management.endpoints.web.base-path` and serves only a subset of them with
//! `management.endpoints.web.exposure.include` / `exclude`. This module owns both
//! rules — as data read from an [`Environment`](crate::Environment) and as a
//! decision — so the actuator and anything else that has to answer "is this
//! endpoint exposed, and where?" agree instead of each parsing its own copy.
//!
//! The defaults are Linda's: the endpoints live under `/actuator` and every one
//! of them is served unless the configuration says otherwise. Spring Boot instead
//! exposes only `health` over the web until an include list widens it; that
//! default makes an unconfigured application hide its own introspection, which is
//! the opposite of what a development actuator is for. A production application
//! narrows the set on purpose, and that is what these properties are for.

use crate::Environment;
use std::collections::BTreeSet;
use thiserror::Error;

/// Property that moves every management endpoint under another path.
pub const BASE_PATH_PROPERTY: &str = "management.endpoints.web.base-path";

/// Property that lists the endpoints to serve; absent means every one of them.
pub const EXPOSURE_INCLUDE_PROPERTY: &str = "management.endpoints.web.exposure.include";

/// Property that lists the endpoints not to serve; it wins over the include list.
pub const EXPOSURE_EXCLUDE_PROPERTY: &str = "management.endpoints.web.exposure.exclude";

/// Path management endpoints live under unless the property says otherwise.
pub const DEFAULT_BASE_PATH: &str = "/actuator";

/// What a `*` stands for inside an exposure list.
const WILDCARD: &str = "*";

/// What is wrong with a `management.endpoints.web.*` value.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EndpointError {
    /// The base path cannot prefix an HTTP route.
    #[error("invalid management base path {value:?}: {reason}")]
    InvalidBasePath {
        /// Value as it was written in the configuration.
        value: String,
        /// Why it was rejected.
        reason: &'static str,
    },
}

/// Normalizes a `management.endpoints.web.base-path` value.
///
/// A missing leading slash is added and a trailing one is dropped, so `actuator/`
/// and `/actuator` name the same prefix. An empty value and `/` both mean the
/// root: the endpoints live directly under `/` (`/health`, `/info`, …).
///
/// A value that cannot prefix a route is rejected instead of being served
/// somewhere nobody can guess: whitespace, a `?` or `#` separator, or a `..`
/// segment all fail with an [`EndpointError`] naming the value.
pub fn normalize_base_path(value: &str) -> Result<String, EndpointError> {
    let trimmed = value.trim();
    let reject = |reason: &'static str| EndpointError::InvalidBasePath {
        value: value.to_owned(),
        reason,
    };
    if trimmed.is_empty() || trimmed == "/" {
        return Ok(String::new());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(reject("it contains whitespace"));
    }
    if trimmed.contains('?') {
        return Err(reject("it contains a query separator"));
    }
    if trimmed.contains('#') {
        return Err(reject("it contains a fragment separator"));
    }
    if trimmed.split('/').any(|segment| segment == "..") {
        return Err(reject("it contains a `..` segment"));
    }
    let without_trailing = trimmed.trim_end_matches('/');
    let normalized = if without_trailing.starts_with('/') {
        without_trailing.to_owned()
    } else {
        format!("/{without_trailing}")
    };
    if normalized == "/" || normalized.is_empty() {
        return Ok(String::new());
    }
    Ok(normalized)
}

/// One route an endpoint registers: a path under the base path, and its methods.
///
/// `/actuator/health` registers three (it answers liveness and readiness under
/// itself) and `/actuator/loggers` registers two (`/loggers` and `/loggers/:name`,
/// the second with `GET` and `POST`). The mappings table publishes one row per
/// method, so this is what keeps it from missing a route the router does serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointRoute {
    /// Path relative to the management base path, as the router registers it.
    pub path: &'static str,
    /// HTTP methods accepted there, comma-separated (`"GET, POST"`).
    pub methods: &'static str,
}

/// One management endpoint: the id the exposure lists and the index use, the path
/// it lives at under the base path, its methods, the routes it registers, and one
/// line describing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointInfo {
    /// Id used by `management.endpoints.web.exposure.*` and published by the index.
    pub id: &'static str,
    /// Path relative to the management base path: the first entry of `routes`.
    pub path: &'static str,
    /// HTTP methods the endpoint answers, as the index reports them: the union of
    /// the methods of its routes.
    pub methods: &'static str,
    /// Every route the endpoint registers, in the order it registers them.
    pub routes: &'static [EndpointRoute],
    /// One line the index publishes, so a client can tell what it found.
    pub description: &'static str,
}

/// One route of an endpoint, spelled out for the table below.
const fn route(path: &'static str, methods: &'static str) -> EndpointRoute {
    EndpointRoute { path, methods }
}

/// Every endpoint this actuator knows, in the order the index lists them.
///
/// The list is the contract between the exposure lists, the index payload, and
/// the routes the actuator registers: an id that is not here cannot be exposed,
/// and the actuator's tests walk this table against a real router so the two
/// cannot drift apart.
pub const ACTUATOR_ENDPOINTS: &[EndpointInfo] = &[
    EndpointInfo {
        id: "health",
        path: "/health",
        methods: "GET",
        routes: &[
            route("/health", "GET"),
            route("/health/liveness", "GET"),
            route("/health/readiness", "GET"),
        ],
        description: "Aggregate health, with liveness and readiness probes under it.",
    },
    EndpointInfo {
        id: "info",
        path: "/info",
        methods: "GET",
        routes: &[route("/info", "GET")],
        description: "Application information registered with `with_info`.",
    },
    EndpointInfo {
        id: "metrics",
        path: "/metrics",
        methods: "GET",
        routes: &[route("/metrics", "GET"), route("/metrics/:name", "GET")],
        description: "Metric names, and a snapshot per metric under `/metrics/{name}`, which `?tag=key:value` narrows.",
    },
    EndpointInfo {
        id: "prometheus",
        path: "/prometheus",
        methods: "GET",
        routes: &[route("/prometheus", "GET")],
        description: "The same metrics in the Prometheus exposition format.",
    },
    EndpointInfo {
        id: "beans",
        path: "/beans",
        methods: "GET",
        routes: &[route("/beans", "GET")],
        description: "Beans of the attached application context.",
    },
    EndpointInfo {
        id: "conditions",
        path: "/conditions",
        methods: "GET",
        routes: &[route("/conditions", "GET")],
        description: "Auto-configuration decisions: what matched and what did not.",
    },
    EndpointInfo {
        id: "configprops",
        path: "/configprops",
        methods: "GET",
        routes: &[route("/configprops", "GET")],
        description: "Configuration prefixes bound with `#[configuration_properties]`.",
    },
    EndpointInfo {
        id: "env",
        path: "/env",
        methods: "GET",
        routes: &[route("/env", "GET")],
        description: "Effective configuration with the source of every value.",
    },
    EndpointInfo {
        id: "refresh",
        path: "/refresh",
        methods: "POST",
        routes: &[route("/refresh", "POST")],
        description: "Re-reads the configuration sources and re-binds their properties.",
    },
    EndpointInfo {
        id: "caches",
        path: "/caches",
        methods: "GET, DELETE",
        routes: &[route("/caches", "GET"), route("/caches/:name", "DELETE")],
        description: "Caches with their counters; `DELETE /caches/{name}` empties one.",
    },
    EndpointInfo {
        id: "events",
        path: "/events",
        methods: "GET",
        routes: &[route("/events", "GET")],
        description: "Event types seen by the context bus, with their listener counts.",
    },
    EndpointInfo {
        id: "jobs",
        path: "/jobs",
        methods: "GET, POST",
        routes: &[
            route("/jobs", "GET"),
            route("/jobs/:name", "GET"),
            route("/jobs/:name/run", "POST"),
            route("/jobs/:name/pause", "POST"),
            route("/jobs/:name/resume", "POST"),
        ],
        description: "Scheduled jobs of the context, with their counters, their recent \
                      runs, and the last error; `GET /jobs/{name}` reads one and \
                      `POST /jobs/{name}/run|pause|resume` controls it.",
    },
    EndpointInfo {
        id: "loggers",
        path: "/loggers",
        methods: "GET, POST",
        routes: &[
            route("/loggers", "GET"),
            route("/loggers/:name", "GET, POST"),
        ],
        description: "Log levels; `POST /loggers/{name}` changes one at runtime.",
    },
    EndpointInfo {
        id: "logfile",
        path: "/logfile",
        methods: "GET",
        routes: &[route("/logfile", "GET")],
        description: "Tail of the log file written by `logging.file.name`.",
    },
    EndpointInfo {
        id: "httpexchanges",
        path: "/httpexchanges",
        methods: "GET",
        routes: &[route("/httpexchanges", "GET")],
        description: "Last HTTP exchanges, when `with_exchange_recording` installed a recorder.",
    },
    EndpointInfo {
        id: "mappings",
        path: "/mappings",
        methods: "GET",
        routes: &[route("/mappings", "GET")],
        description: "Every path the server answers, with its methods and publisher.",
    },
    EndpointInfo {
        id: "startup",
        path: "/startup",
        methods: "GET",
        routes: &[route("/startup", "GET")],
        description: "Startup timeline, when `with_startup_recording` installed a recorder.",
    },
    EndpointInfo {
        id: "qr",
        path: "/qr",
        methods: "GET",
        routes: &[route("/qr", "GET")],
        description: "QR code of the address the application announces.",
    },
];

/// Splits an exposure list into names: `"health, info"` becomes `health`, `info`.
///
/// Commas separate names, surrounding spaces are noise, and the comparison is
/// case-insensitive because property values are written by hand. Empty entries —
/// `"health,,"` — are ignored, and the result is a set so the same name twice
/// means nothing.
fn parse_endpoint_list(value: &str) -> BTreeSet<String> {
    value
        .split(',')
        .map(|name| name.trim().to_ascii_lowercase())
        .filter(|name| !name.is_empty())
        .collect()
}

/// Which management endpoints are served.
///
/// [`EndpointExposure::all`] — the default — serves every endpoint. An include
/// list serves only what it names, an exclude list removes what it names, and a
/// `*` in either one stands for every endpoint. **Exclude wins**: an endpoint that
/// appears on both lists is not served, which is the rule Spring Boot applies, so
/// a narrow include list cannot be widened by a leftover exclude.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EndpointExposure {
    include: Option<BTreeSet<String>>,
    exclude: BTreeSet<String>,
    include_pattern: Option<String>,
    exclude_pattern: Option<String>,
}

impl EndpointExposure {
    /// Serves every endpoint.
    pub fn all() -> Self {
        Self::default()
    }

    /// Reads the two exposure lists as they are written in the configuration.
    ///
    /// `None` means the property is absent: no include list serves everything, and
    /// no exclude list removes nothing. An empty value is not the same as an
    /// absent one — `include = ""` serves nothing, because it is an include list
    /// that names no endpoint.
    pub fn from_patterns(include: Option<&str>, exclude: Option<&str>) -> Self {
        Self {
            include: include.map(parse_endpoint_list),
            exclude: exclude.map(parse_endpoint_list).unwrap_or_default(),
            include_pattern: include.map(str::to_owned),
            exclude_pattern: exclude.map(str::to_owned),
        }
    }

    /// Whether the endpoint called `id` is served.
    pub fn is_exposed(&self, id: &str) -> bool {
        let id = id.trim().to_ascii_lowercase();
        if self.exclude.contains(WILDCARD) || self.exclude.contains(&id) {
            return false;
        }
        match &self.include {
            None => true,
            Some(include) => include.contains(WILDCARD) || include.contains(&id),
        }
    }

    /// The include list as it was written, when there is one.
    pub fn include_pattern(&self) -> Option<&str> {
        self.include_pattern.as_deref()
    }

    /// The exclude list as it was written, when there is one.
    pub fn exclude_pattern(&self) -> Option<&str> {
        self.exclude_pattern.as_deref()
    }

    /// Whether neither list was configured, which means every endpoint is served.
    pub fn is_unrestricted(&self) -> bool {
        self.include_pattern.is_none() && self.exclude_pattern.is_none()
    }
}

/// Where the management endpoints live and which ones are served.
///
/// [`EndpointSettings::from_environment`] is the whole integration: it reads
/// `management.endpoints.web.base-path`, `…exposure.include`, and
/// `…exposure.exclude`, and validates the base path. An application that
/// configures nothing keeps [`DEFAULT_BASE_PATH`] and serves everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointSettings {
    base_path: String,
    exposure: EndpointExposure,
}

impl Default for EndpointSettings {
    fn default() -> Self {
        Self {
            base_path: DEFAULT_BASE_PATH.to_owned(),
            exposure: EndpointExposure::all(),
        }
    }
}

impl EndpointSettings {
    /// The defaults: `/actuator`, every endpoint served.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads the `management.endpoints.web.*` properties.
    ///
    /// Returns an [`EndpointError`] for a base path that cannot prefix a route,
    /// so a typo fails the startup instead of moving the endpoints somewhere
    /// unknown at runtime.
    pub fn from_environment(environment: &Environment) -> Result<Self, EndpointError> {
        let base_path = match environment.get(BASE_PATH_PROPERTY) {
            Some(value) => normalize_base_path(value)?,
            None => DEFAULT_BASE_PATH.to_owned(),
        };
        Ok(Self {
            base_path,
            exposure: EndpointExposure::from_patterns(
                environment.get(EXPOSURE_INCLUDE_PROPERTY),
                environment.get(EXPOSURE_EXCLUDE_PROPERTY),
            ),
        })
    }

    /// Prefix the endpoints live under; empty means the root.
    pub fn base_path(&self) -> &str {
        &self.base_path
    }

    /// Prefix as it is shown: `/` when the endpoints live at the root.
    pub fn display_base_path(&self) -> &str {
        if self.base_path.is_empty() {
            "/"
        } else {
            &self.base_path
        }
    }

    /// The exposure policy in effect.
    pub fn exposure(&self) -> &EndpointExposure {
        &self.exposure
    }

    /// Whether the endpoint called `id` is served.
    pub fn is_exposed(&self, id: &str) -> bool {
        self.exposure.is_exposed(id)
    }

    /// How many known endpoints this policy serves.
    pub fn exposed_count(&self) -> usize {
        ACTUATOR_ENDPOINTS
            .iter()
            .filter(|endpoint| self.is_exposed(endpoint.id))
            .count()
    }

    /// The index document: what exists, where it lives, and whether it is served.
    ///
    /// Every known endpoint appears, including the ones the exposure policy turned
    /// off, marked `"enabled": false`: an endpoint that answers `404` leaves a
    /// client with nowhere to learn that it exists and how to turn it on, so the
    /// index — always served — is that place. The lists are echoed exactly as they
    /// were configured, and `null` means the property is absent.
    ///
    /// `href` is absolute when `host` is given (the `Host` header of the request,
    /// with `scheme` from `X-Forwarded-Proto` so it stays right behind a proxy) and
    /// relative otherwise. The JSON is built by hand like the rest of the payloads
    /// this crate renders, so nothing here needs a serializer.
    pub fn index_json(&self, host: Option<&str>, scheme: &str) -> String {
        let mut json = String::with_capacity(512 + ACTUATOR_ENDPOINTS.len() * 192);
        json.push_str("{\"basePath\":");
        json.push_str(&crate::json_string_literal(self.display_base_path()));
        json.push_str(&format!(
            ",\"exposed\":{},\"total\":{}",
            self.exposed_count(),
            ACTUATOR_ENDPOINTS.len()
        ));
        json.push_str(",\"exposure\":{\"include\":");
        push_optional_string(&mut json, self.exposure.include_pattern());
        json.push_str(",\"exclude\":");
        push_optional_string(&mut json, self.exposure.exclude_pattern());
        json.push_str("},\"endpoints\":[");
        for (index, endpoint) in ACTUATOR_ENDPOINTS.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            let path = self.path_of(endpoint.path);
            let enabled = self.is_exposed(endpoint.id);
            json.push_str("{\"id\":");
            json.push_str(&crate::json_string_literal(endpoint.id));
            json.push_str(",\"path\":");
            json.push_str(&crate::json_string_literal(&path));
            json.push_str(",\"href\":");
            let href = match host {
                Some(host) => format!("{scheme}://{host}{path}"),
                None => path,
            };
            json.push_str(&crate::json_string_literal(&href));
            json.push_str(",\"methods\":");
            json.push_str(&crate::json_string_literal(endpoint.methods));
            json.push_str(&format!(",\"enabled\":{enabled}"));
            json.push_str(",\"description\":");
            json.push_str(&crate::json_string_literal(endpoint.description));
            json.push('}');
        }
        json.push_str("]}");
        json
    }

    /// Full path of an endpoint: `/actuator` plus `/health`, `/health` at the root.
    pub fn path_of(&self, relative: &str) -> String {
        debug_assert!(relative.starts_with('/'), "{relative} is not a path");
        format!("{}{relative}", self.base_path)
    }

    /// Moves the endpoints under `base_path`, validating it first.
    pub fn with_base_path(mut self, base_path: &str) -> Result<Self, EndpointError> {
        self.base_path = normalize_base_path(base_path)?;
        Ok(self)
    }

    /// Replaces the exposure policy.
    pub fn with_exposure(mut self, exposure: EndpointExposure) -> Self {
        self.exposure = exposure;
        self
    }
}

/// Writes a JSON string or `null`.
fn push_optional_string(json: &mut String, value: Option<&str>) {
    match value {
        Some(value) => json.push_str(&crate::json_string_literal(value)),
        None => json.push_str("null"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(value: &str) -> Result<EndpointSettings, EndpointError> {
        EndpointSettings::new().with_base_path(value)
    }

    #[test]
    fn base_path_defaults_to_actuator_and_keeps_a_missing_slash() {
        assert_eq!(
            settings("actuator").expect("valid").base_path(),
            "/actuator"
        );
        assert_eq!(EndpointSettings::new().base_path(), DEFAULT_BASE_PATH);
        assert_eq!(
            EndpointSettings::new().display_base_path(),
            DEFAULT_BASE_PATH,
            "the default is already a path"
        );
    }

    #[test]
    fn base_path_drops_a_trailing_slash_and_root_means_the_root() {
        assert_eq!(
            settings("/actuator/").expect("valid").base_path(),
            "/actuator"
        );
        assert_eq!(
            settings(" /manage/ ").expect("valid").base_path(),
            "/manage"
        );
        for root in ["", "/", "//"] {
            let settings = settings(root).expect("root is valid");
            assert_eq!(settings.base_path(), "", "{root:?} means the root");
            assert_eq!(settings.display_base_path(), "/");
            assert_eq!(settings.path_of("/health"), "/health");
        }
    }

    #[test]
    fn base_path_rejects_what_cannot_prefix_a_route() {
        for (value, expected) in [
            ("/act uator", "whitespace"),
            ("/actuator?x=1", "query"),
            ("/actuator#top", "fragment"),
            ("/../secrets", "`..`"),
        ] {
            let error = settings(value).expect_err("invalid");
            match error {
                EndpointError::InvalidBasePath {
                    value: seen,
                    reason,
                } => {
                    assert_eq!(seen, value, "the error names the value");
                    assert!(reason.contains(expected), "{reason} mentions {expected}");
                }
            }
        }
    }

    #[test]
    fn path_of_joins_the_base_path_and_the_relative_path() {
        let settings = settings("/manage").expect("valid");
        assert_eq!(settings.path_of("/health"), "/manage/health");
        assert_eq!(settings.path_of("/metrics/:name"), "/manage/metrics/:name");
    }

    #[test]
    fn exposure_serves_everything_by_default() {
        let exposure = EndpointExposure::all();
        assert!(exposure.is_unrestricted());
        assert!(exposure.is_exposed("health"));
        assert!(exposure.is_exposed("httpexchanges"));
        assert_eq!(exposure.include_pattern(), None);
        assert_eq!(exposure.exclude_pattern(), None);
    }

    #[test]
    fn an_include_list_serves_only_what_it_names() {
        let exposure = EndpointExposure::from_patterns(Some("health,info"), None);
        assert!(!exposure.is_unrestricted());
        assert!(exposure.is_exposed("health"));
        assert!(exposure.is_exposed("info"));
        assert!(!exposure.is_exposed("metrics"));
        assert_eq!(exposure.include_pattern(), Some("health,info"));
    }

    #[test]
    fn exposure_lists_tolerate_spaces_case_and_empty_entries() {
        let exposure = EndpointExposure::from_patterns(Some(" Health ,,INFO "), Some(" INFO "));
        assert!(exposure.is_exposed("HEALTH"), "case is not a contract");
        assert!(!exposure.is_exposed("info"), "exclude wins over include");
    }

    #[test]
    fn an_empty_include_list_serves_nothing_and_an_empty_exclude_removes_nothing() {
        let closed = EndpointExposure::from_patterns(Some(""), None);
        assert!(
            !closed.is_exposed("health"),
            "an include list naming nothing"
        );
        assert!(!closed.is_unrestricted(), "but it was configured");

        let open = EndpointExposure::from_patterns(None, Some(""));
        assert!(open.is_exposed("health"));
        assert!(!open.is_unrestricted());
    }

    #[test]
    fn a_wildcard_stands_for_every_endpoint_in_either_list() {
        assert!(EndpointExposure::from_patterns(Some("*"), None).is_exposed("logfile"));
        assert!(
            EndpointExposure::from_patterns(Some("health"), Some("*")).is_exposed("health")
                == false,
            "`*` excluded hides everything, even what the include list names"
        );
        assert!(!EndpointExposure::from_patterns(None, Some("*")).is_exposed("health"));
    }

    #[test]
    fn exclude_removes_an_endpoint_without_touching_the_others() {
        let exposure = EndpointExposure::from_patterns(None, Some("env,logfile"));
        assert!(!exposure.is_exposed("env"));
        assert!(!exposure.is_exposed("LOGFILE"));
        assert!(exposure.is_exposed("health"));
        assert_eq!(exposure.exclude_pattern(), Some("env,logfile"));
    }

    #[test]
    fn settings_read_the_properties_from_the_environment() {
        let mut builder = crate::EnvironmentBuilder::new();
        builder = builder.property("management.endpoints.web.base-path", "/manage");
        builder = builder.property("management.endpoints.web.exposure.include", "health,info");
        builder = builder.property("management.endpoints.web.exposure.exclude", "info");
        let environment = builder.build();

        let settings = EndpointSettings::from_environment(&environment).expect("valid");
        assert_eq!(settings.base_path(), "/manage");
        assert!(settings.is_exposed("health"));
        assert!(!settings.is_exposed("info"), "the exclude list wins");
        assert!(!settings.is_exposed("metrics"));
    }

    #[test]
    fn settings_without_the_properties_keep_the_defaults() {
        let environment = crate::EnvironmentBuilder::new()
            .property("application.name", "demo")
            .build();
        let settings = EndpointSettings::from_environment(&environment).expect("valid");
        assert_eq!(settings, EndpointSettings::new());
        assert!(settings.is_exposed("httpexchanges"));
    }

    #[test]
    fn the_registry_names_the_endpoints_and_their_paths() {
        assert_eq!(ACTUATOR_ENDPOINTS.len(), 18, "one entry per endpoint");
        let ids: Vec<&str> = ACTUATOR_ENDPOINTS.iter().map(|e| e.id).collect();
        assert_eq!(ids.first(), Some(&"health"), "the list opens with health");
        assert!(ids.contains(&"httpexchanges") && ids.contains(&"logfile"));
        assert!(ids.contains(&"startup"), "the timeline is discoverable too");
        assert_eq!(
            ids.windows(2).filter(|pair| pair[0] == pair[1]).count(),
            0,
            "no repeated id: the exposure lists would not tell them apart"
        );
        for endpoint in ACTUATOR_ENDPOINTS {
            assert!(endpoint.path.starts_with('/'), "{}", endpoint.path);
            assert!(!endpoint.description.is_empty(), "{}", endpoint.id);
            assert!(
                !endpoint.path.contains(':') && !endpoint.path.ends_with('/'),
                "{} is a prefix, not a route",
                endpoint.path
            );
        }
    }

    #[test]
    fn every_endpoint_declares_its_routes_and_their_methods() {
        for endpoint in ACTUATOR_ENDPOINTS {
            assert!(!endpoint.routes.is_empty(), "{}", endpoint.id);
            assert_eq!(
                endpoint.routes[0].path, endpoint.path,
                "{}: the endpoint path is its first route",
                endpoint.id
            );
            let mut union: Vec<String> = Vec::new();
            for route in endpoint.routes {
                assert!(
                    route.path.starts_with('/'),
                    "{}: {}",
                    endpoint.id,
                    route.path
                );
                let methods = crate::split_methods(route.methods);
                assert!(!methods.is_empty(), "{}: {}", endpoint.id, route.path);
                for method in methods {
                    assert!(method.chars().all(|c| c.is_ascii_uppercase()), "{method}");
                    if !union.contains(&method) {
                        union.push(method);
                    }
                }
            }
            union.sort();
            let mut declared = crate::split_methods(endpoint.methods);
            declared.sort();
            assert_eq!(
                union, declared,
                "{}: the index methods are exactly the methods of its routes",
                endpoint.id
            );
        }
    }

    #[test]
    fn the_index_lists_every_endpoint_with_absolute_hrefs() {
        let settings = EndpointSettings::new();
        let json = settings.index_json(Some("api.example.com:8080"), "http");

        assert!(json.starts_with("{\"basePath\":\"/actuator\",\"exposed\":18,\"total\":18,"));
        assert!(json.ends_with("]}"), "{json}");
        assert_eq!(json.matches("\"id\":").count(), 18);
        assert_eq!(json.matches("\"enabled\":true").count(), 18);
        assert!(json.contains(
            "{\"id\":\"health\",\"path\":\"/actuator/health\",\"href\":\"http://api.example.com:8080/actuator/health\",\"methods\":\"GET\",\"enabled\":true,\"description\":\"Aggregate health, with liveness and readiness probes under it.\"}"
        ), "{json}");
        assert!(json.contains("\"exposure\":{\"include\":null,\"exclude\":null}"));
        assert!(json.contains(
            "{\"id\":\"refresh\",\"path\":\"/actuator/refresh\",\"href\":\"http://api.example.com:8080/actuator/refresh\",\"methods\":\"POST\""
        ), "{json}");
    }

    #[test]
    fn a_restricted_index_keeps_the_hidden_endpoints_visible_but_disabled() {
        let settings = EndpointSettings::new().with_exposure(EndpointExposure::from_patterns(
            Some("health,info"),
            Some("info"),
        ));
        let json = settings.index_json(None, "http");

        assert!(json.contains("\"exposed\":1,\"total\":18"), "{json}");
        assert!(json.contains("\"exposure\":{\"include\":\"health,info\",\"exclude\":\"info\"}"));
        assert!(json.contains("\"id\":\"info\",\"path\":\"/actuator/info\",\"href\":\"/actuator/info\",\"methods\":\"GET\",\"enabled\":false"), "{json}");
        assert!(json.contains("\"id\":\"beans\",\"path\":\"/actuator/beans\",\"href\":\"/actuator/beans\",\"methods\":\"GET\",\"enabled\":false"), "{json}");
        assert_eq!(json.matches("\"enabled\":true").count(), 1);
        assert_eq!(settings.exposed_count(), 1);
    }

    #[test]
    fn the_index_at_the_root_publishes_root_paths() {
        let settings = settings("/").expect("root");
        let json = settings.index_json(None, "http");

        assert!(
            json.starts_with("{\"basePath\":\"/\",\"exposed\":18"),
            "{json}"
        );
        assert!(
            json.contains("\"path\":\"/health\",\"href\":\"/health\""),
            "{json}"
        );
        assert!(settings.path_of("/health") == "/health");
    }

    #[test]
    fn the_index_escapes_what_the_configuration_wrote() {
        let settings = EndpointSettings::new()
            .with_exposure(EndpointExposure::from_patterns(Some("he\"alth,x"), None));
        let json = settings.index_json(None, "http");

        assert!(
            json.contains("\"exposure\":{\"include\":\"he\\\"alth,x\",\"exclude\":null}"),
            "{json}"
        );
    }

    #[test]
    fn settings_report_a_bad_base_path_with_the_value_in_the_message() {
        let environment = crate::EnvironmentBuilder::new()
            .property(BASE_PATH_PROPERTY, "/actuator/../secrets")
            .build();
        let error = EndpointSettings::from_environment(&environment).expect_err("invalid");
        assert!(error.to_string().contains("/actuator/../secrets"));
    }
}
