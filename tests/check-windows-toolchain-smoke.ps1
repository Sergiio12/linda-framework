# Smoke tests for `tools/check-windows-toolchain.ps1`.
#
# The checker is run as a child PowerShell process over a fake toolchain tree:
# a `link.exe` on PATH, a toolset `lib\x64` and a Windows SDK `ucrt\x64` plus
# `um\x64`, all under a temporary directory. That makes every outcome
# reproducible - a complete `LIB` passes, a missing `msvcrt.lib` fails naming
# the file, an empty `LIB` fails - without a Visual Studio installation and
# without touching the real environment.
$ErrorActionPreference = 'Stop'

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$checkerPath = Join-Path $repositoryRoot 'tools/check-windows-toolchain.ps1'
if (-not (Test-Path -LiteralPath $checkerPath)) {
    throw "The toolchain checker is missing: $checkerPath"
}

# The host that is running this file, so the child process is the same shell.
$shellPath = (Get-Process -Id $PID).Path
$currentStage = 'building the fake toolchain'

# `C:\Users\...\Temp\linda-toolchain-<random>` with the layout a real install has.
$fixture = Join-Path ([System.IO.Path]::GetTempPath()) ('linda-toolchain-' + [System.Guid]::NewGuid().ToString('N'))
$toolsetBin = Join-Path $fixture 'VC\Tools\MSVC\14.99.0\bin\HostX64\x64'
$toolsetLib = Join-Path $fixture 'VC\Tools\MSVC\14.99.0\lib\x64'
$ucrtLib = Join-Path $fixture 'Windows Kits\10\Lib\10.99.0.0\ucrt\x64'
$umLib = Join-Path $fixture 'Windows Kits\10\Lib\10.99.0.0\um\x64'

$ToolsetLibraries = @('msvcrt.lib', 'vcruntime.lib', 'oldnames.lib')
$UcrtLibraries = @('libucrt.lib', 'ucrt.lib')
$UmLibraries = @('kernel32.lib', 'userenv.lib', 'ws2_32.lib', 'ntdll.lib', 'dbghelp.lib')

function New-FixtureFile([string]$Path) {
    $directory = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $directory)) {
        New-Item -ItemType Directory -Path $directory -Force | Out-Null
    }
    New-Item -ItemType File -Path $Path -Force | Out-Null
}

function Reset-Fixture {
    foreach ($name in $ToolsetLibraries) { New-FixtureFile (Join-Path $toolsetLib $name) }
    foreach ($name in $UcrtLibraries) { New-FixtureFile (Join-Path $ucrtLib $name) }
    foreach ($name in $UmLibraries) { New-FixtureFile (Join-Path $umLib $name) }
}

function Invoke-Checker {
    param([string]$LibPath)

    $previousLib = $env:LIB
    $previousPath = $env:PATH
    try {
        $env:LIB = $LibPath
        $env:PATH = "$toolsetBin;$previousPath"
        $output = & $shellPath -NoProfile -ExecutionPolicy Bypass -File $checkerPath -Architecture x64 -NoSearch 2>&1 | Out-String
        return @{ ExitCode = $LASTEXITCODE; Output = $output }
    } finally {
        $env:LIB = $previousLib
        $env:PATH = $previousPath
    }
}

function Assert-Checker {
    param(
        [string]$Stage,
        [string]$ExpectedOutput,
        [int]$ExpectedExitCode,
        [string]$LibPath
    )

    $script:currentStage = $Stage
    $result = Invoke-Checker -LibPath $LibPath
    if ($result.ExitCode -ne $ExpectedExitCode) {
        throw ("stage '{0}': expected exit code {1}, got {2}. Output: {3}" -f $Stage, $ExpectedExitCode, $result.ExitCode, $result.Output.Trim())
    }
    if ($ExpectedOutput -and ($result.Output -notmatch [regex]::Escape($ExpectedOutput))) {
        throw ("stage '{0}': output does not mention '{1}'. Output: {2}" -f $Stage, $ExpectedOutput, $result.Output.Trim())
    }
}

try {
    Reset-Fixture
    New-FixtureFile (Join-Path $toolsetBin 'link.exe')
    $completeLib = @($toolsetLib, $ucrtLib, $umLib) -join ';'

    # 1. Everything reachable: the checker reports success.
    Assert-Checker -Stage 'a complete LIB passes' -ExpectedOutput 'resolves every library' -ExpectedExitCode 0 -LibPath $completeLib

    # 2. The motivating failure: `msvcrt.lib` is out of reach and the report names it.
    Remove-Item -LiteralPath (Join-Path $toolsetLib 'msvcrt.lib') -Force
    Assert-Checker -Stage 'a missing msvcrt.lib fails' -ExpectedOutput 'msvcrt.lib' -ExpectedExitCode 1 -LibPath $completeLib
    Reset-Fixture

    # 3. A LIB that does not cover the SDK fails on the Win32 import libraries.
    Assert-Checker -Stage 'a LIB without the SDK fails' -ExpectedOutput 'kernel32.lib' -ExpectedExitCode 1 -LibPath $toolsetLib

    # 4. No LIB at all is reported as such instead of as nine missing files.
    Assert-Checker -Stage 'an empty LIB fails' -ExpectedOutput 'LIB is empty' -ExpectedExitCode 1 -LibPath ''

    Write-Host 'check-windows-toolchain.ps1 smoke tests passed.'
} catch {
    $message = "Toolchain checker smoke test failed during '$currentStage': $($_.Exception.Message)"
    $escapedMessage = $message.Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
    Write-Output "::error file=tests/check-windows-toolchain-smoke.ps1,title=Toolchain checker smoke test::$escapedMessage"
    throw $message
} finally {
    if (Test-Path -LiteralPath $fixture) {
        Remove-Item -LiteralPath $fixture -Recurse -Force -ErrorAction SilentlyContinue
    }
}
