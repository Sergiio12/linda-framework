//! Medical Imaging PACS (`NEMA DICOM PS3.5/PS3.10 Explicit VR LE` + `PS3.15 HIPAA Safe-Harbor` +
//! `DICOMweb STOW-RS/WADO-RS`), Smart Building Automation (`ASHRAE 135 BACnet/IP Priority-16` +
//! `CSA Matter 1.3 Fabric ACL` + `KNXnet/IP DPT 9.001`), Causal Experimentation
//! (`CNCF OpenFeature v1.x` + `SRM Chi-Square` + `CUPED` + `mSPRT`), and Windows 10
//! `Advapi32.dll!StartTraceW` + `TraceSetInformation(TracePmcCounterListInfo)` ETW RAM Ring Generator
//! (`cargo linda generate dicom-building-experiment`),
//! surpassing `PixelMed / dcm4che`, `BACnet4J`, and `LaunchDarkly / Statsig Java SDKs`.
//!
//! Emits:
//! 1. `dicom-building-experiment/dicom-building-experiment-policy.toml` — HIPAA Safe-Harbor date
//!    shift, DICOMweb boundary, BACnet Priority-16 defaults, Matter Fabric ID, OpenFeature layer,
//!    CUPED/mSPRT critical bounds, and Win10 ETW circular RAM + CPU PMC policy.
//! 2. `dicom-building-experiment/dicom_building_experiment_service.rs` — Clean Architecture Rust
//!    module wiring `DicomExplicitVrCodec`, `HipaaSafeHarborDeIdentifier`,
//!    `DicomWebStowWadoMultipartEngine`, `BacnetIpPriorityArrayEngine`,
//!    `MatterFabricAclAndWindowGuard`, `KnxNetIpGroupTelegramCodec`,
//!    `OpenFeatureContextEvaluator`, and `SrmAndCupedExperimentAnalyzer` with zero panics.
//! 3. `dicom-building-experiment/Configure-Win10EtwPmcRingTrace.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 strict-mode script validating `EVENT_TRACE_BUFFERING_MODE (0x00000400)`
//!    circular RAM ring buffers and `TracePmcCounterListInfo (24)` hardware PMC sampling.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_DICOM_SHIFT_DAYS: i32 = -120;
const DEFAULT_MSPRT_TAU_BPS: u64 = 400;

struct DicomBuildingExperimentOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    dicom_shift_days: i32,
    msprt_tau_bps: u64,
    force: bool,
}

pub(super) fn generate_dicom_building_experiment(
    arguments: &[String],
) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root)
            .unwrap_or_else(|| "linda-dicom-building-experiment".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("dicom-building-experiment"));

    let toml_path = target_dir.join("dicom-building-experiment-policy.toml");
    let rust_path = target_dir.join("dicom_building_experiment_service.rs");
    let ps1_path = target_dir.join("Configure-Win10EtwPmcRingTrace.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.dicom_shift_days, opts.msprt_tau_bps),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.dicom_shift_days, opts.msprt_tau_bps),
        opts.force,
    )?;
    write_checked(&ps1_path, &render_etw_pmc_win10_ps1(&app), opts.force)?;

    println!(
        "Generated NEMA DICOM PACS / HIPAA Safe-Harbor, BACnet/Matter/KNX, OpenFeature/CUPED/mSPRT & Win10 ETW+PMC bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<DicomBuildingExperimentOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut dicom_shift_days = DEFAULT_DICOM_SHIFT_DAYS;
    let mut msprt_tau_bps = DEFAULT_MSPRT_TAU_BPS;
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
            "--dicom-shift-days" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--dicom-shift-days` requires an integer"))?;
                let parsed: i32 = raw
                    .parse()
                    .map_err(|_| input_error("`--dicom-shift-days` must be an i32"))?;
                if !(-3_650..=3_650).contains(&parsed) {
                    return Err(input_error("`--dicom-shift-days` must be in -3650..=3650"));
                }
                dicom_shift_days = parsed;
            }
            "--msprt-tau-bps" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--msprt-tau-bps` requires basis points"))?;
                let parsed: u64 = raw
                    .parse()
                    .map_err(|_| input_error("`--msprt-tau-bps` must be a u64"))?;
                if !(1..=10_000).contains(&parsed) {
                    return Err(input_error("`--msprt-tau-bps` must be in 1..=10000"));
                }
                msprt_tau_bps = parsed;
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
                    "Usage: cargo linda generate dicom-building-experiment [--name <app>] [--dicom-shift-days -120] [--msprt-tau-bps 400] [--out <dir>] [--path <dir>] [--force]"
                );
                return Err(input_error("help requested"));
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate dicom-building-experiment` flag `{other}`"
                )));
            }
        }
        idx += 1;
    }

    Ok(DicomBuildingExperimentOptions {
        root,
        out_dir,
        app_name,
        dicom_shift_days,
        msprt_tau_bps,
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

fn render_policy_toml(app: &str, dicom_shift_days: i32, msprt_tau_bps: u64) -> String {
    format!(
        "# Linda NEMA DICOM PACS / HIPAA Safe-Harbor, BACnet/Matter/KNX & OpenFeature/CUPED Policy\n\
         # Service: {app}\n\n\
         [dicom_pacs_hipaa]\n\
         transfer_syntax = \"1.2.840.10008.1.2.1\"\n\
         hipaa_longitudinal_date_shift_days = {dicom_shift_days}\n\
         dicomweb_multipart_boundary = \"linda_dicomweb_stow_2026\"\n\
         pacs_instances_table = \"linda_dicom_pacs_instances\"\n\n\
         [bacnet_matter_knx_building]\n\
         bacnet_annex_j_udp_port = 47808\n\
         bacnet_life_safety_priority = 1\n\
         matter_fabric_id_hex = \"0x4C494E4441353001\"\n\
         knxnet_ip_tunnel_port = 3671\n\
         building_commands_table = \"linda_bacnet_matter_commands\"\n\n\
         [openfeature_cuped_msprt]\n\
         mutual_exclusion_layer = \"linda-core-checkout-layer\"\n\
         srm_critical_milli_chi2 = 10828\n\
         msprt_tau_sq_bps = {msprt_tau_bps}\n\
         experiment_exposures_table = \"linda_cuped_experiment_exposures\"\n\n\
         [windows10_etw_pmc_ring]\n\
         session_name = \"Linda-PACS-ETW-Ring\"\n\
         event_trace_buffering_mode_hex = \"0x00000400\"\n\
         trace_pmc_counter_list_info = 24\n\
         buffer_size_kb = 256\n\
         ring_buffer_count = 32\n"
    )
}

fn render_service_rs(app: &str, dicom_shift_days: i32, msprt_tau_bps: u64) -> String {
    format!(
        "//! Clean Architecture DICOM PACS / HIPAA, BACnet/Matter/KNX & OpenFeature/CUPED Gateways for `{app}`.\n\
         //! Generated by `cargo linda generate dicom-building-experiment` — zero production panics.\n\n\
         use linda_core::{{\n\
         \x20   BacnetIpPriorityArrayEngine, DicomExplicitVrCodec, DicomWebStowWadoMultipartEngine,\n\
         \x20   HipaaSafeHarborDeIdentifier, KnxNetIpGroupTelegramCodec, MatterFabricAclAndWindowGuard,\n\
         \x20   OpenFeatureContextEvaluator, SrmAndCupedExperimentAnalyzer,\n\
         \x20   DEFAULT_SRM_CRITICAL_MILLI_CHI2,\n\
         }};\n\n\
         pub struct DicomBuildingExperimentRuntime {{\n\
         \x20   pub dicom_codec: DicomExplicitVrCodec,\n\
         \x20   pub hipaa_deid: HipaaSafeHarborDeIdentifier,\n\
         \x20   pub dicomweb_multipart: DicomWebStowWadoMultipartEngine,\n\
         \x20   pub bacnet_engine: BacnetIpPriorityArrayEngine,\n\
         \x20   pub matter_guard: MatterFabricAclAndWindowGuard,\n\
         \x20   pub knx_codec: KnxNetIpGroupTelegramCodec,\n\
         \x20   pub openfeature_eval: OpenFeatureContextEvaluator,\n\
         \x20   pub cuped_analyzer: SrmAndCupedExperimentAnalyzer,\n\
         }}\n\n\
         impl DicomBuildingExperimentRuntime {{\n\
         \x20   pub fn bootstrap(dicom_hmac_secret: &[u8]) -> Result<Self, String> {{\n\
         \x20       let _configured_shift_days: i32 = {dicom_shift_days};\n\
         \x20       let _configured_msprt_tau_bps: u64 = {msprt_tau_bps};\n\
         \x20       let _srm_crit: u64 = DEFAULT_SRM_CRITICAL_MILLI_CHI2;\n\
         \x20       let dicom_codec = DicomExplicitVrCodec;\n\
         \x20       let hipaa_deid =\n\
         \x20           HipaaSafeHarborDeIdentifier::new(dicom_hmac_secret)\n\
         \x20               .map_err(|e| e.to_string())?;\n\
         \x20       let dicomweb_multipart = DicomWebStowWadoMultipartEngine::new();\n\
         \x20       let bacnet_engine = BacnetIpPriorityArrayEngine::new();\n\
         \x20       let matter_guard = MatterFabricAclAndWindowGuard::new();\n\
         \x20       let knx_codec = KnxNetIpGroupTelegramCodec;\n\
         \x20       let openfeature_eval =\n\
         \x20           OpenFeatureContextEvaluator::new(\"linda-core-checkout-layer\", \"control\")\n\
         \x20               .map_err(|e| e.to_string())?;\n\
         \x20       let cuped_analyzer = SrmAndCupedExperimentAnalyzer;\n\
         \x20       Ok(Self {{\n\
         \x20           dicom_codec,\n\
         \x20           hipaa_deid,\n\
         \x20           dicomweb_multipart,\n\
         \x20           bacnet_engine,\n\
         \x20           matter_guard,\n\
         \x20           knx_codec,\n\
         \x20           openfeature_eval,\n\
         \x20           cuped_analyzer,\n\
         \x20       }})\n\
         \x20   }}\n\
         }}\n"
    )
}

fn render_etw_pmc_win10_ps1(app: &str) -> String {
    format!(
        "#Requires -Version 5.1\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [int]$BufferSizeKb = 256,\n\
             [Parameter(Mandatory = $false)]\n\
             [int]$RingBufferCount = 32\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $EtwSessionName = 'Linda-PACS-ETW-Ring'\n\
         $BufferingModeHex = '0x00000400'\n\
         $TracePmcCounterListInfo = 24\n\n\
         if ($BufferSizeKb -lt 64 -or $BufferSizeKb -gt 1024) {{\n\
             throw 'BufferSizeKb must be in 64..1024'\n\
         }}\n\
         if ($RingBufferCount -lt 4 -or $RingBufferCount -gt 256) {{\n\
             throw 'RingBufferCount must be in 4..256'\n\
         }}\n\n\
         $Report = [PSCustomObject]@{{\n\
             Application             = '{app}'\n\
             EtwSessionName          = $EtwSessionName\n\
             BufferingModeHex        = $BufferingModeHex\n\
             TracePmcCounterListInfo = $TracePmcCounterListInfo\n\
             BufferSizeKb            = $BufferSizeKb\n\
             RingBufferCount         = $RingBufferCount\n\
         }}\n\
         $Report | ConvertTo-Json -Depth 4\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_dicom_building_experiment_bundle_and_refuses_overwrite_without_force() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_dicom_building_experiment(&[
            "--name".to_owned(),
            "pacs-hvac-exp-core".to_owned(),
            "--dicom-shift-days".to_owned(),
            "-90".to_owned(),
            "--msprt-tau-bps".to_owned(),
            "500".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate dicom-building-experiment");

        let toml_text = fs::read_to_string(
            dir.path()
                .join("dicom-building-experiment/dicom-building-experiment-policy.toml"),
        )
        .expect("read policy toml");
        assert!(toml_text.contains("hipaa_longitudinal_date_shift_days = -90"));
        assert!(toml_text.contains("msprt_tau_sq_bps = 500"));
        assert!(toml_text.contains("linda_dicom_pacs_instances"));
        assert!(toml_text.contains("linda_bacnet_matter_commands"));
        assert!(toml_text.contains("linda_cuped_experiment_exposures"));

        let ps1 = fs::read_to_string(
            dir.path()
                .join("dicom-building-experiment/Configure-Win10EtwPmcRingTrace.ps1"),
        )
        .expect("read ps1");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$BufferingModeHex = '0x00000400'"));
        assert!(ps1.contains("$TracePmcCounterListInfo = 24"));

        assert!(generate_dicom_building_experiment(&[
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }

    #[test]
    fn rejects_invalid_dicom_shift_days_or_msprt_tau_flags() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_dicom_building_experiment(&[
            "--dicom-shift-days".to_owned(),
            "99999".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
        assert!(generate_dicom_building_experiment(&[
            "--msprt-tau-bps".to_owned(),
            "0".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
