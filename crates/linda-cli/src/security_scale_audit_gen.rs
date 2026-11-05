//! OWASP API Top-10 Red-Team Pentest, RFC 9112 Edge WAF, Multi-Core Scalability Stress
//! & Windows 10 `SO_CONDITIONAL_ACCEPT` DDoS Shield Generator
//! (`cargo linda generate security-scale-audit`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_WAF_MAX_BODY_BYTES: usize = 262_144;
const DEFAULT_BENCH_WORKERS: usize = 8;

struct SecurityScaleAuditOptions {
    root: PathBuf,
    out_dir: Option<PathBuf>,
    app_name: Option<String>,
    waf_max_body_bytes: usize,
    bench_workers: usize,
    force: bool,
}

pub(super) fn generate_security_scale_audit(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let opts = parse_options(arguments)?;
    let app = match opts.app_name {
        Some(name) => name,
        None => detect_package_slug(&opts.root)
            .unwrap_or_else(|| "linda-security-scale-audit".to_owned()),
    };
    let target_dir = opts
        .out_dir
        .unwrap_or_else(|| opts.root.join("security-scale-audit"));

    write_checked(
        &target_dir.join("security-scale-audit-policy.toml"),
        &render_policy_toml(&app, opts.waf_max_body_bytes, opts.bench_workers),
        opts.force,
    )?;
    write_checked(
        &target_dir.join("security_scale_audit_service.rs"),
        &render_service_rs(&app, opts.waf_max_body_bytes, opts.bench_workers),
        opts.force,
    )?;
    write_checked(
        &target_dir.join("Configure-Win10ConditionalAcceptDdosShield.ps1"),
        &render_win10_ddos_ps1(&app),
        opts.force,
    )?;

    println!(
        "Generated OWASP Red-Team WAF, Multi-Core Scalability & Win10 DDoS Shield bundle for `{app}` -> {}",
        target_dir.display()
    );
    Ok(())
}

fn parse_options(arguments: &[String]) -> Result<SecurityScaleAuditOptions, Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir = None;
    let mut app_name = None;
    let mut waf_max_body_bytes = DEFAULT_WAF_MAX_BODY_BYTES;
    let mut bench_workers = DEFAULT_BENCH_WORKERS;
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
            "--waf-max-body" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error(
                        "`--waf-max-body` requires bytes in 512..=16777216",
                    ));
                };
                waf_max_body_bytes = val.parse::<usize>().map_err(|_| {
                    input_error("`--waf-max-body` must be an integer in 512..=16777216")
                })?;
                if !(512..=16_777_216).contains(&waf_max_body_bytes) {
                    return Err(input_error(
                        "`--waf-max-body` must be within 512..=16777216 bytes",
                    ));
                }
            }
            "--bench-workers" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    return Err(input_error("`--bench-workers` requires threads in 1..=32"));
                };
                bench_workers = val
                    .parse::<usize>()
                    .map_err(|_| input_error("`--bench-workers` must be an integer in 1..=32"))?;
                if !(1..=32).contains(&bench_workers) {
                    return Err(input_error("`--bench-workers` must be within 1..=32"));
                }
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate security-scale-audit` flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    Ok(SecurityScaleAuditOptions {
        root,
        out_dir,
        app_name,
        waf_max_body_bytes,
        bench_workers,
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

fn render_policy_toml(app: &str, waf_max_body_bytes: usize, bench_workers: usize) -> String {
    format!(
        r#"# Linda Enterprise Security Red-Team WAF & Multi-Core Scalability Policy (`{app}`)

[linda.enterprise.security_scale_audit]
enabled = true
waf_max_body_bytes = {waf_max_body_bytes}
waf_max_headers = 64
bench_cache_capacity = 4096
bench_workers = {bench_workers}

[linda.enterprise.security_scale_audit.sql_catalog]
waf_events_table = "linda_security_waf_pentest_events"
scalability_benchmarks_table = "linda_scalability_load_benchmarks"
noisy_neighbor_audits_table = "linda_noisy_neighbor_quota_audits"

[linda.enterprise.security_scale_audit.windows10_ddos_shield]
listener_alias = "LindaEdgeHttpListener"
listen_port = 8088
so_conditional_accept_hex = "0x00003002"
syn_attack_protect = 1
"#
    )
}

fn render_service_rs(app: &str, waf_max_body_bytes: usize, bench_workers: usize) -> String {
    format!(
        r#"//! Generated Clean Architecture Security Red-Team & Multi-Core Scalability Harness (`{app}`).

use linda::core::{{
    HttpEdgeWafAndRequestSmugglingGuard, MultiCoreScalabilityStressEngine,
    SecurityRedTeamAuditSuite, Windows10DefenderNetworkProtectionAndSynAttackPlan,
}};

pub struct GeneratedSecurityScaleGateway {{
    pub waf: HttpEdgeWafAndRequestSmugglingGuard,
    pub red_team: SecurityRedTeamAuditSuite,
    pub scalability: MultiCoreScalabilityStressEngine,
    pub win10_ddos: Windows10DefenderNetworkProtectionAndSynAttackPlan,
    pub bench_workers: usize,
}}

impl GeneratedSecurityScaleGateway {{
    pub fn build_default() -> Result<Self, String> {{
        let waf = HttpEdgeWafAndRequestSmugglingGuard::new({waf_max_body_bytes}, 64, 4_096)
            .map_err(|e| e.to_string())?;
        let scalability = MultiCoreScalabilityStressEngine::new(4_096, 2_048)
            .map_err(|e| e.to_string())?;
        let win10_ddos = Windows10DefenderNetworkProtectionAndSynAttackPlan::new(
            "LindaEdgeHttpListener",
            8088,
            16_384,
            true,
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {{
            waf,
            red_team: SecurityRedTeamAuditSuite,
            scalability,
            win10_ddos,
            bench_workers: {bench_workers},
        }})
    }}
}}
"#
    )
}

fn render_win10_ddos_ps1(app: &str) -> String {
    format!(
        r#"#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Linda Windows 10 SO_CONDITIONAL_ACCEPT (0x3002), SynAttackProtect & Defender NetworkProtection (`{app}`)
$ServiceSlug = '{app}'
$SoConditionalAcceptHex = '0x00003002'
$SynAttackProtect = 1
$NetworkProtectionMode = 1
Write-Output "[Linda Win10 Security & Scale Shield] Service=$ServiceSlug CondAccept=$SoConditionalAcceptHex SynProtect=$SynAttackProtect NetProtect=$NetworkProtectionMode"
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_security_scale_audit_bundle_and_validates_ascii_win10_ps1() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dest = tmp.path().join("sec-scale-app");
        fs::create_dir_all(&dest).expect("mkdir");
        fs::write(
            dest.join("Cargo.toml"),
            "[package]\nname = \"sec-scale-es\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        generate_security_scale_audit(&[
            "--waf-max-body".to_owned(),
            "524288".to_owned(),
            "--bench-workers".to_owned(),
            "12".to_owned(),
            "--path".to_owned(),
            dest.to_string_lossy().into_owned(),
        ])
        .expect("generate bundle");

        let toml_raw =
            fs::read_to_string(dest.join("security-scale-audit/security-scale-audit-policy.toml"))
                .expect("toml");
        assert!(toml_raw.contains("waf_max_body_bytes = 524288"));
        assert!(toml_raw.contains("bench_workers = 12"));

        let ps1_raw = fs::read_to_string(
            dest.join("security-scale-audit/Configure-Win10ConditionalAcceptDdosShield.ps1"),
        )
        .expect("ps1");
        assert!(ps1_raw.is_ascii() && ps1_raw.contains("0x00003002"));
    }

    #[test]
    fn rejects_invalid_waf_or_workers_and_refuses_overwrite_without_force() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(generate_security_scale_audit(&[
            "--waf-max-body".to_owned(),
            "64".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        assert!(generate_security_scale_audit(&[
            "--bench-workers".to_owned(),
            "99".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_security_scale_audit(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("first generate");
        assert!(generate_security_scale_audit(&[
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .is_err());
    }
}
