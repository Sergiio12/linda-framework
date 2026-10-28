//! Native DBeaver Community & Enterprise workspace exporter (`.dbeaver/data-sources.json`
//! and `.project`) for SQLite, PostgreSQL, MySQL, MariaDB, Microsoft SQL Server, and Oracle SQL.
//!
//! Designed for zero-friction inspection of schemas and `migrations/` on Windows 10,
//! macOS, and Linux without ever persisting raw passwords to version-controlled files.

use crate::dialect::{DialectError, SqlDialect};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use thiserror::Error;

/// Errors raised when exporting DBeaver project metadata.
#[derive(Debug, Error)]
pub enum DbeaverError {
    #[error(transparent)]
    Dialect(#[from] DialectError),
    #[error("failed to write DBeaver file `{path}`: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

/// Parsed connection metadata translated into DBeaver's JDBC configuration model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbeaverDataSource {
    pub id: String,
    pub name: String,
    pub dialect: SqlDialect,
    pub host: String,
    pub port: Option<u16>,
    pub database: String,
    pub username: Option<String>,
    pub jdbc_url: String,
    pub environment_kind: &'static str,
    pub driver_properties: BTreeMap<String, String>,
}

impl DbeaverDataSource {
    /// Parses a Linda connection string (`sqlite://`, `postgres://`, `mysql://`,
    /// `mariadb://`, `mssql://`/`Server=...;`, `oracle://`/`jdbc:oracle:thin:`)
    /// into a ready-to-render DBeaver data source.
    ///
    /// Passwords embedded in `connection_url` are intentionally stripped; DBeaver
    /// prompts securely or reads OS credential storage (`save-password = false`).
    pub fn from_connection_url(
        project_name: &str,
        connection_url: &str,
    ) -> Result<Self, DbeaverError> {
        let dialect = SqlDialect::from_url(connection_url)?;
        let parsed = parse_endpoint(dialect, connection_url);
        let mut driver_properties = BTreeMap::new();

        let jdbc_url = match dialect {
            SqlDialect::Sqlite => {
                driver_properties.insert("foreign_keys".to_owned(), "true".to_owned());
                driver_properties.insert("journal_mode".to_owned(), "WAL".to_owned());
                format!("jdbc:sqlite:{}", parsed.database)
            }
            SqlDialect::Postgres => {
                let port = parsed.port.unwrap_or(5432);
                format!(
                    "jdbc:postgresql://{}:{}/{}",
                    parsed.host, port, parsed.database
                )
            }
            SqlDialect::MySql => {
                let port = parsed.port.unwrap_or(3306);
                driver_properties.insert("allowPublicKeyRetrieval".to_owned(), "true".to_owned());
                driver_properties.insert("useSSL".to_owned(), "false".to_owned());
                format!("jdbc:mysql://{}:{}/{}", parsed.host, port, parsed.database)
            }
            SqlDialect::MariaDb => {
                let port = parsed.port.unwrap_or(3306);
                format!(
                    "jdbc:mariadb://{}:{}/{}",
                    parsed.host, port, parsed.database
                )
            }
            SqlDialect::Mssql => {
                let port = parsed.port.unwrap_or(1433);
                driver_properties.insert("trustServerCertificate".to_owned(), "true".to_owned());
                format!(
                    "jdbc:sqlserver://{}:{};databaseName={};encrypt=true;trustServerCertificate=true",
                    parsed.host, port, parsed.database
                )
            }
            SqlDialect::Oracle => {
                let port = parsed.port.unwrap_or(1521);
                // Prevents Oracle JDBC Thin 21c/23ai FAN socket delays on Windows 10 workstations.
                driver_properties.insert("oracle.jdbc.fanEnabled".to_owned(), "false".to_owned());
                driver_properties.insert(
                    "v$session.program".to_owned(),
                    format!("linda-{project_name}"),
                );
                format!(
                    "jdbc:oracle:thin:@//{}:{}/{}",
                    parsed.host, port, parsed.database
                )
            }
        };

        let sanitized_project = sanitize_id_fragment(project_name);
        Ok(Self {
            id: format!("linda-{}-{sanitized_project}", dialect.as_str()),
            name: format!("{project_name} ({})", dialect.display_name()),
            dialect,
            host: parsed.host,
            port: parsed.port.or_else(|| dialect.default_port()),
            database: parsed.database,
            username: parsed.username,
            jdbc_url,
            environment_kind: "dev",
            driver_properties,
        })
    }

    /// Overrides the DBeaver connection type (`"dev"`, `"test"`, or `"prod"`).
    pub const fn with_environment_kind(mut self, kind: &'static str) -> Self {
        self.environment_kind = kind;
        self
    }
}

/// Renders a `.dbeaver/data-sources.json` document containing one or more data sources.
pub fn render_data_sources_json(sources: &[DbeaverDataSource]) -> String {
    let mut out = String::from("{\n  \"folders\": {},\n  \"connections\": {");
    if !sources.is_empty() {
        out.push('\n');
    }
    for (idx, src) in sources.iter().enumerate() {
        if idx > 0 {
            out.push_str(",\n");
        }
        out.push_str(&format!(
            "    \"{}\": {{\n      \"provider\": \"{}\",\n      \"driver\": \"{}\",\n      \"name\": \"{}\",\n      \"save-password\": false,\n      \"configuration\": {{\n",
            escape_json(&src.id),
            escape_json(src.dialect.dbeaver_provider()),
            escape_json(src.dialect.dbeaver_driver()),
            escape_json(&src.name),
        ));
        if src.dialect != SqlDialect::Sqlite {
            out.push_str(&format!(
                "        \"host\": \"{}\",\n",
                escape_json(&src.host)
            ));
            if let Some(port) = src.port {
                out.push_str(&format!("        \"port\": \"{port}\",\n"));
            }
        }
        out.push_str(&format!(
            "        \"database\": \"{}\",\n        \"url\": \"{}\",\n        \"type\": \"{}\"",
            escape_json(&src.database),
            escape_json(&src.jdbc_url),
            escape_json(src.environment_kind),
        ));
        if let Some(user) = &src.username {
            if !user.is_empty() {
                out.push_str(&format!(",\n        \"user\": \"{}\"", escape_json(user)));
            }
        }
        if !src.driver_properties.is_empty() {
            out.push_str(",\n        \"properties\": {\n");
            for (p_idx, (k, v)) in src.driver_properties.iter().enumerate() {
                if p_idx > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&format!(
                    "          \"{}\": \"{}\"",
                    escape_json(k),
                    escape_json(v)
                ));
            }
            out.push_str("\n        }");
        }
        out.push_str("\n      }\n    }");
    }
    if !sources.is_empty() {
        out.push('\n');
    }
    out.push_str(
        "  },\n  \"connection-types\": {\n    \"dev\": {\n      \"name\": \"Development\",\n      \"color\": \"255,255,255\",\n      \"description\": \"Linda local/development database\",\n      \"auto-commit\": true,\n      \"confirm-execute\": false,\n      \"confirm-data-change\": false\n    }\n  }\n}\n",
    );
    out
}

/// Renders an Eclipse/DBeaver `.project` descriptor linking SQL `migrations/` and data sources.
pub fn render_dbeaver_project_xml(project_name: &str) -> String {
    let escaped = escape_xml(project_name);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <projectDescription>\n\
         \t<name>{escaped}</name>\n\
         \t<comment>Linda Framework Clean Architecture Database Workspace</comment>\n\
         \t<projects></projects>\n\
         \t<buildSpec></buildSpec>\n\
         \t<natures>\n\
         \t\t<nature>org.jkiss.dbeaver.DBeaverNature</nature>\n\
         \t</natures>\n\
         </projectDescription>\n"
    )
}

/// Writes `.dbeaver/data-sources.json` and `.dbeaver/project-description.xml` under `project_root`.
pub fn write_dbeaver_workspace(
    project_root: impl AsRef<Path>,
    project_name: &str,
    sources: &[DbeaverDataSource],
) -> Result<(), DbeaverError> {
    let dbeaver_dir = project_root.as_ref().join(".dbeaver");
    fs::create_dir_all(&dbeaver_dir).map_err(|source| DbeaverError::Io {
        path: dbeaver_dir.display().to_string(),
        source,
    })?;

    let ds_path = dbeaver_dir.join("data-sources.json");
    fs::write(&ds_path, render_data_sources_json(sources)).map_err(|source| DbeaverError::Io {
        path: ds_path.display().to_string(),
        source,
    })?;

    let proj_path = dbeaver_dir.join("project-description.xml");
    fs::write(&proj_path, render_dbeaver_project_xml(project_name)).map_err(|source| {
        DbeaverError::Io {
            path: proj_path.display().to_string(),
            source,
        }
    })?;

    Ok(())
}

struct ParsedEndpoint {
    host: String,
    port: Option<u16>,
    database: String,
    username: Option<String>,
}

fn parse_endpoint(dialect: SqlDialect, raw: &str) -> ParsedEndpoint {
    let trimmed = raw.trim();

    if dialect == SqlDialect::Sqlite {
        let without_scheme = trimmed
            .strip_prefix("sqlite://")
            .or_else(|| trimmed.strip_prefix("sqlite:"))
            .unwrap_or(trimmed);
        let (path_part, _) = without_scheme
            .split_once('?')
            .unwrap_or((without_scheme, ""));
        let normalized = path_part.replace('\\', "/");
        return ParsedEndpoint {
            host: String::new(),
            port: None,
            database: if normalized.is_empty() {
                "app.db".to_owned()
            } else {
                normalized
            },
            username: None,
        };
    }

    // Handle JDBC Oracle thin URLs: `jdbc:oracle:thin:[user/pass]@//host:port/service`
    if let Some(rest) = trimmed.strip_prefix("jdbc:oracle:thin:") {
        let (creds, endpoint) = rest
            .rsplit_once('@')
            .map_or(("", rest), |(c, e)| (c, e.trim_start_matches("//")));
        let username = creds
            .split_once('/')
            .map(|(u, _)| u.to_owned())
            .filter(|u| !u.is_empty());
        let (host_port, service) = endpoint.split_once('/').unwrap_or((endpoint, "FREEPDB1"));
        let (service, _) = service.split_once('?').unwrap_or((service, ""));
        let (host, port) = split_host_port(host_port, dialect.default_port());
        return ParsedEndpoint {
            host,
            port,
            database: service.to_owned(),
            username,
        };
    }

    // Handle ADO.NET/ODBC semicolon strings (`Server=tcp:host,1433;Database=db;User Id=sa;...`)
    if dialect == SqlDialect::Mssql && trimmed.contains(';') && !trimmed.contains("://") {
        let mut host = "localhost".to_owned();
        let mut port = dialect.default_port();
        let mut database = "master".to_owned();
        let mut username = None;

        for segment in trimmed.split(';') {
            let Some((k, v)) = segment.split_once('=') else {
                continue;
            };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "server" | "data source" | "addr" | "address" => {
                    let clean = val.strip_prefix("tcp:").unwrap_or(val);
                    if let Some((h, p)) = clean.split_once(',') {
                        host = h.trim().to_owned();
                        port = p.trim().parse::<u16>().ok().or(port);
                    } else {
                        let (h, p) = split_host_port(clean, port);
                        host = h;
                        port = p;
                    }
                }
                "database" | "initial catalog" => {
                    if !val.is_empty() {
                        database = val.to_owned();
                    }
                }
                "user id" | "uid" | "user" => {
                    if !val.is_empty() {
                        username = Some(val.to_owned());
                    }
                }
                _ => {}
            }
        }
        return ParsedEndpoint {
            host,
            port,
            database,
            username,
        };
    }

    // Standard URI: `<scheme>://[user[:pass]@]host[:port][/database][?query]`
    let after_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
    let (authority_and_path, _) = after_scheme.split_once('?').unwrap_or((after_scheme, ""));
    let (authority, path_part) = authority_and_path
        .split_once('/')
        .unwrap_or((authority_and_path, ""));

    let (username, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, hp)) => {
            let user = userinfo.split_once(':').map_or(userinfo, |(u, _)| u);
            ((!user.is_empty()).then(|| user.to_owned()), hp)
        }
        None => (None, authority),
    };

    let (host, port) = split_host_port(host_port, dialect.default_port());
    let default_db = match dialect {
        SqlDialect::Oracle => "FREEPDB1",
        SqlDialect::Mssql => "master",
        _ => "app",
    };
    let database = if path_part.trim().is_empty() {
        default_db.to_owned()
    } else {
        path_part.trim_matches('/').to_owned()
    };

    ParsedEndpoint {
        host,
        port,
        database,
        username,
    }
}

fn split_host_port(host_port: &str, default_port: Option<u16>) -> (String, Option<u16>) {
    if host_port.is_empty() {
        return ("localhost".to_owned(), default_port);
    }
    if let Some(rest) = host_port.strip_prefix('[') {
        if let Some((ipv6, tail)) = rest.split_once(']') {
            let port = tail
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .or(default_port);
            return (format!("[{ipv6}]"), port);
        }
    }
    if let Some((h, p)) = host_port.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            let host = if h.is_empty() { "localhost" } else { h };
            return (host.to_owned(), Some(port));
        }
    }
    (host_port.to_owned(), default_port)
}

fn sanitize_id_fragment(name: &str) -> String {
    let out: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if out.is_empty() {
        "app".to_owned()
    } else {
        out
    }
}

fn escape_json(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_dbeaver_oracle_and_mssql_datasources_without_leaking_passwords() {
        let oracle = DbeaverDataSource::from_connection_url(
            "petclinic",
            "oracle://clinic_user:UltraSecret!@10.20.30.40:1521/FREEPDB1",
        )
        .unwrap();
        assert_eq!(oracle.dialect, SqlDialect::Oracle);
        assert_eq!(oracle.dialect.dbeaver_driver(), "oracle_thin");
        assert_eq!(
            oracle.jdbc_url,
            "jdbc:oracle:thin:@//10.20.30.40:1521/FREEPDB1"
        );
        assert_eq!(oracle.username.as_deref(), Some("clinic_user"));
        assert_eq!(
            oracle
                .driver_properties
                .get("oracle.jdbc.fanEnabled")
                .map(String::as_str),
            Some("false")
        );

        let mssql = DbeaverDataSource::from_connection_url(
            "petclinic",
            "Server=tcp:win10-db,1433;Database=petclinic;User Id=sa;Password=TopSecretPassword;",
        )
        .unwrap();
        assert_eq!(mssql.dialect, SqlDialect::Mssql);
        assert_eq!(mssql.host, "win10-db");
        assert_eq!(mssql.port, Some(1433));
        assert_eq!(mssql.database, "petclinic");
        assert_eq!(mssql.username.as_deref(), Some("sa"));

        let json = render_data_sources_json(&[oracle, mssql]);
        assert!(json.contains("\"save-password\": false"));
        assert!(json.contains("\"driver\": \"oracle_thin\""));
        assert!(json.contains("\"driver\": \"mssql_jdbc_ms\""));
        assert!(!json.contains("UltraSecret!"));
        assert!(!json.contains("TopSecretPassword"));
    }

    #[test]
    fn writes_dbeaver_workspace_files_to_disk() {
        let dir = tempfile::tempdir().unwrap();
        let pg = DbeaverDataSource::from_connection_url(
            "orders-api",
            "postgres://orders:secret@localhost:5432/orders_dev",
        )
        .unwrap();
        write_dbeaver_workspace(dir.path(), "orders-api", &[pg]).unwrap();

        let ds = fs::read_to_string(dir.path().join(".dbeaver/data-sources.json")).unwrap();
        assert!(ds.contains("jdbc:postgresql://localhost:5432/orders_dev"));
        assert!(!ds.contains("secret"));

        let proj = fs::read_to_string(dir.path().join(".dbeaver/project-description.xml")).unwrap();
        assert!(proj.contains("org.jkiss.dbeaver.DBeaverNature"));
    }
}
