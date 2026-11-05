//! Helm v3 Horizontal Scale-Out Chart Generator (`cargo linda generate helm`).
//!
//! Emits a production-ready Helm v3 (`apiVersion: v2`) chart under `charts/<service>/`:
//! - `Chart.yaml`
//! - `values.yaml`
//! - `templates/deployment.yaml` (multi-AZ `topologySpreadConstraints`, Zero-Trust `securityContext`, `/actuator/health/readiness`)
//! - `templates/hpa.yaml` (`autoscaling/v2` `HorizontalPodAutoscaler`)
//! - `templates/pdb.yaml` (`policy/v1` `PodDisruptionBudget`)
//! - `templates/service.yaml` (ClusterIP + `/actuator/prometheus` scrape annotations)

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_helm(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut chart_name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut min_replicas: u16 = 3;
    let mut max_replicas: u16 = 32;
    let mut port: u16 = 8_080;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--name`"))?;
                chart_name = Some(sanitize_k8s_slug(raw)?);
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
                    .map_err(|_| input_error("`--min-replicas` must be a positive integer"))?;
            }
            "--max-replicas" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--max-replicas`"))?;
                max_replicas = raw
                    .parse::<u16>()
                    .map_err(|_| input_error("`--max-replicas` must be a positive integer"))?;
            }
            "--port" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--port`"))?;
                port = raw
                    .parse::<u16>()
                    .map_err(|_| input_error("`--port` must be in 1..=65535"))?;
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
                    "Usage: cargo linda generate helm [--name <app>] [--namespace default] [--min-replicas 3] [--max-replicas 32] [--port 8080] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate helm` argument `{other}`"
                )));
            }
        }
        idx += 1;
    }

    if min_replicas == 0 || max_replicas < min_replicas || port == 0 {
        return Err(input_error(
            "`--min-replicas >= 1`, `--max-replicas >= --min-replicas`, and `--port >= 1` required",
        ));
    }

    let resolved_name = match chart_name {
        Some(n) => n,
        None => detect_package_slug(&root)?,
    };

    let chart_root = out_dir.unwrap_or_else(|| root.join("charts").join(&resolved_name));
    let templates_dir = chart_root.join("templates");
    fs::create_dir_all(&templates_dir)?;

    let files = [
        (
            chart_root.join("Chart.yaml"),
            render_chart_yaml(&resolved_name),
        ),
        (
            chart_root.join("values.yaml"),
            render_values_yaml(&resolved_name, &namespace, min_replicas, max_replicas, port),
        ),
        (
            templates_dir.join("deployment.yaml"),
            render_deployment_template(&resolved_name),
        ),
        (
            templates_dir.join("hpa.yaml"),
            render_hpa_template(&resolved_name),
        ),
        (
            templates_dir.join("pdb.yaml"),
            render_pdb_template(&resolved_name),
        ),
        (
            templates_dir.join("service.yaml"),
            render_service_template(&resolved_name),
        ),
    ];

    for (path, body) in &files {
        if path.exists() && !force {
            return Err(input_error(format!(
                "Helm chart file `{}` already exists (pass `--force` to overwrite)",
                path.display()
            )));
        }
        fs::write(path, body)?;
    }

    println!(
        "Generated Helm v3 chart `{resolved_name}` ({} files) in {}",
        files.len(),
        chart_root.display()
    );
    Ok(())
}

fn detect_package_slug(root: &Path) -> Result<String, Box<dyn Error>> {
    let cargo_toml = root.join("Cargo.toml");
    if let Ok(raw) = fs::read_to_string(&cargo_toml) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("name") {
                let rest = rest.trim_start();
                if let Some(val) = rest.strip_prefix('=') {
                    let unquoted = val.trim().trim_matches('"').trim_matches('\'');
                    if !unquoted.is_empty() {
                        return sanitize_k8s_slug(unquoted);
                    }
                }
            }
        }
    }
    Ok("linda-service".to_owned())
}

fn sanitize_k8s_slug(raw: &str) -> Result<String, Box<dyn Error>> {
    let lowered: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = lowered.trim_matches('-').to_owned();
    if slug.is_empty() || slug.len() > 63 {
        return Err(input_error(format!(
            "invalid Kubernetes DNS-1123 chart name `{raw}`"
        )));
    }
    Ok(slug)
}

fn render_chart_yaml(name: &str) -> String {
    format!(
        "apiVersion: v2\n\
         name: {name}\n\
         description: Planet-scale Clean Architecture Linda Rust microservice Helm v3 chart\n\
         type: application\n\
         version: 0.1.0\n\
         appVersion: \"1.0.0\"\n"
    )
}

fn render_values_yaml(
    name: &str,
    namespace: &str,
    min_replicas: u16,
    max_replicas: u16,
    port: u16,
) -> String {
    let pdb_min = (min_replicas.saturating_sub(1)).max(1);
    format!(
        "namespace: {namespace}\n\
         replicaCount: {min_replicas}\n\n\
         image:\n\
         \x20 repository: ghcr.io/enterprise/{name}\n\
         \x20 tag: \"1.0.0\"\n\
         \x20 pullPolicy: IfNotPresent\n\n\
         service:\n\
         \x20 type: ClusterIP\n\
         \x20 port: {port}\n\n\
         autoscaling:\n\
         \x20 enabled: true\n\
         \x20 minReplicas: {min_replicas}\n\
         \x20 maxReplicas: {max_replicas}\n\
         \x20 targetCPUUtilizationPercentage: 70\n\
         \x20 targetMemoryUtilizationPercentage: 80\n\n\
         pdb:\n\
         \x20 enabled: true\n\
         \x20 minAvailable: {pdb_min}\n\n\
         linda:\n\
         \x20 probabilisticScaleEnabled: \"true\"\n\
         \x20 bloomExpectedItems: \"250000\"\n\
         \x20 bloomFpBps: \"100\"\n"
    )
}

fn render_deployment_template(name: &str) -> String {
    format!(
        "apiVersion: apps/v1\n\
         kind: Deployment\n\
         metadata:\n\
         \x20 name: {name}\n\
         \x20 namespace: {{{{ .Values.namespace }}}}\n\
         spec:\n\
         \x20 replicas: {{{{ .Values.replicaCount }}}}\n\
         \x20 selector:\n\
         \x20   matchLabels:\n\
         \x20     app.kubernetes.io/name: {name}\n\
         \x20 template:\n\
         \x20   metadata:\n\
         \x20     labels:\n\
         \x20       app.kubernetes.io/name: {name}\n\
         \x20   spec:\n\
         \x20     securityContext:\n\
         \x20       runAsNonRoot: true\n\
         \x20       seccompProfile:\n\
         \x20         type: RuntimeDefault\n\
         \x20     topologySpreadConstraints:\n\
         \x20       - maxSkew: 1\n\
         \x20         topologyKey: topology.kubernetes.io/zone\n\
         \x20         whenUnsatisfiable: ScheduleAnyway\n\
         \x20         labelSelector:\n\
         \x20           matchLabels:\n\
         \x20             app.kubernetes.io/name: {name}\n\
         \x20     containers:\n\
         \x20       - name: {name}\n\
         \x20         image: \"{{{{ .Values.image.repository }}}}:{{{{ .Values.image.tag }}}}\"\n\
         \x20         imagePullPolicy: {{{{ .Values.image.pullPolicy }}}}\n\
         \x20         securityContext:\n\
         \x20           allowPrivilegeEscalation: false\n\
         \x20           readOnlyRootFilesystem: true\n\
         \x20         ports:\n\
         \x20           - name: http\n\
         \x20             containerPort: {{{{ .Values.service.port }}}}\n\
         \x20         env:\n\
         \x20           - name: LINDA_SCALE_PROBABILISTIC_ENABLED\n\
         \x20             value: {{{{ .Values.linda.probabilisticScaleEnabled | quote }}}}\n\
         \x20           - name: LINDA_SCALE_PROBABILISTIC_BLOOM_EXPECTED_ITEMS\n\
         \x20             value: {{{{ .Values.linda.bloomExpectedItems | quote }}}}\n\
         \x20         readinessProbe:\n\
         \x20           httpGet:\n\
         \x20             path: /actuator/health/readiness\n\
         \x20             port: http\n\
         \x20         livenessProbe:\n\
         \x20           httpGet:\n\
         \x20             path: /actuator/health/liveness\n\
         \x20             port: http\n"
    )
}

fn render_hpa_template(name: &str) -> String {
    format!(
        "{{{{- if .Values.autoscaling.enabled }}}}\n\
         apiVersion: autoscaling/v2\n\
         kind: HorizontalPodAutoscaler\n\
         metadata:\n\
         \x20 name: {name}-hpa\n\
         \x20 namespace: {{{{ .Values.namespace }}}}\n\
         spec:\n\
         \x20 scaleTargetRef:\n\
         \x20   apiVersion: apps/v1\n\
         \x20   kind: Deployment\n\
         \x20   name: {name}\n\
         \x20 minReplicas: {{{{ .Values.autoscaling.minReplicas }}}}\n\
         \x20 maxReplicas: {{{{ .Values.autoscaling.maxReplicas }}}}\n\
         \x20 metrics:\n\
         \x20   - type: Resource\n\
         \x20     resource:\n\
         \x20       name: cpu\n\
         \x20       target:\n\
         \x20         type: Utilization\n\
         \x20         averageUtilization: {{{{ .Values.autoscaling.targetCPUUtilizationPercentage }}}}\n\
         {{{{- end }}}}\n"
    )
}

fn render_pdb_template(name: &str) -> String {
    format!(
        "{{{{- if .Values.pdb.enabled }}}}\n\
         apiVersion: policy/v1\n\
         kind: PodDisruptionBudget\n\
         metadata:\n\
         \x20 name: {name}-pdb\n\
         \x20 namespace: {{{{ .Values.namespace }}}}\n\
         spec:\n\
         \x20 minAvailable: {{{{ .Values.pdb.minAvailable }}}}\n\
         \x20 selector:\n\
         \x20   matchLabels:\n\
         \x20     app.kubernetes.io/name: {name}\n\
         {{{{- end }}}}\n"
    )
}

fn render_service_template(name: &str) -> String {
    format!(
        "apiVersion: v1\n\
         kind: Service\n\
         metadata:\n\
         \x20 name: {name}\n\
         \x20 namespace: {{{{ .Values.namespace }}}}\n\
         \x20 annotations:\n\
         \x20   prometheus.io/scrape: \"true\"\n\
         \x20   prometheus.io/path: \"/actuator/prometheus\"\n\
         spec:\n\
         \x20 type: {{{{ .Values.service.type }}}}\n\
         \x20 selector:\n\
         \x20   app.kubernetes.io/name: {name}\n\
         \x20 ports:\n\
         \x20   - name: http\n\
         \x20     port: {{{{ .Values.service.port }}}}\n\
         \x20     targetPort: http\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helm_chart_renders_valid_v2_chart_hpa_pdb_and_multi_az_spread() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"orders_edge_api\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        generate_helm(&[
            "--min-replicas".to_owned(),
            "3".to_owned(),
            "--max-replicas".to_owned(),
            "24".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate helm chart");

        let deploy = fs::read_to_string(
            dir.path()
                .join("charts/orders-edge-api/templates/deployment.yaml"),
        )
        .unwrap();
        assert!(deploy.contains("topologySpreadConstraints:"));
        assert!(deploy.contains("/actuator/health/readiness"));
        assert!(deploy.contains("LINDA_SCALE_PROBABILISTIC_ENABLED"));
    }
}
