//! 3GPP 5G Standalone (`S-NSSAI` SBA Slicing, `NAS-5GS` Security & GSMA `CAMARA QoD`),
//! OGC `WKB` / `RFC 7946 GeoJSON` / Order-16 Hilbert Spatial Geofencing & `ISO 11783 ISOBUS`,
//! Zero-Knowledge Multiplicative Pedersen Commitments + 16-Bit `OR`-Sigma Range Proofs +
//! Nullifier Ledger (`FATF IVMS101`), and Windows 10 `AF_HYPERV (34)` + `ENCLAVE_TYPE_VBS`
//! Generator (`cargo linda generate telco-spatial-zk`).
//!
//! Emits:
//! 1. `telco-spatial-zk/telco-spatial-zk-policy.toml` — URLLC S-NSSAI GBR quotas, `NAS-5GS`
//!    anti-replay & SUCI policy, Hilbert order-16 / ISOBUS VRA bounds, ZK Pedersen M_61 range
//!    policy, and Windows 10 Hyper-V VTL1 enclave settings.
//! 2. `telco-spatial-zk/telco_spatial_zk_service.rs` — Clean Architecture zero-panic Rust
//!    facade wiring `SbaNrfSliceAdmissionEngine`, `Nas5gsCountSecurityEngine`,
//!    `CamaraQodSessionManager`, `OgcWkbAndRfc7946SpatialCodec`, `HilbertSpatialIndexEngine`,
//!    `Iso11783IsobusTelemetryCodec`, `PedersenConfidentialBalanceEngine`,
//!    `ConfidentialNullifierRegistry`, and `Windows10HyperVEnclaveSocketHvsockPlan`.
//! 3. `telco-spatial-zk/Configure-Win10HvSocketVbsEnclave.ps1` — 100% ASCII Windows 10 PowerShell
//!    5.1 script auditing `AF_HYPERV (34)` GuestCommunicationServices and `ENCLAVE_TYPE_VBS (0x00000010)`.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_URLLC_MAX_SESSIONS: u32 = 2_048;
const DEFAULT_ENCLAVE_MEMORY_MB: u32 = 128;

struct TelcoSpatialZkOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    urllc_max_sessions: u32,
    enclave_memory_mb: u32,
    force: bool,
}

pub(super) fn generate_telco_spatial_zk(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-telco-spatial-zk".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("telco-spatial-zk"));

    let toml_path = target_dir.join("telco-spatial-zk-policy.toml");
    let rust_path = target_dir.join("telco_spatial_zk_service.rs");
    let ps1_path = target_dir.join("Configure-Win10HvSocketVbsEnclave.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.urllc_max_sessions, opts.enclave_memory_mb),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.urllc_max_sessions, opts.enclave_memory_mb),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_hvsocket_vbs_ps1(&app, opts.enclave_memory_mb),
        opts.force,
    )?;

    println!(
        "Generated 3GPP 5G SA Slicing/CAMARA QoD, OGC WKB/Hilbert/ISOBUS, ZK Pedersen Ledger & Win10 HvSocket/VBS bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<TelcoSpatialZkOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut urllc_max_sessions = DEFAULT_URLLC_MAX_SESSIONS;
    let mut enclave_memory_mb = DEFAULT_ENCLAVE_MEMORY_MB;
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
            "--urllc-sessions" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--urllc-sessions` requires a positive u32"));
                };
                urllc_max_sessions = val
                    .parse::<u32>()
                    .map_err(|_| input_error("`--urllc-sessions` must be u32 in 1..=1048576"))?;
                if !(1..=1_048_576).contains(&urllc_max_sessions) {
                    return Err(input_error("`--urllc-sessions` must be in 1..=1048576"));
                }
            }
            "--enclave-mb" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--enclave-mb` requires u32 in 16..=4096"));
                };
                enclave_memory_mb = val
                    .parse::<u32>()
                    .map_err(|_| input_error("`--enclave-mb` must be u32 in 16..=4096"))?;
                if !(16..=4_096).contains(&enclave_memory_mb) {
                    return Err(input_error("`--enclave-mb` must be in 16..=4096"));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate telco-spatial-zk` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(TelcoSpatialZkOptions {
        root,
        out_dir,
        app_name,
        urllc_max_sessions,
        enclave_memory_mb,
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

fn render_policy_toml(app: &str, urllc_max_sessions: u32, enclave_memory_mb: u32) -> String {
    format!(
        r#"# Linda Enterprise 5G SA Slicing, Spatial Hilbert/ISOBUS & ZK Confidential Ledger Policy (`{app}`)

[linda.enterprise.telco_spatial_zk]
enabled = true
urllc_snssai = "2-010203"
urllc_slice_max_sessions = {urllc_max_sessions}
urllc_slice_max_gbr_kbps = 25000000
require_suci_concealment = true
camara_qod_default_profile = "QOS_E"

[linda.enterprise.telco_spatial_zk.spatial_isobus]
enforce_rfc7946_ccw_winding = true
hilbert_curve_order = 16
isobus_tc_pgn_hex = "0x00CB00"
min_vra_rate_ml_ha = 50000
max_vra_rate_ml_ha = 250000

[linda.enterprise.telco_spatial_zk.zk_confidential]
pedersen_field = "M_61 (2^61 - 1)"
range_proof_bits = 16
require_ivms101_viewing_tag = true

[linda.enterprise.telco_spatial_zk.sql_tables]
slice_sessions_table = "linda_5g_snssai_slice_sessions"
spatial_geofences_table = "linda_spatial_hilbert_geofences"
zk_nullifiers_table = "linda_zk_confidential_nullifiers"

[linda.enterprise.telco_spatial_zk.windows10]
af_hyperv = 34
enclave_type_vbs_hex = "0x00000010"
enclave_memory_mb = {enclave_memory_mb}
high_vtl_target = true
"#
    )
}

fn render_service_rs(app: &str, urllc_max_sessions: u32, enclave_memory_mb: u32) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture 5G SA Slicing, Spatial Hilbert/ISOBUS & ZK Ledger Facade (`{app}`).

use linda::core::{{
    CamaraQodSessionManager, ConfidentialNullifierRegistry, HilbertSpatialIndexEngine,
    Iso11783IsobusTelemetryCodec, LocalIpcError, Nas5gsCountSecurityEngine,
    OgcWkbAndRfc7946SpatialCodec, PedersenConfidentialBalanceEngine, SbaNrfSliceAdmissionEngine,
    SnssaiSliceId, Telco5gSaSliceError, Windows10HyperVEnclaveSocketHvsockPlan,
}};

pub const DEFAULT_URLLC_MAX_SESSIONS: u32 = {urllc_max_sessions};
pub const DEFAULT_ENCLAVE_MEMORY_MB: u32 = {enclave_memory_mb};

pub struct TelcoSpatialZkEnterpriseFacade {{
    pub nrf: SbaNrfSliceAdmissionEngine,
    pub nas: Nas5gsCountSecurityEngine,
    pub qod: CamaraQodSessionManager,
    pub wkb: OgcWkbAndRfc7946SpatialCodec,
    pub hilbert: HilbertSpatialIndexEngine,
    pub isobus: Iso11783IsobusTelemetryCodec,
    pub pedersen: PedersenConfidentialBalanceEngine,
    pub nullifiers: ConfidentialNullifierRegistry,
}}

impl TelcoSpatialZkEnterpriseFacade {{
    pub fn try_new(nas_integrity_secret: &[u8]) -> Result<Self, String> {{
        let mut nrf = SbaNrfSliceAdmissionEngine::new();
        let urllc = SnssaiSliceId::new(2, Some(0x010203))
            .map_err(|e: Telco5gSaSliceError| e.to_string())?;
        nrf.register_slice(urllc, DEFAULT_URLLC_MAX_SESSIONS, 25_000_000)
            .map_err(|e: Telco5gSaSliceError| e.to_string())?;
        let nas = Nas5gsCountSecurityEngine::new(nas_integrity_secret)
            .map_err(|e: Telco5gSaSliceError| e.to_string())?;
        Ok(Self {{
            nrf,
            nas,
            qod: CamaraQodSessionManager::new(),
            wkb: OgcWkbAndRfc7946SpatialCodec,
            hilbert: HilbertSpatialIndexEngine,
            isobus: Iso11783IsobusTelemetryCodec,
            pedersen: PedersenConfidentialBalanceEngine::new(),
            nullifiers: ConfidentialNullifierRegistry::new(),
        }})
    }}

    pub fn recommended_windows10_hvsocket_vbs_plan(
        enclave_service_name: &str,
    ) -> Result<Windows10HyperVEnclaveSocketHvsockPlan, LocalIpcError> {{
        Windows10HyperVEnclaveSocketHvsockPlan::new(
            enclave_service_name,
            DEFAULT_ENCLAVE_MEMORY_MB,
            2_500,
            true,
        )
    }}
}}
"#
    )
}

fn render_win10_hvsocket_vbs_ps1(app: &str, enclave_memory_mb: u32) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 AF_HYPERV (34) + ENCLAVE_TYPE_VBS (0x00000010) Audit Script
$ServiceSlug = '{app}'
$AfHyperV = 34
$HvSocketHighVtlOpt = 8
$EnclaveTypeVbsHex = '0x00000010'
$EnclaveMemoryMb = {enclave_memory_mb}
$GcsRegistryPath = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Virtualization\GuestCommunicationServices'

$GcsPresent = Test-Path -Path $GcsRegistryPath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    AfHyperV = $AfHyperV
    HvSocketHighVtlOpt = $HvSocketHighVtlOpt
    EnclaveTypeVbsHex = $EnclaveTypeVbsHex
    EnclaveMemoryMb = $EnclaveMemoryMb
    GuestCommunicationServicesPresent = $GcsPresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_telco_spatial_zk_bundle_and_ascii_win10_hvsocket_vbs_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("telco-zk-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"telco-5g-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_telco_spatial_zk(&[
            "--urllc-sessions".to_owned(),
            "4096".to_owned(),
            "--enclave-mb".to_owned(),
            "256".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw =
            fs::read_to_string(dest.join("telco-spatial-zk/telco-spatial-zk-policy.toml"))
                .expect("policy toml");
        assert!(toml_raw.contains("urllc_slice_max_sessions = 4096"));
        assert!(toml_raw.contains("enclave_memory_mb = 256"));
        assert!(toml_raw.contains("linda_5g_snssai_slice_sessions"));

        let ps1_raw =
            fs::read_to_string(dest.join("telco-spatial-zk/Configure-Win10HvSocketVbsEnclave.ps1"))
                .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("$AfHyperV = 34") && ps1_raw.contains("0x00000010"));
    }

    #[test]
    fn rejects_invalid_enclave_mb_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_telco_spatial_zk(&[
            "--enclave-mb".to_owned(),
            "4".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_telco_spatial_zk(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_telco_spatial_zk(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
