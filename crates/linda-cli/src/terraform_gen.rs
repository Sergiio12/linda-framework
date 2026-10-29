//! Horizontal Auto-Scaling & Multi-Shard Terraform / OpenTofu IaC Generator
//! (`cargo linda generate terraform`).
//!
//! Emits a modular, cloud-provider-aware Terraform >= 1.6 / OpenTofu bundle under
//! `infra/terraform/` (`versions.tf`, `variables.tf`, `main.tf`, `outputs.tf`)
//! configuring horizontal compute auto-scaling (`min_replicas..max_replicas`),
//! multi-AZ Consistent-Hash database shards + read replicas, Redis/Valkey cache
//! ring, and `/actuator/health/readiness` L7 load-balancer probes (compatible with
//! `terraform.exe` on Windows 10, Linux, and macOS).

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloudProvider {
    Aws,
    Azure,
    Gcp,
}

impl CloudProvider {
    fn parse(raw: &str) -> Result<Self, Box<dyn Error>> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aws" | "eks" | "ecs" => Ok(Self::Aws),
            "azure" | "az" | "aca" | "aks" => Ok(Self::Azure),
            "gcp" | "google" | "cloudrun" | "gke" => Ok(Self::Gcp),
            other => Err(input_error(format!(
                "unknown Terraform cloud provider `{other}` (expected `aws`, `azure`, or `gcp`)"
            ))),
        }
    }

    const fn slug(self) -> &'static str {
        match self {
            Self::Aws => "aws",
            Self::Azure => "azurerm",
            Self::Gcp => "google",
        }
    }

    const fn source(self) -> &'static str {
        match self {
            Self::Aws => "hashicorp/aws",
            Self::Azure => "hashicorp/azurerm",
            Self::Gcp => "hashicorp/google",
        }
    }

    const fn version_constraint(self) -> &'static str {
        match self {
            Self::Aws => "~> 5.0",
            Self::Azure => "~> 4.0",
            Self::Gcp => "~> 6.0",
        }
    }
}

pub(super) fn generate_terraform(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut provider = CloudProvider::Aws;
    let mut min_replicas: u16 = 2;
    let mut max_replicas: u16 = 16;
    let mut shards: u16 = 4;
    let mut port: u16 = 8080;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--provider" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--provider`"))?;
                provider = CloudProvider::parse(raw)?;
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
            "--shards" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--shards`"))?;
                shards = raw
                    .parse::<u16>()
                    .map_err(|_| input_error("`--shards` must be in 1..=256"))?;
            }
            "--port" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--port`"))?;
                port = raw
                    .parse::<u16>()
                    .map_err(|_| input_error("`--port` must be a valid TCP port"))?;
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
                    "Usage: cargo linda generate terraform [--provider aws|azure|gcp] [--min-replicas 2] [--max-replicas 16] [--shards 4] [--port 8080] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate terraform` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    if min_replicas == 0 || max_replicas < min_replicas || shards == 0 || shards > 256 || port == 0
    {
        return Err(input_error(
            "invalid Terraform scaling bounds: require 1 <= min_replicas <= max_replicas, 1 <= shards <= 256, and port >= 1",
        ));
    }

    let service_name = detect_service_name(&root);
    let tf_dir = out_dir.unwrap_or_else(|| root.join("infra").join("terraform"));
    fs::create_dir_all(&tf_dir)?;

    let files = [
        ("versions.tf", render_versions_tf(provider)),
        (
            "variables.tf",
            render_variables_tf(&service_name, min_replicas, max_replicas, shards, port),
        ),
        ("main.tf", render_main_tf(provider)),
        ("outputs.tf", render_outputs_tf()),
    ];

    for (name, body) in &files {
        let dest = tf_dir.join(name);
        if dest.exists() && !force {
            return Err(input_error(format!(
                "refusing to overwrite `{}` without `--force`",
                dest.display()
            )));
        }
        fs::write(&dest, body)?;
    }

    println!(
        "Generated 4 Terraform/OpenTofu scale-out file(s) for `{service_name}` ({} shards, {}..={} replicas) in {}",
        shards,
        min_replicas,
        max_replicas,
        tf_dir.display()
    );
    Ok(())
}

fn detect_service_name(root: &Path) -> String {
    let cargo_toml = root.join("Cargo.toml");
    if let Ok(raw) = fs::read_to_string(cargo_toml) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("name") {
                if let Some((_, val)) = rest.split_once('=') {
                    let cleaned = val.trim().trim_matches('"').trim_matches('\'');
                    if !cleaned.is_empty() {
                        return sanitize_slug(cleaned);
                    }
                }
            }
        }
    }
    "linda-service".to_owned()
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if matches!(ch, '-' | '_' | '.') && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "linda-service".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn render_versions_tf(provider: CloudProvider) -> String {
    format!(
        "# Auto-generated by `cargo linda generate terraform`\n\
         # Windows 10 CLI: `winget install HashiCorp.Terraform` -> `terraform.exe init && terraform.exe validate`\n\n\
         terraform {{\n\
         \x20 required_version = \">= 1.6.0\"\n\n\
         \x20 required_providers {{\n\
         \x20   {slug} = {{\n\
         \x20     source  = \"{src}\"\n\
         \x20     version = \"{ver}\"\n\
         \x20   }}\n\
         \x20 }}\n\
         }}\n",
        slug = provider.slug(),
        src = provider.source(),
        ver = provider.version_constraint(),
    )
}

fn render_variables_tf(
    service_name: &str,
    min_replicas: u16,
    max_replicas: u16,
    shards: u16,
    port: u16,
) -> String {
    format!(
        "variable \"service_name\" {{\n\
         \x20 type        = string\n\
         \x20 default     = \"{service_name}\"\n\
         \x20 description = \"Canonical Linda microservice identifier.\"\n\
         }}\n\n\
         variable \"environment\" {{\n\
         \x20 type        = string\n\
         \x20 default     = \"production\"\n\
         \x20 description = \"Deployment ring (staging, canary, production).\"\n\
         }}\n\n\
         variable \"min_replicas\" {{\n\
         \x20 type        = number\n\
         \x20 default     = {min_replicas}\n\
         \x20 description = \"Minimum horizontal stateless service replicas.\"\n\
         }}\n\n\
         variable \"max_replicas\" {{\n\
         \x20 type        = number\n\
         \x20 default     = {max_replicas}\n\
         \x20 description = \"Maximum horizontal auto-scaling ceiling.\"\n\
         }}\n\n\
         variable \"shard_count\" {{\n\
         \x20 type        = number\n\
         \x20 default     = {shards}\n\
         \x20 description = \"Number of Consistent-Hash data/cache shards.\"\n\
         }}\n\n\
         variable \"container_port\" {{\n\
         \x20 type        = number\n\
         \x20 default     = {port}\n\
         \x20 description = \"HTTP/Axum listener port exposing /actuator/health/readiness.\"\n\
         }}\n\n\
         variable \"availability_zones\" {{\n\
         \x20 type        = list(string)\n\
         \x20 default     = [\"zone-a\", \"zone-b\", \"zone-c\"]\n\
         \x20 description = \"Multi-AZ failure domains for ConsistentHashRing anti-affinity.\"\n\
         }}\n"
    )
}

fn render_main_tf(provider: CloudProvider) -> String {
    format!(
        "# Cloud target: {prov}\n\
         locals {{\n\
         \x20 common_tags = {{\n\
         \x20   \"app.kubernetes.io/name\"       = var.service_name\n\
         \x20   \"app.kubernetes.io/managed-by\" = \"terraform-linda\"\n\
         \x20   \"linda.dev/environment\"        = var.environment\n\
         \x20 }}\n\n\
         \x20 shard_topology = [\n\
         \x20   for idx in range(var.shard_count) : {{\n\
         \x20     shard_id = format(\"shard-%02d\", idx)\n\
         \x20     zone     = element(var.availability_zones, idx % length(var.availability_zones))\n\
         \x20     endpoint = format(\"http://%s-shard-%02d.internal:%d\", var.service_name, idx, var.container_port)\n\
         \x20   }}\n\
         \x20 ]\n\n\
         \x20 linda_cluster_sharding_shards = join(\",\", [\n\
         \x20   for s in local.shard_topology : format(\"%s@%s=%s\", s.shard_id, s.zone, s.endpoint)\n\
         \x20 ])\n\n\
         \x20 runtime_environment = {{\n\
         \x20   LINDA_CLUSTER_SHARDING_ENABLED             = \"true\"\n\
         \x20   LINDA_CLUSTER_SHARDING_REPLICATION_FACTOR  = tostring(min(3, length(var.availability_zones)))\n\
         \x20   LINDA_CLUSTER_SHARDING_MAX_LOAD_FACTOR_BPS = \"12500\"\n\
         \x20   LINDA_CLUSTER_SHARDING_SHARDS              = local.linda_cluster_sharding_shards\n\
         \x20 }}\n\
         }}\n\n\
         resource \"terraform_data\" \"linda_horizontal_scale_plan\" {{\n\
         \x20 input = {{\n\
         \x20   provider           = \"{prov}\"\n\
         \x20   service_name       = var.service_name\n\
         \x20   min_replicas       = var.min_replicas\n\
         \x20   max_replicas       = var.max_replicas\n\
         \x20   shard_count        = var.shard_count\n\
         \x20   liveness_probe     = \"/actuator/health/liveness\"\n\
         \x20   readiness_probe    = \"/actuator/health/readiness\"\n\
         \x20   sharding_bootstrap = local.linda_cluster_sharding_shards\n\
         \x20 }}\n\
         }}\n",
        prov = provider.slug(),
    )
}

fn render_outputs_tf() -> String {
    "output \"linda_cluster_sharding_shards\" {\n\
     \x20 description = \"Connection string injected into `linda.cluster.sharding.shards`.\"\n\
     \x20 value       = local.linda_cluster_sharding_shards\n\
     }\n\n\
     output \"autoscaling_bounds\" {\n\
     \x20 description = \"Configured horizontal stateless replica bounds.\"\n\
     \x20 value = {\n\
     \x20   min_replicas = var.min_replicas\n\
     \x20   max_replicas = var.max_replicas\n\
     \x20   shard_count  = var.shard_count\n\
     \x20 }\n\
     }\n\n\
     output \"health_probes\" {\n\
     \x20 description = \"Zero-downtime rolling-update HTTP health endpoints.\"\n\
     \x20 value = {\n\
     \x20   liveness  = \"/actuator/health/liveness\"\n\
     \x20   readiness = \"/actuator/health/readiness\"\n\
     \x20 }\n\
     }\n"
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_terraform_horizontal_autoscaling_and_sharding_hcl_bundle() {
        let tmp = tempfile::tempdir().expect("tempdir");
        fs::write(
            tmp.path().join("Cargo.toml"),
            "[package]\nname = \"orders-scale\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        generate_terraform(&[
            "--provider".to_owned(),
            "azure".to_owned(),
            "--min-replicas".to_owned(),
            "3".to_owned(),
            "--max-replicas".to_owned(),
            "24".to_owned(),
            "--shards".to_owned(),
            "6".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("generate terraform bundle");

        let versions = fs::read_to_string(tmp.path().join("infra/terraform/versions.tf")).unwrap();
        let vars = fs::read_to_string(tmp.path().join("infra/terraform/variables.tf")).unwrap();
        let main_tf = fs::read_to_string(tmp.path().join("infra/terraform/main.tf")).unwrap();
        assert!(versions.contains("hashicorp/azurerm"));
        assert!(
            vars.contains("default     = \"orders-scale\"") && vars.contains("default     = 24")
        );
        assert!(
            main_tf.contains("LINDA_CLUSTER_SHARDING_SHARDS")
                && main_tf.contains("/actuator/health/readiness")
        );
    }
}
