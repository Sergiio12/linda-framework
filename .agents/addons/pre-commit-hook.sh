#!/usr/bin/env sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$REPO_ROOT"

cargo fmt --all -- --check
cargo fmt --manifest-path examples/taller/Cargo.toml -- --check
python3 .agents/plugins/clean_arch_guard.py examples/taller
python3 .agents/graph/indexer.py
