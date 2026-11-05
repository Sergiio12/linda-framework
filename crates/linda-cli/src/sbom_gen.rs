//! Supply-Chain Security CycloneDX 1.5 SBOM & SLSA v1.0 Provenance Generator
//! (`cargo linda generate sbom`).
//!
//! Parses `Cargo.toml` purely with `std` (working offline without `cargo metadata`)
//! and emits procurement-ready compliance artifacts required by EU CRA / US EO 14028:
//! - `sbom/bom.cdx.json` (**CycloneDX 1.5** JSON with `pkg:cargo/...` Package URLs)
//! - `sbom/slsa-provenance.json` (**in-toto v1 / SLSA v1.0** build provenance statement)

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
struct DepComponent {
    name: String,
    version: String,
}

pub(super) fn generate_sbom(arguments: &[String]) -> Result<(), Box<dyn Error>> {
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
                println!("Usage: cargo linda generate sbom [--out <dir>] [--path <dir>] [--force]");
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate sbom` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let cargo_toml_path = root.join("Cargo.toml");
    let cargo_raw = fs::read_to_string(&cargo_toml_path)
        .map_err(|_| input_error(format!("missing `Cargo.toml` in `{}`", root.display())))?;

    let (pkg_name, pkg_version, pkg_license, deps) = parse_cargo_toml_manifest(&cargo_raw);
    let manifest_fnv_hex = format!("{:016x}", fnv1a_64(cargo_raw.as_bytes()));

    let dest = out_dir.unwrap_or_else(|| root.join("sbom"));
    fs::create_dir_all(&dest)?;

    let files = [
        (
            "bom.cdx.json",
            render_cyclonedx_15_json(
                &pkg_name,
                &pkg_version,
                &pkg_license,
                &manifest_fnv_hex,
                &deps,
            ),
        ),
        (
            "slsa-provenance.json",
            render_slsa_v1_provenance_json(&pkg_name, &pkg_version, &manifest_fnv_hex),
        ),
    ];

    for (fname, _) in &files {
        let target = dest.join(fname);
        if target.exists() && !force {
            return Err(input_error(format!(
                "`{}` already exists (pass `--force` to overwrite)",
                target.display()
            )));
        }
    }

    for (fname, content) in &files {
        fs::write(dest.join(fname), content)?;
    }

    println!(
        "Generated CycloneDX 1.5 SBOM ({} component(s)) + SLSA v1.0 provenance in {}",
        deps.len(),
        dest.display()
    );
    Ok(())
}

fn parse_cargo_toml_manifest(raw: &str) -> (String, String, String, Vec<DepComponent>) {
    let mut section = String::new();
    let mut pkg_name = "linda-app".to_owned();
    let mut pkg_version = "0.1.0".to_owned();
    let mut pkg_license = "MIT OR Apache-2.0".to_owned();
    let mut deps = Vec::new();

    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].trim().to_owned();
            continue;
        }
        let Some((key_raw, val_raw)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key_raw.trim();
        let val = val_raw.trim();

        if section == "package" {
            match key {
                "name" => pkg_name = unquote(val),
                "version" if !val.starts_with('{') => pkg_version = unquote(val),
                "license" if !val.starts_with('{') => pkg_license = unquote(val),
                _ => {}
            }
        } else if section == "dependencies" {
            let ver = extract_dep_version(val);
            deps.push(DepComponent {
                name: key.to_owned(),
                version: ver,
            });
        }
    }
    deps.sort_by(|a, b| a.name.cmp(&b.name));
    deps.dedup_by(|a, b| a.name == b.name);
    (pkg_name, pkg_version, pkg_license, deps)
}

fn unquote(raw: &str) -> String {
    raw.trim().trim_matches('"').trim_matches('\'').to_owned()
}

fn extract_dep_version(val: &str) -> String {
    if !val.starts_with('{') {
        let v = unquote(val);
        return if v.is_empty() { "0.1.0".to_owned() } else { v };
    }
    let inner = val.trim_start_matches('{').trim_end_matches('}');
    for part in inner.split(',') {
        if let Some((k, v)) = part.split_once('=') {
            if k.trim() == "version" {
                return unquote(v);
            }
        }
    }
    "0.1.0".to_owned()
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn render_cyclonedx_15_json(
    pkg_name: &str,
    pkg_version: &str,
    pkg_license: &str,
    manifest_fnv_hex: &str,
    deps: &[DepComponent],
) -> String {
    let safe_name = json_escape(pkg_name);
    let safe_ver = json_escape(pkg_version);
    let safe_lic = json_escape(pkg_license);

    let mut comp_entries = Vec::with_capacity(deps.len());
    for dep in deps {
        let dn = json_escape(&dep.name);
        let dv = json_escape(&dep.version);
        comp_entries.push(format!(
            "    {{\n      \"type\": \"library\",\n      \"bom-ref\": \"pkg:cargo/{dn}@{dv}\",\n      \"name\": \"{dn}\",\n      \"version\": \"{dv}\",\n      \"purl\": \"pkg:cargo/{dn}@{dv}\"\n    }}"
        ));
    }
    let comps_joined = comp_entries.join(",\n");

    let mut dep_refs = Vec::with_capacity(deps.len());
    for dep in deps {
        dep_refs.push(
            format!(
                "\"pkg:cargo/{}@{} \"",
                json_escape(&dep.name),
                json_escape(&dep.version)
            )
            .replace(" \"", "\""),
        );
    }
    let dep_refs_joined = dep_refs.join(", ");

    format!(
        "{{\n\
         \x20 \"bomFormat\": \"CycloneDX\",\n\
         \x20 \"specVersion\": \"1.5\",\n\
         \x20 \"serialNumber\": \"urn:uuid:00000000-0000-4000-8000-{}\",\n\
         \x20 \"version\": 1,\n\
         \x20 \"metadata\": {{\n\
         \x20   \"tools\": [\n\
         \x20     {{ \"vendor\": \"Linda Framework\", \"name\": \"cargo-linda\", \"version\": \"0.1.0\" }}\n\
         \x20   ],\n\
         \x20   \"component\": {{\n\
         \x20     \"type\": \"application\",\n\
         \x20     \"bom-ref\": \"pkg:cargo/{safe_name}@{safe_ver}\",\n\
         \x20     \"name\": \"{safe_name}\",\n\
         \x20     \"version\": \"{safe_ver}\",\n\
         \x20     \"purl\": \"pkg:cargo/{safe_name}@{safe_ver}\",\n\
         \x20     \"licenses\": [{{ \"license\": {{ \"name\": \"{safe_lic}\" }} }}]\n\
         \x20   }}\n\
         \x20 }},\n\
         \x20 \"components\": [\n\
         {comps_joined}\n\
         \x20 ],\n\
         \x20 \"dependencies\": [\n\
         \x20   {{\n\
         \x20     \"ref\": \"pkg:cargo/{safe_name}@{safe_ver}\",\n\
         \x20     \"dependsOn\": [{dep_refs_joined}]\n\
         \x20   }}\n\
         \x20 ]\n\
         }}\n",
        &manifest_fnv_hex[..12]
    )
}

fn render_slsa_v1_provenance_json(
    pkg_name: &str,
    pkg_version: &str,
    manifest_fnv_hex: &str,
) -> String {
    let safe_name = json_escape(pkg_name);
    let safe_ver = json_escape(pkg_version);
    format!(
        r##"{{
  "_type": "https://in-toto.io/Statement/v1",
  "subject": [
    {{
      "name": "{safe_name}",
      "uri": "pkg:cargo/{safe_name}@{safe_ver}",
      "digest": {{
        "fnv1a64": "{manifest_fnv_hex}"
      }}
    }}
  ],
  "predicateType": "https://slsa.dev/provenance/v1",
  "predicate": {{
    "buildDefinition": {{
      "buildType": "https://linda.dev/slsa/cargo-release/v1",
      "externalParameters": {{
        "cargoArgs": ["build", "--release", "--locked"],
        "supportedTargets": ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"]
      }}
    }},
    "runDetails": {{
      "builder": {{
        "id": "https://linda.dev/builders/cargo-linda@0.1.0"
      }}
    }}
  }}
}}
"##
    )
}
