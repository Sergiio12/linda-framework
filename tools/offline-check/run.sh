#!/usr/bin/env bash
# Compiles `crates/linda-cli/src/config.rs` against the stand-in core and runs
# its tests, which needs nothing but a `rustc` with the standard library — no
# crates.io, no cargo. `RUSTC` selects the compiler; the compiler's own `lib`
# directory must be on `LD_LIBRARY_PATH` when it ships shared libraries (the npm
# `@rustbin` packages do).
#
#   RUSTC=/path/to/rustc OUT=/tmp/linda-offline-check tools/offline-check/run.sh
#
# The real workspace (`cargo test -p linda-cli`) stays the source of truth; this
# is the fallback for sandboxes without network access.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
out=${OUT:-/tmp/linda-offline-check}
RUSTC=${RUSTC:-rustc}
mkdir -p "$out"

"$RUSTC" --edition 2021 --crate-type lib --crate-name linda_core \
    "$here/linda_core_shim.rs" -o "$out/liblinda_core_shim.rlib"
"$RUSTC" --edition 2021 --test "$here/config_tests.rs" \
    --extern "linda_core=$out/liblinda_core_shim.rlib" -o "$out/config_tests"

# The cache module reads `cache.*` through the configuration layer, so it runs
# against its own set of shims, which stand in for the crate root itself.
"$RUSTC" --edition 2021 --test "$here/cache_tests.rs" -o "$out/cache_tests"

# The autoconfigure crate names the core as `linda_core::`, so its binary aliases
# its own root with that name and compiles the real cache module on the shims.
"$RUSTC" --edition 2021 --test "$here/autoconfigure_tests.rs" -o "$out/autoconfigure_tests"

# The scaffolder of the CLI needs only `std` and its own error helper, so the
# generated templates can be checked where the CLI itself cannot build (cargo
# would supply the package variables its `env!` calls read).
CARGO_MANIFEST_DIR="$(cd "$here/../.." && pwd)" \
    CARGO_PKG_NAME=linda-cli CARGO_PKG_VERSION=0.1.0 \
    "$RUSTC" --edition 2021 --test "$here/scaffold_tests.rs" -o "$out/scaffold_tests"

"$out/config_tests" "$@"
"$out/cache_tests" "$@"
"$out/autoconfigure_tests" "$@"
"$out/scaffold_tests" "$@"
