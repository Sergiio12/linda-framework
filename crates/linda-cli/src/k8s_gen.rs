//! Zero-Trust Kubernetes / OpenShift manifest generator (`cargo linda generate k8s`).
//!
//! Emits hardened `apps/v1` `Deployment` (wired to `/actuator/health/liveness` &
//! `/actuator/health/readiness`, `runAsNonRoot: true`, `readOnlyRootFilesystem: true`,
//! `capabilities.drop: ["ALL"]`), `Service`, `autoscaling/v2` `HorizontalPodAutoscaler`,
//! and `networking.k8s.io/v1` `NetworkPolicy` YAML manifests.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_k8s(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut image: Option<String> = None;
    let mut port: u16 = 8080;
    let mut replicas: u32 = 2;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--name`"))?;
                app_name = Some(validate_dns_label(raw, "--name")?);
            }
            "--namespace" | "-n" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--namespace`"))?;
                namespace = validate_dns_label(raw, "--namespace")?;
            }
            "--image" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--image`"))?;
                if raw.trim().is_empty() || raw.contains(['\n', '\r', ' ', '\'', '"']) {
                    return Err(input_error("invalid container image reference"));
                }
                image = Some(raw.trim().to_owned());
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
            "--replicas" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--replicas`"))?;
                replicas = raw
                    .parse::<u32>()
                    .ok()
                    .filter(|&r| (1..=100).contains(&r))
                    .ok_or_else(|| input_error("`--replicas` must be an integer in 1..=100"))?;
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
                    "Usage: cargo linda generate k8s [--name <app>] [--namespace default] [--image <img:tag>] [--port 8080] [--replicas 2] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate k8s` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => detect_cargo_name(&root).unwrap_or_else(|| "linda-service".to_owned()),
    };
    let resolved_image =
        image.unwrap_or_else(|| format!("ghcr.io/enterprise/{resolved_name}:0.1.0"));
    let target_dir = out_dir.unwrap_or_else(|| root.join("k8s"));
    fs::create_dir_all(&target_dir)?;

    let files = [
        (
            target_dir.join("deployment.yaml"),
            render_deployment_yaml(&resolved_name, &namespace, &resolved_image, port, replicas),
        ),
        (
            target_dir.join("service.yaml"),
            render_service_yaml(&resolved_name, &namespace, port),
        ),
        (
            target_dir.join("hpa.yaml"),
            render_hpa_yaml(&resolved_name, &namespace, replicas),
        ),
        (
            target_dir.join("networkpolicy.yaml"),
            render_netpol_yaml(&resolved_name, &namespace, port),
        ),
    ];

    for (path, content) in &files {
        if path.exists() && !force {
            return Err(input_error(format!(
                "`{}` already exists (pass `--force` to overwrite)",
                path.display()
            )));
        }
        fs::write(path, content)?;
    }

    println!(
        "Generated {} Zero-Trust Kubernetes manifest(s) for `{resolved_name}` in {}",
        files.len(),
        target_dir.display()
    );
    Ok(())
}

fn validate_dns_label(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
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
            "`{flag}` must be a valid RFC 1123 DNS label (lowercase alphanumeric + `-`, <= 63 chars)"
        )));
    }
    Ok(trimmed)
}

fn detect_cargo_name(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let unquoted = val.trim().trim_matches('"').trim_matches('\'');
                if let Ok(valid) = validate_dns_label(unquoted, "name") {
                    return Some(valid);
                }
            }
        }
    }
    None
}

fn render_deployment_yaml(
    name: &str,
    namespace: &str,
    image: &str,
    port: u16,
    replicas: u32,
) -> String {
    format!(
        r##"# Auto-generated by `cargo linda generate k8s`
apiVersion: apps/v1
kind: Deployment
metadata:
  name: {name}
  namespace: {namespace}
  labels:
    app.kubernetes.io/name: {name}
    app.kubernetes.io/managed-by: cargo-linda
spec:
  replicas: {replicas}
  selector:
    matchLabels:
      app.kubernetes.io/name: {name}
  template:
    metadata:
      labels:
        app.kubernetes.io/name: {name}
    spec:
      automountServiceAccountToken: false
      securityContext:
        runAsNonRoot: true
        runAsUser: 10001
        runAsGroup: 10001
        seccompProfile:
          type: RuntimeDefault
      containers:
        - name: {name}
          image: {image}
          imagePullPolicy: IfNotPresent
          ports:
            - name: http
              containerPort: {port}
              protocol: TCP
          env:
            - name: LINDA_PROFILE
              value: "prod"
          securityContext:
            allowPrivilegeEscalation: false
            readOnlyRootFilesystem: true
            capabilities:
              drop:
                - ALL
          livenessProbe:
            httpGet:
              path: /actuator/health/liveness
              port: http
            initialDelaySeconds: 5
            periodSeconds: 15
          readinessProbe:
            httpGet:
              path: /actuator/health/readiness
              port: http
            initialDelaySeconds: 3
            periodSeconds: 10
          resources:
            requests:
              cpu: "100m"
              memory: "128Mi"
            limits:
              cpu: "1000m"
              memory: "512Mi"
"##
    )
}

fn render_service_yaml(name: &str, namespace: &str, port: u16) -> String {
    format!(
        r##"# Auto-generated by `cargo linda generate k8s`
apiVersion: v1
kind: Service
metadata:
  name: {name}
  namespace: {namespace}
  labels:
    app.kubernetes.io/name: {name}
spec:
  type: ClusterIP
  selector:
    app.kubernetes.io/name: {name}
  ports:
    - name: http
      port: {port}
      targetPort: http
      protocol: TCP
"##
    )
}

fn render_hpa_yaml(name: &str, namespace: &str, min_replicas: u32) -> String {
    let max_replicas = min_replicas.saturating_mul(4).max(4);
    format!(
        r##"# Auto-generated by `cargo linda generate k8s`
apiVersion: autoscaling/v2
kind: HorizontalPodAutoscaler
metadata:
  name: {name}
  namespace: {namespace}
spec:
  scaleTargetRef:
    apiVersion: apps/v1
    kind: Deployment
    name: {name}
  minReplicas: {min_replicas}
  maxReplicas: {max_replicas}
  metrics:
    - type: Resource
      resource:
        name: cpu
        target:
          type: Utilization
          averageUtilization: 75
"##
    )
}

fn render_netpol_yaml(name: &str, namespace: &str, port: u16) -> String {
    format!(
        r##"# Auto-generated by `cargo linda generate k8s`
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata:
  name: {name}-ingress
  namespace: {namespace}
spec:
  podSelector:
    matchLabels:
      app.kubernetes.io/name: {name}
  policyTypes:
    - Ingress
  ingress:
    - ports:
        - protocol: TCP
          port: {port}
"##
    )
}
