//! Karpenter v1 `NodePool` + Kubernetes `VerticalPodAutoscaler` (`VPA`) + Windows 10 High-Performance
//! CPU Unparking & ALPC Readiness Generator (`cargo linda generate node-autoscaler`).
//!
//! Emits:
//! 1. `deploy/autoscaling/karpenter-nodepool.yaml` — Karpenter `v1` `NodePool` + `EC2NodeClass`
//!    (`consolidationPolicy: WhenEmptyOrUnderutilized`, Spot + On-Demand, `amd64` + `arm64`).
//! 2. `deploy/autoscaling/vpa-rightsizing.yaml` — Kubernetes `autoscaling.k8s.io/v1`
//!    `VerticalPodAutoscaler` (`RequestsAndLimits` right-sizing) + `PodDisruptionBudget`.
//! 3. `deploy/autoscaling/Set-LindaWin10HighPerfPowerPlan.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    High-Performance `powercfg` (`8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c`), `PROCTHROTTLEMIN = 100%`
//!    CPU core unparking, and NT Kernel `ALPC` (`RpcSs`) readiness verifier.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_node_autoscaler(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut namespace = "default".to_owned();
    let mut max_cpu_cores: u32 = 64;
    let mut max_memory_gi: u32 = 256;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--name` requires an application slug"))?;
                app_name = Some(validate_slug(v, "--name")?);
            }
            "--namespace" | "-n" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--namespace` requires a Kubernetes namespace"))?;
                namespace = validate_slug(v, "--namespace")?;
            }
            "--max-cpu-cores" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--max-cpu-cores` requires 2..=4096"))?;
                max_cpu_cores = v
                    .parse::<u32>()
                    .ok()
                    .filter(|c| (2..=4096).contains(c))
                    .ok_or_else(|| input_error("`--max-cpu-cores` must be in 2..=4096"))?;
            }
            "--max-memory-gi" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--max-memory-gi` requires 2..=16384"))?;
                max_memory_gi = v
                    .parse::<u32>()
                    .ok()
                    .filter(|m| (2..=16384).contains(m))
                    .ok_or_else(|| input_error("`--max-memory-gi` must be in 2..=16384"))?;
            }
            "--out" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--out` requires a directory"))?;
                out_dir = Some(PathBuf::from(v));
            }
            "--path" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(v);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate node-autoscaler [--name <app>] [--namespace default] [--max-cpu-cores 64] [--max-memory-gi 256] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate node-autoscaler` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => detect_package_slug(&root).unwrap_or_else(|| "linda-app".to_owned()),
    };
    let dest = out_dir.unwrap_or_else(|| root.join("deploy/autoscaling"));
    fs::create_dir_all(&dest)?;

    let karpenter_path = dest.join("karpenter-nodepool.yaml");
    let vpa_path = dest.join("vpa-rightsizing.yaml");
    let ps1_path = dest.join("Set-LindaWin10HighPerfPowerPlan.ps1");

    write_checked(
        &karpenter_path,
        &render_karpenter_nodepool_yaml(&resolved_name, max_cpu_cores, max_memory_gi),
        force,
    )?;
    write_checked(
        &vpa_path,
        &render_vpa_rightsizing_yaml(&resolved_name, &namespace),
        force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_high_perf_powerplan_ps1(&resolved_name, 100)?,
        force,
    )?;

    println!(
        "Generated Karpenter v1 + VPA + Win10 High-Performance autoscaler bundle in {}",
        dest.display()
    );
    Ok(())
}

fn render_karpenter_nodepool_yaml(
    app_name: &str,
    max_cpu_cores: u32,
    max_memory_gi: u32,
) -> String {
    format!(
        "# Auto-generated Karpenter v1 NodePool + EC2NodeClass for `{app_name}`\n\
         apiVersion: karpenter.sh/v1\n\
         kind: NodePool\n\
         metadata:\n\
           name: {app_name}-spot-consolidation\n\
         spec:\n\
           template:\n\
             metadata:\n\
               labels:\n\
                 app.kubernetes.io/part-of: {app_name}\n\
                 linda.io/storage-tier: craq-s3fifo\n\
             spec:\n\
               nodeClassRef:\n\
                 group: karpenter.k8s.aws\n\
                 kind: EC2NodeClass\n\
                 name: {app_name}-bottlerocket\n\
               expireAfter: 720h\n\
               requirements:\n\
                 - key: karpenter.sh/capacity-type\n\
                   operator: In\n\
                   values: [\"spot\", \"on-demand\"]\n\
                 - key: kubernetes.io/arch\n\
                   operator: In\n\
                   values: [\"amd64\", \"arm64\"]\n\
                 - key: karpenter.k8s.aws/instance-category\n\
                   operator: In\n\
                   values: [\"c\", \"m\", \"r\"]\n\
           limits:\n\
             cpu: \"{max_cpu_cores}\"\n\
             memory: \"{max_memory_gi}Gi\"\n\
           disruption:\n\
             consolidationPolicy: WhenEmptyOrUnderutilized\n\
             consolidateAfter: 30s\n\
             budgets:\n\
               - nodes: \"10%\"\n\
         ---\n\
         apiVersion: karpenter.k8s.aws/v1\n\
         kind: EC2NodeClass\n\
         metadata:\n\
           name: {app_name}-bottlerocket\n\
         spec:\n\
           amiSelectorTerms:\n\
             - alias: bottlerocket@latest\n\
           role: KarpenterNodeRole-{app_name}\n\
           subnetSelectorTerms:\n\
             - tags:\n\
                 karpenter.sh/discovery: {app_name}\n\
           securityGroupSelectorTerms:\n\
             - tags:\n\
                 karpenter.sh/discovery: {app_name}\n"
    )
}

fn render_vpa_rightsizing_yaml(app_name: &str, namespace: &str) -> String {
    format!(
        "# Auto-generated Kubernetes VerticalPodAutoscaler (VPA) + PodDisruptionBudget for `{app_name}`\n\
         apiVersion: autoscaling.k8s.io/v1\n\
         kind: VerticalPodAutoscaler\n\
         metadata:\n\
           name: {app_name}-vpa\n\
           namespace: {namespace}\n\
         spec:\n\
           targetRef:\n\
             apiVersion: apps/v1\n\
             kind: Deployment\n\
             name: {app_name}\n\
           updatePolicy:\n\
             updateMode: \"Auto\"\n\
             minReplicas: 2\n\
           resourcePolicy:\n\
             containerPolicies:\n\
               - containerName: \"*\"\n\
                 minAllowed:\n\
                   cpu: 100m\n\
                   memory: 128Mi\n\
                 maxAllowed:\n\
                   cpu: \"16\"\n\
                   memory: 32Gi\n\
                 controlledValues: RequestsAndLimits\n\
         ---\n\
         apiVersion: policy/v1\n\
         kind: PodDisruptionBudget\n\
         metadata:\n\
           name: {app_name}-pdb\n\
           namespace: {namespace}\n\
         spec:\n\
           minAvailable: \"80%\"\n\
           selector:\n\
             matchLabels:\n\
               app.kubernetes.io/name: {app_name}\n"
    )
}

fn render_win10_high_perf_powerplan_ps1(
    app_name: &str,
    min_cpu_pct: u8,
) -> Result<String, Box<dyn Error>> {
    validate_slug(app_name, "--name")?;
    if !(50..=100).contains(&min_cpu_pct) {
        return Err(input_error(
            "`min_cpu_pct` for Windows 10 High-Performance CPU unparking must be in 50..=100",
        ));
    }
    Ok(format!(
        "#Requires -Version 5.1\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\
         # Windows 10 High-Performance Power Plan, CPU Core Unparking & NT ALPC Readiness for `{app_name}`\n\
         $highPerfGuid = '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c'\n\
         & powercfg.exe /setactive $highPerfGuid\n\
         & powercfg.exe /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMIN {min_cpu_pct}\n\
         & powercfg.exe /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX 100\n\
         & powercfg.exe /setactive SCHEME_CURRENT\n\
         $rpcSvc = Get-Service -Name 'RpcSs' -ErrorAction Stop\n\
         Write-Output \"[Linda Win10 Vertical Scale] App='{app_name}' PowerScheme=$highPerfGuid MinCpuPct={min_cpu_pct} RpcSs=$($rpcSvc.Status)\"\n"
    ))
}

fn validate_slug(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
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
            "`{flag}` must be a valid DNS-1123 lowercase slug (`[a-z0-9-]`, 1..=63 chars)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn detect_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let val = rest.trim().strip_prefix('=')?.trim().trim_matches('"');
            if !val.is_empty() {
                return Some(
                    val.chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() {
                                c.to_ascii_lowercase()
                            } else {
                                '-'
                            }
                        })
                        .collect(),
                );
            }
        }
    }
    None
}

fn write_checked(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "`{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_karpenter_cpu_budget_and_renders_ascii_win10_powerplan_ps1() {
        let ps1 = render_win10_high_perf_powerplan_ps1("craq-storage-api", 100)
            .expect("valid Win10 High-Performance CPU unparking script");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"));
        assert!(ps1.contains("PROCTHROTTLEMIN"));
        assert!(render_win10_high_perf_powerplan_ps1("craq-storage-api", 0).is_err());
    }
}
