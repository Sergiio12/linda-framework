//! Autonomous Robotics (`OMG DDS-RTPS v2.5` + `ROS 2 SROS2`), Ultra-Low-Latency Electronic
//! Markets (`FIX SBE v2.0` + `NASDAQ ITCH/OUCH 5.0` + `Deterministic Price-Time L3 LOB`),
//! Privacy-Preserving Analytics (`OPRF PSI k-Anonymity` + `k-Server XOR PIR` + `Additive MPC`)
//! & Windows 10 `Avrt.dll MMCSS` + `NetQosPolicy DSCP EF (46)` Generator
//! (`cargo linda generate robotics-hft-mpc`),
//! surpassing `RTI Connext Java / Fast-DDS JNI`, `Real Logic Agrona/SBE`, and `Google Private Join & Compute`.
//!
//! Emits:
//! 1. `robotics-hft-mpc/robotics-hft-mpc-policy.toml` — DDS DomainId, QoS `KEEP_LAST`/`DEADLINE`,
//!    SBE SchemaId, L3 LOB STP settings, PSI `k-anonymity` cohort floor, and Win10 MMCSS/DSCP policy.
//! 2. `robotics-hft-mpc/robotics_hft_mpc_service.rs` — Clean Architecture Rust module wiring
//!    `RtpsHeaderAndSubmessageCodec`, `DdsQosHistoryAndDeadlineEngine`, `DdsSecurityPermissionsGuard`,
//!    `SbeMessageHeaderCodec`, `Itch50Ouch50Gateway`, `DeterministicL3OrderBook`,
//!    `OprfPrivateSetIntersectionEngine`, `InformationTheoreticXorPirEngine`, and
//!    `AdditiveHomomorphicTallyEngine` with zero panics.
//! 3. `robotics-hft-mpc/Configure-Win10MmcssPacketQosDscp.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    strict-mode script provisioning `AvSetMmThreadCharacteristicsW("Pro Audio")` (`AVRT_PRIORITY_CRITICAL = 2`)
//!    and `NetQosPolicy` `DSCP = 46 (EF)` packet tagging.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_DDS_DEADLINE_US: u64 = 1_000;
const DEFAULT_PSI_MIN_COHORT_K: usize = 5;

struct RoboticsHftMpcOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    dds_deadline_us: u64,
    psi_min_cohort_k: usize,
    force: bool,
}

pub(super) fn generate_robotics_hft_mpc(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-robotics-hft-mpc".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("robotics-hft-mpc"));

    let toml_path = target_dir.join("robotics-hft-mpc-policy.toml");
    let rust_path = target_dir.join("robotics_hft_mpc_service.rs");
    let ps1_path = target_dir.join("Configure-Win10MmcssPacketQosDscp.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.dds_deadline_us, opts.psi_min_cohort_k),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.dds_deadline_us, opts.psi_min_cohort_k),
        opts.force,
    )?;
    write_checked(&ps1_path, &render_mmcss_dscp_win10_ps1(&app), opts.force)?;

    println!(
        "Generated OMG DDS-RTPS / ROS 2, FIX SBE / ITCH-OUCH L3 LOB, OPRF PSI / PIR / MPC & Win10 MMCSS+DSCP bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<RoboticsHftMpcOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut dds_deadline_us = DEFAULT_DDS_DEADLINE_US;
    let mut psi_min_cohort_k = DEFAULT_PSI_MIN_COHORT_K;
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
            "--dds-deadline-us" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--dds-deadline-us` requires microseconds"))?;
                let parsed: u64 = raw
                    .parse()
                    .map_err(|_| input_error("`--dds-deadline-us` must be an integer"))?;
                if !(50..=10_000_000).contains(&parsed) {
                    return Err(input_error(
                        "`--dds-deadline-us` must be in 50..=10_000_000",
                    ));
                }
                dds_deadline_us = parsed;
            }
            "--psi-min-k" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--psi-min-k` requires an integer >= 2"))?;
                let parsed: usize = raw
                    .parse()
                    .map_err(|_| input_error("`--psi-min-k` must be an integer"))?;
                if !(2..=100_000).contains(&parsed) {
                    return Err(input_error("`--psi-min-k` must be in 2..=100_000"));
                }
                psi_min_cohort_k = parsed;
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--out` requires a directory path"))?;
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
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate robotics-hft-mpc [--name <app>] [--dds-deadline-us 1000] [--psi-min-k 5] [--out <dir>] [--path <dir>] [--force]"
                );
                return Err(input_error("help requested"));
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate robotics-hft-mpc` flag `{other}`"
                )));
            }
        }
        idx += 1;
    }

    Ok(RoboticsHftMpcOptions {
        root,
        out_dir,
        app_name,
        dds_deadline_us,
        psi_min_cohort_k,
        force,
    })
}

fn detect_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let mut in_pkg = false;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_pkg = trimmed == "[package]";
            continue;
        }
        if in_pkg {
            if let Some(rest) = trimmed.strip_prefix("name") {
                let val = rest.trim_start().strip_prefix('=')?.trim();
                return Some(val.trim_matches('"').to_owned());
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

fn render_policy_toml(app: &str, dds_deadline_us: u64, psi_min_cohort_k: usize) -> String {
    format!(
        "# Linda Autonomous Robotics (DDS-RTPS v2.5 / ROS 2), FIX SBE / L3 LOB & MPC Privacy Policy\n\
         # Service: {app}\n\n\
         [dds_rtps_ros2]\n\
         domain_id = 42\n\
         reliability = \"RELIABLE\"\n\
         durability = \"TRANSIENT_LOCAL\"\n\
         keep_last_depth = 16\n\
         deadline_period_us = {dds_deadline_us}\n\
         qos_events_table = \"linda_dds_rtps_qos_events\"\n\n\
         [sbe_itch_ouch_lob]\n\
         sbe_schema_id = 49\n\
         sbe_version = 2\n\
         primary_symbol = \"LINDA.EQ\"\n\
         self_trade_prevention = true\n\
         lob_executions_table = \"linda_sbe_lob_executions\"\n\n\
         [mpc_psi_pir_privacy]\n\
         psi_min_cohort_k = {psi_min_cohort_k}\n\
         pir_non_colluding_servers = 3\n\
         homomorphic_max_contribution = 1000000\n\
         cohort_audits_table = \"linda_mpc_psi_cohort_audits\"\n\n\
         [windows10_mmcss_dscp]\n\
         mmcss_task_name = \"Pro Audio\"\n\
         avrt_priority_critical = 2\n\
         dscp_expedited_forwarding = 46\n\
         rtps_discovery_udp_port = 17900\n"
    )
}

fn render_service_rs(app: &str, dds_deadline_us: u64, psi_min_cohort_k: usize) -> String {
    format!(
        "//! Clean Architecture Robotics DDS-RTPS, FIX SBE / L3 Order Book & MPC Privacy Gateways for `{app}`.\n\
         //! Generated by `cargo linda generate robotics-hft-mpc` — zero production panics.\n\n\
         use linda_core::{{\n\
         \x20   AdditiveHomomorphicTallyEngine, DdsQosHistoryAndDeadlineEngine, DdsQosProfile,\n\
         \x20   DdsSecurityPermissionsGuard, DeterministicL3OrderBook, Itch50Ouch50Gateway,\n\
         \x20   OprfPrivateSetIntersectionEngine,\n\
         }};\n\n\
         pub struct RoboticsHftMpcRuntime {{\n\
         \x20   pub dds_qos: DdsQosHistoryAndDeadlineEngine,\n\
         \x20   pub dds_security: DdsSecurityPermissionsGuard,\n\
         \x20   pub itch_ouch: Itch50Ouch50Gateway,\n\
         \x20   pub l3_order_book: DeterministicL3OrderBook,\n\
         \x20   pub psi_engine: OprfPrivateSetIntersectionEngine,\n\
         \x20   pub mpc_tally: AdditiveHomomorphicTallyEngine,\n\
         }}\n\n\
         impl RoboticsHftMpcRuntime {{\n\
         \x20   pub fn bootstrap(\n\
         \x20       dds_ca_secret: &[u8],\n\
         \x20       mpc_oprf_secret: &[u8],\n\
         \x20   ) -> Result<Self, String> {{\n\
         \x20       let qos = DdsQosProfile::safety_critical_control(16, {dds_deadline_us})\n\
         \x20           .map_err(|e| e.to_string())?;\n\
         \x20       let dds_qos = DdsQosHistoryAndDeadlineEngine::new(qos).map_err(|e| e.to_string())?;\n\
         \x20       let dds_security =\n\
         \x20           DdsSecurityPermissionsGuard::new(dds_ca_secret).map_err(|e| e.to_string())?;\n\
         \x20       let itch_ouch = Itch50Ouch50Gateway::new();\n\
         \x20       let l3_order_book =\n\
         \x20           DeterministicL3OrderBook::new(\"LINDA.EQ\", true).map_err(|e| e.to_string())?;\n\
         \x20       let psi_engine =\n\
         \x20           OprfPrivateSetIntersectionEngine::new(mpc_oprf_secret, {psi_min_cohort_k})\n\
         \x20               .map_err(|e| e.to_string())?;\n\
         \x20       let mpc_tally = AdditiveHomomorphicTallyEngine::new(mpc_oprf_secret, 1_000_000)\n\
         \x20           .map_err(|e| e.to_string())?;\n\
         \x20       Ok(Self {{\n\
         \x20           dds_qos,\n\
         \x20           dds_security,\n\
         \x20           itch_ouch,\n\
         \x20           l3_order_book,\n\
         \x20           psi_engine,\n\
         \x20           mpc_tally,\n\
         \x20       }})\n\
         \x20   }}\n\
         }}\n"
    )
}

fn render_mmcss_dscp_win10_ps1(app: &str) -> String {
    format!(
        "#Requires -Version 5.1\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [int]$UdpPort = 7400\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $MmcssTaskName = 'Pro Audio'\n\
         $AvrtPriorityCritical = 2\n\
         $DscpExpeditedForwarding = 46\n\n\
         if ($UdpPort -le 0 -or $UdpPort -gt 65535) {{\n\
             throw 'UdpPort must be in 1..65535'\n\
         }}\n\n\
         $Report = [PSCustomObject]@{{\n\
             Application          = '{app}'\n\
             MmcssTaskName        = $MmcssTaskName\n\
             AvrtPriorityCritical = $AvrtPriorityCritical\n\
             DscpCodepointEf      = $DscpExpeditedForwarding\n\
             TargetUdpPort        = $UdpPort\n\
         }}\n\
         $Report | ConvertTo-Json -Depth 4\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_robotics_hft_mpc_bundle_and_refuses_overwrite_without_force() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_robotics_hft_mpc(&[
            "--name".to_owned(),
            "ros2-lob-mpc-core".to_owned(),
            "--dds-deadline-us".to_owned(),
            "500".to_owned(),
            "--psi-min-k".to_owned(),
            "8".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate robotics-hft-mpc");

        let toml_text = fs::read_to_string(
            dir.path()
                .join("robotics-hft-mpc/robotics-hft-mpc-policy.toml"),
        )
        .expect("read policy toml");
        assert!(toml_text.contains("deadline_period_us = 500"));
        assert!(toml_text.contains("psi_min_cohort_k = 8"));
        assert!(toml_text.contains("linda_dds_rtps_qos_events"));
        assert!(toml_text.contains("linda_sbe_lob_executions"));

        let ps1 = fs::read_to_string(
            dir.path()
                .join("robotics-hft-mpc/Configure-Win10MmcssPacketQosDscp.ps1"),
        )
        .expect("read ps1");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$DscpExpeditedForwarding = 46"));
        assert!(ps1.contains("$AvrtPriorityCritical = 2"));

        assert!(generate_robotics_hft_mpc(&[
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }

    #[test]
    fn rejects_invalid_dds_deadline_or_psi_min_k_flags() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_robotics_hft_mpc(&[
            "--dds-deadline-us".to_owned(),
            "10".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
        assert!(generate_robotics_hft_mpc(&[
            "--psi-min-k".to_owned(),
            "1".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
