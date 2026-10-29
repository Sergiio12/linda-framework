//! Enterprise SRE Observability Stack Generator (`cargo linda generate observability`).
//!
//! Emits ready-to-deploy OpenTelemetry, Prometheus, Alertmanager/SRE Burn-Rate,
//! and Grafana Dashboard configurations wired directly to Linda's `/actuator/prometheus`
//! and `/actuator/otlp/v1/traces` endpoints:
//! - `observability/prometheus.yml`
//! - `observability/alert_rules.yml` (Google SRE `14.4x` fast-burn & `6.0x` slow-burn alerts)
//! - `observability/grafana_dashboard.json`
//! - `observability/otel-collector-config.yaml`

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_observability(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut port: u16 = 8080;
    let mut slo_bps: u16 = 9_990;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--name`"))?;
                app_name = Some(validate_service_slug(raw)?);
            }
            "--port" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--port`"))?;
                port = raw
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p >= 1)
                    .ok_or_else(|| input_error("`--port` must be an integer in 1..=65535"))?;
            }
            "--slo-bps" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--slo-bps`"))?;
                slo_bps = raw
                    .parse::<u16>()
                    .ok()
                    .filter(|&b| (9_000..=9_999).contains(&b))
                    .ok_or_else(|| input_error("`--slo-bps` must be in 9000..=9999"))?;
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--out`"))?;
                out_dir = Some(PathBuf::from(raw));
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate observability [--name <app>] [--port 8080] [--slo-bps 9990] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate observability` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let name = match app_name {
        Some(n) => n,
        None => infer_package_slug(&root).unwrap_or_else(|| "linda-service".to_owned()),
    };
    let dest = out_dir.unwrap_or_else(|| root.join("observability"));
    fs::create_dir_all(&dest)?;

    let files = [
        ("prometheus.yml", render_prometheus_yml(&name, port)),
        ("alert_rules.yml", render_sre_alert_rules(&name, slo_bps)),
        ("grafana_dashboard.json", render_grafana_dashboard(&name)),
        ("otel-collector-config.yaml", render_otel_collector(&name)),
    ];

    for (fname, _) in &files {
        let target = dest.join(fname);
        if target.exists() && !force {
            return Err(input_error(format!(
                "`{}` already exists (pass `--force` to overwrite)",
                target.display()
            )));
        }
    }

    for (fname, content) in &files {
        fs::write(dest.join(fname), content)?;
    }

    println!(
        "Generated {} SRE observability file(s) for `{name}` in {}",
        files.len(),
        dest.display()
    );
    Ok(())
}

fn validate_service_slug(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(input_error(format!(
            "invalid `--name` `{raw}` (expected lowercase `[a-z0-9-]`, max 63 chars)"
        )));
    }
    Ok(trimmed)
}

fn infer_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let rest = rest.trim_start().strip_prefix('=')?.trim();
            let unquoted = rest.trim_matches('"').trim_matches('\'');
            let sanitized: String = unquoted
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .collect();
            let clean = sanitized.trim_matches('-').to_owned();
            if !clean.is_empty() {
                return Some(clean);
            }
        }
    }
    None
}

fn render_prometheus_yml(name: &str, port: u16) -> String {
    format!(
        "# Auto-generated by `cargo linda generate observability`\n\
         global:\n\
         \x20 scrape_interval: 15s\n\
         \x20 evaluation_interval: 15s\n\
         \n\
         rule_files:\n\
         \x20 - \"alert_rules.yml\"\n\
         \n\
         scrape_configs:\n\
         \x20 - job_name: \"{name}\"\n\
         \x20   metrics_path: \"/actuator/prometheus\"\n\
         \x20   scrape_timeout: 5s\n\
         \x20   static_configs:\n\
         \x20     - targets: [\"127.0.0.1:{port}\"]\n\
         \x20       labels:\n\
         \x20         service: \"{name}\"\n\
         \x20         framework: \"linda\"\n"
    )
}

fn render_sre_alert_rules(name: &str, slo_bps: u16) -> String {
    let error_budget = (10_000_f64 - f64::from(slo_bps)) / 10_000.0;
    format!(
        "# Google SRE Multi-Window Multi-Burn-Rate Alert Rules for `{name}`\n\
         groups:\n\
         \x20 - name: \"{name}.sre_slo_burn_rate\"\n\
         \x20   rules:\n\
         \x20     - alert: LindaSloCriticalFastBurn\n\
         \x20       expr: |\n\
         \x20         (sum(rate(http_server_requests_errors_total{{service=\"{name}\"}}[5m]))\n\
         \x20          / clamp_min(sum(rate(http_server_requests_total{{service=\"{name}\"}}[5m])), 1))\n\
         \x20         > (14.4 * {error_budget:.4})\n\
         \x20       for: 2m\n\
         \x20       labels:\n\
         \x20         severity: critical\n\
         \x20         service: \"{name}\"\n\
         \x20       annotations:\n\
         \x20         summary: \"Critical 14.4x SLO error-budget fast burn on {name}\"\n\
         \x20     - alert: LindaSloWarningSlowBurn\n\
         \x20       expr: |\n\
         \x20         (sum(rate(http_server_requests_errors_total{{service=\"{name}\"}}[30m]))\n\
         \x20          / clamp_min(sum(rate(http_server_requests_total{{service=\"{name}\"}}[30m])), 1))\n\
         \x20         > (6.0 * {error_budget:.4})\n\
         \x20       for: 15m\n\
         \x20       labels:\n\
         \x20         severity: warning\n\
         \x20         service: \"{name}\"\n\
         \x20       annotations:\n\
         \x20         summary: \"Sustained 6.0x SLO error-budget slow burn on {name}\"\n"
    )
}

fn render_grafana_dashboard(name: &str) -> String {
    format!(
        r##"{{
  "uid": "linda-{name}-sre",
  "title": "Linda Enterprise SRE & Tenant Quotas - {name}",
  "schemaVersion": 39,
  "refresh": "15s",
  "tags": ["linda", "sre", "rust", "windows10"],
  "panels": [
    {{
      "id": 1,
      "type": "timeseries",
      "title": "HTTP Throughput (RPS) & Error Rate",
      "gridPos": {{ "h": 8, "w": 12, "x": 0, "y": 0 }},
      "targets": [
        {{
          "refId": "A",
          "expr": "sum(rate(http_server_requests_total{{service=\"{name}\"}}[1m]))"
        }}
      ]
    }},
    {{
      "id": 2,
      "type": "gauge",
      "title": "SLO Error Budget Remaining (%)",
      "gridPos": {{ "h": 8, "w": 12, "x": 12, "y": 0 }},
      "targets": [
        {{
          "refId": "A",
          "expr": "linda_slo_budget_remaining_ratio{{service=\"{name}\"}} * 100"
        }}
      ]
    }},
    {{
      "id": 3,
      "type": "timeseries",
      "title": "Tenant Quota Utilization (bps) & Rate Limits",
      "gridPos": {{ "h": 8, "w": 24, "x": 0, "y": 8 }},
      "targets": [
        {{
          "refId": "A",
          "expr": "max by (tenant_id) (linda_tenant_quota_utilization_bps{{service=\"{name}\"}})"
        }}
      ]
    }}
  ]
}}
"##
    )
}

fn render_otel_collector(name: &str) -> String {
    format!(
        "# OpenTelemetry Collector pipeline for `{name}` (Windows 10 & Linux)\n\
         receivers:\n\
         \x20 otlp:\n\
         \x20   protocols:\n\
         \x20     grpc:\n\
         \x20       endpoint: \"0.0.0.0:4317\"\n\
         \x20     http:\n\
         \x20       endpoint: \"0.0.0.0:4318\"\n\
         \n\
         processors:\n\
         \x20 memory_limiter:\n\
         \x20   check_interval: 1s\n\
         \x20   limit_mib: 512\n\
         \x20 batch:\n\
         \x20   timeout: 5s\n\
         \n\
         exporters:\n\
         \x20 prometheus:\n\
         \x20   endpoint: \"0.0.0.0:8889\"\n\
         \x20   const_labels:\n\
         \x20     service: \"{name}\"\n\
         \n\
         service:\n\
         \x20 pipelines:\n\
         \x20   traces:\n\
         \x20     receivers: [otlp]\n\
         \x20     processors: [memory_limiter, batch]\n\
         \x20     exporters: [prometheus]\n\
         \x20   metrics:\n\
         \x20     receivers: [otlp]\n\
         \x20     processors: [memory_limiter, batch]\n\
         \x20     exporters: [prometheus]\n"
    )
}
