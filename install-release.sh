#!/usr/bin/env sh
# Instala el binario `cargo-linda` de una release publicada, sin toolchain.
#
#   curl -fsSL https://raw.githubusercontent.com/Sergiio12/linda-framework/main/install-release.sh | sh
#
# Descarga el archivo de la plataforma, **comprueba su SHA-256** contra el que
# publica la release y deja el binario en tu `PATH`. No compila nada: sirve en
# una máquina sin Rust. Los proyectos que genere sí necesitan un toolchain de
# Rust (o los crates publicados), porque son aplicaciones Rust.
#
# Variables (todas opcionales):
#
#   LINDA_VERSION=0.1.0        versión a instalar (por defecto, la última release)
#   LINDA_RELEASE_BASE=<url>   base de descarga (por defecto, GitHub Releases)
#   LINDA_INSTALL_DIR=<dir>    destino del binario (por defecto, ~/.cargo/bin)
set -eu

repository="Sergiio12/linda-framework"
release_base="${LINDA_RELEASE_BASE:-https://github.com/$repository/releases/download}"
install_dir="${LINDA_INSTALL_DIR:-${CARGO_HOME:-$HOME/.cargo}/bin}"
version="${LINDA_VERSION:-}"

fail() {
  printf 'install-release.sh: %s\n' "$*" >&2
  exit 1
}

command -v curl >/dev/null 2>&1 || fail "falta curl; instálalo y vuelve a intentarlo"
command -v tar >/dev/null 2>&1 || fail "falta tar; instálalo y vuelve a intentarlo"

# La plataforma, en el triple que usan los nombres de los archivos.
system="$(uname -s)"
machine="$(uname -m)"
case "$system" in
  Linux)
    case "$machine" in
      x86_64 | amd64) target="x86_64-unknown-linux-gnu" ;;
      aarch64 | arm64) target="aarch64-unknown-linux-gnu" ;;
      *) fail "no hay archivo para Linux $machine" ;;
    esac
    ;;
  Darwin)
    case "$machine" in
      x86_64) target="x86_64-apple-darwin" ;;
      arm64 | aarch64) target="aarch64-apple-darwin" ;;
      *) fail "no hay archivo para macOS $machine" ;;
    esac
    ;;
  MINGW* | MSYS* | CYGWIN*)
    case "$machine" in
      x86_64 | amd64) target="x86_64-pc-windows-msvc" ;;
      *) fail "no hay archivo para Windows $machine" ;;
    esac
    ;;
  *)
    fail "sistema no soportado: $system $machine (compila desde el código: ./install.sh)"
    ;;
esac

if [ -z "$version" ]; then
  # GitHub redirige `/releases/latest` al tag publicado más reciente; con la URL
  # efectiva se evita depender de la API y de sus límites de peticiones.
  effective="$(curl -fsSIL -o /dev/null -w '%{url_effective}' "https://github.com/$repository/releases/latest" 2>/dev/null || true)"
  version="${effective##*/tag/v}"
  case "$version" in
    "" | */*) fail "no se pudo averiguar la última versión; pasa LINDA_VERSION=x.y.z" ;;
  esac
fi

archive="linda-$version-$target.tar.gz"
url="$release_base/v$version/$archive"
temporary="$(mktemp -d)"
trap 'rm -rf "$temporary"' EXIT INT TERM

printf 'Descargando %s (%s)…\n' "$url" "$target"
curl -fsSL "$url" -o "$temporary/$archive" || fail "no se pudo descargar $url"
curl -fsSL "$url.sha256" -o "$temporary/$archive.sha256" || fail "no se pudo descargar $url.sha256"

expected="$(awk '{print $1}' "$temporary/$archive.sha256")"
if command -v sha256sum >/dev/null 2>&1; then
  actual="$(sha256sum "$temporary/$archive" | awk '{print $1}')"
elif command -v shasum >/dev/null 2>&1; then
  actual="$(shasum -a 256 "$temporary/$archive" | awk '{print $1}')"
else
  fail "falta sha256sum o shasum para comprobar la descarga"
fi
[ "$expected" = "$actual" ] || fail "el SHA-256 no coincide: esperado $expected, descargado $actual"

tar -xzf "$temporary/$archive" -C "$temporary" || fail "no se pudo descomprimir $archive"
binary="$temporary/linda-$version-$target/cargo-linda"
[ -f "$binary" ] || [ -f "$binary.exe" ] || fail "$archive no trae el binario"
[ -f "$binary" ] && binary="$binary" || binary="$binary.exe"

mkdir -p "$install_dir" || fail "no se pudo crear $install_dir"
cp "$binary" "$install_dir/cargo-linda"
chmod +x "$install_dir/cargo-linda"

printf 'Instalado: %s\n' "$install_dir/cargo-linda"
"$install_dir/cargo-linda" --version
case ":$PATH:" in
  *":$install_dir:"*) ;;
  *) printf 'Añade %s a tu PATH para usar `cargo linda`.\n' "$install_dir" ;;
esac
printf 'Para crear un proyecto: cargo linda new mi-app --starters web,data-sqlx\n'
printf 'Los proyectos generados necesitan Rust (https://rustup.rs) para compilarse.\n'
