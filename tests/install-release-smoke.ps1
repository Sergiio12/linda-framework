<#
.SYNOPSIS
Exercises install-release.ps1 without a network, a release or a real download.

.DESCRIPTION
The installer's security property is what it refuses: an archive with the wrong
checksum, an archive with no checksum at all and an archive that does not carry
`cargo-linda.exe` must all leave the machine untouched. Each case builds a small
.zip in a temporary directory, runs the installer with `-ArchivePath` and checks
both the exit code and the message.

The success path (download, verify, extract, install, run) is exercised by the
release workflow, which runs this same installer against the archive it has just
built for Windows.

Run from the repository root:

    ./tests/install-release-smoke.ps1
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

$installer = Join-Path $PSScriptRoot '..\install-release.ps1'
if (-not (Test-Path -LiteralPath $installer)) {
    [Console]::Error.WriteLine("install-release-smoke.ps1: no installer at $installer")
    exit 1
}

$workspace = Join-Path ([IO.Path]::GetTempPath()) ('linda-smoke-' + [Guid]::NewGuid().ToString('N'))
$target = 'x86_64-pc-windows-msvc'
$failures = 0

function New-Archive {
    param([string] $Name, [string] $BinarySource, [switch] $WithChecksum, [switch] $WrongChecksum)

    $folder = Join-Path $workspace "linda-9.9.9-$target"
    New-Item -ItemType Directory -Path $folder -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $folder 'README.md') -Value 'stand-in' -Encoding Ascii
    if ($BinarySource) {
        Copy-Item -LiteralPath $BinarySource -Destination (Join-Path $folder 'cargo-linda.exe')
    }
    $archive = Join-Path $workspace "${Name}.zip"
    Compress-Archive -LiteralPath $folder -DestinationPath $archive -Force
    if ($WithChecksum) {
        $digest = if ($WrongChecksum) {
            '0' * 64
        } else {
            (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
        }
        [IO.File]::WriteAllText("${archive}.sha256", "$digest  ${Name}.zip`n")
    }
    return $archive
}

function Invoke-Case {
    param([string] $Name, [string] $Archive, [string[]] $Expected)

    $output = & $installer -ArchivePath $Archive -InstallDir (Join-Path $workspace 'installed') -NoPathUpdate *>&1
    $code = $LASTEXITCODE
    if ($code -eq 0) {
        Write-Host "FAIL ${Name}: the installer accepted a bad archive"
        $script:failures++
        return
    }
    $text = ($output | Out-String)
    foreach ($needle in $Expected) {
        if ($text -notlike "*$needle*") {
            Write-Host "FAIL ${Name}: the message does not mention '$needle'"
            Write-Host $text
            $script:failures++
            return
        }
    }
    Write-Host "ok   ${Name} (exit $code)"
}

New-Item -ItemType Directory -Path $workspace -Force | Out-Null

# 1. An archive that is not there.
$missing = Join-Path $workspace 'no-such-archive.zip'
$output = & $installer -ArchivePath $missing -InstallDir (Join-Path $workspace 'installed') -NoPathUpdate *>&1
if ($LASTEXITCODE -eq 0) {
    Write-Host 'FAIL missing archive: the installer accepted a path that does not exist'
    $failures++
} else {
    Write-Host "ok   missing archive (exit $LASTEXITCODE)"
}

# 2. An archive with no checksum beside it.
$noChecksum = New-Archive -Name 'no-checksum' -BinarySource $null
Invoke-Case -Name 'archive without a checksum' -Archive $noChecksum -Expected @('no checksum')

# 3. An archive whose checksum does not match.
$wrong = New-Archive -Name 'wrong-checksum' -BinarySource $null -WithChecksum -WrongChecksum
Invoke-Case -Name 'wrong checksum' -Archive $wrong -Expected @('SHA-256 mismatch')

# 4. A verified archive that does not contain the binary.
$empty = New-Archive -Name 'without-binary' -BinarySource $null -WithChecksum
Invoke-Case -Name 'archive without cargo-linda.exe' -Archive $empty -Expected @('cargo-linda.exe')

# 5. A verified archive with a binary that answers `--version`: the installer
#    copies it, runs it and reports success. `pwsh` stands in for the real
#    binary here because it exits 0 for `--version`.
$standIn = (Get-Command pwsh -ErrorAction SilentlyContinue).Source
if ($standIn) {
    $good = New-Archive -Name 'good' -BinarySource $standIn -WithChecksum
    $installDir = Join-Path $workspace 'installed'
    $output = & $installer -ArchivePath $good -InstallDir $installDir -NoPathUpdate *>&1
    $code = $LASTEXITCODE
    $installed = Join-Path $installDir 'cargo-linda.exe'
    if ($code -ne 0) {
        Write-Host "FAIL valid archive: the installer failed with exit $code"
        Write-Host ($output | Out-String)
        $failures++
    } elseif (-not (Test-Path -LiteralPath $installed)) {
        Write-Host "FAIL valid archive: nothing was installed at $installed"
        $failures++
    } else {
        Write-Host 'ok   valid archive installs the binary and runs it'
    }
} else {
    Write-Host 'skip valid archive: no pwsh to stand in for the binary'
}

Remove-Item -LiteralPath $workspace -Recurse -Force -ErrorAction SilentlyContinue

if ($failures -gt 0) {
    Write-Host "install-release smoke: $failures failure(s)"
    exit 1
}
Write-Host 'install-release smoke: every case behaved as expected'
