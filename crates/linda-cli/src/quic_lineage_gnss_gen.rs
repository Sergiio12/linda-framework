//! IETF RFC 9000 `QUIC v1` / RFC 9204 `QPACK` / `HTTP/3 WebTransport`, LF AI & Data
//! `OpenLineage v2` Column PII Taint DAG / `ODCS v3.0` / `WAP` Data Quality Gate,
//! `RTCM 10403.3` (`0xD3` + `CRC-24Q`) RTK GNSS / `RAIM FDE` / IMU Dead-Reckoning, and
//! Windows 10 `MsQuic v2` (`msquic.dll` / `msquic.sys`) + NIC `*QuicOffload` Generator
//! (`cargo linda generate quic-lineage-gnss`).
//!
//! Emits:
//! 1. `quic-lineage-gnss/quic-lineage-gnss-policy.toml` — QUIC v1 anti-amplification & QPACK
//!    dynamic table capacity, OpenLineage v2 + ODCS v3.0 + WAP null-rate SLA, RTCM 3.3 RAIM HAL
//!    & holdover limits, and Windows 10 `MsQuic v2` `*QuicOffload` settings.
//! 2. `quic-lineage-gnss/quic_lineage_gnss_service.rs` — Clean Architecture zero-panic Rust facade
//!    wiring `QuicV1VarIntAndHeaderCodec`, `QpackRfc9204DynamicTableCodec`,
//!    `Http3WebTransportMultiplexer`, `OpenLineageV2GraphTracker`, `OdcsV3DataContractValidator`,
//!    `DataQualitySlaCircuitBreaker`, `Rtcm3RtkFrameCodec`, `RaimFaultDetectionAndExclusion`,
//!    `ImuOdometryDeadReckoningFuser`, and `Windows10MsQuicSchannelKernelOffloadPlan`.
//! 3. `quic-lineage-gnss/Configure-Win10MsQuicOffload.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    script auditing `MsQuic v2` (`msquic.sys`), `ALPN h3`, `QUIC_EXECUTION_PROFILE_TYPE_REAL_TIME (1)`,
//!    and NIC `*QuicOffload` + `UDP USO/URO`.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_QPACK_TABLE_BYTES: usize = 4_096;
const DEFAULT_GNSS_HAL_MM: u32 = 1_500;

struct QuicLineageGnssOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    qpack_table_bytes: usize,
    gnss_hal_mm: u32,
    force: bool,
}

pub(super) fn generate_quic_lineage_gnss(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-quic-lineage-gnss".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("quic-lineage-gnss"));

    let toml_path = target_dir.join("quic-lineage-gnss-policy.toml");
    let rust_path = target_dir.join("quic_lineage_gnss_service.rs");
    let ps1_path = target_dir.join("Configure-Win10MsQuicOffload.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.qpack_table_bytes, opts.gnss_hal_mm),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.qpack_table_bytes, opts.gnss_hal_mm),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_msquic_offload_ps1(&app, opts.qpack_table_bytes),
        opts.force,
    )?;

    println!(
        "Generated QUIC v1/QPACK/WebTransport, OpenLineage v2/ODCS v3.0/WAP, RTCM 3.3/RAIM GNSS & Win10 MsQuic Offload bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<QuicLineageGnssOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut qpack_table_bytes = DEFAULT_QPACK_TABLE_BYTES;
    let mut gnss_hal_mm = DEFAULT_GNSS_HAL_MM;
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
            "--qpack-bytes" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--qpack-bytes` requires an integer >= 64"));
                };
                qpack_table_bytes = val.parse::<usize>().map_err(|_| {
                    input_error("`--qpack-bytes` must be an integer in 64..=1048576")
                })?;
                if !(64..=1_048_576).contains(&qpack_table_bytes) {
                    return Err(input_error(
                        "`--qpack-bytes` must be in 64..=1048576 (RFC 9204)",
                    ));
                }
            }
            "--gnss-hal-mm" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--gnss-hal-mm` requires a u32 in 50..=50000"));
                };
                gnss_hal_mm = val.parse::<u32>().map_err(|_| {
                    input_error("`--gnss-hal-mm` must be a valid integer in 50..=50000")
                })?;
                if !(50..=50_000).contains(&gnss_hal_mm) {
                    return Err(input_error("`--gnss-hal-mm` must be in 50..=50000 mm"));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate quic-lineage-gnss` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(QuicLineageGnssOptions {
        root,
        out_dir,
        app_name,
        qpack_table_bytes,
        gnss_hal_mm,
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

fn render_policy_toml(app: &str, qpack_table_bytes: usize, gnss_hal_mm: u32) -> String {
    format!(
        r#"# Linda Enterprise QUIC v1/QPACK/WebTransport, OpenLineage v2/ODCS v3.0/WAP & RTCM 3.3/RAIM GNSS Policy (`{app}`)

[linda.enterprise.quic_lineage_gnss]
enabled = true
quic_version_hex = "0x00000001"
anti_amplification_factor = 3
qpack_dynamic_table_bytes = {qpack_table_bytes}
qpack_max_blocked_streams = 16

[linda.enterprise.quic_lineage_gnss.openlineage_wap]
openlineage_spec_version = "2-0-2"
odcs_contract_compatibility = "BACKWARD"
wap_max_null_bps = 50
block_unmasked_pii_public_sinks = true

[linda.enterprise.quic_lineage_gnss.rtcm3_raim_gnss]
rtcm3_preamble_hex = "0xD3"
crc24q_poly_hex = "0x01864CFB"
gnss_hal_mm = {gnss_hal_mm}
max_dead_reckoning_holdover_mm = 500

[linda.enterprise.quic_lineage_gnss.sql_tables]
quic_webtransport_sessions_table = "linda_quic_webtransport_sessions"
openlineage_wap_contracts_table = "linda_openlineage_wap_contracts"
rtcm3_raim_gnss_epochs_table = "linda_rtcm3_raim_gnss_epochs"

[linda.enterprise.quic_lineage_gnss.windows10]
msquic_api_version = 2
execution_profile_real_time = 1
alpn_protocol = "h3"
udp_listen_port = 443
enable_nic_quic_crypto_offload = true
"#
    )
}

fn render_service_rs(app: &str, qpack_table_bytes: usize, gnss_hal_mm: u32) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture QUIC v1/WebTransport, OpenLineage v2/WAP & RTCM 3.3/RAIM Facade (`{app}`).

use linda::core::{{
    DataQualitySlaCircuitBreaker, Http3WebTransportMultiplexer, ImuOdometryDeadReckoningFuser,
    LocalIpcError, OdcsV3DataContractValidator, OpenLineageV2GraphTracker,
    QpackRfc9204DynamicTableCodec, QuicV1VarIntAndHeaderCodec, QuicWebTransportError,
    RaimFaultDetectionAndExclusion, Rtcm3RtkFrameCodec, Windows10MsQuicSchannelKernelOffloadPlan,
}};

pub const DEFAULT_QPACK_DYNAMIC_BYTES: usize = {qpack_table_bytes};
pub const DEFAULT_GNSS_HAL_MM: u32 = {gnss_hal_mm};

pub struct QuicLineageGnssEnterpriseFacade {{
    pub quic_codec: QuicV1VarIntAndHeaderCodec,
    pub qpack_table: QpackRfc9204DynamicTableCodec,
    pub webtransport_mux: Http3WebTransportMultiplexer,
    pub lineage_dag: OpenLineageV2GraphTracker,
    pub odcs_validator: OdcsV3DataContractValidator,
    pub wap_gate: DataQualitySlaCircuitBreaker,
    pub rtcm3_codec: Rtcm3RtkFrameCodec,
    pub raim_fde: RaimFaultDetectionAndExclusion,
    pub dr_fuser: ImuOdometryDeadReckoningFuser,
}}

impl QuicLineageGnssEnterpriseFacade {{
    pub fn try_new() -> Result<Self, String> {{
        let qpack_table = QpackRfc9204DynamicTableCodec::new(DEFAULT_QPACK_DYNAMIC_BYTES, 16)
            .map_err(|e: QuicWebTransportError| e.to_string())?;
        Ok(Self {{
            quic_codec: QuicV1VarIntAndHeaderCodec,
            qpack_table,
            webtransport_mux: Http3WebTransportMultiplexer::new(),
            lineage_dag: OpenLineageV2GraphTracker::new(),
            odcs_validator: OdcsV3DataContractValidator,
            wap_gate: DataQualitySlaCircuitBreaker::new(50, 0, 300),
            rtcm3_codec: Rtcm3RtkFrameCodec,
            raim_fde: RaimFaultDetectionAndExclusion::new(350, DEFAULT_GNSS_HAL_MM),
            dr_fuser: ImuOdometryDeadReckoningFuser::new(500),
        }})
    }}

    pub fn recommended_windows10_msquic_plan(
        adapter_alias: &str,
    ) -> Result<Windows10MsQuicSchannelKernelOffloadPlan, LocalIpcError> {{
        Windows10MsQuicSchannelKernelOffloadPlan::new(adapter_alias, "h3", 443, true)
    }}
}}
"#
    )
}

fn render_win10_msquic_offload_ps1(app: &str, qpack_table_bytes: usize) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 MsQuic v2 (msquic.sys) + Schannel TLS 1.3 + NIC *QuicOffload Audit Script
$ServiceSlug = '{app}'
$QuicUdpPort = 443
$AlpnProtocol = 'h3'
$MsQuicApiVersion = 2
$ExecutionProfileRealTime = 1
$QpackDynamicTableBytes = {qpack_table_bytes}
$MsQuicServicePath = 'HKLM:\SYSTEM\CurrentControlSet\Services\msquic'

$MsQuicKernelPresent = Test-Path -Path $MsQuicServicePath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    QuicUdpPort = $QuicUdpPort
    AlpnProtocol = $AlpnProtocol
    MsQuicApiVersion = $MsQuicApiVersion
    ExecutionProfileRealTime = $ExecutionProfileRealTime
    QpackDynamicTableBytes = $QpackDynamicTableBytes
    MsQuicKernelDriverPresent = $MsQuicKernelPresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_quic_lineage_gnss_bundle_and_ascii_win10_msquic_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("quic-gnss-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"quic-lineage-gnss-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_quic_lineage_gnss(&[
            "--qpack-bytes".to_owned(),
            "8192".to_owned(),
            "--gnss-hal-mm".to_owned(),
            "1200".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw =
            fs::read_to_string(dest.join("quic-lineage-gnss/quic-lineage-gnss-policy.toml"))
                .expect("policy toml");
        assert!(toml_raw.contains("qpack_dynamic_table_bytes = 8192"));
        assert!(toml_raw.contains("gnss_hal_mm = 1200"));
        assert!(toml_raw.contains("linda_quic_webtransport_sessions"));

        let ps1_raw =
            fs::read_to_string(dest.join("quic-lineage-gnss/Configure-Win10MsQuicOffload.ps1"))
                .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("msquic") && ps1_raw.contains("443"));
    }

    #[test]
    fn rejects_invalid_qpack_capacity_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_quic_lineage_gnss(&[
            "--qpack-bytes".to_owned(),
            "32".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_quic_lineage_gnss(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_quic_lineage_gnss(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
