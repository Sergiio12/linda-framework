<#
.SYNOPSIS
Installs the `cargo-linda` binary from a published release without a toolchain.

.DESCRIPTION
Downloads the archive built for this machine, checks its SHA-256 against the one
published next to it, and copies `cargo-linda.exe` into the Cargo bin directory
so `cargo linda ...` works as a Cargo subcommand. The archive is not installed
when the checksum does not match, and neither is an archive without a checksum.

The generated projects are Rust applications and still need a toolchain to
build; the binary itself does not.

.PARAMETER Version
Version to install (`0.1.0`). Defaults to the latest published release for
downloads. Local archives never query GitHub; the version is optional.

.PARAMETER InstallDir
Where to put `cargo-linda.exe`. Defaults to `$env:CARGO_HOME\bin`, or
`%USERPROFILE%\.cargo\bin` when `CARGO_HOME` is not set.

.PARAMETER BaseUrl
Base of the release download, for mirrors and for testing without GitHub.

.PARAMETER ArchivePath
Install from a local `.zip` instead of downloading. The checksum is read from
`<ArchivePath>.sha256` unless `-Checksum` is given; with neither, nothing is
installed.

.PARAMETER Checksum
Expected SHA-256 of the archive given to `-ArchivePath`, when there is no
`.sha256` file next to it.

.PARAMETER NoPathUpdate
Do not add the install directory to the user `Path`.

.EXAMPLE
./install-release.ps1

.EXAMPLE
./install-release.ps1 -ArchivePath .\linda-0.1.0-x86_64-pc-windows-msvc.zip -InstallDir C:\tools\linda
#>
[CmdletBinding()]
param(
    [string] $Version = '',
    [string] $InstallDir = '',
    [string] $BaseUrl = '',
    [string] $ArchivePath = '',
    [string] $Checksum = '',
    [switch] $NoPathUpdate
)

$repository = 'Sergiio12/linda-framework'

function Fail {
    param([string] $Message)
    # Non-terminating on purpose: the caller may run with
    # $ErrorActionPreference = "Stop", and that must not stop this script
    # before it can report its own exit code.
    Write-Error -Message "install-release.ps1: $Message" -ErrorAction Continue
    exit 1
}

# Windows PowerShell 5.1 still defaults to TLS 1.0 on older builds, which GitHub
# refuses; asking for 1.2 here keeps `powershell.exe` working next to `pwsh`.
if ($PSVersionTable.PSVersion.Major -lt 6) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
}

# PROCESSOR_ARCHITEW6432 is set when a 32-bit shell runs on a 64-bit system, and
# it is the architecture of the machine, which is what the archive has to match.
$architecture = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) {
    $architecture = $env:PROCESSOR_ARCHITEW6432
}
switch ($architecture) {
    'AMD64' { $target = 'x86_64-pc-windows-msvc' }
    'ARM64' { $target = 'aarch64-pc-windows-msvc' }
    default { Fail "no archive for Windows $architecture; build from source with ./install.ps1" }
}

if (-not $BaseUrl) {
    $BaseUrl = "https://github.com/$repository/releases/download"
}
if (-not $InstallDir) {
    $cargoHome = $env:CARGO_HOME
    if (-not $cargoHome) {
        $cargoHome = Join-Path $HOME '.cargo'
    }
    $InstallDir = Join-Path $cargoHome 'bin'
}

$Version = $Version.TrimStart('v')
if (-not $Version -and -not $ArchivePath) {
    $latest = "https://api.github.com/repos/$repository/releases/latest"
    try {
        $release = Invoke-RestMethod -Uri $latest -Headers @{ 'User-Agent' = 'linda-install-release' }
        $Version = ([string] $release.tag_name).TrimStart('v')
    } catch {
        Fail "could not read the latest version from $latest ($($_.Exception.Message)); pass -Version x.y.z"
    }
}
if ($Version -and $Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') {
    Fail "invalid version '$Version'; expected x.y.z"
}

$archiveName = "linda-$Version-${target}.zip"
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('linda-install-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temporary -Force | Out-Null

try {
    if ($ArchivePath) {
        if (-not (Test-Path -LiteralPath $ArchivePath)) {
            Fail "no such archive: $ArchivePath"
        }
        $archive = (Resolve-Path -LiteralPath $ArchivePath).Path
        $expected = $Checksum
        if (-not $expected -and (Test-Path -LiteralPath "${archive}.sha256")) {
            $expected = ((Get-Content -LiteralPath "${archive}.sha256" -Raw) -split '\s+')[0]
        }
        if (-not $expected) {
            Fail "no checksum for $archive; pass -Checksum <hex> or keep the .sha256 file next to it"
        }
    } else {
        $url = "$BaseUrl/v$Version/$archiveName"
        $archive = Join-Path $temporary $archiveName
        Write-Host "Downloading $url ($target)..."
        try {
            Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
            Invoke-WebRequest -Uri "${url}.sha256" -OutFile "${archive}.sha256" -UseBasicParsing
        } catch {
            Fail "could not download $url ($($_.Exception.Message))"
        }
        $expected = ((Get-Content -LiteralPath "${archive}.sha256" -Raw) -split '\s+')[0]
    }

    if ($expected -notmatch '^[a-fA-F0-9]{64}$') {
        Fail 'invalid SHA-256 checksum; expected 64 hexadecimal characters'
    }
    $actual = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected.ToLowerInvariant()) {
        Fail "SHA-256 mismatch: expected $($expected.ToLowerInvariant()), downloaded $actual"
    }
    Write-Host "Checksum verified ($($actual.Substring(0, 16))...)"

    Expand-Archive -LiteralPath $archive -DestinationPath $temporary -Force
    $binaries = @(Get-ChildItem -LiteralPath $temporary -Recurse -Filter 'cargo-linda.exe' -File)
    if ($binaries.Count -eq 0) {
        Fail "$(Split-Path -Leaf $archive) does not contain cargo-linda.exe"
    }

    if ($binaries.Count -ne 1) {
        Fail 'archive contains multiple cargo-linda.exe files'
    }
    $binary = $binaries[0]
    # Verify the candidate BEFORE overwriting an existing installation.
    Unblock-File -LiteralPath $binary.FullName -ErrorAction SilentlyContinue
    try {
        $reported = & $binary.FullName --version
        $candidateExit = $LASTEXITCODE
    } catch {
        Fail "the candidate binary does not run: $($_.Exception.Message)"
    }
    if ($candidateExit -ne 0) {
        Fail 'the candidate binary does not run'
    }
    $identity = ($reported | Out-String).Trim()
    if ($identity -notmatch '^cargo-linda ([0-9]+\.[0-9]+\.[0-9]+)$') {
        Fail "unexpected binary identity: $identity"
    }
    if ($Version -and $Matches[1] -ne $Version) {
        Fail "binary version mismatch: expected $Version, got $($Matches[1])"
    }

    if (-not (Test-Path -LiteralPath $InstallDir)) {
        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    }
    $destination = Join-Path $InstallDir 'cargo-linda.exe'
    Copy-Item -LiteralPath $binary.FullName -Destination $destination -Force
    # A file that came from a downloaded archive can carry the mark of the web,
    # which turns the first run into a security prompt.
    Unblock-File -LiteralPath $destination -ErrorAction SilentlyContinue

    Write-Host "Installed: $destination"
    Write-Host $reported

    if (-not $NoPathUpdate) {
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        if (-not $userPath) {
            $userPath = ''
        }
        $entries = @($userPath -split ';' | Where-Object { $_ })
        $present = $false
        foreach ($entry in $entries) {
            if ($entry.TrimEnd('\') -ieq $InstallDir.TrimEnd('\')) {
                $present = $true
            }
        }
        if ($present) {
            Write-Host "$InstallDir is already on the user Path."
        } else {
            [Environment]::SetEnvironmentVariable('Path', (($entries + $InstallDir) -join ';'), 'User')
            Write-Host 'Added the install directory to the user Path; open a new terminal to use "cargo linda".'
        }
    }

    Write-Host 'Create a project with: cargo linda new my-app --starters web,data-sqlx'
    Write-Host 'Generated projects need Rust (https://rustup.rs) to build.'
} finally {
    if (Test-Path -LiteralPath $temporary) {
        Remove-Item -LiteralPath $temporary -Recurse -Force -ErrorAction SilentlyContinue
    }
}
