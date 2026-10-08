//! Route mappings: every path the server answers, and which of its parts published it.
//!
//! Spring Boot's `/actuator/mappings` shows the request mappings the context
//! registered, which is how an operator answers "what does this service actually
//! answer?" without reading the source. Linda has two publishers: the application
//! (the routes its controllers register) and the framework (the management
//! endpoints). This module owns the table that joins both, the grouping a reader
//! wants — one row per path with every method it accepts — and the document
//! `/actuator/mappings` serves.
//!
//! The actuator's own rows are not listed here by hand: they come from
//! [`ACTUATOR_ENDPOINTS`](crate::endpoints::ACTUATOR_ENDPOINTS), which every
//! endpoint already has to keep current for the index and the router, so the
//! mappings cannot silently miss one.

use crate::endpoints::{EndpointSettings, ACTUATOR_ENDPOINTS};
use std::collections::BTreeMap;

/// Who published a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MappingOrigin {
    /// A route of the application itself.
    Application,
    /// A management endpoint of the framework.
    Actuator,
}

impl MappingOrigin {
    /// How the origin is written in the document.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Application => "application",
            Self::Actuator => "actuator",
        }
    }

    /// Reads an origin from its published name; case-insensitive.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "application" => Some(Self::Application),
            "actuator" => Some(Self::Actuator),
            _ => None,
        }
    }
}

/// One route: a path and the single method it accepts.
///
/// An application registers these from the metadata its controllers publish:
/// [`RouteMapping::new`] takes what a controller description holds and marks it as
/// the application's. The actuator's own rows come from
/// [`Mappings::with_actuator_endpoints`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteMapping {
    /// Path as the router registered it (`/pets/:id`).
    pub path: String,
    /// HTTP method, upper case.
    pub method: String,
    /// Who published the route.
    pub origin: MappingOrigin,
    /// Endpoint id of the framework that published it, when it is not the application.
    pub endpoint: Option<String>,
}

impl RouteMapping {
    /// A route of the application.
    ///
    /// The method is trimmed and upper-cased, so `"get"` and `" GET "` both land as
    /// `GET`; the path is kept as given, because normalizing it would stop a reader
    /// from spotting the exact string the router registered.
    pub fn new(path: impl Into<String>, method: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            method: method.into().trim().to_ascii_uppercase(),
            origin: MappingOrigin::Application,
            endpoint: None,
        }
    }

    /// A route published by management endpoint `endpoint`.
    pub fn from_actuator(
        path: impl Into<String>,
        method: impl Into<String>,
        endpoint: impl Into<String>,
    ) -> Self {
        Self {
            path: path.into(),
            method: method.into().trim().to_ascii_uppercase(),
            origin: MappingOrigin::Actuator,
            endpoint: Some(endpoint.into()),
        }
    }

    /// The same route, attributed to another origin.
    pub fn with_origin(mut self, origin: MappingOrigin) -> Self {
        self.origin = origin;
        self
    }
}

/// Splits a method list like `"GET, DELETE"` into methods, upper-cased and unique.
///
/// The endpoint table writes the methods a route accepts in one string because that
/// is what a reader wants there; a mapping needs one row per method, so the table
/// is split. Empty entries are ignored and duplicates collapse, so a typo in the
/// table cannot publish two identical rows.
pub fn split_methods(methods: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for method in methods.split(',') {
        let method = method.trim().to_ascii_uppercase();
        if method.is_empty() || seen.contains(&method) {
            continue;
        }
        seen.push(method);
    }
    seen
}

/// One row of the mappings table: a path and every method it accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingEntry {
    /// Path, as registered.
    pub path: String,
    /// Methods accepted on that path, sorted and without duplicates.
    pub methods: Vec<String>,
    /// Who published it.
    pub origin: MappingOrigin,
    /// Endpoint id of the framework, when there is one.
    pub endpoint: Option<String>,
}

/// The mappings table: every route the server answers.
#[derive(Debug, Clone, Default)]
pub struct Mappings {
    routes: Vec<RouteMapping>,
}

impl Mappings {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// A table with the routes of an application.
    pub fn from_routes(routes: impl IntoIterator<Item = RouteMapping>) -> Self {
        Self {
            routes: routes.into_iter().collect(),
        }
    }

    /// Adds one route.
    pub fn with_route(mut self, route: RouteMapping) -> Self {
        self.routes.push(route);
        self
    }

    /// Adds several routes.
    pub fn with_routes(mut self, routes: impl IntoIterator<Item = RouteMapping>) -> Self {
        self.routes.extend(routes);
        self
    }

    /// Drops every route published by management endpoint `endpoint`.
    ///
    /// The table derives an endpoint's routes from [`ACTUATOR_ENDPOINTS`], which is
    /// fixed at compile time; an endpoint whose registered routes are decided at
    /// runtime — the health groups — rebuilds its own rows with this, so the
    /// document never describes a path nobody answers. Routes of the application
    /// and of other endpoints are untouched.
    pub fn without_endpoint(mut self, endpoint: &str) -> Self {
        self.routes
            .retain(|route| route.endpoint.as_deref() != Some(endpoint));
        self
    }

    /// Adds the routes of every management endpoint the settings expose.
    ///
    /// The index — the document at the base path, which is not an entry of
    /// [`ACTUATOR_ENDPOINTS`] — is added as `index`, and so is this endpoint
    /// itself; an endpoint the exposure policy turned off is not registered in the
    /// router at all, so it is not a mapping either. A route whose path is also
    /// published by the application stays as two rows: the table never hides who
    /// answers what.
    pub fn with_actuator_endpoints(mut self, settings: &EndpointSettings) -> Self {
        let index_path = if settings.base_path().is_empty() {
            "/".to_owned()
        } else {
            settings.base_path().to_owned()
        };
        self.routes
            .push(RouteMapping::from_actuator(index_path, "GET", "index"));
        for endpoint in ACTUATOR_ENDPOINTS {
            if !settings.is_exposed(endpoint.id) {
                continue;
            }
            for route in endpoint.routes {
                for method in split_methods(route.methods) {
                    self.routes.push(RouteMapping::from_actuator(
                        settings.path_of(route.path),
                        method,
                        endpoint.id,
                    ));
                }
            }
        }
        self
    }

    /// Every route, in registration order.
    pub fn routes(&self) -> &[RouteMapping] {
        &self.routes
    }

    /// How many routes (path and method pairs) the table holds.
    pub fn len(&self) -> usize {
        self.routes.len()
    }

    /// Whether the table is empty.
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    /// The rows a reader wants: one per path and origin, methods sorted.
    ///
    /// Rows are ordered by path and then by origin, so the same application always
    /// publishes the same document, whatever order its controllers were registered
    /// in. Paths are grouped exactly (`/pets` and `/pets/:id` are different rows)
    /// and a path answered by both the application and the actuator keeps one row
    /// per origin instead of merging them.
    pub fn entries(&self) -> Vec<MappingEntry> {
        self.entries_of(None)
    }

    /// [`Mappings::entries`] restricted to one origin, when one is given.
    pub fn entries_of(&self, origin: Option<MappingOrigin>) -> Vec<MappingEntry> {
        let mut grouped: BTreeMap<(String, MappingOrigin), MappingEntry> = BTreeMap::new();
        for route in &self.routes {
            if let Some(wanted) = origin {
                if route.origin != wanted {
                    continue;
                }
            }
            let entry = grouped
                .entry((route.path.clone(), route.origin))
                .or_insert_with(|| MappingEntry {
                    path: route.path.clone(),
                    methods: Vec::new(),
                    origin: route.origin,
                    endpoint: route.endpoint.clone(),
                });
            if !entry.methods.contains(&route.method) {
                entry.methods.push(route.method.clone());
            }
        }
        let mut entries: Vec<MappingEntry> = grouped.into_values().collect();
        for entry in &mut entries {
            entry.methods.sort();
        }
        entries
    }

    /// Routes per origin, in the order the origins are declared.
    pub fn routes_by_origin(&self) -> Vec<(MappingOrigin, usize)> {
        let mut application = 0;
        let mut actuator = 0;
        for route in &self.routes {
            match route.origin {
                MappingOrigin::Application => application += 1,
                MappingOrigin::Actuator => actuator += 1,
            }
        }
        vec![
            (MappingOrigin::Application, application),
            (MappingOrigin::Actuator, actuator),
        ]
    }

    /// The mappings document, with the same shape `/actuator/mappings` serves.
    ///
    /// `basePath` is echoed for the same reason the index echoes it — a client
    /// should not have to guess where the management endpoints live — `total`
    /// counts routes and `paths` counts rows, `routesByOrigin` splits the total
    /// between the application and the framework, and `mappings` carries the
    /// grouped rows. `origin` filters the rows when a client only wants one side;
    /// `null` means every row.
    ///
    /// The JSON is built by hand like the rest of the documents this crate renders,
    /// so nothing here needs a serializer.
    pub fn mappings_json(
        &self,
        settings: &EndpointSettings,
        origin: Option<MappingOrigin>,
    ) -> String {
        let entries = self.entries_of(origin);
        let filtered = origin.is_some();
        let total = if filtered {
            self.routes
                .iter()
                .filter(|route| Some(route.origin) == origin)
                .count()
        } else {
            self.routes.len()
        };
        let mut json = String::with_capacity(256 + entries.len() * 96);
        json.push_str("{\"basePath\":");
        json.push_str(&crate::json_string_literal(settings.display_base_path()));
        json.push_str(&format!(",\"total\":{total},\"paths\":{}", entries.len()));
        json.push_str(&format!(",\"returned\":{}", entries.len()));
        json.push_str(",\"routesByOrigin\":{");
        for (index, (origin, count)) in self.routes_by_origin().into_iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str(&crate::json_string_literal(origin.as_str()));
            json.push_str(&format!(":{count}"));
        }
        json.push_str("},\"origin\":");
        match origin {
            Some(origin) => json.push_str(&crate::json_string_literal(origin.as_str())),
            None => json.push_str("null"),
        }
        json.push_str(",\"mappings\":[");
        for (index, entry) in entries.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str("{\"path\":");
            json.push_str(&crate::json_string_literal(&entry.path));
            json.push_str(",\"methods\":[");
            for (method_index, method) in entry.methods.iter().enumerate() {
                if method_index > 0 {
                    json.push(',');
                }
                json.push_str(&crate::json_string_literal(method));
            }
            json.push_str("],\"origin\":");
            json.push_str(&crate::json_string_literal(entry.origin.as_str()));
            json.push_str(",\"endpoint\":");
            match &entry.endpoint {
                Some(endpoint) => json.push_str(&crate::json_string_literal(endpoint)),
                None => json.push_str("null"),
            }
            json.push('}');
        }
        json.push_str("]}");
        json
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn application(path: &str, method: &str) -> RouteMapping {
        RouteMapping::new(path, method)
    }

    #[test]
    fn an_endpoint_can_take_its_rows_back_to_publish_them_again() {
        let settings = EndpointSettings::new();
        let mappings =
            Mappings::from_routes([application("/pets", "GET")]).with_actuator_endpoints(&settings);
        let before = mappings.len();
        let health_rows = mappings
            .routes()
            .iter()
            .filter(|route| route.endpoint.as_deref() == Some("health"))
            .count();
        assert!(health_rows > 0, "the table declares the health routes");

        let rebuilt = mappings
            .without_endpoint("health")
            .with_route(RouteMapping::from_actuator(
                settings.path_of("/health"),
                "GET",
                "health",
            ));

        // The application's row and every other endpoint survived, the health rows
        // of the table are gone, and the one that was put back is there.
        assert_eq!(rebuilt.len(), before - health_rows + 1);
        assert!(rebuilt
            .routes()
            .iter()
            .any(|route| route.origin == MappingOrigin::Application && route.path == "/pets"));
        assert!(rebuilt
            .routes()
            .iter()
            .any(|route| route.endpoint.as_deref() == Some("info")));
        assert_eq!(
            rebuilt
                .routes()
                .iter()
                .filter(|route| route.endpoint.as_deref() == Some("health"))
                .count(),
            1
        );
        assert!(!rebuilt
            .routes()
            .iter()
            .any(|route| route.path == settings.path_of("/health/liveness")));
    }

    #[test]
    fn a_mapping_is_plain_data_and_normalizes_its_method() {
        let route = RouteMapping::new("/pets", " get ");
        assert_eq!(route.path, "/pets");
        assert_eq!(route.method, "GET");
        assert_eq!(route.origin, MappingOrigin::Application);
        assert_eq!(route.endpoint, None);

        let actuator = RouteMapping::from_actuator("/actuator/health", "get", "health");
        assert_eq!(actuator.origin, MappingOrigin::Actuator);
        assert_eq!(actuator.endpoint.as_deref(), Some("health"));
        assert_eq!(
            actuator.with_origin(MappingOrigin::Application).origin,
            MappingOrigin::Application
        );
    }

    #[test]
    fn the_origin_reads_and_writes_its_published_name() {
        assert_eq!(MappingOrigin::Application.as_str(), "application");
        assert_eq!(MappingOrigin::Actuator.as_str(), "actuator");
        assert_eq!(
            MappingOrigin::parse(" Actuator "),
            Some(MappingOrigin::Actuator)
        );
        assert_eq!(
            MappingOrigin::parse("APPLICATION"),
            Some(MappingOrigin::Application)
        );
        assert_eq!(MappingOrigin::parse("framework"), None);
    }

    #[test]
    fn a_method_list_splits_into_one_row_per_method() {
        assert_eq!(split_methods("GET"), vec!["GET"]);
        assert_eq!(split_methods("GET, DELETE"), vec!["GET", "DELETE"]);
        assert_eq!(split_methods(" get ,, post , GET "), vec!["GET", "POST"]);
        assert_eq!(split_methods(""), Vec::<String>::new());
        assert_eq!(split_methods(" , "), Vec::<String>::new());
    }

    #[test]
    fn the_table_groups_a_path_with_every_method_it_accepts() {
        let mappings = Mappings::from_routes([
            application("/pets", "GET"),
            application("/pets", "POST"),
            application("/pets/:id", "DELETE"),
            application("/pets/:id", "GET"),
            application("/pets/:id", "PUT"),
            application("/pets/:id", "PATCH"),
        ]);

        let entries = mappings.entries();
        assert_eq!(entries.len(), 2, "two paths, six routes");
        assert_eq!(mappings.len(), 6);
        assert_eq!(entries[0].path, "/pets");
        assert_eq!(entries[0].methods, vec!["GET", "POST"]);
        assert_eq!(entries[1].path, "/pets/:id");
        assert_eq!(
            entries[1].methods,
            vec!["DELETE", "GET", "PATCH", "PUT"],
            "sorted, so the document does not depend on registration order"
        );
    }

    #[test]
    fn registration_order_does_not_change_the_document() {
        let forward = Mappings::from_routes([
            application("/b", "POST"),
            application("/a", "GET"),
            application("/b", "GET"),
        ]);
        let backward = Mappings::from_routes([
            application("/b", "GET"),
            application("/a", "GET"),
            application("/b", "POST"),
        ]);

        assert_eq!(forward.entries(), backward.entries());
    }

    #[test]
    fn the_same_path_from_two_origins_keeps_two_rows() {
        let settings = EndpointSettings::new();
        let mappings = Mappings::from_routes([application("/actuator/health", "GET")])
            .with_actuator_endpoints(&settings);

        let rows = mappings.entries_of(Some(MappingOrigin::Application));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, "/actuator/health");

        let health = mappings
            .entries()
            .into_iter()
            .filter(|entry| entry.path == "/actuator/health")
            .collect::<Vec<_>>();
        assert_eq!(health.len(), 2, "the table never hides who answers what");
        assert_eq!(health[0].origin, MappingOrigin::Application);
        assert_eq!(health[1].origin, MappingOrigin::Actuator);
        assert_eq!(health[1].endpoint.as_deref(), Some("health"));
    }

    #[test]
    fn the_actuator_rows_come_from_the_endpoint_registry() {
        let settings = EndpointSettings::new();
        let mappings = Mappings::new().with_actuator_endpoints(&settings);

        // The index is a route without an entry in the registry of its own.
        let routes = mappings.routes();
        assert!(routes
            .iter()
            .any(|route| route.path == "/actuator" && route.endpoint.as_deref() == Some("index")));
        // Health answers three paths; loggers two methods on one.
        assert_eq!(
            routes
                .iter()
                .filter(|route| route.endpoint.as_deref() == Some("health"))
                .map(|route| route.path.as_str())
                .collect::<Vec<_>>(),
            vec![
                "/actuator/health",
                "/actuator/health/liveness",
                "/actuator/health/readiness"
            ]
        );
        let loggers = routes
            .iter()
            .filter(|route| route.endpoint.as_deref() == Some("loggers"))
            .collect::<Vec<_>>();
        assert_eq!(
            loggers.len(),
            3,
            "GET and POST on /loggers/:name, GET on /loggers"
        );
        assert!(loggers
            .iter()
            .any(|route| route.path == "/actuator/loggers/:name" && route.method == "POST"));
        assert_eq!(
            mappings.routes_by_origin(),
            vec![
                (MappingOrigin::Application, 0),
                (MappingOrigin::Actuator, mappings.len())
            ]
        );
    }

    #[test]
    fn an_excluded_endpoint_is_not_a_mapping() {
        let settings = EndpointSettings::new().with_exposure(
            crate::EndpointExposure::from_patterns(Some("health,info"), None),
        );
        let mappings = Mappings::new().with_actuator_endpoints(&settings);

        assert!(mappings
            .routes()
            .iter()
            .all(|route| matches!(route.endpoint.as_deref(), Some("index" | "health" | "info"))));
        assert_eq!(
            mappings.len(),
            1 + 3 + 1,
            "the index, the three health paths, and info"
        );
    }

    #[test]
    fn the_base_path_moves_the_actuator_rows() {
        let settings = EndpointSettings::new()
            .with_base_path("/manage")
            .expect("valid base path");
        let mappings = Mappings::new().with_actuator_endpoints(&settings);

        assert!(mappings
            .routes()
            .iter()
            .filter(|route| route.endpoint.as_deref() == Some("index"))
            .any(|route| route.path == "/manage"));
        assert!(mappings
            .routes()
            .iter()
            .any(|route| route.path == "/manage/health"));
        assert!(!mappings
            .routes()
            .iter()
            .any(|route| route.path.starts_with("/actuator")));
    }

    #[test]
    fn the_document_publishes_both_sides_and_the_counts() {
        let settings = EndpointSettings::new();
        let mappings = Mappings::from_routes([
            application("/api/v1/pets", "GET"),
            application("/api/v1/pets", "POST"),
            application("/api/v1/pets/:id", "DELETE"),
        ])
        .with_actuator_endpoints(&settings);

        let json = mappings.mappings_json(&settings, None);

        assert!(
            json.starts_with("{\"basePath\":\"/actuator\",\"total\":"),
            "{json}"
        );
        assert!(json.contains(",\"origin\":null,"), "{json}");
        assert!(json.contains("{\"path\":\"/api/v1/pets\",\"methods\":[\"GET\",\"POST\"],\"origin\":\"application\",\"endpoint\":null}"), "{json}");
        assert!(json.contains("{\"path\":\"/api/v1/pets/:id\",\"methods\":[\"DELETE\"],\"origin\":\"application\",\"endpoint\":null}"), "{json}");
        assert!(json.contains("{\"path\":\"/actuator/health\",\"methods\":[\"GET\"],\"origin\":\"actuator\",\"endpoint\":\"health\"}"), "{json}");
        assert!(json.contains("{\"path\":\"/actuator/loggers/:name\",\"methods\":[\"GET\",\"POST\"],\"origin\":\"actuator\",\"endpoint\":\"loggers\"}"), "{json}");
        assert!(json.ends_with("]}"), "{json}");
        // Three application routes plus every actuator route the table holds.
        let actuator_routes = mappings.len() - 3;
        assert!(
            json.contains(&format!("\"total\":{}", 3 + actuator_routes)),
            "{json}"
        );
        assert!(
            json.contains(&format!(
                "\"routesByOrigin\":{{\"application\":3,\"actuator\":{actuator_routes}}}"
            )),
            "{json}"
        );
        // Grouped rows: the two application paths plus one row per actuator path
        // that answers at least one method, and the application pair comes first.
        let entries = mappings.entries();
        assert!(
            json.contains(&format!("\"paths\":{}", entries.len())),
            "{json}"
        );
        assert!(
            json.contains(&format!("\"returned\":{}", entries.len())),
            "{json}"
        );
    }

    #[test]
    fn the_document_can_be_filtered_to_one_origin() {
        let settings = EndpointSettings::new();
        let mappings =
            Mappings::from_routes([application("/pets", "GET")]).with_actuator_endpoints(&settings);

        let json = mappings.mappings_json(&settings, Some(MappingOrigin::Application));

        assert!(
            json.contains("\"total\":1,\"paths\":1,\"returned\":1"),
            "{json}"
        );
        assert!(
            json.contains("\"origin\":\"application\",\"mappings\":[{\"path\":\"/pets\""),
            "{json}"
        );
        assert!(
            !json.contains("\"actuator\",\"endpoint\""),
            "no actuator rows: {json}"
        );
        // The split is still published whole, so a client can see what it filtered out.
        assert!(
            json.contains("\"routesByOrigin\":{\"application\":1,"),
            "{json}"
        );

        let actuator_only = mappings.mappings_json(&settings, Some(MappingOrigin::Actuator));
        assert!(
            !actuator_only.contains("\"path\":\"/pets\""),
            "{actuator_only}"
        );
        assert!(
            actuator_only.contains("\"path\":\"/actuator\""),
            "{actuator_only}"
        );
    }

    #[test]
    fn the_document_escapes_what_the_routes_say() {
        let settings = EndpointSettings::new();
        let mappings = Mappings::from_routes([application("/pets\"x", "GET")]);
        let json = mappings.mappings_json(&settings, None);

        assert!(json.contains("{\"path\":\"/pets\\\"x\""), "{json}");
    }

    #[test]
    fn an_empty_application_still_publishes_the_actuator() {
        let settings = EndpointSettings::new();
        let mappings = Mappings::new().with_actuator_endpoints(&settings);

        assert!(!mappings.is_empty());
        assert_eq!(
            mappings.routes_by_origin()[0],
            (MappingOrigin::Application, 0)
        );
        let json = mappings.mappings_json(&settings, Some(MappingOrigin::Application));
        assert!(json.contains("\"mappings\":[]"), "{json}");
    }
}
