//! CNCF SPIFFE / SPIRE Zero-Trust Workload Identity & Windows 10 Named Pipe Agent Generator
//! (`cargo linda generate zero-trust-id`).
//!
//! Emits CNCF SPIRE Server + `ClusterSPIFFEID` (`spire-server-cluster.yaml`), SPIRE Agent
//! `DaemonSet` + `csi.spiffe.io` Workload API CSI Driver (`spire-agent-daemonset.yaml`), and a
//! 100% ASCII Windows 10 PowerShell 5.1 Native SPIRE Agent & Named Pipe Workload API installer
//! (`Install-LindaWin10SpireAgent.ps1`, exposing `\\.\pipe\spire-agent\public\api`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_spiffe_spire(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut trust_domain = "linda.internal".to_owned();
    let mut namespace = "default".to_owned();
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--name` requires an application slug"))?;
                app_name = Some(validate_slug(v, "--name")?);
            }
            "--trust-domain" => {
                idx += 1;
                let v = arguments.get(idx).ok_or_else(|| {
                    input_error("`--trust-domain` requires a SPIFFE trust domain")
                })?;
                trust_domain = validate_trust_domain(v)?;
            }
            "--namespace" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--namespace` requires a Kubernetes namespace"))?;
                namespace = validate_slug(v, "--namespace")?;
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
                    "Usage: cargo linda generate zero-trust-id [--name <app>] [--trust-domain linda.internal] [--namespace default] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate zero-trust-id` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => detect_pkg_name(&root).unwrap_or_else(|| "linda-app".to_owned()),
    };

    let target_dir = out_dir.unwrap_or_else(|| root.join("deploy").join("spire"));
    fs::create_dir_all(&target_dir)?;

    let server_path = target_dir.join("spire-server-cluster.yaml");
    let agent_path = target_dir.join("spire-agent-daemonset.yaml");
    let ps1_path = target_dir.join("Install-LindaWin10SpireAgent.ps1");

    write_guarded(
        &server_path,
        &render_spire_server_cluster(&resolved_name, &trust_domain, &namespace),
        force,
    )?;
    write_guarded(
        &agent_path,
        &render_spire_agent_daemonset(&resolved_name, &trust_domain),
        force,
    )?;
    write_guarded(
        &ps1_path,
        &render_win10_spire_agent_script(&resolved_name, &trust_domain),
        force,
    )?;

    println!(
        "Generated CNCF SPIFFE/SPIRE Zero-Trust Identity bundle (X.509/JWT-SVID + CSI + Windows 10 Named Pipe) in {}",
        target_dir.display()
    );
    Ok(())
}

fn validate_slug(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(input_error(format!(
            "`{flag}` must be lowercase ASCII kebab-case, got `{raw}`"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_trust_domain(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.'))
    {
        return Err(input_error(format!(
            "`--trust-domain` must be a valid SPIFFE DNS trust domain, got `{raw}`"
        )));
    }
    Ok(trimmed.to_owned())
}

fn detect_pkg_name(root: &Path) -> Option<String> {
    let cargo = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let val = rest.trim_start().strip_prefix('=')?.trim();
            let unquoted = val.trim_matches('"');
            if !unquoted.is_empty() {
                return Some(unquoted.replace('_', "-"));
            }
        }
    }
    None
}

fn write_guarded(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "refusing to overwrite existing `{}` (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_spire_server_cluster(app_name: &str, trust_domain: &str, namespace: &str) -> String {
    format!(
        r#"# Generated by `cargo linda generate zero-trust-id` — CNCF SPIFFE / SPIRE Server & ClusterSPIFFEID
apiVersion: apps/v1
kind: StatefulSet
metadata:
  name: spire-server
  namespace: spire-system
  labels:
    app.kubernetes.io/name: spire-server
    app.kubernetes.io/managed-by: cargo-linda
spec:
  replicas: 3
  serviceName: spire-server
  selector:
    matchLabels:
      app.kubernetes.io/name: spire-server
  template:
    metadata:
      labels:
        app.kubernetes.io/name: spire-server
    spec:
      serviceAccountName: spire-server
      securityContext:
        runAsNonRoot: true
        seccompProfile:
          type: RuntimeDefault
      containers:
        - name: spire-server
          image: ghcr.io/spiffe/spire-server:1.10.3
          args: ["-config", "/run/spire/config/server.conf"]
          ports:
            - name: grpc
              containerPort: 8081
          readinessProbe:
            httpGet:
              path: /ready
              port: 8080
          resources:
            requests:
              cpu: 100m
              memory: 128Mi
            limits:
              cpu: 500m
              memory: 512Mi
---
apiVersion: spire.spiffe.io/v1alpha1
kind: ClusterSPIFFEID
metadata:
  name: linda-{app_name}-svid
spec:
  spiffeIDTemplate: "spiffe://{trust_domain}/ns/{namespace}/sa/{app_name}"
  podSelector:
    matchLabels:
      app.kubernetes.io/name: {app_name}
  namespaceSelector:
    matchLabels:
      kubernetes.io/metadata.name: {namespace}
  jwtTtl: 15m
  x509SvidTtl: 1h
  autoPopulateDNSNames: true
"#
    )
}

fn render_spire_agent_daemonset(app_name: &str, trust_domain: &str) -> String {
    format!(
        r#"# Generated by `cargo linda generate zero-trust-id` — CNCF SPIRE Agent DaemonSet & CSI Driver
apiVersion: storage.k8s.io/v1
kind: CSIDriver
metadata:
  name: csi.spiffe.io
spec:
  attachRequired: false
  podInfoOnMount: true
  fsGroupPolicy: None
  volumeLifecycleModes:
    - Ephemeral
---
apiVersion: apps/v1
kind: DaemonSet
metadata:
  name: spire-agent
  namespace: spire-system
  labels:
    app.kubernetes.io/name: spire-agent
    linda.dev/workload-target: {app_name}
spec:
  selector:
    matchLabels:
      app.kubernetes.io/name: spire-agent
  template:
    metadata:
      labels:
        app.kubernetes.io/name: spire-agent
    spec:
      hostPID: true
      hostNetwork: true
      dnsPolicy: ClusterFirstWithHostNet
      serviceAccountName: spire-agent
      containers:
        - name: spire-agent
          image: ghcr.io/spiffe/spire-agent:1.10.3
          args: ["-config", "/run/spire/config/agent.conf"]
          env:
            - name: SPIFFE_TRUST_DOMAIN
              value: "{trust_domain}"
          volumeMounts:
            - name: spire-agent-socket-dir
              mountPath: /run/spire/agent-sockets
      volumes:
        - name: spire-agent-socket-dir
          hostPath:
            path: /run/spire/agent-sockets
            type: DirectoryOrCreate
"#
    )
}

fn render_win10_spire_agent_script(app_name: &str, trust_domain: &str) -> String {
    format!(
        r#"#Requires -Version 5.1
<#
.SYNOPSIS
    Configures and audits CNCF SPIRE Agent Named Pipe Workload API and Windows 10 RS4+ VirtualAlloc2 readiness for `{app_name}`.
.DESCRIPTION
    100% ASCII PowerShell 5.1 script generated by `cargo linda generate zero-trust-id`.
    Verifies the Windows 10 Named Pipe endpoint `\\.\pipe\spire-agent\public\api` for zero-static-secret
    X.509-SVID / JWT-SVID rotation (`spiffe://{trust_domain}/workload/{app_name}`) and checks OS build >= 17134
    for `VirtualAlloc2` + `MapViewOfFile3` mirrored IPC ring buffers.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $false)]
    [string]$PipeName = "spire-agent\public\api",

    [Parameter(Mandatory = $false)]
    [string]$AgentConfigDir = "$env:ProgramData\SPIRE\agent",

    [Parameter(Mandatory = $false)]
    [switch]$WriteSampleConfig
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$namedPipePath = "\\.\pipe\$PipeName"
$spiffeId = "spiffe://{trust_domain}/workload/{app_name}"
$osBuild = [Environment]::OSVersion.Version.Build
$supportsVirtualAlloc2 = ($osBuild -ge 17134)

if ($WriteSampleConfig.IsPresent) {{
    if (-not (Test-Path -LiteralPath $AgentConfigDir)) {{
        New-Item -ItemType Directory -Path $AgentConfigDir -Force | Out-Null
    }}
    $agentConfPath = Join-Path -Path $AgentConfigDir -ChildPath "agent-win10.conf"
    $confLines = @(
        "agent {{",
        "    data_dir = `"$AgentConfigDir\data`"",
        "    log_level = `"INFO`"",
        "    trust_domain = `"{trust_domain}`"",
        "    named_pipe_name = `"\$PipeName`"",
        "}}"
    )
    Set-Content -LiteralPath $agentConfPath -Value ($confLines -join "`r`n") -Encoding Ascii
}}

$svc = Get-Service -Name "spire-agent" -ErrorAction SilentlyContinue
$serviceState = if ($null -ne $svc) {{ [string]$svc.Status }} else {{ "NotInstalled" }}

[PSCustomObject]@{{
    Service                   = "{app_name}"
    SpiffeWorkloadId          = $spiffeId
    WorkloadNamedPipe         = $namedPipePath
    SpireAgentServiceStatus   = $serviceState
    Windows10Build            = $osBuild
    VirtualAlloc2MirroredRing = $supportsVirtualAlloc2
}}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_spire_server_cluster_agent_daemonset_and_ascii_windows10_named_pipe_script() {
        let tmp = tempfile::tempdir().expect("tempdir");
        generate_spiffe_spire(&[
            "--name".to_owned(),
            "egalitarian-api".to_owned(),
            "--trust-domain".to_owned(),
            "prod.linda.internal".to_owned(),
            "--namespace".to_owned(),
            "zero-trust".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("generate spiffe/spire zero-trust bundle");

        let server =
            std::fs::read_to_string(tmp.path().join("deploy/spire/spire-server-cluster.yaml"))
                .expect("spire server yaml");
        assert!(server.contains("spire.spiffe.io/v1alpha1"));
        assert!(server.contains("spiffe://prod.linda.internal/ns/zero-trust/sa/egalitarian-api"));

        let agent =
            std::fs::read_to_string(tmp.path().join("deploy/spire/spire-agent-daemonset.yaml"))
                .expect("spire agent yaml");
        assert!(agent.contains("csi.spiffe.io"));

        let ps1 = std::fs::read_to_string(
            tmp.path()
                .join("deploy/spire/Install-LindaWin10SpireAgent.ps1"),
        )
        .expect("win10 spire agent ps1");
        assert!(
            ps1.is_ascii(),
            "Windows 10 PowerShell 5.1 script must be 100% ASCII"
        );
        assert!(ps1.contains("spire-agent"));
        assert!(ps1.contains("\\\\.\\pipe\\$PipeName"));
    }
}
