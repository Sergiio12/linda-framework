# Installs Linda on Windows: validates the toolchain, runs the workspace gates,
# installs `cargo-linda`, and builds the Petclinic demo. Pass
# `-SkipToolchainCheck` (or set `LINDA_SKIP_TOOLCHAIN_CHECK=1`) to skip the MSVC
# preflight, which is what the smoke tests do: they simulate the compiler and do
# not need a linker (see docs/windows.md).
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
if (-not (Get-Command cl.exe -ErrorAction SilentlyContinue) -and
    -not (Get-Command cc -ErrorAction SilentlyContinue)) {
    throw 'A C compiler (Visual Studio Build Tools or cc) is required for the optional SQLite adapter.'
}

# `cargo` links with `link.exe`, which reads the libraries it needs from `LIB`;
# a toolset or SDK that was uninstalled leaves the build failing on a `LNK1104`
# for a library that has nothing to do with this workspace. Catch that here,
# where the message can say what to install, instead of in the middle of a build.
function Test-LibraryGroup([string[]]$Names) {
    foreach ($Name in $Names) {
        if ($FoundLibraries -contains $Name) {
            return $true
        }
    }
    return $false
}

$FoundLibraries = @()
$SkipLibraries = $SkipToolchainCheck -or ($env:LINDA_SKIP_TOOLCHAIN_CHECK -eq '1')
if (-not $SkipLibraries -and $env:LIB) {
    foreach ($LibraryDirectory in ($env:LIB -split ';')) {
        $LibraryDirectory = $LibraryDirectory.Trim()
        if ($LibraryDirectory -and (Test-Path -LiteralPath $LibraryDirectory -PathType Container)) {
            $FoundLibraries += @(Get-ChildItem -LiteralPath $LibraryDirectory -Filter '*.lib' -File -ErrorAction SilentlyContinue |
                Select-Object -ExpandProperty Name)
        }
    }
}

if ($env:OS -eq 'Windows_NT' -and -not $SkipLibraries) {
    if (-not (Get-Command link.exe -ErrorAction SilentlyContinue)) {
        throw 'link.exe not found. Run the installer from a "Developer Command Prompt for VS" (run vcvarsall.bat or VsDevCmd.bat first); see docs/windows.md.'
    }
    $LibraryGroups = @(
        @{ Names = @('msvcrt.lib'); Label = 'the C runtime' },
        @{ Names = @('vcruntime.lib'); Label = 'the VC runtime' },
        @{ Names = @('libucrt.lib', 'ucrt.lib'); Label = 'the universal CRT' },
        @{ Names = @('kernel32.lib'); Label = 'the Win32 import libraries' }
    )
    $MissingGroups = @($LibraryGroups | Where-Object { -not (Test-LibraryGroup $_.Names) })
    if ($MissingGroups.Count -gt 0) {
        $MissingLabels = ($MissingGroups | ForEach-Object { '{0} ({1})' -f $_.Label, ($_.Names -join ' or ') }) -join ', '
        throw "Missing from the LIB path: $MissingLabels. Nothing links without them (LNK1104: cannot open file 'msvcrt.lib'). Run tools/check-windows-toolchain.ps1 and read docs/windows.md."
    }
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
Write-Host 'Checking formatting…'
Invoke-Cargo fmt --all '--' --check
Write-Host 'Checking workspace…'
Invoke-Cargo check --workspace
Write-Host 'Checking optional facade and SQLx features…'
Invoke-Cargo check -p linda --all-features
Invoke-Cargo check -p linda-starter-data --features sqlx
Write-Host 'Running workspace tests…'
Invoke-Cargo test --workspace
Invoke-Cargo test -p linda-starter-data --features sqlx
Write-Host 'Running Clippy…'
Invoke-Cargo clippy --workspace --all-targets '--' -D warnings
Invoke-Cargo clippy -p linda-starter-data --features sqlx --all-targets '--' -D warnings
if (Get-Command cargo-expand -ErrorAction SilentlyContinue) {
    Write-Host 'Inspecting Petclinic macro expansion…'
    Invoke-Cargo expand --manifest-path examples/petclinic-rust/Cargo.toml --bin petclinic-rust | Out-Null
} else {
    Write-Host 'cargo-expand not installed; skipping optional macro-expansion inspection.'
}
Write-Host 'Installing cargo-linda…'
Invoke-Cargo install --path crates/linda-cli --force
Write-Host 'Building Petclinic demo…'
Invoke-Cargo build --release --manifest-path examples/petclinic-rust/Cargo.toml
Write-Host 'Linda is installed. Start the demo with:'
Write-Host '  cargo run --release --manifest-path examples/petclinic-rust/Cargo.toml'
