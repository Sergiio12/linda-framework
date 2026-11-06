# Installs Linda on Windows: validates the toolchain, runs the workspace gates,
# installs `cargo-linda`, and builds the Nexo Taller demo. Pass
# `-SkipToolchainCheck` (or set `LINDA_SKIP_TOOLCHAIN_CHECK=1`) to skip the MSVC
# preflight (tools/check-windows-toolchain.ps1), which is what the smoke tests do:
# they simulate the compiler and do not need a linker (see docs/windows.md).
param(
    [switch]$SkipToolchainCheck
)

$ErrorActionPreference = 'Stop'

function Invoke-Cargo {
    $cargoArguments = @($args)
    & cargo @cargoArguments
    if ($LASTEXITCODE -ne 0) {
        throw "cargo $($cargoArguments -join ' ') failed with exit code $LASTEXITCODE"
    }
}

if (-not (Get-Command rustc -ErrorAction SilentlyContinue)) {
    throw 'rustc not found. Install Rust from https://rustup.rs and reopen PowerShell.'
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'cargo not found. Install the Rust toolchain from https://rustup.rs and reopen PowerShell.'
}
# On Windows `cargo` links with MSVC. `tools/check-windows-toolchain.ps1` makes the
# selection `rustc` makes (the PATH and LIB of a Developer prompt when there is
# one, the newest Visual Studio installation otherwise) and checks that every
# library the linker needs is there. A missing component is therefore reported
# here, with the command that installs it, instead of as an `LNK1104` halfway
# through a build. It works from any PowerShell; no Developer prompt is needed.
$SkipToolchain = $SkipToolchainCheck -or ($env:LINDA_SKIP_TOOLCHAIN_CHECK -eq '1')
if ($env:OS -eq 'Windows_NT') {
    if (-not $SkipToolchain) {
        $ToolchainChecker = Join-Path $PSScriptRoot 'tools\check-windows-toolchain.ps1'
        $ToolchainExitCode = 0
        try {
            & $ToolchainChecker -ToolchainOnly
            $ToolchainExitCode = $LASTEXITCODE
        } catch {
            # A checker that cannot run must not block the installer: cargo
            # reports any real problem by itself.
            Write-Warning "The toolchain check could not run ($($_.Exception.Message)); continuing."
        }
        if ($null -ne $ToolchainExitCode -and $ToolchainExitCode -ne 0) {
            throw 'The MSVC toolchain check failed: the lines above say what is missing and how to install it. docs/windows.md has the full guide.'
        }
    }
} elseif (-not (Get-Command cl.exe -ErrorAction SilentlyContinue) -and
    -not (Get-Command cc -ErrorAction SilentlyContinue)) {
    throw 'A C compiler (cc) is required for the optional SQLite adapter.'
}

$rustcVersion = (& rustc --version).Trim()
if ($rustcVersion -match '^rustc\s+\d+\.\d+\.\d+-') {
    throw "Stable Rust is required; found '$rustcVersion'. Install the stable toolchain from https://rustup.rs."
}
if ($rustcVersion -match '^rustc\s+(\d+)\.(\d+)\.(\d+)') {
    $rustcMajor = [int]$Matches[1]
    $rustcMinor = [int]$Matches[2]
} else {
    throw "Could not parse rustc version '$rustcVersion'."
}
if ($rustcMajor -lt 1 -or ($rustcMajor -eq 1 -and $rustcMinor -lt 88)) {
    throw "Rust 1.88 or newer on stable is required; found '$rustcVersion'."
}

Write-Host "Using $rustcVersion"
Write-Host 'Checking formatting...'
Invoke-Cargo fmt --all '--' --check
Write-Host 'Checking workspace...'
Invoke-Cargo check --workspace
Write-Host 'Checking optional facade and SQLx features...'
Invoke-Cargo check -p linda --all-features
Invoke-Cargo check -p linda-starter-data --features sqlx
Write-Host 'Running workspace tests...'
Invoke-Cargo test --workspace
Invoke-Cargo test -p linda-starter-data --features sqlx
# La demo es un consumidor con su propio workspace: ni `--workspace` ni `--all`
# la alcanzan, asi que se pide aparte.
Write-Host 'Checking the Nexo Taller demo...'
Invoke-Cargo fmt --manifest-path examples/taller/Cargo.toml '--' --check
Invoke-Cargo test --manifest-path examples/taller/Cargo.toml
Write-Host 'Running Clippy...'
Invoke-Cargo clippy --workspace --all-targets '--' -D warnings
Invoke-Cargo clippy -p linda-starter-data --features sqlx --all-targets '--' -D warnings
if (Get-Command cargo-expand -ErrorAction SilentlyContinue) {
    Write-Host 'Inspecting Nexo Taller macro expansion...'
    Invoke-Cargo expand --manifest-path examples/taller/Cargo.toml --bin nexo-taller | Out-Null
} else {
    Write-Host 'cargo-expand not installed; skipping optional macro-expansion inspection.'
}
Write-Host 'Installing cargo-linda...'
Invoke-Cargo install --path crates/linda-cli --force
Write-Host 'Building Nexo Taller demo...'
Invoke-Cargo build --release --manifest-path examples/taller/Cargo.toml
Write-Host 'Linda is installed. Prepare Nexo Taller before starting it:'
Write-Host '  npm ci --prefix examples/taller/frontend'
Write-Host '  npm run build --prefix examples/taller/frontend'
Write-Host '  Set LINDA_WORKSHOP__ADMIN_TOKEN to your own random secret (at least 32 bytes). See examples/taller/README.md.'
Write-Host '  cargo run --release --manifest-path examples/taller/Cargo.toml'
Write-Host 'Or scaffold a Clean Architecture project with:'
Write-Host '  cargo linda new my-service --architecture clean --db postgres --with-env --dbeaver --agents'
Write-Host '  cargo linda doctor'
