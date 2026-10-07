# Tareas programadas

Linda incluye un planificador de trabajos en `linda-core`: el equivalente Rust de
`@Scheduled` en Spring. Registras trabajos con nombre, `JobTiming` y un handler async;
`ApplicationContext::start` los lanza en el runtime Tokio actual y
`ApplicationContext::close` los cancela.

## Cuándo usarlo

- Tareas periódicas internas: limpiezas, reconciliaciones, refrescos de caché,
  expiración de datos o informes.
- Trabajo que no debe bloquear una petición HTTP pero tampoco necesita un broker.

El planificador **no** es un sistema de colas: no hay persistencia, reintentos,
distribución entre instancias ni garantía de ejecución única en un clúster. Para eso,
usa un broker o un outbox y deja el trabajo programado como disparador.

## Registrar un trabajo

```rust
use linda::scheduled;

#[scheduled(fixed_rate = "1m", initial_delay = "10s", name = "heartbeat")]
async fn heartbeat() {
    println!("tick");
}
```

El atributo conserva la función y genera `register_heartbeat(&scheduler)`:

```rust
register_heartbeat(context.scheduler())?;
context.start()?;      // lanza el trabajo en el runtime Tokio actual
context.close();       // lo cancela
```

Opciones del atributo:

| Opción | Obligatoria | Descripción |
| --- | --- | --- |
| `fixed_rate = "30s"` | una de las dos | Se ejecuta cada periodo, medido desde el **inicio** de la ejecución anterior. |
| `fixed_delay = "30s"` | una de las dos | Espera el periodo tras **terminar** la ejecución anterior. |
| `initial_delay = "5s"` | no | Retrasa la primera ejecución; por defecto el trabajo arranca de inmediato. |
| `name = "inventory"` | no | Nombre visible en `/actuator/jobs`; por defecto, el de la función. |

Duraciones: `"250ms"`, `"30s"`, `"2m"`, `"1h"`, `"1d"` o un número suelto
interpretado como segundos. El literal se valida **al compilar**, así que un
`"5w"` o un `"-3s"` fallan el build en lugar de desactivarse en silencio. Las mismas
grafías las acepta `linda::core::parse_duration`.

Reglas que valida el macro: función `async`, sin genéricos, sin argumentos, y con
retorno `()` o `Result<(), E: Display>`.

## Trabajos que necesitan dependencias

El macro genera funciones sin capturas. Cuando el trabajo necesita un repositorio,
una configuración o un cliente HTTP, registra una closure con el planificador:

```rust
let repository = repository.clone();
context.scheduler().schedule_with_initial_delay(
    "pet_inventory",
    linda::core::JobTiming::FixedDelay(Duration::from_secs(30)),
    Duration::from_secs(15),
    move || {
        let repository = repository.clone();
        async move {
            let count = repository.find_all().await.map_err(|error| error.to_string())?.len();
            println!("pet inventory: {count} pets");
            Ok(())
        }
    },
)?;
```

El handler es `Fn() -> Future<Output = Result<(), String>>`, clonable y `Send + Sync`,
así que puede capturar `Arc`s y ejecutarse muchas veces. Los errores se registran en
el contador del trabajo; no detienen el planificador.

## Semántica de temporización

| Aspecto | Comportamiento |
| --- | --- |
| `fixed_rate` | El siguiente ciclo empieza `periodo` después de que arrancara el anterior. Un desbordamiento más corto que el periodo comprime la espera; uno más largo ejecuta de inmediato. |
| `fixed_delay` | Se espera `periodo` contando desde que la ejecución **termina**, que es la opción segura cuando el trabajo comparte recursos. |
| Arranque | `start()` lanza todos los trabajos registrados; los registrados después con el planificador en marcha arrancan al vuelo. |
| Parada dura | `shutdown()` (o `close()` del contexto) aborta los trabajos y marca su estado como `stopped`; los contadores siguen visibles. |
| Parada suave | `drain()` / `drain_with_timeout(...)` dejan terminar la ejecución en curso, abortan solo lo que exceda el plazo y devuelven un `ShutdownReport`. |
| Sin runtime | `start()` devuelve `ScheduleError::NoRuntime` y el contexto permanece en fase `Configuring`, así que puede reintentarse. |
| Nombres | Únicos y no vacíos: duplicados devuelven `ScheduleError::DuplicateJob`. |

## Configuración desde el entorno

`scheduling.*` ajusta el planificador sin tocar código. El contexto lo lee en `start()`:

```toml
[scheduling]
enabled = true
drain-timeout = "2s"
```

| Clave | Por defecto | Efecto |
| --- | --- | --- |
| `scheduling.enabled` | `true` | Con `false` los trabajos se registran y siguen visibles en `/actuator/jobs` como `scheduled`, pero no arrancan. |
| `scheduling.drain-timeout` | `0ms` | Plazo que espera un apagado suave a la ejecución en curso antes de abortarla. |

Las duraciones usan la misma sintaxis que `#[scheduled(fixed_rate = "5s")]` (`250ms`,
`30s`, `2m`, `1h`, `1d` o segundos sueltos) y un valor inválido **falla el arranque**
con `ScheduleError::InvalidConfiguration` en lugar de ignorarse:

```
`scheduling.drain-timeout` is invalid: unknown unit `w`; use ms, s, m, h, or d
```

`SchedulingProperties::from_environment(&environment)` permite leerlos a mano cuando
no hay contexto.

## Apagado ordenado

`ApplicationContext::shutdown()` es la vía recomendada al final de `main`: drena los
trabajos y luego cierra el contexto, de modo que `ApplicationClosed` se publica una
sola vez con el planificador ya en reposo.

```rust
application.serve(address).await?;      // Ctrl-C drena primero las peticiones HTTP
let report = context.shutdown().await;  // y después los trabajos en curso
linda::log_info!("{} drenados, {} abortados", report.drained, report.aborted);
```

Durante el plazo de gracia los trabajos afectados pasan a `draining` en
`/actuator/jobs`. `drain_with_timeout` acepta un plazo puntual y `JobScheduler::drain`
usa el configurado; en ambos casos el resultado distingue las ejecuciones que
terminaron (`drained`) de las cortadas al vencer el plazo (`aborted`), y
`report.is_clean()` resume que ninguna se abortó. Un `drain()` con el plazo por defecto
(`0ms`) equivale a `shutdown()`.

## Contadores e introspección

Cada trabajo acumula `executions`, `failures`, `last_duration` y `last_error` (que se
limpia con el siguiente éxito). `JobScheduler::descriptions()` los expone y el starter
`actuator` los publica en `/actuator/jobs`, una extensión de Linda:

```json
{
  "jobs": [
    {
      "name": "heartbeat",
      "timing": "fixedRate",
      "intervalMillis": 60000,
      "initialDelayMillis": 10000,
      "state": "running",
      "executions": 4,
      "failures": 0,
      "lastDurationMillis": 0,
      "lastError": null
    }
  ]
}
```

Sin contexto adjunto el endpoint responde `{"jobs":[]}`. El estado es `scheduled`,
`running`, `draining` o `stopped`. El frontend de Petclinic suma las ejecuciones y las
muestra como `N ejecuciones` en el footer.

## Endurecer un trabajo

- Registra el planificador **antes** de `start()` para que `ApplicationContext`
  arranque los trabajos junto con el resto del ciclo de vida.
- Los handlers no deben hacer `panic`: un pánico mata la tarea y el trabajo deja de
  ejecutarse. Devuelve `Err` para fallos esperables.
- Para trabajos que compiten por la misma base de datos, usa `fixed_delay` y deja
  margen entre ejecuciones.
- Si el proceso se ejecuta en varias instancias, añade un bloqueo compartido (fila en
  base de datos, lease) antes de hacer trabajo no idempotente.

## Ejemplo completo: Petclinic

`examples/petclinic-rust/src/main.rs` combina las dos vías: un trabajo generado por
macro (`heartbeat`, `fixed_rate = "1m"`, `initial_delay = "10s"`) y un trabajo con
closure que captura el repositorio (`pet_inventory`, `fixed_delay = "30s"`). Ambos
aparecen en `/actuator/jobs` y en el test del ejemplo, que arranca el contexto, espera
unas decenas de milisegundos y comprueba que el trabajo rápido se ejecutó y que el
apagado detuvo el planificador.

`application.toml` fija `scheduling.drain-timeout = "2s"`, así que al recibir Ctrl-C la
aplicación drena primero las peticiones HTTP, después deja terminar la ejecución de
`heartbeat` o `pet_inventory` que esté en curso y cierra el contexto, informando en el
log de cuántas ejecuciones se drenaron y cuántas se abortaron.

## Límites actuales

- Sin expresiones cron ni zonas horarias: solo periodo fijo.
- Sin reintentos, backoff, prioridades, límites de concurrencia ni ejecución
  garantizada una sola vez.
- Sin persistencia: los trabajos viven en el proceso y se pierden al parar.
- Sin timeout por ejecución: envuelve el trabajo en `tokio::time::timeout` si lo
  necesitas.
- El drenaje espera a la ejecución en curso, no a la cola: no hay cola de trabajos ni
  reintentos de lo abortado.
