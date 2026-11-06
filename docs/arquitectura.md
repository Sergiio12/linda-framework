# Arquitectura interna

## Resumen

Linda organiza el backend en crates pequeños y opcionales. `linda-core` contiene primitives de configuración, registro y ciclo de vida; `linda-macros` reduce código repetitivo sin introducir escaneo de clases; `linda` reúne los módulos mediante características Cargo; los `linda-starter-*` aportan HTTP, datos, seguridad, validación, operación y testing.

```mermaid
flowchart TD
    App[Aplicación Rust] --> Facade[linda: fachada por features]
    Facade --> Core[linda-core]
    Facade --> Macros[linda-macros]
    Facade --> Auto[linda-autoconfigure]
    Facade --> Web[linda-starter-web / Axum]
    Facade --> Data[linda-starter-data]
    Facade --> Sec[linda-starter-security]
    Facade --> Act[linda-starter-actuator]
    Facade --> Test[linda-starter-test]
    Facade --> Validation[linda-starter-validation]
    Data --> SqlxSQLite[SQLx + SQLite opcional]
    Data --> SqlxPg[SQLx + PostgreSQL opcional]
    Data --> SqlxMySql[SQLx + MySQL opcional]
    Act --> Data
    Frontend[Nexo Taller TypeScript SPA] --> Web
    CLI[cargo-linda] --> App
```

Las dependencias opcionales del starter Actuator sobre datos se habilitan únicamente con `sqlx`, `postgres` o `mysql`. La fachada no convierte los drivers en dependencias obligatorias: `web` se habilita por defecto; `validation` añade el extractor HTTP; cada pool SQL requiere su feature `data-*` o el `actuator-*` del mismo motor.

## Workspace y responsabilidades

| Crate | Responsabilidad interna |
| --- | --- |
| `linda-core` | Contexto IoC, ciclo de vida, mapa de beans, grafo de dependencias, entorno inmutable, bus de eventos tipado, planificador de trabajos, registry de logging, registro acotado de intercambios HTTP, línea de tiempo del arranque, mapa de rutas (aplicación y framework) y política de los endpoints de gestión (base-path y exposición). |
| `linda-macros` | Macros de atributos y derive; cada macro produce llamadas Rust explícitas. |
| `linda-autoconfigure` | `Condition`, condiciones de propiedad/componente y `configure_if` evaluados en runtime. |
| `linda-autoconfigure-macros` | Gates que conservan o eliminan ítems durante la compilación según variables del proceso de build. |
| `linda-starter-web` | Builder Axum, metadatos de rutas, OpenAPI y serving con graceful shutdown. |
| `linda-starter-data` | Trait `Repository`, adapter en memoria, repositories JSON SQLx para SQLite/PostgreSQL/MySQL, mapping relacional SQLite y pools opcionales por motor. |
| `linda-starter-security` | Middleware y primitives de identidad, autorización, hashing y CORS. |
| `linda-starter-actuator` | Registro de health checks, métricas y middleware HTTP de métricas. |
| `linda-starter-test` | Cliente HTTP en proceso, `TestContext`, assertions y `MockRepository`. |
| `linda-starter-validation` | Reglas de dominio estructural, extractor JSON validado y errores Problem Details. |
| `linda` | Fachada pública con `pub use` controlado por características. |
| `cargo-linda` | Generador y utilidades de desarrollo; es un binario separado de la fachada. |

## Modelo de IoC y arranque

`ApplicationContext` posee un `Environment` inmutable y un registro protegido por `parking_lot::RwLock`, compartido mediante `Arc`. Solo hay ámbito **singleton**. El registro admite un bean por nombre y varios beans nombrados del mismo tipo; el registro por tipo y nombre se conserva para resolver de forma determinista.

Resolución por tipo:

1. Si hay registro por tipo, `get::<T>()` devuelve ese bean.
2. Si no hay registro por tipo y existe exactamente un bean nombrado del tipo, lo devuelve.
3. Si no existe ninguno, devuelve `BeanNotFound`; si hay varios, devuelve `AmbiguousBean`.

`get_named` resuelve por nombre y comprueba el tipo al hacer downcast. `get_optional` devuelve `None` tanto si falta el bean como si la resolución por tipo es ambigua; úsalo solo cuando ese comportamiento sea aceptable. `get_all`/`get_all_named` devuelven todos los registros en orden estable por nombre.

El ciclo de vida es `Configuring → Running → Stopped`. En `Configuring` se registran beans y dependencias. `start()` verifica que cada dependencia nombrada exista y calcula un orden topológico con dependencias antes que consumidores; detecta ciclos. Al iniciar, congela registros. Repetir `start()` mientras está en `Running` devuelve el orden otra vez; `close()` detiene el contexto y no se puede volver a iniciar.

El contexto **no instancia factories ni descubre componentes automáticamente**. El código de arranque llama a los métodos `register_beans` generados por `#[configuration]`, construye los componentes/controladores y registra explícitamente las dependencias. `start()` valida el grafo, no ejecuta un contenedor de plugins.

## Macros como generación explícita

Las macros son proc-macros de compilación y preservan el modelo de tipos de Rust; sus reglas y ejemplos se detallan en la [referencia de macros](macros.md):

- `#[component]` y `#[rest_controller]` generan `from_context` para campos `#[inject]`.
- `#[configuration]` genera `register_beans` para los métodos `#[bean]` declarados.
- `#[rest_controller]` aplicado a un `impl` genera los handlers Axum y el método que registra rutas.
- `#[derive(linda::Repository)]` genera `Entity<Id>` a partir del campo identificador.
- `#[derive(linda::Validate)]` implementa reglas de campo; `ValidatedJson` ejecuta la validación en el límite HTTP.
- `#[configuration_properties]` enlaza claves con puntos en un struct y expone `bind`/`from_environment`; el binding es explícito y no hay reflexión ni esquema global.
- `#[transactional]` envuelve el cuerpo de un método en una transacción SQLite, PostgreSQL o MySQL explícita.
- `#[linda_application]` añade Tokio a una función `async fn main` cuando corresponde.
- `#[linda_web_test]` / `#[linda_data_test]` convierten funciones async en tests Tokio.

No hay reflexión general, escaneo del classpath ni inyección de campos en runtime. Los constructores y registros generados se pueden inspeccionar con `cargo expand`.

## Eventos y ciclo de vida

`ApplicationContext` comparte un `EventBus` clonable: `on_event::<E>` suscribe handlers por tipo exacto y devuelve un `EventSubscription` que da de baja al soltarse, mientras que `publish_event` invoca los handlers en orden de suscripción y devuelve cuántos se ejecutaron. El bus vive fuera del lock del registro, así que los handlers pueden leer el contexto, resolver beans o suscribirse sin bloquearse.

`start()` publica `ApplicationStarted` (perfiles activos e instante) después de validar el grafo y liberar el lock; `close()` publica `ApplicationClosed` una sola vez y después limpia los handlers, conservando los contadores por tipo. Los contadores alimentan `/actuator/events` a través de `EventBus::published_events()`. Detalles y límites en [Eventos de aplicación](eventos.md).

## Trabajos programados

`JobScheduler` guarda trabajos con nombre y su `JobTiming`: `FixedRate` mide desde el inicio de la ejecución anterior, `FixedDelay` desde el final y `Cron` guarda una expresión ya analizada por `cron.rs` (cinco o seis campos, `L`, `?`, nombres de mes y día, rangos, pasos y listas) cuyo siguiente instante se busca con `next_after` en el huso del trabajo —UTC por defecto, un offset fijo con `zone = "+02:00"`; el módulo no lleva base de datos de zonas y rechaza un nombre en lugar de adivinarlo—. Un trabajo de calendario espera su primera ocurrencia; los periodos fijos arrancan de inmediato. `ApplicationContext::start` aplica `scheduling.jobs.*` sobre los trabajos registrados, arranca el planificador **antes** de pasar la fase a `Running`: si no hay runtime Tokio devuelve `ContextError::Scheduling` y el contexto sigue en `Configuring`, de modo que puede reintentarse en lugar de quedar a medio arrancar. `close()` aborta los trabajos y conserva los contadores.

Una ejecución que devuelve `Err` se intenta otra vez hasta `RetryPolicy::max_attempts` veces, esperando el backoff con su multiplicador entre intentos; cada intento cuenta como ejecución, de modo que un trabajo que necesitó dos vueltas lo dice en sus contadores, y la cadencia del ciclo se mide desde el primer intento. `JobSettings::with_timeout` (o `scheduling.jobs.<nombre>.timeout`) acota **cada intento** con `tokio::time::timeout`: un intento que lo supera se corta y entra en la política como un fallo más, así que el límite y los reintentos se componen sin una segunda ruta de código. El planificador también se controla vivo: `pause`, `resume` y `run_now` actúan sobre una entrada por nombre, `JobState::Paused` distingue el trabajo aparcado —que conserva contadores y cadencia, no despierta con un `start()` y puede ser el estado con el que el trabajo se registra— y el starter de actuator publica los tres gestos como rutas POST sobre la misma exposición que `/actuator/jobs`, más `GET /jobs/{name}` para leer uno solo. Cada entrada guarda un anillo acotado de sus últimas ejecuciones (`JobScheduler::RUNS_KEPT`) y un contador propio de intentos en curso, que es lo que publican `runs` e `inFlight`. Cada trabajo acumula ejecuciones, fallos, duración y último error, que `/actuator/jobs` publica junto a la política en vigor. El macro `#[scheduled]` valida el literal de duración durante la expansión y emite milisegundos, así que no hay parseo en runtime, y un literal cron se valida con el mismo parser que el planificador usará después: `cron.rs` es el único sitio donde vive la gramática. Detalles y límites en [Tareas programadas](tareas-programadas.md).

## Perfiles y beans condicionales

`Environment::has_profile` resuelve `"dev"`, `"!dev"` y `"default"`, y las variantes `matches_any_profile` (OR, como `@Profile` de Spring) y `matches_all_profiles` (AND) deciden el registro. `ApplicationContext::register_if_profile`, `register_named_if_profile` y `register_named_arc_if_profile` devuelven `Option<Arc<T>>` y comprueban los perfiles **antes** de la fase del contexto, así que un bean omitido nunca es un error y puede declararse junto a los incondicionales. `#[profile]` no altera el ítem: emite `PROFILES`, `BEAN_NAME` y `matches_active_profile`, de modo que se compone con `#[component]`.

## Ciclo de vida y apagado ordenado

`ApplicationContext::start()` valida el grafo, lee `scheduling.*` (activación, plazo de drenaje y la tabla de overrides por trabajo), aplica los overrides, arranca los trabajos y publica `ApplicationStarted`. Una recarga —`/actuator/refresh` o el vigilante de `configuration.refresh-interval`— vuelve a aplicar la tabla, porque un cambio en `scheduling.jobs.*` es un cambio de configuración como cualquier otro. El cierre tiene dos vías: `close()` aborta el planificador y publica `ApplicationClosed` una sola vez, mientras que `shutdown()` (asíncrono) drena primero las ejecuciones en curso con el plazo configurado y después delega en `close()`, de modo que los suscriptores de `ApplicationClosed` ven el contexto ya en reposo. `WebApplication::serve` colabora drenando antes las peticiones HTTP al recibir Ctrl-C o SIGTERM.

## Condiciones y autoconfiguración

`configure_if` evalúa una condición contra el entorno y los beans registrados, y antes de ejecutar el closure anota el resultado en el `ConditionsReport` del contexto. `AutoConfiguration` + `apply` agrupan nombre, lista de condiciones (`Box<dyn DescribedCondition>`, la vista object-safe de `Condition`, con `evaluate`/`describe`/`observe` para no chocar con los nombres de `Condition`) y registro; basta con que falle una condición para omitir la configuración, y cada evaluación queda registrada por separado para que `/actuator/conditions` muestre el motivo exacto. El informe es un `RwLock<Vec<ConditionEntry>>` compartido por los clones del contexto, con entradas en el orden en que se aplicaron las configuraciones. Detalles en [Autoconfiguración y condiciones](autoconfiguracion.md).

## Logging

`LogRegistry` guarda un nivel por defecto y niveles por target, resueltos por el ancestro más específico (`a.b` cubre `a.b.c`, no `a.bc`). Los macros `log_*!` de `linda-core` comprueban `is_enabled` **antes** de `format!`, así que un registro descartado no asigna memoria, y emiten al `LogSink` configurado (stdout por defecto). El registry global es el que comparten los macros y `/actuator/loggers`, que puede cambiarlo en caliente; `apply_environment` traduce `logging.level.*` a niveles, y `logging.file.*` añade un `FileSink` con rotación al lado del sink actual (`TeeSink`). Detalles en [Logging](logging.md).

## Ciclo de una petición

El flujo típico es:

1. La aplicación carga un `Environment`, construye y registra dependencias en `ApplicationContext`.
2. Un controller generado registra handlers sobre un `Router` de Axum; los extractores Axum analizan path, query, headers o JSON.
3. El controller llama a un servicio/componente construido por `from_context`.
4. El servicio depende de un trait `Repository<T, Id>` o de `RepositoryHandle<T, Id>` para ocultar el adaptador.
5. El adaptador en memoria o SQLite devuelve entidades; el handler transforma el resultado en respuesta HTTP.
6. Capas Axum opcionales aplican CORS, JWT, RBAC y/o métricas antes/después del handler.

Angular y otros clientes son aplicaciones separadas de los crates Rust del workspace Cargo: consumen HTTP/JSON; Linda no renderiza componentes Angular. El repo contiene el frontend TypeScript/Vite de Nexo Taller en `examples/taller/frontend`.

## Flujo de datos y transacciones

El contrato `Repository` contiene operaciones genéricas. Los métodos por defecto priorizan compatibilidad y pueden cargar colecciones completas o iterar una entidad a la vez. Los adaptadores SQLite y los repositories JSON PostgreSQL/MySQL sobrescriben los métodos calientes con SQL key-only, `COUNT`, paginación, lotes acotados de lectura, existencia y borrado `IN`, y upserts multi-fila por lotes (PostgreSQL/MySQL colapsan además IDs repetidos dentro de cada lote). `RepositoryHandle` reenvía métodos optimizados al adaptador envuelto.

Las operaciones que necesitan atomicidad crean una transacción interna; las variantes `*_in_transaction` de los cuatro adapters SQLx usan una transacción proporcionada por el llamador, que también controla el commit o el rollback. El macro `#[transactional]` reconoce `&SqliteDatabase`, `&PostgresDatabase` y `&MySqlDatabase` y genera el mismo envoltorio begin/commit/rollback para los tres; no propaga transacciones entre llamadas ni admite anidamiento.

## Clean Architecture y SOLID en Linda (`linda_core::architecture`)

Para proyectos empresariales que requieren separación estricta de responsabilidades e inversión de dependencias, `linda-core` expone el módulo `architecture` (reexportado en la raíz de `linda` y `linda::core`) sin arrastrar dependencias de HTTP ni motores SQL al núcleo de negocio:

```
┌─────────────────────────────────────────────────────────────────────────┐
│ Presentación (`presentation/`)                                          │
│   DTOs con `#[derive(Validate)]`, `PetController` (`#[rest_controller]`),│
│   conversión `DomainError` ──▶ `ApiError` / `ProblemDetails` (RFC 9457) │
└───────────────────────────────────┬─────────────────────────────────────┘
                                    │ depende hacia adentro
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│ Aplicación / Casos de Uso (`application/`)                              │
│   `UseCase` / `AsyncUseCase`, `ExecutionContext`, `SequenceGenerator`,  │
│   servicios (`PetService`) orquestando puertos abstractos               │
└───────────────┬───────────────────────────────────────┬─────────────────┘
                │ usa contratos                         │ implementa puertos
                ▼                                       ▼
┌───────────────────────────────────┐   ┌─────────────────────────────────┐
│ Dominio (`domain/`)               │   │ Infraestructura (`infrastructure/`)│
│   `EntityId<Tag>`, `ValueObject`, │   │   `SqliteRecord` / SQLx / pools,│
│   `AggregateEnvelope`, invariantes│   │   `EventBusPortAdapter`, jobs   │
│   y `DomainError` agnóstico       │   │   `#[scheduled]`, autoconfig    │
└───────────────────────────────────┘   └─────────────────────────────────┘
```

Primitivas principales:

- **`DomainError` y `DomainErrorKind`**: taxonomía agnóstica de fallos (`Validation`, `InvariantViolation`, `NotFound`, `Conflict`, `Unauthorized`, `Forbidden`, `PreconditionFailed`, `RateLimited`, `Unavailable`, `Infrastructure`). Distingue entre diagnóstico interno (`message()`) y mensaje público saneado (`public_message()`), evitando filtrar trazas SQL o de red en respuestas 500.
- **Puentes hacia Presentación y Persistencia**:
  - `linda_starter_web::ApiError` envuelve `DomainError` e implementa `IntoResponse` emitiendo `application/problem+json` (RFC 9457).
  - `linda_starter_validation::ProblemDetails::from_domain_error` y `ValidationErrors::into_domain_error` unifican errores sintácticos de DTOs y violaciones semánticas del dominio.
  - `From<RepositoryError> for DomainError` traduce `NotFound` a 404 y encapsula `Storage` como fallo de infraestructura saneado.
- **Tipado fuerte e invariantes**: `EntityId<Tag>` (newtype `PhantomData` que impide mezclar IDs de agregados distintos), `ValueObject`, `AggregateVersion` (control optimista) y `AggregateEnvelope<T, E>` (acumulación pura de eventos de dominio antes de persistir).
- **Puertos deterministas y concurrencia**: `UseCase` / `AsyncUseCase`, `ExecutionContext`, `Clock` (`SystemClock` y `FixedClock` para tests deterministas), `DomainEventPort<E>` (`EventBusPortAdapter` sobre `EventBus`) y `SequenceGenerator` con ordenación de memoria `AcqRel`/`Acquire`.
- **Higiene de diagnósticos**: `redact_connection_url` enmascara contraseñas embebidas en URIs (`postgres://`, `mysql://`, `mariadb://`, `mssql://`, `oracle://`, `jdbc:oracle:thin:`), parámetros de query sensibles y cadenas `Key=Value;` de SQL Server/ODBC antes de registrar pasos en `StartupRecorder` (`/actuator/startup`).

La aplicación actual `examples/taller` separa reglas puras (`src/domain.rs`), servicio/controlador y persistencia (`src/lib.rs`) y composición (`src/main.rs`). Es un consumidor pequeño basado en un agregado JSON, no una implementación de todos los puertos/capas descritos arriba. Véase [Nexo Taller](taller.md).

## Simbiosis Software-Hardware y Resiliencia (`linda_core::hardware` y `linda_core::resilience`)

`linda-core` incluye además primitivas sin dependencias externas para optimizar contención en hardware multinúcleo (especialmente estaciones y servidores **Windows 10** x86_64/ARM64) y aislar fallos en sistemas distribuidos:

- **`linda_core::hardware`**:
  - `CachePadded<T>`: alineación garantizada a línea de caché (`64` bytes en `x86_64` Windows 10/Linux y `128` bytes en `aarch64`/`powerpc64`/`s390x`) para eliminar *false sharing* entre contadores atómicos y telemetría de pools.
  - `HardwareProfile::detect()` y `RuntimeTuningPlan`: inspecciona núcleos lógicos/físicos, topología de caché y entorno de ejecución (Windows 10 IOCP, procfs/sysfs Linux o contenedores) para dimensionar workers Tokio y pools SQL (`WorkloadKind::CpuBound`, `MixedWebSql`, `IoHeavy`, `EmbeddedEdge`).
- **`linda_core::resilience`**:
  - `CircuitBreaker` (`Closed` / `Open` / `HalfOpen`) con sondas acotadas y conversión directa de `CircuitBreakerError` a `DomainError` (`503 Unavailable`).
  - `TokenBucketRateLimiter` y `KeyedRateLimiter<K>` (capacidad LRU aproximada acotada frente a ataques de cardinalidad de claves, mapeando rechazos a `429 RateLimited`).
  - `Bulkhead` con permisos RAII (`BulkheadPermit`) que liberan su slot incluso ante `panic` o cancelación de tarea asíncrona, y `BackoffPolicy` determinista sin punto flotante.

## Trazabilidad W3C / OpenTelemetry, OpenAPI 3.1 y Coordinación Distribuida

Para despliegues de microservicios multi-réplica, `linda-core` y `linda-starter-web` integran tres módulos adicionales sin dependencias C externas:

- **Trazabilidad distribuida (`linda_core::telemetry` y `linda_starter_web::telemetry`)**:
  - Parser y propagador estricto de **W3C Trace Context** (`traceparent` `00-<trace_id>-<span_id>-<flags>` y `tracestate`).
  - `Tracer` con *ring buffer* acotado y exportación nativa **OTLP/HTTP JSON** (`Tracer::render_otlp_traces_json`) compatible con `/v1/traces` de OpenTelemetry Collector, Jaeger, Grafana Tempo y .NET Aspire Dashboard en Windows 10.
  - Middleware Axum `trace_requests(router, tracer)` y ruta diagnóstica `with_otlp_traces_route`.
- **OpenAPI 3.1.0 e interfaz interactiva autocontenida (`linda_core::openapi` y `WebApplication::with_openapi_ui`)**:
  - Generación de documentos **OpenAPI 3.1.0** (`https://spec.openapis.org/oas/3.1/dialect/base`) normalizando parámetros `:id`/`{id}`, esquema compartido **RFC 9457 `ProblemDetails`** y esquema JWT `bearerAuth`.
  - Explorador interactivo HTML sin CDNs externos (`WebApplication::with_openapi_ui("/docs")`) con ejecución en vivo, token Bearer y generador de comandos tanto para **`curl`** como para **Windows 10 PowerShell (`Invoke-RestMethod`)**.
- **Coordinación distribuida (`linda_core::distributed`)**:
  - Codec de protocolo **RESP2/RESP3** (`RespFrame`, `RespCommand`) para **Redis / Valkey** (`GET`, `SET PX`, bloqueo atómico `SET NX PX` y desbloqueo Lua con verificación de propietario).
  - Puertos `DistributedCachePort`, `DistributedLockPort` con *fencing tokens* monotónicos (`InMemoryDistributedLock`), `DistributedRateLimiter` (`429 Too Many Requests`) y catálogo **`SqlAdvisoryLockCatalog`** (`pg_try_advisory_lock` en PostgreSQL, `GET_LOCK` en MySQL/MariaDB y `sp_getapplock` en Microsoft SQL Server).
- **Bus CQRS (`linda_core::cqrs`) y Server-Sent Events (`linda_starter_web::sse_batch_response`)**:
  - `Mediator` en proceso desacoplando controladores de `CommandHandler<C>` y `QueryHandler<Q>` con verificación automática de *deadlines* de `ExecutionContext` y métricas atómicas (`MediatorMetrics`).
  - `SseEvent` y `SseRingBuffer` conformes con WHATWG Server-Sent Events (protegidos contra inyección CR/LF y con *replay* por `Last-Event-ID`), más apagado elegante nativo en **Windows 10** escuchando `CTRL_C`, `CTRL_BREAK`, `CTRL_CLOSE` y `CTRL_SHUTDOWN`.
- **Feature Flags deterministas y Sagas con compensación LIFO (`linda_core::feature_flags` y `linda_core::saga`)**:
  - `FeatureFlagRegistry` y `FeatureFlag` con reglas `Disabled` (kill-switch prioritario), `Enabled` y `Percentage { basis_points }` (`0..=10_000`) mediante *bucketing* pegajoso **FNV-1a + avalancha Murmur3** de 64 bits sobre `(flag_key, subject)`, listas blancas de `tenant`, `actor` y `roles`, ventanas temporales (`not_before_millis`/`not_after_millis`) y recarga en caliente desde `linda.features.<clave>.*`.
  - `SagaOrchestrator<S>` y `SagaStep<S>` / `FnSagaStep`: ejecuta pasos distribuidos secuencialmente verificando *deadlines* de `ExecutionContext` y, ante cualquier fallo, ejecuta las compensaciones en estricto orden inverso (`LIFO`) devolviendo un `SagaExecutionReport` auditable.
- **Event Sourcing, Middleware `ExecutionContext` e IPC Local Windows 10 (`linda_core::event_sourcing`, `linda_starter_web::execution_context_middleware` y `linda_core::windows_ipc`)**:
  - `EventSourcedAggregate`, `InMemoryEventStore<E, S>` con control optimista de concurrencia (`ExpectedVersion::{Any, NoStream, Exact}`) y rehidratación acelerada en $O(\Delta)$ mediante `AggregateSnapshot<S>`.
  - `execution_context_middleware` (`ExecutionContextPolicy`): construye e inyecta automáticamente un `ExecutionContext` por petición HTTP propagando `x-request-id`, `x-tenant-id` y *deadline* por defecto.
  - `LocalIpcEndpoint`: valida y construye rutas **Named Pipes de Windows 10** (`\\.\pipe\<nombre>`, rechazando dispositivos reservados `CON`, `NUL`, `COM1..9`, `LPT1..9`) con paridad Unix Domain Socket y generadores de clientes C#/.NET y PowerShell 5.1, junto con `Windows10WerLocalDumpConfig` para captura automática post-mortem en `HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps`.
- **Cola prioritaria de trabajos en segundo plano + DLQ (`linda_core::job_queue` y `JobQueueAutoConfiguration`)**:
  - Puerto Clean Architecture `JobQueuePort` e implementación `InMemoryJobQueue` con niveles `JobPriority::{Low, Normal, High, Critical}`, arrendamientos temporales tolerantes a caídas de *workers* (`lease_expires_at_millis`), *backoff* exponencial con *jitter* FNV-1a acotado (`JobRetryPolicy`) y cuarentena automática en `DeadLettered` (`requeue_dead_letter`).
- **Libro mayor de auditoría encadenado SHA-256 y caché condicional HTTP RFC 9110 (`linda_core::{audit_chain, http_cache}` y `linda_starter_web::{json_with_etag, require_if_match}`)**:
  - `AuditLogPort`, `InMemoryAuditLedger` y `verify_audit_chain`: enlazan cada evento con el hash `SHA-256` del registro anterior desde `GENESIS_AUDIT_HASH` redactando credenciales embebidas y detectando cualquier alteración o borrado fuera de banda.
  - `EntityTag`, `CacheControlPolicy`, `json_with_etag` (`304 Not Modified` por `If-None-Match`) y `require_if_match` (concurrencia optimista por `If-Match`).
- **Almacenamiento de objetos/blobs NTFS-safe y enlaces prefirmados (`linda_core::blob_storage`, `linda_autoconfigure::BlobStorageAutoConfiguration` y `linda_starter_web::{attachment_download_response, verify_presigned_blob_request}`)**:
  - `BlobObjectKey` bloquea *path traversal* (`..`), flujos ADS de NTFS (`:`), puntos/espacios finales y dispositivos reservados DOS de Windows 10 (`CON`, `NUL`, `COM1..9`, `LPT1..9`).
  - `BlobStoragePort` e `InMemoryBlobStore` verifican presupuestos de tamaño y sumas `SHA-256`, mientras `PresignedBlobSigner` firma y verifica en tiempo constante URLs expirables `HMAC-SHA256` con rotación de claves.
- **WebSockets RFC 6455 sin dependencias externas y presupuestos SRE/SLO (`linda_core::{websocket_frame, slo_budget}`, `linda_autoconfigure::SloAutoConfiguration` y `linda_starter_web::{verify_websocket_upgrade_headers, slo_json_response}`)**:
  - `compute_websocket_accept` (SHA-1 FIPS 180-4 + Base64 puro), protección anti-CSWSH `validate_websocket_origin`, codec de tramas `WsFrame` con enmascaramiento de cliente y puerto Clean Architecture `WebSocketHubPort` / `InMemoryWebSocketHub` aislado por `tenant_id`.
  - `SloSpec`, `SloTracker` y `SloAlertState` (`HEALTHY`, `WARNING_SLOW_BURN` `>= 6.0x`, `CRITICAL_FAST_BURN` `>= 14.4x`, `BUDGET_EXHAUSTED`) miden disponibilidad en puntos básicos, presupuesto de errores restante y satisfacción de latencia Apdex sin bloqueos (`AtomicU64`).
- **Autenticación Multifactor RFC 6238 TOTP/HOTP y Motor de Políticas Zero-Trust ABAC (`linda_core::{totp_mfa, abac_policy}`, `linda_autoconfigure::AbacAutoConfiguration` y `linda_starter_web::{verify_totp_header, enforce_abac_policy}`)**:
  - `TotpAuthenticator`, `MfaReplayGuard` / `InMemoryMfaReplayGuard` y `RecoveryCodeSet`: generación y verificación en tiempo constante de códigos `HMAC-SHA1`/`HMAC-SHA256`, URIs `otpauth://` listas para dibujar en QR (`linda_core::qr`) en Microsoft/Google Authenticator, bloqueo anti-replay por ventana temporal y códigos de recuperación de un solo uso.
  - `PolicyEnginePort` y `AbacPolicyEngine`: punto de decisión Zero-Trust con algoritmo **Deny-Overrides**, aislamiento automático entre inquilinos, subredes `Ipv4Cidr`, sensibilidad del recurso, exigencia *step-up* MFA y horarios UTC.
- **OAuth 2.1 PKCE `S256` (`linda_core::oauth_pkce`) y Gobernanza de Cuotas Multi-Inquilino (`linda_core::tenant_quota`, `TenantQuotaAutoConfiguration`)**:
  - `PkceCodeVerifier`, `verify_pkce_s256`, `OAuthScopeSet` e `InMemoryOAuthPendingStore`: exige `code_challenge_method=S256` (rechazando *downgrades* a `plain`), valida vectores RFC 7636 y consume estados CSRF de un solo uso vinculando `client_id` y `redirect_uri` exacto.
  - `QuotaGovernancePort` e `InMemoryTenantQuotaEngine`: contabilidad por niveles comerciales (`starter`, `business`, `enterprise`) sobre peticiones API, bytes de almacenamiento, asientos activos y unidades de cómputo, con alertas tempranas en puntos básicos (`SoftWarning`) y corte estricto (`HardExceeded` -> `429 Too Many Requests`).
- **Gobernanza de Privacidad GDPR / ISO 27701 (`linda_core::gdpr_privacy`, `PrivacyGovernanceAutoConfiguration`) y Firmas de Mensajes HTTP RFC 9421 + RFC 9530 (`linda_core::http_signature`)**:
  - `PrivacyGovernancePort` e `InMemoryPrivacyRegistry`: modelan las 6 bases jurídicas del Art. 6 del RGPD (`LegalBasis`), revocación instantánea del consentimiento (Art. 7.3) y flujos de Derecho de Supresión / Olvido del Art. 17 (`ErasureState::{Requested, CryptoShredded, Purged}`) que bloquean en caliente cualquier procesamiento posterior (`enforce_privacy_purpose`).
  - `HttpMessageSigner`, `compute_content_digest_sha256` y `verify_rfc9421_request_signature`: firman y verifican peticiones B2B/Open-Banking mediante `Content-Digest: sha-256=:...:` (RFC 9530) y `Signature-Input` / `Signature` (`hmac-sha256`, RFC 9421) con rotación de claves `keyid` y ventana anti-replay en tiempo constante.
- **CNCF CloudEvents v1.0.2 + Registro de Esquemas (`linda_core::cloud_events`) e Identidad mTLS SPIFFE SVID + RFC 8705 (`linda_core::mtls_spiffe`, `MtlsTrustAutoConfiguration`)**:
  - `CloudEventEnvelope`, `CloudEventType` e `InMemoryEventSchemaRegistry`: serialización bidireccional en modo estructurado (`application/cloudevents+json`, `cloudevent_structured_response`) y modo binario HTTP (`ce-specversion`, `ce-id`, `ce-source`, `ce-type`, `ce-traceparent`, `ce-tenantid`) junto con control de evolución compatible de contratos (`Backward`, `Forward`, `Full`).
  - `SpiffeId`, `MtlsTrustVerifier` y `verify_mtls_spiffe_headers`: validan identidades Zero-Trust `spiffe://<trust-domain>/<workload>` en cabeceras `X-Forwarded-Client-Cert` (`XFCC`) y enlazan en tiempo constante huellas `x5t#S256` (RFC 8705) para impedir la reutilización de JWT robados.

## Configuración y condiciones

`Environment::from_directory` superpone archivos TOML y variables del proceso. Las condiciones de `linda-autoconfigure` evalúan el entorno activo en runtime. Las macros `conditional_on_*` consultan variables durante la compilación del crate consumidor: no leen TOML de la aplicación ni cambian según una petición.

## Decisiones y límites de diseño

- Registro explícito para que wiring, dependencias y errores sean visibles.
- Características Cargo para no forzar los módulos de datos, seguridad o Actuator.
- `Arc` para compartir beans/adapters thread-safe, `async_trait` para contratos asíncronos.
- SQLx ofrece pools y repositories JSON `Repository<T, Id>` para SQLite, PostgreSQL y MySQL; el mapping relacional columnado incluido sigue siendo SQLite. No hay ORM ni generación implícita de esquema relacional.
- No hay contenedor de DI con scopes transitorios/request, hooks de destrucción ni autoescaneo.
- El bus de eventos es síncrono y en proceso: sin jerarquía de tipos, prioridades, reintentos ni persistencia.
- El planificador no tiene circuit breaker, límites de concurrencia ni ejecución única distribuida, y su estado —incluida la pausa— vive en el proceso: un reinicio vuelve a registrar los trabajos como los deje el código.
- El logging escribe a consola y, con `logging.file.*`, a un archivo con rotación por tamaño, pero el formato no es configurable y no hay appenders arbitrarios.
- La línea de tiempo del arranque también vive en el proceso y se apaga por defecto: sus pasos los graba la aplicación (el framework no instrumenta el ciclo de vida por su cuenta) y no hay exportación a un colector externo.
- El registro de intercambios vive en memoria y en el proceso: capacidad acotada, descartes contados y ningún envío a un colector externo ni persistencia entre ejecuciones.
- El proyecto es `0.1.0`; no debe suponerse compatibilidad binaria/API estable.
