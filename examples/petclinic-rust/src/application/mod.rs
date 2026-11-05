//! Capa de Aplicación (Casos de Uso): orquesta las reglas de negocio sobre los
//! puertos de repositorio, caché y eventos sin conocer detalles de HTTP ni SQL.

use crate::domain::{Pet, PetDeleted, PetRepository, PetSaved};
use linda::component;
use linda::data::{Repository, RepositoryError};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

/// Clave bajo la que se almacena el listado completo en la caché de aplicación.
pub const LISTING_KEY: &str = "all";

/// Caché tipada del listado de mascotas reportada en `/actuator/caches`.
pub type PetCache = linda::core::Cache<Vec<Pet>>;

/// Secuencia monotónica compartida para asignar identificadores de nuevas mascotas.
pub static NEXT_PET_ID: AtomicI64 = AtomicI64::new(0);

/// Comando de entrada del caso de uso de alta o reemplazo completo de mascota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePetCommand {
    pub name: String,
    pub species: String,
}

/// Comando de entrada del caso de uso de actualización parcial de mascota.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchPetCommand {
    pub name: Option<String>,
    pub species: Option<String>,
}

/// Siembra el paciente inicial (`Milo`) cuando el repositorio está vacío y devuelve
/// el último identificador persistido.
///
/// Consulta primero `count()` (`O(1)` en SQL) para evitar deserializar toda la
/// tabla cuando está vacía; solo inspecciona los registros existentes al reanudar
/// una base ya poblada.
pub async fn seed_pets(repository: &PetRepository) -> Result<i64, RepositoryError> {
    if repository.count().await? == 0 {
        repository
            .save(Pet {
                id: 1,
                name: "Milo".to_owned(),
                species: "cat".to_owned(),
            })
            .await?;
        return Ok(1);
    }

    if let Some(last_id) = repository.find_all().await?.iter().map(|pet| pet.id).max() {
        return Ok(last_id);
    }
    Ok(0)
}

/// Reserva atómicamente el siguiente identificador positivo usando ordenación
/// `AcqRel`/`Acquire` para garantizar visibilidad entre hilos en arquitecturas SMP/ARM64.
pub fn reserve_next_pet_id(sequence: &AtomicI64) -> Result<i64, RepositoryError> {
    let mut last_id = sequence.load(Ordering::Acquire);
    loop {
        let Some(next_id) = last_id.checked_add(1) else {
            return Err(RepositoryError::Storage(
                "pet ID sequence is exhausted".to_owned(),
            ));
        };
        match sequence.compare_exchange_weak(last_id, next_id, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => return Ok(next_id),
            Err(current_id) => last_id = current_id,
        }
    }
}

/// Servicio de aplicación que agrupa los casos de uso del agregado [`Pet`].
#[component]
pub struct PetService {
    #[inject]
    repository: Arc<PetRepository>,
    /// Bus compartido con el contexto para publicar eventos de dominio.
    #[inject]
    events: Arc<linda::core::EventBus>,
    /// Caché del listado: leída en `GET /pets` e invalidada en cada escritura.
    #[inject]
    cache: Arc<PetCache>,
}

impl PetService {
    /// Caso de uso: consultar el catálogo completo con deduplicación *singleflight*.
    pub async fn all(&self) -> Result<Vec<Pet>, RepositoryError> {
        self.cache
            .get_or_try_insert_with_async(LISTING_KEY, || self.repository.find_all())
            .await
    }

    /// Caso de uso: buscar una mascota por su identificador.
    pub async fn find(&self, id: &i64) -> Result<Option<Pet>, RepositoryError> {
        self.repository.find_by_id(id).await
    }

    /// Caso de uso: dar de alta una nueva mascota, invalidar caché y emitir [`PetSaved`].
    pub async fn create(&self, command: SavePetCommand) -> Result<Pet, RepositoryError> {
        let id = reserve_next_pet_id(&NEXT_PET_ID)?;
        let pet = Pet::try_new(id, command.name, command.species)
            .map_err(|error| RepositoryError::Storage(error.to_string()))?;
        let pet = self.repository.save(pet).await?;
        self.cache.remove(LISTING_KEY);
        self.events.publish(PetSaved { pet: pet.clone() });
        Ok(pet)
    }

    /// Caso de uso: reemplazar íntegramente una mascota existente.
    pub async fn replace(
        &self,
        id: i64,
        command: SavePetCommand,
    ) -> Result<Option<Pet>, RepositoryError> {
        if !self.repository.exists_by_id(&id).await? {
            return Ok(None);
        }
        let pet = Pet::try_new(id, command.name, command.species)
            .map_err(|error| RepositoryError::Storage(error.to_string()))?;
        let pet = self.repository.save(pet).await?;
        self.cache.remove(LISTING_KEY);
        self.events.publish(PetSaved { pet: pet.clone() });
        Ok(Some(pet))
    }

    /// Caso de uso: aplicar cambios parciales sobre una mascota existente.
    pub async fn patch(
        &self,
        id: i64,
        changes: PatchPetCommand,
    ) -> Result<Option<Pet>, RepositoryError> {
        let Some(mut pet) = self.repository.find_by_id(&id).await? else {
            return Ok(None);
        };
        if let Some(name) = changes.name {
            pet.name = name;
        }
        if let Some(species) = changes.species {
            pet.species = species;
        }
        let pet = Pet::try_new(pet.id, pet.name, pet.species)
            .map_err(|error| RepositoryError::Storage(error.to_string()))?;
        let pet = self.repository.save(pet).await?;
        self.cache.remove(LISTING_KEY);
        self.events.publish(PetSaved { pet: pet.clone() });
        Ok(Some(pet))
    }

    /// Caso de uso: eliminar una mascota por identificador y emitir [`PetDeleted`].
    pub async fn delete(&self, id: i64) -> Result<bool, RepositoryError> {
        if !self.repository.delete_by_id(&id).await? {
            return Ok(false);
        }
        self.cache.remove(LISTING_KEY);
        self.events.publish(PetDeleted { id });
        Ok(true)
    }
}
