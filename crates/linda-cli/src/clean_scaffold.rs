//! Clean Architecture project scaffolder (`src/{domain,application,infrastructure,presentation}`),
//! `.env` auto-configurator, DBeaver workspace generator (`.dbeaver/data-sources.json`),
//! and `.agents` bootstrapper for `cargo linda new --architecture clean` and `cargo linda init`.

use crate::error::input_error;
use crate::project::{
    linda_dependency_source, parse_starters, toml_string, validate_project_metadata,
    validate_project_name, validate_rust_edition, validate_server_port, DatabaseBackend,
    DEFAULT_RUST_EDITION, DEFAULT_SERVER_PORT,
};
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Architectural layout selected when scaffolding a new Linda service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArchitectureStyle {
    /// Single-file `src/main.rs` starter template (default for `cargo linda new` without flags).
    Minimal,
    /// Full 4-layer Clean Architecture (`domain`, `application`, `infrastructure`, `presentation`).
    Clean,
}

impl ArchitectureStyle {
    pub(super) fn parse(raw: &str) -> Result<Self, Box<dyn Error>> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "clean" | "hexagonal" | "layered" => Ok(Self::Clean),
            "minimal" | "flat" | "single" => Ok(Self::Minimal),
            other => Err(input_error(format!(
                "unknown architecture `{other}` (expected `clean` or `minimal`)"
            ))),
        }
    }
}

/// Default Git URL used when `--source git` is requested without `--git-url`.
pub(super) const DEFAULT_LINDA_GIT_URL: &str = "https://github.com/Sergiio12/linda-framework.git";

/// How the generated `Cargo.toml` resolves the `linda` facade crate.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) enum DependencySource {
    /// Uses local `crates/linda` path if `cargo-linda` lives inside a checkout, else `crates.io`.
    #[default]
    Auto,
    /// Forces `version = "<pkg_version>"` from `crates.io` (or configured Cargo registry).
    CratesIo,
    /// Forces a local filesystem `path = "..."` dependency.
    LocalPath(Option<PathBuf>),
    /// Emits `git = "..."` with optional `branch` or `tag` for multi-repo consumption without `crates.io`.
    Git {
        url: String,
        branch: Option<String>,
        tag: Option<String>,
    },
}

impl DependencySource {
    pub(super) fn from_cli_flags(
        mode: Option<&str>,
        linda_path: Option<PathBuf>,
        git_url: Option<String>,
        git_branch: Option<String>,
        git_tag: Option<String>,
    ) -> Result<Self, Box<dyn Error>> {
        if git_branch.is_some() && git_tag.is_some() {
            return Err(input_error(
                "specify either `--git-branch` or `--git-tag`, not both",
            ));
        }
        let normalized_mode = match mode {
            Some(m) => m.trim().to_ascii_lowercase(),
            None if git_url.is_some() || git_branch.is_some() || git_tag.is_some() => {
                "git".to_owned()
            }
            None if linda_path.is_some() => "path".to_owned(),
            None => "auto".to_owned(),
        };

        match normalized_mode.as_str() {
            "auto" => Ok(Self::Auto),
            "crates-io" | "crates" | "registry" => {
                if git_url.is_some()
                    || git_branch.is_some()
                    || git_tag.is_some()
                    || linda_path.is_some()
                {
                    return Err(input_error(
                        "`--source crates-io` cannot be combined with `--git-*` or `--linda-path`",
                    ));
                }
                Ok(Self::CratesIo)
            }
            "path" | "local" => {
                if git_url.is_some() || git_branch.is_some() || git_tag.is_some() {
                    return Err(input_error(
                        "`--source path` cannot be combined with `--git-*` options",
                    ));
                }
                Ok(Self::LocalPath(linda_path))
            }
            "git" | "github" => {
                if linda_path.is_some() {
                    return Err(input_error(
                        "`--source git` cannot be combined with `--linda-path`",
                    ));
                }
                let url = git_url.unwrap_or_else(|| DEFAULT_LINDA_GIT_URL.to_owned());
                if url.trim().is_empty() {
                    return Err(input_error("`--git-url` must not be empty"));
                }
                Ok(Self::Git {
                    url,
                    branch: git_branch,
                    tag: git_tag,
                })
            }
            other => Err(input_error(format!(
                "unknown `--source` mode `{other}` (expected `auto`, `git`, `crates-io`, or `path`)"
            ))),
        }
    }

    pub(super) fn to_cargo_toml_spec(&self) -> io::Result<String> {
        match self {
            Self::Auto => Ok(linda_dependency_source()),
            Self::CratesIo => Ok(format!("version = \"{}\"", env!("CARGO_PKG_VERSION"))),
            Self::LocalPath(explicit) => {
                let resolved = match explicit {
                    Some(p) => p.clone(),
                    None => crate::project::local_linda_package_path().ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::NotFound,
                            "`--source path` requested, but no local `crates/linda` checkout was found; pass `--linda-path <dir>`",
                        )
                    })?,
                };
                let normalized = resolved.to_string_lossy().replace('\\', "/");
                Ok(format!("path = \"{}\"", toml_string(&normalized)))
            }
            Self::Git { url, branch, tag } => {
                let mut spec = format!("git = \"{}\"", toml_string(url));
                if let Some(br) = branch {
                    spec.push_str(&format!(", branch = \"{}\"", toml_string(br)));
                } else if let Some(tg) = tag {
                    spec.push_str(&format!(", tag = \"{}\"", toml_string(tg)));
                }
                Ok(spec)
            }
        }
    }
}

/// Extended options accepted by `cargo linda new` and `cargo linda init`.
#[derive(Clone, Debug)]
pub(super) struct ScaffoldRequest {
    pub name: String,
    pub destination: PathBuf,
    pub starters: Vec<String>,
    pub version: String,
    pub description: String,
    pub edition: String,
    pub server_port: u16,
    pub architecture: ArchitectureStyle,
    pub dependency_source: DependencySource,
    pub custom_db_url: Option<String>,
    pub write_dotenv: bool,
    pub with_dbeaver: bool,
    pub with_agents: bool,
    pub allow_existing_dir: bool,
}

impl ScaffoldRequest {
    pub(super) fn defaults_for(name: String, destination: PathBuf) -> Self {
        Self {
            name,
            destination,
            starters: vec![
                "web".to_owned(),
                "validation".to_owned(),
                "actuator".to_owned(),
            ],
            version: "0.1.0".to_owned(),
            description: String::new(),
            edition: DEFAULT_RUST_EDITION.to_owned(),
            server_port: DEFAULT_SERVER_PORT,
            architecture: ArchitectureStyle::Clean,
            dependency_source: DependencySource::Auto,
            custom_db_url: None,
            write_dotenv: true,
            with_dbeaver: true,
            with_agents: false,
            allow_existing_dir: false,
        }
    }
}

/// Resolves `--db <engine>` into the canonical `(data-<engine>, actuator-<engine>)` starter pair.
pub(super) fn apply_db_shorthand(
    starters: &mut Vec<String>,
    db_name: &str,
) -> Result<DatabaseBackend, Box<dyn Error>> {
    let backend = DatabaseBackend::from_name(db_name).ok_or_else(|| {
        input_error(format!(
            "unknown `--db` engine `{db_name}` (expected `sqlite`, `postgres`, `mysql`, `mariadb`, `mssql`, or `oracle`)"
        ))
    })?;
    // Remove any previously defaulted DB starters so the user's explicit `--db` wins cleanly.
    starters.retain(|s| DatabaseBackend::from_starter(s).is_none());
    let data_starter = backend.data_starter().to_owned();
    if !starters.contains(&data_starter) {
        starters.push(data_starter);
    }
    if starters.iter().any(|s| s == "actuator") {
        let act_starter = backend.actuator_starter().to_owned();
        if !starters.contains(&act_starter) {
            starters.push(act_starter);
        }
    }
    Ok(backend)
}

/// Entrypoint for `cargo linda init [options]` (initializes a Clean Architecture
/// project in the current working directory or `--path <dir>`).
pub(super) fn init_project_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let cwd = std::env::current_dir()?;
    let mut explicit_path: Option<PathBuf> = None;
    let mut explicit_name: Option<String> = None;
    let mut starters: Option<Vec<String>> = None;
    let mut db_shorthand: Option<String> = None;
    let mut custom_db_url: Option<String> = None;
    let mut architecture = ArchitectureStyle::Clean;
    let mut server_port = DEFAULT_SERVER_PORT;
    let mut write_dotenv = true;
    let mut with_dbeaver = true;
    let mut with_agents = true;
    let mut source_mode: Option<String> = None;
    let mut linda_path: Option<PathBuf> = None;
    let mut git_url: Option<String> = None;
    let mut git_branch: Option<String> = None;
    let mut git_tag: Option<String> = None;

    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda init [--name <pkg>] [--path <dir>] [--db sqlite|postgres|mysql|mariadb|mssql|oracle]\n\
                     \x20      [--db-url <url>] [--architecture clean|minimal] [--starters <list>]\n\
                     \x20      [--source auto|git|crates-io|path] [--git-url <url>] [--git-branch <br>] [--git-tag <tag>]\n\
                     \x20      [--linda-path <dir>] [--port <u16>] [--no-env] [--no-dbeaver] [--no-agents]"
                );
                return Ok(());
            }
            "--name" => {
                index += 1;
                explicit_name = Some(
                    arguments
                        .get(index)
                        .ok_or_else(|| input_error("`--name` requires a package name"))?
                        .clone(),
                );
            }
            "--path" => {
                index += 1;
                explicit_path =
                    Some(PathBuf::from(arguments.get(index).ok_or_else(|| {
                        input_error("`--path` requires a directory")
                    })?));
            }
            "--starters" => {
                index += 1;
                let raw = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--starters` requires a comma-separated list"))?;
                starters = Some(parse_starters(raw)?);
            }
            "--db" => {
                index += 1;
                db_shorthand = Some(
                    arguments
                        .get(index)
                        .ok_or_else(|| input_error("`--db` requires an engine name"))?
                        .clone(),
                );
            }
            "--db-url" => {
                index += 1;
                custom_db_url = Some(
                    arguments
                        .get(index)
                        .ok_or_else(|| input_error("`--db-url` requires a connection URL"))?
                        .clone(),
                );
            }
            "--architecture" | "--arch" => {
                index += 1;
                let raw = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--architecture` requires `clean` or `minimal`"))?;
                architecture = ArchitectureStyle::parse(raw)?;
            }
            "--port" => {
                index += 1;
                let raw = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--port` requires a TCP port"))?;
                server_port = raw
                    .parse::<u16>()
                    .map_err(|_| input_error(format!("invalid TCP port `{raw}`")))?;
            }
            "--no-env" => write_dotenv = false,
            "--with-env" => write_dotenv = true,
            "--no-dbeaver" => with_dbeaver = false,
            "--dbeaver" => with_dbeaver = true,
            "--no-agents" => with_agents = false,
            "--agents" => with_agents = true,
            "--source" => {
                index += 1;
                source_mode = Some(
                    arguments
                        .get(index)
                        .ok_or_else(|| {
                            input_error("`--source` requires `auto`, `git`, `crates-io`, or `path`")
                        })?
                        .clone(),
                );
            }
            "--git-url" => {
                index += 1;
                git_url = Some(
                    arguments
                        .get(index)
                        .ok_or_else(|| input_error("`--git-url` requires a repository URL"))?
                        .clone(),
                );
            }
            "--git-branch" => {
                index += 1;
                git_branch = Some(
                    arguments
                        .get(index)
                        .ok_or_else(|| input_error("`--git-branch` requires a branch name"))?
                        .clone(),
                );
            }
            "--git-tag" => {
                index += 1;
                git_tag = Some(
                    arguments
                        .get(index)
                        .ok_or_else(|| input_error("`--git-tag` requires a tag name"))?
                        .clone(),
                );
            }
            "--linda-path" => {
                index += 1;
                linda_path = Some(PathBuf::from(arguments.get(index).ok_or_else(|| {
                    input_error("`--linda-path` requires a path to `crates/linda`")
                })?));
            }
            other => return Err(input_error(format!("unexpected option `{other}`"))),
        }
        index += 1;
    }

    let destination = explicit_path.unwrap_or(cwd);
    let derived_name = explicit_name
        .or_else(|| {
            destination
                .file_name()
                .and_then(|s| s.to_str())
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| "linda-app".to_owned());
    validate_project_name(&derived_name)?;

    let mut resolved_starters = starters.unwrap_or_else(|| {
        vec![
            "web".to_owned(),
            "validation".to_owned(),
            "actuator".to_owned(),
            "test".to_owned(),
        ]
    });
    if let Some(db) = &db_shorthand {
        apply_db_shorthand(&mut resolved_starters, db)?;
    } else if !resolved_starters
        .iter()
        .any(|s| DatabaseBackend::from_starter(s).is_some() || s == "data")
    {
        apply_db_shorthand(&mut resolved_starters, "sqlite")?;
    }

    let dep_source = DependencySource::from_cli_flags(
        source_mode.as_deref(),
        linda_path,
        git_url,
        git_branch,
        git_tag,
    )?;

    let mut req = ScaffoldRequest::defaults_for(derived_name.clone(), destination.clone());
    req.starters = resolved_starters;
    req.architecture = architecture;
    req.dependency_source = dep_source;
    req.server_port = server_port;
    req.custom_db_url = custom_db_url;
    req.write_dotenv = write_dotenv;
    req.with_dbeaver = with_dbeaver;
    req.with_agents = with_agents;
    req.allow_existing_dir = true;

    scaffold_clean_or_minimal(&req)?;
    println!(
        "Initialized Linda ({:?}) application `{derived_name}` at {}",
        req.architecture,
        destination.display()
    );
    Ok(())
}

/// Executes either the Clean Architecture multi-layer generator or the classic
/// minimal generator, applying optional `.env`, `.dbeaver`, and `.agents` addons.
pub(super) fn scaffold_clean_or_minimal(req: &ScaffoldRequest) -> io::Result<()> {
    validate_project_name(&req.name)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    validate_project_metadata(&req.version, &req.description)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    validate_rust_edition(&req.edition)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    validate_server_port(req.server_port)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;

    if req.destination.join("Cargo.toml").exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
                "Cargo.toml already exists at `{}`",
                req.destination.display()
            ),
        ));
    }

    if req.architecture == ArchitectureStyle::Minimal && !req.allow_existing_dir {
        crate::project::scaffold_project_with_options(
            &req.name,
            &req.destination,
            &req.starters,
            &req.version,
            &req.description,
            &req.edition,
            req.server_port,
        )?;
        override_cargo_toml_dependency_source(&req.destination, &req.dependency_source)?;
        write_optional_addons(req)?;
        return Ok(());
    }

    if !req.allow_existing_dir && req.destination.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("destination `{}` already exists", req.destination.display()),
        ));
    }

    fs::create_dir_all(&req.destination)?;
    if req.architecture == ArchitectureStyle::Clean {
        scaffold_clean_layers(req)?;
    } else {
        // Minimal layout inside an existing empty directory (`cargo linda init --architecture minimal`)
        let temp_sub = req.destination.join("__linda_init_staging");
        crate::project::scaffold_project_with_options(
            &req.name,
            &temp_sub,
            &req.starters,
            &req.version,
            &req.description,
            &req.edition,
            req.server_port,
        )?;
        move_dir_contents(&temp_sub, &req.destination)?;
        let _ = fs::remove_dir_all(&temp_sub);
        override_cargo_toml_dependency_source(&req.destination, &req.dependency_source)?;
    }

    write_optional_addons(req)?;
    Ok(())
}

fn override_cargo_toml_dependency_source(
    destination: &Path,
    dependency_source: &DependencySource,
) -> io::Result<()> {
    if matches!(dependency_source, DependencySource::Auto) {
        return Ok(());
    }
    let cargo_toml_path = destination.join("Cargo.toml");
    let raw = fs::read_to_string(&cargo_toml_path)?;
    let default_spec = linda_dependency_source();
    let desired_spec = dependency_source.to_cargo_toml_spec()?;
    let updated = raw.replacen(&default_spec, &desired_spec, 1);
    fs::write(cargo_toml_path, updated)
}

fn move_dir_contents(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            fs::create_dir_all(&dst)?;
            move_dir_contents(&src, &dst)?;
        } else {
            fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

fn scaffold_clean_layers(req: &ScaffoldRequest) -> io::Result<()> {
    let backend = req
        .starters
        .iter()
        .find_map(|s| DatabaseBackend::from_starter(s));
    let mut effective_starters = req.starters.clone();
    for needed in ["web", "data"] {
        if !effective_starters.iter().any(|s| s == needed) {
            effective_starters.push(needed.to_owned());
        }
    }

    let src = req.destination.join("src");
    for layer in ["domain", "application", "infrastructure", "presentation"] {
        fs::create_dir_all(src.join(layer))?;
    }

    let feature_list = effective_starters
        .iter()
        .map(|s| format!("\"{s}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let linda_source = req.dependency_source.to_cargo_toml_spec()?;
    let desc_line = if req.description.is_empty() {
        String::new()
    } else {
        format!("description = \"{}\"\n", toml_string(&req.description))
    };

    let cargo_toml = format!(
        "[package]\n\
         name = \"{}\"\n\
         version = \"{}\"\n\
         edition = \"{}\"\n\
         {desc_line}\n\
         [dependencies]\n\
         linda = {{ {linda_source}, default-features = false, features = [{feature_list}] }}\n\
         serde = {{ version = \"1\", features = [\"derive\"] }}\n\n\
         [workspace]\n",
        req.name, req.version, req.edition
    );
    fs::write(req.destination.join("Cargo.toml"), cargo_toml)?;

    fs::write(src.join("domain/mod.rs"), render_clean_domain())?;
    fs::write(src.join("application/mod.rs"), render_clean_application())?;
    fs::write(
        src.join("infrastructure/mod.rs"),
        render_clean_infrastructure(backend),
    )?;
    fs::write(
        src.join("presentation/mod.rs"),
        render_clean_presentation(effective_starters.iter().any(|s| s == "validation")),
    )?;
    fs::write(
        src.join("main.rs"),
        render_clean_main(
            &effective_starters,
            backend,
            req.server_port,
            req.custom_db_url.as_deref(),
        ),
    )?;

    if let Some(db) = backend {
        let migrations = req.destination.join("migrations");
        fs::create_dir_all(&migrations)?;
        fs::write(
            migrations.join("1_create_items.sql"),
            clean_migration_sql(db),
        )?;
        if let Some(compose) = db.local_compose_file() {
            fs::write(req.destination.join("compose.yaml"), compose)?;
        }
    }

    let db_url = req
        .custom_db_url
        .as_deref()
        .or_else(|| backend.map(DatabaseBackend::default_url));
    let mut app_toml = format!(
        "[application]\nname = \"{}\"\n\n[server]\naddress = \"0.0.0.0:{}\"\n",
        toml_string(&req.name),
        req.server_port
    );
    if let Some(url) = db_url {
        app_toml.push_str(&format!(
            "\n[database]\nurl = \"{}\"\nmax-connections = 10\nmin-connections = 1\nacquire-timeout = \"10s\"\n",
            toml_string(url)
        ));
    }
    fs::write(req.destination.join("application.toml"), app_toml)?;
    fs::write(
        req.destination.join("application-dev.toml"),
        "[application]\nprofile = \"dev\"\n\n[logging]\nlevel = \"debug\"\n",
    )?;
    fs::write(
        req.destination.join(".gitignore"),
        "/target\n.env\n*.db\n*.db-*\n",
    )?;
    fs::write(
        req.destination.join(".env.example"),
        render_dotenv_template(db_url, req.server_port, true),
    )?;
    fs::write(
        req.destination.join("README.md"),
        render_clean_readme(&req.name, backend, req.server_port),
    )?;

    if effective_starters.iter().any(|s| s == "test") {
        let tests_dir = req.destination.join("tests");
        fs::create_dir_all(&tests_dir)?;
        fs::write(tests_dir.join("architecture_smoke.rs"), render_clean_test())?;
    }

    Ok(())
}

fn write_optional_addons(req: &ScaffoldRequest) -> io::Result<()> {
    let backend = req
        .starters
        .iter()
        .find_map(|s| DatabaseBackend::from_starter(s));
    let db_url = req
        .custom_db_url
        .as_deref()
        .or_else(|| backend.map(DatabaseBackend::default_url));

    if req.write_dotenv {
        let env_path = req.destination.join(".env");
        if !env_path.exists() {
            fs::write(
                env_path,
                render_dotenv_template(db_url, req.server_port, false),
            )?;
        }
    }

    let should_write_dbeaver = req.with_dbeaver || backend == Some(DatabaseBackend::Oracle);
    if should_write_dbeaver {
        if let Some(b) = backend {
            let effective_url = db_url.unwrap_or_else(|| b.default_url());
            write_dbeaver_files(&req.destination, &req.name, b, effective_url)?;
        }
    }

    if req.with_agents {
        write_project_agents_dir(&req.destination, &req.name, backend)?;
    }

    Ok(())
}

fn render_dotenv_template(db_url: Option<&str>, server_port: u16, commented: bool) -> String {
    let prefix = if commented { "#" } else { "" };
    let mut out = format!(
        "# Variables de entorno para desarrollo local (Windows 10 / Linux / macOS)\n\
         {prefix}LINDA_PROFILE=dev\n\
         {prefix}LINDA_SERVER__ADDRESS=0.0.0.0:{server_port}\n"
    );
    if let Some(url) = db_url {
        out.push_str(&format!(
            "{prefix}LINDA_DATABASE__URL={url}\n\
             {prefix}LINDA_DATABASE__MAX_CONNECTIONS=10\n"
        ));
    }
    out
}

pub(super) fn write_dbeaver_files(
    root: &Path,
    project_name: &str,
    backend: DatabaseBackend,
    db_url: &str,
) -> io::Result<()> {
    let dbeaver_dir = root.join(".dbeaver");
    fs::create_dir_all(&dbeaver_dir)?;
    let (provider, driver, jdbc_url, host_port) = match backend {
        DatabaseBackend::Sqlite => (
            "sqlite",
            "sqlite_jdbc",
            format!(
                "jdbc:sqlite:{}",
                db_url
                    .strip_prefix("sqlite://")
                    .or_else(|| db_url.strip_prefix("sqlite:"))
                    .unwrap_or("app.db")
                    .split('?')
                    .next()
                    .unwrap_or("app.db")
            ),
            None,
        ),
        DatabaseBackend::Postgres => (
            "postgresql",
            "postgres-jdbc",
            "jdbc:postgresql://localhost:5432/linda".to_owned(),
            Some(("localhost", 5432_u16)),
        ),
        DatabaseBackend::MySql => (
            "mysql",
            "mysql8",
            "jdbc:mysql://localhost:3306/linda".to_owned(),
            Some(("localhost", 3306)),
        ),
        DatabaseBackend::MariaDb => (
            "mysql",
            "mariaDB",
            "jdbc:mariadb://localhost:3306/linda".to_owned(),
            Some(("localhost", 3306)),
        ),
        DatabaseBackend::Mssql => (
            "sqlserver",
            "mssql_jdbc_ms",
            "jdbc:sqlserver://localhost:1433;databaseName=linda;encrypt=true;trustServerCertificate=true".to_owned(),
            Some(("localhost", 1433)),
        ),
        DatabaseBackend::Oracle => (
            "oracle",
            "oracle_thin",
            "jdbc:oracle:thin:@//localhost:1521/FREEPDB1".to_owned(),
            Some(("localhost", 1521)),
        ),
    };

    let host_lines = match host_port {
        Some((h, p)) => format!("        \"host\": \"{h}\",\n        \"port\": \"{p}\",\n"),
        None => String::new(),
    };
    let oracle_props = if backend == DatabaseBackend::Oracle {
        ",\n        \"properties\": {\n          \"oracle.jdbc.fanEnabled\": \"false\"\n        }"
    } else {
        ""
    };
    let json = format!(
        "{{\n\
         \x20 \"folders\": {{}},\n\
         \x20 \"connections\": {{\n\
         \x20   \"linda-{slug}\": {{\n\
         \x20     \"provider\": \"{provider}\",\n\
         \x20     \"driver\": \"{driver}\",\n\
         \x20     \"name\": \"{name} ({slug})\",\n\
         \x20     \"save-password\": false,\n\
         \x20     \"configuration\": {{\n\
         {host_lines}\x20       \"url\": \"{jdbc_url}\",\n\
         \x20       \"type\": \"dev\"{oracle_props}\n\
         \x20     }}\n\
         \x20   }}\n\
         \x20 }}\n\
         }}\n",
        slug = backend.slug(),
        name = toml_string(project_name),
    );
    fs::write(dbeaver_dir.join("data-sources.json"), json)?;
    let project_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <projectDescription>\n\
         \t<name>{}</name>\n\
         \t<natures><nature>org.jkiss.dbeaver.DBeaverNature</nature></natures>\n\
         </projectDescription>\n",
        toml_string(project_name)
    );
    fs::write(dbeaver_dir.join("project-description.xml"), project_xml)?;
    Ok(())
}

fn write_project_agents_dir(
    root: &Path,
    project_name: &str,
    backend: Option<DatabaseBackend>,
) -> io::Result<()> {
    let agents_dir = root.join(".agents");
    fs::create_dir_all(&agents_dir)?;
    let engine = backend.map_or("in-memory", DatabaseBackend::slug);
    let mcp_json = "{\n\
      \x20 \"mcpServers\": {\n\
      \x20   \"filesystem\": {\n\
      \x20     \"command\": \"npx\",\n\
      \x20     \"args\": [\"-y\", \"@modelcontextprotocol/server-filesystem\", \".\"]\n\
      \x20   }\n\
      \x20 }\n\
      }\n";
    fs::write(agents_dir.join("mcp.json"), mcp_json)?;
    let guide = format!(
        "# Guía de Agentes IA — `{project_name}`\n\n\
         Este servicio sigue **Clean Architecture** sobre Linda Framework (motor activo: `{engine}`):\n\n\
         - `src/domain/mod.rs`: Entidades puras, `DomainError` e interfaces de puerto (`ItemRepository`).\n\
         - `src/application/mod.rs`: Casos de uso (`ItemUseCases`) y `SequenceGenerator` sin acoplamiento HTTP/SQL.\n\
         - `src/infrastructure/mod.rs`: Inicialización del pool (`DatabasePoolConfig`) y adaptador `{engine}`.\n\
         - `src/presentation/mod.rs`: DTOs de entrada, `ItemController` REST y `ApiError` (RFC 9457).\n\
         - `src/main.rs`: *Composition Root* explícito con redacción segura de credenciales.\n"
    );
    fs::write(agents_dir.join("README.md"), guide)?;
    Ok(())
}

fn clean_migration_sql(backend: DatabaseBackend) -> &'static str {
    match backend {
        DatabaseBackend::Sqlite => {
            "CREATE TABLE IF NOT EXISTS items (id INTEGER PRIMARY KEY, title TEXT NOT NULL);\n"
        }
        DatabaseBackend::Postgres => {
            "CREATE TABLE IF NOT EXISTS \"items\" (\"id\" TEXT PRIMARY KEY, \"payload\" JSONB NOT NULL);\n"
        }
        DatabaseBackend::MySql => {
            "CREATE TABLE IF NOT EXISTS `items` (`id` VARBINARY(512) NOT NULL PRIMARY KEY, `payload` LONGTEXT NOT NULL) ENGINE=InnoDB;\n"
        }
        DatabaseBackend::MariaDb => {
            "CREATE TABLE IF NOT EXISTS `items` (`id` VARBINARY(512) NOT NULL PRIMARY KEY, `payload` LONGTEXT NOT NULL CHECK (JSON_VALID(`payload`))) ENGINE=InnoDB;\n"
        }
        DatabaseBackend::Mssql => {
            "IF OBJECT_ID(N'[items]', N'U') IS NULL CREATE TABLE [items] ([id] NVARCHAR(512) NOT NULL PRIMARY KEY, [payload] NVARCHAR(MAX) NOT NULL CHECK (ISJSON([payload]) = 1));\nGO\n"
        }
        DatabaseBackend::Oracle => {
            "BEGIN EXECUTE IMMEDIATE 'CREATE TABLE \"items\" (\"id\" VARCHAR2(512 CHAR) PRIMARY KEY, \"payload\" CLOB NOT NULL CHECK (\"payload\" IS JSON))'; EXCEPTION WHEN OTHERS THEN IF SQLCODE != -955 THEN RAISE; END IF; END;\n/\n"
        }
    }
}

fn render_clean_domain() -> &'static str {
    r#"//! Capa de Dominio: entidades puras, invariantes de negocio y contratos de puerto.

use linda::core::{DomainError, FieldIssue};
use linda::data::RepositoryHandle;
use serde::{Deserialize, Serialize};

/// Puerto abstracto de persistencia para [`Item`].
pub type ItemRepository = RepositoryHandle<Item, i64>;

/// Entidad raíz de dominio libre de dependencias de transporte o base de datos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, linda::Repository)]
pub struct Item {
    pub id: i64,
    pub title: String,
}

impl Item {
    pub fn try_new(id: i64, title: String) -> Result<Self, DomainError> {
        let mut issues = Vec::new();
        if id <= 0 {
            issues.push(FieldIssue::new("id", "positive", "id must be positive"));
        }
        if title.trim().is_empty() || title.chars().count() > 120 {
            issues.push(FieldIssue::new(
                "title",
                "length",
                "title must contain between 1 and 120 non-whitespace characters",
            ));
        }
        if !issues.is_empty() {
            return Err(DomainError::validation_with_fields(
                "item.invalid",
                "Invalid Item domain state",
                issues,
            ));
        }
        Ok(Self { id, title })
    }
}

/// Evento publicado cuando se persiste un [`Item`].
#[derive(Debug, Clone)]
pub struct ItemSaved {
    pub item: Item,
}
"#
}

fn render_clean_application() -> &'static str {
    r#"//! Capa de Aplicación (Casos de Uso): orquesta puertos de dominio sin conocer HTTP ni SQL.

use crate::domain::{Item, ItemRepository, ItemSaved};
use linda::component;
use linda::core::{DomainError, EventBus, SequenceGenerator};
use linda::data::Repository;
use std::sync::Arc;

static ITEM_SEQUENCE: SequenceGenerator = SequenceGenerator::new(0);

#[derive(Debug, Clone)]
pub struct CreateItemCommand {
    pub title: String,
}

#[component]
pub struct ItemUseCases {
    #[inject]
    repository: Arc<ItemRepository>,
    #[inject]
    events: Arc<EventBus>,
}

impl ItemUseCases {
    pub async fn list(&self) -> Result<Vec<Item>, DomainError> {
        Ok(self.repository.find_all().await?)
    }

    pub async fn get(&self, id: i64) -> Result<Item, DomainError> {
        self.repository
            .find_by_id(&id)
            .await?
            .ok_or_else(|| DomainError::not_found("item.not_found", format!("item `{id}` not found")))
    }

    pub async fn create(&self, command: CreateItemCommand) -> Result<Item, DomainError> {
        let id = ITEM_SEQUENCE.next_id()?;
        let item = Item::try_new(id, command.title)?;
        let saved = self.repository.save(item).await?;
        self.events.publish(ItemSaved { item: saved.clone() });
        Ok(saved)
    }
}
"#
}

fn render_clean_infrastructure(backend: Option<DatabaseBackend>) -> String {
    match backend {
        None => r#"//! Capa de Infraestructura: adaptador de persistencia en memoria.

use crate::domain::{Item, ItemRepository};
use linda::core::Environment;
use linda::data::InMemoryRepository;

pub async fn build_item_repository(
    _environment: &Environment,
) -> Result<(ItemRepository, &'static str), Box<dyn std::error::Error>> {
    Ok((
        ItemRepository::new(InMemoryRepository::<Item, i64>::new()),
        "in-memory",
    ))
}
"#
        .to_owned(),
        Some(DatabaseBackend::Sqlite) => format!(
            r#"//! Capa de Infraestructura: pool optimizado (`DatabasePoolConfig`, WAL en Windows 10), migraciones y `SqliteRepository`.

use crate::domain::{{Item, ItemRepository}};
use linda::core::Environment;
use linda::data::{{
    DatabasePoolConfig, SqliteDatabase, SqliteRecord, SqliteRepository, SqliteRow,
    SqliteRowExt, SqliteValue, SqlxError,
}};

impl SqliteRecord<i64> for Item {{
    const TABLE_NAME: &'static str = "items";
    const COLUMNS: &'static [&'static str] = &["title"];

    fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {{
        Ok(Self {{
            id: row.try_get("id")?,
            title: row.try_get("title")?,
        }})
    }}

    fn sqlite_values(&self) -> Vec<SqliteValue> {{
        vec![self.title.clone().into()]
    }}
}}

pub async fn build_item_repository(
    environment: &Environment,
) -> Result<(SqliteDatabase, ItemRepository, String), Box<dyn std::error::Error>> {{
    let url = environment.get_or("database.url", "{}");
    let pool_config = DatabasePoolConfig::new(url.clone());
    let database = SqliteDatabase::connect_with_config(&pool_config).await?;
    database.run_migrations("migrations").await?;
    let adapter = SqliteRepository::<Item, i64>::new(database.clone())?;
    Ok((database, ItemRepository::new(adapter), url))
}}
"#,
            DatabaseBackend::Sqlite.default_url()
        ),
        Some(db) => {
            let (db_ty, repo_ty, default_url, engine_slug) = match db {
                DatabaseBackend::Sqlite => unreachable!(),
                DatabaseBackend::Postgres => (
                    "PostgresDatabase",
                    "PostgresJsonRepository",
                    db.default_url(),
                    "postgres",
                ),
                DatabaseBackend::MySql => (
                    "MySqlDatabase",
                    "MySqlJsonRepository",
                    db.default_url(),
                    "mysql",
                ),
                DatabaseBackend::MariaDb => (
                    "MariaDbDatabase",
                    "MariaDbJsonRepository",
                    db.default_url(),
                    "mariadb",
                ),
                DatabaseBackend::Mssql => (
                    "MssqlDatabase",
                    "MssqlJsonRepository",
                    db.default_url(),
                    "mssql",
                ),
                DatabaseBackend::Oracle => (
                    "OracleDatabase",
                    "OracleJsonRepository",
                    db.default_url(),
                    "oracle",
                ),
            };
            format!(
                r#"//! Capa de Infraestructura: pool optimizado (`DatabasePoolConfig`), migraciones y adaptador `{engine_slug}`.

use crate::domain::{{Item, ItemRepository}};
use linda::core::Environment;
use linda::data::{{DatabasePoolConfig, {db_ty}, {repo_ty}}};

pub async fn build_item_repository(
    environment: &Environment,
) -> Result<({db_ty}, ItemRepository, String), Box<dyn std::error::Error>> {{
    let url = environment.get_or("database.url", "{default_url}");
    let pool_config = DatabasePoolConfig::new(url.clone());
    let database = {db_ty}::connect_with_config(&pool_config).await?;
    database.run_migrations("migrations").await?;
    let adapter = {repo_ty}::<Item, i64>::new(database.clone(), "items").await?;
    Ok((database, ItemRepository::new(adapter), url))
}}
"#
            )
        }
    }
}

fn render_clean_presentation(with_validation: bool) -> String {
    if with_validation {
        r#"//! Capa de Presentación HTTP: DTOs validados, `ItemController` y respuestas RFC 9457 (`ApiError`).

use crate::application::{CreateItemCommand, ItemUseCases};
use crate::domain::Item;
use linda::validation::ValidatedJson;
use linda::web::extract::Path;
use linda::web::{ApiError, Json, StatusCode};
use linda::{component, rest_controller};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Deserialize, Serialize, linda::Validate)]
pub struct CreateItemRequest {
    #[validate(required, length(min = 1, max = 120))]
    pub title: String,
}

#[component]
pub struct ItemController {
    #[inject]
    use_cases: Arc<ItemUseCases>,
}

#[rest_controller("/api/v1/items")]
impl ItemController {
    #[get("")]
    async fn list(&self) -> Result<Json<Vec<Item>>, ApiError> {
        Ok(Json(self.use_cases.list().await?))
    }

    #[get("/:id")]
    async fn get(&self, Path(id): Path<i64>) -> Result<Json<Item>, ApiError> {
        Ok(Json(self.use_cases.get(id).await?))
    }

    #[post("")]
    async fn create(
        &self,
        ValidatedJson(body): ValidatedJson<CreateItemRequest>,
    ) -> Result<(StatusCode, Json<Item>), ApiError> {
        let created = self
            .use_cases
            .create(CreateItemCommand { title: body.title })
            .await?;
        Ok((StatusCode::CREATED, Json(created)))
    }
}
"#
        .to_owned()
    } else {
        r#"//! Capa de Presentación HTTP: DTOs, `ItemController` y respuestas RFC 9457 (`ApiError`).

use crate::application::{CreateItemCommand, ItemUseCases};
use crate::domain::Item;
use linda::web::extract::Path;
use linda::web::{ApiError, Json, StatusCode};
use linda::{component, rest_controller};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Deserialize, Serialize)]
pub struct CreateItemRequest {
    pub title: String,
}

#[component]
pub struct ItemController {
    #[inject]
    use_cases: Arc<ItemUseCases>,
}

#[rest_controller("/api/v1/items")]
impl ItemController {
    #[get("")]
    async fn list(&self) -> Result<Json<Vec<Item>>, ApiError> {
        Ok(Json(self.use_cases.list().await?))
    }

    #[get("/:id")]
    async fn get(&self, Path(id): Path<i64>) -> Result<Json<Item>, ApiError> {
        Ok(Json(self.use_cases.get(id).await?))
    }

    #[post("")]
    async fn create(
        &self,
        Json(body): Json<CreateItemRequest>,
    ) -> Result<(StatusCode, Json<Item>), ApiError> {
        let created = self
            .use_cases
            .create(CreateItemCommand { title: body.title })
            .await?;
        Ok((StatusCode::CREATED, Json(created)))
    }
}
"#
        .to_owned()
    }
}

fn render_clean_main(
    starters: &[String],
    backend: Option<DatabaseBackend>,
    server_port: u16,
    _custom_db_url: Option<&str>,
) -> String {
    let has_actuator = starters.iter().any(|s| s.starts_with("actuator"));
    let has_db_health = starters.iter().any(|s| {
        matches!(
            s.as_str(),
            "actuator-sqlx"
                | "actuator-postgres"
                | "actuator-mysql"
                | "actuator-mariadb"
                | "actuator-mssql"
                | "actuator-oracle"
        )
    });

    let repo_setup = match backend {
        None => "    let (repository, _engine) = infrastructure::build_item_repository(&environment).await?;\n"
            .to_owned(),
        Some(db) => {
            let bind = if has_db_health { "database" } else { "_database" };
            format!(
                "    let ({bind}, repository, raw_url) = infrastructure::build_item_repository(&environment).await?;\n\
                 \x20   linda::log_info!(target: \"app\", \"database `{{}}` ready ({{}})\", \"{}\", linda::core::redact_connection_url(&raw_url));\n",
                db.slug()
            )
        }
    };

    let actuator_block = if has_actuator {
        let health_line = match (has_db_health, backend) {
            (true, Some(db)) => format!(
                "        .with_health_check(linda::{}::new(database))?\n",
                db.health_check_type()
            ),
            _ => String::new(),
        };
        format!(
            "    let actuator = linda::Actuator::new()\n\
             \x20       .with_application_context(context.clone())\n\
             {health_line}\
             \x20       .with_uptime_health_check()?\n\
             \x20       .with_info(\"app.name\", env!(\"CARGO_PKG_NAME\"))?\n\
             \x20       .with_info(\"app.version\", env!(\"CARGO_PKG_VERSION\"))?;\n\
             \x20   let router = router.merge(actuator.router());\n"
        )
    } else {
        String::new()
    };

    format!(
        r#"//! Composition Root Clean Architecture generado por `cargo-linda`.

mod application;
mod domain;
mod infrastructure;
mod presentation;

use application::ItemUseCases;
use linda::core::{{ApplicationContext, Environment}};
use linda::linda_application;
use linda::web::Router;
use presentation::ItemController;
use std::sync::Arc;

#[linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {{
    let profiles = if std::env::var_os("LINDA_PROFILE").is_some() {{
        Vec::new()
    }} else {{
        vec![String::from("dev")]
    }};
    let environment = Environment::from_directory(".", profiles)?;
    linda::core::LogRegistry::global().apply_environment(&environment)?;

{repo_setup}    let context = ApplicationContext::new(environment.clone());
    context.register_named_arc("item_repository", Arc::new(repository), Vec::new())?;
    context.register(context.event_bus().clone())?;
    linda::autoconfigure::apply_all(&linda::autoconfigure::enterprise(), &context)?;
    let tracer = context.get::<linda::core::Tracer>()?;

    let use_cases = Arc::new(ItemUseCases::from_context(&context)?);
    context.register_named_arc("item_use_cases", use_cases, vec!["item_repository".to_owned()])?;
    let controller = Arc::new(ItemController::from_context(&context)?);
    context.register_named_arc("item_controller", controller.clone(), vec!["item_use_cases".to_owned()])?;
    context.start()?;

    let router = ItemController::linda_register_routes(Router::new(), controller)
        .route("/", linda::web::get(|| async {{ "Linda Clean Architecture ready" }}));
    let router = linda::web::trace_requests(router, (*tracer).clone());
{actuator_block}    let address: std::net::SocketAddr = environment
        .get_or("server.address", "0.0.0.0:{server_port}")
        .parse()?;
    linda::WebApplication::from_router(router)
        .with_route_descriptions(ItemController::linda_route_descriptions())
        .with_openapi_info(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
        .with_openapi_ui("/docs")
        .serve(address)
        .await?;
    let _ = context.shutdown().await;
    Ok(())
}}
"#
    )
}

fn render_clean_test() -> &'static str {
    r#"use linda::test::{assert_status, response_text, TestClient};
use linda::web::{StatusCode, WebApplication};

#[linda::linda_web_test]
async fn root_health_banner_responds_ok() -> Result<(), Box<dyn std::error::Error>> {
    let app = WebApplication::new().get("/", || async { "Linda Clean Architecture ready" });
    let client = TestClient::new(app.router());
    let response = client.get("/").await?;
    assert_status(&response, StatusCode::OK);
    assert_eq!(response_text(response).await?, "Linda Clean Architecture ready");
    Ok(())
}
"#
}

fn render_clean_readme(name: &str, backend: Option<DatabaseBackend>, server_port: u16) -> String {
    let engine = backend.map_or("en memoria", DatabaseBackend::slug);
    format!(
        "# {name}\n\n\
         Servicio Rust generado con `cargo-linda` bajo **Clean Architecture** (motor de datos: `{engine}`).\n\n\
         ## Estructura de capas\n\n\
         - `src/domain/`: Entidades puras, invariantes y contratos `RepositoryHandle`.\n\
         - `src/application/`: Casos de uso desacoplados de HTTP y motores SQL.\n\
         - `src/infrastructure/`: Configuración de pool (`DatabasePoolConfig`), migraciones y adaptador `{engine}`.\n\
         - `src/presentation/`: DTOs, controlador REST `/api/v1/items` y errores `ApiError` (RFC 9457).\n\
         - `src/main.rs`: *Composition Root* explícito en `0.0.0.0:{server_port}`.\n"
    )
}
