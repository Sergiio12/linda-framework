use axum::handler::Handler;
use axum::routing::{get, post, MethodRouter};
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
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
            let path = route
                .path
                .split('/')
                .map(|segment| {
                    segment
                        .strip_prefix(':')
                        .map(|parameter| format!("{{{parameter}}}"))
                        .unwrap_or_else(|| segment.to_owned())
                })
                .collect::<Vec<_>>()
                .join("/");
            let operation = json!({
                "operationId": format!(
                    "{}_{}",
                    route.method,
                    path.trim_matches('/').replace('/', "_")
                ),
                "responses": { "200": { "description": "Successful response" } }
            });
            paths
                .entry(path)
                .or_default()
                .insert(route.method.clone(), operation);
        }
        json!({
            "openapi": "3.0.3",
            "info": { "title": "Linda API", "version": "0.1.0" },
            "paths": paths
        })
    }

    /// Starts serving on the given socket address.
    pub async fn serve(self, address: SocketAddr) -> io::Result<()> {
        let listener = TcpListener::bind(address).await?;
        axum::serve(listener, self.router).await
    }

    /// Starts serving on an already bound listener.
    pub async fn serve_listener(self, listener: TcpListener) -> io::Result<()> {
        axum::serve(listener, self.router).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http::{Request, StatusCode};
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
