# Manual Técnico 03 — Conectividad Multi-Motor de Bases de Datos y Compatibilidad DBeaver

## 1. Matriz de Motores Soportados (`linda-starter-data`)

| Motor | Feature en `linda` | Tipo de Pool | Repositorio | Placeholders | Health Check Actuator | Driver DBeaver |
| --- | --- | --- | --- | --- | --- | --- |
| **PostgreSQL** | `data-postgres` | `PostgresDatabase` | `PostgresJsonRepository<T, ID>` | `$1, $2` | `PostgresHealthCheck` | `postgres-jdbc` |
| **MySQL** | `data-mysql` | `MySqlDatabase` | `MySqlJsonRepository<T, ID>` | `?, ?` | `MySqlHealthCheck` | `mysql8` |
| **MariaDB** | `data-mariadb` | `MariaDbDatabase` | `MariaDbJsonRepository<T, ID>` | `?, ?` | `MariaDbHealthCheck` | `mariaDB` |
| **MSSQL (SQL Server)** | `data-mssql` | `MssqlDatabase` | `MssqlJsonRepository<T, ID>` | `@p1, @p2` | `MssqlHealthCheck` | `mssql_jdbc_ms` |
| **Oracle SQL** | `data-oracle` | `OracleDatabase` | `OracleJsonRepository<T, ID>` | `:1, :2` | `OracleHealthCheck` | `oracle_thin` |
| **SQLite** | `data-sqlx` | `SqliteDatabase` | `SqliteRepository<T, ID>` | `?1, ?2` | `SqliteHealthCheck` | `sqlite_jdbc` |

---

## 2. Pooling de Alto Rendimiento (`DatabasePoolConfig`)

Se enlaza automáticamente desde `application.toml` o variables `LINDA_DATABASE__*` en `.env`:

```toml
[database]
url = "postgres://linda:secret@localhost:5432/linda"
max-connections = 20
min-connections = 2
acquire-timeout = "5s"
idle-timeout = "10m"
max-lifetime = "30m"
statement-cache-capacity = 256
test-before-acquire = true
sqlite-wal = true
sqlite-busy-timeout = "5s"
```

- **Optimización Windows 10 (NTFS)**: En SQLite, `sqlite-wal = true` y `sqlite-busy-timeout = "5s"` eliminan bloqueos `SQLITE_BUSY` cuando antivirus o procesos concurrentes inspeccionan el archivo `.db`.
- **Telemetría sin bloqueos**: `PoolTelemetry` contabiliza adquisiciones, timeouts y leases activos mediante contadores atómicos y guardas RAII (`PoolLeaseGuard`).

---

## 3. Constructor Parametrizado (`QueryBuilder`) y Migraciones (`MigrationPlan`)

- `SqlDialect::quote_identifier` valida léxicamente cada identificador rechazando puntos, comillas, puntos y comas o comentarios SQL antes de interpolar nombres de tabla/columna.
- `QueryBuilder` genera `SELECT` paginados (`LIMIT/OFFSET` vs `OFFSET ... ROWS FETCH NEXT ... ROWS ONLY` en MSSQL/Oracle 12c+), `INSERT` multi-fila (`INSERT ALL ... SELECT 1 FROM DUAL` en Oracle) y `UPSERT` nativo (`ON CONFLICT`, `ON DUPLICATE KEY UPDATE`, `MERGE INTO`).
- `MigrationPlan::from_directory("migrations", dialect)` normaliza `CRLF -> LF` antes de calcular el checksum `FNV-1a` de 64 bits y divide lotes `GO` (MSSQL) y bloques PL/SQL `/` (Oracle).

---

## 4. Integración Directa con DBeaver

1. Con `--dbeaver` en `cargo linda new` / `cargo linda init`, o ejecutando `python3 .agents/addons/dbeaver-workspace-sync.py`, se genera `.dbeaver/data-sources.json` con `save-password: false`.
2. En DBeaver (Windows 10 / Linux / macOS): **File -> Open Projects from File System...** y selecciona la raíz del proyecto para inspeccionar tanto las tablas SQL como el grafo `.agents/graph/knowledge_graph.sqlite`.
