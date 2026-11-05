//! GraphQL Schema Definition Language (`SDL`) & Clean Architecture Resolver Port Generator
//! (`cargo linda generate graphql`).
//!
//! Introspects Clean Architecture domain models under `src/domain/*.rs` (falling back
//! to a canonical `Item` domain entity when none exist) and generates:
//! - `graphql/schema.graphql`: GraphQL SDL (`scalar DateTime`, Relay `PageInfo`,
//!   per-entity `type <Entity>`, `<Entity>Connection`, `input Create<Entity>Input`,
//!   `type Query`, and `type Mutation`).
//! - `graphql/resolvers_stub.rs`: framework-agnostic Clean Architecture Rust DTOs and
//!   `pub trait <Entity>GraphqlPort: Send + Sync` resolver traits (decoupled from
//!   `async-graphql` / `juniper` HTTP presentation adapters).

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
struct GraphqlField {
    rust_name: String,
    camel_name: String,
    gql_type: String,
    rust_dto_type: String,
    nullable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GraphqlEntity {
    name: String,
    fields: Vec<GraphqlField>,
}

pub(super) fn generate_graphql(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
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
                    "Usage: cargo linda generate graphql [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate graphql` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let entities = discover_domain_entities(&root.join("src").join("domain"));
    let target_dir = out_dir.unwrap_or_else(|| root.join("graphql"));
    fs::create_dir_all(&target_dir)?;

    let files = [
        (
            target_dir.join("schema.graphql"),
            render_graphql_sdl(&entities),
        ),
        (
            target_dir.join("resolvers_stub.rs"),
            render_rust_resolver_ports(&entities),
        ),
    ];

    for (path, content) in &files {
        if path.exists() && !force {
            return Err(input_error(format!(
                "GraphQL artifact `{}` already exists (pass `--force` to overwrite)",
                path.display()
            )));
        }
        fs::write(path, content)?;
    }

    println!(
        "Generated GraphQL SDL + Clean Architecture resolver stubs ({} entities) in {}",
        entities.len(),
        target_dir.display()
    );
    Ok(())
}

fn discover_domain_entities(domain_dir: &Path) -> Vec<GraphqlEntity> {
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
        entities.push(GraphqlEntity {
            name: "Item".to_owned(),
            fields: vec![
                GraphqlField {
                    rust_name: "id".to_owned(),
                    camel_name: "id".to_owned(),
                    gql_type: "ID".to_owned(),
                    rust_dto_type: "String".to_owned(),
                    nullable: false,
                },
                GraphqlField {
                    rust_name: "name".to_owned(),
                    camel_name: "name".to_owned(),
                    gql_type: "String".to_owned(),
                    rust_dto_type: "String".to_owned(),
                    nullable: false,
                },
            ],
        });
    }
    entities
}

fn parse_primary_struct(src: &str) -> Option<GraphqlEntity> {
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
                    let camel_name = snake_to_camel(&rust_name);
                    let (gql_type, rust_dto_type, nullable) =
                        map_rust_to_graphql(&rust_name, ftype.trim());
                    fields.push(GraphqlField {
                        rust_name,
                        camel_name,
                        gql_type,
                        rust_dto_type,
                        nullable,
                    });
                }
            }
            if !fields.is_empty() {
                return Some(GraphqlEntity { name, fields });
            }
        }
    }
    None
}

fn map_rust_to_graphql(field_name: &str, raw_type: &str) -> (String, String, bool) {
    let t = raw_type.replace(' ', "");
    if let Some(inner) = t.strip_prefix("Option<").and_then(|s| s.strip_suffix('>')) {
        let (gql, dto, _) = map_rust_to_graphql(field_name, inner);
        return (gql, format!("Option<{dto}>"), true);
    }
    if field_name == "id" || field_name.ends_with("_id") {
        return ("ID".to_owned(), "String".to_owned(), false);
    }
    match t.as_str() {
        "bool" => ("Boolean".to_owned(), "bool".to_owned(), false),
        "i8" | "i16" | "i32" | "u8" | "u16" => ("Int".to_owned(), "i32".to_owned(), false),
        "i64" | "u32" | "u64" | "isize" | "usize" => ("Int".to_owned(), "i64".to_owned(), false),
        "f32" | "f64" => ("Float".to_owned(), "f64".to_owned(), false),
        _ => ("String".to_owned(), "String".to_owned(), false),
    }
}

fn snake_to_camel(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut upper_next = false;
    for ch in s.chars() {
        if ch == '_' {
            upper_next = true;
        } else if upper_next {
            out.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn pascal_to_camel(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_ascii_lowercase(), chars.as_str()),
        None => String::new(),
    }
}

fn render_graphql_sdl(entities: &[GraphqlEntity]) -> String {
    let mut sdl = String::from(
        "# Generated by `cargo linda generate graphql` — Clean Architecture GraphQL SDL\n\
         scalar DateTime\n\n\
         type PageInfo {\n\
         \x20 hasNextPage: Boolean!\n\
         \x20 endCursor: String\n\
         }\n\n",
    );

    let mut queries = String::from("type Query {\n  healthStatus: String!\n");
    let mut mutations = String::from("type Mutation {\n");

    for ent in entities {
        let name = &ent.name;
        let camel = pascal_to_camel(name);

        sdl.push_str(&format!("type {name} {{\n"));
        for f in &ent.fields {
            let bang = if f.nullable { "" } else { "!" };
            sdl.push_str(&format!("  {}: {}{bang}\n", f.camel_name, f.gql_type));
        }
        sdl.push_str("}\n\n");

        sdl.push_str(&format!(
            "type {name}Edge {{\n  cursor: String!\n  node: {name}!\n}}\n\n\
             type {name}Connection {{\n  edges: [{name}Edge!]!\n  pageInfo: PageInfo!\n  totalCount: Int!\n}}\n\n"
        ));

        sdl.push_str(&format!("input Create{name}Input {{\n"));
        let mut non_id_count = 0usize;
        for f in &ent.fields {
            if f.rust_name == "id" {
                continue;
            }
            non_id_count += 1;
            let bang = if f.nullable { "" } else { "!" };
            sdl.push_str(&format!("  {}: {}{bang}\n", f.camel_name, f.gql_type));
        }
        if non_id_count == 0 {
            sdl.push_str("  clientMutationId: String\n");
        }
        sdl.push_str("}\n\n");

        queries.push_str(&format!(
            "  {camel}(id: ID!): {name}\n  {camel}s(first: Int = 20, after: String): {name}Connection!\n"
        ));
        mutations.push_str(&format!(
            "  create{name}(input: Create{name}Input!): {name}!\n  delete{name}(id: ID!): Boolean!\n"
        ));
    }

    queries.push_str("}\n\n");
    mutations.push_str("}\n");
    sdl.push_str(&queries);
    sdl.push_str(&mutations);
    sdl
}

fn render_rust_resolver_ports(entities: &[GraphqlEntity]) -> String {
    let mut rs = String::from(
        "//! Generated by `cargo linda generate graphql` — Clean Architecture GraphQL Resolver Ports.\n\
         //! Keeps Domain & Application use cases decoupled from `async-graphql` / `juniper` HTTP adapters.\n\n\
         #[derive(Debug, Clone, PartialEq, Eq)]\n\
         pub struct PageInfoDto {\n\
         \x20   pub has_next_page: bool,\n\
         \x20   pub end_cursor: Option<String>,\n\
         }\n\n\
         #[derive(Debug, Clone, PartialEq, Eq)]\n\
         pub struct GraphqlConnectionDto<T> {\n\
         \x20   pub nodes: Vec<T>,\n\
         \x20   pub page_info: PageInfoDto,\n\
         \x20   pub total_count: usize,\n\
         }\n\n",
    );

    for ent in entities {
        let name = &ent.name;
        rs.push_str("#[derive(Debug, Clone, PartialEq)]\n");
        rs.push_str(&format!("pub struct {name}GraphqlNode {{\n"));
        for f in &ent.fields {
            rs.push_str(&format!("    pub {}: {},\n", f.rust_name, f.rust_dto_type));
        }
        rs.push_str("}\n\n");

        rs.push_str("#[derive(Debug, Clone, PartialEq)]\n");
        rs.push_str(&format!("pub struct Create{name}GraphqlInput {{\n"));
        let mut non_id_count = 0usize;
        for f in &ent.fields {
            if f.rust_name == "id" {
                continue;
            }
            non_id_count += 1;
            rs.push_str(&format!("    pub {}: {},\n", f.rust_name, f.rust_dto_type));
        }
        if non_id_count == 0 {
            rs.push_str("    pub client_mutation_id: Option<String>,\n");
        }
        rs.push_str("}\n\n");

        rs.push_str(&format!(
            "pub trait {name}GraphqlPort: Send + Sync {{\n\
             \x20   fn get_by_id(&self, tenant_id: Option<&str>, id: &str) -> Result<Option<{name}GraphqlNode>, String>;\n\
             \x20   fn list_connection(\n\
             \x20       &self,\n\
             \x20       tenant_id: Option<&str>,\n\
             \x20       first: usize,\n\
             \x20       after: Option<&str>,\n\
             \x20   ) -> Result<GraphqlConnectionDto<{name}GraphqlNode>, String>;\n\
             \x20   fn create(\n\
             \x20       &self,\n\
             \x20       tenant_id: Option<&str>,\n\
             \x20       input: Create{name}GraphqlInput,\n\
             \x20   ) -> Result<{name}GraphqlNode, String>;\n\
             \x20   fn delete(&self, tenant_id: Option<&str>, id: &str) -> Result<bool, String>;\n\
             }}\n\n"
        ));
    }

    rs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_graphql_sdl_relay_connections_and_clean_resolver_ports() {
        let ent = parse_primary_struct(
            "pub struct Invoice {\n    pub id: i64,\n    pub customer_email: String,\n    pub total_cents: i64,\n    pub memo: Option<String>,\n}\n",
        )
        .expect("parsed struct");
        assert_eq!(ent.name, "Invoice");
        let sdl = render_graphql_sdl(std::slice::from_ref(&ent));
        assert!(sdl.contains("type Invoice {"));
        assert!(sdl.contains("customerEmail: String!"));
        assert!(sdl.contains("memo: String\n"));
        assert!(sdl.contains("type InvoiceConnection {"));
        assert!(sdl.contains("createInvoice(input: CreateInvoiceInput!): Invoice!"));

        let rs = render_rust_resolver_ports(&[ent]);
        assert!(rs.contains("pub trait InvoiceGraphqlPort: Send + Sync"));
    }
}
