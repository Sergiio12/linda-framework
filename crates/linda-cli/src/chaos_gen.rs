//! Continuous Chaos Engineering & Resilience GameDay Generator (`cargo linda generate chaos`).
//!
//! Emits production-safe fault-injection workflows and SLO abort guards in `deploy/chaos/`:
//! - `chaos-mesh-network-pod.yaml`: CNCF Chaos Mesh `Workflow` (`NetworkChaos` P99 jitter + `PodChaos`).
//! - `slo-abort-probe.yaml`: Continuous HTTP readiness & error-budget abort probe.
//! - `Invoke-LindaGameDay.ps1`: 100% ASCII Windows 10 PowerShell 5.1 steady-state GameDay runner.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_chaos(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut project_root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut latency_ms: u32 = 80;
    let mut port: u16 = 8080;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--path" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--path`"))?;
                project_root = PathBuf::from(val);
            }
            "--out" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--out`"))?;
                out_dir = Some(PathBuf::from(val));
            }
            "--name" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--name`"))?;
                app_name = Some(val.clone());
            }
            "--namespace" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--namespace`"))?;
                namespace = validate_k8s_slug(val, "--namespace")?;
            }
            "--latency-ms" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--latency-ms`"))?;
                latency_ms = val.parse::<u32>().map_err(|_| {
                    input_error(format!(
                        "invalid `--latency-ms` `{val}` (expected integer in 1..=30000)"
                    ))
                })?;
            }
            "--port" => {
                idx += 1;
                let val = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value for `--port`"))?;
                port = val.parse::<u16>().map_err(|_| {
                    input_error(format!(
                        "invalid `--port` `{val}` (expected integer in 1..=65535)"
                    ))
                })?;
            }
            "--force" => force = true,
            other => {
                return Err(input_error(format!(
                    "unknown `generate chaos` flag `{other}` (expected `--name`, `--namespace`, `--latency-ms`, `--port`, `--out`, `--path`, or `--force`)"
                )));
            }
        }
        idx += 1;
    }

    if !(1..=30_000).contains(&latency_ms) {
        return Err(input_error("`--latency-ms` must be between 1 and 30000 ms"));
    }
    if port == 0 {
        return Err(input_error("`--port` must be between 1 and 65535"));
    }

    let resolved_name = match app_name {
        Some(n) => validate_k8s_slug(&n, "--name")?,
        None => infer_app_slug(&project_root),
    };

    let target_dir = out_dir.unwrap_or_else(|| project_root.join("deploy").join("chaos"));
    fs::create_dir_all(&target_dir)?;

    write_manifest(
        &target_dir.join("chaos-mesh-network-pod.yaml"),
        &render_chaos_mesh_workflow(&resolved_name, &namespace, latency_ms),
        force,
    )?;
    write_manifest(
        &target_dir.join("slo-abort-probe.yaml"),
        &render_slo_abort_probe(&resolved_name, &namespace, port),
        force,
    )?;
    write_manifest(
        &target_dir.join("Invoke-LindaGameDay.ps1"),
        &render_gameday_powershell(&resolved_name, port, latency_ms),
        force,
    )?;

    println!(
        "Generated Chaos Engineering & GameDay manifests for `{resolved_name}` in `{}`",
        target_dir.display()
    );
    Ok(())
}

fn validate_k8s_slug(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
    {
        return Err(input_error(format!(
            "invalid {flag} `{raw}` (expected lowercase RFC 1123 DNS label `[a-z0-9-]`, max 63 chars)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn infer_app_slug(project_root: &Path) -> String {
    let raw = project_root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or_else(|| {
            project_root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "linda-app".to_owned());
    let mut slug = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_') && !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let cleaned = slug.trim_matches('-');
    if cleaned.is_empty() {
        "linda-app".to_owned()
    } else {
        cleaned.chars().take(50).collect()
    }
}

fn write_manifest(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "refusing to overwrite existing `{}` (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_chaos_mesh_workflow(app_name: &str, namespace: &str, latency_ms: u32) -> String {
    let jitter_ms = (latency_ms / 4).max(5);
    format!(
        "# Generated by `cargo linda generate chaos` — CNCF Chaos Mesh Resilience Workflow\n\
         apiVersion: chaos-mesh.org/v1alpha1\n\
         kind: Workflow\n\
         metadata:\n\
         \x20 name: {app_name}-resilience-gameday\n\
         \x20 namespace: {namespace}\n\
         \x20 labels:\n\
         \x20   app.kubernetes.io/name: {app_name}\n\
         \x20   app.kubernetes.io/managed-by: cargo-linda\n\
         spec:\n\
         \x20 entry: gameday-sequence\n\
         \x20 templates:\n\
         \x20   - name: gameday-sequence\n\
         \x20     templateType: Serial\n\
         \x20     deadline: 10m\n\
         \x20     children:\n\
         \x20       - inject-tail-latency\n\
         \x20       - single-replica-pod-fault\n\
         \x20   - name: inject-tail-latency\n\
         \x20     templateType: NetworkChaos\n\
         \x20     deadline: 3m\n\
         \x20     networkChaos:\n\
         \x20       action: delay\n\
         \x20       mode: one\n\
         \x20       selector:\n\
         \x20         namespaces: [\"{namespace}\"]\n\
         \x20         labelSelectors:\n\
         \x20           app.kubernetes.io/name: {app_name}\n\
         \x20       delay:\n\
         \x20         latency: \"{latency_ms}ms\"\n\
         \x20         correlation: \"50\"\n\
         \x20         jitter: \"{jitter_ms}ms\"\n\
         \x20   - name: single-replica-pod-fault\n\
         \x20     templateType: PodChaos\n\
         \x20     deadline: 2m\n\
         \x20     podChaos:\n\
         \x20       action: pod-failure\n\
         \x20       mode: one\n\
         \x20       selector:\n\
         \x20         namespaces: [\"{namespace}\"]\n\
         \x20         labelSelectors:\n\
         \x20           app.kubernetes.io/name: {app_name}\n"
    )
}

fn render_slo_abort_probe(app_name: &str, namespace: &str, port: u16) -> String {
    format!(
        "# Generated by `cargo linda generate chaos` — Continuous SLO & Readiness Abort Guard\n\
         apiVersion: chaos-mesh.org/v1alpha1\n\
         kind: StatusCheck\n\
         metadata:\n\
         \x20 name: {app_name}-slo-abort-guard\n\
         \x20 namespace: {namespace}\n\
         spec:\n\
         \x20 mode: Continuous\n\
         \x20 type: HTTP\n\
         \x20 intervalSeconds: 5\n\
         \x20 timeoutSeconds: 3\n\
         \x20 failureThreshold: 2\n\
         \x20 successThreshold: 1\n\
         \x20 http:\n\
         \x20   url: \"http://{app_name}.{namespace}.svc.cluster.local:{port}/actuator/health/readiness\"\n\
         \x20   method: GET\n\
         \x20   criteria:\n\
         \x20     statusCode: \"200\"\n"
    )
}

fn render_gameday_powershell(app_name: &str, port: u16, latency_ms: u32) -> String {
    let deadline_budget_ms = latency_ms.saturating_mul(4).max(500);
    format!(
        "#Requires -Version 5.1\n\
         <#\n\
         .SYNOPSIS\n\
             Steady-State Chaos GameDay Verifier for {app_name} on Windows 10.\n\
         #>\n\
         [CmdletBinding()]\n\
         param(\n\
             [Parameter(Mandatory = $false)]\n\
             [string]$BaseUrl = 'http://127.0.0.1:{port}',\n\
             [Parameter(Mandatory = $false)]\n\
             [int]$ProbeCount = 5\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         $readinessUrl = ($BaseUrl.TrimEnd('/')) + '/actuator/health/readiness'\n\
         $passed = 0\n\
         for ($i = 1; $i -le $ProbeCount; $i++) {{\n\
             try {{\n\
                 $headers = @{{ 'x-linda-deadline-ms' = '{deadline_budget_ms}' }}\n\
                 $resp = Invoke-WebRequest -Uri $readinessUrl -Method Get -Headers $headers -TimeoutSec 5 -UseBasicParsing\n\
                 if ($resp.StatusCode -eq 200) {{\n\
                     $passed++\n\
                 }}\n\
             }} catch {{\n\
                 Write-Warning \"Probe #$i against $readinessUrl failed: $($_.Exception.Message)\"\n\
             }}\n\
         }}\n\n\
         [PSCustomObject]@{{\n\
             Application        = '{app_name}'\n\
             ReadinessEndpoint  = $readinessUrl\n\
             ProbesSucceeded    = $passed\n\
             ProbesTotal        = $ProbeCount\n\
             SteadyStateHealthy = ($passed -eq $ProbeCount)\n\
         }}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaos_generator_rejects_invalid_jitter_and_renders_chaos_mesh_abort_probe_and_ps1() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_chaos(&[
            "--latency-ms".to_owned(),
            "0".to_owned(),
            "--out".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_chaos(&[
            "--name".to_owned(),
            "payments-api".to_owned(),
            "--namespace".to_owned(),
            "prod-eu".to_owned(),
            "--latency-ms".to_owned(),
            "120".to_owned(),
            "--out".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("chaos generation succeeds");

        let wf = std::fs::read_to_string(dir.path().join("chaos-mesh-network-pod.yaml")).unwrap();
        assert!(wf.contains("chaos-mesh.org/v1alpha1"));
        assert!(wf.contains("120ms"));

        let probe = std::fs::read_to_string(dir.path().join("slo-abort-probe.yaml")).unwrap();
        assert!(probe.contains("/actuator/health/readiness"));

        let ps1 = std::fs::read_to_string(dir.path().join("Invoke-LindaGameDay.ps1")).unwrap();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("SteadyStateHealthy"));
    }
}
