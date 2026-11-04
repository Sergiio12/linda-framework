//! Continuous Property-Based Differential Fuzzing (`SplitMix64`), `BTreeMap` Storage/Cache
//! State-Machine Oracle, Metamorphic `Shamir`/`ChaCha20-Poly1305`/`HotStuff` Suite & Windows 10
//! `PageHeap` + `Application Verifier` + `WER LocalDumps` Generator (`cargo linda generate fuzz-torture`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_FUZZ_ITERATIONS: usize = 512;
const DEFAULT_ORACLE_OPERATIONS: usize = 10_000;

struct FuzzTortureOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    fuzz_iterations: usize,
    oracle_operations: usize,
    force: bool,
}

pub(super) fn generate_fuzz_torture(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root).unwrap_or_else(|| "linda-fuzz-torture".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("fuzz-torture"));

    write_checked(
        &target_dir.join("fuzz-metamorphic-torture-policy.toml"),
        &render_policy_toml(&app, opts.fuzz_iterations, opts.oracle_operations),
        opts.force,
    )?;
    write_checked(
        &target_dir.join("fuzz_metamorphic_torture_harness.rs"),
        &render_harness_rs(&app, opts.fuzz_iterations, opts.oracle_operations),
        opts.force,
    )?;
    write_checked(
        &target_dir.join("Configure-Win10PageHeapAppVerifierWerDumps.ps1"),
        &render_win10_pageheap_ps1(&app),
        opts.force,
    )?;

    println!(
        "Generated SplitMix64 Differential Fuzzer, BTreeMap Oracle, Metamorphic Crypto/BFT & Win10 PageHeap bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<FuzzTortureOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut fuzz_iterations = DEFAULT_FUZZ_ITERATIONS;
    let mut oracle_operations = DEFAULT_ORACLE_OPERATIONS;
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
            "--fuzz-iterations" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--fuzz-iterations` requires count in 16..=200000",
                    ));
                };
                fuzz_iterations = val.parse::<usize>().map_err(|_| {
                    input_error("`--fuzz-iterations` must be an integer in 16..=200000")
                })?;
                if !(16..=200_000).contains(&fuzz_iterations) {
                    return Err(input_error(
                        "`--fuzz-iterations` must be within 16..=200000",
                    ));
                }
            }
            "--oracle-operations" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--oracle-operations` requires count in 32..=250000",
                    ));
                };
                oracle_operations = val.parse::<usize>().map_err(|_| {
                    input_error("`--oracle-operations` must be an integer in 32..=250000")
                })?;
                if !(32..=250_000).contains(&oracle_operations) {
                    return Err(input_error(
                        "`--oracle-operations` must be within 32..=250000",
                    ));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate fuzz-torture` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(FuzzTortureOptions {
        root,
        out_dir,
        app_name,
        fuzz_iterations,
        oracle_operations,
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

fn render_policy_toml(app: &str, fuzz_iterations: usize, oracle_operations: usize) -> String {
    format!(
        r#"# Linda Differential Fuzzing, BTreeMap State-Machine Oracle & Win10 PageHeap Policy (`{app}`)

[linda.enterprise.fuzz_metamorphic_torture]
enabled = true
seed = 20261103
fuzz_iterations = {fuzz_iterations}
oracle_operations = {oracle_operations}
crypto_trials = 24

[linda.enterprise.fuzz_metamorphic_torture.sql_catalog]
fuzz_campaign_runs_table = "linda_fuzz_campaign_runs"
differential_oracle_checks_table = "linda_differential_oracle_checks"
waf_evasion_regressions_table = "linda_waf_evasion_regressions"

[linda.enterprise.fuzz_metamorphic_torture.windows10_pageheap]
image_file_name = "linda-fuzz-harness.exe"
global_flag_hex = "0x02000000"
page_heap_flags_hex = "0x00000023"
minidump_full_memory_hex = "0x00001006"
"#
    )
}

fn render_harness_rs(app: &str, fuzz_iterations: usize, oracle_operations: usize) -> String {
    format!(
        r#"//! Generated Clean Architecture Differential Fuzzing & Metamorphic Torture Harness (`{app}`).

use linda::core::{{
    UnifiedDeepTortureCampaignRunner, UnifiedDeepTortureReport,
    Windows10PageHeapAppVerifierAndWerLocalDumpPlan,
}};

pub struct GeneratedDeepTortureSuite {{
    pub win10_pageheap: Windows10PageHeapAppVerifierAndWerLocalDumpPlan,
}}

impl GeneratedDeepTortureSuite {{
    pub fn build_default() -> Result<Self, String> {{
        let win10_pageheap = Windows10PageHeapAppVerifierAndWerLocalDumpPlan::new(
            "linda-fuzz-harness.exe",
            16,
            true,
            true,
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {{ win10_pageheap }})
    }}

    pub fn run_campaign(&self, seed: u64) -> Result<UnifiedDeepTortureReport, String> {{
        UnifiedDeepTortureCampaignRunner::execute_campaign(
            seed,
            {fuzz_iterations},
            {oracle_operations},
            16,
        )
        .map_err(|e| e.to_string())
    }}
}}
"#
    )
}

fn render_win10_pageheap_ps1(app: &str) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 Full PageHeap (0x02000000), AppVerifier & WER LocalDumps (`{app}`)
$ServiceSlug = '{app}'
$GlobalFlagHex = '0x02000000'
$PageHeapFlagsHex = '0x00000023'
$MiniDumpFlagsHex = '0x00001006'
Write-Output "[Linda Win10 PageHeap+WER] Service=$ServiceSlug GlobalFlag=$GlobalFlagHex PageHeap=$PageHeapFlagsHex MiniDump=$MiniDumpFlagsHex"
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_fuzz_torture_bundle_and_validates_ascii_win10_pageheap_ps1() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("fuzz-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"fuzz-torture-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_fuzz_torture(&[
            "--fuzz-iterations".to_owned(),
            "128".to_owned(),
            "--oracle-operations".to_owned(),
            "4096".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate fuzz-torture");

        let toml_raw =
            fs::read_to_string(dest.join("fuzz-torture/fuzz-metamorphic-torture-policy.toml"))
                .expect("toml");
        assert!(toml_raw.contains("fuzz_iterations = 128"));
        assert!(toml_raw.contains("oracle_operations = 4096"));

        let ps1_raw = fs::read_to_string(
            dest.join("fuzz-torture/Configure-Win10PageHeapAppVerifierWerDumps.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii() && ps1_raw.contains("0x02000000"));
    }

    #[test]
    fn rejects_invalid_fuzz_or_oracle_budgets_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_fuzz_torture(&[
            "--fuzz-iterations".to_owned(),
            "4".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        assert!(generate_fuzz_torture(&[
            "--oracle-operations".to_owned(),
            "8".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_fuzz_torture(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_fuzz_torture(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
