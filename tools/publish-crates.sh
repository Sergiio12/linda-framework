#!/usr/bin/env bash
# Publica los crates del workspace en el orden que exige el registro.
#
# `cargo publish` resuelve las dependencias contra crates.io, así que un crate
# solo se puede publicar cuando todas sus dependencias del workspace ya están
# allí. El orden no se escribe a mano: se calcula del grafo real de
# `cargo metadata`, de modo que un crate nuevo entra solo y nadie tiene que
# recordar dónde va. Los paquetes con `publish = false` (el ejemplo Petclinic)
# se quedan fuera.
#
# Uso (desde la raíz del repositorio; el token va en `CARGO_REGISTRY_TOKEN`):
#
#   tools/publish-crates.sh                # comprueba la lista de archivos de cada crate, sin compilar ni subir
#   tools/publish-crates.sh --dry-run      # `cargo publish --dry-run` (necesita red y los
#                                          # crates ya publicados para resolver)
#   tools/publish-crates.sh --execute      # publica de verdad, en orden
#   tools/publish-crates.sh --execute --from linda-starter-data   # reanuda tras un fallo
#
# `--allow-dirty` empaqueta/publica aunque haya cambios sin commitear (útil para
# comprobar mientras se trabaja; al publicar de verdad, no lo uses).
#
# `--sleep <segundos>` (por defecto 20) espera entre publicaciones para que el
# índice se actualice antes de que el siguiente crate lo necesite.
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

mode="check"
from=""
sleep_seconds=20
allow_dirty=0

while [ $# -gt 0 ]; do
    case "$1" in
        --allow-dirty)
            # Empaquetar con cambios sin commitear es cómodo mientras se trabaja
            # y peligroso al publicar: por defecto el script exige el árbol
            # limpio, y quien lo pida aquí asume la diferencia.
            allow_dirty=1
            shift
            ;;
        --check) mode="check"; shift ;;
        --dry-run) mode="dry-run"; shift ;;
        --execute) mode="execute"; shift ;;
        --from)
            from="${2:-}"
            [ -n "$from" ] || { printf 'publish-crates: --from necesita un crate\n' >&2; exit 2; }
            shift 2
            ;;
        --sleep)
            sleep_seconds="${2:-}"
            case "$sleep_seconds" in
                ''|*[!0-9]*) printf 'publish-crates: --sleep necesita un número\n' >&2; exit 2 ;;
            esac
            shift 2
            ;;
        --help | -h)
            sed -n '2,24p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            printf 'publish-crates: argumento desconocido: %s\n' "$1" >&2
            exit 2
            ;;
    esac
done

command -v cargo >/dev/null 2>&1 || { printf 'publish-crates: falta cargo\n' >&2; exit 1; }

# Orden topológico: un crate sale cuando todas sus dependencias del workspace que
# aún quedan ya salieron. Los `publish = false` no entran en la lista.
order="$(cargo metadata --no-deps --format-version 1 2>/dev/null | python3 -c '
import json, sys

packages = json.load(sys.stdin)["packages"]
publishable = {
    package["name"]: package
    for package in packages
    if package.get("publish") != []
}
names = set(publishable)
pending = {
    name: {
        dependency["name"]
        for dependency in package["dependencies"]
        if dependency.get("path") and dependency["name"] in names
    }
    for name, package in publishable.items()
}
order = []
while pending:
    ready = sorted(name for name, dependencies in pending.items() if not dependencies & set(pending))
    if not ready:
        raise SystemExit("publish-crates: hay un ciclo en las dependencias del workspace")
    for name in ready:
        order.append(name)
        del pending[name]
print("\n".join(order))
')" || exit 1
[ -n "$order" ] || { printf 'publish-crates: no hay crates publicables\n' >&2; exit 1; }

dirty_arguments=()
if [ "$allow_dirty" -eq 1 ]; then
    dirty_arguments=(--allow-dirty)
fi

if [ -n "$from" ]; then
    printf '%s\n' "$order" | grep -Fxq -- "$from" || {
        printf 'publish-crates: %s no es un crate publicable (¿está escrito igual que en Cargo.toml?)\n' "$from" >&2
        exit 2
    }
    order="$(printf '%s\n' "$order" | awk -v start="$from" '$0 == start { found=1 } found')"
fi

count="$(printf '%s\n' "$order" | wc -l | tr -d ' ')"
printf 'Crates en orden (%s): %s\n' "$count" "$(printf '%s' "$order" | tr '\n' ' ')"

status=0
index=0
while IFS= read -r crate; do
    [ -n "$crate" ] || continue
    index=$((index + 1))
    case "$mode" in
        check)
            printf '[%s/%s] %s: cargo package --list\n' "$index" "$count" "$crate"
            if ! output="$(cargo package -p "$crate" --list "${dirty_arguments[@]}" 2>&1)"; then
                printf 'publish-crates: `cargo package -p %s` falló\n' "$crate" >&2
                printf '%s\n' "$output" | tail -n 20 >&2
                status=1
                break
            fi
            ;;
        dry-run | execute)
            if [ "$mode" = "dry-run" ]; then
                printf '[%s/%s] %s: cargo publish --dry-run\n' "$index" "$count" "$crate"
                if ! cargo publish -p "$crate" --dry-run "${dirty_arguments[@]}"; then
                    printf 'publish-crates: el dry-run de %s falló; no se publicó nada\n' "$crate" >&2
                    status=1
                    break
                fi
            else
                printf '[%s/%s] %s: cargo publish\n' "$index" "$count" "$crate"
                if ! cargo publish -p "$crate" "${dirty_arguments[@]}"; then
                    printf 'publish-crates: %s falló; reanuda con --from %s\n' "$crate" "$crate" >&2
                    status=1
                    break
                fi
                # El índice tarda en ver la versión nueva, y el siguiente crate
                # la necesita para resolver.
                if [ "$index" -lt "$count" ]; then
                    sleep "$sleep_seconds"
                fi
            fi
            ;;
    esac
done <<<"$order"

if [ "$status" -eq 0 ]; then
    case "$mode" in
        check) printf 'publish-crates: %s crate(s) tienen lista de archivos válida; modo --dry-run o --execute para subirlos\n' "$count" ;;
        dry-run) printf 'publish-crates: %s crate(s) pasan el dry-run; usa --execute con el token\n' "$count" ;;
        execute) printf 'publish-crates: %s crate(s) publicados\n' "$count" ;;
    esac
fi
exit "$status"
