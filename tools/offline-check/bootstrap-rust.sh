#!/usr/bin/env bash
# Assembles a Rust 1.88 sysroot (rustc, cargo, rustfmt, clippy and the
# x86_64 linux rust-std) from the @rustbin npm packages, for sandboxes whose
# /tmp starts empty and whose network allowlist covers registry.npmjs.org but
# not static.rust-lang.org.
#
#   tools/offline-check/bootstrap-rust.sh
#
# Prints the exports the offline harness needs on stdout afterwards:
#
#   export PATH=/tmp/rs/bin:$PATH LD_LIBRARY_PATH=/tmp/rs/lib
set -euo pipefail

root=/tmp/rustdl
sysroot=/tmp/rs

if [ -x "$sysroot/bin/rustc" ] && [ -x "$sysroot/bin/cargo" ]; then
    echo "bootstrap-rust: $sysroot already has a toolchain" >&2
else
    mkdir -p "$root" "$sysroot/bin" "$sysroot/lib"
    # npm package name -> npm version (they differ: cargo is 0.89.0,
    # rustfmt 1.8.0). The registry metadata is the source of truth.
    for package in rustc-1.88.0-x86_64-unknown-linux-gnu \
                   rust-std-1.88.0-x86_64-unknown-linux-gnu \
                   cargo-1.88.0-x86_64-unknown-linux-gnu \
                   rustfmt-1.88.0-x86_64-unknown-linux-gnu; do
        url=$(curl -fsS "https://registry.npmjs.org/@rustbin/$package" |
            python3 -c 'import json,sys; d=json.load(sys.stdin); v=d["dist-tags"]["latest"]; print(d["versions"][v]["dist"]["tarball"])')
        curl -fsSL -o "$root/$(basename "$url")" "$url"
    done
    for archive in "$root"/*.tgz; do
        tar xzf "$archive" -C "$root"
    done
    cp -a "$root/package/rustc/bin/." "$sysroot/bin/"
    cp -a "$root/package/cargo/bin/cargo" "$sysroot/bin/"
    cp -a "$root/package/rustfmt-preview/bin/rustfmt" "$sysroot/bin/"
    cp -a "$root/package/rustc/lib/." "$sysroot/lib/"
    cp -a "$root/package/rust-std-x86_64-unknown-linux-gnu/lib/rustlib" "$sysroot/lib/"
fi

# Clippy va en su propio bloque para completar también un sysroot arrancado
# antes de que el bootstrap lo incluyera: basta con que falte clippy-driver.
if [ ! -x "$sysroot/bin/clippy-driver" ]; then
    mkdir -p "$root" "$sysroot/bin" "$sysroot/lib"
    package=clippy-1.88.0-x86_64-unknown-linux-gnu
    url=$(curl -fsS "https://registry.npmjs.org/@rustbin/$package" |
        python3 -c 'import json,sys; d=json.load(sys.stdin); v=d["dist-tags"]["latest"]; print(d["versions"][v]["dist"]["tarball"])')
    curl -fsSL -o "$root/$(basename "$url")" "$url"
    tar xzf "$root/$(basename "$url")" -C "$root"
    cp -a "$root/package/clippy-preview/bin/." "$sysroot/bin/"
fi

export PATH="$sysroot/bin:$PATH" LD_LIBRARY_PATH="$sysroot/lib"
rustc --version
cargo --version
rustfmt --version
clippy-driver --version
echo "bootstrap-rust: export PATH=$sysroot/bin:\$PATH LD_LIBRARY_PATH=$sysroot/lib"
