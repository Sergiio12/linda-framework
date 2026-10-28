# SPDX-License-Identifier: MIT OR Apache-2.0
# Launches the open-source Linda Model Context Protocol (MCP) server on Windows 10/11.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$ServerScript = Join-Path $PSScriptRoot 'linda_mcp_server.py'
$py = Get-Command python -ErrorAction SilentlyContinue
if ($null -eq $py) {
    $py = Get-Command python3 -ErrorAction Stop
}
& $py.Source $ServerScript @args
