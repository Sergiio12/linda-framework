# CLI, generador y starters

`cargo-linda` se instala como subcomando de Cargo y se invoca como `cargo linda`. También acepta la forma binaria `cargo-linda`. Incluye `cargo linda ui`, una interfaz gráfica web local al estilo Initializr para configurar y descargar proyectos ZIP.

## Comandos

```text
cargo linda new <nombre> [--starters lista] [--path directorio]
cargo linda ui [--host 127.0.0.1] [--port 8787] [--qr]
cargo linda run [--no-watch] [--qr] [-- argumentos-de-cargo-run]
cargo linda migrate add <nombre>
cargo linda migrate run
cargo linda --version
cargo linda --help
```

### `run`

`cargo linda run` arranca la aplicación con el watcher (o una sola vez con `--no-watch`), muestra el QR del arranque con `--qr` y le pasa las variables de `./.env`: las que el proceso del CLI ya exporta se respetan, así que `LINDA_DATABASE_URL=... cargo linda run` sigue ganando al archivo. Un `.env` con una línea ilegible detiene el arranque con el número de línea en vez de dejar a la aplicación con media configuración. El watcher vigila Rust, TOML, SQL, `Cargo.lock` y `.env`: editarlo reinicia la aplicación igual que editar `application.toml`.

Los proyectos generados traen `.env.example` (el `.env` real está en `.gitignore`) con los nombres comentados: perfil, dirección del servidor y, cuando el proyecto usa base de datos, la cadena de conexión.

### `config`

`cargo linda config` es el homólogo en terminal de `/actuator/env`: usa el mismo `Environment` que la aplicación al arrancar, así que la CLI y el servicio no pueden discrepar sobre qué valor gana.

- `cargo linda config show` lista las fuentes de mayor a menor prioridad con los valores que aporta cada una —también los que quedaron anulados— y enmascara las claves con aspecto de credencial.
- `cargo linda config show --json` imprime el payload de `/actuator/env` (`activeProfiles` y `propertySources` con `value` y `origin`), útil para scripts y diffs.
- `cargo linda config get <clave>` imprime el valor ganador con su origen y, si hubo anulaciones, la lista de valores que quedaron por debajo, de menor a mayor prioridad.
- `cargo linda config set <clave> <valor>` escribe el valor en el archivo que debe poseerlo (ver más abajo) sin tocar el resto del archivo: comentarios, líneas en blanco y claves vecinas quedan como estaban. Los enteros y los booleanos se escriben tal cual, el resto entre comillas —así `server.address = "0.0.0.0:8080"` no rompe el TOML—, y `--raw` respeta lo que ya venga en TOML (`--raw '["https://app.example.com"]'`). Al terminar recarga con el mismo lector que la aplicación y muestra el valor ganador; si otra fuente (`LINDA_*`, otro archivo) lo tapa, lo dice en vez de dar el cambio por hecho. `--dry-run` imprime el archivo resultante sin escribirlo.
- `cargo linda config unset <clave>` elimina la clave y, si la tabla se queda sin ninguna, también su cabecera. Si la clave no está en ese archivo, lo reporta en vez de fingir que la quitó.
- `cargo linda config export` vuelca la configuración efectiva como un documento que la aplicación vuelve a leer: `--format env` (por defecto) escribe un `.env` con una línea `LINDA_*` por propiedad, y `--format toml` un documento plano de claves punteadas con todos los valores entre comillas. Las credenciales salen enmascaradas salvo `--include-secrets`; las claves que no tienen nombre de variable (`logging.max_size`) se omiten y se listan, tanto en el aviso de stderr como en una línea `# skipped:` dentro del documento. `--output <archivo>` lo escribe en lugar de imprimirlo y se niega a pisar un archivo existente sin `--force`.
- `cargo linda config diff [<directorio>]` compara dos entornos: `-` lo que solo está a la izquierda, `+` lo que solo está a la derecha y `~` lo que cambia de valor, con el origen de cada uno, en orden alfabético. Sin argumento compara el mismo proyecto bajo otro perfil (`--against-profile <perfil>`, repetible); con un directorio compara dos proyectos bajo los mismos perfiles. Los valores salen enmascarados, y `--json` devuelve el informe (`added`, `removed`, `changed`, `unchanged`) para scripts. Hace falta una segunda parte: sin directorio ni `--against-profile` la orden no compara nada y se rechaza.

`config set` escribe `application.toml`, o `application-<perfil>.toml` con un único `--profile`: un valor que solo aplica a un perfil vive en su archivo, y más de un perfil exigiría escribir varios archivos a la vez, así que se rechaza. Si la clave existe en el archivo, se reemplaza en su línea (conservando el comentario final); si no, se añade a la tabla que la posee y, cuando esa tabla no existe, se escribe con la clave punteada antes de la primera cabecera, que es el único sitio donde sigue siendo una clave de nivel superior. Un valor que pisaría una tabla (`server` cuando existe `[server]`) o una clave ya definida más profundo se rechaza con un mensaje en lugar de producir un archivo inválido.

`--directory <directorio>` lee otro proyecto y `--profile <perfil>` añade `application-<perfil>.toml` (repetible). Sin `--profile` y sin `LINDA_PROFILE`, la CLI asume `dev`, igual que un proyecto generado; `LINDA_*` sigue sobrescribiendo después. Una clave desconocida o un argumento mal formado terminan con código de salida distinto de cero.

```text
$ cargo linda config show
Configuration sources in order of precedence (highest first) for the active profiles [dev]:

linda.environment
  server.address = 127.0.0.1:9090

application-dev.toml
  logging.level = debug
  server.address = 0.0.0.0:8080

application.toml
  application.name = catalog-demo
  database.password = ****

$ cargo linda config set server.port 9090 --profile prod
updated application-prod.toml
server.port = 9090 (application-prod.toml)

$ cargo linda config diff ../catalog-other
Comparing . [dev] with ../catalog-other [dev]:

- logging.level = debug (application-dev.toml)
+ cache.ttl-seconds = 60 (application.toml)
~ server.port: 8080 (application-dev.toml) -> 9090 (application-dev.toml)

1 added, 1 removed, 1 changed, 4 unchanged

$ cargo linda config export --format env --output .env.frozen
wrote 12 line(s) to .env.frozen
# stderr: `logging.max_size` no tiene nombre `LINDA_*` y se omite
```

Un `.env` exportado es exactamente lo que `Environment::from_directory` —y por tanto
`cargo linda run`— lee: cada `LINDA_*` fija la propiedad que
deletrea, así que copiarlo al lado de la aplicación reproduce los mismos valores.
Guardar la configuración de un entorno concreto (o la de un arranque que funciona)
es así una línea, y `config export --format toml` da la misma foto como TOML plano
para quien prefiera un archivo de configuración.

```text
$ cargo linda config export --format toml --include-secrets
# Effective configuration of . for the active profiles [dev], as flat TOML.
# Every key is a dotted path and every value a string, so reading it
# back gives the same properties.
# Credentials are written in the clear: keep this file out of Git.
application.name = "catalog-demo"
cache.default-ttl = "30s"
database.password = "s3cret"
logging.level = "debug"
"logging.level.root" = "DEBUG"
server.port = "8080"
```

Las dos claves de `logging` van entre comillas enteras porque `logging.level` y
`logging.level.root` no pueden ser a la vez valor y tabla: citadas, cada una es una
única clave plana con puntos en el nombre, que es justo la forma en que el lector la
vuelve a encontrar.

### `new`

`new` crea un proyecto Rust en el directorio indicado, que no debe existir todavía. Si se omite `--starters`, el starter predeterminado es `web`. Los valores admitidos son:

```text
web, data, data-sqlx, data-postgres, data-mysql, data-mariadb, data-mssql, data-oracle,
security, actuator, actuator-sqlx, actuator-postgres, actuator-mysql,
actuator-mariadb, actuator-mssql, actuator-oracle,
validation, test
```

La lista se separa por comas; los nombres se validan exactamente y duplicados se deduplican. El nombre del paquete comienza por ASCII alfanumérico y después solo permite ASCII alfanumérico, `-` y `_`. El proyecto usa Rust Edition 2024 por defecto; la interfaz gráfica también permite elegir 2021.

Archivos comunes generados:

```text
Cargo.toml
src/main.rs
application.toml
application-dev.toml
.gitignore
README.md
```

Todos los proyectos generados aplican `logging.level.*` al arrancar (con `[logging] level` en `application-dev.toml` como atajo del nivel por defecto), registran el arranque con los macros `log_*!` en lugar de `println!` y lo documentan en su README. Todos enlazan `application.name` desde `application.toml` con `#[linda::configuration_properties(prefix = "application")]` y usan el nombre en el mensaje de arranque. Los que incluyen `actuator*` crean además un `ApplicationContext`, registran el struct de configuración como bean y lo adjuntan al Actuator, de modo que `/actuator/beans`, `/actuator/configprops`, `/actuator/conditions` y `/actuator/refresh` funcionan desde el primer arranque: los proyectos con actuator adjuntan también sus `ConfigurationSources`, así que `POST /actuator/refresh` relee `application.toml` (y los ficheros del perfil activo) sin reiniciar y re-enlaza el struct de configuración. El bean de diagnóstico se registra con `register_named_if_profile`, así que aparece en `/actuator/conditions` como positivo en `dev` y como negativo (con los perfiles activos) en cualquier otro perfil. Los proyectos web con `actuator` cierran con `context.shutdown().await` después de que `serve` drene las peticiones HTTP, de modo que los trabajos en curso terminan su ejecución. El proyecto con actuator registra además un trabajo cron de ejemplo —`nightly`, `cron = "0 0 3 * * *"`, generado junto al `ApplicationContext`— para que el calendario, su expresión y su próxima ocurrencia aparezcan en `/actuator/jobs` desde el primer arranque. Los starters SQL crean un directorio `migrations/`; PostgreSQL y MySQL también generan `compose.yaml` para desarrollo local. `test` crea `tests/generated_app.rs`. El `README.md` generado está en español. El `Cargo.toml` generado define un workspace aislado para que Cargo no incorpore accidentalmente el proyecto a otro workspace.

Si Linda está disponible en el árbol de `CARGO_MANIFEST_DIR` de `cargo-linda`, el manifest generado apunta a `crates/linda` local. De lo contrario, usa la versión del paquete con la que se compiló la CLI. En la primera situación el checkout debe seguir presente al compilar el proyecto.

**Importante:** `security` activa dependencias/características; no crea endpoints de login ni agrega automáticamente JWT middleware a `main.rs`. `data` y `data-*` por sí solos tampoco levantan HTTP; `web`, `test`, `validation`, `actuator` y `actuator-*` sí producen un router/servidor. Solo se puede seleccionar un motor SQL por proyecto. Los starters PostgreSQL/MySQL incluyen credenciales de desarrollo para Docker Compose: cámbialas y no las uses en producción. Cada starter genera un punto de partida, no una aplicación de negocio completa.

### `ui`

```sh
cargo linda ui
```

Inicia Linda Initializr en `http://127.0.0.1:8787`. Configura el nombre del paquete, la edición de Rust (2024 por defecto o 2021), su versión numérica `major.minor.patch`, una descripción opcional y el puerto HTTP (8080 por defecto; rango 1–65535); después elige los starters, selecciona SQLite, PostgreSQL o MySQL, revisa las vistas previas de `Cargo.toml` y `application.toml` y descarga un ZIP con el proyecto. Solo se permite un motor SQL por proyecto. La descripción se incluye en `Cargo.toml` y `README.md`; el puerto se usa cuando los starters elegidos activan HTTP. Las versiones no admiten prefijos con cero ni sufijos prerelease. El servidor se enlaza a loopback por defecto y se detiene con Ctrl-C. `--host` y `--port` permiten cambiar la dirección; no expongas el generador a una red no confiable. `--qr` imprime además un código escaneable para abrir el Initializr desde otro dispositivo (ver «Códigos QR desde la terminal»). Si la CLI se instaló desde un checkout sin publicar, el proyecto descargado referencia ese crate local y debes conservar el checkout. Las versiones publicadas podrán generar dependencias versionadas.

El contrato HTTP que consume la página está probado contra el router real: `crates/linda-cli/src/ui.rs` (8 tests) recorre la tabla de rutas sin abrir un socket —`GET /`, el catálogo de starters y los valores por defecto con los nombres de campo que lee el JavaScript— y comprueba que `POST /api/projects` devuelve un ZIP (`application/zip`, con su `Content-Disposition`) cuyo `Cargo.toml` y `application.toml` llevan el nombre, la versión, la edición y el puerto pedidos. Un nombre que se escapa del directorio recibe `400` con `{"message":...}`, un JSON malformado `400`, un campo que falta `422`, un `Content-Type` que no es JSON `415` y un cuerpo de más de 32 KiB `413`: la página siempre recibe una respuesta.

### `run`

Sin `--no-watch`, recorre el proyecto y calcula una firma de archivos `.rs`, `.toml`, `.sql`, `Cargo.toml` y `Cargo.lock`. Ignora directorios `target`, `.git`, `.idea` y `.vscode`. Al cambiar un archivo, termina Cargo y el proceso de la aplicación y vuelve a lanzar `cargo run`. El proceso de aplicación que termina con éxito finaliza el watcher; si termina con error, el watcher espera un cambio y reintenta. Ctrl-C detiene el conjunto de procesos.

```sh
cargo linda run
cargo linda run --no-watch
cargo linda run --bin servicio --features debug
cargo linda run -- --argumento-de-la-aplicacion
```

La CLI no vigila ni reinicia el frontend; Nexo Taller usa Vite (`npm run dev`) en un proceso aparte para la recarga de TypeScript/CSS.

### `migrate`

`cargo linda migrate add nombre` normaliza el nombre a minúsculas ASCII y guiones bajos y crea `migrations/<versión>_<nombre>.sql`. La versión usa el timestamp actual en nanosegundos y se ajusta para superar las versiones SQL existentes. El fichero contiene comentarios iniciales para completar el SQL.

`cargo linda migrate run` ejecuta `sqlx migrate run` como proceso externo. Requiere SQLx CLI con el driver elegido (`cargo install sqlx-cli --no-default-features --features sqlite,postgres,mysql`) y una variable `DATABASE_URL` reconocida por SQLx CLI. Este comando no consulta la configuración Linda `application.toml`.

En runtime, `SqliteDatabase::run_migrations`, `PostgresDatabase::run_migrations` y `MySqlDatabase::run_migrations` aplican las migraciones del directorio indicado mediante el pool actual.

## Códigos QR desde la terminal

`run` y `ui` comparten las banderas de QR, que imprimen un código escaneable para abrir la aplicación desde el móvil sin teclear la dirección a mano:

```sh
cargo linda run --qr
cargo linda ui --qr
cargo linda run --qr --ec H
cargo linda run --qr --qr-ascii
```

- `--qr`: con `run`, espera a que la aplicación anuncie su dirección (`… listening on http://…`) y dibuja el código justo debajo, una sola vez por arranque; con `ui`, dibuja el código del Initializr.
- `--ec L|M|Q|H`: nivel de corrección de errores del código (`M` por defecto, unos 15 % recuperable). `H` tolera más suciedad a cambio de más módulos.
- `--qr-ascii`: un carácter por módulo, para terminales que no dibujan medios bloques (`▀▄█`).
- `--qr-invert`: fuerza la polaridad invertida, para terminales oscuros que no exportan `COLORFGBG`. Sin la bandera, la polaridad se deduce de esa variable y, si no existe, se usa la normal (fondo claro).

El código nunca codifica `127.0.0.1` ni `0.0.0.0`: cuando la aplicación escucha en loopback o en comodín, la CLI detecta la dirección de red de esta máquina, codifica esa y avisa con `Using this machine's network address: …`. Debajo del código se repite la URL, para copiarla a mano si el escaneo falla. Sin `--qr` el proceso hijo conserva el terminal tal cual (stdout y stderr heredados), de modo que los colores y la detección de TTY de la aplicación no cambian.

## Efecto de los starters en el proyecto generado

| Starter | Código/configuración generado |
| --- | --- |
| `web` | Router Axum mínimo y escucha en `0.0.0.0:8080`. |
| `data` | Registro/consulta de un ejemplo mediante `InMemoryRepository`; datos efímeros. |
| `data-sqlx` | Dependencia SQLx SQLite, migración `generated_records`, conexión y `SqliteRepository`. URL `sqlite::memory:`; `LINDA_DATABASE_URL` la sobrescribe. |
| `data-postgres` | Pool PostgreSQL, migración y ejemplo de escritura/lectura con `PostgresJsonRepository` dentro de un método `#[transactional]`; añade Serde al manifest y genera `compose.yaml`. `LINDA_DATABASE_URL` permite usar una instancia externa. |
| `data-mysql` | Pool MySQL, migración y ejemplo de escritura/lectura con `MySqlJsonRepository` dentro de un método `#[transactional]`; añade Serde al manifest y genera `compose.yaml`. `LINDA_DATABASE_URL` permite usar una instancia externa. |
| `data-mariadb` | Igual que `data-mysql` con `MariaDbJsonRepository` y migración con `JSON_VALID`. |
| `data-mssql` | Igual con `MssqlJsonRepository`, migración `MERGE`/`ISJSON` y URL `mssql://`. |
| `data-oracle` | Igual con `OracleJsonRepository`, migración `MERGE USING DUAL` y URL `oracle://`. |
| `security` | Habilita las APIs del starter de seguridad; no instala auth por sí sola. |
| `actuator` | Fusiona rutas health y Prometheus. |
| `actuator-sqlx` | Implica SQLite/SQLx y genera `SqliteHealthCheck`. |
| `actuator-postgres` | Implica PostgreSQL y genera `PostgresHealthCheck`. |
| `actuator-mysql` | Implica MySQL y genera `MySqlHealthCheck`. |
| `actuator-mariadb` | Implica MariaDB y genera `MariaDbHealthCheck`. |
| `actuator-mssql` | Implica SQL Server y genera `MssqlHealthCheck`. |
| `actuator-oracle` | Implica Oracle y genera `OracleHealthCheck`. |
| `validation` | Habilita la feature `validation` (que implica `web`) y documenta las APIs `Validate`/`ValidatedJson`; no genera un modelo de negocio de ejemplo. |
| `test` | Añade la feature de test y un test HTTP en proceso para `/example`. |

Además, todo proyecto con un starter `actuator*` —que es el que crea un contexto— arranca con las auto-configuraciones estándar (`linda::autoconfigure::apply_all(&standard(), &context)`) y una tabla `[cache]` en `application.toml` con `default-ttl = "30s"` y `max-entries = 64`; `/actuator/caches` informa del gestor y `/actuator/conditions` explica las decisiones bajo `linda.cache` y `linda.logging`. Con `logging.file.name` (y `logging.file.max-size`, `max-files`) esas mismas auto-configuraciones copian cada línea aceptada a un archivo que rota, servido por `/actuator/logfile`. El bloque `[management.endpoints.web]` se genera comentado, con un ejemplo de `base-path` y de `exposure.include`/`exclude`: sin él los endpoints ya cuelgan de `/actuator` y responden todos, y la plantilla llama a `with_management_environment(&context.environment())` para que quitar los comentarios baste. La plantilla también enciende la línea de tiempo del arranque: crea el `StartupRecorder` antes de leer la configuración (para que el paso `environment` mida algo), graba `environment`, `context` y `http`, y le pasa el mismo recorder al Actuator, así que `/actuator/startup` responde desde el primer arranque. La plantilla publica además sus rutas en `/actuator/mappings`: la constante `APPLICATION_ROUTES` que el propio `main.rs` usa para montar el router es la que se pasa a `with_routes`, de modo que el mapa no puede describir una ruta que el proyecto no sirva. El proyecto también arranca el registro de peticiones: la plantilla construye el actuator con `with_exchange_recording(50)` y aplica `record_exchanges` al router de la aplicación **antes** de fusionarlo con el del actuator, así que `/actuator/httpexchanges` responde desde el primer arranque y cada petición —incluidos los `404`— queda registrada con sus cabeceras enmascaradas. El `sweep-interval` queda comentado en la tabla generada: es opt-in, para que un proyecto sin cachés propias no programe un trabajo que barra el vacío. El bloque `[scheduling]`/`[scheduling.jobs.nightly]` también va comentado, junto al trabajo cron que la plantilla ya registra: enseña cómo un despliegue mueve la cadencia (o le pone un huso fijo con `zone`, o le da tres intentos con espera creciente con `max-attempts`/`backoff`) sin recompilar, y `/actuator/jobs` publica la cadencia y la política de reintentos en vigor.

Cada `actuator-*` implica la funcionalidad `actuator` y el driver de su motor. Los starters de motor de servidor (`data-postgres`/`data-mysql`/`data-mariadb`/`data-mssql`/`data-oracle` y sus variantes `actuator-*`) generan pools SQLx externos y una aplicación de ejemplo que persiste y relee un registro dentro de una transacción `#[transactional]` con el repository JSON de ese motor; ejecuta `docker compose up -d db` para el contenedor de desarrollo o configura `LINDA_DATABASE_URL` con la URL de un servidor administrado. SQLite sigue disponible embebido, en memoria o en archivo.

## Scaffolding Clean Architecture, Multi-Motor, DBeaver y Diagnóstico (`Fase 4`)

### `cargo linda new` extendido y `cargo linda init`

Además del modo compacto por defecto (`--architecture minimal`), el generador permite inicializar proyectos web Rust con una estructura estricta de **Clean Architecture de 4 capas** (`src/domain/`, `src/application/`, `src/infrastructure/` y `src/presentation/`), preconfigurando `Cargo.toml`, `application.toml`, `.env` activo, `.dbeaver/data-sources.json` y `.agents/`:

```powershell
# Nuevo proyecto Clean Architecture en Windows 10 (PowerShell) o Linux/macOS
cargo linda new facturacion-api `
  --architecture clean `
  --db mssql `
  --db-url "Server=localhost,1433;Database=facturacion;Integrated Security=true;TrustServerCertificate=true" `
  --starters web,actuator,validation,security,test `
  --port 8090 `
  --with-env `
  --dbeaver `
  --agents

# Inicializar un directorio vacío o existente sin sobreescribir un Cargo.toml previo
mkdir inventario-service
cd inventario-service
cargo linda init --db oracle --dbeaver --agents
```

Motores soportados en `--db` (y en **Linda Initializr** vía `cargo linda ui`):
- `sqlite` (`data-sqlx` / `actuator-sqlx`, modo `WAL` y `busy_timeout` en NTFS Windows 10)
- `postgres` (`data-postgres` / `actuator-postgres`)
- `mysql` (`data-mysql` / `actuator-mysql`)
- `mariadb` (`data-mariadb` / `actuator-mariadb`)
- `mssql` (`data-mssql` / `actuator-mssql`, cadenas URI `mssql://` o ADO.NET/SSPI en Windows 10)
- `oracle` (`data-oracle` / `actuator-oracle`, `SELECT 1 FROM DUAL` y autogeneración DBeaver)

Opciones de origen de dependencia para proyectos externos (`--source`):
- `--source auto` (por defecto): usa `path` si `cargo-linda` corre desde un checkout local del framework o `version` de `crates.io` en binarios instalados de release.
- `--source git [--git-url <url>] [--git-branch <rama> | --git-tag <tag>]`: genera `linda = { git = "...", ... }` listo para compartir entre equipos sin depender de `crates.io`.
- `--source crates-io`: fuerza `linda = { version = "0.1.0", ... }`.
- `--source path [--linda-path <dir>]`: enlaza contra una ruta local explícita.

### Auditoría estática nativa (`cargo linda audit`)

Sin requerir Python ni herramientas externas en Windows 10, `cargo linda audit [--path <dir>] [--json] [--strict]` analiza estáticamente cualquier servicio Linda verificando:
- **Fronteras Clean Architecture** (`clean-arch-boundary`): bloquea importaciones de `infrastructure`, `presentation`, `axum`, `sqlx` o `tokio` dentro de `src/domain/`, e importaciones de transporte/SQL dentro de `src/application/`.
- **Higiene de secretos** (`weak-secret-length`, `plaintext-credential`): detecta secretos cortos (`< 32` bytes) o contraseñas literales en `application*.toml`.
- **Seguridad en migraciones SQL** (`duplicate-migration-version`, `destructive-sql-migration`): detecta prefijos de versión duplicados y sentencias `DROP TABLE` / `TRUNCATE TABLE` sin guardia `IF EXISTS`.

### Generadores Políglotas de SDKs e Infraestructura (`generate sdk` y `generate infra`)

- **Clientes HTTP tipados multi-lenguaje (`cargo linda generate sdk`)**:
  ```powershell
  cargo linda generate sdk --target all --base-url http://127.0.0.1:8080 --force
  ```
  Escanea automáticamente `#[rest_controller]` y genera clientes sin dependencias externas con propagación W3C `traceparent` y manejo de `ProblemDetails` RFC 9457 en:
  - `sdk/linda-client.ts` (**TypeScript / Angular / Fetch**)
  - `sdk/LindaApiClient.cs` (**C# / .NET** para escritorio **Windows 10** WPF/WinForms/MAUI y ASP.NET)
  - `sdk/linda_client.py` (**Python 3** `stdlib` con `dataclass`)
  - `sdk/LindaApiClient.java` (**Java 17/21** `java.net.http.HttpClient` sin dependencias externas con soporte `idempotency-key`)
  - `sdk/LindaApiClient.psm1` (**Windows 10 PowerShell 5.1** 100 % ASCII con TLS 1.2 explícito, `traceparent` criptográfico y cmdlets `Invoke-Linda*` exportados)
  - `sdk/LindaApiClient.php` (**PHP 8.2+** `declare(strict_types=1)` sin dependencias externas con propiedades `readonly`, `traceparent` y `LindaProblemException`)
  - `sdk/linda_api_client.hpp` (**C++20 *header-only*** con soporte nativo **Windows 10 WinHTTP** `<winhttp.h>` sin dependencias de terceros, RAII `WinHttpGuard`, `traceparent` e `idempotency-key`)
  - `sdk/linda_client.go` (**Go 1.22+** `net/http` + `context.Context` sin dependencias externas con `traceparent` criptográfico, `x-tenant-id`, `idempotency-key` y `LindaProblemError`)
  - `sdk/linda_client.zig` (**Zig 0.13+** `std.http.Client` sin dependencias externas con `traceparent` criptográfico `std.crypto.random`, `x-tenant-id`, `x-api-key` y `LindaProblemError`)
  - `sdk/linda_client.rs` (**Rust `std`** HTTP/1.1 sin dependencias externas con `traceparent` W3C, `x-tenant-id`, `x-api-key`, `idempotency-key` y `LindaProblemError`)
  - `sdk/linda_client.c` (**ISO C11** dual **Windows 10 WinSock2** `<winsock2.h>` + POSIX `<sys/socket.h>` para sistemas embebidos y demonios nativos)
  - `sdk/linda-client.mjs` (**JavaScript ES2022 ES Module** sin dependencias externas para Node.js 20+, Deno, Bun y navegadores con `AbortSignal.timeout`, `traceparent` W3C, tipado JSDoc y `LindaProblemError`)
  - `sdk/linda-client.sh` (**POSIX / Bash `curl` SDK** portable para Linux, macOS y Git-Bash / WSL en **Windows 10** con generación de `traceparent` W3C, `x-tenant-id`, `x-api-key`, `idempotency-key` y diagnóstico RFC 9457 en `stderr`)
  - `sdk/LindaApiClient.kt` (**Kotlin 2.0+ JVM** `java.net.http.HttpClient` sin dependencias externas con `data class ProblemDetails`, `LindaProblemException`, `newTraceparent()`, `x-tenant-id`, `x-api-key` e `idempotency-key`)
  - `sdk/LindaApiClient.swift` (**Swift 6 `Sendable`** `URLSession` `async throws` multiplataforma para Windows 10 Swift Toolchain, Linux, macOS e iOS con `LindaProblemDetails`, `newTraceparent()`, consistencia causal `x-linda-hlc`, prioridad `x-linda-priority`, `x-tenant-id` e `idempotency-key`)
  - `sdk/linda_api_client.dart` (**Dart 3 / Flutter** `dart:io` `HttpClient` sin dependencias externas para escritorio **Windows 10**, Web, Android, iOS, Linux y macOS con `LindaProblemException`, `newTraceparent()`, `x-linda-hlc`, `x-linda-priority`, `x-tenant-id` e `idempotency-key`)
  - `sdk/linda_api_client.rb` (**Ruby 3.3+** `net/http` + `securerandom` `# frozen_string_literal: true` sin gemas externas para **Windows 10**, Linux y macOS con `LindaProblemError`, `new_traceparent`, `x-linda-hlc`, `x-linda-priority`, `x-tenant-id` e `idempotency-key`)
  - `sdk/linda_api_client.ex` (**Elixir 1.17+ / Erlang OTP** `:inets` / `:httpc` / `:crypto` sin dependencias Mix externas para sistemas tolerantes a fallos BEAM en **Windows 10**, Linux y macOS con `LindaProblemError`, `new_traceparent`, `x-linda-hlc`, `x-linda-hedged-attempt`, `x-linda-priority`, `x-tenant-id` e `idempotency-key`)
  - `sdk/LindaApiClient.scala` (**Scala 3.4+ JVM** `java.net.http.HttpClient` sin dependencias sbt externas para **Windows 10**, Linux y macOS con `LindaProblemException`, `LindaClientConfig`, `newTraceparent()`, `x-linda-hlc`, `x-linda-residency-zone`, `x-linda-priority`, `x-tenant-id` e `idempotency-key`)
  - `sdk/linda_api_client.lua` (**Lua 5.4 / LuaJIT 2.1 / OpenResty / Kong Edge Gateway SDK** para **Windows 10**, Linux y macOS con *fast-path* `resty.http` + respaldo `socket.http`, `new_traceparent()`, `x-linda-traffic-class` HTB, `x-linda-hlc`, `x-linda-residency-zone`, `idempotency-key` y `problem_details` RFC 9457)
  - `sdk/linda_api_client.R` (**R 4.3+ Data Science & Analytics SDK** basado en `httr2` para RStudio / Posit en **Windows 10**, Linux y macOS con `linda_new_traceparent()`, propagación de presupuesto `x-linda-deadline-ms`, `Idempotency-Key` y clientes tipados por endpoint)
  - `sdk/LindaApiClient.jl` (**Julia 1.10+ Scientific & High-Performance Computing SDK** sin dependencias externas basado en `Downloads` + `Random` de la stdlib para **Windows 10**, Linux y macOS con `new_traceparent()`, presupuesto `x-linda-deadline-ms`, cabecera opcional `DPoP` RFC 9449 e `Idempotency-Key`)
  - `sdk/linda_api_client.ml` (**OCaml 5.2+ Functional Systems SDK** tipado algebraicamente con `('a, problem_details) result` para **Windows 10**, Linux y macOS con `new_traceparent()`, consistencia causal Zanzibar `x-linda-zookie`, presupuesto `x-linda-deadline-ms`, `x-tenant-id` e `idempotency-key`)
  - `sdk/LindaApiClient.fs` (**F# 8.0 / .NET Functional-First SDK** basado en `Async<Result<string, ProblemDetails>>` y `System.Net.Http.HttpClient` para **Windows 10**, Linux y macOS con `Telemetry.newTraceparent ()`, instantánea serializable `x-linda-ssi-snapshot`, `x-linda-zookie`, `x-linda-deadline-ms`, `x-tenant-id` e `idempotency-key`)
  - `sdk/linda_api_client.clj` (**Clojure 1.12 / Babashka JVM SDK** orientado a mapas inmutables sin dependencias externas sobre `java.net.http.HttpClient` para **Windows 10**, Linux y macOS con `new-traceparent`, época determinista `x-linda-calvin-epoch`, `x-linda-ssi-snapshot`, `x-linda-zookie`, `x-linda-deadline-ms`, `x-tenant-id`, `idempotency-key` y `ex-info` RFC 9457)
  - `sdk/LindaApiClient.hs` (**GHC 9.8 / Haskell2010 Purely Functional SDK** basado en `Either ProblemDetails String` y `Network.HTTP.Simple` para **Windows 10**, Linux y macOS con `newTraceparent`, brazo adaptativo `x-linda-bandit-arm`, `x-linda-calvin-epoch`, `x-linda-ssi-snapshot`, `x-linda-zookie`, `x-linda-deadline-ms`, `x-tenant-id` e `idempotency-key`)
  - `sdk/LindaApiClient.pm` (**Perl 5.38+ Core `HTTP::Tiny` + `JSON::PP` SDK** sin dependencias CPAN externas para **Windows 10** Strawberry Perl, Linux y macOS con `new_traceparent()`, versión de bóveda `x-linda-kek-version`, `x-linda-bandit-arm`, `x-linda-zookie`, `x-linda-deadline-ms`, `x-tenant-id` e `idempotency-key`)
  - `sdk/linda_api_client.erl` (**Erlang/OTP 27 Zero-Dep `httpc` + `json` SDK** para clústeres telecom/BEAM tolerantes a fallos en **Windows 10**, Linux y macOS con `new_traceparent/0`, huella de revocación `x-linda-revocation-jti`, `x-linda-kek-version`, `x-linda-bandit-arm`, `x-linda-zookie`, `x-linda-deadline-ms`, `x-tenant-id` e `idempotency-key`)
  - `sdk/linda-api-client.rkt` (**Racket 8.14 Chez Scheme Zero-Dep SDK** sobre `net/url` + `json` de la stdlib para **Windows 10**, Linux y macOS con `linda-new-traceparent`, ranura de consenso sin líder `x-linda-epaxos-slot`, cuantil exacto `x-linda-tdigest-p999-us`, `x-linda-revocation-jti`, `x-linda-zookie`, `x-linda-deadline-ms`, `x-tenant-id`, `idempotency-key` y excepción tipada `exn:fail:linda-problem` RFC 9457)
  - `sdk/linda_api_client.nim` (**Nim 2.0+ Zero-Dep `asyncdispatch` + `httpclient` SDK** sobre `std/[asyncdispatch, httpclient, json, strformat, strutils, sysrand, tables]` para **Windows 10** MSVC/MinGW, Linux y macOS con `newTraceparent()`, enrutamiento `x-linda-maglev-backend`, presupuesto `x-linda-deadline-ms`, `x-tenant-id` y excepción tipada `LindaProblemError` RFC 9457)
  - `sdk/linda_api_client.cr` (**Crystal 1.13+ Fiber-Concurrent Zero-Shard `HTTP::Client` SDK** sobre `http/client` + `json` + `random/secure` + `uri` de la stdlib para **Windows 10** MSVC, Linux y macOS con `Client.new_traceparent`, rol de cadena `x-linda-craq-role`, presupuesto `x-linda-deadline-ms`, `x-tenant-id` y excepción tipada `LindaProblemError` RFC 9457)
  - `sdk/linda_api_client.d` (**Dlang 2.109+ Phobos Zero-DUB `std.net.curl` SDK** sobre `std.net.curl` + `std.json` + `std.random` + `std.format` + `std.uri` para **Windows 10** DMD/LDC2, Linux y macOS con `LindaApiClient.newTraceparent()`, secuenciador `x-linda-corfu-log-offset`, presupuesto `x-linda-deadline-ms`, `x-tenant-id` y excepción tipada `LindaProblemException` RFC 9457)
  - `sdk/linda_api_client.v` (**V 0.4+ (`vlang`) Zero-VPM `net.http` SDK** sobre `net.http` + `net.urllib` + `rand` de la stdlib para **Windows 10** MSVC/TCC, Linux y macOS con `new_traceparent()`, época `x-linda-faster-epoch`, presupuesto `x-linda-deadline-ms`, `x-tenant-id` y error tipado `LindaProblemError` (`IError`) RFC 9457)
  - `sdk/linda_api_client.pro` (**SWI-Prolog 9.2+ / ISO Prolog Logic & Symbolic AI SDK** sobre `library(http/http_open)` + `library(http/json)` para **Windows 10** `swipl.exe`, Linux y macOS con `new_traceparent/1`, época `x-linda-config-epoch`, tabla `x-linda-dmn-table`, `x-tenant-id` y término de excepción tipado `linda_problem_error/3` RFC 9457)
  - `sdk/linda-api-client.lisp` (**ANSI Common Lisp / SBCL 2.4+ Symbolic AI & Enterprise Rules SDK** sobre `dexador` + `jonathan` / `ironclad` para **Windows 10** `sbcl.exe`, Linux y macOS con `(new-traceparent)`, perfil `x-linda-hal-profile`, confirmación `x-linda-amqp-confirm`, `x-tenant-id` y condición CLOS tipada `linda-problem-error` RFC 9457)
  - `sdk/LindaApiClient.st` (**Pharo 12 / GemStone/S 64 / ANSI Smalltalk-80 `X3J20` Capital Markets SDK** sobre `ZnClient` Zinc HTTP Components para **Windows 10**, Linux y macOS con `newTraceparent`, secuencia `x-linda-fix-seqnum`, identificador `x-linda-uetr` ISO 20022, `x-tenant-id` y excepción tipada `LindaProblemError` RFC 9457)
  - `sdk/LindaApiClient.cls` (**Salesforce Apex v62 Health Cloud / Financial Services Cloud SDK** `with sharing` sobre `System.Http` + `Named Credentials` (`callout:LindaGateway`) + `Crypto.generateAesKey(128)` con `newTraceparent()`, suite post-cuántica `x-linda-pqc-suite` `X25519MLKEM768`, compartimento clínico `x-linda-fhir-compartment`, `x-tenant-id` y excepción tipada `LindaProblemException` RFC 9457)
  - `sdk/zcl_linda_api_client.clas.abap` (**SAP S/4HANA ABAP Cloud / Steampunk 7.58+ OO-ABAP Core Banking & Utilities SDK** sobre `cl_http_destination_provider=>create_by_url` + `cl_web_http_client_manager` + `cl_system_uuid` con `new_traceparent`, traza `x-linda-iso8583-stan`, atestación `x-linda-tee-eat-nonce`, `x-tenant-id` y excepción tipada `zcx_linda_problem_error` RFC 9457)
  - `sdk/linda_api_client_pkg.sv` (**IEEE 1800-2023 SystemVerilog DPI-C & UVM Hardware-in-the-Loop SDK** `package linda_api_client_pkg;` sobre `import "DPI-C" context function int linda_dpi_http_invoke` para verificación FPGA/ASIC y bancos de pruebas aeroespaciales/5G O-RAN en **Windows 10** Vivado/ModelSim/Questa, Linux y macOS con `next_traceparent()`, APID espacial `ccsds_apid_hex`, raíz Merkle `rekor_root_hex`, `tenant_id` y estructura tipada `linda_problem_details_t` RFC 9457)
  - `sdk/linda_api_client_pkg.vhd` (**IEEE 1076-2019 VHDL & VHPI Foreign Subprogram DO-254 Hardware-in-the-Loop SDK** `package linda_api_client_pkg is` con `attribute foreign of linda_vhpi_http_invoke : procedure is "VHPI linda_dpi_bridge linda_vhpi_http_invoke"` para aviónica certificada **DO-254**, controladores robóticos y motores FPGA HFT en **Windows 10** Vivado/Questa/Active-HDL/GHDL, Linux y macOS con `next_traceparent`, dominio `dds_domain_tag`, plantilla `sbe_template_hex`, `tenant_id` y registro tipado `linda_problem_details_t` RFC 9457)
  - `sdk/LindaApiOracleBridge.sol` (**Solidity `^0.8.28` EVM Oracle Bridge & Institutional RWA/DePIN Attestation SDK** `contract LindaApiOracleBridge` compatible con Foundry/Hardhat en **Windows 10**, Linux y macOS con emisión de eventos `LindaOracleHttpRequested` / `LindaOracleHttpFulfilled`, propagación W3C `traceId`/`spanId`, compromiso `dicomStudyCommitment`, tejido `matterFabricId` y error tipado `LindaProblemDetailsRevert` RFC 9457)
  - `sdk/linda_api_client.gleam` (**Gleam 1.6+ Type-Safe BEAM Erlang/OTP & JavaScript Target SDK** `pub type LindaClient` compatible con Wisp/Lustre en **Windows 10**, Linux y macOS con `format_w3c_traceparent`, audiencia `x-linda-oid4vp-aud`, identidad `x-linda-holder-did` y clasificación tipada `Result(String, LindaProblemDetails)` RFC 9457)
  - `sdk/linda-api-client.nix` (**Nix 2.24+ / NixOS Flakes Reproducible Declarative Client & Healthcheck Derivation SDK** `pkgs.writeShellApplication` con propagación `mkW3cTraceparent`, cabecera de procedencia `x-linda-c2pa-manifest` y decodificador determinista `linda-rfc9457-problem-parser` RFC 9457)
  - `sdk/LindaApiClient.lean`, `sdk/LindaApiClient.idr`, `sdk/LindaApiClient.agda`, `sdk/LindaApiRocqClient.v`, `sdk/LindaApiClient.fst` y `sdk/LindaApiClient.dfy` (**Sexteto de Clientes con Verificación Formal, Tipos Dependientes/Lineales, Tipos de Refinamiento y Pre/Postcondiciones Hoare SMT: Lean `4.14+`, Idris 2 `QTT`, Agda `2.6.4+ --without-K`, Rocq Prover `9.0` / Coq `8.20` Gallina, Project Everest `F*` / `HACL*` / `Low*` (`strlen s = 55`, extracción C11 `KaRaMeL`) y AWS `Dafny 4.9+` (`ghost predicate ValidW3cTraceparent(tp: string) { |tp| == 55 }`, `requires`/`ensures` Z3)** certificando longitud `W3C traceparent = 55`, códigos HTTP `RFC 9457` `>= 400` y trazabilidad de extremo a extremo en **Windows 10**, Linux y macOS)
- **Arquitectura Basada en Celdas, Combinatorial Shuffle Sharding ($\binom{N}{K}$) y Contención Job Silo en Windows 10 (`cargo linda generate cell-architecture`)**:
  ```powershell
  cargo linda generate cell-architecture --name cell-arch-app --namespace production --cells 8 --shuffle-k 2 --force
  ```
  Genera en `deploy/cells/` el enrutador **`cell-gateway-routing.yaml`** (**Kubernetes Gateway API `HTTPRoute` + `StatefulSet` + `PodDisruptionBudget`** aislando el radio de explosión por celda), la política **`cell-failover-evacuation.toml`** (**Combinatorial Shuffle Sharding** $\binom{N}{K}$ cohortes virtuales + **Zonal Autoshift** libre de plano de control y cuarentena de *poison-pills*) y el verificador **Windows 10 PowerShell 5.1** 100 % ASCII **`Test-LindaWin10CellIsolationJob.ps1`** (`JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP`, `JOB_OBJECT_NET_RATE_CONTROL_MAX_BANDWIDTH` y `JOB_OBJECT_LIMIT_ACTIVE_PROCESS`).
- **Distribución P2P de Imágenes OCI CNCF Dragonfly v2, Nydus/eStargz y Delivery Optimization en Windows 10 (`cargo linda generate oci-distribution`)**:
  ```powershell
  cargo linda generate oci-distribution --name corfu-dlang-app --namespace production --seed-replicas 3 --cache-size-gi 32 --force
  ```
  Genera en `deploy/oci-p2p/` el clúster **`dragonfly-dfdaemon.yaml`** (**CNCF Dragonfly v2 `StatefulSet` Seed Peer + `DaemonSet` `dfdaemon`** eliminando cuellos de botella de registro OCI al escalar 1 000+ nodos), la configuración **`nydus-stargz-snapshotter.toml`** (**containerd Nydus RAFS v6 + eStargz** con lecturas `HTTP Range` perezosas para arranques en frío sub-segundo) y el script **Windows 10 PowerShell 5.1** 100 % ASCII **`Enable-LindaWin10DeliveryOptimizationCache.ps1`** (caché P2P LAN `DODownloadMode = 1`, `PeerDistSvc` BranchCache y estado TCP WinSock2 `TransmitFile`).
- **Consolidación de Nodos Spot Karpenter v1, Kubernetes VPA y Plan de Alto Rendimiento Windows 10 (`cargo linda generate node-autoscaler`)**:
  ```powershell
  cargo linda generate node-autoscaler --name craq-storage-api --namespace production --max-cpu-cores 64 --max-memory-gi 256 --force
  ```
  Genera en `deploy/autoscaling/` el **`karpenter-nodepool.yaml`** (**Karpenter `v1` `NodePool` + `EC2NodeClass`** con consolidación continua `WhenEmptyOrUnderutilized`, instancias `spot` + `on-demand` multi-arquitectura `amd64`/`arm64` y presupuestos de disrupción `10%`), el **`vpa-rightsizing.yaml`** (**Kubernetes `VerticalPodAutoscaler` `autoscaling.k8s.io/v1` + `PodDisruptionBudget`** ajustando `RequestsAndLimits`) y el optimizador **Windows 10 PowerShell 5.1** 100 % ASCII **`Set-LindaWin10HighPerfPowerPlan.ps1`** (plan `8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c` High Performance, desbloqueo de núcleos aparcados `PROCTHROTTLEMIN = 100` y auditoría de kernel NT `ALPC` `RpcSs`).
- **Plano de Datos L4/L7 con Envoy `Maglev` xDS, Linux `XDP` eBPF y Windows 10 NetAdapter RSS/QoS (`cargo linda generate dataplane`)**:
  ```powershell
  cargo linda generate dataplane --name edge-gateway --port 8443 --maglev-table-size 65537 --rss-queues 8 --force
  ```
  Genera en `deploy/dataplane/` la configuración **`envoy-maglev-lds-cds.yaml`** (**Envoy v3 `LDS` + `CDS`** con `lb_policy: MAGLEV`, `table_size: 65537` primo, `outlier_detection` y preservación de correlación), el programa **`xdp-maglev-bypass.bpf.c`** (**Linux `XDP` `SEC("xdp")`** de *kernel-bypass* con hash de flujo FNV-1a sobre `BPF_MAP_TYPE_ARRAY`) y el optimizador **Windows 10 PowerShell 5.1** 100 % ASCII **`Enable-LindaWin10NetAdapterRssQos.ps1`** (`Enable-NetAdapterRss` `NUMAStatic`, descarga hardware UDP y política QoS `DSCPAction 46` Expedited Forwarding).
- **Identidad de Carga de Trabajo Zero-Trust con CNCF SPIFFE / SPIRE y Named Pipe en Windows 10 (`cargo linda generate zero-trust-id`)**:
  ```powershell
  cargo linda generate zero-trust-id --name egalitarian-api --trust-domain prod.linda.internal --namespace zero-trust --force
  ```
  Genera en `deploy/spire/` el clúster **`spire-server-cluster.yaml`** (**CNCF SPIRE Server `StatefulSet`** + **`ClusterSPIFFEID`** rotando automáticamente certificados `X.509-SVID` de 1 h y `JWT-SVID` de 15 min sin secretos estáticos), el **`spire-agent-daemonset.yaml`** (**`CSIDriver` `csi.spiffe.io` + `DaemonSet`** montando el socket Workload API) y el script **Windows 10 PowerShell 5.1** 100 % ASCII **`Install-LindaWin10SpireAgent.ps1`** (endpoint Named Pipe `\\.\pipe\spire-agent\public\api` y verificación de soporte `VirtualAlloc2` RS4+ `Build >= 17134`).
- **Control de Admisión Policy-as-Code con CNCF Kyverno, OPA Gatekeeper y Windows 10 AppLocker/WDAC (`cargo linda generate policy-as-code`)**:
  ```powershell
  cargo linda generate policy-as-code --name quorum-vault --registry ghcr.io/linda-enterprise --force
  ```
  Genera en `deploy/policy/` la política **`kyverno-cluster-policy.yaml`** (**CNCF Kyverno `ClusterPolicy`** exigiendo verificación de firmas de imagen Cosign/Sigstore Rekor, `runAsNonRoot: true`, `readOnlyRootFilesystem: true` y `drop: [ALL]`), la plantilla **`opa-gatekeeper-template.yaml`** (**OPA Gatekeeper `ConstraintTemplate` + `Constraint`** en Rego bloqueando `:latest` y registros no autorizados) y el auditor **Windows 10 PowerShell 5.1** 100 % ASCII **`Test-LindaWin10AppLockerPolicy.ps1`** (`Get-AuthenticodeSignature`, `Get-AppLockerPolicy -Effective` y grupos de procesadores `>64` núcleos).
- **Detección de Amenazas en Tiempo de Ejecución con CNCF Falco, Seccomp-BPF y Defender ASR (`cargo linda generate runtime-sec`)**:
  ```powershell
  cargo linda generate runtime-sec --name vault-api --port 8443 --force
  ```
  Genera en `deploy/runtime-sec/` las reglas eBPF **`falco-linda-rules.yaml`** (**CNCF Falco v0.39+** detectando *reverse shells*, lecturas de `/etc/shadow` y *binds* TCP fuera del puerto esperado), el perfil OCI de mínimo privilegio **`seccomp-linda-profile.json`** (`SCMP_ACT_ERRNO` por defecto con lista blanca estricta de syscalls Tokio/Rust) y el script **Windows 10 PowerShell 5.1** 100 % ASCII **`Enable-LindaWin10AsrGuard.ps1`** (reglas **Microsoft Defender ASR** contra robo LSASS / procesos hijos anómalos y auditoría `SMB 3.1.1` Multichannel).
- **Sincronización Progresiva GitOps con CNCF Argo CD (`ApplicationSet`) y Flux CD v2 + Cosign (`cargo linda generate gitops`)**:
  ```powershell
  cargo linda generate gitops --name orders-gitops --repo-url https://github.com/acme/orders.git --branch main --sync-interval 2m --force
  ```
  Genera en `deploy/gitops/` los manifiestos **`argocd-applicationset.yaml`** (`AppProject` Zero-Trust + `ApplicationSet` `RollingSync` por anillos `canary` -> `production` con `selfHeal` y `prune`), **`flux-kustomization.yaml`** (`GitRepository` verificado con `provider: cosign` + `Kustomization` con `healthChecks`) y el verificador **Windows 10 PowerShell 5.1** 100 % ASCII **`Test-LindaGitOpsSync.ps1`**.
- **Kubernetes Gateway API v1.2 (`HTTPRoute`) y Kong v3.8 DB-Less Declarativo (`cargo linda generate gateway`)**:
  ```powershell
  cargo linda generate gateway --name orders-edge --hostname api.linda.internal --rate-limit-rps 1000 --canary-weight 10 --force
  ```
  Genera en `deploy/gateway/` los manifiestos **`k8s-gateway-httproute.yaml`** (`gateway.networking.k8s.io/v1` `Gateway` TLS + `HTTPRoute` con reparto canario, propagación `x-linda-gateway` y *timeouts*), **`kong.yml`** (`_format_version: "3.0"` DB-less con `rate-limiting` y `correlation-id`) y el verificador de rutas **Windows 10 PowerShell 5.1** 100 % ASCII **`Test-LindaApiGatewayRoutes.ps1`**.
- **Pipeline OpenTelemetry Collector (`otelcol`) con Tail-Based Sampling y Redacción PII (`cargo linda generate otel-collector`)**:
  ```powershell
  cargo linda generate otel-collector --name payments-api --slow-ms 250 --sample-pct 10 --force
  ```
  Genera en `deploy/otel-collector/` el pipeline **`otel-collector-config.yaml`** (`memory_limiter`, `attributes/pii-redact`, `tail_sampling` reteniendo el 100 % de trazas `ERROR` y lentas `>= slow_ms`, más muestreo probabilístico base), el **`otelcol-daemonset.yaml`** (`apps/v1` `DaemonSet` Zero-Trust `runAsNonRoot` + `readOnlyRootFilesystem`) y el instalador **Windows 10 PowerShell 5.1** 100 % ASCII **`Install-LindaOtelCollector.ps1`** (`sc.exe` `delayed-auto` + regla de firewall OTLP `4317,4318`).
- **Extensiones WebAssembly WASI 0.2 (`wasm32-wasip2`) y Filtros Proxy-Wasm (`cargo linda generate wasm-plugin`)**:
  ```powershell
  cargo linda generate wasm-plugin --name zanzibar-edge --max-fuel 400000 --force
  ```
  Genera en `plugins/wasm/` el contrato **`wit/linda-plugin.wit`** (**WASI Preview 2 Component Model** con interfaces `host-telemetry` y `tenant-guard`), el filtro determinista **`proxy_wasm_filter.rs`** (**Proxy-Wasm v0.2.1** para Envoy / Istio / Pingora validando presupuesto de instrucciones y cabeceras `x-linda-zookie` / `x-linda-deadline-ms`) y el script PowerShell 5.1 100 % ASCII **`Build-LindaWasmPlugin.ps1`** para compilación y verificación SHA-256 en **Windows 10**.
- **Ingeniería del Caos Continua y GameDays de Resiliencia (`cargo linda generate chaos`)**:
  ```powershell
  cargo linda generate chaos --namespace prod-eu --latency-ms 95 --port 8080 --force
  ```
  Genera en `deploy/chaos/` el flujo **`chaos-mesh-network-pod.yaml`** (**CNCF Chaos Mesh `chaos-mesh.org/v1alpha1`** combinando `NetworkChaos` de latencia de cola P99 y `PodChaos` `pod-failure` seguro), la guarda continua de aborto **`slo-abort-probe.yaml`** (`StatusCheck` sobre `/actuator/health/readiness`) y el verificador de hipótesis de estado estacionario PowerShell 5.1 100 % ASCII **`Invoke-LindaGameDay.ps1`** para **Windows 10**.
- **Recuperación Continua Point-in-Time (`PITR`) y Replicación WAL (`cargo linda generate backup`)**:
  ```powershell
  cargo linda generate backup --bucket s3://linda-pitr-eu-south-2/wal --retention-days 14 --force
  ```
  Genera en `deploy/backup/` los manifiestos **`litestream.yml`** (replicación continua SQLite WAL cada `1s` a S3/Azure/GCS con validación periódica), **`walg-pitr-cronjob.yaml`** (`batch/v1` `CronJob` endurecido `runAsNonRoot` que ejecuta `wal-g backup-push` + `delete retain FULL`) y el runbook PowerShell 5.1 100 % ASCII **`Restore-LindaPitr.ps1`** para restauración y verificación SHA-256 en **Windows 10**.
- **Políticas de Red L7 eBPF CNCF Cilium y Observabilidad de Kernel Tetragon (`cargo linda generate cilium`)**:
  ```powershell
  cargo linda generate cilium --namespace prod-ebpf --egress-fqdn db.eu.linda.internal --port 8080 --force
  ```
  Genera en `deploy/cilium/` los manifiestos **`cilium-l7-policy.yaml`** (`cilium.io/v2` `CiliumNetworkPolicy` con filtrado HTTP L7 en kernel eBPF sobre `/actuator/*` y `/api/*`), **`cilium-egress-dns.yaml`** (lista blanca de salida DNS `toFQDNs` y puertos SQL/OTLP) y **`tetragon-tracing-policy.yaml`** (`cilium.io/v1alpha1` `TracingPolicyNamespaced` con *kprobes* sobre `sys_execve` y lecturas sensibles).
- **Malla de Servicios Multi-Región Zero-Trust Istio (`cargo linda generate mesh`)**:
  ```powershell
  cargo linda generate mesh --namespace prod-eu --primary-region eu-south-2 --failover-region eu-central-1 --per-try-timeout-ms 250 --force
  ```
  Genera en `deploy/mesh/` los manifiestos **`peer-authentication.yaml`** (`security.istio.io/v1beta1` `PeerAuthentication` en modo `STRICT` mTLS + `AuthorizationPolicy` SPIFFE), **`destination-rule.yaml`** (`DestinationRule` con límites HTTP/2, expulsión de nodos degradados `outlierDetection` y *failover* geográfico `localityLbSetting`) y **`virtual-service.yaml`** (`VirtualService` con presupuesto de reintentos y `perTryTimeout` acotado).
- **Despliegue Progresivo Canary Argo Rollouts + Gateway API v1 (`cargo linda generate rollout`)**:
  ```powershell
  cargo linda generate rollout --namespace prod-eu --replicas 6 --max-p99-ms 120 --force
  ```
  Genera en `deploy/rollout/` los manifiestos **`rollout.yaml`** (`argoproj.io/v1alpha1` Canary `Rollout` con escalones `10% -> 25% -> 50% -> 100%`, anti-afinidad de zona y *rollback* automático), **`analysis-template.yaml`** (`AnalysisTemplate` Prometheus de presupuesto de errores 5xx y latencia de cola P99 `<= max-p99-ms`) y **`gateway-httproute.yaml`** (**Kubernetes Gateway API v1** `HTTPRoute` de reparto ponderado estable/canary).
- **Auto-Escalado Event-Driven CNCF KEDA v2.15+ + Envoy Local Rate-Limit (`cargo linda generate keda`)**:
  ```powershell
  cargo linda generate keda --topic orders.events --lag-threshold 250 --min-replicas 3 --max-replicas 64 --force
  ```
  Genera en `k8s/keda/` los manifiestos **`scaledobject.yaml`** (`keda.sh/v1alpha1` combinando disparadores de lag de particiones Kafka/stream + saturación Prometheus con ventanas de estabilización), **`triggerauthentication.yaml`** y **`envoy-ratelimit-filter.yaml`** (`networking.istio.io/v1alpha3` `EnvoyFilter` token-bucket local para proteger los pods durante arranques en frío).
- **Chart Helm v3 de Auto-Escalado Horizontal (`cargo linda generate helm`)**:
  ```powershell
  cargo linda generate helm --min-replicas 3 --max-replicas 32 --port 8080 --force
  ```
  Genera en `charts/<servicio>/` un chart **Helm v3 (`apiVersion: v2`)** listo para producción con `Chart.yaml`, `values.yaml`, `templates/deployment.yaml` (reparto multi-zona `topologySpreadConstraints`, `securityContext` Zero-Trust y filtros probabilísticos `LINDA_SCALE_PROBABILISTIC_ENABLED`), `templates/hpa.yaml` (`autoscaling/v2`), `templates/pdb.yaml` (`policy/v1` `PodDisruptionBudget`) y `templates/service.yaml` (`/actuator/prometheus`).
- **Catálogo Event-Driven AsyncAPI 3.0.0 + CloudEvents v1.0.2 (`cargo linda generate asyncapi`)**:
  ```powershell
  cargo linda generate asyncapi --force
  ```
  Inspecciona las entidades de `src/domain/*.rs` y genera en `asyncapi/` la especificación **`asyncapi/asyncapi.json`** (**AsyncAPI 3.0.0** con canales CNCF CloudEvents v1.0.2 `dev.linda.<servicio>.<entidad>.created.v1`, operaciones `send`/`receive` y esquemas JSON) junto con **`asyncapi/event_handlers_stub.rs`** (puertos `pub trait <Entidad>EventStreamPort: Send + Sync` desacoplados del broker Kafka/NATS/RabbitMQ/Outbox).
- **Infraestructura Auto-Escalable Horizontal Terraform / OpenTofu (`cargo linda generate terraform`)**:
  ```powershell
  cargo linda generate terraform --provider aws --shards 8 --min-replicas 3 --max-replicas 32 --force
  ```
  Genera en `infra/terraform/` (`versions.tf`, `variables.tf`, `main.tf`, `outputs.tf`) la topología de auto-escalado horizontal (`min_replicas..max_replicas`), el anillo multi-AZ `LINDA_CLUSTER_SHARDING_SHARDS` y las sondas L7 `/actuator/health/{liveness,readiness}` (compatible con `terraform.exe` en **Windows 10**).
- **Esquema GraphQL SDL + Puertos Clean Architecture (`cargo linda generate graphql`)**:
  ```powershell
  cargo linda generate graphql --force
  ```
  Inspecciona las entidades de `src/domain/*.rs` y genera en `graphql/` el esquema **`graphql/schema.graphql`** (`scalar DateTime`, paginación Relay `PageInfo` / `<Entidad>Connection`, `Query` y `Mutation`) junto con **`graphql/resolvers_stub.rs`** (DTOs y traits `pub trait <Entidad>GraphqlPort: Send + Sync` desacoplados del adaptador HTTP `async-graphql` / `juniper`).
- **Manifiestos WinGet v1.6.0 y Empaquetador Windows 10 (`cargo linda generate winget`)**:
  ```powershell
  cargo linda generate winget --publisher MiOrganizacion --force
  ```
  Genera en `packaging/winget/` los 3 manifiestos YAML **Windows Package Manager v1.6.0** (`version`, `installer` con `MinimumOSVersion: 10.0.19041.0` y `defaultLocale` en `es-ES`) junto con `packaging/windows10/Build-LindaInstaller.ps1` (PowerShell 5.1 100 % ASCII que compila `x86_64-pc-windows-msvc`, comprime el `.zip`, calcula `SHA-256` y estampa `InstallerSha256`).
- **SBOM CycloneDX 1.5 y procedencia SLSA v1.0 (`cargo linda generate sbom`)**:
  ```powershell
  cargo linda generate sbom --force
  ```
  Analiza `Cargo.toml` sin requerir red y emite en `sbom/` el inventario **CycloneDX 1.5** (`sbom/bom.cdx.json` con PURLs `pkg:cargo/...`) y la declaración de procedencia **in-toto v1 / SLSA v1.0** (`sbom/slsa-provenance.json`).
- **Manifiestos Kubernetes / OpenShift Zero-Trust (`cargo linda generate k8s`)**:
  ```powershell
  cargo linda generate k8s --namespace produccion --replicas 3 --port 8080 --force
  ```
  Genera en `k8s/` manifiestos endurecidos `deployment.yaml` (`runAsNonRoot: true`, `readOnlyRootFilesystem: true`, `capabilities.drop: ["ALL"]`, sondas `/actuator/health/liveness` y `/actuator/health/readiness`), `service.yaml`, `hpa.yaml` (`autoscaling/v2`) y `networkpolicy.yaml`.
- **Pila SRE de Observabilidad: Prometheus, Alertas Burn-Rate, Grafana y OTel (`cargo linda generate observability`)**:
  ```powershell
  cargo linda generate observability --slo-bps 9990 --port 8080 --force
  ```
  Genera en `observability/` `prometheus.yml`, `alert_rules.yml` (alertas Google SRE `14.4x` *fast burn* y `6.0x` *slow burn*), `grafana_dashboard.json` y `otel-collector-config.yaml`.
- **Suites de pruebas de carga y SLOs (`cargo linda generate loadtest`)**:
  ```powershell
  cargo linda generate loadtest --url http://127.0.0.1:8080 --vus 20 --duration 30s --force
  ```
  Descubre automáticamente las rutas `GET` seguras del proyecto y genera en `loadtest/`:
  - `loadtest/k6_smoke_and_slo.js` (**Grafana k6** con umbrales `http_req_failed < 0.1%`, `p(95) < 200ms` y propagación W3C `traceparent`)
  - `loadtest/Invoke-LindaLoadTest.ps1` (**Windows 10 PowerShell 5.1** 100 % ASCII basado en `RunspacePool` concurrente que mide `P50Ms`, `P95Ms` y `P99Ms` sin binarios externos)
- **Contratos Protocol Buffers v3 + DTOs C++20 (`cargo linda generate grpc`)**:
  ```powershell
  cargo linda generate grpc --package pedidos.v1 --force
  ```
  Inspecciona las entidades de `src/domain/*.rs` y genera en `proto/`:
  - `proto/<servicio>.proto` (**Protocol Buffers v3** con opciones `csharp_namespace`, `java_package`, `go_package` y `php_namespace`)
  - `proto/buf.yaml` (**Buf v2** con reglas `STANDARD` y detección de cambios incompatibles `FILE`)
  - `proto/<servicio>_dto.hpp` (**C++20 DTOs** tipados compatibles con MSVC en Windows 10, Clang y GCC)
- **Puente FFI nativo C-ABI (`cargo linda generate ffi`)**:
  ```powershell
  cargo linda generate ffi --name mi_nucleo --force
  ```
  Genera en `ffi/` un puente en proceso protegido contra pánicos (`catch_unwind`) y balanceado en memoria (`linda_free_string` sobre el mismo CRT de Rust) listo para enlazar como `.dll` en **Windows 10**, `.so` en Linux o `.dylib` en macOS desde:
  - `ffi/linda_ffi_bridge.rs` (**Rust `extern "C"`**)
  - `ffi/linda_bridge.h` (**ISO C11 / C++17** con `__declspec(dllimport)` en `_WIN32`)
  - `ffi/linda_bridge.zig` (**Zig 0.13+** con `defer linda_free_string`)
  - `ffi/LindaNativeBridge.cs` (**Windows 10 C# / .NET P/Invoke** UTF-8)
- **Infraestructura local y servicio Windows 10 (`cargo linda generate infra`)**:
  ```powershell
  cargo linda generate infra --db mssql --port 8080 --force
  ```
  Genera `docker-compose.yml` con *healthchecks* para el motor elegido (`postgres`, `mysql`, `mariadb`, `mssql`, `oracle` o `valkey`) + coleccionador **Jaeger OTLP** (`:16686` / `:4318`) y el script ASCII limpio **`scripts/windows10-service.ps1`** para registrar tareas de arranque y reglas de Firewall en **Windows 10**.
- **Exportador estático OpenAPI 3.1.0 y espacio DBeaver (`generate openapi` y `generate dbeaver`)**:
  ```powershell
  cargo linda generate openapi --server https://api.midominio.es --force
  cargo linda generate dbeaver --db oracle --force
  ```
  `generate openapi` escanea estáticamente los controladores `#[rest_controller]` y escribe `openapi.json` (**OpenAPI 3.1.0** + `ProblemDetails` RFC 9457) sin arrancar el servidor; `generate dbeaver` genera `.dbeaver/data-sources.json` y `.dbeaver/project-description.xml` con `save-password: false` para cualquiera de los 6 motores SQL en **Windows 10**, Linux y macOS.
- **Generador de pipelines CI/CD multi-OS con matriz Windows 10 MSVC (`generate ci`)**:
  ```powershell
  cargo linda generate ci --provider all --force
  ```
  Genera `.github/workflows/ci.yml` (**GitHub Actions** con matriz `windows-latest` + `ubuntu-latest`), `azure-pipelines.yml` (**Azure DevOps** `Windows_MSVC` + `Linux_GNU`) y `.gitlab-ci.yml` (**GitLab CI**).

### `cargo linda generate slice`, `cargo linda doctor` y `cargo linda migrate`

- `cargo linda generate slice <PascalName> [--fields campo:Tipo,...] [--path <dir>] [--force]`: genera de forma incremental un *vertical slice* completo sobre un proyecto Clean Architecture existente (`src/domain/<entidad>.rs`, `src/application/<entidad>_use_cases.rs`, `src/presentation/<entidad>_controller.rs` y la siguiente migración `migrations/<N>_create_<plural>.sql` adaptada al dialecto SQL detectado en `Cargo.toml`), enlazándolo automáticamente en los `mod.rs` correspondientes sin sobrescribir ficheros previos salvo con `--force`.
- `cargo linda doctor [--path <dir>] [--json]`: inspecciona la topología de CPU y línea de caché del host (`hardware.cpu`), versión estable de `rustc` (`>= 1.88.0`), compilador nativo (`cl.exe` MSVC en Windows 10 o `cc` POSIX), presencia de las 4 capas Clean Architecture, exclusión de `.env` en `.gitignore`, integridad y orden de `migrations/*.sql`, descriptor `.dbeaver/data-sources.json` y espacio `.agents/`.
- `cargo linda migrate add <nombre> [--template blank|outbox|idempotency|audit|audit-chain|event-store|job-queue|blob-store|soft-delete-history|mfa-totp|tenant-quotas|gdpr-privacy|distributed-leases|financial-ledger|webauthn-passkeys|shard-topology|timeseries-rollup|stream-offsets|xa-2pc|online-backfill|projection-watermarks|partition-lifecycle|columnar-tiers|rebac-tuples|erasure-shards|dedup-chunks|bandit-arms|kms-envelopes|threshold-shares|epaxos-instances|distributed-snapshots|craq-versions|corfu-shared-log|faster-checkpoints|batch-checkpoints|state-machine|distributed-sessions|event-publications|durable-inbox-acl|scheduler-locks-jwk|config-epochs-dmn|saml-amqp-directory|wsse-fix-discovery|iot-edi-pqc-keys|payments-attestation-grid|avionics-supplychain-oran|robotics-hft-mpc|dicom-building-experiment|industrial-wallet-aviation|media-broadcast-jmap|telco-spatial-zk|lakehouse-regtech-mls|netsec-cxl-dora|quic-lineage-gnss|webrtc-bmc-fab|scada-genomics-dnssec|rail-quantum-otn|nuclear-seismic-uwb|aviation-medical-uds|space-subsea-logistics] [--db sqlite|postgres|mysql|mariadb|mssql|oracle] [--path <dir>]`: crea migraciones en blanco o con DDL empresarial listo para producción (`linda_outbox_messages`, `linda_idempotency_keys`, `linda_audit_events`, `linda_audit_chain`, `linda_event_stream` + `linda_aggregate_snapshots`, `linda_job_queue` + índice `idx_linda_job_queue_ready`, `linda_blob_objects` + índice `idx_linda_blob_sha256`, `linda_entity_history` + índice `idx_linda_history_as_of`, `linda_mfa_credentials` + índice `idx_linda_mfa_tenant`, `linda_tenant_quotas` + índice `idx_linda_quotas_window`, `linda_privacy_consents` + índice `idx_linda_privacy_subject`, `linda_distributed_leases` + índice `idx_linda_leases_expiry`, `linda_ledger_postings` + índice `idx_linda_ledger_balance`, `linda_passkey_credentials` + índice `idx_linda_passkey_subject`, `linda_shard_map` + índice `idx_linda_shard_range`, `linda_timeseries_points` + `linda_timeseries_hourly_rollup`, `linda_stream_consumer_offsets` + índice `idx_linda_stream_offsets_group`, `linda_xa_transactions` + índice `idx_linda_xa_indoubt`, `linda_schema_backfills` + índice `idx_linda_backfills_status`, `linda_projection_watermarks` + índice `idx_linda_projection_lag`, `linda_partition_ledger` + índice `idx_linda_partition_expiry`, `linda_columnar_tiers` + índice `idx_linda_columnar_compacted`, `linda_rebac_tuples` + índice `idx_linda_rebac_obj_rel`, `linda_erasure_shards` + índice `idx_linda_erasure_shards_stripe`, `linda_dedup_chunks` + índice `idx_linda_dedup_chunks_gc`, `linda_bandit_arms` + índice `idx_linda_bandit_arms_exp`, `linda_kms_envelopes` + índice `idx_linda_kms_envelopes_kek_ver`, `linda_threshold_shares` + índice `idx_linda_threshold_shares_ceremony`, `linda_epaxos_instances` + índice `idx_linda_epaxos_instances_status_seq`, `linda_distributed_snapshots` + índice `idx_linda_distributed_snapshots_topology_epoch`, `linda_craq_versions` + índice `idx_linda_craq_versions_key_clean_ver`, `linda_corfu_shared_log` + índice `idx_linda_corfu_shared_log_stream_offset`, `linda_faster_checkpoints` + índice `idx_linda_faster_checkpoints_ns_epoch`, `linda_batch_step_executions` + índice `idx_linda_batch_step_executions_job_resume`, `linda_state_machine_instances` + índice `idx_linda_fsm_instances_stalled`, `linda_distributed_sessions` + índice `idx_linda_sessions_principal_exp`, `linda_event_publications` + `linda_bitemporal_revisions` + índices `idx_linda_event_pub_incomplete` / `idx_linda_bitemporal_as_of`, `linda_durable_journal` + `linda_inbox_dedup` + `linda_object_acl_entries`, `linda_shedlock_fenced` + `linda_oidc_jwk_cache` + `linda_graphql_apq_vault`, `linda_config_epochs` + `linda_stomp_ack_journal` + `linda_dmn_audit_log`, `linda_saml_assertion_replay` + `linda_amqp_publisher_confirms` + `linda_ldap_group_cache`, `linda_wsse_nonce_replay` + `linda_fix_session_journal` + `linda_service_discovery_leases`, `linda_mqtt5_session_inbox` + `linda_edi_interchange_ledger` + `linda_pqc_key_inventory`, `linda_iso8583_settlement_journal` + `linda_tee_attestation_ledger` + `linda_ocpp_charging_sessions`, `linda_canfd_ccsds_telemetry` + `linda_slsa_rekor_provenance` + `linda_pfcp_oran_sessions`, `linda_dds_rtps_qos_events` + `linda_sbe_lob_executions` + `linda_mpc_psi_cohort_audits`, `linda_dicom_pacs_instances` + `linda_bacnet_matter_commands` + `linda_cuped_experiment_exposures`, `linda_ethercat_tsn_cycles` + `linda_oid4vp_credential_audits` + `linda_ndc_ais_telemetry_events`, `linda_c2pa_manifest_ledgers` + `linda_scte35_splice_schedules` + `linda_jmap_state_changes`, `linda_5g_snssai_slice_sessions` + `linda_spatial_hilbert_geofences` + `linda_zk_confidential_nullifiers`, `linda_iceberg_v2_snapshots` + `linda_emir_xbrl_regulatory_reports` + `linda_mls_treekem_group_epochs`, `linda_rpki_rov_vrp_entries` + `linda_cxl_nvmeof_tier_allocations` + `linda_dora_nis2_oscal_incidents`, `linda_quic_webtransport_sessions` + `linda_openlineage_wap_contracts` + `linda_rtcm3_gnss_raim_fixes`, `linda_webrtc_ice_turn_sessions` + `linda_redfish_spdm_cdu_telemetry` + `linda_secs_gem_wafer_spc_lots`, `linda_scada_dnp3_pmu_events` + `linda_genomics_vcf_crispr_calls` + `linda_dnssec_dane_ct_audits`, `linda_rail_etcs_cbtc_ma_events` + `linda_quantum_qkd_qec_sessions` + `linda_optical_otn_dwdm_channels`, `linda_nuclear_rps_epics_dosimetry` + `linda_seismic_shms_dart_events` + `linda_lorawan_uwb_apdu_sessions`, `linda_adsb_tcas_rvsm_surveillance` + `linda_medical_iec60601_aid_safety` + `linda_uds_doip_xcp_sessions`, `linda_dtn_bpv7_ccsds_conjunctions` + `linda_subsea_bop_pipeline_cathodic` + `linda_gs1_epc_vda5050_coldchain`) adaptado al dialecto SQL elegido.
- `cargo linda generate space-subsea-logistics [--name <app>] [--cdm-clearance 2000] [--rs485-fifo 16384] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target promela`: genera el paquete de **Redes Interplanetarias Tolerantes a Retardos `IETF RFC 9171 BPv7` (`CRC-32C 0x82F63B78` + `DTN Epoch 2000-01-01` + `Hop Count`) + Tramas Espaciales `CCSDS 132.0-B-3 AOS` (`VCFC` 24 bits) + Evasión de Colisiones Orbitales `CCSDS 508.0-B-1 CDM` ($P_c \ge 10^{-4}$ + $\Delta v$ de evasión), Integridad Submarina `API RP 1130/1175 NPW` + Preventor de Reventones `ISO 13628-6 BOP` (`EDS` + `Deadman Autoshear`) + Protección Catódica `NACE SP0169` (`-850..-1200 mV CSE`), Logística `GS1 EPC Gen2v2 SGTIN-96` (`TAM1`) + Flotas `VDMA 5050 v2.0 AMR` (`Base/Horizon` + zonas mutex) + Cadena de Frío `USP <1079.2> / EU GDP` (`MKT`) y Transceptor Industrial RS-485 `Serial.sys` (`DCB.fRtsControl = RTS_CONTROL_TOGGLE = 0x03`, `IOCTL_SERIAL_SET_QUEUE_SIZE = 0x001B0008`) en Windows 10** (`space-subsea-logistics/space-subsea-logistics-policy.toml`, `space-subsea-logistics/space_subsea_logistics_service.rs` y `space-subsea-logistics/Configure-Win10Rs485SpaceSubseaLogistics.ps1` en **Windows 10**) junto con el modelo formal concurrente verificado en lógica temporal lineal `LTL` **Holzmann `SPIN 6.5` / `Promela` (`#define W3C_TRACEPARENT_OCTETS 55`, `proctype LindaHttpClient`, `ltl no_unclassified_http_error`)** `sdk/linda_api_client.pml`.
- `cargo linda generate aviation-medical-uds [--name <app>] [--tcas-ra-tau 30] [--winusb-transfer 65536] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target alloy`: genera el paquete de **Vigilancia Aérea `ICAO Annex 10 / DO-260B 1090ES ADS-B` (`DF17 CRC-24 0xFFF409` + `NIC` + `CPR` par/impar) + Anticolisión Embarcada `RTCA DO-185B TCAS II v7.1` ($\tau_{\text{mod}}$ `RA`/`TA` + inversión de sentido) + Separación `ICAO Doc 9574 RVSM` (`FL290..=FL410` + estela turbulenta `RECAT-EU`), Seguridad Médica Clase III `IEC 60601-2-24 DERS` + Ventilación Mecánica Protectora `ISO 80601-2-12 / ARDSNet` ($\Delta P \le 15\ \text{cmH}_2\text{O}$) + Páncreas Artificial `FDA iCGM AID` (`IOB` + suspensión predictiva `PLGS < 70 mg/dL`), Diagnóstico Automotriz `ISO 13400-2 DoIP` (`0x03/0xFC` `TCP/UDP 13400`) + `ISO 14229-1 UDS` (`0x27 Seed-Key` `NRC 0x36` + `0x34..0x37 Flash`) + Calibración `ASAM MCD-1 XCP v1.5` y Tubería Bulk/Isócrona Kernel-Bypass `WinUSB` (`winusb.dll` `RAW_IO = 0x07`, `AUTO_CLEAR_STALL = 0x02`) en Windows 10** (`aviation-medical-uds/aviation-medical-uds-policy.toml`, `aviation-medical-uds/aviation_medical_uds_service.rs` y `aviation-medical-uds/Configure-Win10WinUsbAviationMedicalUds.ps1` en **Windows 10**) junto con el modelo formal relacional temporal verificado por SAT **Alloy `6.1` / `Kodkod` (`module LindaApiClient`, `fun W3cTraceparentExactLen : Int { 55 }`, `assert NoUnclassifiedErrorStatus`)** `sdk/LindaApiClient.als`.
- `cargo linda generate nuclear-seismic-uwb [--name <app>] [--rps-max-flux 1090] [--apdu-buffer 4096] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target isabelle`: genera el paquete de **Seguridad Nuclear `IEC 61513` (`2oo4` RPS Scram Voter) + Control de Aceleradores `EPICS v7 pvAccess` (`0xCA` + `ASG`) + Dosimetría `ICRP 103` (`20,000 uSv` ALARA), Alerta Sísmica Temprana `Allen STA/LTA` + `Eurocode 8` (`OBE`/`SSE` `PGA`) + Salud Estructural de Puentes `SHM` ($\Delta k/k_0$) + Tsunámetros `NOAA DART BPR`, Redes `LoRaWAN TS001` (`MIC` + `ADR`) + `IEEE 802.15.4z FiRa UWB STS DS-TWR` + Tarjetas Criptográficas `ISO/IEC 7816-4 APDU` (`0x9000`) y Canal Nativo `WinSCard` PC/SC (`winscard.dll` `SCARD_SCOPE_SYSTEM = 0x00000002`, `SCARD_PROTOCOL_T1 = 0x00000002`) en Windows 10** (`nuclear-seismic-uwb/nuclear-seismic-uwb-policy.toml`, `nuclear-seismic-uwb/nuclear_seismic_uwb_service.rs` y `nuclear-seismic-uwb/Configure-Win10WinSCardNuclearSeismicUwb.ps1` en **Windows 10**) junto con la teoría formal de lógica de orden superior **Isabelle/HOL `2025` (`theory LindaApiClient imports Main`, `W3cTraceparentExactLen = 55`, `lemma rfc9457_problem_floor_soundness`)** `sdk/LindaApiClient.thy`.
- `cargo linda generate rail-quantum-otn [--name <app>] [--surface-distance 9] [--fltmgr-altitude 371200] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target tlaplus`: genera el paquete de **Señalización Ferroviaria `UNISIG SUBSET-026/036/037 ERTMS/ETCS Nivel 2/3` (`Eurobalise CRC-16` + `Euroradio Safety Layer`) + Enclavamiento Vital `IEEE 1474.1 CBTC` (`CENELEC EN 50128 SIL-4`), Computación Cuántica Tolerante a Fallos `Surface Code QEC` + `ETSI GS QKD 014 BB84` (`QBER <= 11%` Shor-Preskill) + `OpenQASM 3.0`, Transporte Óptico Submarino `ITU-T G.709 OTU4` (`0xF6F6F6282828` + `BIP-8`) + `ITU-T G.694.1 Flex-Grid DWDM` (`193.1 THz + n*6.25 GHz`) + `ITU-T G.8264 SyncE ESMC` (`0x8809`) y Puerto de Comunicación de Minifiltros de Kernel `FltMgr` (`FltCreateCommunicationPort` `0x001F0001`, altitud `360000..=389999`) en Windows 10** (`rail-quantum-otn/rail-quantum-otn-policy.toml`, `rail-quantum-otn/rail_quantum_otn_service.rs` y `rail-quantum-otn/Configure-Win10FltMgrRailQuantumOtn.ps1` en **Windows 10**) junto con la especificación formal en lógica temporal de acciones **Lamport `TLA+` / `TLC` (`MODULE LindaApiClient`, `W3cTraceparentExactLen == 55`, `TypeInvariant`, `SafetyInvariant`)** `sdk/LindaApiClient.tla`.
- `cargo linda generate scada-genomics-dnssec [--name <app>] [--rocof-mhz-s 1000] [--dml-heap-views 65536] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target dafny`: genera el paquete de **Subestaciones Eléctricas `IEEE 1815 DNP3` (`0x0564` + `Select-Before-Operate` + `SAv5`) + Cortafuegos `Modbus TCP` + Relés Sincrofasoriales `IEEE C37.118.2 PMU ROCOF`, Bioinformática Clínica `SAM CIGAR / Phred+33` + `VCF v4.3 / Hardy-Weinberg` + Seguridad `CRISPR-Cas9 SpCas9 Off-Target`, Autoridad `DNSSEC RFC 4034` + `DANE TLSA RFC 6698` + `DoH RFC 8484` + `Certificate Transparency RFC 6962` y Cómputo Tensorial Headless `DirectML (DML_FEATURE_LEVEL_5_0 0x5000 + DXCore MCDM NPU/GPU)` en Windows 10** superando a **Automatak OpenDNP3 Java / Jamod / OpenPDC**, **Broad HTSJDK / GATK** y **dnsjava / Netty DNS** (`scada-genomics-dnssec/scada-genomics-dnssec-policy.toml`, `scada-genomics-dnssec/scada_genomics_dnssec_service.rs` y `scada-genomics-dnssec/Configure-Win10DirectMlDxcoreCompute.ps1` en **Windows 10**) junto con el cliente HTTP con verificación formal Hoare y pre/postcondiciones SMT **AWS `Dafny 4.9+` (`ghost predicate ValidW3cTraceparent(tp: string) { |tp| == 55 }`, `requires`/`ensures` Z3)** `sdk/LindaApiClient.dfy`.
- `cargo linda generate webrtc-bmc-fab [--name <app>] [--pacing-kbps 25000] [--spc-cd-pm 13500] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target fstar`: genera el paquete de **Comunicaciones Tiempo Real `IETF RFC 8445 ICE` + `RFC 5389 STUN` (`0x2112A442`) + `RFC 8656 TURN` + `RFC 3711 SRTP` (`ROC` 48 bits) + `RFC 8832 DCEP`, Telemetría Bare-Metal `DMTF Redfish DSP0266` + Atestación Hardware `SPDM v1.3 DSP0274` + `IPMI v2.0 RMCP+` + Refrigeración Líquida `CDU PUE` de Pods IA, Automatización de Salas Blancas 300mm `SEMI E37 HSMS / E5 SECS-II / E30 GEM` + Control Estadístico `Western Electric SPC` y Pacing Determinista `WinSock2 qWAVE (QOS2.dll DSCP 46 EF + SIO_UDP_CONNRESET 0x9800000C)` en Windows 10** superando a **Kurento / Jitsi Videobridge**, **OpenBMC Java / IPMI4J** y **SECS4J** (`webrtc-bmc-fab/webrtc-bmc-fab-policy.toml`, `webrtc-bmc-fab/webrtc_bmc_fab_service.rs` y `webrtc-bmc-fab/Configure-Win10QwaveWebRtcFab.ps1` en **Windows 10**) junto con el cliente HTTP con tipos de refinamiento Z3 **Project Everest `F*` / `HACL*` / `Low*` (`type w3c_traceparent_t = s:string{strlen s = 55}`, `type http_status_2xx_t`)** `sdk/LindaApiClient.fst`.
- `cargo linda generate quic-lineage-gnss [--name <app>] [--quic-udp-payload 1350] [--msquic-workers 8] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target rocq`: genera el paquete de **Transporte `IETF RFC 9000 QUIC` (Auto-Ajuste BDP + Varint 62 bits) + Compresión `RFC 9204 QPACK` + `RFC 9114 / RFC 9297 HTTP/3 WebTransport` (Datagramas sin Bloqueo HOL), Linaje `LF AI OpenLineage v2` + Contratos de Datos `Bitol ODCS v3.0` + Cortacircuitos `Write-Audit-Publish (WAP)`, Cinemática Satelital `RTCM 10403.3` (`CRC-24Q 0x1864CFB`) + `NTRIP v2` + Integridad Autónoma `RAIM` + Navegación a Estima `Wheel+IMU` y Descarga Kernel `MsQuic (msquic.dll Schannel TLS 1.3)` + `WinSock2 USO/URO` en Windows 10** superando a **Netty Incubator QUIC**, **Marquez / Soda Core** y **GNSS BKG NTRIP** (`quic-lineage-gnss/quic-lineage-gnss-policy.toml`, `quic-lineage-gnss/quic_lineage_gnss_service.rs` y `quic-lineage-gnss/Configure-Win10MsQuicOffload.ps1` en **Windows 10**) junto con el cliente HTTP formalmente verificado en el Cálculo de Construcciones Inductivas **Rocq Prover `9.0` / Coq `8.20` (`tp_valid_len_55 : String.length tp_header = 55%nat`, `Inductive HttpStatus2xx`)** `sdk/LindaApiRocqClient.v`.
- `cargo linda generate netsec-cxl-dora [--name <app>] [--bgp-asn 65001] [--ndv2-cq 4096] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target agda`: genera el paquete de **Enrutamiento Carrier `BGP-4 RFC 4271` + Amortiguación de Flaps `RFC 2439` + `RPKI ROV RFC 6811` + `IPFIX RFC 7011`, Tejido de Centro de Datos `RoCEv2 UDP/4791` + `NVMe-oF/TCP TP8000` (`CRC-32C`) + Memoria Escalonada `CXL 3.0`, Ciberresiliencia Regulatoria `UE DORA (4h/72h/30d)` & `NIS2 (24h/72h/30d)` + `NIST OSCAL 1.1.2` + `FIRST CVSS v4.0` y Kernel-Bypass `NetworkDirect v2 (NDv2 / NDKPI ndproxy.sys)` `RoCEv2` (`PFC Priority 3`, `0x00000001`) en Windows 10** superando a **OpenDaylight BGPCEP**, **DiSNI / SPDK Java** y **OSCAL Java** (`netsec-cxl-dora/netsec-cxl-dora-policy.toml`, `netsec-cxl-dora/netsec_cxl_dora_service.rs` y `netsec-cxl-dora/Configure-Win10Ndv2RoceV2Rdma.ps1` en **Windows 10**) junto con el cliente HTTP con teoría intensional de tipos dependientes **Agda (`2.6.4+`, `{-# OPTIONS --without-K #-}`, `validLength55 : listLength (primStringToList header) ≡ 55`)** `sdk/LindaApiClient.agda`.
- `cargo linda generate lakehouse-regtech-mls [--name <app>] [--mls-leaves 512] [--nvme-qd 256] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target idris`: genera el paquete de **Lakehouse Columnar `Apache Arrow IPC (ARROW1 64B)` + `Parquet 256-bit Split-Block Bloom Filter` + `Apache Iceberg v2` Merge-on-Read (`MoR`), Motor Regulatorio `XBRL 2.1` (`i128` Exacto) + Riesgo `Basilea III/IV FRTB` (`97.5% Expected Shortfall`) & `SA-CCR` (`1.4x EAD`) + `EMIR Refit` (`ISO 17442 LEI` / `CPM-IOSCO UTI`), Privacidad `IETF RFC 9420 MLS TreeKEM` + `RFC 9458 Oblivious HTTP` + `RFC 9576 Privacy Pass` y Passthrough Directo `StorNVMe` `IOCTL_STORAGE_PROTOCOL_COMMAND (0x002DD380)` + `0xC0000000` en Windows 10** superando a **Apache Arrow/Iceberg Java**, **Arelle**, **OpenGamma Strata** y **BouncyCastle / Netty HTTP** (`lakehouse-regtech-mls/lakehouse-regtech-mls-policy.toml`, `lakehouse-regtech-mls/lakehouse_regtech_mls_service.rs` y `lakehouse-regtech-mls/Configure-Win10StorNvmeLakehouse.ps1` en **Windows 10**) junto con el cliente HTTP con teoría cuantitativa de tipos lineales (`QTT 1`) **Idris 2 (`0.7+`, `(1 _ : LinearHttpSession)`)** `sdk/LindaApiClient.idr`.
- `cargo linda generate telco-spatial-zk [--name <app>] [--max-nas-count-drift 64] [--travel-rule-cents 100000] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target lean`: genera el paquete de **Núcleo 5G Standalone `3GPP TS 23.501 / TS 29.500 SBA` (`S-NSSAI` `SST` + `SD`) + Seguridad `TS 24.501 NAS-5GS` (`COUNT` 24 bits + Privacidad `SUCI`) + `GSMA CAMARA QoD`, Geometría Binaria `OGC WKB` + `RFC 7946 GeoJSON` + Geocercas Espaciales `Hilbert Order-16` + Telemetría Agrícola `ISO 11783 ISOBUS`, Libro Mayor Confidencial `Pedersen` + Pruebas de Rango de Conocimiento Cero `Fiat-Shamir OR-Sigma 16-bit` + `FATF IVMS101` y Transporte Directo Cero-Red `AF_HYPERV (34)` + `HVSOCKET_HIGH_VTL (8)` + `ENCLAVE_TYPE_VBS (0x00000010)` en Windows 10** superando a **Open5GS / Free5GC / Mobicents**, **GeoTools / JTS / Hibernate Spatial** y **Hyperledger Besu / Corda / BouncyCastle ZKP** (`telco-spatial-zk/telco-spatial-zk-policy.toml`, `telco-spatial-zk/telco_spatial_zk_service.rs` y `telco-spatial-zk/Configure-Win10HvSocketVbsEnclave.ps1` en **Windows 10**) junto con el cliente HTTP con verificación formal de tipos dependientes **Lean 4.14+ (`validLen : header.length = 55`)** `sdk/LindaApiClient.lean`.
- `cargo linda generate media-broadcast-jmap [--name <app>] [--vrx-full 16] [--jmap-history 4096] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target nix`: genera el paquete de **Procedencia Multimedia Criptográfica `C2PA v2.1` + `ISO/IEC 19566-5 JUMBF` + Divulgación `EU AI Act Art. 50` (`IPTC DigitalSourceType`), Producción IP de Ultra-Baja Latencia `SMPTE ST 2110-20/21` (`VRX`) + Inserción Publicitaria `ANSI/SCTE 35` (`90 kHz` + `CRC-32`) + `RIST Main Profile`, Groupware Empresarial `IETF RFC 8620 JMAP` + `RFC 5545 CalDAV` + `RFC 5228 Sieve` y Aceleración Hardware `D3D11_CREATE_DEVICE_VIDEO_SUPPORT (0x00000800)` + `DXGI FrameLatencyWaitableObject (0x00000040)` + `WDDM 2.7 HwSchMode = 2` en Windows 10** superando a **Adobe c2pa-java**, **AWS Elemental / GStreamer Java** y **Apache James JMAP** (`media-broadcast-jmap/media-broadcast-jmap-policy.toml`, `media-broadcast-jmap/media_broadcast_jmap_service.rs` y `media-broadcast-jmap/Configure-Win10D3d11DxgiHwSch.ps1` en **Windows 10**) junto con el cliente declarativo reproducible **Nix 2.24+ / NixOS Flakes (`pkgs.writeShellApplication`)** `sdk/linda-api-client.nix`.
- `cargo linda generate industrial-wallet-aviation [--name <app>] [--tsn-cycle-ns 1000000] [--expected-wkc 6] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target gleam`: genera el paquete de **Automatización Industrial `IEC 61158 EtherCAT` (`0x88A4` LRW + `WKC`) + `PROFINET IO RT` (`0x8892` `CycleCounter`) + `IEEE 802.1Qbv TSN` (Time-Aware Shaper + `Guard Band`), Cartera Soberana `eIDAS 2.0 EUDI Wallet` (`W3C DID Core did:key/did:web` + `Bitstring Status List` + `OpenID4VP KB-JWT`), Aviación `IATA NDC / ONE Order` + Telegramas `ARINC Type-B` + Telemetría Marítima `ITU-R M.1371 AIS` (`!AIVDM`) y Ajuste NIC de Ultra-Baja Latencia `SIO_UDP_CONNRESET (0x9800000C)` + `NtSetTimerResolution (500 us)` + Bypass NDIS RSC en Windows 10** superando a **Eclipse Milo / Apache PLC4X**, **Walt.id / Keycloak OID4VCI** y **Amadeus / AIS SDKs** (`industrial-wallet-aviation/industrial-wallet-aviation-policy.toml`, `industrial-wallet-aviation/industrial_wallet_aviation_service.rs` y `industrial-wallet-aviation/Configure-Win10LowLatencyNicTsn.ps1` en **Windows 10**) junto con el cliente funcional tipado **Gleam 1.6+ BEAM/JS (`pub type LindaClient`)** `sdk/linda_api_client.gleam`.
- `cargo linda generate dicom-building-experiment [--name <app>] [--dicom-shift-days -120] [--msprt-tau-bps 400] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target solidity`: genera el paquete de **Radiología e Imagen Médica PACS `NEMA DICOM PS3.5/PS3.10` (`Explicit VR LE`) + Des-identificación Longitudinal `HIPAA §164.514(b) / PS3.15 Safe-Harbor` (`2.25.<u128>`) + `DICOMweb STOW-RS/WADO-RS`, Automatización de Edificios `ASHRAE 135 BACnet/IP` (Prioridad 16) + `CSA Matter 1.3 Fabric ACL` + `KNXnet/IP DPT 9.001`, Experimentación Causal `CNCF OpenFeature v1.x` + `SRM Chi-Square` + `Microsoft CUPED` + `mSPRT` y Anillo Circular RAM `Advapi32.dll!StartTraceW` + `TraceSetInformation(TracePmcCounterListInfo = 24)` en Windows 10** superando a **PixelMed / dcm4che**, **BACnet4J** y **LaunchDarkly / Statsig Java SDKs** (`dicom-building-experiment/dicom-building-experiment-policy.toml`, `dicom-building-experiment/dicom_building_experiment_service.rs` y `dicom-building-experiment/Configure-Win10EtwPmcRingTrace.ps1` con `EVENT_TRACE_BUFFERING_MODE = 0x00000400` en **Windows 10**) junto con el puente de oráculos **Solidity `^0.8.28` (`contract LindaApiOracleBridge`)** `sdk/LindaApiOracleBridge.sol`.
- `cargo linda generate robotics-hft-mpc [--name <app>] [--dds-domain 42] [--psi-k-anonymity 25] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target vhdl`: genera el paquete de **Robótica Autónoma `OMG DDS-RTPS v2.5` + `ROS 2 Jazzy/Kilted QoS RxO` + `DDS-Security v1.1`, Microestructura Bursátil `FIX SBE v2.0` + `Nasdaq ITCH 5.0 / OUCH 5.0` + Libro de Órdenes `L3 Price-Time` con `STP`, Analítica Confidencial `IETF RFC 9497 OPRF PSI` + `Chor-Kushilevitz Multi-Server PIR` en $\text{GF}(2^8)$ + `Beaver Triple MPC` y Planificador de Kernel `Avrt.dll MMCSS` + Marcado de Paquetes `QOS2.dll DSCP 46` en Windows 10** superando a **eProsima Fast-DDS / CycloneDDS Java**, **Aeron / Agrona / Chronicle Queue** y **Google Private Join and Compute** (`robotics-hft-mpc/robotics-hft-mpc-policy.toml`, `robotics-hft-mpc/robotics_hft_mpc_service.rs` y `robotics-hft-mpc/Configure-Win10MmcssPacketQosDscp.ps1` con `AVRT_PRIORITY_CRITICAL = 2` y `QOSAddSocketToFlow` en **Windows 10**) junto con el cliente **IEEE 1076-2019 VHDL VHPI (`package linda_api_client_pkg is`)** `sdk/linda_api_client_pkg.vhd`.
- `cargo linda generate avionics-supplychain-oran [--name <app>] [--ptp-budget-ns 1500] [--secoc-mac-bits 32] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target systemverilog`: genera el paquete de **Aviónica y Automoción `AUTOSAR SecOC CAN-FD` (`64 bytes`) + `SOME/IP SD` + Telemetría Espacial `CCSDS 133.0-B-2` (`CRC-16-CCITT`), Transparencia de Cadena de Suministro `Sigstore Rekor` (`RFC 6962` Merkle) + `SLSA v1.0 / Fulcio` + Sellado de Tiempo Cualificado `RFC 3161 eIDAS 2.0 QTSA`, Redes 5G Open RAN `IEEE 1588v2 PTP` (`ITU-T G.8275.1`) + `3GPP N4 PFCP UPF` + `O-RAN E2SM-KPM/RC` y Captura Hardware `SIO_TIMESTAMPING` (`0x980000EB`) en Windows 10** superando a **AUTOSAR Classic/Adaptive**, **NASA cFS / Yamcs**, **Sigstore Java** y **ONOS / O-RAN SC** (`avionics-supplychain-oran/avionics-supplychain-oran-policy.toml`, `avionics-supplychain-oran/avionics_supplychain_oran_service.rs` y `avionics-supplychain-oran/Configure-Win10PtpHardwareTimestamping.ps1` con `TIMESTAMPING_FLAG_RX_TX = 0x00000003` en **Windows 10**) junto con el cliente **IEEE 1800-2023 SystemVerilog DPI-C (`package linda_api_client_pkg;`)** `sdk/linda_api_client_pkg.sv`.
- `cargo linda generate payments-attestation-grid [--name <app>] [--feeder-deci-amps 500] [--min-tcb-svn 16] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target abap`: genera el paquete de **Adquirencia Financiera `ISO 8583` de 128 bits + `ANSI X9.24-3 DUKPT` + Tarificación `3GPP TS 32.299 Diameter Ro/Rf OCS`, Cómputo Confidencial `IETF RFC 9334 RATS` (`AMD SEV-SNP` / `Intel TDX`) + Divulgación Selectiva `SD-JWT / BBS+`, Red Eléctrica `OCPP 2.0.1` / `ISO 15118-20 V2G` + Protección `IEC 61850 GOOSE` y Sandbox `Less Privileged AppContainer (LPAC)` en Windows 10** superando a **jPOS**, **Mobicents jDiameter**, **Keycloak OID4VC** y **SteVe OCPP** (`payments-attestation-grid/payments-attestation-grid-policy.toml`, `payments-attestation-grid/payments_attestation_grid_service.rs` y `payments-attestation-grid/Verify-Win10LpacAppContainer.ps1` con `PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY = 0x00020012` en **Windows 10**) junto con el cliente **SAP S/4HANA ABAP Cloud (`CLASS zcl_linda_api_client DEFINITION PUBLIC FINAL`)** `sdk/zcl_linda_api_client.clas.abap`.
- `cargo linda generate iot-edi-pqc [--name <app>] [--deadband-bps 250] [--max-key-age-days 90] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target apex`: genera el paquete de **Telemetría Industrial `MQTT v5.0` (`$share` / Topic Aliases / `QoS 2`) + `CoAP` RFC 7959 `Block1` + `OPC UA` IEC 62541 Deadband, Salud Clínica `HL7 FHIR R4` + `SMART-on-FHIR v2` + `HL7 v2 MLLP` + Cadena de Suministro `ASC X12 / UN-EDIFACT`, Criptografía Post-Cuántica Híbrida `NIST FIPS 203 ML-KEM-768 / FIPS 204 ML-DSA-65` y Custodia `VBS LsaIso.exe CNG Key Guard` en Windows 10** superando a **Spring Integration MQTT**, **Eclipse Californium**, **Eclipse Milo**, **HAPI FHIR**, **Apache Camel EDI** y **BouncyCastle PQC** (`iot-edi-pqc/iot-edi-pqc-policy.toml`, `iot-edi-pqc/iot_edi_pqc_service.rs` y `iot-edi-pqc/Verify-Win10VbsKeyGuard.ps1` con `NCRYPT_USE_VIRTUAL_ISOLATION_FLAG = 0x00020000` en **Windows 10**) junto con el cliente **Salesforce Apex v62 (`public with sharing class LindaApiClient`)** `sdk/LindaApiClient.cls`.
- `cargo linda generate soap-fix-discovery [--name <app>] [--heartbeat-secs 30] [--panic-bps 8500] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target smalltalk`: genera el paquete de **Pasarela SOAP 1.2 Zero-XXE + OASIS WS-Security 1.1 + W3C MTOM, Motor Bursátil `FIX 4.4 / FIXT 1.1` + Liquidador `ISO 20022 pacs.008` (`IBAN` Mod-97 / `LEI` ISO 17442), Descubrimiento de Servicios Consciente de Zona y Blindaje Hardware `Intel CET + ACG` en Windows 10** superando a **Spring-WS + Apache WSS4J**, **QuickFIX/J**, **Prowide ISO 20022** y **Spring Cloud Eureka / Consul** (`capital-markets/soap-fix-discovery-policy.toml`, `capital-markets/soap_fix_discovery_service.rs` y `capital-markets/Enable-Win10CetAcgMitigations.ps1` con `ProcessUserShadowStackPolicy (15)` + `ProcessDynamicCodePolicy (2)` + `ProcessSystemCallDisablePolicy (9)` en **Windows 10**) junto con el cliente de mercados de capitales **Pharo 12 / GemStone/S 64 / ANSI Smalltalk-80 (`Object subclass: #LindaApiClient`)** `sdk/LindaApiClient.st`.
- `cargo linda generate identity-amqp-hal [--name <app>] [--poison-limit 5] [--max-unconfirmed 4096] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target lisp`: genera el paquete de **Directorio LDAP/AD Anti-Inyección RFC 4515 (`1.2.840.113556.1.4.1941`), SSO SAML 2.0 XSW-Safe + Kerberos/SPNEGO EPA, Broker AMQP de Colas Quorum con Publisher Confirms, Hipermédia `HAL-FORMS` y Auditoría `SSPI secur32.dll` en Windows 10** superando a **Spring LDAP**, **Spring Security SAML2**, **Spring Security Kerberos**, **Spring AMQP** y **Spring HATEOAS** (`identity-amqp/identity-amqp-hateoas-policy.toml`, `identity-amqp/identity_amqp_hal_service.rs` y `identity-amqp/Configure-Win10SspiKerberosEpa.ps1` con `ASC_REQ_MUTUAL_AUTH | ASC_REQ_REPLAY_DETECT | ASC_REQ_SEQUENCE_DETECT = 0x0000000E` + `SECBUFFER_CHANNEL_BINDINGS = 14` en **Windows 10**) junto con el cliente simbólico/IA **ANSI Common Lisp / SBCL 2.4+ (`(defpackage #:linda-api-client ...)`)** `sdk/linda-api-client.lisp`.
- `cargo linda generate config-rsocket-dmn [--name <app>] [--max-epochs 64] [--port 8080] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target prolog`: genera el paquete de **Bus MVCC de Configuración Cifrada `{cipher}`, Multiplexor `RSocket v1.0` (`REQUEST_N`/`LEASE`) + Broker `STOMP 1.2` con Comodines/DLQ, Motor de Decisiones `OMG DMN 1.4` FEEL y Sellado Hardware `DPAPI + CNG TPM 2.0` en Windows 10** superando a **Spring Cloud Config Server**, **Spring Cloud Bus**, **Spring RSocket**, **Spring WebSocket STOMP** y **Drools / Camunda DMN** (`config_dmn/config-rsocket-dmn-policy.toml`, `config_dmn/config_rsocket_dmn_service.rs` y `config_dmn/Seal-ConfigMasterKeyWin10Tpm.ps1` con `Microsoft Platform Crypto Provider` + `CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN = 0x00000005` en **Windows 10**) junto con el cliente lógico/inferencia simbólica **SWI-Prolog 9.2+ / ISO Prolog (`:- module(linda_api_client, ...)`)** `sdk/linda_api_client.pro`.
- `cargo linda generate shedlock-federation [--name <app>] [--max-depth 10] [--port 8080] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target tcl`: genera el paquete de **Cerrojos Distribuidos con Tokens de Esgrima Monotónicos (`ShedLock`/DAG), Cortafuegos GraphQL APQ, Federación OIDC Multi-Emisor con RFC 8693 Token Exchange y Micro-Segmentación WFP Loopback en Windows 10** superando a **ShedLock**, **Quartz Clustered**, **Spring for GraphQL / DGS** y **Spring OAuth2 Resource Server** (`scheduler/shedlock-graphql-oidc-policy.toml`, `scheduler/fenced_federation_service.rs` y `scheduler/Configure-WfpLoopbackIsolationWin10.ps1` con `FWPM_LAYER_ALE_AUTH_CONNECT_V4` en **Windows 10**) junto con el cliente **Tcl 9.0 (`::oo::class create ::linda::ApiClient`)** `sdk/linda_api_client.tcl` para automatización EDA de semiconductores y redes.
- `cargo linda generate durable-workflow [--name <app>] [--partitions 12] [--max-steps 2048] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target matlab`: genera el paquete de **Ejecución Durable con Replay Determinista, Binder de Streams Cooperative-Sticky, ACLs Jerárquicas de Máscara de Bits y Descriptor SDDL Windows 10** superando a **Spring Cloud Stream**, **Spring Security ACL**, **Spring Vault Transit** y **Temporal/Restate** (`workflows/durable-stream-acl-policy.toml`, `workflows/durable_workflow_service.rs` y `workflows/Verify-DurablePipeSddlWin10.ps1` con `PIPE_REJECT_REMOTE_CLIENTS` `0x00000008` en **Windows 10**) junto con el cliente cuantitativo y de ingeniería de control **MATLAB R2024b / GNU Octave (`classdef LindaApiClient`)** `sdk/LindaApiClient.m`.
- `cargo linda generate bitemporal-audit [--name <app>] [--entity ContractRate] [--retention-days 2555] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target cobol`: genera el plano de **Auditoría Bitemporal de Revisiones (`valid_time` × `tx_time` SQL:2011) y Publicación Transaccional de Eventos Modulith** sin sobrecarga de *dirty-checking* JVM superando a **Hibernate Envers** y **Spring Modulith** (`audit/bitemporal-audit-policy.toml`, `audit/bitemporal_audit_pipeline.rs` y `audit/Verify-BitemporalAuditWin10.ps1` con auditoría `SIO_CPU_AFFINITY` en **Windows 10**) junto con el cliente bancario/mainframe **COBOL 2023 (`ISO/IEC 1989:2023`, `JSON GENERATE` / `JSON PARSE`)** `sdk/LINDA-API-CLIENT.cbl`.
- `cargo linda generate ai-gateway [--name <app>] [--max-tokens 1000000] [--mmr-lambda-bps 6500] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target fortran`: genera el plano de pasarela **IA/RAG Agéntica, Cortafuegos Anti-Inyección de Prompts y Diversificación MMR** sin sobrecarga JVM superando a **Spring AI** (`ai/rag-gateway-policy.toml`, `ai/rag_guardrail_pipeline.rs` y `ai/Test-AiGatewayWin10EcoQos.ps1` con auditoría `EcoQoS` en **Windows 10**) junto con el cliente científico/HPC **Modern Fortran 2023 (`use, intrinsic :: iso_c_binding`)** `sdk/linda_api_client.f90`.
- `cargo linda generate contract-tests [--name <app>] [--consumers web-spa,partner-gateway] [--max-p99-ms 50] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target ada`: genera el conjunto de contratos dirigidos por el consumidor (**Consumer-Driven Contracts**) sin sobrecarga JVM superando a **Spring Cloud Contract / Pact** (`contracts/consumer-driven-contracts.toml`, `contracts/provider_contract_audit.rs` y `contracts/Verify-ContractsWin10.ps1` para **Windows 10**) junto con el cliente **Ada 2022 / SPARK (`pragma SPARK_Mode (On)`)** `sdk/linda_api_client.ads` para sistemas críticos aeroespaciales, ferroviarios y de tiempo real estricto.
- `cargo linda generate spring-migrator [--name <app>] [--bounded-contexts orders,billing,inventory] [--out <dir>] [--path <dir>] [--force]` y `cargo linda generate sdk --target groovy`: genera el plano de migración automatizado de **Java Spring Boot / Spring Modulith / Spring Batch a Linda Clean Architecture** (`deploy/spring-migrator/spring-to-linda-equivalence.toml`, `modulith-bounded-contexts.yaml` sin ciclos y `Measure-LindaVsSpringWin10Footprint.ps1` para auditar `WorkingSet64` y `PrefetchVirtualMemory` en **Windows 10**) junto con el cliente **Apache Groovy 4+ (`@CompileStatic`)** `sdk/LindaApiClient.groovy`.
- `cargo linda migrate status [--path <dir>]` y `cargo linda migrate verify [--path <dir>]`: enumeran y verifican en CI/CD versiones monotónicas, ausencia de marcadores de conflicto Git, comillas simples y comentarios `/* ... */` balanceados y sumas `FNV-1a` normalizando `CRLF`/`LF` entre **Windows 10** y Linux.

