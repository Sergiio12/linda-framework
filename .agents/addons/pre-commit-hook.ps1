# SPDX-License-Identifier: MIT OR Apache-2.0
# Pre-commit verification hook for Windows 10 PowerShell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $RepoRoot
try {
    & cargo fmt '--all' '--' '--check'
    & cargo fmt '--manifest-path' 'examples/petclinic-rust/Cargo.toml' '--' '--check'
    $py = if (Get-Command python3 -ErrorAction SilentlyContinue) { 'python3' } else { 'python' }
    & $py '.agents/plugins/clean_arch_guard.py' 'examples/petclinic-rust'
    & $py '.agents/plugins/sql_migration_auditor.py' 'examples/petclinic-rust/migrations'
    & $py '.agents/graph/indexer.py'
} finally {
    Pop-Location
}
