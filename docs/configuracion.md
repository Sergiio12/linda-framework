# Configuración, perfiles y entorno

## Fuentes y precedencia

`Environment` es un mapa inmutable de `String → String` más una lista de perfiles activos. `Environment::from_directory(path, profiles)` combina fuentes, de menor a mayor prioridad:

1. `application.toml` (si existe).
2. `application-<perfil>.toml` para cada perfil activo, en orden.
3. El archivo `.env` del mismo directorio, si existe (ver [`\.env`](#env)).
4. Variables del proceso con prefijo `LINDA_`.

`LINDA_PROFILE` es especial: admite una lista de perfiles separada por comas. Se combina con los perfiles pasados al método, sin duplicarlos. Los nombres seleccionados se validan antes de construir la ruta de perfil para evitar traversal fuera del directorio.

`Environment::from_environment()` solo lee variables `LINDA_*`; no carga archivos. `EnvironmentBuilder` permite crear valores directamente, añadir perfiles y cargar un archivo TOML requerido u opcional. Los valores creados con `EnvironmentBuilder::property` se atribuyen a la fuente `linda.programmatic`.

### Origen de cada valor

El entorno recuerda de qué fuente salió cada clave, no solo el valor ganador. `PropertyLayers` guarda la historia completa en orden de aplicación (de menor a mayor prioridad) y `Environment` la expone:

```rust
let environment = Environment::from_directory(".", ["dev"])?;

environment.get("server.port");                 // valor ganador
environment.origin("server.port");              // "application-dev.toml"
environment.value_history("server.port");       // [("application.toml", "8000"), ("application-dev.toml", "8080")]
environment.source_order();                     // fuentes aplicadas, de menor a mayor prioridad
let sources = environment.property_sources();   // agrupadas, de mayor a menor prioridad
```

`property_sources()` devuelve un `PropertySources` con una entrada por fuente, cada una con sus propios valores (también los que quedaron anulados), y `PropertySources::get` devuelve el valor que gana. `collect_property_sources(entries, order)` permite construir la misma vista a mano, y `masked_value(key, value)` aplica el enmascarado de credenciales que usan `/actuator/env` y `/actuator/configprops`. Esta vista es la que sirve `/actuator/env`; ver [Operación](operacion.md).

## `.env`

Un `.env` junto a los archivos de configuración da valores locales sin exportarlos: `Environment` lo lee como si fueran variables del proceso, así que **gana a `application*.toml` y pierde frente a una variable exportada de verdad**. El origen de esos valores es `.env`, lo que hace que aparezcan identificados igual en `/actuator/env`, en `cargo linda config show` y en el informe de `cargo linda config diff`. `cargo linda run` pasa además el fichero entero al proceso hijo, de modo que una variable que no lleve el prefijo —`DATABASE_URL` para una librería ajena— también llega.

```text
# .env
LINDA_PROFILE=dev
LINDA_SERVER__ADDRESS=0.0.0.0:9000
LINDA_DATABASE_URL=postgres://app:secret@localhost:5432/app
LOG_LEVEL=debug
```

`LINDA_PROFILE` dentro de `.env` elige los `application-<perfil>.toml` que se leen, igual que la variable exportada; si ambas existen, manda la exportada.

El lector acepta lo que un `.env` suele contener y **rechaza con la línea exacta** lo que no entiende, en vez de adivinar:

- líneas en blanco y comentarios con `#` al principio;
- prefijo `export` opcional;
- valores sin comillas, que terminan en el primer `#` precedido de espacio (un `#` pegado al valor se conserva: `TOKEN=abc#1`);
- valores entre comillas dobles con los escapes `\n`, `\r`, `\t`, `\\`, `\"` y `\$`; cualquier otro escape conserva la barra (`"C:\dir"` sigue siendo `C:\dir`);
- valores entre comillas simples, literales, sin escapes y con el otro tipo de comilla dentro;
- nombres de variable de shell (letras, dígitos y `_`, sin empezar por dígito); un nombre inválido o una línea sin `=` es un error que nombra la línea;
- la última definición de un nombre gana, como en cualquier otra fuente.

La demo Petclinic trae un `.env` versionado a propósito (`LINDA_LOGGING__LEVEL__ROOT=DEBUG`) para enseñar la precedencia en el dashboard: `/actuator/env` lo lista entre las variables y los archivos, y `/actuator/loggers` arranca con `ROOT` en `DEBUG`. El `.env` de un proyecto normal no se versiona; el generador lo deja en `.gitignore` y publica un `.env.example` con los nombres comentados.

No hay valores multilínea: una comilla debe cerrarse en su línea. `linda_core::dotenv::{parse, read, read_if_exists}` expone el lector por si el proyecto quiere usarlo directamente, `dotenv::quote` es su inversa —comillas dobles y `\n`, `\r`, `\t`, `\"`, `\\` y `\$` escapados, con `parse(quote(v)) == v`— y `EnvironmentBuilder::load_dotenv(variables, overridden)` aplica un mapa ya leído atribuyéndolo a `.env`. Esa pareja lector/escritor es la que usa `cargo linda config export --format env` para escribir un `.env` que se vuelve a leer tal cual.

## Recarga en caliente

Un servicio en marcha puede releer su configuración sin reiniciar. La recarga lee exactamente lo mismo que el arranque: si el `.env` cambia, el `POST /actuator/refresh` (o el barrido programado) lo recoge y el informe atribuye el valor a `.env`. La firma de `ConfigurationSources` incluye el fichero —y el perfil que él elige—, así que un `.env` recién creado o recién borrado mueve la firma aunque ningún TOML haya cambiado. `ConfigurationSources` recuerda *de dónde* salió el entorno —el directorio y la lista de perfiles, con las mismas reglas que `Environment::from_directory`— y `reload(&current)` reconstruye el entorno y lo compara con el que está en uso:

```rust
let sources = linda::core::ConfigurationSources::new(".")
    .with_profiles(["dev"]);

let reload = sources.reload(&context.environment())?;
reload.report.changed_keys();   // ["cache.enabled", "server.port"]
reload.report.display_lines();  // "~ server.port: 8000 -> 8080 (application-dev.toml)"
reload.environment;             // el entorno nuevo, listo para instalar
```

`RefreshReport::between(previous, current)` es la comparación pura: recorre los valores **ganadores** de cada lado y clasifica cada cambio como `added`, `updated` o `removed` en orden alfabético. Un valor que sigue anulado por una fuente de más prioridad no se reporta, y una clave que desaparece conserva el `origin` de la fuente que la aportaba, así que el informe siempre explica de dónde venía. Los valores con aspecto de credencial se enmascaran con `****` en `display_lines`, `display_previous`/`display_current` y `to_json`; `PropertyChange` guarda el valor crudo y lo tapa al salir, y `RefreshReport::has_sensitive_changes()` avisa de que hubo cambios de secretos sin revelarlos.

`ConfigurationSources::with_variables(...)` fija las variables `LINDA_*` en lugar de leer el proceso, lo que hace que una recarga sea reproducible en tests; sin él se leen las del proceso, como en el arranque.

`ApplicationContext::refresh_configuration(&sources)` instala el entorno nuevo y devuelve un `ConfigurationRefresh`:

1. Reconstruye el entorno desde `sources`. Si la lectura falla (un TOML roto, por ejemplo), el error se propaga y **el entorno en uso no se toca**: nunca se aplica a medias.
2. Sustituye el entorno del contexto; cualquier componente que lea `context.environment()` ve los valores nuevos desde ese momento.
3. Re-enlaza los structs registrados con `register_configuration_properties::<T>()` desde el entorno nuevo y reemplaza la instancia registrada. Un struct que ya no valida conserva la instancia anterior y aparece en `rebinds` con su error, sin abortar el resto: `refresh.rebound()`, `refresh.failures()` y `refresh.is_clean()` lo resumen. Ojo: quien ya resolvió el bean con `get::<T>()` mantiene el `Arc` antiguo, así que para observar los valores nuevos hay que volver a resolverlo o leer el entorno.
4. Publica `EnvironmentChangeEvent` en el bus con el informe dentro, para que los listeners reapliquen lo que dependa de la configuración (por ejemplo, `LogRegistry::apply_environment` con los `logging.level.*` nuevos).

`ConfigurationRefresh::to_json()` serializa el informe completo con `rebound` y `rebindErrors`, que es el payload que sirve `POST /actuator/refresh`; ver [Operación](operacion.md).

## Recarga automática

## Planificador

`scheduling.*` decide si los trabajos arrancan y reprograma cada uno sin tocar código:

```toml
[scheduling]
enabled = true
drain-timeout = "2s"

[scheduling.jobs.heartbeat]
fixed-rate = "30s"

[scheduling.jobs.morning_round]
cron = "0 30 8 * * MON-FRI"
zone = "+02:00"              # 08:30 en Madrid

[scheduling.jobs.pet_inventory]
paused = true                # arranca aparcado, se reanuda a mano
timeout = "15s"              # ningún intento pasa de 15s
max-attempts = 3             # 2s, 4s… entre intentos
backoff = "2s"
backoff-multiplier = 2
```

Cada entrada `scheduling.jobs.<nombre>.*` es parcial —los campos que no escribe
conservan el valor registrado— y admite `fixed-rate`, `fixed-delay`, `cron`, `zone`,
`initial-delay`, `timeout`, `paused`, `max-attempts`, `backoff`, `backoff-multiplier` y `enabled = false`
para cancelar el trabajo. Un campo desconocido o un
valor mal formado falla el arranque nombrando la clave completa; un nombre que ningún
trabajo de este build lleva se informa como `notRegistered` sin impedir el arranque. El
contexto aplica la tabla en `start()` y otra vez tras cada recarga, así que editar el
fichero mueve la cadencia en caliente. Detalles en
[Tareas programadas](tareas-programadas.md).

`POST /actuator/refresh` recarga cuando alguien lo pide; `configuration.refresh-interval` deja que el propio servicio vigile sus archivos. Se declara con la misma sintaxis de duración que `scheduling.drain-timeout`:

```toml
configuration.refresh-interval = "5s"
```

`ApplicationContext::watch_configuration(&sources)` registra entonces el job `linda.configuration-watch` como `JobTiming::FixedDelay`, así que aparece en `/actuator/jobs` y se detiene con `close()` como cualquier otro:

```rust
let sources = linda::core::ConfigurationSources::new(".").with_profiles(["dev"]);
match context.watch_configuration(&sources)? {
    Some(timing) => println!("revisando la configuración cada {:?}", timing.period()),
    None => println!("configuration.refresh-interval está desactivado"),
}
```

Reglas:

- `0` o `0ms` —y la clave ausente— apagan la vigilancia: `watch_configuration` devuelve `Ok(None)` y no registra nada. Un valor que no es una duración (`"soon"`) devuelve `RefreshError::InvalidConfiguration` con la clave y el motivo en vez de arrancar a ciegas.
- Cada tick compara una **firma** de los archivos que leería una recarga: `application.toml` y `application-<perfil>.toml` de los perfiles efectivos, es decir los declarados por `with_profiles`/`LINDA_PROFILE` (deduplicados). `ConfigurationSources::effective_profiles()` los expone y `ConfigurationSources::signature()` calcula la firma.
- La firma guarda por fichero longitud, mtime y un checksum FNV-1a, así que una edición que deja el mismo tamaño dentro del mismo tick también se detecta. Un `FileStamp` ausente (`None`) marca un archivo que no está; un fichero que no se puede leer devuelve `EnvironmentError::Io` y **no** actualiza la firma, de modo que el tick siguiente lo reintenta.
- `ConfigurationWatcher::poll()` devuelve el resultado crudo (`RefreshOutcome::Unchanged` cuando la firma es idéntica, `RefreshOutcome::Reloaded` con el `Reload` en la mano), y `polls()`/`reloads()` cuentan los ciclos, que es lo que usan los tests para verificar la cadencia sin dormir. Instalar un entorno que resultó idéntico no se considera recarga.
- `ConfigurationWatcher::tick()` separa los tres casos de un job: `WatchedRefresh::Idle` (nada que hacer), `WatchedRefresh::NoEffectiveChange` (la firma cambió pero el entorno no, solo un `log_debug`) y `WatchedRefresh::Reload` (el entorno cambió de verdad). Un cambio solo de comentarios cuenta como recarga con informe vacío, para no contradecir al chequeo de la firma.
- Cuando hay recarga, el job instala el entorno nuevo y re-enlaza los `#[configuration_properties]` exactamente igual que `refresh_configuration` —mismo orden, mismo informe— y lo resume en un `log_info`: `configuration reloaded by watch: {informe}`.

## Aplanamiento de TOML

Las tablas se convierten a claves con puntos. Por ejemplo:

```toml
[server]
address = "0.0.0.0:8080"

[database]
url = "sqlite://service.db?mode=rwc"

[feature]
flags = ["read", "write"]
```

produce `server.address`, `database.url` y `feature.flags = "read,write"`. Las cadenas conservan su contenido; escalares no-cadena usan la conversión TOML a texto; arrays se serializan como valores separados por comas.

## Variables de entorno

El prefijo `LINDA_` se quita, el resto se convierte a minúsculas, `__` se traduce a `.` y `_` simple también se traduce a `.`. Por tanto:

| Variable | Clave Linda |
| --- | --- |
| `LINDA_SERVER__ADDRESS=0.0.0.0:9000` | `server.address` |
| `LINDA_DATABASE_URL=sqlite::memory:` | `database.url` |
| `LINDA_FEATURE__CACHE_ENABLED=true` | `feature.cache.enabled` |

Las variables sobrescriben siempre los archivos y también a `.env`. Para `database.url`, `LINDA_DATABASE_URL` acepta la URL del driver seleccionado: `sqlite://service.db?mode=rwc` (archivo local), `sqlite::memory:` (memoria), `postgres://user:password@db.example:5432/app`, `mysql://user:password@db.example:3306/app`, `mariadb://…`, `mssql://…` o `oracle://…`. Los motores de servidor permiten conectar a instancias locales o remotas; activa el starter correspondiente (`data-postgres`, `data-mysql`, `data-mariadb`, `data-mssql` o `data-oracle`) y configura TLS/opciones con la sintaxis de URL de SQLx. Mantén credenciales fuera de archivos versionados.

La CLI de generación deja `application-dev.toml` con un perfil de desarrollo; el `main.rs` generado activa `dev` por defecto si no se define `LINDA_PROFILE`. La demo Petclinic carga `dev` explícitamente.

## Lectura de propiedades

`Environment` ofrece:

- `get(key)` para un `Option<&str>`.
- `contains(key)`.
- `get_or(key, default)`.
- `get_bool(key)`: reconoce `true/1/yes/on` y `false/0/no/off` sin distinguir mayúsculas; valor ausente o inválido devuelve `None`.
- `get_parse<T: FromStr>(key)`: parsea el tipo o devuelve `None` si falta/no parsea.
- `properties()` y `active_profiles()` como vistas de solo lectura.

No hay un esquema global que valide todas las claves desconocidas, y `Environment` no convierte valores al construirse: cada módulo decide qué propiedades usa. Para ese enlace tipado, Linda ofrece `#[configuration_properties]`.

## Escritura de la configuración efectiva

`Environment::to_dotenv(include_secrets)` —y `cargo linda config export`, que lo usa— recorre las propiedades ganadoras y produce el `.env` que las reproduce: `variable_name_for(propiedad)` es la función inversa de la tabla anterior, así que `server.address` se escribe `LINDA_SERVER__ADDRESS` y `cache.default-ttl` (un guion es legal en un nombre de variable) `LINDA_CACHE__DEFAULT-TTL`.

```rust
let export = environment.to_dotenv(false);
std::fs::write(".env.frozen", &export.content)?;
assert!(export.is_lossless() || !export.skipped.is_empty());
```

No toda clave tiene nombre: `logging.max_size` contiene un `_`, que en la traducción significa punto, de modo que `LINDA_LOGGING__MAX__SIZE` no volvería a ser `logging.max_size`; `profile` (reservado) y las claves con mayúsculas o caracteres no ASCII tampoco. Esas se omiten, aparecen en `DotenvExport::skipped` y como `# skipped: <clave>` en el documento, para que la foto no mienta: `is_lossless()` dice si no se quedó nada fuera, y `exported()` cuenta las líneas escritas. Las credenciales se enmascaran (`****`) salvo que se pidan con `include_secrets`, y las enmascaradas se enumeran en `masked`.

El resultado se lee con el mismo `from_directory` de la aplicación, así que es un formato de intercambio y una foto reproducible: exportar la configuración de un entorno bueno y arrancar con ella es copiar un archivo. Los perfiles no se escriben (ya están aplicados en los valores), y los valores van entre comillas dobles con `\n`, `\t`, `\"`, `\\` y `$` escapados por `dotenv::quote`, de forma que `parse(quote(v)) == v` para cualquier valor.

## Enlace tipado con `#[configuration_properties]`

El atributo genera la implementación de `linda::core::ConfigurationProperties` y un constructor `from_environment`, el equivalente a `@ConfigurationProperties` de Spring Boot:

```rust
use linda::configuration_properties;

#[configuration_properties(prefix = "clinic")]
struct ClinicProperties {
    name: String,
    #[property(default = "5")]
    capacity: u32,
    #[property(name = "max-age-days")]
    max_age_days: Option<u16>,
    open: bool,
    species: Vec<String>,
    #[property(default = "")]
    aliases: Vec<String>,
    contact: Option<ContactProperties>,
}

#[configuration_properties(prefix = "")]
struct ContactProperties {
    email: String,
}
```

Reglas de enlace:

- Cada campo se lee como `<prefijo>.<campo>`. Un campo struct anida un nivel más: `clinic.contact.email`. El prefijo del struct anidado se ignora al usarse como campo; define `prefix = ""` para que también funcione enlazado por separado.
- `String`, `bool`, números enteros y flotantes parsean con `FromStr`. Los `bool` aceptan las mismas variantes que `Environment::get_bool` (`true/1/yes/on` y `false/0/no/off`, sin distinguir mayúsculas).
- `Vec<T>` lee valores separados por comas y descarta segmentos vacíos, coherente con cómo el TOML aplana arrays (`species = ["cat", "dog"]` → `cat,dog`).
- `Option<T>` es opcional: ausente produce `None` (y para structs anidados, ningún hijo con ese prefijo). `Option` no admite `default`.
- `#[property(default = "...")]` da un valor literal por defecto a un campo requerido (y `""` produce una lista vacía en `Vec<T>`). `#[property(name = "otro-segmento")]` renombra un segmento; no se permiten puntos.
- Los tipos envueltos (`Arc<T>`, `Box<T>`, …) y los structs genéricos se rechazan en compilación, igual que `Vec` de structs, `Option<Option<T>>` y `#[property]` sobre un struct anidado.

Los errores llevan la clave completa y distinguen ausencia, valor inválido y expectativa de tabla:

```text
missing configuration property `clinic.name`
configuration property `clinic.open` must be `bool` but was `maybe`
configuration property `clinic.contact` must be a table, not a single value
```

Para publicar el struct como bean, `ApplicationContext::register_configuration_properties::<T>()` enlaza contra el `Environment` del contexto y registra el valor por tipo, sin dejar el contexto a medias si el enlace falla:

```rust
let properties = context.register_configuration_properties::<ClinicProperties>()?;
assert_eq!(properties.name, "petclinic");
```

El ejemplo Petclinic usa este atributo para leer `cors.origins` (property multivalor) y sus tests cubren enlace anidado, valores por defecto, errores y registro como bean.

`ApplicationContext::configuration_properties()` devuelve el prefijo y el tipo de cada struct enlazado; `/actuator/configprops` lo usa para listar la configuración efectiva por prefijo, enmascarando claves con aspecto de credencial. Consulta [Operación](operacion.md).

## Caché

La tabla `[cache]` configura el gestor de cachés: `enabled` (`true` por defecto; `false` hace que las cachés no guarden nada), `default-ttl` (por ejemplo `30s`), `max-entries` y `sweep-interval` (cada cuánto barrer lo caducado; `CacheAutoConfiguration` programa el trabajo `linda.cache-sweep` con él). Una tabla `[cache.names.<nombre>]` ajusta `ttl`, `max-entries` y `sync` solo para una caché, heredando lo demás; `sync` global o por nombre hace que los fallos simultáneos de una clave calculen una vez. Un valor mal formado, o una clave desconocida bajo `cache.names.`, falla el arranque. Ver [Caché](cache.md).

## Ejemplo para servicio

`application.toml`:

```toml
[application]
name = "catalogo"

[server]
address = "0.0.0.0:8080"

[database]
url = "sqlite://catalogo.db?mode=rwc"
```

`application-prod.toml`:

```toml
[server]
address = "0.0.0.0:8080"

[logging]
level = "info"
```

Arranca con `LINDA_PROFILE=prod cargo run`. No guardes secretos de producción en TOML versionado; usa variables de entorno o un secret manager externo.

## Endpoints del actuator

Dónde viven los endpoints y cuáles se sirven se decide con tres propiedades, con los nombres y la semántica de Spring Boot:

| Propiedad | Qué hace |
| --- | --- |
| `management.endpoints.web.base-path` | Prefijo común de todos los endpoints. `/actuator` por defecto; `"/"` (o vacío) los deja en la raíz (`/health`, `/info`, …). Un valor que no puede prefijar una ruta —espacios, `?`, `#`, `..`— falla el arranque con el valor en el mensaje. |
| `management.endpoints.web.exposure.include` | Lista separada por comas de los endpoints que **sí** se sirven. Ausente = todos. `*` = todos. Una lista vacía no sirve ninguno. |
| `management.endpoints.web.exposure.exclude` | Lista de los que no se sirven. **Gana a la inclusión**: un endpoint en las dos listas queda apagado. `*` apaga todo. |

```toml
[management.endpoints.web]
base-path = "/manage"
exposure.include = "health,info,metrics,prometheus"
exposure.exclude = "metrics"
```

Con esa configuración el backend sirve salud e info bajo `/manage` (`/manage/health`, `/manage/info`), `metrics` queda apagado aunque aparezca en la inclusión, y `/manage` —el índice— sigue contando la historia: lista los 18 endpoints con su ruta, sus métodos, una línea de qué sirve cada uno y `enabled: false` en los que no se sirven. Ese índice es la forma de descubrir un backend sin leer su código fuente, y el panel **Endpoints** del dashboard lo muestra tal cual.

`Actuator::with_management_environment(&environment)` lee las tres; `with_management_base_path` y `with_endpoint_exposure` las fijan a mano (por ejemplo en un test). Los proyectos generados por la CLI ya llaman al primero, y su `application.toml` trae el bloque comentado con un ejemplo.

## Métricas por propiedades

Un registro de métricas no adivina cómo llamar a la instancia que lo publica, así que las etiquetas comunes se configuran donde vive el despliegue y no en el código. Las dos claves tienen el nombre y la semántica de Spring Boot (Micrometer):

| Propiedad | Qué hace |
| --- | --- |
| `management.metrics.tags.<clave>` | Etiqueta añadida a **cada** medición del registro. Cualquier clave con ese prefijo entra, así que `management.metrics.tags.instance` y `management.metrics.tags.region` conviven. Una medición que nombre esa clave conserva su valor: gana el explícito. Una clave que no puede ser un label de Prometheus (`[A-Za-z_][A-Za-z0-9_]*`) falla el arranque nombrándola. |
| `management.metrics.web.server.max-uri-tags` | Cuántas plantillas de ruta distintas distinguen las métricas HTTP (`uri`). `100` por defecto; `0` deja la etiqueta fuera; una plantilla que llega pasado el límite vale `none`, porque el número de series lo acota la configuración y no el tráfico. |

```toml
[management.metrics.tags]
application = "petclinic"
instance = "petclinic-rust-1"

[management.metrics.web.server]
max-uri-tags = 25
```

`Actuator::with_metric_environment(&environment)` lee la tabla, y `MetricSettings::from_environment` es la lectura que `MetricsAutoConfiguration` usa para registrar el bean con esas etiquetas. Otras claves de `management.metrics.*` —las de exportación, por ejemplo— se dejan a quien las entienda, así que un documento de Spring Boot que las traiga sigue arrancando. El resto del prefijo se lee por propiedades, no por enlace tipado, igual que `logging.level.*`.

## Logging por propiedades

Las claves `logging.level.<target>` (y `logging.level.root`, o la forma corta `logging.level`) no enlazan con un struct: `LogRegistry::apply_environment` las traduce a niveles del sistema de logging al arrancar.

```toml
[logging]
level = "debug"          # nivel por defecto

[logging.level]
root = "warn"            # gana sobre la forma corta anterior
"clinic::visits" = "trace"
```

El nivel se aplica de inmediato y `/actuator/loggers` puede cambiarlo en caliente. La misma tabla admite el registro en archivo: `logging.file.name` (el archivo), `logging.file.path` (un directorio, con `linda.log` dentro), `logging.file.max-size`, `logging.file.max-files` y `logging.file.append`. El archivo se suma al de consola —`tail -f` y la terminal coinciden— y rota por tamaño. Ver [Logging](logging.md).

## Perfiles y beans condicionales

Los perfiles activos dejan de ser solo un mecanismo de carga de archivos: también deciden qué beans se registran. `Environment::has_profile` acepta tres formas:

| Expresión | Coincide cuando |
| --- | --- |
| `"dev"` | `dev` está activo. La comparación es exacta y distingue mayúsculas. |
| `"!dev"` | `dev` **no** está activo. |
| `"default"` | no hay ningún perfil activo, como en Spring Boot. |

`matches_any_profile(&[..])` aplica semántica OR (equivalente a `@Profile({"a","b"})`), `matches_all_profiles(&[..])` exige todas, y una lista vacía no restringe nada.

La macro `#[profile]` marca el ítem y genera `PROFILES`, `BEAN_NAME` (el nombre del tipo en `snake_case`) y `matches_active_profile(&Environment)`:

```rust
#[linda::profile("dev", "!prod")]
struct DemoDataset { /* ... */ }

// La comprobación ocurre en el contexto: devuelve `None` si ningún perfil coincide.
context.register_named_if_profile(
    DemoDataset::BEAN_NAME,
    DemoDataset::PROFILES,
    DemoDataset::new(),
    Vec::new(),
)?;
```

`ApplicationContext` expone `register_if_profile` (bean por tipo), `register_named_if_profile` y `register_named_arc_if_profile` (nombrados, con dependencias y con `Arc` ya construido). Los tres devuelven `Result<Option<Arc<T>>, ContextError>`: `None` significa «no registrado por perfil». La comprobación de perfiles se hace **antes** de la de fase, así que un bean omitido no es un error aunque el contexto ya esté arrancado. `context.matches_profiles(&[..])` permite consultar la misma decisión desde el código. Cada intento queda anotado en el informe de condiciones, así que `/actuator/conditions` explica también los beans condicionales por perfil ([Autoconfiguración y condiciones](autoconfiguracion.md)).

Combina esto con `#[profile]` sobre un struct que además lleva `#[component]`: el macro conserva el ítem tal cual y añade el bloque inherente, así que `from_context` sigue disponible.

## Condiciones de autoconfiguración

- Runtime: `PropertyCondition::equals`, `PropertyCondition::present`, `MissingComponentCondition<T>`, `ProfileCondition` (`any`, `all`, `not`) y `configure_if` operan sobre `ApplicationContext::environment()` y los beans registrados.
- Compile time: `#[conditional_on_property(...)]` y `#[conditional_on_missing_component(...)]` consultan el entorno del proceso de compilación. No leen `application.toml` en runtime.

Cada evaluación de `configure_if` (y de `configure_if_named` / `apply`) queda registrada en el contexto, así que `/actuator/conditions` explica qué se aplicó y qué se omitió. Ver [Autoconfiguración y condiciones](autoconfiguracion.md).

Para un nombre punteado, la macro también busca la forma normalizada `LINDA_` + mayúsculas y separadores por `_`. `having_value` por defecto es `"true"`; `match_if_missing` por defecto es `false`. `LINDA_COMPONENT_<NOMBRE>` con `1`, `true`, `yes` u `on` indica que el componente está presente; alternativamente, `LINDA_COMPONENTS` admite una lista separada por comas. El código debe elegir runtime o compile-time según cuándo tenga que variar la condición.
