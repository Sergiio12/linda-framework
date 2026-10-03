use axum::handler::Handler;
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

/// Axum application builder used by the web starter.
#[derive(Clone)]
pub struct WebApplication {
    router: Router,
    routes: Vec<RouteDescription>,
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
        }
    }

    /// Wraps an Axum router built directly by the application.
    pub fn from_router(router: Router) -> Self {
        Self {
            router,
            routes: Vec::new(),
        }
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

    /// Installs `/openapi.json` with an OpenAPI 3.0 document for builder routes.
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

    /// Adds route metadata for routes registered outside this builder.
    pub fn with_route_descriptions(
        mut self,
        routes: impl IntoIterator<Item = RouteDescription>,
    ) -> Self {
        self.routes.extend(routes);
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
        let mut paths: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for route in &self.routes {
            let (path, parameters) = openapi_path(&route.path);
            let mut operation = Map::new();
            operation.insert(
                "operationId".to_owned(),
                json!(format!(
                    "{}_{}",
                    route.method,
                    path.trim_matches('/').replace('/', "_")
                )),
            );
            operation.insert(
                "responses".to_owned(),
                json!({ "200": { "description": "Successful response" } }),
            );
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
                .insert(route.method.clone(), Value::Object(operation));
        }
        json!({
            "openapi": "3.0.3",
            "info": { "title": "Linda API", "version": "0.1.0" },
            "paths": paths
        })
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
    pub async fn serve_with_shutdown<F>(
        self,
        address: SocketAddr,
        shutdown: F,
    ) -> io::Result<()>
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

#[cfg(not(unix))]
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
    use http::{Method, Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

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

        let mut stream = TcpStream::connect(address).await.expect("connect to server");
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
