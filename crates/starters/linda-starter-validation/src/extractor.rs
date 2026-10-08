use crate::{ProblemDetails, Validate};
use async_trait::async_trait;
use axum::extract::{FromRequest, Json, Request};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::de::DeserializeOwned;
use std::ops::Deref;

/// JSON request body that is deserialized and validated before reaching a handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedJson<T>(pub T);

impl<T> Deref for ValidatedJson<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[async_trait]
impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate + Send,
{
    type Rejection = ProblemDetails;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let instance = request.uri().path().to_owned();
        let Json(value) = <Json<T> as FromRequest<S>>::from_request(request, state)
            .await
            .map_err(|rejection| {
                let status = rejection.into_response().status();
                let title = status.canonical_reason().unwrap_or("Bad Request");
                ProblemDetails::new(status, title)
                    .detail("No se pudo interpretar el cuerpo de la solicitud como JSON")
                    .instance(instance.clone())
            })?;

        let errors = value.validate();
        if errors.is_empty() {
            Ok(Self(value))
        } else {
            Err(errors.into_problem_details().instance(instance))
        }
    }
}
