$ErrorActionPreference = 'Stop'

# This test simulates the compiler and never links anything, so the MSVC
# preflight of `install.ps1` (it runs `tools/check-windows-toolchain.ps1`) is
# skipped: `tests/check-windows-toolchain-smoke.ps1` covers the checker over a
# fake machine instead.
$env:LINDA_SKIP_TOOLCHAIN_CHECK = '1'

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$installerPath = Join-Path $repositoryRoot 'install.ps1'
$global:MockCargoCalls = [System.Collections.Generic.List[string]]::new()
$global:MockRustcVersion = 'rustc 1.88.0 (abc123 2024-10-15)'
$global:MockCargoExitCode = 0
$global:LASTEXITCODE = 0
$currentStage = 'stable toolchain installation flow'

function global:rustc {
    $global:LASTEXITCODE = 0
    return $global:MockRustcVersion
}

function global:cargo {
    $global:MockCargoCalls.Add(($args -join ' '))
    Set-Variable -Scope 1 -Name LASTEXITCODE -Value $global:MockCargoExitCode
}

function global:cc { }

function Assert-InstallerRejectsRustVersion {
    param(
        [string]$Version,
        [string]$ExpectedMessage
    )

    $global:MockCargoCalls.Clear()
    $global:MockRustcVersion = $Version
    $rejected = $false
    $errorMessage = ''
    try {
        . $installerPath
    } catch {
        $rejected = $true
        $errorMessage = $_.Exception.Message
    }

    if (-not $rejected) {
        throw "install.ps1 unexpectedly accepted '$Version'."
    }
    if ($errorMessage -notmatch [regex]::Escape($ExpectedMessage)) {
        throw "install.ps1 rejected '$Version' for the wrong reason: $errorMessage"
    }
    if ($global:MockCargoCalls.Count -ne 0) {
        throw "install.ps1 invoked Cargo before rejecting '$Version'."
    }
}

Push-Location $repositoryRoot
try {
    . $installerPath

    $requiredCalls = @(
        'fmt --all -- --check',
        'check --workspace',
        'check -p linda --all-features',
        'check -p linda-starter-data --features sqlx',
        'test --workspace',
        'test --manifest-path examples/taller/Cargo.toml',
        'test -p linda-starter-data --features sqlx',
        'clippy --workspace --all-targets -- -D warnings',
        'clippy -p linda-starter-data --features sqlx --all-targets -- -D warnings',
        'install --path crates/linda-cli --force',
        'build --release --manifest-path examples/taller/Cargo.toml'
    )
    foreach ($requiredCall in $requiredCalls) {
        if (-not $global:MockCargoCalls.Contains($requiredCall)) {
            $recordedCalls = $global:MockCargoCalls -join '; '
            throw "install.ps1 did not invoke the expected command: cargo $requiredCall; recorded: $recordedCalls"
        }
    }

    $currentStage = 'rejecting an old stable toolchain'
    Assert-InstallerRejectsRustVersion -Version 'rustc 1.87.0 (abc123 2024-10-15)' -ExpectedMessage 'Rust 1.88 or newer'

    $currentStage = 'rejecting a nightly toolchain'
    Assert-InstallerRejectsRustVersion -Version 'rustc 1.88.0-nightly (abc123 2024-10-15)' -ExpectedMessage 'Stable Rust is required'

    $currentStage = 'rejecting an unrecognized prerelease toolchain'
    Assert-InstallerRejectsRustVersion -Version 'rustc 1.88.0-custom (abc123 2024-10-15)' -ExpectedMessage 'Stable Rust is required'

    Write-Host 'install.ps1 smoke tests passed.'
} catch {
    $message = "PowerShell installer smoke test failed during '${currentStage}': $($_.Exception.Message)"
    $escapedMessage = $message.Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
    Write-Output "::error file=tests/install-smoke.ps1,title=PowerShell installer smoke test::$escapedMessage"
    throw $message
} finally {
    Pop-Location
}
# An explicit success exit: the cases above deliberately exercise installer
# failure paths whose child processes leave a non-zero $LASTEXITCODE behind --
# callers must not inherit it.
exit 0
