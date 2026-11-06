# Operación: Actuator, health, métricas y tracing

La feature `actuator` activa el starter de operaciones. `actuator-sqlx`, `actuator-postgres` y `actuator-mysql` añaden el pool SQLx del motor elegido y sus health checks `SqliteHealthCheck`, `PostgresHealthCheck` o `MySqlHealthCheck`. Los endpoints se exponen solo cuando la aplicación fusiona `Actuator::router()` con su router.

## Endpoints

| Ruta | Comportamiento |
| --- | --- |
| `/actuator` | El índice de endpoints: `{"basePath":"/actuator","exposed":16,"total":16,"exposure":{"include":null,"exclude":null},"endpoints":[{"id","path","href","methods","enabled","description"}]}`. Lista **todos** los endpoints conocidos —también los que la exposición desactivó, con `"enabled":false`— y siempre responde, incluso con la exposición vacía. |
| `/actuator/health` | Agrega todos los indicadores registrados; HTTP 200 si están `UP`, HTTP 503 si alguno falla. El documento anuncia además en `groups` los nombres de las sondas que publica debajo, para que un cliente no tenga que adivinar sus rutas. |
| `/actuator/health/liveness` | Sonda de vida, independiente de dependencias: no selecciona ningún indicador, así que devuelve `UP` y 200 mientras el proceso responda. |
| `/actuator/health/readiness` | Sonda de disponibilidad: reporta todos los indicadores y devuelve 503 si alguno no está sano. |
| `/actuator/health/{grupo}` | La sonda de un grupo configurado: solo los indicadores que su `include`/`exclude` selecciona, con 200 si están `UP` y 503 si alguno no lo está. Un nombre que nadie configuró no es una ruta y recibe el 404 del enrutador. |
| `/actuator/info` | Árbol JSON con las entradas registradas; `{}` si no hay ninguna. |
| `/actuator/caches` | `{"caches":[{"name","valueType","entries","ttlSeconds","maxEntries","statistics":{...}}]}` con las cachés del `CacheManager` del contexto; `DELETE /actuator/caches/{name}` la vacía (`204`) y suma a `linda_cache_clears_total`. |
| `/actuator/beans` | `{"beans":[{"name","type","scope","dependencies"}]}` con los beans del contexto adjunto, ordenados por nombre. |
| `/actuator/conditions` | `{"contexts":{"application":{"positiveMatches":{...},"negativeMatches":{...},"unconditionalClasses":[]}}}` con el informe de condiciones evaluadas; extensión de Linda basada en la forma de Spring Boot. |
| `/actuator/configprops` | Prefijos de configuración enlazados con sus valores de entorno; los valores con aspecto de credencial se enmascaran. |
| `/actuator/env` | `{"activeProfiles":[...],"propertySources":[{"name","properties":{"clave":{"value","origin"}}}]}` con cada fuente aplicada, de mayor a menor prioridad, y el valor que aporta cada una; los valores con aspecto de credencial se enmascaran. |
| `/actuator/qr` | Dibuja la dirección del backend: el mismo símbolo que imprime `cargo linda run --qr`. SVG por defecto, `?format=png` para la imagen ráster (PNG de 1 bit, sin dependencias) y `?format=json` —o `Accept: application/json` cuando no hay `format`— para `{"url","svg"}`; sin destino configurado responde `404`. |
| `/actuator/refresh` | `POST` que relee los archivos de configuración: `{"refreshed":true,"changedKeys":[...],"changes":[{"key","kind","previous","current","origin"}],"profilesChanged":false,"rebound":[...],"rebindErrors":{...}}`. Sin fuentes adjuntas responde `501`; si la recarga falla, `500` con el entorno anterior intacto. |
| `/actuator/events` | `{"events":[{"type","listeners","publications"}]}` con los tipos vistos por el bus del contexto; extensión de Linda. |
| `/actuator/jobs` | `{"jobs":[{"name","timing","overridden","intervalMillis","cron","zone","timeoutMillis","maxAttempts","backoffMillis","backoffMultiplier","nextRun","nextRunMillis","initialDelayMillis","state","executions","failures","lastDurationMillis","lastError"}]}` con los trabajos del planificador; `timing` es `fixedRate`, `fixedDelay` o `cron`. Un trabajo cron publica su expresión, el huso en el que se lee (`zone`, `null` para UTC) y su próxima ocurrencia; los de periodo dejan esos cuatro en `null`. `overridden` distingue la cadencia registrada de la que un override o un `reschedule` dejó en vigor, y `maxAttempts` con `backoffMillis`/`backoffMultiplier` publican cuántas veces se intenta una ejecución que falla y cuánto se espera entre intentos; `timeoutMillis` publica el límite de cada intento (`maxAttempts: 1` es «sin reintentos»). `state` es `scheduled`, `running`, `paused`, `draining` o `stopped`; `inFlight` dice si un intento de ese trabajo está en curso y `runs` publica sus últimas ejecuciones (instante, duración y error, la más reciente primero). `GET /actuator/jobs/{name}` lee uno con esa misma fila, y `POST /actuator/jobs/{name}/run`, `/pause` y `/resume` lo controlan en caliente respondiendo también con ella. Extensión de Linda. |
| `/actuator/logfile` | La cola del archivo de log: texto plano por defecto, `{"path","size","lines","returned","truncated","content"}` con `?format=json` o `Accept: application/json`; `?lines=<n>` devuelve esas últimas líneas. Sin archivo configurado responde `404`, y un archivo ilegible `500` con el motivo. |
| `/actuator/httpexchanges` | Las peticiones servidas, más recientes primero: `{"capacity","recorded","dropped","errors","successes","returned","exchanges":[{"timestamp","timestampMillis","method","uri","status","error","timeTaken","durationMillis","durationMicros","requestHeaders","responseHeaders"}]}`; `?limit=<n>` acota la respuesta (50 por defecto) y sin grabación activada responde `404` diciendo cómo activarla. |
| `/actuator/startup` | La línea de tiempo del arranque: `{"capacity","recorded","dropped","startedAt","startedAtMillis","totalDurationMicros","totalDurationMillis","returned","steps":[{"index","name","timestamp","timestampMillis","durationMicros","durationMillis","timeTaken","details"}]}`, del paso más antiguo al más reciente; `?limit=<n>` devuelve los últimos y sin grabación activada responde `404` diciendo cómo activarla. |
| `/actuator/mappings` | Todas las rutas que el servidor responde: `{"basePath","total","paths","returned","routesByOrigin":{"application","actuator"},"origin","mappings":[{"path","methods","origin","endpoint"}]}`, una fila por ruta y publicador con los métodos ordenados; `?origin=application|actuator` filtra las filas (y un origen desconocido responde `400`). |
| `/actuator/loggers` | `{"levels":[...],"loggers":{"ROOT":{...}}}` con `configuredLevel` y `effectiveLevel`; el mapa incluye `ROOT` y los targets configurados. |
| `/actuator/loggers/{name}` | `GET` devuelve un logger y `POST` con `{"configuredLevel":"DEBUG"}` lo cambia (`204`); `null` lo limpia y un nivel inválido responde `400`. |
| `/actuator/metrics` | `{"names":[...]}` con las métricas registradas, ordenadas por nombre. |
| `/actuator/metrics/{name}` | Snapshot JSON de una métrica, con `?tag=clave:valor` para acotar la lectura a unas series; 404 con `{"error":"unknown metric","name":"..."}` si ni el nombre ni el filtro existen, y 400 si el filtro no se puede leer. |
| `/actuator/prometheus` | Texto con formato de exposición Prometheus. |

`HealthRegistry` mantiene indicadores con nombre único. `HealthCheck::check()` se ejecuta de forma concurrente; cada indicador tiene timeout de cinco segundos por defecto, configurable con `Actuator::with_health_timeout`. Timeout y panic/fallo de tarea se reportan como `DOWN`. El reporte interno conserva el detalle de error; la respuesta HTTP lo oculta por defecto. `expose_health_details(true)` lo hace visible: actívalo solo detrás de controles de acceso y evita introducir secretos en mensajes de diagnóstico.

Ejemplo de health SQLx:

```rust
let actuator = Actuator::new()
    .with_health_check(SqliteHealthCheck::new(database.clone()))?;
let router = api_router.merge(actuator.router());
```

`SqliteHealthCheck` realiza un `SELECT 1` mediante `SqliteDatabase::ping()` y devuelve un detalle genérico si SQLite no responde. Se puede renombrar con `.with_name("catalog")`.

`UptimeHealthCheck` es el indicador integrado de proceso: `Actuator::with_uptime_health_check()` registra el componente `uptime`, que siempre responde `UP` porque un proceso recién arrancado no está enfermo por ser joven. El mismo dato viaja en `/actuator/info` como `spring.uptime`; `format_uptime(Duration)` produce el texto compacto (`1d 02h 03m 04s`, `2m 05s`, `750ms`) que usan logs y frontends. `UptimeHealthCheck::since(Instant)` permite contar desde un arranque anterior al Actuator.

## Grupos de salud (estilo Spring Boot)

El health agregado responde «¿está sana la aplicación?»; una sonda responde una pregunta más estrecha —«¿puede este proceso tomar tráfico?», «¿responde la base de datos?»— y no debería caer por un indicador que no le importa. Eso son los grupos: cada uno es una ruta propia bajo el health agregado con su selección de indicadores. Los dos estándar existen siempre: `liveness` no selecciona ninguno y `readiness` los selecciona todos. La configuración añade los suyos y ajusta los estándar sin recompilar:

| Clave | Efecto |
| --- | --- |
| `management.endpoint.health.show-details` | `true`/`false`/`always`/`never`: incluye el detalle de error de cada componente en la respuesta. Oculto por defecto, porque un diagnóstico puede nombrar una dirección interna; `when-authorized` requeriría un control de acceso que Linda deja al despliegue, así que se rechaza al arrancar en vez de fingirlo. |
| `management.endpoint.health.show-components` | `false` deja la respuesta en `{"status":"UP"}` y nada más. |
| `management.endpoint.health.group.<nombre>.include` | Patrones separados por comas de los indicadores que la sonda reporta. `*` es «todos»; una sonda con `include` vacío no reporta ninguno, que es exactamente lo que hace `liveness`. |
| `management.endpoint.health.group.<nombre>.exclude` | Patrones que la sonda deja fuera. Gana sobre `include`: un indicador excluido no viaja aunque un patrón de inclusión lo nombre. |
| `management.endpoint.health.group.<nombre>.show-details` | Sobrescribe para ese grupo la visibilidad de los detalles, así que un sondeo interno puede decir por qué falla mientras el agregado sigue callado. |

Un grupo escrito en la configuración **extiende** el grupo por defecto de su nombre en vez de sustituirlo: `[management.endpoint.health.group.readiness] exclude = "uptime"` sigue reportando todos los indicadores menos `uptime`. El nombre es un segmento de ruta, así que `[management.endpoint.health.group.database]` registra `/actuator/health/database` —una ruta estática, no un patrón— y aparece en `/actuator/mappings` como una fila más del endpoint `health` (las filas de `health` se reconstruyen desde los grupos que la aplicación sirve, así que la tabla no describe nunca un sondeo que nadie responde). Un grupo cuya `include`/`exclude` no casa con ningún indicador registrado no es un error: reporta menos componentes, porque el registro con el que corre un despliegue no se conoce cuando se escribe su configuración. Sí fallan el arranque, nombrando la clave, un campo desconocido dentro de un grupo (`management.endpoint.health.group.database.show_detail`), un valor booleano que no se entiende, y un nombre que no puede ser segmento de ruta. Las demás claves del prefijo que Linda no implementa (`roles`, `status.*`, `probes.*`) se ignoran, para que una configuración escrita para Spring Boot siga arrancando.

```rust
let actuator = Actuator::new()
    // Lee `management.endpoint.health.*`: los grupos y los dos conmutadores.
    .with_health_environment(&context.environment())?
    .with_health_check(SqliteHealthCheck::new(database.clone()))?;
let router = api_router.merge(actuator.router());
```

```rust
// O en código: un grupo propio, con sus indicadores y sus detalles.
Actuator::new()
    .with_health_check(SqliteHealthCheck::new(database.clone()))?
    .with_health_group(HealthGroup::new("database").with_include("sqlite").with_show_details(true))?
    .with_health_settings(HealthSettings::default().with_show_components(false));
```

`HealthGroup::with_everything()` es una sonda de todos los indicadores y `selects(component)` resuelve la selección para un nombre, que es lo que aplica `group_report(group, &report)`: filtra los componentes y deja el estado en `UP` solo si ninguno de los que quedan está `DOWN`. El agregado publica los nombres en `groups`, y esa lista es la que el footer del dashboard convierte en un chip por sonda: la interfaz muestra los grupos que el backend dice servir en vez de mantener su propia copia.

## Info

`/actuator/info` publica datos estáticos de la aplicación, como `info.*` en Spring Boot. `Actuator::with_info` acepta claves con puntos y crea objetos anidados:

```rust
let actuator = linda::Actuator::new()
    .with_info("app.name", env!("CARGO_PKG_NAME"))?
    .with_info("app.version", env!("CARGO_PKG_VERSION"))?;
let router = api_router.merge(actuator.router());
```

`/actuator/info` añade siempre una sección `spring` con `uptime` (segundos), `start-time` (epoch en milisegundos, derivado del mismo instante de arranque) y `profiles` (lista separada por comas que se configura con `Actuator::with_active_profiles`). Las entradas de la aplicación tienen prioridad si chocan. `app.name` se sirve como `{"app":{"name":"..."}}`; `InfoRegistry::insert` recorta cada segmento, rechaza claves con segmentos vacíos (`InfoError::InvalidKey`) y no permite reemplazar un objeto por un valor ni recorrer un valor como objeto (`InfoError::ConflictingKey`). Sin entradas, el endpoint devuelve `{}`. Los proyectos generados por la CLI registran `app.name`/`app.version`, y Petclinic hace lo mismo.

## Beans y configuración

`Actuator::with_application_context(context)` adjunta un `ApplicationContext` y habilita dos endpoints de introspección. El contexto se lee al atender la petición, así que los beans y los prefijos registrados son los vigentes; sin contexto adjunto ambos endpoints responden con colecciones vacías en vez de fallar.

```rust
let context = linda::core::ApplicationContext::new(environment);
context.register_named_arc("pet_controller", controller, ["pet_service"])?;
context.register_configuration_properties::<CorsProperties>()?;
context.start()?;

let actuator = linda::Actuator::new()
    .with_application_context(context.clone())
    .with_health_check(linda::SqliteHealthCheck::new(database))?;
```

`/actuator/beans` describe cada bean con `name`, `type`, `scope` (`singleton`) y `dependencies`, en el orden lexicográfico de `ApplicationContext::definitions()`. Los proyectos generados por la CLI y Petclinic lo usan para ver el grafo registrado sin instrumentación extra.

`/actuator/configprops` lista un elemento por struct enlazado con `prefix`, `type` y las propiedades del entorno bajo ese prefijo (`ApplicationContext::configuration_properties()` + `Environment::properties()`). Un enlace con prefijo vacío reporta todo el entorno, que es lo que consume un struct raíz. Los valores cuyas claves contienen `password`, `secret`, `token`, `credential`, `api-key` o `private-key` se sustituyen por `****` antes de serializar. **El enmascarado es una red de seguridad, no control de acceso**: el endpoint expone configuración, así que protégelo o desactívalo si la instancia guarda valores sensibles que no encajan en esos nombres.

## Beans y configuración

`Actuator::with_application_context(context)` adjunta un `ApplicationContext` y habilita dos endpoints de introspección. El contexto se lee al atender la petición, así que los beans y los prefijos registrados son los vigentes; sin contexto adjunto ambos endpoints responden con colecciones vacías en vez de fallar.

```rust
let context = linda::core::ApplicationContext::new(environment);
context.register_named_arc("pet_controller", controller, ["pet_service"])?;
context.register_configuration_properties::<CorsProperties>()?;
context.start()?;

let actuator = linda::Actuator::new()
    .with_application_context(context.clone())
    .with_health_check(linda::SqliteHealthCheck::new(database))?;
```

`/actuator/beans` describe cada bean con `name`, `type`, `scope` (`singleton`) y `dependencies`, en el orden lexicográfico de `ApplicationContext::definitions()`. Los proyectos generados por la CLI y Petclinic lo usan para ver el grafo registrado sin instrumentación extra.

`/actuator/configprops` lista un elemento por struct enlazado con `prefix`, `type` y las propiedades del entorno bajo ese prefijo (`ApplicationContext::configuration_properties()` + `Environment::properties()`). Un enlace con prefijo vacío reporta todo el entorno, que es lo que consume un struct raíz. Los valores cuyas claves contienen `password`, `secret`, `token`, `credential`, `api-key` o `private-key` se sustituyen por `****` antes de serializar. **El enmascarado es una red de seguridad, no control de acceso**: el endpoint expone configuración, así que protégelo o desactívalo si la instancia guarda valores sensibles que no encajan en esos nombres.

## Métricas

`MetricsRegistry` es compartido y thread-safe; permite `increment`/`add` para counters, `set_gauge` para gauges finitos, y `observe` para histogramas. Nombres validan caracteres Prometheus. Gauges/observaciones no finitas se rechazan; suma de histograma no puede desbordar a infinito. Los samples derivados de histogramas (`_bucket`, `_sum`, `_count`) se protegen de colisiones.

Histogramas usan buckets acumulativos estándar `0.005`, `0.01`, `0.025`, `0.05`, `0.1`, `0.25`, `0.5`, `1`, `2.5`, `5`, `10` si no se registra uno personalizado antes. `register_histogram` exige límites finitos estrictamente crecientes; una lista vacía solo emite `+Inf`.

`/actuator/env` atribuye la configuración efectiva a su origen, como la pila de `PropertySource` de Spring Boot. `Environment` registra cada valor con la fuente que lo aportó (`application.toml`, `application-<perfil>.toml`, `linda.environment` para las variables `LINDA_*`, `linda.programmatic` para `EnvironmentBuilder::property`), así que el endpoint lista las fuentes de mayor a menor prioridad —la última aplicada gana— y dentro de cada una sus valores con un `origin` explícito. Un valor anulado no desaparece: sigue visible en la fuente que lo aportó, y `PropertySources::get` devuelve el ganador. Los valores se enmascaran con los mismos marcadores que `/actuator/configprops` (`password`, `secret`, `token`, `credential`, `api-key`, `private-key`) y `activeProfiles` refleja `Environment::active_profiles()`. Sin contexto adjunto responde `{"activeProfiles":[],"propertySources":[]}`. `Actuator::with_configuration_sources(sources)` habilita además `POST /actuator/refresh`, el homólogo del refresco de Spring Cloud: relee los mismos archivos y perfiles, compara los valores ganadores con los que están en uso, re-enlaza los `#[configuration_properties]` registrados, publica `EnvironmentChangeEvent` y devuelve el informe (`changedKeys`, un `changes` con `kind`/`previous`/`current`/`origin`, `profilesChanged`, `rebound` y `rebindErrors`) precedido de `refreshed`. Los valores con aspecto de credencial salen enmascarados, un archivo malformado responde `500` dejando el entorno anterior en uso, y sin fuentes adjuntas el endpoint responde `501` en vez de simular una recarga. Cada llamada suma a `linda_config_refresh_total`. La misma recarga puede programarse con `configuration.refresh-interval`: el contexto registra el job `linda.configuration-watch` (visible en `/actuator/jobs`) y solo instala el entorno cuando la firma de los archivos cambió. Ver [Configuración](configuracion.md).

`/actuator/qr` es una **extensión de Linda** que comparte el codificador de la CLI con cualquier cliente HTTP: la app Angular del ejemplo lo pinta en un panel, y un móvil en la misma red puede escanear la dirección del servidor sin que nadie copie una IP a mano. El destino es `Actuator::with_qr_url` cuando se configura; si no, se construye con `server.address` del contexto, sustituyendo un host comodín o de loopback por la IPv4 con la que esta máquina es alcanzable —la misma reescritura que hace `cargo linda run --qr`—, de modo que el símbolo sirve desde otro dispositivo. La respuesta por defecto es el SVG (`image/svg+xml`, con `Cache-Control: no-store` porque una recarga puede cambiar la dirección); `GET /actuator/qr?format=png` sirve la misma imagen como PNG de 1 bit —el renderizador escribe los bloques deflate almacenados y sus propios CRC-32 y Adler-32, así que no añade ninguna dependencia— para clientes que quieren un ráster (impresión, un beacon, un pipeline de diseño); y `GET /actuator/qr?format=json` devuelve `{"url":...,"svg":...}` para quien prefiera incrustar el documento o etiquetar la imagen. Un `format` explícito gana al `Accept`; uno desconocido cae al SVG. Sin destino (ni URL configurada ni `server.address`) responde `404` con un mensaje, y una dirección que no quepa en las versiones soportadas responde `500`. El mismo SVG lleva un `<title>` con la dirección, así que el navegador la muestra al pasar el ratón. Los tres dibujos llevan los **cuatro módulos de zona de silencio** que pide la norma ISO/IEC 18004 en cada lado: `linda_core::qr::QUIET_ZONE` los pone en el panel de terminal, en el SVG y en el PNG, y sin ellos un lector pierde el símbolo antes de encontrarlo (con dos módulos, un código de versión 10 se le escapaba al detector de OpenCV mientras zxing seguía leyéndolo). Ejemplo:

```rust
let actuator = Actuator::new().with_qr_url("https://petclinic.example.com");
```

`/actuator/caches` es una **extensión de Linda** basada en la forma de Spring Boot: describe el [`CacheManager`](cache.md) del contexto —o el que se adjunte con `Actuator::with_cache_manager`— ordenado por nombre, con el tipo del valor almacenado, el número de entradas, el TTL en segundos, la capacidad y los contadores (`hits`, `misses`, `puts`, `evictions`, `expirations`, `removals`, `clears`, `requests` y `hitRatio`). Sin gestor la lista sale vacía, como `/actuator/beans`; `DELETE /actuator/caches/{name}` la vacía y responde `204`, `404` con el nombre si no existe y `501` si no hay gestor, porque vaciar es una acción y simularla sería mentir. Los contadores son los mismos que `Cache::statistics()` expone en el proceso, así que una caché que no está ganando su memoria se ve a la primera.

`/actuator/events` es una **extensión de Linda** (Spring Boot no tiene equivalente): lista cada tipo de evento del bus con listeners vivos y publicaciones acumuladas, en orden alfabético de tipo. Se alimenta de `ApplicationContext::event_bus()` y `EventBus::published_events()`. Ver [Eventos de aplicación](eventos.md).

`/actuator/conditions` publica el `ConditionsReport` del contexto agrupado por nombre: cada evaluación aparece en `positiveMatches` o `negativeMatches` con su requisito (`condition`) y el estado observado (`message`). Incluye tanto las autoconfiguraciones (`configure_if`, `apply`) como los beans condicionales por perfil (`register_*_if_profile`). `unconditionalClasses` queda vacío porque en Linda toda evaluación pasó por una condición. Sin contexto adjunto responde vacío. Detalles en [Autoconfiguración y condiciones](autoconfiguracion.md).

`/actuator/logfile` sirve el archivo que escribe `logging.file.name` —el mismo formato de línea que la consola, rotado por `logging.file.max-size`— para leerlo desde fuera del proceso sin entrar en la máquina. Devuelve **la cola**, no el archivo entero: sin `lines`, hasta 1 MiB cortado en un salto de línea para no partir un registro; con `?lines=<n>`, exactamente esas últimas líneas, y `0` es un cuerpo vacío que sigue trayendo los contadores. `truncated` dice si algo quedó fuera por cualquiera de las dos razones, así que el cliente nunca cree estar viendo el archivo completo cuando no lo está. Sin `logging.file.name` (ni `logging.file.path`) el endpoint responde `404` diciendo cómo se activa, como `/actuator/qr` sin dirección; si el archivo existe pero no se puede leer, `500` con el motivo y con la ruta. El panel **Log** del dashboard lo muestra con un botón para releer. Ver [Logging](logging.md).

`/actuator/startup` responde a la pregunta que nadie puede contestar sin instrumentar: **¿en qué se fue el arranque?** La aplicación crea un `StartupRecorder` al principio de `main` y graba un paso donde conoce los límites de su propio trabajo —cargar el entorno, abrir la base de datos, crear el contexto y aplicar las auto-configuraciones, montar el router—; el endpoint los sirve en orden cronológico (una línea de tiempo se lee hacia delante), con la duración de cada uno en micros, en milisegundos y en ISO-8601, y sus detalles como objeto. El payload dice lo que es: `totalDurationMicros` suma **los pasos grabados**, no el tiempo que tardó el proceso en levantar, y `dropped` cuenta lo que perdió un búfer lleno — la diferencia es el trabajo que nadie midió. Nada se graba solo: como `BufferingApplicationStartup` en Spring Boot, la línea de tiempo se enciende a propósito (`Actuator::with_startup_recording(32)`, o `with_startup_recorder` con el mismo recorder al que la aplicación escribe), y sin ella el endpoint responde `404` explicando cómo activarla. Los proyectos generados por la CLI y Petclinic ya la traen.

`/actuator/mappings` responde a **¿qué responde este servidor?** sin abrir el código: una fila por ruta y publicador, con los métodos que acepta, y quién la registró. Linda tiene dos publicadores y el documento no los mezcla: `application` para las rutas que la aplicación registra —`Actuator::with_routes(PetController::linda_route_descriptions().into_iter().map(|route| RouteMapping::new(route.path, route.method)))` convierte la metadata que un controlador ya publica para OpenAPI en filas del mapa— y `actuator` para los endpoints de gestión, que se derivan de `ACTUATOR_ENDPOINTS` en vez de escribirse a mano: un endpoint que la exposición apagó no está registrado en el enrutador, así que tampoco aparece; el índice del base-path aparece como `index`, y cada ruta se publica con el id de su endpoint (`/actuator/health/readiness` es de `health`, `/actuator/caches/:name` de `caches`); una sonda de grupo configurada añade su propia fila `GET /actuator/health/<grupo>`, también de `health`, porque es una ruta que el servidor responde y este documento contesta exactamente eso. Las filas se agrupan por ruta **exacta** —`/pets` y `/pets/:id` son filas distintas, y un mismo path servido por la aplicación y por el actuator son dos filas—, con los métodos ordenados, de modo que el mismo servicio publica siempre el mismo documento; `total` cuenta rutas, `paths` cuenta filas, `returned` las que trae esta respuesta y `routesByOrigin` reparte el total entre los dos publicadores **siempre completo**, incluso cuando `?origin=` filtró las filas: quien filtra necesita saber qué se dejó fuera. El panel **Rutas** del dashboard lo muestra con su filtro. Ver [Funcionalidades](funcionalidades.md).

El prefijo de todos los endpoints no está fijado en el código: `management.endpoints.web.base-path` lo mueve (por defecto `/actuator`, y `"/"` los deja en la raíz), y `management.endpoints.web.exposure.include`/`exclude` deciden **cuáles se sirven**, con `*` como comodín y la exclusión ganando a la inclusión, igual que Spring Boot. Un endpoint excluido no se registra: responde `404` desde el enrutador. El índice, en la raíz del base-path, es la excepción — se sirve siempre y publica la tabla entera con `enabled` por endpoint, porque un `404` deja al cliente sin saber si el endpoint no existe o está apagado. Un `base-path` que no puede prefijar una ruta (espacios, `?`, `#`, `..`) falla el arranque con el valor en el mensaje en vez de mover los endpoints a un sitio impredecible.

`/actuator/httpexchanges` es el registro de las peticiones que el proceso ha servido, con la forma que Spring Boot publica en su Actuator y dos añadidos: los números (`timestampMillis`, `durationMicros`) para no obligar a nadie a parsear las cadenas, y el estado del propio registro. Graba **si la aplicación lo pide**: `Actuator::with_exchange_recording(capacity)` crea un `ExchangeRecorder` —un búfer en anillo de capacidad acotada— y `Actuator::record_exchanges(router)` envuelve el router con la capa que apunta cada intercambio. Sin ninguna de las dos cosas el endpoint responde `404` con el mensaje que dice cómo activarlo, igual que `/actuator/qr` sin dirección, y `record_exchanges` sin grabador devuelve el router intacto, así que llamarlo siempre es seguro.

La capa mide el intercambio entero —desde que la petición entra hasta que la respuesta está lista— porque es lo que espera un cliente, y lo ve antes del enrutado, de modo que un `404` del router también queda registrado: lo que se pide no siempre es lo que existe. Las cabeceras viajan como pares ordenados `{"name","value"}`, no como un objeto, porque HTTP admite el mismo nombre dos veces, y los valores con aspecto de credencial (`authorization`, `cookie`, `set-cookie`, `x-api-key`…) llegan ya enmascarados: el registro nunca guarda el secreto. Las duraciones se publican también como ISO-8601 (`PT0.0015S`) y la respuesta dice cuántos intercambios se devolvieron (`returned`), cuántos se descartaron por capacidad (`dropped`) y el reparto entre aciertos y errores (`successes`/`errors`, contando como error todo lo que queda fuera de `2xx` y `3xx`): un búfer acotado que perdiera peticiones en silencio sería engañoso. La lista nunca crece sin límite —el recorder no guarda parcialmente cuando está lleno, descarta el más viejo y lo cuenta— y el panel **Peticiones** del dashboard lo muestra con un botón para releer.

`/actuator/loggers` expone el `LogRegistry` que usan los macros `log_*!` (el global por defecto; `Actuator::with_log_registry` permite exponer otro). `GET /actuator/loggers` lista todos los niveles en orden de verbosidad (`TRACE` → `OFF`) y un mapa ordenado por nombre con `ROOT` más cada target configurado; `configuredLevel` es `null` cuando el nivel se hereda (salvo en `ROOT`, que siempre reporta el nivel por defecto) y `effectiveLevel` es el que filtra de verdad, resolviendo la jerarquía (`catalog_example` cubre `catalog_example::pets`). `GET /actuator/loggers/{name}` sirve un logger concreto, incluso sin configurar. `POST` con `{"configuredLevel":"TRACE"}` responde `204`; `null` borra el nivel explícito y `ROOT` cambia el nivel por defecto. Un nivel desconocido devuelve `400` con `{"error":"unknown log level","level":...,"levels":[...]}` sin tocar el registry. Detalles en [Logging](logging.md).

`/actuator/jobs` es también una **extensión de Linda** (y donde aparece el barrido de caché del ejemplo, `linda.cache-sweep`, cuando `[cache] sweep-interval` está configurado): describe el `JobScheduler` del contexto (`ApplicationContext::scheduler()`), ordenado por nombre, con el tipo de temporización (`fixedRate`/`fixedDelay`/`cron`), el periodo o la expresión del calendario con su huso y su próxima ocurrencia, el retardo inicial en milisegundos, si la cadencia vigente la movió configuración (`overridden`), cuántos intentos recibe una ejecución que falla y con qué espera (`maxAttempts`, `backoffMillis`, `backoffMultiplier`), el límite de cada intento (`timeoutMillis`), el estado (`scheduled`/`running`/`paused`/`draining`/`stopped`), si hay una ejecución en curso (`inFlight`), el historial de las últimas (`runs`), las ejecuciones, los fallos, la duración de la última ejecución y el último error (que se limpia con el siguiente éxito). Sin contexto adjunto responde `{"jobs":[]}`. La misma entrada de exposición publica la lectura de un trabajo (`GET /actuator/jobs/{name}`) y el control en caliente: `POST /actuator/jobs/{name}/run` lanza una ejecución suelta, `/pause` detiene la cadencia sin perder los contadores y `/resume` la devuelve; las tres responden con el trabajo serializado, `404` si el nombre no existe, `501` sin contexto y `500` con el motivo cuando la acción no pudo ejecutarse. Ver [Tareas programadas](tareas-programadas.md).

`/actuator/metrics` y `/actuator/metrics/{name}` sirven el mismo registry en JSON con los nombres de estadísticos de Spring Boot. `MetricsRegistry::names()` devuelve los nombres ordenados, `snapshot()` todas las métricas y `metric(name)` una concreta:

```json
{
  "name": "linda_http_request_duration_seconds",
  "kind": "histogram",
  "measurements": [
    { "statistic": "COUNT", "value": 3.0 },
    { "statistic": "TOTAL_TIME", "value": 0.42 },
    { "statistic": "MAX", "value": 0.31 }
  ],
  "buckets": [
    { "le": 0.1, "count": 1 },
    { "le": 0.25, "count": 2 },
    { "count": 3 }
  ]
}
```

Los counters exponen `COUNT`, los gauges `VALUE` y los histogramas `COUNT`, `TOTAL_TIME` y `MAX`. En la exposición Prometheus, cada histograma añade además la línea OpenMetrics `<nombre>_created` con los segundos transcurridos desde que se creó, porque un histograma es acumulativo y los colectores estrictos la esperan; los valores enteros se imprimen sin sufijo decimal (`0`, `4`) y el resto con el formato más corto que round-trips (`2.5`). `MetricSnapshot` es serializable; los buckets son acumulativos y el último, sin `le`, es el de desbordamiento (`+Inf`), porque JSON no puede expresar ese número. Los nombres desconocidos devuelven 404 sin revelar el resto del registry, y `kind` usa `counter`, `gauge` o `histogram` en minúsculas.

### Etiquetas (tags)

Una métrica no es un número: es **una serie por juego de etiquetas**, como en Micrometer. `linda_http_requests_total` con `method=GET,status=200,uri=/api/v1/pets` y el mismo nombre con `uri=/api/v1/pets/:id` son dos series del mismo metro, y el registro las guarda por separado (`MetricsRegistry` vive en `linda-core`, así que el starter solo lo re-exporta). Las variantes `_with` de la API —`add_with`, `increment_with`, `set_gauge_with`, `observe_with`, `register_histogram_with`— llevan los tags como último argumento (`observe_with(name, value, tags)`), y los tags de una medición se validan igual que su nombre: la clave es un label de Prometheus (`[A-Za-z_][A-Za-z0-9_]*`, sin `:`), el valor no lleva caracteres de control y una medición no repite clave.

Leer el agregado de un metro suma sus series —los counters y los gauges suman, y un histograma suma buckets, `sum` y `count` y toma el `MAX`— y publica qué etiquetas existen en `availableTags`, para que un cliente pueda bajar al detalle sin adivinar las claves. El filtro es parte de la ruta: `GET /actuator/metrics/linda_http_requests_total?tag=method:GET&tag=status:200` agrega solo las series que llevan **todas** esas etiquetas, y `availableTags` describe las que casaron (el tag filtrado incluido, con el valor pedido), de modo que un desglose enseña los valores que quedan en las otras claves. Los escapes se decodifican (`%2Fpets` y `+` como espacio) y el valor se parte en el **primer** `:` —`tag=uri:/api/v1/pets:1` es válido—; un filtro que no se puede leer se responde `400` con la queja y el filtro, en vez de ignorarse en silencio, y uno que no casa con ninguna serie es el mismo `404` que un nombre desconocido, porque desde fuera «nada mide eso» es una sola respuesta.

Hay dos formas de que todas las medidas lleven etiquetas sin tocar el código:

| Propiedad | Efecto |
| --- | --- |
| `management.metrics.tags.<clave>` | Etiqueta común añadida a cada medición; una medición que nombre esa clave conserva su valor (gana el explícito). |
| `management.metrics.web.server.max-uri-tags` | Cuántas plantillas de ruta distintas distinguen las métricas HTTP (por defecto 100; `0` deja fuera la etiqueta `uri`). |

`Actuator::with_metric_environment(&environment)?` lee la tabla y aplica las dos cosas, y un valor que no es un número o una clave que no puede ser un label fallan el arranque con la propiedad que los llevaba. Las métricas HTTP llevan `method`, `status` y `uri`, y el `uri` es la **plantilla del enrutador** —`MatchedPath`, así que `/api/v1/pets/:id` es una serie y no una por mascota—: una petición que no casó con ninguna ruta (un `404`) o cuya plantilla llegó cuando ya había `max-uri-tags` plantillas distintas valen `none`, porque el número de series lo acota la configuración y no el tráfico. `management.metrics.tags.*` no toca lo que ya está registrado: las etiquetas son parte de la serie, así que se fijan antes de la primera medición.

La ruta Prometheus expone lo registrado en el registry. Para añadir instrumentación básica a peticiones:

```rust
let actuator = Actuator::new();
let router = api_router.merge(actuator.router());
let router = actuator.instrument_router(router)?;
WebApplication::from_router(router).serve(address).await?;
```

`instrument_router` debe aplicarse una vez al router final; cuenta todas las respuestas, incluidos 404, y mide duración total. Emite `linda_http_requests_total` y `linda_http_request_duration_seconds`, etiquetados por `method`, `status` y `uri` (la plantilla de ruta, o `none`; `Actuator::with_http_metric_uri_limit(n)` acota cuántas plantillas distintas son series, y `0` apaga la etiqueta). Los nombres están reservados por esa capa, y el de cada etiqueta se exporta como constante —`HTTP_METHOD_TAG`, `HTTP_STATUS_TAG`, `HTTP_URI_TAG` y `HTTP_OTHER_URI`, el valor de una petición sin plantilla— para que una consulta o un panel no repitan cadenas. El código generado que solo hace `merge(actuator.router())` no instala por sí mismo la instrumentación HTTP: hay que llamar a `instrument_router` si se desea.

El registro no es privado del actuator: `MetricsAutoConfiguration` —una de las que aplica `linda::autoconfigure::standard()`— registra un `MetricsRegistry` con las etiquetas comunes de la tabla, y `Actuator::with_application_context` **adopta ese bean**, igual que el actuator de Spring Boot sirve el `MeterRegistry` del contexto. Así una medición que la aplicación toma por su cuenta (`context.get::<MetricsRegistry>()?.increment("catalog_items_saved_total")?`) es la misma serie que `/actuator/metrics` publica y que el documento Prometheus renderiza, etiquetas comunes incluidas. `Actuator::with_metrics_registry(registry)` sirve cualquier otro registro —el de una prueba, o uno que la aplicación ya tenía— sin perder las series que llevara.

## Tracing

`init_tracing()` instala un subscriber formateado; usa `RUST_LOG` si es válido y, en otro caso, filtro `info`. Devuelve error si otro subscriber ya se inicializó. No se llama automáticamente al arrancar.

## Graceful shutdown

`WebApplication::serve` instala cierre ordenado en Ctrl-C y, en Unix, SIGTERM. `serve_with_shutdown`/`serve_listener_with_shutdown` permiten conectar un futuro de shutdown propio. Las peticiones activas se dejan terminar antes de que finalice el servidor.

## Despliegue y exposición

- El generador usa `0.0.0.0:8080`; `server.address` se parsea como `SocketAddr`.
- Normalmente TLS termina en un proxy/CDN; Axum no instala TLS en `WebApplication`.
- No publiques `health`, `prometheus` ni OpenAPI sin decidir alcance/red/credenciales.
- Protege `/actuator/prometheus` en el proxy o en capas de router si contiene información interna.
- Configura almacenamiento persistente, copias de seguridad y política de migraciones para SQLite file-backed.
- La memoria SQLite (`sqlite::memory:`) es efímera y para procesos/ejemplos.
