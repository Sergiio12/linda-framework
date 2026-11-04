//! Composition Root de Petclinic Rust estructurado bajo Clean Architecture:
//!
//! - [`domain`]: Entidades puras (`Pet`), invariantes y eventos (`PetSaved`, `PetDeleted`).
//! - [`application`]: Casos de uso (`PetService`, `seed_pets`) desacoplados de transporte y SQL.
//! - [`infrastructure`]: Adaptadores SQLite (`SqliteRecord`), autoconfiguración, jobs y logs.
//! - [`presentation`]: DTOs validados (`NewPet`, `PetPatch`) y `PetController` REST.

mod application;
mod domain;
mod infrastructure;
mod presentation;

use application::{seed_pets, PetService, NEXT_PET_ID};
use domain::{Pet, PetDeleted, PetRepository, PetSaved};
use infrastructure::{
    register_heartbeat, register_local_morning, register_log_application_started,
    register_log_pet_deleted, register_log_pet_saved, register_morning_round, AuditTrail,
    AuditTrailAutoConfiguration, CorsProperties, DemoDataset,
};
use linda::data::{Repository, SqliteDatabase, SqliteRepository};
use linda::linda_application;
use linda::security::CorsPolicy;
use linda::web::Router;
use presentation::PetController;
use std::net::SocketAddr;
use std::path::Path as FilePath;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

#[linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let startup = linda::core::StartupRecorder::new(32);
    let started = std::time::Instant::now();
    let environment =
        linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])?;
    startup.record_step("environment", started.elapsed());

    let database_started = std::time::Instant::now();
    let database_url = environment.get_or("database.url", "sqlite://petclinic.db?mode=rwc");
    let database = SqliteDatabase::connect(&database_url, 5).await?;
    database
        .run_migrations(FilePath::new(env!("CARGO_MANIFEST_DIR")).join("migrations"))
        .await?;
    startup.record(
        linda::core::StartupStep::timed("database", database_started.elapsed())
            .with_detail("engine", "sqlite")
            .with_detail("url", linda::core::redact_connection_url(&database_url)),
    );

    linda::core::LogRegistry::global().apply_environment(&environment)?;
    let context_started = std::time::Instant::now();
    let context = linda::core::ApplicationContext::new(environment);
    let sqlite_repository = SqliteRepository::<Pet, i64>::new(database.clone())?;
    let repository = Arc::new(PetRepository::new(sqlite_repository));
    NEXT_PET_ID.store(seed_pets(&repository).await?, Ordering::Release);
    context.register_named_arc("pet_repository", repository.clone(), Vec::new())?;
    context.register(context.event_bus().clone())?;

    let audit_trail_configured =
        linda::autoconfigure::apply(&AuditTrailAutoConfiguration, &context)?;
    if audit_trail_configured {
        if let Some(audit_trail) = context.get_optional_named::<AuditTrail>("audit_trail") {
            linda::log_debug!(
                target: "petclinic_rust",
                "audit trail active: {}",
                audit_trail.summary()
            );
        }
    }

    let _domain_listeners = [
        register_log_application_started(&context),
        register_log_pet_saved(&context),
        register_log_pet_deleted(&context),
    ];

    linda::autoconfigure::apply_all(&linda::autoconfigure::enterprise(), &context)?;
    let tracer = context.get::<linda::core::Tracer>()?;

    let metrics = context.get::<linda::core::MetricsRegistry>()?;
    let saved_metrics = metrics.clone();
    let saved_counter = context.on_event::<PetSaved>(move |_| {
        let _ = saved_metrics.increment("petclinic_pets_saved_total");
    });
    let deleted_metrics = metrics.clone();
    let deleted_counter = context.on_event::<PetDeleted>(move |_| {
        let _ = deleted_metrics.increment("petclinic_pets_deleted_total");
    });
    context.register_named_arc(
        "metrics_listeners",
        Arc::new(vec![saved_counter, deleted_counter]),
        Vec::new(),
    )?;
    startup.record_step("context", context_started.elapsed());

    let caches = context.get::<linda::core::CacheManager>()?;
    let pet_cache = caches.cache::<Vec<Pet>>("pets")?;
    context.register_named_arc(
        "pet_cache",
        pet_cache,
        vec![linda::autoconfigure::CacheAutoConfiguration::MANAGER_BEAN_NAME.to_owned()],
    )?;
    let service = Arc::new(PetService::from_context(&context)?);
    context.register_named_arc("pet_service", service, vec!["pet_repository".to_owned()])?;
    let controller = Arc::new(PetController::from_context(&context)?);
    context.register_named_arc(
        "pet_controller",
        controller.clone(),
        vec!["pet_service".to_owned()],
    )?;

    register_heartbeat(context.scheduler())?;
    register_morning_round(context.scheduler())?;
    register_local_morning(context.scheduler())?;
    let inventory_repository = repository.clone();
    let audit_trail = context.get_optional_named::<AuditTrail>("audit_trail");
    context.scheduler().schedule_with_initial_delay(
        "pet_inventory",
        linda::core::JobTiming::FixedDelay(Duration::from_secs(30)),
        Duration::from_secs(15),
        move || {
            let repository = inventory_repository.clone();
            let audit_trail = audit_trail.clone();
            async move {
                let count = repository
                    .count()
                    .await
                    .map_err(|error| error.to_string())?;
                let audit = audit_trail
                    .as_ref()
                    .map(|audit_trail| format!(", audit {}", audit_trail.summary()))
                    .unwrap_or_default();
                linda::log_info!(
                    target: "petclinic_rust::jobs",
                    "pet inventory: {count} pets{audit}"
                );
                Ok(())
            }
        },
    )?;

    let demo_dataset = context.register_named_if_profile(
        DemoDataset::BEAN_NAME,
        DemoDataset::PROFILES,
        DemoDataset::new(),
        Vec::new(),
    )?;
    if let Some(dataset) = &demo_dataset {
        linda::log_info!(target: "petclinic_rust", "{}", dataset.summary());
    }
    linda::log_info!(
        target: "petclinic_rust",
        "active profiles: {}",
        context.environment().active_profiles().join(", ")
    );
    let cors_properties = context.register_configuration_properties::<CorsProperties>()?;
    context.start()?;

    let configuration_sources =
        linda::core::ConfigurationSources::new(env!("CARGO_MANIFEST_DIR")).with_profiles(["dev"]);
    if let Some(timing) = context.watch_configuration(configuration_sources.clone())? {
        linda::log_info!(
            target: "petclinic_rust",
            "configuration watch every {:?}",
            timing.period().unwrap_or_default()
        );
    }
    let event_context = context.clone();
    context.on_event::<linda::core::EnvironmentChangeEvent>(move |event| {
        if event.is_empty() {
            linda::log_info!(target: "petclinic_rust", "configuration refreshed: no changes");
            return;
        }
        for line in event.report().display_lines() {
            linda::log_info!(target: "petclinic_rust", "configuration {line}");
        }
        let environment = event_context.environment();
        if let Err(error) = linda::core::LogRegistry::global().apply_environment(&environment) {
            linda::log_warn!(
                target: "petclinic_rust",
                "logging levels were not refreshed: {error}"
            );
        }
    });

    let actuator = linda::Actuator::new()
        .with_application_context(context.clone())
        .with_management_environment(&context.environment())?
        .with_health_environment(&context.environment())?
        .with_metric_environment(&context.environment())?
        .with_configuration_sources(configuration_sources)
        .with_health_check(linda::SqliteHealthCheck::new(database))?
        .with_uptime_health_check()?
        .with_info("app.name", env!("CARGO_PKG_NAME"))?
        .with_info("app.version", env!("CARGO_PKG_VERSION"))?
        .with_active_profiles(context.environment().active_profiles().to_vec())
        .with_exchange_recording(50)
        .with_startup_recorder(startup.clone())
        .with_routes(
            PetController::linda_route_descriptions()
                .into_iter()
                .map(|route| linda::core::RouteMapping::new(route.path, route.method)),
        );

    let router_started = std::time::Instant::now();
    let pets_router = PetController::linda_register_routes(Router::new(), controller);
    let router = actuator.record_exchanges(pets_router);
    let router = router.merge(actuator.router());
    let router = actuator.instrument_router(router)?;
    let router = linda::web::trace_requests(router, (*tracer).clone());
    let router = linda::security::with_security_headers(
        router,
        linda::core::SecurityHeadersPolicy::interactive_docs().without_hsts(),
    );
    startup.record(
        linda::core::StartupStep::timed("http", router_started.elapsed())
            .with_detail("exchanges", "50")
            .with_detail("metrics", "http")
            .with_detail(
                "endpoints",
                linda::core::endpoints::ACTUATOR_ENDPOINTS.len().to_string(),
            ),
    );

    let address: SocketAddr = context
        .environment()
        .get_or("server.address", "0.0.0.0:8080")
        .parse()?;
    linda::log_info!(target: "petclinic_rust", "Petclinic listening on http://{address}");
    let cors_origins = cors_properties.origins.clone();
    let mut application = linda::WebApplication::from_router(router)
        .with_route_descriptions(PetController::linda_route_descriptions())
        .with_openapi_info(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
        .with_openapi_ui("/docs");
    if !cors_origins.is_empty() {
        let mut cors = CorsPolicy::new();
        for origin in cors_origins {
            cors = cors.allow_origin(&origin)?;
        }
        application = application.map_router(|router| router.layer(cors.layer()));
    }
    application.serve(address).await?;
    let report = context.shutdown().await;
    linda::log_info!(
        target: "petclinic_rust",
        "context closed: {} job run(s) drained, {} aborted",
        report.drained,
        report.aborted
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::reserve_next_pet_id;
    use crate::presentation::{NewPet, PetPatch};
    use linda::data::RepositoryError;
    use linda::web::StatusCode;
    use linda::{configuration, configuration_properties, linda_data_test, transactional};
    use std::sync::atomic::AtomicI64;

    #[test]
    fn domain_pet_enforces_business_invariants_independently_of_http() {
        assert!(Pet::try_new(1, "Milo".to_owned(), "cat".to_owned()).is_ok());
        let invalid = Pet::try_new(0, "   ".to_owned(), String::new()).unwrap_err();
        assert_eq!(invalid.http_status(), 422);
        assert_eq!(invalid.fields().len(), 3);
    }

    #[test]
    fn startup_database_url_redacts_embedded_credentials() {
        let raw = "postgres://vet_admin:s3cr3t@10.0.0.15:5432/petclinic?password=extra";
        let redacted = linda::core::redact_connection_url(raw);
        assert_eq!(
            redacted,
            "postgres://vet_admin:****@10.0.0.15:5432/petclinic?password=****"
        );
        assert!(!redacted.contains("s3cr3t"));
        assert!(!redacted.contains("extra"));
    }

    #[test]
    fn applies_logging_levels_from_the_environment() {
        let environment =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])
                .expect("environment");
        let registry = linda::core::LogRegistry::new();

        let applied = registry
            .apply_environment(&environment)
            .expect("valid logging levels");

        assert!(applied
            .iter()
            .any(|(target, level)| target == "ROOT" && *level == linda::core::LogLevel::Debug));
        assert_eq!(
            registry.default_level(),
            linda::core::LogLevel::Debug,
            "the dev profile turns the default level down to DEBUG"
        );
        assert!(registry.is_enabled(linda::core::LogLevel::Debug, "petclinic_rust::pets"));
        assert!(!registry.is_enabled(linda::core::LogLevel::Trace, "petclinic_rust::pets"));
        registry.set_level("petclinic_rust::pets", linda::core::LogLevel::Warn);
        assert!(!registry.is_enabled(linda::core::LogLevel::Debug, "petclinic_rust::pets"));
        assert!(registry.is_enabled(linda::core::LogLevel::Warn, "petclinic_rust::pets"));
    }

    #[test]
    fn registers_the_demo_dataset_only_under_matching_profiles() {
        assert_eq!(DemoDataset::PROFILES, &["dev", "!prod"]);
        assert_eq!(DemoDataset::BEAN_NAME, "demo_dataset");

        let development = linda::core::ApplicationContext::new(
            linda::core::EnvironmentBuilder::new()
                .profile("dev")
                .build(),
        );
        assert!(DemoDataset::matches_active_profile(
            &development.environment()
        ));
        let registered = development
            .register_named_if_profile(
                DemoDataset::BEAN_NAME,
                DemoDataset::PROFILES,
                DemoDataset::new(),
                Vec::new(),
            )
            .expect("registration");
        assert!(registered.is_some());
        assert_eq!(development.definitions().len(), 1);
        assert_eq!(
            registered.expect("registered dataset").summary(),
            "2 demo pets available"
        );

        let production = linda::core::ApplicationContext::new(
            linda::core::EnvironmentBuilder::new()
                .profile("prod")
                .build(),
        );
        assert!(!DemoDataset::matches_active_profile(
            &production.environment()
        ));
        let skipped = production
            .register_named_if_profile(
                DemoDataset::BEAN_NAME,
                DemoDataset::PROFILES,
                DemoDataset::new(),
                Vec::new(),
            )
            .expect("a skipped registration is not an error");
        assert!(skipped.is_none());
        assert!(production.definitions().is_empty());
    }

    #[linda::linda_data_test]
    async fn registers_and_runs_scheduled_jobs_with_the_context() {
        let environment =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])
                .expect("environment");
        let context = linda::core::ApplicationContext::new(environment);
        register_heartbeat(context.scheduler()).expect("register heartbeat");
        register_morning_round(context.scheduler()).expect("register morning round");
        register_local_morning(context.scheduler()).expect("register local morning round");
        context
            .scheduler()
            .schedule(
                "fast",
                linda::core::JobTiming::FixedRate(Duration::from_millis(10)),
                || async { Ok(()) },
            )
            .expect("register fast job");
        context
            .scheduler()
            .schedule_with_initial_delay(
                "pet_inventory",
                linda::core::JobTiming::FixedDelay(Duration::from_secs(30)),
                Duration::from_secs(15),
                || async { Ok(()) },
            )
            .expect("register inventory job");

        context.start().expect("start");
        linda::tokio::time::sleep(Duration::from_millis(35)).await;

        let descriptions = context.scheduler().descriptions();
        assert_eq!(descriptions.len(), 5);
        let morning = descriptions
            .iter()
            .find(|job| job.name == "morning_round")
            .expect("the calendar job is registered");
        assert_eq!(morning.timing.kind(), "cron");
        let expression = morning
            .timing
            .cron_expression()
            .expect("a cron timing carries its expression");
        assert_eq!(expression.expression(), "0 30 8 * * MON-FRI");
        assert_eq!(morning.retry.max_attempts, 3);
        assert_eq!(morning.retry.backoff, Duration::from_secs(60));
        assert_eq!(morning.retry.multiplier, 3);
        assert!(!morning.overridden);
        assert_eq!(morning.timeout, Some(Duration::from_secs(30)));
        let next = morning
            .timing
            .next_after(std::time::SystemTime::now())
            .expect("a weekday morning");
        assert!(next > std::time::SystemTime::now());
        let next_millis = linda::core::millis_of_system_time(next) / 1_000;
        let second_of_day = next_millis % 86_400;
        assert_eq!(second_of_day, 8 * 3_600 + 30 * 60, "08:30:00 UTC");
        let weekday = (next_millis / 86_400 + 4) % 7;
        assert!((1..=5).contains(&weekday), "a weekday, not the weekend");

        let local = descriptions
            .iter()
            .find(|job| job.name == "local_morning")
            .expect("the local calendar job is registered");
        assert_eq!(local.timing.kind(), "cron");
        let local_expression = local
            .timing
            .cron_expression()
            .expect("a cron timing carries its expression");
        assert_eq!(local_expression.zone().offset().as_deref(), Some("+02:00"));
        let local_next = local
            .timing
            .next_after(std::time::SystemTime::now())
            .expect("a weekday morning");
        let local_millis = linda::core::millis_of_system_time(local_next) / 1_000;
        assert_eq!(local_millis % 86_400, 6 * 3_600 + 30 * 60, "06:30:00 UTC");
        let local_weekday = (local_millis / 86_400 + 4) % 7;
        assert!((1..=5).contains(&local_weekday));
        assert_eq!(local.state, linda::core::JobState::Paused);
        assert!(!local.in_flight);
        assert!(local.history.is_empty());
        assert!(!local.overridden);

        let heartbeat = descriptions
            .iter()
            .find(|job| job.name == "heartbeat")
            .expect("heartbeat is registered");
        assert_eq!(heartbeat.timing.kind(), "fixedRate");
        assert_eq!(heartbeat.timing.period(), Some(Duration::from_secs(30)));
        assert!(heartbeat.overridden, "the rate came from configuration");
        assert_eq!(heartbeat.initial_delay, Duration::from_secs(10));
        assert_eq!(heartbeat.state, linda::core::JobState::Running);

        let inventory = descriptions
            .iter()
            .find(|job| job.name == "pet_inventory")
            .expect("the inventory job is registered");
        assert_eq!(inventory.retry.max_attempts, 3);
        assert_eq!(inventory.retry.backoff, Duration::from_secs(2));
        assert_eq!(inventory.timeout, Some(Duration::from_secs(15)));
        assert_eq!(inventory.state, linda::core::JobState::Paused);
        assert!(!inventory.in_flight);
        assert!(inventory.history.is_empty());
        assert!(inventory.overridden, "the table retuned it");

        let fast = descriptions
            .iter()
            .find(|job| job.name == "fast")
            .expect("fast job is registered");
        assert!(fast.executions >= 1, "the fast job ran");
        assert_eq!(fast.failures, 0);

        let inventory_runs = inventory.executions;
        assert_eq!(
            inventory_runs, 0,
            "a job registered parked does not cycle by itself"
        );
        context
            .scheduler()
            .run_now("pet_inventory")
            .expect("trigger the parked job");
        linda::tokio::time::sleep(Duration::from_millis(20)).await;
        let parked = context
            .scheduler()
            .description_of("pet_inventory")
            .expect("the job");
        assert_eq!(parked.state, linda::core::JobState::Paused, "still parked");
        assert_eq!(
            parked.executions,
            inventory_runs + 1,
            "the trigger ran through the counters"
        );
        assert_eq!(parked.history.len(), 1);
        assert_eq!(parked.history[0].error, None);
        assert!(!parked.in_flight);
        assert_eq!(
            context.scheduler().resume("pet_inventory").expect("resume"),
            linda::core::JobState::Running
        );
        assert!(context.scheduler().pause("ghost").is_err());

        let report = context.shutdown().await;
        assert!(report.is_clean(), "no run was aborted");
        assert!(!context.scheduler().is_running());
        assert_eq!(
            context.scheduler().descriptions()[0].state,
            linda::core::JobState::Stopped
        );
    }

    #[test]
    fn the_table_extends_the_health_probes_with_a_group_of_its_own() {
        let environment =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])
                .expect("environment");
        let settings =
            linda::core::HealthSettings::from_environment(&environment).expect("health settings");

        assert_eq!(
            settings.group_names(),
            vec!["database", "liveness", "readiness"]
        );
        assert!(settings.show_details(), "the table turns diagnostics on");
        let database = settings.group("database").expect("the database group");
        assert!(database.selects("sqlite"));
        assert!(!database.selects("uptime"), "a probe answers one question");
        let readiness = settings.group("readiness").expect("readiness");
        assert!(readiness.selects("sqlite"), "the default include stayed");
        assert!(!readiness.selects("uptime"), "and the table narrowed it");
        let liveness = settings.group("liveness").expect("liveness");
        assert!(
            !liveness.selects("sqlite"),
            "liveness never consults a dependency"
        );

        let report = linda::HealthReport {
            status: linda::HealthStatus::Down,
            components: [
                (
                    "sqlite".to_owned(),
                    linda::ComponentHealth {
                        status: linda::HealthStatus::Up,
                        details: None,
                    },
                ),
                (
                    "cache".to_owned(),
                    linda::ComponentHealth {
                        status: linda::HealthStatus::Down,
                        details: Some("listing cache is rebuilding".to_owned()),
                    },
                ),
            ]
            .into_iter()
            .collect(),
        };
        assert_eq!(report.status, linda::HealthStatus::Down);
        let narrowed = linda::group_report(database, &report);
        assert_eq!(narrowed.status, linda::HealthStatus::Up);
        assert_eq!(narrowed.components.len(), 1);
        assert!(narrowed.components.contains_key("sqlite"));
        let readiness_report = linda::group_report(readiness, &report);
        assert_eq!(readiness_report.status, linda::HealthStatus::Down);
        assert_eq!(
            readiness_report.components["cache"].details.as_deref(),
            Some("listing cache is rebuilding")
        );
    }

    #[test]
    fn audit_trail_auto_configuration_records_its_conditions_in_dev() {
        let environment =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])
                .expect("environment");
        let context = linda::core::ApplicationContext::new(environment);

        let applied = linda::autoconfigure::apply(&AuditTrailAutoConfiguration, &context)
            .expect("auto-configuration");

        assert!(applied, "every condition holds in dev");
        assert!(context
            .get_optional_named::<AuditTrail>("audit_trail")
            .is_some());

        let entries = context.conditions().entries();
        assert_eq!(entries.len(), 2, "one entry per declared condition");
        assert!(entries.iter().all(|entry| entry.matched));
        assert!(entries
            .iter()
            .all(|entry| entry.name == "petclinic.audit-trail"));
        assert_eq!(entries[0].condition, "profile any([\"dev\"])");
        assert_eq!(entries[0].message, "active profiles are [dev]");
        assert!(entries[1].condition.starts_with("missing component"));
        assert!(context.conditions().negative_matches().is_empty());
    }

    #[test]
    fn the_profile_gated_demo_dataset_appears_in_the_condition_report() {
        let development =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])
                .expect("environment");
        let context = linda::core::ApplicationContext::new(development);
        let registered = context
            .register_named_if_profile(
                DemoDataset::BEAN_NAME,
                DemoDataset::PROFILES,
                DemoDataset::new(),
                Vec::new(),
            )
            .expect("registration");
        assert!(registered.is_some());

        let entry = context.conditions().entries()[0].clone();
        assert_eq!(entry.name, "demo_dataset");
        assert!(entry.matched);
        assert_eq!(entry.condition, "profile any([\"dev\", \"!prod\"])");
        assert_eq!(entry.message, "active profiles are [dev]");

        let production = linda::core::ApplicationContext::new(
            linda::core::EnvironmentBuilder::new()
                .profile("prod")
                .build(),
        );
        assert!(production
            .register_named_if_profile(
                DemoDataset::BEAN_NAME,
                DemoDataset::PROFILES,
                DemoDataset::new(),
                Vec::new(),
            )
            .expect("registration")
            .is_none());

        let negative = production.conditions().negative_matches();
        assert_eq!(negative.len(), 1);
        assert_eq!(negative[0].name, "demo_dataset");
        assert_eq!(negative[0].message, "active profiles are [prod]");
    }

    #[test]
    fn audit_trail_counts_the_domain_events_it_subscribed_to() {
        let environment =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])
                .expect("environment");
        let context = linda::core::ApplicationContext::new(environment);
        assert!(
            linda::autoconfigure::apply(&AuditTrailAutoConfiguration, &context)
                .expect("auto-configuration")
        );
        let audit_trail = context
            .get_optional_named::<AuditTrail>("audit_trail")
            .expect("the bean is registered");

        context.start().expect("start");
        context.publish_event(PetSaved {
            pet: Pet {
                id: 1,
                name: "Milo".to_owned(),
                species: "cat".to_owned(),
            },
        });
        context.publish_event(PetDeleted { id: 1 });

        assert_eq!(audit_trail.summary(), "1 saved, 1 deleted");
        context.close();
    }

    #[test]
    fn audit_trail_auto_configuration_skips_production_and_explains_why() {
        let environment =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["prod"])
                .expect("environment");
        let context = linda::core::ApplicationContext::new(environment);

        let applied = linda::autoconfigure::apply(&AuditTrailAutoConfiguration, &context)
            .expect("auto-configuration");

        assert!(!applied, "the dev profile is required");
        assert!(context
            .get_optional_named::<AuditTrail>("audit_trail")
            .is_none());

        let negative = context.conditions().negative_matches();
        assert_eq!(negative.len(), 1);
        assert_eq!(negative[0].condition, "profile any([\"dev\"])");
        assert_eq!(negative[0].message, "active profiles are [prod]");
        assert_eq!(context.conditions().positive_matches().len(), 1);
    }

    #[test]
    fn reads_scheduling_properties_from_the_application_file() {
        let environment =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])
                .expect("environment");

        let scheduling = linda::core::SchedulingProperties::from_environment(&environment)
            .expect("scheduling properties");

        assert!(scheduling.enabled, "jobs run by default");
        assert_eq!(scheduling.drain_timeout, Duration::from_secs(2));
    }

    #[test]
    fn logs_pet_saved_events_through_the_context_bus() {
        let environment =
            linda::core::Environment::from_directory(env!("CARGO_MANIFEST_DIR"), ["dev"])
                .expect("environment");
        let context = linda::core::ApplicationContext::new(environment);
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let _subscription = {
            let seen = Arc::clone(&seen);
            context.on_event::<PetSaved>(move |event| {
                seen.lock().expect("seen lock").push(event.pet.name.clone());
            })
        };
        let _registrars = [
            register_log_application_started(&context),
            register_log_pet_saved(&context),
            register_log_pet_deleted(&context),
        ];

        context.start().expect("start");
        context.publish_event(PetDeleted { id: 7 });
        let invoked = context.publish_event(PetSaved {
            pet: Pet {
                id: 3,
                name: "Chispa".to_owned(),
                species: "rabbit".to_owned(),
            },
        });

        assert_eq!(
            invoked, 2,
            "the metric subscriber and the logger both listen"
        );
        assert_eq!(*seen.lock().expect("seen lock"), vec!["Chispa".to_owned()]);
        let descriptions = context.event_bus().published_events();
        assert_eq!(descriptions.len(), 3, "started, saved, and deleted");
        let saved = descriptions
            .iter()
            .find(|description| description.type_name.ends_with("PetSaved"))
            .expect("PetSaved is tracked");
        assert_eq!(saved.listeners, 2);
        assert_eq!(saved.publications, 1);
    }

    #[configuration_properties(prefix = "clinic")]
    struct ClinicProperties {
        name: String,
        #[property(default = "5")]
        capacity: u32,
        #[property(name = "max-age-days")]
        max_age_days: Option<u16>,
        open: bool,
        species: Vec<String>,
        #[property(default = "")]
        aliases: Vec<String>,
        contact: Option<ContactProperties>,
    }

    #[configuration_properties(prefix = "")]
    struct ContactProperties {
        email: String,
    }

    #[test]
    fn binds_nested_configuration_properties_from_an_environment() {
        let environment = linda::core::EnvironmentBuilder::new()
            .property("clinic.name", "petclinic")
            .property("clinic.open", "yes")
            .property("clinic.species", "cat, dog")
            .property("clinic.contact.email", "clinic@example.com")
            .build();

        let properties = ClinicProperties::from_environment(&environment).expect("bind clinic");

        assert_eq!(properties.name, "petclinic");
        assert_eq!(properties.capacity, 5);
        assert_eq!(properties.max_age_days, None);
        assert!(properties.open);
        assert_eq!(properties.species, vec!["cat".to_owned(), "dog".to_owned()]);
        assert!(properties.aliases.is_empty());
        assert_eq!(
            properties
                .contact
                .as_ref()
                .map(|contact| contact.email.as_str()),
            Some("clinic@example.com")
        );
    }

    #[test]
    fn reports_configuration_property_errors_with_full_keys() {
        let environment = linda::core::EnvironmentBuilder::new()
            .property("clinic.name", "petclinic")
            .property("clinic.open", "maybe")
            .property("clinic.species", "cat")
            .build();

        let error = ClinicProperties::from_environment(&environment)
            .err()
            .expect("reject a malformed boolean");

        assert_eq!(
            error.to_string(),
            "configuration property `clinic.open` must be `bool` but was `maybe`"
        );

        let empty = linda::core::EnvironmentBuilder::new()
            .property("clinic.open", "true")
            .property("clinic.species", "cat")
            .build();
        assert_eq!(
            ClinicProperties::from_environment(&empty)
                .err()
                .expect("reject a missing name")
                .to_string(),
            "missing configuration property `clinic.name`"
        );
    }

    #[test]
    fn registers_bound_properties_as_context_beans() {
        let environment = linda::core::EnvironmentBuilder::new()
            .property("clinic.name", "petclinic")
            .property("clinic.open", "true")
            .property("clinic.species", "cat")
            .build();
        let context = linda::core::ApplicationContext::new(environment);

        let registered = context
            .register_configuration_properties::<ClinicProperties>()
            .expect("register clinic properties");
        let resolved = context
            .get::<ClinicProperties>()
            .expect("resolve clinic properties");

        assert_eq!(registered.name, "petclinic");
        assert_eq!(resolved.name, "petclinic");
    }

    #[test]
    fn binds_cors_origins_from_comma_separated_values() {
        let disabled = linda::core::EnvironmentBuilder::new().build();
        assert!(CorsProperties::from_environment(&disabled)
            .expect("bind empty CORS")
            .origins
            .is_empty());

        let configured = linda::core::EnvironmentBuilder::new()
            .property(
                "cors.origins",
                "https://app.example.com, https://admin.example.com",
            )
            .build();
        assert_eq!(
            CorsProperties::from_environment(&configured)
                .expect("bind CORS origins")
                .origins,
            vec![
                "https://app.example.com".to_owned(),
                "https://admin.example.com".to_owned()
            ]
        );
    }

    struct SyncTestConfiguration;

    #[configuration]
    impl SyncTestConfiguration {
        #[bean]
        fn ready() -> bool {
            true
        }
    }

    #[derive(Default)]
    struct TestConfiguration {
        registration_count: usize,
    }

    #[configuration]
    impl TestConfiguration {
        #[bean]
        fn base_value(&self) -> String {
            String::from("configured")
        }

        #[bean(name = "derived-value", depends_on = "base_value")]
        fn derived_value(
            context: &linda::core::ApplicationContext,
        ) -> Result<String, linda::core::ContextError> {
            let base = context.get_named::<String>("base_value")?;
            Ok(format!("{}-derived", base.as_str()))
        }

        #[bean]
        async fn answer(&self) -> u32 {
            42
        }

        #[bean]
        fn registration_count(&mut self) -> usize {
            self.registration_count += 1;
            self.registration_count
        }
    }

    struct TransactionalPetService {
        repository: SqliteRepository<Pet, i64>,
    }

    impl TransactionalPetService {
        #[transactional]
        async fn save(&self, database: &SqliteDatabase, pet: Pet) -> Result<Pet, RepositoryError> {
            self.repository
                .save_in_transaction(&mut transaction, pet)
                .await
        }

        #[transactional(transaction = "tx")]
        async fn save_then_fail(
            &self,
            database: &SqliteDatabase,
            pet: Pet,
        ) -> Result<Pet, RepositoryError> {
            let saved = self.repository.save_in_transaction(&mut tx, pet).await?;
            Err(RepositoryError::Storage(format!("reject pet {}", saved.id)))
        }
    }

    fn sqlite_file_url(path: &FilePath) -> String {
        let file_url = url::Url::from_file_path(path).expect("format SQLite file URL");
        format!(
            "sqlite:{}?mode=rwc",
            file_url
                .as_str()
                .strip_prefix("file:")
                .expect("file URL scheme")
        )
    }

    async fn test_repository() -> Arc<PetRepository> {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open test SQLite database");
        let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        database
            .run_migrations(migrations)
            .await
            .expect("run Petclinic migrations");
        let sqlite_repository =
            SqliteRepository::<Pet, i64>::new(database).expect("create SQLite pet repository");
        Arc::new(PetRepository::new(sqlite_repository))
    }

    fn register_service_dependencies(context: &linda::core::ApplicationContext) {
        context
            .register(context.event_bus().clone())
            .expect("event bus registration");
        let caches = linda::core::CacheManager::new();
        let pet_cache = caches.cache::<Vec<Pet>>("pets").expect("create pets cache");
        context
            .register_named_arc("pet_cache", pet_cache, Vec::new())
            .expect("cache registration");
    }

    #[linda_data_test]
    async fn configuration_macro_registers_sync_async_named_and_dependent_beans() {
        let sync_context = linda::core::ApplicationContext::default();
        SyncTestConfiguration
            .register_beans(&sync_context)
            .expect("register synchronous bean");
        assert!(*sync_context.get::<bool>().expect("synchronous bean"));

        let mut configuration = TestConfiguration::default();
        let context = linda::core::ApplicationContext::default();

        configuration
            .register_beans(&context)
            .await
            .expect("register configured beans");

        assert_eq!(
            context
                .get_named::<String>("base_value")
                .expect("base bean")
                .as_str(),
            "configured"
        );
        assert_eq!(
            context
                .get_named::<String>("derived-value")
                .expect("derived bean")
                .as_str(),
            "configured-derived"
        );
        assert_eq!(*context.get::<u32>().expect("async bean"), 42);
        assert_eq!(*context.get::<usize>().expect("mutable factory bean"), 1);

        let start_order = context.start().expect("start application context");
        let base_position = start_order
            .iter()
            .position(|bean| bean == "base_value")
            .expect("base bean in startup order");
        let derived_position = start_order
            .iter()
            .position(|bean| bean == "derived-value")
            .expect("derived bean in startup order");
        assert!(base_position < derived_position);
    }

    #[linda_data_test]
    async fn transactional_macro_commits_success_and_rolls_back_errors() {
        let database = SqliteDatabase::connect("sqlite::memory:", 1)
            .await
            .expect("open transactional SQLite database");
        let migrations = FilePath::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        database
            .run_migrations(&migrations)
            .await
            .expect("run transactional Petclinic migrations");
        let service = TransactionalPetService {
            repository: SqliteRepository::<Pet, i64>::new(database.clone())
                .expect("create transactional repository"),
        };
        let committed_pet = Pet {
            id: 21,
            name: "Committed".to_owned(),
            species: "cat".to_owned(),
        };

        assert_eq!(
            service
                .save(&database, committed_pet.clone())
                .await
                .expect("commit pet transaction"),
            committed_pet
        );
        let rejected_pet = Pet {
            id: 22,
            name: "Rejected".to_owned(),
            species: "dog".to_owned(),
        };
        assert!(service
            .save_then_fail(&database, rejected_pet)
            .await
            .is_err());
        assert_eq!(
            service
                .repository
                .find_by_id(&22)
                .await
                .expect("query rolled-back pet"),
            None
        );
        assert_eq!(
            service
                .repository
                .find_by_id(&21)
                .await
                .expect("query committed pet"),
            Some(committed_pet)
        );

        drop(service);
        database.close().await;
    }

    #[linda_data_test]
    async fn component_macro_resolves_injected_arc_fields() {
        let context = linda::core::ApplicationContext::default();
        let repository = test_repository().await;
        context
            .register_named_arc("pet_repository", repository, Vec::new())
            .expect("repository registration");
        register_service_dependencies(&context);
        let service = PetService::from_context(&context).expect("component constructor");
        assert!(service.all().await.expect("empty repository").is_empty());
    }

    #[linda_data_test]
    async fn service_slice_accepts_a_mock_repository_behind_the_handle() {
        let mock = Arc::new(linda_starter_test::MockRepository::<Pet, i64>::new());
        let pet = Pet {
            id: 7,
            name: "Luna".to_owned(),
            species: "dog".to_owned(),
        };
        mock.seed(pet.clone());
        let repository = Arc::new(PetRepository::from_arc(Arc::clone(&mock)));
        let context = linda::core::ApplicationContext::default();
        context
            .register_named_arc("pet_repository", repository, Vec::new())
            .expect("mock repository registration");
        register_service_dependencies(&context);
        let service = PetService::from_context(&context).expect("service slice constructor");

        assert_eq!(service.all().await.expect("list mocked pets"), vec![pet]);
        assert_eq!(
            mock.call_count(linda_starter_test::RepositoryOperation::FindAll),
            1
        );
    }

    #[linda_data_test]
    async fn seeding_is_idempotent_and_resumes_after_the_highest_persisted_id() {
        let repository = test_repository().await;

        assert_eq!(seed_pets(&repository).await.expect("initial seed"), 1);
        assert_eq!(seed_pets(&repository).await.expect("repeat seed"), 1);
        assert_eq!(
            repository.find_all().await.expect("seeded pets"),
            vec![Pet {
                id: 1,
                name: "Milo".to_owned(),
                species: "cat".to_owned(),
            }]
        );

        repository
            .save(Pet {
                id: 12,
                name: "Luna".to_owned(),
                species: "dog".to_owned(),
            })
            .await
            .expect("save existing pet");
        assert_eq!(seed_pets(&repository).await.expect("resume seed"), 12);
    }

    #[linda_data_test]
    async fn pets_and_migrations_survive_reopening_a_file_database() {
        let directory = tempfile::tempdir().expect("temporary SQLite directory");
        let database_url = sqlite_file_url(&directory.path().join("petclinic.db"));
        let migrations = FilePath::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        let first_database = SqliteDatabase::connect(&database_url, 1)
            .await
            .expect("open first SQLite connection");
        first_database
            .run_migrations(&migrations)
            .await
            .expect("apply first database migration");
        let first_sqlite_repository = SqliteRepository::<Pet, i64>::new(first_database.clone())
            .expect("create first relational repository");
        let first_repository = PetRepository::new(first_sqlite_repository);

        assert_eq!(seed_pets(&first_repository).await.expect("initial seed"), 1);
        let persisted_pet = Pet {
            id: 9,
            name: "Luna".to_owned(),
            species: "dog".to_owned(),
        };
        first_repository
            .save(persisted_pet.clone())
            .await
            .expect("save file-backed pet");
        drop(first_repository);
        first_database.close().await;

        let second_database = SqliteDatabase::connect(&database_url, 1)
            .await
            .expect("reopen SQLite database");
        second_database
            .run_migrations(&migrations)
            .await
            .expect("skip already applied migration");
        let second_sqlite_repository = SqliteRepository::<Pet, i64>::new(second_database.clone())
            .expect("create reopened relational repository");
        let second_repository = PetRepository::new(second_sqlite_repository);

        assert_eq!(
            second_repository
                .find_by_id(&9)
                .await
                .expect("find persisted pet"),
            Some(persisted_pet)
        );
        assert_eq!(seed_pets(&second_repository).await.expect("resume seed"), 9);
        assert_eq!(
            second_repository
                .find_all()
                .await
                .expect("list persisted pets")
                .len(),
            2
        );
        drop(second_repository);
        second_database.close().await;
    }

    #[test]
    fn pet_id_sequence_advances_and_rejects_overflow() {
        let sequence = AtomicI64::new(7);
        assert_eq!(reserve_next_pet_id(&sequence).expect("next pet ID"), 8);
        assert_eq!(reserve_next_pet_id(&sequence).expect("next pet ID"), 9);

        let exhausted = AtomicI64::new(i64::MAX);
        assert!(matches!(
            reserve_next_pet_id(&exhausted),
            Err(linda::data::RepositoryError::Storage(_))
        ));
        assert_eq!(exhausted.load(Ordering::Acquire), i64::MAX);
    }

    #[test]
    fn controller_macro_exposes_base_path() {
        assert_eq!(PetController::LINDA_BASE_PATH, "/api/v1/pets");
    }

    #[linda::linda_web_test]
    async fn controller_macro_registers_annotated_routes() {
        let context = linda::core::ApplicationContext::default();
        let repository = test_repository().await;
        context
            .register_named_arc("pet_repository", repository, Vec::new())
            .expect("repository registration");
        register_service_dependencies(&context);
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

        let invalid_response = client
            .post_json(
                "/api/v1/pets",
                &NewPet {
                    name: "  ".to_owned(),
                    species: "cat".to_owned(),
                },
            )
            .await
            .expect("invalid create-pet request");
        assert_eq!(invalid_response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            invalid_response
                .headers()
                .get(linda::web::http::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/problem+json")
        );
        let invalid_problem: serde_json::Value =
            linda_starter_test::response_json(invalid_response)
                .await
                .expect("validation problem JSON");
        assert_eq!(invalid_problem["status"], 422);
        assert!(invalid_problem["errors"].as_array().is_some_and(|errors| {
            errors
                .iter()
                .any(|error| error["field"] == "name" && error["code"] == "required")
        }));
        let repository = context
            .get_named::<PetRepository>("pet_repository")
            .expect("resolve test repository");
        assert_eq!(
            repository.count().await.expect("count before valid insert"),
            0
        );

        let created_response = client
            .post_json(
                "/api/v1/pets",
                &NewPet {
                    name: "Milo".to_owned(),
                    species: "cat".to_owned(),
                },
            )
            .await
            .expect("create pet");
        assert_eq!(created_response.status(), StatusCode::CREATED);
        let created: Pet = linda_starter_test::response_json(created_response)
            .await
            .expect("created pet JSON");
        let pet_path = format!("/api/v1/pets/{}", created.id);

        let replaced_response = client
            .request_json(
                linda::web::http::Method::PUT,
                &pet_path,
                &NewPet {
                    name: "Milo the cat".to_owned(),
                    species: "cat".to_owned(),
                },
            )
            .await
            .expect("replace pet");
        assert_eq!(replaced_response.status(), StatusCode::OK);
        let replaced: Pet = linda_starter_test::response_json(replaced_response)
            .await
            .expect("replaced pet JSON");
        assert_eq!(replaced.name, "Milo the cat");

        let patched_response = client
            .request_json(
                linda::web::http::Method::PATCH,
                &pet_path,
                &PetPatch {
                    name: Some("Milo updated".to_owned()),
                    species: None,
                },
            )
            .await
            .expect("patch pet");
        let patched: Pet = linda_starter_test::response_json(patched_response)
            .await
            .expect("patched pet JSON");
        assert_eq!(patched.name, "Milo updated");
        assert_eq!(patched.species, "cat");

        let delete_request = linda_starter_test::build_request(
            linda::web::http::Method::DELETE,
            &pet_path,
            linda::web::body::Body::empty(),
        )
        .expect("delete request");
        let deleted = client.request(delete_request).await.expect("delete pet");
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);

        let missing = client.get(&pet_path).await.expect("get deleted pet");
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let descriptions = PetController::linda_route_descriptions();
        for method in ["put", "patch", "delete"] {
            assert!(descriptions.iter().any(|route| route.method == method));
        }
        let openapi = linda::WebApplication::from_router(Router::new())
            .with_route_descriptions(descriptions)
            .openapi_document();
        let pet_operations = &openapi["paths"]["/api/v1/pets/{id}"];
        for method in ["put", "patch", "delete"] {
            assert!(pet_operations.get(method).is_some());
        }
    }
}
