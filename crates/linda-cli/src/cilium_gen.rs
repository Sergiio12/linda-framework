//! CNCF Cilium eBPF L7 Network Policy & Tetragon Kernel Observability Generator
//! (`cargo linda generate cilium`).
//!
//! Emits zero-trust eBPF security manifests in `deploy/cilium/`:
//! - `cilium-l7-policy.yaml`: `cilium.io/v2` `CiliumNetworkPolicy` enforcing L3/L4 pod identity
//!   and L7 eBPF HTTP method + path rules (`/actuator/health`, `/api/v1/.*`).
//! - `cilium-egress-dns.yaml`: FQDN-aware DNS egress whitelist (`toFQDNs`) and database port rules.
//! - `tetragon-tracing-policy.yaml`: `cilium.io/v1alpha1` `TracingPolicyNamespaced` auditing
//!   unexpected `sys_execve` binary execution and sensitive credential reads inside workload pods.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct CiliumConfig {
    name: String,
    namespace: String,
    port: u16,
    egress_fqdn: String,
}

pub(super) fn generate_cilium(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut port: u16 = 8080;
    let mut egress_fqdn = "*.linda.internal".to_owned();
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
            "--port" | "-p" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--port`"))?;
                port = raw
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p > 0)
                    .ok_or_else(|| input_error(format!("invalid TCP port `{raw}`")))?;
            }
            "--egress-fqdn" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--egress-fqdn`"))?;
                egress_fqdn = sanitize_fqdn_pattern(raw)?;
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing directory after `--out`"))?;
                out_dir = Some(PathBuf::from(raw));
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing directory after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--force" | "-f" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate cilium [--name <app>] [--namespace default] [--port 8080] [--egress-fqdn *.internal] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate cilium` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let app_name = match name {
        Some(n) => n,
        None => detect_package_name(&root).unwrap_or_else(|| "linda-service".to_owned()),
    };

    let cfg = CiliumConfig {
        name: app_name,
        namespace,
        port,
        egress_fqdn,
    };

    let target_dir = out_dir.unwrap_or_else(|| root.join("deploy").join("cilium"));
    fs::create_dir_all(&target_dir)?;

    write_manifest(
        &target_dir.join("cilium-l7-policy.yaml"),
        &render_cilium_l7_policy(&cfg),
        force,
    )?;
    write_manifest(
        &target_dir.join("cilium-egress-dns.yaml"),
        &render_cilium_egress_dns(&cfg),
        force,
    )?;
    write_manifest(
        &target_dir.join("tetragon-tracing-policy.yaml"),
        &render_tetragon_tracing_policy(&cfg),
        force,
    )?;

    println!(
        "Generated Cilium eBPF L7 NetworkPolicies & Tetragon kernel observability manifests in {}",
        target_dir.display()
    );
    Ok(())
}

fn sanitize_dns_label(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(input_error(format!(
            "invalid `{flag}` DNS label `{raw}` (expected lowercase RFC 1123 slug `[a-z0-9-]`)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn sanitize_fqdn_pattern(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 253
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'*'))
    {
        return Err(input_error(format!(
            "invalid `--egress-fqdn` pattern `{raw}`"
        )));
    }
    Ok(trimmed.to_owned())
}

fn detect_package_name(root: &Path) -> Option<String> {
    let content = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let cleaned = val.trim().trim_matches('"').trim_matches('\'');
                let slug = cleaned.to_ascii_lowercase().replace('_', "-");
                if sanitize_dns_label(&slug, "--name").is_ok() {
                    return Some(slug);
                }
            }
        }
    }
    None
}

fn write_manifest(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "Cilium manifest `{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_cilium_l7_policy(cfg: &CiliumConfig) -> String {
    format!(
        r#"# Auto-generated by `cargo linda generate cilium`
apiVersion: cilium.io/v2
kind: CiliumNetworkPolicy
metadata:
  name: {name}-l7-zero-trust
  namespace: {ns}
  labels:
    app.kubernetes.io/name: {name}
    app.kubernetes.io/managed-by: cargo-linda
spec:
  endpointSelector:
    matchLabels:
      app.kubernetes.io/name: {name}
  ingress:
    - fromEndpoints:
        - matchLabels:
            io.kubernetes.pod.namespace: {ns}
      toPorts:
        - ports:
            - port: "{port}"
              protocol: TCP
          rules:
            http:
              - method: "GET"
                path: "^/actuator/(health|prometheus|info)$"
              - method: "GET|POST|PUT|PATCH|DELETE"
                path: "^/api/.*"
"#,
        name = cfg.name,
        ns = cfg.namespace,
        port = cfg.port,
    )
}

fn render_cilium_egress_dns(cfg: &CiliumConfig) -> String {
    format!(
        r#"# Auto-generated by `cargo linda generate cilium`
apiVersion: cilium.io/v2
kind: CiliumNetworkPolicy
metadata:
  name: {name}-fqdn-egress
  namespace: {ns}
spec:
  endpointSelector:
    matchLabels:
      app.kubernetes.io/name: {name}
  egress:
    - toEndpoints:
        - matchLabels:
            io.kubernetes.pod.namespace: kube-system
            k8s-app: kube-dns
      toPorts:
        - ports:
            - port: "53"
              protocol: ANY
          rules:
            dns:
              - matchPattern: "*"
    - toFQDNs:
        - matchPattern: "{fqdn}"
      toPorts:
        - ports:
            - port: "5432"
              protocol: TCP
            - port: "3306"
              protocol: TCP
            - port: "1433"
              protocol: TCP
            - port: "1521"
              protocol: TCP
            - port: "4317"
              protocol: TCP
            - port: "443"
              protocol: TCP
"#,
        name = cfg.name,
        ns = cfg.namespace,
        fqdn = cfg.egress_fqdn,
    )
}

fn render_tetragon_tracing_policy(cfg: &CiliumConfig) -> String {
    format!(
        r#"# Auto-generated by `cargo linda generate cilium`
apiVersion: cilium.io/v1alpha1
kind: TracingPolicyNamespaced
metadata:
  name: {name}-runtime-guard
  namespace: {ns}
spec:
  podSelector:
    matchLabels:
      app.kubernetes.io/name: {name}
  kprobes:
    - call: "sys_execve"
      syscall: true
      args:
        - index: 0
          type: "string"
      selectors:
        - matchBinaries:
            - operator: "NotIn"
              values:
                - "/usr/local/bin/{name}"
          matchActions:
            - action: Post
    - call: "security_file_permission"
      syscall: false
      args:
        - index: 0
          type: "file"
        - index: 1
          type: "int"
      selectors:
        - matchArgs:
            - index: 0
              operator: "Prefix"
              values:
                - "/etc/shadow"
                - "/var/run/secrets/kubernetes.io/serviceaccount/token"
          matchActions:
            - action: Post
"#,
        name = cfg.name,
        ns = cfg.namespace,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cilium_generator_rejects_invalid_dns_namespace_and_renders_ebpf_policies() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(generate_cilium(&[
            "--name".to_owned(),
            "Bad_Name!".to_owned(),
            "--out".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .is_err());

        generate_cilium(&[
            "--name".to_owned(),
            "orders-service".to_owned(),
            "--namespace".to_owned(),
            "prod-ebpf".to_owned(),
            "--port".to_owned(),
            "8080".to_owned(),
            "--egress-fqdn".to_owned(),
            "db.eu.linda.internal".to_owned(),
            "--out".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("cilium generation succeeds");

        let l7 = std::fs::read_to_string(dir.path().join("cilium-l7-policy.yaml")).unwrap();
        assert!(l7.contains("kind: CiliumNetworkPolicy"));
        assert!(l7.contains("prod-ebpf"));

        let dns = std::fs::read_to_string(dir.path().join("cilium-egress-dns.yaml")).unwrap();
        assert!(dns.contains("db.eu.linda.internal"));

        let tetra =
            std::fs::read_to_string(dir.path().join("tetragon-tracing-policy.yaml")).unwrap();
        assert!(tetra.contains("TracingPolicyNamespaced"));
    }
}
