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

fn legacy_fixture() -> Value {
    serde_json::from_str(&include_str!("../data/seed.json").replace("TODAY", &domain::today()))
        .unwrap()
}
#[test]
fn catalogue_migration_is_atomic_idempotent_and_preserves_legacy_snapshots() {
    let mut s = legacy_fixture();
    s["technicians"][0]["active"] = json!(false);
    s["appointments"][0]["duration"] = json!(30);
    s["appointments"][0]["service_name"] = json!("Nombre anterior");
    s["appointments"][0]["quoted_price_cents"] = json!(123);
    assert!(domain::upgrade_state(&mut s).unwrap());
    assert_eq!(s["schema_version"], 4);
    assert_eq!(s["technicians"][0]["active"], false);
    assert_eq!(s["appointments"][0]["service_name"], "Nombre anterior");
    assert_eq!(s["appointments"][0]["quoted_price_cents"], 123);
    assert_eq!(s["appointments"][1]["duration"], 60);
    let before = s.clone();
    assert!(!domain::upgrade_state(&mut s).unwrap());
    assert_eq!(s, before);
    for patch in [
        json!({"schema_version":99}),
        json!({"schema_version":null}),
        json!({"technicians":[null]}),
        json!({"appointments":[{"service_id":999}]}),
        json!({"services":[{"duration":45}]}),
    ] {
        let mut invalid = legacy_fixture();
        for (key, value) in patch.as_object().unwrap() {
            invalid[key] = value.clone();
        }
        let before = invalid.clone();
        assert!(domain::upgrade_state(&mut invalid).is_err());
        assert_eq!(invalid, before);
    }
    s["appointments"][0]["duration"] = Value::Null;
    let before = s.clone();
    assert!(domain::upgrade_state(&mut s).is_err());
    assert_eq!(s, before);
}
#[linda::linda_web_test]
async fn catalogue_edits_freeze_existing_booking_duration_name_price_and_capacity() {
    let c = client("sqlite::memory:").await;
    let a = admin(&c);
    let before = state(&c).await;
    let b: Value = response_json(
        c.post_json("/api/public/bookings", &booking(1))
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        c.post_json("/api/public/bookings", &booking(2))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let mut service = before["services"][0].clone();
    service["kind"] = json!("save_service");
    service["duration"] = json!(30);
    service["name"] = json!("Nombre nuevo");
    service["price_cents"] = json!(19900);
    assert_eq!(
        a.post_json("/api/admin/actions", &service)
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let current = state(&c).await;
    let saved = current["appointments"].as_array().unwrap().last().unwrap();
    assert_eq!(saved["duration"], 60);
    assert_eq!(
        saved["quoted_price_cents"],
        before["services"][0]["price_cents"]
    );
    let slots: Value = response_json(
        c.get(&format!("/api/public/slots?date={}&service_id=1", date()))
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    assert!(!slots.as_array().unwrap().contains(&json!("09:30")));
    assert!(slots.as_array().unwrap().contains(&json!("10:00")));
    service["active"] = json!(false);
    assert_eq!(
        a.post_json("/api/admin/actions", &service)
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        c.post_json("/api/public/bookings", &booking(3))
            .await
            .unwrap()
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let summary: Value = response_json(
        c.post_json(
            "/api/public/lookup",
            &json!({"reference":b["reference"],"phone":"699000001"}),
        )
        .await
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(summary["service"], before["services"][0]["name"]);
    assert_eq!(summary["status"], "confirmada");
    let meta: Value = response_json(c.get("/api/public/meta").await.unwrap())
        .await
        .unwrap();
    assert!(meta["services"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["id"] != 1));
    let before = state(&c).await;
    service["duration"] = json!(45);
    assert_eq!(
        a.post_json("/api/admin/actions", &service)
            .await
            .unwrap()
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(state(&c).await, before);
}
#[linda::linda_web_test]
async fn technician_deactivation_and_assignment_are_serialized_and_protected() {
    let c = client("sqlite::memory:").await;
    let a = admin(&c);
    let mut tech:Value=response_json(a.post_json("/api/admin/actions",&json!({"kind":"save_technician","name":"Técnico nuevo","role":"Diagnosis","color":"purple","active":true})).await.unwrap()).await.unwrap();
    tech["kind"] = json!("save_technician");
    tech["active"] = json!(false);
    let order = json!({"kind":"create_order","vehicle_id":11,"technician_id":tech["id"],"title":"Trabajo concurrente","estimate_cents":1000});
    let (x, y) = linda::tokio::join!(
        a.post_json("/api/admin/actions", &tech),
        a.post_json("/api/admin/actions", &order)
    );
    let mut codes = vec![x.unwrap().status().as_u16(), y.unwrap().status().as_u16()];
    codes.sort();
    assert_eq!(codes, vec![200, 409]);
    let s = state(&c).await;
    let saved = s["technicians"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == tech["id"])
        .unwrap();
    assert!(
        saved["active"] == true
            || s["orders"]
                .as_array()
                .unwrap()
                .iter()
                .all(|o| o["technician_id"] != tech["id"])
    );
    if saved["active"] == false {
        assert_eq!(
            a.post_json("/api/admin/actions", &order)
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
    } else {
        let before = s.clone();
        assert_eq!(
            a.post_json("/api/admin/actions", &tech)
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(state(&c).await, before);
    }
}
#[linda::linda_web_test]
async fn sqlite_legacy_document_is_upgraded_saved_and_stable_on_reopen() {
    use linda::data::{Repository, SqliteJsonRepository};
    use nexo_taller::Document;
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("migration.db").display()
    );
    let db = SqliteDatabase::connect(&url, 1).await.unwrap();
    let repository = SqliteJsonRepository::<Document, u64>::new(db, "workshop_state")
        .await
        .unwrap();
    repository
        .save(Document {
            id: 1,
            payload: legacy_fixture(),
        })
        .await
        .unwrap();
    let c = client(&url).await;
    let migrated = state(&c).await;
    assert_eq!(migrated["schema_version"], 4);
    assert_eq!(
        repository.find_by_id(&1).await.unwrap().unwrap().payload,
        migrated
    );
    drop(c);
    let reopened = client(&url).await;
    assert_eq!(state(&reopened).await, migrated);
}
#[linda::linda_web_test]
async fn unsupported_sqlite_version_refuses_startup_without_persisting_changes() {
    use linda::data::{Repository, SqliteJsonRepository};
    use nexo_taller::Document;
    let db = SqliteDatabase::connect("sqlite::memory:", 1).await.unwrap();
    let repository = SqliteJsonRepository::<Document, u64>::new(db.clone(), "workshop_state")
        .await
        .unwrap();
    let mut payload = legacy_fixture();
    payload["schema_version"] = json!(99);
    repository
        .save(Document {
            id: 1,
            payload: payload.clone(),
        })
        .await
        .unwrap();
    let env = Environment::from_directory(env!("CARGO_MANIFEST_DIR"), std::iter::empty::<String>())
        .unwrap();
    assert!(build_application(env, db, SECRET.into()).await.is_err());
    assert_eq!(
        repository.find_by_id(&1).await.unwrap().unwrap().payload,
        payload
    );
}

fn supplier_input() -> Value {
    json!({"kind":"save_supplier","name":"Recambios de pruebas","phone":"927123456","email":"compras@example.test","address":"Calle del almacén, 12","active":true})
}
fn purchase_input(supplier_id: &Value) -> Value {
    json!({"kind":"save_purchase_order","supplier_id":supplier_id,"notes":"Entrega completa","lines":[{"inventory_id":81,"quantity":3,"unit_cost_cents":1234},{"inventory_id":82,"quantity":2,"unit_cost_cents":2500}]})
}
#[test]
fn purchasing_v2_migration_and_receipt_validation_are_atomic() {
    let mut s = legacy_fixture();
    domain::upgrade_state(&mut s).unwrap();
    s["schema_version"] = json!(2);
    for name in ["suppliers", "purchase_orders", "stock_movements"] {
        s.as_object_mut().unwrap().remove(name);
    }
    let stock = s["inventory"].clone();
    let appointments = s["appointments"].clone();
    assert!(domain::upgrade_state(&mut s).unwrap());
    assert_eq!(s["schema_version"], 4);
    assert_eq!(s["inventory"], stock);
    assert_eq!(s["appointments"], appointments);
    assert!(!domain::upgrade_state(&mut s).unwrap());
    let vendor = domain::act(&mut s, &supplier_input()).unwrap();
    let order = domain::act(&mut s, &purchase_input(&vendor["id"])).unwrap();
    assert_eq!(order["total_cents"], 8702);
    domain::act(
        &mut s,
        &json!({"kind":"set_purchase_status","id":order["id"],"status":"pedido"}),
    )
    .unwrap();
    let mut inventory = s["inventory"][1].clone();
    inventory["kind"] = json!("update_inventory");
    inventory["quantity"] = json!(100000);
    domain::act(&mut s, &inventory).unwrap();
    let before = s.clone();
    assert_eq!(
        domain::act(
            &mut s,
            &json!({"kind":"set_purchase_status","id":order["id"],"status":"recibido"})
        )
        .unwrap_err()
        .0,
        409
    );
    assert_eq!(s, before);
    for lines in [
        json!([]),
        json!([{"inventory_id":81,"quantity":0,"unit_cost_cents":100}]),
        json!([{"inventory_id":81,"quantity":1,"unit_cost_cents":100,"extra":true}]),
        json!([{"inventory_id":81,"quantity":1,"unit_cost_cents":100},{"inventory_id":81,"quantity":1,"unit_cost_cents":100}]),
    ] {
        let mut input = purchase_input(&vendor["id"]);
        input["lines"] = lines;
        let before = s.clone();
        assert_eq!(domain::act(&mut s, &input).unwrap_err().0, 422);
        assert_eq!(s, before);
    }
}
#[linda::linda_web_test]
async fn concurrent_purchase_receipts_increment_inventory_and_ledger_only_once() {
    let c = client("sqlite::memory:").await;
    let a = admin(&c);
    let before = state(&c).await;
    assert_eq!(
        c.post_json("/api/admin/actions", &supplier_input())
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let vendor: Value = response_json(
        a.post_json("/api/admin/actions", &supplier_input())
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    let order: Value = response_json(
        a.post_json("/api/admin/actions", &purchase_input(&vendor["id"]))
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        a.post_json(
            "/api/admin/actions",
            &json!({"kind":"set_purchase_status","id":order["id"],"status":"pedido"})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::OK
    );
    let receipt = json!({"kind":"set_purchase_status","id":order["id"],"status":"recibido"});
    let (x, y) = linda::tokio::join!(
        a.post_json("/api/admin/actions", &receipt),
        a.post_json("/api/admin/actions", &receipt)
    );
    let mut codes = vec![x.unwrap().status().as_u16(), y.unwrap().status().as_u16()];
    codes.sort();
    assert_eq!(codes, vec![200, 409]);
    let s = state(&c).await;
    assert_eq!(
        s["inventory"][0]["quantity"].as_i64().unwrap(),
        before["inventory"][0]["quantity"].as_i64().unwrap() + 3
    );
    assert_eq!(
        s["inventory"][1]["quantity"].as_i64().unwrap(),
        before["inventory"][1]["quantity"].as_i64().unwrap() + 2
    );
    assert_eq!(s["stock_movements"].as_array().unwrap().len(), 2);
    assert!(s["stock_movements"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["purchase_order_id"] == order["id"]));
    let meta: Value = response_json(c.get("/api/public/meta").await.unwrap())
        .await
        .unwrap();
    for name in ["suppliers", "purchase_orders", "stock_movements"] {
        assert!(meta.get(name).is_none());
    }
    let mut checked = s.clone();
    assert!(!domain::upgrade_state(&mut checked).unwrap());
}
#[linda::linda_web_test]
async fn supplier_with_open_purchase_cannot_deactivate_and_ordered_documents_cannot_edit() {
    let c = client("sqlite::memory:").await;
    let a = admin(&c);
    let mut vendor: Value = response_json(
        a.post_json("/api/admin/actions", &supplier_input())
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    let order: Value = response_json(
        a.post_json("/api/admin/actions", &purchase_input(&vendor["id"]))
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    vendor["kind"] = json!("save_supplier");
    vendor["active"] = json!(false);
    let before = state(&c).await;
    assert_eq!(
        a.post_json("/api/admin/actions", &vendor)
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(state(&c).await, before);
    a.post_json(
        "/api/admin/actions",
        &json!({"kind":"set_purchase_status","id":order["id"],"status":"pedido"}),
    )
    .await
    .unwrap();
    let mut edit = purchase_input(&vendor["id"]);
    edit["id"] = order["id"].clone();
    assert_eq!(
        a.post_json("/api/admin/actions", &edit)
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    a.post_json(
        "/api/admin/actions",
        &json!({"kind":"set_purchase_status","id":order["id"],"status":"cancelado"}),
    )
    .await
    .unwrap();
    assert_eq!(
        a.post_json("/api/admin/actions", &vendor)
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(state(&c).await["stock_movements"], json!([]));
}
#[linda::linda_web_test]
async fn received_purchase_and_movement_ledger_survive_sqlite_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("purchases.db").display()
    );
    let c = client(&url).await;
    let a = admin(&c);
    let vendor: Value = response_json(
        a.post_json("/api/admin/actions", &supplier_input())
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    let order: Value = response_json(
        a.post_json("/api/admin/actions", &purchase_input(&vendor["id"]))
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    for status in ["pedido", "recibido"] {
        assert_eq!(
            a.post_json(
                "/api/admin/actions",
                &json!({"kind":"set_purchase_status","id":order["id"],"status":status})
            )
            .await
            .unwrap()
            .status(),
            StatusCode::OK
        );
    }
    let expected = state(&c).await;
    drop(a);
    drop(c);
    let reopened = client(&url).await;
    assert_eq!(state(&reopened).await, expected);
}

fn material_order_input() -> Value {
    json!({"kind":"create_order","vehicle_id":11,"technician_id":1,"title":"Trabajo con materiales","estimate_cents":9000})
}
fn breakdown_input(id: &Value) -> Value {
    json!({"kind":"save_order_breakdown","id":id,"labor_cents":5000,"parts":[{"inventory_id":81,"quantity":2,"unit_price_cents":1234}]})
}
#[test]
fn material_migration_and_multiline_consumption_fail_without_partial_changes() {
    let mut s = legacy_fixture();
    domain::upgrade_state(&mut s).unwrap();
    s["schema_version"] = json!(3);
    let before_orders = s["orders"].clone();
    for o in s["orders"].as_array_mut().unwrap() {
        for key in ["pricing_mode", "labor_cents", "parts", "materials_consumed"] {
            o.as_object_mut().unwrap().remove(key);
        }
    }
    let stock = s["inventory"].clone();
    let invoices = s["invoices"].clone();
    assert!(domain::upgrade_state(&mut s).unwrap());
    assert_eq!(s["orders"], before_orders);
    assert_eq!(s["inventory"], stock);
    assert_eq!(s["invoices"], invoices);
    let o = domain::act(&mut s, &material_order_input()).unwrap();
    let mut breakdown = breakdown_input(&o["id"]);
    breakdown["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"inventory_id":82,"quantity":100000,"unit_price_cents":0}));
    domain::act(&mut s, &breakdown).unwrap();
    domain::act(
        &mut s,
        &json!({"kind":"set_order_status","id":o["id"],"status":"en_curso"}),
    )
    .unwrap();
    let before = s.clone();
    assert_eq!(
        domain::act(
            &mut s,
            &json!({"kind":"consume_order_materials","id":o["id"]})
        )
        .unwrap_err()
        .0,
        409
    );
    assert_eq!(s, before);
    assert_eq!(
        domain::act(
            &mut s,
            &json!({"kind":"set_order_status","id":o["id"],"status":"listo"})
        )
        .unwrap_err()
        .0,
        409
    );
    assert_eq!(s, before);
    let mut invalid = breakdown_input(&o["id"]);
    invalid["parts"][0]["extra"] = json!(true);
    assert_eq!(domain::act(&mut s, &invalid).unwrap_err().0, 422);
    assert_eq!(s, before);
}
#[linda::linda_web_test]
async fn concurrent_material_consumption_is_once_only_and_invoice_keeps_breakdown() {
    let c = client("sqlite::memory:").await;
    let a = admin(&c);
    let before = state(&c).await;
    let o: Value = response_json(
        a.post_json("/api/admin/actions", &material_order_input())
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        c.post_json("/api/admin/actions", &breakdown_input(&o["id"]))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        a.post_json("/api/admin/actions", &breakdown_input(&o["id"]))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(state(&c).await["inventory"], before["inventory"]);
    a.post_json(
        "/api/admin/actions",
        &json!({"kind":"set_order_status","id":o["id"],"status":"en_curso"}),
    )
    .await
    .unwrap();
    let consume = json!({"kind":"consume_order_materials","id":o["id"]});
    let (x, y) = linda::tokio::join!(
        a.post_json("/api/admin/actions", &consume),
        a.post_json("/api/admin/actions", &consume)
    );
    let mut codes = vec![x.unwrap().status().as_u16(), y.unwrap().status().as_u16()];
    codes.sort();
    assert_eq!(codes, vec![200, 409]);
    let current = state(&c).await;
    assert_eq!(
        current["inventory"][0]["quantity"].as_i64().unwrap(),
        before["inventory"][0]["quantity"].as_i64().unwrap() - 2
    );
    assert_eq!(current["stock_movements"].as_array().unwrap().len(), 1);
    assert_eq!(current["stock_movements"][0]["work_order_id"], o["id"]);
    assert_eq!(current["stock_movements"][0]["delta"], -2);
    assert_eq!(
        a.post_json("/api/admin/actions", &breakdown_input(&o["id"]))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    a.post_json(
        "/api/admin/actions",
        &json!({"kind":"set_order_status","id":o["id"],"status":"listo"}),
    )
    .await
    .unwrap();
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
    assert_eq!(i["subtotal_cents"], 7468);
    assert_eq!(i["tax_cents"], 1568);
    assert_eq!(i["total_cents"], 9036);
    assert_eq!(i["parts"][0]["unit_price_cents"], 1234);
    assert_eq!(i["labor_cents"], 5000);
    let mut document = state(&c).await;
    assert!(!domain::upgrade_state(&mut document).unwrap());
}
#[linda::linda_web_test]
async fn consumed_order_and_signed_movements_survive_sqlite_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("consumption.db").display()
    );
    let c = client(&url).await;
    let a = admin(&c);
    let o: Value = response_json(
        a.post_json("/api/admin/actions", &material_order_input())
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    a.post_json("/api/admin/actions", &breakdown_input(&o["id"]))
        .await
        .unwrap();
    a.post_json(
        "/api/admin/actions",
        &json!({"kind":"set_order_status","id":o["id"],"status":"en_curso"}),
    )
    .await
    .unwrap();
    assert_eq!(
        a.post_json(
            "/api/admin/actions",
            &json!({"kind":"consume_order_materials","id":o["id"]})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::OK
    );
    let expected = state(&c).await;
    drop(a);
    drop(c);
    let reopened = client(&url).await;
    assert_eq!(state(&reopened).await, expected);
}
