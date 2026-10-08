# Logging

Linda incluye un sistema de logging pequeño y **cambiable en runtime** en
`linda-core`. Es el equivalente funcional de la parte útil de Logback + Spring
Boot logging: niveles por logger, herencia jerárquica, configuración por
propiedades y un endpoint de actuator para cambiarlos sin reiniciar.

## Piezas

| Pieza | Rol |
| --- | --- |
| `LogLevel` | Severidad: `TRACE < DEBUG < INFO < WARN < ERROR < OFF`. |
| `LogRegistry` | Nivel por defecto, niveles por target y el `LogSink` que recibe los registros. |
| `LogSink` | Destino de los registros. Por defecto `StdoutSink` (`LEVEL target mensaje`). |
| `LogRecord` | `{ level, target, message }`, construido solo si el nivel pasa el filtro. |
| Macros `log_*!` | `log_trace!`, `log_debug!`, `log_info!`, `log_warn!`, `log_error!`. |

## Escribir logs

```rust
use linda::log_info;

log_info!(target: "petclinic_rust::pets", "{} pets loaded", 12);
log_info!("sin target: usa module_path!()");
```

El macro **comprueba el nivel antes de formatear**: un registro descartado cuesta
una consulta al registry y ninguna asignación. El `target` debe ser un `&str`
(literal o `module_path!()`); por defecto es el módulo donde está la llamada.

Las funciones son síncronas y escriben en el hilo que llama. Para trabajo
asíncrono, emite el mensaje y deja que el sink lo reenvíe a `tracing`, a un
colector o a una cola.

## Niveles y jerarquía

Un registro se acepta cuando su severidad es **mayor o igual** que el nivel
configurado: con `INFO`, pasan `INFO`, `WARN` y `ERROR`, y se descartan `DEBUG` y
`TRACE`. `OFF` desactiva todo, incluidos los errores.

Los targets son jerárquicos, como los nombres de logger de Spring. Se dividen por
`.`, `:` y `::`, así que funcionan tanto rutas de módulo de Rust como nombres con
puntos:

| Configurado | `level_for` de | Resultado |
| --- | --- | --- |
| `petclinic_rust` = `DEBUG` | `petclinic_rust` | `DEBUG` |
| `petclinic_rust` = `DEBUG` | `petclinic_rust::pets` | `DEBUG` (hereda del ancestro) |
| `petclinic_rust::pets` = `TRACE` | `petclinic_rust::pets.vet` | `TRACE` (el ancestro más específico gana) |
| — | cualquier target | el nivel por defecto (`INFO`) |

`ROOT` (o una cadena vacía, o `root`) es el nivel por defecto. Un ancestro solo
cuenta si coincide en un límite de segmento: `petclinicx` **no** hereda de
`petclinic`.

## Configuración por propiedades

`LogRegistry::apply_environment(&environment)` lee las claves `logging.level.*`;
se llama en el arranque, normalmente junto al entorno:

```toml
# application.toml
[logging]
level = "info"                    # nivel por defecto, forma corta

[logging.level]
root = "warn"                     # logging.level.root
petclinic_rust = "debug"          # logging.level.petclinic_rust
"petclinic_rust::pets" = "trace"  # logging.level.petclinic_rust::pets
```

```rust
linda::core::LogRegistry::global().apply_environment(&environment)?;
```

Se aceptan `logging.level` (nivel por defecto), `logging.level.root` y
`logging.level.<target>`. El nivel se parsea sin distinguir mayúsculas
(`debug`, `DEBUG`, `Warning`). Un valor desconocido **falla el arranque** con
`LoggingError::InvalidLevel { key, value }`, coherente con el resto del binding de
configuración; una clave sin target (`logging.level.`) falla con
`LoggingError::MissingTarget`.

## La autoconfiguración

`LoggingAutoConfiguration` (en `linda-autoconfigure`) aplica `logging.level.*` al registro global y lo registra como bean, siempre que no haya ya un `LogRegistry` en el contexto: un registro propio —con un sink, por ejemplo— sigue ganando. La decisión se explica en `/actuator/conditions` bajo `linda.logging`, y un nivel desconocido falla el arranque con la clave en el mensaje. Si el arranque escribe líneas antes de llegar ahí, llama a `LogRegistry::global().apply_environment(&environment)` primero: es idempotente.

## Sinks

```rust
use linda::core::{LogRecord, LogLevel, LogRegistry, LogSink};

struct JsonSink;

impl LogSink for JsonSink {
    fn emit(&self, record: &LogRecord) {
        // Envía `record.level`, `record.target` y `record.message` a tu pipeline.
        let _ = record;
    }
}

let registry = LogRegistry::new()
    .with_default_level(LogLevel::Warn)
    .with_sink(JsonSink);
```

`LogRegistry::install_global(Arc::new(registry))` instala un registry propio antes
del primer uso. Devuelve `false` si ya había uno, así que es seguro llamarlo en el
arranque. `LogRegistry::global()` (clones baratos y compartidos) es el que usan los
macros.

## Cambiar niveles en caliente

El starter `actuator` expone `/actuator/loggers`:

| Método y ruta | Uso |
| --- | --- |
| `GET /actuator/loggers` | `{"levels":[...],"loggers":{"ROOT":{...},...}}` con `configuredLevel` (o `null` si hereda; `ROOT` siempre lo tiene) y `effectiveLevel`. |
| `GET /actuator/loggers/{name}` | Un logger concreto; un nombre desconocido también responde, con su nivel efectivo. |
| `POST /actuator/loggers/{name}` | `{"configuredLevel":"DEBUG"}` cambia el nivel; `{"configuredLevel":null}` lo limpia. Responde `204`. |

```sh
curl -X POST localhost:8080/actuator/loggers/petclinic_rust::pets \
  -H 'content-type: application/json' \
  -d '{"configuredLevel":"TRACE"}'
```

Un nivel desconocido devuelve `400` con
`{"error":"unknown log level","level":"...","levels":[...]}` y **no** modifica el
registry. `POST` sobre `ROOT` cambia el nivel por defecto y limpiarlo lo devuelve a
`INFO`.

Si la aplicación no usa el registry global, `Actuator::with_log_registry(registry)`
permite exponer otro. Sin argumentos, el endpoint lee y escribe el global, que es
el que usan los macros.

## Límites

- El sink por defecto escribe en stdout sin marcas de tiempo; para producción,
  instala un sink propio (o reenvía a `tracing`, que ya usa el starter de actuator
  para sus propios eventos).
- No hay formato configurable, appenders múltiples, rotación de archivos ni
  filtros por contexto: es un registro plano y síncrono.
- `TRACE`/`DEBUG` del framework y de la aplicación comparten registry, así que dos
  librerías con el mismo prefijo de target comparten nivel: elige prefijos
  propios.
- `/actuator/loggers` permite bajar a `TRACE` en caliente y eso puede exponer
  datos internos: protégelo igual que el resto del actuator.
