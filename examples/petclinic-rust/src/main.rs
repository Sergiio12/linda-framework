use linda::data::{InMemoryRepository, Repository};
use linda::web::extract::Path;
use linda::web::{Json, Router, StatusCode};
use linda::{component, get, linda_application, post, pre_authorize, rest_controller};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

static NEXT_PET_ID: AtomicI64 = AtomicI64::new(1);

type PetRepository = InMemoryRepository<Pet, i64>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, linda::Repository)]
struct Pet {
    id: i64,
    name: String,
    species: String,
}

#[derive(Debug, Deserialize)]
struct NewPet {
    name: String,
    species: String,
}

#[component]
struct PetService {
    #[inject]
    repository: Arc<PetRepository>,
}

impl PetService {
    async fn all(&self) -> Result<Vec<Pet>, linda::data::RepositoryError> {
        self.repository.find_all().await
    }

    async fn find(&self, id: &i64) -> Result<Option<Pet>, linda::data::RepositoryError> {
        self.repository.find_by_id(id).await
    }

    async fn create(&self, new_pet: NewPet) -> Result<Pet, linda::data::RepositoryError> {
        let pet = Pet {
            id: NEXT_PET_ID.fetch_add(1, Ordering::Relaxed) + 1,
            name: new_pet.name,
            species: new_pet.species,
        };
        self.repository.save(pet).await
    }
}

#[component]
struct PetController {
    #[inject]
    service: Arc<PetService>,
}

#[rest_controller("/api/v1/pets")]
impl PetController {
    #[get("")]
    async fn list_pets(&self) -> Result<Json<Vec<Pet>>, StatusCode> {
        self.service
            .all()
            .await
            .map(Json)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }

    #[get("/:id")]
    async fn get_pet(&self, Path(id): Path<i64>) -> Result<Json<Pet>, StatusCode> {
        match self
            .service
            .find(&id)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        {
            Some(pet) => Ok(Json(pet)),
            None => Err(StatusCode::NOT_FOUND),
        }
    }

    #[post("")]
    async fn create_pet(
        &self,
        Json(new_pet): Json<NewPet>,
    ) -> Result<(StatusCode, Json<Pet>), StatusCode> {
        self.service
            .create(new_pet)
            .await
            .map(|pet| (StatusCode::CREATED, Json(pet)))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }

    #[get("/admin")]
    #[pre_authorize("veterinarian,admin")]
    async fn admin_dashboard(&self) -> &'static str {
        "restricted"
    }
}

#[linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let environment = linda::core::Environment::from_directory(".", ["dev"])?;
    let context = linda::core::ApplicationContext::new(environment);
    let repository = Arc::new(PetRepository::new());
    repository
        .save(Pet {
            id: 1,
            name: "Milo".to_owned(),
            species: "cat".to_owned(),
        })
        .await?;

    context.register_named_arc("pet_repository", repository, Vec::new())?;
    let service = Arc::new(PetService::from_context(&context)?);
    context.register_named_arc("pet_service", service, vec!["pet_repository".to_owned()])?;
    let controller = Arc::new(PetController::from_context(&context)?);
    context.register_named_arc(
        "pet_controller",
        controller.clone(),
        vec!["pet_service".to_owned()],
    )?;
    context.start()?;

    let pets_router = PetController::linda_register_routes(Router::new(), controller);
    let router = pets_router.merge(linda::Actuator::new().router());

    let address: SocketAddr = context
        .environment()
        .get_or("server.address", "0.0.0.0:8080")
        .parse()?;
    println!("Petclinic listening on http://{address}");
    linda::WebApplication::from_router(router)
        .with_route_descriptions(PetController::linda_route_descriptions())
        .with_openapi()
        .serve(address)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use linda::linda_data_test;

    #[linda_data_test]
    async fn component_macro_resolves_injected_arc_fields() {
        let context = linda::core::ApplicationContext::default();
        let repository = Arc::new(PetRepository::new());
        context
            .register_named_arc("pet_repository", repository, Vec::new())
            .expect("repository registration");
        let service = PetService::from_context(&context).expect("component constructor");
        assert!(service.all().await.expect("empty repository").is_empty());
    }

    #[test]
    fn controller_macro_exposes_base_path() {
        assert_eq!(PetController::LINDA_BASE_PATH, "/api/v1/pets");
    }

    #[linda::linda_web_test]
    async fn controller_macro_registers_annotated_routes() {
        let context = linda::core::ApplicationContext::default();
        let repository = Arc::new(PetRepository::new());
        context
            .register_named_arc("pet_repository", repository, Vec::new())
            .expect("repository registration");
        let service = Arc::new(PetService::from_context(&context).expect("service constructor"));
        context
            .register_named_arc("pet_service", service, vec!["pet_repository".to_owned()])
            .expect("service registration");
        let controller =
            Arc::new(PetController::from_context(&context).expect("controller constructor"));
        let router = PetController::linda_register_routes(Router::new(), Arc::clone(&controller));
        let client = linda_starter_test::TestClient::new(router);

        let response = client.get("/api/v1/pets").await.expect("list request");
        assert_eq!(response.status(), StatusCode::OK);
        let pets: Vec<Pet> = linda_starter_test::response_json(response)
            .await
            .expect("pet list JSON");
        assert!(pets.is_empty());

        let missing = client
            .get("/api/v1/pets/404")
            .await
            .expect("missing-pet request");
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let unauthenticated = client
            .get("/api/v1/pets/admin")
            .await
            .expect("protected route request");
        assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

        let reader_router =
            PetController::linda_register_routes(Router::new(), Arc::clone(&controller)).layer(
                linda::web::extract::Extension(linda::security::Claims {
                    sub: "reader-1".to_owned(),
                    exp: usize::MAX,
                    roles: vec!["reader".to_owned()],
                }),
            );
        let reader_client = linda_starter_test::TestClient::new(reader_router);
        let forbidden = reader_client
            .get("/api/v1/pets/admin")
            .await
            .expect("reader role request");
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        let veterinarian_router = PetController::linda_register_routes(Router::new(), controller)
            .layer(linda::web::extract::Extension(linda::security::Claims {
                sub: "vet-1".to_owned(),
                exp: usize::MAX,
                roles: vec!["veterinarian".to_owned()],
            }));
        let veterinarian_client = linda_starter_test::TestClient::new(veterinarian_router);
        let allowed = veterinarian_client
            .get("/api/v1/pets/admin")
            .await
            .expect("veterinarian role request");
        assert_eq!(allowed.status(), StatusCode::OK);
    }
}
