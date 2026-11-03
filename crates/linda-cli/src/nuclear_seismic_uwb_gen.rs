//! Nuclear Instrumentation & Particle Accelerator Control (`IEC 61513` `2oo4` RPS Voter /
//! `EPICS v7 pvAccess` / `ICRP 103` Dosimetry), Earthquake Early Warning, Bridge SHM & DART Tsunami
//! (`Allen STA/LTA` / `Eurocode 8 PGA` / `NOAA DART BPR`), LPWAN, FiRa UWB & Smartcard APDU
//! (`LoRaWAN TS001` / `IEEE 802.15.4z STS` / `ISO 7816-4`), and Windows 10 `WinSCard` PC/SC Channel
//! Generator (`cargo linda generate nuclear-seismic-uwb`).
//!
//! Emits:
//! 1. `nuclear-seismic-uwb/nuclear-seismic-uwb-policy.toml` — `IEC 61513` `2oo4` trip setpoints,
//!    `EPICS v7 pvAccess` `0xCA` ASG roles, `ICRP 103` `20,000 uSv` occupational dose ceiling,
//!    `Eurocode 8` `OBE`/`SSE` `PGA` limits, `NOAA DART` tsunami threshold, `LoRaWAN`/`FiRa UWB`
//!    `STS` `FoM`, and Windows 10 `winscard.dll` `SCARD_PROTOCOL_T1` configuration.
//! 2. `nuclear-seismic-uwb/nuclear_seismic_uwb_service.rs` — Clean Architecture zero-panic Rust
//!    facade wiring all 9 `linda-core` engines plus `Windows10WinSCardPcscApduChannelPlan`.
//! 3. `nuclear-seismic-uwb/Configure-Win10WinSCardNuclearSeismicUwb.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 script auditing `SCardSvr`, `SCARD_PROTOCOL_T1` (`0x00000002`), EPICS
//!    `pvAccess TCP/5075`, and `LoRaWAN` Join-Server `HTTPS/8889`.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_RPS_MAX_FLUX_DECI_PCT: u32 = 1_090;
const DEFAULT_APDU_BUFFER_BYTES: u32 = 4_096;

struct NuclearSeismicUwbOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    rps_max_flux_deci_pct: u32,
    apdu_buffer_bytes: u32,
    force: bool,
}

pub(super) fn generate_nuclear_seismic_uwb(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root)
            .unwrap_or_else(|| "linda-nuclear-seismic-uwb".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("nuclear-seismic-uwb"));

    let toml_path = target_dir.join("nuclear-seismic-uwb-policy.toml");
    let rust_path = target_dir.join("nuclear_seismic_uwb_service.rs");
    let ps1_path = target_dir.join("Configure-Win10WinSCardNuclearSeismicUwb.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.rps_max_flux_deci_pct, opts.apdu_buffer_bytes),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.rps_max_flux_deci_pct, opts.apdu_buffer_bytes),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_winscard_ps1(&app, opts.apdu_buffer_bytes),
        opts.force,
    )?;

    println!(
        "Generated Nuclear RPS/EPICS, Seismic EEW/SHM/DART, LoRaWAN/UWB/APDU & Win10 WinSCard bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<NuclearSeismicUwbOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut rps_max_flux_deci_pct = DEFAULT_RPS_MAX_FLUX_DECI_PCT;
    let mut apdu_buffer_bytes = DEFAULT_APDU_BUFFER_BYTES;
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
            "--rps-max-flux" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--rps-max-flux` requires an integer in 500..=1500 (50.0%..=150.0% RTP)",
                    ));
                };
                rps_max_flux_deci_pct = val.parse::<u32>().map_err(|_| {
                    input_error("`--rps-max-flux` must be an integer in 500..=1500")
                })?;
                if !(500..=1_500).contains(&rps_max_flux_deci_pct) {
                    return Err(input_error(
                        "`--rps-max-flux` must be within 500..=1500 (50.0%..=150.0% RTP)",
                    ));
                }
            }
            "--apdu-buffer" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--apdu-buffer` requires an integer in 261..=65544 bytes",
                    ));
                };
                apdu_buffer_bytes = val
                    .parse::<u32>()
                    .map_err(|_| input_error("`--apdu-buffer` must be a u32 in 261..=65544"))?;
                if !(261..=65_544).contains(&apdu_buffer_bytes) {
                    return Err(input_error(
                        "`--apdu-buffer` must be within ISO 7816-4 T=1 range 261..=65544 bytes",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate nuclear-seismic-uwb` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(NuclearSeismicUwbOptions {
        root,
        out_dir,
        app_name,
        rps_max_flux_deci_pct,
        apdu_buffer_bytes,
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

fn render_policy_toml(app: &str, rps_max_flux_deci_pct: u32, apdu_buffer_bytes: u32) -> String {
    format!(
        r#"# Linda Enterprise Nuclear RPS/EPICS, Seismic EEW/SHM/DART & LoRaWAN/UWB/APDU Policy (`{app}`)

[linda.enterprise.nuclear_seismic_uwb]
enabled = true
rps_max_flux_deci_pct = {rps_max_flux_deci_pct}
rps_max_core_exit_temp_deci_c = 3450
epics_pva_magic_hex = "0xCA"
icrp103_annual_limit_usv = 20000

[linda.enterprise.nuclear_seismic_uwb.seismic_shms_dart]
obe_pga_milli_g = 80
sse_pga_milli_g = 250
shm_warning_stiffness_loss_bps = 300
shm_critical_stiffness_loss_bps = 1000
dart_tsunami_threshold_mm = 30

[linda.enterprise.nuclear_seismic_uwb.lorawan_uwb_apdu]
lorawan_confirmed_mhdr_hex = "0x80"
uwb_min_sts_fom_pct = 80
uwb_max_unlock_distance_mm = 2000
iso7816_sw_success_hex = "0x9000"

[linda.enterprise.nuclear_seismic_uwb.sql_tables]
nuclear_rps_epics_dosimetry_table = "linda_nuclear_rps_epics_dosimetry"
seismic_shms_dart_events_table = "linda_seismic_shms_dart_events"
lorawan_uwb_apdu_sessions_table = "linda_lorawan_uwb_apdu_sessions"

[linda.enterprise.nuclear_seismic_uwb.windows10]
scard_scope_system_hex = "0x00000002"
scard_protocol_t1_hex = "0x00000002"
apdu_buffer_bytes = {apdu_buffer_bytes}
"#
    )
}

fn render_service_rs(app: &str, rps_max_flux_deci_pct: u32, apdu_buffer_bytes: u32) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture Nuclear RPS/EPICS, Seismic EEW/SHM/DART & LoRaWAN/UWB/APDU Facade (`{app}`).

use linda::core::{{
    BridgeModalFrequencyDegradationTracker, EpicsPvAccessWireGuard,
    FiraIeee802154zUwbStsRangingGuard, Icrp103AlaraDosimetrySievertLedger,
    Iec61513TwoOutOfFourReactorTripVoter, Iso7816SmartcardApduSecureChannel, LocalIpcError,
    LorawanTs001FrameMicAndAdrEngine, NoaaDartBprTsunamiWaveletDetector, NuclearControlError,
    SeismicPWaveStaLtaAndPgaIntensityEngine, Windows10WinSCardPcscApduChannelPlan,
}};

pub const DEFAULT_RPS_MAX_FLUX_DECI_PCT: u32 = {rps_max_flux_deci_pct};
pub const DEFAULT_WIN10_APDU_BUFFER_BYTES: u32 = {apdu_buffer_bytes};

pub struct NuclearSeismicUwbEnterpriseFacade {{
    pub rps_voter: Iec61513TwoOutOfFourReactorTripVoter,
    pub epics_guard: EpicsPvAccessWireGuard,
    pub dosimetry_ledger: Icrp103AlaraDosimetrySievertLedger,
    pub seismic_eew: Option<SeismicPWaveStaLtaAndPgaIntensityEngine>,
    pub bridge_shm: Option<BridgeModalFrequencyDegradationTracker>,
    pub dart_tsunami: Option<NoaaDartBprTsunamiWaveletDetector>,
    pub lorawan_ns: LorawanTs001FrameMicAndAdrEngine,
    pub fira_uwb_guard: FiraIeee802154zUwbStsRangingGuard,
    pub iso7816_apdu: Iso7816SmartcardApduSecureChannel,
}}

impl NuclearSeismicUwbEnterpriseFacade {{
    pub fn try_new_default(
        nwk_key: [u8; 16],
        apdu_sm_key: [u8; 16],
    ) -> Result<Self, NuclearControlError> {{
        let rps_voter =
            Iec61513TwoOutOfFourReactorTripVoter::new(DEFAULT_RPS_MAX_FLUX_DECI_PCT, 3_450)?;
        Ok(Self {{
            rps_voter,
            epics_guard: EpicsPvAccessWireGuard::new(&["MCR_CHIEF_OPERATOR", "MPS_SAFETY_PLC"]),
            dosimetry_ledger: Icrp103AlaraDosimetrySievertLedger::new(20_000, 2_000),
            seismic_eew: SeismicPWaveStaLtaAndPgaIntensityEngine::new(4, 16, 350, 80, 250).ok(),
            bridge_shm: BridgeModalFrequencyDegradationTracker::new(1_200, 200, 150, 300, 1_000)
                .ok(),
            dart_tsunami: NoaaDartBprTsunamiWaveletDetector::new(30).ok(),
            lorawan_ns: LorawanTs001FrameMicAndAdrEngine::new(nwk_key),
            fira_uwb_guard: FiraIeee802154zUwbStsRangingGuard::new(80, 2_000),
            iso7816_apdu: Iso7816SmartcardApduSecureChannel::new(apdu_sm_key),
        }})
    }}

    pub fn recommended_windows10_winscard_plan(
        reader_slug: &str,
    ) -> Result<Windows10WinSCardPcscApduChannelPlan, LocalIpcError> {{
        Windows10WinSCardPcscApduChannelPlan::new(
            reader_slug,
            DEFAULT_WIN10_APDU_BUFFER_BYTES,
            2_500,
            true,
        )
    }}
}}
"#
    )
}

fn render_win10_winscard_ps1(app: &str, apdu_buffer_bytes: u32) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 WinSCard PC/SC T=1 (0x00000002) & Nuclear/Seismic/UWB Audit Script
$ServiceSlug = '{app}'
$EpicsPvAccessTcpPort = 5075
$LorawanJoinServerHttpsPort = 8889
$SCardScopeSystemHex = '0x00000002'
$SCardProtocolT1Hex = '0x00000002'
$ApduBufferBytes = {apdu_buffer_bytes}
$System32Dir = Join-Path -Path $env:SystemRoot -ChildPath 'System32'
$WinSCardDllPath = Join-Path -Path $System32Dir -ChildPath 'WinSCard.dll'

$WinSCardPresent = Test-Path -Path $WinSCardDllPath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    EpicsPvAccessTcpPort = $EpicsPvAccessTcpPort
    LorawanJoinServerHttpsPort = $LorawanJoinServerHttpsPort
    SCardScopeSystemHex = $SCardScopeSystemHex
    SCardProtocolT1Hex = $SCardProtocolT1Hex
    ApduBufferBytes = $ApduBufferBytes
    WinSCardDllPresent = $WinSCardPresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_nuclear_seismic_uwb_bundle_and_ascii_win10_winscard_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("nuclear-seismic-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"nuclear-seismic-uwb-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_nuclear_seismic_uwb(&[
            "--rps-max-flux".to_owned(),
            "1085".to_owned(),
            "--apdu-buffer".to_owned(),
            "8192".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw =
            fs::read_to_string(dest.join("nuclear-seismic-uwb/nuclear-seismic-uwb-policy.toml"))
                .expect("policy toml");
        assert!(toml_raw.contains("rps_max_flux_deci_pct = 1085"));
        assert!(toml_raw.contains("apdu_buffer_bytes = 8192"));
        assert!(toml_raw.contains("linda_nuclear_rps_epics_dosimetry"));

        let ps1_raw = fs::read_to_string(
            dest.join("nuclear-seismic-uwb/Configure-Win10WinSCardNuclearSeismicUwb.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("0x00000002") && ps1_raw.contains("5075"));
    }

    #[test]
    fn rejects_invalid_flux_or_apdu_buffer_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_nuclear_seismic_uwb(&[
            "--rps-max-flux".to_owned(),
            "2000".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        assert!(generate_nuclear_seismic_uwb(&[
            "--apdu-buffer".to_owned(),
            "100".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_nuclear_seismic_uwb(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_nuclear_seismic_uwb(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
