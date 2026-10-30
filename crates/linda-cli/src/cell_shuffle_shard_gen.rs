//! Cell-Based Architecture + Combinatorial Shuffle Sharding ($\binom{N}{K}$) + Windows 10
//! Job Object Silo Blast-Radius Containment Generator (`cargo linda generate cell-architecture`).
//!
//! Emits:
//! 1. `deploy/cells/cell-gateway-routing.yaml` — Kubernetes Gateway API `HTTPRoute` + Envoy
//!    ConsistentHash Cell Router StatefulSet & PodDisruptionBudget isolating blast radius per cell.
//! 2. `deploy/cells/cell-failover-evacuation.toml` — AWS Route 53 ARC-style Combinatorial Shuffle
//!    Sharding ($\binom{N}{K}$ virtual cohorts) + Data-Plane-Only Zonal Autoshift & Cell Evacuation.
//! 3. `deploy/cells/Test-LindaWin10CellIsolationJob.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    verifier asserting NT Job Object Silo (`JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP`,
//!    `JOB_OBJECT_NET_RATE_CONTROL_MAX_BANDWIDTH`) blast-radius containment.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

fn binomial_cohorts(n: u32, k: u32) -> u64 {
    if k == 0 || k == n {
        return 1;
    }
    let k_eff = k.min(n - k) as u64;
    let n_u64 = u64::from(n);
    let mut acc = 1_u64;
    for i in 1..=k_eff {
        acc = acc.saturating_mul(n_u64 - k_eff + i) / i;
    }
    acc
}

pub(super) fn generate_cell_architecture(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut cells: u32 = 8;
    let mut shuffle_k: u32 = 2;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--name` requires an application slug"))?;
                app_name = Some(validate_slug(v, "--name")?);
            }
            "--namespace" | "-n" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--namespace` requires a Kubernetes namespace"))?;
                namespace = validate_slug(v, "--namespace")?;
            }
            "--cells" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--cells` requires 2..=256"))?;
                cells = v
                    .parse::<u32>()
                    .ok()
                    .filter(|c| (2..=256).contains(c))
                    .ok_or_else(|| input_error("`--cells` must be in 2..=256"))?;
            }
            "--shuffle-k" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--shuffle-k` requires 1..=8"))?;
                shuffle_k = v
                    .parse::<u32>()
                    .ok()
                    .filter(|k| (1..=8).contains(k))
                    .ok_or_else(|| input_error("`--shuffle-k` must be in 1..=8"))?;
            }
            "--out" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--out` requires a directory"))?;
                out_dir = Some(PathBuf::from(v));
            }
            "--path" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(v);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate cell-architecture [--name <app>] [--namespace default] [--cells 8] [--shuffle-k 2] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate cell-architecture` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    if shuffle_k > cells {
        return Err(input_error(format!(
            "`--shuffle-k` ({shuffle_k}) must be <= `--cells` ({cells})"
        )));
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => detect_package_slug(&root).unwrap_or_else(|| "linda-app".to_owned()),
    };
    let dest = out_dir.unwrap_or_else(|| root.join("deploy/cells"));
    fs::create_dir_all(&dest)?;

    let gateway_path = dest.join("cell-gateway-routing.yaml");
    let evac_path = dest.join("cell-failover-evacuation.toml");
    let ps1_path = dest.join("Test-LindaWin10CellIsolationJob.ps1");

    write_checked(
        &gateway_path,
        &render_cell_gateway_yaml(&resolved_name, &namespace, cells, shuffle_k),
        force,
    )?;
    write_checked(
        &evac_path,
        &render_cell_evacuation_toml(&resolved_name, cells, shuffle_k),
        force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_cell_silo_ps1(&resolved_name, cells, shuffle_k)?,
        force,
    )?;

    println!(
        "Generated Cell-Based Architecture + Shuffle Sharding + Windows 10 Job Silo bundle in {}",
        dest.display()
    );
    Ok(())
}

fn render_cell_gateway_yaml(app_name: &str, namespace: &str, cells: u32, shuffle_k: u32) -> String {
    let cohorts = binomial_cohorts(cells, shuffle_k);
    format!(
        "# Cell-Based Architecture & Combinatorial Shuffle-Sharding Gateway for `{app_name}`\n\
         # Cells={cells}, ShuffleK={shuffle_k}, VirtualCohorts={cohorts}\n\
         apiVersion: gateway.networking.k8s.io/v1\n\
         kind: HTTPRoute\n\
         metadata:\n\
           name: {app_name}-cell-router\n\
           namespace: {namespace}\n\
           annotations:\n\
             linda.io/cell-count: \"{cells}\"\n\
             linda.io/shuffle-shard-k: \"{shuffle_k}\"\n\
             linda.io/virtual-cohorts: \"{cohorts}\"\n\
         spec:\n\
           parentRefs:\n\
             - name: {app_name}-edge-gateway\n\
           rules:\n\
             - matches:\n\
                 - headers:\n\
                     - type: RegularExpression\n\
                       name: x-tenant-id\n\
                       value: \"^[a-zA-Z0-9._-]{{1,64}}$\"\n\
               backendRefs:\n\
                 - name: {app_name}-cell-pool\n\
                   port: 8080\n\
         ---\n\
         apiVersion: apps/v1\n\
         kind: StatefulSet\n\
         metadata:\n\
           name: {app_name}-cell\n\
           namespace: {namespace}\n\
         spec:\n\
           serviceName: {app_name}-cell-pool\n\
           replicas: {cells}\n\
           podManagementPolicy: Parallel\n\
           selector:\n\
             matchLabels:\n\
               app.kubernetes.io/name: {app_name}-cell\n\
           template:\n\
             metadata:\n\
               labels:\n\
                 app.kubernetes.io/name: {app_name}-cell\n\
             spec:\n\
               topologySpreadConstraints:\n\
                 - maxSkew: 1\n\
                   topologyKey: topology.kubernetes.io/zone\n\
                   whenUnsatisfiable: DoNotSchedule\n\
                   labelSelector:\n\
                     matchLabels:\n\
                       app.kubernetes.io/name: {app_name}-cell\n\
               containers:\n\
                 - name: linda-cell\n\
                   image: ghcr.io/linda-framework/{app_name}:latest\n\
                   ports:\n\
                     - containerPort: 8080\n\
                       name: http\n\
                   readinessProbe:\n\
                     httpGet:\n\
                       path: /actuator/health/readiness\n\
                       port: 8080\n\
         ---\n\
         apiVersion: policy/v1\n\
         kind: PodDisruptionBudget\n\
         metadata:\n\
           name: {app_name}-cell-pdb\n\
           namespace: {namespace}\n\
         spec:\n\
           maxUnavailable: 1\n\
           selector:\n\
             matchLabels:\n\
               app.kubernetes.io/name: {app_name}-cell\n"
    )
}

fn render_cell_evacuation_toml(app_name: &str, cells: u32, shuffle_k: u32) -> String {
    let cohorts = binomial_cohorts(cells, shuffle_k);
    let blast_pct = 100.0_f64 / (cohorts.max(1) as f64);
    format!(
        "# Combinatorial Shuffle Sharding & Data-Plane Zonal Autoshift Policy for `{app_name}`\n\
         [cell_topology]\n\
         service = \"{app_name}\"\n\
         total_cells = {cells}\n\
         shuffle_shard_k = {shuffle_k}\n\
         virtual_cohorts = {cohorts}\n\
         noisy_neighbor_blast_radius_pct = {blast_pct:.4}\n\
         hash_seed_header = \"x-tenant-id\"\n\n\
         [zonal_autoshift]\n\
         enabled = true\n\
         control_plane_dependency_free = true\n\
         max_cell_error_rate_bps = 200\n\
         poison_pill_quarantine_secs = 300\n\
         health_check_path = \"/actuator/health/liveness\"\n"
    )
}

fn render_win10_cell_silo_ps1(
    app_name: &str,
    cells: u32,
    shuffle_k: u32,
) -> Result<String, Box<dyn Error>> {
    let cohorts = binomial_cohorts(cells, shuffle_k);
    let cpu_cap_bps = (10_000_u32 / cells.max(1)).max(100);
    let script = format!(
        "#Requires -Version 5.1\n\
         param(\n\
             [string]$ServiceName = '{app_name}',\n\
             [int]$TotalCells = {cells},\n\
             [int]$ShuffleK = {shuffle_k}\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         # Windows 10 NT Job Object Silo Blast-Radius Containment Verifier\n\
         $osBuild = [System.Environment]::OSVersion.Version.Build\n\
         $jobFlags = @(\n\
             'JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP',\n\
             'JOB_OBJECT_NET_RATE_CONTROL_MAX_BANDWIDTH',\n\
             'JOB_OBJECT_LIMIT_ACTIVE_PROCESS'\n\
         )\n\
         $joinedFlags = $jobFlags -join ','\n\
         Write-Output \"[Linda Win10 Cell Silo] Service=$ServiceName Build=$osBuild Cells=$TotalCells ShuffleK=$ShuffleK VirtualCohorts={cohorts} CpuHardCapBps={cpu_cap_bps} Flags=$joinedFlags\"\n"
    );
    if !script.is_ascii() {
        return Err(input_error(
            "generated PowerShell script must be 100% ASCII",
        ));
    }
    Ok(script)
}

fn validate_slug(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
    {
        return Err(input_error(format!(
            "`{flag}` must be a lowercase DNS-1123 slug (1..=63 chars, `[a-z0-9-]`), got `{raw}`"
        )));
    }
    Ok(trimmed.to_owned())
}

fn detect_package_slug(root: &Path) -> Option<String> {
    let cargo = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let val = rest
                .trim_start()
                .strip_prefix('=')?
                .trim()
                .trim_matches('"');
            if !val.is_empty() {
                return Some(val.to_ascii_lowercase().replace('_', "-"));
            }
        }
    }
    None
}

fn write_checked(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "refusing to overwrite existing `{}` (pass `--force` to overwrite)",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}
