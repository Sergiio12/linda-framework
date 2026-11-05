//! Apache Arrow IPC (`ARROW1`), Parquet Split-Block Bloom Filter (`SBBF`) & Apache Iceberg v2
//! Optimistic Snapshot Catalog, XBRL 2.1 Linkbase Auditor / Basel III/IV `FRTB` (`97.5% ES`) &
//! `SA-CCR` (`1.4x EAD`) / EMIR Refit `UTI`, IETF RFC 9420 `MLS` `TreeKEM` / RFC 9458 `OHTTP` /
//! RFC 9576 `Privacy Pass`, and Windows 10 `StorNVMe` `IOCTL_STORAGE_PROTOCOL_COMMAND` (`0x002DD380`)
//! Generator (`cargo linda generate lakehouse-regtech-mls`).
//!
//! Emits:
//! 1. `lakehouse-regtech-mls/lakehouse-regtech-mls-policy.toml` — 64B Arrow IPC alignment,
//!    Parquet SBBF blocks, Iceberg v2 OCC lineage, FRTB 97.5% ES & EMIR LEI policy, MLS TreeKEM
//!    leaf bounds, and Windows 10 `StorNVMe` queue depth settings.
//! 2. `lakehouse-regtech-mls/lakehouse_regtech_mls_service.rs` — Clean Architecture zero-panic
//!    Rust facade wiring `ArrowIpcRecordBatchCodec`, `ParquetRowGroupPruner`,
//!    `IcebergV2SnapshotCatalog`, `XbrlCalculationLinkbaseVerifier`,
//!    `FrtbMarketAndSaCcrRiskEngine`, `EmirRefitUtiAndMifirGate`, `MlsRfc9420TreeKemGroup`,
//!    `Rfc9458ObliviousHttpRelayGuard`, `Rfc9576PrivacyPassRedemptionVerifier`, and
//!    `Windows10NvmeProtocolCommandPassthroughPlan`.
//! 3. `lakehouse-regtech-mls/Configure-Win10StorNvmeLakehouse.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 script auditing `StorNVMe` `IOCTL_STORAGE_PROTOCOL_COMMAND (0x002DD380)`
//!    and `0xC0000000` unbuffered DMA flags.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_MLS_GROUP_LEAVES: u32 = 256;
const DEFAULT_NVME_QUEUE_DEPTH: u16 = 256;

struct LakehouseRegtechMlsOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    mls_group_leaves: u32,
    nvme_queue_depth: u16,
    force: bool,
}

pub(super) fn generate_lakehouse_regtech_mls(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root)
            .unwrap_or_else(|| "linda-lakehouse-regtech-mls".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("lakehouse-regtech-mls"));

    let toml_path = target_dir.join("lakehouse-regtech-mls-policy.toml");
    let rust_path = target_dir.join("lakehouse_regtech_mls_service.rs");
    let ps1_path = target_dir.join("Configure-Win10StorNvmeLakehouse.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.mls_group_leaves, opts.nvme_queue_depth),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.mls_group_leaves, opts.nvme_queue_depth),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_stornvme_ps1(&app, opts.nvme_queue_depth),
        opts.force,
    )?;

    println!(
        "Generated Arrow/Parquet/Iceberg v2, XBRL/FRTB/EMIR Refit, RFC 9420 MLS/OHTTP/Privacy Pass & Win10 StorNVMe bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<LakehouseRegtechMlsOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut mls_group_leaves = DEFAULT_MLS_GROUP_LEAVES;
    let mut nvme_queue_depth = DEFAULT_NVME_QUEUE_DEPTH;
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
            "--mls-leaves" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--mls-leaves` requires a power-of-two u32"));
                };
                mls_group_leaves = val.parse::<u32>().map_err(|_| {
                    input_error("`--mls-leaves` must be a power-of-two u32 in 2..=4096")
                })?;
                if !(2..=4_096).contains(&mls_group_leaves) || !mls_group_leaves.is_power_of_two() {
                    return Err(input_error(
                        "`--mls-leaves` must be a power of two in 2..=4096",
                    ));
                }
            }
            "--nvme-qd" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--nvme-qd` requires a power-of-two u16"));
                };
                nvme_queue_depth = val.parse::<u16>().map_err(|_| {
                    input_error("`--nvme-qd` must be a power-of-two u16 in 16..=4096")
                })?;
                if !(16..=4_096).contains(&nvme_queue_depth) || !nvme_queue_depth.is_power_of_two()
                {
                    return Err(input_error(
                        "`--nvme-qd` must be a power of two in 16..=4096",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate lakehouse-regtech-mls` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(LakehouseRegtechMlsOptions {
        root,
        out_dir,
        app_name,
        mls_group_leaves,
        nvme_queue_depth,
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

fn render_policy_toml(app: &str, mls_group_leaves: u32, nvme_queue_depth: u16) -> String {
    format!(
        r#"# Linda Enterprise Arrow/Parquet/Iceberg v2, XBRL/FRTB/EMIR & RFC 9420 MLS/OHTTP Policy (`{app}`)

[linda.enterprise.lakehouse_regtech_mls]
enabled = true
arrow_batch_alignment_bytes = 64
parquet_bloom_blocks = 32
iceberg_format_version = 2
mls_max_group_leaves = {mls_group_leaves}

[linda.enterprise.lakehouse_regtech_mls.regtech_risk]
emir_reporting_lei = "959800LINDAESREG0019"
frtb_es_confidence_bps = 9750
basel_saccr_alpha_bps = 14000
enforce_xbrl_exact_i128 = true

[linda.enterprise.lakehouse_regtech_mls.mls_ohttp_privacy]
mls_ciphersuite_hex = "0x0003"
ohttp_hpke_kem_hex = "0x0020"
privacy_pass_token_type_hex = "0x0002"

[linda.enterprise.lakehouse_regtech_mls.sql_tables]
iceberg_snapshots_table = "linda_iceberg_v2_snapshots"
emir_xbrl_reports_table = "linda_emir_xbrl_regulatory_reports"
mls_group_epochs_table = "linda_mls_treekem_group_epochs"

[linda.enterprise.lakehouse_regtech_mls.windows10]
stornvme_ioctl_hex = "0x002DD380"
direct_write_through_flags_hex = "0xC0000000"
nvme_submission_queue_depth = {nvme_queue_depth}
disable_apst_idle_power = true
"#
    )
}

fn render_service_rs(app: &str, mls_group_leaves: u32, nvme_queue_depth: u16) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture Lakehouse, RegTech FRTB/EMIR & MLS/OHTTP Facade (`{app}`).

use linda::core::{{
    ArrowIpcRecordBatchCodec, EmirRefitUtiAndMifirGate, FrtbMarketAndSaCcrRiskEngine,
    IcebergV2SnapshotCatalog, LakehouseEngineError, LocalIpcError, MlsOhttpPrivacyError,
    MlsRfc9420TreeKemGroup, ParquetRowGroupPruner, Rfc9458ObliviousHttpRelayGuard,
    Rfc9576PrivacyPassRedemptionVerifier, Windows10NvmeProtocolCommandPassthroughPlan,
    XbrlCalculationLinkbaseVerifier, ARROW_DEFAULT_BUFFER_ALIGNMENT,
}};

pub const DEFAULT_MLS_GROUP_LEAVES: usize = {mls_group_leaves};
pub const DEFAULT_NVME_SUBMISSION_QUEUE_DEPTH: u16 = {nvme_queue_depth};

pub struct LakehouseRegtechMlsEnterpriseFacade {{
    pub arrow_codec: ArrowIpcRecordBatchCodec,
    pub parquet_pruner: ParquetRowGroupPruner,
    pub iceberg: IcebergV2SnapshotCatalog,
    pub xbrl: XbrlCalculationLinkbaseVerifier,
    pub frtb: FrtbMarketAndSaCcrRiskEngine,
    pub emir: EmirRefitUtiAndMifirGate,
    pub mls_group: MlsRfc9420TreeKemGroup,
    pub ohttp_guard: Rfc9458ObliviousHttpRelayGuard,
    pub privacy_pass: Rfc9576PrivacyPassRedemptionVerifier,
}}

impl LakehouseRegtechMlsEnterpriseFacade {{
    pub fn try_new(privacy_pass_secret: &[u8]) -> Result<Self, String> {{
        let arrow_codec = ArrowIpcRecordBatchCodec::new(ARROW_DEFAULT_BUFFER_ALIGNMENT)
            .map_err(|e: LakehouseEngineError| e.to_string())?;
        let parquet_pruner = ParquetRowGroupPruner::new(0, i64::MAX, 0, 32)
            .map_err(|e: LakehouseEngineError| e.to_string())?;
        let iceberg = IcebergV2SnapshotCatalog::new("lakehouse.trades_v2")
            .map_err(|e: LakehouseEngineError| e.to_string())?;
        let mls_group = MlsRfc9420TreeKemGroup::new("secops-mls-group", DEFAULT_MLS_GROUP_LEAVES)
            .map_err(|e: MlsOhttpPrivacyError| e.to_string())?;
        let privacy_pass = Rfc9576PrivacyPassRedemptionVerifier::new(privacy_pass_secret, 0x54)
            .map_err(|e: MlsOhttpPrivacyError| e.to_string())?;
        Ok(Self {{
            arrow_codec,
            parquet_pruner,
            iceberg,
            xbrl: XbrlCalculationLinkbaseVerifier::new(),
            frtb: FrtbMarketAndSaCcrRiskEngine,
            emir: EmirRefitUtiAndMifirGate::new(),
            mls_group,
            ohttp_guard: Rfc9458ObliviousHttpRelayGuard::new(),
            privacy_pass,
        }})
    }}

    pub fn recommended_windows10_stornvme_plan(
        volume_alias: &str,
    ) -> Result<Windows10NvmeProtocolCommandPassthroughPlan, LocalIpcError> {{
        Windows10NvmeProtocolCommandPassthroughPlan::new(
            volume_alias,
            1,
            DEFAULT_NVME_SUBMISSION_QUEUE_DEPTH,
            true,
        )
    }}
}}
"#
    )
}

fn render_win10_stornvme_ps1(app: &str, nvme_queue_depth: u16) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 StorNVMe IOCTL_STORAGE_PROTOCOL_COMMAND (0x002DD380) Lakehouse Audit Script
$ServiceSlug = '{app}'
$IoctlHex = '0x002DD380'
$ProtocolTypeNvme = 3
$DirectFlagsHex = '0xC0000000'
$SubmissionQueueDepth = {nvme_queue_depth}
$StorNvmeRegistryPath = 'HKLM:\SYSTEM\CurrentControlSet\Services\stornvme\Parameters\Device'

$StorNvmePresent = Test-Path -Path $StorNvmeRegistryPath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    IoctlHex = $IoctlHex
    ProtocolTypeNvme = $ProtocolTypeNvme
    DirectFlagsHex = $DirectFlagsHex
    SubmissionQueueDepth = $SubmissionQueueDepth
    StorNvmeParametersPresent = $StorNvmePresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_lakehouse_regtech_mls_bundle_and_ascii_win10_stornvme_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("lakehouse-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"lakehouse-regtech-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_lakehouse_regtech_mls(&[
            "--mls-leaves".to_owned(),
            "512".to_owned(),
            "--nvme-qd".to_owned(),
            "512".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw = fs::read_to_string(
            dest.join("lakehouse-regtech-mls/lakehouse-regtech-mls-policy.toml"),
        )
        .expect("policy toml");
        assert!(toml_raw.contains("mls_max_group_leaves = 512"));
        assert!(toml_raw.contains("nvme_submission_queue_depth = 512"));
        assert!(toml_raw.contains("linda_iceberg_v2_snapshots"));

        let ps1_raw = fs::read_to_string(
            dest.join("lakehouse-regtech-mls/Configure-Win10StorNvmeLakehouse.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("0x002DD380") && ps1_raw.contains("0xC0000000"));
    }

    #[test]
    fn rejects_non_power_of_two_nvme_queue_depth_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_lakehouse_regtech_mls(&[
            "--nvme-qd".to_owned(),
            "100".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_lakehouse_regtech_mls(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_lakehouse_regtech_mls(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
