# Datos, repositorios y transacciones

## Contrato `Repository<T, Id>`

`linda-starter-data` define una interfaz asíncrona independiente del motor. `T` debe ser `Send + Sync`; el adaptador concreto puede imponer límites adicionales. `Entity<Id>` expone la clave mediante `id()`.

| Método | Semántica |
| --- | --- |
| `find_by_id(&id)` | Entidad opcional por clave. |
| `exists_by_id(&id)` | Existencia; el default carga `find_by_id`, los adapters SQLx consultan la clave sin decodificar la entidad. |
| `exists_all_by_id(ids)` | Un booleano por ID, en el orden solicitado; los faltantes son `false`, los repetidos también producen resultados repetidos. |
| `exists_any_by_id(ids)` | `true` si algún ID existe; lista vacía `false`; el default evalúa en orden y corta al primer match. |
| `find_all()` | Todos los elementos; el orden depende del adapter. |
| `find_all_by_id(ids)` | Elementos encontrados en el orden solicitado; omite faltantes y repeticiones de ID conservan repeticiones de resultado. |
| `count()` | Cantidad de elementos. |
| `find_page(PageRequest)` | Página, total, offset, limit e indicadores de página anterior/siguiente. |
| `save(entity)` | Inserta o reemplaza, según adapter. |
| `save_all(entities)` | Guarda varios elementos; los defaults iteran `save` y pueden dejar escrituras parciales ante error. SQLite y los repositories JSON PostgreSQL/MySQL lo hacen transaccional y agrupan los upserts en lotes acotados; el adapter relacional SQLite valida todas las filas antes de escribir pero emite una sentencia por entidad. |
| `delete_by_id(&id)` | Elimina y devuelve si existía. |
| `delete_all()` | Elimina todo y devuelve el número eliminado. |
| `delete_all_by_id(ids)` | Elimina claves y cuenta solo eliminaciones reales; IDs repetidos/faltantes no incrementan el resultado. |

`RepositoryError` distingue `Storage(String)` y `NotFound(String)`; el contrato no convierte automáticamente todos los misses de búsqueda en error. `find_by_id` retorna `Ok(None)` cuando no encuentra una entidad.

Los defaults tienen coste intencionado: `count` y `find_page` pueden cargar toda la colección; lotes pueden convertirse en una llamada por elemento; `delete_all` puede iterar. Los adapters deben sobrescribirlos cuando necesiten operaciones eficientes o atomicidad.

## Adapter en memoria y sustitución del backend

`InMemoryRepository<T, Id>` usa `HashMap` protegido por `RwLock`; el ID necesita las cotas de hash/igualdad y clonación que requiere el mapa y el trait (`Eq + Hash + Clone`). Es útil en pruebas y ejemplos; no persiste. El orden de `find_all` no es una garantía, porque procede de la iteración de `HashMap`.

`RepositoryHandle<T, Id>` guarda `Arc<dyn Repository<T, Id>>`. Un servicio puede depender del mismo tipo de handle y recibir un repositorio de memoria, SQLite, PostgreSQL, MySQL o mock. La implementación reenvía métodos de lote/paginación al adapter para preservar optimizaciones. Las variantes PostgreSQL/MySQL incluidas almacenan documentos JSON; para esquemas relacionales de dominio se usa SQLx directamente.

```rust
#[derive(Clone, linda::Repository)]
struct Registro {
    id: i64,
    valor: String,
}

let repositorio = linda::data::InMemoryRepository::<Registro, i64>::new();
repositorio.save(Registro { id: 1, valor: "uno".into() }).await?;
```

El derive selecciona el campo `id`; `#[id]` permite otro campo. Para tuple structs, usa el primer campo por defecto o uno marcado `#[id]`. El tipo de ID debe implementar `Clone`; enum y unit structs no son compatibles.

## Pools SQLx, configuración y migraciones

Los drivers son opcionales y se compilan solo al activar su feature: `data-sqlx` para SQLite, `data-postgres` para PostgreSQL y `data-mysql` para MySQL. Los aliases de los crates starter son `linda-starter-data/sqlx` (SQLite), `linda-starter-data/postgres` y `linda-starter-data/mysql`. Todos usan SQLx con Tokio y Rustls.

`SqliteDatabase::connect(url, max_connections)` crea un pool; limita las URLs de base en memoria a una conexión persistente (cada conexión privada tendría una DB distinta), mientras que los archivos usan al menos una y hasta `max_connections` conexiones. Para desarrollo local persistente usa, por ejemplo, `sqlite://service.db?mode=rwc`; `sqlite::memory:` no conserva datos al cerrar la aplicación.

`PostgresDatabase::connect(url, max_connections)` y `MySqlDatabase::connect(url, max_connections)` conectan a servidores locales o remotos. El límite de conexiones se ajusta al menos a uno. Sus métodos `pool()`, `ping()`, `begin()`, `execute()`, `run_migrations(dir)` y `close()` tienen el mismo propósito que en SQLite; `from_pool(pool)` permite envolver un pool SQLx configurado por la aplicación. Guarda credenciales en el entorno/gestor de secretos, no en el código: Linda combina `database.url` con el override `LINDA_DATABASE_URL`.

```rust
use linda::data::{sqlx, PostgresDatabase};

let database_url = environment.get_or(
    "database.url",
    "postgres://user:password@db.example:5432/app",
);
let database = PostgresDatabase::connect(&database_url, 10).await?;
database.run_migrations("migrations").await?;
let _row = sqlx::query("SELECT 1").fetch_one(database.pool()).await?;
```

Para MySQL cambia el tipo a `MySqlDatabase` y usa un URL `mysql://...`; `linda::data::sqlx` expone la API SQLx correspondiente al driver habilitado. PostgreSQL y MySQL también incluyen `PostgresJsonRepository<T, Id>` y `MySqlJsonRepository<T, Id>`, adapters de documentos que implementan `Repository<T, Id>`. Aún no hay un adapter relacional column-mapped para esos motores; los esquemas relacionales se consultan con SQLx.

Las migraciones son propiedad de la aplicación y se aplican por el migrator de SQLx; ejecutarlas varias veces omite versiones ya aplicadas. Los starters de base de datos no inventan ni alteran esquemas relacionales implícitamente. Los adapters JSON son una excepción deliberada: crean su tabla key/payload al construir el repository.

## Repositories JSON para PostgreSQL y MySQL

Los features `postgres` y `mysql` activan también Serde y ofrecen `PostgresJsonRepository<T, Id>` y `MySqlJsonRepository<T, Id>`. Ambas implementan el mismo `Repository<T, Id>` que el adapter en memoria/SQLite y se pueden envolver en `RepositoryHandle`. Añade Serde a las dependencias de tu aplicación:

```toml
serde = { version = "1", features = ["derive"] }
```

```rust
use linda::data::{PostgresDatabase, PostgresJsonRepository, Repository};

#[derive(linda::Repository, serde::Serialize, serde::Deserialize)]
struct Account {
    id: i64,
    email: String,
}

let repository = PostgresJsonRepository::<Account, i64>::new(
    database.clone(),
    "accounts",
)
.await?;
repository
    .save(Account { id: 1, email: "ada@example.test".into() })
    .await?;
let account = repository.find_by_id(&1).await?;
```

Para MySQL usa `MySqlJsonRepository` con un `MySqlDatabase`. El constructor crea una tabla simple con clave primaria y payload JSON (`TEXT` en PostgreSQL, `LONGTEXT` en MySQL); no ejecuta migraciones ni es un ORM. Las columnas del payload no son indexables ni consultables directamente desde `Repository`; para filtros, joins, relaciones y constraints de dominio usa una tabla propia, migraciones y `linda::data::sqlx`.

Los nombres de tabla aceptan únicamente identificadores ASCII seguros: hasta 63 bytes en PostgreSQL (sin el prefijo reservado `pg_`) y 64 caracteres en MySQL. La representación `ToString` del ID debe ser estable y única, con un límite de 512 bytes; MySQL la guarda como clave binaria para conservar mayúsculas y bytes exactos. `find_all` y `find_page` ordenan por esa clave. `count` y paginación usan SQL; `save_all` y `delete_all_by_id` son transaccionales. Los repositories JSON PostgreSQL/MySQL optimizan `find_all_by_id`, `exists_all_by_id` y `exists_any_by_id` mediante consultas en lotes de hasta 500 IDs; conservan orden y duplicados donde corresponde. Su `save_all` agrupa upserts multi-fila en lotes del mismo tamaño, colapsando IDs repetidos dentro de un lote (gana el último payload) y manteniendo la transacción única; su `delete_all_by_id` emite `DELETE ... WHERE id IN (...)` por lote, de modo que IDs repetidos o ausentes no inflan el total. Los defaults no sobrescritos pueden hacer una consulta por ID.

## Adapters SQLx disponibles

### `SqliteJsonRepository<T, Id>`

- Requiere `Entity<Id> + Serialize + DeserializeOwned`.
- `new(database, table_name)` crea una tabla de documentos con `id TEXT PRIMARY KEY` y `payload TEXT`.
- Serializa el registro como JSON y la ID con `ToString`; esa representación debe ser estable y sin colisiones.
- El nombre de tabla se valida como identificador ASCII y se rechaza el prefijo reservado `sqlite_`.
- `find_all` y paginación ordenan la clave textual con `COLLATE BINARY`.
- Es apropiado para documentos simples; usa `SqliteDatabase::pool()` para joins/SQL específico.

### `PostgresJsonRepository<T, Id>` y `MySqlJsonRepository<T, Id>`

Los adapters externos implementan el contrato `Repository<T, Id>` y usan una tabla propia `id`/`payload` que se crea en `new`. La clave se obtiene de `Entity::id()` y el entity completo se serializa a JSON. PostgreSQL conserva una clave de texto con collation determinista; MySQL usa `VARBINARY(512)` para comparación exacta. Ambos imponen el máximo de 512 bytes sobre la ID para mantener la misma semántica. Están pensados para persistencia sencilla y tests; no mapean columnas de una entidad a campos SQL.

### `SqliteRepository<T, Id>` relacional

Implementa `Repository` sobre una tabla **existente**, cuya propiedad y esquema pertenecen a las migraciones de la aplicación. El tipo implementa `SqliteRecord<Id>`:

```rust
use linda::data::{SqliteRecord, SqliteRow, SqliteRowExt, SqliteValue, SqlxError};

#[derive(linda::Repository)]
struct Pet {
    id: i64,
    name: String,
    species: String,
}

impl SqliteRecord<i64> for Pet {
    const TABLE_NAME: &'static str = "pets";
    const COLUMNS: &'static [&'static str] = &["name", "species"];

    fn from_sqlite_row(row: SqliteRow) -> Result<Self, SqlxError> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            species: row.try_get("species")?,
        })
    }

    fn sqlite_values(&self) -> Vec<SqliteValue> {
        vec![self.name.clone().into(), self.species.clone().into()]
    }
}
```

`COLUMNS` y `sqlite_values()` deben tener idéntica longitud y orden. `ID_COLUMN` es `"id"` por defecto. `new(database)` valida los identificadores y el mapping, pero no crea la tabla. `SqliteValue` cubre `NULL`, entero signed, real, texto y blob, con conversiones habituales y `Option<T>`.

Los IDs relacionales también se envían mediante `ToString`; la representación tiene que ser estable y unívoca para los datos persistidos. Los nombres de tabla/columnas se restringen a identificadores ASCII seguros.

## Lotes, orden y paginación SQLite

Las consultas masivas de lectura/existencia y los borrados por ID se dividen en lotes de 400 IDs, por debajo del límite habitual de parámetros SQLite. Los adapters usan queries key-only para operaciones de existencia. `exists_any_by_id` evalúa chunks en orden y deja de consultar al encontrar uno con match. Las lecturas por ID preservan orden y duplicados a través de la posición solicitada, y `delete_all_by_id` emite un `DELETE ... WHERE id IN (...)` por lote, de modo que IDs repetidos o ausentes no inflan el total. El adapter JSON agrupa además `save_all` en `INSERT ... VALUES (...), (...) ON CONFLICT` por lote: dentro de un mismo enunciado los IDs repetidos terminan con el último payload escrito.

`PageRequest::new(offset, limit)` rechaza `limit == 0`; `Page` incluye `items`, `total`, `offset`, `limit`, `has_next()` y `has_previous()`. SQLite aplica `LIMIT/OFFSET` y ordena por clave; el adapter en memoria pagina el resultado del `find_all` del mapa.

## Atomicidad y transacciones

Los adapters SQLite hacen atómicos `save_all`, `delete_all`, `delete_all_by_id` y otras operaciones que necesitan más de una sentencia. Los adapters JSON PostgreSQL/MySQL también hacen atómicos `save_all` y `delete_all_by_id`. Los cuatro adapters SQLx exponen la misma superficie `*_in_transaction` (`find_by_id`, `find_all`, `find_all_by_id`, `exists_by_id`, `exists_all_by_id`, `exists_any_by_id`, `count`, `find_page`, `save`, `save_all`, `delete_by_id`, `delete_all`, `delete_all_by_id`) para combinar lecturas y escrituras en una transacción del llamador; el llamador es responsable de commit/rollback.

`#[transactional]` envuelve un método async de un `impl` con una transacción del motor elegido. El parámetro puede ser `&SqliteDatabase`, `&PostgresDatabase`, `&MySqlDatabase`, `&MariaDbDatabase`, `&MssqlDatabase` o `&OracleDatabase`; en los seis motores el cuerpo usa las operaciones `*_in_transaction` sobre el binding `transaction`:

```rust
impl PetService {
    #[transactional]
    async fn crear(
        &self,
        database: &PostgresDatabase,
        pet: Pet,
    ) -> Result<Pet, RepositoryError> {
        self.repository
            .save_in_transaction(&mut transaction, pet)
            .await
    }
}
```

El método debe retornar `Result<T, E>` con `E: From<linda::data::sqlx::Error>`; `RepositoryError` cumple esa conversión y además convierte el envoltorio `SqlxError` que devuelven los adapters, así que sirve como tipo de error sin código extra. La macro abre la transacción con el binding local `transaction`, commitea ante `Ok`, hace rollback ante `Err`; `#[transactional(transaction = "tx")]` renombra el binding. Dentro del método se deben usar las operaciones `*_in_transaction`, no los métodos ordinarios que vuelven a usar el pool. Los proyectos generados con `data-postgres`/`data-mysql` usan esta macro en su servicio de ejemplo.

## Capa agnóstica multi-motor, pooling optimizado y DBeaver (Fase 3)

Además de los repositorios tipados por motor, `linda-starter-data` incluye una capa agnóstica de alto rendimiento que unifica **SQLite**, **PostgreSQL**, **MySQL**, **MariaDB**, **Microsoft SQL Server (MSSQL)** y **Oracle Database**:

| Motor (`SqlDialect`) | Feature en `linda` | Adaptador / Repositorio | HealthCheck Actuator | Placeholders / Citas / UPSERT |
| :--- | :--- | :--- | :--- | :--- |
| `Sqlite` | `data-sqlx` | `SqliteDatabase`, `SqliteRepository`, `SqliteJsonRepository` | `SqliteHealthCheck` (`actuator-sqlx`) | `?`, `"id"`, `ON CONFLICT DO UPDATE` |
| `Postgres` | `data-postgres` | `PostgresDatabase`, `PostgresJsonRepository` | `PostgresHealthCheck` (`actuator-postgres`) | `$1`, `"id"`, `ON CONFLICT DO UPDATE` |
| `MySql` | `data-mysql` | `MySqlDatabase`, `MySqlJsonRepository` | `MySqlHealthCheck` (`actuator-mysql`) | `?`, `` `id` ``, `ON DUPLICATE KEY UPDATE VALUES()` |
| `MariaDb` | `data-mariadb` | `MariaDbDatabase`, `MariaDbJsonRepository` | `MariaDbHealthCheck` (`actuator-mariadb`) | `?`, `` `id` ``, `ON DUPLICATE KEY UPDATE VALUE()` + `JSON_VALID` |
| `Mssql` | `data-mssql` | `MssqlDatabase`, `MssqlJsonRepository` | `MssqlHealthCheck` (`actuator-mssql`) | `@P1`, `[id]`, `MERGE WITH (HOLDLOCK)` + `ISJSON` |
| `Oracle` | `data-oracle` | `OracleDatabase`, `OracleJsonRepository` | `OracleHealthCheck` (`actuator-oracle`) | `:1`, `"id"`, `MERGE USING DUAL` + `IS JSON` |

### `QueryBuilder` parametrizado multi-dialecto

`linda::data::QueryBuilder` construye sentencias `SELECT`, `INSERT` (incluyendo `INSERT ALL ... SELECT 1 FROM DUAL` en Oracle), `UPSERT`/`MERGE`, `UPDATE` y `DELETE` validando léxicamente cada identificador según el límite del motor (63 bytes en PostgreSQL, 64 en MySQL/MariaDB, 128 en SQLite/MSSQL/Oracle) y adaptando automáticamente la paginación (`LIMIT ... OFFSET ...` frente a `OFFSET ... ROWS FETCH NEXT ... ROWS ONLY` en T-SQL y Oracle 19c/23ai).

### `DatabasePoolConfig` optimizado para Windows 10

`DatabasePoolConfig::from_environment(&environment)` enlaza `database.url`, `database.max-connections`, `database.min-connections`, `database.acquire-timeout`, `database.idle-timeout`, `database.max-lifetime`, `database.test-before-acquire`, `database.sqlite-wal` y `database.sqlite-busy-timeout`:

- En **SQLite sobre NTFS (Windows 10)** activa por defecto `PRAGMA journal_mode = WAL`, `synchronous = NORMAL`, `foreign_keys = ON` y `busy_timeout = 5000` para evitar bloqueos `SQLITE_BUSY` entre lectores y escritores concurrentes.
- En **Microsoft SQL Server**, `MssqlConnectionConfig` admite tanto URIs (`mssql://`, `sqlserver://`) como cadenas ADO.NET/ODBC de Windows (`Server=tcp:WIN10\SQLEXPRESS,1433;Database=...;Integrated Security=SSPI;TrustServerCertificate=true;`), verificando endpoints TCP mediante paquetes `PRELOGIN` nativos de **TDS 7.4** con `TCP_NODELAY`.
- En **Oracle Database**, `OracleConnectionConfig` admite `oracle://`, `jdbc:oracle:thin:@//host:1521/FREEPDB1` y descriptores TNS `(DESCRIPTION=...)`, verificando el Listener mediante tramas **Oracle Net8 `NSPCN`**.
- `AnyDatabase::connect_with_config(&pool_config)` selecciona el motor en tiempo de ejecución a partir de `database.url` y entrega un `RepositoryHandle<T, Id>` uniforme.

### Motor de migraciones `MigrationPlan` y compatibilidad nativa con DBeaver

- `MigrationPlan` normaliza finales de línea CRLF (`\r\n` -> `\n`) antes de calcular el checksum FNV-1a de 64 bits, garantizando paridad exacta entre estaciones **Windows 10** (`core.autocrlf=true`) y runners Linux, y separa lotes `GO` de SQL Server y bloques PL/SQL `/` de Oracle.
- `dbeaver::write_dbeaver_workspace` (y `OracleDatabase::export_dbeaver_workspace` / `MssqlDatabase::to_dbeaver_datasource`) genera `.dbeaver/data-sources.json` y `.dbeaver/project-description.xml` con los drivers oficiales de DBeaver (`postgres-jdbc`, `mysql8`, `mariaDB`, `sqlite_jdbc`, `mssql_jdbc_ms`, `oracle_thin` con `oracle.jdbc.fanEnabled=false` en Windows 10) y `save-password: false` para no exponer secretos en Git.
- `DatabasePoolConfig::with_hardware_tuning(&HardwareProfile::detect(), WorkloadKind::MixedWebSql)` dimensiona automáticamente `max_connections`, `min_connections` y `sqlite_wal` según la topología real de CPU del host.

### Transactional Outbox e Idempotencia (`linda_starter_data::outbox`)

Para garantizar entrega *at-least-once* de eventos de dominio y ejecución *effectively-once* de mutaciones HTTP/mensajería sin acoplarse a un único motor:

- **`OutboxSqlCatalog`**: genera DDL y sentencias parametrizadas de encolado, reclamación concurrente sin bloqueo (`FOR UPDATE SKIP LOCKED` en PostgreSQL, MySQL 8, MariaDB 10.6+ y Oracle; `WITH (UPDLOCK, READPAST, ROWLOCK)` en Microsoft SQL Server; `BEGIN IMMEDIATE` compatible con SQLite WAL), marcado como despachado y envío a *dead-letter* para los **6 dialectos SQL**.
- **`InMemoryOutboxStore`** e **`InMemoryIdempotencyStore`**: adaptadores en proceso deterministas con validación de huella (`payload_hash`) que devuelven conflicto (`DomainError::conflict`) si una misma `Idempotency-Key` se reutiliza con un payload distinto.

### Mapeo Relacional por Columnas en los 6 Motores (`linda_starter_data::relational`)

Más allá de `SqliteRecord` y de los repositorios JSON, `linda-starter-data` incorpora un contrato relacional por columnas uniforme para los **6 motores**:

- **`RelationalRecordContract` y `RelationalPlanner<R>`**: declara `TABLE_NAME`, `ID_COLUMN`, `ID_KIND` y `COLUMNS` (`SqlColumnKind::{Int64, Float64, Bool, Text, Bytes}`), validando léxicamente cada identificador y generando DDL nativo, `SELECT` paginado parametrizado y `UPSERT`/`MERGE` nativo por dialecto.
- **`PostgresRelationalRepository<R, Id>`** y **`MySqlRelationalRepository<R, Id>`** (también para MariaDB mediante `from_mariadb`): implementan `Repository<R, Id>` directamente sobre pools `sqlx` reales decodificando cada columna con su tipo binario exacto.
- **`AsyncSqlWireDriver` y `WireRelationalRepository<R, Id, D>`** (junto con `SyncSqlWireDriver` y `RecordingWireDriver`): puerto de ejecución por cable para conectar clientes TDS de **Microsoft SQL Server** (`tiberius`) o clientes Net8/ODPI-C de **Oracle Database** (`oracle`/`sibyl`) bajo el mismo contrato `Repository<R, Id>`.

### Paginación Keyset / Cursor $O(1)$ y Patrón `Specification` (`linda_starter_data::cursor`)

Para tablas de millones de filas donde `OFFSET` degrada linealmente, `linda_starter_data::cursor` añade:

- **`SeekCursor`, `KeysetPageRequest` y `KeysetPage<T>`**: token opaco URL-safe Base64 protegido por checksum FNV-1a de 32 bits (`IntegrityCheckFailed` ante cursores manipulados) y partición *lookahead* `limit + 1` (`KeysetPage::from_plus_one`) que calcula `has_more` y `next_cursor` sin ejecutar `SELECT COUNT(*)`.
- **`build_keyset_select`**: construye consultas lexicográficas parametrizadas `(sort_col > ? OR (sort_col = ? AND id > ?))` adaptadas a los **6 motores SQL** (`LIMIT n+1` en SQLite/PostgreSQL/MySQL/MariaDB y `OFFSET 0 ROWS FETCH NEXT n+1 ROWS ONLY` en Microsoft SQL Server y Oracle).
- **`Specification<T>` y `Spec<T>`**: álgebra booleana composable (`and`, `or`, `not`, `filter`) para reglas de dominio reutilizables en casos de uso y repositorios de prueba.

### Catálogo SQL de Event Sourcing + Snapshots (`linda_starter_data::event_store`)

`EventStoreSqlCatalog` genera DDL idempotente y consultas parametrizadas para los **6 motores SQL** (`SQLite`, `PostgreSQL`, `MySQL`, `MariaDB`, `Microsoft SQL Server` y `Oracle Database`):

- **`linda_event_stream`**: clave primaria compuesta `(stream_id, stream_version)` que garantiza concurrencia optimista a nivel de motor relacional sin bloqueos globales, más `build_append_event` y `build_load_stream_since`.
- **`linda_aggregate_snapshots`**: tabla de instantáneas por `stream_id` con `build_upsert_snapshot` (`ON CONFLICT` / `ON DUPLICATE KEY` / `MERGE INTO` según dialecto).

### Cola SQL de Trabajos Prioritarios (`SKIP LOCKED` / `READPAST`) y Aislamiento Multi-Tenant RLS (`linda_starter_data::{job_queue_sql, tenant_isolation}`)

- **`JobQueueSqlCatalog` (`job_queue_sql.rs`)**: genera el esquema `linda_job_queue`, el índice compuesto de prioridad/visibilidad y las consultas parametrizadas de reclamación concurrente sin bloqueo (`FOR UPDATE SKIP LOCKED` en PostgreSQL, MySQL 8+, MariaDB 10.6+ y Oracle 19c+; `WITH (UPDLOCK, READPAST, ROWLOCK)` en Microsoft SQL Server / Windows 10 LocalDB; `LIMIT 1` bajo `BEGIN IMMEDIATE` en SQLite WAL).
- **`TenantIsolationCatalog` y `ValidatedTenantId` (`tenant_isolation.rs`)**: valida slugs de inquilino contra inyección SQL y combina políticas de sesión/RLS nativas del motor (`set_config('app.current_tenant', ...)` + `ENABLE ROW LEVEL SECURITY` en PostgreSQL, `sp_set_session_context` en SQL Server, `DBMS_SESSION.SET_IDENTIFIER` en Oracle, `@linda_tenant_id` en MySQL/MariaDB) con constructores `scoped_select`, `scoped_update` y `scoped_delete` en defensa en profundidad.
- **`AuditChainSqlCatalog` y `SchemaIntrospectionCatalog` (`audit_sql.rs`, `schema_introspect.rs`)**: DDL y consultas parametrizadas de cadena de auditoría SHA-256 (`linda_audit_chain`) más introspección viva de versión de servidor, tablas y columnas (`sqlite_master`/`PRAGMA table_info`, `information_schema`, `all_tables`/`all_tab_columns`) en los **6 motores SQL**.
- **`FullTextSearchCatalog` y `BlobMetadataSqlCatalog` (`fts_catalog.rs`, `blob_sql.rs`)**: índices y consultas parametrizadas de búsqueda de texto completo nativa (`FTS5` + `bm25` en SQLite, `GIN to_tsvector` + `websearch_to_tsquery` en PostgreSQL, `FULLTEXT MATCH...AGAINST` en MySQL/MariaDB, `CONTAINS` en SQL Server y `CTXSYS.CONTEXT` en Oracle), búsquedas por índice ciego (`blind_index_lookup_sql`) y catálogo de metadatos/deduplicación SHA-256 (`linda_blob_objects`) en los **6 motores SQL**.
- **`SoftDeleteCatalog` y `TemporalHistoryCatalog` (`soft_delete.rs`, `temporal_history.rs`)**: índices únicos parciales/funcionales sobre filas activas (`deleted_at_millis IS NULL`), borrado lógico, restauración, purga GDPR de lápidas (`purge_tombstones_before_sql`), incremento optimista `version + 1` e historial temporal *Point-in-Time* (`AS OF`, `linda_entity_history`) en los **6 motores SQL**.
- **`HierarchyGraphSqlCatalog` y `MfaEnrollmentSqlCatalog` (`graph_cte.rs`, `mfa_sql.rs`)**: consultas recursivas acotadas contra ciclos de ancestros y descendientes organizativos (`WITH RECURSIVE` en SQLite/PostgreSQL/MySQL/MariaDB y `WITH (...)` ANSI sin palabra `RECURSIVE` en Microsoft SQL Server y Oracle) y catálogo SQL de enrolamiento MFA TOTP + marca de agua atómica anti-replay (`claim_totp_step_sql`, `linda_mfa_credentials`) en los **6 motores SQL**.
- **`TenantQuotaSqlCatalog` y `WindowAnalyticsSqlCatalog` (`quota_sql.rs`, `analytics_window_sql.rs`)**: consumo atómico de cuotas por ventana en clúster (`UPDATE ... WHERE (consumed_units + delta) <= hard_limit_units`, `linda_tenant_quotas`) y funciones analíticas de ventana SQL:2011 (`ROW_NUMBER()`, `DENSE_RANK()`, acumulados `SUM(...) OVER (... UNBOUNDED PRECEDING)` y medias móviles `LAG()` / `AVG(...) OVER (... N PRECEDING)`) en los **6 motores SQL**.
- **`PrivacyConsentSqlCatalog` y `JsonDocumentSqlCatalog` (`privacy_sql.rs`, `json_doc_sql.rs`)**: persistencia auditable de consentimientos y revocaciones GDPR Art. 6/7 (`linda_privacy_consents` con `UPSERT` nativo por `consent_id`) más extracción escalar híbrida de rutas JSON validadas contra inyección (`json_extract` en SQLite, `->>`/`#>>` en PostgreSQL, `JSON_UNQUOTE(JSON_EXTRACT(...))` en MySQL/MariaDB, `JSON_VALUE(..., N'$.ruta')` en SQL Server y `JSON_VALUE(..., '$.ruta')` en Oracle) en los **6 motores SQL**.
- **`DistributedLeaseSqlCatalog` y `GeoSpatialSqlCatalog` (`lease_sql.rs`, `geo_spatial_sql.rs`)**: elección de líder y arrendamientos distribuidos libres de *split-brain* con incremento atómico de token de esgrima (`fencing_token = fencing_token + 1`, `linda_distributed_leases`), más búsquedas geoespaciales WGS-84 de proximidad por radio (prefiltro indexable `GeoBoundingBox` + fórmula esférica **Haversine** en metros sin requerir extensiones PostGIS/Spatial) en los **6 motores SQL**.
- **`DoubleEntryLedgerSqlCatalog` y `VectorSimilaritySqlCatalog` (`ledger_sql.rs`, `vector_similarity_sql.rs`)**: persistencia contable inmutable de partida doble Pacioli ISO 4217 con restricciones `CHECK (side IN ('DEBIT', 'CREDIT'))` y `CHECK (amount_minor > 0)` más auditoría global de balance de comprobación suma-cero (`select_trial_balance_discrepancy_sql`, `linda_ledger_postings`), junto con almacenamiento de vectores semánticos normalizados $L_2$ (`EmbeddingVector`) y búsqueda $k$-NN por similitud coseno para RAG/IA (`pgvector <=>` en PostgreSQL, `VECTOR_DISTANCE(..., COSINE)` en Oracle 23ai, `VECTOR_DISTANCE('cosine', ...)` en SQL Server, `VEC_DISTANCE_COSINE(...)` en MariaDB 11.7+ y re-ranking exacto en proceso sobre SQLite/MySQL) en los **6 motores SQL**.
- **`PasskeySqlCatalog` y `CdcReplicationSqlCatalog` (`passkey_sql.rs`, `cdc_replication_sql.rs`)**: credenciales FIDO2 / WebAuthn Passkeys con incremento atómico *compare-and-swap* (`sign_count = 0 OR sign_count < ?`, `linda_passkey_credentials`) para detectar autenticadores clonados en clúster, junto con marcas de agua de **Change Data Capture (CDC)** (`linda_cdc_watermarks`) y sondas nativas de posición de replicación (`PRAGMA data_version` en SQLite, `pg_current_wal_lsn()` en PostgreSQL, `@@GLOBAL.gtid_executed` en MySQL, `@@GLOBAL.gtid_current_pos` en MariaDB, `CHANGE_TRACKING_CURRENT_VERSION()` en SQL Server y `CURRENT_SCN FROM V$DATABASE` en Oracle) en los **6 motores SQL**.
- **`ShardRoutingSqlCatalog` y `ReadWriteReplicaPolicy` (`sharding_routing_sql.rs`)**: mapa de topología de particionado horizontal (`linda_shard_map`), DDL declarativo de particionado por hash nativo en los **6 motores SQL** (`PARTITION BY HASH` en PostgreSQL y Oracle, `PARTITION BY KEY` en MySQL/MariaDB, `CREATE PARTITION FUNCTION / SCHEME` en SQL Server y tabla agrupada `WITHOUT ROWID` por `shard_bucket` en SQLite) y enrutador causal **Read-Your-Writes** entre `Primary` y `ReadReplica(slot)` gobernado por relojes lógicos híbridos (`HLC`) y presupuesto de retardo de replicación (`max_staleness_ms`).
- **`TimeSeriesRollupSqlCatalog` y `TimeSeriesPointDraft` (`timeseries_rollup_sql.rs`)**: ingesta masiva *append-only* de series temporales (`linda_timeseries_points`) y agregación horaria incremental (`linda_timeseries_hourly_rollup`) en los **6 motores SQL**, con índices de rango de bloques `USING BRIN` en PostgreSQL, tablas agrupadas `WITHOUT ROWID` en SQLite, claves compuestas `CLUSTERED` / `InnoDB` en SQL Server y MySQL/MariaDB, inserción parametrizada por micro-lotes (`build_microbatch_insert`, incluido `INSERT ALL ... SELECT 1 FROM DUAL` en Oracle) y *downsampling* idempotente en servidor (`COUNT`, `SUM`, `MIN`, `MAX`).
- **`StreamConsumerOffsetSqlCatalog` y `StreamPartitionCheckpoint` (`stream_offset_sql.rs`)**: checkpoints duraderos de offsets de particiones para grupos de consumidores de eventos (`linda_stream_consumer_offsets`) en los **6 motores SQL**, con avance monotónico *Compare-And-Swap* protegido por época de rebalanceo (`leader_epoch < ? OR (leader_epoch = ? AND committed_offset < ?)`) frente a consumidores zombi y consulta parametrizada de lag por partición (`select_consumer_group_lag_sql`) lista para auto-escalado **CNCF KEDA**.
- **`XaTwoPhaseSqlCatalog`, `XaBranchState` y `XaGlobalTransactionRecord` (`xa_two_phase_sql.rs`)**: coordinación atómica de transacciones distribuidas multi-shard **Two-Phase Commit (`2PC` / X/Open `XA`)** (`linda_xa_transactions`) en los **6 motores SQL**, emitiendo sentencias nativas de fase 1 y fase 2 en ambos sentidos de la decisión (`PREPARE TRANSACTION` / `COMMIT PREPARED` / `ROLLBACK PREPARED` en PostgreSQL, `XA END` / `XA PREPARE` / `XA COMMIT` / `XA ROLLBACK` en MySQL y MariaDB, `SAVE TRANSACTION` con su `ROLLBACK TRANSACTION` en Microsoft SQL Server y `SAVEPOINT` con su `ROLLBACK TO SAVEPOINT` en SQLite y Oracle) junto con barrido parametrizado de recuperación de transacciones `PREPARED` en duda (`select_indoubt_prepared_transactions_sql`). No basta con que el SQL renderice: `xa_two_phase_commit.rs` (2 tests) ejecuta el protocolo completo contra un PostgreSQL real — dos ramas `PREPARE TRANSACTION` en conexiones separadas que quedan en `pg_prepared_xacts`, el barrido que reporta la global, `COMMIT PREPARED` que hace durable una rama, `ROLLBACK PREPARED` que descarta la otra y la tabla coordinadora caminando `PREPARING -> PREPARED -> COMMITTED` con upserts que actualizan una sola fila — cuando `LINDA_TEST_POSTGRES_URL` apunta a un servidor con `max_prepared_transactions` mayor que cero (el servicio del workflow arranca así); en otro caso el test nativo se salta con un mensaje y el de la tabla coordinadora sigue corriendo.
- **`OnlineMigrationSqlCatalog` y `BackfillProgressRecord` (`online_migration_sql.rs`)**: migraciones de esquema en caliente **Expand/Contract sin tiempo de inactividad** (`linda_schema_backfills`) en los **6 motores SQL**, combinando guardas de tiempo máximo de bloqueo de sesión (`SET LOCAL lock_timeout` en PostgreSQL, `innodb_lock_wait_timeout` en MySQL/MariaDB, `SET LOCK_TIMEOUT` en SQL Server, `ddl_lock_timeout` en Oracle y `PRAGMA busy_timeout` en SQLite) con selección acotada por lotes *keyset* (`WHERE pk > ? AND col IS NULL ORDER BY pk ASC`) y checkpoints reanudables.
- **`MaterializedViewSqlCatalog`, `ProjectionWatermarkRecord` y `RefreshConcurrencyMode` (`materialized_view_sql.rs`)**: proyecciones de lectura **CQRS y vistas materializadas sin bloqueo** (`linda_projection_watermarks`) en los **6 motores SQL**, generando refrescos nativos concurrentes (`REFRESH MATERIALIZED VIEW CONCURRENTLY` en PostgreSQL, `DBMS_MVIEW.REFRESH(..., method => 'F', atomic_refresh => FALSE)` en Oracle, `ALTER INDEX ALL ... REBUILD WITH (ONLINE = ON)` en SQL Server y mantenimiento local en MySQL/MariaDB/SQLite) junto con avance idempotente `UPSERT` de marcas de agua (`last_event_seq`) e inspección parametrizada de proyecciones con retardo (`select_lagging_projections_query`).
- **`RangePartitionRetentionSqlCatalog` y `PartitionBoundsSpec` (`partition_retention_sql.rs`)**: gestión de ciclo de vida y retención de **particiones por rango temporal** (`linda_partition_ledger`) en los **6 motores SQL**, emitiendo adjuntado y desacoplado en caliente sin bloqueos largos de `DELETE` (`PARTITION OF ... FOR VALUES FROM ... TO` + `DETACH PARTITION ... CONCURRENTLY` en PostgreSQL, `REORGANIZE/ADD PARTITION` + `DROP PARTITION` en MySQL/MariaDB, `SPLIT RANGE` + `SWITCH PARTITION` en SQL Server, `ADD/DROP PARTITION ... UPDATE GLOBAL INDEXES` en Oracle y tablas por ventana en SQLite) junto con consulta parametrizada de particiones expiradas (`select_expired_partitions_query`).
- **`ColumnarTierSqlCatalog` y `ColdTierPartitionRecord` (`columnar_compression_sql.rs`)**: compresión HTAP columnar y archivado en nivel frío (`linda_columnar_tiers`) en los **6 motores SQL**, emitiendo `CREATE CLUSTERED COLUMNSTORE INDEX ... DATA_COMPRESSION = COLUMNSTORE_ARCHIVE` en Microsoft SQL Server, `SET COMPRESSION lz4` + índice `USING brin` en PostgreSQL, `MOVE ROW STORE COMPRESS ADVANCED ONLINE` en Oracle 19c/23ai, `ROW_FORMAT=COMPRESSED` / `PAGE_COMPRESSED=1` sin bloqueo en MySQL y MariaDB e índices compactos en SQLite, junto con `upsert_tier_metadata_query` y `select_compacted_before_query`.
- **`ZanzibarRebacSqlCatalog` y `SqlRelationTupleDraft` (`rebac_zanzibar_sql.rs`)**: tuplas de autorización relacional estilo **Google Zanzibar ReBAC** (`object#relation@subject`) y tokens monotónicos `zookie_seq` contra el problema *New-Enemy* (`linda_rebac_tuples`) en los **6 motores SQL**, con índices cubrientes (`INCLUDE ("subject_key", "zookie_seq")` en PostgreSQL), `upsert_relation_tuple_query` idempotente y expansión recursiva acotada de grupos/jerarquías (`expand_transitive_subjects_cte_query` con `WITH RECURSIVE` en SQLite/PostgreSQL/MySQL/MariaDB y `WITH` ANSI en SQL Server/Oracle).
- **`ErasureShardSqlCatalog` y `ErasureStripeManifestRecord` (`erasure_shard_sql.rs`)**: catálogo de manifiestos y reparación proactiva de fragmentos **Reed-Solomon $(k + m)$ en $\text{GF}(2^8)$** (`linda_erasure_shards`) en los **6 motores SQL**, con `create_erasure_shards_ddl` (índices cubrientes `INCLUDE ("storage_zone", "shard_idx")` en PostgreSQL), `upsert_shard_manifest_query` parametrizado e inspección de bandas degradadas `select_degraded_stripes_query` (`HAVING COUNT(*) < ?`) para autorreparación en segundo plano.
- **`DedupChunkSqlCatalog` y `DedupChunkManifestRecord` (`dedup_chunk_sql.rs`)**: catálogo direccionado por contenido **FastCDC CAS (`SHA-256`) y recolección de basura por conteo de referencias** (`linda_dedup_chunks`) en los **6 motores SQL**, con `create_dedup_chunks_ddl` (`INCLUDE ("byte_length", "storage_uri")` en PostgreSQL), `upsert_chunk_manifest_query` e inspección de bloques huérfanos `select_unreferenced_orphan_chunks_query` (`WHERE ref_count <= 0 AND updated_at_secs <= ?`) para limpieza segura *mark-and-sweep* sin tiempo de inactividad.
- **`BanditArmSqlCatalog` y `BanditArmPosteriorRecord` (`bandit_experiment_sql.rs`)**: persistencia multi-motor en los **6 motores SQL** para distribuciones conjugadas **Beta($\alpha, \beta$) de Multi-Armed Bandits (Thompson Sampling / UCB1)** (`linda_bandit_arms`), con `create_bandit_arms_ddl` (`INCLUDE ("alpha_milli", "beta_milli", "route_target")` en PostgreSQL), `upsert_bandit_arm_posterior_query` e hidratación determinista por experimento `select_active_bandit_arms_query`.
- **`EnvelopeKeyVaultSqlCatalog` y `WrappedDekMetadataRecord` (`kms_envelope_sql.rs`)**: catálogo multi-motor en los **6 motores SQL** para **cifrado por sobres RFC 8439 ChaCha20-Poly1305 Envelope KMS** (`linda_kms_envelopes`), con `create_kms_envelopes_ddl` (`INCLUDE ("tenant_id", "wrapped_dek_hex")` en PostgreSQL), `upsert_wrapped_dek_query` y barrido parametrizado de re-envoltura en segundo plano `select_stale_kek_envelopes_for_rewrap_query` (`WHERE kek_version < ?`) en $O(1)$ sin descifrar el volumen de datos.
- **`ThresholdCustodianSqlCatalog` y `CustodianKeyShareRecord` (`threshold_quorum_sql.rs`)**: catálogo multi-motor en los **6 motores SQL** para **ceremonias de desbloqueo de quórum $(t, n)$ Shamir Secret Sharing** (`linda_threshold_shares`), con `create_threshold_shares_ddl` (`INCLUDE ("commitment_sha256_hex", "custodian_principal")` en PostgreSQL), `upsert_custodian_share_query` verificando longitud exacta de compromisos `SHA-256` (`64` hex) y consulta ordenada por índice de custodio `select_verified_ceremony_quorum_query` (`LIMIT` / `OFFSET 0 ROWS FETCH NEXT t ROWS ONLY`).
- **`EpaxosInstanceSqlCatalog` y `EpaxosCommandSlotRecord` (`epaxos_journal_sql.rs`)**: catálogo multi-motor en los **6 motores SQL** para **consenso igualitario sin líder Moraru-Andersen-Kaminsky SOSP 2013 `EPaxos`** (`linda_epaxos_instances`), con `create_epaxos_instances_ddl` (`INCLUDE ("deps_csv")` en PostgreSQL), `upsert_instance_slot_query` validando estados de protocolo (`PREACCEPTED`, `ACCEPTED`, `COMMITTED`, `EXECUTED`) y consulta determinista de reproducción de grafos Tarjan SCC `select_committed_unexecuted_slots_query` (`ORDER BY committed_seq ASC, replica_id ASC, instance_seq ASC`).
- **`DistributedSnapshotSqlCatalog` y `GlobalSnapshotCutRecord` (`snapshot_cut_sql.rs`)**: catálogo multi-motor en los **6 motores SQL** para **cortes globales consistentes distribuidos asíncronos Chandy & Lamport TOCS 1985** (`linda_distributed_snapshots`), con `create_distributed_snapshots_ddl`, `upsert_snapshot_cut_query` verificando longitud exacta de resúmenes `SHA-256` (`64` hex) y consulta ordenada por época descendente `select_latest_completed_cuts_query` (`ORDER BY epoch DESC, operator_id ASC`).
- **`CraqChainSqlCatalog` y `CraqVersionSlotRecord` (`craq_replica_sql.rs`)**: catálogo multi-motor en los **6 motores SQL** para **replicación en cadena con consultas proporcionadas linealizables van Renesse & Terrace `CRAQ`** (`linda_craq_versions`), con `create_craq_versions_ddl`, `upsert_version_slot_query` validando longitud exacta `SHA-256` (`64` hex) y consulta de lecturas `Clean` en 0 saltos `select_clean_versions_for_key_query` (`WHERE object_key = ? AND is_clean = 1 ORDER BY version DESC`).
- **`SharedLogSequencerSqlCatalog` y `SharedLogEntryRecord` (`corfu_log_sql.rs`)**: catálogo multi-motor en los **6 motores SQL** para **secuenciación global de log compartido y relleno de huecos Balakrishnan NSDI 2012 `CORFU`** (`linda_corfu_shared_log`), con `create_corfu_shared_log_ddl`, `upsert_log_slot_query` validando estados de ranura (`WRITTEN`, `HOLE_FILLED`, `TRIMMED`) y resúmenes `SHA-256` (`64` hex), y reproducción ordenada por flujo SMR `select_stream_tail_after_offset_query` (`WHERE stream_id = ? AND log_offset > ? ORDER BY log_offset ASC`).
- **`FasterCheckpointSqlCatalog` y `FasterCheckpointTokenRecord` (`faster_checkpoint_sql.rs`)**: catálogo multi-motor en los **6 motores SQL** para **puntos de control difusos Concurrent Prefix Recovery (`CPR`) de Microsoft Research SIGMOD 2018 `FASTER`** (`linda_faster_checkpoints`), con `create_faster_checkpoints_ddl`, `insert_checkpoint_token_query` validando monotonicidad estricta `0 <= head_address <= readonly_address <= tail_address`, `transition_cpr_phase_query` (`PREPARE` -> `IN_PROGRESS` -> `COMMITTED` / `ABORTED`) y consulta de recuperación `select_latest_committed_checkpoints_query` (`ORDER BY epoch_id DESC`).
- **`BatchCheckpointSqlCatalog` y `BatchStepCheckpointRecord` (`batch_checkpoint_sql.rs`)**: catálogo multi-motor de una sola tabla libre de interbloqueos en los **6 motores SQL** para **procesamiento por lotes orientado a chunks (`ChunkBatchEngine`)** (`linda_batch_step_executions`), superando el esquema clásico de 6 tablas y 3 secuencias de Java Spring Batch mediante versionado optimista (`optimistic_version`), resúmenes verificados `SHA-256` (`checkpoint_sha256`) y recuperación determinista de particiones pendientes `select_resumable_steps_query` (`WHERE job_name = ? AND step_status IN ('STARTED', 'FAILED') ORDER BY partition_key ASC`).
- **`StateMachineInstanceSqlCatalog` y `StateMachineInstanceRecord` (`state_machine_saga_sql.rs`)**: catálogo multi-motor en los **6 motores SQL** para **persistencia optimista CAS (`state_version`) de máquinas de estados finitos con guardas (`GuardedStateMachine`)** (`linda_state_machine_instances`), superando la persistencia JPA/Hibernate de `Spring StateMachine` mediante transiciones atómicas sin bloqueos (`cas_transition_state_query`: `WHERE machine_id = ? AND state_version = ?`), resúmenes encadenados `chain_digest_hex` y barrido parametrizado de instancias estancadas `select_stalled_instances_for_timeout_query` (`WHERE machine_def = ? AND is_terminal = 0 AND deadline_epoch_secs <= ?`).
- **`AiSessionAndConfigSqlCatalog` y `PersistedSessionRow` (`ai_rag_session_sql.rs`)**: catálogo multi-motor sin *joins* en los **6 motores SQL** para **sesiones distribuidas resistentes a fijación (`linda_distributed_sessions`)**, superando el esquema multi-tabla `SPRING_SESSION` + `SPRING_SESSION_ATTRIBUTES` de `Spring Session` JDBC mediante `upsert_session_query`, renovación deslizante atómica `sliding_touch_session_query` (`WHERE session_id = ? AND revoked = 0 AND idle_expires_secs > ? AND abs_expires_secs > ?`) y consulta indexada por principal `select_active_sessions_for_principal_query`.

## Errores y límites

- Un fallo SQL se convierte a `RepositoryError::Storage` y se agrega contexto genérico de adapter/transacción. `RepositoryError` implementa `From<SqlxError>` (envoltorio de los adapters) y `From<sqlx::Error>` (error crudo de SQLx), de modo que sirve tanto para `?` sobre operaciones de repositorio como sobre `begin`/`commit`/`rollback`; `SqlxError::into_inner()` devuelve el error SQLx envuelto.
- Los límites de filas, conteos y offsets se comprueban al convertir entre `i64`, `u64` y `usize`.
- SQLite incluye adapters JSON y relacional `Repository`; PostgreSQL/MySQL incluyen pools, migraciones y adapters JSON `Repository`, pero aún no un adapter relacional column-mapped ni una capa ORM.
- Las transacciones de los adapters no reemplazan un diseño de aislamiento/concurrencia adecuado al dominio.
