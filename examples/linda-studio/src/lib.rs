//! Linda Studio's real Rust API. The Node preview is a separate opt-in process.
use linda::core::{ApplicationContext, DomainError, Environment, RouteMapping};
use linda::data::{InMemoryRepository, Repository};
use linda::validation::ValidatedJson;
use linda::web::extract::{DefaultBodyLimit, Path};
use linda::web::{ApiError, Json, OpenApiOperation, Router, StatusCode, WebApplication};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, linda::Repository)]
pub struct Project {
    #[id]
    pub id: u64,
    pub name: String,
}

#[derive(Deserialize, linda::Validate)]
pub struct NewProject {
    #[validate(required, length(min = 1, max = 80))]
    pub name: String,
}

pub struct ProjectStore {
    repository: InMemoryRepository<Project, u64>,
    next_id: AtomicU64,
    // Serialize mutations so a PUT cannot recreate a concurrently deleted row.
    writes: linda::tokio::sync::Mutex<()>,
}

#[linda::component]
pub struct ProjectService {
    #[inject]
    store: Arc<ProjectStore>,
}

impl ProjectService {
    async fn all(&self) -> Result<Vec<Project>, StatusCode> {
        let mut projects = self.store.repository.find_all().await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        // The repository is a HashMap; make the HTTP contract deterministic.
        projects.sort_by_key(|project| project.id);
        Ok(projects)
    }

    async fn create(&self, input: NewProject) -> Result<Project, StatusCode> {
        let _write = self.store.writes.lock().await;
        let project = Project {
            id: self.store.next_id.fetch_add(1, Ordering::Relaxed),
            name: input.name.trim().to_owned(),
        };
        self.store.repository.save(project).await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }

    async fn replace(&self, id: u64, input: NewProject) -> Result<Project, ApiError> {
        let _write = self.store.writes.lock().await;
        let existing = self.store.repository.find_by_id(&id).await
            .map_err(|error| ApiError::new(DomainError::infrastructure("repository.error", error.to_string())))?;
        if existing.is_none() {
            return Err(ApiError::new(DomainError::not_found("project", "El proyecto no existe")));
        }
        self.store.repository.save(Project { id, name: input.name.trim().to_owned() }).await
            .map_err(|error| ApiError::new(DomainError::infrastructure("repository.error", error.to_string())))
    }

    async fn delete(&self, id: u64) -> Result<StatusCode, ApiError> {
        let _write = self.store.writes.lock().await;
        let deleted = self.store.repository.delete_by_id(&id).await
            .map_err(|error| ApiError::new(DomainError::infrastructure("repository.error", error.to_string())))?;
        if deleted {
            Ok(StatusCode::NO_CONTENT)
        } else {
            Err(ApiError::new(DomainError::not_found("project", "El proyecto no existe")))
        }
    }

}

#[linda::component]
pub struct StudioController {
    #[inject]
    service: Arc<ProjectService>,
}

#[linda::rest_controller("/api")]
impl StudioController {
    #[get("/hello")]
    async fn hello(&self) -> Json<Value> {
        Json(json!({
            "message": "Hola, mundo. Hola, Linda.",
            "framework": "linda", "version": "0.1.0", "mode": "rust"
        }))
    }

    #[get("/projects")]
    async fn projects(&self) -> Result<Json<Vec<Project>>, StatusCode> {
        self.service.all().await.map(Json)
    }

    #[post("/projects")]
    async fn create_project(
        &self,
        ValidatedJson(input): ValidatedJson<NewProject>,
    ) -> Result<(StatusCode, Json<Project>), StatusCode> {
        self.service.create(input).await.map(|project| (StatusCode::CREATED, Json(project)))
    }

    #[put("/projects/:id")]
    async fn replace_project(
        &self,
        Path(id): Path<u64>,
        ValidatedJson(input): ValidatedJson<NewProject>,
    ) -> Result<Json<Project>, ApiError> {
        self.service.replace(id, input).await.map(Json)
    }

    #[delete("/projects/:id")]
    async fn delete_project(&self, Path(id): Path<u64>) -> Result<StatusCode, ApiError> {
        self.service.delete(id).await
    }
}

pub struct StudioApplication {
    pub router: Router,
    pub context: ApplicationContext,
}

/// Builds a fresh, isolated application, shared by the executable and HTTP tests.
/// No global mutable state, network ports or files are needed by the API tests.
pub async fn build_application(environment: Environment) -> Result<StudioApplication, Box<dyn std::error::Error>> {
    let context = ApplicationContext::new(environment);
    let repository = InMemoryRepository::new();
    for (id, name) in [(1, "Mi primera API"), (2, "Un backend con buenas ideas")] {
        repository.save(Project { id, name: name.into() }).await?;
    }
    let store = Arc::new(ProjectStore { repository, next_id: AtomicU64::new(3), writes: linda::tokio::sync::Mutex::new(()) });
    context.register_named_arc("project_store", store, vec![])?;
    let service = Arc::new(ProjectService::from_context(&context)?);
    context.register_named_arc("project_service", service, vec!["project_store".into()])?;
    let controller = Arc::new(StudioController::from_context(&context)?);
    context.register_named_arc("studio_controller", controller.clone(), vec!["project_service".into()])?;
    context.start()?;

    let routes = StudioController::linda_route_descriptions();
    let router = StudioController::linda_register_routes(Router::new(), controller);
    let project_schema = json!({
        "type": "object", "required": ["id", "name"],
        "properties": { "id": { "type": "integer", "minimum": 1 }, "name": { "type": "string", "minLength": 1, "maxLength": 80 } }
    });
    let app = WebApplication::from_router(router)
        .with_openapi_info("Linda Studio API", "0.1.0")
        .with_route_descriptions(routes.clone())
        .with_openapi_operation(OpenApiOperation::new("/api/hello", "get")
            .summary("Saludo e identificación del backend")
            .response_with_schema(StatusCode::OK, "Backend conectado", json!({"type":"object"})))
        .with_openapi_operation(OpenApiOperation::new("/api/projects", "get")
            .summary("Listar proyectos en orden de ID")
            .response_with_schema(StatusCode::OK, "Proyectos", json!({"type":"array", "items":project_schema.clone()})))
        .with_openapi_operation(OpenApiOperation::new("/api/projects", "post")
            .summary("Crear un proyecto")
            .request_body_schema(json!({"type":"object", "required":["name"], "properties":{"name":{"type":"string", "minLength":1, "maxLength":80}}}), true)
            .response_with_schema(StatusCode::CREATED, "Proyecto creado", project_schema.clone())
            .response(StatusCode::UNPROCESSABLE_ENTITY, "Error de validación"))
        .with_openapi_operation(OpenApiOperation::new("/api/projects/{id}", "put")
            .summary("Reemplazar el nombre de un proyecto existente")
            .request_body_schema(json!({"type":"object", "required":["name"], "properties":{"name":{"type":"string", "minLength":1, "maxLength":80}}}), true)
            .response_with_schema(StatusCode::OK, "Proyecto actualizado", project_schema)
            .response(StatusCode::NOT_FOUND, "Proyecto inexistente")
            .response(StatusCode::UNPROCESSABLE_ENTITY, "Error de validación"))
        .with_openapi_operation(OpenApiOperation::new("/api/projects/{id}", "delete")
            .summary("Eliminar un proyecto")
            .response(StatusCode::NO_CONTENT, "Proyecto eliminado")
            .response(StatusCode::NOT_FOUND, "Proyecto inexistente"))
        .with_openapi();
    let actuator = linda::actuator::Actuator::new()
        .with_application_context(context.clone())
        .with_management_environment(&context.environment())?
        .with_uptime_health_check()?
        .with_info("application", "linda-studio")?
        .with_routes(routes.into_iter().map(|r| RouteMapping::new(r.path, r.method)));
    let router = actuator.instrument_router(app.router().merge(actuator.router()))?
        .layer(DefaultBodyLimit::max(16 * 1024));
    Ok(StudioApplication { router, context })
}
