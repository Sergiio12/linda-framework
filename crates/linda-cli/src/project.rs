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
    "data-postgres",
    "data-mysql",
    "data-mariadb",
    "data-mssql",
    "data-oracle",
    "security",
    "actuator",
    "actuator-sqlx",
    "actuator-postgres",
    "actuator-mysql",
    "actuator-mariadb",
    "actuator-mssql",
    "actuator-oracle",
    "validation",
    "test",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DatabaseBackend {
    Sqlite,
    Postgres,
    MySql,
    MariaDb,
    Mssql,
    Oracle,
}

impl DatabaseBackend {
    pub(super) fn from_starter(starter: &str) -> Option<Self> {
        match starter {
            "data-sqlx" | "actuator-sqlx" => Some(Self::Sqlite),
            "data-postgres" | "actuator-postgres" => Some(Self::Postgres),
            "data-mysql" | "actuator-mysql" => Some(Self::MySql),
            "data-mariadb" | "actuator-mariadb" => Some(Self::MariaDb),
            "data-mssql" | "actuator-mssql" => Some(Self::Mssql),
            "data-oracle" | "actuator-oracle" => Some(Self::Oracle),
            _ => None,
        }
    }

    pub(super) fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "sqlite" | "sqlite3" | "sqlx" => Some(Self::Sqlite),
            "postgres" | "postgresql" | "pg" => Some(Self::Postgres),
            "mysql" => Some(Self::MySql),
            "mariadb" | "maria" => Some(Self::MariaDb),
            "mssql" | "sqlserver" | "sql-server" => Some(Self::Mssql),
            "oracle" | "oraclesql" | "oracle-sql" => Some(Self::Oracle),
            _ => None,
        }
    }

    pub(super) const fn slug(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
            Self::MySql => "mysql",
            Self::MariaDb => "mariadb",
            Self::Mssql => "mssql",
            Self::Oracle => "oracle",
        }
    }

    pub(super) const fn data_starter(self) -> &'static str {
        match self {
            Self::Sqlite => "data-sqlx",
            Self::Postgres => "data-postgres",
            Self::MySql => "data-mysql",
            Self::MariaDb => "data-mariadb",
            Self::Mssql => "data-mssql",
            Self::Oracle => "data-oracle",
        }
    }

    pub(super) const fn actuator_starter(self) -> &'static str {
        match self {
            Self::Sqlite => "actuator-sqlx",
            Self::Postgres => "actuator-postgres",
            Self::MySql => "actuator-mysql",
            Self::MariaDb => "actuator-mariadb",
            Self::Mssql => "actuator-mssql",
            Self::Oracle => "actuator-oracle",
        }
    }

    pub(super) const fn health_check_type(self) -> &'static str {
        match self {
            Self::Sqlite => "SqliteHealthCheck",
            Self::Postgres => "PostgresHealthCheck",
            Self::MySql => "MySqlHealthCheck",
            Self::MariaDb => "MariaDbHealthCheck",
            Self::Mssql => "MssqlHealthCheck",
            Self::Oracle => "OracleHealthCheck",
        }
    }

    pub(super) fn default_url(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite::memory:",
            Self::Postgres => "postgres://linda:linda@localhost:5432/linda",
            Self::MySql => "mysql://linda:linda@localhost:3306/linda",
            Self::MariaDb => "mariadb://linda:linda@localhost:3306/linda",
            Self::Mssql => {
                "mssql://sa:LindaDev_2026!@localhost:1433/linda?trustServerCertificate=true"
            }
            Self::Oracle => "oracle://linda:linda@localhost:1521/FREEPDB1",
        }
    }

    pub(super) fn migration(self) -> &'static str {
        match self {
            Self::Sqlite => {
                "CREATE TABLE generated_records (id INTEGER PRIMARY KEY, value TEXT NOT NULL);\n"
            }
            Self::Postgres => {
                "CREATE TABLE generated_records (id VARCHAR(512) COLLATE \"C\" NOT NULL PRIMARY KEY, payload TEXT NOT NULL);\n"
            }
            Self::MySql => {
                "CREATE TABLE generated_records (id VARBINARY(512) NOT NULL PRIMARY KEY, payload LONGTEXT NOT NULL) ENGINE=InnoDB;\n"
            }
            Self::MariaDb => {
                "CREATE TABLE IF NOT EXISTS `generated_records` (`id` VARBINARY(512) NOT NULL PRIMARY KEY, `payload` LONGTEXT NOT NULL CHECK (JSON_VALID(`payload`))) ENGINE=InnoDB;\n"
            }
            Self::Mssql => {
                "IF OBJECT_ID(N'[generated_records]', N'U') IS NULL CREATE TABLE [generated_records] ([id] NVARCHAR(512) NOT NULL PRIMARY KEY, [payload] NVARCHAR(MAX) NOT NULL CHECK (ISJSON([payload]) = 1));\nGO\n"
            }
            Self::Oracle => {
                "BEGIN EXECUTE IMMEDIATE 'CREATE TABLE \"generated_records\" (\"id\" VARCHAR2(512 CHAR) PRIMARY KEY, \"payload\" CLOB NOT NULL CHECK (\"payload\" IS JSON))'; EXCEPTION WHEN OTHERS THEN IF SQLCODE != -955 THEN RAISE; END IF; END;\n/\n"
            }
        }
    }

    pub(super) fn local_compose_file(self) -> Option<&'static str> {
        match self {
            Self::Sqlite => None,
            Self::Postgres => Some(
                r#"services:
  db:
    image: postgres:17-alpine
    environment:
      POSTGRES_DB: linda
      POSTGRES_USER: linda
      POSTGRES_PASSWORD: linda
    ports:
      - "5432:5432"
    volumes:
      - postgres_data:/var/lib/postgresql/data
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U linda -d linda"]
      interval: 5s
      timeout: 3s
      retries: 10
volumes:
  postgres_data:
"#,
            ),
            Self::MySql => Some(
                r#"services:
  db:
    image: mysql:8.4
    environment:
      MYSQL_DATABASE: linda
      MYSQL_USER: linda
      MYSQL_PASSWORD: linda
      MYSQL_ROOT_PASSWORD: local-root-password
    ports:
      - "3306:3306"
    volumes:
      - mysql_data:/var/lib/mysql
    healthcheck:
      test: ["CMD-SHELL", "mysqladmin ping -h localhost -u$$MYSQL_USER -p$$MYSQL_PASSWORD"]
      interval: 5s
      timeout: 5s
      retries: 20
volumes:
  mysql_data:
"#,
            ),
            Self::MariaDb => Some(
                r#"services:
  db:
    image: mariadb:11.4
    environment:
      MARIADB_DATABASE: linda
      MARIADB_USER: linda
      MARIADB_PASSWORD: linda
      MARIADB_ROOT_PASSWORD: local-root-password
    ports:
      - "3306:3306"
    volumes:
      - mariadb_data:/var/lib/mysql
    healthcheck:
      test: ["CMD", "healthcheck.sh", "--connect", "--innodb_initialized"]
      interval: 5s
      timeout: 5s
      retries: 20
volumes:
  mariadb_data:
"#,
            ),
            Self::Mssql => Some(
                r#"services:
  db:
    image: mcr.microsoft.com/mssql/server:2022-latest
    environment:
      ACCEPT_EULA: "Y"
      MSSQL_SA_PASSWORD: "LindaDev_2026!"
    ports:
      - "1433:1433"
    volumes:
      - mssql_data:/var/opt/mssql
volumes:
  mssql_data:
"#,
            ),
            Self::Oracle => Some(
                r#"services:
  db:
    image: gvenzl/oracle-free:23-slim
    environment:
      ORACLE_PASSWORD: "linda"
      APP_USER: "linda"
      APP_USER_PASSWORD: "linda"
    ports:
      - "1521:1521"
    volumes:
      - oracle_data:/opt/oracle/oradata
volumes:
  oracle_data:
"#,
            ),
        }
    }
}

fn validate_database_starters(starters: &[String]) -> Result<(), Box<dyn Error>> {
    let mut selected_backend: Option<DatabaseBackend> = None;
    for backend in starters
        .iter()
        .filter_map(|starter| DatabaseBackend::from_starter(starter))
    {
        if selected_backend.is_some_and(|selected| selected != backend) {
            return Err(input_error(
                "select only one SQL database backend: SQLite, PostgreSQL, MySQL, MariaDB, MSSQL, or Oracle",
            ));
        }
        selected_backend = Some(backend);
    }
    Ok(())
}

/// Whether the project gets an application context, which is what the actuator
/// starters imply: those projects register configuration properties and serve
/// `/actuator`, so the standard auto-configurations have a context to land in.
fn has_actuator_starter(starters: &[String]) -> bool {
    starters.iter().any(|starter| {
        matches!(
            starter.as_str(),
            "actuator"
                | "actuator-sqlx"
                | "actuator-postgres"
                | "actuator-mysql"
                | "actuator-mariadb"
                | "actuator-mssql"
                | "actuator-oracle"
        )
    })
}

fn selected_database_backend(starters: &[String]) -> Option<DatabaseBackend> {
    starters
        .iter()
        .find_map(|starter| DatabaseBackend::from_starter(starter))
}

pub(super) fn create_project_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let Some(name) = arguments.first() else {
        return Err(input_error("`new` requires a project name"));
    };
    validate_project_name(name)?;

    let mut starters = vec!["web".to_owned()];
    let mut explicit_path = None;
    let mut architecture = crate::clean_scaffold::ArchitectureStyle::Minimal;
    let mut db_shorthand: Option<String> = None;
    let mut custom_db_url: Option<String> = None;
    let mut server_port = DEFAULT_SERVER_PORT;
    let mut write_dotenv = false;
    let mut with_dbeaver = false;
    let mut with_agents = false;
    let mut source_mode: Option<String> = None;
    let mut linda_path: Option<PathBuf> = None;
    let mut git_url: Option<String> = None;
    let mut git_branch: Option<String> = None;
    let mut git_tag: Option<String> = None;
    let mut used_extended_flags = false;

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
            "--architecture" | "--arch" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--architecture` requires `clean` or `minimal`"))?;
                architecture = crate::clean_scaffold::ArchitectureStyle::parse(value)?;
                used_extended_flags = true;
            }
            "--db" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--db` requires a database engine"))?;
                db_shorthand = Some(value.clone());
                used_extended_flags = true;
            }
            "--db-url" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--db-url` requires a connection URL"))?;
                custom_db_url = Some(value.clone());
                used_extended_flags = true;
            }
            "--port" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--port` requires a TCP port"))?;
                server_port = value
                    .parse::<u16>()
                    .map_err(|_| input_error(format!("invalid TCP port `{value}`")))?;
                used_extended_flags = true;
            }
            "--with-env" => {
                write_dotenv = true;
                used_extended_flags = true;
            }
            "--dbeaver" => {
                with_dbeaver = true;
                used_extended_flags = true;
            }
            "--agents" => {
                with_agents = true;
                used_extended_flags = true;
            }
            "--source" => {
                index += 1;
                let value = arguments.get(index).ok_or_else(|| {
                    input_error("`--source` requires `auto`, `git`, `crates-io`, or `path`")
                })?;
                source_mode = Some(value.clone());
                used_extended_flags = true;
            }
            "--git-url" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--git-url` requires a repository URL"))?;
                git_url = Some(value.clone());
                used_extended_flags = true;
            }
            "--git-branch" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--git-branch` requires a branch name"))?;
                git_branch = Some(value.clone());
                used_extended_flags = true;
            }
            "--git-tag" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--git-tag` requires a tag name"))?;
                git_tag = Some(value.clone());
                used_extended_flags = true;
            }
            "--linda-path" => {
                index += 1;
                let value = arguments.get(index).ok_or_else(|| {
                    input_error("`--linda-path` requires a path to `crates/linda`")
                })?;
                linda_path = Some(PathBuf::from(value));
                used_extended_flags = true;
            }
            option => return Err(input_error(format!("unexpected option `{option}`"))),
        }
        index += 1;
    }

    if let Some(db) = &db_shorthand {
        crate::clean_scaffold::apply_db_shorthand(&mut starters, db)?;
    }

    let destination = match explicit_path {
        Some(path) => path,
        None => std::env::current_dir()?.join(name),
    };
    if used_extended_flags {
        let dependency_source = crate::clean_scaffold::DependencySource::from_cli_flags(
            source_mode.as_deref(),
            linda_path,
            git_url,
            git_branch,
            git_tag,
        )?;
        let req = crate::clean_scaffold::ScaffoldRequest {
            name: name.clone(),
            destination: destination.clone(),
            starters,
            version: "0.1.0".to_owned(),
            description: String::new(),
            edition: DEFAULT_RUST_EDITION.to_owned(),
            server_port,
            architecture,
            dependency_source,
            custom_db_url,
            write_dotenv,
            with_dbeaver,
            with_agents,
            allow_existing_dir: false,
        };
        crate::clean_scaffold::scaffold_clean_or_minimal(&req)?;
    } else {
        scaffold_project(name, &destination, &starters)?;
    }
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
    validate_database_starters(&starters)?;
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
        return Err(input_error(
            "project version must be 32 characters or fewer",
        ));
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
        return Err(input_error(
            "project description must be 200 characters or fewer",
        ));
    }
    if description.chars().any(|character| character.is_control()) {
        return Err(input_error(
            "project description must be a single line of text",
        ));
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

#[allow(dead_code)]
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
    validate_project_metadata(version, description)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
    validate_rust_edition(edition)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
    validate_database_starters(starters)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
    validate_server_port(server_port)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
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
    let database_backend = selected_database_backend(starters);
    let database_serde_dependency = if matches!(
        database_backend,
        Some(DatabaseBackend::Postgres)
            | Some(DatabaseBackend::MySql)
            | Some(DatabaseBackend::MariaDb)
            | Some(DatabaseBackend::Mssql)
            | Some(DatabaseBackend::Oracle)
    ) {
        "serde = { version = \"1\", features = [\"derive\"] }\n"
    } else {
        ""
    };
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
{database_serde_dependency}
[workspace]
"#
    );
    fs::write(destination.join("Cargo.toml"), cargo_toml)?;
    fs::write(
        destination.join("src/main.rs"),
        project_main(starters, server_port),
    )?;
    if let Some(backend) = database_backend {
        let migrations = destination.join("migrations");
        fs::create_dir(&migrations)?;
        fs::write(
            migrations.join("1_create_generated_records.sql"),
            backend.migration(),
        )?;
        if let Some(compose_file) = backend.local_compose_file() {
            fs::write(destination.join("compose.yaml"), compose_file)?;
        }
    }
    let mut application_config = format!(
        "[application]\nname = \"{name}\"\n\n[server]\naddress = \"0.0.0.0:{server_port}\"\n"
    );
    if let Some(backend) = database_backend {
        application_config.push_str(&format!(
            "\n[database]\nurl = \"{}\"\n",
            toml_string(backend.default_url())
        ));
    }
    if has_actuator_starter(starters) {
        // The table is only meaningful where a context exists to read it: that is
        // the project the standard auto-configurations run in.
        application_config.push_str(
            r#"
[cache]
# Rules the caches of this application start from. `CacheAutoConfiguration`
# builds the manager from this table, `/actuator/configprops` shows it the way
# it is written here, and `/actuator/caches` reports the entries and counters.
# Uncomment `sweep-interval` to have `linda.cache-sweep` drop expired entries on
# a cadence (`/actuator/jobs` lists the job). Add `[cache.names.<name>]` tables
# to give one cache its own `ttl`, `max-entries`, or `sync`.
default-ttl = "30s"
max-entries = 64

# Dónde viven los endpoints y cuáles se sirven. Sin esta tabla, todos cuelgan de
# `/actuator` y responden; con ella puedes moverlos (`base-path`) o servir solo
# unos pocos (`exposure.include`, `exposure.exclude`, con `*` como comodín y la
# exclusión ganando a la inclusión). El índice, en la raíz del base-path, siempre
# responde y lista lo que existe aunque esté desactivado.
#[management.endpoints.web]
#base-path = "/manage"
#exposure.include = "health,info,metrics,prometheus"
#exposure.exclude = "env"

# Las métricas se leen por series: `management.metrics.tags.*` añade etiquetas
# comunes a todas las medidas —así un scrape dice de qué instancia viene el número
# sin tocar el código— y `/actuator/metrics/{nombre}?tag=clave:valor` acota la
# lectura a las series que llevan esa etiqueta. `max-uri-tags` decide cuántas
# plantillas de ruta distintas distinguen las métricas HTTP (0 deja fuera `uri`).
# El registro es un bean: `context.get::<MetricsRegistry>()` mide desde cualquier
# parte de la aplicación y el actuator sirve esas mismas series.
#[management.metrics.tags]
#instance = "app-1"
#
#[management.metrics.web.server]
#max-uri-tags = 100

# El planificador también se ajusta sin recompilar. Además de las claves
# globales, `scheduling.jobs.<nombre>` reprograma un trabajo registrado campo a
# campo (`fixed-rate`, `fixed-delay`, `cron`, `zone`, `initial-delay`,
# `max-attempts`, `backoff`, `backoff-multiplier`) y `enabled = false` lo
# cancela; `/actuator/jobs` dice la cadencia en vigor, si la fijó la
# configuración, y cuántos intentos recibe una ejecución que falla. `zone` lee la
# expresión en un offset fijo, así que las 08:30 de Madrid son las 06:30 UTC.
#[scheduling]
#drain-timeout = "2s"
#
#[scheduling.jobs.nightly]
#cron = "0 30 6 * * MON-FRI"
#zone = "+02:00"
#max-attempts = 3
#backoff = "1m"
"#,
        );
    }
    fs::write(destination.join("application.toml"), application_config)?;
    // Actuator projects call `context.watch_configuration`, so the dev profile can
    // turn the scheduled reload on: the interval lives next to the files it reads.
    let watcher_starter = starters.iter().any(|starter| {
        matches!(
            starter.as_str(),
            "actuator"
                | "actuator-sqlx"
                | "actuator-postgres"
                | "actuator-mysql"
                | "actuator-mariadb"
                | "actuator-mssql"
                | "actuator-oracle"
        )
    });
    let mut dev_config = String::new();
    if watcher_starter {
        dev_config.push_str("configuration.refresh-interval = \"5s\"\n\n");
    }
    dev_config.push_str("[application]\nprofile = \"dev\"\n\n[logging]\nlevel = \"debug\"\n");
    fs::write(destination.join("application-dev.toml"), dev_config)?;
    fs::write(
        destination.join(".gitignore"),
        "/target\n.env\n*.db\n*.db-*\n",
    )?;
    // `.env` is ignored by Git, so the project ships the names as an example and
    // nobody has to guess what the application reads or commits a value by mistake.
    fs::write(
        destination.join(".env.example"),
        dotenv_example(database_backend, server_port),
    )?;
    let mut readme = format!(
        "# {name}\n\nProyecto generado con `cargo-linda`.\n\n\
Ejecuta con `cargo run` o usa `cargo linda run` para reiniciar al cambiar el código.\n"
    );
    if !description.is_empty() {
        readme.push_str(&format!("\n{description}\n"));
    }
    readme.push_str(
        "\nEl logging se configura con `logging.level.*` (por ejemplo \
         `logging.level.root = \"warn\"`), o con `[logging] level` como \
         atajo del nivel por defecto; con el starter de actuator puedes \
         cambiarlo en caliente desde `/actuator/loggers`. Con \
         `logging.file.name` (y `logging.file.max-size`, `max-files`) cada \
         línea se copia además a un archivo que rota por tamaño.\n",
    );
    if starters.iter().any(|starter| {
        matches!(
            starter.as_str(),
            "web"
                | "validation"
                | "test"
                | "actuator"
                | "actuator-sqlx"
                | "actuator-postgres"
                | "actuator-mysql"
                | "actuator-mariadb"
                | "actuator-mssql"
                | "actuator-oracle"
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
    if starters.iter().any(|starter| starter == "data") && database_backend.is_none() {
        readme.push_str(
            "\nLa aplicación guarda y recupera un registro de ejemplo con un repositorio en memoria; los datos no persisten entre ejecuciones.\n",
        );
    }
    if let Some(backend) = database_backend {
        let database_readme = match backend {
            DatabaseBackend::Sqlite => concat!(
                "\nSQLx usa `database.url` de `application.toml` ",
                "(por defecto `sqlite::memory:`); `LINDA_DATABASE_URL` lo sobrescribe. ",
                "La aplicación ejecuta al arrancar las migraciones de `migrations/` ",
                "y guarda y lee un registro con `SqliteRepository`.\n",
            ),
            DatabaseBackend::Postgres => concat!(
                "\nSQLx se conecta a PostgreSQL usando `database.url` de ",
                "`application.toml`; `LINDA_DATABASE_URL` permite apuntar a una ",
                "instancia externa. La aplicación ejecuta las migraciones y ",
                "guarda/lee el ejemplo con `PostgresJsonRepository` dentro de un ",
                "método `#[transactional]`.\n",
            ),
            DatabaseBackend::MySql => concat!(
                "\nSQLx se conecta a MySQL usando `database.url` de ",
                "`application.toml`; `LINDA_DATABASE_URL` permite apuntar a una ",
                "instancia externa. La aplicación ejecuta las migraciones y ",
                "guarda/lee el ejemplo con `MySqlJsonRepository` dentro de un ",
                "método `#[transactional]`.\n",
            ),
            DatabaseBackend::MariaDb => concat!(
                "\nLinda se conecta a MariaDB usando `database.url` de ",
                "`application.toml`; `LINDA_DATABASE_URL` permite apuntar a una ",
                "instancia externa con `MariaDbJsonRepository` y `#[transactional]`.\n",
            ),
            DatabaseBackend::Mssql => concat!(
                "\nLinda se conecta a Microsoft SQL Server (MSSQL) usando `database.url` de ",
                "`application.toml` (URI o ADO.NET/SSPI en Windows 10) con `MssqlJsonRepository` y `#[transactional]`.\n",
            ),
            DatabaseBackend::Oracle => concat!(
                "\nLinda se conecta a Oracle Database usando `database.url` de ",
                "`application.toml` con `OracleJsonRepository`, `#[transactional]` y compatibilidad DBeaver.\n",
            ),
        };
        readme.push_str(database_readme);
        if backend.local_compose_file().is_some() {
            readme.push_str(
                "El archivo `compose.yaml` permite iniciar una base local con `docker compose up -d db`; las credenciales son solo para desarrollo.\n",
            );
        }
    }
    if starters.iter().any(|starter| {
        matches!(
            starter.as_str(),
            "actuator-sqlx"
                | "actuator-postgres"
                | "actuator-mysql"
                | "actuator-mariadb"
                | "actuator-mssql"
                | "actuator-oracle"
        )
    }) {
        readme.push_str("El health check de Actuator comprueba la base de datos configurada.\n");
    }
    // Only a web project serves the actuator, so the reload endpoint is worth
    // documenting exactly where it is reachable.
    let serves_actuator = starters.iter().any(|starter| starter.as_str() == "web")
        && starters.iter().any(|starter| {
            matches!(
                starter.as_str(),
                "actuator"
                    | "actuator-sqlx"
                    | "actuator-postgres"
                    | "actuator-mysql"
                    | "actuator-mariadb"
                    | "actuator-mssql"
                    | "actuator-oracle"
            )
        });
    if serves_actuator {
        readme.push_str(
            "\n`POST /actuator/refresh` relee `application.toml` (y los ficheros de \
             perfil activos) sin reiniciar: devuelve lo que cambió, re-enlaza el struct \
             de configuración y publica un evento que puedes escuchar para reaccionar.\n",
        );
    }
    if has_actuator_starter(starters) {
        readme.push_str(
            "\nEl arranque aplica las auto-configuraciones estándar: la tabla `[cache]` de \
             `application.toml` construye el gestor de cachés (`/actuator/caches`, con \
             `sync` para que un fallo simultáneo compute una vez) y `logging.level.*` el \
             registro que `/actuator/loggers` cambia en caliente. `/actuator/conditions` \
             explica las dos decisiones bajo `linda.cache` y `linda.logging`.\n",
        );
    }
    if starters.iter().any(|starter| starter == "validation") {
        readme.push_str(
            "El starter `validation` habilita `#[derive(linda::Validate)]`, `ValidatedJson` y errores HTTP RFC 9457.\n",
        );
    }
    readme.push_str(
        "\n`.env.example` muestra las variables locales del proyecto: cópialo a `.env` \
         (que ya está en `.gitignore`) y `cargo linda run` se las pasa a la aplicación. \
         `LINDA_*` nombra propiedades concretas y una variable exportada en la shell gana a `.env`.\n",
    );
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

/// The `.env` template a generated project starts from.
///
/// Every value is commented out: copying the file to `.env` must not change how
/// the application behaves until the reader uncomments something, and the file
/// documents the two names that matter — the profile and the server address —
/// plus the connection string when the project talks to a database.
fn dotenv_example(backend: Option<DatabaseBackend>, server_port: u16) -> String {
    let mut example = format!(
        "# Copia este fichero a `.env` para dar valores locales sin exportarlos.\n\
         # `cargo linda run` los pasa a la aplicación y `Environment` los lee como\n\
         # variables suyas: ganan a `application.toml` y pierden frente a una\n\
         # variable exportada en la shell. Descomenta solo lo que necesites.\n\
         \n\
         # Perfil activo, que además elige `application-<perfil>.toml`.\n\
         #LINDA_PROFILE=dev\n\
         \n\
         # Dirección del servidor. `LINDA_SERVER__ADDRESS` nombra lo mismo.\n\
         #LINDA_SERVER_ADDRESS=0.0.0.0:{server_port}\n",
    );
    if let Some(backend) = backend {
        example.push_str(&format!(
            "\n# Cadena de conexión, que anula la de `application.toml`.\n#LINDA_DATABASE__URL={}\n",
            backend.default_url()
        ));
    }
    example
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
    let database_backend = selected_database_backend(starters);
    let has_sqlite_data = database_backend == Some(DatabaseBackend::Sqlite);
    let has_json_database = matches!(
        database_backend,
        Some(DatabaseBackend::Postgres)
            | Some(DatabaseBackend::MySql)
            | Some(DatabaseBackend::MariaDb)
            | Some(DatabaseBackend::Mssql)
            | Some(DatabaseBackend::Oracle)
    );
    let has_database_health_check = starters.iter().any(|starter| {
        matches!(
            starter.as_str(),
            "actuator-sqlx"
                | "actuator-postgres"
                | "actuator-mysql"
                | "actuator-mariadb"
                | "actuator-mssql"
                | "actuator-oracle"
        )
    });
    let has_actuator = has_database_health_check || has_actuator_starter(starters);
    let has_web = has_actuator
        || starters
            .iter()
            .any(|starter| matches!(starter.as_str(), "web" | "validation" | "test"));
    let has_in_memory_data =
        starters.iter().any(|starter| starter == "data") && database_backend.is_none();
    let mut source = String::from("use linda::linda_application;\nuse linda::core::Environment;\n");
    if has_in_memory_data {
        // Only the trait is imported: the repository itself is named by its
        // fully qualified path below, as every other generated record store is.
        source.push_str(
            r#"use linda::data::Repository;

#[derive(Clone, linda::Repository)]
struct GeneratedRecord {
    id: i64,
    value: String,
}

"#,
        );
    }
    if has_json_database {
        let (database_type, repository_type) = match database_backend {
            Some(DatabaseBackend::Postgres) => ("PostgresDatabase", "PostgresJsonRepository"),
            Some(DatabaseBackend::MySql) => ("MySqlDatabase", "MySqlJsonRepository"),
            Some(DatabaseBackend::MariaDb) => ("MariaDbDatabase", "MariaDbJsonRepository"),
            Some(DatabaseBackend::Mssql) => ("MssqlDatabase", "MssqlJsonRepository"),
            Some(DatabaseBackend::Oracle) => ("OracleDatabase", "OracleJsonRepository"),
            _ => unreachable!("a JSON database requires a server SQL starter"),
        };
        source.push_str(&format!(
            r#"#[derive(Clone, linda::Repository, serde::Serialize, serde::Deserialize)]
struct GeneratedRecord {{
    id: i64,
    value: String,
}}

struct GeneratedStore {{
    repository: linda::data::{repository_type}<GeneratedRecord, i64>,
}}

impl GeneratedStore {{
    /// Replaces every stored record inside one caller-owned transaction.
    #[linda::transactional]
    async fn replace_all(
        &self,
        database: &linda::data::{database_type},
        records: Vec<GeneratedRecord>,
    ) -> Result<Vec<GeneratedRecord>, linda::data::RepositoryError> {{
        let ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
        self.repository
            .delete_all_by_id_in_transaction(&mut transaction, ids)
            .await?;
        self.repository
            .save_all_in_transaction(&mut transaction, records)
            .await?;
        self.repository.find_all_in_transaction(&mut transaction).await
    }}
}}

"#,
        ));
    }
    if has_sqlite_data {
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
    if has_actuator {
        source.push_str(
            r#"/// Development-only diagnostics, registered through a profile-gated bean.
///
/// `PROFILES` and `BEAN_NAME` come from `#[linda::profile]`; the registration
/// below is skipped at runtime when the active profiles do not match.
#[linda::profile("dev")]
struct DevelopmentDiagnostics;

impl DevelopmentDiagnostics {
    /// The bean value registered below; `PROFILES` and `BEAN_NAME` come from
    /// the macro, the constructor stays in the application's hands.
    fn new() -> Self {
        Self
    }

    fn describe(&self) -> String {
        String::from("development diagnostics enabled")
    }
}

"#,
        );
    }
    source.push_str(
        r#"#[linda::configuration_properties(prefix = "application")]
struct ApplicationProperties {
    name: String,
}

"#,
    );
    if has_actuator {
        // Only the actuator reads the list, so an application without it does not
        // carry a constant nothing uses.
        source.push_str(
            r#"/// The routes this application registers, as `/actuator/mappings` publishes them.
const APPLICATION_ROUTES: &[(&str, &str)] = &[("/", "GET")];

"#,
        );
    }
    source.push_str(
        r#"#[linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
"#,
    );
    if has_actuator {
        // The recorder and the first clock come before the configuration is read,
        // so the `environment` step below measures the real cost of reading it.
        source.push_str(
            r#"    // The startup timeline behind `/actuator/startup`: `startup` is recorded
    // where this function knows how long its work took.
    let startup = linda::core::StartupRecorder::new(32);
    let started = std::time::Instant::now();
"#,
        );
    }
    source.push_str(
        r#"    let profiles = if std::env::var_os("LINDA_PROFILE").is_some() {
        Vec::new()
    } else {
        vec![String::from("dev")]
    };
    let environment = Environment::from_directory(".", profiles)?;
    // `logging.level.*` properties configure the registry the `log_*!` macros
    // write to; `/actuator/loggers` can change it at runtime.
    linda::core::LogRegistry::global().apply_environment(&environment)?;
"#,
    );
    if has_actuator {
        source.push_str(
            r#"/// A job on the calendar, registered by `#[scheduled(cron = ...)]`.
///
/// A fixed rate cannot say "every night at 03:00": the expression names the
/// instants, and `/actuator/jobs` publishes the one that comes next.
#[linda::scheduled(cron = "0 0 3 * * *", name = "nightly")]
async fn nightly() {
    linda::log_info!(target: "app::jobs", "nightly run");
}

"#,
        );
        source.push_str(
            r#"    startup.record_step("environment", started.elapsed());
    let context_started = std::time::Instant::now();
    let context = linda::core::ApplicationContext::new(environment.clone());
    let application = context.register_configuration_properties::<ApplicationProperties>()?;
    // The standard auto-configurations: the cache manager built from `[cache]`
    // (`/actuator/caches`, swept on `cache.sweep-interval`), the logging registry
    // the `log_*!` macros write through — the same instance `/actuator/loggers`
    // changes at runtime — and the metrics registry carrying the common tags of
    // `[management.metrics.tags]`, which the actuator adopts from the context, so
    // `context.get::<linda::core::MetricsRegistry>()?` measures the same series
    // `/actuator/metrics` serves. `/actuator/conditions` explains every decision,
    // under `linda.cache`, `linda.logging`, and `linda.metrics`.
    linda::autoconfigure::apply_all(&linda::autoconfigure::standard(), &context)?;
    startup.record_step("context", context_started.elapsed());
    // Profile-gated beans keep development-only wiring out of production: the
    // registration returns `None` when no declared profile matches.
    if let Some(diagnostics) = context.register_named_if_profile(
        DevelopmentDiagnostics::BEAN_NAME,
        DevelopmentDiagnostics::PROFILES,
        DevelopmentDiagnostics::new(),
        Vec::new(),
    )? {
        linda::log_debug!(target: "app::diagnostics", "{}", diagnostics.describe());
    }
    // The calendar job above: registration is explicit, like every other bean.
    register_nightly(context.scheduler())?;
    context.start()?;
"#,
        );
    } else {
        source.push_str(
            r#"    let application = ApplicationProperties::from_environment(&environment)?;
"#,
        );
    }
    if has_in_memory_data {
        source.push_str(
            r#"    let repository = linda::data::InMemoryRepository::<GeneratedRecord, i64>::new();
    repository
        .save(GeneratedRecord {
            id: 1,
            value: "generated starter record".to_owned(),
        })
        .await?;
    // Reading the records back is what makes the example whole: the loop shows
    // the round trip and, by naming both fields, keeps the generated struct
    // free of dead-code warnings.
    for record in repository.find_all().await? {
        linda::log_info!(target: "app", "record {} holds {}", record.id, record.value);
    }
"#,
        );
    }
    match database_backend {
        Some(DatabaseBackend::Sqlite) => source.push_str(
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
        ),
        Some(DatabaseBackend::Postgres) => source.push_str(
            r#"    let database_url = environment.get_or(
        "database.url",
        "postgres://linda:linda@localhost:5432/linda",
    );
    let database = linda::data::PostgresDatabase::connect(&database_url, 10).await?;
    database.run_migrations("migrations").await?;
    database.ping().await?;
    let repository = linda::data::PostgresJsonRepository::<GeneratedRecord, i64>::new(
        database.clone(),
        "generated_records",
    )
    .await?;
    let store = GeneratedStore { repository };
    let _records = store
        .replace_all(
            &database,
            vec![GeneratedRecord {
                id: 1,
                value: "generated starter record".to_owned(),
            }],
        )
        .await?;
"#,
        ),
        Some(DatabaseBackend::MySql) => source.push_str(
            r#"    let database_url = environment.get_or(
        "database.url",
        "mysql://linda:linda@localhost:3306/linda",
    );
    let database = linda::data::MySqlDatabase::connect(&database_url, 10).await?;
    database.run_migrations("migrations").await?;
    database.ping().await?;
    let repository = linda::data::MySqlJsonRepository::<GeneratedRecord, i64>::new(
        database.clone(),
        "generated_records",
    )
    .await?;
    let store = GeneratedStore { repository };
    let _records = store
        .replace_all(
            &database,
            vec![GeneratedRecord {
                id: 1,
                value: "generated starter record".to_owned(),
            }],
        )
        .await?;
"#,
        ),
        Some(DatabaseBackend::MariaDb) => source.push_str(
            r#"    let database_url = environment.get_or(
        "database.url",
        "mariadb://linda:linda@localhost:3306/linda",
    );
    let database = linda::data::MariaDbDatabase::connect(&database_url, 10).await?;
    database.run_migrations("migrations").await?;
    database.ping().await?;
    let repository = linda::data::MariaDbJsonRepository::<GeneratedRecord, i64>::new(
        database.clone(),
        "generated_records",
    )
    .await?;
    let store = GeneratedStore { repository };
    let _records = store
        .replace_all(
            &database,
            vec![GeneratedRecord {
                id: 1,
                value: "generated starter record".to_owned(),
            }],
        )
        .await?;
"#,
        ),
        Some(DatabaseBackend::Mssql) => source.push_str(
            r#"    let database_url = environment.get_or(
        "database.url",
        "mssql://sa:LindaDev_2026!@localhost:1433/linda?trustServerCertificate=true",
    );
    let database = linda::data::MssqlDatabase::connect(&database_url, 10).await?;
    database.run_migrations("migrations").await?;
    database.ping().await?;
    let repository = linda::data::MssqlJsonRepository::<GeneratedRecord, i64>::new(
        database.clone(),
        "generated_records",
    )
    .await?;
    let store = GeneratedStore { repository };
    let _records = store
        .replace_all(
            &database,
            vec![GeneratedRecord {
                id: 1,
                value: "generated starter record".to_owned(),
            }],
        )
        .await?;
"#,
        ),
        Some(DatabaseBackend::Oracle) => source.push_str(
            r#"    let database_url = environment.get_or(
        "database.url",
        "oracle://linda:linda@localhost:1521/FREEPDB1",
    );
    let database = linda::data::OracleDatabase::connect(&database_url, 10).await?;
    database.run_migrations("migrations").await?;
    database.ping().await?;
    let repository = linda::data::OracleJsonRepository::<GeneratedRecord, i64>::new(
        database.clone(),
        "generated_records",
    )
    .await?;
    let store = GeneratedStore { repository };
    let _records = store
        .replace_all(
            &database,
            vec![GeneratedRecord {
                id: 1,
                value: "generated starter record".to_owned(),
            }],
        )
        .await?;
"#,
        ),
        None => {}
    }
    if has_web {
        if has_actuator {
            // The `http` step times building the routes, the exchange layer, the
            // merge, and the metric instrumentation: everything up to serving.
            source.push_str("    let http_started = std::time::Instant::now();\n");
        }
        source.push_str(
            r#"    let router = linda::web::Router::new()
        .route("/", linda::web::get(|| async { "Linda is ready" }));
"#,
        );
        if has_database_health_check {
            let health_check = match database_backend {
                Some(DatabaseBackend::Sqlite) => "linda::SqliteHealthCheck::new(database.clone())",
                Some(DatabaseBackend::Postgres) => {
                    "linda::PostgresHealthCheck::new(database.clone())"
                }
                Some(DatabaseBackend::MySql) => "linda::MySqlHealthCheck::new(database.clone())",
                Some(DatabaseBackend::MariaDb) => {
                    "linda::MariaDbHealthCheck::new(database.clone())"
                }
                Some(DatabaseBackend::Mssql) => "linda::MssqlHealthCheck::new(database.clone())",
                Some(DatabaseBackend::Oracle) => "linda::OracleHealthCheck::new(database.clone())",
                None => unreachable!("a database health check requires a database starter"),
            };
            source.push_str(&format!(
                r#"    // `POST /actuator/refresh` re-reads these sources, so an edited
    // `application.toml` applies without restarting the process.
    let configuration_sources = linda::core::ConfigurationSources::new(".")
        .with_profiles(environment.active_profiles().to_vec());
    // `configuration.refresh-interval` in `application-dev.toml` makes the context
    // review these files on its own: the watch is a job, so `/actuator/jobs` lists
    // it and `context.shutdown()` stops it.
    let watch = context.watch_configuration(configuration_sources.clone())?;
    if watch.is_some() {{
        linda::log_info!(target: "app", "configuration watch enabled");
    }}
    let actuator = linda::Actuator::new()
        .with_application_context(context.clone())
        // `management.endpoints.web.*` moves the endpoints and narrows the set;
        // a base path that cannot prefix a route fails the startup here.
        .with_management_environment(&context.environment())?
        .with_configuration_sources(configuration_sources)
        .with_health_check({health_check})?
        .with_info("app.name", env!("CARGO_PKG_NAME"))?
        .with_info("app.version", env!("CARGO_PKG_VERSION"))?
        // `GET /actuator/httpexchanges` reads what this recorder holds: the last
        // requests with their status and duration.
        .with_exchange_recording(50)
        // `/actuator/startup` serves the timeline the steps above fill.
        .with_startup_recorder(startup.clone())
        // `/actuator/mappings` publishes these routes next to the actuator's own.
        .with_routes(
            APPLICATION_ROUTES
                .iter()
                .map(|(path, method)| linda::core::RouteMapping::new(*path, *method)),
        );
    // The exchange layer sees the request before it is routed, so it records 404s too.
    let router = actuator.record_exchanges(router);
    let router = router.merge(actuator.router());
    startup.record(
        linda::core::StartupStep::timed("http", http_started.elapsed())
            .with_detail("endpoints", linda::core::endpoints::ACTUATOR_ENDPOINTS.len().to_string()),
    );
"#
            ));
        } else if has_actuator {
            source.push_str(
                r#"    // `POST /actuator/refresh` re-reads these sources, so an edited
    // `application.toml` applies without restarting the process.
    let configuration_sources = linda::core::ConfigurationSources::new(".")
        .with_profiles(environment.active_profiles().to_vec());
    // `configuration.refresh-interval` in `application-dev.toml` makes the context
    // review these files on its own: the watch is a job, so `/actuator/jobs` lists
    // it and `context.shutdown()` stops it.
    let watch = context.watch_configuration(configuration_sources.clone())?;
    if watch.is_some() {
        linda::log_info!(target: "app", "configuration watch enabled");
    }
    let actuator = linda::Actuator::new()
        .with_application_context(context.clone())
        // `management.endpoints.web.*` moves the endpoints and narrows the set;
        // a base path that cannot prefix a route fails the startup here.
        .with_management_environment(&context.environment())?
        .with_configuration_sources(configuration_sources)
        .with_info("app.name", env!("CARGO_PKG_NAME"))?
        .with_info("app.version", env!("CARGO_PKG_VERSION"))?
        // `GET /actuator/httpexchanges` reads what this recorder holds: the last
        // requests with their status and duration.
        .with_exchange_recording(50)
        // `/actuator/startup` serves the timeline the steps above fill.
        .with_startup_recorder(startup.clone())
        // `/actuator/mappings` publishes these routes next to the actuator's own.
        .with_routes(
            APPLICATION_ROUTES
                .iter()
                .map(|(path, method)| linda::core::RouteMapping::new(*path, *method)),
        );
    // The exchange layer sees the request before it is routed, so it records 404s too.
    let router = actuator.record_exchanges(router);
    let router = router.merge(actuator.router());
    startup.record(
        linda::core::StartupStep::timed("http", http_started.elapsed())
            .with_detail("endpoints", linda::core::endpoints::ACTUATOR_ENDPOINTS.len().to_string()),
    );
"#,
            );
        }
        source.push_str(&format!(
            r#"    let address: std::net::SocketAddr = environment
        .get_or("server.address", "0.0.0.0:{server_port}")
        .parse()?;
    linda::log_info!(target: "app", "{{}} listening on http://{{address}}", application.name);
    linda::WebApplication::from_router(router).serve(address).await?;
{graceful_shutdown}    Ok(())
}}
"#,
            graceful_shutdown = if has_actuator {
                // Interpolated as a value, so the snippet's own braces stay literal.
                r#"    let report = context.shutdown().await;
    linda::log_info!(
        target: "app",
        "context closed: {drained} job run(s) drained, {aborted} aborted",
        drained = report.drained,
        aborted = report.aborted
    );
"#
            } else {
                ""
            }
        ));
    } else {
        // No actuator means no context yet; `application` was bound straight
        // from the environment, so this is the only place that creates one.
        source.push_str(
            r#"    let context = linda::core::ApplicationContext::new(environment);
    context.start()?;
    linda::log_info!(target: "app", "{} application context started", application.name);
    Ok(())
}
"#,
        );
    }
    source
}
