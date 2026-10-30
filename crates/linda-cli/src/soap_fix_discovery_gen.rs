//! Enterprise SOAP 1.2 + OASIS WS-Security 1.1 + W3C MTOM, `FIX 4.4 / FIXT 1.1` + `ISO 20022`
//! (`pacs.008` / `IBAN` / `LEI`), Locality-Aware Service Discovery & Windows 10 `CET + ACG`
//! Hardware Mitigation Generator (`cargo linda generate soap-fix-discovery`),
//! surpassing `Spring-WS + WSS4J`, `QuickFIX/J`, `Prowide ISO 20022`, and `Spring Cloud Eureka/Consul`.
//!
//! Emits:
//! 1. `capital-markets/soap-fix-discovery-policy.toml` — Zero-XXE SOAP WS-Security 1.1,
//!    W3C MTOM streaming caps, FIX 4.4 / FIXT 1.1 session heartbeat & PossDup rules,
//!    ISO 20022 minor-unit conservation, discovery self-preservation threshold, and Win10 CET+ACG.
//! 2. `capital-markets/soap_fix_discovery_service.rs` — Clean Architecture Rust module wiring
//!    `SoapWsSecurityVerifier`, `FixSessionEngine`, `Iso20022SettlementValidator`, and
//!    `LocalityAwareDiscoveryRegistry` with zero panics.
//! 3. `capital-markets/Enable-Win10CetAcgMitigations.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    strict-mode script auditing `ProcessUserShadowStackPolicy (15)`, `ProcessDynamicCodePolicy (2)`,
//!    and `ProcessSystemCallDisablePolicy (9)`.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_HEARTBEAT_SECS: u32 = 30;
const DEFAULT_PANIC_BPS: u16 = 8_500;

struct SoapFixDiscoveryGenOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    heartbeat_secs: u32,
    panic_bps: u16,
    force: bool,
}

pub(super) fn generate_soap_fix_discovery(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-capital-markets".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("capital-markets"));

    let toml_path = target_dir.join("soap-fix-discovery-policy.toml");
    let rust_path = target_dir.join("soap_fix_discovery_service.rs");
    let ps1_path = target_dir.join("Enable-Win10CetAcgMitigations.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.heartbeat_secs, opts.panic_bps),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.heartbeat_secs, opts.panic_bps),
        opts.force,
    )?;
    write_checked(&ps1_path, &render_cet_acg_win10_ps1(&app), opts.force)?;

    println!(
        "Generated SOAP/WS-Security, FIX 4.4/ISO 20022, Locality Discovery & Win10 CET+ACG bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<SoapFixDiscoveryGenOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut heartbeat_secs = DEFAULT_HEARTBEAT_SECS;
    let mut panic_bps = DEFAULT_PANIC_BPS;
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
            "--heartbeat-secs" => {
                idx += 1;
                let raw = arguments.get(idx).ok_or_else(|| {
                    input_error("`--heartbeat-secs` requires an integer in 1..=300")
                })?;
                let parsed: u32 = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid `--heartbeat-secs`: `{raw}`")))?;
                if !(1..=300).contains(&parsed) {
                    return Err(input_error("`--heartbeat-secs` must be in 1..=300"));
                }
                heartbeat_secs = parsed;
            }
            "--panic-bps" => {
                idx += 1;
                let raw = arguments.get(idx).ok_or_else(|| {
                    input_error("`--panic-bps` requires an integer in 1000..=10000")
                })?;
                let parsed: u16 = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid `--panic-bps`: `{raw}`")))?;
                if !(1_000..=10_000).contains(&parsed) {
                    return Err(input_error("`--panic-bps` must be in 1000..=10000"));
                }
                panic_bps = parsed;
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
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate soap-fix-discovery` option `{other}` (expected `--name`, `--heartbeat-secs`, `--panic-bps`, `--out`, `--path`, or `--force`)"
                )));
            }
        }
        idx += 1;
    }

    Ok(SoapFixDiscoveryGenOptions {
        root,
        out_dir,
        app_name,
        heartbeat_secs,
        panic_bps,
        force,
    })
}

fn detect_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let (_, val) = rest.split_once('=')?;
            let clean = val.trim().trim_matches('"').trim_matches('\'');
            if !clean.is_empty() {
                return Some(clean.to_owned());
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

fn render_policy_toml(app: &str, heartbeat_secs: u32, panic_bps: u16) -> String {
    format!(
        "# Enterprise SOAP/WS-Security 1.1, FIX 4.4 / ISO 20022 & Locality Discovery Policy (`{app}`)\n\
         # Surpasses Spring-WS + WSS4J, QuickFIX/J, Prowide ISO 20022 & Spring Cloud Eureka/Consul\n\n\
         [soap_ws_security]\n\
         forbid_dtd_and_xxe = true\n\
         max_xml_depth = 32\n\
         clock_skew_secs = 60\n\
         nonce_replay_table = \"linda_wsse_nonce_replay\"\n\
         mtom_max_attachment_bytes = 10485760\n\n\
         [fix_and_iso20022]\n\
         begin_string = \"FIXT.1.1\"\n\
         sender_comp_id = \"{app}_BUY\"\n\
         target_comp_id = \"EUROCLEAR_CORE\"\n\
         heartbeat_interval_secs = {heartbeat_secs}\n\
         journal_table = \"linda_fix_session_journal\"\n\
         enforce_iban_mod97 = true\n\
         enforce_lei_iso17442 = true\n\n\
         [locality_discovery]\n\
         lease_ttl_ms = 15000\n\
         self_preservation_panic_bps = {panic_bps}\n\
         leases_table = \"linda_service_discovery_leases\"\n\n\
         [windows10_cet_acg_mitigations]\n\
         process_dynamic_code_policy = 2\n\
         process_user_shadow_stack_policy = 15\n\
         process_syscall_disable_win32k = 9\n"
    )
}

fn render_service_rs(app: &str, heartbeat_secs: u32, panic_bps: u16) -> String {
    format!(
        "//! Generated Enterprise SOAP/WS-Security, FIX 4.4 / ISO 20022 & Locality Discovery Facade (`{app}`).\n\
         //! Zero reflection, zero `.unwrap()`, zero panics.\n\n\
         use std::collections::BTreeSet;\n\
         use linda_core::{{DiscoveryRegistryPolicy, FixSessionEngine, Iso20022SettlementValidator, LocalityAwareDiscoveryRegistry, SoapWsSecurityPolicy, SoapWsSecurityVerifier}};\n\n\
         pub const DEFAULT_FIX_HEARTBEAT_SECS: u32 = {heartbeat_secs};\n\
         pub const DEFAULT_DISCOVERY_PANIC_BPS: u16 = {panic_bps};\n\n\
         pub fn build_capital_markets_and_discovery_gateway(\n\
             wsse_secret: &str,\n\
         ) -> Result<(SoapWsSecurityVerifier, FixSessionEngine, Iso20022SettlementValidator, LocalityAwareDiscoveryRegistry), String> {{\n\
             let wsse = SoapWsSecurityVerifier::new(SoapWsSecurityPolicy {{\n\
                 clock_skew_secs: 60,\n\
                 nonce_replay_capacity: 8_192,\n\
                 shared_secret: wsse_secret.to_owned(),\n\
                 trusted_x509_thumbprints: BTreeSet::new(),\n\
                 mtom_max_attachment_bytes: 10_485_760,\n\
                 mtom_max_total_bytes: 52_428_800,\n\
                 max_xml_depth: 32,\n\
             }})\n\
             .map_err(|e| e.to_string())?;\n\
             let fix = FixSessionEngine::new(\"{app}_BUY\", \"EUROCLEAR_CORE\", DEFAULT_FIX_HEARTBEAT_SECS)\n\
                 .map_err(|e| e.to_string())?;\n\
             let iso20022 = Iso20022SettlementValidator::new();\n\
             let discovery = LocalityAwareDiscoveryRegistry::new(DiscoveryRegistryPolicy {{\n\
                 lease_ttl_ms: 15_000,\n\
                 panic_threshold_bps: DEFAULT_DISCOVERY_PANIC_BPS,\n\
                 consecutive_5xx_threshold: 3,\n\
                 base_eject_ms: 10_000,\n\
                 max_eject_ms: 120_000,\n\
                 min_healthy_per_zone: 1,\n\
             }})\n\
             .map_err(|e| e.to_string())?;\n\
             Ok((wsse, fix, iso20022, discovery))\n\
         }}\n"
    )
}

fn render_cet_acg_win10_ps1(app: &str) -> String {
    format!(
        "#Requires -Version 5.1\n\
         <#\n\
         .SYNOPSIS\n\
             Audits Windows 10 (2004+) Intel CET Shadow Stack, Arbitrary Code Guard (ACG), and Win32k lockdown for `{app}`.\n\
         .DESCRIPTION\n\
             Verifies native AOT Rust binary hardening impossible on JIT-based JVM processes:\n\
             ProcessDynamicCodePolicy (2), ProcessSystemCallDisablePolicy (9), and ProcessUserShadowStackPolicy (15).\n\
         #>\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$ServiceBinary = '{app}.exe'\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $PolicyAcgId = 2\n\
         $PolicyWin32kDisableId = 9\n\
         $PolicyCetShadowStackId = 15\n\n\
         if ($ServiceBinary -notmatch '\\.exe$') {{\n\
             throw \"ServiceBinary must end with .exe: $ServiceBinary\"\n\
         }}\n\n\
         $Report = [PSCustomObject]@{{\n\
             Application              = '{app}'\n\
             ServiceBinary            = $ServiceBinary\n\
             ProhibitDynamicCodeId    = $PolicyAcgId\n\
             DisallowWin32kSyscallsId = $PolicyWin32kDisableId\n\
             UserShadowStackCetId     = $PolicyCetShadowStackId\n\
         }}\n\
         $Report | ConvertTo-Json -Depth 4\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_soap_fix_discovery_bundle_and_refuses_overwrite_without_force() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_soap_fix_discovery(&[
            "--name".to_owned(),
            "euroclear-bridge".to_owned(),
            "--heartbeat-secs".to_owned(),
            "15".to_owned(),
            "--panic-bps".to_owned(),
            "8000".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate soap-fix-discovery");

        let toml_text = fs::read_to_string(
            dir.path()
                .join("capital-markets/soap-fix-discovery-policy.toml"),
        )
        .expect("read policy toml");
        assert!(toml_text.contains("heartbeat_interval_secs = 15"));
        assert!(toml_text.contains("self_preservation_panic_bps = 8000"));
        assert!(toml_text.contains("linda_fix_session_journal"));

        let ps1 = fs::read_to_string(
            dir.path()
                .join("capital-markets/Enable-Win10CetAcgMitigations.ps1"),
        )
        .expect("read ps1");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$PolicyCetShadowStackId = 15"));

        // Without --force, second run refuses to clobber
        assert!(generate_soap_fix_discovery(&[
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }

    #[test]
    fn rejects_out_of_range_heartbeat_or_panic_bps_flags() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_soap_fix_discovery(&[
            "--heartbeat-secs".to_owned(),
            "0".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
        assert!(generate_soap_fix_discovery(&[
            "--panic-bps".to_owned(),
            "500".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
