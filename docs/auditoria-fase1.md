# Auditoría Arquitectónica Profunda — Fase 1

> Documento histórico anterior a Nexo Taller. Sus hallazgos sobre el ejemplo clínico describen código retirado, no la aplicación actual. Consulta [Nexo Taller](taller.md) para arquitectura y límites vigentes.

## 1. Propósito y Radiografía del Sistema Actual

**Linda Framework** (`v0.1.0`, MSRV Rust `1.88`) es un framework modular para backends empresariales en Rust inspirado en el modelo de *starters*, contenedor IoC determinista, configuración en capas y observabilidad operativa (*Actuator*) de Spring Boot, construido sobre **Tokio**, **Axum 0.7**, **Tower** y **SQLx 0.8**.

El repositorio se estructura en tres fronteras bien delimitadas (verificadas automáticamente por `tools/check-library-packaging.py`):

1. **Workspace de biblioteca publicable (`crates/`) — 12 crates**:
   - **Núcleo de runtime y metaprogramación**:
     - `linda-core`: Contenedor singleton tipado/nombrado (`ApplicationContext`), grafo topológico (`DependencyGraph`), entorno inmutable recargable (`Environment`, `PropertyLayers`, `.env`), bus de eventos síncrono en proceso (`EventBus`), planificador cron/periódico con política de reintentos y timeouts (`JobScheduler`), caché concurrente con deduplicación *singleflight* (`Cache`, `CacheManager`), registro jerárquico de logs con rotación (`LogRegistry`, `FileSink`), métricas Prometheus etiquetadas (`MetricsRegistry`), historial acotado de intercambios HTTP (`ExchangeRecorder`), línea de tiempo de arranque (`StartupRecorder`) y codificador QR nativo (`qr`).
     - `linda-macros`: Macros procedimentales sin reflexión en tiempo de ejecución (`#[linda_application]`, `#[component]`, `#[rest_controller]`, `#[configuration]`, `#[bean]`, `#[configuration_properties]`, `#[scheduled]`, `#[event_listener]`, `#[profile]`, `#[pre_authorize]`, `#[transactional]`, `#[derive(Repository)]`, `#[derive(Validate)]`).
     - `linda-autoconfigure` y `linda-autoconfigure-macros`: Evaluación condicional declarativa en runtime (`ProfileCondition`, `PropertyCondition`, `MissingComponentCondition`) y gates en tiempo de compilación.
   - **Starters especializados (`crates/starters/`)**:
     - `linda-starter-web`: Constructor `WebApplication` sobre Axum 0.7, generación de documento OpenAPI 3.0 y apagado ordenado (*graceful shutdown*).
     - `linda-starter-data`: Contrato asíncrono `Repository<T, Id>`, `RepositoryHandle<T, Id>`, `InMemoryRepository` y adaptadores SQLx opcionales (`SqliteDatabase`, `PostgresDatabase`, `MySqlDatabase`).
     - `linda-starter-security`: Hashing de contraseñas `Argon2id`, emisión/verificación JWT `HS256` (`TokenService`), middleware `jwt_auth`/`jwt_rbac_auth`, políticas `Rbac`, `CorsPolicy` con lista blanca estricta y cliente `OAuth2` con PKCE.
     - `linda-starter-validation`: Reglas declarativas de validación estructural y respuestas de error conformes a **RFC 9457** (`application/problem+json`, `ProblemDetails`) sin reflejar valores rechazados.
     - `linda-starter-actuator`: 18 endpoints operativos (`/actuator/health`, sondas `liveness`/`readiness` y grupos personalizados, `/prometheus`, `/metrics`, `/env`, `/configprops`, `/beans`, `/conditions`, `/jobs`, `/loggers`, `/logfile`, `/httpexchanges`, `/mappings`, `/startup`, `/refresh`, `/events`, `/qr`).
     - `linda-starter-test`: Cliente HTTP en proceso (`TestClient` vía `tower::ServiceExt::oneshot`), `TestContext` y `MockRepository`.
   - **Fachada y CLI**:
     - `linda`: Crate fachada controlado por *feature flags* de Cargo.
     - `cargo-linda` (`crates/linda-cli`): Subcomando de Cargo para scaffolding (`new`), Initializr web local (`ui`), recarga en caliente (`run`), gestión de configuración (`config`) y migraciones (`migrate`).
2. **Aplicación consumidora de referencia (el ejemplo clínico retirado)**: Workspace independiente (`publish = false`) que ejercita todos los starters sobre SQLite.
3. **Cliente SPA (el frontend clínico retirado)**: Dashboard Angular conectado a la API REST y a los endpoints de Actuator.

---

## 2. Flujos de Datos y Relación Software–Firmware–Hardware (Foco en Windows 10 x86_64)

### 2.1 Ruta crítica de red e I/O asíncrono (NIC → Kernel NT → Tokio → Axum)

En su plataforma objetivo principal (**Windows 10 x64 22H2**, toolchain `x86_64-pc-windows-msvc`), la pila de red y planificación de Linda interactúa con el hardware y el kernel NT del modo siguiente:

```mermaid
flowchart LR
    NIC[NIC DMA Ring Buffer] --> AFD[AFD.sys / Winsock2]
    AFD --> IOCP[NT Kernel IOCP\nCreateIoCompletionPort]
    IOCP --> Tokio[Tokio Multi-Thread Runtime\nWork-Stealing Deques]
    Tokio --> Tower[Capas Tower: Exchange -> Metrics -> CORS -> JWT/RBAC]
    Tower --> Handler[Controller Handler + ValidatedJson]
    Handler --> Cache[Cache RwLock + Singleflight]
    Cache --> Pool[Database Connection Pool]
    Pool --> Storage[NTFS / TCP Socket BD]
```

1. **Multiplexación I/O**: A diferencia de Linux (`epoll`/`io_uring`, modelo *readiness*), Tokio sobre Windows 10 delega en **IOCP (*I/O Completion Ports*)** mediante `mio`/Winsock2 (`WSARecv`/`WSASend` solapados). Cada paquete completado despierta un hilo trabajador del pool `rt-multi-thread` de Tokio (dimensionado por defecto al número de núcleos lógicos expuestos por ACPI/APIC al procesador).
2. **Coherencia de caché L1/L2/L3 y sincronización SMP**:
   - El contenedor `ApplicationContext`, `MetricsRegistry`, `Cache` y `ExchangeRecorder` emplean `parking_lot::RwLock`/`Mutex` (basados en *futex* de espacio de usuario / `WaitOnAddress` en Windows 8+ / Windows 10), evitando llamadas innecesarias a `NtWaitForKeyedEvent` en ausencia de contención y eliminando el envenenamiento de candados (*lock poisoning*).
   - Sin embargo, el uso repetido de un único candado por estructura de colección o la ordenación atómica laxa requiere atención cuidadosa en procesadores multinúcleo modernos.
3. **Subsistema de almacenamiento NTFS y filtros de kernel en Windows 10**:
   - En Windows 10, cada operación `CreateFileW` / `ReadFile` atraviesa la pila de minifiltros del gestor de filtros (`FltMgr.sys`), incluyendo el análisis en tiempo real de Microsoft Defender (`WdFilter.sys`) e indexadores. Abrir y leer cientos de archivos pequeños cada 500 ms penaliza drásticamente la latencia de I/O y la vida útil/cola NVMe frente a ext4/tmpfs en Linux, además de exponer condiciones de carrera por `ERROR_SHARING_VIOLATION` (`os error 32`).
4. **ABI y enlazador nativo MSVC**:
   - En Windows 10, los *build scripts* y el driver embebido de SQLite compilan código C con `cl.exe` y enlazan con `link.exe` contra `msvcrt.lib`, `vcruntime.lib` y `ucrt.lib` del Windows 10/11 SDK. Cualquier dependencia nativa que exija bibliotecas C propietarias externas (como OCI `oci.lib` de Oracle sin modo *thin* o SDKs no estándar) rompería la experiencia de compilación limpia documentada en `docs/windows.md`.

---

## 3. Auditoría de Cuellos de Botella

| ID | Ubicación | Descripción técnica e impacto hardware/OS | Severidad |
| --- | --- | --- | --- |
| **B-01** | `crates/linda-cli/src/dev.rs` (`source_signature`, `should_skip_directory`) | El *watcher* de `cargo linda run` recorre el árbol cada **500 ms**, abre y lee el contenido íntegro (`fs::read`) de cada archivo vigilado y no excluye directorios pesados como `node_modules`, `.agents`, `dist`, `.angular` o `coverage`. En Windows 10 NTFS con Defender activo, un monorepo fullstack provoca miles de syscalls `NtCreateFile`/`NtReadFile` por segundo y puede abortar el *watcher* si un editor o proceso auxiliar retiene temporalmente un bloqueo exclusivo (`os error 32`, `ERROR_SHARING_VIOLATION`). | **Alta** |
| **B-02** | el antiguo `main.rs` clínico (`seed_pets` y job `pet_inventory`) | Tanto la rutina de sembrado inicial (`seed_pets`) como el trabajo periódico `pet_inventory` invocan `repository.find_all().await?` cargando y deserializando **todas las filas de la tabla en memoria dinámica** únicamente para comprobar si existen registros, calcular el total (`.len()`) o hallar el mayor identificador, convirtiendo una consulta $O(1)$ (`SELECT COUNT(*)` / `SELECT COALESCE(MAX(id), 0)`) en $O(N)$ asignaciones de heap y tráfico de red/disco. | **Alta** |
| **B-03** | `crates/starters/linda-starter-data/src/{sqlx_support,postgres_support,mysql_support}.rs` | Los constructores `connect(url, max_connections)` configuran únicamente `max_connections`. Carecen de `min_connections` (precalentamiento TCP/TLS), `acquire_timeout` (evitar bloqueo indefinido de tareas Tokio ante saturación), `idle_timeout`, `max_lifetime` (reciclaje preventivo antes de cortes NAT/firewall corporativos frecuentes en Windows 10), `test_before_acquire`, y en SQLite sobre archivo no activan `PRAGMA journal_mode = WAL` ni `PRAGMA busy_timeout`, provocando errores `SQLITE_BUSY` inmediatos ante escrituras concurrentes en NTFS. | **Alta** |
| **B-04** | `crates/starters/linda-starter-data/src/repository.rs` | Los métodos por defecto del trait `Repository` (`count`, `find_page`, `delete_all`) materializan colecciones completas (`find_all`), y `InMemoryRepository` mantiene el candado de lectura/escritura durante clonaciones completas en paginación. | **Media** |

---

## 4. Deudas Técnicas y Puntos de Acoplamiento Innecesarios

### D-01: Monolitos de código (*God Files*) y ausencia de separación de capas en la referencia
- el antiguo `main.rs` clínico concentra **1 914 líneas en un único archivo**, mezclando entidades de dominio (`Pet`), DTOs HTTP (`NewPet`, `PetPatch`), lógica de casos de uso (`PetService`, `reserve_next_pet_id`), persistencia relacional SQLite (`impl SqliteRecord<i64> for Pet`), autoconfiguración (`AuditTrailAutoConfiguration`), tareas programadas, controladores Axum (`PetController`) y el *Composition Root*.
- Esto infringe directamente el **Principio de Responsabilidad Única (SRP)** y las fronteras concéntricas de **Clean Architecture**: el modelo `Pet` reside en el mismo módulo que Axum y SQLx, impidiendo reutilizar o verificar el dominio de forma aislada.

### D-02: Carencia de primitivas explícitas de Clean Architecture en el núcleo del framework
- `linda-core` provee IoC, configuración, eventos y observabilidad excelentes, pero **carece de abstracciones arquitectónicas explícitas** para guiar proyectos empresariales:
  - No existe una taxonomía canónica de errores de dominio/aplicación (`DomainError`, `DomainErrorKind`) independiente de HTTP (`axum::http::StatusCode`) y de infraestructura (`sqlx::Error` / `RepositoryError`), obligando a los controladores a mapear manualmente `RepositoryError -> StatusCode::INTERNAL_SERVER_ERROR` perdiendo semántica de negocio (`NotFound`, `Conflict`, `InvariantViolation`, `Concurrency`, `Validation`).
  - No existen contratos formales para objetos de valor (`ValueObject`), identificadores fuertemente tipados (`EntityId<T>`), raíces de agregado con captura de eventos de dominio (`AggregateEnvelope`), contexto de ejecución distribuida (`ExecutionContext` con `correlation_id`, actor y *deadline*) ni casos de uso (`UseCase` / `AsyncUseCase`) y puertos de reloj/eventos (`Clock`, `DomainEventSink`).

### D-03: Acoplamiento al motor de base de datos y cobertura incompleta de motores empresariales
- `SqliteDatabase`, `PostgresDatabase` y `MySqlDatabase` son tipos aislados sin un contrato común (`DatabaseBackend` / `AnyDatabase`), sin configuración unificada de pool (`DatabasePoolConfig`) y **sin un Query Builder agnóstico** capaz de emitir SQL parametrizado seguro para múltiples dialectos.
- El framework carece por completo de conectividad nativa, repositorios, sondas de salud Actuator, soporte en `#[transactional]`, plantillas de migración y contenedores de desarrollo para:
  - **MariaDB** (esquema `mariadb://`, particularidades de sesión e integración explícita diferenciada).
  - **Microsoft SQL Server (MSSQL)** (protocolo TDS / T-SQL, parámetros `@P1`, cotizado `[ident]`, paginación `OFFSET ... ROWS FETCH NEXT`, `MERGE INTO` transaccional, autenticación integrada de Windows 10).
  - **Oracle SQL** (protocolo TNS, parámetros `:1`, `SELECT 1 FROM DUAL`, `MERGE INTO ... USING DUAL`, `OFFSET ... FETCH NEXT`) e integración directa con **DBeaver** (`.dbeaver/data-sources.json`) para administración visual multiplataforma en Windows 10.

### D-04: Limitaciones del CLI / Instalador (`cargo-linda`) y ausencia de entorno `.agents`
- `cargo linda new` genera proyectos planos en un solo `src/main.rs`, sin opción de inicializar la estructura completa de **Clean Architecture** (`domain/`, `application/`, `infrastructure/`, `presentation/`), ni generación directa de `.env` operativo y perfiles DBeaver para los motores empresariales.
- `cargo linda migrate run` (`crates/linda-cli/src/migration.rs`) delega exclusivamente en el binario externo `sqlx` sin leer `application.toml`, `.env` ni `LINDA_DATABASE_URL`, y no contempla dialectos MSSQL ni Oracle.
- No existe un subcomando de diagnóstico integral del entorno (`cargo linda doctor`) orientado a Windows 10 ni una carpeta `.agents` en la raíz con herramientas **MCP (Model Context Protocol)**, manuales técnicos y base de datos de grafos indexada del código fuente.

---

## 5. Vulnerabilidades y Riesgos de Seguridad Identificados

| ID | Severidad | Hallazgo | Mitigación requerida (Fases 2 y 3) |
| --- | --- | --- | --- |
| **V-01** | **Alta** | **Exposición de credenciales de base de datos en `/actuator/startup`**: en el antiguo `main.rs` clínico (paso `database` del `StartupRecorder`), se registra `.with_detail("url", database_url.clone())` sin redactar usuario ni contraseña. Si el despliegue configura `LINDA_DATABASE_URL="postgres://admin:S3cr3t@host:5432/db"`, cualquiera con acceso a `GET /actuator/startup` lee la contraseña en texto claro, a diferencia de `/actuator/env` y `/actuator/configprops` que sí enmascaran secretos. | Implementar `redact_database_url` y `RedactedDatabaseUrl` en el núcleo/capa de datos (enmascarando tanto `scheme://user:pass@host` como cadenas `Password=...;Pwd=...;` de MSSQL/Oracle) y aplicarlo sistemáticamente en diagnósticos, `Debug` y `StartupRecorder`. |
| **V-02** | **Media** | **Ordenación de memoria `Ordering::Relaxed` en generador de IDs CAS**: `reserve_next_pet_id` usa `Ordering::Relaxed` tanto para éxito como para fallo en `compare_exchange_weak`. Aunque opera sobre un único entero atómico, en arquitecturas débilmente ordenadas (ARM64 Windows/Linux) debe emplearse `Ordering::AcqRel` / `Ordering::Acquire` cuando la reserva de identidad coordina estado compartido posterior. | Estandarizar generadores secuenciales con `Ordering::AcqRel` y `Ordering::Acquire`. |
| **V-03** | **Media** | **Superficie de inyección SQL en construcción dinámica multi-dialecto**: al extender la capa de datos a 6 motores con distintas reglas de cotizado (`"id"`, `` `id` ``, `[id]`) y límites de longitud (63, 64, 128 bytes), concatenar nombres de columna, tabla u `ORDER BY` sin validación léxica estricta abriría vectores de inyección SQL de segundo orden. | Construir un `QueryBuilder` tipado que valide cada identificador contra una gramática ASCII estricta por dialecto y vincule todos los valores exclusivamente mediante parámetros preparados. |
| **V-04** | **Baja** | **Validación de reclamaciones temporales adicionales en JWT (`iat` / emisor opcional)**: `TokenService` valida `exp` y exige secretos HS256 de $\ge 32$ bytes (buena práctica), pero `Claims` no registra instante de emisión (`iat`) para auditoría y revocación temporal por ventana. | Incorporar soporte retrocompatible (`#[serde(default)]`) para `iat` en `Claims` sin romper consumidores actuales. |

---

## 6. Hoja de Ruta de Transformación (Fases 2 a 5)

1. **Fase 2 — Refactorización y Arquitectura Limpia**:
   - Introducir el módulo `linda_core::architecture` con contratos SOLID y Clean Architecture (`DomainError`, `EntityId`, `ValueObject`, `AggregateEnvelope`, `ExecutionContext`, `UseCase`, `AsyncUseCase`, `Clock`, `DomainEventSink`) y puente HTTP RFC 9457.
   - Incorporar `redact_database_url` en `linda-core` y corregir **V-01**, **V-02**, **B-01** y **B-02**.
   - Refactorizar el ejemplo clínico retirado desde un archivo único de 1 914 líneas hacia capas estrictas `domain`, `application`, `infrastructure` y `presentation`.
2. **Fase 3 — Capa de Conectividad de Bases de Datos Agnóstica**:
   - Implementar `SqlDialect`, `QueryBuilder` multi-motor parametrizado, `DatabasePoolConfig` consciente del hardware/OS (`ManagedPool` + tuning SQLite WAL en Windows 10), `AgnosticMigrator` con verificación de integridad SHA-256, `AnyDatabase`, adaptadores nativos para **PostgreSQL, MySQL, MariaDB, Microsoft SQL Server (MSSQL) y Oracle SQL**, soporte en `#[transactional]`, sondas Actuator y generador de fuentes de datos **DBeaver**.
3. **Fase 4 — Instalador y CLI (`cargo-linda` + Windows 10)**:
   - Extender `cargo linda new`, `cargo linda init`, `cargo linda ui`, `cargo linda migrate` y añadir `cargo linda doctor` para inicializar proyectos Clean Architecture con cualquiera de los motores soportados, `.env` listo para usar y configuración DBeaver, acompañado de scripts PowerShell validados para Windows 10.
4. **Fase 5 — Entorno Operativo de Agentes (`.agents`)**:
   - Desplegar servidor MCP funcional (`linda-mcp-server`), configuraciones de herramientas MCP open-source multiplataforma, plugins/addons de verificación arquitectónica, manuales técnicos exhaustivos y base de datos local de grafos del código fuente indexada y consultable.
