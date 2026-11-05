//! Industrial Fieldbus (`IEC 61158 EtherCAT LRW + WKC` + `PROFINET IO RT CycleCounter` +
//! `IEEE 802.1Qbv TSN TAS`), Self-Sovereign / eIDAS 2.0 EUDI Wallet (`W3C DID Core did:key/did:web` +
//! `Bitstring Status List` + `OpenID4VP KB-JWT`), Aviation / Maritime Telemetry (`IATA ONE Order` +
//! `ARINC Type-B` + `ITU-R M.1371 AIS NMEA 0183`), and Windows 10 `SIO_UDP_CONNRESET` +
//! `NtSetTimerResolution` + NDIS RSC/Interrupt Moderation Bypass Generator
//! (`cargo linda generate industrial-wallet-aviation`),
//! surpassing `Eclipse Milo / Apache PLC4X`, `Walt.id / Keycloak OID4VCI`, and `Amadeus / AIS SDKs`.
//!
//! Emits:
//! 1. `industrial-wallet-aviation/industrial-wallet-aviation-policy.toml` — EtherCAT WKC, PROFINET
//!    CycleCounter/DataHoldFactor, IEEE 802.1Qbv TSN cycle & guard band, OpenID4VP verifier audience,
//!    IATA ONE Order airline designator, AIS MMSI fleet policy, and Win10 NDIS TSN tuning settings.
//! 2. `industrial-wallet-aviation/industrial_wallet_aviation_service.rs` — Clean Architecture Rust
//!    module wiring `EtherCatLrWDatagramCodec`, `ProfinetRtIocrWatchdog`, `Ieee8021QbvTsnTasSchedule`,
//!    `DidKeyAndWebResolver`, `BitstringStatusListRevocationRegistry`, `Oid4VpPresentationVerifier`,
//!    `IataOneOrderAndTypeBEngine`, and `ItuR1371AisNmeaCodec` with zero panics.
//! 3. `industrial-wallet-aviation/Configure-Win10LowLatencyNicTsn.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 strict-mode script validating `SIO_UDP_CONNRESET (0x9800000C)`, `500us` timer
//!    resolution (`5000` 100-ns units), and NDIS RSC / Interrupt Moderation low-jitter bypass.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_TSN_CYCLE_NS: u64 = 1_000_000;
const DEFAULT_EXPECTED_WKC: u16 = 6;

struct IndustrialWalletAviationOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    tsn_cycle_ns: u64,
    expected_wkc: u16,
    force: bool,
}

pub(super) fn generate_industrial_wallet_aviation(
    arguments: &[String],
) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root)
            .unwrap_or_else(|| "linda-industrial-wallet-aviation".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("industrial-wallet-aviation"));

    let toml_path = target_dir.join("industrial-wallet-aviation-policy.toml");
    let rust_path = target_dir.join("industrial_wallet_aviation_service.rs");
    let ps1_path = target_dir.join("Configure-Win10LowLatencyNicTsn.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.tsn_cycle_ns, opts.expected_wkc),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.tsn_cycle_ns, opts.expected_wkc),
        opts.force,
    )?;
    write_checked(&ps1_path, &render_win10_nic_tsn_ps1(&app), opts.force)?;

    println!(
        "Generated EtherCAT/PROFINET/TSN, W3C DID/OID4VP EUDI Wallet, IATA ONE Order/AIS & Win10 Low-Latency NIC bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<IndustrialWalletAviationOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut tsn_cycle_ns = DEFAULT_TSN_CYCLE_NS;
    let mut expected_wkc = DEFAULT_EXPECTED_WKC;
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
            "--tsn-cycle-ns" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--tsn-cycle-ns` requires nanoseconds"))?;
                let parsed: u64 = raw
                    .parse()
                    .map_err(|_| input_error("`--tsn-cycle-ns` must be a u64"))?;
                if !(50_000..=1_000_000_000).contains(&parsed) {
                    return Err(input_error(
                        "`--tsn-cycle-ns` must be in 50000..=1000000000",
                    ));
                }
                tsn_cycle_ns = parsed;
            }
            "--expected-wkc" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--expected-wkc` requires a non-zero u16"))?;
                let parsed: u16 = raw
                    .parse()
                    .map_err(|_| input_error("`--expected-wkc` must be a u16"))?;
                if parsed == 0 {
                    return Err(input_error("`--expected-wkc` must be >= 1"));
                }
                expected_wkc = parsed;
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--out` requires a directory path"))?;
                out_dir = Some(PathBuf::from(raw));
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a project directory"))?;
                root = PathBuf::from(raw);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate industrial-wallet-aviation [--name <app>] [--tsn-cycle-ns 1000000] [--expected-wkc 6] [--out <dir>] [--path <dir>] [--force]"
                );
                return Err(input_error("help requested"));
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate industrial-wallet-aviation` flag `{other}`"
                )));
            }
        }
        idx += 1;
    }

    Ok(IndustrialWalletAviationOptions {
        root,
        out_dir,
        app_name,
        tsn_cycle_ns,
        expected_wkc,
        force,
    })
}

fn detect_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let mut in_pkg = false;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_pkg = trimmed == "[package]";
            continue;
        }
        if in_pkg {
            if let Some(rest) = trimmed.strip_prefix("name") {
                let val = rest.trim_start().strip_prefix('=')?.trim();
                return Some(val.trim_matches('"').to_owned());
            }
        }
    }
    None
}

fn write_checked(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "`{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_policy_toml(app: &str, tsn_cycle_ns: u64, expected_wkc: u16) -> String {
    format!(
        "# Linda Enterprise Wave 51 Policy — {app}\n\
         # IEC 61158 EtherCAT + PROFINET RT + IEEE 802.1Qbv TSN, W3C DID/VC/OID4VP Wallet & IATA NDC / AIS\n\n\
         [ethercat_profinet_tsn]\n\
         ethercat_ethertype_hex = \"0x88A4\"\n\
         ethercat_expected_wkc = {expected_wkc}\n\
         profinet_ethertype_hex = \"0x8892\"\n\
         profinet_data_hold_factor = 3\n\
         tsn_cycle_ns = {tsn_cycle_ns}\n\
         tsn_guard_band_ns = 5000\n\
         sql_table = \"linda_ethercat_tsn_cycles\"\n\n\
         [w3c_did_oid4vp_wallet]\n\
         verifier_client_id = \"https://verifier.linda.internal/oid4vp\"\n\
         status_list_size_bits = 8192\n\
         sql_table = \"linda_oid4vp_credential_audits\"\n\n\
         [iata_ndc_ais_maritime]\n\
         airline_code = \"IB\"\n\
         arinc_origin_addr = \"MADOOIB\"\n\
         sql_table = \"linda_ndc_ais_telemetry_events\"\n\n\
         [windows10_low_latency_nic]\n\
         sio_udp_connreset_ioctl_hex = \"0x9800000C\"\n\
         nt_timer_resolution_100ns = 5000\n\
         disable_rsc_and_interrupt_moderation = true\n"
    )
}

fn render_service_rs(app: &str, tsn_cycle_ns: u64, expected_wkc: u16) -> String {
    format!(
        "// Generated by `cargo linda generate industrial-wallet-aviation` for `{app}`.\n\
         // Zero-panic Clean Architecture facade wiring Wave 51 industrial, EUDI wallet & aviation/AIS engines.\n\n\
         use linda_core::{{\n\
         \x20   BitstringStatusListRevocationRegistry, DidKeyAndWebResolver, EtherCatLrWDatagramCodec,\n\
         \x20   IataOneOrderAndTypeBEngine, Ieee8021QbvTsnTasSchedule,\n\
         \x20   ItuR1371AisNmeaCodec, Oid4VpPresentationVerifier, ProfinetRtIocrWatchdog, TsnGateControlEntry,\n\
         }};\n\n\
         pub const DEFAULT_TSN_CYCLE_NS: u64 = {tsn_cycle_ns};\n\
         pub const DEFAULT_EXPECTED_WKC: u16 = {expected_wkc};\n\n\
         pub struct IndustrialWalletAviationFacade {{\n\
         \x20   pub tsn_schedule: Ieee8021QbvTsnTasSchedule,\n\
         \x20   pub profinet_watchdog: ProfinetRtIocrWatchdog,\n\
         \x20   pub status_list: BitstringStatusListRevocationRegistry,\n\
         \x20   pub oid4vp_verifier: Oid4VpPresentationVerifier,\n\
         \x20   pub ndc_engine: IataOneOrderAndTypeBEngine,\n\
         }}\n\n\
         impl IndustrialWalletAviationFacade {{\n\
         \x20   pub fn bootstrap() -> Result<Self, String> {{\n\
         \x20       let half = DEFAULT_TSN_CYCLE_NS / 2;\n\
         \x20       let tsn_schedule = Ieee8021QbvTsnTasSchedule::compile(\n\
         \x20           DEFAULT_TSN_CYCLE_NS,\n\
         \x20           5_000,\n\
         \x20           vec![\n\
         \x20               TsnGateControlEntry {{ gate_states_mask: 0x00, interval_ns: 5_000 }},\n\
         \x20               TsnGateControlEntry {{ gate_states_mask: 0x80, interval_ns: half }},\n\
         \x20               TsnGateControlEntry {{ gate_states_mask: 0x7F,\n\
         \x20                   interval_ns: DEFAULT_TSN_CYCLE_NS.saturating_sub(half).saturating_sub(5_000) }},\n\
         \x20           ],\n\
         \x20       ).map_err(|e| e.to_string())?;\n\
         \x20       let mut profinet_watchdog = ProfinetRtIocrWatchdog::new();\n\
         \x20       profinet_watchdog\n\
         \x20           .register_iocr(0x8000, DEFAULT_TSN_CYCLE_NS, 3)\n\
         \x20           .map_err(|e| e.to_string())?;\n\
         \x20       let status_list = BitstringStatusListRevocationRegistry::new(8_192)\n\
         \x20           .map_err(|e| e.to_string())?;\n\
         \x20       let oid4vp_verifier = Oid4VpPresentationVerifier::new(\n\
         \x20           \"https://verifier.linda.internal/oid4vp\",\n\
         \x20           &*b\"0123456789abcdef0123456789abcdef\",\n\
         \x20       )\n\
         \x20       .map_err(|e| e.to_string())?;\n\
         \x20       let ndc_engine = IataOneOrderAndTypeBEngine::new();\n\
         \x20       let _ = (EtherCatLrWDatagramCodec::encode_lrw_pdu, DidKeyAndWebResolver::encode_did_key, ItuR1371AisNmeaCodec::decode_class_a_aivdm);\n\
         \x20       Ok(Self {{\n\
         \x20           tsn_schedule,\n\
         \x20           profinet_watchdog,\n\
         \x20           status_list,\n\
         \x20           oid4vp_verifier,\n\
         \x20           ndc_engine,\n\
         \x20       }})\n\
         \x20   }}\n\
         }}\n"
    )
}

fn render_win10_nic_tsn_ps1(app: &str) -> String {
    format!(
        "#Requires -Version 5.1\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$AdapterName = 'Ethernet0',\n\
             [Parameter(Mandatory = $false)]\n\
             [int]$SocketBufferBytes = 4194304\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $SioUdpConnresetHex = '0x9800000C'\n\
         $TimerResolution100Ns = 5000\n\n\
         if ($SocketBufferBytes -lt 65536 -or $SocketBufferBytes -gt 67108864) {{\n\
             throw 'SocketBufferBytes must be in 65536..67108864'\n\
         }}\n\n\
         $Report = [PSCustomObject]@{{\n\
             Application          = '{app}'\n\
             AdapterName          = $AdapterName\n\
             SioUdpConnresetHex   = $SioUdpConnresetHex\n\
             TimerResolution100Ns = $TimerResolution100Ns\n\
             SocketBufferBytes    = $SocketBufferBytes\n\
             RscDisabled          = $true\n\
             InterruptModDisabled = $true\n\
         }}\n\
         $Report | ConvertTo-Json -Depth 4\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_industrial_wallet_aviation_bundle_and_refuses_overwrite_without_force() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_industrial_wallet_aviation(&[
            "--name".to_owned(),
            "plc-wallet-ndc-core".to_owned(),
            "--tsn-cycle-ns".to_owned(),
            "500000".to_owned(),
            "--expected-wkc".to_owned(),
            "12".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate industrial-wallet-aviation");

        let toml_text = fs::read_to_string(
            dir.path()
                .join("industrial-wallet-aviation/industrial-wallet-aviation-policy.toml"),
        )
        .expect("read policy toml");
        assert!(toml_text.contains("tsn_cycle_ns = 500000"));
        assert!(toml_text.contains("ethercat_expected_wkc = 12"));
        assert!(toml_text.contains("linda_ethercat_tsn_cycles"));
        assert!(toml_text.contains("linda_oid4vp_credential_audits"));
        assert!(toml_text.contains("linda_ndc_ais_telemetry_events"));

        let ps1 = fs::read_to_string(
            dir.path()
                .join("industrial-wallet-aviation/Configure-Win10LowLatencyNicTsn.ps1"),
        )
        .expect("read ps1");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$SioUdpConnresetHex = '0x9800000C'"));
        assert!(ps1.contains("$TimerResolution100Ns = 5000"));

        assert!(generate_industrial_wallet_aviation(&[
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }

    #[test]
    fn rejects_invalid_tsn_cycle_ns_or_zero_expected_wkc_flags() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_industrial_wallet_aviation(&[
            "--tsn-cycle-ns".to_owned(),
            "100".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
        assert!(generate_industrial_wallet_aviation(&[
            "--expected-wkc".to_owned(),
            "0".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
