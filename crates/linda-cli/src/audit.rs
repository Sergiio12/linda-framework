//! Static Clean Architecture, secret-hygiene, and SQL migration auditor (`cargo linda audit`).
//!
//! Runs natively inside `cargo-linda` with zero external runtime dependencies (no Python
//! or third-party linters required on Windows 10).

use super::error::input_error;
use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

/// Severity of an audit finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum AuditSeverity {
    Warning,
    Error,
}

impl AuditSeverity {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// One static-analysis finding emitted by [`audit_project`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AuditFinding {
    pub rule: &'static str,
    pub severity: AuditSeverity,
    pub file: String,
    pub line: usize,
    pub message: String,
}

/// Complete audit summary for a project directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AuditReport {
    pub root: PathBuf,
    pub scanned_rust_files: usize,
    pub scanned_config_files: usize,
    pub scanned_migrations: usize,
    pub findings: Vec<AuditFinding>,
}

impl AuditReport {
    pub(super) fn error_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == AuditSeverity::Error)
            .count()
    }

    pub(super) fn warning_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == AuditSeverity::Warning)
            .count()
    }

    pub(super) fn passed(&self, strict: bool) -> bool {
        self.error_count() == 0 && (!strict || self.warning_count() == 0)
    }

    pub(super) fn render_text(&self) -> String {
        let mut out = format!(
            "Linda Project Audit ({})\n  Scanned: {} Rust file(s), {} config file(s), {} SQL migration(s)\n",
            self.root.display(),
            self.scanned_rust_files,
            self.scanned_config_files,
            self.scanned_migrations
        );
        if self.findings.is_empty() {
            out.push_str("  Result: PASS (0 errors, 0 warnings)\n");
            return out;
        }
        for finding in &self.findings {
            out.push_str(&format!(
                "  [{}] {} ({}:{}): {}\n",
                finding.severity.as_str().to_ascii_uppercase(),
                finding.rule,
                finding.file,
                finding.line,
                finding.message
            ));
        }
        out.push_str(&format!(
            "  Summary: {} error(s), {} warning(s)\n",
            self.error_count(),
            self.warning_count()
        ));
        out
    }

    pub(super) fn render_json(&self) -> String {
        let items = self
            .findings
            .iter()
            .map(|f| {
                format!(
                    "{{\"rule\":\"{}\",\"severity\":\"{}\",\"file\":\"{}\",\"line\":{},\"message\":\"{}\"}}",
                    json_escape(f.rule),
                    f.severity.as_str(),
                    json_escape(&f.file),
                    f.line,
                    json_escape(&f.message)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"scannedRustFiles\":{},\"scannedConfigFiles\":{},\"scannedMigrations\":{},\"errors\":{},\"warnings\":{},\"findings\":[{}]}}",
            self.scanned_rust_files,
            self.scanned_config_files,
            self.scanned_migrations,
            self.error_count(),
            self.warning_count(),
            items
        )
    }
}

pub(super) fn audit_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut target = PathBuf::from(".");
    let mut json = false;
    let mut strict = false;
    let mut idx = 0;

    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--path" | "--dir" => {
                idx += 1;
                let value = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--path`"))?;
                target = PathBuf::from(value);
            }
            "--json" => json = true,
            "--strict" => strict = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda audit [--path <dir>] [--json] [--strict]\n\
                     Audits Clean Architecture boundaries, secret hygiene, and SQL migrations."
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unknown `cargo linda audit` flag `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let report = audit_project(&target)?;
    if json {
        println!("{}", report.render_json());
    } else {
        print!("{}", report.render_text());
    }

    if !report.passed(strict) {
        return Err(input_error(format!(
            "audit failed with {} error(s) and {} warning(s)",
            report.error_count(),
            report.warning_count()
        )));
    }
    Ok(())
}

pub(super) fn audit_project(root: &Path) -> Result<AuditReport, Box<dyn Error>> {
    if !root.exists() {
        return Err(input_error(format!(
            "audit directory `{}` does not exist",
            root.display()
        )));
    }
    let mut report = AuditReport {
        root: root.to_path_buf(),
        scanned_rust_files: 0,
        scanned_config_files: 0,
        scanned_migrations: 0,
        findings: Vec::new(),
    };

    let src_dir = root.join("src");
    if src_dir.is_dir() {
        scan_rust_dir(root, &src_dir, &mut report)?;
    }
    scan_config_files(root, &mut report)?;
    let migrations_dir = root.join("migrations");
    if migrations_dir.is_dir() {
        scan_migrations_dir(root, &migrations_dir, &mut report)?;
    }

    Ok(report)
}

const DOMAIN_FORBIDDEN_IMPORTS: &[&str] = &[
    "crate::infrastructure",
    "super::infrastructure",
    "crate::presentation",
    "super::presentation",
    "crate::application",
    "super::application",
    "axum::",
    "sqlx::",
    "tokio::",
    "tower::",
    "tower_http::",
    "reqwest::",
    "jsonwebtoken::",
];

const APPLICATION_FORBIDDEN_IMPORTS: &[&str] = &[
    "crate::infrastructure",
    "super::infrastructure",
    "crate::presentation",
    "super::presentation",
    "axum::",
    "sqlx::",
    "tower::",
    "tower_http::",
];

fn scan_rust_dir(root: &Path, dir: &Path, report: &mut AuditReport) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            scan_rust_dir(root, &path, report)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            report.scanned_rust_files += 1;
            audit_rust_file(root, &path, report)?;
        }
    }
    Ok(())
}

fn audit_rust_file(
    root: &Path,
    path: &Path,
    report: &mut AuditReport,
) -> Result<(), Box<dyn Error>> {
    let rel = relative_slash_path(root, path);
    let layer = if rel.starts_with("src/domain/") || rel == "src/domain.rs" {
        Some(("domain", DOMAIN_FORBIDDEN_IMPORTS))
    } else if rel.starts_with("src/application/") || rel == "src/application.rs" {
        Some(("application", APPLICATION_FORBIDDEN_IMPORTS))
    } else {
        None
    };

    let Some((layer_name, forbidden)) = layer else {
        return Ok(());
    };

    let content = fs::read_to_string(path)?;
    let mut in_test_module = false;
    for (idx, raw_line) in content.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("#[cfg(test)]") {
            in_test_module = true;
        }
        if in_test_module {
            continue;
        }
        if trimmed.starts_with("use ") || trimmed.starts_with("pub use ") {
            for banned in forbidden {
                if trimmed.contains(banned) {
                    report.findings.push(AuditFinding {
                        rule: "clean-arch-boundary",
                        severity: AuditSeverity::Error,
                        file: rel.clone(),
                        line: idx + 1,
                        message: format!(
                            "`{layer_name}` layer must not depend on outer module/framework `{banned}`"
                        ),
                    });
                }
            }
        }
    }
    Ok(())
}

fn scan_config_files(root: &Path, report: &mut AuditReport) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(root)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with("application") && name.ends_with(".toml") && path.is_file() {
            report.scanned_config_files += 1;
            let rel = relative_slash_path(root, &path);
            let content = fs::read_to_string(&path)?;
            for (idx, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                    continue;
                }
                let Some((k, v)) = trimmed.split_once('=') else {
                    continue;
                };
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim().trim_matches('"').trim_matches('\'');
                if val.is_empty() || val.starts_with("${") {
                    continue;
                }
                if key.contains("secret") && val.len() < 32 {
                    report.findings.push(AuditFinding {
                        rule: "weak-secret-length",
                        severity: AuditSeverity::Warning,
                        file: rel.clone(),
                        line: idx + 1,
                        message: format!(
                            "secret key `{}` is shorter than 32 bytes; prefer >= 32 random bytes via `${{ENV_VAR}}`",
                            k.trim()
                        ),
                    });
                } else if key.contains("password") || key.contains("api_key") {
                    report.findings.push(AuditFinding {
                        rule: "plaintext-credential",
                        severity: AuditSeverity::Warning,
                        file: rel.clone(),
                        line: idx + 1,
                        message: format!(
                            "literal credential in `{}`; move secret to `.env` or environment variable",
                            k.trim()
                        ),
                    });
                }
            }
        }
    }
    Ok(())
}

fn scan_migrations_dir(
    root: &Path,
    migrations_dir: &Path,
    report: &mut AuditReport,
) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(migrations_dir)?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    let mut seen_versions = BTreeSet::new();

    for entry in entries {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("sql") {
            continue;
        }
        report.scanned_migrations += 1;
        let rel = relative_slash_path(root, &path);
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            if let Some((prefix, _)) = stem.split_once('_') {
                if !prefix.is_empty()
                    && prefix.chars().all(|c| c.is_ascii_digit() || c == 'V')
                    && !seen_versions.insert(prefix.to_owned())
                {
                    report.findings.push(AuditFinding {
                        rule: "duplicate-migration-version",
                        severity: AuditSeverity::Error,
                        file: rel.clone(),
                        line: 1,
                        message: format!("duplicate migration version prefix `{prefix}`"),
                    });
                }
            }
        }
        let content = fs::read_to_string(&path)?;
        if content.contains("linda-audit: allow-destructive") {
            continue;
        }
        for (idx, line) in content.lines().enumerate() {
            let upper = line.trim().to_ascii_uppercase();
            if upper.starts_with("--") {
                continue;
            }
            if (upper.contains("DROP TABLE") && !upper.contains("IF EXISTS"))
                || upper.contains("TRUNCATE TABLE")
            {
                report.findings.push(AuditFinding {
                    rule: "destructive-sql-migration",
                    severity: AuditSeverity::Warning,
                    file: rel.clone(),
                    line: idx + 1,
                    message: "destructive SQL statement detected; guard with `IF EXISTS` or `-- linda-audit: allow-destructive`".to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn relative_slash_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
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
