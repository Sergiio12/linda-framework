use super::dev::source_signature;
#[cfg(unix)]
use super::dev::{configure_process_group, terminate_child_tree};
use super::dev::{logged_url, parse_arguments, RunOptions};
use super::error::input_error;
use super::migration::{create_migration_file, sqlx_cli_spawn_error};
use super::project::{
    local_linda_package_path, parse_starters, scaffold_project, scaffold_project_with_metadata,
    scaffold_project_with_options, toml_string, validate_project_metadata, validate_project_name,
    validate_rust_edition, validate_server_port,
};
use linda_core::qr::{ErrorCorrection, QrRequest};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;
#[cfg(unix)]
use std::process::Command;
#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::Duration;

#[test]
fn migration_versions_are_unique_and_existing_files_are_preserved() {
    let directory = tempfile::tempdir().expect("temporary migrations directory");
    let first = create_migration_file(directory.path(), "add_users", 1_000)
        .expect("create first migration");
    let first_contents = fs::read(&first).expect("read first migration");
    let second = create_migration_file(directory.path(), "add_posts", 1_000)
        .expect("create second migration");
    let third = create_migration_file(directory.path(), "add_users", 1_000)
        .expect("create another migration with the same name");

    let migration_version = |path: &Path| {
        path.file_stem()
            .and_then(OsStr::to_str)
            .and_then(|stem| stem.split_once('_'))
            .and_then(|(version, _)| version.parse::<u128>().ok())
            .expect("numeric SQLx migration version")
    };
    assert_ne!(migration_version(&first), migration_version(&second));
    assert_ne!(migration_version(&first), migration_version(&third));
    assert_ne!(first, third);
    assert_eq!(
        fs::read(&first).expect("read original migration"),
        first_contents
    );
}

#[test]
fn parses_starters_and_deduplicates_them() {
    assert_eq!(
        parse_starters("web,data-sqlx,web").expect("starters"),
        vec![String::from("web"), String::from("data-sqlx")]
    );
    assert_eq!(
        parse_starters("actuator-sqlx").expect("SQLx actuator starter"),
        vec![String::from("actuator-sqlx")]
    );
    assert_eq!(
        parse_starters("data-postgres,actuator-postgres").expect("PostgreSQL starters"),
        vec![
            String::from("data-postgres"),
            String::from("actuator-postgres")
        ]
    );
    assert_eq!(
        parse_starters("data-mysql").expect("MySQL starter"),
        vec![String::from("data-mysql")]
    );
    assert!(parse_starters("data-postgres,data-mysql").is_err());
    assert!(parse_starters("actuator-sqlx,data-postgres").is_err());
    assert_eq!(
        parse_starters("validation").expect("validation starter"),
        vec![String::from("validation")]
    );
    assert!(parse_starters("web,unknown").is_err());
}

#[test]
fn reports_how_to_install_sqlx_cli_when_it_is_missing() {
    let error = sqlx_cli_spawn_error(io::Error::new(
        io::ErrorKind::NotFound,
        "executable was not found",
    ));

    assert!(error.to_string().contains("cargo linda migrate run"));
    assert!(error
        .to_string()
        .contains("cargo install sqlx-cli --no-default-features --features sqlite,postgres,mysql"));
}

#[test]
fn input_error_preserves_invalid_input_kind_when_boxed() {
    let error = input_error("invalid input");

    assert_eq!(error.to_string(), "invalid input");
    assert_eq!(
        error
            .downcast_ref::<io::Error>()
            .expect("input error type")
            .kind(),
        io::ErrorKind::InvalidInput
    );
}

#[test]
fn validates_project_names_without_path_traversal() {
    assert!(validate_project_name("petclinic-rust").is_ok());
    assert!(validate_project_name("../outside").is_err());
    assert!(validate_project_name("").is_err());
}

#[test]
fn hot_reload_tracks_sources_and_lockfiles_but_ignores_target() {
    let directory = tempfile::tempdir().expect("temporary project directory");
    let root = directory.path();
    fs::create_dir_all(root.join("src")).expect("source directory");
    fs::write(root.join("Cargo.toml"), "[package]\n").expect("manifest");
    fs::write(root.join("Cargo.lock"), "version = 3\n").expect("lockfile");
    fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("source");
    let initial_signature = source_signature(root).expect("initial signature");

    fs::create_dir_all(root.join("target")).expect("target directory");
    fs::write(root.join("target/ignored.rs"), "changed\n").expect("build artifact");
    assert_eq!(
        source_signature(root).expect("signature after build artifact"),
        initial_signature
    );

    fs::write(root.join("Cargo.lock"), "version = 4\n").expect("updated lockfile");
    let lock_signature = source_signature(root).expect("signature after lockfile change");
    assert_ne!(lock_signature, initial_signature);

    fs::write(
        root.join("src/main.rs"),
        "fn main() { println!(\"reload\"); }\n",
    )
    .expect("updated source");
    assert_ne!(
        source_signature(root).expect("signature after source change"),
        lock_signature
    );
}

#[cfg(unix)]
#[test]
fn terminate_child_tree_kills_processes_that_ignore_sigterm() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let ready = directory.path().join("ready");
    let mut command = Command::new("sh");
    command
        .args(["-c", "trap '' TERM; : > \"$1\"; sleep 4 & wait", "sh"])
        .arg(&ready);
    configure_process_group(&mut command);
    let mut child = command
        .spawn()
        .expect("spawn signal-ignoring process group");
    let readiness_deadline = std::time::Instant::now() + Duration::from_secs(2);
    while !ready.is_file() && std::time::Instant::now() < readiness_deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(ready.is_file(), "child process did not become ready");

    let started = std::time::Instant::now();
    terminate_child_tree(&mut child);

    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn hot_reload_detects_same_size_content_changes_without_mtime_changes() {
    let directory = tempfile::tempdir().expect("temporary project directory");
    let source = directory.path().join("main.rs");
    fs::write(&source, "fn first() {}\n").expect("initial source");
    let modified = fs::metadata(&source)
        .expect("source metadata")
        .modified()
        .expect("source modification time");
    let initial_signature = source_signature(directory.path()).expect("initial signature");

    fs::write(&source, "fn other() {}\n").expect("updated source");
    fs::OpenOptions::new()
        .write(true)
        .open(&source)
        .expect("open source for timestamp update")
        .set_times(std::fs::FileTimes::new().set_modified(modified))
        .expect("restore source modification time");
    let updated_metadata = fs::metadata(&source).expect("updated source metadata");
    assert_eq!(updated_metadata.len(), 14);
    assert_eq!(
        updated_metadata.modified().expect("modification time"),
        modified
    );

    assert_ne!(
        source_signature(directory.path()).expect("updated signature"),
        initial_signature
    );
}

#[test]
fn rejects_an_empty_project_destination_before_writing_to_the_working_directory() {
    let error = scaffold_project("unsafe", Path::new(""), &["web".to_owned()])
        .expect_err("empty project destination should be rejected");

    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn scaffolds_a_working_web_application() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("demo-app");
    let starters = ["web".to_owned(), "data-sqlx".to_owned()];
    scaffold_project("demo-app", &project_path, &starters).expect("scaffold");
    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    assert!(manifest.contains("features = [\"web\", \"data-sqlx\"]"));
    assert!(manifest.contains("[workspace]"));
    if let Some(linda_path) = local_linda_package_path() {
        let linda_path = linda_path.to_string_lossy().replace('\\', "/");
        assert!(manifest.contains(&format!("path = \"{linda_path}\"")));
    } else {
        assert!(manifest.contains(&format!("version = \"{}\"", env!("CARGO_PKG_VERSION"))));
    }
    assert!(main.contains("WebApplication::from_router"));
    assert!(main.contains("Environment::from_directory"));
    assert!(main.contains("var_os(\"LINDA_PROFILE\")"));
    let address_setting = "get_or(\"server.address\", \"0.0.0.0:8080\")";
    assert!(main.contains(address_setting));
    // Without Actuator there is no context, so the generated code binds the
    // configuration struct directly.
    assert!(main.contains("ApplicationProperties::from_environment(&environment)"));
    assert!(!main.contains("with_application_context"));
    // Profile-gated beans are registered through a context, so the context-less
    // template neither declares nor registers them.
    assert!(!main.contains("register_named_if_profile"));
    assert!(!main.contains("DevelopmentDiagnostics"));
    // Logging lives in linda-core, so even this variant configures the registry
    // and logs through it instead of using println!.
    assert!(main.contains("LogRegistry::global().apply_environment(&environment)"));
    assert!(main.contains("linda::log_info!"));
    assert!(!main.contains("println!(\"{} listening on http://"));
    assert!(main.contains(r#""{} listening on http://{address}", application.name"#));
    // Without a context there is nothing to drain, and nothing watches the
    // configuration either: the dev profile stays without an interval.
    assert!(!main.contains("context.shutdown()"));
    assert!(!main.contains("watch_configuration"));
    let application_dev =
        fs::read_to_string(project_path.join("application-dev.toml")).expect("development config");
    assert!(!application_dev.contains("configuration.refresh-interval"));
    // The `.env` template ships the names the project reads, commented out, and
    // the README says where they come from: copying it must not change anything
    // until the reader uncomments a line.
    let dotenv_example =
        fs::read_to_string(project_path.join(".env.example")).expect("`.env` example");
    assert!(dotenv_example.contains("#LINDA_PROFILE=dev"));
    assert!(dotenv_example.contains("#LINDA_SERVER_ADDRESS=0.0.0.0:8080"));
    assert!(!dotenv_example.contains("\nLINDA_"));
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");
    assert!(readme.contains(".env.example"));
    assert!(scaffold_project("demo-app", &project_path, &[]).is_err());
}

#[test]
fn generated_project_metadata_is_written_and_escaped_in_the_manifest() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("metadata-app");
    let description = "Linda's \"fast\" API\\ for teams";
    scaffold_project_with_metadata(
        "metadata-app",
        &project_path,
        &["web".to_owned()],
        "2.4.6",
        description,
    )
    .expect("scaffold project with metadata");

    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let parsed: toml::Table = toml::from_str(&manifest).expect("valid generated TOML");
    let package = parsed
        .get("package")
        .and_then(toml::Value::as_table)
        .expect("package metadata");
    assert_eq!(
        package.get("version").and_then(toml::Value::as_str),
        Some("2.4.6")
    );
    assert_eq!(
        package.get("edition").and_then(toml::Value::as_str),
        Some("2024")
    );
    assert_eq!(
        package.get("description").and_then(toml::Value::as_str),
        Some(description)
    );
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");
    assert!(readme.contains(description));
}

#[test]
fn project_metadata_validation_rejects_invalid_versions_and_multiline_descriptions() {
    assert!(validate_project_metadata("1.2", "Valid description").is_err());
    assert!(validate_project_metadata("01.2.3", "Valid description").is_err());
    assert!(validate_project_metadata("1.02.3", "Valid description").is_err());
    assert!(validate_project_metadata("1.2.3-beta", "Valid description").is_err());
    assert!(validate_project_metadata(&format!("{}.0.0", "1".repeat(31)), "").is_err());
    assert!(validate_project_metadata("1.2.3", "two lines\nnot allowed").is_err());
    assert!(validate_project_metadata("1.2.3", &"x".repeat(201)).is_err());
    assert!(validate_rust_edition("2021").is_ok());
    assert!(validate_rust_edition("2024").is_ok());
    assert!(validate_rust_edition("2030").is_err());
}

#[test]
fn validates_the_generated_http_server_port() {
    assert!(validate_server_port(0).is_err());
    assert!(validate_server_port(1).is_ok());
    assert!(validate_server_port(u16::MAX).is_ok());
}

#[test]
fn custom_server_port_is_written_to_configuration_and_generated_fallback() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("custom-port-app");
    scaffold_project_with_options(
        "custom-port-app",
        &project_path,
        &["web".to_owned()],
        "0.1.0",
        "",
        "2021",
        9091,
    )
    .expect("scaffold app with custom port");

    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let application_config =
        fs::read_to_string(project_path.join("application.toml")).expect("application config");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");
    assert!(manifest.contains("edition = \"2021\""));
    assert!(application_config.contains("address = \"0.0.0.0:9091\""));
    assert!(main.contains("get_or(\"server.address\", \"0.0.0.0:9091\")"));
    assert!(readme.contains("0.0.0.0:9091"));
    // The README rendered by the template is one continuous sentence, file sink
    // included: a broken continuation would show up as a stray space or a break.
    assert!(readme.contains(
        "Con `logging.file.name` (y `logging.file.max-size`, `max-files`) cada línea se copia además a un archivo que rota por tamaño."
    ));
    // The example follows the port the project was scaffolded with.
    let dotenv_example =
        fs::read_to_string(project_path.join(".env.example")).expect("`.env` example");
    assert!(dotenv_example.contains("#LINDA_SERVER_ADDRESS=0.0.0.0:9091"));
}

#[test]
fn scaffolds_non_web_application_with_file_environment() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("worker-app");
    scaffold_project("worker-app", &project_path, &["security".to_owned()]).expect("scaffold");

    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");

    assert!(main.contains("Environment::from_directory"));
    assert!(main.contains("ApplicationContext::new(environment)"));
    assert!(!main.contains("linda::web::Router"));
    // Without an actuator the context is created here and only here: the
    // generated main must not bind `application` twice.
    assert_eq!(main.matches("let application =").count(), 1);
    assert_eq!(main.matches("let context =").count(), 1);
    assert!(main.contains("linda::log_info!"));
    assert!(!readme.contains("El servidor HTTP usa"));
    // Without an actuator there is no context for the auto-configurations to run
    // on, so the generated project does not pretend to have one: no cache table
    // and no `apply_all`.
    assert!(!main.contains("apply_all"));
    let application_config =
        fs::read_to_string(project_path.join("application.toml")).expect("application config");
    assert!(!application_config.contains("[cache]"));
    assert!(!application_config.contains("management.endpoints.web"));
}

#[test]
fn test_starter_generates_an_in_process_http_integration_test() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("test-app");
    scaffold_project("test-app", &project_path, &["test".to_owned()]).expect("scaffold");

    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let integration_test =
        fs::read_to_string(project_path.join("tests/generated_app.rs")).expect("integration test");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");

    assert!(manifest.contains("features = [\"test\"]"));
    assert!(main.contains("WebApplication::from_router"));
    assert!(integration_test.contains("#[linda::linda_web_test]"));
    assert!(integration_test.contains("TestClient::new(application.router())"));
    assert!(integration_test.contains("assert_status(&response, StatusCode::OK)"));
    assert!(integration_test.contains("response_text(response).await?"));
}

#[test]
fn scaffolds_sqlx_actuator_health_check_without_a_separate_actuator_flag() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("sqlite-app");
    scaffold_project("sqlite-app", &project_path, &["actuator-sqlx".to_owned()]).expect("scaffold");
    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");

    assert!(manifest.contains("features = [\"actuator-sqlx\"]"));
    assert!(!manifest.contains("serde = "));
    assert!(readme.contains("LINDA_DATABASE_URL"));
    assert!(readme.contains("database.url"));
    assert!(readme.contains("sqlite::memory:"));
    assert!(readme.contains("SqliteRepository"));
    let application = fs::read_to_string(project_path.join("application.toml"))
        .expect("application configuration");
    assert!(application.contains("[database]"));
    assert!(application.contains("url = \"sqlite::memory:\""));
    let dotenv_example =
        fs::read_to_string(project_path.join(".env.example")).expect("`.env` example");
    assert!(dotenv_example.contains("#LINDA_DATABASE__URL=sqlite::memory:"));
    let database_url_setting = "environment.get_or(\"database.url\", \"sqlite::memory:\")";
    assert!(main.contains(database_url_setting));
    assert!(main.contains("SqliteDatabase::connect"));
    assert!(main.contains("run_migrations(\"migrations\")"));
    assert!(main.contains("SqliteRepository::<GeneratedRecord, i64>"));
    assert!(main.contains("SqliteHealthCheck::new(database.clone())"));
    assert!(main.contains("register_configuration_properties::<ApplicationProperties>()"));
    assert!(main.contains("with_application_context(context.clone())"));
    assert!(main.contains("#[linda::profile(\"dev\")]"));
    assert!(main.contains("DevelopmentDiagnostics::PROFILES"));
    assert!(main.contains("register_named_if_profile"));
    assert!(main.contains("router.merge(actuator.router())"));
    assert!(main.contains("with_info(\"app.name\", env!(\"CARGO_PKG_NAME\"))"));
    assert!(main.contains("with_info(\"app.version\", env!(\"CARGO_PKG_VERSION\"))"));
    // The interval in `application-dev.toml` is wired by `watch_configuration`,
    // so the watch is a job like any other and stops with the context.
    let application_dev =
        fs::read_to_string(project_path.join("application-dev.toml")).expect("development config");
    assert!(application_dev.contains("configuration.refresh-interval = \"5s\""));
    assert!(main.contains("context.watch_configuration(configuration_sources.clone())"));
    assert!(main.contains("configuration watch enabled"));
    // The generated app configures the registry from `logging.level.*` and logs
    // through it (the diagnostics bean included) instead of using println!.
    assert!(main.contains("LogRegistry::global().apply_environment(&environment)"));
    assert!(main.contains("linda::log_info!(target: \"app\""));
    assert!(main.contains("linda::log_debug!(target: \"app::diagnostics\""));
    // Escaped placeholders in the template must render as the generated
    // `log_info!` call, and the served app drains its scheduler on Ctrl-C.
    assert!(main.contains(r#""{} listening on http://{address}", application.name"#));
    assert!(main.contains("context.shutdown().await"));
    assert!(main.contains("context closed: {drained} job run(s) drained, {aborted} aborted"));
    assert!(!main.contains("println!(\"{} listening on http://"));
    let migration =
        fs::read_to_string(project_path.join("migrations/1_create_generated_records.sql"))
            .expect("generated relational schema migration");
    assert!(migration.contains("CREATE TABLE generated_records"));
    assert!(migration.contains("id INTEGER PRIMARY KEY"));
}

#[test]
fn scaffolds_plain_actuator_without_a_database() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("actuator-app");
    scaffold_project("actuator-app", &project_path, &["actuator".to_owned()])
        .expect("scaffold actuator app");

    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let _: toml::Table = toml::from_str(&manifest).expect("valid actuator manifest");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");

    assert!(manifest.contains("features = [\"actuator\"]"));
    assert!(!main.contains("Database"));
    assert!(main.contains("#[linda::configuration_properties(prefix = \"application\")]"));
    assert!(main.contains("register_configuration_properties::<ApplicationProperties>()"));
    assert!(main.contains("with_application_context(context.clone())"));
    assert!(main.contains("#[linda::profile(\"dev\")]"));
    assert!(main.contains("register_named_if_profile"));
    assert!(main.contains("linda::Actuator::new()"));
    assert!(main.contains("with_info(\"app.name\", env!(\"CARGO_PKG_NAME\"))"));
    assert!(main.contains("with_info(\"app.version\", env!(\"CARGO_PKG_VERSION\"))"));
    // The generated app records its exchanges, so `/actuator/httpexchanges` has
    // something to serve: the layer goes on before the actuator routes are merged.
    assert!(main.contains("with_exchange_recording(50)"));
    // The endpoints read `management.endpoints.web.*` on startup, so the base
    // path and the exposure lists come from `application.toml`.
    assert!(main.contains("with_management_environment(&context.environment())?"));
    // The startup timeline: the recorder is created before the configuration is
    // read, so the `environment` step measures something, and the Actuator serves
    // the same recorder the steps are written to.
    assert!(main.contains("let startup = linda::core::StartupRecorder::new(32);"));
    assert!(main.contains("startup.record_step(\"environment\", started.elapsed());"));
    assert!(main.contains(r#"startup.record_step("context", context_started.elapsed());"#));
    assert!(main.contains(".with_startup_recorder(startup.clone())"));
    // `/actuator/mappings` publishes the routes the template registers, and the
    // constant it reads them from is the same list the router builds.
    assert!(main.contains("const APPLICATION_ROUTES: &[(&str, &str)] = &[(\"/\", \"GET\")];"));
    assert!(main.contains(".with_routes("));
    // A calendar job: the template declares it with the macro and registers it
    // explicitly, so `/actuator/jobs` publishes a cron job from the first build.
    assert!(main.contains("#[linda::scheduled(cron = \"0 0 3 * * *\", name = \"nightly\")]"));
    assert!(main.contains("async fn nightly()"));
    assert!(main.contains("register_nightly(context.scheduler())?;"));
    assert!(main.contains("linda::core::RouteMapping::new(*path, *method)"));
    let created = main
        .find("let startup = linda::core::StartupRecorder::new(32);")
        .expect("the timeline recorder");
    assert!(
        created
            < main
                .find("Environment::from_directory")
                .expect("environment"),
        "the recorder must exist before the environment is loaded"
    );
    let recorded = main
        .find("record_exchanges(router)")
        .expect("recorded router");
    assert!(recorded < main.find("router.merge(actuator.router())").expect("merge"));
    // The interval in `application-dev.toml` is wired by `watch_configuration`,
    // so the watch is a job like any other and stops with the context.
    let application_dev =
        fs::read_to_string(project_path.join("application-dev.toml")).expect("development config");
    assert!(application_dev.contains("configuration.refresh-interval = \"5s\""));
    assert!(main.contains("context.watch_configuration(configuration_sources.clone())"));
    assert!(main.contains("configuration watch enabled"));
    // The generated app configures the registry from `logging.level.*` and logs
    // through it (the diagnostics bean included) instead of using println!.
    assert!(main.contains("LogRegistry::global().apply_environment(&environment)"));
    assert!(main.contains("linda::log_info!(target: \"app\""));
    assert!(main.contains("linda::log_debug!(target: \"app::diagnostics\""));
    // Escaped placeholders in the template must render as the generated
    // `log_info!` call, and the served app drains its scheduler on Ctrl-C.
    assert!(main.contains(r#""{} listening on http://{address}", application.name"#));
    assert!(main.contains("context.shutdown().await"));
    assert!(main.contains("context closed: {drained} job run(s) drained, {aborted} aborted"));
    assert!(!main.contains("println!(\"{} listening on http://"));
    assert!(main.contains("router.merge(actuator.router())"));
    // The standard auto-configurations run on the context this variant creates,
    // so `[cache]` has somewhere to land and `/actuator/conditions` explains it.
    assert!(main
        .contains("linda::autoconfigure::apply_all(&linda::autoconfigure::standard(), &context)"));
    let application_config =
        fs::read_to_string(project_path.join("application.toml")).expect("application config");
    let _: toml::Table = toml::from_str(&application_config).expect("valid application config");
    assert!(application_config.contains("[cache]"));
    assert!(application_config.contains("default-ttl = \"30s\""));
    assert!(application_config.contains("max-entries = 64"));
    // The management endpoints block ships commented out: the defaults are the
    // ones the app already runs with, and the comments say how to narrow them.
    assert!(application_config.contains("[management.endpoints.web]"));
    assert!(application_config.contains("exposure.include = \"health,info,metrics,prometheus\""));
    assert!(!application_config.contains("\n[management.endpoints.web]"));
    // The scheduling block too: `nightly` is already registered by the template,
    // and the comments say how a deployment moves it without a recompilation.
    assert!(application_config.contains("[scheduling.jobs.nightly]"));
    assert!(application_config.contains("zone = \"+02:00\""));
    assert!(application_config.contains("max-attempts = 3"));
    assert!(application_config.contains("backoff = \"1m\""));
    assert!(!application_config.contains("\n[scheduling]"));
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");
    assert!(readme.contains("/actuator/caches"));
    assert!(readme.contains("linda.cache"));
}

#[test]
fn scaffolds_data_starter_with_an_in_memory_repository_sample() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("memory-data-app");
    scaffold_project("memory-data-app", &project_path, &["data".to_owned()]).expect("scaffold");

    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");

    assert!(manifest.contains("features = [\"data\"]"));
    assert!(main.contains("InMemoryRepository::<GeneratedRecord, i64>::new()"));
    assert!(main.contains(".save(GeneratedRecord"));
    assert!(main.contains("repository.find_all().await"));
    assert!(!main.contains("SqliteDatabase"));
    assert!(readme.contains("repositorio en memoria"));
    assert!(!project_path.join("migrations").exists());
}

#[test]
fn scaffolds_data_sqlx_repository_without_actuator() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("data-app");
    scaffold_project("data-app", &project_path, &["data-sqlx".to_owned()]).expect("scaffold");
    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");

    assert!(manifest.contains("features = [\"data-sqlx\"]"));
    assert!(!manifest.contains("serde = "));
    assert!(main.contains("SqliteDatabase::connect"));
    assert!(main.contains("run_migrations(\"migrations\")"));
    assert!(main.contains("SqliteRepository::<GeneratedRecord, i64>"));
    assert!(main.contains("repository.find_all().await"));
    assert!(!main.contains("Actuator"));
    assert!(readme.contains("SqliteRepository"));
    let migration =
        fs::read_to_string(project_path.join("migrations/1_create_generated_records.sql"))
            .expect("generated relational schema migration");
    assert!(migration.contains("CREATE TABLE generated_records"));
}

#[test]
fn scaffolds_postgresql_pool_migrations_compose_and_health_check() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("postgres-app");
    scaffold_project(
        "postgres-app",
        &project_path,
        &["actuator-postgres".to_owned()],
    )
    .expect("scaffold PostgreSQL app");

    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let _: toml::Table = toml::from_str(&manifest).expect("valid PostgreSQL manifest");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    let application = fs::read_to_string(project_path.join("application.toml"))
        .expect("application configuration");
    let migration =
        fs::read_to_string(project_path.join("migrations/1_create_generated_records.sql"))
            .expect("generated PostgreSQL migration");
    let compose = fs::read_to_string(project_path.join("compose.yaml")).expect("compose file");

    assert!(manifest.contains("features = [\"actuator-postgres\"]"));
    assert!(manifest.contains("serde = { version = \"1\", features = [\"derive\"] }"));
    assert!(main.contains("PostgresDatabase::connect"));
    assert!(main.contains("PostgresJsonRepository::<GeneratedRecord, i64>"));
    assert!(main.contains("#[linda::transactional]"));
    assert!(main.contains("delete_all_by_id_in_transaction(&mut transaction"));
    assert!(main.contains("save_all_in_transaction(&mut transaction, records)"));
    assert!(main.contains("run_migrations(\"migrations\")"));
    assert!(main.contains("PostgresHealthCheck::new(database.clone())"));
    // The generated app configures the registry from `logging.level.*` and logs
    // through it (the diagnostics bean included) instead of using println!.
    assert!(main.contains("LogRegistry::global().apply_environment(&environment)"));
    assert!(main.contains("linda::log_info!(target: \"app\""));
    assert!(main.contains("linda::log_debug!(target: \"app::diagnostics\""));
    // Escaped placeholders in the template must render as the generated
    // `log_info!` call, and the served app drains its scheduler on Ctrl-C.
    assert!(main.contains(r#""{} listening on http://{address}", application.name"#));
    assert!(main.contains("context.shutdown().await"));
    assert!(main.contains("context closed: {drained} job run(s) drained, {aborted} aborted"));
    assert!(!main.contains("println!(\"{} listening on http://"));
    assert!(main.contains("#[linda::profile(\"dev\")]"));
    assert!(main.contains("register_named_if_profile"));
    assert!(main.contains("router.merge(actuator.router())"));
    assert!(main.contains("with_info(\"app.name\", env!(\"CARGO_PKG_NAME\"))"));
    assert!(application.contains("postgres://linda:linda@localhost:5432/linda"));
    assert!(migration.contains("id VARCHAR(512) COLLATE \"C\" NOT NULL PRIMARY KEY"));
    assert!(compose.contains("image: postgres:17-alpine"));
    assert!(compose.contains("pg_isready"));
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");
    assert!(readme.contains("LINDA_DATABASE_URL"));
    assert!(readme.contains("PostgresJsonRepository"));
}

#[test]
fn scaffolds_mysql_pool_migrations_compose_and_health_check() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("mysql-app");
    scaffold_project(
        "mysql-app",
        &project_path,
        &["data-mysql".to_owned(), "actuator-mysql".to_owned()],
    )
    .expect("scaffold MySQL app");

    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let _: toml::Table = toml::from_str(&manifest).expect("valid MySQL manifest");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    let application = fs::read_to_string(project_path.join("application.toml"))
        .expect("application configuration");
    let migration =
        fs::read_to_string(project_path.join("migrations/1_create_generated_records.sql"))
            .expect("generated MySQL migration");
    let compose = fs::read_to_string(project_path.join("compose.yaml")).expect("compose file");

    assert!(manifest.contains("features = [\"data-mysql\", \"actuator-mysql\"]"));
    assert!(manifest.contains("serde = { version = \"1\", features = [\"derive\"] }"));
    assert!(main.contains("MySqlDatabase::connect"));
    assert!(main.contains("MySqlJsonRepository::<GeneratedRecord, i64>"));
    assert!(main.contains("#[linda::transactional]"));
    assert!(main.contains("delete_all_by_id_in_transaction(&mut transaction"));
    assert!(main.contains("save_all_in_transaction(&mut transaction, records)"));
    assert!(main.contains("MySqlHealthCheck::new(database.clone())"));
    assert!(main.contains("#[linda::profile(\"dev\")]"));
    assert!(main.contains("register_named_if_profile"));
    assert!(main.contains("with_info(\"app.version\", env!(\"CARGO_PKG_VERSION\"))"));
    // The generated app configures the registry from `logging.level.*` and logs
    // through it (the diagnostics bean included) instead of using println!.
    assert!(main.contains("LogRegistry::global().apply_environment(&environment)"));
    assert!(main.contains("linda::log_info!(target: \"app\""));
    assert!(main.contains("linda::log_debug!(target: \"app::diagnostics\""));
    // Escaped placeholders in the template must render as the generated
    // `log_info!` call, and the served app drains its scheduler on Ctrl-C.
    assert!(main.contains(r#""{} listening on http://{address}", application.name"#));
    assert!(main.contains("context.shutdown().await"));
    assert!(main.contains("context closed: {drained} job run(s) drained, {aborted} aborted"));
    assert!(!main.contains("println!(\"{} listening on http://"));
    assert!(application.contains("mysql://linda:linda@localhost:3306/linda"));
    assert!(migration.contains("id VARBINARY(512) NOT NULL PRIMARY KEY"));
    assert!(compose.contains("image: mysql:8.4"));
    assert!(compose.contains("mysqladmin ping"));
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");
    assert!(readme.contains("LINDA_DATABASE_URL"));
    assert!(readme.contains("MySqlJsonRepository"));
}

#[test]
fn validation_starter_enables_http_and_documents_validation_apis() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let project_path = directory.path().join("validated-app");
    scaffold_project("validated-app", &project_path, &["validation".to_owned()])
        .expect("scaffold validation app");

    let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
    let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
    let readme = fs::read_to_string(project_path.join("README.md")).expect("README");

    assert!(manifest.contains("features = [\"validation\"]"));
    assert!(main.contains("WebApplication::from_router"));
    assert!(readme.contains("ValidatedJson"));
    assert!(!project_path.join("migrations").exists());
}

#[test]
fn toml_string_escapes_paths_and_control_characters_for_round_trip() {
    let value = "C:\\Linda \"workspace\"\nline\tone\r\u{0001}";
    let document = format!("path = \"{}\"", toml_string(value));
    let parsed: toml::Table = toml::from_str(&document).expect("valid TOML string");

    assert_eq!(
        parsed.get("path").and_then(toml::Value::as_str),
        Some(value)
    );
}

#[test]
fn run_arguments_split_qr_flags_from_cargo_arguments() {
    let arguments = [
        "--qr",
        "--ec",
        "H",
        "--qr-invert",
        "--no-watch",
        "--",
        "--features",
        "extra",
    ]
    .map(str::to_string);
    let options = parse_arguments(&arguments).expect("parse run arguments");

    assert_eq!(
        options,
        RunOptions {
            watch: false,
            cargo_arguments: vec![
                "--".to_string(),
                "--features".to_string(),
                "extra".to_string(),
            ],
            qr: QrRequest {
                enabled: true,
                ascii: false,
                inverted: Some(true),
                error_correction: ErrorCorrection::High,
            },
        }
    );
}

#[test]
fn run_arguments_accept_the_inline_error_correction_level() {
    let arguments = ["--qr", "--ec=quartile"].map(str::to_string);
    let options = parse_arguments(&arguments).expect("parse run arguments");

    assert!(options.qr.enabled);
    assert_eq!(options.qr.error_correction, ErrorCorrection::Quartile);
    assert_eq!(options.qr.inverted, None);
    assert!(options.cargo_arguments.is_empty());
}

#[test]
fn run_arguments_reject_a_missing_or_unknown_error_correction_level() {
    let arguments = ["--qr", "--ec", "extra"].map(str::to_string);
    let error = parse_arguments(&arguments).expect_err("unknown level");
    assert!(error
        .to_string()
        .contains("unknown error-correction level `extra`"));

    let arguments = ["--ec"].map(str::to_string);
    let error = parse_arguments(&arguments).expect_err("missing level");
    assert!(error
        .to_string()
        .contains("requires an error-correction level"));
}

#[test]
fn the_application_address_is_read_from_the_listening_line() {
    assert_eq!(
        logged_url("petclinic listening on http://127.0.0.1:8080"),
        Some("http://127.0.0.1:8080".to_string())
    );
    assert_eq!(
        logged_url("  app listening on https://localhost:8443,"),
        Some("https://localhost:8443".to_string())
    );
    assert_eq!(logged_url("listening on 127.0.0.1:8080"), None);
    assert_eq!(logged_url("nothing to see here"), None);
}

#[test]
fn clean_architecture_scaffolding_generates_four_layers_for_all_six_engines() {
    for (engine, expected_adapter, expected_health) in [
        (
            "sqlite",
            "SqliteDatabase::connect_with_config",
            "SqliteHealthCheck",
        ),
        (
            "postgres",
            "PostgresDatabase::connect_with_config",
            "PostgresHealthCheck",
        ),
        (
            "mysql",
            "MySqlDatabase::connect_with_config",
            "MySqlHealthCheck",
        ),
        (
            "mariadb",
            "MariaDbDatabase::connect_with_config",
            "MariaDbHealthCheck",
        ),
        (
            "mssql",
            "MssqlDatabase::connect_with_config",
            "MssqlHealthCheck",
        ),
        (
            "oracle",
            "OracleDatabase::connect_with_config",
            "OracleHealthCheck",
        ),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let dest = dir.path().join(format!("clean-{engine}"));
        let args = [
            format!("clean-{engine}"),
            "--architecture".to_string(),
            "clean".to_string(),
            "--db".to_string(),
            engine.to_string(),
            "--starters".to_string(),
            "web,actuator,validation".to_string(),
            "--with-env".to_string(),
            "--dbeaver".to_string(),
            "--agents".to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ];
        super::project::create_project_command(&args).expect("scaffold clean project");

        for layer in ["domain", "application", "infrastructure", "presentation"] {
            assert!(
                dest.join("src").join(layer).join("mod.rs").is_file(),
                "missing layer `{layer}` for `{engine}`"
            );
        }
        let domain_rs = std::fs::read_to_string(dest.join("src/domain/mod.rs")).unwrap();
        assert!(domain_rs.contains("pub type ItemRepository = RepositoryHandle<Item, i64>;"));
        let app_rs = std::fs::read_to_string(dest.join("src/application/mod.rs")).unwrap();
        assert!(app_rs.contains("pub struct ItemUseCases"));
        let infra_rs = std::fs::read_to_string(dest.join("src/infrastructure/mod.rs")).unwrap();
        assert!(infra_rs.contains(expected_adapter), "{engine}: {infra_rs}");
        let main_rs = std::fs::read_to_string(dest.join("src/main.rs")).unwrap();
        assert!(main_rs.contains(expected_health), "{engine}: {main_rs}");
        assert!(dest.join(".env").is_file(), "active .env for {engine}");
        assert!(dest.join(".dbeaver/data-sources.json").is_file());
        assert!(dest.join(".agents/mcp.json").is_file());
    }
}

#[test]
fn init_command_initializes_existing_directory_and_rejects_existing_manifest() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("existing-folder");
    std::fs::create_dir_all(&target).expect("create target");

    let args = [
        "--name".to_string(),
        "billing-api".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--db-url".to_string(),
        "Server=localhost,1433;Database=billing;Integrated Security=true;TrustServerCertificate=true".to_string(),
        "--port".to_string(),
        "9095".to_string(),
        "--path".to_string(),
        target.to_string_lossy().into_owned(),
    ];
    super::clean_scaffold::init_project_command(&args).expect("init clean project");
    let dotenv = std::fs::read_to_string(target.join(".env")).unwrap();
    assert!(dotenv.contains("Integrated Security=true"), "{dotenv}");
    assert!(dotenv.contains("0.0.0.0:9095"), "{dotenv}");
    let dbeaver = std::fs::read_to_string(target.join(".dbeaver/data-sources.json")).unwrap();
    assert!(dbeaver.contains("mssql_jdbc_ms"), "{dbeaver}");

    // Second `init` in the same folder refuses to clobber `Cargo.toml`.
    let err = super::clean_scaffold::init_project_command(&args).expect_err("refuse overwrite");
    assert!(err.to_string().contains("Cargo.toml"), "{err}");
}

#[test]
fn doctor_and_migrate_status_verify_clean_project_and_crlf_checksums() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("doctor-demo");
    let args = [
        "doctor-demo".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--agents".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ];
    super::project::create_project_command(&args).expect("scaffold oracle clean project");

    // Add a second migration with Windows CRLF line endings and verify CRLF == LF checksum.
    std::fs::write(
        dest.join("migrations/2_seed_catalog.sql"),
        "INSERT INTO \"catalog_items\" (\"id\", \"payload\") VALUES ('1', '{}');\r\n",
    )
    .unwrap();
    let statuses = super::migration::collect_migration_statuses(&dest.join("migrations"))
        .expect("migration statuses");
    assert_eq!(statuses.len(), 2);
    assert_eq!(statuses[0].0, 1);
    assert_eq!(statuses[1].0, 2);

    let lf_dir = tempfile::tempdir().expect("lf tempdir");
    std::fs::write(
        lf_dir.path().join("2_seed_catalog.sql"),
        "INSERT INTO \"catalog_items\" (\"id\", \"payload\") VALUES ('1', '{}');\n",
    )
    .unwrap();
    let lf_statuses = super::migration::collect_migration_statuses(lf_dir.path()).unwrap();
    assert_eq!(
        statuses[1].1, lf_statuses[0].1,
        "CRLF and LF checksums must match"
    );

    let report = super::doctor::inspect_workspace(&dest);
    let json = report.render_json();
    let text = report.render_text();
    assert!(json.contains("\"id\": \"architecture\""), "{json}");
    assert!(text.contains("Linda Doctor"), "{text}");

    let items = super::doctor::inspect_project_files(&dest);
    assert!(items
        .iter()
        .any(|i| i.id == "architecture" && i.summary.contains("Clean Architecture")));
    assert!(items.iter().any(|i| i.id == "dbeaver"));
    assert!(items.iter().any(|i| i.id == "agents"));
    assert!(items
        .iter()
        .all(|i| i.level != super::doctor::CheckLevel::Fail));

    // Duplicate migration version triggers doctor FAIL.
    std::fs::write(dest.join("migrations/2_conflicting.sql"), "SELECT 1;\n").unwrap();
    let broken = super::doctor::inspect_project_files(&dest);
    assert!(broken
        .iter()
        .any(|i| i.id == "migrations" && i.level == super::doctor::CheckLevel::Fail));
}

#[test]
fn generate_slice_scaffolds_domain_use_case_controller_and_sql_migration() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("slice-demo");
    let new_args = [
        "slice-demo".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--starters".to_string(),
        "web,validation".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ];
    super::project::create_project_command(&new_args).expect("scaffold base clean project");

    let gen_args = [
        "slice".to_string(),
        "CustomerInvoice".to_string(),
        "--fields".to_string(),
        "customer_name:String,total_cents:i64,paid:bool".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ];
    super::codegen::generate_command(&gen_args).expect("generate CustomerInvoice slice");

    assert!(dest.join("src/domain/customer_invoice.rs").is_file());
    assert!(dest
        .join("src/application/customer_invoice_use_cases.rs")
        .is_file());
    assert!(dest
        .join("src/presentation/customer_invoice_controller.rs")
        .is_file());
    assert!(dest
        .join("migrations/2_create_customer_invoices.sql")
        .is_file());

    let domain_mod = std::fs::read_to_string(dest.join("src/domain/mod.rs")).unwrap();
    assert!(domain_mod.contains("pub mod customer_invoice;"));
    let ctrl_src =
        std::fs::read_to_string(dest.join("src/presentation/customer_invoice_controller.rs"))
            .unwrap();
    assert!(ctrl_src.contains("#[rest_controller(\"/api/v1/customer_invoices\")]"));
    assert!(ctrl_src.contains("ValidatedJson<CreateCustomerInvoiceRequest>"));

    // Refuses overwrite without `--force`.
    assert!(super::codegen::generate_command(&gen_args).is_err());
}

#[test]
fn scaffold_supports_git_crates_io_and_explicit_path_dependency_sources() {
    let dir = tempfile::tempdir().expect("tempdir");

    // 1. Clean Architecture project consuming Linda via GitHub + branch
    let git_dest = dir.path().join("external-git-app");
    let git_args = [
        "external-git-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--source".to_string(),
        "git".to_string(),
        "--git-branch".to_string(),
        "main".to_string(),
        "--path".to_string(),
        git_dest.to_string_lossy().into_owned(),
    ];
    super::project::create_project_command(&git_args).expect("scaffold git-backed project");
    let git_toml = std::fs::read_to_string(git_dest.join("Cargo.toml")).unwrap();
    assert!(
        git_toml.contains(
            "linda = { git = \"https://github.com/Sergiio12/linda-framework.git\", branch = \"main\""
        ),
        "{git_toml}"
    );

    // 2. Minimal project consuming Linda from crates.io
    let reg_dest = dir.path().join("external-crates-app");
    let reg_args = [
        "external-crates-app".to_string(),
        "--source".to_string(),
        "crates-io".to_string(),
        "--path".to_string(),
        reg_dest.to_string_lossy().into_owned(),
    ];
    super::project::create_project_command(&reg_args).expect("scaffold crates-io project");
    let reg_toml = std::fs::read_to_string(reg_dest.join("Cargo.toml")).unwrap();
    assert!(reg_toml.contains("linda = { version = \""), "{reg_toml}");

    // 3. Reject conflicting `--git-branch` + `--git-tag`
    let bad_args = [
        "bad-app".to_string(),
        "--source".to_string(),
        "git".to_string(),
        "--git-branch".to_string(),
        "main".to_string(),
        "--git-tag".to_string(),
        "v0.1.0".to_string(),
    ];
    assert!(super::project::create_project_command(&bad_args).is_err());
}

#[test]
fn audit_command_passes_clean_scaffold_and_flags_boundary_and_migration_issues() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("audited-app");
    let new_args = [
        "audited-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ];
    super::project::create_project_command(&new_args).expect("scaffold clean project");

    let clean_report = super::audit::audit_project(&dest).expect("audit clean project");
    assert_eq!(clean_report.error_count(), 0, "{clean_report:?}");
    assert_eq!(clean_report.warning_count(), 0, "{clean_report:?}");
    assert!(clean_report.passed(true));
    assert!(clean_report.render_text().contains("PASS"));
    super::audit::audit_command(&[
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
        "--strict".to_string(),
    ])
    .expect("audit_command CLI succeeds on clean scaffold");

    // Inject a Clean Architecture violation in `src/domain/leak.rs` + destructive migration
    std::fs::write(
        dest.join("src/domain/leak.rs"),
        "use axum::Router;\npub struct Bad;\n",
    )
    .unwrap();
    std::fs::write(
        dest.join("migrations/2_drop_items.sql"),
        "DROP TABLE items;\n",
    )
    .unwrap();

    let bad_report = super::audit::audit_project(&dest).expect("audit broken project");
    assert_eq!(bad_report.error_count(), 1, "{bad_report:?}");
    assert_eq!(bad_report.warning_count(), 1, "{bad_report:?}");
    assert!(!bad_report.passed(false));
    let json = bad_report.render_json();
    assert!(json.contains("\"rule\":\"clean-arch-boundary\""), "{json}");
    assert!(
        json.contains("\"rule\":\"destructive-sql-migration\""),
        "{json}"
    );
}

#[test]
fn generate_sdk_and_infra_produce_polyglot_clients_compose_and_windows10_ps1() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("polyglot-app");
    let new_args = [
        "polyglot-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ];
    super::project::create_project_command(&new_args).expect("scaffold clean mssql app");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "all".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate polyglot SDKs");

    let ts = std::fs::read_to_string(dest.join("sdk/linda-client.ts")).unwrap();
    let cs = std::fs::read_to_string(dest.join("sdk/LindaApiClient.cs")).unwrap();
    let py = std::fs::read_to_string(dest.join("sdk/linda_client.py")).unwrap();
    assert!(
        ts.contains("/api/v1/items") && ts.contains("traceparent"),
        "{ts}"
    );
    assert!(
        cs.contains("namespace Linda.Sdk") && cs.contains("LindaProblemException"),
        "{cs}"
    );
    assert!(
        py.contains("class LindaApiClient:") && py.contains("traceparent"),
        "{py}"
    );

    super::codegen::generate_command(&[
        "infra".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate docker-compose + windows10-service.ps1");

    let compose = std::fs::read_to_string(dest.join("docker-compose.yml")).unwrap();
    let ps1 = std::fs::read_to_string(dest.join("scripts/windows10-service.ps1")).unwrap();
    assert!(
        compose.contains("mcr.microsoft.com/mssql/server:2022-latest"),
        "{compose}"
    );
    assert!(compose.contains("jaegertracing/all-in-one"), "{compose}");
    assert!(
        ps1.contains("Register-ScheduledTask") && ps1.contains("New-NetFirewallRule"),
        "{ps1}"
    );
}

#[test]
fn generate_openapi_and_dbeaver_export_valid_oas31_and_password_safe_workspace() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("oas-app");
    super::project::create_project_command(&[
        "oas-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean oracle app");

    super::codegen::generate_command(&[
        "openapi".to_string(),
        "--server".to_string(),
        "https://api.example.internal".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate openapi.json");

    let oas = std::fs::read_to_string(dest.join("openapi.json")).unwrap();
    assert!(oas.contains("\"openapi\": \"3.1.0\""), "{oas}");
    assert!(
        oas.contains("https://spec.openapis.org/oas/3.1/dialect/base"),
        "{oas}"
    );
    assert!(oas.contains("\"/api/v1/items/{id}\""), "{oas}");
    assert!(oas.contains("\"ProblemDetails\""), "{oas}");

    // Overwrite `.dbeaver/data-sources.json` cleanly when `--force` is passed
    super::codegen::generate_command(&[
        "dbeaver".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
        "--force".to_string(),
    ])
    .expect("regenerate dbeaver for mssql");

    let dbeaver = std::fs::read_to_string(dest.join(".dbeaver/data-sources.json")).unwrap();
    assert!(
        dbeaver.contains("\"driver\": \"mssql_jdbc_ms\""),
        "{dbeaver}"
    );
    assert!(dbeaver.contains("\"save-password\": false"), "{dbeaver}");
}

#[test]
fn migrate_templates_and_verify_linter_validate_six_dialects_and_reject_corrupt_sql() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("mig-app");
    std::fs::create_dir_all(&dest).unwrap();

    for (idx, (engine, tmpl, expected_fragment)) in [
        (
            "mssql",
            "outbox",
            "IF OBJECT_ID(N'dbo.linda_outbox_messages'",
        ),
        ("oracle", "idempotency", "VARCHAR2(128 CHAR)"),
        ("postgres", "audit", "JSONB NOT NULL"),
    ]
    .iter()
    .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("step_{idx}_{tmpl}"),
            "--template".to_string(),
            (*tmpl).to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("migrate add template");

        let all_sql: String = std::fs::read_dir(dest.join("migrations"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| std::fs::read_to_string(e.path()).unwrap())
            .collect();
        assert!(all_sql.contains(expected_fragment), "{all_sql}");
    }

    let verified =
        super::migration::verify_migrations_dir(&dest.join("migrations")).expect("verify valid");
    assert_eq!(verified, 3);

    // Inject an unclosed single-quoted literal -> verify must fail
    let broken_path = dest.join("migrations/999999999999999999999_broken_quote.sql");
    std::fs::write(&broken_path, "INSERT INTO t VALUES ('unterminated;\n").unwrap();
    let err = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect_err("unterminated quote must fail");
    assert!(err.to_string().contains("unclosed single-quoted"), "{err}");

    // Inject Git conflict marker -> verify must fail
    std::fs::write(
        &broken_path,
        "<<<<<<< HEAD\nSELECT 1;\n=======\nSELECT 2;\n>>>>>>> main\n",
    )
    .unwrap();
    let conflict_err = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect_err("merge conflict marker must fail");
    assert!(
        conflict_err.to_string().contains("conflict"),
        "{conflict_err}"
    );
}

#[test]
fn generate_ci_and_event_store_migration_produce_windows10_matrix_and_valid_ddl() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("ci-app");
    super::project::create_project_command(&[
        "ci-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean mssql app");

    super::codegen::generate_command(&[
        "ci".to_string(),
        "--provider".to_string(),
        "all".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate all CI pipelines");

    let gh = std::fs::read_to_string(dest.join(".github/workflows/ci.yml")).unwrap();
    let ado = std::fs::read_to_string(dest.join("azure-pipelines.yml")).unwrap();
    let gl = std::fs::read_to_string(dest.join(".gitlab-ci.yml")).unwrap();
    assert!(
        gh.contains("windows-latest") && gh.contains("cargo clippy"),
        "{gh}"
    );
    assert!(
        ado.contains("Windows_MSVC") && ado.contains("windows-latest"),
        "{ado}"
    );
    assert!(gl.contains("stages:") && gl.contains("cargo test"), "{gl}");

    super::migration::migrate_command(&[
        "add".to_string(),
        "init_event_sourcing".to_string(),
        "--template".to_string(),
        "event-store".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add event-store migration");

    let count = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including event-store");
    assert_eq!(count, 2);
}

#[test]
fn generate_java_and_powershell_sdks_and_job_queue_migration_across_engines() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("polyglot-app");
    super::project::create_project_command(&[
        "polyglot-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres app");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "all".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate all 5 polyglot SDKs");

    let java = std::fs::read_to_string(dest.join("sdk/LindaApiClient.java")).unwrap();
    let psm1 = std::fs::read_to_string(dest.join("sdk/LindaApiClient.psm1")).unwrap();
    assert!(
        java.contains("package dev.linda.sdk;")
            && java.contains("HttpClient")
            && java.contains("idempotency-key"),
        "{java}"
    );
    assert!(
        psm1.is_ascii(),
        "Windows 10 PowerShell 5.1 module must be pure ASCII"
    );
    assert!(
        psm1.contains("SecurityProtocolType]::Tls12")
            && psm1.contains("Invoke-LindaApi")
            && psm1.contains("Export-ModuleMember"),
        "{psm1}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "background_jobs".to_string(),
        "--template".to_string(),
        "job-queue".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add job-queue migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including job-queue");
    assert_eq!(verified, 2);
}

#[test]
fn generate_ffi_php_sdk_and_audit_chain_migration_emit_c_zig_csharp_and_php_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("ffi-app");
    super::project::create_project_command(&[
        "ffi-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean oracle app");

    super::codegen::generate_command(&[
        "ffi".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate C/Zig/C# FFI bridge");

    let rs_ffi = std::fs::read_to_string(dest.join("ffi/linda_ffi_bridge.rs")).unwrap();
    let c_hdr = std::fs::read_to_string(dest.join("ffi/linda_bridge.h")).unwrap();
    let zig = std::fs::read_to_string(dest.join("ffi/linda_bridge.zig")).unwrap();
    let cs_ffi = std::fs::read_to_string(dest.join("ffi/LindaNativeBridge.cs")).unwrap();
    assert!(
        rs_ffi.contains("catch_unwind") && rs_ffi.contains("linda_free_string"),
        "{rs_ffi}"
    );
    assert!(
        c_hdr.contains("__declspec(dllexport)") && c_hdr.contains("linda_invoke_json"),
        "{c_hdr}"
    );
    assert!(
        zig.contains("defer linda_free_string") && zig.contains("callconv(.C)"),
        "{zig}"
    );
    assert!(
        cs_ffi.contains("DllImport") && cs_ffi.contains("Marshal.PtrToStringUTF8"),
        "{cs_ffi}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "php".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate PHP 8.2+ SDK");
    let php = std::fs::read_to_string(dest.join("sdk/LindaApiClient.php")).unwrap();
    assert!(
        php.contains("declare(strict_types=1);")
            && php.contains("namespace Linda\\Sdk;")
            && php.contains("traceparent"),
        "{php}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "tamper_evident_audit".to_string(),
        "--template".to_string(),
        "audit-chain".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add audit-chain migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including audit-chain");
    assert_eq!(verified, 2);
}

#[test]
fn generate_grpc_cpp_winhttp_sdk_and_blob_store_migration_produce_valid_contracts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("telemetry-hub");
    super::project::create_project_command(&[
        "telemetry-hub".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres app");

    super::codegen::generate_command(&[
        "slice".to_string(),
        "SensorReading".to_string(),
        "--fields".to_string(),
        "device_id:String,value_celsius:f64,alert:bool".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate SensorReading slice");

    super::codegen::generate_command(&[
        "grpc".to_string(),
        "--package".to_string(),
        "telemetry.v1".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate proto3 + C++20 DTOs");

    let proto = std::fs::read_to_string(dest.join("proto/telemetry_hub.proto")).unwrap();
    let dto_hpp = std::fs::read_to_string(dest.join("proto/telemetry_hub_dto.hpp")).unwrap();
    assert!(
        proto.contains("syntax = \"proto3\";")
            && proto.contains("package telemetry.v1;")
            && proto.contains("message SensorReading"),
        "{proto}"
    );
    assert!(
        dto_hpp.contains("namespace linda::rpc::telemetry_hub")
            && dto_hpp.contains("struct SensorReadingDto"),
        "{dto_hpp}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "cpp".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate C++20 WinHTTP SDK");
    let cpp_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.hpp")).unwrap();
    assert!(
        cpp_sdk.contains("#include <winhttp.h>")
            && cpp_sdk.contains("namespace linda::sdk")
            && cpp_sdk.contains("traceparent"),
        "{cpp_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "content_addressed_blobs".to_string(),
        "--template".to_string(),
        "blob-store".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add blob-store migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including blob-store");
    assert_eq!(verified, 3);
}

#[test]
fn generate_loadtest_go_sdk_and_soft_delete_history_migration_emit_ascii_valid_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("realtime-ledger");
    super::project::create_project_command(&[
        "realtime-ledger".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "mysql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean mysql app");

    super::codegen::generate_command(&[
        "loadtest".to_string(),
        "--vus".to_string(),
        "12".to_string(),
        "--duration".to_string(),
        "45s".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate loadtest suite");

    let k6 = std::fs::read_to_string(dest.join("loadtest/k6_smoke_and_slo.js")).unwrap();
    let ps1 = std::fs::read_to_string(dest.join("loadtest/Invoke-LindaLoadTest.ps1")).unwrap();
    assert!(
        k6.contains("vus: 12")
            && k6.contains("duration: '45s'")
            && k6.contains("http_req_failed: ['rate<0.001']"),
        "{k6}"
    );
    assert!(
        ps1.is_ascii() && ps1.contains("CreateRunspacePool"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "go".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Go SDK");
    let go_sdk = std::fs::read_to_string(dest.join("sdk/linda_client.go")).unwrap();
    assert!(
        go_sdk.contains("package lindasdk")
            && go_sdk.contains("NewRequestWithContext")
            && go_sdk.contains("traceparent"),
        "{go_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "temporal_audit_snapshots".to_string(),
        "--template".to_string(),
        "soft-delete-history".to_string(),
        "--db".to_string(),
        "mysql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add soft-delete-history migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including soft-delete-history");
    assert_eq!(verified, 2);
}

#[test]
fn generate_k8s_zig_sdk_and_mfa_totp_migration_emit_zero_trust_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("identity-guard");
    super::project::create_project_command(&[
        "identity-guard".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean mssql app");

    super::codegen::generate_command(&[
        "k8s".to_string(),
        "--namespace".to_string(),
        "security-prod".to_string(),
        "--replicas".to_string(),
        "3".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate k8s manifests");

    let deploy = std::fs::read_to_string(dest.join("k8s/deployment.yaml")).unwrap();
    let netpol = std::fs::read_to_string(dest.join("k8s/networkpolicy.yaml")).unwrap();
    assert!(
        deploy.contains("name: identity-guard")
            && deploy.contains("namespace: security-prod")
            && deploy.contains("runAsNonRoot: true")
            && deploy.contains("/actuator/health/readiness"),
        "{deploy}"
    );
    assert!(netpol.contains("kind: NetworkPolicy"), "{netpol}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "zig".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Zig SDK");
    let zig_sdk = std::fs::read_to_string(dest.join("sdk/linda_client.zig")).unwrap();
    assert!(
        zig_sdk.contains("pub const LindaApiClient = struct")
            && zig_sdk.contains("std.http.Client")
            && zig_sdk.contains("newTraceparent"),
        "{zig_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "mfa_credentials".to_string(),
        "--template".to_string(),
        "mfa-totp".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add mfa-totp migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including mfa-totp");
    assert_eq!(verified, 2);
}

#[test]
fn generate_observability_rust_sdk_and_tenant_quotas_migration_emit_sre_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("quota-gateway");
    super::project::create_project_command(&[
        "quota-gateway".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean oracle app");

    super::codegen::generate_command(&[
        "observability".to_string(),
        "--slo-bps".to_string(),
        "9995".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate observability stack");

    let alerts = std::fs::read_to_string(dest.join("observability/alert_rules.yml")).unwrap();
    let grafana =
        std::fs::read_to_string(dest.join("observability/grafana_dashboard.json")).unwrap();
    assert!(
        alerts.contains("LindaSloCriticalFastBurn") && alerts.contains("14.4 *"),
        "{alerts}"
    );
    assert!(
        grafana.contains("\"uid\": \"linda-quota-gateway-sre\""),
        "{grafana}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "rust".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Rust SDK");
    let rust_sdk = std::fs::read_to_string(dest.join("sdk/linda_client.rs")).unwrap();
    assert!(
        rust_sdk.contains("pub struct LindaApiClient")
            && rust_sdk.contains("pub struct LindaProblemError")
            && rust_sdk.contains("new_traceparent"),
        "{rust_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "tenant_quotas".to_string(),
        "--template".to_string(),
        "tenant-quotas".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add tenant-quotas migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including tenant-quotas");
    assert_eq!(verified, 2);
}

#[test]
fn generate_sbom_c11_sdk_and_gdpr_privacy_migration_emit_compliance_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("compliance-svc");
    super::project::create_project_command(&[
        "compliance-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "sbom".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate CycloneDX 1.5 + SLSA v1.0 provenance");

    let cdx = std::fs::read_to_string(dest.join("sbom/bom.cdx.json")).unwrap();
    let slsa = std::fs::read_to_string(dest.join("sbom/slsa-provenance.json")).unwrap();
    assert!(
        cdx.contains("\"bomFormat\": \"CycloneDX\"")
            && cdx.contains("\"specVersion\": \"1.5\"")
            && cdx.contains("pkg:cargo/compliance-svc@0.1.0"),
        "{cdx}"
    );
    assert!(
        slsa.contains("https://in-toto.io/Statement/v1")
            && slsa.contains("https://slsa.dev/provenance/v1"),
        "{slsa}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "c".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate ISO C11 SDK");
    let c_sdk = std::fs::read_to_string(dest.join("sdk/linda_client.c")).unwrap();
    assert!(
        c_sdk.contains("typedef struct linda_client_s")
            && c_sdk.contains("#include <winsock2.h>")
            && c_sdk.contains("linda_http_request"),
        "{c_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "gdpr_privacy".to_string(),
        "--template".to_string(),
        "gdpr-privacy".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add gdpr-privacy migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including gdpr-privacy");
    assert_eq!(verified, 2);
}

#[test]
fn generate_winget_js_esm_sdk_and_distributed_leases_migration_emit_win10_and_web_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("fleet-api");
    super::project::create_project_command(&[
        "fleet-api".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "winget".to_string(),
        "--publisher".to_string(),
        "AcmeCorp".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate WinGet v1.6 manifests + Win10 PowerShell packager");

    let inst_yaml =
        std::fs::read_to_string(dest.join("packaging/winget/AcmeCorp.FleetApi.installer.yaml"))
            .unwrap();
    let ps1 =
        std::fs::read_to_string(dest.join("packaging/windows10/Build-LindaInstaller.ps1")).unwrap();
    assert!(
        inst_yaml.contains("MinimumOSVersion: 10.0.19041.0")
            && inst_yaml.contains("ManifestVersion: 1.6.0"),
        "{inst_yaml}"
    );
    assert!(
        ps1.is_ascii() && ps1.contains("Get-FileHash") && ps1.contains("Compress-Archive"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "javascript".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate JavaScript ES2022 SDK");
    let js_sdk = std::fs::read_to_string(dest.join("sdk/linda-client.mjs")).unwrap();
    assert!(
        js_sdk.contains("export class LindaApiClient")
            && js_sdk.contains("AbortSignal.timeout")
            && js_sdk.contains("newTraceparent"),
        "{js_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "distributed_leases".to_string(),
        "--template".to_string(),
        "distributed-leases".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add distributed-leases migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including distributed-leases");
    assert_eq!(verified, 2);
}

#[test]
fn generate_graphql_posix_shell_sdk_and_financial_ledger_migration_emit_enterprise_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("treasury-api");
    super::project::create_project_command(&[
        "treasury-api".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres app");

    super::codegen::generate_command(&[
        "graphql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate GraphQL SDL + Clean Architecture resolver stubs");

    let sdl = std::fs::read_to_string(dest.join("graphql/schema.graphql")).unwrap();
    let stubs = std::fs::read_to_string(dest.join("graphql/resolvers_stub.rs")).unwrap();
    assert!(
        sdl.contains("type Item {") && sdl.contains("type ItemConnection {"),
        "{sdl}"
    );
    assert!(
        stubs.contains("pub trait ItemGraphqlPort: Send + Sync"),
        "{stubs}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "shell".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate POSIX Shell SDK");
    let sh_sdk = std::fs::read_to_string(dest.join("sdk/linda-client.sh")).unwrap();
    assert!(
        sh_sdk.starts_with("#!/bin/sh\n")
            && sh_sdk.contains("linda_new_traceparent")
            && sh_sdk.contains("linda_request"),
        "{sh_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "financial_ledger".to_string(),
        "--template".to_string(),
        "financial-ledger".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add financial-ledger migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including financial-ledger");
    assert_eq!(verified, 2);
}

#[test]
fn generate_asyncapi_kotlin_sdk_and_webauthn_passkeys_migration_emit_enterprise_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("identity-hub");
    super::project::create_project_command(&[
        "identity-hub".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "mariadb".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean mariadb app");

    super::codegen::generate_command(&[
        "asyncapi".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate AsyncAPI 3.0.0 spec + Clean Architecture event ports");

    let spec = std::fs::read_to_string(dest.join("asyncapi/asyncapi.json")).unwrap();
    let stubs = std::fs::read_to_string(dest.join("asyncapi/event_handlers_stub.rs")).unwrap();
    assert!(
        spec.contains("\"asyncapi\": \"3.0.0\"")
            && spec.contains("dev.linda.identity.hub.item.created.v1"),
        "{spec}"
    );
    assert!(
        stubs.contains("pub trait ItemEventStreamPort: Send + Sync"),
        "{stubs}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "kotlin".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Kotlin JVM SDK");
    let kt_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.kt")).unwrap();
    assert!(
        kt_sdk.contains("class LindaApiClient(")
            && kt_sdk.contains("class LindaProblemException")
            && kt_sdk.contains("fun newTraceparent(): String"),
        "{kt_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "webauthn_passkeys".to_string(),
        "--template".to_string(),
        "webauthn-passkeys".to_string(),
        "--db".to_string(),
        "mariadb".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add webauthn-passkeys migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including webauthn-passkeys");
    assert_eq!(verified, 2);
}

#[test]
fn generate_terraform_swift_sdk_and_shard_topology_migration_emit_scalable_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("planet-gateway");
    super::project::create_project_command(&[
        "planet-gateway".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres app");

    super::codegen::generate_command(&[
        "terraform".to_string(),
        "--provider".to_string(),
        "gcp".to_string(),
        "--shards".to_string(),
        "8".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Terraform scale-out bundle");

    let tf_main = std::fs::read_to_string(dest.join("infra/terraform/main.tf")).unwrap();
    assert!(
        tf_main.contains("LINDA_CLUSTER_SHARDING_SHARDS")
            && tf_main.contains("/actuator/health/readiness"),
        "{tf_main}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "swift".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Swift 6 async/await SDK");
    let swift_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.swift")).unwrap();
    assert!(
        swift_sdk.contains("public struct LindaApiClient: Sendable")
            && swift_sdk.contains("x-linda-hlc")
            && swift_sdk.contains("x-linda-priority"),
        "{swift_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "shard_topology".to_string(),
        "--template".to_string(),
        "shard-topology".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add shard-topology migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including shard-topology");
    assert_eq!(verified, 2);
}

#[test]
fn generate_helm_dart_sdk_and_timeseries_rollup_migration_emit_planet_scale_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("edge-metrics-hub");
    super::project::create_project_command(&[
        "edge-metrics-hub".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres app");

    super::codegen::generate_command(&[
        "helm".to_string(),
        "--min-replicas".to_string(),
        "4".to_string(),
        "--max-replicas".to_string(),
        "48".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Helm v3 scale-out chart");

    let chart_yaml =
        std::fs::read_to_string(dest.join("charts/edge-metrics-hub/Chart.yaml")).unwrap();
    let values_yaml =
        std::fs::read_to_string(dest.join("charts/edge-metrics-hub/values.yaml")).unwrap();
    let hpa_yaml =
        std::fs::read_to_string(dest.join("charts/edge-metrics-hub/templates/hpa.yaml")).unwrap();
    let pdb_yaml =
        std::fs::read_to_string(dest.join("charts/edge-metrics-hub/templates/pdb.yaml")).unwrap();
    assert!(
        chart_yaml.contains("apiVersion: v2") && chart_yaml.contains("name: edge-metrics-hub"),
        "{chart_yaml}"
    );
    assert!(
        values_yaml.contains("minReplicas: 4") && values_yaml.contains("maxReplicas: 48"),
        "{values_yaml}"
    );
    assert!(hpa_yaml.contains("HorizontalPodAutoscaler"), "{hpa_yaml}");
    assert!(pdb_yaml.contains("PodDisruptionBudget"), "{pdb_yaml}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "dart".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Dart 3 / Flutter SDK");
    let dart_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.dart")).unwrap();
    assert!(
        dart_sdk.contains("class LindaApiClient")
            && dart_sdk.contains("class LindaProblemException implements Exception")
            && dart_sdk.contains("newTraceparent()"),
        "{dart_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "timeseries_rollup".to_string(),
        "--template".to_string(),
        "timeseries-rollup".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add timeseries-rollup migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including timeseries-rollup");
    assert_eq!(verified, 2);
}

#[test]
fn generate_keda_ruby_sdk_and_stream_offsets_migration_emit_event_driven_scale_artifacts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("stream-router");
    super::project::create_project_command(&[
        "stream-router".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "keda".to_string(),
        "--min-replicas".to_string(),
        "3".to_string(),
        "--max-replicas".to_string(),
        "64".to_string(),
        "--lag-threshold".to_string(),
        "250".to_string(),
        "--topic".to_string(),
        "orders.events".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate KEDA v2.15+ autoscaler + EnvoyFilter");

    let scaled = std::fs::read_to_string(dest.join("k8s/keda/scaledobject.yaml")).unwrap();
    let trigger_auth =
        std::fs::read_to_string(dest.join("k8s/keda/triggerauthentication.yaml")).unwrap();
    let envoy = std::fs::read_to_string(dest.join("k8s/keda/envoy-ratelimit-filter.yaml")).unwrap();
    assert!(
        scaled.contains("apiVersion: keda.sh/v1alpha1")
            && scaled.contains("kind: ScaledObject")
            && scaled.contains("minReplicaCount: 3")
            && scaled.contains("maxReplicaCount: 64")
            && scaled.contains("orders.events"),
        "{scaled}"
    );
    assert!(
        trigger_auth.contains("kind: TriggerAuthentication"),
        "{trigger_auth}"
    );
    assert!(
        envoy.contains("kind: EnvoyFilter") && envoy.contains("local_ratelimit"),
        "{envoy}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "ruby".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Ruby 3.3+ SDK");
    let rb_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.rb")).unwrap();
    assert!(
        rb_sdk.contains("# frozen_string_literal: true")
            && rb_sdk.contains("class LindaApiClient")
            && rb_sdk.contains("class LindaProblemError < StandardError")
            && rb_sdk.contains("new_traceparent"),
        "{rb_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "stream_offsets".to_string(),
        "--template".to_string(),
        "stream-offsets".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add stream-offsets migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including stream-offsets");
    assert_eq!(verified, 2);
}

#[test]
fn generate_canary_rollout_elixir_sdk_and_xa_two_phase_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("rollout-app");
    super::project::create_project_command(&[
        "rollout-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "rollout".to_string(),
        "--namespace".to_string(),
        "prod-eu".to_string(),
        "--replicas".to_string(),
        "6".to_string(),
        "--max-p99-ms".to_string(),
        "120".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Argo Rollouts + Gateway API canary manifests");

    let rollout = std::fs::read_to_string(dest.join("deploy/rollout/rollout.yaml")).unwrap();
    assert!(
        rollout.contains("kind: Rollout") && rollout.contains("setWeight: 10"),
        "{rollout}"
    );
    let analysis =
        std::fs::read_to_string(dest.join("deploy/rollout/analysis-template.yaml")).unwrap();
    assert!(analysis.contains("kind: AnalysisTemplate"), "{analysis}");
    let route =
        std::fs::read_to_string(dest.join("deploy/rollout/gateway-httproute.yaml")).unwrap();
    assert!(route.contains("kind: HTTPRoute"), "{route}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "elixir".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Elixir 1.17+ OTP SDK");
    let ex_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.ex")).unwrap();
    assert!(
        ex_sdk.contains("defmodule LindaApiClient")
            && ex_sdk.contains(":httpc.request")
            && ex_sdk.contains("new_traceparent"),
        "{ex_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "xa_two_phase".to_string(),
        "--template".to_string(),
        "xa-2pc".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add xa-2pc migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including xa-2pc");
    assert_eq!(verified, 2);
}

#[test]
fn generate_service_mesh_scala3_sdk_and_online_backfill_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("mesh-app");
    super::project::create_project_command(&[
        "mesh-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "mesh".to_string(),
        "--namespace".to_string(),
        "prod-eu".to_string(),
        "--primary-region".to_string(),
        "eu-south-2".to_string(),
        "--failover-region".to_string(),
        "eu-central-1".to_string(),
        "--per-try-timeout-ms".to_string(),
        "250".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Istio multi-region service mesh manifests");

    let pa = std::fs::read_to_string(dest.join("deploy/mesh/peer-authentication.yaml")).unwrap();
    assert!(pa.contains("mode: STRICT"), "{pa}");
    let dr = std::fs::read_to_string(dest.join("deploy/mesh/destination-rule.yaml")).unwrap();
    assert!(dr.contains("localityLbSetting"), "{dr}");
    let vs = std::fs::read_to_string(dest.join("deploy/mesh/virtual-service.yaml")).unwrap();
    assert!(vs.contains("perTryTimeout: 250ms"), "{vs}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "scala".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Scala 3.4+ JVM SDK");
    let scala_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.scala")).unwrap();
    assert!(
        scala_sdk.contains("final class LindaApiClient")
            && scala_sdk.contains("final case class LindaProblemException")
            && scala_sdk.contains("newTraceparent"),
        "{scala_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "online_backfill".to_string(),
        "--template".to_string(),
        "online-backfill".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add online-backfill migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including online-backfill");
    assert_eq!(verified, 2);
}

#[test]
fn generate_cilium_ebpf_lua_sdk_and_projection_watermarks_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("ebpf-app");
    super::project::create_project_command(&[
        "ebpf-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "cilium".to_string(),
        "--namespace".to_string(),
        "prod-cni".to_string(),
        "--egress-fqdn".to_string(),
        "postgres.eu.linda.internal".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Cilium eBPF L7 + Tetragon manifests");

    let l7 = std::fs::read_to_string(dest.join("deploy/cilium/cilium-l7-policy.yaml")).unwrap();
    assert!(l7.contains("apiVersion: cilium.io/v2"), "{l7}");
    let dns = std::fs::read_to_string(dest.join("deploy/cilium/cilium-egress-dns.yaml")).unwrap();
    assert!(dns.contains("postgres.eu.linda.internal"), "{dns}");
    let tetra =
        std::fs::read_to_string(dest.join("deploy/cilium/tetragon-tracing-policy.yaml")).unwrap();
    assert!(tetra.contains("sys_execve"), "{tetra}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "lua".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Lua 5.4 / LuaJIT / OpenResty SDK");
    let lua_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.lua")).unwrap();
    assert!(
        lua_sdk.contains("local LindaApiClient = {}")
            && lua_sdk.contains("new_traceparent")
            && lua_sdk.contains("x-linda-traffic-class"),
        "{lua_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "projection_watermarks".to_string(),
        "--template".to_string(),
        "projection-watermarks".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add projection-watermarks migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including projection-watermarks");
    assert_eq!(verified, 2);
}

#[test]
fn generate_pitr_backup_r_sdk_and_partition_lifecycle_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("pitr-app");
    super::project::create_project_command(&[
        "pitr-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "backup".to_string(),
        "--bucket".to_string(),
        "s3://linda-archive-eu/pitr".to_string(),
        "--retention-days".to_string(),
        "30".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate PITR Litestream + WAL-G + PowerShell runbook");

    let ls = std::fs::read_to_string(dest.join("deploy/backup/litestream.yml")).unwrap();
    assert!(ls.contains("s3://linda-archive-eu/pitr"), "{ls}");
    let cj = std::fs::read_to_string(dest.join("deploy/backup/walg-pitr-cronjob.yaml")).unwrap();
    assert!(cj.contains("wal-g backup-push"), "{cj}");
    let ps1 = std::fs::read_to_string(dest.join("deploy/backup/Restore-LindaPitr.ps1")).unwrap();
    assert!(ps1.is_ascii() && ps1.contains("Get-FileHash"), "{ps1}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "r".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate R 4.3+ Data Science SDK");
    let r_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.R")).unwrap();
    assert!(
        r_sdk.contains("linda_new_client <- function")
            && r_sdk.contains("linda_new_traceparent")
            && r_sdk.contains("x-linda-deadline-ms"),
        "{r_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "partition_lifecycle".to_string(),
        "--template".to_string(),
        "partition-lifecycle".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add partition-lifecycle migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including partition-lifecycle");
    assert_eq!(verified, 2);
}

#[test]
fn generate_chaos_gameday_julia_sdk_and_columnar_tiers_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("chaos-app");
    super::project::create_project_command(&[
        "chaos-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "chaos".to_string(),
        "--namespace".to_string(),
        "prod-eu".to_string(),
        "--latency-ms".to_string(),
        "95".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Chaos Mesh + SLO abort probe + Windows 10 GameDay script");

    let wf =
        std::fs::read_to_string(dest.join("deploy/chaos/chaos-mesh-network-pod.yaml")).unwrap();
    assert!(wf.contains("95ms"), "{wf}");
    let probe = std::fs::read_to_string(dest.join("deploy/chaos/slo-abort-probe.yaml")).unwrap();
    assert!(probe.contains("/actuator/health/readiness"), "{probe}");
    let ps1 = std::fs::read_to_string(dest.join("deploy/chaos/Invoke-LindaGameDay.ps1")).unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("SteadyStateHealthy"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "julia".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Julia 1.10+ Scientific Computing SDK");
    let jl_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.jl")).unwrap();
    assert!(
        jl_sdk.contains("module LindaApiClient")
            && jl_sdk.contains("new_traceparent")
            && jl_sdk.contains("x-linda-deadline-ms"),
        "{jl_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "columnar_tiers".to_string(),
        "--template".to_string(),
        "columnar-tiers".to_string(),
        "--db".to_string(),
        "mssql".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add columnar-tiers migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including columnar-tiers");
    assert_eq!(verified, 2);
}

#[test]
fn generates_wasm_plugin_ocaml5_sdk_and_rebac_tuples_migration_across_all_six_engines() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("rebac-wasm-svc");

    super::project::create_project_command(&[
        "rebac-wasm-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "wasm-plugin".to_string(),
        "--name".to_string(),
        "zanzibar-edge".to_string(),
        "--max-fuel".to_string(),
        "400000".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate WASI 0.2 WIT + Proxy-Wasm + Windows 10 PowerShell script");
    assert!(dest.join("plugins/wasm/wit/linda-plugin.wit").is_file());
    assert!(dest.join("plugins/wasm/proxy_wasm_filter.rs").is_file());
    assert!(dest
        .join("plugins/wasm/Build-LindaWasmPlugin.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "ocaml".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate OCaml 5.2+ SDK");
    let ml_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.ml")).unwrap();
    assert!(
        ml_sdk.contains("module LindaApiClient")
            && ml_sdk.contains("new_traceparent")
            && ml_sdk.contains("x-linda-zookie"),
        "{ml_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "rebac_tuples".to_string(),
        "--template".to_string(),
        "rebac-tuples".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add rebac-tuples migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including rebac-tuples");
    assert_eq!(verified, 2);
}

#[test]
fn generates_otel_collector_pipeline_fsharp_sdk_and_erasure_shards_migration() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("ec-otel-svc");

    super::project::create_project_command(&[
        "ec-otel-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean oracle project");

    super::codegen::generate_command(&[
        "otel-collector".to_string(),
        "--name".to_string(),
        "ec-otel-svc".to_string(),
        "--slow-ms".to_string(),
        "180".to_string(),
        "--sample-pct".to_string(),
        "15".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate OpenTelemetry Collector tail-sampling pipeline");
    assert!(dest
        .join("deploy/otel-collector/otel-collector-config.yaml")
        .is_file());
    assert!(dest
        .join("deploy/otel-collector/otelcol-daemonset.yaml")
        .is_file());
    assert!(dest
        .join("deploy/otel-collector/Install-LindaOtelCollector.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "fsharp".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate F# 8.0 / .NET SDK");
    let fs_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.fs")).unwrap();
    assert!(
        fs_sdk.contains("namespace Linda.Client")
            && fs_sdk.contains("newTraceparent")
            && fs_sdk.contains("x-linda-ssi-snapshot"),
        "{fs_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "erasure_shards".to_string(),
        "--template".to_string(),
        "erasure-shards".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add erasure-shards migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including erasure-shards");
    assert_eq!(verified, 2);
}

#[test]
fn generates_k8s_gateway_api_kong_clojure_sdk_and_dedup_chunks_migration() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("dedup-gw-svc");

    super::project::create_project_command(&[
        "dedup-gw-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "gateway".to_string(),
        "--name".to_string(),
        "dedup-gw-svc".to_string(),
        "--hostname".to_string(),
        "edge.linda.internal".to_string(),
        "--rate-limit-rps".to_string(),
        "750".to_string(),
        "--canary-weight".to_string(),
        "15".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate K8s Gateway API + Kong + Win10 PS1");
    assert!(dest
        .join("deploy/gateway/k8s-gateway-httproute.yaml")
        .is_file());
    assert!(dest.join("deploy/gateway/kong.yml").is_file());
    assert!(dest
        .join("deploy/gateway/Test-LindaApiGatewayRoutes.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "clojure".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Clojure 1.12 SDK");
    let clj_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.clj")).unwrap();
    assert!(
        clj_sdk.contains("(ns linda.api-client")
            && clj_sdk.contains("new-traceparent")
            && clj_sdk.contains("x-linda-calvin-epoch"),
        "{clj_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "dedup_chunks".to_string(),
        "--template".to_string(),
        "dedup-chunks".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add dedup-chunks migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including dedup-chunks");
    assert_eq!(verified, 2);
}

#[test]
fn generates_gitops_argocd_flux_haskell_sdk_and_bandit_arms_migration() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dest = temp.path().join("gitops-bandit-svc");

    super::project::create_project_command(&[
        "gitops-bandit-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "gitops".to_string(),
        "--name".to_string(),
        "gitops-bandit-svc".to_string(),
        "--repo-url".to_string(),
        "https://github.com/linda-org/gitops-bandit-svc.git".to_string(),
        "--branch".to_string(),
        "main".to_string(),
        "--sync-interval".to_string(),
        "1m".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Argo CD + Flux CD v2 + Win10 PS1");
    assert!(dest
        .join("deploy/gitops/argocd-applicationset.yaml")
        .is_file());
    assert!(dest.join("deploy/gitops/flux-kustomization.yaml").is_file());
    assert!(dest
        .join("deploy/gitops/Test-LindaGitOpsSync.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "haskell".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Haskell GHC 9.8 SDK");
    let hs_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.hs")).unwrap();
    assert!(
        hs_sdk.contains("module LindaApiClient")
            && hs_sdk.contains("newTraceparent")
            && hs_sdk.contains("x-linda-bandit-arm"),
        "{hs_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "bandit_arms".to_string(),
        "--template".to_string(),
        "bandit-arms".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add bandit-arms migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including bandit-arms");
    assert_eq!(verified, 2);
}

#[test]
fn generates_runtime_sec_bundle_perl5_sdk_and_kms_envelopes_migration_across_all_six_engines() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("autonomic-kms-svc");

    super::project::create_project_command(&[
        "autonomic-kms-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "runtime-sec".to_string(),
        "--name".to_string(),
        "autonomic-kms-svc".to_string(),
        "--port".to_string(),
        "8443".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Falco + Seccomp-BPF + Win10 ASR bundle");
    assert!(dest
        .join("deploy/runtime-sec/falco-linda-rules.yaml")
        .is_file());
    assert!(dest
        .join("deploy/runtime-sec/seccomp-linda-profile.json")
        .is_file());
    assert!(dest
        .join("deploy/runtime-sec/Enable-LindaWin10AsrGuard.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "perl".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Perl 5.38 SDK");
    let pm_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.pm")).unwrap();
    assert!(
        pm_sdk.contains("package LindaApiClient;")
            && pm_sdk.contains("new_traceparent")
            && pm_sdk.contains("x-linda-kek-version"),
        "{pm_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "kms_envelopes".to_string(),
        "--template".to_string(),
        "kms-envelopes".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add kms-envelopes migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including kms-envelopes");
    assert_eq!(verified, 2);
}

#[test]
fn generates_policy_as_code_bundle_erlang_otp27_sdk_and_threshold_shares_migration_across_all_six_engines(
) {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("quorum-vault-svc");

    super::project::create_project_command(&[
        "quorum-vault-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "policy-as-code".to_string(),
        "--name".to_string(),
        "quorum-vault-svc".to_string(),
        "--registry".to_string(),
        "ghcr.io/linda-enterprise".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Kyverno + OPA Gatekeeper + Win10 AppLocker bundle");
    assert!(dest
        .join("deploy/policy/kyverno-cluster-policy.yaml")
        .is_file());
    assert!(dest
        .join("deploy/policy/opa-gatekeeper-template.yaml")
        .is_file());
    assert!(dest
        .join("deploy/policy/Test-LindaWin10AppLockerPolicy.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "erlang".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Erlang/OTP 27 SDK");
    let erl_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.erl")).unwrap();
    assert!(
        erl_sdk.contains("-module(linda_api_client).")
            && erl_sdk.contains("new_traceparent/0")
            && erl_sdk.contains("x-linda-revocation-jti"),
        "{erl_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "threshold_shares".to_string(),
        "--template".to_string(),
        "threshold-shares".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add threshold-shares migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including threshold-shares");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("threshold-shares")
                .expect("threshold-shares template"),
            backend,
        );
        assert!(sql.contains("linda_threshold_shares"), "{backend:?}: {sql}");
        assert!(sql.contains("commitment_sha256_hex"), "{backend:?}: {sql}");
    }
}

#[test]
fn generates_spiffe_spire_bundle_racket_sdk_and_epaxos_instances_migration_across_all_six_engines()
{
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("epaxos-spire-svc");

    super::project::create_project_command(&[
        "epaxos-spire-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "zero-trust-id".to_string(),
        "--name".to_string(),
        "epaxos-spire-svc".to_string(),
        "--trust-domain".to_string(),
        "prod.linda.internal".to_string(),
        "--namespace".to_string(),
        "consensus-mesh".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate CNCF SPIFFE/SPIRE + Win10 Named Pipe bundle");
    assert!(dest
        .join("deploy/spire/spire-server-cluster.yaml")
        .is_file());
    assert!(dest
        .join("deploy/spire/spire-agent-daemonset.yaml")
        .is_file());
    assert!(dest
        .join("deploy/spire/Install-LindaWin10SpireAgent.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "racket".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Racket 8.14 SDK");
    let rkt_sdk = std::fs::read_to_string(dest.join("sdk/linda-api-client.rkt")).unwrap();
    assert!(
        rkt_sdk.contains("#lang racket/base")
            && rkt_sdk.contains("linda-new-traceparent")
            && rkt_sdk.contains("x-linda-epaxos-slot"),
        "{rkt_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "epaxos_instances".to_string(),
        "--template".to_string(),
        "epaxos-instances".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add epaxos-instances migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including epaxos-instances");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("epaxos-instances")
                .expect("epaxos-instances template"),
            backend,
        );
        assert!(sql.contains("linda_epaxos_instances"), "{backend:?}: {sql}");
        assert!(sql.contains("committed_seq"), "{backend:?}: {sql}");
    }
}

#[test]
fn generates_dataplane_envoy_xdp_win10_rss_nim_sdk_and_distributed_snapshots_migration() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("dataplane-nim-app");
    super::project::create_project_command(&[
        "dataplane-nim-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "dataplane".to_string(),
        "--name".to_string(),
        "dataplane-nim-app".to_string(),
        "--port".to_string(),
        "8443".to_string(),
        "--maglev-table-size".to_string(),
        "65537".to_string(),
        "--rss-queues".to_string(),
        "8".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Envoy Maglev + XDP eBPF + Win10 RSS/QoS dataplane bundle");
    assert!(dest
        .join("deploy/dataplane/envoy-maglev-lds-cds.yaml")
        .is_file());
    assert!(dest
        .join("deploy/dataplane/xdp-maglev-bypass.bpf.c")
        .is_file());
    assert!(dest
        .join("deploy/dataplane/Enable-LindaWin10NetAdapterRssQos.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "nim".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Nim 2.0 asyncclient SDK");
    let nim_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.nim")).unwrap();
    assert!(
        nim_sdk.contains("std/[asyncdispatch, httpclient")
            && nim_sdk.contains("newTraceparent")
            && nim_sdk.contains("x-linda-maglev-backend"),
        "{nim_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "distributed_snapshots".to_string(),
        "--template".to_string(),
        "distributed-snapshots".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add distributed-snapshots migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including distributed-snapshots");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("distributed-snapshots")
                .expect("distributed-snapshots template"),
            backend,
        );
        assert!(
            sql.contains("linda_distributed_snapshots"),
            "{backend:?}: {sql}"
        );
        assert!(sql.contains("cut_digest_sha256_hex"), "{backend:?}: {sql}");
    }
}

#[test]
fn generates_karpenter_vpa_win10_powerplan_crystal_sdk_and_craq_versions_migration() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("craq-crystal-app");
    super::project::create_project_command(&[
        "craq-crystal-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "node-autoscaler".to_string(),
        "--name".to_string(),
        "craq-crystal-app".to_string(),
        "--namespace".to_string(),
        "production".to_string(),
        "--max-cpu-cores".to_string(),
        "64".to_string(),
        "--max-memory-gi".to_string(),
        "256".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Karpenter v1 + VPA + Win10 High-Perf Power Plan bundle");
    assert!(dest
        .join("deploy/autoscaling/karpenter-nodepool.yaml")
        .is_file());
    assert!(dest
        .join("deploy/autoscaling/vpa-rightsizing.yaml")
        .is_file());
    assert!(dest
        .join("deploy/autoscaling/Set-LindaWin10HighPerfPowerPlan.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "crystal".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Crystal 1.13+ HTTP::Client SDK");
    let cr_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.cr")).unwrap();
    assert!(
        cr_sdk.contains("require \"http/client\"")
            && cr_sdk.contains("def self.new_traceparent")
            && cr_sdk.contains("x-linda-craq-role"),
        "{cr_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "craq_versions".to_string(),
        "--template".to_string(),
        "craq-versions".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add craq-versions migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including craq-versions");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("craq-versions")
                .expect("craq-versions template"),
            backend,
        );
        assert!(sql.contains("linda_craq_versions"), "{backend:?}: {sql}");
        assert!(sql.contains("payload_sha256_hex"), "{backend:?}: {sql}");
    }
}

#[test]
fn generates_dragonfly_oci_p2p_win10_delivery_opt_dlang_sdk_and_corfu_migration() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("corfu-dlang-app");
    super::project::create_project_command(&[
        "corfu-dlang-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "oci-distribution".to_string(),
        "--name".to_string(),
        "corfu-dlang-app".to_string(),
        "--namespace".to_string(),
        "production".to_string(),
        "--seed-replicas".to_string(),
        "3".to_string(),
        "--cache-size-gi".to_string(),
        "32".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Dragonfly v2 P2P + Nydus/eStargz + Win10 Delivery Optimization bundle");
    assert!(dest
        .join("deploy/oci-p2p/dragonfly-dfdaemon.yaml")
        .is_file());
    assert!(dest
        .join("deploy/oci-p2p/nydus-stargz-snapshotter.toml")
        .is_file());
    assert!(dest
        .join("deploy/oci-p2p/Enable-LindaWin10DeliveryOptimizationCache.ps1")
        .is_file());

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "dlang".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Dlang 2.109+ Phobos SDK");
    let d_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.d")).unwrap();
    assert!(
        d_sdk.contains("module linda.sdk.client;")
            && d_sdk.contains("newTraceparent")
            && d_sdk.contains("x-linda-corfu-log-offset"),
        "{d_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "corfu_shared_log".to_string(),
        "--template".to_string(),
        "corfu-shared-log".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add corfu-shared-log migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including corfu-shared-log");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("corfu-shared-log")
                .expect("corfu-shared-log template"),
            backend,
        );
        assert!(sql.contains("linda_corfu_shared_log"), "{backend:?}: {sql}");
        assert!(sql.contains("slot_state"), "{backend:?}: {sql}");
    }
}

#[test]
fn generates_cell_shuffle_sharding_architecture_and_win10_job_silo_isolation_bundle() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("cell-arch-app");
    super::project::create_project_command(&[
        "cell-arch-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "cell-architecture".to_string(),
        "--name".to_string(),
        "cell-arch-app".to_string(),
        "--namespace".to_string(),
        "production".to_string(),
        "--cells".to_string(),
        "8".to_string(),
        "--shuffle-k".to_string(),
        "2".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate cell architecture + shuffle sharding + Win10 Job Silo bundle");
    let gateway_yaml =
        std::fs::read_to_string(dest.join("deploy/cells/cell-gateway-routing.yaml")).unwrap();
    let evac_toml =
        std::fs::read_to_string(dest.join("deploy/cells/cell-failover-evacuation.toml")).unwrap();
    let ps1 =
        std::fs::read_to_string(dest.join("deploy/cells/Test-LindaWin10CellIsolationJob.ps1"))
            .unwrap();
    assert!(
        gateway_yaml.contains("HTTPRoute") && gateway_yaml.contains("cell-arch-app"),
        "{gateway_yaml}"
    );
    assert!(
        evac_toml.contains("virtual_cohorts = 28") && evac_toml.contains("zonal_autoshift"),
        "{evac_toml}"
    );
    assert!(
        ps1.contains("JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP") && ps1.is_ascii(),
        "{ps1}"
    );

    assert!(super::codegen::generate_command(&[
        "cell-architecture".to_string(),
        "--cells".to_string(),
        "4".to_string(),
        "--shuffle-k".to_string(),
        "6".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
        "--force".to_string(),
    ])
    .is_err());
}

#[test]
fn generates_vlang_sdk_and_faster_cpr_checkpoints_six_engine_migration() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("faster-vlang-app");
    super::project::create_project_command(&[
        "faster-vlang-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "vlang".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate V 0.4+ net.http SDK");
    let v_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.v")).unwrap();
    assert!(
        v_sdk.contains("module lindasdk")
            && v_sdk.contains("import net.http")
            && v_sdk.contains("x-linda-faster-epoch")
            && v_sdk.contains("new_traceparent"),
        "{v_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "faster_checkpoints".to_string(),
        "--template".to_string(),
        "faster-checkpoints".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add faster-checkpoints migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including faster-checkpoints");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("faster-checkpoints")
                .expect("faster-checkpoints template"),
            backend,
        );
        assert!(
            sql.contains("linda_faster_checkpoints"),
            "{backend:?}: {sql}"
        );
        assert!(sql.contains("readonly_address"), "{backend:?}: {sql}");
        assert!(sql.contains("cpr_phase"), "{backend:?}: {sql}");
    }
}

#[test]
fn generates_spring_migrator_modulith_contract_and_win10_jvm_rss_benchmark_bundle() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("spring-migrator-app");
    super::project::create_project_command(&[
        "spring-migrator-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "spring-migrator".to_string(),
        "--name".to_string(),
        "spring-migrator-app".to_string(),
        "--bounded-contexts".to_string(),
        "orders,billing,settlement".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Spring-to-Linda migration & Modulith bundle");

    let mapping_toml = std::fs::read_to_string(
        dest.join("deploy/spring-migrator/spring-to-linda-equivalence.toml"),
    )
    .expect("mapping toml");
    assert!(mapping_toml.contains("TypedAroundChain"));
    assert!(mapping_toml.contains("ChunkBatchEngine"));
    assert!(mapping_toml.contains("SafePredicateAst"));
    assert!(mapping_toml.contains("PhasedParallelStartupPlanner"));

    let modulith_yaml =
        std::fs::read_to_string(dest.join("deploy/spring-migrator/modulith-bounded-contexts.yaml"))
            .expect("modulith yaml");
    assert!(modulith_yaml.contains("orders"));
    assert!(modulith_yaml.contains("settlement"));
    assert!(modulith_yaml.contains("forbid_cycles: true"));

    let win10_ps1 = std::fs::read_to_string(
        dest.join("deploy/spring-migrator/Measure-LindaVsSpringWin10Footprint.ps1"),
    )
    .expect("win10 footprint ps1");
    assert!(win10_ps1.is_ascii());
    assert!(win10_ps1.contains("WorkingSet64"));
    assert!(win10_ps1.contains("PrefetchVirtualMemory"));
}

#[test]
fn generates_groovy4_compile_static_sdk_and_batch_step_checkpoints_six_engine_migration() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("groovy-batch-app");
    super::project::create_project_command(&[
        "groovy-batch-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "groovy".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Apache Groovy 4 @CompileStatic SDK");
    let groovy_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.groovy")).unwrap();
    assert!(
        groovy_sdk.contains("@CompileStatic")
            && groovy_sdk.contains("java.net.http.HttpClient")
            && groovy_sdk.contains("x-linda-aop-advice-hops")
            && groovy_sdk.contains("newTraceparent"),
        "{groovy_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "batch_checkpoints".to_string(),
        "--template".to_string(),
        "batch-checkpoints".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add batch-checkpoints migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including batch-checkpoints");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("batch-checkpoints")
                .expect("batch-checkpoints template"),
            backend,
        );
        assert!(
            sql.contains("linda_batch_step_executions"),
            "{backend:?}: {sql}"
        );
        assert!(sql.contains("read_offset"), "{backend:?}: {sql}");
        assert!(sql.contains("optimistic_version"), "{backend:?}: {sql}");
    }
}

#[test]
fn generates_consumer_driven_contract_verifier_bundle_surpassing_spring_cloud_contract() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("cdc-contracts-app");
    super::project::create_project_command(&[
        "cdc-contracts-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "contract-tests".to_string(),
        "--name".to_string(),
        "cdc-contracts-app".to_string(),
        "--consumers".to_string(),
        "checkout-spa,mobile-bff".to_string(),
        "--max-p99-ms".to_string(),
        "45".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Consumer-Driven Contracts surpassing Spring Cloud Contract");

    let cdc_toml = std::fs::read_to_string(dest.join("contracts/consumer-driven-contracts.toml"))
        .expect("consumer-driven-contracts.toml");
    assert!(cdc_toml.contains("checkout-spa"));
    assert!(cdc_toml.contains("mobile-bff"));
    assert!(cdc_toml.contains("application/problem+json"));

    let audit_rs = std::fs::read_to_string(dest.join("contracts/provider_contract_audit.rs"))
        .expect("provider_contract_audit.rs");
    assert!(audit_rs.contains("pub struct ProviderContractSuite"));

    let win10_ps1 = std::fs::read_to_string(dest.join("contracts/Verify-ContractsWin10.ps1"))
        .expect("Verify-ContractsWin10.ps1");
    assert!(win10_ps1.is_ascii());
    assert!(win10_ps1.contains("Invoke-WebRequest"));
    assert!(win10_ps1.contains("x-linda-backpressure-credits"));
}

#[test]
fn generates_ada2022_spark_sdk_and_state_machine_instances_six_engine_migration() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("ada-fsm-app");
    super::project::create_project_command(&[
        "ada-fsm-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "ada".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Ada 2022 / SPARK high-integrity SDK");
    let ada_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.ads")).unwrap();
    assert!(
        ada_sdk.contains("pragma SPARK_Mode (On);")
            && ada_sdk.contains("package Linda_Api_Client")
            && ada_sdk.contains("x-linda-fsm-state-version")
            && ada_sdk.contains("New_Traceparent"),
        "{ada_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "fsm_instances".to_string(),
        "--template".to_string(),
        "state-machine".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add state-machine migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including state-machine");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("state-machine")
                .expect("state-machine template"),
            backend,
        );
        assert!(
            sql.contains("linda_state_machine_instances"),
            "{backend:?}: {sql}"
        );
        assert!(sql.contains("state_version"), "{backend:?}: {sql}");
        assert!(sql.contains("chain_digest_hex"), "{backend:?}: {sql}");
    }
}

#[test]
fn generates_ai_rag_gateway_guardrail_bundle_surpassing_spring_ai() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("rag-gateway-app");
    super::project::create_project_command(&[
        "rag-gateway-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "ai-gateway".to_string(),
        "--name".to_string(),
        "rag-gateway-app".to_string(),
        "--max-tokens".to_string(),
        "500000".to_string(),
        "--mmr-lambda-bps".to_string(),
        "7000".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate AI/RAG gateway + Win10 EcoQoS bundle");

    let policy_toml =
        std::fs::read_to_string(dest.join("ai/rag-gateway-policy.toml")).expect("policy toml");
    let pipeline_rs =
        std::fs::read_to_string(dest.join("ai/rag_guardrail_pipeline.rs")).expect("pipeline rs");
    let ps1 = std::fs::read_to_string(dest.join("ai/Test-AiGatewayWin10EcoQos.ps1"))
        .expect("win10 ecoqos ps1");

    assert!(policy_toml.contains("tenant_max_tokens = 500000"));
    assert!(policy_toml.contains("mmr_lambda_bps = 7000"));
    assert!(pipeline_rs.contains("PromptInjectionFirewall"));
    assert!(pipeline_rs.contains("RagContextAssembler"));
    assert!(ps1.is_ascii());
    assert!(ps1.contains("THREAD_POWER_THROTTLING_EXECUTION_SPEED"));

    assert!(super::codegen::generate_command(&[
        "ai-gateway".to_string(),
        "--mmr-lambda-bps".to_string(),
        "20000".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
        "--force".to_string(),
    ])
    .is_err());
}

#[test]
fn generates_fortran2023_hpc_sdk_and_distributed_sessions_six_engine_migration() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("fortran-session-app");
    super::project::create_project_command(&[
        "fortran-session-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean postgres project");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "fortran".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Fortran 2023 iso_c_binding HPC SDK");
    let f90_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.f90")).unwrap();
    assert!(
        f90_sdk.contains("module linda_api_client")
            && f90_sdk.contains("use, intrinsic :: iso_c_binding")
            && f90_sdk.contains("x-linda-ai-tokens-remaining")
            && f90_sdk.contains("new_traceparent"),
        "{f90_sdk}"
    );

    super::migration::migrate_command(&[
        "add".to_string(),
        "distributed_sessions".to_string(),
        "--template".to_string(),
        "distributed-sessions".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("add distributed-sessions migration");

    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify migrations including distributed-sessions");
    assert_eq!(verified, 2);

    for backend in [
        super::project::DatabaseBackend::Sqlite,
        super::project::DatabaseBackend::Postgres,
        super::project::DatabaseBackend::MySql,
        super::project::DatabaseBackend::MariaDb,
        super::project::DatabaseBackend::Mssql,
        super::project::DatabaseBackend::Oracle,
    ] {
        let sql = super::migration::render_migration_template(
            super::migration::MigrationTemplate::parse("distributed-sessions")
                .expect("distributed-sessions template"),
            backend,
        );
        assert!(
            sql.contains("linda_distributed_sessions"),
            "{backend:?}: {sql}"
        );
        assert!(sql.contains("rotation_generation"), "{backend:?}: {sql}");
        assert!(sql.contains("client_fingerprint_hex"), "{backend:?}: {sql}");
    }
}

#[test]
fn cli_usage_migration_errors_and_initializr_html_preserve_full_catalog_parity() {
    let migrate_err = super::migration::migrate_command(&["unknown".to_string()])
        .expect_err("unknown migrate action must fail")
        .to_string();
    for tmpl in [
        "blank",
        "outbox",
        "financial-ledger",
        "epaxos-instances",
        "batch-checkpoints",
        "state-machine",
        "distributed-sessions",
        "event-publications",
        "durable-inbox-acl",
    ] {
        assert!(
            migrate_err.contains(tmpl),
            "migrate usage missing `{tmpl}`: {migrate_err}"
        );
    }

    let sdk_err = super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "nonexistent-lang".to_string(),
    ])
    .expect_err("unknown SDK target must fail")
    .to_string();
    for lang in [
        "typescript",
        "csharp",
        "fsharp",
        "groovy",
        "ada",
        "fortran",
        "cobol",
        "matlab",
        "erlang",
        "racket",
        "vlang",
        "powershell",
    ] {
        assert!(
            sdk_err.contains(lang),
            "sdk error catalog missing `{lang}`: {sdk_err}"
        );
    }

    let initializr_html = include_str!("../assets/initializr.html");
    for needle in [
        "id=\"project-architecture\"",
        "id=\"with-env\"",
        "id=\"with-dbeaver\"",
        "id=\"with-agents\"",
        "data-oracle",
        "data-mssql",
    ] {
        assert!(
            initializr_html.contains(needle),
            "initializr.html missing `{needle}`"
        );
    }
}

#[test]
fn generates_bitemporal_audit_bundle_cobol_sdk_and_event_publications_six_engine_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("ledger-core");
    super::project::create_project_command(&[
        "ledger-core".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "bitemporal-audit".to_string(),
        "--max-revisions".to_string(),
        "65536".to_string(),
        "--rss-shards".to_string(),
        "16".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate bitemporal-audit bundle");

    let toml_cfg = std::fs::read_to_string(dest.join("bitemporal/bitemporal-ledger.toml")).unwrap();
    assert!(
        toml_cfg.contains("linda_bitemporal_revisions")
            && toml_cfg.contains("SIO_CPU_AFFINITY")
            && toml_cfg.contains("rss_core_shards = 16"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("bitemporal/Verify-BitemporalAuditWin10.ps1")).unwrap();
    assert!(ps1.is_ascii() && ps1.contains("0x98000015"), "{ps1}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "cobol".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate ISO COBOL 2023 SDK");
    let cobol_sdk = std::fs::read_to_string(dest.join("sdk/LINDA-API-CLIENT.cbl")).unwrap();
    assert!(
        cobol_sdk.contains("IDENTIFICATION DIVISION.")
            && cobol_sdk.contains("PROGRAM-ID. LINDA-API-CLIENT.")
            && cobol_sdk.contains("x-linda-gateway-route")
            && cobol_sdk.contains("BUILD-W3C-TRACEPARENT"),
        "{cobol_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("event_pubs_{idx}"),
            "--template".to_string(),
            "event-publications".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add event-publications migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify event-publications migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_durable_workflow_bundle_matlab_sdk_and_durable_inbox_acl_six_engine_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("workflow-core");
    super::project::create_project_command(&[
        "workflow-core".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "durable-workflow".to_string(),
        "--partitions".to_string(),
        "16".to_string(),
        "--max-steps".to_string(),
        "4096".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate durable-workflow bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("workflows/durable-stream-acl-policy.toml")).unwrap();
    assert!(
        toml_cfg.contains("linda_durable_journal")
            && toml_cfg.contains("PIPE_REJECT_REMOTE_CLIENTS")
            && toml_cfg.contains("partitions = 16"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("workflows/Verify-DurablePipeSddlWin10.ps1")).unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("0x00000008") && ps1.contains("0x00110000"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "matlab".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate MATLAB R2024b / GNU Octave SDK");
    let matlab_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.m")).unwrap();
    assert!(
        matlab_sdk.contains("classdef LindaApiClient")
            && matlab_sdk.contains("buildTraceparent")
            && matlab_sdk.contains("weboptions"),
        "{matlab_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("durable_acl_{idx}"),
            "--template".to_string(),
            "durable-inbox-acl".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add durable-inbox-acl migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify durable-inbox-acl migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_shedlock_federation_bundle_tcl_sdk_and_scheduler_locks_jwk_six_engine_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("federation-core");
    super::project::create_project_command(&[
        "federation-core".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "shedlock-federation".to_string(),
        "--max-depth".to_string(),
        "8".to_string(),
        "--port".to_string(),
        "8443".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate shedlock-federation bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("scheduler/shedlock-graphql-oidc-policy.toml")).unwrap();
    assert!(
        toml_cfg.contains("linda_shedlock_fenced")
            && toml_cfg.contains("FWPM_LAYER_ALE_AUTH_CONNECT_V4")
            && toml_cfg.contains("max_selection_depth = 8"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("scheduler/Configure-WfpLoopbackIsolationWin10.ps1"))
            .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("127.0.0.1:8443")
            && ps1.contains("0x00001002")
            && ps1.contains("0x00001001"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "tcl".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Tcl 9.0 EDA & Network Automation SDK");
    let tcl_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.tcl")).unwrap();
    assert!(
        tcl_sdk.contains("::oo::class create ::linda::ApiClient")
            && tcl_sdk.contains("buildTraceparent")
            && tcl_sdk.contains("PROBLEM_DETAILS"),
        "{tcl_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("shedlock_jwk_{idx}"),
            "--template".to_string(),
            "scheduler-locks-jwk".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add scheduler-locks-jwk migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify scheduler-locks-jwk migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_config_rsocket_dmn_win10_dpapi_tpm_prolog_sdk_and_migrations_across_six_engines() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("config-dmn-svc");
    super::project::create_project_command(&[
        "config-dmn-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("create clean project");

    super::codegen::generate_command(&[
        "config-rsocket-dmn".to_string(),
        "--max-epochs".to_string(),
        "64".to_string(),
        "--max-streams".to_string(),
        "2048".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate config-rsocket-dmn bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("config-bus/config-rsocket-dmn-policy.toml")).unwrap();
    assert!(
        toml_cfg.contains("linda_config_epoch_revisions")
            && toml_cfg.contains("Microsoft Platform Crypto Provider")
            && toml_cfg.contains("max_history_epochs = 64"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("config-bus/Seal-CipherMasterKeyWin10.ps1")).unwrap();
    assert!(ps1.is_ascii() && ps1.contains("0x00000005"), "{ps1}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "prolog".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate SWI-Prolog 9.2+ SDK");
    let prolog_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.pro")).unwrap();
    assert!(
        prolog_sdk.contains(":- module(linda_api_client")
            && prolog_sdk.contains("linda_traceparent")
            && prolog_sdk.contains("linda_problem_details"),
        "{prolog_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("config_epochs_dmn_{idx}"),
            "--template".to_string(),
            "config-epochs-dmn".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add config-epochs-dmn migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify config-epochs-dmn migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_identity_amqp_hal_common_lisp_sdk_and_saml_amqp_directory_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("identity-amqp-app");
    super::project::create_project_command(&[
        "identity-amqp-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("create clean project");

    super::codegen::generate_command(&[
        "identity-amqp-hal".to_string(),
        "--poison-limit".to_string(),
        "4".to_string(),
        "--max-unconfirmed".to_string(),
        "8192".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate identity-amqp-hal bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("identity-amqp/identity-amqp-hateoas-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("1.2.840.113556.1.4.1941")
            && toml_cfg.contains("linda_saml_assertion_replay")
            && toml_cfg.contains("poison_delivery_limit = 4")
            && toml_cfg.contains("max_unconfirmed_publishes = 8192"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("identity-amqp/Configure-Win10SspiKerberosEpa.ps1"))
            .unwrap();
    assert!(ps1.is_ascii() && ps1.contains("0x0000000E"), "{ps1}");

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "lisp".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Common Lisp SBCL 2.4+ SDK");
    let lisp_sdk = std::fs::read_to_string(dest.join("sdk/linda-api-client.lisp")).unwrap();
    assert!(
        lisp_sdk.contains("(defpackage #:linda-api-client")
            && lisp_sdk.contains("(defun new-traceparent ()")
            && lisp_sdk.contains("application/prs.hal-forms+json")
            && lisp_sdk.contains("linda-problem-error"),
        "{lisp_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("saml_amqp_directory_{idx}"),
            "--template".to_string(),
            "saml-amqp-directory".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add saml-amqp-directory migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify saml-amqp-directory migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_soap_fix_discovery_smalltalk_sdk_and_wsse_fix_discovery_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("capital-markets-app");
    super::project::create_project_command(&[
        "capital-markets-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "oracle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("create clean project");

    super::codegen::generate_command(&[
        "soap-fix-discovery".to_string(),
        "--heartbeat-secs".to_string(),
        "20".to_string(),
        "--panic-bps".to_string(),
        "8200".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate soap-fix-discovery bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("capital-markets/soap-fix-discovery-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("forbid_dtd_and_xxe = true")
            && toml_cfg.contains("linda_fix_session_journal")
            && toml_cfg.contains("heartbeat_interval_secs = 20")
            && toml_cfg.contains("self_preservation_panic_bps = 8200"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("capital-markets/Enable-Win10CetAcgMitigations.ps1"))
            .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("$PolicyCetShadowStackId = 15"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "smalltalk".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Pharo 12 / Smalltalk-80 SDK");
    let st_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.st")).unwrap();
    assert!(
        st_sdk.contains("Object subclass: #LindaApiClient")
            && st_sdk.contains("Error subclass: #LindaProblemError")
            && st_sdk.contains("x-linda-fix-seqnum")
            && st_sdk.contains("x-linda-uetr"),
        "{st_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("wsse_fix_discovery_{idx}"),
            "--template".to_string(),
            "wsse-fix-discovery".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add wsse-fix-discovery migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify wsse-fix-discovery migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_iot_edi_pqc_bundle_salesforce_apex_sdk_and_pqc_key_inventory_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("healthcare-iot-svc");
    super::project::create_project_command(&[
        "healthcare-iot-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("create clean project");

    super::codegen::generate_command(&[
        "iot-edi-pqc".to_string(),
        "--topic-alias-max".to_string(),
        "96".to_string(),
        "--rotation-days".to_string(),
        "45".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate iot-edi-pqc bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("iot-edi-pqc/iot-edi-pqc-policy.toml")).unwrap();
    assert!(
        toml_cfg.contains("topic_alias_maximum = 96")
            && toml_cfg.contains("max_key_rotation_days = 45")
            && toml_cfg.contains("X25519MLKEM768")
            && toml_cfg.contains("linda_pqc_key_inventory"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("iot-edi-pqc/Verify-Win10VbsKeyGuard.ps1")).unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("$NcryptVirtualIsolationFlagHex = '0x00020000'"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "apex".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Salesforce Apex v62 SDK");
    let apex_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.cls")).unwrap();
    assert!(
        apex_sdk.contains("public with sharing class LindaApiClient")
            && apex_sdk.contains("public class LindaProblemException extends CalloutException")
            && apex_sdk.contains("x-linda-pqc-suite")
            && apex_sdk.contains("x-linda-fhir-patient"),
        "{apex_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("iot_edi_pqc_{idx}"),
            "--template".to_string(),
            "iot-edi-pqc-keys".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add iot-edi-pqc-keys migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify iot-edi-pqc-keys migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_payments_attestation_grid_bundle_sap_abap_sdk_and_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("acquirer-grid-svc");
    super::project::create_project_command(&[
        "acquirer-grid-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("create clean project");

    super::codegen::generate_command(&[
        "payments-attestation-grid".to_string(),
        "--feeder-deci-amps".to_string(),
        "720".to_string(),
        "--min-tcb-svn".to_string(),
        "20".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate payments-attestation-grid bundle");

    let toml_cfg = std::fs::read_to_string(
        dest.join("payments-attestation-grid/payments-attestation-grid-policy.toml"),
    )
    .unwrap();
    assert!(
        toml_cfg.contains("feeder_max_deci_amps = 720")
            && toml_cfg.contains("min_tcb_svn = 20")
            && toml_cfg.contains("linda_iso8583_stan_ledger")
            && toml_cfg.contains("linda_ocpp_charging_transactions"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("payments-attestation-grid/Configure-Win10LpacSandbox.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("$ProcThreadAttrAllAppPackagesPolicyHex = '0x00020012'")
            && ps1.contains("$LpacAllAppPackagesOptOutHex = '0x00000001'"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "abap".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate SAP S/4HANA ABAP Cloud SDK");
    let abap_sdk =
        std::fs::read_to_string(dest.join("sdk/zcl_linda_api_client.clas.abap")).unwrap();
    assert!(
        abap_sdk.contains("CLASS zcl_linda_api_client DEFINITION")
            && abap_sdk.contains("CLASS zcx_linda_problem DEFINITION")
            && abap_sdk.contains("x-linda-iso8583-stan")
            && abap_sdk.contains("x-linda-eat-token"),
        "{abap_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("payments_tee_grid_{idx}"),
            "--template".to_string(),
            "payments-attestation-grid".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add payments-attestation-grid migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify payments-attestation-grid migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_avionics_supplychain_oran_bundle_systemverilog_sdk_and_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("avionics-oran-svc");
    super::project::create_project_command(&[
        "avionics-oran-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("create clean project");

    super::codegen::generate_command(&[
        "avionics-supplychain-oran".to_string(),
        "--ptp-budget-ns".to_string(),
        "1200".to_string(),
        "--secoc-mac-bits".to_string(),
        "48".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate avionics-supplychain-oran bundle");

    let toml_cfg = std::fs::read_to_string(
        dest.join("avionics-supplychain-oran/avionics-supplychain-oran-policy.toml"),
    )
    .unwrap();
    assert!(
        toml_cfg.contains("itu_g8275_phase_budget_ns = 1200")
            && toml_cfg.contains("secoc_truncated_mac_bits = 48")
            && toml_cfg.contains("linda_canfd_ccsds_telemetry")
            && toml_cfg.contains("linda_pfcp_oran_sessions"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("avionics-supplychain-oran/Configure-Win10PtpHardwareTimestamping.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("$SioTimestampingIoctlHex = '0x980000EB'")
            && ps1.contains("$TimestampingFlagRxTxHex = '0x00000003'"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "systemverilog".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate IEEE 1800-2023 SystemVerilog DPI-C SDK");
    let sv_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client_pkg.sv")).unwrap();
    assert!(
        sv_sdk.contains("package linda_api_client_pkg;")
            && sv_sdk.contains("import \"DPI-C\" context function int linda_dpi_http_invoke")
            && sv_sdk.contains("typedef struct")
            && sv_sdk.contains("ccsds_apid_hex")
            && sv_sdk.contains("rekor_root_hex"),
        "{sv_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("avionics_slsa_oran_{idx}"),
            "--template".to_string(),
            "avionics-supplychain-oran".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add avionics-supplychain-oran migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify avionics-supplychain-oran migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_robotics_hft_mpc_vhdl_sdk_and_migrations_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("robotics-hft-mpc-app");
    super::project::create_project_command(&[
        "robotics-hft-mpc-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "robotics-hft-mpc".to_string(),
        "--dds-deadline-us".to_string(),
        "750".to_string(),
        "--psi-min-k".to_string(),
        "10".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate robotics-hft-mpc bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("robotics-hft-mpc/robotics-hft-mpc-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("deadline_period_us = 750")
            && toml_cfg.contains("psi_min_cohort_k = 10")
            && toml_cfg.contains("linda_dds_rtps_qos_events")
            && toml_cfg.contains("linda_sbe_lob_executions")
            && toml_cfg.contains("linda_mpc_psi_cohort_audits"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("robotics-hft-mpc/Configure-Win10MmcssPacketQosDscp.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("$DscpExpeditedForwarding = 46")
            && ps1.contains("$AvrtPriorityCritical = 2"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "vhdl".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate IEEE 1076-2019 VHDL VHPI SDK");
    let vhdl_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client_pkg.vhd")).unwrap();
    assert!(
        vhdl_sdk.contains("package linda_api_client_pkg is")
            && vhdl_sdk.contains("attribute foreign of linda_vhpi_http_exchange")
            && vhdl_sdk.contains("dds_domain_id")
            && vhdl_sdk.contains("sbe_schema_id"),
        "{vhdl_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("robotics_hft_mpc_{idx}"),
            "--template".to_string(),
            "robotics-hft-mpc".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add robotics-hft-mpc migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify robotics-hft-mpc migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_dicom_building_experiment_solidity_sdk_and_migrations_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("dicom-building-exp-app");
    super::project::create_project_command(&[
        "dicom-building-exp-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "dicom-building-experiment".to_string(),
        "--dicom-shift-days".to_string(),
        "-180".to_string(),
        "--msprt-tau-bps".to_string(),
        "550".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate dicom-building-experiment bundle");

    let toml_cfg = std::fs::read_to_string(
        dest.join("dicom-building-experiment/dicom-building-experiment-policy.toml"),
    )
    .unwrap();
    assert!(
        toml_cfg.contains("hipaa_longitudinal_date_shift_days = -180")
            && toml_cfg.contains("msprt_tau_sq_bps = 550")
            && toml_cfg.contains("linda_dicom_pacs_instances")
            && toml_cfg.contains("linda_bacnet_matter_commands")
            && toml_cfg.contains("linda_cuped_experiment_exposures"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("dicom-building-experiment/Configure-Win10EtwPmcRingTrace.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("$BufferingModeHex = '0x00000400'")
            && ps1.contains("$TracePmcCounterListInfo = 24"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "solidity".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Solidity ^0.8.28 EVM Oracle Bridge SDK");
    let sol_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiOracleBridge.sol")).unwrap();
    assert!(
        sol_sdk.contains("pragma solidity ^0.8.28;")
            && sol_sdk.contains("contract LindaApiOracleBridge")
            && sol_sdk.contains("LindaProblemDetailsRevert")
            && sol_sdk.contains("dicomStudyCommitment")
            && sol_sdk.contains("matterFabricId"),
        "{sol_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("dicom_building_exp_{idx}"),
            "--template".to_string(),
            "dicom-building-experiment".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add dicom-building-experiment migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify dicom-building-experiment migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_industrial_wallet_aviation_bundle_gleam_sdk_and_six_engine_sql_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("plc-wallet-ndc-app");
    super::project::create_project_command(&[
        "plc-wallet-ndc-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "industrial-wallet-aviation".to_string(),
        "--tsn-cycle-ns".to_string(),
        "500000".to_string(),
        "--expected-wkc".to_string(),
        "10".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate industrial-wallet-aviation bundle");

    let toml_cfg = std::fs::read_to_string(
        dest.join("industrial-wallet-aviation/industrial-wallet-aviation-policy.toml"),
    )
    .unwrap();
    assert!(
        toml_cfg.contains("tsn_cycle_ns = 500000")
            && toml_cfg.contains("ethercat_expected_wkc = 10")
            && toml_cfg.contains("linda_ethercat_tsn_cycles")
            && toml_cfg.contains("linda_oid4vp_credential_audits")
            && toml_cfg.contains("linda_ndc_ais_telemetry_events"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("industrial-wallet-aviation/Configure-Win10LowLatencyNicTsn.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("$SioUdpConnresetHex = '0x9800000C'")
            && ps1.contains("$TimerResolution100Ns = 5000"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "gleam".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Gleam 1.6+ BEAM/JS SDK");
    let gleam_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.gleam")).unwrap();
    assert!(
        gleam_sdk.contains("pub type LindaClient")
            && gleam_sdk.contains("pub type LindaProblemDetails")
            && gleam_sdk.contains("format_w3c_traceparent")
            && gleam_sdk.contains("x-linda-oid4vp-aud"),
        "{gleam_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("industrial_wallet_aviation_{idx}"),
            "--template".to_string(),
            "industrial-wallet-aviation".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add industrial-wallet-aviation migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify industrial-wallet-aviation migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_media_broadcast_jmap_nix_sdk_and_media_broadcast_jmap_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("c2pa-st2110-jmap-app");
    super::project::create_project_command(&[
        "c2pa-st2110-jmap-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "media-broadcast-jmap".to_string(),
        "--vrx-full".to_string(),
        "24".to_string(),
        "--jmap-history".to_string(),
        "8192".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate media-broadcast-jmap bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("media-broadcast-jmap/media-broadcast-jmap-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("vrx_full_packets = 24")
            && toml_cfg.contains("jmap_max_changes_history = 8192")
            && toml_cfg.contains("linda_c2pa_manifest_ledgers")
            && toml_cfg.contains("linda_scte35_splice_schedules")
            && toml_cfg.contains("linda_jmap_state_changes"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("media-broadcast-jmap/Configure-Win10D3d11DxgiHwSch.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("0x00000800")
            && ps1.contains("0x00000040")
            && ps1.contains("HwSchMode"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "nix".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Nix 2.24+ Flakes SDK");
    let nix_sdk = std::fs::read_to_string(dest.join("sdk/linda-api-client.nix")).unwrap();
    assert!(
        nix_sdk.contains("mkW3cTraceparent")
            && nix_sdk.contains("linda-rfc9457-problem-parser")
            && nix_sdk.contains("x-linda-c2pa-manifest")
            && nix_sdk.contains("writeShellApplication"),
        "{nix_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("media_broadcast_jmap_{idx}"),
            "--template".to_string(),
            "media-broadcast-jmap".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add media-broadcast-jmap migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify media-broadcast-jmap migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_telco_spatial_zk_lean4_sdk_and_telco_spatial_zk_migration_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("telco-spatial-zk-app");
    super::project::create_project_command(&[
        "telco-spatial-zk-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "telco-spatial-zk".to_string(),
        "--urllc-sessions".to_string(),
        "4096".to_string(),
        "--enclave-mb".to_string(),
        "256".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate telco-spatial-zk bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("telco-spatial-zk/telco-spatial-zk-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("urllc_slice_max_sessions = 4096")
            && toml_cfg.contains("enclave_memory_mb = 256")
            && toml_cfg.contains("linda_5g_snssai_slice_sessions")
            && toml_cfg.contains("linda_spatial_hilbert_geofences")
            && toml_cfg.contains("linda_zk_confidential_nullifiers"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("telco-spatial-zk/Configure-Win10HvSocketVbsEnclave.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("$AfHyperV = 34")
            && ps1.contains("0x00000010")
            && ps1.contains("GuestCommunicationServices"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "lean".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Lean 4 SDK");
    let lean_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.lean")).unwrap();
    assert!(
        lean_sdk.contains("namespace LindaApiClient")
            && lean_sdk.contains("validLen : header.length = 55")
            && lean_sdk.contains("x-linda-zk-nullifier")
            && lean_sdk.contains("LindaProblemDetails"),
        "{lean_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("telco_spatial_zk_{idx}"),
            "--template".to_string(),
            "telco-spatial-zk".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add telco-spatial-zk migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify telco-spatial-zk migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_lakehouse_regtech_mls_bundle_idris2_sdk_and_six_engine_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("lakehouse-regtech-core");
    super::project::create_project_command(&[
        "lakehouse-regtech-core".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "lakehouse-regtech-mls".to_string(),
        "--mls-leaves".to_string(),
        "512".to_string(),
        "--nvme-qd".to_string(),
        "512".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate lakehouse-regtech-mls bundle");

    let toml_cfg = std::fs::read_to_string(
        dest.join("lakehouse-regtech-mls/lakehouse-regtech-mls-policy.toml"),
    )
    .unwrap();
    assert!(
        toml_cfg.contains("mls_max_group_leaves = 512")
            && toml_cfg.contains("nvme_submission_queue_depth = 512")
            && toml_cfg.contains("linda_iceberg_v2_snapshots")
            && toml_cfg.contains("linda_emir_xbrl_regulatory_reports")
            && toml_cfg.contains("linda_mls_treekem_group_epochs"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("lakehouse-regtech-mls/Configure-Win10StorNvmeLakehouse.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("0x002DD380")
            && ps1.contains("0xC0000000")
            && ps1.contains("stornvme"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "idris".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Idris 2 QTT SDK");
    let idr_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.idr")).unwrap();
    assert!(
        idr_sdk.contains("module LindaApiClient")
            && idr_sdk.contains("(1 _ : LinearHttpSession)")
            && idr_sdk.contains("0 validLength : length header = 55")
            && idr_sdk.contains("x-linda-ohttp-key-id")
            && idr_sdk.contains("LindaProblemDetails"),
        "{idr_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("lakehouse_regtech_mls_{idx}"),
            "--template".to_string(),
            "lakehouse-regtech-mls".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add lakehouse-regtech-mls migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify lakehouse-regtech-mls migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_netsec_cxl_dora_bundle_agda_dependent_sdk_and_six_engine_migrations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("netsec-cxl-dora-core");
    super::project::create_project_command(&[
        "netsec-cxl-dora-core".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "netsec-cxl-dora".to_string(),
        "--bgp-asn".to_string(),
        "65300".to_string(),
        "--ndv2-cq".to_string(),
        "8192".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate netsec-cxl-dora bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("netsec-cxl-dora/netsec-cxl-dora-policy.toml")).unwrap();
    assert!(
        toml_cfg.contains("local_bgp_asn = 65300")
            && toml_cfg.contains("ndv2_completion_queue_depth = 8192")
            && toml_cfg.contains("linda_rpki_rov_vrp_entries")
            && toml_cfg.contains("linda_cxl_nvmeof_tier_allocations")
            && toml_cfg.contains("linda_dora_nis2_oscal_incidents"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("netsec-cxl-dora/Configure-Win10Ndv2RoceV2Rdma.ps1"))
            .unwrap();
    assert!(
        ps1.is_ascii()
            && ps1.contains("4791")
            && ps1.contains("0x00000001")
            && ps1.contains("ndproxy"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "agda".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Agda 2.6.4+ dependent-type SDK");
    let agda_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.agda")).unwrap();
    assert!(
        agda_sdk.contains("{-# OPTIONS --without-K #-}")
            && agda_sdk.contains("module LindaApiClient where")
            && agda_sdk.contains("validLength55 : listLength (primStringToList header) ≡ 55")
            && agda_sdk.contains("x-linda-dora-incident-id")
            && agda_sdk.contains("LindaProblemDetails"),
        "{agda_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("netsec_cxl_dora_{idx}"),
            "--template".to_string(),
            "netsec-cxl-dora".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add netsec-cxl-dora migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify netsec-cxl-dora migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_quic_lineage_gnss_rocq_sdk_and_six_engine_migrations_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("quic-gnss-app");
    super::project::create_project_command(&[
        "quic-gnss-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "quic-lineage-gnss".to_string(),
        "--qpack-bytes".to_string(),
        "8192".to_string(),
        "--gnss-hal-mm".to_string(),
        "1200".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate quic-lineage-gnss bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("quic-lineage-gnss/quic-lineage-gnss-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("qpack_dynamic_table_bytes = 8192")
            && toml_cfg.contains("gnss_hal_mm = 1200")
            && toml_cfg.contains("linda_quic_webtransport_sessions")
            && toml_cfg.contains("linda_openlineage_wap_contracts")
            && toml_cfg.contains("linda_rtcm3_raim_gnss_epochs"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("quic-lineage-gnss/Configure-Win10MsQuicOffload.ps1"))
            .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("msquic") && ps1.contains("443"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "rocq".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Rocq 9.0 / Coq 8.19+ Gallina SDK");
    let rocq_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiRocqClient.v")).unwrap();
    assert!(
        rocq_sdk.contains("Require Import Coq.Strings.String.")
            && rocq_sdk.contains("String.length tp_header = 55%nat")
            && rocq_sdk.contains("HttpStatus2xx")
            && rocq_sdk.contains("LindaProblemDetails"),
        "{rocq_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("quic_lineage_gnss_{idx}"),
            "--template".to_string(),
            "quic-lineage-gnss".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add quic-lineage-gnss migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify quic-lineage-gnss migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_webrtc_bmc_fab_fstar_sdk_and_six_engine_migrations_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("webrtc-fab-app");
    super::project::create_project_command(&[
        "webrtc-fab-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "webrtc-bmc-fab".to_string(),
        "--pacing-kbps".to_string(),
        "40000".to_string(),
        "--spc-cd-pm".to_string(),
        "13500".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate webrtc-bmc-fab bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("webrtc-bmc-fab/webrtc-bmc-fab-policy.toml")).unwrap();
    assert!(
        toml_cfg.contains("target_pacing_kbps = 40000")
            && toml_cfg.contains("spc_target_cd_pm = 13500")
            && toml_cfg.contains("linda_webrtc_ice_turn_sessions")
            && toml_cfg.contains("linda_redfish_spdm_cdu_telemetry")
            && toml_cfg.contains("linda_secs_gem_wafer_spc_lots"),
        "{toml_cfg}"
    );
    let ps1 =
        std::fs::read_to_string(dest.join("webrtc-bmc-fab/Configure-Win10QwaveWebRtcFab.ps1"))
            .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("QWAVE") && ps1.contains("3478"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "fstar".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate F* / HACL* / Low* SDK");
    let fstar_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.fst")).unwrap();
    assert!(
        fstar_sdk.contains("module LindaApiClient")
            && fstar_sdk.contains("strlen s = 55")
            && fstar_sdk.contains("http_status_2xx_t")
            && fstar_sdk.contains("linda_problem_details"),
        "{fstar_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("webrtc_bmc_fab_{idx}"),
            "--template".to_string(),
            "webrtc-bmc-fab".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add webrtc-bmc-fab migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify webrtc-bmc-fab migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_scada_genomics_dnssec_dafny_sdk_and_six_engine_migrations_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("scada-genomics-app");
    super::project::create_project_command(&[
        "scada-genomics-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "scada-genomics-dnssec".to_string(),
        "--rocof-mhz-s".to_string(),
        "1300".to_string(),
        "--dml-heap-views".to_string(),
        "32768".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate scada-genomics-dnssec bundle");

    let toml_cfg = std::fs::read_to_string(
        dest.join("scada-genomics-dnssec/scada-genomics-dnssec-policy.toml"),
    )
    .unwrap();
    assert!(
        toml_cfg.contains("pmu_max_rocof_mhz_per_sec = 1300")
            && toml_cfg.contains("descriptor_heap_views = 32768")
            && toml_cfg.contains("linda_scada_dnp3_pmu_events")
            && toml_cfg.contains("linda_genomics_vcf_crispr_calls")
            && toml_cfg.contains("linda_dnssec_dane_ct_audits"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("scada-genomics-dnssec/Configure-Win10DirectMlScadaGenomics.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("0x00005000") && ps1.contains("20000"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "dafny".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Dafny 4.9+ Z3 Hoare-logic SDK");
    let dafny_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.dfy")).unwrap();
    assert!(
        dafny_sdk.contains("module LindaApiClient")
            && dafny_sdk.contains("|tp| == 55")
            && dafny_sdk.contains("ValidOutcomeBounds")
            && dafny_sdk.contains("LindaProblemDetails"),
        "{dafny_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("scada_genomics_dnssec_{idx}"),
            "--template".to_string(),
            "scada-genomics-dnssec".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add scada-genomics-dnssec migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify scada-genomics-dnssec migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generate_rail_quantum_otn_tlaplus_sdk_and_six_engine_migrations_succeed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dest = dir.path().join("rail-quantum-app");
    super::project::create_project_command(&[
        "rail-quantum-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "rail-quantum-otn".to_string(),
        "--surface-distance".to_string(),
        "9".to_string(),
        "--fltmgr-altitude".to_string(),
        "372500".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate rail-quantum-otn bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("rail-quantum-otn/rail-quantum-otn-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("surface_code_distance = 9")
            && toml_cfg.contains("fltmgr_altitude = 372500")
            && toml_cfg.contains("linda_rail_etcs_cbtc_ma_events")
            && toml_cfg.contains("linda_quantum_qkd_qec_sessions")
            && toml_cfg.contains("linda_optical_otn_dwdm_channels"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("rail-quantum-otn/Configure-Win10FltMgrRailQuantumOtn.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("0x001F0001") && ps1.contains("7911"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "tlaplus".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate TLA+ TLC temporal-logic SDK");
    let tla_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.tla")).unwrap();
    assert!(
        tla_sdk.contains("MODULE LindaApiClient")
            && tla_sdk.contains("W3cTraceparentExactLen == 55")
            && tla_sdk.contains("SafetyInvariant")
            && tla_sdk.contains("problemRfc9457"),
        "{tla_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("rail_quantum_otn_{idx}"),
            "--template".to_string(),
            "rail-quantum-otn".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add rail-quantum-otn migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify rail-quantum-otn migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_nuclear_seismic_uwb_bundle_isabelle_hol_sdk_and_six_engine_migrations() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dest = tmp.path().join("nuclear-isabelle-app");
    super::project::create_project_command(&[
        "nuclear-isabelle-app".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "nuclear-seismic-uwb".to_string(),
        "--rps-max-flux".to_string(),
        "1085".to_string(),
        "--apdu-buffer".to_string(),
        "8192".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate nuclear-seismic-uwb bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("nuclear-seismic-uwb/nuclear-seismic-uwb-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("rps_max_flux_deci_pct = 1085")
            && toml_cfg.contains("apdu_buffer_bytes = 8192")
            && toml_cfg.contains("linda_nuclear_rps_epics_dosimetry")
            && toml_cfg.contains("linda_seismic_shms_dart_events")
            && toml_cfg.contains("linda_lorawan_uwb_apdu_sessions"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("nuclear-seismic-uwb/Configure-Win10WinSCardNuclearSeismicUwb.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("0x00000002") && ps1.contains("5075"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "isabelle".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Isabelle/HOL 2025 SDK");
    let thy_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.thy")).unwrap();
    assert!(
        thy_sdk.contains("theory LindaApiClient")
            && thy_sdk.contains("W3cTraceparentExactLen = 55")
            && thy_sdk.contains("rfc9457_problem_floor_soundness")
            && thy_sdk.contains("Rfc9457Problem"),
        "{thy_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("nuclear_seismic_uwb_{idx}"),
            "--template".to_string(),
            "nuclear-seismic-uwb".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add nuclear-seismic-uwb migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify nuclear-seismic-uwb migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_aviation_medical_uds_bundle_alloy6_sdk_and_migrations_across_all_six_engines() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dest = tmp.path().join("aviation-medical-uds-suite");
    super::project::create_project_command(&[
        "aviation-medical-uds-suite".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "aviation-medical-uds".to_string(),
        "--tcas-ra-tau".to_string(),
        "28".to_string(),
        "--winusb-transfer".to_string(),
        "131072".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate aviation-medical-uds bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("aviation-medical-uds/aviation-medical-uds-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("tcas_ra_tau_secs = 28")
            && toml_cfg.contains("winusb_max_transfer_bytes = 131072")
            && toml_cfg.contains("linda_adsb_tcas_rvsm_surveillance")
            && toml_cfg.contains("linda_medical_iec60601_aid_safety")
            && toml_cfg.contains("linda_uds_doip_xcp_sessions"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("aviation-medical-uds/Configure-Win10WinUsbAviationMedicalUds.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("0x07") && ps1.contains("13400"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "alloy".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Alloy 6.1 SDK");
    let als_sdk = std::fs::read_to_string(dest.join("sdk/LindaApiClient.als")).unwrap();
    assert!(
        als_sdk.contains("module LindaApiClient")
            && als_sdk.contains("fun W3cTraceparentExactLen : Int { 55 }")
            && als_sdk.contains("Rfc9457ProblemDetails")
            && als_sdk.contains("check NoUnclassifiedErrorStatus"),
        "{als_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("aviation_medical_uds_{idx}"),
            "--template".to_string(),
            "aviation-medical-uds".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add aviation-medical-uds migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify aviation-medical-uds migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_space_subsea_logistics_bundle_promela_spin_sdk_and_migrations_across_all_six_engines()
{
    let tmp = tempfile::tempdir().expect("tempdir");
    let dest = tmp.path().join("space-subsea-logistics-suite");
    super::project::create_project_command(&[
        "space-subsea-logistics-suite".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "space-subsea-logistics".to_string(),
        "--cdm-clearance".to_string(),
        "2800".to_string(),
        "--rs485-fifo".to_string(),
        "32768".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate space-subsea-logistics bundle");

    let toml_cfg = std::fs::read_to_string(
        dest.join("space-subsea-logistics/space-subsea-logistics-policy.toml"),
    )
    .unwrap();
    assert!(
        toml_cfg.contains("cdm_target_clearance_m = 2800")
            && toml_cfg.contains("rx_tx_fifo_bytes = 32768")
            && toml_cfg.contains("linda_dtn_bpv7_ccsds_conjunctions")
            && toml_cfg.contains("linda_subsea_bop_pipeline_cathodic")
            && toml_cfg.contains("linda_gs1_epc_vda5050_coldchain"),
        "{toml_cfg}"
    );
    let ps1 = std::fs::read_to_string(
        dest.join("space-subsea-logistics/Configure-Win10Rs485SpaceSubseaLogistics.ps1"),
    )
    .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("0x001B0008") && ps1.contains("0x03"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "promela".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate SPIN Promela SDK");
    let pml_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.pml")).unwrap();
    assert!(
        pml_sdk.contains("#define W3C_TRACEPARENT_OCTETS 55")
            && pml_sdk.contains("proctype LindaHttpClient")
            && pml_sdk.contains("classified_rfc9457_problem_details")
            && pml_sdk.contains("ltl no_unclassified_http_error"),
        "{pml_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("space_subsea_logistics_{idx}"),
            "--template".to_string(),
            "space-subsea-logistics".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add space-subsea-logistics migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify space-subsea-logistics migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_security_scale_audit_bundle_cbmc_sdk_and_migrations_across_all_six_engines() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dest = tmp.path().join("security-scale-audit-suite");
    super::project::create_project_command(&[
        "security-scale-audit-suite".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "security-scale-audit".to_string(),
        "--waf-max-body".to_string(),
        "524288".to_string(),
        "--bench-workers".to_string(),
        "8".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate security-scale-audit bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("security-scale-audit/security-scale-audit-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("waf_max_body_bytes = 524288")
            && toml_cfg.contains("linda_security_waf_pentest_events")
            && toml_cfg.contains("linda_scalability_load_benchmarks"),
        "{toml_cfg}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "cbmc".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate CBMC SDK");
    let cbmc_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client_cbmc.c")).unwrap();
    assert!(
        cbmc_sdk.contains("#define W3C_TRACEPARENT_OCTETS 55U")
            && cbmc_sdk.contains("__CPROVER_assume")
            && cbmc_sdk.contains("__CPROVER_assert"),
        "{cbmc_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("sec_scale_{idx}"),
            "--template".to_string(),
            "security-scale-audit".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add security-scale-audit migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify security-scale-audit migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_bft_sandbox_chaos_bundle_tamarin_sdk_and_migrations_across_all_six_engines() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dest = tmp.path().join("bft-sandbox-chaos-suite");
    super::project::create_project_command(&[
        "bft-sandbox-chaos-suite".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "bft-sandbox-chaos".to_string(),
        "--validators".to_string(),
        "10".to_string(),
        "--wasi-memory-mib".to_string(),
        "128".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate bft-sandbox-chaos bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("bft-sandbox-chaos/bft-sandbox-chaos-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("validator_count = 10")
            && toml_cfg.contains("linda_bft_hotstuff_quorum_certs")
            && toml_cfg.contains("linda_zipf_chaos_jepsen_campaigns"),
        "{toml_cfg}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "tamarin".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Tamarin Prover SDK");
    let tamarin_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.spthy")).unwrap();
    assert!(
        tamarin_sdk.contains("theory LindaApiSecurityProtocol")
            && tamarin_sdk.contains("lemma bearer_key_confidentiality:")
            && tamarin_sdk.contains("lemma injective_traceparent_request_authentication:"),
        "{tamarin_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("bft_chaos_{idx}"),
            "--template".to_string(),
            "bft-sandbox-chaos".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add bft-sandbox-chaos migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify bft-sandbox-chaos migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_fuzz_torture_bundle_z3_smtlib2_sdk_and_six_engine_migrations() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dest = tmp.path().join("fuzz-torture-svc");
    super::project::create_project_command(&[
        "fuzz-torture-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "fuzz-torture".to_string(),
        "--fuzz-iterations".to_string(),
        "256".to_string(),
        "--oracle-operations".to_string(),
        "8192".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate fuzz-torture bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("fuzz-torture/fuzz-metamorphic-torture-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("fuzz_iterations = 256")
            && toml_cfg.contains("linda_fuzz_campaign_runs")
            && toml_cfg.contains("linda_waf_evasion_regressions"),
        "{toml_cfg}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "z3".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate Z3 SMT-LIB2 SDK");
    let z3_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.smt2")).unwrap();
    assert!(
        z3_sdk.contains("(set-logic QF_LIA)")
            && z3_sdk.contains("rfc9112_no_cl_te_conflict")
            && z3_sdk.contains("(check-sat) ; expected: unsat"),
        "{z3_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("fuzz_torture_{idx}"),
            "--template".to_string(),
            "fuzz-torture".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add fuzz-torture migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify fuzz-torture migrations across 6 engines");
    assert_eq!(verified, 7);
}

#[test]
fn generates_resilience_torture_bundle_nusmv_sdk_and_six_engine_migrations() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dest = tmp.path().join("resilience-chaos-svc");
    super::project::create_project_command(&[
        "resilience-chaos-svc".to_string(),
        "--architecture".to_string(),
        "clean".to_string(),
        "--db".to_string(),
        "postgres".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("scaffold clean project");

    super::codegen::generate_command(&[
        "resilience-torture".to_string(),
        "--nodes".to_string(),
        "7".to_string(),
        "--operations".to_string(),
        "2048".to_string(),
        "--fault-rate".to_string(),
        "250".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate resilience-torture bundle");

    let toml_cfg =
        std::fs::read_to_string(dest.join("resilience-torture/resilience-chaos-policy.toml"))
            .unwrap();
    assert!(
        toml_cfg.contains("node_count = 7")
            && toml_cfg.contains("write_quorum = 4")
            && toml_cfg.contains("linda_chaos_campaign_runs")
            && toml_cfg.contains("linda_xa_inflight_recovery_decisions"),
        "{toml_cfg}"
    );

    let harness =
        std::fs::read_to_string(dest.join("resilience-torture/resilience_chaos_harness.rs"))
            .unwrap();
    assert!(
        harness.contains("UnifiedChaosResilienceCampaignRunner")
            && harness.contains("Windows10TimeTravelDebuggingChaosReplayPlan"),
        "{harness}"
    );

    let ps1 =
        std::fs::read_to_string(dest.join("resilience-torture/Configure-Win10TtdChaosReplay.ps1"))
            .unwrap();
    assert!(
        ps1.is_ascii() && ps1.contains("windbgx.exe -tt -accepteula -o"),
        "{ps1}"
    );

    super::codegen::generate_command(&[
        "sdk".to_string(),
        "--target".to_string(),
        "nusmv".to_string(),
        "--path".to_string(),
        dest.to_string_lossy().into_owned(),
    ])
    .expect("generate NuSMV model checker SDK");
    let nusmv_sdk = std::fs::read_to_string(dest.join("sdk/linda_api_client.smv")).unwrap();
    assert!(
        nusmv_sdk.contains("MODULE main")
            && nusmv_sdk.contains("CTLSPEC AG (committed -> AG committed)")
            && nusmv_sdk.contains("CTLSPEC AG (quorum_acks < write_quorum -> !committed)"),
        "{nusmv_sdk}"
    );

    for (idx, engine) in ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"]
        .iter()
        .enumerate()
    {
        super::migration::migrate_command(&[
            "add".to_string(),
            format!("resilience_chaos_{idx}"),
            "--template".to_string(),
            "resilience-chaos".to_string(),
            "--db".to_string(),
            (*engine).to_string(),
            "--path".to_string(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("add resilience-chaos migration");
    }
    let verified = super::migration::verify_migrations_dir(&dest.join("migrations"))
        .expect("verify resilience-chaos migrations across 6 engines");
    assert_eq!(verified, 7);
}
