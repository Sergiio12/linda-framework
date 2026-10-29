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

## Archivo de log

Un archivo se añade con `logging.file.*`; el sink de consola **sigue escribiendo**,
así que la terminal y el archivo cuentan lo mismo:

```toml
# application.toml
[logging.file]
name = "logs/app.log"   # el archivo; `path = "logs"` basta y el nombre es linda.log
max-size = "10MB"       # rota al pasar de aquí (`512kb`, `2MB`, bytes sueltos)
max-files = 3           # cuántos .1, .2, .3 se conservan; 0 reinicia el archivo
append = true           # continúa un archivo existente (por defecto)
```

| Clave | Significado |
| --- | --- |
| `logging.file.name` | Archivo que recibe cada línea aceptada. |
| `logging.file.path` | Directorio; el archivo dentro es `linda.log`. |
| `logging.file.max-size` | Tamaño que dispara la rotación. Sin él, el archivo crece sin límite. |
| `logging.file.max-files` | Copias `.1`, `.2`… que se conservan; `0` sobrescribe el archivo en lugar de guardar copias. |
| `logging.file.append` | `false` empieza el archivo vacío en cada arranque. |

La línea del archivo es exactamente la de `StdoutSink` —`LEVEL target message`— y
cada registro se vuelca antes de que `emit` vuelva, de modo que `tail -f` muestra lo
mismo que la consola y un `grep` sobre el archivo encuentra los mismos textos. La
rotación es por tamaño: el archivo pasa a `.1`, el `.1` anterior a `.2`, y el más
antiguo se descarta; un registro más grande que `max-size` se escribe entero igual
(perderlo sería peor que un archivo pasado de tamaño) y rota con el siguiente.

Sin las claves `logging.file.*` no se abre ningún archivo. Un tamaño o un número de
copias ilegible **falla el arranque** con `LoggingError::InvalidFileOption { key, value }`.

Con el registro en la mano, añadir el archivo es una llamada:

```rust
use linda::core::{FileSinkOptions, LogRegistry};

let registry = LogRegistry::global();
registry.install_file_sink("logs/app.log", FileSinkOptions::rotating(10 * 1024 * 1024, 3))?;
assert_eq!(registry.log_file().as_deref(), Some(std::path::Path::new("logs/app.log")));
```

`GET /actuator/logfile` sirve ese archivo desde el propio proceso (con el starter de
actuator): texto plano por defecto, `?format=json` para `{"path","size","lines",
"returned","truncated","content"}`, y `?lines=<n>` para pedir solo las últimas `n`
líneas. `FileSinkOptions::default()` no rota; `FileSink::open` crea el directorio que falte.
`TeeSink` es la pieza que hace posible el «consola y archivo»: reenvía cada registro
a todos sus sumideros en orden, y es lo que `install_file_sink` deja instalado.

## La autoconfiguración

`LoggingAutoConfiguration` (en `linda-autoconfigure`) aplica `logging.level.*` y `logging.file.*` al registro global y lo registra como bean, siempre que no haya ya un `LogRegistry` en el contexto: un registro propio —con un sink, por ejemplo— sigue ganando. El archivo se engancha una sola vez por registro, así que volver a aplicar la configuración no duplica líneas. La decisión se explica en `/actuator/conditions` bajo `linda.logging`, y un nivel desconocido falla el arranque con la clave en el mensaje. Si el arranque escribe líneas antes de llegar ahí, llama a `LogRegistry::global().apply_environment(&environment)` primero: es idempotente.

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

## Logging Estructurado JSONL y Visor de Eventos de Windows 10 (`linda_core::structured_log`)

Siguiendo el principio Abierto/Cerrado sobre `LogSink`, `linda_core::structured_log` añade dos adaptadores listos para producción sin dependencias externas:

- **`JsonLineSink`**: emite una línea RFC-8259 JSON por registro (`timestampMillis`, `level`, `service`, `environment`, `target`, `message`) aplicando automáticamente `scrub_embedded_secrets` para redactar credenciales embebidas en URIs (`postgres://`, `mysql://`, `mariadb://`, `mssql://`, `oracle://`, `redis://`) y cadenas ADO.NET (`Password=...;`, `Pwd=...;`).
- **`WindowsEventLogEntry`**: traduce cualquier `LogRecord` a una entrada válida para el registro `Application` del **Visor de Eventos de Windows 10** respetando el rango `1..=1000` de `eventcreate.exe` (`100` Information, `200` Warning, `500` Error) y generando tanto argumentos `to_eventcreate_args()` / `emit_native()` (`#[cfg(windows)]`) como scripts PowerShell 5.1 100 % ASCII (`to_powershell_script()`).

## Límites

- El sink por defecto escribe en stdout sin marcas de tiempo —y el archivo copia esa
  misma línea, tampoco con fecha—; si el pipeline necesita instantes o JSON, instala
  un sink propio (o reenvía a `tracing`, que ya usa el starter de actuator para sus
  propios eventos).
- No hay formato configurable, appenders múltiples, rotación de archivos ni
  filtros por contexto: es un registro plano y síncrono.
- `TRACE`/`DEBUG` del framework y de la aplicación comparten registry, así que dos
  librerías con el mismo prefijo de target comparten nivel: elige prefijos
  propios.
- `/actuator/loggers` permite bajar a `TRACE` en caliente y eso puede exponer
  datos internos: protégelo igual que el resto del actuator.
