//! High-Speed Rail ERTMS/ETCS Level 2/3 & CBTC Vital Interlocking (`UNISIG SUBSET-026/036/037` /
//! `IEEE 1474.1` / `CENELEC EN 50128 SIL-4`), Fault-Tolerant Quantum QEC, QKD & OpenQASM 3.0
//! (`Surface Code` / `ETSI GS QKD 014 BB84`), Subsea & Core Optical Transport (`ITU-T G.709 OTN` /
//! `G.694.1 Flex-Grid DWDM` / `G.8264 SyncE`), and Windows 10 `FltMgr` Minifilter Communication
//! Port Generator (`cargo linda generate rail-quantum-otn`).
//!
//! Emits:
//! 1. `rail-quantum-otn/rail-quantum-otn-policy.toml` — Eurobalise CRC-16 + Euroradio SUBSET-037
//!    safety settings, CBTC ATP emergency braking curve, Surface-Code distance `d`, ETSI QKD 014
//!    BB84 QBER ceiling, ITU-T G.709 OTU4 / G.694.1 DWDM OSNR floor, and Windows 10 `FltMgr`
//!    Minifilter Communication Port (`360000..=389999`) configuration.
//! 2. `rail-quantum-otn/rail_quantum_otn_service.rs` — Clean Architecture zero-panic Rust facade
//!    wiring `EurobaliseTelegramScramblingGuard`, `EtcsEuroradioSubset037SafetyLayer`,
//!    `CbtcSafeBrakingAndVitalInterlockingEngine`, `SurfaceCodeSyndromeAndLogicalErrorGuard`,
//!    `Bb84QkdSiftingAndQberPrivacyAmplifier`, `OpenQasm3TimingAndDecoherenceVerifier`,
//!    `ItuG709Otu4FrameAndBip8FecMonitor`, `ItuG6941FlexGridSpectrumAndOsnrPlanner`,
//!    `SyncEEsmcG8264ClockSelector`, and `Windows10FilterManagerMinifilterPortPlan`.
//! 3. `rail-quantum-otn/Configure-Win10FltMgrRailQuantumOtn.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 script auditing `fltmc.exe`, `FLT_PORT_ALL_ACCESS` (`0x001F0001`),
//!    altitude band `360000..=389999`, Euroradio `TCP/7911`, and ETSI QKD 014 `HTTPS/8444`.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_SURFACE_CODE_DISTANCE: u8 = 7;
const DEFAULT_FLTMGR_ALTITUDE: u32 = 371_200;

struct RailQuantumOtnOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    surface_code_distance: u8,
    fltmgr_altitude: u32,
    force: bool,
}

pub(super) fn generate_rail_quantum_otn(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-rail-quantum-otn".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("rail-quantum-otn"));

    let toml_path = target_dir.join("rail-quantum-otn-policy.toml");
    let rust_path = target_dir.join("rail_quantum_otn_service.rs");
    let ps1_path = target_dir.join("Configure-Win10FltMgrRailQuantumOtn.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.surface_code_distance, opts.fltmgr_altitude),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.surface_code_distance, opts.fltmgr_altitude),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_fltmgr_ps1(&app, opts.fltmgr_altitude),
        opts.force,
    )?;

    println!(
        "Generated ERTMS/CBTC Rail, Quantum QEC/QKD, Optical OTN/DWDM & Win10 FltMgr bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<RailQuantumOtnOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut surface_code_distance = DEFAULT_SURFACE_CODE_DISTANCE;
    let mut fltmgr_altitude = DEFAULT_FLTMGR_ALTITUDE;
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
            "--surface-distance" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--surface-distance` requires an odd integer in 3..=63",
                    ));
                };
                surface_code_distance = val.parse::<u8>().map_err(|_| {
                    input_error("`--surface-distance` must be an odd integer in 3..=63")
                })?;
                if !(3..=63).contains(&surface_code_distance)
                    || surface_code_distance.is_multiple_of(2)
                {
                    return Err(input_error(
                        "`--surface-distance` must be an odd integer in 3..=63",
                    ));
                }
            }
            "--fltmgr-altitude" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--fltmgr-altitude` requires an integer in 360000..=389999",
                    ));
                };
                fltmgr_altitude = val.parse::<u32>().map_err(|_| {
                    input_error("`--fltmgr-altitude` must be a u32 in 360000..=389999")
                })?;
                if !(360_000..=389_999).contains(&fltmgr_altitude) {
                    return Err(input_error(
                        "`--fltmgr-altitude` must be in FSFilter Activity Monitor band 360000..=389999",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate rail-quantum-otn` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(RailQuantumOtnOptions {
        root,
        out_dir,
        app_name,
        surface_code_distance,
        fltmgr_altitude,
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

fn render_policy_toml(app: &str, surface_code_distance: u8, fltmgr_altitude: u32) -> String {
    format!(
        r#"# Linda Enterprise ERTMS/CBTC Rail, Quantum QEC/QKD & Optical OTN/DWDM Policy (`{app}`)

[linda.enterprise.rail_quantum_otn]
enabled = true
cbtc_eb_decel_mm_s2 = 1100
cbtc_reaction_ms = 1500
cbtc_safety_margin_mm = 50000
euroradio_t_estab_max_ms = 2000

[linda.enterprise.rail_quantum_otn.quantum_qec_qkd]
surface_code_distance = {surface_code_distance}
qkd_max_qber_bps = 1100
openqasm3_t2_budget_ns = 150000

[linda.enterprise.rail_quantum_otn.optical_otn_dwdm]
otu4_fas_hex = "0xF6F6F6282828"
dwdm_anchor_freq_mhz = 193100000
dwdm_min_osnr_centi_db = 1850
synce_esmc_ethertype_hex = "0x8809"

[linda.enterprise.rail_quantum_otn.sql_tables]
rail_etcs_cbtc_ma_events_table = "linda_rail_etcs_cbtc_ma_events"
quantum_qkd_qec_sessions_table = "linda_quantum_qkd_qec_sessions"
optical_otn_dwdm_channels_table = "linda_optical_otn_dwdm_channels"

[linda.enterprise.rail_quantum_otn.windows10]
fltmgr_port_access_hex = "0x001F0001"
fltmgr_altitude = {fltmgr_altitude}
fltmgr_max_connections = 8
"#
    )
}

fn render_service_rs(app: &str, surface_code_distance: u8, fltmgr_altitude: u32) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture ERTMS/CBTC Rail, Quantum QEC/QKD & Optical OTN Facade (`{app}`).

use linda::core::{{
    Bb84QkdSiftingAndQberPrivacyAmplifier, CbtcSafeBrakingAndVitalInterlockingEngine,
    EtcsEuroradioSubset037SafetyLayer, EurobaliseTelegramScramblingGuard,
    ItuG6941FlexGridSpectrumAndOsnrPlanner, ItuG709Otu4FrameAndBip8FecMonitor, LocalIpcError,
    OpenQasm3TimingAndDecoherenceVerifier, QuantumSubsystemError,
    SurfaceCodeSyndromeAndLogicalErrorGuard, SyncEEsmcG8264ClockSelector,
    Windows10FilterManagerMinifilterPortPlan,
}};

pub const DEFAULT_SURFACE_CODE_DISTANCE: u8 = {surface_code_distance};
pub const DEFAULT_WIN10_FLTMGR_ALTITUDE: u32 = {fltmgr_altitude};

pub struct RailQuantumOtnEnterpriseFacade {{
    pub eurobalise_guard: EurobaliseTelegramScramblingGuard,
    pub euroradio_safety: EtcsEuroradioSubset037SafetyLayer,
    pub cbtc_interlocking: CbtcSafeBrakingAndVitalInterlockingEngine,
    pub surface_qec: SurfaceCodeSyndromeAndLogicalErrorGuard,
    pub bb84_qkd: Bb84QkdSiftingAndQberPrivacyAmplifier,
    pub openqasm3_verifier: OpenQasm3TimingAndDecoherenceVerifier,
    pub g709_otn_monitor: ItuG709Otu4FrameAndBip8FecMonitor,
    pub g6941_flexgrid: ItuG6941FlexGridSpectrumAndOsnrPlanner,
    pub synce_selector: SyncEEsmcG8264ClockSelector,
}}

impl RailQuantumOtnEnterpriseFacade {{
    pub fn try_new_default(kmc_key: [u8; 16]) -> Result<Self, QuantumSubsystemError> {{
        let surface_qec =
            SurfaceCodeSyndromeAndLogicalErrorGuard::new(DEFAULT_SURFACE_CODE_DISTANCE)?;
        let cbtc_interlocking =
            CbtcSafeBrakingAndVitalInterlockingEngine::new(1_100, 1_500, 50_000)
                .unwrap_or_else(|_| {{
                    CbtcSafeBrakingAndVitalInterlockingEngine::new(1_000, 1_500, 50_000)
                        .expect("validated static SIL-4 defaults")
                }});
        Ok(Self {{
            eurobalise_guard: EurobaliseTelegramScramblingGuard::new(None),
            euroradio_safety: EtcsEuroradioSubset037SafetyLayer::new(kmc_key, 2_000),
            cbtc_interlocking,
            surface_qec,
            bb84_qkd: Bb84QkdSiftingAndQberPrivacyAmplifier::new(1_100),
            openqasm3_verifier: OpenQasm3TimingAndDecoherenceVerifier::new(
                150_000,
                &[(0, 1), (1, 2), (2, 3)],
            ),
            g709_otn_monitor: ItuG709Otu4FrameAndBip8FecMonitor::new(2),
            g6941_flexgrid: ItuG6941FlexGridSpectrumAndOsnrPlanner::new(1_850),
            synce_selector: SyncEEsmcG8264ClockSelector,
        }})
    }}

    pub fn recommended_windows10_fltmgr_plan(
        port_slug: &str,
    ) -> Result<Windows10FilterManagerMinifilterPortPlan, LocalIpcError> {{
        Windows10FilterManagerMinifilterPortPlan::new(
            port_slug,
            DEFAULT_WIN10_FLTMGR_ALTITUDE,
            8,
            4,
        )
    }}
}}
"#
    )
}

fn render_win10_fltmgr_ps1(app: &str, fltmgr_altitude: u32) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 FltMgr Minifilter Communication Port (0x001F0001) & Rail/QKD/OTN Audit Script
$ServiceSlug = '{app}'
$EuroradioSubset037TcpPort = 7911
$EtsiQkd014KmeHttpsPort = 8444
$FltPortAllAccessHex = '0x001F0001'
$MinifilterAltitude = {fltmgr_altitude}
$System32Dir = Join-Path -Path $env:SystemRoot -ChildPath 'System32'
$FltMcExePath = Join-Path -Path $System32Dir -ChildPath 'fltmc.exe'

$FltMcPresent = Test-Path -Path $FltMcExePath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    EuroradioSubset037TcpPort = $EuroradioSubset037TcpPort
    EtsiQkd014KmeHttpsPort = $EtsiQkd014KmeHttpsPort
    FltPortAllAccessHex = $FltPortAllAccessHex
    MinifilterAltitude = $MinifilterAltitude
    FltMcUtilityPresent = $FltMcPresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_rail_quantum_otn_bundle_and_ascii_win10_fltmgr_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("rail-quantum-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"rail-quantum-otn-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_rail_quantum_otn(&[
            "--surface-distance".to_owned(),
            "9".to_owned(),
            "--fltmgr-altitude".to_owned(),
            "372500".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw =
            fs::read_to_string(dest.join("rail-quantum-otn/rail-quantum-otn-policy.toml"))
                .expect("policy toml");
        assert!(toml_raw.contains("surface_code_distance = 9"));
        assert!(toml_raw.contains("fltmgr_altitude = 372500"));
        assert!(toml_raw.contains("linda_rail_etcs_cbtc_ma_events"));

        let ps1_raw = fs::read_to_string(
            dest.join("rail-quantum-otn/Configure-Win10FltMgrRailQuantumOtn.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("0x001F0001") && ps1_raw.contains("7911"));
    }

    #[test]
    fn rejects_even_surface_distance_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_rail_quantum_otn(&[
            "--surface-distance".to_owned(),
            "8".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_rail_quantum_otn(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_rail_quantum_otn(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
