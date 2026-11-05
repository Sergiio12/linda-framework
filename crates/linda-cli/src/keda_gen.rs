//! CNCF KEDA v2.15+ Event-Driven Autoscaler & Envoy Adaptive Rate-Limit Generator
//! (`cargo linda generate keda`).
//!
//! Emits production-ready cloud-native event-driven autoscaling manifests under `k8s/keda/`:
//! - `scaledobject.yaml` (`keda.sh/v1alpha1` `ScaledObject` combining Prometheus SLO/latency
//!   triggers + Kafka/stream consumer-group partition lag triggers with stabilization windows)
//! - `triggerauthentication.yaml` (`keda.sh/v1alpha1` `TriggerAuthentication` bound to Kubernetes Secrets)
//! - `envoy-ratelimit-filter.yaml` (`networking.istio.io/v1alpha3` `EnvoyFilter` local token-bucket
//!   edge shedding protecting upstream pods during KEDA scale-up cold starts)

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_keda(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut min_replicas: u16 = 2;
    let mut max_replicas: u16 = 64;
    let mut lag_threshold: u32 = 500;
    let mut topic = "linda.domain.events".to_owned();
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--name`"))?;
                app_name = Some(sanitize_k8s_slug(raw)?);
            }
            "--namespace" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--namespace`"))?;
                namespace = sanitize_k8s_slug(raw)?;
            }
            "--min-replicas" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--min-replicas`"))?;
                min_replicas = raw
                    .parse::<u16>()
                    .map_err(|_| input_error("`--min-replicas` must be an integer >= 1"))?;
            }
            "--max-replicas" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--max-replicas`"))?;
                max_replicas = raw
                    .parse::<u16>()
                    .map_err(|_| input_error("`--max-replicas` must be an integer >= 1"))?;
            }
            "--lag-threshold" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--lag-threshold`"))?;
                lag_threshold = raw
                    .parse::<u32>()
                    .map_err(|_| input_error("`--lag-threshold` must be a positive integer"))?;
            }
            "--topic" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--topic`"))?;
                topic = sanitize_topic_name(raw)?;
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
                    "Usage: cargo linda generate keda [--name <app>] [--namespace default] [--min-replicas 2] [--max-replicas 64] [--lag-threshold 500] [--topic <stream>] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate keda` argument `{other}`"
                )));
            }
        }
        idx += 1;
    }

    if min_replicas == 0 || max_replicas < min_replicas {
        return Err(input_error(
            "`--min-replicas` must be >= 1 and `--max-replicas` >= `--min-replicas`",
        ));
    }
    if lag_threshold == 0 {
        return Err(input_error("`--lag-threshold` must be >= 1"));
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => detect_package_slug(&root)?,
    };

    let keda_dir = out_dir.unwrap_or_else(|| root.join("k8s").join("keda"));
    fs::create_dir_all(&keda_dir)?;

    let files = [
        (
            keda_dir.join("scaledobject.yaml"),
            render_scaled_object_yaml(
                &resolved_name,
                &namespace,
                min_replicas,
                max_replicas,
                lag_threshold,
                &topic,
            ),
        ),
        (
            keda_dir.join("triggerauthentication.yaml"),
            render_trigger_auth_yaml(&resolved_name, &namespace),
        ),
        (
            keda_dir.join("envoy-ratelimit-filter.yaml"),
            render_envoy_ratelimit_filter_yaml(&resolved_name, &namespace),
        ),
    ];

    for (path, body) in &files {
        if path.exists() && !force {
            return Err(input_error(format!(
                "KEDA manifest `{}` already exists (pass `--force` to overwrite)",
                path.display()
            )));
        }
        fs::write(path, body)?;
    }

    println!(
        "Generated CNCF KEDA v2.15+ autoscaler manifests for `{resolved_name}` ({} files) in {}",
        files.len(),
        keda_dir.display()
    );
    Ok(())
}

fn sanitize_k8s_slug(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(input_error(format!(
            "invalid Kubernetes DNS-1123 slug `{raw}`"
        )));
    }
    Ok(trimmed)
}

fn sanitize_topic_name(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err(input_error(format!(
            "invalid stream topic `{raw}` (expected ASCII alphanumeric, `.`, `-`, or `_`)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn detect_package_slug(root: &Path) -> Result<String, Box<dyn Error>> {
    let cargo_toml = root.join("Cargo.toml");
    if let Ok(content) = fs::read_to_string(&cargo_toml) {
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("name") {
                if let Some((_, val)) = rest.split_once('=') {
                    let candidate = val.trim().trim_matches('"').replace('_', "-");
                    if let Ok(slug) = sanitize_k8s_slug(&candidate) {
                        return Ok(slug);
                    }
                }
            }
        }
    }
    Ok("linda-service".to_owned())
}

fn render_scaled_object_yaml(
    name: &str,
    namespace: &str,
    min_replicas: u16,
    max_replicas: u16,
    lag_threshold: u32,
    topic: &str,
) -> String {
    format!(
        r#"# Generated by `cargo linda generate keda`
apiVersion: keda.sh/v1alpha1
kind: ScaledObject
metadata:
  name: {name}-scaledobject
  namespace: {namespace}
  labels:
    app.kubernetes.io/name: {name}
    app.kubernetes.io/managed-by: cargo-linda
spec:
  scaleTargetRef:
    apiVersion: apps/v1
    kind: Deployment
    name: {name}
  pollingInterval: 10
  cooldownPeriod: 120
  minReplicaCount: {min_replicas}
  maxReplicaCount: {max_replicas}
  fallback:
    failureThreshold: 3
    replicas: {min_replicas}
  advanced:
    restoreToOriginalReplicaCount: false
    horizontalPodAutoscalerConfig:
      behavior:
        scaleUp:
          stabilizationWindowSeconds: 15
          policies:
            - type: Percent
              value: 100
              periodSeconds: 15
        scaleDown:
          stabilizationWindowSeconds: 180
          policies:
            - type: Percent
              value: 20
              periodSeconds: 60
  triggers:
    - type: kafka
      metadata:
        bootstrapServers: kafka-headless.{namespace}.svc.cluster.local:9092
        consumerGroup: {name}-consumers
        topic: {topic}
        lagThreshold: "{lag_threshold}"
        activationLagThreshold: "10"
        offsetResetPolicy: latest
      authenticationRef:
        name: {name}-keda-trigger-auth
    - type: prometheus
      metadata:
        serverAddress: http://prometheus-operated.monitoring.svc.cluster.local:9090
        metricName: linda_http_inflight_saturation
        query: sum(rate(linda_http_requests_total{{service="{name}"}}[1m]))
        threshold: "250"
"#
    )
}

fn render_trigger_auth_yaml(name: &str, namespace: &str) -> String {
    format!(
        r#"# Generated by `cargo linda generate keda`
apiVersion: keda.sh/v1alpha1
kind: TriggerAuthentication
metadata:
  name: {name}-keda-trigger-auth
  namespace: {namespace}
spec:
  secretTargetRef:
    - parameter: sasl
      name: {name}-stream-credentials
      key: saslMechanism
    - parameter: username
      name: {name}-stream-credentials
      key: username
    - parameter: password
      name: {name}-stream-credentials
      key: password
    - parameter: tls
      name: {name}-stream-credentials
      key: tlsMode
"#
    )
}

fn render_envoy_ratelimit_filter_yaml(name: &str, namespace: &str) -> String {
    format!(
        r#"# Generated by `cargo linda generate keda`
# Local token-bucket load shedding at the sidecar/ingress edge during KEDA cold-start scale-out
apiVersion: networking.istio.io/v1alpha3
kind: EnvoyFilter
metadata:
  name: {name}-local-ratelimit
  namespace: {namespace}
spec:
  workloadSelector:
    labels:
      app.kubernetes.io/name: {name}
  configPatches:
    - applyTo: HTTP_FILTER
      match:
        context: SIDECAR_INBOUND
        listener:
          filterChain:
            filter:
              name: envoy.filters.network.http_connection_manager
              subFilter:
                name: envoy.filters.http.router
      patch:
        operation: INSERT_BEFORE
        value:
          name: envoy.filters.http.local_ratelimit
          typed_config:
            "@type": type.googleapis.com/udpa.type.v1.TypedStruct
            type_url: type.googleapis.com/envoy.extensions.filters.http.local_ratelimit.v3.LocalRateLimit
            value:
              stat_prefix: http_local_rate_limiter
              token_bucket:
                max_tokens: 2000
                tokens_per_fill: 2000
                fill_interval: 1s
              filter_enabled:
                runtime_key: local_rate_limit_enabled
                default_value:
                  numerator: 100
                  denominator: HUNDRED
              filter_enforced:
                runtime_key: local_rate_limit_enforced
                default_value:
                  numerator: 100
                  denominator: HUNDRED
              response_headers_to_add:
                - append_action: OVERWRITE_IF_EXISTS_OR_ADD
                  header:
                    key: x-linda-edge-ratelimited
                    value: "true"
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keda_generator_rejects_inverted_replica_bounds_and_invalid_lag_threshold() {
        let err = generate_keda(&[
            "--min-replicas".to_owned(),
            "20".to_owned(),
            "--max-replicas".to_owned(),
            "4".to_owned(),
        ])
        .expect_err("min > max must fail");
        assert!(err.to_string().contains("min-replicas"), "{err}");

        let err_lag = generate_keda(&["--lag-threshold".to_owned(), "0".to_owned()])
            .expect_err("zero lag threshold must fail");
        assert!(err_lag.to_string().contains("lag-threshold"), "{err_lag}");
    }

    #[test]
    fn keda_sanitizers_reject_shell_metacharacters_in_slugs_and_topics() {
        assert!(sanitize_k8s_slug("Invalid_Upper").is_err());
        assert!(sanitize_topic_name("orders; rm -rf /").is_err());
        assert_eq!(
            sanitize_topic_name("orders.events_v2").unwrap(),
            "orders.events_v2"
        );
    }
}
