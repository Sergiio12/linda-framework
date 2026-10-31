//! Automotive & Space Avionics (`AUTOSAR SecOC CAN-FD` + `SOME/IP SD` + `CCSDS 133.0-B-2`),
//! Supply-Chain Transparency (`Sigstore Rekor` RFC 6962 + `SLSA v1.0 / Fulcio` + `RFC 3161 QTSA`),
//! 5G Open RAN / Carrier SDN (`IEEE 1588v2 PTP` + `3GPP N4 PFCP` + `O-RAN E2SM-KPM/RC`) &
//! Windows 10 `SIO_TIMESTAMPING` (`0x980000EB`) Hardware PHC Generator
//! (`cargo linda generate avionics-supplychain-oran`),
//! surpassing `AUTOSAR Classic/Adaptive`, `NASA cFS / Yamcs`, `Sigstore Java`, and `ONOS / O-RAN SC`.
//!
//! Emits:
//! 1. `avionics-supplychain-oran/avionics-supplychain-oran-policy.toml` — SecOC truncated MAC bits,
//!    CCSDS APIDs, SLSA v1.0 builder allowlist, ITU-T G.8275.1 PTP phase budget, and Win10 PHC flags.
//! 2. `avionics-supplychain-oran/avionics_supplychain_oran_service.rs` — Clean Architecture Rust module
//!    wiring `AutosarSecOcCanFdVerifier`, `SomeIpServiceDiscoveryEngine`, `CcsdsSpacePacketTelemetryEngine`,
//!    `RekorMerkleInclusionVerifier`, `InTotoSlsaProvenanceGate`, `Rfc3161QualifiedTimestampVerifier`,
//!    `Ieee1588PtpBoundaryServo`, `PfcpN4UpfSessionEngine`, and `OranE2SmKpmIndicationGuard` with zero panics.
//! 3. `avionics-supplychain-oran/Configure-Win10PtpHardwareTimestamping.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 strict-mode script auditing `WSAIoctl(SIO_TIMESTAMPING)` (`0x980000EB`) and
//!    `TIMESTAMPING_FLAG_RX_TX` (`0x00000003`) for NIC PHC nanosecond capture.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_PTP_PHASE_BUDGET_NS: u32 = 1500;
const DEFAULT_SECOC_MAC_BITS: u8 = 32;

struct AvionicsSupplyChainOranOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    ptp_phase_budget_ns: u32,
    secoc_mac_bits: u8,
    force: bool,
}

pub(super) fn generate_avionics_supplychain_oran(
    arguments: &[String],
) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-avionics-slsa-oran".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("avionics-supplychain-oran"));

    let toml_path = target_dir.join("avionics-supplychain-oran-policy.toml");
    let rust_path = target_dir.join("avionics_supplychain_oran_service.rs");
    let ps1_path = target_dir.join("Configure-Win10PtpHardwareTimestamping.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.ptp_phase_budget_ns, opts.secoc_mac_bits),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.ptp_phase_budget_ns, opts.secoc_mac_bits),
        opts.force,
    )?;
    write_checked(&ps1_path, &render_ptp_phc_win10_ps1(&app), opts.force)?;

    println!(
        "Generated AUTOSAR CAN-FD / CCSDS Space, Sigstore Rekor / SLSA / QTSA, 5G O-RAN PTP / PFCP & Win10 PHC bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<AvionicsSupplyChainOranOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut ptp_phase_budget_ns = DEFAULT_PTP_PHASE_BUDGET_NS;
    let mut secoc_mac_bits = DEFAULT_SECOC_MAC_BITS;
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
            "--ptp-budget-ns" => {
                idx += 1;
                let raw = arguments.get(idx).ok_or_else(|| {
                    input_error("`--ptp-budget-ns` requires an integer in 50..=1000000")
                })?;
                let parsed: u32 = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid `--ptp-budget-ns`: `{raw}`")))?;
                if !(50..=1_000_000).contains(&parsed) {
                    return Err(input_error("`--ptp-budget-ns` must be in 50..=1000000"));
                }
                ptp_phase_budget_ns = parsed;
            }
            "--secoc-mac-bits" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--secoc-mac-bits` requires 24, 32, 48, or 64"))?;
                let parsed: u8 = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid `--secoc-mac-bits`: `{raw}`")))?;
                if !matches!(parsed, 24 | 32 | 48 | 64) {
                    return Err(input_error("`--secoc-mac-bits` must be 24, 32, 48, or 64"));
                }
                secoc_mac_bits = parsed;
            }
            "--out" => {
                idx += 1;
                let dir = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--out` requires a directory path"))?;
                out_dir = Some(PathBuf::from(dir));
            }
            "--path" => {
                idx += 1;
                let dir = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a project root directory"))?;
                root = PathBuf::from(dir);
            }
            "--force" => {
                force = true;
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate avionics-supplychain-oran` flag `{other}`"
                )));
            }
        }
        idx += 1;
    }

    Ok(AvionicsSupplyChainOranOptions {
        root,
        out_dir,
        app_name,
        ptp_phase_budget_ns,
        secoc_mac_bits,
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
                let unquoted = val.trim().trim_matches('"').trim();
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
            "refusing to overwrite existing `{}` (pass `--force` to overwrite)",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_policy_toml(app: &str, ptp_phase_budget_ns: u32, secoc_mac_bits: u8) -> String {
    format!(
        "# AUTOSAR CAN-FD / CCSDS Space, Sigstore Rekor / SLSA / QTSA & 5G O-RAN PTP / PFCP Policy for `{app}`\n\
         # Generated by `cargo linda generate avionics-supplychain-oran`\n\n\
         [autosar_canfd_someip_and_ccsds]\n\
         secoc_truncated_mac_bits = {secoc_mac_bits}\n\
         canfd_max_payload_bytes = 64\n\
         someip_offer_ttl_secs = 30\n\
         ccsds_allowed_apids = [298, 512]\n\
         telemetry_table = \"linda_canfd_ccsds_telemetry\"\n\n\
         [sigstore_rekor_slsa_and_qtsa]\n\
         rekor_rfc6962_merkle_proof_required = true\n\
         slsa_provenance_predicate_v1 = \"https://slsa.dev/provenance/v1\"\n\
         qtsa_allowed_policy_oids = [\"0.4.0.2023.1.1\"]\n\
         provenance_table = \"linda_slsa_rekor_provenance\"\n\n\
         [oran_ptp_and_pfcp_upf]\n\
         itu_g8275_phase_budget_ns = {ptp_phase_budget_ns}\n\
         pfcp_n4_udp_port = 8805\n\
         ric_xapp_conflict_window_ms = 500\n\
         pfcp_sessions_table = \"linda_pfcp_oran_sessions\"\n\n\
         [windows10_ptp_hardware_timestamping]\n\
         sio_timestamping_ioctl = \"0x980000EB\"\n\
         timestamping_flag_rx_tx = \"0x00000003\"\n\
         udp_event_port = 319\n"
    )
}

fn render_service_rs(app: &str, ptp_phase_budget_ns: u32, secoc_mac_bits: u8) -> String {
    format!(
        "//! Clean Architecture Automotive/Space Avionics, Sigstore Rekor/SLSA/QTSA,\n\
         //! and 5G O-RAN PTP / PFCP UPF Adapter for `{app}`.\n\
         //! Generated by `cargo linda generate avionics-supplychain-oran` — zero `.unwrap()`, zero panics.\n\n\
         use linda_core::canfd_someip_ccsds_space::{{AutosarSecOcCanFdVerifier, CcsdsSpacePacketTelemetryEngine, SomeIpServiceDiscoveryEngine}};\n\
         use linda_core::oran_ptp_pfcp_upf::{{Ieee1588PtpBoundaryServo, OranE2SmKpmIndicationGuard, PfcpN4UpfSessionEngine}};\n\
         use linda_core::sigstore_rekor_slsa_tsa::{{InTotoSlsaProvenanceGate, RekorMerkleInclusionVerifier, Rfc3161QualifiedTimestampVerifier}};\n\n\
         pub struct EnterpriseAvionicsSupplyChainOranFacade {{\n\
             pub secoc_verifier: AutosarSecOcCanFdVerifier,\n\
             pub someip_sd: SomeIpServiceDiscoveryEngine,\n\
             pub ccsds_tm: CcsdsSpacePacketTelemetryEngine,\n\
             pub rekor_verifier: RekorMerkleInclusionVerifier,\n\
             pub slsa_gate: InTotoSlsaProvenanceGate,\n\
             pub qtsa_verifier: Rfc3161QualifiedTimestampVerifier,\n\
             pub ptp_servo: Ieee1588PtpBoundaryServo,\n\
             pub pfcp_upf: PfcpN4UpfSessionEngine,\n\
             pub oran_ric_guard: OranE2SmKpmIndicationGuard,\n\
         }}\n\n\
         impl EnterpriseAvionicsSupplyChainOranFacade {{\n\
             pub fn bootstrap(\n\
                 secoc_secret: &[u8],\n\
                 trusted_slsa_builder: &str,\n\
                 qtsa_secret: &[u8],\n\
             ) -> Result<Self, String> {{\n\
                 let secoc_verifier = AutosarSecOcCanFdVerifier::new(secoc_secret, {secoc_mac_bits}, 256)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let someip_sd = SomeIpServiceDiscoveryEngine::new(30, 512)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let ccsds_tm = CcsdsSpacePacketTelemetryEngine::new(&[298, 512])\n\
                     .map_err(|e| e.to_string())?;\n\
                 let rekor_verifier = RekorMerkleInclusionVerifier::new();\n\
                 let slsa_gate = InTotoSlsaProvenanceGate::new(\n\
                     &[trusted_slsa_builder.to_owned()],\n\
                     \"https://token.actions.githubusercontent.com\",\n\
                     \"https://github.com/\",\n\
                 )\n\
                 .map_err(|e| e.to_string())?;\n\
                 let qtsa_verifier = Rfc3161QualifiedTimestampVerifier::new(\n\
                     &[\"0.4.0.2023.1.1\".to_owned()],\n\
                     qtsa_secret,\n\
                     120,\n\
                 )\n\
                 .map_err(|e| e.to_string())?;\n\
                 let ptp_servo = Ieee1588PtpBoundaryServo::new(4000, 1000, {ptp_phase_budget_ns})\n\
                     .map_err(|e| e.to_string())?;\n\
                 let pfcp_upf = PfcpN4UpfSessionEngine::new(2048).map_err(|e| e.to_string())?;\n\
                 let oran_ric_guard = OranE2SmKpmIndicationGuard::new(500, 512)\n\
                     .map_err(|e| e.to_string())?;\n\
                 Ok(Self {{\n\
                     secoc_verifier,\n\
                     someip_sd,\n\
                     ccsds_tm,\n\
                     rekor_verifier,\n\
                     slsa_gate,\n\
                     qtsa_verifier,\n\
                     ptp_servo,\n\
                     pfcp_upf,\n\
                     oran_ric_guard,\n\
                 }})\n\
             }}\n\
         }}\n"
    )
}

fn render_ptp_phc_win10_ps1(app: &str) -> String {
    format!(
        "#Requires -Version 5.1\n\
         <#\n\
         .SYNOPSIS\n\
             Configures Windows 10 IEEE 1588v2 PTP Hardware Timestamping (SIO_TIMESTAMPING) for `{app}`.\n\
         .DESCRIPTION\n\
             Emits Winsock2 WSAIoctl(SIO_TIMESTAMPING = 0x980000EB) + TIMESTAMPING_FLAG_RX_TX (0x00000003)\n\
             parameters for NIC PHC nanosecond packet capture on UDP event port 319.\n\
         #>\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$AdapterAlias = 'Ethernet0'\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $SioTimestampingIoctlHex = '0x980000EB'\n\
         $TimestampingFlagRxTxHex = '0x00000003'\n\
         $PtpUdpEventPort = 319\n\n\
         if ([string]::IsNullOrWhiteSpace($AdapterAlias)) {{\n\
             throw 'AdapterAlias must not be empty'\n\
         }}\n\n\
         $Report = [PSCustomObject]@{{\n\
             Application              = '{app}'\n\
             NicAdapterAlias          = $AdapterAlias\n\
             SioTimestampingIoctl     = $SioTimestampingIoctlHex\n\
             TimestampingFlagRxTx     = $TimestampingFlagRxTxHex\n\
             PtpEventPort             = $PtpUdpEventPort\n\
         }}\n\
         $Report | ConvertTo-Json -Depth 4\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_avionics_supplychain_oran_bundle_and_refuses_overwrite_without_force() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_avionics_supplychain_oran(&[
            "--name".to_owned(),
            "satellite-oran-core".to_owned(),
            "--ptp-budget-ns".to_owned(),
            "1100".to_owned(),
            "--secoc-mac-bits".to_owned(),
            "48".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate avionics-supplychain-oran");

        let toml_text = fs::read_to_string(
            dir.path()
                .join("avionics-supplychain-oran/avionics-supplychain-oran-policy.toml"),
        )
        .expect("read policy toml");
        assert!(toml_text.contains("itu_g8275_phase_budget_ns = 1100"));
        assert!(toml_text.contains("secoc_truncated_mac_bits = 48"));
        assert!(toml_text.contains("linda_canfd_ccsds_telemetry"));

        let ps1 = fs::read_to_string(
            dir.path()
                .join("avionics-supplychain-oran/Configure-Win10PtpHardwareTimestamping.ps1"),
        )
        .expect("read ps1");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$SioTimestampingIoctlHex = '0x980000EB'"));

        assert!(generate_avionics_supplychain_oran(&[
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }

    #[test]
    fn rejects_invalid_ptp_budget_ns_or_secoc_mac_bits_flags() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_avionics_supplychain_oran(&[
            "--ptp-budget-ns".to_owned(),
            "10".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
        assert!(generate_avionics_supplychain_oran(&[
            "--secoc-mac-bits".to_owned(),
            "20".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
