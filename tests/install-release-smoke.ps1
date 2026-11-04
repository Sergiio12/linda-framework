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

# In CI, every failure also becomes a workflow annotation, so the failing case
# and the installer's actual message show up next to the red step instead of
# only inside a log nobody re-reads.
function Write-CiError {
    param([string] $Title, [string] $Message)
    if ($env:GITHUB_ACTIONS -eq 'true') {
        $safe = $Message -replace '%', '%25' -replace '\r?\n', '%0D'
        Write-Output "::error title=$Title::$safe"
    }
}

$installer = Join-Path $PSScriptRoot '..\install-release.ps1'
if (-not (Test-Path -LiteralPath $installer)) {
    [Console]::Error.WriteLine("install-release-smoke.ps1: no installer at $installer")
    exit 1
}

$workspace = Join-Path ([IO.Path]::GetTempPath()) ('linda-smoke-' + [Guid]::NewGuid().ToString('N'))
$target = 'x86_64-pc-windows-msvc'
$failures = 0
# Any accidental network access must fail even when the host has internet.
function Invoke-RestMethod { throw 'network access forbidden in offline smoke tests' }
function Invoke-WebRequest { throw 'network access forbidden in offline smoke tests' }

function New-Archive {
    param([string] $Name, [string] $BinarySource, [switch] $WithChecksum, [switch] $WrongChecksum)

    $folder = Join-Path $workspace "linda-9.9.9-$target"
    if (Test-Path -LiteralPath $folder) {
        Remove-Item -LiteralPath $folder -Recurse -Force
    }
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
        Write-CiError "smoke:${Name}" "the installer accepted a bad archive (exit 0)"
        $script:failures++
        return
    }
    $text = ($output | Out-String)
    foreach ($needle in $Expected) {
        if ($text -notlike "*$needle*") {
            Write-Host "FAIL ${Name}: the message does not mention '$needle'"
            Write-Host $text
            Write-CiError "smoke:${Name}" ("the message does not mention '{0}'; installer said: {1}" -f $needle, ($text -replace "\r?\n", ' | '))
            $script:failures++
            return
        }
    }
    Write-Host "ok   ${Name} (exit $code)"
}

New-Item -ItemType Directory -Path $workspace -Force | Out-Null

try {
    # 1. An archive that is not there.
    $missing = Join-Path $workspace 'no-such-archive.zip'
    $output = & $installer -ArchivePath $missing -InstallDir (Join-Path $workspace 'installed') -NoPathUpdate *>&1
    if ($LASTEXITCODE -eq 0) {
        Write-Host 'FAIL missing archive: the installer accepted a path that does not exist'
        Write-CiError 'smoke:missing-archive' 'the installer accepted a path that does not exist'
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

    # A malformed checksum is not treated as a valid digest.
    $malformed = New-Archive -Name 'malformed' -BinarySource $null -WithChecksum
    [IO.File]::WriteAllText("${malformed}.sha256", 'not-a-sha256')
    Invoke-Case -Name 'malformed checksum' -Archive $malformed -Expected @('invalid SHA-256')

    # 4. A verified archive that does not contain the binary.
    $empty = New-Archive -Name 'without-binary' -BinarySource $null -WithChecksum
    Invoke-Case -Name 'archive without cargo-linda.exe' -Archive $empty -Expected @('cargo-linda.exe')

    # Multiple candidate executables are ambiguous, even with a valid archive hash.
    $duplicateFolder = Join-Path $workspace 'duplicates'
    foreach ($name in @('one', 'two')) {
        $directory = Join-Path $duplicateFolder $name
        New-Item -ItemType Directory -Path $directory -Force | Out-Null
        [IO.File]::WriteAllText((Join-Path $directory 'cargo-linda.exe'), 'not executable')
    }
    $duplicateArchive = Join-Path $workspace 'duplicates.zip'
    Compress-Archive -LiteralPath $duplicateFolder -DestinationPath $duplicateArchive
    $digest = (Get-FileHash -LiteralPath $duplicateArchive -Algorithm SHA256).Hash
    [IO.File]::WriteAllText("${duplicateArchive}.sha256", $digest)
    Invoke-Case -Name 'duplicate binaries' -Archive $duplicateArchive -Expected @('multiple cargo-linda.exe')

    # 5. A foreign executable with a valid checksum must not replace an installation.
    $standIn = (Get-Command pwsh -ErrorAction SilentlyContinue).Source
    if ($standIn) {
        $foreign = New-Archive -Name 'foreign' -BinarySource $standIn -WithChecksum
        $installDir = Join-Path $workspace 'installed'
        New-Item -ItemType Directory -Path $installDir -Force | Out-Null
        $installed = Join-Path $installDir 'cargo-linda.exe'
        [IO.File]::WriteAllText($installed, 'existing-installation')
        Invoke-Case -Name 'foreign binary' -Archive $foreign -Expected @('binary')
        if ([IO.File]::ReadAllText($installed) -ne 'existing-installation') {
            Write-Host 'FAIL foreign binary: existing installation was overwritten'
            Write-CiError 'smoke:foreign-binary' 'existing installation was overwritten'
            $failures++
        } else {
            Write-Host 'ok   existing installation preserved'
        }
    } else {
        Write-Host 'skip foreign binary: no pwsh available'
    }
} catch {
    Write-Host "FAIL unexpected exception: $($_.Exception.Message)"
    Write-Host "at $($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber)"
    Write-CiError 'smoke:exception' ("unexpected exception at {0}:{1} - {2}" -f $_.InvocationInfo.ScriptName, $_.InvocationInfo.ScriptLineNumber, $_.Exception.Message)
    $failures++
}

Remove-Item -LiteralPath $workspace -Recurse -Force -ErrorAction SilentlyContinue

if ($failures -gt 0) {
    Write-Host "install-release smoke: $failures failure(s)"
    Write-CiError 'smoke:summary' "$failures failure(s); see the annotations and the step log above"
    exit 1
}
Write-Host 'install-release smoke: every case behaved as expected'
# An explicit success exit: the cases above deliberately run the installer
# against bad archives, and those child processes leave a non-zero
# $LASTEXITCODE behind -- callers must not inherit it.
exit 0
