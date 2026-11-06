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
| `cache.get_or_insert_with_async(key, f)` | Igual, pero la computación es un futuro: la forma que tiene una consulta en un handler. Con `sync` los fallos simultáneos esperan a ese mismo futuro; si el futuro se cancela (el cliente cuelga), la clave queda libre y computa el siguiente. |
| `cache.get_or_try_insert_with_async(key, f)` | La variante falible: solo se guarda el `Ok`; un `Err` libera la clave sin cachear nada, así que el siguiente llamante lo intenta otra vez. |
| `cache.put(key, value)` | Guarda o reemplaza. Con el caché lleno, primero expulsa la entrada usada menos recientemente. |
| `cache.remove(key)` | Quita la clave; sin clave no hace nada. Es el `@CacheEvict`. |
| `cache.clear()` | Vacía la caché sin tocar los contadores: son historia, no estado. |
| `cache.purge_expired()` | Descarta de golpe todo lo caducado, para una caché con claves que se consultan poco. |

## TTL, capacidad y contadores

`CacheOptions` tiene dos límites opcionales:

- `with_ttl(Duration)`: una entrada dura ese tiempo desde que se guarda. Un TTL de `0` caduca al instante — una forma de desactivar una caché sin cambiar las llamadas — y sin TTL una entrada vive hasta que se reemplaza o se quita.
- `with_max_entries(n)`: cuántas entradas se guardan antes de expulsar. La expulsión mira la última vez que se usó cada entrada, así que la más fría cae primero; con `0` no se guarda nada y todas las escrituras cuentan una expulsión.

`Cache::statistics()` cuenta `hits`, `misses`, `puts`, `evictions`, `expirations`, `removals` y `clears`, con `requests()` y `hit_ratio()` como resumen. Los contadores viven detrás de `AtomicU64`, así que leerlos no bloquea una consulta, y sobreviven a `clear()`.

## Fallos simultáneos y vuelo único

Un acierto siempre devuelve el valor guardado, y un fallo calcula: `get_or_insert_with` no bloquea nada por defecto, así que N llamadas a la vez sobre una clave fría computan N veces. Eso es correcto —nunca se sirve un valor equivocado— pero una consulta cara se paga N veces justo cuando el sistema está más cargado.

`sync = true` (global o por nombre) cambia solo eso: el primero que falla computa mientras los demás esperan **a esa misma clave**, y al entrar encuentran la entrada fresca y cuentan un acierto. Claves distintas no se estorban —cada clave tiene su puerta— y la puerta se retira en cuanto nadie la espera, así que el mapa interno no crece con el espacio de claves. El caso típico es el listado del ejemplo: `[cache.names.pets] sync = true` convierte el arranque en frío con varias peticiones a la vez en una sola consulta.

```toml
[cache]
sync = true            # todas las cachés

[cache.names.pets]
sync = false           # menos esta
```

La contabilidad sigue siendo exacta: el primero cuenta `misses` y `puts`, cada espera cuenta un `hits`.

### El camino asíncrono

En una capa web el cómputo es un futuro, así que la caché ofrece las dos variantes asíncronas y `sync` vale igual para ellas: el primero espera su consulta mientras los demás **aparcan la tarea** en esa clave —sin bloquear ningún hilo del runtime— y luego encuentran la entrada y cuentan un acierto.

```rust
async fn all(&self) -> Result<Vec<Pet>, RepositoryError> {
    self.cache
        .get_or_try_insert_with_async(LISTING_KEY, || self.repository.find_all())
        .await
}
```

Tres detalles que hacen que esto sea seguro en producción:

- **Cancelación**: si el futuro se descarta a mitad (axum lo hace cuando el cliente cuelga), la puerta se libera igual y el siguiente llamante computa. Una clave marcada «computando» para siempre sería un interbloqueo silencioso.
- **Errores**: en la variante falible un `Err` no se guarda, así que un fallo de base de datos no se convierte en la respuesta de los siguientes diez minutos.
- **Sin bloquear**: nadie retiene un mutex mientras espera; el estado de la puerta se toca un instante antes y otro después del cómputo, y las tareas en espera se despiertan fuera del candado.

Las dos mitades del vuelo único —la de los llamantes bloqueantes y la de los que esperan— son independientes a propósito: usar la misma caché desde las dos APIs a la vez puede computar una clave dos veces, porque la alternativa sería bloquear un hilo esperando una tarea.

## El gestor

`CacheManager` crea las cachés bajo demanda, como el `CacheManager` de Spring, y guarda las reglas de la casa en `with_default_options`: la aplicación las fija una vez y cualquier módulo pide `cache::<T>("nombre")` donde lo necesite.

- `cache::<T>(name)` crea con las opciones por defecto o devuelve la existente. Si el nombre ya está ocupado por una caché de otro tipo devuelve `CacheError::WrongType` con los dos tipos, en vez de entregar la caché equivocada.
- `cache_with_options::<T>(name, options)` crea con opciones propias de esa caché.
- `names()`, `len()`, `descriptions()` listan lo registrado; `descriptions()` es lo que publica `/actuator/caches`, ordenado por nombre, con el tipo del valor, el tamaño, el TTL, la capacidad y los contadores.
- `clear(name)`, `clear_all()`, `remove(name)` y `purge_expired()` actúan sobre el conjunto.

Una caché es `Send + Sync`: se comparte entre hilos y tareas. Sin `sync`, varias tareas pidiendo la misma clave a la vez pueden computarla más de una vez —no hay bloqueo por clave—, así que la computación debe ser idempotente; con `sync` el fallo se serializa por clave, que es lo que evita repetir una consulta cara en un pico (ver «Fallos simultáneos y vuelo único»).

## Configuración: la tabla `[cache]`

`CacheProperties` es el homólogo de las propiedades de caché de Spring Boot: se registra con `register_configuration_properties::<CacheProperties>()` y entonces aparece en `/actuator/configprops`, se re-enlaza con `/actuator/refresh` y sus valores construyen el gestor.

```toml
[cache]
enabled = true
default-ttl = "30s"
max-entries = 32
sweep-interval = "1m"

[cache.names.pets]
ttl = "5s"
```

| Clave | Efecto |
| --- | --- |
| `cache.enabled` | `false` convierte cada caché creada desde estas propiedades en una que **no guarda nada** (`max_entries = 0`): desactiva el caché sin tocar las llamadas ni la forma del gestor, y `/actuator/caches` sigue listando el nombre y el tipo con las entradas a cero. |
| `cache.default-ttl` | TTL con el que nacen las cachés nuevas; acepta las duraciones de siempre (`250ms`, `30s`, `2m`, `1h`, `1d` o segundos sueltos). |
| `cache.max-entries` | Capacidad de las cachés nuevas. |
| `cache.sync` | `true` hace que los fallos simultáneos de una misma clave calculen **una sola vez**: el primero computa, los demás esperan a esa clave y luego cuentan un acierto. Es el `sync = true` de Spring. |
| `cache.sweep-interval` | Sugerencia de cada cuánto barrer lo caducado: la usa quien puede tener un temporizador, que en el caso automático es la autoconfiguración. |
| `cache.names.<nombre>.ttl` | TTL solo para esa caché; hereda la capacidad global. |
| `cache.names.<nombre>.max-entries` | Capacidad solo para esa caché; hereda el TTL global. |
| `cache.names.<nombre>.sync` | Vuelo único solo para esa caché; hereda el ajuste global. |

Un valor mal formado **falla el arranque** en vez de ignorarse (`cache property `cache.default-ttl` must be a duration like `30s` but was `later``), porque una caché con una vida inesperada es peor que una que no arranca. Una clave desconocida bajo `cache.names.` también falla: `cache.names.pets.tll` sería una override silenciosamente inexistente.

Las overrides por nombre son **parciales**: `options_for("pets")` mezcla lo que la tabla escribió con los valores generales, y `enabled = false` gana siempre — un `max-entries` por nombre no resucita una caché apagada. Un nombre con puntos (`catalog.pets`) también funciona: el campo que se lee es el último segmento. `CacheProperties::named_options()` devuelve solo lo declarado, y `CacheManager::with_named_options(nombre, opciones)` aplica la misma mezcla cuando el gestor se construye a mano.

## Observabilidad

Un consumidor puede registrar el gestor y la caché tipada como beans (fragmento conceptual; Nexo Taller no usa esta caché):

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

Con el gestor en el contexto, `/actuator/caches` lista cada caché y `DELETE /actuator/caches/{name}` la vacía (contando la llamada en `linda_cache_clears_total`). El ejemplo deja el arranque a la autoconfiguración y solo pide el gestor:

```rust
apply(&CacheAutoConfiguration, &context)?;          // enlaza `[cache]` y registra el gestor
let caches = context.get::<CacheManager>()?;         // el bean que dejó la autoconfiguración
let pets = caches.cache::<Vec<Pet>>("pets")?;        // 5 s por `[cache.names.pets]`
```

`CacheAutoConfiguration` (en `linda-autoconfigure`) aplica solo si no hay ya un `CacheManager`, enlaza `CacheProperties` —que es lo que hace que la tabla salga en `/actuator/configprops` y se re-enlace en `/actuator/refresh`—, registra el gestor bajo `cache_manager` y, cuando `sweep-interval` está puesto, programa `linda.cache-sweep` llamando a `CacheManager::purge_expired`. Un gestor propio, o un trabajo con ese nombre, desactivan la parte correspondiente: lo explícito gana. La decisión aparece en `/actuator/conditions` bajo `linda.cache`.

El servicio cachea el listado (con `sync` por su tabla) y lo invalida en cada escritura:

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
