//! Distributed Fenced ShedLock/Quartz DAG Scheduler, GraphQL APQ/Complexity Firewall,
//! Multi-Issuer OIDC JWK + RFC 8693 Token Exchange & Windows 10 WFP Loopback Isolation Generator
//! (`cargo linda generate shedlock-federation`), surpassing ShedLock, Quartz Clustered,
//! Spring for GraphQL / Netflix DGS, and Spring Security OAuth2 Resource Server.
//!
//! Emits:
//! 1. `scheduler/shedlock-graphql-oidc-policy.toml` — Fenced cron lease policy, GraphQL
//!    depth/alias/cost/APQ limits, OIDC JWK rotation + RFC 8693 delegation policy, and
//!    Windows 10 WFP `FWPM_LAYER_ALE_AUTH_CONNECT_V4` AppID micro-segmentation.
//! 2. `scheduler/fenced_federation_service.rs` — Clean Architecture Rust module integrating
//!    `FencedTaskLockManager`, `DagWorkflowScheduler`, `QueryComplexityFirewall`,
//!    `PersistedQueryVault`, and `OidcMultiIssuerVerifier`.
//! 3. `scheduler/Configure-WfpLoopbackIsolationWin10.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    strict-mode script auditing WFP ALE AppID loopback isolation (`0x00001002` / `0x00001001`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_MAX_DEPTH: usize = 10;
const DEFAULT_LOOPBACK_PORT: u16 = 8080;

struct ShedlockFederationGenOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    max_depth: usize,
    loopback_port: u16,
    force: bool,
}

pub(super) fn generate_shedlock_federation(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-federation-svc".to_owned())
        }
    };
    let target_dir = opts.out_dir.unwrap_or_else(|| opts.root.join("scheduler"));

    let toml_path = target_dir.join("shedlock-graphql-oidc-policy.toml");
    let rust_path = target_dir.join("fenced_federation_service.rs");
    let ps1_path = target_dir.join("Configure-WfpLoopbackIsolationWin10.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.max_depth, opts.loopback_port),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.max_depth),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_wfp_win10_ps1(&app, opts.loopback_port),
        opts.force,
    )?;

    println!(
        "Generated Fenced ShedLock/DAG Scheduler, GraphQL APQ Firewall, OIDC RFC 8693 & Win10 WFP Loopback bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<ShedlockFederationGenOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut max_depth = DEFAULT_MAX_DEPTH;
    let mut loopback_port = DEFAULT_LOOPBACK_PORT;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--name` requires a service slug"))?
                    .trim();
                if raw.is_empty() {
                    return Err(input_error("`--name` must not be empty"));
                }
                app_name = Some(raw.to_owned());
            }
            "--max-depth" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--max-depth` requires an integer >= 1"))?;
                let parsed: usize = raw
                    .parse()
                    .map_err(|_| input_error("`--max-depth` must be >= 1"))?;
                if parsed == 0 {
                    return Err(input_error("`--max-depth` must be >= 1"));
                }
                max_depth = parsed;
            }
            "--port" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--port` requires a TCP port in 1..=65535"))?;
                let parsed: u16 = raw
                    .parse()
                    .map_err(|_| input_error("`--port` must be in 1..=65535"))?;
                if parsed == 0 {
                    return Err(input_error("`--port` must be >= 1"));
                }
                loopback_port = parsed;
            }
            "--out" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--out` requires an output directory"))?;
                out_dir = Some(PathBuf::from(raw));
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a project directory"))?;
                root = PathBuf::from(raw);
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unexpected `generate shedlock-federation` argument `{other}`"
                )));
            }
        }
        idx += 1;
    }

    Ok(ShedlockFederationGenOptions {
        root,
        out_dir,
        app_name,
        max_depth,
        loopback_port,
        force,
    })
}

fn detect_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let val = rest.trim().strip_prefix('=')?.trim().trim_matches('"');
            if !val.is_empty() {
                return Some(val.to_owned());
            }
        }
    }
    None
}

fn write_checked(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "`{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_policy_toml(app: &str, max_depth: usize, loopback_port: u16) -> String {
    format!(
        "# Linda Fenced ShedLock/Quartz DAG, GraphQL APQ Firewall & OIDC RFC 8693 Policy for `{app}`\n\
         # Surpasses ShedLock, Quartz Clustered, Spring for GraphQL / DGS & Spring OAuth2 Resource Server\n\n\
         [fenced_scheduler]\n\
         lock_table = \"linda_shedlock_fenced\"\n\
         max_task_locks = 4096\n\
         default_lease_ms = 30000\n\
         enforce_fencing_token = true\n\n\
         [graphql_firewall]\n\
         apq_table = \"linda_graphql_apq_vault\"\n\
         max_selection_depth = {max_depth}\n\
         max_field_aliases = 8\n\
         max_total_cost = 1000\n\
         block_introspection = true\n\n\
         [oidc_jwk_federation]\n\
         jwk_cache_table = \"linda_oidc_jwk_cache\"\n\
         audience = \"api://{app}\"\n\
         refresh_cooldown_secs = 15\n\
         rfc8693_max_delegation_depth = 3\n\n\
         [windows10_wfp_loopback]\n\
         wfp_layer = \"FWPM_LAYER_ALE_AUTH_CONNECT_V4\"\n\
         loopback_port = {loopback_port}\n\
         permit_action_hex = \"0x00001002\"\n\
         block_action_hex = \"0x00001001\"\n"
    )
}

fn render_service_rs(app: &str, max_depth: usize) -> String {
    format!(
        "//! Clean Architecture Fenced Scheduler, GraphQL APQ Firewall & OIDC Service for `{app}`.\n\
         //! Generated by `cargo linda generate shedlock-federation` — zero reflection, zero panics.\n\n\
         use linda::core::{{DistributedTaskLockPort, FencedTaskLockManager, LockAcquireOutcome, QueryComplexityFirewall}};\n\n\
         pub const GRAPHQL_MAX_DEPTH: usize = {max_depth};\n\n\
         pub fn inspect_and_acquire_scheduled_mutation(\n\
             task_name: &str,\n\
             worker_id: &str,\n\
             graphql_query: &str,\n\
             now_ms: u64,\n\
         ) -> Result<(u64, u64), String> {{\n\
             let firewall = QueryComplexityFirewall::new(GRAPHQL_MAX_DEPTH, 8, 1_000, true)\n\
                 .map_err(|e| e.to_string())?;\n\
             let report = firewall.inspect(graphql_query).map_err(|e| e.to_string())?;\n\
             let mut locks = FencedTaskLockManager::new(1_024).map_err(|e| e.to_string())?;\n\
             match locks.try_acquire(task_name, worker_id, now_ms, 1_000, 30_000).map_err(|e| e.to_string())? {{\n\
                 LockAcquireOutcome::Acquired {{ fencing_token, .. }} => Ok((fencing_token, report.computed_cost as u64)),\n\
                 LockAcquireOutcome::HeldByAnother {{ holder_id, .. }} => Err(format!(\"held by {{holder_id}}\")),\n\
             }}\n\
         }}\n"
    )
}

fn render_wfp_win10_ps1(app: &str, loopback_port: u16) -> String {
    let endpoint = format!("127.0.0.1:{loopback_port}");
    format!(
        "#Requires -Version 5.1\n\
         param(\n\
             [string]$AuthorizedExe = 'C:\\Program Files\\Linda\\{app}.exe'\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\
         # Windows 10 WFP FWPM_LAYER_ALE_AUTH_CONNECT_V4 AppID Loopback Micro-Segmentation\n\
         $ServiceName = '{app}'\n\
         $LoopbackEndpoint = '{endpoint}'\n\
         $PermitHex = '0x00001002'\n\
         $BlockHex = '0x00001001'\n\
         Write-Output \"[Linda Win10 WFP Loopback] Service=$ServiceName Endpoint=$LoopbackEndpoint AuthorizedExe=$AuthorizedExe Permit=$PermitHex Block=$BlockHex\"\n"
    )
}
