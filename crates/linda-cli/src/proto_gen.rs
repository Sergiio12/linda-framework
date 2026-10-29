//! Protocol Buffers v3 (`proto3`), Buf v2 lint policy, and C++20 DTO generator
//! (`cargo linda generate grpc`).
//!
//! Introspects Clean Architecture domain models under `src/domain/*.rs` (falling back
//! to a canonical `Item` domain message when none exist) and generates:
//! - `proto/<service>.proto` (`syntax = "proto3";` with C#, Java, Go, and PHP options)
//! - `proto/buf.yaml` (`version: v2` lint + breaking-change rules)
//! - `proto/<service>_dto.hpp` (C++20 strongly typed DTO structs for Windows 10 MSVC / Clang / GCC)

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProtoField {
    name: String,
    proto_type: String,
    cpp_type: String,
    optional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProtoEntity {
    name: String,
    fields: Vec<ProtoField>,
}

pub(super) fn generate_grpc(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut package_override: Option<String> = None;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--package" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--package`"))?;
                package_override = Some(validate_proto_package(raw)?);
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
                    "Usage: cargo linda generate grpc [--package <pkg.v1>] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate grpc` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let service_slug = detect_service_slug(&root);
    let package = match package_override {
        Some(p) => p,
        None => format!("{service_slug}.v1"),
    };
    let entities = discover_domain_entities(&root.join("src").join("domain"));

    let target_dir = out_dir.unwrap_or_else(|| root.join("proto"));
    fs::create_dir_all(&target_dir)?;

    let files = [
        (
            target_dir.join(format!("{service_slug}.proto")),
            render_proto3(&package, &service_slug, &entities),
        ),
        (target_dir.join("buf.yaml"), render_buf_yaml()),
        (
            target_dir.join(format!("{service_slug}_dto.hpp")),
            render_cpp20_dto_header(&service_slug, &entities),
        ),
    ];

    for (path, body) in &files {
        if path.exists() && !force {
            return Err(input_error(format!(
                "`{}` already exists (pass `--force` to overwrite)",
                path.display()
            )));
        }
        fs::write(path, body)?;
    }

    println!(
        "Generated {} gRPC/Protobuf contract file(s) for `{}` in {}",
        files.len(),
        package,
        target_dir.display()
    );
    Ok(())
}

fn validate_proto_package(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('.')
        || trimmed.ends_with('.')
        || trimmed.contains("..")
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.'))
    {
        return Err(input_error(format!(
            "invalid Protobuf package `{raw}`: use lowercase ASCII identifiers separated by `.` (e.g. `orders.v1`)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn detect_service_slug(root: &Path) -> String {
    if let Ok(cargo_toml) = fs::read_to_string(root.join("Cargo.toml")) {
        for line in cargo_toml.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("name") {
                let rest = rest.trim_start();
                if let Some(rest) = rest.strip_prefix('=') {
                    let val = rest.trim().trim_matches('"').trim_matches('\'');
                    let slug: String = val
                        .chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() {
                                c.to_ascii_lowercase()
                            } else {
                                '_'
                            }
                        })
                        .collect();
                    let cleaned = slug.trim_matches('_');
                    if !cleaned.is_empty() && cleaned.as_bytes()[0].is_ascii_alphabetic() {
                        return cleaned.to_owned();
                    }
                }
            }
        }
    }
    "linda_service".to_owned()
}

fn discover_domain_entities(domain_dir: &Path) -> Vec<ProtoEntity> {
    let mut entities = Vec::new();
    if let Ok(entries) = fs::read_dir(domain_dir) {
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
        paths.sort();
        for path in paths {
            if path.extension().and_then(|s| s.to_str()) != Some("rs") {
                continue;
            }
            if path.file_name().and_then(|s| s.to_str()) == Some("mod.rs") {
                continue;
            }
            if let Ok(src) = fs::read_to_string(&path) {
                entities.extend(parse_domain_structs(&src));
            }
        }
    }
    if entities.is_empty() {
        entities.push(ProtoEntity {
            name: "Item".to_owned(),
            fields: vec![
                ProtoField {
                    name: "id".to_owned(),
                    proto_type: "string".to_owned(),
                    cpp_type: "std::string".to_owned(),
                    optional: false,
                },
                ProtoField {
                    name: "name".to_owned(),
                    proto_type: "string".to_owned(),
                    cpp_type: "std::string".to_owned(),
                    optional: false,
                },
            ],
        });
    }
    entities
}

fn parse_domain_structs(src: &str) -> Vec<ProtoEntity> {
    let mut out = Vec::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(after) = trimmed.strip_prefix("pub struct ") {
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty()
                && !name.ends_with("Id")
                && !name.ends_with("Error")
                && trimmed.ends_with('{')
            {
                let mut fields = Vec::new();
                i += 1;
                while i < lines.len() {
                    let fline = lines[i].trim();
                    if fline.starts_with('}') {
                        break;
                    }
                    if let Some(fspec) = fline.strip_prefix("pub ") {
                        if let Some((fname, ftype)) = fspec.trim_end_matches(',').split_once(':') {
                            let fname = fname.trim();
                            let (proto_type, cpp_type, optional) = map_rust_to_proto_and_cpp(ftype);
                            if !fname.is_empty() {
                                fields.push(ProtoField {
                                    name: fname.to_owned(),
                                    proto_type,
                                    cpp_type,
                                    optional,
                                });
                            }
                        }
                    }
                    i += 1;
                }
                if !fields.is_empty() {
                    out.push(ProtoEntity { name, fields });
                }
            }
        }
        i += 1;
    }
    out
}

fn map_rust_to_proto_and_cpp(raw_rust_type: &str) -> (String, String, bool) {
    let t = raw_rust_type.trim();
    if let Some(inner) = t.strip_prefix("Option<").and_then(|s| s.strip_suffix('>')) {
        let (pt, ct, _) = map_rust_to_proto_and_cpp(inner);
        return (pt, format!("std::optional<{ct}>"), true);
    }
    match t {
        "i64" | "isize" => ("int64".to_owned(), "std::int64_t".to_owned(), false),
        "i32" | "i16" | "i8" => ("int32".to_owned(), "std::int32_t".to_owned(), false),
        "u64" | "usize" => ("uint64".to_owned(), "std::uint64_t".to_owned(), false),
        "u32" | "u16" | "u8" => ("uint32".to_owned(), "std::uint32_t".to_owned(), false),
        "f64" => ("double".to_owned(), "double".to_owned(), false),
        "f32" => ("float".to_owned(), "float".to_owned(), false),
        "bool" => ("bool".to_owned(), "bool".to_owned(), false),
        _ => ("string".to_owned(), "std::string".to_owned(), false),
    }
}

fn to_pascal_case(slug: &str) -> String {
    let mut out = String::new();
    for part in slug.split('_').filter(|p| !p.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        "LindaService".to_owned()
    } else {
        out
    }
}

fn render_proto3(package: &str, service_slug: &str, entities: &[ProtoEntity]) -> String {
    let pascal_svc = to_pascal_case(service_slug);
    let mut messages = String::new();
    let mut rpcs = String::new();

    for entity in entities {
        let name = &entity.name;
        messages.push_str(&format!("message {name} {{\n"));
        for (idx, f) in entity.fields.iter().enumerate() {
            let opt = if f.optional { "optional " } else { "" };
            messages.push_str(&format!(
                "  {opt}{} {} = {};\n",
                f.proto_type,
                f.name,
                idx + 1
            ));
        }
        messages.push_str("}\n\n");
        messages.push_str(&format!(
            "message Get{name}Request {{\n  string id = 1;\n}}\n\n\
             message List{name}Request {{\n  uint32 page_size = 1;\n  string page_token = 2;\n}}\n\n\
             message List{name}Response {{\n  repeated {name} items = 1;\n  string next_page_token = 2;\n}}\n\n"
        ));
        rpcs.push_str(&format!(
            "  rpc Get{name}(Get{name}Request) returns ({name});\n\
             \x20 rpc List{name}(List{name}Request) returns (List{name}Response);\n"
        ));
    }

    format!(
        r##"// Generated by `cargo linda generate grpc` — Protocol Buffers v3 contract.
syntax = "proto3";

package {package};

option csharp_namespace = "Linda.Grpc.{pascal_svc}";
option java_multiple_files = true;
option java_package = "dev.linda.grpc.{service_slug}";
option go_package = "linda/{service_slug}/v1;{service_slug}v1";
option php_namespace = "Linda\\Grpc\\{pascal_svc}";

service {pascal_svc}Service {{
{rpcs}}}

{messages}"##
    )
}

fn render_buf_yaml() -> String {
    "version: v2\nlint:\n  use:\n    - STANDARD\nbreaking:\n  use:\n    - FILE\n".to_owned()
}

fn render_cpp20_dto_header(service_slug: &str, entities: &[ProtoEntity]) -> String {
    let mut structs = String::new();
    for entity in entities {
        structs.push_str(&format!("struct {}Dto {{\n", entity.name));
        for f in &entity.fields {
            structs.push_str(&format!("    {} {}{{}};\n", f.cpp_type, f.name));
        }
        structs.push_str("};\n\n");
    }

    format!(
        r##"// Generated by `cargo linda generate grpc` — C++20 DTO header (Windows 10 MSVC / Clang / GCC).
#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace linda::rpc::{service_slug} {{

{structs}}} // namespace linda::rpc::{service_slug}
"##
    )
}
