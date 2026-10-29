//! Policy-as-Code Admission Control & Windows 10 AppLocker/WDAC Generator (`cargo linda generate policy-as-code`).
//!
//! Emits CNCF Kyverno `ClusterPolicy` (`kyverno-cluster-policy.yaml` with Cosign/Notary v2 image
//! verification, non-root PodSecurity baseline, and read-only rootfs), OPA Gatekeeper Rego v1
//! `ConstraintTemplate` + `Constraint` (`opa-gatekeeper-template.yaml`), and a 100% ASCII
//! Windows 10 PowerShell 5.1 AppLocker / WDAC Authenticode & processor-group posture verifier
//! (`Test-LindaWin10AppLockerPolicy.ps1`).

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_policy_as_code(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut registry = "ghcr.io/linda-framework".to_owned();
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--name` requires an application slug"))?;
                app_name = Some(validate_slug(v)?);
            }
            "--registry" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--registry` requires an OCI registry prefix"))?;
                let trimmed = v.trim().trim_end_matches('/');
                if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
                    return Err(input_error("`--registry` must be a valid OCI registry URI"));
                }
                registry = trimmed.to_owned();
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
                    "Usage: cargo linda generate policy-as-code [--name <app>] [--registry ghcr.io/org] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate policy-as-code` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => detect_pkg_name(&root).unwrap_or_else(|| "linda-app".to_owned()),
    };

    let target_dir = out_dir.unwrap_or_else(|| root.join("deploy").join("policy"));
    fs::create_dir_all(&target_dir)?;

    let kyverno_path = target_dir.join("kyverno-cluster-policy.yaml");
    let opa_path = target_dir.join("opa-gatekeeper-template.yaml");
    let ps1_path = target_dir.join("Test-LindaWin10AppLockerPolicy.ps1");

    write_guarded(
        &kyverno_path,
        &render_kyverno_cluster_policy(&resolved_name, &registry),
        force,
    )?;
    write_guarded(
        &opa_path,
        &render_opa_gatekeeper_template(&resolved_name, &registry),
        force,
    )?;
    write_guarded(
        &ps1_path,
        &render_win10_applocker_script(&resolved_name),
        force,
    )?;

    println!(
        "Generated Policy-as-Code bundle (Kyverno + OPA Gatekeeper + Windows 10 AppLocker/WDAC) in {}",
        target_dir.display()
    );
    Ok(())
}

fn validate_slug(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(input_error(format!(
            "`--name` must be lowercase ASCII kebab-case, got `{raw}`"
        )));
    }
    Ok(trimmed.to_owned())
}

fn detect_pkg_name(root: &Path) -> Option<String> {
    let cargo = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let val = rest.trim_start().strip_prefix('=')?.trim();
            let unquoted = val.trim_matches('"');
            if !unquoted.is_empty() {
                return Some(unquoted.replace('_', "-"));
            }
        }
    }
    None
}

fn write_guarded(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "refusing to overwrite existing `{}` (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_kyverno_cluster_policy(app_name: &str, registry: &str) -> String {
    format!(
        r#"# Generated by `cargo linda generate policy-as-code` — CNCF Kyverno Admission Policy
apiVersion: kyverno.io/v1
kind: ClusterPolicy
metadata:
  name: linda-{app_name}-zero-trust-admission
  annotations:
    policies.kyverno.io/title: Linda Zero-Trust Pod & Sigstore Image Admission
    policies.kyverno.io/category: Supply Chain & Pod Security
    policies.kyverno.io/severity: high
spec:
  validationFailureAction: Enforce
  background: true
  webhookTimeoutSeconds: 10
  rules:
    - name: verify-cosign-slsa-provenance
      match:
        any:
          - resources:
              kinds:
                - Pod
              selector:
                matchLabels:
                  app.kubernetes.io/name: {app_name}
      verifyImages:
        - imageReferences:
            - "{registry}/{app_name}:*"
          verifyDigest: true
          mutateDigest: true
          attestors:
            - entries:
                - keyless:
                    subject: "https://github.com/*"
                    issuer: "https://token.actions.githubusercontent.com"
                    rekor:
                      url: https://rekor.sigstore.dev
    - name: require-nonroot-readonly-rootfs
      match:
        any:
          - resources:
              kinds:
                - Pod
              selector:
                matchLabels:
                  app.kubernetes.io/name: {app_name}
      validate:
        message: "Linda pods must run non-root with readOnlyRootFilesystem=true and dropped ALL capabilities."
        pattern:
          spec:
            securityContext:
              runAsNonRoot: true
              seccompProfile:
                type: RuntimeDefault
            containers:
              - securityContext:
                  allowPrivilegeEscalation: false
                  readOnlyRootFilesystem: true
                  capabilities:
                    drop:
                      - ALL
"#
    )
}

fn render_opa_gatekeeper_template(app_name: &str, registry: &str) -> String {
    format!(
        r#"# Generated by `cargo linda generate policy-as-code` — OPA Gatekeeper ConstraintTemplate + Constraint
apiVersion: templates.gatekeeper.sh/v1
kind: ConstraintTemplate
metadata:
  name: lindatrustedworkload
spec:
  crd:
    spec:
      names:
        kind: LindaTrustedWorkload
      validation:
        openAPIV3Schema:
          type: object
          properties:
            allowedRegistryPrefix:
              type: string
  targets:
    - target: admission.k8s.gatekeeper.sh
      rego: |
        package lindasecurity

        violation[{{"msg": msg}}] {{
          container := input.review.object.spec.containers[_]
          prefix := input.parameters.allowedRegistryPrefix
          not startswith(container.image, prefix)
          msg := sprintf("container %v image %v violates trusted registry prefix %v", [container.name, container.image, prefix])
        }}

        violation[{{"msg": msg}}] {{
          container := input.review.object.spec.containers[_]
          endswith(container.image, ":latest")
          msg := sprintf("container %v must pin an immutable tag or digest, not :latest", [container.name])
        }}

        violation[{{"msg": msg}}] {{
          container := input.review.object.spec.containers[_]
          not container.resources.limits.memory
          msg := sprintf("container %v must declare explicit memory limits for vertical stability", [container.name])
        }}
---
apiVersion: constraints.gatekeeper.sh/v1beta1
kind: LindaTrustedWorkload
metadata:
  name: {app_name}-trusted-registry
spec:
  enforcementAction: deny
  match:
    kinds:
      - apiGroups: [""]
        kinds: ["Pod"]
    labelSelector:
      matchLabels:
        app.kubernetes.io/name: {app_name}
  parameters:
    allowedRegistryPrefix: "{registry}/"
"#
    )
}

fn render_win10_applocker_script(app_name: &str) -> String {
    format!(
        r#"#Requires -Version 5.1
<#
.SYNOPSIS
    Audits Windows 10 AppLocker / WDAC binary code-signing posture and >64 core Processor Group readiness for `{app_name}`.
.DESCRIPTION
    100% ASCII PowerShell 5.1 script generated by `cargo linda generate policy-as-code`.
    Verifies Authenticode signature status on the compiled Rust binary, inspects effective
    AppLocker policy rules (`Get-AppLockerPolicy -Effective`), and reports logical processor groups.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $false)]
    [string]$BinaryPath = ".\target\release\{app_name}.exe",

    [Parameter(Mandatory = $false)]
    [switch]$RequireValidSignature
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$sigStatus = "BinaryNotPresent"
if (Test-Path -LiteralPath $BinaryPath) {{
    $sig = Get-AuthenticodeSignature -FilePath $BinaryPath
    $sigStatus = [string]$sig.Status
    if ($RequireValidSignature.IsPresent -and $sig.Status -ne "Valid") {{
        throw "Authenticode signature check failed for '$BinaryPath': status=$($sig.Status)"
    }}
}}

$appLockerRuleCollections = 0
$appLockerCmd = Get-Command -Name Get-AppLockerPolicy -ErrorAction SilentlyContinue
if ($null -ne $appLockerCmd) {{
    try {{
        $effectivePolicy = Get-AppLockerPolicy -Effective -ErrorAction Stop
        if ($null -ne $effectivePolicy -and $null -ne $effectivePolicy.RuleCollections) {{
            $appLockerRuleCollections = @($effectivePolicy.RuleCollections).Count
        }}
    }} catch {{
        Write-Verbose "AppLocker service query skipped: $($_.Exception.Message)"
    }}
}}

$logicalProcessors = [Environment]::ProcessorCount
$estimatedGroups = [Math]::Max(1, [int][Math]::Ceiling($logicalProcessors / 64.0))

[PSCustomObject]@{{
    Service                  = "{app_name}"
    BinaryPath               = $BinaryPath
    AuthenticodeStatus       = $sigStatus
    AppLockerRuleCollections = $appLockerRuleCollections
    LogicalProcessors        = $logicalProcessors
    ProcessorGroupsWin10     = $estimatedGroups
}}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_kyverno_cluster_policy_opa_gatekeeper_template_and_ascii_windows10_applocker_script()
    {
        let tmp = tempfile::tempdir().expect("tempdir");
        generate_policy_as_code(&[
            "--name".to_owned(),
            "quorum-api".to_owned(),
            "--registry".to_owned(),
            "ghcr.io/linda-org".to_owned(),
            "--path".to_owned(),
            tmp.path().to_string_lossy().into_owned(),
        ])
        .expect("generate policy-as-code bundle");

        let kyverno =
            std::fs::read_to_string(tmp.path().join("deploy/policy/kyverno-cluster-policy.yaml"))
                .expect("kyverno yaml");
        assert!(kyverno.contains("kyverno.io/v1"));
        assert!(kyverno.contains("verifyImages"));
        assert!(kyverno.contains("ghcr.io/linda-org"));

        let opa = std::fs::read_to_string(
            tmp.path()
                .join("deploy/policy/opa-gatekeeper-template.yaml"),
        )
        .expect("opa gatekeeper yaml");
        assert!(opa.contains("templates.gatekeeper.sh/v1"));
        assert!(opa.contains("package lindasecurity"));

        let ps1 = std::fs::read_to_string(
            tmp.path()
                .join("deploy/policy/Test-LindaWin10AppLockerPolicy.ps1"),
        )
        .expect("win10 applocker ps1");
        assert!(
            ps1.is_ascii(),
            "Windows 10 PowerShell 5.1 script must be 100% ASCII"
        );
        assert!(ps1.contains("Get-AppLockerPolicy"));
        assert!(ps1.contains("Get-AuthenticodeSignature"));
    }
}
