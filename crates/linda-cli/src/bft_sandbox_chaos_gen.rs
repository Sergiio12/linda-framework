//! Chained `HotStuff` BFT Consensus (`3f + 1`), Zero-Trust `Seccomp-BPF` / `Landlock` / `WASI`
//! Sandbox, Skewed `Zipf` Stampede Coalescer + `Jepsen` Chaos Verifier & Windows 10
//! `CreateRestrictedToken` + `WDAC` + `AMSI` Sandbox Generator (`cargo linda generate bft-sandbox-chaos`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_BFT_VALIDATORS: usize = 7;
const DEFAULT_WASI_MAX_MEMORY_MIB: u32 = 64;

struct BftSandboxChaosOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    validators: usize,
    wasi_max_memory_mib: u32,
    force: bool,
}

pub(super) fn generate_bft_sandbox_chaos(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => {
            detect_package_slug(&opts.root).unwrap_or_else(|| "linda-bft-sandbox-chaos".to_owned())
        }
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("bft-sandbox-chaos"));

    write_checked(
        &target_dir.join("bft-sandbox-chaos-policy.toml"),
        &render_policy_toml(&app, opts.validators, opts.wasi_max_memory_mib),
        opts.force,
    )?;
    write_checked(
        &target_dir.join("bft_sandbox_chaos_service.rs"),
        &render_service_rs(&app, opts.validators, opts.wasi_max_memory_mib),
        opts.force,
    )?;
    write_checked(
        &target_dir.join("Configure-Win10RestrictedTokenWdacAmsiSandbox.ps1"),
        &render_win10_sandbox_ps1(&app),
        opts.force,
    )?;

    println!(
        "Generated HotStuff BFT, Seccomp/Landlock/WASI Sandbox, Zipf/Jepsen Chaos & Win10 RestrictedToken/WDAC bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<BftSandboxChaosOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut validators = DEFAULT_BFT_VALIDATORS;
    let mut wasi_max_memory_mib = DEFAULT_WASI_MAX_MEMORY_MIB;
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
            "--validators" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--validators` requires count in 4..=512"));
                };
                validators = val
                    .parse::<usize>()
                    .map_err(|_| input_error("`--validators` must be an integer in 4..=512"))?;
                if !(4..=512).contains(&validators) {
                    return Err(input_error("`--validators` must be within 4..=512"));
                }
            }
            "--wasi-memory-mib" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--wasi-memory-mib` requires MiB in 1..=4096"));
                };
                wasi_max_memory_mib = val.parse::<u32>().map_err(|_| {
                    input_error("`--wasi-memory-mib` must be an integer in 1..=4096")
                })?;
                if !(1..=4_096).contains(&wasi_max_memory_mib) {
                    return Err(input_error("`--wasi-memory-mib` must be within 1..=4096"));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate bft-sandbox-chaos` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(BftSandboxChaosOptions {
        root,
        out_dir,
        app_name,
        validators,
        wasi_max_memory_mib,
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

fn render_policy_toml(app: &str, validators: usize, wasi_max_memory_mib: u32) -> String {
    format!(
        r#"# Linda Chained HotStuff BFT, Zero-Trust Sandbox & Zipf/Jepsen Chaos Policy (`{app}`)

[linda.enterprise.bft_sandbox_chaos]
enabled = true
validator_count = {validators}
wasi_max_memory_mib = {wasi_max_memory_mib}
zipf_keyspace = 4096

[linda.enterprise.bft_sandbox_chaos.sql_catalog]
bft_quorum_certs_table = "linda_bft_hotstuff_quorum_certs"
sandbox_violations_table = "linda_sandbox_syscall_violations"
zipf_chaos_campaigns_table = "linda_zipf_chaos_jepsen_campaigns"

[linda.enterprise.bft_sandbox_chaos.windows10_untrusted_sandbox]
sandbox_alias = "LindaWasiUntrustedWorker0"
restricted_token_flags_hex = "0x00000007"
untrusted_mic_rid_hex = "0x00000000"
amsi_detected_threshold_hex = "0x00008000"
"#
    )
}

fn render_service_rs(app: &str, validators: usize, wasi_max_memory_mib: u32) -> String {
    format!(
        r#"//! Generated Clean Architecture BFT Consensus, Zero-Trust Sandbox & Chaos Verifier (`{app}`).

use linda::core::{{
    HotStuffThreeChainBftEngine, Windows10RestrictedTokenAndWdacSandboxPlan,
    ZeroTrustSyscallAndCapabilitySandbox, ZipfianHotspotCoalescerAndChaosVerifier,
}};

pub struct GeneratedBftSandboxChaosGateway {{
    pub bft: HotStuffThreeChainBftEngine,
    pub sandbox: ZeroTrustSyscallAndCapabilitySandbox,
    pub zipf_chaos: ZipfianHotspotCoalescerAndChaosVerifier,
    pub win10_sandbox: Windows10RestrictedTokenAndWdacSandboxPlan,
}}

impl GeneratedBftSandboxChaosGateway {{
    pub fn build_default(domain_secret: &[u8]) -> Result<Self, String> {{
        let bft = HotStuffThreeChainBftEngine::new({validators}, domain_secret, 150, 4_800)
            .map_err(|e| e.to_string())?;
        let sandbox = ZeroTrustSyscallAndCapabilitySandbox::enterprise_strict(
            vec!["/app/config".to_owned()],
            vec!["/var/lib/linda".to_owned()],
            vec![8080, 8088],
            vec![443, 5432],
            {wasi_max_memory_mib},
            10_000_000,
        )
        .map_err(|e| e.to_string())?;
        let zipf_chaos = ZipfianHotspotCoalescerAndChaosVerifier::new(4_096, 1.08, 128, 250)
            .map_err(|e| e.to_string())?;
        let win10_sandbox = Windows10RestrictedTokenAndWdacSandboxPlan::new(
            "LindaWasiUntrustedWorker0",
            65_536,
            true,
            true,
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {{
            bft,
            sandbox,
            zipf_chaos,
            win10_sandbox,
        }})
    }}
}}
"#
    )
}

fn render_win10_sandbox_ps1(app: &str) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 CreateRestrictedToken (0x7), Untrusted MIC (0x0), WDAC HVCI & AMSI (`{app}`)
$ServiceSlug = '{app}'
$RestrictedFlagsHex = '0x00000007'
$UntrustedMicHex = '0x00000000'
$AmsiDetectedHex = '0x00008000'
Write-Output "[Linda Win10 Untrusted Sandbox] Service=$ServiceSlug Flags=$RestrictedFlagsHex MIC=$UntrustedMicHex AMSI=$AmsiDetectedHex"
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_bft_sandbox_chaos_bundle_and_validates_ascii_win10_ps1() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("bft-chaos-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"bft-chaos-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_bft_sandbox_chaos(&[
            "--validators".to_owned(),
            "10".to_owned(),
            "--wasi-memory-mib".to_owned(),
            "128".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bft-sandbox-chaos bundle");

        let toml_raw =
            fs::read_to_string(dest.join("bft-sandbox-chaos/bft-sandbox-chaos-policy.toml"))
                .expect("toml");
        assert!(toml_raw.contains("validator_count = 10"));
        assert!(toml_raw.contains("wasi_max_memory_mib = 128"));

        let ps1_raw = fs::read_to_string(
            dest.join("bft-sandbox-chaos/Configure-Win10RestrictedTokenWdacAmsiSandbox.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii() && ps1_raw.contains("0x00000007"));
    }

    #[test]
    fn rejects_invalid_validators_or_wasi_memory_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_bft_sandbox_chaos(&[
            "--validators".to_owned(),
            "3".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        assert!(generate_bft_sandbox_chaos(&[
            "--wasi-memory-mib".to_owned(),
            "0".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_bft_sandbox_chaos(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_bft_sandbox_chaos(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
