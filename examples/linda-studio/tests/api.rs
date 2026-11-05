use linda::core::Environment;
use linda::web::StatusCode;
use linda_starter_test::{response_json, TestClient};
use linda_studio::build_application;
use serde_json::{json, Value};

async fn client() -> TestClient {
    let environment = Environment::from_directory(
        env!("CARGO_MANIFEST_DIR"), std::iter::empty::<String>()
    ).unwrap();
    TestClient::new(build_application(environment).await.unwrap().router)
}

#[linda::linda_web_test]
async fn identifies_the_real_rust_backend() {
    let response = client().await.get("/api/hello").await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = response_json(response).await.unwrap();
    assert_eq!(body["mode"], "rust");
}

#[linda::linda_web_test]
async fn creates_lists_and_deletes_projects() {
    let client = client().await;
    let response = client.post_json("/api/projects", &json!({"name": "  Studio test  "})).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let project: Value = response_json(response).await.unwrap();
    assert_eq!(project["name"], "Studio test");
    let response = client.get("/api/projects").await.unwrap();
    let projects: Vec<Value> = response_json(response).await.unwrap();
    assert_eq!(projects.len(), 3);
    assert_eq!(projects.last().unwrap(), &project);
    let path = format!("/api/projects/{}", project["id"]);
    assert_eq!(client.delete(&path).await.unwrap().status(), StatusCode::NO_CONTENT);
    let response = client.delete(&path).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.headers()["content-type"], "application/problem+json");
}

#[linda::linda_web_test]
async fn rejects_invalid_names_and_types() {
    let client = client().await;
    for name in ["".to_owned(), "   ".to_owned(), "x".repeat(81)] {
        let response = client.post_json("/api/projects", &json!({"name": name})).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(response.headers()["content-type"], "application/problem+json");
    }
    assert_eq!(client.post_json("/api/projects", &json!({"name": 42})).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(client.delete("/api/projects/not-an-id").await.unwrap().status(), StatusCode::BAD_REQUEST);
}

#[linda::linda_web_test]
async fn health_openapi_and_exposure_are_available() {
    let client = client().await;
    assert_eq!(client.get("/actuator/health").await.unwrap().status(), StatusCode::OK);
    assert_eq!(client.get("/actuator/env").await.unwrap().status(), StatusCode::NOT_FOUND);
    let doc: Value = response_json(client.get("/openapi.json").await.unwrap()).await.unwrap();
    assert!(doc["paths"]["/api/projects"]["post"].is_object());
    assert!(doc["paths"]["/api/projects/{id}"]["delete"].is_object());
}

#[linda::linda_web_test]
async fn rejects_large_bodies_and_keeps_instances_isolated() {
    let first = client().await;
    let second = client().await;
    let response = first.post_json("/api/projects", &json!({"name":"x".repeat(17000)})).await.unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    first.post_json("/api/projects", &json!({"name":"Only first"})).await.unwrap();
    let projects: Vec<Value> = response_json(second.get("/api/projects").await.unwrap()).await.unwrap();
    assert_eq!(projects.len(), 2);
}

#[linda::linda_web_test]
async fn updates_existing_projects_and_never_upserts_missing_rows() {
    let client = client().await;
    let response = client.put_json("/api/projects/1", &json!({"name":"  New name  "})).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let project: Value = response_json(response).await.unwrap();
    assert_eq!(project, json!({"id":1,"name":"New name"}));
    for name in ["", "   "] {
        assert_eq!(client.put_json("/api/projects/1", &json!({"name":name})).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert_eq!(client.put_json("/api/projects/1", &json!({"name":"x".repeat(81)})).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);
    client.delete("/api/projects/1").await.unwrap();
    assert_eq!(client.put_json("/api/projects/1", &json!({"name":"Never recreate"})).await.unwrap().status(), StatusCode::NOT_FOUND);
    let doc: Value = response_json(client.get("/openapi.json").await.unwrap()).await.unwrap();
    assert!(doc["paths"]["/api/projects/{id}"]["put"].is_object());
}

#[linda::linda_web_test]
async fn concurrent_update_and_delete_cannot_resurrect_a_project() {
    let client = client().await;
    let body = json!({"name":"Concurrent update"});
    let (updated, deleted) = linda::tokio::join!(
        client.put_json("/api/projects/1", &body),
        client.delete("/api/projects/1")
    );
    assert!(matches!(updated.unwrap().status(), StatusCode::OK | StatusCode::NOT_FOUND));
    assert_eq!(deleted.unwrap().status(), StatusCode::NO_CONTENT);
    let projects: Vec<Value> = response_json(client.get("/api/projects").await.unwrap()).await.unwrap();
    assert!(!projects.iter().any(|project| project["id"] == 1));
}
