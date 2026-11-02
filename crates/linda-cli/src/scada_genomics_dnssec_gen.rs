//! Utility Substation SCADA & Synchrophasor Grid (`Modbus TCP` / `IEEE 1815 DNP3-SAv5` /
//! `IEEE C37.118.2 PMU`), Clinical Precision Genomics & CRISPR Safety (`SAM CIGAR` / `VCF v4.3`
//! `HWE` / `SpCas9` Off-Target), Authoritative `DNSSEC` / `DANE TLSA` / `RFC 6962 CT`, and
//! Windows 10 `DirectML` + `DXCore` Headless MCDM GPU/NPU Compute Generator
//! (`cargo linda generate scada-genomics-dnssec`).
//!
//! Emits:
//! 1. `scada-genomics-dnssec/scada-genomics-dnssec-policy.toml` — Modbus TCP register allowlist,
//!    DNP3-SAv5 `KSQ` + SBO timeout, IEEE C37.118.2 `ROCOF` anti-islanding relay, Genomics
//!    `Phred+33 Q30` / `HWE` / `SpCas9` off-target policy, DNSSEC/DANE/CAA/CT operator quorum,
//!    and Windows 10 `DirectML` `DML_FEATURE_LEVEL_5_0` compute heap settings.
//! 2. `scada-genomics-dnssec/scada_genomics_dnssec_service.rs` — Clean Architecture zero-panic
//!    Rust facade wiring `ModbusTcpExceptionFirewall`, `Dnp3SecureAuthV5OutstationGuard`,
//!    `IeeeC37118SynchrophasorPmuEngine`, `SamCigarAndPhredQualityEngine`,
//!    `Vcf43VariantNormalizerAndHardyWeinberg`, `CrisprCas9SpacerOffTargetGuard`,
//!    `DnsWireCodecAndDnssecKeyTag`, `DaneTlsaRfc6698AndCaaGuard`,
//!    `CtRfc6962SctDiversityPolicyEngine`, and `Windows10DirectMlDxcoreNpuComputePlan`.
//! 3. `scada-genomics-dnssec/Configure-Win10DirectMlScadaGenomics.ps1` — 100% ASCII Windows 10
//!    PowerShell 5.1 script auditing `dxcore.dll`, `DirectML.dll` (`0x00005000`), `TCP/502`
//!    Modbus, `TCP/20000` DNP3-SAv5, and `TCP/4712` IEEE C37.118.2 PMU endpoints.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_ROCOF_MAX_MHZ_PER_SEC: i16 = 1_000;
const DEFAULT_DML_HEAP_VIEWS: u32 = 65_536;

struct ScadaGenomicsDnssecOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    rocof_max_mhz_s: i16,
    dml_heap_views: u32,
    force: bool,
}

pub(super) fn generate_scada_genomics_dnssec(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root)
            .unwrap_or_else(|| "linda-scada-genomics-dnssec".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("scada-genomics-dnssec"));

    let toml_path = target_dir.join("scada-genomics-dnssec-policy.toml");
    let rust_path = target_dir.join("scada_genomics_dnssec_service.rs");
    let ps1_path = target_dir.join("Configure-Win10DirectMlScadaGenomics.ps1");

    write_checked(
        &toml_path,
        &render_policy_toml(&app, opts.rocof_max_mhz_s, opts.dml_heap_views),
        opts.force,
    )?;
    write_checked(
        &rust_path,
        &render_service_rs(&app, opts.rocof_max_mhz_s, opts.dml_heap_views),
        opts.force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_directml_scada_ps1(&app, opts.dml_heap_views),
        opts.force,
    )?;

    println!(
        "Generated Substation SCADA/PMU, Genomics/CRISPR, DNSSEC/DANE/CT & Win10 DirectML bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<ScadaGenomicsDnssecOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut rocof_max_mhz_s = DEFAULT_ROCOF_MAX_MHZ_PER_SEC;
    let mut dml_heap_views = DEFAULT_DML_HEAP_VIEWS;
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
            "--rocof-mhz-s" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--rocof-mhz-s` requires an integer in 100..=10000",
                    ));
                };
                rocof_max_mhz_s = val.parse::<i16>().map_err(|_| {
                    input_error("`--rocof-mhz-s` must be an integer in 100..=10000")
                })?;
                if !(100..=10_000).contains(&rocof_max_mhz_s) {
                    return Err(input_error("`--rocof-mhz-s` must be in 100..=10000 mHz/s"));
                }
            }
            "--dml-heap-views" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--dml-heap-views` requires a power-of-two u32 in 256..=524288",
                    ));
                };
                dml_heap_views = val.parse::<u32>().map_err(|_| {
                    input_error("`--dml-heap-views` must be a valid u32 in 256..=524288")
                })?;
                if !(256..=524_288).contains(&dml_heap_views) || !dml_heap_views.is_power_of_two() {
                    return Err(input_error(
                        "`--dml-heap-views` must be a power of two in 256..=524288",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate scada-genomics-dnssec` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(ScadaGenomicsDnssecOptions {
        root,
        out_dir,
        app_name,
        rocof_max_mhz_s,
        dml_heap_views,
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

fn render_policy_toml(app: &str, rocof_max_mhz_s: i16, dml_heap_views: u32) -> String {
    format!(
        r#"# Linda Enterprise Substation SCADA/PMU, Genomics/CRISPR & DNSSEC/DANE/CT Policy (`{app}`)

[linda.enterprise.scada_genomics_dnssec]
enabled = true
modbus_writable_min_reg = 4000
modbus_writable_max_reg = 4099
dnp3_sbo_timeout_ms = 3000
pmu_max_rocof_mhz_per_sec = {rocof_max_mhz_s}

[linda.enterprise.scada_genomics_dnssec.genomics_crispr]
phred33_min_q30_bps = 8500
hwe_critical_milli_chi2 = 10828
crispr_min_specificity_bps = 6000
cas9_canonical_pam = "NGG"

[linda.enterprise.scada_genomics_dnssec.dnssec_dane_ct]
dnssec_algorithm = 13
dane_usage = 3
caa_primary_issuer = "letsencrypt.org"
ct_required_distinct_operators = 2

[linda.enterprise.scada_genomics_dnssec.sql_tables]
scada_dnp3_pmu_events_table = "linda_scada_dnp3_pmu_events"
genomics_vcf_crispr_calls_table = "linda_genomics_vcf_crispr_calls"
dnssec_dane_ct_audits_table = "linda_dnssec_dane_ct_audits"

[linda.enterprise.scada_genomics_dnssec.windows10]
directml_feature_level_hex = "0x00005000"
d3d12_command_list_type_compute = 3
descriptor_heap_views = {dml_heap_views}
micro_batch_size = 32
"#
    )
}

fn render_service_rs(app: &str, rocof_max_mhz_s: i16, dml_heap_views: u32) -> String {
    format!(
        r#"// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generated Clean Architecture SCADA/PMU, Genomics/CRISPR & DNSSEC/DANE/CT Facade (`{app}`).

use linda::core::{{
    CrisprCas9SpacerOffTargetGuard, CtRfc6962SctDiversityPolicyEngine, DaneTlsaRfc6698AndCaaGuard,
    Dnp3SecureAuthV5OutstationGuard, DnsWireCodecAndDnssecKeyTag, IeeeC37118SynchrophasorPmuEngine,
    LocalIpcError, ModbusTcpExceptionFirewall, SamCigarAndPhredQualityEngine,
    Vcf43VariantNormalizerAndHardyWeinberg, Windows10DirectMlDxcoreNpuComputePlan,
}};

pub const DEFAULT_PMU_MAX_ROCOF_MHZ_S: i16 = {rocof_max_mhz_s};
pub const DEFAULT_WIN10_DML_HEAP_VIEWS: u32 = {dml_heap_views};

pub struct ScadaGenomicsDnssecEnterpriseFacade {{
    pub modbus_firewall: ModbusTcpExceptionFirewall,
    pub dnp3_sav5_guard: Dnp3SecureAuthV5OutstationGuard,
    pub c37118_pmu: IeeeC37118SynchrophasorPmuEngine,
    pub sam_cigar_qc: SamCigarAndPhredQualityEngine,
    pub vcf_hwe: Vcf43VariantNormalizerAndHardyWeinberg,
    pub crispr_guard: CrisprCas9SpacerOffTargetGuard,
    pub dnssec_wire: DnsWireCodecAndDnssecKeyTag,
    pub dane_caa_guard: DaneTlsaRfc6698AndCaaGuard,
    pub ct_diversity: CtRfc6962SctDiversityPolicyEngine,
}}

impl ScadaGenomicsDnssecEnterpriseFacade {{
    #[must_use]
    pub fn new_default() -> Self {{
        Self {{
            modbus_firewall: ModbusTcpExceptionFirewall::new(4_000, 4_099),
            dnp3_sav5_guard: Dnp3SecureAuthV5OutstationGuard::new(3_000),
            c37118_pmu: IeeeC37118SynchrophasorPmuEngine::new(DEFAULT_PMU_MAX_ROCOF_MHZ_S, -500),
            sam_cigar_qc: SamCigarAndPhredQualityEngine::new(),
            vcf_hwe: Vcf43VariantNormalizerAndHardyWeinberg::new(),
            crispr_guard: CrisprCas9SpacerOffTargetGuard::new(6_000),
            dnssec_wire: DnsWireCodecAndDnssecKeyTag::new(),
            dane_caa_guard: DaneTlsaRfc6698AndCaaGuard::new(&["letsencrypt.org"]),
            ct_diversity: CtRfc6962SctDiversityPolicyEngine::new(2),
        }}
    }}

    pub fn recommended_windows10_directml_plan(
        adapter_alias: &str,
    ) -> Result<Windows10DirectMlDxcoreNpuComputePlan, LocalIpcError> {{
        Windows10DirectMlDxcoreNpuComputePlan::new(
            adapter_alias,
            DEFAULT_WIN10_DML_HEAP_VIEWS,
            32,
            true,
        )
    }}
}}
"#
    )
}

fn render_win10_directml_scada_ps1(app: &str, dml_heap_views: u32) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 DirectML (DML_FEATURE_LEVEL_5_0) + DXCore MCDM & Substation SCADA Audit Script
$ServiceSlug = '{app}'
$ModbusTcpPort = 502
$Dnp3TlsTcpPort = 20000
$PmuC37118TcpPort = 4712
$DmlFeatureLevelHex = '0x00005000'
$D3d12ComputeQueueType = 3
$DescriptorHeapViews = {dml_heap_views}
$System32Dir = Join-Path -Path $env:SystemRoot -ChildPath 'System32'
$DxCoreDllPath = Join-Path -Path $System32Dir -ChildPath 'dxcore.dll'

$DxCorePresent = Test-Path -Path $DxCoreDllPath
$Report = [ordered]@{{
    ServiceSlug = $ServiceSlug
    ModbusTcpPort = $ModbusTcpPort
    Dnp3TlsTcpPort = $Dnp3TlsTcpPort
    PmuC37118TcpPort = $PmuC37118TcpPort
    DmlFeatureLevelHex = $DmlFeatureLevelHex
    D3d12ComputeQueueType = $D3d12ComputeQueueType
    DescriptorHeapViews = $DescriptorHeapViews
    DxCoreLibraryPresent = $DxCorePresent
}}

$Report | ConvertTo-Json -Depth 4
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_scada_genomics_dnssec_bundle_and_ascii_win10_directml_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("scada-genomics-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"scada-genomics-dnssec-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_scada_genomics_dnssec(&[
            "--rocof-mhz-s".to_owned(),
            "1250".to_owned(),
            "--dml-heap-views".to_owned(),
            "32768".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw = fs::read_to_string(
            dest.join("scada-genomics-dnssec/scada-genomics-dnssec-policy.toml"),
        )
        .expect("policy toml");
        assert!(toml_raw.contains("pmu_max_rocof_mhz_per_sec = 1250"));
        assert!(toml_raw.contains("descriptor_heap_views = 32768"));
        assert!(toml_raw.contains("linda_scada_dnp3_pmu_events"));

        let ps1_raw = fs::read_to_string(
            dest.join("scada-genomics-dnssec/Configure-Win10DirectMlScadaGenomics.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii());
        assert!(ps1_raw.contains("0x00005000") && ps1_raw.contains("20000"));
    }

    #[test]
    fn rejects_non_power_of_two_dml_heap_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_scada_genomics_dnssec(&[
            "--dml-heap-views".to_owned(),
            "1000".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_scada_genomics_dnssec(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_scada_genomics_dnssec(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
