# SPDX-License-Identifier: MIT OR Apache-2.0
# Linda Framework — Windows 10 Development & Agent Environment Setup Addon
# Verifies Rust >= 1.88 stable, Visual Studio MSVC Build Tools, NTFS LongPathsEnabled,
# DBeaver installation, refreshes the local SQLite knowledge graph, and runs the MCP self-test.

[CmdletBinding()]
param(
    [switch]$RefreshGraph
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Write-Host "=== Linda Framework — Windows 10 & AI Agent Diagnostics ==="
Write-Host "Workspace: $RepoRoot"

# 1. Check Rust toolchain
$rustcCmd = Get-Command rustc -ErrorAction SilentlyContinue
if ($null -eq $rustcCmd) {
    Write-Warning "rustc not found on PATH. Install Rust stable >= 1.88 via https://rustup.rs"
} else {
    $ver = & rustc --version
    Write-Host "[OK] Rust toolchain: $ver"
}

# 2. Check Windows 10 NTFS LongPathsEnabled registry flag
if ($env:OS -eq 'Windows_NT') {
    $fsReg = Get-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem' -Name 'LongPathsEnabled' -ErrorAction SilentlyContinue
    if ($null -ne $fsReg -and $fsReg.LongPathsEnabled -eq 1) {
        Write-Host "[OK] Windows 10 NTFS LongPathsEnabled = 1"
    } else {
        Write-Warning "NTFS LongPathsEnabled is not enabled. Run in elevated PowerShell: Set-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem' -Name 'LongPathsEnabled' -Value 1"
    }

    $clCmd = Get-Command cl.exe -ErrorAction SilentlyContinue
    if ($null -ne $clCmd) {
        Write-Host "[OK] MSVC C/C++ compiler detected: $($clCmd.Source)"
    } else {
        Write-Host "[INFO] cl.exe not in current shell PATH; run tools\check-windows-toolchain.ps1 to inspect Visual Studio Build Tools."
    }

    $dbeaverPaths = @(
        "$env:LOCALAPPDATA\DBeaver\dbeaver.exe",
        "$env:ProgramFiles\DBeaver\dbeaver.exe"
    )
    $foundDbeaver = $dbeaverPaths | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($null -ne $foundDbeaver) {
        Write-Host "[OK] DBeaver Community/Enterprise detected: $foundDbeaver"
    } else {
        Write-Host "[INFO] DBeaver not detected in default folders (optional; `.dbeaver/data-sources.json` is still pre-generated)."
    }
}

# 3. Check Python 3 and run MCP + Knowledge Graph self-test
$pyCmd = Get-Command python3 -ErrorAction SilentlyContinue
if ($null -eq $pyCmd) {
    $pyCmd = Get-Command python -ErrorAction SilentlyContinue
}
if ($null -ne $pyCmd) {
    if ($RefreshGraph) {
        & $pyCmd.Source "$RepoRoot\.agents\graph\indexer.py"
    }
    & $pyCmd.Source "$RepoRoot\.agents\mcp\linda_mcp_server.py" --self-test
} else {
    Write-Warning "Python 3.11+ not found on PATH; install Python 3 to run linda-context-mcp locally."
}
