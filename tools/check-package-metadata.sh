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

# Quién se publica sale de los manifiestos, no de una lista escrita a mano:
# `publish = false` llega a `cargo metadata` como una lista vacía. Un miembro
# bajo `examples/` que siga siendo publicable es un error, porque
# `cargo publish --workspace` lo subiría a crates.io.
mapfile -t crates < <(
    printf '%s' "$metadata" | python3 -c '
import json, sys
for package in sorted(json.load(sys.stdin)["packages"], key=lambda package: package["name"]):
    if package.get("publish") != []:
        print(package["name"])
'
)
mapfile -t publishable_examples < <(
    printf '%s' "$metadata" | python3 -c '
import json, pathlib, sys
for package in sorted(json.load(sys.stdin)["packages"], key=lambda package: package["name"]):
    if package.get("publish") == []:
        continue
    if "examples" in pathlib.PurePath(package["manifest_path"]).parts:
        print(package["name"])
'
)
unpublished="$(
    printf '%s' "$metadata" | python3 -c '
import json, sys
print(sum(1 for package in json.load(sys.stdin)["packages"] if package.get("publish") == []))
'
)"

failures=0
for crate in "${publishable_examples[@]}"; do
    [ -n "$crate" ] || continue
    printf 'check-package-metadata: %s vive en examples/ y sigue siendo publicable; añade `publish = false`\n' "$crate" >&2
    failures=$((failures + 1))
done

checked=0
for crate in "${crates[@]}"; do
    [ -n "$crate" ] || continue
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

printf 'package metadata: %d publishable crate(s) checked, %d left unpublished, %d problem(s)\n' \
    "$checked" "$unpublished" "$failures"
exit "$failures"
