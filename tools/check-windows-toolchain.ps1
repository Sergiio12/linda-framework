#Requires -Version 5.1
<#
.SYNOPSIS
    Checks that the Windows MSVC toolchain can link Rust binaries.

.DESCRIPTION
    Rust's `*-pc-windows-msvc` targets link with `link.exe`, and `link.exe` reads
    the libraries it needs from the directories in the `LIB` environment
    variable. When a Visual Studio component is missing - or an old MSVC toolset
    or Windows SDK was uninstalled while its paths stayed behind in `LIB` -
    linking fails with

        LINK : fatal error LNK1104: no se puede abrir el archivo 'msvcrt.lib'

    while compiling the build script of some crate, so `cargo build` stops
    naming a library that has nothing to do with the code being built.

    This script answers the three questions that matter: which `link.exe` is in
    front, which architecture it will link for, and which of the libraries it
    must find are *not* reachable through `LIB`. For every library that is out
    of reach it searches the usual Visual Studio and Windows SDK roots, and
    prints the `LIB` line that makes the build work when the file is installed
    on the machine but outside the search path.

.PARAMETER Architecture
    Architecture to check: x64 (default), x86, or arm64. Windows on ARM links
    arm64 native and x64 emulated, so an x64 check is still useful there.

.PARAMETER NoSearch
    Skips the (slower) search for libraries that are out of reach, so the script
    only reports what the current `LIB` resolves.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File tools/check-windows-toolchain.ps1

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File tools/check-windows-toolchain.ps1 -Architecture arm64
#>
[CmdletBinding()]
param(
    [ValidateSet('x64', 'x86', 'arm64')]
    [string]$Architecture = 'x64',

    [switch]$NoSearch
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($env:OS -ne 'Windows_NT') {
    Write-Host 'This check only applies to Windows; nothing to do here.'
    exit 0
}

$script:Failures = 0

function Write-Pass([string]$Message) {
    Write-Host ('  ok    {0}' -f $Message)
}

function Write-Failure([string]$Message) {
    $script:Failures = $script:Failures + 1
    Write-Host ('  FAIL  {0}' -f $Message)
}

function Write-Hint([string]$Message) {
    Write-Host ('        {0}' -f $Message)
}

function Get-Directories([string]$List) {
    $directories = @()
    if ([string]::IsNullOrWhiteSpace($List)) {
        return $directories
    }
    foreach ($candidate in ($List -split ';')) {
        $candidate = $candidate.Trim()
        if ($candidate.Length -gt 0) {
            $directories += $candidate.TrimEnd('\')
        }
    }
    return $directories
}

function Find-InstalledLibrary([string]$Name) {
    if ($NoSearch) {
        return @()
    }
    $roots = @()
    if ($env:ProgramFiles) {
        $roots += (Join-Path $env:ProgramFiles 'Microsoft Visual Studio')
    }
    $programFilesX86 = [System.Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    if ($programFilesX86) {
        $roots += (Join-Path $programFilesX86 'Microsoft Visual Studio')
        $roots += (Join-Path $programFilesX86 'Windows Kits\10\Lib')
    }
    $pattern = '\\' + [regex]::Escape($Architecture) + '\\'
    $hits = @()
    foreach ($root in $roots) {
        if (-not (Test-Path -LiteralPath $root)) {
            continue
        }
        try {
            foreach ($file in [System.IO.Directory]::EnumerateFiles(
                    $root, $Name, [System.IO.SearchOption]::AllDirectories)) {
                if ($file -match $pattern) {
                    $hits += $file
                    if ($hits.Count -ge 8) {
                        return $hits
                    }
                }
            }
        } catch {
            # A directory the user cannot read stops that root, not the check.
        }
    }
    return $hits
}

Write-Host 'MSVC toolchain check'
Write-Host ('  architecture: {0}' -f $Architecture)
Write-Host ''

# 1. The linker that will be used.
$link = Get-Command link.exe -ErrorAction SilentlyContinue
if ($null -eq $link) {
    Write-Failure 'link.exe is not on PATH'
    Write-Hint 'Open a "Developer Command Prompt" (or run vcvarsall.bat / VsDevCmd.bat)'
    Write-Hint 'before cargo, or install the C++ tools from https://rustup.rs guidance.'
    Write-Host ''
    Write-Host 'Result: the toolchain cannot link Rust binaries as configured.'
    exit 1
}
$linkPath = $link.Source
Write-Pass ('link.exe       {0}' -f $linkPath)

$versionDirectory = Split-Path (Split-Path (Split-Path (Split-Path -Parent $linkPath)))
$toolsetLib = Join-Path $versionDirectory ('lib\' + $Architecture)

# 2. The libraries rustc asks for, and where they come from.
$required = @(
    @{ Name = 'msvcrt.lib';    Source = 'MSVC toolset';      Folder = $toolsetLib }
    @{ Name = 'vcruntime.lib'; Source = 'MSVC toolset';      Folder = $toolsetLib }
    @{ Name = 'oldnames.lib';  Source = 'MSVC toolset';      Folder = $toolsetLib }
    @{ Name = 'libucrt.lib';   Source = 'Windows SDK (ucrt)'; Folder = 'Windows Kits\10\Lib\<version>\ucrt\' + $Architecture }
    @{ Name = 'kernel32.lib';  Source = 'Windows SDK (um)';   Folder = 'Windows Kits\10\Lib\<version>\um\' + $Architecture }
    @{ Name = 'userenv.lib';   Source = 'Windows SDK (um)';   Folder = 'Windows Kits\10\Lib\<version>\um\' + $Architecture }
    @{ Name = 'ws2_32.lib';    Source = 'Windows SDK (um)';   Folder = 'Windows Kits\10\Lib\<version>\um\' + $Architecture }
    @{ Name = 'ntdll.lib';     Source = 'Windows SDK (um)';   Folder = 'Windows Kits\10\Lib\<version>\um\' + $Architecture }
    @{ Name = 'dbghelp.lib';   Source = 'Windows SDK (um)';   Folder = 'Windows Kits\10\Lib\<version>\um\' + $Architecture }
)

Write-Host ''
Write-Host 'Libraries the linker needs, as resolved through LIB:'
$libDirectories = Get-Directories $env:LIB
if ($libDirectories.Count -eq 0) {
    Write-Failure 'LIB is empty'
    Write-Hint 'LIB is set by the Developer Command Prompt; without it nothing links.'
    Write-Host ''
    Write-Host 'Result: the toolchain cannot link Rust binaries as configured.'
    exit 1
}

$missing = @()
foreach ($library in $required) {
    $found = @()
    foreach ($directory in $libDirectories) {
        if (Test-Path -LiteralPath (Join-Path $directory $library.Name) -PathType Leaf) {
            $found += $directory
        }
    }
    if ($found.Count -gt 0) {
        Write-Pass ('{0,-15} {1}  ({2})' -f $library.Name, $found[0], $library.Source)
        continue
    }
    Write-Failure ('{0,-15} missing from every LIB directory  ({1})' -f $library.Name, $library.Source)
    Write-Hint ('expected under: {0}' -f $library.Folder)
    $missing += $library
}

if ($missing.Count -gt 0) {
    Write-Host ''
    Write-Host 'Looking for the missing libraries inside the usual install roots...'
    $fixDirectories = @()
    foreach ($library in $missing) {
        $hits = @(Find-InstalledLibrary $library.Name)
        if ($hits.Count -eq 0) {
            Write-Hint ('{0}: not found on this machine' -f $library.Name)
            continue
        }
        foreach ($hit in $hits) {
            Write-Hint ('{0}: {1}' -f $library.Name, $hit)
            $directory = Split-Path -Parent $hit
            if ($fixDirectories -notcontains $directory) {
                $fixDirectories += $directory
            }
        }
    }
    if ($fixDirectories.Count -gt 0) {
        Write-Host ''
        Write-Host 'The file is installed but out of reach. This makes the build work in this window:'
        Write-Host ''
        Write-Host ('  set LIB={0};%LIB%' -f ($fixDirectories -join ';'))
        Write-Host ('  $env:LIB = "{0};$env:LIB"' -f ($fixDirectories -join ';'))
        Write-Host ''
        Write-Hint 'For a permanent fix, install the component it belongs to (see docs/windows.md).'
    }
}

# 3. The Rust side, so the report says which target will use that linker.
Write-Host ''
$rustc = Get-Command rustc -ErrorAction SilentlyContinue
if ($null -eq $rustc) {
    Write-Hint 'rustc is not on PATH; install Rust from https://rustup.rs'
} else {
    $hostLine = (& rustc -vV | Where-Object { $_ -like 'host:*' }) -join ' '
    Write-Pass ('rustc          {0}' -f (& rustc --version))
    Write-Pass ('host           {0}' -f $hostLine)
    if ($hostLine -like '*windows-gnu*') {
        Write-Hint 'The default toolchain targets the GNU ABI; it does not use link.exe.'
    }
}

Write-Host ''
if ($script:Failures -gt 0) {
    Write-Host ('Result: {0} library check(s) failed; the toolchain cannot link as configured.' -f $script:Failures)
    Write-Host 'See docs/windows.md for the component list and the remedies.'
    exit 1
}
Write-Host 'Result: the toolchain resolves every library rustc asks for.'
exit 0
