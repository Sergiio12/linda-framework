#!/usr/bin/env sh
set -eu

fail() {
  printf '%s\n' "install.sh: $*" >&2
  exit 1
}

command -v rustc >/dev/null 2>&1 || fail "rustc not found; install Rust from https://rustup.rs"
command -v cargo >/dev/null 2>&1 || fail "cargo not found; install the Rust toolchain from https://rustup.rs"
command -v cc >/dev/null 2>&1 || fail 'a C compiler (cc) is required for the optional SQLite adapter'

rustc_version="$(rustc --version)"
case "$rustc_version" in
  "rustc "*) rustc_release="${rustc_version#rustc }" ;;
  *) fail "could not parse rustc version: $rustc_version" ;;
esac
rustc_release="${rustc_release%% *}"
case "$rustc_release" in
  *-*) fail "stable Rust is required; found $rustc_version" ;;
esac
rustc_major="${rustc_release%%.*}"
rustc_remainder="${rustc_release#*.}"
case "$rustc_remainder" in
  *.*)
    rustc_minor="${rustc_remainder%%.*}"
    rustc_patch="${rustc_remainder#*.}"
    ;;
  *) fail "could not parse rustc version: $rustc_version" ;;
esac
for version_component in "$rustc_major" "$rustc_minor" "$rustc_patch"; do
  case "$version_component" in
    ''|*[!0-9]*) fail "could not parse rustc version: $rustc_version" ;;
  esac
done
if [ "$rustc_major" -lt 1 ] || {
  [ "$rustc_major" -eq 1 ] && [ "$rustc_minor" -lt 88 ]
}; then
  fail "Rust 1.88 or newer on stable is required; found $rustc_version"
fi

printf 'Using %s\n' "$rustc_version"
printf '%s\n' 'Checking formatting…'
cargo fmt --all -- --check
printf '%s\n' 'Checking workspace…'
cargo check --workspace
printf '%s\n' 'Checking optional facade and SQLx features…'
cargo check -p linda --all-features
cargo check -p linda-starter-data --features sqlx
printf '%s\n' 'Running workspace tests…'
cargo test --workspace
# La demo es un consumidor con su propio workspace: fuera de `--workspace`.
cargo test --manifest-path examples/taller/Cargo.toml
cargo test -p linda-starter-data --features sqlx
printf '%s\n' 'Running Clippy…'
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p linda-starter-data --features sqlx --all-targets -- -D warnings
if command -v cargo-expand >/dev/null 2>&1; then
  printf '%s\n' 'Inspecting Nexo Taller macro expansion…'
  cargo expand --manifest-path examples/taller/Cargo.toml --bin nexo-taller >/dev/null
else
  printf '%s\n' 'cargo-expand not installed; skipping optional macro-expansion inspection.'
fi
printf '%s\n' 'Installing cargo-linda…'
cargo install --path crates/linda-cli --force
printf '%s\n' 'Building Nexo Taller demo…'
cargo build --release --manifest-path examples/taller/Cargo.toml

printf '%s\n' 'Linda is installed. Prepare Nexo Taller before starting it:'
printf '%s\n' '  npm ci --prefix examples/taller/frontend'
printf '%s\n' '  npm run build --prefix examples/taller/frontend'
printf '%s\n' '  Set LINDA_WORKSHOP__ADMIN_TOKEN to your own random secret (at least 32 bytes). See examples/taller/README.md.'
printf '%s\n' '  cargo run --release --manifest-path examples/taller/Cargo.toml'
printf '%s\n' 'Or scaffold a Clean Architecture project with:'
printf '%s\n' '  cargo linda new my-service --architecture clean --db postgres --with-env --dbeaver --agents'
printf '%s\n' '  cargo linda doctor'
