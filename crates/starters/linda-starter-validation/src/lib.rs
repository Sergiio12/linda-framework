//! Struct validation, RFC 9457 problem responses, and validated Axum JSON extraction.

mod errors;
mod extractor;
mod rules;

pub use errors::{ProblemDetails, ValidationErrors, ValidationViolation};
pub use extractor::ValidatedJson;
pub use linda_macros::Validate;
pub use rules::{EmailValue, LengthValue, RequiredValue, SlugValue, UrlValue, UuidValue, Validate};

#[cfg(test)]
extern crate self as linda;

// The derive macro intentionally targets the facade path used by applications.
// Mirror that module path for unit tests compiled inside this starter crate.
#[cfg(test)]
pub mod validation {
    pub use crate::{
        EmailValue, LengthValue, ProblemDetails, RequiredValue, SlugValue, UrlValue, UuidValue,
        Validate, ValidationErrors, ValidationViolation,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::extract::Json;
    use axum::http::header::CONTENT_TYPE;
    use axum::http::{Request, StatusCode};
    use axum::routing::post;
    use axum::Router;
    use http_body_util::BodyExt;
    use serde::{Deserialize, Serialize};
    use tower::ServiceExt;

    #[derive(Debug, Deserialize, Serialize, Validate)]
    struct Signup {
        #[validate(required, length(min = 3, max = 30))]
        username: String,
        #[validate(required, email)]
        email: String,
        #[validate(range(min = 18, max = 120))]
        age: u8,
        #[validate(length(max = 80))]
        display_name: Option<String>,
    }

    #[tokio::test]
    async fn derive_reports_multiple_field_constraints_without_echoing_values() {
        let signup = Signup {
            username: "x".to_owned(),
            email: "not-an-email".to_owned(),
            age: 12,
            display_name: Some("A name".repeat(20)),
        };

        let errors = signup.validate();

        assert_eq!(errors.len(), 4);
        assert!(errors
            .iter()
            .any(|error| { error.field == "username" && error.code == "min_length" }));
        assert!(errors
            .iter()
            .any(|error| error.field == "email" && error.code == "email"));
        assert!(errors
            .iter()
            .any(|error| { error.field == "age" && error.code == "min" }));
        assert!(errors
            .iter()
            .any(|error| { error.field == "display_name" && error.code == "max_length" }));
        assert!(!serde_json::to_string(&errors)
            .expect("serialize validation errors")
            .contains("not-an-email"));
    }

    #[derive(Validate)]
    struct BorrowedEmail<'a> {
        #[validate(required, email, length(min = 5))]
        value: &'a str,
    }

    #[test]
    fn derived_constraints_support_borrowed_string_fields() {
        let valid = BorrowedEmail {
            value: "ada@example.test",
        };
        assert!(valid.validate().is_empty());

        let invalid = BorrowedEmail { value: "  " }.validate();
        assert_eq!(invalid.len(), 3);
    }

    #[test]
    fn optional_constraints_skip_absent_values_and_required_checks_presence() {
        #[derive(Validate)]
        struct OptionalFields {
            #[validate(required, length(min = 2))]
            nickname: Option<String>,
            #[validate(length(min = 1))]
            note: Option<String>,
        }

        let absent = OptionalFields {
            nickname: None,
            note: None,
        }
        .validate();
        assert_eq!(absent.len(), 1);
        assert_eq!(
            absent.iter().next().expect("required error").code,
            "required"
        );

        let present = OptionalFields {
            nickname: Some("Ada".to_owned()),
            note: Some("ok".to_owned()),
        }
        .validate();
        assert!(present.is_empty());
    }

    #[tokio::test]
    async fn validated_json_returns_rfc9457_problem_details_for_invalid_values() {
        async fn create(ValidatedJson(signup): ValidatedJson<Signup>) -> Json<Signup> {
            Json(signup)
        }
        let app = Router::new().route("/signup", post(create));
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/signup")
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"username":"x","email":"not-an-email","age":12}"#,
                    ))
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/problem+json")
        );
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        let problem: serde_json::Value = serde_json::from_slice(&body).expect("problem JSON");
        assert_eq!(problem["status"], 422);
        assert_eq!(problem["type"], "about:blank");
        assert!(problem["errors"]
            .as_array()
            .is_some_and(|errors| !errors.is_empty()));
        assert!(!problem.to_string().contains("not-an-email"));
    }

    #[tokio::test]
    async fn validated_json_wraps_malformed_body_errors_as_problem_details() {
        async fn create(ValidatedJson(signup): ValidatedJson<Signup>) -> Json<Signup> {
            Json(signup)
        }
        let app = Router::new().route("/signup", post(create));
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/signup")
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from("{"))
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/problem+json")
        );
    }

    #[test]
    fn length_counts_unicode_scalar_values_not_utf8_bytes() {
        assert_eq!("ñandú".validation_length(), Some(5));
        assert_eq!(Some(String::new()).validation_length(), Some(0));
        assert_eq!(Option::<String>::None.validation_length(), None);
    }
}
