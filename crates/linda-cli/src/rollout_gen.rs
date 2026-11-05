//! Progressive Canary Rollouts & Automated SLO Rollback generator (`cargo linda generate rollout`).
//!
//! Emits production-ready progressive delivery manifests in `deploy/rollout/`:
//! - `rollout.yaml`: Argo Rollouts `argoproj.io/v1alpha1` Canary `Rollout` with
//!   graduated traffic steps (`10% -> 25% -> 50% -> 100%`), Pod anti-affinity, and
//!   automated rollback on Prometheus SLO violation.
//! - `analysis-template.yaml`: Argo `AnalysisTemplate` querying Prometheus P99 tail latency
//!   and 5xx error budget burn-rate during each canary promotion gate.
//! - `gateway-httproute.yaml`: Kubernetes Gateway API `gateway.networking.k8s.io/v1`
//!   `HTTPRoute` splitting stable vs canary backend traffic weights.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct RolloutConfig {
    name: String,
    namespace: String,
    image: String,
    replicas: u32,
    port: u16,
    max_p99_ms: u32,
}

pub(super) fn generate_rollout(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut image: Option<String> = None;
    let mut replicas: u32 = 4;
    let mut port: u16 = 8080;
    let mut max_p99_ms: u32 = 150;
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
            "--image" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--image`"))?;
                if raw.trim().is_empty() {
                    return Err(input_error("`--image` cannot be empty"));
                }
                image = Some(raw.trim().to_owned());
            }
            "--replicas" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--replicas`"))?;
                replicas = raw
                    .parse::<u32>()
                    .map_err(|_| input_error(format!("invalid `--replicas` integer `{raw}`")))?;
                if !(2..=512).contains(&replicas) {
                    return Err(input_error(
                        "`--replicas` for canary rollouts must be between 2 and 512",
                    ));
                }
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
            "--max-p99-ms" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--max-p99-ms`"))?;
                max_p99_ms = raw
                    .parse::<u32>()
                    .map_err(|_| input_error(format!("invalid `--max-p99-ms` value `{raw}`")))?;
                if !(5..=60_000).contains(&max_p99_ms) {
                    return Err(input_error("`--max-p99-ms` must be in 5..=60000"));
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
                    "Usage: cargo linda generate rollout [--name <app>] [--namespace default] [--image <img:tag>] [--replicas 4] [--port 8080] [--max-p99-ms 150] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate rollout` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let app_name = match name {
        Some(n) => n,
        None => infer_package_name(&root)?,
    };
    let cfg = RolloutConfig {
        image: image.unwrap_or_else(|| format!("ghcr.io/linda-apps/{app_name}:latest")),
        name: app_name,
        namespace,
        replicas,
        port,
        max_p99_ms,
    };

    let target_dir = out_dir.unwrap_or_else(|| root.join("deploy").join("rollout"));
    fs::create_dir_all(&target_dir)?;

    let files = [
        ("rollout.yaml", render_argo_rollout(&cfg)),
        ("analysis-template.yaml", render_analysis_template(&cfg)),
        ("gateway-httproute.yaml", render_gateway_httproute(&cfg)),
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
        "Generated {} progressive canary rollout manifest(s) in {}",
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

fn render_argo_rollout(cfg: &RolloutConfig) -> String {
    format!(
        r#"# Generated by `cargo linda generate rollout` — Argo Rollouts Canary Progressive Delivery
apiVersion: argoproj.io/v1alpha1
kind: Rollout
metadata:
  name: {name}
  namespace: {namespace}
  labels:
    app.kubernetes.io/name: {name}
    app.kubernetes.io/managed-by: cargo-linda
spec:
  replicas: {replicas}
  revisionHistoryLimit: 5
  selector:
    matchLabels:
      app.kubernetes.io/name: {name}
  template:
    metadata:
      labels:
        app.kubernetes.io/name: {name}
    spec:
      securityContext:
        runAsNonRoot: true
      affinity:
        podAntiAffinity:
          preferredDuringSchedulingIgnoredDuringExecution:
            - weight: 100
              podAffinityTerm:
                labelSelector:
                  matchLabels:
                    app.kubernetes.io/name: {name}
                topologyKey: topology.kubernetes.io/zone
      containers:
        - name: {name}
          image: {image}
          ports:
            - name: http
              containerPort: {port}
          readinessProbe:
            httpGet:
              path: /actuator/health/readiness
              port: http
            initialDelaySeconds: 3
            periodSeconds: 5
          livenessProbe:
            httpGet:
              path: /actuator/health/liveness
              port: http
            initialDelaySeconds: 10
            periodSeconds: 10
          securityContext:
            allowPrivilegeEscalation: false
            readOnlyRootFilesystem: true
            capabilities:
              drop: ["ALL"]
  strategy:
    canary:
      canaryService: {name}-canary
      stableService: {name}-stable
      trafficRouting:
        plugins:
          argoproj-labs/gatewayAPI:
            httpRoute: {name}-httproute
            namespace: {namespace}
      analysis:
        templates:
          - templateName: {name}-slo-gate
        startingStep: 1
      steps:
        - setWeight: 10
        - pause: {{duration: 2m}}
        - setWeight: 25
        - pause: {{duration: 5m}}
        - setWeight: 50
        - pause: {{duration: 5m}}
        - setWeight: 100
"#,
        name = cfg.name,
        namespace = cfg.namespace,
        replicas = cfg.replicas,
        image = cfg.image,
        port = cfg.port,
    )
}

fn render_analysis_template(cfg: &RolloutConfig) -> String {
    let p99_seconds = f64::from(cfg.max_p99_ms) / 1000.0;
    format!(
        r#"# Generated by `cargo linda generate rollout` — Prometheus SLO Canary Gate
apiVersion: argoproj.io/v1alpha1
kind: AnalysisTemplate
metadata:
  name: {name}-slo-gate
  namespace: {namespace}
spec:
  metrics:
    - name: error-budget-success-rate
      interval: 1m
      successCondition: result[0] >= 0.995
      failureLimit: 2
      provider:
        prometheus:
          address: http://prometheus-operated.monitoring.svc.cluster.local:9090
          query: |
            sum(rate(http_server_requests_seconds_count{{service="{name}-canary",status!~"5.."}}[2m]))
            /
            clamp_min(sum(rate(http_server_requests_seconds_count{{service="{name}-canary"}}[2m])), 1)
    - name: tail-latency-p99-ms-{max_p99_ms}
      interval: 1m
      successCondition: result[0] <= {p99_seconds:.3}
      failureLimit: 2
      provider:
        prometheus:
          address: http://prometheus-operated.monitoring.svc.cluster.local:9090
          query: |
            histogram_quantile(0.99, sum(rate(http_server_requests_seconds_bucket{{service="{name}-canary"}}[2m])) by (le))
"#,
        name = cfg.name,
        namespace = cfg.namespace,
        max_p99_ms = cfg.max_p99_ms,
        p99_seconds = p99_seconds,
    )
}

fn render_gateway_httproute(cfg: &RolloutConfig) -> String {
    format!(
        r#"# Generated by `cargo linda generate rollout` — Kubernetes Gateway API v1 Traffic Split
apiVersion: gateway.networking.k8s.io/v1
kind: Service
metadata:
  name: {name}-stable
  namespace: {namespace}
spec:
  selector:
    app.kubernetes.io/name: {name}
  ports:
    - name: http
      port: {port}
      targetPort: http
---
apiVersion: v1
kind: Service
metadata:
  name: {name}-canary
  namespace: {namespace}
spec:
  selector:
    app.kubernetes.io/name: {name}
  ports:
    - name: http
      port: {port}
      targetPort: http
---
apiVersion: gateway.networking.k8s.io/v1
kind: HTTPRoute
metadata:
  name: {name}-httproute
  namespace: {namespace}
spec:
  parentRefs:
    - name: linda-edge-gateway
  rules:
    - matches:
        - path:
            type: PathPrefix
            value: /
      backendRefs:
        - name: {name}-stable
          port: {port}
          weight: 100
        - name: {name}-canary
          port: {port}
          weight: 0
"#,
        name = cfg.name,
        namespace = cfg.namespace,
        port = cfg.port,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_canary_rollout_flags_and_renders_argo_analysis_gateway_manifests() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"payments-core\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();

        generate_rollout(&[
            "--namespace".to_owned(),
            "prod-eu".to_owned(),
            "--replicas".to_owned(),
            "6".to_owned(),
            "--max-p99-ms".to_owned(),
            "120".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate rollout");

        let rollout =
            std::fs::read_to_string(dir.path().join("deploy/rollout/rollout.yaml")).unwrap();
        assert!(rollout.contains("apiVersion: argoproj.io/v1alpha1"));
        assert!(rollout.contains("kind: Rollout"));
        assert!(rollout.contains("setWeight: 10"));

        let analysis =
            std::fs::read_to_string(dir.path().join("deploy/rollout/analysis-template.yaml"))
                .unwrap();
        assert!(analysis.contains("kind: AnalysisTemplate"));
        assert!(analysis.contains("120"));

        let route =
            std::fs::read_to_string(dir.path().join("deploy/rollout/gateway-httproute.yaml"))
                .unwrap();
        assert!(route.contains("gateway.networking.k8s.io/v1"));
        assert!(route.contains("kind: HTTPRoute"));

        assert!(generate_rollout(&[
            "--replicas".to_owned(),
            "0".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
            "--force".to_owned(),
        ])
        .is_err());
    }
}
