# Datos, repositorios y transacciones

## Contrato `Repository<T, Id>`

`linda-starter-data` define una interfaz asíncrona independiente del motor. `T` debe ser `Send + Sync`; el adaptador concreto puede imponer límites adicionales. `Entity<Id>` expone la clave mediante `id()`.

| Método | Semántica |
| --- | --- |
| `find_by_id(&id)` | Entidad opcional por clave. |
| `exists_by_id(&id)` | Existencia; el default carga `find_by_id`, los adapters SQLite consultan la clave sin decodificar entidad. |
| `exists_all_by_id(ids)` | Un booleano por ID, en el orden solicitado; los faltantes son `false`, los repetidos también producen resultados repetidos. |
| `exists_any_by_id(ids)` | `true` si algún ID existe; lista vacía `false`; el default evalúa en orden y corta al primer match. |
| `find_all()` | Todos los elementos; el orden depende del adapter. |
| `find_all_by_id(ids)` | Elementos encontrados en el orden solicitado; omite faltantes y repeticiones de ID conservan repeticiones de resultado. |
| `count()` | Cantidad de elementos. |
| `find_page(PageRequest)` | Página, total, offset, limit e indicadores de página anterior/siguiente. |
| `save(entity)` | Inserta o reemplaza, según adapter. |
| `save_all(entities)` | Guarda varios elementos; los defaults iteran `save` y pueden dejar escrituras parciales ante error. |
| `delete_by_id(&id)` | Elimina y devuelve si existía. |
| `delete_all()` | Elimina todo y devuelve el número eliminado. |
| `delete_all_by_id(ids)` | Elimina claves y cuenta solo eliminaciones reales; IDs repetidos/faltantes no incrementan el resultado. |

`RepositoryError` distingue `Storage(String)` y `NotFound(String)`; el contrato no convierte automáticamente todos los misses de búsqueda en error. `find_by_id` retorna `Ok(None)` cuando no encuentra una entidad.

Los defaults tienen coste intencionado: `count` y `find_page` pueden cargar toda la colección; lotes pueden convertirse en una llamada por elemento; `delete_all` puede iterar. Los adapters deben sobrescribirlos cuando necesiten operaciones eficientes o atomicidad.

## Adapter en memoria y sustitución del backend

`InMemoryRepository<T, Id>` usa `HashMap` protegido por `RwLock`; el ID necesita las cotas de hash/igualdad y clonación que requiere el mapa y el trait (`Eq + Hash + Clone`). Es útil en pruebas y ejemplos; no persiste. El orden de `find_all` no es una garantía, porque procede de la iteración de `HashMap`.

`RepositoryHandle<T, Id>` guarda `Arc<dyn Repository<T, Id>>`. Un servicio puede depender del mismo tipo de handle y recibir un repositorio de memoria, SQLite o mock. La implementación reenvía métodos de lote/paginación al adapter para preservar optimizaciones.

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

## Pool SQLite y migraciones

SQLx es opcional mediante `linda` feature `data-sqlx` o `linda-starter-data/sqlx`. `SqliteDatabase::connect(url, max_connections)` crea el pool; limita las URLs de base en memoria a una conexión persistente (cada conexión privada tendría una DB distinta), mientras que los archivos usan al menos una y hasta `max_connections` conexiones.

La API de `SqliteDatabase` incluye `pool()`, `ping()`, `begin()`, `execute()`, `run_migrations(dir)` y `close()`. Las migraciones SQL se administran en archivos de aplicación; `run_migrations` puede llamarse repetidamente y SQLx omite las ya aplicadas. No se crea esquema relacional implícitamente por el adapter relacional.

## Dos adapters SQLx distintos

### `SqliteJsonRepository<T, Id>`

- Requiere `Entity<Id> + Serialize + DeserializeOwned`.
- `new(database, table_name)` crea una tabla de documentos con `id TEXT PRIMARY KEY` y `payload TEXT`.
- Serializa el registro como JSON y la ID con `ToString`; esa representación debe ser estable y sin colisiones.
- El nombre de tabla se valida como identificador ASCII y se rechaza el prefijo reservado `sqlite_`.
- `find_all` y paginación ordenan la clave textual con `COLLATE BINARY`.
- Es apropiado para documentos simples; usa `SqliteDatabase::pool()` para joins/SQL específico.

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

Las consultas masivas de lectura/existencia se dividen en lotes de 400 IDs, por debajo del límite habitual de parámetros SQLite. Los adapters usan queries key-only para operaciones de existencia. `exists_any_by_id` evalúa chunks en orden y deja de consultar al encontrar uno con match. Las lecturas por ID preservan orden y duplicados a través de la posición solicitada.

`PageRequest::new(offset, limit)` rechaza `limit == 0`; `Page` incluye `items`, `total`, `offset`, `limit`, `has_next()` y `has_previous()`. SQLite aplica `LIMIT/OFFSET` y ordena por clave; el adapter en memoria pagina el resultado del `find_all` del mapa.

## Atomicidad y transacciones

Los adapters SQLite hacen atómicos `save_all`, `delete_all`, `delete_all_by_id` y otras operaciones que necesitan más de una sentencia. Para combinar varias operaciones, acepta una transacción del llamador y usa sus variantes `*_in_transaction`; el llamador es responsable de commit/rollback.

`#[transactional]` es un macro SQLite específico para un método async de un `impl`:

```rust
impl PetService {
    #[transactional]
    async fn crear(
        &self,
        database: &SqliteDatabase,
        pet: Pet,
    ) -> Result<Pet, RepositoryError> {
        self.repository.save_in_transaction(&mut transaction, pet).await
    }
}
```

El método debe tener exactamente un parámetro `&SqliteDatabase`, retornar `Result<T, E>` y `E: From<SqlxError>`. La macro abre la transacción con el binding local `transaction`, commitea ante `Ok`, hace rollback ante `Err`; `#[transactional(transaction = "tx")]` renombra el binding. Dentro del método se deben usar las operaciones `*_in_transaction`, no los métodos ordinarios que vuelven a usar el pool.

## Errores y límites

- Un fallo SQL se convierte a `RepositoryError::Storage` y se agrega contexto genérico de adapter/transacción.
- Los límites de filas, conteos y offsets se comprueban al convertir entre `i64`, `u64` y `usize`.
- La conexión y el repositorio incluidos hoy son SQLite; no hay adapter PostgreSQL/MySQL ni una capa ORM.
- Las transacciones de los adapters no reemplazan un diseño de aislamiento/concurrencia adecuado al dominio.
