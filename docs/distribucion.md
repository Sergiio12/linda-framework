# Distribución y releases

Esta guía describe cómo se produce lo que se descarga quien usa Linda y cómo
verificarlo sin depender de GitHub. La versión `0.1.x` es utilizable y se
distribuye, pero su API todavía no es estable (ver el final de
[el índice](indice.md)).

## Qué se distribuye

| Qué | Dónde | Para quién |
| --- | --- | --- |
| Los 12 crates de `crates/` | crates.io | Quien añade `linda = "0.1"` a su `Cargo.toml` |
| El binario `cargo-linda` | GitHub Releases, `linda-<versión>-<triple>.tar.gz` (Unix) y `.zip` (Windows) | Quien quiere la CLI sin compilar nada |
| El instalador de release | `install-release.sh` (Unix) y `install-release.ps1` (Windows) | Quien solo quiere el binario |
| El instalador de checkout | `install.sh` / `install.ps1` | Quien desarrolla el framework |

Los tres salen de la misma versión: la del workspace (`Cargo.toml`), y el tag de
la release es `v<versión>`. `tools/package-release.sh --tag v0.1.0` **falla** si
el tag y el manifiesto no coinciden, porque un artefacto que dice una versión
que no es la que compiló es peor que no tener artefacto.

## El framework como biblioteca

El repositorio tiene dos partes y una sola es la biblioteca:

| Parte | Qué es | Dónde vive |
| --- | --- | --- |
| El framework | Los 12 crates que se publican en crates.io | `crates/`, es el workspace de Cargo |
| La demo | Una aplicación que lo consume | `examples/petclinic-rust`, con su propio workspace |

La demo está en `exclude` del workspace y declara su propio `[workspace]`, así que
`cargo package`, `cargo publish` y el empaquetado de la release solo ven el
framework. La demo no es un caso especial: consume `linda` **por versión**, como
lo haría cualquiera, y usa `path` como atajo para trabajar contra el código de al
lado:

```toml
[dependencies]
linda = { version = "0.1.0", path = "../../crates/linda", default-features = false, features = [
    "web",
    "data-sqlx",
    "actuator-sqlx",
    "security",
    "validation",
] }
```

Eso significa que puedes copiar esas líneas en tu propio `Cargo.toml`, quitar el
`path` y publicar tu aplicación sin tocar nada más. Es el mismo reparto que hace
Spring Boot: el framework son librerías versionadas y las aplicaciones de ejemplo
son consumidoras con su propia versión.

### Cómo consume un proyecto

```toml
[dependencies]
linda = { version = "0.1", features = ["web", "data-sqlx", "actuator-sqlx"] }
```

Los starters son crates independientes, como `spring-boot-starter-web` o
`spring-boot-starter-data-jpa`: la fachada `linda` los activa por feature y, si
prefieres depender de uno solo, cada starter se puede declarar aparte
(`linda-starter-web = "0.1"`). Las versiones de los 12 crates avanzan juntas: la
del workspace en `[workspace.package]` y las de `[workspace.dependencies]`, que
es el "bill of materials" contra el que cada crate resuelve sus dependencias
internas.

### Por qué las dependencias internas llevan versión

`cargo publish` reescribe cada dependencia interna a una versión del registro: un
`path` suelto no se puede publicar, porque quien descargue el crate no tiene el
repositorio. Por eso los manifiestos usan la herencia del workspace —

```toml
linda-core = { version = "0.1.0", path = "crates/linda-core" }   # [workspace.dependencies]
linda-core.workspace = true                                      # en cada crate
```

— y `tools/check-library-packaging.py` comprueba que no se rompa:

```sh
python3 tools/check-library-packaging.py            # manifiestos
python3 tools/check-library-packaging.py --package  # además empaqueta los 12 crates
```

Comprueba que el workspace es solo `crates/`, que ninguna dependencia entre
miembros es un `path` sin versión, que los pines del `[workspace.dependencies]`
coinciden con la versión del workspace y que la demo está fuera, con su propio
workspace y pidiendo el framework por versión. `--package` es la prueba real:
cargo construye cada artefacto desde su manifiesto reescrito, que es lo que hace
`cargo publish`. **Requiere que las dependencias internas de esa versión ya estén
en el registro**: no sirve como requisito previo a la primera publicación.
El CI ejecuta la guarda de manifiestos en cada push; la release publica en orden
topológico y Cargo verifica cada artefacto cuando sus dependencias ya existen.
No se ejecuta un `--dry-run` global antes, por el mismo motivo.

## Cortar una release

1. Sube la versión en `[workspace.package] version` de `Cargo.toml`.
2. Añade el commit y el push.
3. Crea el tag y súbelo: `git tag v0.1.0 && git push origin v0.1.0`.

El workflow [`.github/workflows/release.yml`](../.github/workflows/release.yml)
hace el resto:

1. **`crates`** comprueba los manifiestos (`tools/check-library-packaging.py`),
   pasa un `cargo publish --dry-run` y publica en crates.io **en el orden que
   impone el registro**. El orden no está escrito a mano: se calcula del grafo
   de `cargo metadata`, así que un crate nuevo entra solo. Los paquetes con
   `publish = false` —el ejemplo Petclinic— quedan fuera.
2. **`binaries`** empaqueta una matriz de plataformas con
   `tools/package-release.sh`, que compila, arma el archivo **y comprueba que
   arranca** antes de subirlo como artefacto del workflow.
3. **`release`** reconstruye un `SHA256SUMS` con todos los archivos, lo verifica
   y publica la GitHub Release: si `CHANGELOG.md` tiene una sección para la
   versión del tag, esas son las notas; si no, se generan solas.

Los crates van **antes** que la release a propósito: un binario publicado genera
proyectos que dependen de `linda = "<versión>"` de crates.io, así que anunciar la
descarga antes de que existan los crates deja a quien la usa con un proyecto que
no compila.

`workflow_dispatch` permite lanzarlo a mano: sin tag solo empaqueta los
artefactos del workflow (no crea release) y el input `publish_crates` decide si
se publica en crates.io. El token vive en el secreto `CARGO_REGISTRY_TOKEN`.

Si el run encolado al pushear el tag muere sin ejecutar nada (por ejemplo, por
un problema de facturación de GitHub Actions), no hace falta borrar y re-crear
el tag: el workflow se puede relanzar **sobre el propio tag** y hace la release
completa (crates, binarios y GitHub Release con sus notas del CHANGELOG):

```bash
gh workflow run release.yml --ref v0.1.0
```

## Qué lleva cada archivo

`linda-<versión>-<triple>.tar.gz` (y su `.sha256`) contiene:

```
linda-0.1.0-x86_64-unknown-linux-gnu/
  cargo-linda      # el binario, perfil release (strip + LTO thin)
  LICENSE-MIT
  README.md
```

Los objetivos de Windows reciben **los dos formatos**: el `.zip` es el que lee
`install-release.ps1` (y el que espera `Expand-Archive`), y el `.tar.gz` queda
para quien use Git Bash, que es lo que lee `install-release.sh`:

```
linda-0.1.0-x86_64-pc-windows-msvc.zip
  linda-0.1.0-x86_64-pc-windows-msvc/
    cargo-linda.exe
    LICENSE-MIT
    README.md
```

Triples publicados: `x86_64-unknown-linux-gnu`,
`aarch64-unknown-linux-gnu` (enlazado cruzado con
`gcc-aarch64-linux-gnu`), `aarch64-apple-darwin`, `x86_64-apple-darwin`
(compilado en el mismo runner arm64) y `x86_64-pc-windows-msvc`.

En Linux el binario enlaza dinámicamente con la libc del runner: necesita
**glibc 2.34 o posterior** (Ubuntu 22.04, Debian 12, RHEL 9 y siguientes). Una
build estática con `x86_64-unknown-linux-musl` eliminaría ese requisito; no está
en la matriz todavía.

## Instalar el binario

```sh
curl -fsSL https://raw.githubusercontent.com/Sergiio12/linda-framework/main/install-release.sh | sh
```

[`install-release.sh`](../install-release.sh) deduce el triple de la plataforma,
descarga el archivo y su `.sha256`, **verifica el checksum antes de instalar** y
deja el binario en `~/.cargo/bin` (o en `LINDA_INSTALL_DIR`). Si el checksum no
coincide, no instala nada y falla con el detalle. Variables: `LINDA_VERSION`
(por defecto, la última release), `LINDA_RELEASE_BASE` y `LINDA_INSTALL_DIR`.

La alternativa sin descargar archivos es `cargo install cargo-linda`, que
compila desde crates.io.

En ambos casos, **los proyectos generados son aplicaciones Rust**: necesitan un
toolchain para compilarse. Si el binario no encuentra un checkout de Linda con
`crates/linda` a mano, genera la dependencia por versión
(`linda = { version = "0.1.0", ... }`), y esa versión tiene que estar publicada
en crates.io. Con el checkout al lado, la dependencia es una ruta local y no hace
falta publicar nada.

## Verificar una release sin GitHub

Todo lo que hace el workflow se puede reproducir en local (Rust estable
instalado):

```sh
tools/package-release.sh                    # archivo + checksum + arranque, en dist/
tools/package-release.sh --tag v0.1.0       # exige que el tag cuadre con la versión
tools/publish-crates.sh                     # lista archivos; no compila ni publica
tools/publish-crates.sh --dry-run           # `cargo publish --dry-run` (necesita red)
tools/publish-crates.sh --execute           # publica, en orden
```

Para probar el instalador sin publicar nada, sirve `dist/` con la estructura que
espera (`<base>/v<versión>/<archivo>`):

```sh
mkdir -p /tmp/release-http/v0.1.0
cp dist/linda-0.1.0-x86_64-unknown-linux-gnu.tar.gz* /tmp/release-http/v0.1.0/
(cd /tmp/release-http && python3 -m http.server 8999 --bind 127.0.0.1) &
LINDA_VERSION=0.1.0 LINDA_RELEASE_BASE=http://127.0.0.1:8999 \
  LINDA_INSTALL_DIR=/tmp/linda-install sh install-release.sh
```

Eso es exactamente lo que se comprobó para la `0.1.0`: descarga, checksum,
instalación y `cargo linda --version` desde el binario instalado. Con el archivo
alterado a propósito, el instalador se niega a instalar y explica por qué.

En Windows, el empaquetado y la prueba son los mismos, con los scripts nativos:

```powershell
.\tools\package-release.ps1 -Tag v0.1.0     # build + .zip + .sha256 + arranque
.\install-release.ps1 -ArchivePath .\dist\linda-0.1.0-x86_64-pc-windows-msvc.zip `
    -InstallDir $env:TEMP\linda-prueba -NoPathUpdate
.\tests\install-release-smoke.ps1            # rechaza archivos malos, sin red
```

El smoke test comprueba lo que el instalador **rechaza** (archivo sin checksum,
checksum que no cuadra, archivo sin `cargo-linda.exe`, ruta que no existe) porque
esa es su propiedad de seguridad; el camino de éxito con el binario real lo
ejecuta el job de Windows del workflow de release, que instala desde el `.zip`
recién construido y comprueba que el binario instalado responde. Los bloques de
PowerShell del propio workflow los revisa `tools/check-powershell-syntax.py`,
que además destapa `"$var.algo"` dentro de una cadena (PowerShell lo lee como
propiedad y concatena el vacío; en estos scripts se escribe `"${var}.algo"`).

Localmente, sin Windows, los scripts se comprueban sintácticamente —y ese chequeo
no necesita el runner:

```sh
python3 -m pip install tree-sitter tree-sitter-powershell pyyaml
python3 tools/check-powershell-syntax.py
```

## Notas de compatibilidad

- El perfil `release` del workspace usa `lto = "thin"` y `strip = true`: el
  binario que se descarga pesa menos de la mitad y no lleva símbolos. A cambio,
  la primera compilación en release de cada cambio de perfil es más lenta (unos
  minutos en el workspace completo).
- El binario no necesita Cargo ni Rust para arrancar; solo la libc.
- En Windows el binario enlaza con el runtime de MSVC: no necesita Visual Studio
  para ejecutarse, pero sí lo necesita quien compile el framework desde el código
  (ver [Windows](windows.md)).
- Los scripts de PowerShell se escriben en ASCII a propósito: Windows PowerShell
  5.1 lee un `.ps1` sin BOM con la página de códigos del sistema, así que un `…`
  en UTF-8 se ve como `â€¦` en la consola.
- `cargo linda` funciona como subcomando de Cargo: el archivo se llama
  `cargo-linda` y Cargo lo encuentra en el `PATH`.
- El instalador de checkout (`install.sh`) sigue siendo la vía para desarrollar
  el framework: valida la versión de Rust, ejecuta formato, comprobaciones,
  tests y Clippy, y después instala la CLI y compila el ejemplo.

### Pruebas del controlador de publicación sin red

```sh
python3 tests/publish-crates-smoke.py -v
```

El CI ejecuta estas pruebas con un `cargo` simulado: comprueban el orden de
las dependencias, la exclusión de crates no publicables, la reanudación por
nombre exacto, el modo dry-run y la detención al primer fallo. No requieren
token ni acceden al registro. No sustituyen la compilación y verificación
real del paquete que realiza `cargo publish`.

## Consumo en proyectos externos con `--source` (`git`, `crates-io`, `path`)

Cuando creas un servicio nuevo con `cargo linda new` o `cargo linda init`, puedes elegir explícitamente cómo debe resolver `Cargo.toml` la dependencia `linda`, evitando editar manifiestos a mano al compartir repositorios con tu equipo:

```powershell
# 1. Consumir desde GitHub (sin publicar aún en crates.io) — ideal para equipos
cargo linda new ventas-api `
  --architecture clean `
  --db postgres `
  --source git `
  --git-branch main `
  --with-env --dbeaver --agents

# 2. Consumir fijando un tag inmutable de release
cargo linda new cobros-api --architecture clean --db mssql --source git --git-tag v0.1.0

# 3. Consumir desde crates.io (una vez ejecutado tools/publish-crates.sh --execute)
cargo linda new catalogo-api --architecture clean --db sqlite --source crates-io

# 4. Desarrollo local monorepo apuntando a un checkout específico en Windows 10
cargo linda new lab-api --source path --linda-path C:\dev\linda-framework\crates\linda
```

