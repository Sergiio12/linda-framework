//! Kubernetes Gateway API v1.2 (`HTTPRoute` + `Gateway`) & Kong v3.8 DB-Less Declarative Gateway
//! Generator (`cargo linda generate gateway`).
//!
//! Emits `deploy/gateway/k8s-gateway-httproute.yaml` (`gateway.networking.k8s.io/v1` `Gateway` +
//! `HTTPRoute` with canary traffic splitting, W3C `traceparent` / `x-linda-calvin-epoch` /
//! `x-linda-zookie` header propagation, and request timeouts), `deploy/gateway/kong.yml` (Kong 3.8
//! DB-less `_format_version: "3.0"` config with `rate-limiting` & `correlation-id`), and a 100%
//! ASCII **Windows 10 PowerShell 5.1** route smoke verifier (`Test-LindaApiGatewayRoutes.ps1`).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::input_error;

struct GatewaySpec<'a> {
    app_name: &'a str,
    hostname: &'a str,
    rate_limit_rps: u32,
    canary_weight: u32,
}

pub(super) fn generate_gateway(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut hostname = "api.linda.internal".to_owned();
    let mut rate_limit_rps: u32 = 1_000;
    let mut canary_weight: u32 = 10;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--out`"))?;
                out_dir = Some(PathBuf::from(raw));
            }
            "--name" | "-n" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--name`"))?;
                app_name = Some(sanitize_dns_label(raw)?);
            }
            "--hostname" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--hostname`"))?;
                hostname = sanitize_fqdn(raw)?;
            }
            "--rate-limit-rps" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--rate-limit-rps`"))?;
                rate_limit_rps = raw
                    .parse::<u32>()
                    .ok()
                    .filter(|&v| (1..=1_000_000).contains(&v))
                    .ok_or_else(|| {
                        input_error(format!(
                            "invalid `--rate-limit-rps` `{raw}` (expected 1..=1000000)"
                        ))
                    })?;
            }
            "--canary-weight" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--canary-weight`"))?;
                canary_weight = raw
                    .parse::<u32>()
                    .ok()
                    .filter(|&v| v <= 99)
                    .ok_or_else(|| {
                        input_error(format!(
                            "invalid `--canary-weight` `{raw}` (expected 0..=99)"
                        ))
                    })?;
            }
            "--force" | "-f" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate gateway [--name <app>] [--hostname api.example.com] [--rate-limit-rps 1000] [--canary-weight 10] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate gateway` argument `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => infer_package_slug(&root).unwrap_or_else(|| "linda-service".to_owned()),
    };

    let spec = GatewaySpec {
        app_name: &resolved_name,
        hostname: &hostname,
        rate_limit_rps,
        canary_weight,
    };

    let dest = out_dir.unwrap_or_else(|| root.join("deploy/gateway"));
    fs::create_dir_all(&dest)?;

    write_file_checked(
        &dest.join("k8s-gateway-httproute.yaml"),
        &render_k8s_gateway_httproute(&spec),
        force,
    )?;
    write_file_checked(&dest.join("kong.yml"), &render_kong_dbless(&spec), force)?;
    write_file_checked(
        &dest.join("Test-LindaApiGatewayRoutes.ps1"),
        &render_windows10_gateway_ps1(&spec),
        force,
    )?;

    println!(
        "Generated Kubernetes Gateway API v1.2 + Kong DB-less config (`{resolved_name}`) in {}",
        dest.display()
    );
    Ok(())
}

fn sanitize_dns_label(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim().to_ascii_lowercase().replace('_', "-");
    if trimmed.is_empty()
        || trimmed.len() > 63
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(input_error(format!(
            "invalid `--name` `{raw}` (expected DNS-1123 lowercase alphanumeric/hyphen slug)"
        )));
    }
    Ok(trimmed)
}

fn sanitize_fqdn(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.len() > 253
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.'))
    {
        return Err(input_error(format!("invalid `--hostname` `{raw}`")));
    }
    Ok(trimmed)
}

fn infer_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("name") {
            let val = rest.trim().strip_prefix('=')?.trim().trim_matches('"');
            if let Ok(slug) = sanitize_dns_label(val) {
                return Some(slug);
            }
        }
    }
    None
}

fn write_file_checked(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "refusing to overwrite `{}` without `--force`",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_k8s_gateway_httproute(spec: &GatewaySpec<'_>) -> String {
    let stable_weight = 100_u32.saturating_sub(spec.canary_weight);
    format!(
        r#"# Generated by `cargo linda generate gateway` (Kubernetes Gateway API v1.2)
apiVersion: gateway.networking.k8s.io/v1
kind: Gateway
metadata:
  name: {name}-edge-gateway
  labels:
    app.kubernetes.io/name: {name}
    app.kubernetes.io/managed-by: cargo-linda
spec:
  gatewayClassName: envoy-gateway
  listeners:
    - name: https
      protocol: HTTPS
      port: 443
      hostname: "{host}"
      tls:
        mode: Terminate
        certificateRefs:
          - name: {name}-edge-tls
---
apiVersion: gateway.networking.k8s.io/v1
kind: HTTPRoute
metadata:
  name: {name}-api-route
spec:
  parentRefs:
    - name: {name}-edge-gateway
  hostnames:
    - "{host}"
  rules:
    - matches:
        - path:
            type: PathPrefix
            value: /api/
      filters:
        - type: RequestHeaderModifier
          requestHeaderModifier:
            set:
              - name: x-linda-gateway
                value: k8s-gateway-v1
      timeouts:
        request: 5s
        backendRequest: 3s
      backendRefs:
        - name: {name}-stable
          port: 8080
          weight: {stable_w}
        - name: {name}-canary
          port: 8080
          weight: {canary_w}
"#,
        name = spec.app_name,
        host = spec.hostname,
        stable_w = stable_weight,
        canary_w = spec.canary_weight,
    )
}

fn render_kong_dbless(spec: &GatewaySpec<'_>) -> String {
    format!(
        r#"# Generated by `cargo linda generate gateway` (Kong v3.8 DB-less declarative config)
_format_version: "3.0"
_transform: true

services:
  - name: {name}-upstream
    url: http://{name}-stable.default.svc.cluster.local:8080
    connect_timeout: 2000
    read_timeout: 5000
    write_timeout: 5000
    routes:
      - name: {name}-v1-route
        hosts:
          - "{host}"
        paths:
          - /api
          - /actuator/health
        strip_path: false
    plugins:
      - name: rate-limiting
        config:
          second: {rps}
          policy: local
          fault_tolerant: true
      - name: correlation-id
        config:
          header_name: x-request-id
          generator: uuid#counter
          echo_downstream: true
"#,
        name = spec.app_name,
        host = spec.hostname,
        rps = spec.rate_limit_rps,
    )
}

fn render_windows10_gateway_ps1(spec: &GatewaySpec<'_>) -> String {
    format!(
        r#"#Requires -Version 5.1
# Generated by `cargo linda generate gateway` (Windows 10 Edge Route & Header Smoke Verifier)
[CmdletBinding()]
param(
    [Parameter(Mandatory = $false)]
    [string]$GatewayBaseUrl = "https://{host}",

    [Parameter(Mandatory = $false)]
    [int]$TimeoutSec = 5
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$traceId = [Guid]::NewGuid().ToString("N")
$spanId = [Guid]::NewGuid().ToString("N").Substring(0, 16)
$headers = @{{
    "traceparent"          = "00-$traceId-$spanId-01"
    "x-linda-calvin-epoch" = "1"
    "x-linda-deadline-ms"  = "3000"
}}

$probeUri = ($GatewayBaseUrl.TrimEnd('/')) + "/actuator/health/readiness"
Write-Host "[Linda Gateway] Probing {name} readiness via $probeUri (RPS cap={rps})..."
$resp = Invoke-WebRequest -Uri $probeUri -Method Get -Headers $headers -TimeoutSec $TimeoutSec -UseBasicParsing
if ($resp.StatusCode -lt 200 -or $resp.StatusCode -ge 300) {{
    throw "Gateway readiness probe failed with HTTP $($resp.StatusCode)"
}}
Write-Host "[Linda Gateway] HTTP $($resp.StatusCode) OK."
"#,
        name = spec.app_name,
        host = spec.hostname,
        rps = spec.rate_limit_rps,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_gateway_api_httproute_kong_declarative_yaml_and_ascii_windows10_verifier() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_gateway(&[
            "--name".to_owned(),
            "orders-edge".to_owned(),
            "--hostname".to_owned(),
            "api.linda.internal".to_owned(),
            "--rate-limit-rps".to_owned(),
            "500".to_owned(),
            "--canary-weight".to_owned(),
            "10".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate gateway");

        let gw =
            std::fs::read_to_string(dir.path().join("deploy/gateway/k8s-gateway-httproute.yaml"))
                .expect("k8s-gateway-httproute.yaml");
        assert!(
            gw.contains("gateway.networking.k8s.io/v1") && gw.contains("kind: HTTPRoute"),
            "{gw}"
        );

        let kong =
            std::fs::read_to_string(dir.path().join("deploy/gateway/kong.yml")).expect("kong.yml");
        assert!(
            kong.contains("_format_version: \"3.0\"") && kong.contains("rate-limiting"),
            "{kong}"
        );

        let ps1 = std::fs::read_to_string(
            dir.path()
                .join("deploy/gateway/Test-LindaApiGatewayRoutes.ps1"),
        )
        .expect("ps1");
        assert!(
            ps1.is_ascii() && ps1.contains("x-linda-calvin-epoch"),
            "{ps1}"
        );
    }
}
