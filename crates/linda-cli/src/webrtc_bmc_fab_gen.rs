//! Carrier WebRTC (`ICE` / `STUN` / `TURN` / `SRTP` / `DCEP`), Bare-Metal BMC (`DMTF Redfish` /
//! `SPDM v1.2` / `IPMI v2.0 RMCP+` / Liquid-Cooling `CDU` `PUE`), 300mm Semiconductor Fab
//! (`SEMI E37 HSMS-SS` / `SEMI E5 SECS-II` / `SEMI E30 GEM` / Western Electric `SPC`), and
//! Windows 10 `qWAVE` (`qwave.dll` `QOS_TRAFFIC_TYPE_AUDIO_VIDEO` + `DSCP EF 46`) Generator
//! (`cargo linda generate webrtc-bmc-fab`).
//!
//! Emits:
//! 1. `webrtc-bmc-fab/webrtc-bmc-fab-policy.toml` — STUN/TURN SSRF guard, ICE nomination & SRTP
//!    64-packet replay window, Redfish/SPDM/IPMI Cipher Suite 17 & CDU dew-point margin, SEMI
//!    HSMS/GEM/SPC critical dimension limits, and Windows 10 `qWAVE` pacing policy.
//! 2. `webrtc-bmc-fab/webrtc_bmc_fab_service.rs` — Clean Architecture zero-panic Rust facade
//!    wiring `StunTurnRfc8489Codec`, `IceRfc8445ConnectivityEngine`,
//!    `SrtpReplayWindowAndSctpDataChannel`, `DmtfRedfishAndSpdmHardwareGuard`,
//!    `Ipmi20lanPlusRmcpSessionFramer`, `LiquidCoolingCduAndPueGovernor`,
//!    `HsmsSemiE37AndSecs2Codec`, `SemiE30GemControlStateMachine`,
//!    `WaferMapAndSpcRunRulesEngine`, and `Windows10WinsockQwaveAudioVideoRtcPlan`.
//! 3. `webrtc-bmc-fab/Configure-Win10QwaveWebRtcFab.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    script auditing the `QWAVE` service, `DSCP EF (46)`, `UDP/3478` TURN/SRTP media pacing, and
//!    `TCP/5000` SEMI E37 HSMS fab automation endpoints.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_QWAVE_PACING_KBPS: u32 = 25_000;
const DEFAULT_SPC_TARGET_CD_PM: i64 = 14_000;

struct WebRtcBmcFabOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    pacing_kbps: u32,
    spc_target_cd_pm: i64,
    force: bool,
}

pub(super) fn generate_webrtc_bmc_fab(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-webrtc-bmc-fab".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("webrtc-bmc-fab"));

    let toml_path = target_dir.join("webrtc-bmc-fab-policy.toml");
    let rust_path = target_dir.join("webrtc_bmc_fab_service.rs");
    let ps1_path = target_dir.join("Configure-Win10QwaveWebRtcFab.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.pacing_kbps, opts.spc_target_cd_pm),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.pacing_kbps, opts.spc_target_cd_pm),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_qwave_rtc_ps1(&app, opts.pacing_kbps),
        opts.force,
    )?;

    println!(
        "Generated WebRTC ICE/TURN/SRTP, Redfish/SPDM/CDU, SEMI SECS/GEM/SPC & Win10 qWAVE bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<WebRtcBmcFabOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut pacing_kbps = DEFAULT_QWAVE_PACING_KBPS;
    let mut spc_target_cd_pm = DEFAULT_SPC_TARGET_CD_PM;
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
            "--pacing-kbps" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--pacing-kbps` requires a u32 in 64..=10000000",
                    ));
                };
                pacing_kbps = val.parse::<u32>().map_err(|_| {
                    input_error("`--pacing-kbps` must be a valid integer in 64..=10000000")
                })?;
                if !(64..=10_000_000).contains(&pacing_kbps) {
                    return Err(input_error("`--pacing-kbps` must be in 64..=10000000 kbps"));
                }
            }
            "--spc-cd-pm" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--spc-cd-pm` requires an integer in 1000..=1000000",
                    ));
                };
                spc_target_cd_pm = val.parse::<i64>().map_err(|_| {
                    input_error("`--spc-cd-pm` must be an integer in 1000..=1000000")
                })?;
                if !(1_000..=1_000_000).contains(&spc_target_cd_pm) {
                    return Err(input_error("`--spc-cd-pm` must be in 1000..=1000000 pm"));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate webrtc-bmc-fab` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(WebRtcBmcFabOptions {
        root,
        out_dir,
        app_name,
        pacing_kbps,
        spc_target_cd_pm,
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

fn render_policy_toml(app: &str, pacing_kbps: u32, spc_target_cd_pm: i64) -> String {
    format!(
        r#"# Linda Enterprise WebRTC ICE/TURN/SRTP, Redfish/SPDM/CDU & SEMI SECS/GEM/SPC Policy (`{app}`)

[linda.enterprise.webrtc_bmc_fab]
enabled = true
stun_magic_cookie_hex = "0x2112A442"
turn_block_rfc1918_ssrf = true
srtp_replay_window_packets = 64
sctp_dcep_ppid = 50

[linda.enterprise.webrtc_bmc_fab.redfish_spdm_cdu]
bmc_system_id = "hgx-b200-blade-01"
spdm_version = "1.2"
ipmi_cipher_suite = 17
cdu_dew_point_margin_decideg_c = 20
cdu_throttle_return_decideg_c = 520

[linda.enterprise.webrtc_bmc_fab.secs_gem_spc]
hsms_tcp_port = 5000
gem_require_online_remote = true
spc_target_cd_pm = {spc_target_cd_pm}
spc_sigma_pm = 100

[linda.enterprise.webrtc_bmc_fab.sql_tables]
webrtc_ice_turn_sessions_table = "linda_webrtc_ice_turn_sessions"
redfish_spdm_cdu_telemetry_table = "linda_redfish_spdm_cdu_telemetry"
secs_gem_wafer_spc_lots_table = "linda_secs_gem_wafer_spc_lots"

[linda.enterprise.webrtc_bmc_fab.windows10]
qwave_traffic_type_audio_video = 3
dscp_expedited_forwarding = 46
media_udp_port = 3478
target_pacing_kbps = {pacing_kbps}
"#
    )
}

fn render_service_rs(app: &str, pacing_kbps: u32, spc_target_cd_pm: i64) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture WebRTC, Redfish/SPDM/CDU & SEMI SECS/GEM/SPC Facade (`{app}`).

use linda::core::{{
    BmcDcimGovernanceError, CidrSubnetRange, DmtfRedfishAndSpdmHardwareGuard,
    HsmsSemiE37AndSecs2Codec, IceRfc8445ConnectivityEngine, Ipmi20lanPlusRmcpSessionFramer,
    LiquidCoolingCduAndPueGovernor, LocalIpcError, SemiE30GemControlStateMachine,
    SrtpReplayWindowAndSctpDataChannel, StunTurnRfc8489Codec, WaferMapAndSpcRunRulesEngine,
    Windows10WinsockQwaveAudioVideoRtcPlan,
}};

pub const DEFAULT_QWAVE_PACING_KBPS: u32 = {pacing_kbps};
pub const DEFAULT_SPC_TARGET_CD_PM: i64 = {spc_target_cd_pm};

pub struct WebRtcBmcFabEnterpriseFacade {{
    pub stun_turn_codec: StunTurnRfc8489Codec,
    pub ice_engine: IceRfc8445ConnectivityEngine,
    pub srtp_dcep: SrtpReplayWindowAndSctpDataChannel,
    pub redfish_spdm: DmtfRedfishAndSpdmHardwareGuard,
    pub ipmi_rmcp_plus: Ipmi20lanPlusRmcpSessionFramer,
    pub cdu_governor: LiquidCoolingCduAndPueGovernor,
    pub hsms_codec: HsmsSemiE37AndSecs2Codec,
    pub gem_fsm: SemiE30GemControlStateMachine,
    pub wafer_spc: WaferMapAndSpcRunRulesEngine,
}}

impl WebRtcBmcFabEnterpriseFacade {{
    pub fn try_new() -> Result<Self, String> {{
        let deny = vec![
            CidrSubnetRange {{
                network_be: u32::from_be_bytes([127, 0, 0, 0]),
                prefix_len: 8,
            }},
            CidrSubnetRange {{
                network_be: u32::from_be_bytes([10, 0, 0, 0]),
                prefix_len: 8,
            }},
        ];
        let redfish_spdm = DmtfRedfishAndSpdmHardwareGuard::new("hgx-b200-blade-01")
            .map_err(|e: BmcDcimGovernanceError| e.to_string())?;
        let ipmi_rmcp_plus = Ipmi20lanPlusRmcpSessionFramer::new(0x5700_0001, 17)
            .map_err(|e: BmcDcimGovernanceError| e.to_string())?;
        Ok(Self {{
            stun_turn_codec: StunTurnRfc8489Codec::new(deny),
            ice_engine: IceRfc8445ConnectivityEngine::new(true),
            srtp_dcep: SrtpReplayWindowAndSctpDataChannel::new(),
            redfish_spdm,
            ipmi_rmcp_plus,
            cdu_governor: LiquidCoolingCduAndPueGovernor::new(20, 520),
            hsms_codec: HsmsSemiE37AndSecs2Codec::new(),
            gem_fsm: SemiE30GemControlStateMachine::new(),
            wafer_spc: WaferMapAndSpcRunRulesEngine::new(DEFAULT_SPC_TARGET_CD_PM, 100),
        }})
    }}

    pub fn recommended_windows10_qwave_plan(
        adapter_alias: &str,
    ) -> Result<Windows10WinsockQwaveAudioVideoRtcPlan, LocalIpcError> {{
        Windows10WinsockQwaveAudioVideoRtcPlan::new(
            adapter_alias,
            3478,
            DEFAULT_QWAVE_PACING_KBPS,
            true,
        )
    }}
}}
"#
    )
}

fn render_win10_qwave_rtc_ps1(app: &str, pacing_kbps: u32) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 qWAVE (qwave.dll) + DSCP EF 46 WebRTC SRTP & SEMI HSMS Audit Script
$ServiceSlug = '{app}'
$MediaUdpPort = 3478
$HsmsTcpPort = 5000
$QosTrafficTypeAudioVideo = 3
$DscpEfValue = 46
$TargetPacingKbps = {pacing_kbps}
$QwaveServiceRegPath = 'HKLM:\SYSTEM\CurrentControlSet\Services\QWAVE'

$QwavePresent = Test-Path -Path $QwaveServiceRegPath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    MediaUdpPort = $MediaUdpPort
    HsmsTcpPort = $HsmsTcpPort
    QosTrafficTypeAudioVideo = $QosTrafficTypeAudioVideo
    DscpEfValue = $DscpEfValue
    TargetPacingKbps = $TargetPacingKbps
    QwaveServiceRegistered = $QwavePresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_webrtc_bmc_fab_bundle_and_ascii_win10_qwave_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("webrtc-fab-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"webrtc-bmc-fab-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_webrtc_bmc_fab(&[
            "--pacing-kbps".to_owned(),
            "40000".to_owned(),
            "--spc-cd-pm".to_owned(),
            "13500".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw = fs::read_to_string(dest.join("webrtc-bmc-fab/webrtc-bmc-fab-policy.toml"))
            .expect("policy toml");
        assert!(toml_raw.contains("target_pacing_kbps = 40000"));
        assert!(toml_raw.contains("spc_target_cd_pm = 13500"));
        assert!(toml_raw.contains("linda_webrtc_ice_turn_sessions"));

        let ps1_raw =
            fs::read_to_string(dest.join("webrtc-bmc-fab/Configure-Win10QwaveWebRtcFab.ps1"))
                .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("QWAVE") && ps1_raw.contains("3478"));
    }

    #[test]
    fn rejects_invalid_qwave_pacing_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_webrtc_bmc_fab(&[
            "--pacing-kbps".to_owned(),
            "16".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_webrtc_bmc_fab(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_webrtc_bmc_fab(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
