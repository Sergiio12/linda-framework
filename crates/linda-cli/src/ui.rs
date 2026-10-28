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

    let application = application();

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

/// The Initializr's routes.
///
/// Separate from [`run_command`] so the tests drive the real router —the route
/// table, the JSON field names the page posts, the body limit— without opening a
/// socket; the handlers on their own would not notice a renamed field or a
/// dropped route.
fn application() -> Router {
    Router::new()
        .route("/", get(index_page))
        .route("/api/starter-options", get(starter_options))
        .route("/api/project-defaults", get(project_defaults))
        .route("/api/projects", post(generate_project))
        .layer(DefaultBodyLimit::max(MAXIMUM_REQUEST_BYTES))
}

/// The largest project description the page can post, in bytes.
const MAXIMUM_REQUEST_BYTES: usize = 32 * 1024;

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
            id: "data-mariadb",
            title: "MariaDB",
            description: "Pool nativo para MariaDB, documentos JSON validados y migraciones.",
            category: "Datos",
        },
        StarterOption {
            id: "data-mssql",
            title: "Microsoft SQL Server",
            description: "Adaptador MSSQL (URI/ADO.NET/SSPI Windows 10), pool y migraciones GO.",
            category: "Datos",
        },
        StarterOption {
            id: "data-oracle",
            title: "Oracle Database",
            description: "Adaptador Oracle SQL / PL-SQL, pool y compatibilidad DBeaver.",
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
            id: "actuator-mariadb",
            title: "Health de MariaDB",
            description: "MariaDB integrado con health check de Actuator.",
            category: "Operación",
        },
        StarterOption {
            id: "actuator-mssql",
            title: "Health de SQL Server",
            description: "Microsoft SQL Server con health check de Actuator.",
            category: "Operación",
        },
        StarterOption {
            id: "actuator-oracle",
            title: "Health de Oracle",
            description: "Oracle Database (`SELECT 1 FROM DUAL`) con health check.",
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
    #[serde(default)]
    architecture: Option<String>,
    #[serde(default)]
    with_env: bool,
    #[serde(default)]
    dbeaver: bool,
    #[serde(default)]
    agents: bool,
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
    let architecture = match request.architecture.as_deref() {
        Some(raw) if !raw.trim().is_empty() => crate::clean_scaffold::ArchitectureStyle::parse(raw)
            .map_err(|error| UiError::bad_request(error.to_string()))?,
        _ => crate::clean_scaffold::ArchitectureStyle::Minimal,
    };

    let archive = create_project_archive_with_style(
        &name,
        &version,
        &description,
        &edition,
        server_port,
        &starters,
        architecture,
        request.with_env,
        request.dbeaver,
        request.agents,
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

#[allow(dead_code)]
fn create_project_archive(
    name: &str,
    version: &str,
    description: &str,
    edition: &str,
    server_port: u16,
    starters: &[String],
) -> Result<Vec<u8>, Box<dyn Error>> {
    create_project_archive_with_style(
        name,
        version,
        description,
        edition,
        server_port,
        starters,
        crate::clean_scaffold::ArchitectureStyle::Minimal,
        false,
        false,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn create_project_archive_with_style(
    name: &str,
    version: &str,
    description: &str,
    edition: &str,
    server_port: u16,
    starters: &[String],
    architecture: crate::clean_scaffold::ArchitectureStyle,
    write_dotenv: bool,
    with_dbeaver: bool,
    with_agents: bool,
) -> Result<Vec<u8>, Box<dyn Error>> {
    super::project::validate_project_name(name)?;
    super::project::validate_project_metadata(version, description)?;
    super::project::validate_rust_edition(edition)?;
    super::project::validate_server_port(server_port)?;
    let staging = tempfile::tempdir()?;
    let project_root = staging.path().join(name);
    if architecture == crate::clean_scaffold::ArchitectureStyle::Minimal
        && !write_dotenv
        && !with_dbeaver
        && !with_agents
    {
        super::project::scaffold_project_with_options(
            name,
            &project_root,
            starters,
            version,
            description,
            edition,
            server_port,
        )?;
    } else {
        let req = crate::clean_scaffold::ScaffoldRequest {
            name: name.to_owned(),
            destination: project_root.clone(),
            starters: starters.to_vec(),
            version: version.to_owned(),
            description: description.to_owned(),
            edition: edition.to_owned(),
            server_port,
            architecture,
            dependency_source: crate::clean_scaffold::DependencySource::Auto,
            custom_db_url: None,
            write_dotenv,
            with_dbeaver,
            with_agents,
            allow_existing_dir: false,
        };
        crate::clean_scaffold::scaffold_clean_or_minimal(&req)
            .map_err(|e| -> Box<dyn Error> { e.to_string().into() })?;
    }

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
    use axum::http::{HeaderMap, Method, Request};
    use http_body_util::BodyExt;
    use serde_json::Value;
    use std::io::Read;
    use tower::ServiceExt;
    use zip::ZipArchive;

    /// Drives the real router —the route table, the JSON the page posts, the body
    /// limit— without opening a socket.
    ///
    /// The handlers are tested below on their own; what these tests cover is the
    /// wiring the page depends on: a renamed field, a dropped route or a lost
    /// layer breaks the Initializr in the browser while every handler still
    /// answers.
    async fn call(request: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let response = application()
            .oneshot(request)
            .await
            .expect("router answers");
        let status = response.status();
        let headers = response.headers().clone();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("response body")
            .to_bytes()
            .to_vec();
        (status, headers, body)
    }

    fn get(uri: &str) -> Request<Body> {
        Request::builder()
            .method(Method::GET)
            .uri(uri)
            .body(Body::empty())
            .expect("request")
    }

    fn post(body: &str) -> Request<Body> {
        Request::builder()
            .method(Method::POST)
            .uri("/api/projects")
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .expect("request")
    }

    #[tokio::test]
    async fn the_router_serves_the_page_and_the_catalogue_it_reads() {
        let (status, headers, body) = call(get("/")).await;
        assert_eq!(status, StatusCode::OK);
        let content_type = headers
            .get(CONTENT_TYPE)
            .expect("content type")
            .to_str()
            .expect("ascii header");
        assert!(content_type.starts_with("text/html"), "{content_type}");
        assert!(String::from_utf8(body)
            .expect("utf-8 page")
            .contains("<html"));

        let (status, _, body) = call(get("/api/starter-options")).await;
        assert_eq!(status, StatusCode::OK);
        let options: Value = serde_json::from_slice(&body).expect("json catalogue");
        let options = options.as_array().expect("array of starters");
        let first = options.first().expect("at least one starter");
        for field in ["id", "title", "description", "category"] {
            assert!(first.get(field).is_some(), "the page reads `{field}`");
        }
        let ids = options
            .iter()
            .filter_map(|option| option["id"].as_str())
            .collect::<Vec<_>>();
        assert!(ids.contains(&"actuator-postgres"), "{ids:?}");
    }

    #[tokio::test]
    async fn the_router_answers_the_defaults_the_page_prefills() {
        let (status, headers, body) = call(get("/api/project-defaults")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            headers
                .get(CONTENT_TYPE)
                .expect("content type")
                .to_str()
                .expect("ascii header"),
            "application/json"
        );
        let defaults: Value = serde_json::from_slice(&body).expect("json defaults");
        let source = defaults["linda_source"].as_str().expect("linda_source");
        assert!(source.contains("path = "), "{source}");
        assert_eq!(
            defaults["server_port"].as_u64(),
            Some(u64::from(crate::project::DEFAULT_SERVER_PORT))
        );
        assert_eq!(
            defaults["rust_edition"].as_str(),
            Some(crate::project::DEFAULT_RUST_EDITION)
        );
    }

    #[tokio::test]
    async fn the_router_returns_the_archive_the_page_downloads() {
        let (status, headers, body) = call(post(
            r#"{"name":"ui-router","version":"3.4.5","edition":"2021",
                "description":"Generado por el router","server_port":9099,
                "starters":["web","validation"]}"#,
        ))
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            headers
                .get(CONTENT_TYPE)
                .expect("content type")
                .to_str()
                .expect("ascii header"),
            "application/zip"
        );
        assert_eq!(
            headers
                .get(CONTENT_DISPOSITION)
                .expect("content disposition")
                .to_str()
                .expect("ascii header"),
            "attachment; filename=\"ui-router.zip\""
        );

        let mut archive = ZipArchive::new(Cursor::new(body)).expect("open generated ZIP");
        let mut manifest = String::new();
        archive
            .by_name("ui-router/Cargo.toml")
            .expect("generated manifest")
            .read_to_string(&mut manifest)
            .expect("read generated manifest");
        assert!(manifest.contains("version = \"3.4.5\""), "{manifest}");
        assert!(manifest.contains("edition = \"2021\""), "{manifest}");
        assert!(
            manifest.contains("description = \"Generado por el router\""),
            "{manifest}"
        );

        let mut application_config = String::new();
        archive
            .by_name("ui-router/application.toml")
            .expect("generated configuration")
            .read_to_string(&mut application_config)
            .expect("read generated configuration");
        assert!(
            application_config.contains("address = \"0.0.0.0:9099\""),
            "{application_config}"
        );
    }

    #[tokio::test]
    async fn the_router_answers_a_bad_request_with_json_instead_of_failing() {
        // A name that escapes the target directory: the handler's own validation.
        let (status, headers, body) =
            call(post(r#"{"name":"../escape","starters":["web"]}"#)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            headers
                .get(CONTENT_TYPE)
                .expect("content type")
                .to_str()
                .expect("ascii header"),
            "application/json"
        );
        let payload: Value = serde_json::from_slice(&body).expect("json error");
        assert!(
            payload["message"]
                .as_str()
                .is_some_and(|message| !message.is_empty()),
            "{payload}"
        );

        // Malformed JSON and a missing field are the extractor's rejections: the
        // page gets an answer, not a connection reset.
        let (status, _, _) = call(post("{")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _, _) = call(post(r#"{"name":"sin-starters"}"#)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        // The wrong content type never reaches the handler.
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/projects")
            .header(CONTENT_TYPE, "text/plain")
            .body(Body::from(r#"{"name":"plano","starters":["web"]}"#))
            .expect("request");
        let (status, _, _) = call(request).await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }

    #[tokio::test]
    async fn the_router_bounds_the_body_it_accepts() {
        let oversized = format!(
            r#"{{"name":"demasiado-grande","description":"{}","starters":["web"]}}"#,
            "a".repeat(MAXIMUM_REQUEST_BYTES)
        );
        let (status, _, _) = call(post(&oversized)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    }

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
