//! Local multi-database `docker-compose.yml`, OpenTelemetry Jaeger collector, and
//! Windows 10 background service / Windows Defender Firewall generator
//! (`cargo linda generate infra`).

use super::error::input_error;
use super::project::DatabaseBackend;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_infra(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut db: Option<DatabaseBackend> = None;
    let mut with_otel = true;
    let mut port: u16 = 8080;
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
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing directory after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--port" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing port number after `--port`"))?;
                port = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid port `{raw}`")))?;
            }
            "--no-otel" => with_otel = false,
            "--with-otel" => with_otel = true,
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate infra [--db sqlite|postgres|mysql|mariadb|mssql|oracle] [--port 8080] [--no-otel] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate infra` option `{other}`"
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

    let inferred_db = db.or_else(|| detect_db_from_cargo_toml(&root));
    let app_name = detect_package_name(&root).unwrap_or_else(|| "linda-app".to_owned());

    let compose_path = root.join("docker-compose.yml");
    write_infra_file(
        &compose_path,
        &render_docker_compose(&app_name, inferred_db, with_otel),
        force,
    )?;

    let scripts_dir = root.join("scripts");
    fs::create_dir_all(&scripts_dir)?;
    let ps1_path = scripts_dir.join("windows10-service.ps1");
    write_infra_file(
        &ps1_path,
        &render_windows10_service_ps1(&app_name, port),
        force,
    )?;

    println!(
        "Generated infrastructure files ({} + scripts/windows10-service.ps1) in {}",
        inferred_db.map_or("no-sql-container", DatabaseBackend::slug),
        root.display()
    );
    Ok(())
}

fn write_infra_file(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "file `{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

pub(super) fn detect_db_from_cargo_toml(root: &Path) -> Option<DatabaseBackend> {
    let content = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for (needle, backend) in [
        ("data-postgres", DatabaseBackend::Postgres),
        ("data-mysql", DatabaseBackend::MySql),
        ("data-mariadb", DatabaseBackend::MariaDb),
        ("data-mssql", DatabaseBackend::Mssql),
        ("data-oracle", DatabaseBackend::Oracle),
        ("data-sqlx", DatabaseBackend::Sqlite),
    ] {
        if content.contains(needle) {
            return Some(backend);
        }
    }
    None
}

pub(super) fn detect_package_name(root: &Path) -> Option<String> {
    let content = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let (_, val) = rest.split_once('=')?;
            let clean = val.trim().trim_matches('"');
            if !clean.is_empty() {
                return Some(clean.to_owned());
            }
        }
    }
    None
}

fn render_docker_compose(
    app_name: &str,
    backend: Option<DatabaseBackend>,
    with_otel: bool,
) -> String {
    let mut services = String::new();
    let mut volumes = String::new();

    match backend {
        Some(DatabaseBackend::Postgres) => {
            services.push_str(
                "  postgres:\n\
                 \x20   image: postgres:16-alpine\n\
                 \x20   container_name: linda-postgres\n\
                 \x20   restart: unless-stopped\n\
                 \x20   environment:\n\
                 \x20     POSTGRES_USER: postgres\n\
                 \x20     POSTGRES_PASSWORD: ${POSTGRES_PASSWORD:-linda_dev_password}\n\
                 \x20     POSTGRES_DB: linda\n\
                 \x20   ports:\n\
                 \x20     - \"5432:5432\"\n\
                 \x20   volumes:\n\
                 \x20     - pgdata:/var/lib/postgresql/data\n\
                 \x20   healthcheck:\n\
                 \x20     test: [\"CMD-SHELL\", \"pg_isready -U postgres -d linda\"]\n\
                 \x20     interval: 5s\n\
                 \x20     timeout: 5s\n\
                 \x20     retries: 10\n\n",
            );
            volumes.push_str("  pgdata:\n");
        }
        Some(DatabaseBackend::MySql) => {
            services.push_str(
                "  mysql:\n\
                 \x20   image: mysql:8.4\n\
                 \x20   container_name: linda-mysql\n\
                 \x20   restart: unless-stopped\n\
                 \x20   environment:\n\
                 \x20     MYSQL_ROOT_PASSWORD: ${MYSQL_ROOT_PASSWORD:-linda_dev_password}\n\
                 \x20     MYSQL_DATABASE: linda\n\
                 \x20   ports:\n\
                 \x20     - \"3306:3306\"\n\
                 \x20   volumes:\n\
                 \x20     - mysqldata:/var/lib/mysql\n\
                 \x20   healthcheck:\n\
                 \x20     test: [\"CMD\", \"mysqladmin\", \"ping\", \"-h\", \"127.0.0.1\"]\n\
                 \x20     interval: 5s\n\
                 \x20     timeout: 5s\n\
                 \x20     retries: 12\n\n",
            );
            volumes.push_str("  mysqldata:\n");
        }
        Some(DatabaseBackend::MariaDb) => {
            services.push_str(
                "  mariadb:\n\
                 \x20   image: mariadb:11.4\n\
                 \x20   container_name: linda-mariadb\n\
                 \x20   restart: unless-stopped\n\
                 \x20   environment:\n\
                 \x20     MARIADB_ROOT_PASSWORD: ${MARIADB_ROOT_PASSWORD:-linda_dev_password}\n\
                 \x20     MARIADB_DATABASE: linda\n\
                 \x20   ports:\n\
                 \x20     - \"3306:3306\"\n\
                 \x20   volumes:\n\
                 \x20     - mariadbdata:/var/lib/mysql\n\
                 \x20   healthcheck:\n\
                 \x20     test: [\"CMD\", \"healthcheck.sh\", \"--connect\", \"--innodb_initialized\"]\n\
                 \x20     interval: 5s\n\
                 \x20     timeout: 5s\n\
                 \x20     retries: 12\n\n",
            );
            volumes.push_str("  mariadbdata:\n");
        }
        Some(DatabaseBackend::Mssql) => {
            services.push_str(
                "  mssql:\n\
                 \x20   image: mcr.microsoft.com/mssql/server:2022-latest\n\
                 \x20   container_name: linda-mssql\n\
                 \x20   restart: unless-stopped\n\
                 \x20   environment:\n\
                 \x20     ACCEPT_EULA: \"Y\"\n\
                 \x20     MSSQL_PID: \"Developer\"\n\
                 \x20     MSSQL_SA_PASSWORD: ${MSSQL_SA_PASSWORD:-LindaStrong!Pass2026}\n\
                 \x20   ports:\n\
                 \x20     - \"1433:1433\"\n\
                 \x20   volumes:\n\
                 \x20     - mssqldata:/var/opt/mssql\n\n",
            );
            volumes.push_str("  mssqldata:\n");
        }
        Some(DatabaseBackend::Oracle) => {
            services.push_str(
                "  oracle:\n\
                 \x20   image: gvenzl/oracle-free:23-slim-faststart\n\
                 \x20   container_name: linda-oracle\n\
                 \x20   restart: unless-stopped\n\
                 \x20   environment:\n\
                 \x20     ORACLE_PASSWORD: ${ORACLE_PASSWORD:-LindaOraclePass2026}\n\
                 \x20     APP_USER: linda\n\
                 \x20     APP_USER_PASSWORD: ${ORACLE_APP_PASSWORD:-LindaOraclePass2026}\n\
                 \x20   ports:\n\
                 \x20     - \"1521:1521\"\n\
                 \x20   volumes:\n\
                 \x20     - oracledata:/opt/oracle/oradata\n\n",
            );
            volumes.push_str("  oracledata:\n");
        }
        Some(DatabaseBackend::Sqlite) | None => {}
    }

    if with_otel {
        services.push_str(
            "  jaeger:\n\
             \x20   image: jaegertracing/all-in-one:1.62.0\n\
             \x20   container_name: linda-jaeger-otlp\n\
             \x20   restart: unless-stopped\n\
             \x20   environment:\n\
             \x20     COLLECTOR_OTLP_ENABLED: \"true\"\n\
             \x20   ports:\n\
             \x20     - \"16686:16686\"\n\
             \x20     - \"4318:4318\"\n\n",
        );
    }

    if services.is_empty() {
        services.push_str(
            "  valkey:\n\
             \x20   image: valkey/valkey:8-alpine\n\
             \x20   container_name: linda-valkey\n\
             \x20   ports:\n\
             \x20     - \"6379:6379\"\n\n",
        );
    }

    let mut out = format!(
        "# Auto-generated by `cargo linda generate infra` for `{app_name}`\n\
         # Compatible with Docker Desktop on Windows 10 (WSL2), Linux, and macOS.\n\
         services:\n{services}"
    );
    if !volumes.is_empty() {
        out.push_str(&format!("volumes:\n{volumes}"));
    }
    out
}

/// ASCII-only PowerShell 5.1 / 7+ script for Windows 10 background service & firewall management.
pub(super) fn render_windows10_service_ps1(app_name: &str, port: u16) -> String {
    format!(
        r#"# Auto-generated by `cargo linda generate infra`
# Windows 10 PowerShell 5.1 / PowerShell 7+ Service & Firewall helper (ASCII clean).
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateSet("build", "install-task", "start", "stop", "status", "open-firewall", "uninstall-task")]
    [string]$Action = "status",

    [string]$ServiceName = "{app_name}",
    [int]$Port = {port}
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$BinaryPath = Join-Path $RepoRoot "target\release\${{ServiceName}}.exe"

switch ($Action) {{
    "build" {{
        Push-Location $RepoRoot
        try {{
            & cargo build --release --locked
            Write-Host "Built release binary: $BinaryPath"
        }} finally {{
            Pop-Location
        }}
    }}
    "install-task" {{
        if (-not (Test-Path $BinaryPath)) {{
            throw "Release binary not found at $BinaryPath. Run '-Action build' first."
        }}
        $TaskAction = New-ScheduledTaskAction -Execute $BinaryPath -WorkingDirectory $RepoRoot
        $TaskTrigger = New-ScheduledTaskTrigger -AtStartup
        $TaskSettings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
        Register-ScheduledTask -TaskName $ServiceName -Action $TaskAction -Trigger $TaskTrigger -Settings $TaskSettings -Description "Linda Rust Service ($ServiceName)" -Force | Out-Null
        Write-Host "Registered Windows 10 startup task '$ServiceName'."
    }}
    "start" {{
        Start-ScheduledTask -TaskName $ServiceName
        Write-Host "Started task '$ServiceName'."
    }}
    "stop" {{
        Stop-ScheduledTask -TaskName $ServiceName
        Write-Host "Stopped task '$ServiceName'."
    }}
    "status" {{
        $Task = Get-ScheduledTask -TaskName $ServiceName -ErrorAction SilentlyContinue
        if ($null -eq $Task) {{
            Write-Host "Service task '$ServiceName' is not registered."
        }} else {{
            Write-Host ("Task '{{0}}' state: {{1}}" -f $Task.TaskName, $Task.State)
        }}
    }}
    "open-firewall" {{
        $RuleName = "Linda-${{ServiceName}}-TCP-${{Port}}"
        New-NetFirewallRule -DisplayName $RuleName -Direction Inbound -Action Allow -Protocol TCP -LocalPort $Port | Out-Null
        Write-Host "Created Windows Defender Firewall inbound rule '$RuleName' on TCP port $Port."
    }}
    "uninstall-task" {{
        Unregister-ScheduledTask -TaskName $ServiceName -Confirm:$false
        Write-Host "Removed Windows 10 startup task '$ServiceName'."
    }}
}}
"#
    )
}
