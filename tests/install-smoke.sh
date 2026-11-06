#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
temporary_directory="$(mktemp -d)"
trap 'rm -rf "$temporary_directory"' EXIT

fake_bin="$temporary_directory/bin"
mkdir -p "$fake_bin"
cat > "$fake_bin/rustc" <<'SH'
#!/bin/sh
if [ "${1:-}" = "--version" ]; then
  printf '%s\n' "$MOCK_RUSTC_VERSION"
  exit 0
fi
exit 2
SH
cat > "$fake_bin/cargo" <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$MOCK_CARGO_LOG"
exit "${MOCK_CARGO_EXIT:-0}"
SH
cat > "$fake_bin/cc" <<'SH'
#!/bin/sh
exit 0
SH
chmod +x "$fake_bin/rustc" "$fake_bin/cargo" "$fake_bin/cc"

cargo_log="$temporary_directory/cargo.log"
installer_output="$temporary_directory/install.out"
: > "$cargo_log"

MOCK_RUSTC_VERSION='rustc 1.88.0 (abc123 2024-10-15)' \
  MOCK_CARGO_LOG="$cargo_log" \
  PATH="$fake_bin" \
  /bin/sh "$repo_root/install.sh" > "$installer_output"

for expected in \
  'fmt --all -- --check' \
  'check --workspace' \
  'check -p linda --all-features' \
  'check -p linda-starter-data --features sqlx' \
  'test --workspace' \
  'test --manifest-path examples/taller/Cargo.toml' \
  'test -p linda-starter-data --features sqlx' \
  'clippy --workspace --all-targets -- -D warnings' \
  'clippy -p linda-starter-data --features sqlx --all-targets -- -D warnings' \
  'install --path crates/linda-cli --force' \
  'build --release --manifest-path examples/taller/Cargo.toml'; do
  if ! grep -Fqx -- "$expected" "$cargo_log"; then
    printf 'install.sh did not invoke the expected command: %s\n' "$expected" >&2
    cat "$cargo_log" >&2
    exit 1
  fi
done

grep -Fq 'cargo-expand not installed; skipping optional macro-expansion inspection.' "$installer_output"

: > "$cargo_log"
if MOCK_RUSTC_VERSION='rustc 1.87.0 (abc123 2024-10-15)' \
  MOCK_CARGO_LOG="$cargo_log" \
  PATH="$fake_bin" \
  /bin/sh "$repo_root/install.sh" > "$installer_output" 2>&1; then
  printf '%s\n' 'install.sh unexpectedly accepted Rust 1.87.' >&2
  exit 1
fi
grep -Fq 'Rust 1.88 or newer' "$installer_output"
if [ -s "$cargo_log" ]; then
  printf '%s\n' 'install.sh ran Cargo before rejecting an old toolchain.' >&2
  cat "$cargo_log" >&2
  exit 1
fi

if MOCK_RUSTC_VERSION='rustc 1.88.0-nightly (abc123 2024-10-15)' \
  MOCK_CARGO_LOG="$cargo_log" \
  PATH="$fake_bin" \
  /bin/sh "$repo_root/install.sh" > "$installer_output" 2>&1; then
  printf '%s\n' 'install.sh unexpectedly accepted a nightly toolchain.' >&2
  exit 1
fi
grep -Fq 'stable Rust' "$installer_output"
if [ -s "$cargo_log" ]; then
  printf '%s\n' 'install.sh ran Cargo before rejecting a nightly toolchain.' >&2
  cat "$cargo_log" >&2
  exit 1
fi

fake_bin_without_cc="$temporary_directory/bin-without-cc"
mkdir -p "$fake_bin_without_cc"
cp "$fake_bin/rustc" "$fake_bin/cargo" "$fake_bin_without_cc/"
: > "$cargo_log"
if MOCK_RUSTC_VERSION='rustc 1.88.0 (abc123 2024-10-15)' \
  MOCK_CARGO_LOG="$cargo_log" \
  PATH="$fake_bin_without_cc" \
  /bin/sh "$repo_root/install.sh" > "$installer_output" 2>&1; then
  printf '%s\n' 'install.sh unexpectedly accepted a missing C compiler.' >&2
  exit 1
fi
grep -Fq 'C compiler (cc) is required' "$installer_output"
if [ -s "$cargo_log" ]; then
  printf '%s\n' 'install.sh ran Cargo before rejecting a missing C compiler.' >&2
  cat "$cargo_log" >&2
  exit 1
fi

: > "$cargo_log"
if MOCK_RUSTC_VERSION='rustc 1.88.0 (abc123 2024-10-15)' \
  MOCK_CARGO_LOG="$cargo_log" \
  MOCK_CARGO_EXIT=23 \
  PATH="$fake_bin" \
  /bin/sh "$repo_root/install.sh" > "$installer_output" 2>&1; then
  printf '%s\n' 'install.sh unexpectedly ignored a Cargo failure.' >&2
  exit 1
else
  cargo_status=$?
fi
if [ "$cargo_status" -ne 23 ] || [ "$(wc -l < "$cargo_log")" -ne 1 ]; then
  printf 'install.sh did not propagate the first Cargo failure (status %s).\n' "$cargo_status" >&2
  cat "$cargo_log" >&2
  exit 1
fi

printf '%s\n' 'install.sh smoke tests passed.'
