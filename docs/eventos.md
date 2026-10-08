# Eventos de aplicación

Linda incluye un bus de eventos tipado en `linda-core`. Es el equivalente Rust de
`ApplicationEventPublisher` y `@EventListener` de Spring: cualquier valor `'static`
puede publicarse y cualquier componente puede reaccionar sin acoplarse al emisor.

## Cuándo usarlo

- Desacoplar efectos secundarios de la ruta principal: métricas, auditoría, logs de
  dominio o invalidación de cachés después de un `save` o un `delete`.
- Reaccionar al ciclo de vida (`ApplicationStarted`, `ApplicationClosed`) para
  calentar cachés, anunciar disponibilidad o registrar el arranque.
- Componer módulos que no deben importarse entre sí: el módulo A publica, el módulo B
  decide si le interesa.

El bus **no** sustituye a una cola de mensajes: la entrega es en proceso, síncrona y
sin persistencia. Para trabajo asíncrono o entre procesos, publica un evento que
encauce el trabajo hacia tu infraestructura (un `tokio::spawn`, una tabla de outbox o
un broker).

## Publicar y escuchar

```rust
use linda::core::{ApplicationContext, Environment};

#[derive(Debug, Clone)]
struct PetSaved {
    id: i64,
    name: String,
}

let context = ApplicationContext::new(Environment::default());

// Se suscribe y devuelve un handle: mientras viva, el listener recibe eventos.
let subscription = context.on_event::<PetSaved>(|event| {
    println!("pet {} saved", event.id);
});

let invoked = context.publish_event(PetSaved { id: 7, name: "Aurora".to_owned() });
assert_eq!(invoked, 1);

// Dejar caer el handle (o llamar a `cancel()`) da de baja el listener.
drop(subscription);
assert_eq!(context.publish_event(PetSaved { id: 8, name: "Bruno".to_owned() }), 0);
```

`EventBus` es clonable: `ApplicationContext::event_bus()` devuelve el bus compartido, y
cada clon observa las mismas suscripciones. Petclinic lo registra además como bean
(`context.register(context.event_bus().clone())`) para que los servicios reciban un
`Arc<EventBus>` por `#[inject]` y publiquen sin conocer el contexto.

## Macro `#[event_listener]`

El atributo convierte una función libre en un listener y genera su registrador
`register_<nombre>`:

```rust
use linda::event_listener;

#[event_listener]
fn log_pet_saved(event: &PetSaved) {
    println!("pet saved: {}", event.name);
}

// En el arranque, antes de `context.start()` si además quieres ver ApplicationStarted:
let _listeners = [register_log_pet_saved(&context)];
```

Reglas que valida el macro:

- una sola función, sin `async` ni genéricos;
- exactamente un parámetro, por referencia compartida (`&PetCreated`), sin `self` ni `&mut`;
- sin valor de retorno, para que un publish no pueda fallar a medias.

El original se conserva (marcado `#[allow(dead_code)]`, igual que el registrador) para
que puedas llamarlo también desde un test o desde otro listener.

## Semántica de entrega

| Aspecto | Comportamiento |
| --- | --- |
| Tipos | Coincidencia exacta: un listener de `AnimalCreated` no recibe `PetCreated`. Rust no tiene subtipos en tiempo de ejecución; usa un enum de payloads para agrupar variantes. |
| Orden | Orden de suscripción, por tipo de evento. |
| Reentrada | Permitida: un listener puede suscribirse, publicar o consultar el contexto. El publish en curso no cambia de lista. |
| Errores | Los handlers no devuelven `Result`; gestionan sus propios fallos. Un `panic` cancela los handlers restantes de ese publish y se propaga al emisor. |
| Concurrencia | El bus es `Send + Sync`. El evento puede ser cualquier valor `'static`, no hace falta `Send` si nunca cruza hilos. |
| Contadores | `listener_count::<E>()`, `publication_count::<E>()` y `published_events()` siguen informando después de dar de baja un listener. |

## Eventos de ciclo de vida

`ApplicationContext` publica dos eventos propios:

| Evento | Cuándo | Campos | Equivalente Spring |
| --- | --- | --- | --- |
| `ApplicationStarted` | Dentro de `start()`, tras validar el grafo y liberar el lock del registro. Idempotente: `start()` repetido no lo republica. | `profiles`, `started_at` | `ApplicationStartedEvent` |
| `ApplicationClosed` | En `close()`, solo la primera vez. Después el bus se limpia y las suscripciones vivas dejan de recibir. | `closed_at` | `ContextClosedEvent` |

```rust
#[linda::event_listener]
fn log_application_started(event: &linda::core::ApplicationStarted) {
    println!("ready with profiles [{}]", event.profiles.join(", "));
}

let _listeners = [register_log_application_started(&context)];
context.start()?;   // publica ApplicationStarted
```

Registrar listeners antes de `start()` es lo que permite observar el arranque; los
registrados después siguen funcionando para eventos de dominio.

## Introspección con Actuator

El starter `actuator` publica `/actuator/events`, una extensión de Linda (Spring Boot
no tiene equivalente): lista cada tipo de evento visto por el bus del contexto
adjunto, con listeners vivos y publicaciones acumuladas.

```json
{
  "events": [
    { "type": "petclinic_rust::ApplicationStarted", "listeners": 1, "publications": 1 },
    { "type": "petclinic_rust::PetSaved", "listeners": 2, "publications": 4 }
  ]
}
```

Sin contexto adjunto responde `{"events":[]}`. El frontend de Petclinic suma esas
publicaciones y las muestra en el footer como `N eventos`, así que crear o borrar
mascotas en la UI mueve el contador.

## Ejemplo completo: Petclinic

`examples/petclinic-rust/src/main.rs` define `PetSaved` y `PetDeleted`, los publica
desde `PetService` (create/replace/patch/delete), y registra tres listeners antes de
`start()`: uno de arranque y dos de dominio. El bus llega al servicio por inyección:

```rust
#[component]
struct PetService {
    #[inject]
    repository: Arc<PetRepository>,
    #[inject]
    events: Arc<linda::core::EventBus>,
}
```

## Límites actuales

- No hay jerarquía de eventos, prioridades ni listeners asíncronos.
- No hay entrega diferida ni reintentos: si un handler falla, ese efecto se pierde.
- Los listeners viven en el proceso; no hay descubrimiento por escaneo de módulos, la
  suscripción es siempre explícita.
- `/actuator/events` describe el bus, no un historial: no guarda los eventos pasados.
