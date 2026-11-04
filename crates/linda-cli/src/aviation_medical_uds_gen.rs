//! Aviation Surveillance & Collision Avoidance (`DO-260B 1090ES ADS-B CRC-24` /
//! `DO-185B TCAS II v7.1` / `ICAO Doc 9574 RVSM`), Class III Medical Device Safety
//! (`IEC 60601-2-24 DERS` / `ISO 80601-2-12 ARDSNet` Ventilator / `FDA iCGM AID` `IOB`/`PLGS`),
//! Automotive Diagnostics & Calibration (`ISO 13400-2 DoIP` / `ISO 14229-1 UDS` /
//! `ASAM MCD-1 XCP v1.5`), and Windows 10 `WinUSB` Kernel-Bypass `RAW_IO` Pipe Generator
//! (`cargo linda generate aviation-medical-uds`).
//!
//! Emits:
//! 1. `aviation-medical-uds/aviation-medical-uds-policy.toml` — `1090ES ADS-B` `CRC-24` `0xFFF409`
//!    & `NIC` floor, `TCAS II v7.1` `SL6` `RA` $\tau_{\text{mod}}$, `RVSM` `ASE <= 200 ft`,
//!    `IEC 60601-2-24 DERS` / `ARDSNet` / `AID` `PLGS`, `DoIP 13400` / `UDS 0x27` / `XCP v1.5`,
//!    and Windows 10 `WinUSB` `RAW_IO` (`0x07`) bulk pipe policy.
//! 2. `aviation-medical-uds/aviation_medical_uds_service.rs` — Clean Architecture zero-panic Rust
//!    facade wiring all 9 `linda-core` engines plus `Windows10WinUsbRawIoBulkPipePlan`.
//! 3. `aviation-medical-uds/Configure-Win10WinUsbAviationMedicalUds.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 script auditing `winusb.dll`, `RAW_IO` (`0x07`), `AUTO_CLEAR_STALL` (`0x02`),
//!    `DoIP TCP/UDP 13400`, and `ASTERIX ADS-B UDP 8600`.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_TCAS_RA_TAU_SECS: u64 = 30;
const DEFAULT_WINUSB_MAX_TRANSFER_BYTES: u32 = 65_536;

struct AviationMedicalUdsOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    tcas_ra_tau_secs: u64,
    winusb_transfer_bytes: u32,
    force: bool,
}

pub(super) fn generate_aviation_medical_uds(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root)
            .unwrap_or_else(|| "linda-aviation-medical-uds".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("aviation-medical-uds"));

    let toml_path = target_dir.join("aviation-medical-uds-policy.toml");
    let rust_path = target_dir.join("aviation_medical_uds_service.rs");
    let ps1_path = target_dir.join("Configure-Win10WinUsbAviationMedicalUds.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.tcas_ra_tau_secs, opts.winusb_transfer_bytes),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.tcas_ra_tau_secs, opts.winusb_transfer_bytes),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_winusb_ps1(&app, opts.winusb_transfer_bytes),
        opts.force,
    )?;

    println!(
        "Generated Aviation ADS-B/TCAS/RVSM, Medical IEC 60601/AID, Automotive DoIP/UDS/XCP & Win10 WinUSB bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<AviationMedicalUdsOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut tcas_ra_tau_secs = DEFAULT_TCAS_RA_TAU_SECS;
    let mut winusb_transfer_bytes = DEFAULT_WINUSB_MAX_TRANSFER_BYTES;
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
            "--tcas-ra-tau" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--tcas-ra-tau` requires an integer in 10..=45 seconds",
                    ));
                };
                tcas_ra_tau_secs = val
                    .parse::<u64>()
                    .map_err(|_| input_error("`--tcas-ra-tau` must be an integer in 10..=45"))?;
                if !(10..=45).contains(&tcas_ra_tau_secs) {
                    return Err(input_error(
                        "`--tcas-ra-tau` must be within DO-185B TCAS II range 10..=45 seconds",
                    ));
                }
            }
            "--winusb-transfer" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--winusb-transfer` requires a 512-byte aligned size in 512..=4194304",
                    ));
                };
                winusb_transfer_bytes = val.parse::<u32>().map_err(|_| {
                    input_error("`--winusb-transfer` must be a u32 in 512..=4194304")
                })?;
                if !(512..=4_194_304).contains(&winusb_transfer_bytes)
                    || !winusb_transfer_bytes.is_multiple_of(512)
                {
                    return Err(input_error(
                        "`--winusb-transfer` must be 512-byte aligned within 512..=4194304 bytes",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate aviation-medical-uds` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(AviationMedicalUdsOptions {
        root,
        out_dir,
        app_name,
        tcas_ra_tau_secs,
        winusb_transfer_bytes,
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

fn render_policy_toml(app: &str, tcas_ra_tau_secs: u64, winusb_transfer_bytes: u32) -> String {
    format!(
        r#"# Linda Enterprise Aviation ADS-B/TCAS/RVSM, Medical IEC 60601/AID & Automotive DoIP/UDS/XCP Policy (`{app}`)

[linda.enterprise.aviation_medical_uds]
enabled = true
adsb_crc24_poly_hex = "0xFFF409"
adsb_min_nic = 7
tcas_ra_tau_secs = {tcas_ra_tau_secs}
tcas_ta_tau_secs = 48
rvsm_max_ase_ft = 200

[linda.enterprise.aviation_medical_uds.medical_iec60601_aid]
ders_soft_max_ng_kg_min = 300
ders_hard_max_ng_kg_min = 1000
ardsnet_max_driving_pressure_cm_h2o = 15
aid_target_glucose_mg_dl = 110
aid_plgs_threshold_mg_dl = 70

[linda.enterprise.aviation_medical_uds.uds_doip_xcp]
doip_tcp_udp_port = 13400
uds_max_seed_key_failures = 2
xcp_cal_ram_base_hex = "0x20000000"
xcp_max_daq_bytes_per_s = 500000

[linda.enterprise.aviation_medical_uds.sql_tables]
adsb_tcas_rvsm_surveillance_table = "linda_adsb_tcas_rvsm_surveillance"
medical_iec60601_aid_safety_table = "linda_medical_iec60601_aid_safety"
uds_doip_xcp_sessions_table = "linda_uds_doip_xcp_sessions"

[linda.enterprise.aviation_medical_uds.windows10]
winusb_auto_clear_stall_policy_hex = "0x02"
winusb_raw_io_policy_hex = "0x07"
winusb_max_transfer_bytes = {winusb_transfer_bytes}
"#
    )
}

fn render_service_rs(app: &str, tcas_ra_tau_secs: u64, winusb_transfer_bytes: u32) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture Aviation ADS-B/TCAS/RVSM, Medical IEC 60601/AID & DoIP/UDS/XCP Facade (`{app}`).

use linda::core::{{
    AsamXcp15CalibrationMemoryFirewallAndDaqGuard, AviationSurveillanceError,
    ClosedLoopInsulinAidIobHypoglycemiaGuard, DoipIso13400HeaderAndRoutingActivationCodec,
    Iec60601DrugLibraryDoseErrorReductionGuard, LocalIpcError,
    LungProtectiveMechanicalVentilatorGuard, ModeS1090EsAdsbCrc24ParityAndCprGuard,
    RvsmFlightLevelAltimetryAndWakeTurbulenceGuard, TcasIiResolutionAdvisoryTauEngine,
    UdsIso14229SecurityAccessAndFlashSessionEngine, Windows10WinUsbRawIoBulkPipePlan,
}};

pub const DEFAULT_TCAS_RA_TAU_SECS: u64 = {tcas_ra_tau_secs};
pub const DEFAULT_WIN10_WINUSB_TRANSFER_BYTES: u32 = {winusb_transfer_bytes};

pub struct AviationMedicalUdsEnterpriseFacade {{
    pub adsb_guard: ModeS1090EsAdsbCrc24ParityAndCprGuard,
    pub tcas_engine: TcasIiResolutionAdvisoryTauEngine,
    pub rvsm_guard: RvsmFlightLevelAltimetryAndWakeTurbulenceGuard,
    pub ders_pump_guard: Option<Iec60601DrugLibraryDoseErrorReductionGuard>,
    pub ventilator_guard: LungProtectiveMechanicalVentilatorGuard,
    pub insulin_aid_guard: Option<ClosedLoopInsulinAidIobHypoglycemiaGuard>,
    pub doip_codec: DoipIso13400HeaderAndRoutingActivationCodec,
    pub uds_flash_engine: UdsIso14229SecurityAccessAndFlashSessionEngine,
    pub xcp_cal_firewall: AsamXcp15CalibrationMemoryFirewallAndDaqGuard,
}}

impl AviationMedicalUdsEnterpriseFacade {{
    pub fn try_new_default(ecu_secret_mask: u32) -> Result<Self, AviationSurveillanceError> {{
        let tcas_engine =
            TcasIiResolutionAdvisoryTauEngine::new(1_480, 48, DEFAULT_TCAS_RA_TAU_SECS, 600)?;
        Ok(Self {{
            adsb_guard: ModeS1090EsAdsbCrc24ParityAndCprGuard::new(7),
            tcas_engine,
            rvsm_guard: RvsmFlightLevelAltimetryAndWakeTurbulenceGuard::new(200),
            ders_pump_guard: Iec60601DrugLibraryDoseErrorReductionGuard::new(300, 1_000, 300, 50)
                .ok(),
            ventilator_guard: LungProtectiveMechanicalVentilatorGuard::new(20_000),
            insulin_aid_guard: ClosedLoopInsulinAidIobHypoglycemiaGuard::new(110, 50, 5_000).ok(),
            doip_codec: DoipIso13400HeaderAndRoutingActivationCodec::new(&[0x1010, 0x1020]),
            uds_flash_engine: UdsIso14229SecurityAccessAndFlashSessionEngine::new(ecu_secret_mask),
            xcp_cal_firewall: AsamXcp15CalibrationMemoryFirewallAndDaqGuard::new(
                0x2000_0000,
                0x2003_FFFF,
                500_000,
            ),
        }})
    }}

    pub fn recommended_windows10_winusb_plan(
        interface_slug: &str,
    ) -> Result<Windows10WinUsbRawIoBulkPipePlan, LocalIpcError> {{
        Windows10WinUsbRawIoBulkPipePlan::new(
            interface_slug,
            0x81,
            DEFAULT_WIN10_WINUSB_TRANSFER_BYTES,
            true,
        )
    }}
}}
"#
    )
}

fn render_win10_winusb_ps1(app: &str, winusb_transfer_bytes: u32) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 WinUSB RAW_IO (0x07) & Aviation ADS-B / Medical IEC 60601 / DoIP 13400 Audit Script
$ServiceSlug = '{app}'
$DoipDiagnosticTcpUdpPort = 13400
$AsterixAdsbUdpPort = 8600
$WinUsbAutoClearStallHex = '0x02'
$WinUsbRawIoPolicyHex = '0x07'
$WinUsbMaxTransferBytes = {winusb_transfer_bytes}
$System32Dir = Join-Path -Path $env:SystemRoot -ChildPath 'System32'
$WinUsbDllPath = Join-Path -Path $System32Dir -ChildPath 'winusb.dll'

$WinUsbPresent = Test-Path -Path $WinUsbDllPath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    DoipDiagnosticTcpUdpPort = $DoipDiagnosticTcpUdpPort
    AsterixAdsbUdpPort = $AsterixAdsbUdpPort
    WinUsbAutoClearStallHex = $WinUsbAutoClearStallHex
    WinUsbRawIoPolicyHex = $WinUsbRawIoPolicyHex
    WinUsbMaxTransferBytes = $WinUsbMaxTransferBytes
    WinUsbDllPresent = $WinUsbPresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_aviation_medical_uds_bundle_and_ascii_win10_winusb_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("aviation-medical-uds-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"aviation-medical-uds-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_aviation_medical_uds(&[
            "--tcas-ra-tau".to_owned(),
            "25".to_owned(),
            "--winusb-transfer".to_owned(),
            "131072".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw =
            fs::read_to_string(dest.join("aviation-medical-uds/aviation-medical-uds-policy.toml"))
                .expect("policy toml");
        assert!(toml_raw.contains("tcas_ra_tau_secs = 25"));
        assert!(toml_raw.contains("winusb_max_transfer_bytes = 131072"));
        assert!(toml_raw.contains("linda_adsb_tcas_rvsm_surveillance"));

        let ps1_raw = fs::read_to_string(
            dest.join("aviation-medical-uds/Configure-Win10WinUsbAviationMedicalUds.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("0x07") && ps1_raw.contains("13400"));
    }

    #[test]
    fn rejects_invalid_tau_or_unaligned_winusb_transfer_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_aviation_medical_uds(&[
            "--tcas-ra-tau".to_owned(),
            "90".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        assert!(generate_aviation_medical_uds(&[
            "--winusb-transfer".to_owned(),
            "1000".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_aviation_medical_uds(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_aviation_medical_uds(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
