use crate::qr::print_panel;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Json};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use linda_core::qr::{ErrorCorrection, QrRequest};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Cursor, Seek, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const INDEX_HTML: &str = include_str!("../assets/initializr.html");

pub(super) async fn run_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut host = String::from("127.0.0.1");
    let mut port = 8787_u16;
    let mut qr = QrRequest::default();
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda ui [--host 127.0.0.1] [--port 8787] [--qr] [--qr-ascii] \
                     [--qr-invert] [--ec L|M|Q|H]"
                );
                return Ok(());
            }
            "--host" => {
                index += 1;
                host = arguments
                    .get(index)
                    .ok_or("`--host` requires an IP address")?
                    .clone();
            }
            "--port" => {
                index += 1;
                port = arguments
                    .get(index)
                    .ok_or("`--port` requires a port number")?
                    .parse()?;
            }
            "--qr" => qr.enabled = true,
            "--qr-ascii" => {
                qr.enabled = true;
                qr.ascii = true;
            }
            "--qr-invert" => {
                qr.enabled = true;
                qr.inverted = Some(true);
            }
            "--ec" => {
                index += 1;
                let level = arguments
                    .get(index)
                    .ok_or("`--ec` requires an error-correction level (L, M, Q, or H)")?;
                qr.error_correction = ErrorCorrection::parse_level(level)?;
            }
            option if option.starts_with("--ec=") => {
                qr.error_correction = ErrorCorrection::parse_level(&option["--ec=".len()..])?;
            }
            option => return Err(format!("unexpected option `{option}`").into()),
        }
        index += 1;
    }

    if port == 0 {
        return Err("`--port` must be between 1 and 65535".into());
    }

    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    let display_host = match host.as_str() {
        "0.0.0.0" => "127.0.0.1",
        "::" | "::1" => "[::1]",
        host => host,
    };
    println!("Linda Initializr: http://{display_host}:{port}");
    if host != "127.0.0.1" && host != "::1" && host != "localhost" {
        eprintln!("Warning: UI is exposed beyond loopback; avoid untrusted networks.");
    }
    if qr.enabled {
        print_panel(&format!("http://{display_host}:{port}"), qr);
    }
    println!("Press Ctrl-C to stop.");

    let application = Router::new()
        .route("/", get(index_page))
        .route("/api/starter-options", get(starter_options))
        .route("/api/project-defaults", get(project_defaults))
        .route("/api/projects", post(generate_project))
        .layer(DefaultBodyLimit::max(32 * 1024));

    axum::serve(listener, application)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

async fn index_page() -> Html<&'static str> {
    Html(INDEX_HTML)
}

#[derive(Serialize)]
struct ProjectDefaults {
    linda_source: String,
    server_port: u16,
    rust_edition: &'static str,
}

async fn project_defaults() -> Json<ProjectDefaults> {
    Json(ProjectDefaults {
        linda_source: super::project::linda_dependency_source(),
        server_port: super::project::DEFAULT_SERVER_PORT,
        rust_edition: super::project::DEFAULT_RUST_EDITION,
    })
}

#[derive(Serialize)]
struct StarterOption {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    category: &'static str,
}

async fn starter_options() -> Json<Vec<StarterOption>> {
    Json(vec![
        StarterOption {
            id: "web",
            title: "Web y REST",
            description: "Axum, rutas HTTP y servidor listo para arrancar.",
            category: "API",
        },
        StarterOption {
            id: "data",
            title: "Datos en memoria",
            description: "Abstracción Repository con un adaptador en memoria.",
            category: "Datos",
        },
        StarterOption {
            id: "data-sqlx",
            title: "SQLx + SQLite",
            description: "Persistencia embebida, pool y migraciones SQL.",
            category: "Datos",
        },
        StarterOption {
            id: "data-postgres",
            title: "SQLx + PostgreSQL",
            description: "Pool para PostgreSQL local o remoto y migraciones.",
            category: "Datos",
        },
        StarterOption {
            id: "data-mysql",
            title: "SQLx + MySQL",
            description: "Pool para MySQL local o remoto y migraciones.",
            category: "Datos",
        },
        StarterOption {
            id: "security",
            title: "Seguridad",
            description: "JWT, roles, hashing de contraseñas, OAuth2 PKCE y CORS.",
            category: "Seguridad",
        },
        StarterOption {
            id: "actuator",
            title: "Actuator",
            description: "Health, readiness/liveness y métricas Prometheus.",
            category: "Operación",
        },
        StarterOption {
            id: "actuator-sqlx",
            title: "Health de SQLite",
            description: "SQLite integrado con health check de base de datos.",
            category: "Operación",
        },
        StarterOption {
            id: "actuator-postgres",
            title: "Health de PostgreSQL",
            description: "PostgreSQL local o remoto con health check.",
            category: "Operación",
        },
        StarterOption {
            id: "actuator-mysql",
            title: "Health de MySQL",
            description: "MySQL local o remoto con health check.",
            category: "Operación",
        },
        StarterOption {
            id: "validation",
            title: "Validación",
            description: "Reglas para requests y respuestas Problem Details RFC 9457.",
            category: "API",
        },
        StarterOption {
            id: "test",
            title: "Testing",
            description: "Cliente HTTP en proceso, mocks de Repository y helpers de test.",
            category: "Desarrollo",
        },
    ])
}

#[derive(Deserialize)]
struct CreateProjectRequest {
    name: String,
    #[serde(default = "default_project_version")]
    version: String,
    #[serde(default = "default_rust_edition")]
    edition: String,
    #[serde(default)]
    description: String,
    #[serde(default = "default_server_port")]
    server_port: u16,
    starters: Vec<String>,
}

fn default_project_version() -> String {
    "0.1.0".to_owned()
}

fn default_rust_edition() -> String {
    super::project::DEFAULT_RUST_EDITION.to_owned()
}

fn default_server_port() -> u16 {
    super::project::DEFAULT_SERVER_PORT
}

#[derive(Serialize)]
struct ErrorPayload {
    message: String,
}

struct UiError {
    status: StatusCode,
    message: String,
}

impl UiError {
    fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    fn internal() -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: "No se pudo generar el proyecto. Inténtalo de nuevo.".to_owned(),
        }
    }
}

impl IntoResponse for UiError {
    fn into_response(self) -> Response {
        let status = self.status;
        (
            status,
            Json(ErrorPayload {
                message: self.message,
            }),
        )
            .into_response()
    }
}

async fn generate_project(Json(request): Json<CreateProjectRequest>) -> Result<Response, UiError> {
    let name = request.name.trim().to_owned();
    let version = request.version.trim().to_owned();
    let edition = request.edition;
    let description = request.description.trim().to_owned();
    let server_port = request.server_port;
    super::project::validate_project_name(&name)
        .map_err(|error| UiError::bad_request(error.to_string()))?;
    super::project::validate_project_metadata(&version, &description)
        .map_err(|error| UiError::bad_request(error.to_string()))?;
    super::project::validate_rust_edition(&edition)
        .map_err(|error| UiError::bad_request(error.to_string()))?;
    super::project::validate_server_port(server_port)
        .map_err(|error| UiError::bad_request(error.to_string()))?;

    let starters = super::project::parse_starters(&request.starters.join(","))
        .map_err(|error| UiError::bad_request(error.to_string()))?;

    let archive = create_project_archive(
        &name,
        &version,
        &description,
        &edition,
        server_port,
        &starters,
    )
    .map_err(|error| {
        eprintln!("cargo-linda: failed to create Initializr archive: {error}");
        UiError::internal()
    })?;

    let mut response = Response::new(Body::from(archive));
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{name}.zip\""))
        .map_err(|_| UiError::internal())?;
    response
        .headers_mut()
        .insert(CONTENT_DISPOSITION, disposition);
    Ok(response)
}

fn create_project_archive(
    name: &str,
    version: &str,
    description: &str,
    edition: &str,
    server_port: u16,
    starters: &[String],
) -> Result<Vec<u8>, Box<dyn Error>> {
    super::project::validate_project_name(name)?;
    super::project::validate_project_metadata(version, description)?;
    super::project::validate_rust_edition(edition)?;
    super::project::validate_server_port(server_port)?;
    let staging = tempfile::tempdir()?;
    let project_root = staging.path().join(name);
    super::project::scaffold_project_with_options(
        name,
        &project_root,
        starters,
        version,
        description,
        edition,
        server_port,
    )?;

    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    archive.add_directory(format!("{name}/"), options)?;
    append_project_files(&mut archive, &project_root, &project_root, name, options)?;
    Ok(archive.finish()?.into_inner())
}

fn append_project_files<W: Write + Seek>(
    archive: &mut ZipWriter<W>,
    project_root: &Path,
    current_directory: &Path,
    archive_root: &str,
    options: SimpleFileOptions,
) -> Result<(), Box<dyn Error>> {
    let mut entries = fs::read_dir(current_directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let path = entry.path();
        let relative_path = path.strip_prefix(project_root)?;
        let relative_name = relative_path.to_string_lossy().replace('\\', "/");
        let archive_name = format!("{archive_root}/{relative_name}");
        if path.is_dir() {
            archive.add_directory(format!("{archive_name}/"), options)?;
            append_project_files(archive, project_root, &path, archive_root, options)?;
        } else if path.is_file() {
            archive.start_file(archive_name, options)?;
            let mut file = File::open(path)?;
            io::copy(&mut file, archive)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use zip::ZipArchive;

    #[tokio::test]
    async fn exposes_the_supported_database_starters() {
        let Json(options) = starter_options().await;
        let starter_ids = options
            .into_iter()
            .map(|option| option.id)
            .collect::<Vec<_>>();
        assert!(starter_ids.contains(&"data-sqlx"));
        assert!(starter_ids.contains(&"data-postgres"));
        assert!(starter_ids.contains(&"data-mysql"));
        assert!(starter_ids.contains(&"actuator-postgres"));
        assert!(starter_ids.contains(&"actuator-mysql"));
    }

    #[test]
    fn generated_archive_contains_a_runnable_project() {
        let bytes = create_project_archive(
            "hello-linda",
            "1.2.3",
            "A generated web application",
            "2021",
            9091,
            &["web".to_owned()],
        )
        .expect("create project archive");
        let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("open generated ZIP");

        let mut manifest = String::new();
        archive
            .by_name("hello-linda/Cargo.toml")
            .expect("generated manifest")
            .read_to_string(&mut manifest)
            .expect("read generated manifest");
        assert!(manifest.contains("name = \"hello-linda\""));
        assert!(manifest.contains("version = \"1.2.3\""));
        assert!(manifest.contains("edition = \"2021\""));
        assert!(manifest.contains("description = \"A generated web application\""));
        assert!(manifest.contains("features = [\"web\"]"));

        let mut main = String::new();
        archive
            .by_name("hello-linda/src/main.rs")
            .expect("generated entry point")
            .read_to_string(&mut main)
            .expect("read generated entry point");
        assert!(main.contains("Linda is ready"));
        assert!(main.contains("get_or(\"server.address\", \"0.0.0.0:9091\")"));

        let mut application_config = String::new();
        archive
            .by_name("hello-linda/application.toml")
            .expect("generated application configuration")
            .read_to_string(&mut application_config)
            .expect("read generated application configuration");
        assert!(application_config.contains("address = \"0.0.0.0:9091\""));
    }

    #[test]
    fn archive_generation_rejects_path_traversal_names() {
        assert!(create_project_archive(
            "../outside",
            "0.1.0",
            "",
            "2024",
            8080,
            &["web".to_owned()],
        )
        .is_err());
    }
}
