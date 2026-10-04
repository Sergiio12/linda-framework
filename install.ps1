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

$rustcVersion = (& rustc --version).Trim()
if ($rustcVersion -match '-(nightly|beta|dev|rc)(\.|\b)') {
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
