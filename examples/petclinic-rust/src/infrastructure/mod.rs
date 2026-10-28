//! Capa de Infraestructura: mapeo relacional SQLite, autoconfiguración condicional,
//! propiedades enlazadas de entorno, suscriptores de eventos y trabajos programados.

use crate::domain::{Pet, PetDeleted, PetSaved};
use linda::data::{SqliteRecord, SqliteRow, SqliteRowExt, SqliteValue, SqlxError};
use linda::{configuration_properties, event_listener, profile, scheduled};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

impl SqliteRecord<i64> for Pet {
    const TABLE_NAME: &'static str = "pets";
    const COLUMNS: &'static [&'static str] = &["name", "species"];

    fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            species: row.try_get("species")?,
        })
    }

    fn sqlite_values(&self) -> Vec<SqliteValue> {
        vec![self.name.clone().into(), self.species.clone().into()]
    }
}

/// Conjunto de datos de demostración activo solo en desarrollo (`dev` y `!prod`).
#[profile("dev", "!prod")]
pub struct DemoDataset {
    pets: Vec<Pet>,
}

impl DemoDataset {
    pub fn new() -> Self {
        Self {
            pets: vec![
                Pet {
                    id: 1,
                    name: "Milo".to_owned(),
                    species: "cat".to_owned(),
                },
                Pet {
                    id: 2,
                    name: "Luna".to_owned(),
                    species: "dog".to_owned(),
                },
            ],
        }
    }

    pub fn summary(&self) -> String {
        format!("{} demo pets available", self.pets.len())
    }
}

/// Registro de auditoría en memoria activado por autoconfiguración en desarrollo.
pub struct AuditTrail {
    saved: AtomicUsize,
    deleted: AtomicUsize,
    _listeners: std::sync::Mutex<Vec<linda::core::EventSubscription>>,
}

impl AuditTrail {
    pub fn new() -> Self {
        Self {
            saved: AtomicUsize::new(0),
            deleted: AtomicUsize::new(0),
            _listeners: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Resumen legible de operaciones observadas (`2 saved, 1 deleted`).
    pub fn summary(&self) -> String {
        format!(
            "{} saved, {} deleted",
            self.saved.load(Ordering::Relaxed),
            self.deleted.load(Ordering::Relaxed)
        )
    }
}

pub struct AuditTrailAutoConfiguration;

impl linda::autoconfigure::AutoConfiguration for AuditTrailAutoConfiguration {
    fn name(&self) -> &'static str {
        "petclinic.audit-trail"
    }

    fn conditions(&self) -> Vec<Box<dyn linda::autoconfigure::DescribedCondition>> {
        vec![
            Box::new(linda::autoconfigure::ProfileCondition::any(["dev"])),
            Box::new(linda::autoconfigure::MissingComponentCondition::<AuditTrail>::new()),
        ]
    }

    fn configure(
        &self,
        context: &linda::core::ApplicationContext,
    ) -> Result<(), linda::core::ContextError> {
        let audit_trail = Arc::new(AuditTrail::new());
        let saved = Arc::clone(&audit_trail);
        let saved_subscription = context.on_event::<PetSaved>(move |_| {
            saved.saved.fetch_add(1, Ordering::Relaxed);
        });
        let deleted = Arc::clone(&audit_trail);
        let deleted_subscription = context.on_event::<PetDeleted>(move |_| {
            deleted.deleted.fetch_add(1, Ordering::Relaxed);
        });
        audit_trail
            ._listeners
            .lock()
            .expect("audit trail listeners")
            .extend([saved_subscription, deleted_subscription]);
        context.register_named_arc("audit_trail", audit_trail, Vec::new())?;
        Ok(())
    }
}

/// Orígenes aceptados por CORS, enlazados desde `cors.origins`.
#[configuration_properties(prefix = "cors")]
pub struct CorsProperties {
    #[property(default = "")]
    pub origins: Vec<String>,
}

/// Anuncia el arranque una vez validado el grafo de dependencias.
#[event_listener]
pub fn log_application_started(event: &linda::core::ApplicationStarted) {
    linda::log_info!(
        target: "petclinic_rust",
        "petclinic-rust {} ready with profiles [{}]",
        env!("CARGO_PKG_VERSION"),
        event.profiles.join(", ")
    );
}

/// Registra altas y modificaciones sin acoplarse a `PetService`.
#[event_listener]
pub fn log_pet_saved(event: &PetSaved) {
    linda::log_debug!(
        target: "petclinic_rust::pets",
        "pet saved: {} ({})",
        event.pet.name,
        event.pet.species
    );
}

/// Registra bajas de pacientes en el log de dominio.
#[event_listener]
pub fn log_pet_deleted(event: &PetDeleted) {
    linda::log_debug!(target: "petclinic_rust::pets", "pet deleted: id={}", event.id);
}

/// Trabajo periódico de latido registrado en `/actuator/jobs`.
#[scheduled(fixed_rate = "1m", initial_delay = "10s", name = "heartbeat")]
pub async fn heartbeat() {
    linda::log_debug!(target: "petclinic_rust::jobs", "heartbeat");
}

/// Ronda matutina de lunes a viernes en UTC con política de reintentos y timeout.
#[scheduled(
    cron = "0 30 8 * * MON-FRI",
    name = "morning_round",
    retry = 3,
    backoff = "1m",
    backoff_multiplier = 3,
    timeout = "30s"
)]
pub async fn morning_round() -> Result<(), String> {
    linda::log_info!(
        target: "petclinic_rust::jobs",
        "morning round: the clinic opens in half an hour"
    );
    Ok(())
}

/// Ronda matutina en el huso fijo de la clínica (`+02:00`), registrada en pausa.
#[scheduled(
    cron = "0 30 8 * * MON-FRI",
    zone = "+02:00",
    name = "local_morning",
    paused = true
)]
pub async fn local_morning() {
    linda::log_debug!(target: "petclinic_rust::jobs", "local morning round");
}
