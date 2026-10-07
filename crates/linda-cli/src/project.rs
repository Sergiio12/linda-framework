use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(super) const DEFAULT_SERVER_PORT: u16 = 8080;
pub(super) const DEFAULT_RUST_EDITION: &str = "2024";

const VALID_STARTERS: &[&str] = &[
    "web",
    "data",
    "data-sqlx",
    "security",
    "actuator",
    "actuator-sqlx",
    "validation",
    "test",
];

pub(super) fn create_project_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let Some(name) = arguments.first() else {
        return Err(input_error("`new` requires a project name"));
    };
    validate_project_name(name)?;

    let mut starters = vec!["web".to_owned()];
    let mut explicit_path = None;
    let mut index = 1;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--starters" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--starters` requires a comma-separated list"))?;
                starters = parse_starters(value)?;
            }
            "--path" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                explicit_path = Some(PathBuf::from(value));
            }
            option => return Err(input_error(format!("unexpected option `{option}`"))),
        }
        index += 1;
    }

    let destination = match explicit_path {
        Some(path) => path,
        None => std::env::current_dir()?.join(name),
    };
    scaffold_project(name, &destination, &starters)?;
    println!(
        "Created Linda application `{name}` at {}",
        destination.display()
    );
    println!("Next: cd {} && cargo run", destination.display());
    Ok(())
}

pub(super) fn parse_starters(value: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let mut starters: Vec<String> = Vec::new();
    for starter in value
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if !VALID_STARTERS.contains(&starter) {
            return Err(input_error(format!(
                "unknown starter `{starter}` (available: {})",
                VALID_STARTERS.join(", ")
            )));
        }
        if !starters.iter().any(|selected| selected.as_str() == starter) {
            starters.push(starter.to_owned());
        }
    }
    Ok(starters)
}

pub(super) fn validate_project_name(name: &str) -> Result<(), Box<dyn Error>> {
    let mut characters = name.chars();
    let valid_first = characters
        .next()
        .is_some_and(|character| character.is_ascii_alphanumeric());
    if !valid_first
        || !characters.all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
    {
        return Err(input_error(concat!(
            "project names must start with an ASCII letter or digit and contain only ",
            "letters, digits, `-` or `_`",
        )));
    }
    Ok(())
}

pub(super) fn validate_project_metadata(
    version: &str,
    description: &str,
) -> Result<(), Box<dyn Error>> {
    if version.len() > 32 {
        return Err(input_error("project version must be 32 characters or fewer"));
    }
    let version_parts = version.split('.').collect::<Vec<_>>();
    let valid_version = version_parts.len() == 3
        && version_parts.iter().all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0'))
        });
    if !valid_version {
        return Err(input_error(
            "project version must use numeric semantic version format, such as `0.1.0`",
        ));
    }
    if description.chars().count() > 200 {
        return Err(input_error("project description must be 200 characters or fewer"));
    }
    if description.chars().any(|character| character.is_control()) {
        return Err(input_error("project description must be a single line of text"));
    }
    Ok(())
}

pub(super) fn validate_rust_edition(edition: &str) -> Result<(), Box<dyn Error>> {
    if !matches!(edition, "2021" | "2024") {
        return Err(input_error("Rust edition must be either `2021` or `2024`"));
    }
    Ok(())
}

pub(super) fn validate_server_port(port: u16) -> Result<(), Box<dyn Error>> {
    if port == 0 {
        return Err(input_error("server port must be between 1 and 65535"));
    }
    Ok(())
}

pub(super) fn local_linda_package_path() -> Option<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|directory| directory.join("crates/linda"))
        .find(|package| package.join("Cargo.toml").is_file())
}

pub(super) fn linda_dependency_source() -> String {
    let local_path = local_linda_package_path();
    linda_dependency_source_for(local_path.as_deref())
}

fn linda_dependency_source_for(local_path: Option<&Path>) -> String {
    match local_path {
        Some(path) => {
            let normalized_path = path.to_string_lossy().replace('\\', "/");
            format!("path = \"{}\"", toml_string(&normalized_path))
        }
        None => format!("version = \"{}\"", env!("CARGO_PKG_VERSION")),
    }
}

pub(super) fn toml_string(value: &str) -> String {
    use std::fmt::Write as _;

    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\u{0008}' => escaped.push_str("\\b"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\u{000C}' => escaped.push_str("\\f"),
            '\r' => escaped.push_str("\\r"),
            '\u{0000}'..='\u{001F}' | '\u{007F}' => {
                write!(&mut escaped, "\\u{:04X}", character as u32)
                    .expect("writing to a String cannot fail");
            }
            character => escaped.push(character),
        }
    }
    escaped
}

pub(super) fn scaffold_project(
    name: &str,
    destination: &Path,
    starters: &[String],
) -> io::Result<()> {
    scaffold_project_with_options(
        name,
        destination,
        starters,
        "0.1.0",
        "",
        DEFAULT_RUST_EDITION,
        DEFAULT_SERVER_PORT,
    )
}

pub(super) fn scaffold_project_with_metadata(
    name: &str,
    destination: &Path,
    starters: &[String],
    version: &str,
    description: &str,
) -> io::Result<()> {
    scaffold_project_with_options(
        name,
        destination,
        starters,
        version,
        description,
        DEFAULT_RUST_EDITION,
        DEFAULT_SERVER_PORT,
    )
}

pub(super) fn scaffold_project_with_options(
    name: &str,
    destination: &Path,
    starters: &[String],
    version: &str,
    description: &str,
    edition: &str,
    server_port: u16,
) -> io::Result<()> {
    validate_project_metadata(version, description).map_err(|error| {
        io::Error::new(io::ErrorKind::InvalidInput, error.to_string())
    })?;
    validate_rust_edition(edition).map_err(|error| {
        io::Error::new(io::ErrorKind::InvalidInput, error.to_string())
    })?;
    validate_server_port(server_port).map_err(|error| {
        io::Error::new(io::ErrorKind::InvalidInput, error.to_string())
    })?;
    if destination.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "project destination must not be empty",
        ));
    }
    if destination.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("destination `{}` already exists", destination.display()),
        ));
    }
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(destination)?;
    fs::create_dir(destination.join("src"))?;
    let feature_list = starters
        .iter()
        .map(|starter| format!("\"{starter}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let has_sqlx_data = starters
        .iter()
        .any(|starter| matches!(starter.as_str(), "data-sqlx" | "actuator-sqlx"));
    let local_linda_path = local_linda_package_path();
    let linda_source = linda_dependency_source_for(local_linda_path.as_deref());
    let description_line = if description.is_empty() {
        String::new()
    } else {
        format!("description = \"{}\"\n", toml_string(description))
    };
    let cargo_toml = format!(
        r#"[package]
name = "{name}"
version = "{version}"
edition = "{edition}"
{description_line}
[dependencies]
linda = {{ {linda_source}, default-features = false, features = [{feature_list}] }}

[workspace]
"#
    );
    fs::write(destination.join("Cargo.toml"), cargo_toml)?;
    fs::write(destination.join("src/main.rs"), project_main(starters, server_port))?;
    if has_sqlx_data {
        let migrations = destination.join("migrations");
        fs::create_dir(&migrations)?;
        fs::write(
            migrations.join("1_create_generated_records.sql"),
            "CREATE TABLE generated_records (id INTEGER PRIMARY KEY, value TEXT NOT NULL);\n",
        )?;
    }
    let mut application_config = format!(
        "[application]\nname = \"{name}\"\n\n[server]\naddress = \"0.0.0.0:{server_port}\"\n"
    );
    if has_sqlx_data {
        application_config.push_str("\n[database]\nurl = \"sqlite::memory:\"\n");
    }
    fs::write(destination.join("application.toml"), application_config)?;
    fs::write(
        destination.join("application-dev.toml"),
        "[application]\nprofile = \"dev\"\n\n[logging]\nlevel = \"debug\"\n",
    )?;
    fs::write(destination.join(".gitignore"), "/target\n.env\n")?;
    let mut readme = format!(
        "# {name}\n\nProyecto generado con `cargo-linda`.\n\n\
Ejecuta con `cargo run` o usa `cargo linda run` para reiniciar al cambiar el código.\n"
    );
    if !description.is_empty() {
        readme.push_str(&format!("\n{description}\n"));
    }
    if starters.iter().any(|starter| {
        matches!(
            starter.as_str(),
            "web" | "validation" | "test" | "actuator" | "actuator-sqlx"
        )
    }) {
        readme.push_str(&format!(
            "\nEl servidor HTTP usa `0.0.0.0:{server_port}` por defecto; \
             cambia `server.address` en `application.toml` para ajustarlo.\n"
        ));
    }
    if local_linda_path.is_some() {
        readme.push_str(
            "\nEste proyecto depende del crate Linda en el checkout local donde se ejecutó el generador. Conserva ese checkout y su ruta para compilarlo.\n",
        );
    }
    if starters.iter().any(|starter| starter == "data") && !has_sqlx_data {
        readme.push_str(
            "\nLa aplicación guarda y recupera un registro de ejemplo con un repositorio en memoria; los datos no persisten entre ejecuciones.\n",
        );
    }
    if has_sqlx_data {
        readme.push_str(concat!(
            "\nSQLx usa `database.url` de `application.toml` ",
            "(por defecto `sqlite::memory:`); `LINDA_DATABASE_URL` lo sobrescribe. ",
            "La aplicación ejecuta al arrancar las migraciones de `migrations/` ",
            "y después guarda y lee un registro con `SqliteRepository`.\n",
        ));
    }
    if starters
        .iter()
        .any(|starter| starter.as_str() == "actuator-sqlx")
    {
        readme.push_str("El health check de Actuator comprueba la base de datos configurada.\n");
    }
    if starters.iter().any(|starter| starter == "validation") {
        readme.push_str(
            "El starter `validation` habilita `#[derive(linda::Validate)]`, `ValidatedJson` y errores HTTP RFC 9457.\n",
        );
    }
    fs::write(destination.join("README.md"), readme)?;
    if starters.iter().any(|starter| starter == "test") {
        let tests_directory = destination.join("tests");
        fs::create_dir(&tests_directory)?;
        fs::write(
            tests_directory.join("generated_app.rs"),
            test_starter_source(),
        )?;
    }
    Ok(())
}

fn test_starter_source() -> &'static str {
    r#"use linda::test::{assert_status, response_text, TestClient};
use linda::web::{StatusCode, WebApplication};

#[linda::linda_web_test]
async fn generated_route_is_accessible_in_process() -> Result<(), Box<dyn std::error::Error>> {
    let application = WebApplication::new().get("/example", || async { "test starter ready" });
    let client = TestClient::new(application.router());
    let response = client.get("/example").await?;
    assert_status(&response, StatusCode::OK);
    assert_eq!(response_text(response).await?, "test starter ready");
    Ok(())
}
"#
}

fn project_main(starters: &[String], server_port: u16) -> String {
    let has_sqlx_actuator = starters
        .iter()
        .any(|starter| starter.as_str() == "actuator-sqlx");
    let has_sqlx_data = starters
        .iter()
        .any(|starter| matches!(starter.as_str(), "data-sqlx" | "actuator-sqlx"));
    let has_actuator = has_sqlx_actuator
        || starters
            .iter()
            .any(|starter| starter.as_str() == "actuator");
    let has_web = has_actuator
        || starters
            .iter()
            .any(|starter| matches!(starter.as_str(), "web" | "validation" | "test"));
    let has_in_memory_data = starters.iter().any(|starter| starter == "data") && !has_sqlx_data;
    let mut source = String::from("use linda::linda_application;\nuse linda::core::Environment;\n");
    if has_in_memory_data {
        source.push_str(
            r#"use linda::data::{InMemoryRepository, Repository};

#[derive(Clone, linda::Repository)]
struct GeneratedRecord {
    id: i64,
    value: String,
}

"#,
        );
    }
    if has_sqlx_data {
        source.push_str(
            r#"use linda::data::{
    Entity, Repository, SqliteRecord, SqliteRow, SqliteRowExt, SqliteValue, SqlxError,
};

struct GeneratedRecord {
    id: i64,
    value: String,
}

impl Entity<i64> for GeneratedRecord {
    fn id(&self) -> i64 {
        self.id
    }
}

impl SqliteRecord<i64> for GeneratedRecord {
    const TABLE_NAME: &'static str = "generated_records";
    const COLUMNS: &'static [&'static str] = &["value"];

    fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {
        Ok(Self {
            id: row.try_get("id")?,
            value: row.try_get("value")?,
        })
    }

    fn sqlite_values(&self) -> Vec<SqliteValue> {
        vec![self.value.clone().into()]
    }
}

"#,
        );
    }
    source.push_str(
        r#"#[linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let profiles = if std::env::var_os("LINDA_PROFILE").is_some() {
        Vec::new()
    } else {
        vec![String::from("dev")]
    };
    let environment = Environment::from_directory(".", profiles)?;
"#,
    );
    if has_in_memory_data {
        source.push_str(
            r#"    let repository = linda::data::InMemoryRepository::<GeneratedRecord, i64>::new();
    repository
        .save(GeneratedRecord {
            id: 1,
            value: "generated starter record".to_owned(),
        })
        .await?;
    let _records = repository.find_all().await?;
"#,
        );
    }
    if has_sqlx_data {
        source.push_str(
            r#"    let database_url = environment.get_or("database.url", "sqlite::memory:");
    let database = linda::data::SqliteDatabase::connect(&database_url, 5).await?;
    database.run_migrations("migrations").await?;
    let repository = linda::data::SqliteRepository::<GeneratedRecord, i64>::new(
        database.clone(),
    )?;
    repository
        .save(GeneratedRecord {
            id: 1,
            value: "generated starter record".to_owned(),
        })
        .await?;
    let _records = repository.find_all().await?;
"#,
        );
    }
    if has_web {
        source.push_str(
            r#"    let router = linda::web::Router::new()
        .route("/", linda::web::get(|| async { "Linda is ready" }));
"#,
        );
        if has_sqlx_actuator {
            source.push_str(
                r#"    let actuator = linda::Actuator::new()
        .with_health_check(linda::SqliteHealthCheck::new(database.clone()))?;
    let router = router.merge(actuator.router());
"#,
            );
        } else if has_actuator {
            source.push_str("    let router = router.merge(linda::Actuator::new().router());\n");
        }
        source.push_str(&format!(
            r#"    let address: std::net::SocketAddr = environment
        .get_or("server.address", "0.0.0.0:{server_port}")
        .parse()?;
    linda::WebApplication::from_router(router).serve(address).await?;
    Ok(())
}}
"#
        ));
    } else {
        source.push_str(
            r#"    let context = linda::core::ApplicationContext::new(environment);
    context.start()?;
    println!("Linda application context started");
    Ok(())
}
"#,
        );
    }
    source
}
