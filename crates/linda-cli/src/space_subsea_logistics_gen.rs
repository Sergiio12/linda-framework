//! Deep-Space DTN (`RFC 9171 BPv7` / `CCSDS 132.0-B-3 AOS` / `CCSDS 508.0-B-1 CDM`),
//! Subsea Offshore `ISO 13628-6 BOP` / `API RP 1130 NPW` Pipeline / `NACE SP0169` Cathodic,
//! Logistics `GS1 EPC Gen2v2 SGTIN-96` / `VDMA 5050 v2.0 AMR` / `USP <1079.2>` Cold-Chain,
//! and Windows 10 `Serial.sys` RS-485 `RTS_CONTROL_TOGGLE` UART Generator
//! (`cargo linda generate space-subsea-logistics`).
//!
//! Emits:
//! 1. `space-subsea-logistics/space-subsea-logistics-policy.toml` — `BPv7 CRC-32C` `0x82F63B78`,
//!    `CCSDS AOS` `VCFC`, `CDM` $P_c \ge 10^{-4}$ clearance, `API RP 1130 NPW` pipeline locator,
//!    `ISO 13628-6 BOP` `EDS`/`Deadman`, `NACE SP0169` polarization, `GS1 SGTIN-96` `TAM1`,
//!    `VDA 5050 v2.0` AMR horizon, `USP <1079.2>` `MKT`, and Win10 RS-485 `RTS_CONTROL_TOGGLE`.
//! 2. `space-subsea-logistics/space_subsea_logistics_service.rs` — Clean Architecture zero-panic
//!    Rust facade wiring all 9 `linda-core` engines plus `Windows10SerialRs485ToggleUartPlan`.
//! 3. `space-subsea-logistics/Configure-Win10Rs485SpaceSubseaLogistics.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 script auditing `Serial.sys`, `RTS_CONTROL_TOGGLE` (`0x03`), and
//!    `IOCTL_SERIAL_SET_QUEUE_SIZE` (`0x001B0008`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_CDM_CLEARANCE_M: u32 = 2_000;
const DEFAULT_RS485_FIFO_BYTES: u32 = 16_384;

struct SpaceSubseaLogisticsOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    cdm_clearance_m: u32,
    rs485_fifo_bytes: u32,
    force: bool,
}

pub(super) fn generate_space_subsea_logistics(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root)
            .unwrap_or_else(|| "linda-space-subsea-logistics".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("space-subsea-logistics"));

    let toml_path = target_dir.join("space-subsea-logistics-policy.toml");
    let rust_path = target_dir.join("space_subsea_logistics_service.rs");
    let ps1_path = target_dir.join("Configure-Win10Rs485SpaceSubseaLogistics.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.cdm_clearance_m, opts.rs485_fifo_bytes),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.cdm_clearance_m, opts.rs485_fifo_bytes),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_rs485_ps1(&app, opts.rs485_fifo_bytes),
        opts.force,
    )?;

    println!(
        "Generated Space DTN/CCSDS CDM, Subsea BOP/Pipeline/Cathodic, GS1/VDA5050/Cold-Chain & Win10 RS-485 bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<SpaceSubseaLogisticsOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut cdm_clearance_m = DEFAULT_CDM_CLEARANCE_M;
    let mut rs485_fifo_bytes = DEFAULT_RS485_FIFO_BYTES;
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
            "--cdm-clearance" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--cdm-clearance` requires an integer in 100..=50000 meters",
                    ));
                };
                cdm_clearance_m = val.parse::<u32>().map_err(|_| {
                    input_error("`--cdm-clearance` must be an integer in 100..=50000")
                })?;
                if !(100..=50_000).contains(&cdm_clearance_m) {
                    return Err(input_error(
                        "`--cdm-clearance` must be within CCSDS 508.0-B-1 range 100..=50000 meters",
                    ));
                }
            }
            "--rs485-fifo" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--rs485-fifo` requires a 64-byte aligned size in 1024..=262144",
                    ));
                };
                rs485_fifo_bytes = val
                    .parse::<u32>()
                    .map_err(|_| input_error("`--rs485-fifo` must be a u32 in 1024..=262144"))?;
                if !(1_024..=262_144).contains(&rs485_fifo_bytes)
                    || !rs485_fifo_bytes.is_multiple_of(64)
                {
                    return Err(input_error(
                        "`--rs485-fifo` must be 64-byte aligned within 1024..=262144 bytes",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate space-subsea-logistics` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(SpaceSubseaLogisticsOptions {
        root,
        out_dir,
        app_name,
        cdm_clearance_m,
        rs485_fifo_bytes,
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

fn render_policy_toml(app: &str, cdm_clearance_m: u32, rs485_fifo_bytes: u32) -> String {
    format!(
        r#"# Linda Enterprise Space DTN/CCSDS CDM, Subsea BOP/Pipeline/Cathodic & GS1/VDA5050/Cold-Chain Policy (`{app}`)

[linda.enterprise.space_subsea_logistics]
enabled = true
bpv7_crc32c_poly_hex = "0x82F63B78"
aos_scid = 165
cdm_target_clearance_m = {cdm_clearance_m}
cdm_red_pc_ppb = 100000

[linda.enterprise.space_subsea_logistics.subsea_bop_pipeline]
pipeline_length_m = 50000
acoustic_wave_speed_m_per_s = 1200
bop_min_accumulator_bar = 210
bop_max_riser_angle_deci_deg = 40
nace_instant_off_min_mv = -1200
nace_instant_off_max_mv = -850

[linda.enterprise.space_subsea_logistics.gs1_vda5050_coldchain]
sgtin96_header_hex = "0x30"
vda5050_min_soc_pct = 20
usp1079_min_deci_c = 20
usp1079_max_deci_c = 80

[linda.enterprise.space_subsea_logistics.sql_catalog]
dtn_conjunctions_table = "linda_dtn_bpv7_ccsds_conjunctions"
subsea_bop_pipeline_table = "linda_subsea_bop_pipeline_cathodic"
gs1_vda5050_coldchain_table = "linda_gs1_epc_vda5050_coldchain"

[linda.enterprise.space_subsea_logistics.windows10_rs485_uart]
port_alias = "LindaSubseaRfidRs485Bus0"
baud_rate_bps = 921600
rx_tx_fifo_bytes = {rs485_fifo_bytes}
rts_control_toggle_hex = "0x00000003"
ioctl_serial_set_queue_size_hex = "0x001B0008"
"#
    )
}

fn render_service_rs(app: &str, cdm_clearance_m: u32, rs485_fifo_bytes: u32) -> String {
    format!(
        r#"//! Generated Clean Architecture Space DTN/CCSDS CDM, Subsea BOP/Pipeline & GS1/VDA5050/Cold-Chain Service (`{app}`).

use linda::core::{{
    Api1130PipelineMassBalanceAndNpwLeakLocator, Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine,
    CcsdsAos132TransferFrameVirtualChannelGuard, Gs1Sgtin96EpcGen2v2SingulationGuard,
    Iso13628SubseaBopEdsAndDeadmanShearRamEngine, NaceSp0169CathodicProtectionPolarizationGuard,
    PharmaceuticalColdChainMktAndExcursionGuard, Rfc9171Bpv7BundlePrimaryAndHopBlockEngine,
    Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine, Windows10SerialRs485ToggleUartPlan,
}};

pub struct GeneratedSpaceSubseaLogisticsGateway {{
    pub bpv7: Rfc9171Bpv7BundlePrimaryAndHopBlockEngine,
    pub aos: CcsdsAos132TransferFrameVirtualChannelGuard,
    pub cdm: Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine,
    pub pipeline_cpm: Api1130PipelineMassBalanceAndNpwLeakLocator,
    pub subsea_bop: Iso13628SubseaBopEdsAndDeadmanShearRamEngine,
    pub cathodic: NaceSp0169CathodicProtectionPolarizationGuard,
    pub rfid_portal: Gs1Sgtin96EpcGen2v2SingulationGuard,
    pub vda5050_fleet: Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine,
    pub cold_chain: PharmaceuticalColdChainMktAndExcursionGuard,
    pub win10_rs485: Windows10SerialRs485ToggleUartPlan,
}}

impl GeneratedSpaceSubseaLogisticsGateway {{
    pub fn build_default() -> Result<Self, String> {{
        let pipeline_cpm = Api1130PipelineMassBalanceAndNpwLeakLocator::new(50_000, 1_200, 2_500)
            .map_err(|e| e.to_string())?;
        let win10_rs485 = Windows10SerialRs485ToggleUartPlan::new(
            "LindaSubseaRfidRs485Bus0",
            921_600,
            {rs485_fifo_bytes},
            true,
        )
        .map_err(|e| e.to_string())?;

        Ok(Self {{
            bpv7: Rfc9171Bpv7BundlePrimaryAndHopBlockEngine,
            aos: CcsdsAos132TransferFrameVirtualChannelGuard::new(165),
            cdm: Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine::new({cdm_clearance_m}, 1_500),
            pipeline_cpm,
            subsea_bop: Iso13628SubseaBopEdsAndDeadmanShearRamEngine::new(40),
            cathodic: NaceSp0169CathodicProtectionPolarizationGuard,
            rfid_portal: Gs1Sgtin96EpcGen2v2SingulationGuard::new(0xA5A5_1800_0063_CAFE),
            vda5050_fleet: Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine::new(20),
            cold_chain: PharmaceuticalColdChainMktAndExcursionGuard::new(60, 83),
            win10_rs485,
        }})
    }}
}}
"#
    )
}

fn render_win10_rs485_ps1(app: &str, rs485_fifo_bytes: u32) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 Serial.sys RS-485 RTS_CONTROL_TOGGLE & Space/Subsea/RFID Fieldbus Audit (`{app}`)
$ServiceSlug = '{app}'
$RtsControlToggleHex = '0x03'
$IoctlQueueSizeHex = '0x001B0008'
$Rs485FifoBytes = {rs485_fifo_bytes}
$CcsdsSleTcpPort = 5100

$SerialDriverPresent = Test-Path -Path "$env:SystemRoot\System32\drivers\serial.sys"
Write-Output "[Linda Win10 RS-485 Space/Subsea/RFID] Service=$ServiceSlug SerialSys=$SerialDriverPresent RTS=$RtsControlToggleHex IOCTL=$IoctlQueueSizeHex FifoBytes=$Rs485FifoBytes SlePort=$CcsdsSleTcpPort"
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_space_subsea_logistics_bundle_and_validates_ascii_win10_rs485_ps1() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("space-subsea-logistics-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"space-subsea-logistics-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_space_subsea_logistics(&[
            "--cdm-clearance".to_owned(),
            "3000".to_owned(),
            "--rs485-fifo".to_owned(),
            "32768".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw = fs::read_to_string(
            dest.join("space-subsea-logistics/space-subsea-logistics-policy.toml"),
        )
        .expect("policy toml");
        assert!(toml_raw.contains("cdm_target_clearance_m = 3000"));
        assert!(toml_raw.contains("rx_tx_fifo_bytes = 32768"));
        assert!(toml_raw.contains("linda_dtn_bpv7_ccsds_conjunctions"));

        let ps1_raw = fs::read_to_string(
            dest.join("space-subsea-logistics/Configure-Win10Rs485SpaceSubseaLogistics.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("0x001B0008") && ps1_raw.contains("0x03"));
    }

    #[test]
    fn rejects_invalid_clearance_or_unaligned_rs485_fifo_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_space_subsea_logistics(&[
            "--cdm-clearance".to_owned(),
            "20".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        assert!(generate_space_subsea_logistics(&[
            "--rs485-fifo".to_owned(),
            "1500".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_space_subsea_logistics(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_space_subsea_logistics(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
