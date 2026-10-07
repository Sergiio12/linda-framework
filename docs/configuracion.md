# Configuración, perfiles y entorno

## Fuentes y precedencia

`Environment` es un mapa inmutable de `String → String` más una lista de perfiles activos. `Environment::from_directory(path, profiles)` combina fuentes, de menor a mayor prioridad:

1. `application.toml` (si existe).
2. `application-<perfil>.toml` para cada perfil activo, en orden.
3. Variables del proceso con prefijo `LINDA_`.

`LINDA_PROFILE` es especial: admite una lista de perfiles separada por comas. Se combina con los perfiles pasados al método, sin duplicarlos. Los nombres seleccionados se validan antes de construir la ruta de perfil para evitar traversal fuera del directorio.

`Environment::from_environment()` solo lee variables `LINDA_*`; no carga archivos. `EnvironmentBuilder` permite crear valores directamente, añadir perfiles y cargar un archivo TOML requerido u opcional.

## Aplanamiento de TOML

Las tablas se convierten a claves con puntos. Por ejemplo:

```toml
[server]
address = "0.0.0.0:8080"

[database]
url = "sqlite://service.db?mode=rwc"

[feature]
flags = ["read", "write"]
```

produce `server.address`, `database.url` y `feature.flags = "read,write"`. Las cadenas conservan su contenido; escalares no-cadena usan la conversión TOML a texto; arrays se serializan como valores separados por comas.

## Variables de entorno

El prefijo `LINDA_` se quita, el resto se convierte a minúsculas, `__` se traduce a `.` y `_` simple también se traduce a `.`. Por tanto:

| Variable | Clave Linda |
| --- | --- |
| `LINDA_SERVER__ADDRESS=0.0.0.0:9000` | `server.address` |
| `LINDA_DATABASE_URL=sqlite::memory:` | `database.url` |
| `LINDA_FEATURE__CACHE_ENABLED=true` | `feature.cache.enabled` |

Las variables sobrescriben siempre los archivos. Para `database.url`, `LINDA_DATABASE_URL` acepta la URL del driver seleccionado: `sqlite://service.db?mode=rwc` (archivo local), `sqlite::memory:` (memoria), `postgres://user:password@db.example:5432/app` o `mysql://user:password@db.example:3306/app`. PostgreSQL y MySQL permiten conectar a servidores locales o remotos; activa el starter correspondiente (`data-postgres` o `data-mysql`) y configura TLS/opciones con la sintaxis de URL de SQLx. Mantén credenciales fuera de archivos versionados.

La CLI de generación deja `application-dev.toml` con un perfil de desarrollo; el `main.rs` generado activa `dev` por defecto si no se define `LINDA_PROFILE`. La demo Petclinic carga `dev` explícitamente.

## Lectura de propiedades

`Environment` ofrece:

- `get(key)` para un `Option<&str>`.
- `contains(key)`.
- `get_or(key, default)`.
- `get_bool(key)`: reconoce `true/1/yes/on` y `false/0/no/off` sin distinguir mayúsculas; valor ausente o inválido devuelve `None`.
- `get_parse<T: FromStr>(key)`: parsea el tipo o devuelve `None` si falta/no parsea.
- `properties()` y `active_profiles()` como vistas de solo lectura.

No hay un esquema global que valide todas las claves desconocidas ni conversión tipada automática al construir `Environment`; cada módulo debe parsear las propiedades que usa y reportar errores.

## Ejemplo para servicio

`application.toml`:

```toml
[application]
name = "catalogo"

[server]
address = "0.0.0.0:8080"

[database]
url = "sqlite://catalogo.db?mode=rwc"
```

`application-prod.toml`:

```toml
[server]
address = "0.0.0.0:8080"

[logging]
level = "info"
```

Arranca con `LINDA_PROFILE=prod cargo run`. No guardes secretos de producción en TOML versionado; usa variables de entorno o un secret manager externo.

## Condiciones de autoconfiguración

- Runtime: `PropertyCondition::equals`, `PropertyCondition::present`, `MissingComponentCondition<T>` y `configure_if` operan sobre `ApplicationContext::environment()` y los beans registrados.
- Compile time: `#[conditional_on_property(...)]` y `#[conditional_on_missing_component(...)]` consultan el entorno del proceso de compilación. No leen `application.toml` en runtime.

Para un nombre punteado, la macro también busca la forma normalizada `LINDA_` + mayúsculas y separadores por `_`. `having_value` por defecto es `"true"`; `match_if_missing` por defecto es `false`. `LINDA_COMPONENT_<NOMBRE>` con `1`, `true`, `yes` u `on` indica que el componente está presente; alternativamente, `LINDA_COMPONENTS` admite una lista separada por comas. El código debe elegir runtime o compile-time según cuándo tenga que variar la condición.
