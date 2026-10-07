# Instrucciones de instalación y uso

Esta guía explica cómo instalar el workspace, crear un backend, configurar el entorno, ejecutar la demo y probar los starters. La documentación de referencia está enlazada desde el [índice](docs/indice.md).

## 1. Requisitos

- Rust estable 1.88 o posterior, con `rustc` y `cargo` disponibles en el `PATH`.
- Un compilador C (`cc` en Unix; `cl.exe` de Visual Studio Build Tools o `cc` en Windows) para la compilación de SQLite.
- En Linux, los paquetes de desarrollo de SQLite y `pkg-config` cuando la distribución no los aporte por defecto.
- Para `cargo linda migrate run`, SQLx CLI instalado por separado.

Los instaladores del repositorio **no instalan Rust**: validan que exista y que sea estable, ejecutan las comprobaciones del workspace, instalan `cargo-linda` y compilan Petclinic.

### Unix, macOS y Linux

Desde la raíz del checkout:

```sh
./install.sh
```

### Windows PowerShell

Desde la raíz del checkout:

```powershell
.\install.ps1
```

También se puede instalar la CLI sin ejecutar el instalador completo:

```sh
cargo install --path crates/linda-cli --force
```

Para compilar SQLx/SQLite, conserva el compilador C y las bibliotecas necesarias aunque omitas SQLx en los starters de tu aplicación.

## 2. Crear un proyecto

```sh
cargo linda new inventario --starters web,security,actuator-sqlx,validation,test
cd inventario
cargo run
```

La CLI también admite un directorio explícito:

```sh
cargo linda new inventario --starters web,data --path ./servicios/inventario
```

El nombre debe comenzar por una letra o dígito ASCII y contener solo letras, dígitos, `-` o `_`. El destino debe no existir previamente. La lista de starters se separa por comas; los duplicados se eliminan y un nombre desconocido produce un error.

El generador crea `Cargo.toml`, `src/main.rs`, `application.toml`, `application-dev.toml`, `.gitignore` y `README.md`. Si se selecciona un starter SQLx, también crea `migrations/1_create_generated_records.sql`. Si se selecciona `test`, crea `tests/generated_app.rs`.

Cuando `cargo-linda` se compila desde este checkout, el `Cargo.toml` generado apunta al crate local `crates/linda`; mantén disponible el checkout hasta compilar el proyecto. Si no encuentra el paquete local, utiliza la versión del paquete que se compiló.

### Crear proyectos con interfaz gráfica

```sh
cargo linda ui
```

Abre <http://127.0.0.1:8787>, configura el nombre, la edición de Rust (2024 por defecto o 2021), la versión numérica `major.minor.patch`, la descripción opcional y el puerto HTTP, elige los starters y descarga el proyecto ZIP. La descripción se añade a `Cargo.toml` y `README.md`; el puerto se escribe en `application.toml`. La interfaz escucha solo en loopback de forma predeterminada y termina con Ctrl-C. No la expongas a redes no confiables. Si la CLI viene del checkout actual, el proyecto descargado necesita que mantengas ese checkout disponible.

## 3. Ejecutar y recargar

Ejecución normal:

```sh
cargo run
```

Reinicio automático del backend al modificar archivos observados:

```sh
cargo linda run
```

Ejecución única a través de la CLI:

```sh
cargo linda run --no-watch
```

La CLI observa archivos `.rs`, `.toml`, `.sql`, `Cargo.toml` y `Cargo.lock`, omite `target`, `.git`, `.idea` y `.vscode`, y comprueba cambios aproximadamente cada 500 ms. Si la aplicación sigue activa, un cambio termina el árbol de procesos y vuelve a ejecutar `cargo run`. Si el proceso termina correctamente, el watcher finaliza; si falla, espera un cambio antes de reintentar. Ctrl-C detiene el watcher y su proceso hijo.

Este comando recarga **el backend Rust**. Angular, si se usa, se ejecuta por separado con `ng serve`; ver la [guía de Angular](docs/angular-integration.md).

## 4. Configurar perfiles y variables

El generador crea una configuración base `application.toml` y una configuración de desarrollo `application-dev.toml`. Una configuración habitual es:

```toml
[application]
name = "inventario"

[server]
address = "0.0.0.0:8080"

[database]
url = "sqlite://inventario.db?mode=rwc"
```

Las tablas TOML se aplanan a claves con puntos: `[server] address = ...` produce `server.address`. La carga de `Environment::from_directory` sigue este orden:

1. `application.toml`.
2. Los ficheros `application-<perfil>.toml`, en el orden de perfiles seleccionado.
3. Variables `LINDA_*`, que sobrescriben los valores anteriores.

El generador elige `dev` si no se define `LINDA_PROFILE`; cuando está definida, usa el perfil o la lista separada por comas indicada en esa variable. Ejemplos:

```sh
LINDA_PROFILE=prod cargo run
LINDA_SERVER__ADDRESS=0.0.0.0:9000 cargo run
LINDA_DATABASE_URL=sqlite://inventario.db?mode=rwc cargo run
```

`LINDA_SERVER__ADDRESS` se convierte en `server.address`; `__` separa niveles de tabla. `LINDA_PROFILE` es especial: selecciona perfiles y no se incorpora como una propiedad ordinaria. Los nombres de perfil aceptan ASCII alfanumérico, punto, guion y guion bajo.

Consulta [Configuración y perfiles](docs/configuracion.md) para precedencia, aplanamiento, conversión de tipos y casos límite.

## 5. Migraciones SQLite

`data-sqlx` y `actuator-sqlx` usan SQLite. La aplicación generada lee `database.url`, aplica las migraciones de `migrations/` al arrancar con `SqliteDatabase::run_migrations` y después utiliza `SqliteRepository`.

Crear una migración:

```sh
cargo linda migrate add crear_productos
```

El comando crea un archivo versionado `<número>_crear_productos.sql` y un encabezado de ejemplo. Edita el SQL antes de volver a ejecutar la aplicación.

El comando siguiente delega en el ejecutable externo `sqlx`:

```sh
cargo install sqlx-cli --no-default-features --features sqlite
export DATABASE_URL='sqlite://inventario.db?mode=rwc'
cargo linda migrate run
```

En PowerShell configura la variable con `$env:DATABASE_URL = 'sqlite://inventario.db?mode=rwc'`. `cargo linda migrate run` requiere `sqlx` CLI y `DATABASE_URL` (o la configuración que reconozca ese CLI); no lee automáticamente `database.url` desde `application.toml`. En cambio, `SqliteDatabase::run_migrations` recibe un directorio explícito y se ejecuta dentro de la aplicación.

Para la diferencia entre repositorio JSON y relacional, transacciones y migraciones, consulta [Datos y transacciones](docs/datos.md).

## 6. Probar la API de ejemplo

Inicia Petclinic desde la raíz del repositorio:

```sh
cargo run --manifest-path examples/petclinic-rust/Cargo.toml
```

Endpoints principales:

```text
GET    /api/v1/pets
GET    /api/v1/pets/{id}
POST   /api/v1/pets    (422 + application/problem+json ante datos inválidos)
PUT    /api/v1/pets/{id}
PATCH  /api/v1/pets/{id}
DELETE /api/v1/pets/{id}
GET    /actuator/health
GET    /actuator/health/liveness
GET    /actuator/health/readiness
GET    /actuator/prometheus
GET    /openapi.json
```

En Axum 0.7, la sintaxis de ruta que aparece en el código Rust es `/:id`; `{id}` se muestra aquí como notación HTTP/OpenAPI. Petclinic usa SQLite file-backed en `petclinic.db`, ejecuta `migrations/1_create_pets.sql` y siembra a Milo cuando la tabla está vacía.

Crear una mascota:

```sh
curl -i -X POST http://127.0.0.1:8080/api/v1/pets \
  -H 'content-type: application/json' \
  -d '{"name":"Luna","species":"cat"}'
```

Una entrada inválida (por ejemplo, `name` vacío) recibe `422 Unprocessable Content` con `Content-Type: application/problem+json` y una lista de campos/códigos, sin incluir el valor rechazado:

```sh
curl -i -X POST http://127.0.0.1:8080/api/v1/pets \
  -H 'content-type: application/json' \
  -d '{"name":"  ","species":"cat"}'
```

La demo no representa un sistema completo de usuarios ni instala automáticamente JWT middleware en sus rutas protegidas de ejemplo; revisa [Seguridad](docs/seguridad.md) antes de exponer servicios.

## 7. Ejecutar la aplicación fullstack Angular + Linda

La UI lista pacientes, abre fichas, registra, edita y elimina mascotas contra la API Rust. Necesitas Node.js 22.22.3+ y npm 10+, además del toolchain Rust para la API. Mantén dos terminales abiertas desde la raíz del repositorio.

**Terminal 1 — API**

```sh
cargo run --manifest-path examples/petclinic-rust/Cargo.toml
```

**Terminal 2 — frontend**

```sh
cd examples/petclinic-angular
npm ci
npm start
```

Abre <http://localhost:4200>. El servidor Angular enlaza `0.0.0.0:4200` y reenvía `/api`, `/actuator` y `/openapi.json` a Linda en el puerto 8080. El browser solo usa rutas relativas, así el flujo de desarrollo no depende de CORS. Para más detalles y build de producción, consulta [Petclinic Angular](examples/petclinic-angular/README.md) y [Integración con Angular](docs/angular-integration.md).

## 8. Verificación del workspace

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo check -p linda --all-features
cargo check -p linda-starter-data --features sqlx
cargo check -p linda-starter-validation
cargo test --workspace
cargo test -p linda-starter-validation
cargo test -p linda-starter-data --features sqlx
cargo test -p linda-starter-actuator --features sqlx
cargo clippy --workspace --all-targets -- -D warnings
```

Para inspeccionar macros expandidas:

```sh
cargo install cargo-expand
cargo expand --manifest-path examples/petclinic-rust/Cargo.toml --bin petclinic-rust
```

El instalador comprueba formato, build, tests, Clippy, instala la CLI y compila la demo. La expansión con `cargo expand` es opcional en los scripts de instalación cuando la herramienta no está instalada. Ver [Pruebas y desarrollo](docs/testing-y-desarrollo.md).
