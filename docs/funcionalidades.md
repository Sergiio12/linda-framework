# Manual funcional y alcance

## Qué es Linda

Linda es una base de framework para implementar **servicios backend en Rust**. Combina un contenedor IoC ligero, macros de conveniencia, configuración por perfiles, endpoints Axum, un contrato de persistencia y starters opcionales para seguridad, operación y pruebas. Está inspirada en convenciones de Spring, pero conserva el registro explícito y las limitaciones de compilación/reflexión de Rust.

Linda sigue siendo un framework de backend: no compila ni sirve Angular ni administra automáticamente el ciclo de vida de usuarios, una base de datos de identidad o infraestructura de despliegue. El repositorio sí incluye una aplicación fullstack de referencia (`examples/petclinic-angular` + `examples/petclinic-rust`), integrada mediante HTTP/JSON; consulta [Integración con Angular](angular-integration.md).

## Qué puede construir una aplicación

- APIs HTTP JSON usando Axum, extractores y handlers/controller impls.
- Servicios organizados como componentes con dependencias explícitas.
- Configuraciones que registran factories como beans con dependencias nombradas.
- Configuración tipada con `#[configuration_properties]`: prefijos anidados, `Option`, listas separadas por comas y errores con la clave completa.
- Acceso a datos detrás de `Repository<T, Id>` y adapters con `RepositoryHandle`.
- Persistencia SQLite embebida y conectividad SQLx a servidores PostgreSQL/MySQL locales o remotos.
- Autenticación de bearer JWT, autorización RBAC, hashing Argon2 y helpers OAuth2 PKCE.
- Endpoints de health, readiness/liveness, métricas Prometheus etiquetadas e introspección de beans, configuración enlazada, entorno, eventos y trabajos programados.
- Eventos de aplicación tipados: bus compartido en el contexto, eventos de ciclo de vida y macro `#[event_listener]`.
- Tareas programadas con `#[scheduled]` o registradas por closure, con periodo fijo o expresión cron de cinco/seis campos (`L`, `?`, rangos, pasos, listas y nombres) en UTC o en un huso fijo (`zone = "+02:00"`), próxima ocurrencia calculada, contadores y cancelación ligados al ciclo de vida del contexto. Un trabajo de calendario espera su primer instante en lugar de ejecutarse al arrancar, una ejecución que falla puede reintentarse con espera creciente (`retry`, `backoff`, `backoff_multiplier`) y cada intento puede acotarse con un límite de tiempo (`timeout`), que corta el intento y lo cuenta como fallo. El planificador se controla en caliente desde el código o por HTTP: `pause`, `resume` y `run_now` dejan un trabajo en pausa sin perder sus contadores, lo devuelven a su cadencia o lo ejecutan una vez fuera de ella, y un trabajo puede registrarse ya aparcado (`with_paused`, `paused = true`, `scheduling.jobs.<nombre>.paused`). Cada trabajo guarda las últimas ocho ejecuciones —instante, duración y error— y publica si tiene una en curso.
- Beans condicionales por perfil con `#[profile]` y `register_*_if_profile`, además de condiciones de propiedad y de componente en `linda-autoconfigure`.
- Autoconfiguraciones con `AutoConfiguration` + `apply` y un informe de condiciones (`/actuator/conditions`) que explica cada decisión; `linda-autoconfigure` incluye `CacheAutoConfiguration`, `LoggingAutoConfiguration` y `MetricsAutoConfiguration`, y `standard()`/`apply_all` aplican el conjunto.
- Logging con niveles por target y herencia jerárquica, configurable por `logging.level.*` y cambiable en runtime desde `/actuator/loggers`, más el registro en archivo con rotación por tamaño (`logging.file.*`).
- Planificador configurable desde el entorno: `scheduling.enabled`, `scheduling.drain-timeout` y una tabla `scheduling.jobs.<nombre>.*` que reprograma, retrasa, cambia de huso o cancela cada trabajo sin recompilar, aplicada al arrancar y tras cada recarga. Reprogramación en marcha con `reschedule`/`reschedule_cron`/`reschedule_cron_in`, apagado ordenado con drenaje de las ejecuciones en curso.
- `/actuator/jobs` publica cada trabajo con su cadencia (`fixedRate`/`fixedDelay`/`cron`), el huso del calendario (`zone`), si la cadencia la movió configuración (`overridden`), la política de reintentos en vigor (`maxAttempts`/`backoffMillis`/`backoffMultiplier`), el límite de cada intento (`timeoutMillis`), la próxima ejecución y el último fallo; `POST /actuator/jobs/{name}/{run,pause,resume}` controla un trabajo sin reiniciar el proceso.
- Caché en memoria por nombre (`CacheManager`/`Cache<V>`) con TTL, capacidad, LRU, vuelo único (`sync`) para que los fallos simultáneos de una clave calculen una vez, estadísticas de aciertos, configuración tipada por la tabla `[cache]` (`CacheProperties`, con overrides por nombre en `[cache.names.<nombre>]`) y arranque automático con `CacheAutoConfiguration`.
- Recarga de configuración en caliente, a petición (`POST /actuator/refresh`) o vigilando los archivos con `configuration.refresh-interval`.
- Línea de tiempo del arranque (`StartupRecorder` + `/actuator/startup`) con la duración de cada paso, el total grabado y los detalles de cada uno.
- Mapa de rutas (`Mappings` + `/actuator/mappings`): todas las rutas que el servidor responde —las de la aplicación y las del Actuator— con sus métodos, agrupadas por ruta exacta y publicador, con las filas del framework derivadas de `ACTUATOR_ENDPOINTS` (lo apagado no aparece), filtro `?origin=application|actuator` y `routesByOrigin` siempre completo.
- Índice de endpoints en la raíz del base-path (`/actuator`) con id, ruta, métodos, descripción y si están activos, más exposición selectiva `management.endpoints.web.*` (base-path, include/exclude con comodín) con forma de Spring Boot.
- Registro acotado de las peticiones servidas (`Actuator::with_exchange_recording` + `record_exchanges`), consultable en `/actuator/httpexchanges` con la forma de Spring Boot, contadores de descartes y errores, y cabeceras con credenciales enmascaradas.
- Tests HTTP en proceso y mocks de repositorio.
- Validación de payloads JSON en el límite HTTP con errores estructurados RFC 9457.
- Clientes web independientes, incluido Angular, a través de contratos HTTP.

## Matriz de starters

| Starter | Qué añade | Qué no hace automáticamente |
| --- | --- | --- |
| `web` | Axum, builder `WebApplication`, controllers/macros, metadata OpenAPI. | No infiere todos los schemas, no genera cliente TypeScript y no registra controllers sin código de arranque. |
| `data` | `Entity`, `Repository`, `InMemoryRepository`, `RepositoryHandle`. | El almacenamiento en memoria no persiste entre ejecuciones y el orden de `HashMap` no es un contrato estable. |
| `data-sqlx` | Pool SQLx SQLite y repositorios JSON/relacional, con migraciones. | No crea automáticamente esquemas relacionales ni persiste si se usa `sqlite::memory:`. |
| `data-postgres` | Pool SQLx PostgreSQL, ping, transacciones propias y del llamador, `#[transactional]`, migraciones y `PostgresJsonRepository<T, Id>`. | Incluye un adapter JSON de documentos; aún no mapea entidades a tablas relacionales propias. |
| `data-mysql` | Pool SQLx MySQL, ping, transacciones propias y del llamador, `#[transactional]`, migraciones y `MySqlJsonRepository<T, Id>`. | Incluye un adapter JSON de documentos; aún no mapea entidades a tablas relacionales propias. |
| `data-mariadb` | Pool SQLx MariaDB, ping, transacciones, `#[transactional]`, migraciones con `JSON_VALID` y `MariaDbJsonRepository<T, Id>`. | Igual que `data-mysql`: adapter JSON, sin mapeo relacional propio. |
| `data-mssql` | Pool SQLx SQL Server, ping, transacciones, `#[transactional]`, migraciones con `MERGE`/`ISJSON` y `MssqlJsonRepository<T, Id>`. | Igual: adapter JSON, sin mapeo relacional propio. |
| `data-oracle` | Pool SQLx Oracle, ping, transacciones, `#[transactional]`, migraciones con `MERGE USING DUAL` e `OracleJsonRepository<T, Id>`. | Igual: adapter JSON, sin mapeo relacional propio. |
| `security` | Middleware JWT, RBAC, Argon2, OAuth2 Authorization Code + PKCE y CORS allow-list. | No crea endpoints de registro/login, usuarios, sesiones servidoras ni política completa de refresh tokens. |
| `actuator` | Health (incluido el indicador `uptime`), grupos de salud configurables con `management.endpoint.health.group.*` —liveness y readiness entre ellos—, info con sección `spring`, beans, configprops, env, events, jobs, loggers, caches y el registro de intercambios HTTP, índice de endpoints con exposición selectiva, línea de tiempo del arranque, métricas JSON por series con `?tag=clave:valor`, endpoint Prometheus con `_created` y etiquetas, y un `MetricsRegistry` compartido con el contexto. | No protege endpoints ni instala automáticamente métricas HTTP en un router; env/configprops exponen valores (enmascaran credenciales evidentes) y el registro de intercambios es opt-in. |
| `actuator-sqlx` | Actuator más SQLite y health check `SELECT 1`. | No incluye PostgreSQL/MySQL. |
| `actuator-postgres` | Actuator, pool PostgreSQL y health check. | Requiere un servidor PostgreSQL accesible al arrancar. |
| `actuator-mysql` | Actuator, pool MySQL y health check. | Requiere un servidor MySQL accesible al arrancar. |
| `actuator-mariadb` | Actuator, pool MariaDB y health check. | Requiere un servidor MariaDB accesible al arrancar. |
| `actuator-mssql` | Actuator, pool SQL Server y health check. | Requiere un servidor SQL Server accesible al arrancar. |
| `actuator-oracle` | Actuator, pool Oracle y health check. | Requiere un servidor Oracle accesible al arrancar. |
| `validation` | Derive `Validate`, extractor `ValidatedJson` y respuestas RFC 9457. Implica `web`. | No hace reglas entre campos, sanitización ni validación RFC completa de correo. |
| `test` | TestContext, TestClient, macros de test y MockRepository. | No es un generador de mocks universal ni sustituye tests con infraestructura real. |

La opción `all` de la fachada incluye `web`, `data`, `security`, `actuator`, `validation` y `test`, pero no incluye los drivers SQL opcionales: `data-sqlx`, `data-postgres`, `data-mysql`, `data-mariadb`, `data-mssql`, `data-oracle` ni sus variantes de Actuator.

## Flujo funcional de arranque

Una app generada carga propiedades de `application.toml` y perfiles, construye un contexto, crea sus adapters/servicios/controllers, registra beans y llama `ApplicationContext::start()`. Después combina el router de API con los endpoints operativos y sirve el router. El arranque es código Rust visible, no escaneo automático.

La CLI crea una app de ejemplo para cada combinación de starters (los proyectos con actuator arrancan con las auto-configuraciones estándar y la tabla `[cache]` ya puesta): `data` guarda/lee un registro en memoria; `data-sqlx` crea una migración y un `SqliteRepository`; `data-postgres`/`data-mysql`/`data-mariadb`/`data-mssql`/`data-oracle` conectan, migran, guardan y leen un registro con el repository JSON del motor dentro de un método `#[transactional]`; `actuator-*` añade el health check correspondiente. Los motores de servidor generan también `compose.yaml` para desarrollo local y aceptan servidores externos mediante `LINDA_DATABASE_URL`. `validation` habilita el extractor sin generar un modelo de negocio; `test` genera un test de ruta. Seleccionar `security` activa la feature pero no instala auth middleware ni crea login en `main.rs`.

## Escenarios adecuados hoy

- Aprendizaje y prototipos de arquitectura backend en Rust.
- MVPs y servicios conectados a SQLite, PostgreSQL o MySQL; para PostgreSQL/MySQL deben configurarse por separado credenciales, TLS, backups y disponibilidad.
- Aplicaciones Angular separadas que consumen endpoints Linda mediante HTTP/JSON.
- Tests rápidos de componentes, repositorios y rutas con doubles en proceso.

## Lo que debe evaluarse antes de producción

1. **Madurez:** paquete `0.1.0`; no existe promesa de estabilidad ni guía de migración entre versiones.
2. **Persistencia:** SQLite incluye repositories JSON y relacional; PostgreSQL/MySQL incluyen repositories JSON de documentos, pero no mapeo relacional columnado ni ORM. Para modelos con relaciones e índices de dominio, se usa SQLx directo y se administran las migraciones.
3. **Identidad:** la app debe diseñar almacenamiento de usuarios, login, sesiones, expiración/renovación y revocación de credenciales.
4. **Contrato HTTP:** varios schemas OpenAPI son manuales; se debe mantener el contrato y cubrir errores/validación.
5. **Operación:** proteger métricas/health según el entorno, configurar TLS/proxy, secretos, logging, backups y alertas.
6. **Verificación:** ejecutar Rust tests, Clippy y macros en un entorno con toolchain; exigir CI verde antes de un release.
7. **Pruebas de carga y seguridad:** los starters no sustituyen threat modeling, rate limiting, auditoría ni pruebas de despliegue.

## Semántica importante para el usuario

- El `Repository` por defecto puede cargar toda la tabla en memoria y hacer varias llamadas; los adapters SQLx incluidos optimizan las operaciones calientes y los lotes, pero los defaults siguen costando una consulta por elemento.
- El `find_all` de `InMemoryRepository` itera `HashMap`: no asumas orden determinista.
- La política RBAC es de **cualquier rol** (OR). Una política vacía deniega.
- `pre_authorize` no verifica tokens por sí sola; requiere que middleware ponga `Claims` en request extensions.
- CORS no es autorización; restringe lo que los navegadores permiten leer desde otros orígenes.
- `OpenApiOperation::bearer_auth()` documenta bearer JWT pero no instala un guard/middleware.
- `Validate::email` es una comprobación estructural acotada, no verificación de dominio ni de entrega; valida solo reglas de campo, no invariantes entre varios campos.
- `ValidatedJson<T>` responde 422 para constraints; no infiere schemas OpenAPI ni conserva el valor rechazado en errores.
- Los datos del adapter `sqlite::memory:` se pierden al terminar el proceso.
