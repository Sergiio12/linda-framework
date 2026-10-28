//! Axum-based web starter with a small typed route builder and OpenAPI output.

mod application;
mod problem;

pub use application::{OpenApiOperation, RouteDescription, WebApplication};
pub use axum::routing::{delete, get, patch, post, put};
pub use axum::serve;
pub use axum::{body, extract, http, response, Json, Router};
pub use http::StatusCode;
pub use problem::ApiError;

/// Axum's complete HTTP response type.
pub type HttpResponse = axum::response::Response;
