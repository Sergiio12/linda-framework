//! Multiplatform & Windows 10 environment, toolchain, Clean Architecture,
//! migration, DBeaver, and `.agents` health diagnostics (`cargo linda doctor`).

use crate::error::input_error;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CheckLevel {
    Ok,
    Warn,
    Fail,
}

impl CheckLevel {
    const fn tag(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }

    const fn json_status(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DoctorItem {
    pub id: &'static str,
    pub level: CheckLevel,
    pub summary: String,
}

#[derive(Clone, Debug)]
pub(super) struct DoctorReport {
    pub root: PathBuf,
    pub host_os: &'static str,
    pub items: Vec<DoctorItem>,
}

impl DoctorReport {
    pub(super) fn has_failures(&self) -> bool {
        self.items.iter().any(|i| i.level == CheckLevel::Fail)
    }

    pub(super) fn render_text(&self) -> String {
        let mut out = format!(
            "Linda Doctor — {} (host: {})\n",
            self.root.display(),
            self.host_os
        );
        for item in &self.items {
            out.push_str(&format!(
                "  [{:<4}] {:<20} {}\n",
                item.level.tag(),
                item.id,
                item.summary
            ));
        }
        out
    }

    pub(super) fn render_json(&self) -> String {
        let mut out = format!(
            "{{\n  \"host_os\": \"{}\",\n  \"healthy\": {},\n  \"checks\": [\n",
            self.host_os,
            if self.has_failures() { "false" } else { "true" }
        );
        for (idx, item) in self.items.iter().enumerate() {
            if idx > 0 {
                out.push_str(",\n");
            }
            out.push_str(&format!(
                "    {{\"id\": \"{}\", \"status\": \"{}\", \"summary\": \"{}\"}}",
                item.id,
                item.level.json_status(),
                escape_json(&item.summary)
            ));
        }
        out.push_str("\n  ]\n}\n");
        out
    }
}

#[allow(dead_code)]
pub(super) fn doctor_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = std::env::current_dir()?;
    let mut json = false;
    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--help" | "-h" => {
                println!("Usage: cargo linda doctor [--path <dir>] [--json]");
                return Ok(());
            }
            "--json" => json = true,
            "--path" => {
                idx += 1;
                let dir = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(dir);
            }
            other => return Err(input_error(format!("unexpected option `{other}`"))),
        }
        idx += 1;
    }

    let report = inspect_workspace(&root);
    if json {
        print!("{}", report.render_json());
    } else {
        print!("{}", report.render_text());
    }
    if report.has_failures() {
        return Err(input_error(
            "one or more required environment checks failed",
        ));
    }
    Ok(())
}

pub(super) fn inspect_workspace(root: &Path) -> DoctorReport {
    let mut items = Vec::new();
    let hw = linda_core::hardware::HardwareProfile::detect();
    let tuning = hw.recommend_tuning(linda_core::hardware::WorkloadKind::MixedWebSql);
    items.push(DoctorItem {
        id: "hardware.cpu",
        level: CheckLevel::Ok,
        summary: format!(
            "{} logical core(s) ({}/{}, {}-byte cache line, recommended SQL max_connections={})",
            hw.logical_cores, hw.arch, hw.os, hw.cache_line_bytes, tuning.sql_pool_max_connections
        ),
    });
    items.push(probe_rustc());
    items.push(probe_c_toolchain());
    items.extend(inspect_project_files(root));
    DoctorReport {
        root: root.to_path_buf(),
        host_os: std::env::consts::OS,
        items,
    }
}

fn probe_rustc() -> DoctorItem {
    let output = Command::new("rustc").arg("--version").output();
    let Ok(out) = output else {
        return DoctorItem {
            id: "rustc",
            level: CheckLevel::Fail,
            summary: "rustc not found on PATH (install stable Rust >= 1.88 via https://rustup.rs)"
                .to_owned(),
        };
    };
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let version_token = text.split_whitespace().nth(1).unwrap_or("");
    let is_prerelease = version_token.contains('-');
    let mut parts = version_token.split('.');
    let major = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if major > 1 || (major == 1 && minor >= 88 && !is_prerelease) {
        DoctorItem {
            id: "rustc",
            level: CheckLevel::Ok,
            summary: text,
        }
    } else {
        DoctorItem {
            id: "rustc",
            level: CheckLevel::Warn,
            summary: format!("found `{text}` (Linda recommends stable Rust >= 1.88.0)"),
        }
    }
}

fn probe_c_toolchain() -> DoctorItem {
    let is_windows = cfg!(windows)
        || std::env::var("OS")
            .map(|v| v.eq_ignore_ascii_case("Windows_NT"))
            .unwrap_or(false);
    if is_windows {
        let has_cl = Command::new("where")
            .arg("cl.exe")
            .output()
            .is_ok_and(|o| o.status.success());
        let summary = if has_cl {
            "Windows 10/11 MSVC C/C++ compiler (`cl.exe`) detected on PATH".to_owned()
        } else {
            "Windows 10/11 host: `cl.exe` not in current PATH (run `tools\\check-windows-toolchain.ps1` to verify VS Build Tools)".to_owned()
        };
        DoctorItem {
            id: "toolchain.native",
            level: if has_cl {
                CheckLevel::Ok
            } else {
                CheckLevel::Warn
            },
            summary,
        }
    } else {
        let has_cc = Command::new("cc").arg("--version").output().is_ok();
        DoctorItem {
            id: "toolchain.native",
            level: if has_cc {
                CheckLevel::Ok
            } else {
                CheckLevel::Warn
            },
            summary: if has_cc {
                "POSIX C compiler (`cc`) available for native SQLite/TLS builds".to_owned()
            } else {
                "`cc` not found on PATH; native C builds (SQLite) may require build-essential"
                    .to_owned()
            },
        }
    }
}

pub(super) fn inspect_project_files(root: &Path) -> Vec<DoctorItem> {
    let mut items = Vec::new();
    let cargo_toml = root.join("Cargo.toml");
    if cargo_toml.is_file() {
        items.push(DoctorItem {
            id: "cargo.manifest",
            level: CheckLevel::Ok,
            summary: "Cargo.toml present".to_owned(),
        });
    } else {
        items.push(DoctorItem {
            id: "cargo.manifest",
            level: CheckLevel::Warn,
            summary: "no Cargo.toml in target directory".to_owned(),
        });
    }

    let clean_layers = ["domain", "application", "infrastructure", "presentation"];
    let present_layers: Vec<&str> = clean_layers
        .iter()
        .copied()
        .filter(|layer| root.join("src").join(layer).is_dir())
        .collect();
    if present_layers.len() == clean_layers.len() {
        items.push(DoctorItem {
            id: "architecture",
            level: CheckLevel::Ok,
            summary: "Clean Architecture 4-layer layout (`domain`, `application`, `infrastructure`, `presentation`) verified".to_owned(),
        });
    } else if root.join("crates/linda-core").is_dir() {
        items.push(DoctorItem {
            id: "architecture",
            level: CheckLevel::Ok,
            summary: "Linda Framework multi-crate workspace root detected".to_owned(),
        });
    } else if root.join("src/main.rs").is_file() {
        items.push(DoctorItem {
            id: "architecture",
            level: CheckLevel::Ok,
            summary: "minimal single-module Rust service (`src/main.rs`)".to_owned(),
        });
    }

    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
    let ignores_dotenv = gitignore.lines().any(|line| {
        let t = line.trim();
        t == ".env" || t == "/.env"
    });
    if root.join(".env").is_file() && !ignores_dotenv {
        items.push(DoctorItem {
            id: "security.dotenv",
            level: CheckLevel::Warn,
            summary: "`.env` exists on disk but is not listed in `.gitignore`".to_owned(),
        });
    } else {
        items.push(DoctorItem {
            id: "security.dotenv",
            level: CheckLevel::Ok,
            summary: "`.env` secret exclusion rules verified".to_owned(),
        });
    }

    let migrations_dir = root.join("migrations");
    if migrations_dir.is_dir() {
        match summarize_migrations_dir(&migrations_dir) {
            Ok(count) => items.push(DoctorItem {
                id: "migrations",
                level: CheckLevel::Ok,
                summary: format!("{count} valid SQL migration script(s) in `migrations/`"),
            }),
            Err(problem) => items.push(DoctorItem {
                id: "migrations",
                level: CheckLevel::Fail,
                summary: problem,
            }),
        }
    }

    if root.join(".dbeaver/data-sources.json").is_file() {
        items.push(DoctorItem {
            id: "dbeaver",
            level: CheckLevel::Ok,
            summary: "DBeaver `.dbeaver/data-sources.json` configured".to_owned(),
        });
    }

    if root.join(".agents").is_dir() {
        items.push(DoctorItem {
            id: "agents",
            level: CheckLevel::Ok,
            summary: "AI agent workspace `.agents/` present".to_owned(),
        });
    }

    items
}

pub(super) fn summarize_migrations_dir(dir: &Path) -> Result<usize, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("cannot read `migrations/`: {e}"))?;
    let mut versions: BTreeMap<u128, String> = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("sql") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".sql") else {
            continue;
        };
        let Some((ver_str, desc)) = stem.split_once('_') else {
            return Err(format!(
                "invalid migration filename `{name}` (expected `<version>_<description>.sql`)"
            ));
        };
        let Ok(ver) = ver_str.parse::<u128>() else {
            return Err(format!("non-numeric migration version in `{name}`"));
        };
        if ver == 0 || desc.trim().is_empty() {
            return Err(format!("invalid migration metadata in `{name}`"));
        }
        if let Some(prev) = versions.insert(ver, name.to_owned()) {
            return Err(format!(
                "duplicate migration version `{ver}` in `{prev}` and `{name}`"
            ));
        }
    }
    Ok(versions.len())
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}
