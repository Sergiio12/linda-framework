#!/usr/bin/env bash
# Compiles and runs real tests of the Linda crates with a bare `rustc`: no cargo,
# no crates.io, no network. `RUSTC` selects the compiler; the compiler's own `lib`
# directory must be on `LD_LIBRARY_PATH` when it ships shared libraries (the npm
# `@rustbin` packages do).
#
#   RUSTC=/path/to/rustc OUT=/tmp/linda-offline-check tools/offline-check/run.sh
#
# Fourteen binaries come out of this, each replacing exactly what its crate would
# pull from the registry with a stand-in of the same name:
#
#   config_tests        `linda-cli`'s config module, on the core stand-in.
#   cache_tests         `linda-core`'s cache module, on its own root stand-in.
#   autoconfigure_tests the `linda-autoconfigure` crate, on context and logging
#                       stand-ins, with the real `cache`, `logging`, and
#                       `metrics` modules compiled in.
#   scaffold_tests      `linda-cli`'s project generator, on nothing at all.
#   cli_tests           `linda-cli`'s whole test suite, on the core (which now
#                       carries the real QR encoder and `.env` reader),
#                       `tempfile`, `toml`, `ctrlc`, and `libc`.
#   core_env_tests      `linda-core`'s configuration and runtime layer as it
#                       ships: `property_sources`, `duration`, `configuration`,
#                       `dotenv`, `environment`, `dependency`, `event`, `exchange`,
#                       `health`, `logging`, `mappings`, `metrics`, `endpoints`,
#                       `refresh`, and `startup`, on `thiserror`, `parking_lot`,
#                       and `tempfile`.
#   scheduler_tests     `linda-core`'s scheduler, run as a runner because its own
#                       tests need a real Tokio runtime: registration, zones,
#                       overrides, and the reports, on the `tokio` stand-in.
#   context_tests       `linda-core`'s application context, compiled with the real
#                       configuration layer, refresh engine, event bus, and
#                       scheduler; the checks cover what needs no runtime.
#   shim_*_tests        the stand-ins' own tests, so a broken double cannot make
#                       the real tests pass.
#
# The real workspace (`cargo test --workspace`) stays the source of truth; this is
# the fallback for sandboxes without network access.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
out=${OUT:-/tmp/linda-offline-check}
RUSTC=${RUSTC:-rustc}
mkdir -p "$out"

# Stand-ins for the registry crates the CLI links, built under their real names so
# `--extern` resolves the `use` statements without touching the sources.
"$RUSTC" --edition 2021 --crate-type lib --crate-name parking_lot \
    "$here/shim_parking_lot.rs" -o "$out/libparking_lot_shim.rlib"
"$RUSTC" --edition 2021 --crate-type lib --crate-name linda_core \
    "$here/linda_core_shim.rs" -o "$out/liblinda_core_shim.rlib"
"$RUSTC" --edition 2021 --crate-type lib --crate-name tempfile \
    "$here/shim_tempfile.rs" -o "$out/libtempfile_shim.rlib"
"$RUSTC" --edition 2021 --crate-type lib --crate-name toml \
    "$here/shim_toml.rs" -o "$out/libtoml_shim.rlib"
"$RUSTC" --edition 2021 --crate-type lib --crate-name ctrlc \
    "$here/shim_ctrlc.rs" -o "$out/libctrlc_shim.rlib"
"$RUSTC" --edition 2021 --crate-type lib --crate-name tokio \
    "$here/shim_tokio.rs" -o "$out/libtokio_shim.rlib"
# `libc` is not a stand-in: it declares the same process calls the real crate
# does, so the watcher's process-group handling runs against the C library.
"$RUSTC" --edition 2021 --crate-type lib --crate-name libc \
    "$here/shim_libc.rs" -o "$out/liblibc_shim.rlib"
# `thiserror` is a proc macro, so its stand-in is a real proc-macro crate: the
# configuration modules derive `Error` on their own types.
"$RUSTC" --edition 2021 --crate-type proc-macro --crate-name thiserror \
    "$here/shim_thiserror.rs" -o "$out/libthiserror_shim.so"
"$RUSTC" --edition 2021 --test "$here/shim_tempfile.rs" -o "$out/shim_tempfile_tests"
"$RUSTC" --edition 2021 --test "$here/shim_toml.rs" -o "$out/shim_toml_tests"
"$RUSTC" --edition 2021 --test "$here/shim_ctrlc.rs" -o "$out/shim_ctrlc_tests"
"$RUSTC" --edition 2021 --test "$here/shim_parking_lot.rs" -o "$out/shim_parking_lot_tests"
"$RUSTC" --edition 2021 --test "$here/shim_libc.rs" -o "$out/shim_libc_tests"
"$RUSTC" --edition 2021 --test "$here/shim_thiserror_usage.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" -o "$out/shim_thiserror_tests"

"$RUSTC" --edition 2021 --test "$here/config_tests.rs" \
    --extern "linda_core=$out/liblinda_core_shim.rlib" -o "$out/config_tests"

# The cache module reads `cache.*` through the configuration layer, so it runs
# against its own set of shims, which stand in for the crate root itself.
"$RUSTC" --edition 2021 --test "$here/cache_tests.rs" -o "$out/cache_tests"

# The autoconfigure crate names the core as `linda_core::`, so its binary aliases
# its own root with that name and compiles the real cache and logging modules on
# the shims; those two need `thiserror` and `parking_lot` like the real crate does.
"$RUSTC" --edition 2021 --test "$here/autoconfigure_tests.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    -o "$out/autoconfigure_tests"

# The scaffolder of the CLI needs only `std` and its own error helper, so the
# generated templates can be checked where the CLI itself cannot build (cargo
# would supply the package variables its `env!` calls read).
CARGO_MANIFEST_DIR="$root" \
    CARGO_PKG_NAME=linda-cli CARGO_PKG_VERSION=0.1.0 \
    "$RUSTC" --edition 2021 --test "$here/scaffold_tests.rs" -o "$out/scaffold_tests"

# The CLI's own test suite: every module it touches is the real one, and the five
# crates it links come from the stand-ins above.
CARGO_MANIFEST_DIR="$root" \
    CARGO_PKG_NAME=linda-cli CARGO_PKG_VERSION=0.1.0 \
    "$RUSTC" --edition 2021 --test "$here/cli_tests.rs" \
    --extern "linda_core=$out/liblinda_core_shim.rlib" \
    --extern "tempfile=$out/libtempfile_shim.rlib" \
    --extern "toml=$out/libtoml_shim.rlib" \
    --extern "ctrlc=$out/libctrlc_shim.rlib" \
    --extern "libc=$out/liblibc_shim.rlib" \
    -o "$out/cli_tests"

# The configuration layer of the core, compiled from its own sources: the modules
# are real, and the crate root is only asked for the names they import.
CARGO_MANIFEST_DIR="$root" \
    "$RUSTC" --edition 2021 --test "$here/core_env_tests.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "tempfile=$out/libtempfile_shim.rlib" \
    --extern "toml=$out/libtoml_shim.rlib" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    -o "$out/core_env_tests"

# The scheduler is checked by a runner instead of a test binary: `schedule.rs`'s
# own tests need a real Tokio runtime, so compiling it as a crate test would pull
# in tests that cannot run here. Everything that needs no runtime runs above the
# shim, and the runner prints the same summary line.
CARGO_MANIFEST_DIR="$root" \
    "$RUSTC" --edition 2021 "$here/scheduler_tests.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    --extern "tokio=$out/libtokio_shim.rlib" \
    -o "$out/scheduler_tests"

# The context on top of those modules plus the scheduler: it is the file that wires
# `scheduling.*` to the jobs and the `configuration.refresh-interval` to the watch
# job, so it is compiled from its own source with the real modules it imports.
CARGO_MANIFEST_DIR="$root" \
    "$RUSTC" --edition 2021 "$here/context_tests.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    --extern "tempfile=$out/libtempfile_shim.rlib" \
    --extern "toml=$out/libtoml_shim.rlib" \
    --extern "tokio=$out/libtokio_shim.rlib" \
    -o "$out/context_tests"

# The multi-engine database connectivity layer (`dialect`, `query_builder`,
# `pool_config`, `migration_engine`, `dbeaver`) compiled from its real sources.
CARGO_MANIFEST_DIR="$root" \
    "$RUSTC" --edition 2021 --test "$here/data_layer_tests.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "tempfile=$out/libtempfile_shim.rlib" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    -o "$out/data_layer_tests"

# The structural validation rules (`RequiredValue`, `LengthValue`, `EmailValue`,
# `UuidValue`, `UrlValue`, `SlugValue`) compiled directly from `linda-starter-validation`.
"$RUSTC" --edition 2021 --test "$here/validation_tests.rs" \
    -o "$out/validation_tests"

# The whole `linda-core` library as it ships, on the same stand-ins: compiling
# the crate root (every module at once) catches breakage that the per-module
# binaries cannot see, and gives the fuzz corpora a real `linda_core` to link.
"$RUSTC" --edition 2021 --crate-type lib --crate-name linda_core \
    "$root/crates/linda-core/src/lib.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    --extern "tokio=$out/libtokio_shim.rlib" \
    --extern "toml=$out/libtoml_shim.rlib" \
    -o "$out/liblinda_core.rlib"

# The text-parser fuzz corpus, linked against that real library: configuration
# surface inputs must be answered with a value or an error, never a panic.
"$RUSTC" --edition 2021 --test "$root/crates/linda-core/tests/parsers_never_panic.rs" \
    --extern "linda_core=$out/liblinda_core.rlib" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    --extern "tokio=$out/libtokio_shim.rlib" \
    --extern "toml=$out/libtoml_shim.rlib" \
    -L "$out" \
    -o "$out/parsers_never_panic_tests"

# The wire-codec fuzz corpus over the same library: every network decoder
# (SOME/IP, RESP, WebSocket, QUIC, WKB, ITCH, WAL, ...) must stay total on
# arbitrary bytes, and every encoder must round-trip its own output.
"$RUSTC" --edition 2021 --test "$root/crates/linda-core/tests/wire_codecs_never_panic.rs" \
    --extern "linda_core=$out/liblinda_core.rlib" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    --extern "tokio=$out/libtokio_shim.rlib" \
    --extern "toml=$out/libtoml_shim.rlib" \
    -L "$out" \
    -o "$out/wire_codecs_never_panic_tests"

# Every binary runs through this wrapper so the suite can be counted: the two
# totals below are the ones the documentation states, and a test that is added or
# removed has to update them (and the documents) instead of quietly making the
# documented numbers wrong.
EXPECTED_BINARIES=18
EXPECTED_TESTS=1863
binaries_run=0
tests_passed=0

run_binary() {
    local log="$out/last-binary.log"
    if ! "$@" >"$log" 2>&1; then
        cat "$log"
        printf 'offline-check: %s failed\n' "$1" >&2
        exit 1
    fi
    cat "$log"
    binaries_run=$((binaries_run + 1))
    tests_passed=$((tests_passed + $(
        awk '/^test result: ok\./ { passed += $4 } END { print passed + 0 }' "$log"
    )))
}

run_binary "$out/shim_tempfile_tests" "$@"
run_binary "$out/shim_toml_tests" "$@"
run_binary "$out/shim_ctrlc_tests" "$@"
run_binary "$out/shim_parking_lot_tests" "$@"
run_binary "$out/shim_libc_tests" "$@"
run_binary "$out/shim_thiserror_tests" "$@"
run_binary "$out/config_tests" "$@"
run_binary "$out/cache_tests" "$@"
run_binary "$out/autoconfigure_tests" "$@"
run_binary "$out/scaffold_tests" "$@"
run_binary "$out/cli_tests" "$@"
run_binary "$out/core_env_tests" "$@"
run_binary "$out/scheduler_tests" "$@"
run_binary "$out/context_tests" "$@"
run_binary "$out/data_layer_tests" "$@"
run_binary "$out/validation_tests" "$@"
run_binary "$out/parsers_never_panic_tests" "$@"
run_binary "$out/wire_codecs_never_panic_tests" "$@"

if [ "$#" -eq 0 ]; then
    if [ "$binaries_run" -ne "$EXPECTED_BINARIES" ] || [ "$tests_passed" -ne "$EXPECTED_TESTS" ]; then
        printf 'offline-check: expected %s binaries and %s tests, ran %s with %s\n' \
            "$EXPECTED_BINARIES" "$EXPECTED_TESTS" "$binaries_run" "$tests_passed" >&2
        printf 'Update the counts here, in docs/testing-y-desarrollo.md and in tools/offline-check/README.md.\n' >&2
        exit 1
    fi
    printf 'offline-check: %s binaries, %s tests\n' "$binaries_run" "$tests_passed"
fi
