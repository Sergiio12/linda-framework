use axum::handler::Handler;
use axum::http::StatusCode;
use axum::routing::{delete, get, patch, post, put, MethodRouter};
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use tokio::net::TcpListener;

/// Metadata for a route added through [`WebApplication`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RouteDescription {
    pub path: String,
    pub method: String,
}

/// Optional OpenAPI details for one route operation.
#[derive(Debug, Clone)]
pub struct OpenApiOperation {
    path: String,
    method: String,
    summary: Option<String>,
    description: Option<String>,
    tags: Vec<String>,
    request_body: Option<Value>,
    responses: BTreeMap<String, Value>,
    bearer_auth: bool,
}

impl OpenApiOperation {
    /// Creates metadata for a route path and HTTP method.
    ///
    /// The path accepts Axum (`:id`, `*tail`) and OpenAPI (`{id}`) parameter
    /// syntax. The method is normalized to lowercase.
    pub fn new(path: impl Into<String>, method: impl AsRef<str>) -> Self {
        Self {
            path: path.into(),
            method: method.as_ref().to_ascii_lowercase(),
            summary: None,
            description: None,
            tags: Vec::new(),
            request_body: None,
            responses: BTreeMap::new(),
            bearer_auth: false,
        }
    }

    /// Sets the short operation summary shown by OpenAPI clients.
    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// Sets the longer operation description.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds an OpenAPI tag to the operation.
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        let tag = tag.into();
        if !self.tags.contains(&tag) {
            self.tags.push(tag);
        }
        self
    }

    /// Marks this operation as requiring an HTTP Bearer JWT.
    ///
    /// The generated document includes a shared `bearerAuth` security scheme.
    /// This documents the contract; it does not install authentication middleware.
    pub fn bearer_auth(mut self) -> Self {
        self.bearer_auth = true;
        self
    }

    /// Describes a JSON request body using an explicit OpenAPI schema.
    pub fn request_body_schema(mut self, schema: Value, required: bool) -> Self {
        self.request_body = Some(json!({
            "required": required,
            "content": {
                "application/json": { "schema": schema }
            }
        }));
        self
    }

    /// Adds a response with no content schema, such as a `204 No Content`.
    pub fn response(mut self, status: StatusCode, description: impl Into<String>) -> Self {
        self.responses.insert(
            status.as_u16().to_string(),
            json!({ "description": description.into() }),
        );
        self
    }

    /// Adds a JSON response and its explicit OpenAPI schema.
    pub fn response_with_schema(
        mut self,
        status: StatusCode,
        description: impl Into<String>,
        schema: Value,
    ) -> Self {
        self.responses.insert(
            status.as_u16().to_string(),
            json!({
                "description": description.into(),
                "content": {
                    "application/json": { "schema": schema }
                }
            }),
        );
        self
    }
}

/// Axum application builder used by the web starter.
#[derive(Clone)]
pub struct WebApplication {
    router: Router,
    routes: Vec<RouteDescription>,
    openapi_operations: Vec<OpenApiOperation>,
    openapi_title: String,
    openapi_version: String,
}

impl Default for WebApplication {
    fn default() -> Self {
        Self::new()
    }
}

impl WebApplication {
    /// Creates an empty application router.
    pub fn new() -> Self {
        Self {
            router: Router::new(),
            routes: Vec::new(),
            openapi_operations: Vec::new(),
            openapi_title: "Linda API".to_owned(),
            openapi_version: "0.1.0".to_owned(),
        }
    }

    /// Wraps an Axum router built directly by the application.
    pub fn from_router(router: Router) -> Self {
        Self {
            router,
            routes: Vec::new(),
            openapi_operations: Vec::new(),
            openapi_title: "Linda API".to_owned(),
            openapi_version: "0.1.0".to_owned(),
        }
    }

    /// Customizes the API `title` and `version` emitted in OpenAPI documents and UI.
    pub fn with_openapi_info(
        mut self,
        title: impl Into<String>,
        version: impl Into<String>,
    ) -> Self {
        self.openapi_title = title.into();
        self.openapi_version = version.into();
        self
    }

    /// Registers a GET handler.
    pub fn get<H, T>(mut self, path: impl Into<String>, handler: H) -> Self
    where
        H: Handler<T, ()> + Clone + Send + 'static,
        T: 'static,
    {
        let path = path.into();
        self.router = self.router.route(&path, get(handler));
        self.routes.push(RouteDescription {
            path,
            method: "get".to_owned(),
        });
        self
    }

    /// Registers a POST handler.
    pub fn post<H, T>(mut self, path: impl Into<String>, handler: H) -> Self
    where
        H: Handler<T, ()> + Clone + Send + 'static,
        T: 'static,
    {
        let path = path.into();
        self.router = self.router.route(&path, post(handler));
        self.routes.push(RouteDescription {
            path,
            method: "post".to_owned(),
        });
        self
    }

    /// Registers a PUT handler.
    pub fn put<H, T>(mut self, path: impl Into<String>, handler: H) -> Self
    where
        H: Handler<T, ()> + Clone + Send + 'static,
        T: 'static,
    {
        let path = path.into();
        self.router = self.router.route(&path, put(handler));
        self.routes.push(RouteDescription {
            path,
            method: "put".to_owned(),
        });
        self
    }

    /// Registers a PATCH handler.
    pub fn patch<H, T>(mut self, path: impl Into<String>, handler: H) -> Self
    where
        H: Handler<T, ()> + Clone + Send + 'static,
        T: 'static,
    {
        let path = path.into();
        self.router = self.router.route(&path, patch(handler));
        self.routes.push(RouteDescription {
            path,
            method: "patch".to_owned(),
        });
        self
    }

    /// Registers a DELETE handler.
    pub fn delete<H, T>(mut self, path: impl Into<String>, handler: H) -> Self
    where
        H: Handler<T, ()> + Clone + Send + 'static,
        T: 'static,
    {
        let path = path.into();
        self.router = self.router.route(&path, delete(handler));
        self.routes.push(RouteDescription {
            path,
            method: "delete".to_owned(),
        });
        self
    }

    /// Adds a pre-built Axum method router.
    pub fn route(mut self, path: impl AsRef<str>, methods: MethodRouter) -> Self {
        self.router = self.router.route(path.as_ref(), methods);
        self
    }

    /// Transforms the Axum router while retaining route and OpenAPI metadata.
    ///
    /// Use this to install middleware or layers, such as an explicit CORS
    /// policy, after registering routes.
    pub fn map_router(mut self, transform: impl FnOnce(Router) -> Router) -> Self {
        self.router = transform(self.router);
        self
    }

    /// Installs `/openapi.json` with an OpenAPI 3.0 document for registered routes.
    ///
    /// Call this after adding route descriptions and operation metadata so the
    /// endpoint captures the complete document.
    pub fn with_openapi(mut self) -> Self {
        let document = self.openapi_document();
        self.router = self.router.route(
            "/openapi.json",
            get(move || {
                let document = document.clone();
                async move { Json(document) }
            }),
        );
        self
    }

    /// Installs `/openapi.json` (OpenAPI 3.1.0 with RFC 9457 `ProblemDetails`) and
    /// a zero-CDN interactive Explorer HTML page at `docs_path` (e.g. `"/docs"`).
    pub fn with_openapi_ui(mut self, docs_path: &str) -> Self {
        let document = self.openapi_31_document();
        let html =
            linda_core::openapi::render_openapi_explorer_html(&self.openapi_title, "/openapi.json");
        self.router = self
            .router
            .route(
                "/openapi.json",
                get(move || {
                    let document = document.clone();
                    async move { Json(document) }
                }),
            )
            .route(
                docs_path,
                get(move || {
                    let html = html.clone();
                    async move { axum::response::Html(html) }
                }),
            );
        self
    }

    /// Produces an **OpenAPI 3.1.0** document including the canonical RFC 9457
    /// `ProblemDetails` component schema.
    pub fn openapi_31_document(&self) -> Value {
        let mut doc = self.openapi_document();
        if let Value::Object(map) = &mut doc {
            map.insert("openapi".to_owned(), json!("3.1.0"));
            map.insert(
                "jsonSchemaDialect".to_owned(),
                json!(linda_core::openapi::OPENAPI_31_DIALECT),
            );
            map.insert(
                "info".to_owned(),
                json!({
                    "title": self.openapi_title,
                    "version": self.openapi_version,
                }),
            );
            let components = map
                .entry("components".to_owned())
                .or_insert_with(|| json!({}));
            if let Value::Object(comp_obj) = components {
                let schemas = comp_obj
                    .entry("schemas".to_owned())
                    .or_insert_with(|| json!({}));
                if let Value::Object(schema_obj) = schemas {
                    schema_obj
                        .entry("ProblemDetails".to_owned())
                        .or_insert_with(|| {
                            json!({
                                "type": "object",
                                "required": ["type", "title", "status"],
                                "properties": {
                                    "type": { "type": "string", "format": "uri-reference" },
                                    "title": { "type": "string" },
                                    "status": { "type": "integer" },
                                    "detail": { "type": ["string", "null"] },
                                    "instance": { "type": ["string", "null"] }
                                }
                            })
                        });
                }
            }
        }
        doc
    }

    /// Adds route metadata for routes registered outside this builder.
    pub fn with_route_descriptions(
        mut self,
        routes: impl IntoIterator<Item = RouteDescription>,
    ) -> Self {
        self.routes.extend(routes);
        self
    }

    /// Adds optional OpenAPI documentation for a route operation.
    ///
    /// Operations may also describe external Axum routes and are included even
    /// when no `RouteDescription` was registered for them.
    pub fn with_openapi_operation(mut self, operation: OpenApiOperation) -> Self {
        self.openapi_operations.push(operation);
        self
    }

    /// Returns a clone of the underlying Axum router.
    pub fn router(&self) -> Router {
        self.router.clone()
    }

    /// Returns the routes registered through this builder.
    pub fn routes(&self) -> &[RouteDescription] {
        &self.routes
    }

    /// Produces the OpenAPI document represented as JSON.
    pub fn openapi_document(&self) -> Value {
        let mut route_parameters: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for route in &self.routes {
            let (path, parameters) = openapi_path(&route.path);
            route_parameters
                .entry((path, route.method.to_ascii_lowercase()))
                .or_insert(parameters);
        }

        let metadata_by_route = self
            .openapi_operations
            .iter()
            .map(|operation| {
                let (path, _) = openapi_path(&operation.path);
                ((path, operation.method.clone()), operation)
            })
            .collect::<BTreeMap<_, _>>();
        let includes_bearer_auth = metadata_by_route
            .values()
            .any(|metadata| metadata.bearer_auth);
        for ((path, method), metadata) in &metadata_by_route {
            let (_, parameters) = openapi_path(&metadata.path);
            route_parameters
                .entry((path.clone(), method.clone()))
                .or_insert(parameters);
        }

        let mut paths: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for ((path, method), parameters) in route_parameters {
            let metadata = metadata_by_route
                .get(&(path.clone(), method.clone()))
                .copied();
            let mut operation = Map::new();
            operation.insert(
                "operationId".to_owned(),
                json!(format!(
                    "{}_{}",
                    method,
                    path.trim_matches('/').replace('/', "_")
                )),
            );
            let responses = match metadata {
                Some(metadata) if !metadata.responses.is_empty() => {
                    json!(&metadata.responses)
                }
                _ => json!({ "200": { "description": "Successful response" } }),
            };
            operation.insert("responses".to_owned(), responses);
            if let Some(metadata) = metadata {
                if let Some(summary) = &metadata.summary {
                    operation.insert("summary".to_owned(), json!(summary));
                }
                if let Some(description) = &metadata.description {
                    operation.insert("description".to_owned(), json!(description));
                }
                if !metadata.tags.is_empty() {
                    operation.insert("tags".to_owned(), json!(&metadata.tags));
                }
                if let Some(request_body) = &metadata.request_body {
                    operation.insert("requestBody".to_owned(), request_body.clone());
                }
                if metadata.bearer_auth {
                    operation.insert("security".to_owned(), json!([{ "bearerAuth": [] }]));
                }
            }
            if !parameters.is_empty() {
                operation.insert(
                    "parameters".to_owned(),
                    json!(parameters
                        .into_iter()
                        .map(|name| json!({
                            "name": name,
                            "in": "path",
                            "required": true,
                            "schema": { "type": "string" }
                        }))
                        .collect::<Vec<_>>()),
                );
            }
            paths
                .entry(path)
                .or_default()
                .insert(method, Value::Object(operation));
        }
        let mut document = Map::new();
        document.insert("openapi".to_owned(), json!("3.0.3"));
        document.insert(
            "info".to_owned(),
            json!({ "title": "Linda API", "version": "0.1.0" }),
        );
        document.insert("paths".to_owned(), json!(paths));
        if includes_bearer_auth {
            document.insert(
                "components".to_owned(),
                json!({
                    "securitySchemes": {
                        "bearerAuth": {
                            "type": "http",
                            "scheme": "bearer",
                            "bearerFormat": "JWT"
                        }
                    }
                }),
            );
        }
        Value::Object(document)
    }

    /// Starts serving on the given socket address and gracefully drains on shutdown.
    ///
    /// Ctrl-C and, on Unix, SIGTERM initiate graceful shutdown. Existing requests
    /// are allowed to finish before this method returns.
    pub async fn serve(self, address: SocketAddr) -> io::Result<()> {
        let listener = TcpListener::bind(address).await?;
        self.serve_listener(listener).await
    }

    /// Starts serving on an already bound listener and gracefully drains on shutdown.
    pub async fn serve_listener(self, listener: TcpListener) -> io::Result<()> {
        self.serve_listener_with_shutdown(listener, shutdown_signal())
            .await
    }

    /// Starts serving until the supplied future resolves, then drains active requests.
    pub async fn serve_with_shutdown<F>(self, address: SocketAddr, shutdown: F) -> io::Result<()>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let listener = TcpListener::bind(address).await?;
        self.serve_listener_with_shutdown(listener, shutdown).await
    }

    /// Serves an already bound listener until the supplied shutdown future resolves.
    pub async fn serve_listener_with_shutdown<F>(
        self,
        listener: TcpListener,
        shutdown: F,
    ) -> io::Result<()>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        axum::serve(listener, self.router)
            .with_graceful_shutdown(shutdown)
            .await
    }
}

#[cfg(unix)]
async fn shutdown_signal() {
    use tokio::signal::unix::{signal, SignalKind};

    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
        let _ = tokio::signal::ctrl_c().await;
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

#[cfg(windows)]
async fn shutdown_signal() {
    use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close, ctrl_shutdown};

    let mut sig_c = ctrl_c().ok();
    let mut sig_break = ctrl_break().ok();
    let mut sig_close = ctrl_close().ok();
    let mut sig_shutdown = ctrl_shutdown().ok();

    tokio::select! {
        _ = async {
            match &mut sig_c {
                Some(s) => { let _ = s.recv().await; }
                None => { let _ = tokio::signal::ctrl_c().await; }
            }
        } => {}
        _ = async {
            match &mut sig_break {
                Some(s) => { let _ = s.recv().await; }
                None => std::future::pending::<()>().await,
            }
        } => {}
        _ = async {
            match &mut sig_close {
                Some(s) => { let _ = s.recv().await; }
                None => std::future::pending::<()>().await,
            }
        } => {}
        _ = async {
            match &mut sig_shutdown {
                Some(s) => { let _ = s.recv().await; }
                None => std::future::pending::<()>().await,
            }
        } => {}
    }
}

#[cfg(not(any(unix, windows)))]
async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}

fn openapi_path(path: &str) -> (String, Vec<String>) {
    let mut parameters = Vec::new();
    let path = path
        .split('/')
        .map(|segment| {
            let parameter = segment
                .strip_prefix(':')
                .or_else(|| segment.strip_prefix('*'))
                .or_else(|| {
                    segment
                        .strip_prefix('{')
                        .and_then(|parameter| parameter.strip_suffix('}'))
                });
            match parameter.filter(|parameter| !parameter.is_empty()) {
                Some(parameter) => {
                    if !parameters.iter().any(|existing| existing == parameter) {
                        parameters.push(parameter.to_owned());
                    }
                    format!("{{{parameter}}}")
                }
                None => segment.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("/");
    (path, parameters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http::header::{ACCESS_CONTROL_ALLOW_ORIGIN, ORIGIN};
    use http::{HeaderValue, Method, Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    use tower_http::cors::{AllowOrigin, CorsLayer};

    #[tokio::test]
    async fn serves_typed_get_handler_and_tracks_route() {
        let application = WebApplication::new().get("/health", || async { "up" });
        assert_eq!(application.routes()[0].method, "get");
        let response = application
            .router()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn map_router_applies_cors_layer_without_losing_openapi_metadata() {
        let allowed_origin = HeaderValue::from_static("https://angular.example.test");
        let cors = CorsLayer::new().allow_origin(AllowOrigin::list(vec![allowed_origin.clone()]));
        let application = WebApplication::new()
            .get("/api/v1/health", || async { "up" })
            .with_openapi()
            .map_router(|router| router.layer(cors));

        assert_eq!(application.routes()[0].path, "/api/v1/health");
        assert!(application.openapi_document()["paths"]
            .get("/api/v1/health")
            .is_some());

        let response = application
            .router()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/health")
                    .header(ORIGIN, allowed_origin.clone())
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(ACCESS_CONTROL_ALLOW_ORIGIN),
            Some(&allowed_origin)
        );
    }

    #[tokio::test]
    async fn supports_common_rest_methods_and_openapi_metadata() {
        let application = WebApplication::new()
            .get("/resource", || async { "get" })
            .post("/resource", || async { "post" })
            .put("/resource", || async { "put" })
            .patch("/resource", || async { "patch" })
            .delete("/resource", || async { "delete" });
        let methods: Vec<_> = application
            .routes()
            .iter()
            .map(|route| route.method.as_str())
            .collect();
        assert_eq!(methods, ["get", "post", "put", "patch", "delete"]);

        let document = application.openapi_document();
        for method in ["get", "post", "put", "patch", "delete"] {
            assert!(document["paths"]["/resource"].get(method).is_some());
        }

        for method in [
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ] {
            let response = application
                .router()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri("/resource")
                        .body(Body::empty())
                        .expect("request"),
                )
                .await
                .expect("response");
            assert_eq!(response.status(), StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn graceful_shutdown_drains_in_flight_requests() {
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpStream;
        use tokio::sync::{oneshot, Notify};
        use tokio::time::{timeout, Duration};

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test listener");
        let address = listener.local_addr().expect("listener address");
        let handler_started = Arc::new(Notify::new());
        let release_handler = Arc::new(Notify::new());
        let application = WebApplication::new().get("/slow", {
            let handler_started = Arc::clone(&handler_started);
            let release_handler = Arc::clone(&release_handler);
            move || {
                let handler_started = Arc::clone(&handler_started);
                let release_handler = Arc::clone(&release_handler);
                async move {
                    handler_started.notify_one();
                    release_handler.notified().await;
                    "drained"
                }
            }
        });
        let (shutdown_sender, shutdown_receiver) = oneshot::channel();
        let mut server = tokio::spawn(application.serve_listener_with_shutdown(
            listener,
            async move {
                let _ = shutdown_receiver.await;
            },
        ));

        let mut stream = TcpStream::connect(address)
            .await
            .expect("connect to server");
        stream
            .write_all(b"GET /slow HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n")
            .await
            .expect("send request");
        timeout(Duration::from_secs(1), handler_started.notified())
            .await
            .expect("request handler should start");
        shutdown_sender.send(()).expect("send shutdown signal");

        assert!(
            timeout(Duration::from_millis(25), &mut server)
                .await
                .is_err(),
            "server must wait for active requests to finish"
        );

        release_handler.notify_one();
        let mut response = Vec::new();
        timeout(Duration::from_secs(1), stream.read_to_end(&mut response))
            .await
            .expect("response should finish after the handler is released")
            .expect("read response");
        let response = String::from_utf8_lossy(&response);
        assert!(response.contains("200 OK"));
        assert!(response.contains("drained"));
        timeout(Duration::from_secs(1), &mut server)
            .await
            .expect("server should stop after draining")
            .expect("server task")
            .expect("graceful server shutdown");
    }

    #[tokio::test]
    async fn publishes_openapi_route_metadata() {
        let application = WebApplication::new()
            .get("/pets/:id", || async { "pet" })
            .with_openapi_operation(OpenApiOperation::new("/pets/:id", "get").summary("Get a pet"))
            .with_openapi();
        let response = application
            .router()
            .oneshot(
                Request::builder()
                    .uri("/openapi.json")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        let document: Value = serde_json::from_slice(&body).expect("OpenAPI JSON");
        assert!(document["paths"].get("/pets/{id}").is_some());
        assert_eq!(
            document["paths"]["/pets/{id}"]["get"]["summary"],
            "Get a pet"
        );
    }

    #[test]
    fn openapi_document_includes_required_path_parameters() {
        let application = WebApplication::new().get("/pets/:id", || async { "pet" });

        let document = application.openapi_document();

        let parameter = &document["paths"]["/pets/{id}"]["get"]["parameters"][0];
        assert_eq!(parameter["name"], "id");
        assert_eq!(parameter["in"], "path");
        assert_eq!(parameter["required"], Value::Bool(true));
        assert_eq!(parameter["schema"]["type"], "string");
    }

    #[test]
    fn documents_bearer_auth_only_for_marked_operations() {
        let application = WebApplication::new()
            .get("/public", || async { "public" })
            .get("/private", || async { "private" })
            .with_openapi_operation(OpenApiOperation::new("/private", "get").bearer_auth());

        let document = application.openapi_document();

        assert_eq!(
            document["components"]["securitySchemes"]["bearerAuth"],
            serde_json::json!({
                "type": "http",
                "scheme": "bearer",
                "bearerFormat": "JWT"
            })
        );
        assert_eq!(
            document["paths"]["/private"]["get"]["security"],
            serde_json::json!([{ "bearerAuth": [] }])
        );
        assert!(document["paths"]["/public"]["get"]["security"].is_null());

        let public_only = WebApplication::new()
            .get("/public", || async { "public" })
            .openapi_document();
        assert!(public_only.get("components").is_none());
    }

    #[test]
    fn documents_explicit_openapi_request_and_response_metadata() {
        let operation = OpenApiOperation::new("/pets", "POST")
            .summary("Create a pet")
            .description("Stores a pet and returns its assigned identifier.")
            .tag("pets")
            .request_body_schema(
                serde_json::json!({
                    "type": "object",
                    "required": ["name"],
                    "properties": { "name": { "type": "string" } }
                }),
                true,
            )
            .response(StatusCode::CREATED, "Pet created")
            .response_with_schema(
                StatusCode::BAD_REQUEST,
                "The request is invalid",
                serde_json::json!({ "type": "object" }),
            );
        let application = WebApplication::new()
            .post("/pets", || async { "created" })
            .with_openapi_operation(operation);

        let document = application.openapi_document();
        let create_pet = &document["paths"]["/pets"]["post"];

        assert_eq!(create_pet["summary"], "Create a pet");
        assert_eq!(
            create_pet["description"],
            "Stores a pet and returns its assigned identifier."
        );
        assert_eq!(create_pet["tags"][0], "pets");
        assert_eq!(create_pet["requestBody"]["required"], Value::Bool(true));
        assert_eq!(
            create_pet["requestBody"]["content"]["application/json"]["schema"]["required"][0],
            "name"
        );
        assert_eq!(create_pet["responses"]["201"]["description"], "Pet created");
        assert_eq!(
            create_pet["responses"]["400"]["content"]["application/json"]["schema"]["type"],
            "object"
        );
        assert!(create_pet["responses"].get("200").is_none());
    }

    #[test]
    fn explicit_openapi_metadata_documents_external_router_operations() {
        let application = WebApplication::from_router(Router::new()).with_openapi_operation(
            OpenApiOperation::new("/api/v1/pets/:id", "get")
                .summary("Get a pet")
                .response(StatusCode::OK, "Pet found")
                .response(StatusCode::NOT_FOUND, "Pet not found"),
        );

        let document = application.openapi_document();
        let get_pet = &document["paths"]["/api/v1/pets/{id}"]["get"];

        assert_eq!(get_pet["summary"], "Get a pet");
        assert_eq!(get_pet["parameters"][0]["name"], "id");
        assert_eq!(get_pet["responses"]["200"]["description"], "Pet found");
        assert_eq!(get_pet["responses"]["404"]["description"], "Pet not found");
    }

    #[tokio::test]
    async fn includes_descriptions_for_external_router_routes() {
        let application = WebApplication::from_router(Router::new())
            .with_route_descriptions([RouteDescription {
                path: "/api/v1/pets/:id".to_owned(),
                method: "get".to_owned(),
            }])
            .with_openapi();
        let response = application
            .router()
            .oneshot(
                Request::builder()
                    .uri("/openapi.json")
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
        let document: Value = serde_json::from_slice(&body).expect("OpenAPI JSON");
        assert!(document["paths"].get("/api/v1/pets/{id}").is_some());
    }
}
