//! Carrier BGP-4 Best-Path & Flap Dampening (`RFC 4271` / `RFC 2439`), `RPKI` ROV (`RFC 6811`) &
//! `IPFIX` (`RFC 7011`), Datacenter RDMA `RoCEv2` (`UDP/4791`) / `NVMe-oF/TCP` (`TP8000`) /
//! `CXL 3.0` Tiered Memory, EU `DORA` (`4h`/`72h`/`30d`) & `NIS2` (`24h`/`72h`/`30d`) / NIST
//! `OSCAL 1.1.2` / `CVSS v4.0`, and Windows 10 `NetworkDirect v2 (NDv2 / NDKPI)` RoCEv2
//! Generator (`cargo linda generate netsec-cxl-dora`).
//!
//! Emits:
//! 1. `netsec-cxl-dora/netsec-cxl-dora-policy.toml` — BGP-4 local ASN & RPKI ROV strict drop,
//!    RoCEv2 UDP/4791 + CXL 3.0 Tier-0 DDR5 page budget, EU DORA/NIS2 incident SLAs & OSCAL SSP,
//!    and Windows 10 `NDv2` `PFC Priority 3` settings.
//! 2. `netsec-cxl-dora/netsec_cxl_dora_service.rs` — Clean Architecture zero-panic Rust facade
//!    wiring `Bgp4BestPathAndFlapDampener`, `RpkiRovPrefixTable`, `IpfixRfc7011FlowCodec`,
//!    `RoceV2QueuePairEngine`, `NvmeOverFabricsTcpFramer`, `Cxl3TieredMemoryPlanner`,
//!    `DoraAndNis2IncidentEngine`, `NistOscal112AssessmentVerifier`, `CvssV40VectorScorer`, and
//!    `Windows10NetworkDirectNdkpiRdmaPlan`.
//! 3. `netsec-cxl-dora/Configure-Win10Ndv2RoceV2Rdma.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    script auditing `NetworkDirect v2 (ndproxy.sys)` `RoCEv2` (`UDP/4791`), `PFC Priority 3`,
//!    and `ND_ADAPTER_FLAG_IN_ORDER_DMA_SUPPORTED (0x00000001)`.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_LOCAL_BGP_ASN: u32 = 65_001;
const DEFAULT_NDV2_CQ_DEPTH: u32 = 4_096;

struct NetsecCxlDoraOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    local_bgp_asn: u32,
    ndv2_cq_depth: u32,
    force: bool,
}

pub(super) fn generate_netsec_cxl_dora(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-netsec-cxl-dora".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("netsec-cxl-dora"));

    let toml_path = target_dir.join("netsec-cxl-dora-policy.toml");
    let rust_path = target_dir.join("netsec_cxl_dora_service.rs");
    let ps1_path = target_dir.join("Configure-Win10Ndv2RoceV2Rdma.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.local_bgp_asn, opts.ndv2_cq_depth),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.local_bgp_asn, opts.ndv2_cq_depth),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_ndv2_rocev2_ps1(&app, opts.ndv2_cq_depth),
        opts.force,
    )?;

    println!(
        "Generated BGP-4/RPKI/IPFIX, RoCEv2/NVMe-oF/CXL 3.0, EU DORA/NIS2/OSCAL 1.1.2/CVSS v4.0 & Win10 NDv2 RDMA bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<NetsecCxlDoraOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut local_bgp_asn = DEFAULT_LOCAL_BGP_ASN;
    let mut ndv2_cq_depth = DEFAULT_NDV2_CQ_DEPTH;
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
            "--bgp-asn" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--bgp-asn` requires a 32-bit ASN"));
                };
                local_bgp_asn = val.parse::<u32>().map_err(|_| {
                    input_error("`--bgp-asn` must be a valid 32-bit ASN in 1..=4294967294")
                })?;
                if local_bgp_asn == 0 || local_bgp_asn == u32::MAX {
                    return Err(input_error(
                        "`--bgp-asn` must be in 1..=4294967294 (RFC 6793)",
                    ));
                }
            }
            "--ndv2-cq" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--ndv2-cq` requires a power-of-two u32"));
                };
                ndv2_cq_depth = val.parse::<u32>().map_err(|_| {
                    input_error("`--ndv2-cq` must be a power-of-two u32 in 64..=65536")
                })?;
                if !(64..=65_536).contains(&ndv2_cq_depth) || !ndv2_cq_depth.is_power_of_two() {
                    return Err(input_error(
                        "`--ndv2-cq` must be a power of two in 64..=65536",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate netsec-cxl-dora` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(NetsecCxlDoraOptions {
        root,
        out_dir,
        app_name,
        local_bgp_asn,
        ndv2_cq_depth,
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

fn render_policy_toml(app: &str, local_bgp_asn: u32, ndv2_cq_depth: u32) -> String {
    format!(
        r#"# Linda Enterprise BGP-4/RPKI/IPFIX, RoCEv2/NVMe-oF/CXL 3.0 & EU DORA/NIS2/OSCAL Policy (`{app}`)

[linda.enterprise.netsec_cxl_dora]
enabled = true
local_bgp_asn = {local_bgp_asn}
rpki_rov_drop_invalid = true
ipfix_version_hex = "0x000A"

[linda.enterprise.netsec_cxl_dora.rdma_cxl_fabric]
rocev2_udp_port = 4791
nvmeof_tcp_hdgst_ddgst_crc32c = true
cxl_ddr5_tier0_max_pages = 4096

[linda.enterprise.netsec_cxl_dora.dora_nis2_oscal]
dora_initial_report_sla_secs = 14400
nis2_early_warning_sla_secs = 86400
oscal_version = "1.1.2"
cvss_version = "4.0"

[linda.enterprise.netsec_cxl_dora.sql_tables]
rpki_vrp_entries_table = "linda_rpki_rov_vrp_entries"
cxl_nvmeof_allocations_table = "linda_cxl_nvmeof_tier_allocations"
dora_oscal_incidents_table = "linda_dora_nis2_oscal_incidents"

[linda.enterprise.netsec_cxl_dora.windows10]
ndv2_in_order_dma_flag_hex = "0x00000001"
rocev2_pfc_priority = 3
ndv2_completion_queue_depth = {ndv2_cq_depth}
enable_pfc_priority3_ecn = true
"#
    )
}

fn render_service_rs(app: &str, local_bgp_asn: u32, ndv2_cq_depth: u32) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture BGP/RPKI/IPFIX, RoCEv2/NVMe-oF/CXL 3.0 & DORA/OSCAL Facade (`{app}`).

use linda::core::{{
    Bgp4BestPathAndFlapDampener, BgpRpkiIpfixError, CvssV40VectorScorer, Cxl3TieredMemoryPlanner,
    DoraAndNis2IncidentEngine, IpfixRfc7011FlowCodec, LocalIpcError,
    NistOscal112AssessmentVerifier, NvmeOverFabricsTcpFramer, RdmaNvmeofCxlError,
    RoceV2QueuePairEngine, RpkiRovPrefixTable, Windows10NetworkDirectNdkpiRdmaPlan,
    ROCEV2_UDP_PORT,
}};

pub const DEFAULT_LOCAL_BGP_ASN: u32 = {local_bgp_asn};
pub const DEFAULT_NDV2_CQ_DEPTH: u32 = {ndv2_cq_depth};

pub struct NetsecCxlDoraEnterpriseFacade {{
    pub bgp_engine: Bgp4BestPathAndFlapDampener,
    pub rpki_table: RpkiRovPrefixTable,
    pub ipfix_codec: IpfixRfc7011FlowCodec,
    pub rocev2_qp: RoceV2QueuePairEngine,
    pub nvmeof_framer: NvmeOverFabricsTcpFramer,
    pub cxl_planner: Cxl3TieredMemoryPlanner,
    pub dora_engine: DoraAndNis2IncidentEngine,
    pub oscal_verifier: NistOscal112AssessmentVerifier,
    pub cvss_scorer: CvssV40VectorScorer,
}}

impl NetsecCxlDoraEnterpriseFacade {{
    pub fn try_new() -> Result<Self, String> {{
        let bgp_engine = Bgp4BestPathAndFlapDampener::new(DEFAULT_LOCAL_BGP_ASN, true)
            .map_err(|e: BgpRpkiIpfixError| e.to_string())?;
        let cxl_planner = Cxl3TieredMemoryPlanner::new(4_096, 4)
            .map_err(|e: RdmaNvmeofCxlError| e.to_string())?;
        Ok(Self {{
            bgp_engine,
            rpki_table: RpkiRovPrefixTable::new(),
            ipfix_codec: IpfixRfc7011FlowCodec::new(),
            rocev2_qp: RoceV2QueuePairEngine::new(0x0000_1001, u32::from(ROCEV2_UDP_PORT)),
            nvmeof_framer: NvmeOverFabricsTcpFramer,
            cxl_planner,
            dora_engine: DoraAndNis2IncidentEngine,
            oscal_verifier: NistOscal112AssessmentVerifier::new(),
            cvss_scorer: CvssV40VectorScorer,
        }})
    }}

    pub fn recommended_windows10_ndv2_rocev2_plan(
        adapter_alias: &str,
    ) -> Result<Windows10NetworkDirectNdkpiRdmaPlan, LocalIpcError> {{
        Windows10NetworkDirectNdkpiRdmaPlan::new(
            adapter_alias,
            DEFAULT_NDV2_CQ_DEPTH,
            256,
            true,
        )
    }}
}}
"#
    )
}

fn render_win10_ndv2_rocev2_ps1(app: &str, ndv2_cq_depth: u32) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 NetworkDirect v2 (NDv2 / NDKPI) RoCEv2 UDP/4791 + PFC Priority 3 Audit Script
$ServiceSlug = '{app}'
$RoceV2UdpPort = 4791
$NdInOrderDmaHex = '0x00000001'
$PfcPriority = 3
$CompletionQueueDepth = {ndv2_cq_depth}
$NdProxyServicePath = 'HKLM:\SYSTEM\CurrentControlSet\Services\ndproxy'

$NdProxyPresent = Test-Path -Path $NdProxyServicePath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    RoceV2UdpPort = $RoceV2UdpPort
    NdInOrderDmaHex = $NdInOrderDmaHex
    PfcPriority = $PfcPriority
    CompletionQueueDepth = $CompletionQueueDepth
    NdProxyServicePresent = $NdProxyPresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_netsec_cxl_dora_bundle_and_ascii_win10_ndv2_rocev2_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("netsec-cxl-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"netsec-cxl-dora-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_netsec_cxl_dora(&[
            "--bgp-asn".to_owned(),
            "65200".to_owned(),
            "--ndv2-cq".to_owned(),
            "8192".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw = fs::read_to_string(dest.join("netsec-cxl-dora/netsec-cxl-dora-policy.toml"))
            .expect("policy toml");
        assert!(toml_raw.contains("local_bgp_asn = 65200"));
        assert!(toml_raw.contains("ndv2_completion_queue_depth = 8192"));
        assert!(toml_raw.contains("linda_rpki_rov_vrp_entries"));

        let ps1_raw =
            fs::read_to_string(dest.join("netsec-cxl-dora/Configure-Win10Ndv2RoceV2Rdma.ps1"))
                .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("4791") && ps1_raw.contains("0x00000001"));
    }

    #[test]
    fn rejects_non_power_of_two_ndv2_cq_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_netsec_cxl_dora(&[
            "--ndv2-cq".to_owned(),
            "1000".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_netsec_cxl_dora(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_netsec_cxl_dora(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
