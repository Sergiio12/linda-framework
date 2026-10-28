#!/usr/bin/env sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$REPO_ROOT"

cargo fmt --all -- --check
cargo fmt --manifest-path examples/petclinic-rust/Cargo.toml -- --check
python3 .agents/plugins/clean_arch_guard.py examples/petclinic-rust
python3 .agents/plugins/sql_migration_auditor.py examples/petclinic-rust/migrations
python3 .agents/graph/indexer.py
