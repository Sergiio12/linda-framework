//! Nexo: a workshop application consuming Linda, not part of the library workspace.
pub mod domain;
use linda::core::{ApplicationContext, Environment};
use linda::data::{Repository, SqliteDatabase, SqliteJsonRepository};
use linda::web::extract::{DefaultBodyLimit, Query};
use linda::web::http::{HeaderMap, HeaderValue};
use linda::web::response::IntoResponse;
use linda::web::{HttpResponse, Json, Router, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Clone, Serialize, Deserialize, linda::Repository)]
pub struct Document {
    pub id: u64,
    pub payload: Value,
}

pub struct WorkshopStore {
    repository: SqliteJsonRepository<Document, u64>,
    state: linda::tokio::sync::Mutex<Document>,
    secret: String,
}
#[linda::component]
pub struct WorkshopService {
    #[inject]
    store: Arc<WorkshopStore>,
}
impl WorkshopService {
    fn authorize(&self, headers: &HeaderMap) -> Result<(), (u16, String)> {
        let token = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or("");
        let a = token.as_bytes();
        let b = self.store.secret.as_bytes();
        let mut difference = a.len() ^ b.len();
        for (index, byte) in b.iter().enumerate() {
            difference |= (*byte ^ a.get(index).copied().unwrap_or(0)) as usize;
        }
        if difference != 0 {
            return Err((401, "Acceso no autorizado".into()));
        }
        Ok(())
    }
    async fn mutate(&self, input: Value, public: bool) -> domain::Outcome {
        let mut guard = self.store.state.lock().await;
        let mut document = guard.clone();
        let result = if public {
            domain::booking(&mut document.payload, &input)?
        } else {
            domain::act(&mut document.payload, &input)?
        };
        self.store
            .repository
            .save(document.clone())
            .await
            .map_err(|_| (503, "No se ha podido guardar. Inténtalo de nuevo.".into()))?;
        *guard = document;
        Ok(result)
    }
}
#[linda::component]
pub struct WorkshopController {
    #[inject]
    service: Arc<WorkshopService>,
}
#[derive(Deserialize)]
pub struct SlotQuery {
    date: String,
    service_id: i64,
}
fn reply(result: domain::Outcome) -> HttpResponse {
    match result {
        Ok(body) => Json(body).into_response(),
        Err((code, message)) => (
            StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            [("content-type", "application/problem+json")],
            Json(json!({"type":"about:blank","status":code,"detail":message})),
        )
            .into_response(),
    }
}
#[linda::rest_controller("/api")]
impl WorkshopController {
    #[get("/hello")]
    async fn hello(&self) -> Json<Value> {
        Json(
            json!({"application":"nexo-taller","framework":"linda","mode":"rust","today":domain::today()}),
        )
    }
    #[get("/public/meta")]
    async fn meta(&self) -> Json<Value> {
        let guard = self.service.store.state.lock().await;
        let s = &guard.payload;
        let services: Vec<_> = s["services"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["active"] == true)
            .cloned()
            .collect();
        Json(json!({"settings":s["settings"],"services":services,"today":domain::today()}))
    }
    #[get("/public/slots")]
    async fn slots(&self, Query(q): Query<SlotQuery>) -> HttpResponse {
        let guard = self.service.store.state.lock().await;
        reply(domain::available(&guard.payload, &q.date, q.service_id))
    }
    #[post("/public/bookings")]
    async fn book(&self, Json(v): Json<Value>) -> HttpResponse {
        reply(self.service.mutate(v, true).await)
    }
    #[post("/public/lookup")]
    async fn lookup(&self, Json(v): Json<Value>) -> HttpResponse {
        let guard = self.service.store.state.lock().await;
        reply(domain::lookup(&guard.payload, &v))
    }
    #[get("/admin/state")]
    async fn state(&self, headers: HeaderMap) -> HttpResponse {
        if let Err(e) = self.service.authorize(&headers) {
            return reply(Err(e));
        }
        let guard = self.service.store.state.lock().await;
        Json(guard.payload.clone()).into_response()
    }
    #[post("/admin/actions")]
    async fn action(&self, headers: HeaderMap, Json(v): Json<Value>) -> HttpResponse {
        if let Err(e) = self.service.authorize(&headers) {
            return reply(Err(e));
        }
        reply(self.service.mutate(v, false).await)
    }
}
pub struct WorkshopApplication {
    pub router: Router,
    pub context: ApplicationContext,
}
fn dates(value: &mut Value) {
    match value {
        Value::String(s) if s == "TODAY" => *s = domain::today(),
        Value::String(s) if s == "D-1" => {
            let d = chrono::NaiveDate::parse_from_str(&domain::today(), "%Y-%m-%d").unwrap()
                - chrono::Duration::days(1);
            *s = d.to_string();
        }
        Value::Array(items) => items.iter_mut().for_each(dates),
        Value::Object(map) => map.values_mut().for_each(dates),
        _ => (),
    }
}
pub async fn build_application(
    environment: Environment,
    database: SqliteDatabase,
    secret: String,
) -> Result<WorkshopApplication, Box<dyn std::error::Error>> {
    if secret.len() < 32 {
        return Err("LINDA_WORKSHOP__ADMIN_TOKEN must contain at least 32 bytes".into());
    }
    let repository = SqliteJsonRepository::<Document, u64>::new(database, "workshop_state").await?;
    let (mut document, fresh) = match repository.find_by_id(&1).await? {
        Some(doc) => (doc, false),
        None => {
            let mut payload: Value = serde_json::from_str(include_str!("../data/seed.json"))?;
            dates(&mut payload);
            (Document { id: 1, payload }, true)
        }
    };
    let upgraded = domain::upgrade_state(&mut document.payload)
        .map_err(|message| std::io::Error::new(std::io::ErrorKind::InvalidData, message))?;
    if fresh || upgraded {
        document = repository.save(document).await?;
    }
    let context = ApplicationContext::new(environment);
    context.register_named_arc(
        "workshop_store",
        Arc::new(WorkshopStore {
            repository,
            state: linda::tokio::sync::Mutex::new(document),
            secret,
        }),
        vec![],
    )?;
    let service = Arc::new(WorkshopService::from_context(&context)?);
    context.register_named_arc("workshop_service", service, vec!["workshop_store".into()])?;
    let controller = Arc::new(WorkshopController::from_context(&context)?);
    context.register_named_arc(
        "workshop_controller",
        controller.clone(),
        vec!["workshop_service".into()],
    )?;
    context.start()?;
    let routes = WorkshopController::linda_route_descriptions();
    let router = WorkshopController::linda_register_routes(Router::new(), controller);
    let actuator = linda::actuator::Actuator::new()
        .with_application_context(context.clone())
        .with_management_environment(&context.environment())?
        .with_uptime_health_check()?
        .with_info("application", "nexo-taller")?;
    let app = linda::web::WebApplication::from_router(router)
        .with_route_descriptions(routes)
        .with_openapi_info("Nexo Taller API", "0.1.0")
        .with_openapi();
    Ok(WorkshopApplication {
        router: actuator
            .instrument_router(app.router().merge(actuator.router()))?
            .layer(DefaultBodyLimit::max(64 * 1024))
            .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
                linda::web::http::header::CACHE_CONTROL,
                HeaderValue::from_static("no-store"),
            ))
            .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
                linda::web::http::header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            )),
        context,
    })
}
