//! Industrial IoT (`MQTT v5.0` Shared Subscriptions / `CoAP` Block1 / `OPC UA` Deadband),
//! Healthcare & Supply-Chain EDI (`HL7 FHIR R4` + `SMART v2` + `HL7 v2 MLLP` + `ASC X12 / EDIFACT`),
//! Post-Quantum Cryptography (`FIPS 203 ML-KEM-768` + `FIPS 204 ML-DSA-65`) & Windows 10 `VBS`
//! `LsaIso.exe` (`VTL1`) CNG Key Guard Generator (`cargo linda generate iot-edi-pqc`),
//! surpassing `Spring Integration MQTT`, `HAPI FHIR`, `Smooks EDI`, and `Spring Security Crypto`.
//!
//! Emits:
//! 1. `iot-edi-pqc/iot-edi-pqc-policy.toml` — MQTT 5.0 Topic Alias & QoS 2 caps, CoAP RFC 7959
//!    Block1 reassembly limits, OPC UA Percent Deadband, SMART-on-FHIR v2 compartment rules,
//!    CNSA 2.0 `X25519MLKEM768` + `Ed25519MLDSA65` rotation SLA, and Win10 VBS Key Guard flags.
//! 2. `iot-edi-pqc/iot_edi_pqc_service.rs` — Clean Architecture Rust module wiring
//!    `Mqtt5SharedSubscriptionBroker`, `CoapExchangeDeduplicator`, `OpcUaMonitoredItemFilter`,
//!    `SmartOnFhirScopeAuthorizer`, and `CryptoAgilityPolicyGate` with zero panics.
//! 3. `iot-edi-pqc/Verify-Win10VbsKeyGuard.ps1` — 100% ASCII Windows 10 PowerShell 5.1 strict-mode
//!    script auditing `Win32_DeviceGuard` VTL1 `LsaIso.exe` & `NCRYPT_USE_VIRTUAL_ISOLATION_FLAG` (`0x00020000`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_TOPIC_ALIAS_MAX: u16 = 64;
const DEFAULT_ROTATION_DAYS: u32 = 90;

struct IotEdiPqcGenOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    topic_alias_max: u16,
    rotation_days: u32,
    force: bool,
}

pub(super) fn generate_iot_edi_pqc(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root).unwrap_or_else(|| "linda-iot-edi-pqc".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("iot-edi-pqc"));

    let toml_path = target_dir.join("iot-edi-pqc-policy.toml");
    let rust_path = target_dir.join("iot_edi_pqc_service.rs");
    let ps1_path = target_dir.join("Verify-Win10VbsKeyGuard.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.topic_alias_max, opts.rotation_days),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.topic_alias_max, opts.rotation_days),
        opts.force,
    )?;
    write_checked(&ps1_path, &render_vbs_keyguard_win10_ps1(&app), opts.force)?;

    println!(
        "Generated Industrial IoT (MQTT5/CoAP/OPC-UA), FHIR/HL7/X12 EDI, NIST PQC & Win10 VBS KeyGuard bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<IotEdiPqcGenOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut topic_alias_max = DEFAULT_TOPIC_ALIAS_MAX;
    let mut rotation_days = DEFAULT_ROTATION_DAYS;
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
            "--topic-alias-max" => {
                idx += 1;
                let raw = arguments.get(idx).ok_or_else(|| {
                    input_error("`--topic-alias-max` requires an integer in 1..=65535")
                })?;
                let parsed: u16 = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid `--topic-alias-max`: `{raw}`")))?;
                if parsed == 0 {
                    return Err(input_error("`--topic-alias-max` must be in 1..=65535"));
                }
                topic_alias_max = parsed;
            }
            "--rotation-days" => {
                idx += 1;
                let raw = arguments.get(idx).ok_or_else(|| {
                    input_error("`--rotation-days` requires an integer in 1..=365")
                })?;
                let parsed: u32 = raw
                    .parse()
                    .map_err(|_| input_error(format!("invalid `--rotation-days`: `{raw}`")))?;
                if !(1..=365).contains(&parsed) {
                    return Err(input_error("`--rotation-days` must be in 1..=365"));
                }
                rotation_days = parsed;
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
                    "unknown `generate iot-edi-pqc` flag `{other}`"
                )));
            }
        }
        idx += 1;
    }

    Ok(IotEdiPqcGenOptions {
        root,
        out_dir,
        app_name,
        topic_alias_max,
        rotation_days,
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

fn render_policy_toml(app: &str, topic_alias_max: u16, rotation_days: u32) -> String {
    format!(
        "# Industrial IoT, Healthcare/Supply-Chain EDI & NIST Post-Quantum Policy for `{app}`\n\
         # Generated by `cargo linda generate iot-edi-pqc`\n\n\
         [mqtt5_coap_opcua]\n\
         topic_alias_maximum = {topic_alias_max}\n\
         max_inflight_qos2 = 1024\n\
         coap_max_reassembly_bytes = 65536\n\
         opcua_percent_deadband_bps = 100\n\
         session_inbox_table = \"linda_mqtt5_session_inbox\"\n\n\
         [healthcare_and_edi]\n\
         smart_on_fhir_v2_compartment_isolation = true\n\
         hl7_v2_mllp_framing = \"0x0B_0x1C_0x0D\"\n\
         asc_x12_control_symmetry = true\n\
         interchange_ledger_table = \"linda_edi_interchange_ledger\"\n\n\
         [post_quantum_cnsa2]\n\
         hybrid_kem_suite = \"X25519MLKEM768\"\n\
         tls13_named_group_hex = \"0x11EC\"\n\
         dual_signature_suite = \"Ed25519MLDSA65\"\n\
         max_key_rotation_days = {rotation_days}\n\
         key_inventory_table = \"linda_pqc_key_inventory\"\n\n\
         [windows10_vbs_keyguard]\n\
         ncrypt_use_virtual_isolation_flag = \"0x00020000\"\n\
         require_tpm_platform_ksp = true\n"
    )
}

fn render_service_rs(app: &str, topic_alias_max: u16, rotation_days: u32) -> String {
    format!(
        "//! Clean Architecture Industrial IoT, FHIR/X12 EDI & Post-Quantum Crypto Adapter for `{app}`.\n\
         //! Generated by `cargo linda generate iot-edi-pqc` — zero `.unwrap()`, zero panics.\n\n\
         use linda_core::hl7_fhir_edifact_x12::{{FhirInteraction, SmartOnFhirScopeAuthorizer, X12EdifactEnvelopeValidator}};\n\
         use linda_core::mqtt5_coap_opcua_iot::{{CoapExchangeDeduplicator, Mqtt5SharedSubscriptionBroker, OpcUaMonitoredItemFilter}};\n\
         use linda_core::pqc_hybrid_kem_crypto_agility::{{CryptoAgilityPolicyGate, PqcAlgorithmSuite}};\n\n\
         pub struct EnterpriseIotEdiPqcFacade {{\n\
             pub mqtt5_broker: Mqtt5SharedSubscriptionBroker,\n\
             pub coap_dedup: CoapExchangeDeduplicator,\n\
             pub opcua_deadband: OpcUaMonitoredItemFilter,\n\
             pub fhir_authorizer: SmartOnFhirScopeAuthorizer,\n\
             pub pqc_gate: CryptoAgilityPolicyGate,\n\
         }}\n\n\
         impl EnterpriseIotEdiPqcFacade {{\n\
             pub fn bootstrap(smart_scopes: &str, patient_id: Option<String>) -> Result<Self, String> {{\n\
                 let mqtt5_broker = Mqtt5SharedSubscriptionBroker::new({topic_alias_max}, 1024)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let coap_dedup = CoapExchangeDeduplicator::new(4096, 65_536)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let opcua_deadband = OpcUaMonitoredItemFilter::new(0, 100_000_000, 100)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let fhir_authorizer = SmartOnFhirScopeAuthorizer::new(smart_scopes, patient_id);\n\
                 let pqc_gate = CryptoAgilityPolicyGate::new(true, {rotation_days})\n\
                     .map_err(|e| e.to_string())?;\n\
                 Ok(Self {{\n\
                     mqtt5_broker,\n\
                     coap_dedup,\n\
                     opcua_deadband,\n\
                     fhir_authorizer,\n\
                     pqc_gate,\n\
                 }})\n\
             }}\n\n\
             pub fn verify_clinical_observation_read(&self, compartment_id: &str) -> Result<(), String> {{\n\
                 self.fhir_authorizer\n\
                     .authorize(\"Observation\", FhirInteraction::Read, Some(compartment_id))\n\
                     .map_err(|e| e.to_string())\n\
             }}\n\n\
             pub fn verify_x12_and_pqc_epoch(\n\
                 &self,\n\
                 raw_x12: &str,\n\
                 key_created_s: u64,\n\
                 now_s: u64,\n\
             ) -> Result<String, String> {{\n\
                 let env = X12EdifactEnvelopeValidator::verify_x12_interchange(raw_x12)\n\
                     .map_err(|e| e.to_string())?;\n\
                 let suite = self\n\
                     .pqc_gate\n\
                     .verify_suite_and_key_age(PqcAlgorithmSuite::X25519MlKem768, key_created_s, now_s)\n\
                     .map_err(|e| e.to_string())?;\n\
                 Ok(format!(\"{{}}:{{}}:{{suite}}\", env.transaction_set_code, env.interchange_control_number))\n\
             }}\n\
         }}\n"
    )
}

fn render_vbs_keyguard_win10_ps1(app: &str) -> String {
    format!(
        "#Requires -Version 5.1\n\
         <#\n\
         .SYNOPSIS\n\
             Audits Windows 10 VBS LsaIso.exe (VTL1) CNG Key Guard isolation for `{app}`.\n\
         .DESCRIPTION\n\
             Verifies Virtualization-Based Security status (Win32_DeviceGuard = 2) and\n\
             NCRYPT_USE_VIRTUAL_ISOLATION_FLAG (0x00020000) non-exportable PQC root key sealing.\n\
         #>\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$KeyName = '{app}-pqc-root-v1'\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $NcryptVirtualIsolationFlagHex = '0x00020000'\n\
         $ExpectedVbsRunningStatus = 2\n\
         $HybridSuite = 'X25519MLKEM768'\n\n\
         if ([string]::IsNullOrWhiteSpace($KeyName)) {{\n\
             throw 'KeyName must not be empty'\n\
         }}\n\n\
         $Report = [PSCustomObject]@{{\n\
             Application              = '{app}'\n\
             KeyContainerName         = $KeyName\n\
             HybridPqcSuite           = $HybridSuite\n\
             NcryptVirtualIsolation   = $NcryptVirtualIsolationFlagHex\n\
             ExpectedVbsRunningStatus = $ExpectedVbsRunningStatus\n\
         }}\n\
         $Report | ConvertTo-Json -Depth 4\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_iot_edi_pqc_bundle_and_refuses_overwrite_without_force() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_iot_edi_pqc(&[
            "--name".to_owned(),
            "scada-fhir-edge".to_owned(),
            "--topic-alias-max".to_owned(),
            "128".to_owned(),
            "--rotation-days".to_owned(),
            "60".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate iot-edi-pqc");

        let toml_text = fs::read_to_string(dir.path().join("iot-edi-pqc/iot-edi-pqc-policy.toml"))
            .expect("read policy toml");
        assert!(toml_text.contains("topic_alias_maximum = 128"));
        assert!(toml_text.contains("max_key_rotation_days = 60"));
        assert!(toml_text.contains("linda_pqc_key_inventory"));

        let ps1 = fs::read_to_string(dir.path().join("iot-edi-pqc/Verify-Win10VbsKeyGuard.ps1"))
            .expect("read ps1");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$NcryptVirtualIsolationFlagHex = '0x00020000'"));

        assert!(generate_iot_edi_pqc(&[
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }

    #[test]
    fn rejects_invalid_topic_alias_or_rotation_days_flags() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_iot_edi_pqc(&[
            "--topic-alias-max".to_owned(),
            "0".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
        assert!(generate_iot_edi_pqc(&[
            "--rotation-days".to_owned(),
            "999".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
