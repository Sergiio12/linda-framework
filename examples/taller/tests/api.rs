use chrono::{Datelike, Duration, NaiveDate};
use linda::core::Environment;
use linda::data::SqliteDatabase;
use linda::web::StatusCode;
use linda_starter_test::{response_json, TestClient};
use nexo_taller::{build_application, domain};
use serde_json::{json, Value};
const SECRET: &str = "test-only-0123456789abcdef0123456789abcdef";

async fn client(url: &str) -> TestClient {
    let env = Environment::from_directory(env!("CARGO_MANIFEST_DIR"), std::iter::empty::<String>())
        .unwrap();
    let db = SqliteDatabase::connect(url, 1).await.unwrap();
    TestClient::new(
        build_application(env, db, SECRET.into())
            .await
            .unwrap()
            .router,
    )
}
fn admin(client: &TestClient) -> TestClient {
    client.clone().with_bearer_token(SECRET).unwrap()
}
async fn state(client: &TestClient) -> Value {
    response_json(admin(client).get("/api/admin/state").await.unwrap())
        .await
        .unwrap()
}
fn date() -> String {
    let mut d =
        NaiveDate::parse_from_str(&domain::today(), "%Y-%m-%d").unwrap() + Duration::days(1);
    while d.weekday().number_from_monday() > 5 {
        d += Duration::days(1);
    }
    d.to_string()
}
fn booking(n: i64) -> Value {
    json!({"name":"Cliente de prueba","phone":format!("69900000{n}"),"email":"test@example.test","plate":format!("800{n}XYZ"),"make":"Toyota","model":"Yaris","service_id":1,"date":date(),"time":"09:00","consent":true})
}
#[linda::linda_web_test]
async fn identity_public_privacy_auth_and_management_exposure() {
    let c = client("sqlite::memory:").await;
    let hello: Value = response_json(c.get("/api/hello").await.unwrap())
        .await
        .unwrap();
    assert_eq!(hello["mode"], "rust");
    let authorized = admin(&c).get("/api/admin/state").await.unwrap();
    assert_eq!(authorized.headers()["cache-control"], "no-store");
    assert_eq!(
        c.get("/api/admin/state").await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        c.clone()
            .with_bearer_token("wrong")
            .unwrap()
            .get("/api/admin/state")
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        admin(&c).get("/api/admin/state").await.unwrap().status(),
        StatusCode::OK
    );
    assert_eq!(
        c.clone()
            .with_default_header("authorization", SECRET)
            .unwrap()
            .get("/api/admin/state")
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let meta: Value = response_json(c.get("/api/public/meta").await.unwrap())
        .await
        .unwrap();
    assert!(meta.get("customers").is_none());
    assert!(meta.get("appointments").is_none());
    assert_eq!(
        c.get("/actuator/env").await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        c.get("/actuator/health").await.unwrap().status(),
        StatusCode::OK
    );
    let openapi: Value = response_json(c.get("/openapi.json").await.unwrap())
        .await
        .unwrap();
    assert!(openapi["paths"]["/api/public/bookings"]["post"].is_object());
}
#[linda::linda_web_test]
async fn booking_lookup_and_failed_writes_are_atomic() {
    let c = client("sqlite::memory:").await;
    let b: Value = response_json(
        c.post_json("/api/public/bookings", &booking(1))
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(b.as_object().unwrap().len(), 4);
    assert_eq!(b["reference"].as_str().unwrap().len(), 35);
    let before = state(&c).await;
    let mut bad = booking(2);
    bad["time"] = json!("25:00");
    assert_eq!(
        c.post_json("/api/public/bookings", &bad)
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(state(&c).await, before);
    let lookup = json!({"reference":b["reference"],"phone":"699000001"});
    let summary: Value = response_json(c.post_json("/api/public/lookup", &lookup).await.unwrap())
        .await
        .unwrap();
    assert_eq!(summary["status"], "confirmada");
    assert!(summary.get("phone").is_none());
    assert_eq!(
        c.post_json(
            "/api/public/lookup",
            &json!({"reference":b["reference"],"phone":"699000002"})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        c.post_json("/api/public/bookings", &booking(1))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
}
#[linda::linda_web_test]
async fn concurrent_bookings_cannot_overbook_two_bays() {
    let c = client("sqlite::memory:").await;
    let a = booking(1);
    let b = booking(2);
    let d = booking(3);
    let (x, y, z) = linda::tokio::join!(
        c.post_json("/api/public/bookings", &a),
        c.post_json("/api/public/bookings", &b),
        c.post_json("/api/public/bookings", &d)
    );
    let mut codes = vec![
        x.unwrap().status().as_u16(),
        y.unwrap().status().as_u16(),
        z.unwrap().status().as_u16(),
    ];
    codes.sort();
    assert_eq!(codes, vec![200, 200, 409]);
    let s = state(&c).await;
    assert_eq!(s["customers"].as_array().unwrap().len(), 10);
    assert_eq!(s["vehicles"].as_array().unwrap().len(), 10);
}
#[linda::linda_web_test]
async fn sqlite_survives_rebuilding_the_application() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("workshop.db").display()
    );
    let c = client(&url).await;
    assert_eq!(
        c.post_json("/api/public/bookings", &booking(1))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        admin(&c)
            .post_json(
                "/api/admin/actions",
                &json!({"kind":"adjust_stock","id":81,"delta":2})
            )
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let expected = state(&c).await;
    drop(c);
    let reopened = client(&url).await;
    assert_eq!(state(&reopened).await, expected);
}
#[linda::linda_web_test]
async fn order_invoice_stock_transitions_and_integer_money() {
    let c = client("sqlite::memory:").await;
    let a = admin(&c);
    let o:Value=response_json(a.post_json("/api/admin/actions",&json!({"kind":"create_order","vehicle_id":11,"technician_id":1,"title":"Servicio de prueba","estimate_cents":101})).await.unwrap()).await.unwrap();
    assert_eq!(
        a.post_json(
            "/api/admin/actions",
            &json!({"kind":"create_invoice","order_id":o["id"]})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::CONFLICT
    );
    for status in ["en_curso", "listo"] {
        assert_eq!(
            a.post_json(
                "/api/admin/actions",
                &json!({"kind":"set_order_status","id":o["id"],"status":status})
            )
            .await
            .unwrap()
            .status(),
            StatusCode::OK
        );
    }
    let i: Value = response_json(
        a.post_json(
            "/api/admin/actions",
            &json!({"kind":"create_invoice","order_id":o["id"]}),
        )
        .await
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(i["tax_cents"], 21);
    assert_eq!(i["total_cents"], 122);
    assert_eq!(
        a.post_json(
            "/api/admin/actions",
            &json!({"kind":"create_invoice","order_id":o["id"]})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        a.post_json(
            "/api/admin/actions",
            &json!({"kind":"pay_invoice","id":i["id"]})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        a.post_json(
            "/api/admin/actions",
            &json!({"kind":"pay_invoice","id":i["id"]})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        a.post_json(
            "/api/admin/actions",
            &json!({"kind":"adjust_stock","id":81,"delta":-100000})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::CONFLICT
    );
}
#[linda::linda_web_test]
async fn malformed_fields_limits_and_short_secrets_are_rejected() {
    let c = client("sqlite::memory:").await;
    for patch in [
        json!({"consent":false}),
        json!({"email":"a@@b.c"}),
        json!({"phone":"bad-phone"}),
        json!({"plate":"!!!!"}),
        json!({"plate":"----"}),
    ] {
        let mut body = booking(1);
        for (key, value) in patch.as_object().unwrap() {
            body[key] = value.clone();
        }
        assert_eq!(
            c.post_json("/api/public/bookings", &body)
                .await
                .unwrap()
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        c.post_json("/api/public/bookings", &json!({"notes":"x".repeat(66000)}))
            .await
            .unwrap()
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let env = Environment::from_directory(env!("CARGO_MANIFEST_DIR"), std::iter::empty::<String>())
        .unwrap();
    let db = SqliteDatabase::connect("sqlite::memory:", 1).await.unwrap();
    assert!(build_application(env, db, "short".into()).await.is_err());
}

#[test]
fn documented_environment_names_bind_the_server_configuration() {
    let env = Environment::from_directory_with_variables(
        env!("CARGO_MANIFEST_DIR"),
        std::iter::empty::<String>(),
        vec![
            ("LINDA_WORKSHOP__ADMIN_TOKEN".into(), SECRET.into()),
            ("LINDA_DATABASE__URL".into(), "sqlite::memory:".into()),
            ("LINDA_SERVER__ADDRESS".into(), "0.0.0.0:9999".into()),
        ],
    )
    .unwrap();
    assert_eq!(env.get_or("workshop.admin.token", ""), SECRET);
    assert_eq!(env.get_or("database.url", ""), "sqlite::memory:");
    assert_eq!(env.get_or("server.address", ""), "0.0.0.0:9999");
}

#[linda::linda_web_test]
async fn editing_preserves_identity_and_locks_ready_orders() {
    let c = client("sqlite::memory:").await;
    let a = admin(&c);
    let before = state(&c).await;
    let mut customer = before["customers"][0].clone();
    customer["kind"] = json!("update_customer");
    customer["name"] = json!("Nombre corregido");
    assert_eq!(
        a.post_json("/api/admin/actions", &customer)
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let after = state(&c).await;
    assert_eq!(after["customers"].as_array().unwrap().len(), 8);
    assert_eq!(after["customers"][0]["name"], "Nombre corregido");
    let mut car = before["vehicles"][0].clone();
    car["kind"] = json!("update_vehicle");
    car["customer_id"] = json!(999);
    car["mileage"] = json!(77777);
    let updated: Value = response_json(a.post_json("/api/admin/actions", &car).await.unwrap())
        .await
        .unwrap();
    assert_eq!(updated["customer_id"], 1);
    assert_eq!(updated["mileage"], 77777);
    let mut order = before["orders"][0].clone();
    order["kind"] = json!("update_order");
    order["estimate_cents"] = json!(12345);
    assert_eq!(
        a.post_json("/api/admin/actions", &order)
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    a.post_json(
        "/api/admin/actions",
        &json!({"kind":"set_order_status","id":order["id"],"status":"listo"}),
    )
    .await
    .unwrap();
    assert_eq!(
        a.post_json("/api/admin/actions", &order)
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
}
