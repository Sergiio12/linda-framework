# SPDX-License-Identifier: MIT OR Apache-2.0
# Windows 10 PowerShell 5.1+ One-Click Launcher for Linda Framework Test Suites:
#   1. Laboratorio de Seguridad y Escalabilidad v2.0 -> http://127.0.0.1:8088
#   2. Linda Deep Workbench v26.0 (32 Pestanas)      -> http://127.0.0.1:4321

[CmdletBinding()]
param(
    [ValidateSet("both", "security", "workbench", "e2e")]
    [string]$Mode = "both",
    [int]$SecurityPort = 8088,
    [int]$WorkbenchPort = 4321,
    [switch]$NoBrowser
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

if (-not (Get-Command rustc -ErrorAction SilentlyContinue)) {
    Write-Error "No se encontro 'rustc' en el PATH. Instala Rust en Windows 10 desde https://rustup.rs"
}

$PythonCmd = "python"
if (-not (Get-Command $PythonCmd -ErrorAction SilentlyContinue)) {
    $PythonCmd = "python3"
}
if (-not (Get-Command $PythonCmd -ErrorAction SilentlyContinue)) {
    Write-Error "No se encontro Python 3 en el PATH."
}

Push-Location $RepoRoot
try {
    if ($Mode -eq "e2e") {
        Write-Host "[Linda] Ejecutando suites E2E completas de Seguridad/Escalabilidad y Workbench..." -ForegroundColor Cyan
        & $PythonCmd "tools/security-scale-portal/test_security_and_scalability_e2e.py"
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        & $PythonCmd "tools/workbench/test_workbench_e2e.py"
        exit $LASTEXITCODE
    }

    if ($Mode -eq "security") {
        if (-not $NoBrowser) {
            Start-Process "http://127.0.0.1:$SecurityPort"
        }
        Write-Host "[Linda] Arrancando Laboratorio de Seguridad y Escalabilidad v2.0 en http://127.0.0.1:$SecurityPort ..." -ForegroundColor Green
        & $PythonCmd "tools/security-scale-portal/run_portal.py" --host 0.0.0.0 --port $SecurityPort
        exit $LASTEXITCODE
    }

    if ($Mode -eq "workbench") {
        if (-not $NoBrowser) {
            Start-Process "http://127.0.0.1:$WorkbenchPort"
        }
        Write-Host "[Linda] Arrancando Linda Deep Workbench v26.0 en http://127.0.0.1:$WorkbenchPort ..." -ForegroundColor Green
        & $PythonCmd "tools/workbench/server.py" --host 0.0.0.0 --port $WorkbenchPort
        exit $LASTEXITCODE
    }

    Write-Host "[Linda] Compilando binarios Rust nativos (-C opt-level=2) para Windows 10..." -ForegroundColor Cyan
    $SecProc = Start-Process -FilePath $PythonCmd -ArgumentList "tools/security-scale-portal/run_portal.py --host 0.0.0.0 --port $SecurityPort" -WorkingDirectory $RepoRoot -PassThru
    $WbProc  = Start-Process -FilePath $PythonCmd -ArgumentList "tools/workbench/server.py --host 0.0.0.0 --port $WorkbenchPort" -WorkingDirectory $RepoRoot -PassThru

    Start-Sleep -Seconds 3
    if (-not $NoBrowser) {
        Start-Process "http://127.0.0.1:$SecurityPort"
        Start-Process "http://127.0.0.1:$WorkbenchPort"
    }

    Write-Host ""
    Write-Host "==================================================================" -ForegroundColor Green
    Write-Host " Linda Framework Test Suites activas en Windows 10:" -ForegroundColor Green
    Write-Host "  1) Seguridad & Escalabilidad v2.0 : http://127.0.0.1:$SecurityPort (PID $($SecProc.Id))"
    Write-Host "  2) Linda Deep Workbench v26.0     : http://127.0.0.1:$WorkbenchPort (PID $($WbProc.Id))"
    Write-Host " Pulsa ENTER cuando quieras detener ambos servidores..." -ForegroundColor Yellow
    Write-Host "==================================================================" -ForegroundColor Green
    [void][System.Console]::ReadLine()

    if (-not $SecProc.HasExited) { Stop-Process -Id $SecProc.Id -Force }
    if (-not $WbProc.HasExited)  { Stop-Process -Id $WbProc.Id -Force }
}
finally {
    Pop-Location
}
