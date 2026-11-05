# Manual Técnico 01 — Arquitectura Limpia (Clean Architecture) y Principios SOLID en Linda Framework

## 1. Regla de Dependencia Concéntrica

Todo servicio construido sobre **Linda Framework** (`cargo linda new <nombre> --architecture clean`) organiza sus responsabilidades en cuatro anillos concéntricos con dirección estricta de dependencias **hacia adentro**:

```text
[ Presentation (HTTP / REST / DTOs / RFC 9457) ] ──┐
                                                   ├──► [ Application (Use Cases) ] ──► [ Domain (Entities & Ports) ]
[ Infrastructure (SQL Pools / Adapters / Bus) ] ───┘
```

| Capa | Directorio | Qué contiene | Qué tiene **prohibido** importar |
| --- | --- | --- | --- |
| **Domain** | `src/domain/` | Entidades puras, `EntityId<T>`, `ValueObject`, `AggregateEnvelope<A>`, `DomainError`, eventos de dominio y puertos abstractos (`RepositoryHandle<E, ID>`, `DomainEventPort`, `Clock`). | `axum`, `sqlx`, `tokio::net`, `linda::web`, `crate::application`, `crate::infrastructure`, `crate::presentation`. |
| **Application (Use Cases)** | `src/application/` | Casos de uso (`UseCase`, `AsyncUseCase`, componentes `#[component]` con `#[inject]`), comandos inmutables, `ExecutionContext` y `SequenceGenerator`. | `axum`, `sqlx`, `linda::web`, `crate::infrastructure`, `crate::presentation`. |
| **Infrastructure** | `src/infrastructure/` | `DatabasePoolConfig`, adaptadores nativos (`SqliteRepository`, `PostgresJsonRepository`, `MySqlJsonRepository`, `MariaDbJsonRepository`, `MssqlJsonRepository`, `OracleJsonRepository`), migraciones SQL (`MigrationPlan`) y `EventBusPortAdapter`. | `crate::presentation` (controladores o DTOs HTTP). |
| **Presentation** | `src/presentation/` | DTOs con `#[derive(linda::Validate)]`, `ValidatedJson<T>`, controladores `#[rest_controller]` y conversión determinista `DomainError -> ApiError` (Problem Details RFC 9457). | Detalles internos de drivers SQL (`sqlx::*`, cursores o tablas físicas). |

---

## 2. Aplicación Práctica de SOLID en Rust

1. **SRP (Single Responsibility Principle)**:
   - Las entidades validan invariantes de negocio (`Item::try_new`), los casos de uso coordinan transacciones y eventos, los adaptadores ejecutan SQL parametrizado y los controladores traducen HTTP/JSON.
2. **OCP (Open/Closed Principle)**:
   - Nuevos motores SQL o cachés se incorporan implementando `Repository<T, ID>` o `AutoConfiguration` sin alterar la lógica de casos de uso.
3. **LSP (Liskov Substitution Principle)**:
   - `InMemoryRepository`, `SqliteRepository`, `PostgresJsonRepository`, `MySqlJsonRepository`, `MariaDbJsonRepository`, `MssqlJsonRepository` y `OracleJsonRepository` cumplen idéntica semántica CRUD, paginación (`PageRequest`/`Page`) y propagación de `RepositoryError`.
4. **ISP (Interface Segregation Principle)**:
   - Contratos granulares en `linda_core::architecture`: `Clock`, `DomainEventPort`, `UseCase`, `AsyncUseCase` y `ValueObject`.
5. **DIP (Dependency Inversion Principle)**:
   - Los casos de uso reciben `Arc<RepositoryHandle<T, ID>>` y `Arc<EventBus>` desde `ApplicationContext` en `src/main.rs` (*Composition Root*).

---

## 3. Manejo Robusto de Errores y Seguridad de Credenciales

- **`DomainError`** clasifica fallos semánticos (`Validation`, `NotFound`, `Conflict`, `Unauthorized`, `Forbidden`, `PreconditionFailed`, `Infrastructure`) preservando códigos máquina (`code`) y errores por campo (`FieldIssue`) sin filtrar trazas SQL internas al cliente HTTP.
- **`From<RepositoryError> for DomainError`** y **`From<DomainError> for ApiError`** conectan automáticamente las capas produciendo respuestas estándar `application/problem+json` (RFC 9457).
- **`linda_core::redact_connection_url`** redacta contraseñas en URIs (`postgres://`, `mysql://`, `mariadb://`, `mssql://`, `oracle://`), URLs JDBC y cadenas ADO.NET (`Password=...;Pwd=...`) antes de escribir logs o diagnósticos.
