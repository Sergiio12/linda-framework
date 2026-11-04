//! Deterministic Chaos Fault-Injection Torture (`SplitMix64` schedules, quorum-replicated
//! `KV` cluster, `FNV-1a` anti-entropy self-healing) & Windows 10 Time-Travel Debugging
//! (`TTD`) chaos-replay Generator (`cargo linda generate resilience-torture`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_CHAOS_NODES: usize = 5;
const DEFAULT_CHAOS_OPERATIONS: usize = 2_048;
const DEFAULT_CHAOS_FAULT_RATE_PERMILLE: u32 = 150;

struct ResilienceTortureOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    nodes: usize,
    operations: usize,
    fault_rate_permille: u32,
    force: bool,
}

pub(super) fn generate_resilience_torture(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root).unwrap_or_else(|| "linda-resilience".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("resilience-torture"));

    write_checked(
        &target_dir.join("resilience-chaos-policy.toml"),
        &render_policy_toml(&app, opts.nodes, opts.operations, opts.fault_rate_permille),
        opts.force,
    )?;
    write_checked(
        &target_dir.join("resilience_chaos_harness.rs"),
        &render_harness_rs(&app, opts.nodes, opts.operations, opts.fault_rate_permille),
        opts.force,
    )?;
    write_checked(
        &target_dir.join("Configure-Win10TtdChaosReplay.ps1"),
        &render_win10_ttd_ps1(&app),
        opts.force,
    )?;

    println!(
        "Generated SplitMix64 Chaos Fault-Injection, XA 2PC Recovery & Win10 TTD chaos-replay bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<ResilienceTortureOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut nodes = DEFAULT_CHAOS_NODES;
    let mut operations = DEFAULT_CHAOS_OPERATIONS;
    let mut fault_rate_permille = DEFAULT_CHAOS_FAULT_RATE_PERMILLE;
    let mut force = false;

    let mut i = 0;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--path" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--path` requires a directory"));
                };
                root = PathBuf::from(val);
            }
            "--out" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--out` requires a directory"));
                };
                out_dir = Some(PathBuf::from(val));
            }
            "--name" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--name` requires a service slug"));
                };
                app_name = Some(val.clone());
            }
            "--nodes" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--nodes` requires count in 3..=9"));
                };
                nodes = val
                    .parse::<usize>()
                    .map_err(|_| input_error("`--nodes` must be an integer in 3..=9"))?;
                if !(3..=9).contains(&nodes) {
                    return Err(input_error("`--nodes` must be within 3..=9"));
                }
            }
            "--operations" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--operations` requires count in 64..=100000"));
                };
                operations = val
                    .parse::<usize>()
                    .map_err(|_| input_error("`--operations` must be an integer in 64..=100000"))?;
                if !(64..=100_000).contains(&operations) {
                    return Err(input_error("`--operations` must be within 64..=100000"));
                }
            }
            "--fault-rate" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--fault-rate` requires permille in 1..=900"));
                };
                fault_rate_permille = val.parse::<u32>().map_err(|_| {
                    input_error("`--fault-rate` must be an integer in 1..=900 (permille)")
                })?;
                if !(1..=900).contains(&fault_rate_permille) {
                    return Err(input_error(
                        "`--fault-rate` must be within 1..=900 (permille)",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate resilience-torture` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(ResilienceTortureOptions {
        root,
        out_dir,
        app_name,
        nodes,
        operations,
        fault_rate_permille,
        force,
    })
}

fn detect_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let unquoted = val.trim().trim_matches('"').trim_matches('\'');
                if !unquoted.is_empty() {
                    return Some(unquoted.to_owned());
                }
            }
        }
    }
    None
}

fn write_checked(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "refusing to overwrite existing `{}` (pass `--force`)",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn render_policy_toml(
    app: &str,
    nodes: usize,
    operations: usize,
    fault_rate_permille: u32,
) -> String {
    let write_quorum = (nodes / 2) + 1;
    let read_quorum = (nodes / 2) + 1;
    format!(
        r#"# Linda Chaos Fault-Injection, XA 2PC Recovery & Win10 TTD Replay Policy (`{app}`)

[linda.enterprise.resilience_chaos_torture]
enabled = true
seed = 20261103
node_count = {nodes}
write_quorum = {write_quorum}
read_quorum = {read_quorum}
operations = {operations}
fault_rate_permille = {fault_rate_permille}

[linda.enterprise.resilience_chaos_torture.sql_catalog]
chaos_campaign_runs_table = "linda_chaos_campaign_runs"
chaos_fault_events_table = "linda_chaos_fault_events"
xa_inflight_recovery_table = "linda_xa_inflight_recovery_decisions"

[linda.enterprise.resilience_chaos_torture.windows10_ttd]
image_file_name = "linda-chaos-harness.exe"
ttd_launch_flag = "-tt"
wer_dump_type = 2
max_trace_count = 8
"#
    )
}

#[allow(clippy::too_many_arguments)]
fn render_harness_rs(
    app: &str,
    nodes: usize,
    operations: usize,
    fault_rate_permille: u32,
) -> String {
    let write_quorum = (nodes / 2) + 1;
    let read_quorum = (nodes / 2) + 1;
    format!(
        r#"//! Generated Clean Architecture Chaos Fault-Injection Torture Harness (`{app}`).

use linda::core::{{
    UnifiedChaosResilienceCampaignRunner, UnifiedChaosResilienceReport,
    Windows10TimeTravelDebuggingChaosReplayPlan,
}};

pub struct GeneratedChaosResilienceSuite {{
    pub win10_ttd_replay: Windows10TimeTravelDebuggingChaosReplayPlan,
}}

impl GeneratedChaosResilienceSuite {{
    pub fn build_default() -> Result<Self, String> {{
        let win10_ttd_replay = Windows10TimeTravelDebuggingChaosReplayPlan::new(
            "linda-chaos-harness.exe",
            8,
            true,
            true,
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {{ win10_ttd_replay }})
    }}

    pub fn run_campaign(&self, seed: u64) -> Result<UnifiedChaosResilienceReport, String> {{
        UnifiedChaosResilienceCampaignRunner::execute_campaign(
            seed,
            4,
            {nodes},
            {write_quorum},
            {read_quorum},
            {operations},
            {fault_rate_permille},
        )
        .map_err(|e| e.to_string())
    }}
}}
"#
    )
}

fn render_win10_ttd_ps1(app: &str) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 Time-Travel Debugging chaos replay (`{app}`)
$ServiceSlug = '{app}'
$TargetExe = 'linda-chaos-harness.exe'
$TtdDebugger = 'windbgx.exe -tt -accepteula -o'
$WerDumpType = 2
$MaxTraceCount = 8
Write-Output "[Linda Win10 TTD Chaos Replay] Service=$ServiceSlug Exe=$TargetExe TTD=$TtdDebugger DumpType=$WerDumpType Traces=$MaxTraceCount"
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_resilience_torture_bundle_and_validates_ascii_win10_ttd_ps1() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("chaos-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"resilience-torture-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_resilience_torture(&[
            "--nodes".to_owned(),
            "7".to_owned(),
            "--operations".to_owned(),
            "1024".to_owned(),
            "--fault-rate".to_owned(),
            "250".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate resilience-torture");

        let toml_raw =
            fs::read_to_string(dest.join("resilience-torture/resilience-chaos-policy.toml"))
                .expect("toml");
        assert!(toml_raw.contains("node_count = 7"));
        assert!(toml_raw.contains("write_quorum = 4"));
        assert!(toml_raw.contains("fault_rate_permille = 250"));

        let harness =
            fs::read_to_string(dest.join("resilience-torture/resilience_chaos_harness.rs"))
                .expect("harness");
        assert!(harness.contains("UnifiedChaosResilienceCampaignRunner"));
        assert!(harness.contains("Windows10TimeTravelDebuggingChaosReplayPlan"));

        let ps1_raw =
            fs::read_to_string(dest.join("resilience-torture/Configure-Win10TtdChaosReplay.ps1"))
                .expect("ps1");
        assert!(ps1_raw.is_ascii() && ps1_raw.contains("windbgx.exe -tt -accepteula -o"));
    }

    #[test]
    fn rejects_invalid_chaos_budgets_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_resilience_torture(&[
            "--nodes".to_owned(),
            "2".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        assert!(generate_resilience_torture(&[
            "--operations".to_owned(),
            "8".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        assert!(generate_resilience_torture(&[
            "--fault-rate".to_owned(),
            "1000".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_resilience_torture(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_resilience_torture(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
        assert!(generate_resilience_torture(&[
            "--force".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_ok());
    }
}
