//! Continuous Point-in-Time Recovery (`PITR`) & WAL Disaster-Recovery Archival Generator
//! (`cargo linda generate backup`).
//!
//! Emits production-ready continuous WAL streaming and PITR recovery manifests in `deploy/backup/`:
//! - `litestream.yml`: continuous SQLite WAL replication to S3 / Azure Blob / GCS with retention.
//! - `walg-pitr-cronjob.yaml`: Kubernetes `batch/v1` `CronJob` executing `wal-g backup-push` + `retain`.
//! - `Restore-LindaPitr.ps1`: 100% ASCII Windows 10 PowerShell 5.1 PITR verification & restore runbook.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_pitr(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut project_root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut bucket = "s3://linda-pitr-backups/wal".to_owned();
    let mut retention_days: u32 = 14;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--path" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--path`"))?;
                project_root = PathBuf::from(val);
            }
            "--out" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--out`"))?;
                out_dir = Some(PathBuf::from(val));
            }
            "--name" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--name`"))?;
                app_name = Some(val.clone());
            }
            "--bucket" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--bucket`"))?;
                bucket = val.clone();
            }
            "--retention-days" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--retention-days`"))?;
                retention_days = val.parse::<u32>().map_err(|_| {
                    input_error(format!(
                        "invalid `--retention-days` `{val}` (expected integer in 1..=3650)"
                    ))
                })?;
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate backup` flag `{other}` (expected `--name`, `--bucket`, `--retention-days`, `--out`, `--path`, or `--force`)"
                )));
            }
        }
        idx += 1;
    }

    if !(1..=3650).contains(&retention_days) {
        return Err(input_error(
            "`--retention-days` must be between 1 and 3650 days",
        ));
    }
    validate_bucket_uri(&bucket)?;

    let resolved_name = match app_name {
        Some(n) => validate_k8s_slug(&n, "--name")?,
        None => infer_app_slug(&project_root),
    };

    let target_dir = out_dir.unwrap_or_else(|| project_root.join("deploy").join("backup"));
    fs::create_dir_all(&target_dir)?;

    let bucket_trimmed = bucket.trim_end_matches('/');
    let litestream_path = target_dir.join("litestream.yml");
    let cronjob_path = target_dir.join("walg-pitr-cronjob.yaml");
    let ps1_path = target_dir.join("Restore-LindaPitr.ps1");

    write_manifest(
        &litestream_path,
        &render_litestream_yaml(&resolved_name, bucket_trimmed, retention_days),
        force,
    )?;
    write_manifest(
        &cronjob_path,
        &render_walg_cronjob_yaml(&resolved_name, bucket_trimmed, retention_days),
        force,
    )?;
    write_manifest(
        &ps1_path,
        &render_restore_powershell(&resolved_name, bucket_trimmed),
        force,
    )?;

    println!(
        "Generated PITR & WAL backup manifests for `{resolved_name}` in `{}`",
        target_dir.display()
    );
    Ok(())
}

fn validate_bucket_uri(uri: &str) -> Result<(), Box<dyn Error>> {
    let trimmed = uri.trim();
    let valid_scheme = trimmed.starts_with("s3://")
        || trimmed.starts_with("azblob://")
        || trimmed.starts_with("gs://")
        || trimmed.starts_with("file://");
    if !valid_scheme || trimmed.len() < 8 {
        return Err(input_error(format!(
            "invalid `--bucket` URI `{uri}` (expected `s3://`, `azblob://`, `gs://`, or `file://` prefix)"
        )));
    }
    if trimmed.chars().any(|ch| {
        ch.is_whitespace()
            || matches!(
                ch,
                '\'' | '"' | '`' | '$' | ';' | '&' | '|' | '<' | '>' | '!'
            )
    }) {
        return Err(input_error(format!(
            "invalid `--bucket` URI `{uri}` (contains whitespace or unsafe shell characters)"
        )));
    }
    Ok(())
}

fn validate_k8s_slug(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
    {
        return Err(input_error(format!(
            "invalid {flag} `{raw}` (expected lowercase RFC 1123 DNS label `[a-z0-9-]`, max 63 chars)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn infer_app_slug(project_root: &Path) -> String {
    let raw = project_root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or_else(|| {
            project_root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "linda-app".to_owned());
    let mut slug = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_') && !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let cleaned = slug.trim_matches('-');
    if cleaned.is_empty() {
        "linda-app".to_owned()
    } else {
        cleaned.chars().take(50).collect()
    }
}

fn write_manifest(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "refusing to overwrite existing `{}` (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_litestream_yaml(app_name: &str, bucket: &str, retention_days: u32) -> String {
    let retention_hours = u64::from(retention_days) * 24;
    format!(
        "# Generated by `cargo linda generate backup` — Continuous SQLite WAL PITR Replication\n\
         addr: \":9090\"\n\
         dbs:\n\
         \x20 - path: /var/lib/linda/{app_name}.db\n\
         \x20   monitor-interval: 1s\n\
         \x20   checkpoint-interval: 1m\n\
         \x20   min-checkpoint-page-count: 1000\n\
         \x20   replicas:\n\
         \x20     - url: {bucket}/{app_name}\n\
         \x20       sync-interval: 1s\n\
         \x20       retention: {retention_hours}h\n\
         \x20       retention-check-interval: 1h\n\
         \x20       snapshot-interval: 24h\n\
         \x20       validation-interval: 6h\n"
    )
}

fn render_walg_cronjob_yaml(app_name: &str, bucket: &str, retention_days: u32) -> String {
    format!(
        "# Generated by `cargo linda generate backup` — PostgreSQL / MySQL WAL-G Basebackup & Retention\n\
         apiVersion: batch/v1\n\
         kind: CronJob\n\
         metadata:\n\
         \x20 name: {app_name}-walg-pitr\n\
         \x20 labels:\n\
         \x20   app.kubernetes.io/name: {app_name}\n\
         \x20   app.kubernetes.io/component: pitr-backup\n\
         \x20   app.kubernetes.io/managed-by: cargo-linda\n\
         spec:\n\
         \x20 schedule: \"15 */6 * * *\"\n\
         \x20 concurrencyPolicy: Forbid\n\
         \x20 successfulJobsHistoryLimit: 3\n\
         \x20 failedJobsHistoryLimit: 3\n\
         \x20 jobTemplate:\n\
         \x20   spec:\n\
         \x20     backoffLimit: 2\n\
         \x20     template:\n\
         \x20       spec:\n\
         \x20         restartPolicy: OnFailure\n\
         \x20         securityContext:\n\
         \x20           runAsNonRoot: true\n\
         \x20           runAsUser: 10001\n\
         \x20           seccompProfile:\n\
         \x20             type: RuntimeDefault\n\
         \x20         containers:\n\
         \x20           - name: walg-backup\n\
         \x20             image: ghcr.io/wal-g/wal-g-pg:latest\n\
         \x20             securityContext:\n\
         \x20               allowPrivilegeEscalation: false\n\
         \x20               readOnlyRootFilesystem: true\n\
         \x20               capabilities:\n\
         \x20                 drop: [\"ALL\"]\n\
         \x20             envFrom:\n\
         \x20               - secretRef:\n\
         \x20                   name: {app_name}-pitr-credentials\n\
         \x20             env:\n\
         \x20               - name: WALG_S3_PREFIX\n\
         \x20                 value: \"{bucket}/{app_name}/walg\"\n\
         \x20               - name: WALG_COMPRESSION_METHOD\n\
         \x20                 value: \"lz4\"\n\
         \x20             command:\n\
         \x20               - /bin/sh\n\
         \x20               - -ec\n\
         \x20               - |\n\
         \x20                 wal-g backup-push \"$PGDATA\"\n\
         \x20                 wal-g delete retain FULL {retention_days} --confirm\n"
    )
}

fn render_restore_powershell(app_name: &str, bucket: &str) -> String {
    format!(
        "#Requires -Version 5.1\n\
         <#\n\
         .SYNOPSIS\n\
             Point-in-Time Recovery (PITR) Restore & SHA-256 Verification Runbook for {app_name}.\n\
         .DESCRIPTION\n\
             Generated by cargo linda generate backup. Compatible with Windows 10 PowerShell 5.1+.\n\
         #>\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$ReplicaUrl = '{bucket}/{app_name}',\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$TargetPath = \"$env:LOCALAPPDATA\\Linda\\Restore\\{app_name}.db\",\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$PointInTimeIso8601 = ''\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $parentDir = Split-Path -Parent $TargetPath\n\
         if (-not (Test-Path -LiteralPath $parentDir)) {{\n\
             New-Item -ItemType Directory -Path $parentDir -Force | Out-Null\n\
         }}\n\n\
         $litestreamArgs = @('restore', '-o', $TargetPath)\n\
         if (-not [string]::IsNullOrWhiteSpace($PointInTimeIso8601)) {{\n\
             $litestreamArgs += @('-timestamp', $PointInTimeIso8601)\n\
         }}\n\
         $litestreamArgs += $ReplicaUrl\n\n\
         Write-Host \"[Linda PITR] Restoring replica $ReplicaUrl -> $TargetPath\"\n\
         if (Get-Command 'litestream' -ErrorAction SilentlyContinue) {{\n\
             & litestream @litestreamArgs\n\
             if ($LASTEXITCODE -ne 0) {{\n\
                 throw \"litestream restore exited with code $LASTEXITCODE\"\n\
             }}\n\
         }} else {{\n\
             Write-Warning 'litestream binary not found in PATH; dry-run completed.'\n\
             return\n\
         }}\n\n\
         $digest = Get-FileHash -LiteralPath $TargetPath -Algorithm SHA256\n\
         [PSCustomObject]@{{\n\
             Application   = '{app_name}'\n\
             ReplicaUrl    = $ReplicaUrl\n\
             RestoredPath  = $TargetPath\n\
             PointInTime   = $PointInTimeIso8601\n\
             Sha256Hex     = $digest.Hash.ToLowerInvariant()\n\
         }}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitr_backup_generator_rejects_invalid_bucket_and_renders_litestream_walg_and_ps1() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_pitr(&[
            "--bucket".to_owned(),
            "Bad Bucket!".to_owned(),
            "--out".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_pitr(&[
            "--name".to_owned(),
            "ledger-core".to_owned(),
            "--bucket".to_owned(),
            "s3://linda-pitr-eu-south-2/ledger".to_owned(),
            "--retention-days".to_owned(),
            "14".to_owned(),
            "--out".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("pitr generation succeeds");

        let ls = std::fs::read_to_string(dir.path().join("litestream.yml")).unwrap();
        assert!(ls.contains("s3://linda-pitr-eu-south-2/ledger"));
        assert!(ls.contains("336h"));

        let cj = std::fs::read_to_string(dir.path().join("walg-pitr-cronjob.yaml")).unwrap();
        assert!(cj.contains("wal-g backup-push"));

        let ps1 = std::fs::read_to_string(dir.path().join("Restore-LindaPitr.ps1")).unwrap();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("Get-FileHash"));
    }
}
