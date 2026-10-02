#!/usr/bin/env sh
set -eu

fail() {
  printf '%s\n' "install.sh: $*" >&2
  exit 1
}

command -v rustc >/dev/null 2>&1 || fail "rustc not found; install Rust from https://rustup.rs"
command -v cargo >/dev/null 2>&1 || fail "cargo not found; install the Rust toolchain from https://rustup.rs"
command -v cc >/dev/null 2>&1 || fail "a C compiler (`cc`) is required for the optional SQLite adapter"

printf 'Using %s\n' "$(rustc --version)"
printf '%s\n' 'Checking formatting…'
cargo fmt --all -- --check
printf '%s\n' 'Checking workspace…'
cargo check --workspace
printf '%s\n' 'Checking optional facade and SQLx features…'
cargo check -p linda --all-features
cargo check -p linda-starter-data --features sqlx
printf '%s\n' 'Running workspace tests…'
cargo test --workspace
cargo test -p linda-starter-data --features sqlx
printf '%s\n' 'Running Clippy…'
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p linda-starter-data --features sqlx --all-targets -- -D warnings
if command -v cargo-expand >/dev/null 2>&1; then
  printf '%s\n' 'Inspecting Petclinic macro expansion…'
  cargo expand --manifest-path examples/petclinic-rust/Cargo.toml --bin petclinic-rust >/dev/null
else
  printf '%s\n' 'cargo-expand not installed; skipping optional macro-expansion inspection.'
fi
printf '%s\n' 'Installing cargo-linda…'
cargo install --path crates/linda-cli --force
printf '%s\n' 'Building Petclinic demo…'
cargo build --release --manifest-path examples/petclinic-rust/Cargo.toml

printf '%s\n' 'Linda is installed. Start the demo with:'
printf '%s\n' '  cargo run --release --manifest-path examples/petclinic-rust/Cargo.toml'
