//! AsyncAPI 3.0.0 Event-Driven Architecture (`EDA`) & CloudEvents Catalog Generator
//! (`cargo linda generate asyncapi`).
//!
//! Introspects Clean Architecture domain models under `src/domain/*.rs` (falling back
//! to a canonical `Item` domain entity when none exist) and generates:
//! - `asyncapi/asyncapi.json`: valid **AsyncAPI 3.0.0** specification declaring
//!   CNCF CloudEvents v1.0.2 channels (`dev.linda.<service>.<entity>.created.v1`),
//!   `send`/`receive` operations, and JSON Schema message payloads.
//! - `asyncapi/event_handlers_stub.rs`: framework-agnostic Clean Architecture Rust
//!   event publisher/consumer ports (`pub trait <Entity>EventStreamPort: Send + Sync`).

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
struct AsyncField {
    rust_name: String,
    json_type: &'static str,
    rust_dto_type: String,
    required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AsyncEntity {
    name: String,
    snake_name: String,
    fields: Vec<AsyncField>,
}

pub(super) fn generate_asyncapi(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut service_override: Option<String> = None;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--service" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--service`"))?;
                service_override = Some(sanitize_slug(raw));
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--out`"))?;
                out_dir = Some(PathBuf::from(raw));
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate asyncapi [--service <slug>] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate asyncapi` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let service_slug = service_override.unwrap_or_else(|| detect_service_slug(&root));
    let entities = discover_domain_entities(&root.join("src").join("domain"));
    let target_dir = out_dir.unwrap_or_else(|| root.join("asyncapi"));
    fs::create_dir_all(&target_dir)?;

    let files = [
        (
            target_dir.join("asyncapi.json"),
            render_asyncapi_3_json(&service_slug, &entities),
        ),
        (
            target_dir.join("event_handlers_stub.rs"),
            render_event_stream_ports(&entities),
        ),
    ];

    for (path, content) in &files {
        if path.exists() && !force {
            return Err(input_error(format!(
                "AsyncAPI artifact `{}` already exists (pass `--force` to overwrite)",
                path.display()
            )));
        }
        fs::write(path, content)?;
    }

    println!(
        "Generated AsyncAPI 3.0.0 spec + Clean Architecture event ports ({} entities) in {}",
        entities.len(),
        target_dir.display()
    );
    Ok(())
}

fn sanitize_slug(raw: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "linda-service".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn detect_service_slug(root: &Path) -> String {
    if let Ok(cargo) = fs::read_to_string(root.join("Cargo.toml")) {
        for line in cargo.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("name") {
                if let Some((_, val)) = rest.split_once('=') {
                    let clean = val.trim().trim_matches('"').trim_matches('\'');
                    if !clean.is_empty() {
                        return sanitize_slug(clean);
                    }
                }
            }
        }
    }
    "linda-service".to_owned()
}

fn pascal_to_snake(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn discover_domain_entities(domain_dir: &Path) -> Vec<AsyncEntity> {
    let mut entities = Vec::new();
    if let Ok(read_dir) = fs::read_dir(domain_dir) {
        let mut paths: Vec<PathBuf> = read_dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().and_then(|s| s.to_str()) == Some("rs")
                    && p.file_stem().and_then(|s| s.to_str()) != Some("mod")
            })
            .collect();
        paths.sort();

        for path in paths {
            if let Ok(src) = fs::read_to_string(&path) {
                if let Some(ent) = parse_primary_struct(&src) {
                    entities.push(ent);
                }
            }
        }
    }

    if entities.is_empty() {
        entities.push(AsyncEntity {
            name: "Item".to_owned(),
            snake_name: "item".to_owned(),
            fields: vec![
                AsyncField {
                    rust_name: "id".to_owned(),
                    json_type: "integer",
                    rust_dto_type: "i64".to_owned(),
                    required: true,
                },
                AsyncField {
                    rust_name: "name".to_owned(),
                    json_type: "string",
                    rust_dto_type: "String".to_owned(),
                    required: true,
                },
            ],
        });
    }
    entities
}

fn parse_primary_struct(src: &str) -> Option<AsyncEntity> {
    let lines: Vec<&str> = src.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub struct ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty()
                || name.ends_with("Created")
                || name.ends_with("Updated")
                || name.ends_with("Deleted")
                || name.ends_with("Event")
                || !trimmed.ends_with('{')
            {
                continue;
            }
            let mut fields = Vec::new();
            for body_line in lines.iter().skip(idx + 1) {
                let bt = body_line.trim();
                if bt.starts_with('}') {
                    break;
                }
                if bt.starts_with('#') || bt.starts_with("//") || bt.is_empty() {
                    continue;
                }
                let clean = bt.strip_prefix("pub ").unwrap_or(bt).trim_end_matches(',');
                if let Some((fname, ftype)) = clean.split_once(':') {
                    let rust_name = fname.trim().to_owned();
                    let (json_type, rust_dto_type, required) = map_rust_to_schema(ftype.trim());
                    fields.push(AsyncField {
                        rust_name,
                        json_type,
                        rust_dto_type,
                        required,
                    });
                }
            }
            if !fields.is_empty() {
                let snake_name = pascal_to_snake(&name);
                return Some(AsyncEntity {
                    name,
                    snake_name,
                    fields,
                });
            }
        }
    }
    None
}

fn map_rust_to_schema(raw_type: &str) -> (&'static str, String, bool) {
    let t = raw_type.replace(' ', "");
    if let Some(inner) = t.strip_prefix("Option<").and_then(|s| s.strip_suffix('>')) {
        let (jt, dto, _) = map_rust_to_schema(inner);
        return (jt, format!("Option<{dto}>"), false);
    }
    match t.as_str() {
        "bool" => ("boolean", "bool".to_owned(), true),
        "i8" | "i16" | "i32" | "u8" | "u16" => ("integer", "i32".to_owned(), true),
        "i64" | "u32" | "u64" | "isize" | "usize" => ("integer", "i64".to_owned(), true),
        "f32" | "f64" => ("number", "f64".to_owned(), true),
        _ => ("string", "String".to_owned(), true),
    }
}

fn render_asyncapi_3_json(service_slug: &str, entities: &[AsyncEntity]) -> String {
    let svc_dot = service_slug.replace('-', ".");
    let mut channels = Vec::new();
    let mut operations = Vec::new();
    let mut messages = Vec::new();
    let mut schemas = Vec::new();

    for ent in entities {
        let name = &ent.name;
        let snake = &ent.snake_name;
        let ch_id = format!("{snake}Created");
        let address = format!("dev.linda.{svc_dot}.{snake}.created.v1");

        channels.push(format!(
            "    \"{ch_id}\": {{\n      \"address\": \"{address}\",\n      \"messages\": {{\n        \"{name}CreatedEvent\": {{ \"$ref\": \"#/components/messages/{name}CreatedEvent\" }}\n      }}\n    }}"
        ));
        operations.push(format!(
            "    \"publish{name}Created\": {{\n      \"action\": \"send\",\n      \"channel\": {{ \"$ref\": \"#/channels/{ch_id}\" }}\n    }},\n    \"consume{name}Created\": {{\n      \"action\": \"receive\",\n      \"channel\": {{ \"$ref\": \"#/channels/{ch_id}\" }}\n    }}"
        ));
        messages.push(format!(
            "      \"{name}CreatedEvent\": {{\n        \"name\": \"{name}CreatedEvent\",\n        \"contentType\": \"application/cloudevents+json\",\n        \"headers\": {{ \"$ref\": \"#/components/schemas/CloudEventsHeaders\" }},\n        \"payload\": {{ \"$ref\": \"#/components/schemas/{name}Payload\" }}\n      }}"
        ));

        let props: Vec<String> = ent
            .fields
            .iter()
            .map(|f| {
                format!(
                    "          \"{}\": {{ \"type\": \"{}\" }}",
                    f.rust_name, f.json_type
                )
            })
            .collect();
        let reqs: Vec<String> = ent
            .fields
            .iter()
            .filter(|f| f.required)
            .map(|f| format!("\"{}\"", f.rust_name))
            .collect();
        schemas.push(format!(
            "      \"{name}Payload\": {{\n        \"type\": \"object\",\n        \"required\": [{}],\n        \"properties\": {{\n{}\n        }}\n      }}",
            reqs.join(", "),
            props.join(",\n")
        ));
    }

    schemas.push(
        "      \"CloudEventsHeaders\": {\n        \"type\": \"object\",\n        \"required\": [\"ce-specversion\", \"ce-id\", \"ce-source\", \"ce-type\"],\n        \"properties\": {\n          \"ce-specversion\": { \"type\": \"string\", \"const\": \"1.0\" },\n          \"ce-id\": { \"type\": \"string\" },\n          \"ce-source\": { \"type\": \"string\" },\n          \"ce-type\": { \"type\": \"string\" },\n          \"traceparent\": { \"type\": \"string\" }\n        }\n      }".to_owned(),
    );

    format!(
        "{{\n  \"asyncapi\": \"3.0.0\",\n  \"info\": {{\n    \"title\": \"{service_slug} Event Stream\",\n    \"version\": \"1.0.0\",\n    \"description\": \"CNCF CloudEvents v1.0.2 & AsyncAPI 3.0.0 specification generated by cargo-linda\"\n  }},\n  \"defaultContentType\": \"application/cloudevents+json\",\n  \"channels\": {{\n{}\n  }},\n  \"operations\": {{\n{}\n  }},\n  \"components\": {{\n    \"messages\": {{\n{}\n    }},\n    \"schemas\": {{\n{}\n    }}\n  }}\n}}\n",
        channels.join(",\n"),
        operations.join(",\n"),
        messages.join(",\n"),
        schemas.join(",\n")
    )
}

fn render_event_stream_ports(entities: &[AsyncEntity]) -> String {
    let mut rs = String::from(
        "//! Generated by `cargo linda generate asyncapi` — Clean Architecture Event-Driven Ports.\n\
         //! Decouples Domain & Application use cases from Kafka / NATS / RabbitMQ / Outbox brokers.\n\n\
         #[derive(Debug, Clone, PartialEq, Eq)]\n\
         pub struct EventEnvelopeMeta {\n\
         \x20   pub event_id: String,\n\
         \x20   pub source: String,\n\
         \x20   pub tenant_id: Option<String>,\n\
         \x20   pub traceparent: Option<String>,\n\
         \x20   pub occurred_at_millis: u64,\n\
         }\n\n",
    );

    for ent in entities {
        let name = &ent.name;
        rs.push_str("#[derive(Debug, Clone, PartialEq)]\n");
        rs.push_str(&format!("pub struct {name}CreatedPayload {{\n"));
        for f in &ent.fields {
            rs.push_str(&format!("    pub {}: {},\n", f.rust_name, f.rust_dto_type));
        }
        rs.push_str("}\n\n");

        rs.push_str(&format!(
            "pub trait {name}EventStreamPort: Send + Sync {{\n\
             \x20   fn publish_created(\n\
             \x20       &self,\n\
             \x20       meta: &EventEnvelopeMeta,\n\
             \x20       payload: &{name}CreatedPayload,\n\
             \x20   ) -> Result<(), String>;\n\
             \x20   fn on_created_received(\n\
             \x20       &self,\n\
             \x20       meta: &EventEnvelopeMeta,\n\
             \x20       payload: {name}CreatedPayload,\n\
             \x20   ) -> Result<(), String>;\n\
             }}\n\n"
        ));
    }

    rs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_asyncapi_3_0_spec_and_clean_event_stream_ports() {
        let ent = parse_primary_struct(
            "pub struct Shipment {\n    pub id: i64,\n    pub tracking_code: String,\n    pub insured: bool,\n}\n",
        )
        .expect("parsed struct");
        let spec = render_asyncapi_3_json("logistics-api", std::slice::from_ref(&ent));
        assert!(spec.contains("\"asyncapi\": \"3.0.0\""));
        assert!(spec.contains("dev.linda.logistics.api.shipment.created.v1"));
        assert!(spec.contains("publishShipmentCreated"));
        assert!(spec.contains("application/cloudevents+json"));

        let stubs = render_event_stream_ports(&[ent]);
        assert!(stubs.contains("pub trait ShipmentEventStreamPort: Send + Sync"));
    }
}
