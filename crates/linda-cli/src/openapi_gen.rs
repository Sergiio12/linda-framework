//! Static OpenAPI 3.1.0 contract exporter (`cargo linda generate openapi`) and
//! standalone DBeaver workspace generator (`cargo linda generate dbeaver`).
//!
//! Pure-`std` implementation scanning `#[rest_controller]` routes without booting
//! the runtime server so CI/CD pipelines, Azure API Management, Postman/Bruno, and
//! Windows 10 DBeaver workspaces (`%APPDATA%\DBeaverData\workspace6`) can consume
//! contract artifacts offline.

use super::clean_scaffold::write_dbeaver_files;
use super::error::input_error;
use super::infra_gen::{detect_db_from_cargo_toml, detect_package_name};
use super::project::DatabaseBackend;
use super::sdk_gen::{discover_endpoints, DiscoveredEndpoint};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

/// Entrypoint for `cargo linda generate openapi`.
pub(super) fn generate_openapi(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_path: Option<PathBuf> = None;
    let mut server_url = "http://127.0.0.1:8080".to_owned();
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing directory after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing file path after `--out`"))?;
                out_path = Some(PathBuf::from(raw));
            }
            "--server" | "--base-url" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing URL after `--server`"))?;
                server_url = raw.trim_end_matches('/').to_owned();
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate openapi [--server <url>] [--out <file>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate openapi` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let src_dir = root.join("src");
    if !src_dir.is_dir() {
        return Err(input_error(format!(
            "missing `src/` directory in `{}`",
            root.display()
        )));
    }

    let endpoints = discover_endpoints(&src_dir)?;
    let title = detect_package_name(&root).unwrap_or_else(|| "linda-service".to_owned());
    let version = detect_package_version(&root).unwrap_or_else(|| "0.1.0".to_owned());

    let dest = out_path.unwrap_or_else(|| root.join("openapi.json"));
    if dest.exists() && !force {
        return Err(input_error(format!(
            "OpenAPI file `{}` already exists (pass `--force` to overwrite)",
            dest.display()
        )));
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let doc = render_openapi_31_json(&title, &version, &server_url, &endpoints);
    fs::write(&dest, doc)?;
    println!(
        "Generated OpenAPI 3.1.0 contract ({} endpoint(s)) at {}",
        endpoints.len(),
        dest.display()
    );
    Ok(())
}

/// Entrypoint for `cargo linda generate dbeaver`.
pub(super) fn generate_dbeaver(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut db: Option<DatabaseBackend> = None;
    let mut db_url_override: Option<String> = None;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--db" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing engine after `--db`"))?;
                db = Some(DatabaseBackend::from_name(raw).ok_or_else(|| {
                    input_error(format!(
                        "unknown database `{raw}` (expected sqlite, postgres, mysql, mariadb, mssql, or oracle)"
                    ))
                })?);
            }
            "--db-url" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing URL after `--db-url`"))?;
                db_url_override = Some(raw.clone());
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing directory after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate dbeaver [--db sqlite|postgres|mysql|mariadb|mssql|oracle] [--db-url <url>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate dbeaver` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    if !root.exists() {
        return Err(input_error(format!(
            "target directory `{}` does not exist",
            root.display()
        )));
    }

    let data_sources_file = root.join(".dbeaver/data-sources.json");
    if data_sources_file.exists() && !force {
        return Err(input_error(format!(
            "DBeaver configuration `{}` already exists (pass `--force` to overwrite)",
            data_sources_file.display()
        )));
    }

    let resolved_db = db
        .or_else(|| detect_db_from_cargo_toml(&root))
        .unwrap_or(DatabaseBackend::Sqlite);
    let project_name = detect_package_name(&root).unwrap_or_else(|| "linda-app".to_owned());
    let effective_url = db_url_override
        .as_deref()
        .unwrap_or_else(|| resolved_db.default_url());

    write_dbeaver_files(&root, &project_name, resolved_db, effective_url)?;
    println!(
        "Generated DBeaver workspace ({}) in {}/.dbeaver (Windows 10: File -> Open Projects from File System)",
        resolved_db.slug(),
        root.display()
    );
    Ok(())
}

fn detect_package_version(root: &Path) -> Option<String> {
    let content = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("version") {
            let (_, val) = rest.split_once('=')?;
            let clean = val.trim().trim_matches('"');
            if !clean.is_empty() {
                return Some(clean.to_owned());
            }
        }
    }
    None
}

fn normalize_oas_path(raw: &str) -> String {
    let mut segs = Vec::new();
    for seg in raw.split('/') {
        if let Some(param) = seg.strip_prefix(':') {
            segs.push(format!("{{{param}}}"));
        } else {
            segs.push(seg.to_owned());
        }
    }
    let joined = segs.join("/");
    if joined.is_empty() {
        "/".to_owned()
    } else {
        joined
    }
}

pub(super) fn render_openapi_31_json(
    title: &str,
    version: &str,
    server_url: &str,
    endpoints: &[DiscoveredEndpoint],
) -> String {
    let mut grouped: BTreeMap<String, Vec<&DiscoveredEndpoint>> = BTreeMap::new();
    for ep in endpoints {
        grouped
            .entry(normalize_oas_path(&ep.full_path))
            .or_default()
            .push(ep);
    }

    let mut path_entries = Vec::with_capacity(grouped.len());
    for (oas_path, methods) in grouped {
        let mut op_entries = Vec::with_capacity(methods.len());
        for ep in methods {
            let verb = ep.method.to_ascii_lowercase();
            let has_body = matches!(verb.as_str(), "post" | "put" | "patch");
            let ok_code = if verb == "post" { "201" } else { "200" };
            let params_json = ep
                .path_params
                .iter()
                .map(|p| {
                    format!(
                        "{{\"name\":\"{}\",\"in\":\"path\",\"required\":true,\"schema\":{{\"type\":\"string\"}}}}",
                        escape_json(p)
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            let body_field = if has_body {
                ",\"requestBody\":{\"required\":true,\"content\":{\"application/json\":{\"schema\":{\"type\":\"object\"}}}}"
            } else {
                ""
            };
            op_entries.push(format!(
                "\"{}\":{{\"operationId\":\"{}\",\"summary\":\"{}\",\"parameters\":[{}]{body_field},\"responses\":{{\"{ok_code}\":{{\"description\":\"Successful response\",\"content\":{{\"application/json\":{{\"schema\":{{\"type\":\"object\"}}}}}}}},\"400\":{{\"$ref\":\"#/components/responses/ProblemError\"}},\"401\":{{\"$ref\":\"#/components/responses/ProblemError\"}},\"422\":{{\"$ref\":\"#/components/responses/ProblemError\"}},\"500\":{{\"$ref\":\"#/components/responses/ProblemError\"}}}}}}",
                escape_json(&verb),
                escape_json(&ep.fn_name),
                escape_json(&format!("{} {}", ep.method, oas_path)),
                params_json,
            ));
        }
        path_entries.push(format!(
            "\"{}\":{{{}}}",
            escape_json(&oas_path),
            op_entries.join(",")
        ));
    }

    format!(
        "{{\n\
         \x20 \"openapi\": \"3.1.0\",\n\
         \x20 \"jsonSchemaDialect\": \"https://spec.openapis.org/oas/3.1/dialect/base\",\n\
         \x20 \"info\": {{\n\
         \x20   \"title\": \"{}\",\n\
         \x20   \"version\": \"{}\"\n\
         \x20 }},\n\
         \x20 \"servers\": [{{\"url\": \"{}\"}}],\n\
         \x20 \"paths\": {{{}}},\n\
         \x20 \"components\": {{\n\
         \x20   \"securitySchemes\": {{\n\
         \x20     \"bearerAuth\": {{\"type\": \"http\", \"scheme\": \"bearer\", \"bearerFormat\": \"JWT\"}},\n\
         \x20     \"apiKeyAuth\": {{\"type\": \"apiKey\", \"in\": \"header\", \"name\": \"x-api-key\"}}\n\
         \x20   }},\n\
         \x20   \"schemas\": {{\n\
         \x20     \"ProblemDetails\": {{\n\
         \x20       \"type\": \"object\",\n\
         \x20       \"required\": [\"type\", \"title\", \"status\"],\n\
         \x20       \"properties\": {{\n\
         \x20         \"type\": {{\"type\": \"string\", \"format\": \"uri-reference\"}},\n\
         \x20         \"title\": {{\"type\": \"string\"}},\n\
         \x20         \"status\": {{\"type\": \"integer\"}},\n\
         \x20         \"detail\": {{\"type\": \"string\"}},\n\
         \x20         \"instance\": {{\"type\": \"string\"}}\n\
         \x20       }}\n\
         \x20     }}\n\
         \x20   }},\n\
         \x20   \"responses\": {{\n\
         \x20     \"ProblemError\": {{\n\
         \x20       \"description\": \"RFC 9457 Problem Details error response\",\n\
         \x20       \"content\": {{\n\
         \x20         \"application/problem+json\": {{\n\
         \x20           \"schema\": {{\"$ref\": \"#/components/schemas/ProblemDetails\"}}\n\
         \x20         }}\n\
         \x20       }}\n\
         \x20     }}\n\
         \x20   }}\n\
         \x20 }}\n\
         }}\n",
        escape_json(title),
        escape_json(version),
        escape_json(server_url),
        path_entries.join(",")
    )
}

fn escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
