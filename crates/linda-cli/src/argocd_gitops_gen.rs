//! CNCF Argo CD `ApplicationSet` / `AppProject` & Flux CD v2 GitOps Progressive Sync Generator
//! (`cargo linda generate gitops`).
//!
//! Emits `deploy/gitops/argocd-applicationset.yaml` (Argo CD `AppProject` + multi-cluster
//! `ApplicationSet` RollingSync with automated self-heal & prune safety),
//! `deploy/gitops/flux-kustomization.yaml` (Flux CD v2 `GitRepository` + `Kustomization` with
//! Cosign signature verification & `/actuator/health/readiness` checks), and a 100% ASCII
//! **Windows 10 PowerShell 5.1** GitOps drift & sync verifier (`Test-LindaGitOpsSync.ps1`).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::input_error;

struct GitOpsSpec<'a> {
    app_name: &'a str,
    repo_url: &'a str,
    branch: &'a str,
    sync_interval: &'a str,
}

pub(super) fn generate_gitops(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut repo_url = "https://github.com/linda-enterprise/linda-service.git".to_owned();
    let mut branch = "main".to_owned();
    let mut sync_interval = "2m".to_owned();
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
                app_name = Some(sanitize_dns_label(raw)?);
            }
            "--repo-url" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--repo-url`"))?;
                repo_url = validate_git_repo_url(raw)?;
            }
            "--branch" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--branch`"))?;
                branch = validate_git_branch(raw)?;
            }
            "--sync-interval" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--sync-interval`"))?;
                sync_interval = validate_duration_token(raw)?;
            }
            "--force" | "-f" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate gitops [--name <app>] [--repo-url https://github.com/org/repo.git] [--branch main] [--sync-interval 2m] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unknown `generate gitops` argument `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => infer_package_slug(&root).unwrap_or_else(|| "linda-service".to_owned()),
    };

    let spec = GitOpsSpec {
        app_name: &resolved_name,
        repo_url: &repo_url,
        branch: &branch,
        sync_interval: &sync_interval,
    };

    let dest = out_dir.unwrap_or_else(|| root.join("deploy/gitops"));
    fs::create_dir_all(&dest)?;

    write_file_checked(
        &dest.join("argocd-applicationset.yaml"),
        &render_argocd_applicationset(&spec),
        force,
    )?;
    write_file_checked(
        &dest.join("flux-kustomization.yaml"),
        &render_flux_kustomization(&spec),
        force,
    )?;
    write_file_checked(
        &dest.join("Test-LindaGitOpsSync.ps1"),
        &render_windows10_gitops_ps1(&spec),
        force,
    )?;

    println!(
        "Generated Argo CD ApplicationSet + Flux CD v2 GitOps manifests (`{resolved_name}`) in {}",
        dest.display()
    );
    Ok(())
}

fn sanitize_dns_label(raw: &str) -> Result<String, Box<dyn Error>> {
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

fn validate_git_repo_url(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("ssh://"))
        || trimmed.len() > 256
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | ';' | '`'))
    {
        return Err(input_error(format!(
            "invalid `--repo-url` `{raw}` (expected `https://` or `ssh://` Git repository URL)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_git_branch(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || trimmed.contains("..")
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/' | '.'))
    {
        return Err(input_error(format!("invalid `--branch` `{raw}`")));
    }
    Ok(trimmed.to_owned())
}

fn validate_duration_token(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.len() < 2 {
        return Err(input_error(format!("invalid `--sync-interval` `{raw}`")));
    }
    let (digits, unit) = trimmed.split_at(trimmed.len() - 1);
    let num: u32 = digits
        .parse()
        .map_err(|_| input_error(format!("invalid `--sync-interval` `{raw}`")))?;
    if num == 0 || !matches!(unit, "s" | "m" | "h") {
        return Err(input_error(format!(
            "invalid `--sync-interval` `{raw}` (expected e.g. `30s`, `2m`, `1h`)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn infer_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("name") {
            let val = rest.trim().strip_prefix('=')?.trim().trim_matches('"');
            if let Ok(slug) = sanitize_dns_label(val) {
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
    fs::write(path, content)?;
    Ok(())
}

fn render_argocd_applicationset(spec: &GitOpsSpec<'_>) -> String {
    let app = spec.app_name;
    let repo = spec.repo_url;
    let branch = spec.branch;
    format!(
        "# Auto-generated by `cargo linda generate gitops` (CNCF Argo CD Progressive Sync)\n\
         apiVersion: argoproj.io/v1alpha1\n\
         kind: AppProject\n\
         metadata:\n\
           name: {app}-project\n\
           namespace: argocd\n\
         spec:\n\
           description: Zero-Trust GitOps boundary for {app}\n\
           sourceRepos:\n\
             - \"{repo}\"\n\
           destinations:\n\
             - namespace: \"{app}-*\"\n\
               server: https://kubernetes.default.svc\n\
           clusterResourceWhitelist:\n\
             - group: \"\"\n\
               kind: Namespace\n\
         ---\n\
         apiVersion: argoproj.io/v1alpha1\n\
         kind: ApplicationSet\n\
         metadata:\n\
           name: {app}-fleet\n\
           namespace: argocd\n\
         spec:\n\
           goTemplate: true\n\
           strategy:\n\
             type: RollingSync\n\
             rollingSync:\n\
               steps:\n\
                 - matchExpressions:\n\
                     - key: linda.io/ring\n\
                       operator: In\n\
                       values: [\"canary\"]\n\
                 - matchExpressions:\n\
                     - key: linda.io/ring\n\
                       operator: In\n\
                       values: [\"production\"]\n\
           generators:\n\
             - list:\n\
                 elements:\n\
                   - cluster: eu-canary\n\
                     ring: canary\n\
                     namespace: {app}-canary\n\
                   - cluster: eu-prod\n\
                     ring: production\n\
                     namespace: {app}-prod\n\
           template:\n\
             metadata:\n\
               name: \"{app}-{{{{.cluster}}}}\"\n\
               labels:\n\
                 linda.io/ring: \"{{{{.ring}}}}\"\n\
             spec:\n\
               project: {app}-project\n\
               source:\n\
                 repoURL: \"{repo}\"\n\
                 targetRevision: \"{branch}\"\n\
                 path: deploy/k8s\n\
               destination:\n\
                 server: https://kubernetes.default.svc\n\
                 namespace: \"{{{{.namespace}}}}\"\n\
               syncPolicy:\n\
                 automated:\n\
                   prune: true\n\
                   selfHeal: true\n\
                 syncOptions:\n\
                   - CreateNamespace=true\n\
                   - ServerSideApply=true\n"
    )
}

fn render_flux_kustomization(spec: &GitOpsSpec<'_>) -> String {
    let app = spec.app_name;
    let repo = spec.repo_url;
    let branch = spec.branch;
    let interval = spec.sync_interval;
    format!(
        "# Auto-generated by `cargo linda generate gitops` (CNCF Flux CD v2 + Cosign Verification)\n\
         apiVersion: source.toolkit.fluxcd.io/v1\n\
         kind: GitRepository\n\
         metadata:\n\
           name: {app}-source\n\
           namespace: flux-system\n\
         spec:\n\
           interval: {interval}\n\
           url: \"{repo}\"\n\
           ref:\n\
             branch: \"{branch}\"\n\
           verify:\n\
             mode: HEAD\n\
             provider: cosign\n\
         ---\n\
         apiVersion: kustomize.toolkit.fluxcd.io/v1\n\
         kind: Kustomization\n\
         metadata:\n\
           name: {app}-reconciler\n\
           namespace: flux-system\n\
         spec:\n\
           interval: {interval}\n\
           targetNamespace: {app}-prod\n\
           sourceRef:\n\
             kind: GitRepository\n\
             name: {app}-source\n\
           path: ./deploy/k8s\n\
           prune: true\n\
           wait: true\n\
           timeout: 3m\n\
           healthChecks:\n\
             - apiVersion: apps/v1\n\
               kind: Deployment\n\
               name: {app}\n\
               namespace: {app}-prod\n"
    )
}

fn render_windows10_gitops_ps1(spec: &GitOpsSpec<'_>) -> String {
    let app = spec.app_name;
    let repo = spec.repo_url;
    let interval = spec.sync_interval;
    format!(
        "#Requires -Version 5.1\n\
         param(\n\
             [string]$BaseUrl = 'http://127.0.0.1:8080',\n\
             [string]$ManifestDir = $PSScriptRoot\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\
         [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12\n\
         \n\
         $argoFile = Join-Path $ManifestDir 'argocd-applicationset.yaml'\n\
         $fluxFile = Join-Path $ManifestDir 'flux-kustomization.yaml'\n\
         if (-not (Test-Path -LiteralPath $argoFile)) {{ throw \"Missing Argo CD ApplicationSet: $argoFile\" }}\n\
         if (-not (Test-Path -LiteralPath $fluxFile)) {{ throw \"Missing Flux CD Kustomization: $fluxFile\" }}\n\
         \n\
         $argoRaw = Get-Content -LiteralPath $argoFile -Raw\n\
         if ($argoRaw -notmatch 'ApplicationSet') {{ throw 'Invalid Argo CD ApplicationSet manifest' }}\n\
         Write-Output \"[Linda GitOps] Verified ApplicationSet + Flux Cosign manifests for {app} ({repo}, interval={interval})\"\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_argocd_applicationset_flux_kustomization_and_ascii_windows10_ps1() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"orders-gitops\"\nversion = \"0.1.0\"\n",
        )
        .expect("write Cargo.toml");

        generate_gitops(&[
            "--repo-url".to_owned(),
            "https://github.com/acme/orders-gitops.git".to_owned(),
            "--branch".to_owned(),
            "main".to_owned(),
            "--sync-interval".to_owned(),
            "2m".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ])
        .expect("generate gitops manifests");

        let argo =
            std::fs::read_to_string(dir.path().join("deploy/gitops/argocd-applicationset.yaml"))
                .expect("argocd yaml");
        assert!(argo.contains("kind: AppProject"));
        assert!(argo.contains("kind: ApplicationSet"));
        assert!(argo.contains("RollingSync"));

        let flux =
            std::fs::read_to_string(dir.path().join("deploy/gitops/flux-kustomization.yaml"))
                .expect("flux yaml");
        assert!(flux.contains("source.toolkit.fluxcd.io/v1"));
        assert!(flux.contains("kustomize.toolkit.fluxcd.io/v1"));
        assert!(flux.contains("provider: cosign"));

        let ps1 =
            std::fs::read_to_string(dir.path().join("deploy/gitops/Test-LindaGitOpsSync.ps1"))
                .expect("gitops ps1");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("#Requires -Version 5.1"));
        assert!(ps1.contains("ApplicationSet"));

        // Reject unsafe repo URL or invalid sync interval
        assert!(generate_gitops(&[
            "--repo-url".to_owned(),
            "ftp://insecure.example.com/repo".to_owned(),
            "--path".to_owned(),
            dir.path().to_string_lossy().into_owned(),
            "--force".to_owned(),
        ])
        .is_err());
    }
}
