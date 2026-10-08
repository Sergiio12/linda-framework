use linda::rest_controller;
use linda::web::{Router, StatusCode};
use std::sync::Arc;

struct RelativePathController;

#[rest_controller("api/v1/")]
impl RelativePathController {
    #[get("pets/")]
    async fn list_pets(&self) -> &'static str {
        "normalized route"
    }
}

#[linda::linda_web_test]
async fn controller_routes_are_absolute_and_normalize_boundary_slashes() {
    let descriptions = RelativePathController::linda_route_descriptions();
    assert_eq!(
        descriptions,
        vec![linda::web::RouteDescription {
            path: "/api/v1/pets".to_owned(),
            method: "get".to_owned(),
        }]
    );

    let router = RelativePathController::linda_register_routes(
        Router::new(),
        Arc::new(RelativePathController),
    );
    let client = linda_starter_test::TestClient::new(router);
    let response = client
        .get("/api/v1/pets")
        .await
        .expect("request to normalized route");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        linda_starter_test::response_text(response)
            .await
            .expect("normalized route response"),
        "normalized route"
    );
}
