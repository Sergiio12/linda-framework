# Macros de Linda: referencia práctica

Las macros de Linda son proc-macros que generan helpers Rust en compilación. No escanean el proyecto ni inyectan propiedades en runtime. Los paths generados referencian `::linda`; conserva ese nombre como crate directo si usas las macros (no renombres la dependencia sin comprobar la expansión con `cargo expand`).

## `#[component]` e `#[inject]`

`#[component]` acepta structs named, tuple y unit, y genera `Type::from_context(&ApplicationContext, ...) -> Result<Type, ContextError>`. Los beans se guardan como `Any + Send + Sync` por tipo concreto; para depender de un trait de almacenamiento, usa un wrapper concreto como `RepositoryHandle` en vez de inyectar directamente un trait object.

- Un campo con `#[inject]` debe ser `Arc<T>`, `Option<Arc<T>>` o `Vec<Arc<T>>`.
- `Arc<T>` es requerido: usa resolución por tipo y devuelve error si falta/ambiguo.
- `Option<Arc<T>>` usa resolución opcional; devuelve `None` si falta o si la búsqueda por tipo es ambigua.
- `Vec<Arc<T>>` recoge todos los beans de ese tipo en orden estable de nombre; una colección puede estar vacía.
- `#[inject(name = "pet_repository")]` resuelve un bean requerido/optional por nombre; no está permitido en `Vec<Arc<T>>`.
- Los campos sin `#[inject]` se convierten en argumentos normales de `from_context`; `context` siempre es el primer argumento.

```rust
#[component]
struct PetService {
    #[inject(name = "pet_repository")]
    repository: Arc<RepositoryHandle<Pet, i64>>,
    #[inject]
    fallback: Option<Arc<FallbackService>>,
    #[inject]
    hooks: Vec<Arc<Hook>>,
    clock: Arc<dyn Clock>, // no se reconoce como inyección: se pasa como argumento
}

let service = PetService::from_context(&context, clock)?;
```

El ejemplo de `clock` ilustra únicamente que un campo no anotado se convierte en argumento; el tipo concreto debe cumplir los límites y la construcción que requiera tu app. La macro no fabrica ni registra dependencias.

El atributo de campo se consume. La forma sintáctica genérica `Arc<T>` se reconoce por el nombre final de cada segmento de tipo; la comprobación final del tipo Rust también exige que la resolución sea compatible con el campo.

## `#[rest_controller]`, rutas y extractores

Sobre un struct genera `from_context` y `LINDA_BASE_PATH`; sobre un `impl` **inherente** genera `linda_register_routes(router, Arc<Self>)`, `linda_route_descriptions()` y una constante de ruta base. Para un controller con dependencias, anota el struct con `#[component]` y el bloque `impl` con `#[rest_controller("/api/v1/pets")]`. No apliques ambos macros al struct: los dos generan `from_context`.

```rust
#[component]
struct PetController {
    #[inject]
    service: Arc<PetService>,
}

#[rest_controller("/api/v1/pets")]
impl PetController {
    #[get("")]
    async fn list(&self) -> Json<Vec<Pet>> { /* ... */ }

    #[get("/:id")]
    async fn get(&self, Path(id): Path<i64>) -> Result<Json<Pet>, StatusCode> { /* ... */ }

    #[post]
    async fn create(&self, Json(input): Json<NewPet>) -> (StatusCode, Json<Pet>) { /* ... */ }
}

let controller = Arc::new(PetController::from_context(&context)?);
let router = PetController::linda_register_routes(Router::new(), controller);
let descriptions = PetController::linda_route_descriptions();
```

Restricciones:

- Solo se generan GET, POST, PUT, PATCH y DELETE. Una ruta HTTP por método; no hay overload de un handler con varios verbos.
- El método es `async`, no genérico y tiene exactamente el receiver compartido `&self`.
- Cada parámetro adicional es un argumento tipado; Axum debe poder interpretarlo como extractor. La primera posición de body debe respetar las reglas de extractores Axum.
- El tipo de retorno debe convertirse en una respuesta Axum (`IntoResponse`); rustc verifica el bound generado.
- `#[get("/x")]` especifica endpoint. Sin argumento de ruta, la macro usa el nombre del método (`#[get] async fn list...`).
- Se aceptan barras iniciales/finales en base y endpoint; se normalizan al unirlos, garantizando ruta absoluta.
- Atributos que no son rutas se preservan. El controller debe registrarse explícitamente en startup.

El handler generado clona un `Arc<Self>` y llama al método. `RouteDescription` informa path y verbo para OpenAPI. `from_router` no descubre routes escritas a mano: agrega metadata manualmente.

### `#[pre_authorize("role-a,role-b")]`

Úsalo en un método de ruta dentro del `impl` anotado. Roles vacíos/solo separadores dan error de compilación. Se valida el set con lógica OR (al menos uno). El handler generado intenta extraer `Extension<Claims>`:

- sin claims: 401;
- claims presentes, sin rol requerido: 403;
- algún rol coincidente: invoca el controller.

No valida firma ni token. Debe ejecutarse `jwt_auth` antes (o usarse middleware `jwt_rbac_auth`), que añade claims verificadas. Necesita la feature `security`. Fuera de un `rest_controller impl`, el atributo `pre_authorize` conserva el ítem, no lo protege.

## `#[configuration]` y `#[bean]`

Se aplican a un `impl` inherente y sus métodos. `#[configuration]` genera `register_beans(&self, context)`; si cualquier factory es async, el método generado también es async. Hay que llamar ese método explícitamente.

```rust
#[configuration]
impl AppConfiguration {
    #[bean]
    fn repository() -> PetRepository {
        PetRepository::new()
    }

    #[bean(name = "pet_service", depends_on = "repository")]
    fn service(context: &ApplicationContext) -> Result<PetService, ContextError> {
        let repository = context.get_named::<PetRepository>("repository")?;
        Ok(PetService::new(repository))
    }
}

let configuration = AppConfiguration;
configuration.register_beans(&context)?;
context.start()?;
```

- El nombre por defecto del bean es el nombre del método factory. `name` lo cambia.
- `depends_on = "a,b"` registra nombres de dependencias que `ApplicationContext::start()` valida y topológicamente ordena. No inyecta argumentos automáticamente ni reordena la ejecución de los métodos factory. Registra primero factories que una factory necesite resolver con `context.get_named` durante su ejecución.
- Una factory puede ser asociada o de instancia con `&self`/`&mut self`; puede recibir como máximo un `&ApplicationContext` inmutable y ningún otro argumento.
- Debe devolver un valor; puede devolver `Result<T, E>` cuando `E: Error + Send + Sync + 'static`.
- No se admiten factories genéricas, unsafe, variádicas, con receiver por valor ni impls de trait.
- Los nombres se comprueban para duplicados dentro del bloque; duplicados en el contexto se informan en runtime. El método `register_beans` está reservado para el código generado.

## `#[derive(Repository)]`

Genera únicamente `Entity<Id>::id()`, no un backend de persistencia. En structs named selecciona el único campo `#[id]` o, si no lo hay, un campo llamado `id`. En tuple structs selecciona el único `#[id]` o el primer campo. Requiere que el tipo ID implemente `Clone`; enum, unit structs, structs sin campo identificador y múltiples `#[id]` no son compatibles. El atributo `#[id]` toma precedencia sobre la convención `id`.

## `#[derive(linda::Validate)]`

Con la feature `validation` habilitada, el derive implementa el trait `linda::validation::Validate` a partir de `#[validate(required)]`, `email`, `length(min = N, max = N)` y `range(min = N, max = N)`. Úsalo con `linda::validation::ValidatedJson<T>` para rechazar JSON inválido antes de entrar al handler. Las constraints soportadas por tipo, errores Problem Details, límites y ejemplos están en [Validación de solicitudes](validacion.md).

## `#[configuration_properties]`

Enlaza propiedades externalizadas en un struct con campos nombrados y genera `ConfigurationProperties` más `from_environment`:

```rust
#[configuration_properties(prefix = "app.pet")]
struct PetProperties {
    name: String,
    #[property(default = "10")]
    capacity: u32,
    tags: Vec<String>,
    owner: Option<OwnerProperties>,
}
```

Cada campo lee `app.pet.<campo>`, los structs anidados un nivel más, `Vec<T>` espera valores separados por comas y `Option<T>` es opcional. `bool` acepta `true/1/yes/on` y `false/0/no/off`. Los errores son `MissingProperty`, `InvalidValue` y `ExpectedObject` con la clave completa. No requiere ninguna feature: el código generado solo depende de `linda::core`. Detalles y registro como bean en [Configuración](configuracion.md).

## `#[event_listener]`

Convierte una función libre en un listener de eventos y genera su registrador `register_<nombre>`:

```rust
use linda::event_listener;

#[event_listener]
fn log_pet_saved(event: &PetSaved) {
    println!("pet saved: {}", event.name);
}

let _listeners = [register_log_pet_saved(&context)];
```

El parámetro debe ser una referencia compartida (`&PetCreated`); el macro rechaza funciones `async`, genéricas, con retorno, con `self` o con más de un argumento. El registrador devuelve un `EventSubscription`: mientras viva, el listener recibe eventos. Semántica de entrega, eventos de ciclo de vida e introspección en [Eventos de aplicación](eventos.md).

## `#[profile]`

Marca un ítem como condicional a los perfiles activos y añade un bloque inherente con `PROFILES`, `BEAN_NAME` y `matches_active_profile(&Environment)`:

```rust
#[profile("dev", "!prod")]
#[component]
struct DemoDataset {
    #[inject]
    repository: Arc<PetRepository>,
}

let dataset = Arc::new(DemoDataset::from_context(&context)?);
context.register_named_arc_if_profile(
    DemoDataset::BEAN_NAME,
    DemoDataset::PROFILES,
    dataset,
    vec!["pet_repository".to_owned()],
)?; // `Ok(None)` cuando ningún perfil coincide
```

Las expresiones son literales de cadena con semántica OR: `"dev"` coincide si está activo, `"!prod"` si no lo está y `"default"` si no hay perfiles activos. El macro rechaza listas vacías, expresiones en blanco, `"!"` suelto, duplicados y tipos genéricos. Para exigir todas las expresiones usa `Environment::matches_all_profiles` o `ProfileCondition::all`. Detalles en [Configuración](configuracion.md#perfiles-y-beans-condicionales).

## `#[scheduled]`

Marca una función `async` sin argumentos como trabajo de fondo y genera su registrador `register_<nombre>`:

```rust
use linda::scheduled;

#[scheduled(fixed_rate = "1m", initial_delay = "10s", name = "heartbeat")]
async fn heartbeat() {
    println!("tick");
}

register_heartbeat(context.scheduler())?;
```

Exige exactamente una de `fixed_rate`, `fixed_delay` o `cron` —`#[scheduled(cron = "0 30 8 * * MON-FRI")]` ejecuta el trabajo en cada instante que acepta la expresión, en UTC, y `#[scheduled(cron = "0 30 8 * * MON-FRI", zone = "+02:00")]` lee los mismos campos en ese huso fijo (solo acompaña a `cron`)—, acepta `initial_delay`, `name`, `zone`, `paused = true` (registra el trabajo aparcado), `timeout = "30s"` (límite de **cada intento**) y los tres ajustes de reintento (`retry = 3`, `backoff = "1m"`, `backoff_multiplier = 2`, que exigen un trabajo con retorno `Result<(), E>`) y valida durante la expansión tanto el literal de duración (`"250ms"`, `"30s"`, `"2m"`, `"1h"`, `"1d"` o segundos sueltos) como el de cron, que pasa por el mismo parser que usa el planificador. Rechaza funciones no `async`, genéricas, con argumentos o con un retorno distinto de `()` / `Result<(), E: Display>`, y rechaza `backoff` sin `retry` mayor que uno, `retry` sobre una función que no puede fallar, un `timeout` de cero (`timeout = "0s"`) y `paused = false`, porque ninguna de esas cosas decidiría nada en tiempo de ejecución. Para trabajos que necesitan dependencias, registra una closure con `JobScheduler::schedule` o `JobScheduler::schedule_cron`. Detalles en [Tareas programadas](tareas-programadas.md).

## `#[transactional]`

Ver detalle y ejemplo de repositorio en [Datos y transacciones](datos.md). En resumen: método async, `Result<T,E>`, exactamente un argumento `&SqliteDatabase`, `&PostgresDatabase`, `&MySqlDatabase`, `&MariaDbDatabase`, `&MssqlDatabase` o `&OracleDatabase`, y `E: From<linda::data::sqlx::Error>` (`RepositoryError` ya lo cumple). Crea el binding `transaction` (o el nombre elegido), commitea con éxito y revierte en error. El cuerpo debe utilizar APIs repository `*_in_transaction`. Requiere el starter `data-*` del motor del parámetro.

## `#[linda_application]` y tests Tokio

`#[linda_application]` solo modifica una función llamada `main` que sea async: añade `#[tokio::main]` vía la fachada si no existe ya un atributo Tokio main. Funciones sync/no-main se conservan.

`#[linda_web_test]` y `#[linda_data_test]` requieren una función async y añaden `#[tokio::test]`; eliminan un `#[test]` ordinario para evitar doble atributo. No configuran base de datos, entorno ni `TestContext` automáticamente. El atributo Tokio test preexistente se conserva. La feature `test` expone estas macros y helpers.

## `#[derive(RelationalRecord)]`

Genera automáticamente `linda::data::RelationalRecordContract` para persistencia mapeada por columnas en los **6 motores soportados** (`PostgreSQL`, `MySQL`, `MariaDB`, `Microsoft SQL Server`, `Oracle` y `SQLite`), infiriendo `SqlColumnKind`, anulabilidad (`Option<T>`), valores SQL y decodificación segura desde `RelationalRow`:

```rust
use linda::{RelationalRecord, Repository};

#[derive(Clone, Debug, Repository, RelationalRecord)]
#[relational(table = "customer_orders")]
pub struct OrderRecord {
    #[id]
    pub id: i64,
    #[column(name = "customer_email")]
    pub email: String,
    pub total_cents: i64,
    pub notes: Option<String>,
    pub paid: bool,
}
```

## Autoconfiguración condicional

Las macros se ejecutan al compilar el crate consumidor:

```rust
#[conditional_on_property(name = "feature.cache", having_value = "true")]
fn install_cache() { /* ... */ }

#[conditional_on_missing_component(name = "cache")]
struct DefaultCache;
```

`conditional_on_property` compara texto exacto; por defecto `having_value = "true"`, `match_if_missing = false`. Busca la propiedad literal y su forma `LINDA_` normalizada. `conditional_on_missing_component` elimina el ítem si existe `LINDA_COMPONENT_CACHE=1|true|yes|on` o `cache` aparece en `LINDA_COMPONENTS`. Son variables del **proceso de build**, no valores de perfiles TOML. Para decidir configuración en runtime utiliza `PropertyCondition`, `MissingComponentCondition<T>` o `configure_if` de `linda-autoconfigure`.
