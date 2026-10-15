#!/usr/bin/env bash
# Every crate has to carry the metadata a publish needs.
#
# `cargo publish` refuses a manifest without a `description`, and `cargo package`
# warns about a manifest with none of `description`, `documentation`, `homepage`
# or `repository`. Both are easy to forget on a new crate, so this script asks
# cargo to package each one and fails when the warning appears; `--list` keeps it
# cheap (nothing is built) and offline-friendly.
#
# Usage (from the repository root):
#
#   tools/check-package-metadata.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

metadata="$(cargo metadata --no-deps --format-version 1)"
mapfile -t crates < <(
    printf '%s' "$metadata" | python3 -c '
import json, sys
packages = json.load(sys.stdin)["packages"]
for package in sorted(packages, key=lambda package: package["name"]):
    print(package["name"])
'
)

failures=0
checked=0
for crate in "${crates[@]}"; do
    # The example application is not published.
    [ "$crate" = "petclinic-rust" ] && continue
    checked=$((checked + 1))
    log="$(mktemp)"
    if ! cargo package -p "$crate" --list --allow-dirty >"$log" 2>&1; then
        printf 'check-package-metadata: `cargo package -p %s` failed\n' "$crate" >&2
        tail -n 20 "$log" >&2
        failures=$((failures + 1))
        rm -f "$log"
        continue
    fi
    if grep -q 'has no description' "$log"; then
        printf 'check-package-metadata: %s has no description (publish would refuse it)\n' "$crate" >&2
        failures=$((failures + 1))
    fi
    rm -f "$log"
done

printf 'package metadata: %d crate(s) checked, %d without it\n' "$checked" "$failures"
exit "$failures"
