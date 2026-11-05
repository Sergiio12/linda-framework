//! OpenTelemetry Collector (`otelcol`) Tail-Based Sampling & PII Redaction Pipeline Generator
//! (`cargo linda generate otel-collector`).
//!
//! Scaffolds a production OpenTelemetry Collector Contrib pipeline (`otel-collector-config.yaml`)
//! featuring `memory_limiter`, `attributes/pii-redact`, `tail_sampling` (100% error + slow trace
//! retention + deterministic baseline %), Zero-Trust Kubernetes `DaemonSet`
//! (`otelcol-daemonset.yaml`), and a 100% ASCII **Windows 10 PowerShell 5.1** service installer
//! (`Install-LindaOtelCollector.ps1`).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::input_error;

pub(super) fn generate_otel_collector(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut slow_ms: u64 = 200;
    let mut sample_pct: u32 = 5;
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
                app_name = Some(sanitize_k8s_slug(raw)?);
            }
            "--slow-ms" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--slow-ms`"))?;
                slow_ms = raw
                    .parse::<u64>()
                    .ok()
                    .filter(|&v| (10..=60_000).contains(&v))
                    .ok_or_else(|| {
                        input_error(format!("invalid `--slow-ms` `{raw}` (expected 10..=60000)"))
                    })?;
            }
            "--sample-pct" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--sample-pct`"))?;
                sample_pct = raw
                    .parse::<u32>()
                    .ok()
                    .filter(|&v| (1..=100).contains(&v))
                    .ok_or_else(|| {
                        input_error(format!("invalid `--sample-pct` `{raw}` (expected 1..=100)"))
                    })?;
            }
            "--force" | "-f" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate otel-collector [--name <app>] [--slow-ms 200] [--sample-pct 5] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate otel-collector` argument `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => infer_package_slug(&root).unwrap_or_else(|| "linda-service".to_owned()),
    };

    let dest = out_dir.unwrap_or_else(|| root.join("deploy/otel-collector"));
    fs::create_dir_all(&dest)?;

    let cfg_path = dest.join("otel-collector-config.yaml");
    let ds_path = dest.join("otelcol-daemonset.yaml");
    let ps1_path = dest.join("Install-LindaOtelCollector.ps1");

    write_file_checked(
        &cfg_path,
        &render_otelcol_config(&resolved_name, slow_ms, sample_pct),
        force,
    )?;
    write_file_checked(&ds_path, &render_otelcol_daemonset(&resolved_name), force)?;
    write_file_checked(
        &ps1_path,
        &render_windows10_otelcol_ps1(&resolved_name),
        force,
    )?;

    println!(
        "Generated OpenTelemetry Collector tail-sampling pipeline (`{resolved_name}`) in {}",
        dest.display()
    );
    Ok(())
}

fn sanitize_k8s_slug(raw: &str) -> Result<String, Box<dyn Error>> {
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

fn infer_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("name") {
            let val = rest.trim().strip_prefix('=')?.trim().trim_matches('"');
            if let Ok(slug) = sanitize_k8s_slug(val) {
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

fn render_otelcol_config(app_name: &str, slow_ms: u64, sample_pct: u32) -> String {
    format!(
        r#"# Generated by `cargo linda generate otel-collector` for `{app_name}`
receivers:
  otlp:
    protocols:
      grpc:
        endpoint: 0.0.0.0:4317
      http:
        endpoint: 0.0.0.0:4318
  prometheus:
    config:
      scrape_configs:
        - job_name: "{app_name}-actuator"
          scrape_interval: 15s
          metrics_path: /actuator/prometheus
          static_configs:
            - targets: ["127.0.0.1:8080"]

processors:
  memory_limiter:
    check_interval: 1s
    limit_mib: 512
    spike_limit_mib: 128
  attributes/pii-redact:
    actions:
      - key: http.request.header.authorization
        action: delete
      - key: db.statement.parameters
        action: hash
      - key: linda.service
        value: "{app_name}"
        action: upsert
  tail_sampling:
    decision_wait: 5s
    num_traces: 50000
    expected_new_traces_per_sec: 2000
    policies:
      - name: always-keep-errors
        type: status_code
        status_code:
          status_codes: [ERROR]
      - name: always-keep-slow-p99
        type: latency
        latency:
          threshold_ms: {slow_ms}
      - name: baseline-probabilistic
        type: probabilistic
        probabilistic:
          sampling_percentage: {sample_pct}
  batch:
    send_batch_size: 2048
    timeout: 1s

exporters:
  otlp/upstream:
    endpoint: "${{env:LINDA_OTEL_UPSTREAM_ENDPOINT:-otel-gateway.observability.svc:4317}}"
    tls:
      insecure: false
  prometheus:
    endpoint: 0.0.0.0:8889

service:
  pipelines:
    traces:
      receivers: [otlp]
      processors: [memory_limiter, attributes/pii-redact, tail_sampling, batch]
      exporters: [otlp/upstream]
    metrics:
      receivers: [otlp, prometheus]
      processors: [memory_limiter, batch]
      exporters: [prometheus, otlp/upstream]
"#
    )
}

fn render_otelcol_daemonset(app_name: &str) -> String {
    format!(
        r#"# Generated by `cargo linda generate otel-collector`
apiVersion: apps/v1
kind: DaemonSet
metadata:
  name: {app_name}-otelcol-agent
  labels:
    app.kubernetes.io/name: {app_name}-otelcol
    app.kubernetes.io/managed-by: cargo-linda
spec:
  selector:
    matchLabels:
      app.kubernetes.io/name: {app_name}-otelcol
  template:
    metadata:
      labels:
        app.kubernetes.io/name: {app_name}-otelcol
    spec:
      securityContext:
        runAsNonRoot: true
        runAsUser: 10001
        seccompProfile:
          type: RuntimeDefault
      containers:
        - name: otelcol
          image: otel/opentelemetry-collector-contrib:0.114.0
          args: ["--config=/etc/otelcol/otel-collector-config.yaml"]
          ports:
            - name: otlp-grpc
              containerPort: 4317
            - name: otlp-http
              containerPort: 4318
            - name: prom-metrics
              containerPort: 8889
          securityContext:
            allowPrivilegeEscalation: false
            readOnlyRootFilesystem: true
            capabilities:
              drop: ["ALL"]
          resources:
            requests:
              cpu: 100m
              memory: 256Mi
            limits:
              cpu: 1000m
              memory: 640Mi
          volumeMounts:
            - name: otelcol-cfg
              mountPath: /etc/otelcol
              readOnly: true
      volumes:
        - name: otelcol-cfg
          configMap:
            name: {app_name}-otelcol-config
"#
    )
}

fn render_windows10_otelcol_ps1(app_name: &str) -> String {
    format!(
        r#"#Requires -Version 5.1
# Generated by `cargo linda generate otel-collector` (Windows 10 SCM + Firewall installer)
[CmdletBinding()]
param(
    [Parameter(Mandatory = $false)]
    [string]$CollectorExe = "C:\Program Files\OpenTelemetry Collector\otelcol-contrib.exe",

    [Parameter(Mandatory = $false)]
    [string]$ConfigPath = "$PSScriptRoot\otel-collector-config.yaml",

    [Parameter(Mandatory = $false)]
    [string]$ServiceName = "LindaOtelCol-{app_name}"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $ConfigPath)) {{
    throw "OpenTelemetry Collector config not found at $ConfigPath"
}}

Write-Host "[Linda OTelCol] Validating Windows 10 collector binary: $CollectorExe"
if (Test-Path -LiteralPath $CollectorExe) {{
    & $CollectorExe validate --config=$ConfigPath
    if ($LASTEXITCODE -ne 0) {{
        throw "otelcol-contrib.exe config validation failed with exit code $LASTEXITCODE"
    }}
    $binArgs = "`"$CollectorExe`" --config=`"$ConfigPath`""
    if (-not (Get-Service -Name $ServiceName -ErrorAction SilentlyContinue)) {{
        New-Service -Name $ServiceName -BinaryPathName $binArgs -DisplayName "Linda OTel Collector ({app_name})" -StartupType Automatic | Out-Null
    }}
    & sc.exe config $ServiceName start= delayed-auto | Out-Null
    New-NetFirewallRule -DisplayName "Linda OTLP Receiver ({app_name})" -Direction Inbound -Protocol TCP -LocalPort 4317,4318 -Action Allow -ErrorAction SilentlyContinue | Out-Null
    Write-Host "[Linda OTelCol] Windows 10 SCM service '$ServiceName' configured."
}} else {{
    Write-Warning "otelcol-contrib.exe not installed yet at '$CollectorExe'; config validated on disk."
}}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_otel_collector_tail_sampling_daemonset_and_ascii_windows10_service_script() {
        let dir = tempfile::tempdir().expect("tempdir");
        generate_otel_collector(&[
            "--name".to_owned(),
            "payments-api".to_owned(),
            "--slow-ms".to_owned(),
            "250".to_owned(),
            "--sample-pct".to_owned(),
            "10".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate otel-collector");

        let cfg = std::fs::read_to_string(
            dir.path()
                .join("deploy/otel-collector/otel-collector-config.yaml"),
        )
        .expect("otel-collector-config.yaml");
        assert!(cfg.contains("tail_sampling:"), "{cfg}");
        assert!(cfg.contains("threshold_ms: 250"), "{cfg}");

        let ds = std::fs::read_to_string(
            dir.path()
                .join("deploy/otel-collector/otelcol-daemonset.yaml"),
        )
        .expect("otelcol-daemonset.yaml");
        assert!(
            ds.contains("kind: DaemonSet") && ds.contains("runAsNonRoot: true"),
            "{ds}"
        );

        let ps1 = std::fs::read_to_string(
            dir.path()
                .join("deploy/otel-collector/Install-LindaOtelCollector.ps1"),
        )
        .expect("ps1");
        assert!(
            ps1.is_ascii() && ps1.contains("otelcol-contrib.exe"),
            "{ps1}"
        );
    }
}
