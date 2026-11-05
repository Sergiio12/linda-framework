#!/usr/bin/env bash
# Compiles and runs real tests of the Linda crates with a bare `rustc`: no cargo,
# no crates.io, no network. `RUSTC` selects the compiler; the compiler's own `lib`
# directory must be on `LD_LIBRARY_PATH` when it ships shared libraries (the npm
# `@rustbin` packages do).
#
#   RUSTC=/path/to/rustc OUT=/tmp/linda-offline-check tools/offline-check/run.sh
#
# Twenty-one binaries come out of this, each replacing exactly what its crate would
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
#   macro_contract_tests the generated mains' macro contract: the real
#                       linda-macros (on the vendored proc-macro toolchain)
#                       expanding the way `cargo linda new` templates use
#                       them, resolved against the real core, autoconfigure
#                       and data rlibs through the facade stand-in.
#   macro_application_  the `#[linda_application]` main-path as a binary,
#     runner            running behind the poll-once `tokio::main` double.
#   facade_surface_tests the REAL facade crate (no default features, data
#                       only) compiled on the rlib chain, its 292 top-level
#                       data re-exports and the macros exercised the way
#                       consuming code does.
#   generated_main_tests a REAL generated main (the `worker` variant), rendered
#                       from the same templates `cargo linda new` writes plus
#                       its `application.toml` pair, included, compiled
#                       against the real facade and run inside the generated
#                       directory to its `Ok(())`.
#
# The real workspace (`cargo test --workspace`) stays the source of truth; this is
# the fallback for sandboxes without network access.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
out=${OUT:-/tmp/linda-offline-check}
RUSTC=${RUSTC:-rustc}
mkdir -p "$out"

# The vendored proc-macro toolchain (see vendor/README.md), built before
# the stand-ins: the `tokio` stand-in below re-exports `#[tokio::main]` the
# way the real crate re-exports tokio-macros behind its `macros` feature —
# that is what `#[linda::tokio::main]` resolves to — so its proc-macro
# double has to exist before the stand-in links it. The four dtolnay crates
# compile as plain rlibs — each with the edition and feature cfgs its
# consumers get through Cargo, and syn with the workspace's `full` +
# `extra-traits` plus every generator its consumers enable — then
# `async-trait`, which the data starter's `Repository` contract links. The
# `--extern` rlibs carry dependencies of their own, so `-L "$out"` lets rustc
# resolve them by name.
sysroot=$("$RUSTC" --print sysroot)
proc_macro_rlib=$(ls "$sysroot"/lib/rustlib/*/lib/libproc_macro-*.rlib 2>/dev/null | head -n 1)
vendor="$here/vendor"
"$RUSTC" --edition 2018 --crate-type lib --crate-name unicode_ident \
    "$vendor/unicode-ident-1.0.14/src/lib.rs" -o "$out/libunicode_ident.rlib"
"$RUSTC" --edition 2021 --crate-type lib --crate-name proc_macro2 \
    "$vendor/proc-macro2-1.0.92/src/lib.rs" --cfg 'feature="proc-macro"' \
    --extern "unicode_ident=$out/libunicode_ident.rlib" -L "$out" \
    -o "$out/libproc_macro2.rlib"
"$RUSTC" --edition 2018 --crate-type lib --crate-name quote \
    "$vendor/quote-1.0.38/src/lib.rs" \
    --extern "proc_macro2=$out/libproc_macro2.rlib" \
    --extern "unicode_ident=$out/libunicode_ident.rlib" -L "$out" \
    -o "$out/libquote.rlib"
"$RUSTC" --edition 2021 --crate-type lib --crate-name syn \
    "$vendor/syn-2.0.90/src/lib.rs" \
    --cfg 'feature="derive"' --cfg 'feature="full"' --cfg 'feature="parsing"' \
    --cfg 'feature="printing"' --cfg 'feature="clone-impls"' --cfg 'feature="proc-macro"' \
    --cfg 'feature="visit"' --cfg 'feature="visit-mut"' --cfg 'feature="fold"' \
    --cfg 'feature="extra-traits"' \
    --extern "proc_macro2=$out/libproc_macro2.rlib" \
    --extern "quote=$out/libquote.rlib" \
    --extern "unicode_ident=$out/libunicode_ident.rlib" -L "$out" \
    -o "$out/libsyn.rlib"
"$RUSTC" --edition 2021 --crate-type proc-macro --crate-name async_trait \
    "$vendor/async-trait-0.1.83/src/lib.rs" \
    --extern "proc_macro2=$out/libproc_macro2.rlib" \
    --extern "quote=$out/libquote.rlib" \
    --extern "syn=$out/libsyn.rlib" -L "$out" -o "$out/libasync_trait.so"
# `#[tokio::main]` for the facade: the poll-once double from
# shim_tokio_macros.rs, compiled with the same vendored toolchain.
"$RUSTC" --edition 2021 --crate-type proc-macro --crate-name tokio_macros \
    "$here/shim_tokio_macros.rs" \
    --extern "proc_macro=$proc_macro_rlib" \
    --extern "proc_macro2=$out/libproc_macro2.rlib" \
    --extern "quote=$out/libquote.rlib" \
    --extern "syn=$out/libsyn.rlib" -L "$out" -o "$out/libtokio_macros.so"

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
    "$here/shim_tokio.rs" \
    --extern "tokio_macros=$out/libtokio_macros.so" -L "$out" \
    -o "$out/libtokio_shim.rlib"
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
    -L "$out" \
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
    -L "$out" \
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
    -L "$out" \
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


# The REAL macro crates, compiled against that chain. `--extern proc_macro`
# is what Cargo passes and bare rustc does not: without it the crate links,
# but `use proc_macro::…` in a submodule does not resolve.
"$RUSTC" --edition 2021 --crate-type proc-macro --crate-name linda_macros \
    "$root/crates/linda-macros/src/lib.rs" \
    --extern "proc_macro=$proc_macro_rlib" \
    --extern "proc_macro2=$out/libproc_macro2.rlib" \
    --extern "quote=$out/libquote.rlib" \
    --extern "syn=$out/libsyn.rlib" -L "$out" -o "$out/liblinda_macros.so"
"$RUSTC" --edition 2021 --crate-type proc-macro --crate-name linda_autoconfigure_macros \
    "$root/crates/linda-autoconfigure-macros/src/lib.rs" \
    --extern "proc_macro=$proc_macro_rlib" \
    --extern "proc_macro2=$out/libproc_macro2.rlib" \
    --extern "quote=$out/libquote.rlib" \
    --extern "syn=$out/libsyn.rlib" -L "$out" -o "$out/liblinda_autoconfigure_macros.so"

# The real `linda-autoconfigure` and `linda-starter-data` as rlibs, linked on
# the real core rlib above (plus async-trait for the repository contract).
CARGO_MANIFEST_DIR="$root" \
    "$RUSTC" --edition 2021 --crate-type lib --crate-name linda_autoconfigure \
    "$root/crates/linda-autoconfigure/src/lib.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    --extern "linda_core=$out/liblinda_core.rlib" -L "$out" \
    -o "$out/liblinda_autoconfigure.rlib"
CARGO_MANIFEST_DIR="$root" \
    "$RUSTC" --edition 2021 --crate-type lib --crate-name linda_starter_data \
    "$root/crates/starters/linda-starter-data/src/lib.rs" \
    --extern "thiserror=$out/libthiserror_shim.so" \
    --extern "parking_lot=$out/libparking_lot_shim.rlib" \
    --extern "linda_core=$out/liblinda_core.rlib" \
    --extern "async_trait=$out/libasync_trait.so" -L "$out" \
    -o "$out/liblinda_starter_data.rlib"

# The facade stand-in: the macros' expansions speak in `::linda::` paths, so
# `linda_facade_shim.rs` re-exports the real core, autoconfigure, data and
# macro crates the way `crates/linda/src/lib.rs` does, with the inert `tokio`
# double behind `linda::tokio`.
"$RUSTC" --edition 2021 --crate-type lib --crate-name linda \
    "$here/linda_facade_shim.rs" \
    --extern "linda_core=$out/liblinda_core.rlib" \
    --extern "linda_autoconfigure=$out/liblinda_autoconfigure.rlib" \
    --extern "linda_autoconfigure_macros=$out/liblinda_autoconfigure_macros.so" \
    --extern "linda_macros=$out/liblinda_macros.so" \
    --extern "linda_starter_data=$out/liblinda_starter_data.rlib" \
    --extern "tokio=$out/libtokio_shim.rlib" \
    --extern "tokio_macros=$out/libtokio_macros.so" \
    -L "$out" -o "$out/liblinda_facade.rlib"

# The generated mains' macro contract: `macro_contract_tests.rs` compiles the
# templates' macro usage against the real macros and rlibs, and
# `macro_application_runner.rs` is the `#[linda_application]` main-path as a
# binary — the attribute's injected `tokio::main` is the poll-once double, so
# the await-free body runs behind it.
"$RUSTC" --edition 2021 --test "$here/macro_contract_tests.rs" \
    --extern "linda=$out/liblinda_facade.rlib" -L "$out" \
    -o "$out/macro_contract_tests"
"$RUSTC" --edition 2021 "$here/macro_application_runner.rs" \
    --extern "linda=$out/liblinda_facade.rlib" -L "$out" \
    -o "$out/macro_application_runner"

# The REAL facade crate, as `--no-default-features --features data`: the same
# configuration a data-only project consumes. Its whole re-export surface —
# the 292 top-level data names, `linda::core::*`, the auto-configuration
# module, the macros — has to resolve against the real rlib chain above, and
# `facade_surface_tests.rs` then exercises it the way consuming code does
# (repository roundtrips, both branches of `#[transactional]`, the keyset
# query, context + auto-configuration, a zoned calendar registrar).
CARGO_MANIFEST_DIR="$root" \
    "$RUSTC" --edition 2021 --crate-type lib --crate-name linda \
    "$root/crates/linda/src/lib.rs" \
    --cfg 'feature="data"' \
    --extern "linda_core=$out/liblinda_core.rlib" \
    --extern "linda_macros=$out/liblinda_macros.so" \
    --extern "linda_autoconfigure=$out/liblinda_autoconfigure.rlib" \
    --extern "linda_autoconfigure_macros=$out/liblinda_autoconfigure_macros.so" \
    --extern "linda_starter_data=$out/liblinda_starter_data.rlib" \
    --extern "tokio=$out/libtokio_shim.rlib" \
    -L "$out" -o "$out/liblinda_real_facade.rlib"
"$RUSTC" --edition 2021 --test "$here/facade_surface_tests.rs" \
    --extern "linda=$out/liblinda_real_facade.rlib" -L "$out" \
    -o "$out/facade_surface_tests"

# A real generated main, rendered from the same template literals `cargo
# linda new` writes (the `worker` variant: the one that needs nothing from
# the registry) together with the `application.toml` pair the same command
# drops next to it, and compiled against the real facade. `LINDA_GENERATED_
# MAIN_DIR` tells `generated_main_tests.rs` where to `include!` the main
# from, so the rendered text itself — not just its syntax — has to be
# type-correct, and the poll-once `tokio::main` double runs it: the worker
# registers no scheduled jobs, so its whole boot (profiles, logging, the
# generated `from_environment` binding, the context start) completes offline
# and returns the same `Ok(())` a real runtime would.
python3 "$here/render_generated_mains.py" "$out/generated-mains"
LINDA_GENERATED_MAIN_DIR="$out/generated-mains" \
    "$RUSTC" --edition 2021 --test "$here/generated_main_tests.rs" \
    --extern "linda=$out/liblinda_real_facade.rlib" -L "$out" \
    -o "$out/generated_main_tests"

# Every binary runs through this wrapper so the suite can be counted: the two
# totals below are the ones the documentation states, and a test that is added or
# removed has to update them (and the documents) instead of quietly making the
# documented numbers wrong.
EXPECTED_BINARIES=22
EXPECTED_TESTS=1879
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
run_binary "$out/macro_contract_tests" "$@"
run_binary "$out/macro_application_runner" "$@"
run_binary "$out/facade_surface_tests" "$@"
run_binary "$out/generated_main_tests" "$@"

if [ "$#" -eq 0 ]; then
    if [ "$binaries_run" -ne "$EXPECTED_BINARIES" ] || [ "$tests_passed" -ne "$EXPECTED_TESTS" ]; then
        printf 'offline-check: expected %s binaries and %s tests, ran %s with %s\n' \
            "$EXPECTED_BINARIES" "$EXPECTED_TESTS" "$binaries_run" "$tests_passed" >&2
        printf 'Update the counts here, in docs/testing-y-desarrollo.md and in tools/offline-check/README.md.\n' >&2
        exit 1
    fi
    printf 'offline-check: %s binaries, %s tests\n' "$binaries_run" "$tests_passed"
fi
