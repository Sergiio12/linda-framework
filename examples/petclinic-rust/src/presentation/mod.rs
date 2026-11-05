//! Capa de Presentación HTTP: DTOs validados en frontera, controlador REST y
//! traducción de respuestas de negocio a códigos de estado HTTP y Problem Details.

use crate::application::{PatchPetCommand, PetService, SavePetCommand};
use crate::domain::Pet;
use linda::validation::ValidatedJson;
use linda::web::extract::Path;
use linda::web::{Json, StatusCode};
use linda::{component, rest_controller};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// DTO de entrada validado para creación y reemplazo de mascotas (`POST`/`PUT`).
#[derive(Debug, Deserialize, Serialize, linda::Validate)]
pub struct NewPet {
    #[validate(required, length(min = 1, max = 80))]
    pub name: String,
    #[validate(required, length(min = 1, max = 40))]
    pub species: String,
}

impl From<NewPet> for SavePetCommand {
    fn from(dto: NewPet) -> Self {
        Self {
            name: dto.name,
            species: dto.species,
        }
    }
}

/// DTO de entrada validado para actualización parcial (`PATCH`).
#[derive(Debug, Default, Deserialize, Serialize, linda::Validate)]
pub struct PetPatch {
    #[validate(length(min = 1, max = 80))]
    pub name: Option<String>,
    #[validate(length(min = 1, max = 40))]
    pub species: Option<String>,
}

impl From<PetPatch> for PatchPetCommand {
    fn from(dto: PetPatch) -> Self {
        Self {
            name: dto.name,
            species: dto.species,
        }
    }
}

/// Adaptador HTTP entrante que delega exclusivamente en [`PetService`].
#[component]
pub struct PetController {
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
        ValidatedJson(new_pet): ValidatedJson<NewPet>,
    ) -> Result<(StatusCode, Json<Pet>), StatusCode> {
        self.service
            .create(SavePetCommand::from(new_pet))
            .await
            .map(|pet| (StatusCode::CREATED, Json(pet)))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }

    #[put("/:id")]
    async fn replace_pet(
        &self,
        Path(id): Path<i64>,
        ValidatedJson(replacement): ValidatedJson<NewPet>,
    ) -> Result<Json<Pet>, StatusCode> {
        match self
            .service
            .replace(id, SavePetCommand::from(replacement))
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        {
            Some(pet) => Ok(Json(pet)),
            None => Err(StatusCode::NOT_FOUND),
        }
    }

    #[patch("/:id")]
    async fn patch_pet(
        &self,
        Path(id): Path<i64>,
        ValidatedJson(changes): ValidatedJson<PetPatch>,
    ) -> Result<Json<Pet>, StatusCode> {
        match self
            .service
            .patch(id, PatchPetCommand::from(changes))
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        {
            Some(pet) => Ok(Json(pet)),
            None => Err(StatusCode::NOT_FOUND),
        }
    }

    #[delete("/:id")]
    async fn delete_pet(&self, Path(id): Path<i64>) -> Result<StatusCode, StatusCode> {
        match self
            .service
            .delete(id)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        {
            true => Ok(StatusCode::NO_CONTENT),
            false => Err(StatusCode::NOT_FOUND),
        }
    }

    #[get("/admin")]
    #[pre_authorize("veterinarian,admin")]
    async fn admin_dashboard(&self) -> &'static str {
        "restricted"
    }
}
