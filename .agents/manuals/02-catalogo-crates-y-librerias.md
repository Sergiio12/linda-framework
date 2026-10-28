# Manual Técnico 02 — Catálogo de Crates y Librerías del Ecosistema Linda

## 1. Mapa de Crates del Workspace (`Cargo.toml` — Rust 1.88+)

| Crate | Rol Arquitectónico | Módulos y Tipos Clave |
| --- | --- | --- |
| `linda-core` | Núcleo libre de transporte HTTP/SQL | `ApplicationContext`, `Environment`, `ConfigurationProperties`, `EventBus`, `CacheManager`, `LogRegistry`, `MetricsRegistry`, `TaskScheduler`, `StartupRecorder`, `qr`, `architecture` (`DomainError`, `EntityId`, `ValueObject`, `AggregateEnvelope`, `ExecutionContext`, `UseCase`, `AsyncUseCase`, `SequenceGenerator`, `redact_connection_url`). |
| `linda-macros` | Macros procedurales de componentes, rutas y transacciones | `#[linda_application]`, `#[component]`, `#[rest_controller]`, `#[configuration_properties]`, `#[scheduled]`, `#[profile]`, `#[transactional]` (soporta los 6 motores SQL), `#[derive(Repository)]`, `#[derive(Validate)]`. |
| `linda-autoconfigure` | Motor condicional de auto-configuración | `Condition`, `AutoConfiguration`, `OnPropertyCondition`, `OnProfileCondition`, `OnMissingBeanCondition`, `CacheAutoConfiguration`, `LoggingAutoConfiguration`, `MetricsAutoConfiguration`. |
| `linda-autoconfigure-macros` | Macros de auto-configuración condicional | `#[conditional_on_property]`, `#[conditional_on_profile]`, `#[conditional_on_missing_bean]`. |
| `linda-starter-web` | Servidor HTTP/REST sobre Axum + Tower | `WebApplication`, `Router`, `Json`, `ApiError`, `ProblemDetails` (RFC 9457), `GracefulShutdown`. |
| `linda-starter-validation` | Validación declarativa de entrada | `Validate`, `ValidationErrors`, `ValidatedJson<T>`, puente bidireccional con `DomainError`. |
| `linda-starter-data` | Capa agnóstica de datos y 6 motores SQL | `Repository<T, ID>`, `RepositoryHandle`, `InMemoryRepository`, `SqlDialect`, `QueryBuilder`, `DatabasePoolConfig`, `PoolTelemetry`, `MigrationPlan`, `DbeaverDataSource`, `AnyDatabase`, `SqliteDatabase`, `PostgresDatabase`, `MySqlDatabase`, `MariaDbDatabase`, `MssqlDatabase`, `OracleDatabase`. |
| `linda-starter-security` | Autenticación y autorización | `JwtService`, `Claims` (`issued_at_Metadata`), `PasswordHasher` (Argon2), `OAuth2Pkce`, `RoleGuard`, `CorsPolicy`. |
| `linda-starter-actuator` | Observabilidad y operación en producción | `Actuator`, `/actuator/{health,info,metrics,prometheus,env,configprops,beans,conditions,loggers,logfile,caches,jobs,startup,mappings,httpexchanges}` y `HealthCheck` para los 6 motores SQL. |
| `linda-starter-test` | Pruebas de integración en proceso | `TestClient`, `MockRepository`, `#[linda_web_test]`, aserciones de respuesta sin abrir sockets de red. |
| `linda` | Fachada unificada para aplicaciones | Reexporta starters según features (`web`, `data`, `data-{sqlx,postgres,mysql,mariadb,mssql,oracle}`, `security`, `validation`, `actuator*`, `test`, `all`). |
| `linda-cli` (`cargo-linda`) | Instalador, generador Clean Architecture y diagnóstico | `new`, `init`, `doctor`, `ui` (Linda Initializr), `run` (hot-reload + `.env` + QR), `config`, `migrate <add|status|run>`. |

---

## 2. Dependencias Base de Código Abierto

- **Runtime asíncrono**: `tokio` 1.x (multi-thread work-stealing, timers y señales `ctrl_c` en Windows 10 y Unix).
- **HTTP y Middleware**: `axum` 0.7 + `tower` + `http` 1.x (tipado fuerte de extractores y cero reflexión en caliente).
- **Serialización**: `serde` + `serde_json` + `toml` (configuración tipada y persistencia documental JSONB/NVARCHAR/CLOB).
- **Conectividad SQL**: `sqlx` 0.8 (`runtime-tokio-rustls`, TLS puro en Rust sin dependencia de OpenSSL del sistema en Windows 10) + capa nativa multi-dialecto de `linda-starter-data`.
- **Seguridad**: `jsonwebtoken`, `argon2`, `sha2`, `rand` (criptografía auditada en Rust puro).
