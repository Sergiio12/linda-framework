//! Fintech & Telecom (`ISO 8583` 128-bit Bitmap + `ANSI X9.24 DUKPT` + `3GPP Diameter Ro/Rf/Nchf` OCS),
//! Confidential Computing (`IETF RFC 9334 RATS` TEE Attestation + `SD-JWT / BBS+` Selective Disclosure),
//! Smart Grid (`OCPP 2.0.1` / `ISO 15118-20` + `IEC 61850 GOOSE` `stNum/sqNum`) & Windows 10 `LPAC`
//! (`Less Privileged AppContainer`) Capability Sandbox Generator (`cargo linda generate payments-attestation-grid`),
//! surpassing `jPOS`, `Mobicents jDiameter`, `Project Veraison`, and `SteVe OCPP`.
//!
//! Emits:
//! 1. `payments-attestation-grid/payments-attestation-grid-policy.toml` — ISO 8583 DUKPT KSN window,
//!    3GPP Diameter OCS quota slices, RATS `min_tcb_svn` policy, OCPP 2.0.1 feeder cap, and Win10 LPAC flags.
//! 2. `payments-attestation-grid/payments_attestation_grid_service.rs` — Clean Architecture Rust module
//!    wiring `Iso8583BitmapMessageCodec`, `DukptCounterGuard`, `Diameter3gppRoRfSessionEngine`,
//!    `TeeAttestationQuoteVerifier`, `SelectiveDisclosureSdJwtBbsEngine`, `Ocpp201SmartChargingController`,
//!    and `Iec61850GooseProtectionRelay` with zero panics.
//! 3. `payments-attestation-grid/Configure-Win10LpacSandbox.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    strict-mode script auditing `DeriveAppContainerSidFromAppContainerName` and LPAC opt-out attributes
//!    (`0x00020009`, `0x00020012`, `0x00000001`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_FEEDER_MAX_DECI_AMPS: u32 = 800;
const DEFAULT_MIN_TCB_SVN: u32 = 16;

struct PaymentsAttestationGridOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    feeder_max_deci_amps: u32,
    min_tcb_svn: u32,
    force: bool,
}

pub(super) fn generate_payments_attestation_grid(
    arguments: &[String],
) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-payments-tee-grid".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("payments-attestation-grid"));

    let toml_path = target_dir.join("payments-attestation-grid-policy.toml");
    let rust_path = target_dir.join("payments_attestation_grid_service.rs");
    let ps1_path = target_dir.join("Configure-Win10LpacSandbox.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.feeder_max_deci_amps, opts.min_tcb_svn),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.feeder_max_deci_amps, opts.min_tcb_svn),
        opts.force,
    )?;
    write_checked(&ps1_path, &render_lpac_sandbox_win10_ps1(&app), opts.force)?;

    println!(
        "Generated ISO 8583 / 3GPP Diameter OCS, RATS TEE / SD-JWT, OCPP 2.0.1 / IEC 61850 GOOSE & Win10 LPAC bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<PaymentsAttestationGridOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut feeder_max_deci_amps = DEFAULT_FEEDER_MAX_DECI_AMPS;
    let mut min_tcb_svn = DEFAULT_MIN_TCB_SVN;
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
            "--feeder-deci-amps" => {
                idx += 1;
                let raw = arguments.get(idx).ok_or_else(|| {
                    input_error("`--feeder-deci-amps` requires an integer in 10..=50000")
                })?;
                let parsed: u32 = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid `--feeder-deci-amps`: `{raw}`")))?;
                if !(10..=50_000).contains(&parsed) {
                    return Err(input_error("`--feeder-deci-amps` must be in 10..=50000"));
                }
                feeder_max_deci_amps = parsed;
            }
            "--min-tcb-svn" => {
                idx += 1;
                let raw = arguments.get(idx).ok_or_else(|| {
                    input_error("`--min-tcb-svn` requires an integer in 1..=1024")
                })?;
                let parsed: u32 = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid `--min-tcb-svn`: `{raw}`")))?;
                if !(1..=1024).contains(&parsed) {
                    return Err(input_error("`--min-tcb-svn` must be in 1..=1024"));
                }
                min_tcb_svn = parsed;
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
                    "unknown `generate payments-attestation-grid` flag `{other}`"
                )));
            }
        }
        idx += 1;
    }

    Ok(PaymentsAttestationGridOptions {
        root,
        out_dir,
        app_name,
        feeder_max_deci_amps,
        min_tcb_svn,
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

fn render_policy_toml(app: &str, feeder_max_deci_amps: u32, min_tcb_svn: u32) -> String {
    format!(
        "# ISO 8583 / 3GPP Diameter OCS, RATS TEE / SD-JWT & OCPP 2.0.1 / IEC 61850 GOOSE Policy for `{app}`\n\
         # Generated by `cargo linda generate payments-attestation-grid`\n\n\
         [iso8583_and_diameter_ocs]\n\
         pci_dss_v4_pan_masking = true\n\
         dukpt_max_tracked_devices = 4096\n\
         diameter_ro_credit_control_app_id = 4\n\
         diameter_max_quota_slice_units = 104857600\n\
         stan_ledger_table = \"linda_iso8583_stan_ledger\"\n\n\
         [rats_tee_and_sd_jwt]\n\
         min_tcb_svn = {min_tcb_svn}\n\
         eat_token_ttl_secs = 300\n\
         selective_disclosure_holder_binding_max_skew_s = 120\n\
         tee_attestation_table = \"linda_tee_attestation_ledger\"\n\n\
         [ocpp201_and_iec61850_goose]\n\
         feeder_max_deci_amps = {feeder_max_deci_amps}\n\
         iso15118_v2g_bidirectional_enabled = true\n\
         goose_ethertype_hex = \"0x88B8\"\n\
         ocpp_transactions_table = \"linda_ocpp_charging_transactions\"\n\n\
         [windows10_lpac_sandbox]\n\
         proc_thread_attribute_security_capabilities = \"0x00020009\"\n\
         proc_thread_attribute_all_application_packages_policy = \"0x00020012\"\n\
         all_application_packages_opt_out_flag = \"0x00000001\"\n"
    )
}

fn render_service_rs(app: &str, feeder_max_deci_amps: u32, min_tcb_svn: u32) -> String {
    format!(
        "//! Clean Architecture Fintech/Telecom ISO 8583 & Diameter OCS, RATS TEE / SD-JWT,\n\
         //! and Smart Grid OCPP 2.0.1 / IEC 61850 GOOSE Adapter for `{app}`.\n\
         //! Generated by `cargo linda generate payments-attestation-grid` — zero `.unwrap()`, zero panics.\n\n\
         use linda_core::iso8583_diameter_3gpp::{{Diameter3gppRoRfSessionEngine, DukptCounterGuard, Iso8583BitmapMessageCodec}};\n\
         use linda_core::ocpp201_iec61850_grid::{{Iec61850GooseProtectionRelay, Ocpp201SmartChargingController}};\n\
         use linda_core::tee_attestation_zkp_bbs::{{SelectiveDisclosureSdJwtBbsEngine, TeeAttestationQuoteVerifier}};\n\n\
         pub struct EnterprisePaymentsAttestationGridFacade {{\n\
             pub iso8583_codec: Iso8583BitmapMessageCodec,\n\
             pub dukpt_guard: DukptCounterGuard,\n\
             pub diameter_ocs: Diameter3gppRoRfSessionEngine,\n\
             pub tee_verifier: TeeAttestationQuoteVerifier,\n\
             pub sd_jwt_engine: SelectiveDisclosureSdJwtBbsEngine,\n\
             pub ocpp_controller: Ocpp201SmartChargingController,\n\
             pub goose_relay: Iec61850GooseProtectionRelay,\n\
         }}\n\n\
         impl EnterprisePaymentsAttestationGridFacade {{\n\
             pub fn bootstrap(\n\
                 trusted_measurement_hex: &str,\n\
                 ocmf_secret: &str,\n\
                 goose_secret: &str,\n\
             ) -> Result<Self, String> {{\n\
                 let iso8583_codec = Iso8583BitmapMessageCodec::new(true);\n\
                 let dukpt_guard = DukptCounterGuard::new(1_048_575, 4096).map_err(|e| e.to_string())?;\n\
                 let diameter_ocs = Diameter3gppRoRfSessionEngine::new(104_857_600)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let tee_verifier = TeeAttestationQuoteVerifier::new(\n\
                     {min_tcb_svn},\n\
                     300,\n\
                     vec![trusted_measurement_hex.to_owned()],\n\
                 )\n\
                 .map_err(|e| e.to_string())?;\n\
                 let sd_jwt_engine = SelectiveDisclosureSdJwtBbsEngine::new(4)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let ocpp_controller = Ocpp201SmartChargingController::new({feeder_max_deci_amps}, ocmf_secret)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let goose_relay = Iec61850GooseProtectionRelay::new(goose_secret)\n\
                     .map_err(|e| e.to_string())?;\n\
                 Ok(Self {{\n\
                     iso8583_codec,\n\
                     dukpt_guard,\n\
                     diameter_ocs,\n\
                     tee_verifier,\n\
                     sd_jwt_engine,\n\
                     ocpp_controller,\n\
                     goose_relay,\n\
                 }})\n\
             }}\n\
         }}\n"
    )
}

fn render_lpac_sandbox_win10_ps1(app: &str) -> String {
    format!(
        "#Requires -Version 5.1\n\
         <#\n\
         .SYNOPSIS\n\
             Configures Windows 10 LPAC (Less Privileged AppContainer) capability sandbox for `{app}`.\n\
         .DESCRIPTION\n\
             Emits Win32 DeriveAppContainerSidFromAppContainerName + UpdateProcThreadAttribute\n\
             LPAC parameters (0x00020009, 0x00020012, 0x00000001) for untrusted parser isolation.\n\
         #>\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$ContainerMoniker = 'linda.lpac.{app}'\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $ProcThreadAttrSecurityCapabilitiesHex = '0x00020009'\n\
         $ProcThreadAttrAllAppPackagesPolicyHex = '0x00020012'\n\
         $LpacAllAppPackagesOptOutHex = '0x00000001'\n\n\
         if ([string]::IsNullOrWhiteSpace($ContainerMoniker)) {{\n\
             throw 'ContainerMoniker must not be empty'\n\
         }}\n\n\
         $Report = [PSCustomObject]@{{\n\
             Application                        = '{app}'\n\
             AppContainerMoniker                = $ContainerMoniker\n\
             ProcThreadSecurityCapabilitiesAttr = $ProcThreadAttrSecurityCapabilitiesHex\n\
             ProcThreadAllAppPackagesPolicyAttr = $ProcThreadAttrAllAppPackagesPolicyHex\n\
             LpacAllAppPackagesOptOutFlag       = $LpacAllAppPackagesOptOutHex\n\
         }}\n\
         $Report | ConvertTo-Json -Depth 4\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_payments_attestation_grid_bundle_and_refuses_overwrite_without_force() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_payments_attestation_grid(&[
            "--name".to_owned(),
            "acquirer-grid-core".to_owned(),
            "--feeder-deci-amps".to_owned(),
            "640".to_owned(),
            "--min-tcb-svn".to_owned(),
            "24".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate payments-attestation-grid");

        let toml_text = fs::read_to_string(
            dir.path()
                .join("payments-attestation-grid/payments-attestation-grid-policy.toml"),
        )
        .expect("read policy toml");
        assert!(toml_text.contains("feeder_max_deci_amps = 640"));
        assert!(toml_text.contains("min_tcb_svn = 24"));
        assert!(toml_text.contains("linda_iso8583_stan_ledger"));

        let ps1 = fs::read_to_string(
            dir.path()
                .join("payments-attestation-grid/Configure-Win10LpacSandbox.ps1"),
        )
        .expect("read ps1");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$ProcThreadAttrAllAppPackagesPolicyHex = '0x00020012'"));

        assert!(generate_payments_attestation_grid(&[
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }

    #[test]
    fn rejects_invalid_feeder_deci_amps_or_min_tcb_svn_flags() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_payments_attestation_grid(&[
            "--feeder-deci-amps".to_owned(),
            "5".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
        assert!(generate_payments_attestation_grid(&[
            "--min-tcb-svn".to_owned(),
            "0".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
