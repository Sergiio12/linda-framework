<#
.SYNOPSIS
Packages `cargo-linda.exe` into a distributable archive on Windows.

.DESCRIPTION
Builds the CLI in release, stages the binary with the licence and the README,
writes `linda-<version>-<target>.zip` and its `.sha256`, and then **verifies the
result**: it extracts the archive, runs the binary inside it and compares the
version it reports with the one in the manifest. An archive that does not start
never reaches a release.

This is the Windows counterpart of `tools/package-release.sh`, for building the
artifact on the machine that runs it, with no Git Bash involved.

.PARAMETER Target
Rust target triple. Defaults to the host triple reported by `rustc -vV`.

.PARAMETER Out
Output directory. Defaults to `dist` in the repository root.

.PARAMETER Tag
Release tag (`v0.1.0`). When given, it has to match the workspace version, so an
artifact is never labelled with a version it did not build.

.PARAMETER SkipBuild
Package a binary that is already built instead of running `cargo build`.

.EXAMPLE
./tools/package-release.ps1

.EXAMPLE
./tools/package-release.ps1 -Tag v0.1.0 -Out C:\releases
#>
[CmdletBinding()]
param(
    [string] $Target = '',
    [string] $Out = '',
    [string] $Tag = '',
    [switch] $SkipBuild
)

$ErrorActionPreference = 'Stop'

function Fail {
    param([string] $Message)
    # Non-terminating on purpose: the caller may run with
    # $ErrorActionPreference = "Stop", and that must not stop this script
    # before it can report its own exit code.
    Write-Error -Message "package-release.ps1: $Message" -ErrorAction Continue
    exit 1
}

$root = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $root 'Cargo.toml'
if (-not $Out) {
    $Out = Join-Path $root 'dist'
}

$metadata = & cargo metadata --no-deps --format-version 1 --manifest-path $manifest
if ($LASTEXITCODE -ne 0) {
    Fail 'cargo metadata failed: cannot read the workspace version'
}
$package = ($metadata | ConvertFrom-Json).packages | Where-Object { $_.name -eq 'cargo-linda' } | Select-Object -First 1
if (-not $package) {
    Fail 'cargo-linda is not a member of this workspace'
}
$version = $package.version

if ($Tag -and ($Tag -ne "v$version")) {
    Fail "tag $Tag does not match the workspace version $version; bump Cargo.toml or tag v$version"
}

if (-not $Target) {
    $hostLine = & rustc -vV | Select-String -Pattern '^host: '
    if (-not $hostLine) {
        Fail 'could not read the host triple from `rustc -vV`'
    }
    $Target = $hostLine.ToString().Substring('host: '.Length).Trim()
}

$targetDir = $env:CARGO_TARGET_DIR
if (-not $targetDir) {
    $targetDir = Join-Path $root 'target'
}

if (-not $SkipBuild) {
    Write-Host "Building cargo-linda $version for $Target..."
    & cargo build --release -p cargo-linda --target $Target --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) {
        Fail 'cargo build failed'
    }
}

$binary = Join-Path $targetDir "$Target\release\cargo-linda.exe"
if (-not (Test-Path -LiteralPath $binary)) {
    # `--skip-build` after a plain `cargo build` leaves the binary in the
    # target-less directory.
    $fallback = Join-Path $targetDir 'release\cargo-linda.exe'
    if (Test-Path -LiteralPath $fallback) {
        $binary = $fallback
    } else {
        Fail "no such binary: $binary (build with --target $Target first)"
    }
}

$name = "linda-$version-$Target"
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('linda-package-' + [Guid]::NewGuid().ToString('N'))
$stage = Join-Path $temporary $name
New-Item -ItemType Directory -Path $stage -Force | Out-Null
New-Item -ItemType Directory -Path $Out -Force | Out-Null

try {
    Copy-Item -LiteralPath $binary -Destination (Join-Path $stage 'cargo-linda.exe')
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE-MIT') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $stage

    $archive = Join-Path $Out "${name}.zip"
    if (Test-Path -LiteralPath $archive) {
        Remove-Item -LiteralPath $archive -Force
    }
    Compress-Archive -LiteralPath $stage -DestinationPath $archive -CompressionLevel Optimal
    if (-not (Test-Path -LiteralPath $archive)) {
        Fail "Compress-Archive produced no archive at $archive"
    }

    $digest = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    # Same layout as `sha256sum -c`, so one line reads both formats.
    [IO.File]::WriteAllText("${archive}.sha256", "$digest  ${name}.zip`n")

    # Verification: the archive is opened and the binary inside it runs.
    $verify = Join-Path $temporary 'verify'
    Expand-Archive -LiteralPath $archive -DestinationPath $verify -Force
    $extracted = Get-ChildItem -LiteralPath $verify -Recurse -Filter 'cargo-linda.exe' -File | Select-Object -First 1
    if (-not $extracted) {
        Fail "${name}.zip does not contain cargo-linda.exe"
    }
    $reported = & $extracted.FullName --version
    if ($LASTEXITCODE -ne 0) {
        Fail "the packaged binary does not run: $($extracted.FullName)"
    }
    if ($reported -ne "cargo-linda $version") {
        Fail "the packaged binary reports '$reported', expected 'cargo-linda $version'"
    }

    # 1 MiB, spelled out because the tree-sitter grammar does not read the
    # `1MB` multiplier suffix the PowerShell parser accepts.
    $size = [Math]::Round((Get-Item -LiteralPath $archive).Length / 1048576, 2)
    Write-Host "Archive:  $archive ($size MiB)"
    Write-Host "Checksum: $($digest.Substring(0, 16))...  ${name}.zip.sha256"
    Write-Host "Verified: ${name}.zip runs and reports '$reported'"
} finally {
    if (Test-Path -LiteralPath $temporary) {
        Remove-Item -LiteralPath $temporary -Recurse -Force -ErrorAction SilentlyContinue
    }
}
