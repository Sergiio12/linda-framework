# Comprobación offline del workspace

`run.sh` compila y ejecuta tests reales de los crates de Linda con un `rustc`
suelto: sin cargo, sin crates.io y sin red. Es la red de seguridad para entornos
sin registro, no la comprobación de verdad —`cargo test --workspace` sigue
siéndolo—, y sale con **22 binarios** y **1879 tests** cuando todo está en orden
(el recuento por binario está en `docs/testing-y-desarrollo.md`). Los dos totales
están en el propio script y se comprueban al terminar: añadir o quitar un test
obliga a actualizarlos a mano (y con ellos la documentación) en vez de dejar las
cifras publicadas en falso. Con un argumento de filtro la comprobación se salta,
porque el recuento es menor a propósito. El job de calidad del workflow lo
ejecuta en cada push, así que no puede pudrirse sin que el CI lo diga.

```sh
RUSTC=/ruta/a/rustc OUT=/tmp/linda-offline-check tools/offline-check/run.sh
```

Si el sandbox ni siquiera tiene `rustc` (y su red alcanza npm pero no
static.rust-lang.org), `bootstrap-rust.sh` monta un sysroot 1.88 completo a
partir de los paquetes `@rustbin` de npm (rustc, cargo, rustfmt, rust-std y
clippy; el bloque de clippy completa también un sysroot montado antes sin él):

```sh
tools/offline-check/bootstrap-rust.sh
export PATH=/tmp/rs/bin:$PATH LD_LIBRARY_PATH=/tmp/rs/lib
```

Si el `rustc` trae bibliotecas compartidas (los paquetes `@rustbin` de npm, por
ejemplo), exporta antes su directorio `lib` en `LD_LIBRARY_PATH`.

### Clippy sin registry

`cargo clippy` del workspace necesita resolver las dependencias del registry
(sqlx, axum, …), que el sandbox offline no alcanza; el equivalente local es
compilar el harness con `clippy-driver` de rustc: compila, linta **y** ejecuta
los 1.879 tests en la misma pasada, así que los shims y los módulos reales se
auditan juntos:

```sh
RUSTC=clippy-driver OUT=/tmp/linda-offline-check-clippy \
PATH=/tmp/rs/bin:$PATH LD_LIBRARY_PATH=/tmp/rs/lib \
tools/offline-check/run.sh
```

## Qué compila

Cada crate de la lista reemplaza solo lo que vendría del registro por un doble
del mismo nombre, y el doble se prueba a sí mismo (`shim_*_tests`), porque un
shim roto no debe hacer pasar el test que lo usa:

- `config_tests`, `scaffold_tests` y `cli_tests`: la CLI completa —su módulo de
  configuración, el generador de proyectos (con `project.rs` y `tests.rs`
  reales, plantillas incluidas) y su suite— contra `linda_core_shim.rs`,
  `tempfile`, `toml`, `ctrlc` y `libc`.
- `cache_tests` y `autoconfigure_tests`: los módulos `cache`, `logging` y
  `metrics` reales y el crate `linda-autoconfigure` entero, sobre dobles del
  crate root. El `json_string_literal` que los documentos de métricas usan vive
  en cada crate root —el real está en `property_sources.rs`— con la misma regla
  de escapado, y los dobles lo declaran donde haga falta.
- `core_env_tests`: la capa de configuración y runtime del core tal y como se
  publica (15 módulos reales, `cron.rs` y `metrics.rs` entre ellos), con
  `thiserror`, `parking_lot` y `tempfile` de doble.
- `parsers_never_panic_tests` y `wire_codecs_never_panic_tests`: los dos corpus
  de fuzzing (parsers de texto de configuración y codecs binarios de red:
  SOME/IP, RESP, WebSocket, QUIC, WKB, ITCH, WAL…) enlazados contra la
  librería `linda-core` **completa**, que el arnés compila primero sobre los
  mismos shims —la primera vez que el arnés valida el crate entero de una
  pieza, y con él que ningún decodificador entre en pánico ante bytes
  arbitrarios ni ningún codificador rompa su propio roundtrip—.
- `macro_contract_tests` y `macro_application_runner`: el contrato de
  macros de los mains generados. Los macros **reales** de `linda-macros`
  compilan contra la cadena proc-macro vendorizada en `vendor/`
  (unicode-ident, proc-macro2, quote, syn y async-trait, ver
  `vendor/README.md`) y expanden exactamente las formas que las plantillas
  de `cargo linda new` escriben; las rutas `::linda::` que generan
  resuelven contra los rlibs reales de core, autoconfigure y data a
  través del doble de fachada `linda_facade_shim.rs`. El runner además
  ejecuta el camino de `#[linda_application]` sobre un `async fn main`
  detrás del `tokio::main` de un solo poll.
- `facade_surface_tests`: el crate fachada **real** (`crates/linda/src/lib.rs`,
  en su configuración `--no-default-features --features data`) compilado sobre
  la cadena de rlibs reales del arnés — sus 292 nombres de datos de nivel
  superior, `linda::core::*`, el módulo de autoconfiguración y los macros
  tienen que resolver — y ejercitado como lo haría código consumidor: ida y
  vuelta de repositorio, las dos ramas de `#[transactional]` (commit y
  rollback, ejecutadas de verdad con un solo poll), la consulta keyset, el
  contexto con sus autoconfiguraciones y un registro de calendario con huso.
- `generated_main_tests`: un main generado **real**, ejecutado. El paso de
  render reconstruye la variante `worker` desde las mismas plantillas de
  `project.rs` que `cargo linda new` escribe —y el par `application.toml`
  que el comando deja al lado— y el test hace `include!` de ese texto exacto,
  lo compila contra la fachada real y lo corre dentro del directorio
  generado: perfiles, logging, el `from_environment` de `application.name` y
  el arranque del contexto. El `tokio` de doble ahora re-exporta
  `#[tokio::main]` igual que el crate real re-exporta tokio-macros (que es a
  lo que resuelve `#[::linda::tokio::main]`), y un worker sin jobs
  programados no toca el runtime, así que el main termina en el mismo
  `Ok(())` que con un runtime de verdad.
- `scheduler_tests` y `context_tests`: **runners**, no binarios `--test`. El
  planificador y el contexto tienen tests `#[tokio::test]` que lanzan tareas
  reales, así que compilarlos como crate de test arrastraría tests que aquí no
  pueden correr; los runners compilan los módulos como biblioteca y ejecutan a
  mano la mitad que no necesita runtime (registro, husos por offset, la tabla
  `scheduling.jobs.*` con su `timeout` y su `paused`, informes —incluido el de un
  trabajo que se aparca—, el arranque sin runtime, el registro de un trabajo ya
  aparcado, la pausa/reanudación/`run_now` que no llegan a lanzar tarea, y el job
  de vigilancia de la configuración). Imprimen la misma línea `test result:` para que los
  totales sigan siendo mecánicos, y aceptan un argumento como filtro, igual que
  `cargo test <filtro>`.

## Qué ha encontrado

- `scaffold_tests` destapó un `format!` con llaves sin escapar en el código
  generado (error de compilación latente en `linda-cli`).
- `cli_tests` encontró que la línea `[database] url` se escribía sin comillas:
  TOML inválido en **todos** los proyectos con `data-*` o `actuator-*`.
- `scheduler_tests` destapó que `JobEntry::description` movía un `JobTiming` no
  `Copy` fuera de `&self`.
- `context_tests` destapó que el vigilante de configuración movía su `timing` al
  registrar el job y lo devolvía después (`use of moved value`), algo que ningún
  otro arnés compila.
