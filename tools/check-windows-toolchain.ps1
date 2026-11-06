#Requires -Version 5.1
<#
.SYNOPSIS
    Checks that this Windows machine can build Linda: the MSVC toolchain that
    links Rust binaries, a recent Rust, and (as warnings) Git and Node.js.

.DESCRIPTION
    Rust's `*-pc-windows-msvc` targets link with `link.exe`, and `link.exe` reads
    the libraries it needs (`msvcrt.lib`, `vcruntime.lib`, `ucrt.lib`,
    `kernel32.lib`...) from the folders that `rustc` puts in `LIB`. When a Visual
    Studio component is missing, linking fails with

        LINK : fatal error LNK1104: no se puede abrir el archivo 'msvcrt.lib'

    while compiling the build script of some crate, so `cargo build` stops
    naming a library that has nothing to do with the code being built.

    What `LIB` holds depends on where `cargo` runs, and this script repeats what
    `rustc` does in each case (the `find-msvc-tools` logic of cc-rs):

    * In a Developer Command Prompt or Developer PowerShell (`VCINSTALLDIR` is
      set) `rustc` uses the `PATH` and `LIB` it inherits, as they are. The script
      checks that `link.exe` is reachable and that every library resolves
      through `LIB`.
    * In a regular shell `rustc` ignores `LIB`. It enumerates the Visual Studio
      installations, takes the newest one that has a `link.exe`, the default
      toolset of that installation, the newest Windows SDK that has a `ucrt`
      folder and the newest one that has `um\x64\kernel32.lib`. The script makes
      the same selection and checks the libraries of what it picked.

    When something is missing it prints the command that installs it: a
    `setup.exe modify` for an existing installation, or a `winget` line when
    there is none.

.PARAMETER Architecture
    Architecture to check: x64 (default), x86, or arm64. Windows on ARM links
    arm64 native and x64 emulated, so an x64 check is still useful there.

.PARAMETER VisualStudioRoot
    Folder that holds the installations, laid out as `<root>\<version>\<edition>`.
    Defaults to `Microsoft Visual Studio` under Program Files. When it is given
    and no -VsWherePath is, `vswhere.exe` is not consulted. The smoke tests use
    it to check a fake tree instead of the machine.

.PARAMETER WindowsKitsRoot
    Folder of the Windows SDK (the one that holds `Lib\<version>`). Defaults to
    the `KitsRoot10` registry value, then to `Windows Kits\10`.

.PARAMETER VsWherePath
    Path of the `vswhere.exe` (or a stand-in script) used to list the
    installations with their versions. Defaults to the one the Visual Studio
    Installer ships.

.PARAMETER ToolchainOnly
    Skips the Rust, Git and Node.js checks and reports only the MSVC toolchain.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File tools/check-windows-toolchain.ps1

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File tools/check-windows-toolchain.ps1 -ToolchainOnly
#>
[CmdletBinding()]
param(
    [ValidateSet('x64', 'x86', 'arm64')]
    [string]$Architecture = 'x64',

    [string]$VisualStudioRoot,

    [string]$WindowsKitsRoot,

    [string]$VsWherePath,

    [switch]$ToolchainOnly
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($env:OS -ne 'Windows_NT') {
    Write-Host 'This check only applies to Windows; nothing to do here.'
    exit 0
}

$script:Failures = 0
$script:Cautions = 0

# The two components that provide every library below. The same IDs work for
# Community, Professional, Enterprise, Build Tools and Insiders.
$ToolsetComponent = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'
$SdkComponent = 'Microsoft.VisualStudio.Component.Windows11SDK.26100'

# What `rustc` asks the linker for, and which folder kind provides it.
$RequiredLibraries = @(
    @{ Names = @('msvcrt.lib'); Kind = 'toolset' },
    @{ Names = @('vcruntime.lib'); Kind = 'toolset' },
    @{ Names = @('oldnames.lib'); Kind = 'toolset' },
    @{ Names = @('ucrt.lib', 'libucrt.lib'); Kind = 'ucrt' },
    @{ Names = @('kernel32.lib'); Kind = 'um' },
    @{ Names = @('userenv.lib'); Kind = 'um' },
    @{ Names = @('ws2_32.lib'); Kind = 'um' },
    @{ Names = @('ntdll.lib'); Kind = 'um' },
    @{ Names = @('dbghelp.lib'); Kind = 'um' }
)
$KindLabels = @{
    toolset = 'MSVC toolset'
    ucrt    = 'Windows SDK, ucrt'
    um      = 'Windows SDK, um'
}
$ToolsetLibraries = @($RequiredLibraries |
    Where-Object { $_.Kind -eq 'toolset' } |
    ForEach-Object { $_.Names[0] })

function Write-Pass([string]$Message) {
    Write-Host ('  ok    {0}' -f $Message)
}

function Write-Failure([string]$Message) {
    $script:Failures = $script:Failures + 1
    Write-Host ('  FAIL  {0}' -f $Message)
}

function Write-Caution([string]$Message) {
    $script:Cautions = $script:Cautions + 1
    Write-Host ('  warn  {0}' -f $Message)
}

function Write-Hint([string]$Message) {
    Write-Host ('        {0}' -f $Message)
}

# Joins two path pieces without asking PowerShell to resolve the drive, which
# `Join-Path` does: it throws "Cannot find drive" for a folder on a disk that is
# no longer there, and `LIB` often still names such folders.
function Join-Safe([string]$Base, [string]$Child) {
    try {
        return [System.IO.Path]::Combine($Base, $Child)
    } catch {
        # Windows PowerShell rejects some characters in a path (a quote that
        # ended up inside a LIB entry, say); join as text and let the lookup fail.
        return ($Base.TrimEnd('\') + '\' + $Child)
    }
}

# A property of a parsed JSON object or a registry entry, or a default when the
# object does not have it (older vswhere versions leave some fields out).
function Get-Field($Object, [string]$Name, $Default) {
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property) {
        return $Default
    }
    return $property.Value
}

function Get-Directories([string]$List) {
    $directories = @()
    if ([string]::IsNullOrWhiteSpace($List)) {
        return $directories
    }
    foreach ($candidate in ($List -split ';')) {
        $candidate = $candidate.Trim().Trim('"')
        if ($candidate.Length -gt 0) {
            $directories += $candidate.TrimEnd('\')
        }
    }
    return $directories
}

function Read-FirstLine([string]$Path) {
    $lines = @(Get-Content -LiteralPath $Path -TotalCount 1 -ErrorAction SilentlyContinue)
    if ($lines.Count -eq 0) {
        return $null
    }
    $line = ([string]$lines[0]).Trim()
    if ($line.Length -eq 0) {
        return $null
    }
    return $line
}

function Get-VisualStudioRoots([string]$Override) {
    $roots = @()
    if (-not [string]::IsNullOrWhiteSpace($Override)) {
        $roots += $Override.TrimEnd('\')
        return $roots
    }
    $bases = @(
        $env:ProgramFiles,
        $env:ProgramW6432,
        [System.Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    )
    foreach ($base in $bases) {
        if ([string]::IsNullOrWhiteSpace($base)) {
            continue
        }
        $candidate = Join-Safe $base 'Microsoft Visual Studio'
        if ($roots -notcontains $candidate) {
            $roots += $candidate
        }
    }
    return $roots
}

function Get-WindowsKitsRoot([string]$Override) {
    if (-not [string]::IsNullOrWhiteSpace($Override)) {
        return $Override.TrimEnd('\')
    }
    $keys = @(
        'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots'
    )
    foreach ($key in $keys) {
        try {
            $entry = Get-ItemProperty -LiteralPath $key -Name 'KitsRoot10' -ErrorAction Stop
            $value = [string](Get-Field $entry 'KitsRoot10' '')
            if (-not [string]::IsNullOrWhiteSpace($value)) {
                return $value.TrimEnd('\')
            }
        } catch {
            # The key is absent when no Windows 10 or 11 SDK was ever installed.
        }
    }
    $programFilesX86 = [System.Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    if ([string]::IsNullOrWhiteSpace($programFilesX86)) {
        $programFilesX86 = $env:ProgramFiles
    }
    return (Join-Safe $programFilesX86 'Windows Kits\10')
}

function Find-VsWhere([string]$Override) {
    if (-not [string]::IsNullOrWhiteSpace($Override)) {
        if (Test-Path -LiteralPath $Override -PathType Leaf) {
            return $Override
        }
        return $null
    }
    $programFilesX86 = [System.Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    if ([string]::IsNullOrWhiteSpace($programFilesX86)) {
        return $null
    }
    $candidate = Join-Safe $programFilesX86 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        return $candidate
    }
    return $null
}

function Get-SetupExecutable {
    $programFilesX86 = [System.Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    if ([string]::IsNullOrWhiteSpace($programFilesX86)) {
        $programFilesX86 = 'C:\Program Files (x86)'
    }
    return (Join-Safe $programFilesX86 'Microsoft Visual Studio\Installer\setup.exe')
}

# The toolset `rustc` takes from an installation: `VCToolsVersion` when it is
# set (cc-rs only considers installations that have that exact version), else the
# version in `Microsoft.VCToolsVersion.default.txt`, else the newest folder.
function Get-ToolsetVersion([string]$InstancePath, [string[]]$Installed, [string]$Override) {
    if (-not [string]::IsNullOrWhiteSpace($Override)) {
        return $Override
    }
    $buildDirectory = Join-Safe $InstancePath 'VC\Auxiliary\Build'
    $default = Join-Safe $buildDirectory 'Microsoft.VCToolsVersion.default.txt'
    if (Test-Path -LiteralPath $default -PathType Leaf) {
        $version = Read-FirstLine $default
        if ($null -ne $version) {
            return $version
        }
    }
    if (Test-Path -LiteralPath $buildDirectory -PathType Container) {
        $named = @(Get-ChildItem -LiteralPath $buildDirectory -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like 'Microsoft.VCToolsVersion.v*.default.txt' } |
            Sort-Object -Property Name -Descending)
        foreach ($file in $named) {
            $version = Read-FirstLine $file.FullName
            if ($null -ne $version) {
                return $version
            }
        }
    }
    if ($Installed.Count -gt 0) {
        return $Installed[0]
    }
    return $null
}

function Test-Linker([string]$Toolset, [string]$Arch) {
    $bin = Join-Safe $Toolset 'bin'
    if (-not (Test-Path -LiteralPath $bin -PathType Container)) {
        return $false
    }
    foreach ($hostDirectory in @(Get-ChildItem -LiteralPath $bin -Directory -ErrorAction SilentlyContinue)) {
        $candidate = Join-Safe (Join-Safe $hostDirectory.FullName $Arch) 'link.exe'
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return $true
        }
    }
    return $false
}

# What is on disk for one installation: its toolset, whether it has `link.exe`,
# and which of the toolset libraries are missing.
function Get-InstanceFacts([string]$InstancePath, [string]$Arch, [string]$ToolsetOverride) {
    $toolsRoot = Join-Safe $InstancePath 'VC\Tools\MSVC'
    $installed = @()
    if (Test-Path -LiteralPath $toolsRoot -PathType Container) {
        $installed = @(Get-ChildItem -LiteralPath $toolsRoot -Directory -ErrorAction SilentlyContinue |
            Select-Object -ExpandProperty Name |
            Sort-Object -Descending)
    }
    $version = Get-ToolsetVersion $InstancePath $installed $ToolsetOverride
    $toolset = $null
    $libDirectory = $null
    $hasLinker = $false
    $missing = @()
    if ($null -ne $version) {
        $toolset = Join-Safe $toolsRoot $version
        $libDirectory = Join-Safe (Join-Safe $toolset 'lib') $Arch
        $hasLinker = Test-Linker $toolset $Arch
        foreach ($name in $ToolsetLibraries) {
            if (-not (Test-Path -LiteralPath (Join-Safe $libDirectory $name) -PathType Leaf)) {
                $missing += $name
            }
        }
    }
    return [pscustomobject]@{
        InstalledToolsets = $installed
        ToolsetVersion    = $version
        LibDirectory      = $libDirectory
        HasLinker         = $hasLinker
        MissingLibraries  = $missing
    }
}

function New-InstanceRecord([string]$Name, [string]$Path, [version]$Version, $Complete, $Prerelease, $Facts) {
    return [pscustomobject]@{
        Name       = $Name
        Path       = $Path
        Version    = $Version
        Complete   = $Complete
        Prerelease = $Prerelease
        Facts      = $Facts
    }
}

# The installations `rustc` can see. `vswhere` gives the versions that decide
# which one wins; when it is missing or answers something unexpected, the
# folders under the Visual Studio root are listed instead and ordered by the
# version in their name.
function Get-VisualStudioInstances([string[]]$Roots, [string]$VsWhere, [string]$Arch, [string]$ToolsetOverride) {
    $instances = @()
    if (-not [string]::IsNullOrWhiteSpace($VsWhere)) {
        try {
            $arguments = @('-all', '-prerelease', '-products', '*', '-format', 'json', '-utf8')
            $json = (& $VsWhere @arguments | Out-String)
            foreach ($entry in @($json | ConvertFrom-Json)) {
                $path = [string](Get-Field $entry 'installationPath' '')
                if ([string]::IsNullOrWhiteSpace($path)) {
                    continue
                }
                $version = [version]'0.0'
                $parsed = $null
                $versionText = [string](Get-Field $entry 'installationVersion' '')
                if ([version]::TryParse($versionText, [ref]$parsed)) {
                    $version = $parsed
                }
                $name = [string](Get-Field $entry 'displayName' '')
                if ([string]::IsNullOrWhiteSpace($name)) {
                    $name = Split-Path -Leaf $path
                }
                $facts = Get-InstanceFacts $path $Arch $ToolsetOverride
                $instances += New-InstanceRecord $name $path $version `
                    (Get-Field $entry 'isComplete' $null) (Get-Field $entry 'isPrerelease' $null) $facts
            }
        } catch {
            $instances = @()
        }
    }
    if ($instances.Count -gt 0) {
        return $instances
    }
    foreach ($root in $Roots) {
        if (-not (Test-Path -LiteralPath $root -PathType Container)) {
            continue
        }
        foreach ($major in @(Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue)) {
            foreach ($edition in @(Get-ChildItem -LiteralPath $major.FullName -Directory -ErrorAction SilentlyContinue)) {
                if (-not (Test-Path -LiteralPath (Join-Safe $edition.FullName 'Common7') -PathType Container)) {
                    continue
                }
                $number = 0
                if ([int]::TryParse($major.Name, [ref]$number)) {
                    if ($number -eq 2017) { $number = 15 }
                    elseif ($number -eq 2019) { $number = 16 }
                    elseif ($number -eq 2022) { $number = 17 }
                }
                $facts = Get-InstanceFacts $edition.FullName $Arch $ToolsetOverride
                $label = 'Visual Studio {0} {1}' -f $major.Name, $edition.Name
                $instances += New-InstanceRecord $label $edition.FullName ([version]('{0}.0' -f $number)) $null $null $facts
            }
        }
    }
    return $instances
}

# The installation `rustc` picks in a regular shell: the newest one, by version,
# among those whose toolset has a linker. It does not look at the libraries.
function Select-RustcInstance($Instances) {
    $candidates = @($Instances | Where-Object { $_.Facts.HasLinker })
    if ($candidates.Count -eq 0) {
        return $null
    }
    $ordered = @($candidates | Sort-Object -Property @('Version', 'Path') -Descending)
    return $ordered[0]
}

# The Windows SDK folders `rustc` takes: the newest `10.*` with a `ucrt` folder
# for the UCRT, and the newest one with `um\x64\kernel32.lib` for the rest. They
# are chosen independently, so a partial SDK can supply one but not the other.
function Get-SdkSelection([string]$KitsRoot, [string]$Arch) {
    $libRoot = Join-Safe $KitsRoot 'Lib'
    $versions = @()
    if (Test-Path -LiteralPath $libRoot -PathType Container) {
        $versions = @(Get-ChildItem -LiteralPath $libRoot -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like '10.*' } |
            Select-Object -ExpandProperty Name |
            Sort-Object -Descending)
    }
    $ucrtVersion = $null
    $ucrtLib = $null
    $umVersion = $null
    $umLib = $null
    foreach ($version in $versions) {
        $base = Join-Safe $libRoot $version
        $ucrtBase = Join-Safe $base 'ucrt'
        $umBase = Join-Safe $base 'um'
        if ($null -eq $ucrtVersion -and (Test-Path -LiteralPath $ucrtBase -PathType Container)) {
            $ucrtVersion = $version
            $ucrtLib = Join-Safe $ucrtBase $Arch
        }
        $probe = Join-Safe (Join-Safe $umBase 'x64') 'kernel32.lib'
        if ($null -eq $umVersion -and (Test-Path -LiteralPath $probe -PathType Leaf)) {
            $umVersion = $version
            $umLib = Join-Safe $umBase $Arch
        }
    }
    return [pscustomobject]@{
        Root        = $KitsRoot
        Versions    = $versions
        UcrtVersion = $ucrtVersion
        UcrtLib     = $ucrtLib
        UmVersion   = $umVersion
        UmLib       = $umLib
    }
}

function Find-Library([string[]]$Directories, [string[]]$Names) {
    foreach ($directory in $Directories) {
        foreach ($name in $Names) {
            $candidate = Join-Safe $directory $name
            try {
                if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                    return $candidate
                }
            } catch {
                # A LIB entry that is not a valid path cannot hold the file.
            }
        }
    }
    return $null
}

function Find-MissingLibraries([string[]]$Directories) {
    $missing = @()
    foreach ($library in $RequiredLibraries) {
        if ($null -eq (Find-Library $Directories $library.Names)) {
            $missing += $library
        }
    }
    return $missing
}

function Write-LibraryResults([string[]]$Directories) {
    foreach ($library in $RequiredLibraries) {
        $display = $library.Names -join ' or '
        $label = $KindLabels[$library.Kind]
        $hit = Find-Library $Directories $library.Names
        if ($null -ne $hit) {
            Write-Pass ('{0,-24} {1}  ({2})' -f $display, (Split-Path -Parent $hit), $label)
        } else {
            Write-Failure ('{0,-24} not found in any of the folders above  ({1})' -f $display, $label)
        }
    }
}

function Write-ModifyCommand([string]$InstancePath, [string[]]$Components) {
    $setup = Get-SetupExecutable
    $adds = (@($Components | ForEach-Object { '--add ' + $_ })) -join ' '
    Write-Host ''
    Write-Host '  Run this in an elevated PowerShell (Run as administrator):'
    Write-Host ''
    Write-Host ('    & "{0}" modify --installPath "{1}" {2} --passive --norestart' -f $setup, $InstancePath, $adds)
    Write-Host ''
    Write-Hint 'If the same error comes back afterwards, repair that installation first:'
    Write-Hint ('& "{0}" repair --installPath "{1}" --passive --norestart' -f $setup, $InstancePath)
}

# Build Tools 2022 is what `rustup-init` installs, what the `ring` documentation
# names as the supported toolchain, and the one that runs on Windows 10. The 2026
# edition (`Microsoft.VisualStudio.BuildTools`) takes the same components.
function Write-FreshInstallCommand {
    Write-Host ''
    Write-Host '  No Visual Studio installation was found. Run this in an elevated PowerShell:'
    Write-Host ''
    Write-Host ('    winget install --id Microsoft.VisualStudio.2022.BuildTools --source winget --force --override "--wait --passive --norestart --addProductLang En-us --add {0} --add {1}"' -f $ToolsetComponent, $SdkComponent)
}

function Write-UseCompleteInstance($Chosen, $Instances) {
    foreach ($other in @($Instances | Sort-Object -Property @('Version', 'Path') -Descending)) {
        if ($null -ne $Chosen -and $other.Path -eq $Chosen.Path) {
            continue
        }
        $facts = $other.Facts
        if (-not $facts.HasLinker -or $facts.MissingLibraries.Count -gt 0) {
            continue
        }
        Write-Host ''
        Write-Host ('  {0} is complete (toolset {1}). Until the other one is repaired, make rustc use it:' -f $other.Name, $facts.ToolsetVersion)
        Write-Hint ('1. Open the "Developer PowerShell" of {0} from the Start menu and build there:' -f $other.Name)
        Write-Hint '   it sets VCINSTALLDIR, so rustc uses that installation whatever the others are.'
        if ($null -ne $Chosen -and $Chosen.Facts.InstalledToolsets -contains $facts.ToolsetVersion) {
            Write-Hint '2. VCToolsVersion would not help: both installations have that toolset version.'
        } else {
            Write-Hint '2. Or, in a regular shell, restrict the toolset version (rustc then skips every'
            Write-Hint '   installation that does not have it):'
            Write-Hint ('   PowerShell:  $env:VCToolsVersion = "{0}"' -f $facts.ToolsetVersion)
            Write-Hint ('   cmd:         set VCToolsVersion={0}' -f $facts.ToolsetVersion)
        }
        return
    }
}

# --- Rust, Git and Node.js -------------------------------------------------

function Get-MinimumRust {
    if (-not [string]::IsNullOrWhiteSpace($PSScriptRoot)) {
        $manifest = Join-Safe (Split-Path -Parent $PSScriptRoot) 'Cargo.toml'
        if (Test-Path -LiteralPath $manifest -PathType Leaf) {
            foreach ($line in @(Get-Content -LiteralPath $manifest)) {
                if ($line -match '^\s*rust-version\s*=\s*"(\d+)\.(\d+)') {
                    return [version]('{0}.{1}.0' -f $Matches[1], $Matches[2])
                }
            }
        }
    }
    return [version]'1.88.0'
}

function Test-Rust {
    $rustc = Get-Command rustc -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $rustc) {
        Write-Failure 'rustc is not on PATH'
        Write-Hint 'Install Rust and open a new terminal:  winget install --id Rustlang.Rustup'
        return
    }
    $versionLine = ((& rustc --version) | Out-String).Trim()
    $minimum = Get-MinimumRust
    if ($versionLine -match '^rustc (\d+)\.(\d+)\.(\d+)') {
        $found = [version]('{0}.{1}.{2}' -f $Matches[1], $Matches[2], $Matches[3])
        if ($found -lt $minimum) {
            Write-Failure ('{0}: Linda needs Rust {1}.{2} or newer' -f $versionLine, $minimum.Major, $minimum.Minor)
            Write-Hint 'Update it:  rustup update stable'
        } else {
            Write-Pass $versionLine
        }
    } else {
        Write-Caution ('could not read the Rust version from: {0}' -f $versionLine)
    }
    $hostLine = (& rustc -vV) | Where-Object { $_ -like 'host:*' } | Select-Object -First 1
    if ($null -ne $hostLine) {
        if ($hostLine -like '*windows-msvc*') {
            Write-Pass ($hostLine.ToString())
        } else {
            Write-Caution ('{0}: this toolchain does not use link.exe, so the MSVC checks above do not apply to it' -f $hostLine)
            Write-Hint 'Switch to the MSVC one:  rustup default stable-x86_64-pc-windows-msvc'
        }
    }
    $rustup = Get-Command rustup -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $rustup) {
        try {
            $components = ((& rustup component list --installed) | Out-String)
            foreach ($component in @('rustfmt', 'clippy')) {
                if ($components -notmatch $component) {
                    Write-Caution ('the {0} component is not installed (install.ps1 runs it)' -f $component)
                    Write-Hint ('rustup component add {0}' -f $component)
                }
            }
        } catch {
            Write-Hint 'could not list the rustup components'
        }
    }
}

function Test-Git {
    $git = Get-Command git -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $git) {
        Write-Caution 'git is not on PATH (it is only needed to clone and update the repository)'
        Write-Hint 'winget install --id Git.Git'
        return
    }
    Write-Pass (((& git --version) | Out-String).Trim())
}

function Get-NodeRange {
    if ([string]::IsNullOrWhiteSpace($PSScriptRoot)) {
        return $null
    }
    $manifest = Join-Safe (Split-Path -Parent $PSScriptRoot) 'examples\taller\frontend\package.json'
    if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
        return $null
    }
    try {
        $package = Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
        $engines = Get-Field $package 'engines' $null
        if ($null -eq $engines) {
            return $null
        }
        return [string](Get-Field $engines 'node' '')
    } catch {
        return $null
    }
}

# `$true` / `$false` when every term of the range is a form this understands
# (`^M.m.p` or `>=M.m.p`, joined by `||`), `$null` otherwise.
function Test-NodeRange([version]$Version, [string]$Range) {
    $understood = $true
    foreach ($term in ($Range -split '\|\|')) {
        $term = $term.Trim()
        if ($term -match '^\^(\d+)\.(\d+)\.(\d+)$') {
            $floor = [version]('{0}.{1}.{2}' -f $Matches[1], $Matches[2], $Matches[3])
            if ($Version.Major -eq $floor.Major -and $Version -ge $floor) {
                return $true
            }
        } elseif ($term -match '^>=(\d+)\.(\d+)\.(\d+)$') {
            $floor = [version]('{0}.{1}.{2}' -f $Matches[1], $Matches[2], $Matches[3])
            if ($Version -ge $floor) {
                return $true
            }
        } else {
            $understood = $false
        }
    }
    if ($understood) {
        return $false
    }
    return $null
}

function Test-Node {
    $node = Get-Command node -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $node) {
        Write-Caution 'node is not on PATH (it is only needed for the workshop frontend)'
        Write-Hint 'winget install --id OpenJS.NodeJS.LTS'
        return
    }
    $versionText = ((& node --version) | Out-String).Trim()
    $range = Get-NodeRange
    $parsed = $null
    if (-not [version]::TryParse($versionText.TrimStart('v'), [ref]$parsed)) {
        Write-Caution ('could not read the Node.js version from: {0}' -f $versionText)
        return
    }
    $verdict = $null
    if (-not [string]::IsNullOrWhiteSpace($range)) {
        $verdict = Test-NodeRange $parsed $range
    }
    if ($null -eq $verdict) {
        Write-Pass ('node {0}' -f $versionText)
    } elseif ($verdict) {
        Write-Pass ('node {0} satisfies the workshop frontend engines ({1})' -f $versionText, $range)
    } else {
        Write-Caution ('node {0} does not satisfy the workshop frontend engines ({1}); npm ci refuses to install (engine-strict)' -f $versionText, $range)
        Write-Hint 'winget install --id OpenJS.NodeJS.LTS'
    }
    $npm = Get-Command npm -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $npm) {
        Write-Pass ('npm {0}' -f ((& npm --version) | Out-String).Trim())
    } else {
        Write-Caution 'npm is not on PATH (it ships with Node.js)'
    }
}

# --- Main ---------------------------------------------------------------------

$developerShell = -not [string]::IsNullOrWhiteSpace($env:VCINSTALLDIR)
$toolsetOverride = $null
if (-not $developerShell -and -not [string]::IsNullOrWhiteSpace($env:VCToolsVersion)) {
    $toolsetOverride = $env:VCToolsVersion
}

Write-Host 'Windows build toolchain check'
Write-Host ('  architecture: {0}' -f $Architecture)
if ($developerShell) {
    Write-Host ('  shell:        Developer prompt (VCINSTALLDIR={0})' -f $env:VCINSTALLDIR)
    Write-Host '                rustc uses the PATH and LIB of this shell as they are'
} else {
    Write-Host '  shell:        regular (VCINSTALLDIR is not set)'
    Write-Host '                rustc finds Visual Studio and the Windows SDK by itself and ignores LIB'
    if ($null -ne $toolsetOverride) {
        Write-Host ('                VCToolsVersion={0} is set: only installations with that toolset count' -f $toolsetOverride)
    }
}
Write-Host ''

$roots = @(Get-VisualStudioRoots $VisualStudioRoot)
$kitsRoot = Get-WindowsKitsRoot $WindowsKitsRoot
$vswhere = $null
if (-not [string]::IsNullOrWhiteSpace($VsWherePath) -or [string]::IsNullOrWhiteSpace($VisualStudioRoot)) {
    $vswhere = Find-VsWhere $VsWherePath
}

$instances = @()
try {
    $instances = @(Get-VisualStudioInstances $roots $vswhere $Architecture $toolsetOverride)
} catch {
    Write-Caution ('could not inspect the Visual Studio folders: {0}' -f $_.Exception.Message)
}
$ordered = @($instances | Sort-Object -Property @('Version', 'Path') -Descending)
$chosen = Select-RustcInstance $instances
$sdk = Get-SdkSelection $kitsRoot $Architecture

if ($developerShell) {
    Write-Host 'Visual Studio installations on this machine:'
} else {
    Write-Host 'Visual Studio installations (rustc takes the newest one that has a link.exe; > marks it):'
}
if ($ordered.Count -eq 0) {
    Write-Host '  none found under:'
    foreach ($root in $roots) {
        Write-Host ('    {0}' -f $root)
    }
}
foreach ($instance in $ordered) {
    $marker = ' '
    if (-not $developerShell -and $null -ne $chosen -and $instance.Path -eq $chosen.Path) {
        $marker = '>'
    }
    $versionText = ''
    if ($instance.Version -gt [version]'0.0') {
        $versionText = $instance.Version.ToString()
    }
    $flags = @()
    if ($instance.Prerelease -eq $true) { $flags += 'preview' }
    if ($instance.Complete -eq $false) { $flags += 'INCOMPLETE: the Visual Studio Installer did not finish' }
    $flagText = ''
    if ($flags.Count -gt 0) {
        $flagText = '  [' + ($flags -join ', ') + ']'
    }
    Write-Host ('  {0} {1}  {2}{3}' -f $marker, $instance.Name, $versionText, $flagText)
    Write-Host ('      {0}' -f $instance.Path)
    $facts = $instance.Facts
    if ($null -eq $facts.ToolsetVersion) {
        Write-Host ('      no MSVC toolset installed ({0} is not there)' -f $ToolsetComponent)
    } else {
        $linkerText = 'link.exe missing'
        if ($facts.HasLinker) { $linkerText = 'link.exe present' }
        $libraryText = 'toolset libraries complete'
        if ($facts.MissingLibraries.Count -gt 0) {
            $libraryText = 'missing ' + ($facts.MissingLibraries -join ', ')
        }
        Write-Host ('      toolset {0}: {1}; {2}' -f $facts.ToolsetVersion, $linkerText, $libraryText)
    }
}

Write-Host ''
Write-Host ('Windows SDK ({0}):' -f $sdk.Root)
if ($sdk.Versions.Count -eq 0) {
    Write-Host '  no 10.* folder under Lib'
} else {
    Write-Host ('  versions: {0}' -f ($sdk.Versions -join ', '))
}

# The folders `rustc` would use in a regular shell.
$regularDirectories = @()
if ($null -ne $chosen -and $null -ne $chosen.Facts.LibDirectory) { $regularDirectories += $chosen.Facts.LibDirectory }
if ($null -ne $sdk.UcrtLib) { $regularDirectories += $sdk.UcrtLib }
if ($null -ne $sdk.UmLib) { $regularDirectories += $sdk.UmLib }

$missing = @()
$libDirectories = @()
Write-Host ''
if ($developerShell) {
    Write-Host 'Libraries the linker needs, as resolved through LIB:'
    $link = Get-Command link.exe -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $link) {
        Write-Failure 'link.exe is not on PATH although VCINSTALLDIR is set; this prompt did not finish its setup'
        Write-Hint 'Open a new Developer PowerShell for VS from the Start menu.'
    } else {
        Write-Pass ('link.exe       {0}' -f $link.Source)
        if ($link.Source -notmatch '\\VC\\Tools\\MSVC\\') {
            Write-Caution 'that is not the MSVC linker (a Unix link.exe, for example); put the Visual Studio folders first on PATH'
        }
    }
    $targetArchitecture = $env:VSCMD_ARG_TGT_ARCH
    if (-not [string]::IsNullOrWhiteSpace($targetArchitecture) -and $targetArchitecture -ne $Architecture) {
        Write-Caution ('this prompt targets {0} but {1} is being checked; open the matching prompt (-arch={1})' -f $targetArchitecture, $Architecture)
    }
    $libDirectories = @(Get-Directories $env:LIB)
    if ($libDirectories.Count -eq 0) {
        Write-Failure 'LIB is empty'
        Write-Hint 'The Developer prompt sets LIB; without it nothing links. Open a new Developer PowerShell for VS.'
    } else {
        $missing = @(Find-MissingLibraries $libDirectories)
        Write-LibraryResults $libDirectories
    }
} else {
    Write-Host 'Libraries rustc will find (the toolset, ucrt and um folders it selects):'
    if ($null -eq $chosen) {
        if ($ordered.Count -eq 0) {
            Write-Failure 'no Visual Studio installation was found'
        } else {
            Write-Failure ('no installation has an MSVC toolset with link.exe ({0} is not installed)' -f $ToolsetComponent)
        }
    } else {
        Write-Host ('  toolset  {0}' -f $chosen.Facts.LibDirectory)
    }
    if ($null -eq $sdk.UcrtLib) {
        Write-Failure ('no Windows SDK with a ucrt folder under {0}\Lib' -f $sdk.Root)
    } else {
        Write-Host ('  ucrt     {0}' -f $sdk.UcrtLib)
    }
    if ($null -eq $sdk.UmLib) {
        Write-Failure ('no Windows SDK with um\x64\kernel32.lib under {0}\Lib' -f $sdk.Root)
    } else {
        Write-Host ('  um       {0}' -f $sdk.UmLib)
    }
    if ($regularDirectories.Count -gt 0) {
        $missing = @(Find-MissingLibraries $regularDirectories)
        Write-LibraryResults $regularDirectories
    }
}

# --- What to do about it ------------------------------------------------------

$regularMissing = @(Find-MissingLibraries $regularDirectories)
$regularWorks = ($null -ne $chosen) -and ($regularDirectories.Count -eq 3) -and ($regularMissing.Count -eq 0)

if ($script:Failures -gt 0 -and $developerShell -and $regularWorks) {
    Write-Host ''
    Write-Host 'The installation is complete; this prompt is what is wrong. Either:'
    Write-Host ''
    Write-Hint '1. Build from a regular PowerShell: rustc finds the folders below by itself and ignores LIB.'
    Write-Hint '2. Or fix LIB in this prompt:'
    Write-Host ''
    Write-Host ('     set LIB={0};%LIB%' -f ($regularDirectories -join ';'))
    Write-Host ('     $env:LIB = "{0};$env:LIB"' -f ($regularDirectories -join ';'))
} elseif ($script:Failures -gt 0) {
    $components = @()
    foreach ($library in $missing) {
        if ($library.Kind -eq 'toolset' -and $components -notcontains $ToolsetComponent) { $components += $ToolsetComponent }
        if ($library.Kind -ne 'toolset' -and $components -notcontains $SdkComponent) { $components += $SdkComponent }
    }
    if ($null -eq $chosen -and $components -notcontains $ToolsetComponent) { $components += $ToolsetComponent }
    if ($null -eq $sdk.UcrtLib -or $null -eq $sdk.UmLib) {
        if ($components -notcontains $SdkComponent) { $components += $SdkComponent }
    }
    if ($components.Count -eq 0) {
        $components = @($ToolsetComponent, $SdkComponent)
    }
    if ($ordered.Count -eq 0) {
        Write-FreshInstallCommand
    } else {
        $target = $chosen
        if ($null -eq $target) {
            $target = $ordered[0]
        }
        Write-ModifyCommand $target.Path $components
        Write-UseCompleteInstance $chosen $instances
    }
}

if (-not $ToolchainOnly) {
    Write-Host ''
    Write-Host 'Tools Linda needs:'
    Test-Rust
    Test-Git
    Test-Node
}

Write-Host ''
if ($script:Failures -gt 0) {
    Write-Host ('Result: {0} check(s) failed. docs/windows.md lists what to install, where and how.' -f $script:Failures)
    exit 1
}
if ($script:Cautions -gt 0) {
    Write-Host ('Result: the toolchain resolves every library rustc asks for ({0} warning(s) above).' -f $script:Cautions)
    exit 0
}
Write-Host 'Result: the toolchain resolves every library rustc asks for.'
exit 0
