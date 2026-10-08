# Testing y desarrollo del workspace

`tools/offline-check/run.sh` compila y ejecuta tests reales con un `rustc` suelto, sin cargo ni crates.io: es la red de seguridad para entornos sin red, mientras `cargo test --workspace` sigue siendo la comprobación de verdad. Doce binarios y **344 tests**, cada uno con sus shims para lo que el crate espera del resto:

| Binario | Qué compila de verdad | Qué sustituye |
| --- | --- | --- |
| `config_tests` | El módulo `config` de `linda-cli` (31 tests). | Un `linda_core` de relleno con entorno, fuentes, TOML, `.env` y el export. |
| `cache_tests` | El módulo `cache` de `linda-core` entero. | El crate root: entorno con perfiles, helpers de propiedades y el trait de enlace. |
| `autoconfigure_tests` | El crate `linda-autoconfigure` entero (81 tests), más los módulos `cache` y `logging` reales. | Contexto con registro de beans, informe de condiciones, planificador y registro de logging. |
| `scaffold_tests` | El generador de proyectos de `linda-cli` (`project.rs`). | Nada: solo necesita `std` y su helper de errores, así que se genera un proyecto real en un directorio temporal y se inspeccionan sus ficheros. |
| `cli_tests` | La suite del CLI al completo: `error`, `project`, `config`, `migration`, `dev` (5) y `tests.rs` (28), más `qr` y `dotenv` enlazados del `linda-core` real. | `linda-core`, `tempfile`, `toml`, `ctrlc` y `libc`. |
| `core_env_tests` | La capa de configuración y de runtime del core tal y como se publica: `environment.rs` (19 tests), `refresh.rs` (22), `property_sources.rs` (11), `logging.rs` (20), `exchange.rs` (15), `dotenv.rs` (11), `event.rs` (6), `configuration.rs` (6), `duration.rs` (2) y `dependency.rs` (2), más el test del arnés, 115 en total. | Solo el crate root (los nombres y las macros que esos módulos importan), `thiserror`, `parking_lot` y `tempfile`. |
| `shim_tempfile_tests` `shim_toml_tests` `shim_ctrlc_tests` `shim_libc_tests` `shim_thiserror_tests` `shim_parking_lot_tests` | Los propios dobles. | Los crates reales: un doble con un fallo no debe hacer pasar el test que lo usa. |

Dos de estos binarios encontraron bugs reales que ningún compilador de un entorno sin cargo había tocado. `scaffold_tests` destapó un `format!` con llaves del código generado sin escapar (un error de compilación latente en `linda-cli`), y `cli_tests` encontró que la línea `[database] url` se escribía sin comillas: TOML inválido en **todos** los proyectos generados con `data-*` o `actuator-*`. Por eso los templates se comprueban en las dos direcciones: un proyecto con actuator recibe la tabla `[cache]` y `apply_all(&standard(), &context)`, uno con base de datos recibe un `url` que `python3 -c "import tomllib"` acepta, y uno sin contexto no finge tener ninguno.

`core_env_tests` es el arnés que más se parece a la verdad: no reimplementa nada de la configuración, compila nueve módulos reales (con `logging.rs` entre ellos, ahora completo con el archivo y su rotación) y solo pide al crate root los nombres que importan. Para llegar ahí hizo falta un `thiserror` de verdad —un proc-macro escrito a mano, sin `syn`, que entiende `#[error("...")]` con `{campo}` y `{0}`, `#[error(transparent)]`, `#[source]` y `#[from]`—, porque los módulos derivan `Error` sobre sus propios tipos y sin cargo no hay forma de descargar el crate. El shim rechaza con un `compile_error!` legible lo que no modela (`struct`, genéricos, `#[backtrace]`) en vez de generar código roto, y `shim_thiserror_tests` ejerce cada forma soportada contra el mensaje, la cadena de `source` y el `From` generado.

Los shims no adivinan. `shim_toml.rs` modela tablas anidadas, inline tables y arrays —lo que usan los tests, las plantillas y el cargador real—, distingue cadenas normales de literales (`'...'`, donde `linda-core` prueba que el aplanado conserva las barras) y **rechaza** fechas, multiline y array-of-tables en vez de aceptarlas por error; `shim_libc.rs` no es un doble sino la FFI real de `setpgid`/`kill`, así que la gestión de grupos de proceso del watcher se ejecuta contra la libc de verdad (su test lanza un `sleep`, lo aísla en su grupo y lo mata, que es el camino de `dev.rs`); y `shim_ctrlc.rs` documenta lo que no hace: guarda el handler y falla si se instala dos veces, pero ninguna señal se entrega nunca, porque los tests del CLI no llaman a `run_command`. `shim_parking_lot.rs` sí copia la semántica que importa —un candado envenenado sigue entregando su guarda, porque `parking_lot` no tiene envenenamiento— y tiene un test que provoca el pánico y comprueba que el siguiente escritor puede seguir usando el valor.

## Tests disponibles

Los crates llevan pruebas unitarias y de integración junto a sus módulos. El workspace incluye pruebas de `ApplicationContext`, perfiles, grafo de dependencias, expansión de macros, rutas, validación, seguridad, SQLx/SQLite, drivers SQLx PostgreSQL/MySQL, Actuator, CLI y `cargo-linda` watcher. Petclinic Rust incorpora tests de controllers/macros, validación de solicitudes y transacciones; Petclinic Angular prueba el cliente HTTP REST, manejo RFC 9457, health check, filtrado del listado, validación/alta del formulario y shell.

Con la feature `test` de la fachada:

- `TestClient` ejecuta solicitudes contra un `Router` en proceso mediante Tower; no abre puerto TCP.
- `request_json` acepta verbo HTTP, URI y payload; `post_json` es atajo para POST.
- `response_text`, `response_json`, `assert_status` y `build_request` simplifican assertions.
- `TestContext` envuelve un `ApplicationContext` independiente y permite usar un `Environment` por test.
- `MockRepository<T, Id>` permite `seed`, fallos de un solo uso con `expect_failure` y conteo por `RepositoryOperation`.
- `#[linda_web_test]` y `#[linda_data_test]` convierten una función async en test Tokio.

El mock sirve para el contrato Repository; no genera mocks arbitrarios de traits.

## Comandos recomendados

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo check -p linda --all-features
cargo check -p linda --no-default-features --features test
cargo check -p linda-starter-data --features sqlx
cargo check -p linda-starter-data --features postgres,mysql
cargo check -p linda-starter-actuator --features sqlx
cargo check -p linda-starter-actuator --features postgres,mysql
cargo check -p linda-starter-validation
cargo test --workspace
cargo test -p linda-starter-data --features sqlx
cargo test -p linda-starter-actuator --features sqlx
cargo test -p linda-starter-validation
cargo clippy --workspace --all-targets -- -D warnings
```

El frontend Angular se verifica independientemente desde su proyecto:

```sh
cd examples/petclinic-angular
npm ci
npm run format:check
npm test -- --watch=false
npm run build
```

La versión mínima declarada en el workspace es Rust 1.88 (`edition = 2021`). Para inspeccionar el código generado por los proc-macros:

```sh
cargo install cargo-expand
cargo expand --manifest-path examples/petclinic-rust/Cargo.toml --bin petclinic-rust
```

## Integradores y CI

`crates/linda-cli/tests/render_main_templates.py` renderiza las plantillas de `project.rs` en sus cinco variantes (PostgreSQL, MySQL, SQLite, solo actuator y sin actuator), las parsea con tree-sitter cuando está disponible y comprueba que cada `main.contains(...)` de los tests de la CLI se cumple sobre el texto generado. Sirve como sustituto barato de compilar cada proyecto generado:

```sh
pip install --target /tmp/tsenv tree_sitter tree_sitter_rust
PYTHONPATH=/tmp/tsenv python3 crates/linda-cli/tests/render_main_templates.py
```

- `tests/install-smoke.sh` y `tests/install-smoke.ps1` prueban el flujo de los instaladores con toolchains/Cargo simulados: versión mínima, compilador C, llamadas previstas y propagación de errores. No compilan código Rust.
- El workflow `.github/workflows/ci.yml` instala Rust estable, comprueba formato, workspaces/features, proyectos generados, tests, Clippy y `cargo expand`, compila Petclinic y valida macOS/Windows y MSRV 1.88. Un job independiente de Node ejecuta format-check, tests y build de Petclinic Angular.
- La sección `spring` de `/actuator/info`, `UptimeHealthCheck` y `format_uptime` están cubiertos en `linda-starter-actuator`, y el frontend formatea el uptime con tests propios.
- Los endpoints de introspección se cubren en `linda-starter-actuator` con contextos reales: `/actuator/beans` frente a beans nombrados con dependencias, `/actuator/configprops` con prefijos enlazados y enmascarado de credenciales, y ambos sin contexto adjunto.
- El bus de eventos se cubre en `linda-core`: orden de suscripción, coincidencia exacta de tipos, contadores sin listeners, baja al soltar el `EventSubscription`, reentrada (suscripción y publish dentro de un listener) y clones compartidos. Los eventos de ciclo de vida se prueban con un contexto real: perfiles activos en `ApplicationStarted`, publicación única y limpieza del bus en `ApplicationClosed`.
- El logging se cubre en `linda-core` con un sink capturador: parseo de niveles, orden de severidad, herencia jerárquica (`::` y `.`), `ROOT`, resolución del ancestro más específico, `configured_level`/`targets`/`reset`, filtrado antes de llegar al sink, `logging.level.*` (incluida la forma corta `logging.level`) y errores `InvalidLevel`/`MissingTarget`. Los tests de actuator fijan el JSON de `/actuator/loggers`, el POST que cambia niveles, el `null` que los limpia, `ROOT` como nivel por defecto y el `400` de un nivel inválido, y Petclinic comprueba que `application-dev.toml` baja el nivel por defecto a `DEBUG`.
- Las capas de configuración se cubren en `linda-core/src/property_sources.rs`, un módulo sin dependencias: `PropertyLayers` guarda la historia de cada clave y `winners()` resuelve el valor efectivo, `property_sources()` agrupa por fuente con la de mayor precedencia primero, `Value::origin` viaja en el JSON, el enmascarado tapa `password`, `secret`, `token`, `credential`, `api-key` y `private-key`, y el escapado de cadenas cubre comillas, barras, controles y texto no ASCII. `environment.rs` prueba encima que cada cargador registra su origen (`application.toml`, `application-dev.toml`, `linda.programmatic`, `linda.environment`) y que `value_history` conserva la cadena de anulación.
- Los perfiles se cubren en `linda-core` (`has_profile` con negación, `default`, mayúsculas y expresiones en blanco; `matches_any_profile`/`matches_all_profiles` y la lista vacía) y en el contexto (registro por tipo y por nombre, `None` sin error, comprobación de perfiles previa a la fase). `linda-autoconfigure` prueba `ProfileCondition::any/all/not` con `configure_if`, Petclinic comprueba que `DemoDataset` se registra en `dev` y se omite en `prod`, y las plantillas de la CLI declaran y registran el bean condicional solo cuando hay contexto.
- Las condiciones se cubren en `linda-autoconfigure`: cada condición describe su requisito y su observación (perfiles activos, valor o ausencia de la propiedad, componente registrado o no), `configure_if` anota positivo y negativo en el contexto, `configure_if_named` etiqueta la entrada y también registra la evaluación cuando el closure falla, y `apply` exige que todas las condiciones coincidan (una sola que falle omite la configuración y deja la traza). Los helpers de perfil (`register_*_if_profile`) anotan el intento con el nombre del bean o el tipo, y el endpoint de actuator fija el JSON agrupado, el caso sin contexto y el orden del mapa. Petclinic comprueba la auto-configuración real (`petclinic.audit-trail`) en `dev` y en `prod`, incluido el contador de eventos del bean, y que el `DemoDataset` gated por perfil aparece como positivo en `dev` y como negativo (con los perfiles activos) en `prod`.
- El planificador se cubre en `linda-core` con Tokio real: repetición de `fixed_rate`, espera tras cada ejecución en `fixed_delay`, retraso inicial, conteo de fallos y limpieza del último error con el siguiente éxito, registro de trabajos con el planificador en marcha, cancelación, clones compartidos, duplicados, nombres vacíos y `NoRuntime` sin runtime. La integración con el contexto comprueba que `start()` lanza los trabajos, que `close()` los detiene y que sin runtime el contexto permanece en `Configuring`. `/actuator/jobs` se prueba con y sin contexto, y Petclinic verifica su trabajo generado por macro y su trabajo con closure.
- `/actuator/env` y `/actuator/events` se prueban con contexto adjunto y sin él, incluido el enmascarado de credenciales y la atribución por origen (los archivos `application.toml` y `application-dev.toml` de un directorio temporal aparecen ordenados por precedencia con el valor que aporta cada uno), y los contadores por tipo. Petclinic prueba además que crear/editar/borrar mascotas publica `PetSaved`/`PetDeleted` y que los registradores generados por `#[event_listener]` quedan suscritos, y el frontend suma las publicaciones con tests propios.
- La recarga en caliente se cubre en `linda-core/src/refresh.rs`, otro módulo sin dependencias: `RefreshReport::between` clasifica altas, cambios y bajas sobre los valores ganadores en orden alfabético, `origin` sigue al valor nuevo (y a la fuente que lo aportaba cuando desaparece), los perfiles se reportan aparte, las credenciales salen enmascaradas en líneas y JSON, el escapado cubre comillas y controles, y `ConfigurationSources::load`/`reload` leen los archivos y las variables `LINDA_*` fijadas con `with_variables` (sin tocar el entorno del proceso). Los tests de actuator cubren `POST /actuator/refresh` de punta a punta sobre un directorio temporal: el informe con `previous`/`current`, el entorno que ven las llamadas siguientes, el contador `linda_config_refresh_total`, el re-enlace de un `#[configuration_properties]` (`rebound` con el tipo), el `501` sin fuentes adjuntas y el `500` de un TOML roto que deja el valor anterior en uso. El frontend prueba que el botón envía el POST, que la recarga dispara un ciclo de polling inmediato y que el footer resume el resultado, incluidos los `re-bindeados` y el error de un backend sin el endpoint.
- `.env` se cubre en `linda-core/src/dotenv.rs` (comentarios, `export`, comillas simples literales, escapes de las dobles, comentario solo tras espacio, última definición gana y los cuatro errores con su línea) y en `environment.rs`, que comprueba la precedencia entera: `.env` gana a los archivos, elige el perfil que se carga, pierde frente a una variable exportada y deja su origen como `.env`. La recarga también lo mira: `ConfigurationSources::signature` marca `.env` como una fuente más —con su perfil, si es de ahí de donde sale— y un `.env` roto no detiene al watcher, que sigue marcándolo hasta que se arregla; el error con la línea aparece en el `load`. `cargo linda run` solo reenvía los nombres que el proceso no exporta y reinicia la aplicación cuando `.env` cambia, que es lo que prueban los tests de `dev.rs`.
- El archivo de log se cubre en `linda-core/src/logging.rs` (20 tests): `parse_size` con sufijos binarios y valores imposibles, el `FileSink` escribiendo la misma línea que la consola y contando lo que ya tenía el archivo, la rotación con copias `.1`, `.2`… y el descarte de la más antigua, `max-files = 0` reiniciando el archivo, `append = false` vaciándolo, la creación del directorio que falta y el error que nombra la ruta, `TeeSink` con varios destinos, y `LogRegistry::install_file_sink` conservando el sink de consola y recordando la ruta. En `linda-autoconfigure`, `logging.file.*` se lee con sus claves exactas, un valor imposible falla con la clave en el mensaje, y aplicar la configuración escribe el archivo que luego lee el registro global —una sola vez por registro, aunque la configuración se aplique desde dos contextos—. `LoggingAutoConfiguration` corre sobre el módulo real en `autoconfigure_tests`, no sobre un espejo.
- El endpoint `/actuator/logfile` se cubre en el starter de actuator: `404` sin archivo —con el mensaje que dice cómo activarlo—, la cola en texto y en JSON, `?lines=` devolviendo exactamente las últimas líneas con `truncated: true`, un archivo ilegible dando `500` con el motivo, y `tail_lines` cortando un archivo grande en un salto de línea (`0` líneas es un cuerpo vacío, no el archivo entero). En el dashboard, el sondeo incluye la lectura de la cola, `loadLogFile(n)` pide las líneas que el panel necesita, un `404` marca «no configurado» sin borrar lo último leído, y el panel lista una línea por registro con su resumen.
- El registro de intercambios se cubre en `linda-core/src/exchange.rs` (15 tests) sin más dependencia que `parking_lot`: `new(0)` no guarda nada, al llenarse descarta el más viejo e incrementa `dropped` sin almacenar jamás un intercambio a medias, `latest(n)` devuelve los más recientes primero (más de los que hay no falla), `clear()` vacía sin tocar el contador de descartes, `error_counts()` reparte aciertos y errores contando como error todo lo que queda fuera de `2xx`/`3xx`, un clon comparte el mismo estado, y `Default` son 100. Las cabeceras con aspecto de credencial (`authorization`, `proxy-authorization`, `cookie`, `set-cookie`, `x-api-key`, `api-key`, `secret`…) se enmascaran al construir el intercambio, no al publicarlo, así que el secreto no llega nunca al búfer; la duración se formatea en ISO-8601 (`PT0.0015S`), y `format_timestamp` se fija contra el reloj de verdad: epoch, un 29 de febrero bisiesto, un 1 de enero de siglo no bisiesto y 403 instantes aleatorios comparados con el `datetime` de Python (cero discrepancias). El endpoint `/actuator/httpexchanges` se cubre en el starter de actuator: `404` sin grabador con el mensaje que dice cómo activarlo, `record_exchanges` devolviendo el router intacto sin recorder, el documento completo con capacidad, descartes, errores y aciertos, los intercambios más recientes primero con su `timeTaken` y sus cabeceras enmascaradas, y `?limit=` acotando la respuesta. En el dashboard, `loadExchanges(n)` pide el límite que el panel necesita, un `404` marca «no disponible» sin borrar lo último leído, la tabla pinta una fila por intercambio con los errores en rojo y el resumen cuenta descartes y errores; y el stub de preview apunta sus propias peticiones con el mismo contrato para que el panel se vea sin toolchain de Rust.
- El volcado de la configuración se cubre en `linda-core` (`dotenv::quote` escapando `\n`, `\r`, `\t`, `\"`, `\\` y `$` con viaje de ida y vuelta sobre 17 valores; `variable_name_for` aceptando el guion de `cache.default-ttl` y rechazando `logging.max_size`, mayúsculas, no-ASCII y `profile`; `to_dotenv` omitiendo, enmascarando y contando) y en la CLI, donde un proyecto temporal con `.env`, perfil y credencial se exporta y se vuelve a leer con el mismo cargador: las siete asignaciones menos la clave sin nombre vuelven idénticas, el `.env` se parsea con `dotenv::parse` y alimenta `from_directory_with_variables`, el TOML se relee con `EnvironmentBuilder` —incluidas las claves `logging.level` y `logging.level.root`, citadas enteras porque como claves punteadas serían valor y tabla a la vez—, y `--output` se niega a pisar sin `--force`. El TOML exportado lo valida además `tomllib` de la mano de los ejemplos.
- La CLI entera se ejecuta sin cargo con `tools/offline-check/run.sh`, que compila los módulos reales (`error`, `project`, `config`, `migration`, `dev`) junto a `tests.rs` y al `qr.rs` de `linda-core`, y ejecuta los dobles por separado para que sus fallos no se confundan con los del código bajo prueba.
- `cargo linda config` se cubre en `crates/linda-cli/src/config.rs`, que se apoya en el mismo `Environment` que la aplicación: el parseo de `show`/`get` con `--json`, `--directory` y `--profile` (repetible), los argumentos incompletos o desconocidos, el perfil `dev` por defecto cuando ni el flag ni `LINDA_PROFILE` eligen, el orden de fuentes de mayor a menor prioridad con los valores anulados visibles, el enmascarado de credenciales, el payload JSON idéntico al de `/actuator/env` y la cadena de anulación que imprime `get`.
- El enlace tipado de configuración se cubre en `linda-core` (prefijos anidados, errores con clave completa, `parse_boolean` compartido), en los tests de Petclinic (struct anidado, defaults, listas separadas por comas, registro como bean y `cors.origins`) y en los tests de la CLI, que comprueban que cada plantilla generada enlaza `application.name`.
- SQLx SQLite se verifica con sus pruebas de adapter (incluidos lotes de lectura, existencia, upsert y borrado que cruzan el límite de 400 IDs); PostgreSQL y MySQL se compilan y se ejercitan contra servicios efímeros del workflow (pool, ping, transacciones, migraciones idempotentes, health checks, CRUD/upsert/paginación, consultas, upserts multi-fila y borrados por lote que cruzan el límite de 500 IDs, y units of work con transacción del llamador que verifican commit y rollback, en los repositories JSON).
- `tests/external_transactions.rs` de `linda-starter-data` comprueba `#[transactional]` con `&PostgresDatabase` y `&MySqlDatabase` (commit y rollback reales) cuando `LINDA_TEST_POSTGRES_URL` / `LINDA_TEST_MYSQL_URL` están definidas; sin esas variables los tests no hacen nada. Los proyectos generados con `data-postgres`/`data-mysql` usan la macro, así que el paso de CI que los compila también cubre la expansión fuera de SQLite.

Si GitHub Actions marca jobs fallidos con `steps: []`, revisa si el job se inició realmente y el mensaje de anotación. Un límite de gasto/pago puede impedir que GitHub ejecute cualquier step; eso no demuestra ni el éxito ni el fallo de compilación del commit. Recupera primero CI o ejecuta localmente los comandos completos.

## Guía de contribución

1. Reproduce el comportamiento existente en una prueba antes de modificarlo (TDD).
2. Mantén la funcionalidad por crates/starter y limita dependencias opcionales con features.
3. No dejes `TODO`, `todo!()` ni `unimplemented!()` como sustitutos de implementación.
4. Ejecuta rustfmt, check, tests y Clippy con `-D warnings`; para macros revisa `cargo expand`.
5. Añade al menos tests unitarios y de integración adecuados; prueba los límites/errores además del camino feliz.
6. Actualiza la documentación de usuario cuando cambien comportamiento, flags, precedencia o requisitos.

## Instaladores

`install.sh` y `install.ps1` validan Rust estable 1.88+, Cargo y un compilador C. Después ejecutan formato, check, pruebas y Clippy, instalan `cargo-linda` desde `crates/linda-cli` y compilan Petclinic release. `cargo-expand` solo se inspecciona si está instalado. Los tests smoke simulan Cargo: su éxito comprueba el flujo del script, no sustituye la puerta Rust.
