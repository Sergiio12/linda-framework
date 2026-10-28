//! Capa de Dominio de Petclinic: entidades puras, invariantes, eventos de negocio
//! y puerto de persistencia sin acoplamiento a HTTP ni a motores SQL concretos.

use linda::core::{DomainError, FieldIssue};
use linda::data::RepositoryHandle;
use serde::{Deserialize, Serialize};

/// Puerto de salida de persistencia para la entidad [`Pet`].
pub type PetRepository = RepositoryHandle<Pet, i64>;

/// Entidad raíz de dominio que representa un paciente veterinario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, linda::Repository)]
pub struct Pet {
    pub id: i64,
    pub name: String,
    pub species: String,
}

impl Pet {
    /// Construye una entidad [`Pet`] verificando las invariantes de negocio del dominio.
    pub fn try_new(id: i64, name: String, species: String) -> Result<Self, DomainError> {
        let mut issues = Vec::new();
        if id <= 0 {
            issues.push(FieldIssue::new(
                "id",
                "positive",
                "el identificador debe ser mayor que cero",
            ));
        }
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() || name.chars().count() > 80 {
            issues.push(FieldIssue::new(
                "name",
                "length",
                "el nombre debe tener entre 1 y 80 caracteres no vacíos",
            ));
        }
        let trimmed_species = species.trim();
        if trimmed_species.is_empty() || species.chars().count() > 40 {
            issues.push(FieldIssue::new(
                "species",
                "length",
                "la especie debe tener entre 1 y 40 caracteres no vacíos",
            ));
        }
        if !issues.is_empty() {
            return Err(DomainError::validation_with_fields(
                "pet.invalid",
                "La entidad Pet incumple las reglas del dominio",
                issues,
            ));
        }
        Ok(Self { id, name, species })
    }
}

/// Evento de dominio publicado tras registrar o actualizar una mascota.
#[derive(Debug, Clone)]
pub struct PetSaved {
    pub pet: Pet,
}

/// Evento de dominio publicado tras dar de baja una mascota.
#[derive(Debug, Clone)]
pub struct PetDeleted {
    pub id: i64,
}
