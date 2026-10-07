# Caché: `CacheManager`, TTL, capacidad y estadísticas

Linda trae una abstracción de caché en el core —el homólogo de `spring-boot-starter-cache`— sin dependencias externas y sin acoplarse a HTTP: una caché puede delante de una consulta a base de datos, de una llamada saliente o de una página renderizada.

```rust
use linda::core::{CacheManager, CacheOptions};
use std::time::Duration;

let caches = CacheManager::new().with_default_options(
    CacheOptions::new()
        .with_ttl(Duration::from_secs(30))
        .with_max_entries(32),
);
let pets = caches.cache::<Vec<Pet>>("pets")?;
let listing = pets.get_or_insert_with("all", || load_pets());
```

## Cuándo usar cada método

| Llamada | Qué hace |
| --- | --- |
| `cache.get(key)` | Devuelve el valor si existe y está fresco; si había caducado lo descarta y cuenta un fallo, así que un valor viejo nunca se entrega. |
| `cache.get_or_insert_with(key, f)` | Es el `@Cacheable`: la clausura se ejecuta solo en el fallo, y el resultado queda guardado. |
| `cache.put(key, value)` | Guarda o reemplaza. Con el caché lleno, primero expulsa la entrada usada menos recientemente. |
| `cache.remove(key)` | Quita la clave; sin clave no hace nada. Es el `@CacheEvict`. |
| `cache.clear()` | Vacía la caché sin tocar los contadores: son historia, no estado. |
| `cache.purge_expired()` | Descarta de golpe todo lo caducado, para una caché con claves que se consultan poco. |

## TTL, capacidad y contadores

`CacheOptions` tiene dos límites opcionales:

- `with_ttl(Duration)`: una entrada dura ese tiempo desde que se guarda. Un TTL de `0` caduca al instante — una forma de desactivar una caché sin cambiar las llamadas — y sin TTL una entrada vive hasta que se reemplaza o se quita.
- `with_max_entries(n)`: cuántas entradas se guardan antes de expulsar. La expulsión mira la última vez que se usó cada entrada, así que la más fría cae primero; con `0` no se guarda nada y todas las escrituras cuentan una expulsión.

`Cache::statistics()` cuenta `hits`, `misses`, `puts`, `evictions`, `expirations`, `removals` y `clears`, con `requests()` y `hit_ratio()` como resumen. Los contadores viven detrás de `AtomicU64`, así que leerlos no bloquea una consulta, y sobreviven a `clear()`.

## El gestor

`CacheManager` crea las cachés bajo demanda, como el `CacheManager` de Spring, y guarda las reglas de la casa en `with_default_options`: la aplicación las fija una vez y cualquier módulo pide `cache::<T>("nombre")` donde lo necesite.

- `cache::<T>(name)` crea con las opciones por defecto o devuelve la existente. Si el nombre ya está ocupado por una caché de otro tipo devuelve `CacheError::WrongType` con los dos tipos, en vez de entregar la caché equivocada.
- `cache_with_options::<T>(name, options)` crea con opciones propias de esa caché.
- `names()`, `len()`, `descriptions()` listan lo registrado; `descriptions()` es lo que publica `/actuator/caches`, ordenado por nombre, con el tipo del valor, el tamaño, el TTL, la capacidad y los contadores.
- `clear(name)`, `clear_all()`, `remove(name)` y `purge_expired()` actúan sobre el conjunto.

Una caché es `Send + Sync`: se comparte entre hilos y tareas. Varias tareas pidiendo la misma clave a la vez pueden computarla más de una vez —no hay bloqueo por clave—, así que la computación debe ser idempotente, como en cualquier caché de este estilo.

## Observabilidad

El ejemplo Petclinic registra el gestor y la caché tipada como beans:

```rust
let caches = context.register_named_arc(
    "cache_manager",
    Arc::new(CacheManager::new().with_default_options(
        CacheOptions::new()
            .with_ttl(Duration::from_secs(30))
            .with_max_entries(32),
    )),
    Vec::new(),
)?;
let pet_cache = caches.cache::<Vec<Pet>>("pets")?;
context.register_named_arc("pet_cache", pet_cache, vec!["cache_manager".to_owned()])?;
```

Con el gestor en el contexto, `/actuator/caches` lista cada caché y `DELETE /actuator/caches/{name}` la vacía (contando la llamada en `linda_cache_clears_total`). El servicio cachea el listado y lo invalida en cada escritura:

```rust
async fn all(&self) -> Result<Vec<Pet>, RepositoryError> {
    if let Some(listing) = self.cache.get(LISTING_KEY) {
        return Ok(listing);
    }
    let listing = self.repository.find_all().await?;
    self.cache.put(LISTING_KEY, listing.clone());
    Ok(listing)
}
```

Ver [Operación](operacion.md) para la tabla de endpoints y [Arquitectura](arquitectura.md) para el resto de piezas del core.
