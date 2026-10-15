#!/usr/bin/env bash
# Empaqueta el binario `cargo-linda` en un archivo distribuible.
#
# El objetivo es que lo que se descarga un usuario funcione sin toolchain y sin
# el checkout: el archivo lleva el binario, la licencia y el README, y el script
# **verifica el resultado** —lo descomprime en un directorio temporal, ejecuta
# `cargo-linda --version` y compara con la versión del workspace— antes de
# darlo por bueno. Un artefacto que no arranca no llega a la release.
#
# Uso (desde la raíz del repositorio):
#
#   tools/package-release.sh                       # triple del host, salida en dist/
#   tools/package-release.sh --target <triple>     # otro target instalado
#   tools/package-release.sh --out /tmp/release
#   tools/package-release.sh --skip-build          # empaqueta un binario ya compilado
#
# Escribe `linda-<versión>-<triple>.tar.gz` y su `.sha256` (formato de
# `sha256sum -c`) en el directorio de salida.
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

target=""
out="$root/dist"
skip_build=0
tag=""

while [ $# -gt 0 ]; do
    case "$1" in
        --tag)
            # El workflow pasa el tag que disparó la release: publicar `v0.2.0`
            # con el workspace en `0.1.0` deja artefactos que no corresponden a
            # ningún manifiesto, así que la etiqueta y la versión tienen que
            # coincidir antes de empaquetar nada.
            tag="${2:-}"
            [ -n "$tag" ] || { printf 'package-release: --tag necesita un valor (por ejemplo v0.1.0)\n' >&2; exit 2; }
            shift 2
            ;;
        --target)
            target="${2:-}"
            [ -n "$target" ] || { printf 'package-release: --target necesita un triple\n' >&2; exit 2; }
            shift 2
            ;;
        --out)
            out="${2:-}"
            [ -n "$out" ] || { printf 'package-release: --out necesita un directorio\n' >&2; exit 2; }
            shift 2
            ;;
        --skip-build)
            skip_build=1
            shift
            ;;
        --help | -h)
            sed -n '2,20p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            printf 'package-release: argumento desconocido: %s\n' "$1" >&2
            exit 2
            ;;
    esac
done

command -v rustc >/dev/null 2>&1 || { printf 'package-release: falta rustc\n' >&2; exit 1; }
[ -n "$target" ] || target="$(rustc -vV | sed -n 's/^host: //p')"
[ -n "$target" ] || { printf 'package-release: no se pudo deducir el triple del host\n' >&2; exit 1; }

# La versión sale del propio manifiesto: el binario imprime la suya y las dos
# tienen que coincidir, que es lo que comprueba la verificación de abajo.
version="$(cargo metadata --no-deps --format-version 1 2>/dev/null | python3 -c '
import json, sys
packages = json.load(sys.stdin)["packages"]
for package in packages:
    if package["name"] == "cargo-linda":
        print(package["version"])
        break
else:
    raise SystemExit("package-release: cargo-linda no está en el workspace")
')"
[ -n "$version" ] || exit 1

if [ -n "$tag" ] && [ "$tag" != "v$version" ]; then
    printf 'package-release: el tag %s no corresponde a la versión %s del workspace\n' "$tag" "$version" >&2
    printf 'package-release: sube la versión en Cargo.toml o etiqueta v%s\n' "$version" >&2
    exit 1
fi

target_dir="${CARGO_TARGET_DIR:-$root/target}"
binary_name="cargo-linda"
case "$target" in
    *windows*) binary_name="cargo-linda.exe" ;;
esac

if [ "$skip_build" -eq 0 ]; then
    printf 'Compilando cargo-linda %s para %s…\n' "$version" "$target"
    cargo build --release -p cargo-linda --target "$target" || exit 1
fi

binary="$target_dir/$target/release/$binary_name"
[ -f "$binary" ] || {
    printf 'package-release: no existe %s (¿se compiló con --target %s?)\n' "$binary" "$target" >&2
    exit 1
}

name="linda-$version-$target"
mkdir -p "$out"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

mkdir -p "$stage/$name"
cp "$binary" "$stage/$name/$binary_name"
cp LICENSE-MIT "$stage/$name/LICENSE-MIT"
cp README.md "$stage/$name/README.md"
chmod +x "$stage/$name/$binary_name"

archive="$out/$name.tar.gz"
tar -czf "$archive" -C "$stage" "$name" || exit 1

hash_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        python3 -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$1"
    fi
}

digest="$(hash_file "$archive")"
printf '%s  %s\n' "$digest" "$(basename "$archive")" >"$archive.sha256"

# Los objetivos de Windows reciben además un `.zip`: `Expand-Archive` y los
# usuarios de PowerShell esperan uno, y `install-release.ps1` solo lee `.zip`.
# El `.tar.gz` se queda para quien use Git Bash, que es lo que lee
# `install-release.sh`.
zip_archive=""
case "$target" in
    *windows*)
        if command -v python3 >/dev/null 2>&1; then
            zip_archive="$out/$name.zip"
            python3 - "$stage/$name" "$zip_archive" <<'PY'
import pathlib
import sys
import zipfile

source, destination = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
with zipfile.ZipFile(destination, 'w', zipfile.ZIP_DEFLATED) as archive:
    for path in sorted(source.rglob('*')):
        archive.write(path, path.relative_to(source.parent).as_posix())
PY
            zip_digest="$(hash_file "$zip_archive")"
            printf '%s  %s\n' "$zip_digest" "$name.zip" >"$zip_archive.sha256"
            # El `.zip` se abre y se comprueba que lleva el binario dentro: el
            # empaquetado no se da por bueno por haber escrito un archivo.
            python3 - "$zip_archive" <<'PY'
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1]) as archive:
    names = archive.namelist()
if not any(name.endswith('cargo-linda.exe') for name in names):
    raise SystemExit(f'package-release: el .zip no trae el binario: {names}')
PY
        else
            printf 'package-release: sin python3; no se genera el .zip de %s\n' "$target" >&2
        fi
        ;;
esac

# Verificación: el archivo se descomprime y el binario que contiene responde.
verify_dir="$(mktemp -d)"
trap 'rm -rf "$stage" "$verify_dir"' EXIT
tar -xzf "$archive" -C "$verify_dir" || exit 1
extracted="$verify_dir/$name/$binary_name"
[ -x "$extracted" ] || { printf 'package-release: el archivo no trae el binario\n' >&2; exit 1; }
reported="$("$extracted" --version 2>&1)"
expected="cargo-linda $version"
[ "$reported" = "$expected" ] || {
    printf 'package-release: el binario dice «%s» y se esperaba «%s»\n' "$reported" "$expected" >&2
    exit 1
}
"$extracted" --help >/dev/null 2>&1 || { printf 'package-release: `--help` falla\n' >&2; exit 1; }

size="$(du -h "$archive" | awk '{print $1}')"
printf 'Artefacto: %s (%s)\n' "$archive" "$size"
printf 'Checksum:  %s  %s\n' "${digest:0:16}…" "$(basename "$archive")"
printf 'Verificado: %s arranca y responde «%s»\n' "$(basename "$archive")" "$reported"
if [ -n "$zip_archive" ]; then
    zip_size="$(du -h "$zip_archive" | awk '{print $1}')"
    printf 'Windows:   %s (%s) con su .sha256; el instalador de PowerShell lee el .zip\n' \
        "$zip_archive" "$zip_size"
fi
