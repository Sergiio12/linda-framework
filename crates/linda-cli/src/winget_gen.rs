//! Windows 10 / 11 WinGet v1.6 Package Manifests & PowerShell Release Packager
//! (`cargo linda generate winget`).
//!
//! Generates ready-to-publish **Microsoft Windows Package Manager (`winget.exe`) v1.6.0**
//! multi-file YAML manifests targeting **Windows 10 (build 19041+)** alongside a 100% ASCII
//! PowerShell 5.1 release script (`packaging/windows10/Build-LindaInstaller.ps1`) that compiles
//! `x86_64-pc-windows-msvc`, packages `.zip`, computes `SHA-256`, and stamps `InstallerSha256`.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

pub(super) fn generate_winget(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut publisher = "LindaEnterprise".to_owned();
    let mut out_dir: Option<PathBuf> = None;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--publisher" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--publisher`"))?;
                publisher = sanitize_pascal(raw)?;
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
                    "Usage: cargo linda generate winget [--publisher <PascalName>] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate winget` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let cargo_raw = fs::read_to_string(root.join("Cargo.toml"))
        .map_err(|_| input_error(format!("missing `Cargo.toml` in `{}`", root.display())))?;
    let (pkg_slug, pkg_version, pkg_license) = parse_package_meta(&cargo_raw);
    let pkg_pascal = slug_to_pascal(&pkg_slug);
    let pkg_id = format!("{publisher}.{pkg_pascal}");

    let base_out = out_dir.unwrap_or_else(|| root.join("packaging"));
    let winget_dir = base_out.join("winget");
    let win10_dir = base_out.join("windows10");
    fs::create_dir_all(&winget_dir)?;
    fs::create_dir_all(&win10_dir)?;

    let targets = [
        (
            winget_dir.join(format!("{pkg_id}.yaml")),
            render_version_manifest(&pkg_id, &pkg_version),
        ),
        (
            winget_dir.join(format!("{pkg_id}.installer.yaml")),
            render_installer_manifest(&pkg_id, &pkg_slug, &pkg_version),
        ),
        (
            winget_dir.join(format!("{pkg_id}.locale.es-ES.yaml")),
            render_locale_manifest(&pkg_id, &publisher, &pkg_pascal, &pkg_version, &pkg_license),
        ),
        (
            win10_dir.join("Build-LindaInstaller.ps1"),
            render_win10_packager_ps1(&pkg_id, &pkg_slug, &pkg_version),
        ),
    ];

    for (path, _) in &targets {
        if path.exists() && !force {
            return Err(input_error(format!(
                "`{}` already exists (pass `--force` to overwrite)",
                path.display()
            )));
        }
    }

    for (path, content) in &targets {
        fs::write(path, content)?;
    }

    println!(
        "Generated 4 Windows 10 WinGet + PowerShell installer file(s) for `{pkg_id}` in {}",
        base_out.display()
    );
    Ok(())
}

fn sanitize_pascal(raw: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(input_error(format!(
            "invalid WinGet `--publisher` `{trimmed}` (expected 1..=64 ASCII alphanumeric chars)"
        )));
    }
    Ok(trimmed.to_owned())
}

fn slug_to_pascal(slug: &str) -> String {
    let mut out = String::new();
    for part in slug.split(['-', '_']) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            for c in chars {
                out.push(c.to_ascii_lowercase());
            }
        }
    }
    if out.is_empty() {
        "LindaService".to_owned()
    } else {
        out
    }
}

fn parse_package_meta(cargo_raw: &str) -> (String, String, String) {
    let mut in_pkg = false;
    let mut name = "linda-app".to_owned();
    let mut version = "0.1.0".to_owned();
    let mut license = "MIT OR Apache-2.0".to_owned();

    for line in cargo_raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_pkg = trimmed[1..trimmed.len() - 1].trim() == "package";
            continue;
        }
        if !in_pkg {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let val = v.trim().trim_matches('"').trim_matches('\'');
            match k.trim() {
                "name" if !val.is_empty() => name = val.to_owned(),
                "version" if !val.starts_with('{') && !val.is_empty() => version = val.to_owned(),
                "license" if !val.starts_with('{') && !val.is_empty() => license = val.to_owned(),
                _ => {}
            }
        }
    }
    (name, version, license)
}

fn render_version_manifest(pkg_id: &str, version: &str) -> String {
    format!(
        "# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.1.6.0.schema.json\n\
         PackageIdentifier: {pkg_id}\n\
         PackageVersion: \"{version}\"\n\
         DefaultLocale: es-ES\n\
         ManifestType: version\n\
         ManifestVersion: 1.6.0\n"
    )
}

fn render_installer_manifest(pkg_id: &str, pkg_slug: &str, version: &str) -> String {
    format!(
        "# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.1.6.0.schema.json\n\
         PackageIdentifier: {pkg_id}\n\
         PackageVersion: \"{version}\"\n\
         MinimumOSVersion: 10.0.19041.0\n\
         InstallerType: zip\n\
         NestedInstallerType: portable\n\
         NestedInstallerFiles:\n\
         \x20 - RelativeFilePath: {pkg_slug}.exe\n\
         \x20   PortableCommandAlias: {pkg_slug}\n\
         Installers:\n\
         \x20 - Architecture: x64\n\
         \x20   InstallerUrl: https://releases.example.invalid/{pkg_slug}/v{version}/{pkg_slug}-v{version}-x86_64-pc-windows-msvc.zip\n\
         \x20   InstallerSha256: 0000000000000000000000000000000000000000000000000000000000000000\n\
         ManifestType: installer\n\
         ManifestVersion: 1.6.0\n"
    )
}

fn render_locale_manifest(
    pkg_id: &str,
    publisher: &str,
    pkg_pascal: &str,
    version: &str,
    license: &str,
) -> String {
    format!(
        "# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.1.6.0.schema.json\n\
         PackageIdentifier: {pkg_id}\n\
         PackageVersion: \"{version}\"\n\
         PackageLocale: es-ES\n\
         Publisher: {publisher}\n\
         PackageName: {pkg_pascal}\n\
         License: \"{license}\"\n\
         ShortDescription: Servicio empresarial Rust compilado sobre Linda Framework para Windows 10.\n\
         Tags:\n\
         \x20 - rust\n\
         \x20 - linda\n\
         \x20 - windows10\n\
         \x20 - microservice\n\
         ManifestType: defaultLocale\n\
         ManifestVersion: 1.6.0\n"
    )
}

fn render_win10_packager_ps1(pkg_id: &str, pkg_slug: &str, version: &str) -> String {
    format!(
        "param(\n\
         \x20   [string]$Target = 'x86_64-pc-windows-msvc',\n\
         \x20   [switch]$SkipBuild\n\
         )\n\
         # Auto-generated by `cargo linda generate winget` (Windows 10 PowerShell 5.1 ASCII-safe)\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         if (-not $SkipBuild) {{\n\
         \x20   & cargo.exe build --release --locked --target $Target\n\
         \x20   if ($LASTEXITCODE -ne 0) {{ throw \"cargo build failed with exit code $LASTEXITCODE\" }}\n\
         }}\n\n\
         $exePath = Join-Path \"target\\$Target\\release\" '{pkg_slug}.exe'\n\
         if (-not (Test-Path -LiteralPath $exePath)) {{\n\
         \x20   throw \"Missing release binary at $exePath\"\n\
         }}\n\n\
         $distDir = 'dist\\windows10'\n\
         if (-not (Test-Path -LiteralPath $distDir)) {{ New-Item -ItemType Directory -Path $distDir -Force | Out-Null }}\n\
         $zipName = '{pkg_slug}-v{version}-' + $Target + '.zip'\n\
         $zipPath = Join-Path $distDir $zipName\n\
         if (Test-Path -LiteralPath $zipPath) {{ Remove-Item -LiteralPath $zipPath -Force }}\n\
         Compress-Archive -Path $exePath -DestinationPath $zipPath -CompressionLevel Optimal\n\n\
         $sha256 = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToUpperInvariant()\n\
         Set-Content -LiteralPath ($zipPath + '.sha256') -Value \"$sha256  $zipName\" -Encoding Ascii\n\n\
         $manifestPath = Join-Path 'packaging\\winget' '{pkg_id}.installer.yaml'\n\
         if (Test-Path -LiteralPath $manifestPath) {{\n\
         \x20   $raw = Get-Content -LiteralPath $manifestPath -Raw\n\
         \x20   $updated = $raw -replace 'InstallerSha256:\\s*[0-9A-Fa-f]{{64}}', (\"InstallerSha256: \" + $sha256)\n\
         \x20   Set-Content -LiteralPath $manifestPath -Value $updated -Encoding UTF8\n\
         }}\n\
         Write-Output \"Packaged $zipPath (SHA256=$sha256)\"\n"
    )
}
