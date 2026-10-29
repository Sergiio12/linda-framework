//! Zero-Trust Multi-Region Service Mesh Federation generator (`cargo linda generate mesh`).
//!
//! Emits production-ready Istio v1beta1 / Multi-Cluster Service Mesh manifests in `deploy/mesh/`:
//! - `peer-authentication.yaml`: STRICT mutual TLS (`security.istio.io/v1beta1` `PeerAuthentication`)
//!   and SPIFFE workload `AuthorizationPolicy`.
//! - `destination-rule.yaml`: `networking.istio.io/v1beta1` `DestinationRule` with HTTP/2 pool limits,
//!   outlier ejection, and `localityLbSetting` multi-region failover (`from -> to`).
//! - `virtual-service.yaml`: `VirtualService` enforcing bounded per-try timeouts and retry budgets.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct MeshConfig {
    name: String,
    namespace: String,
    primary_region: String,
    failover_region: String,
    port: u16,
    per_try_timeout_ms: u32,
}

pub(super) fn generate_mesh(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut primary_region = "eu-west-1".to_owned();
    let mut failover_region = "eu-central-1".to_owned();
    let mut port: u16 = 8080;
    let mut per_try_timeout_ms: u32 = 500;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--name`"))?;
                name = Some(sanitize_dns_label(raw, "--name")?);
            }
            "--namespace" | "-n" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--namespace`"))?;
                namespace = sanitize_dns_label(raw, "--namespace")?;
            }
            "--primary-region" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--primary-region`"))?;
                primary_region = sanitize_dns_label(raw, "--primary-region")?;
            }
            "--failover-region" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--failover-region`"))?;
                failover_region = sanitize_dns_label(raw, "--failover-region")?;
            }
            "--port" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--port`"))?;
                port = raw
                    .parse::<u16>()
                    .map_err(|_| input_error(format!("invalid `--port` value `{raw}`")))?;
                if port == 0 {
                    return Err(input_error("`--port` must be >= 1"));
                }
            }
            "--per-try-timeout-ms" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--per-try-timeout-ms`"))?;
                per_try_timeout_ms = raw.parse::<u32>().map_err(|_| {
                    input_error(format!("invalid `--per-try-timeout-ms` value `{raw}`"))
                })?;
                if !(10..=30_000).contains(&per_try_timeout_ms) {
                    return Err(input_error(
                        "`--per-try-timeout-ms` must be between 10 and 30000",
                    ));
                }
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
                    "Usage: cargo linda generate mesh [--name <app>] [--namespace default] [--primary-region eu-west-1] [--failover-region eu-central-1] [--port 8080] [--per-try-timeout-ms 500] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate mesh` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let app_name = match name {
        Some(n) => n,
        None => infer_package_name(&root)?,
    };
    let cfg = MeshConfig {
        name: app_name,
        namespace,
        primary_region,
        failover_region,
        port,
        per_try_timeout_ms,
    };

    let target_dir = out_dir.unwrap_or_else(|| root.join("deploy").join("mesh"));
    fs::create_dir_all(&target_dir)?;

    let files = [
        ("peer-authentication.yaml", render_peer_authentication(&cfg)),
        ("destination-rule.yaml", render_destination_rule(&cfg)),
        ("virtual-service.yaml", render_virtual_service(&cfg)),
    ];

    for (filename, body) in &files {
        let dest = target_dir.join(filename);
        if dest.exists() && !force {
            return Err(input_error(format!(
                "`{}` already exists (pass `--force` to overwrite)",
                dest.display()
            )));
        }
        fs::write(&dest, body)?;
    }

    println!(
        "Generated {} Zero-Trust multi-region service mesh manifest(s) in {}",
        files.len(),
        target_dir.display()
    );
    Ok(())
}

fn sanitize_dns_label(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim().to_ascii_lowercase().replace('_', "-");
    if trimmed.is_empty()
        || trimmed.len() > 63
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(input_error(format!(
            "invalid `{flag}` DNS-1123 label `{raw}`"
        )));
    }
    Ok(trimmed)
}

fn infer_package_name(root: &Path) -> Result<String, Box<dyn Error>> {
    let cargo_toml = root.join("Cargo.toml");
    if let Ok(raw) = fs::read_to_string(&cargo_toml) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("name") {
                let rest = rest.trim_start();
                if let Some(val) = rest.strip_prefix('=') {
                    let unquoted = val.trim().trim_matches('"').trim_matches('\'');
                    if !unquoted.is_empty() {
                        return sanitize_dns_label(unquoted, "Cargo.toml package.name");
                    }
                }
            }
        }
    }
    Ok("linda-service".to_owned())
}

fn render_peer_authentication(cfg: &MeshConfig) -> String {
    format!(
        r#"# Generated by `cargo linda generate mesh` — STRICT SPIFFE mTLS & Workload Authorization
apiVersion: security.istio.io/v1beta1
kind: PeerAuthentication
metadata:
  name: {name}-strict-mtls
  namespace: {namespace}
spec:
  selector:
    matchLabels:
      app.kubernetes.io/name: {name}
  mtls:
    mode: STRICT
---
apiVersion: security.istio.io/v1beta1
kind: AuthorizationPolicy
metadata:
  name: {name}-spiffe-allow
  namespace: {namespace}
spec:
  selector:
    matchLabels:
      app.kubernetes.io/name: {name}
  action: ALLOW
  rules:
    - from:
        - source:
            namespaces: ["{namespace}", "istio-system"]
"#,
        name = cfg.name,
        namespace = cfg.namespace,
    )
}

fn render_destination_rule(cfg: &MeshConfig) -> String {
    format!(
        r#"# Generated by `cargo linda generate mesh` — Outlier Detection & Locality Geo-Failover
apiVersion: networking.istio.io/v1beta1
kind: DestinationRule
metadata:
  name: {name}-locality-dr
  namespace: {namespace}
spec:
  host: {name}.{namespace}.svc.cluster.local
  trafficPolicy:
    tls:
      mode: ISTIO_MUTUAL
    connectionPool:
      tcp:
        maxConnections: 1024
        connectTimeout: 2s
      http:
        http2MaxRequests: 2048
        maxRequestsPerConnection: 256
    outlierDetection:
      consecutive5xxErrors: 3
      interval: 5s
      baseEjectionTime: 30s
      maxEjectionPercent: 50
    loadBalancer:
      simple: LEAST_REQUEST
      localityLbSetting:
        enabled: true
        failover:
          - from: {primary}
            to: {failover}
"#,
        name = cfg.name,
        namespace = cfg.namespace,
        primary = cfg.primary_region,
        failover = cfg.failover_region,
    )
}

fn render_virtual_service(cfg: &MeshConfig) -> String {
    let total_timeout_ms = cfg.per_try_timeout_ms.saturating_mul(3);
    format!(
        r#"# Generated by `cargo linda generate mesh` — Bounded Timeout & Tail-Safe Retry Budget
apiVersion: networking.istio.io/v1beta1
kind: VirtualService
metadata:
  name: {name}-vs
  namespace: {namespace}
spec:
  hosts:
    - {name}.{namespace}.svc.cluster.local
  http:
    - timeout: {total_timeout_ms}ms
      retries:
        attempts: 2
        perTryTimeout: {per_try_timeout_ms}ms
        retryOn: connect-failure,refused-stream,unavailable,503
      route:
        - destination:
            host: {name}.{namespace}.svc.cluster.local
            port:
              number: {port}
"#,
        name = cfg.name,
        namespace = cfg.namespace,
        port = cfg.port,
        per_try_timeout_ms = cfg.per_try_timeout_ms,
        total_timeout_ms = total_timeout_ms,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_mesh_flags_and_renders_mtls_locality_failover_and_retry_budget_manifests() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"ledger-edge\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();

        generate_mesh(&[
            "--namespace".to_owned(),
            "prod-eu".to_owned(),
            "--primary-region".to_owned(),
            "eu-south-2".to_owned(),
            "--failover-region".to_owned(),
            "eu-central-1".to_owned(),
            "--per-try-timeout-ms".to_owned(),
            "250".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate mesh");

        let pa = std::fs::read_to_string(dir.path().join("deploy/mesh/peer-authentication.yaml"))
            .unwrap();
        assert!(pa.contains("kind: PeerAuthentication"));
        assert!(pa.contains("mode: STRICT"));

        let dr =
            std::fs::read_to_string(dir.path().join("deploy/mesh/destination-rule.yaml")).unwrap();
        assert!(dr.contains("kind: DestinationRule"));
        assert!(dr.contains("localityLbSetting"));
        assert!(dr.contains("eu-south-2"));
        assert!(dr.contains("eu-central-1"));

        let vs =
            std::fs::read_to_string(dir.path().join("deploy/mesh/virtual-service.yaml")).unwrap();
        assert!(vs.contains("kind: VirtualService"));
        assert!(vs.contains("perTryTimeout: 250ms"));

        assert!(generate_mesh(&[
            "--per-try-timeout-ms".to_owned(),
            "0".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
            "--force".to_owned(),
        ])
        .is_err());
    }
}
