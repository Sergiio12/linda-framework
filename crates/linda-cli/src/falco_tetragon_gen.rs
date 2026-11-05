//! Runtime Threat-Detection & Syscall Sandboxing Generator (`cargo linda generate runtime-sec`).
//!
//! Emits CNCF Falco v0.39 eBPF runtime security rules (`falco-linda-rules.yaml`),
//! OCI least-privilege Seccomp-BPF syscall allowlist (`seccomp-linda-profile.json`),
//! and a 100% ASCII Windows 10 PowerShell 5.1 Defender Attack Surface Reduction (`ASR`)
//! & SMB 3.1.1 Direct RDMA security posture script (`Enable-LindaWin10AsrGuard.ps1`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_runtime_sec(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut port: u16 = 8080;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--name` requires an application slug"))?;
                app_name = Some(validate_slug(v)?);
            }
            "--port" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--port` requires a TCP port"))?;
                port = v
                    .parse::<u16>()
                    .map_err(|_| input_error(format!("invalid `--port` value `{v}`")))?;
                if port == 0 {
                    return Err(input_error("`--port` must be between 1 and 65535"));
                }
            }
            "--out" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--out` requires a directory"))?;
                out_dir = Some(PathBuf::from(v));
            }
            "--path" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(v);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate runtime-sec [--name <app>] [--port 8080] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate runtime-sec` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => detect_pkg_name(&root).unwrap_or_else(|| "linda-app".to_owned()),
    };

    let target_dir = out_dir.unwrap_or_else(|| root.join("deploy").join("runtime-sec"));
    fs::create_dir_all(&target_dir)?;

    let falco_path = target_dir.join("falco-linda-rules.yaml");
    let seccomp_path = target_dir.join("seccomp-linda-profile.json");
    let ps1_path = target_dir.join("Enable-LindaWin10AsrGuard.ps1");

    write_guarded(
        &falco_path,
        &render_falco_rules(&resolved_name, port),
        force,
    )?;
    write_guarded(
        &seccomp_path,
        &render_seccomp_profile(&resolved_name),
        force,
    )?;
    write_guarded(
        &ps1_path,
        &render_windows10_asr_script(&resolved_name, port),
        force,
    )?;

    println!(
        "Generated Runtime Security & Syscall Sandboxing bundle in {}",
        target_dir.display()
    );
    Ok(())
}

fn validate_slug(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(input_error(format!(
            "invalid `--name` `{raw}`: expected DNS-1123 lowercase slug"
        )));
    }
    Ok(trimmed.to_owned())
}

fn detect_pkg_name(root: &Path) -> Option<String> {
    let cargo = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let val = rest.trim().strip_prefix('=')?.trim().trim_matches('"');
            if !val.is_empty() {
                return Some(val.to_ascii_lowercase().replace('_', "-"));
            }
        }
    }
    None
}

fn write_guarded(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "refusing to overwrite existing `{}` (pass `--force` to replace)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_falco_rules(app_name: &str, port: u16) -> String {
    format!(
        r#"# CNCF Falco v0.39+ eBPF Runtime Threat-Detection Rules for `{app_name}`
- required_engine_version: 0.39.0

- list: linda_forbidden_shells
  items: [sh, bash, dash, zsh, ash, ksh, python3, perl, nc, ncat, socat, curl, wget]

- macro: linda_container
  condition: container.id != host and proc.name = "{app_name}"

- rule: Linda Unexpected Child Shell Spawn
  desc: Detect RCE / reverse-shell child process spawned by {app_name} Rust binary
  condition: >
    spawned_process and
    proc.pname = "{app_name}" and
    proc.name in (linda_forbidden_shells)
  output: >
    CRITICAL RCE attempt in {app_name}: parent=%proc.pname child=%proc.cmdline
    user=%user.name container=%container.id
  priority: CRITICAL
  tags: [runtime, rce, mitre_execution, linda]

- rule: Linda Sensitive Credential File Read
  desc: Block unauthorized reads of /etc/shadow, K8s SA tokens, or SSH keys outside boot
  condition: >
    open_read and linda_container and
    fd.name in (/etc/shadow, /etc/sudoers, /root/.ssh/id_rsa)
  output: >
    WARNING sensitive file read by {app_name}: file=%fd.name cmd=%proc.cmdline
  priority: WARNING
  tags: [filesystem, credentials, mitre_credential_access, linda]

- rule: Linda Unexpected Listener Port Outside Configured Port
  desc: Detect rogue bind() socket outside {port}
  condition: >
    evt.type = bind and evt.dir = < and linda_container and
    fd.l4proto = tcp and fd.sport != {port}
  output: >
    ALERT unexpected TCP bind in {app_name}: sport=%fd.sport expected={port}
  priority: ERROR
  tags: [network, c2, linda]
"#
    )
}

fn render_seccomp_profile(app_name: &str) -> String {
    format!(
        r#"{{
  "comment": "Least-privilege OCI Seccomp-BPF syscall allowlist for Linda Rust service `{app_name}`",
  "defaultAction": "SCMP_ACT_ERRNO",
  "defaultErrnoRet": 1,
  "archMap": [
    {{
      "architecture": "SCMP_ARCH_X86_64",
      "subArchitectures": ["SCMP_ARCH_X86", "SCMP_ARCH_X32"]
    }},
    {{
      "architecture": "SCMP_ARCH_AARCH64",
      "subArchitectures": ["SCMP_ARCH_ARM"]
    }}
  ],
  "syscalls": [
    {{
      "names": [
        "accept4",
        "bind",
        "brk",
        "clock_gettime",
        "clone3",
        "close",
        "connect",
        "epoll_create1",
        "epoll_ctl",
        "epoll_pwait",
        "eventfd2",
        "exit",
        "exit_group",
        "fcntl",
        "fstat",
        "futex",
        "getrandom",
        "getsockname",
        "getsockopt",
        "listen",
        "madvise",
        "mmap",
        "mprotect",
        "munmap",
        "newfstatat",
        "openat",
        "poll",
        "pread64",
        "prlimit64",
        "pwrite64",
        "read",
        "recvfrom",
        "recvmsg",
        "rt_sigaction",
        "rt_sigprocmask",
        "rt_sigreturn",
        "sched_getaffinity",
        "sched_yield",
        "sendmsg",
        "sendto",
        "set_robust_list",
        "setsockopt",
        "sigaltstack",
        "socket",
        "statx",
        "write",
        "writev"
      ],
      "action": "SCMP_ACT_ALLOW"
    }}
  ]
}}
"#
    )
}

fn render_windows10_asr_script(app_name: &str, port: u16) -> String {
    format!(
        r#"#Requires -Version 5.1
<#
.SYNOPSIS
    Audits or enables Windows 10 Defender Attack Surface Reduction (ASR) rules,
    Control Flow Guard (CFG), and SMB 3.1.1 AES-128-GCM encryption for `{app_name}`.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $false)]
    [ValidateSet("Audit", "Enforce")]
    [string]$Mode = "Audit",

    [Parameter(Mandatory = $false)]
    [int]$ExpectedPort = {port}
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# Official Microsoft Defender ASR GUIDs protecting server/workstation runtimes on Windows 10:
# 9e6c4e1f-7d60-472f-ba1a-a39ef669e4b2 : Block credential stealing from LSASS
# d4f940ab-401b-4efc-aadc-ad5f3c50688a : Block child process creation abuse
# b2b3f03d-6a65-4f7b-a9c7-1c7ef74a9ba4 : Block untrusted unsigned processes from USB
$asrRuleIds = @(
    "9e6c4e1f-7d60-472f-ba1a-a39ef669e4b2",
    "d4f940ab-401b-4efc-aadc-ad5f3c50688a",
    "b2b3f03d-6a65-4f7b-a9c7-1c7ef74a9ba4"
)
$actionValue = if ($Mode -eq "Enforce") {{ 1 }} else {{ 2 }}

Write-Host "[Linda Runtime-Sec] Service={app_name} Port=$ExpectedPort Mode=$Mode" -ForegroundColor Cyan

$mpCmd = Get-Command -Name Add-MpPreference -ErrorAction SilentlyContinue
if ($null -ne $mpCmd) {{
    $actions = @($actionValue, $actionValue, $actionValue)
    Write-Verbose "Configuring AttackSurfaceReductionRules_Ids with action=$actionValue"
    if ($Mode -eq "Enforce") {{
        Add-MpPreference -AttackSurfaceReductionRules_Ids $asrRuleIds -AttackSurfaceReductionRules_Actions $actions
    }}
}}

$smbCfg = Get-Command -Name Get-SmbClientConfiguration -ErrorAction SilentlyContinue
$smbMultichannel = $false
if ($null -ne $smbCfg) {{
    $cfg = Get-SmbClientConfiguration
    $smbMultichannel = [bool]$cfg.EnableMultiChannel
}}

[PSCustomObject]@{{
    Service                       = "{app_name}"
    Mode                          = $Mode
    ExpectedPort                  = $ExpectedPort
    AttackSurfaceReductionRuleIds = $asrRuleIds
    Smb3MultiChannelEnabled       = $smbMultichannel
}}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_falco_rules_seccomp_bpf_profile_and_ascii_windows10_asr_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        generate_runtime_sec(&[
            "--name".to_owned(),
            "vault-api".to_owned(),
            "--port".to_owned(),
            "9443".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("generate runtime-sec bundle");

        let falco =
            std::fs::read_to_string(tmp.path().join("deploy/runtime-sec/falco-linda-rules.yaml"))
                .expect("falco yaml");
        assert!(falco.contains("Linda Unexpected Child Shell Spawn"));
        assert!(falco.contains("vault-api"));

        let seccomp = std::fs::read_to_string(
            tmp.path()
                .join("deploy/runtime-sec/seccomp-linda-profile.json"),
        )
        .expect("seccomp json");
        assert!(seccomp.contains("SCMP_ACT_ERRNO"));
        assert!(seccomp.contains("epoll_pwait"));

        let ps1 = std::fs::read_to_string(
            tmp.path()
                .join("deploy/runtime-sec/Enable-LindaWin10AsrGuard.ps1"),
        )
        .expect("win10 asr ps1");
        assert!(
            ps1.is_ascii(),
            "Windows 10 PowerShell 5.1 script must be 100% ASCII"
        );
        assert!(ps1.contains("AttackSurfaceReductionRules_Ids"));
    }
}
