# Tareas programadas

Linda incluye un planificador de trabajos en `linda-core`: el equivalente Rust de
`@Scheduled` en Spring. Registras trabajos con nombre, `JobTiming` y un handler async;
`ApplicationContext::start` los lanza en el runtime Tokio actual y
`ApplicationContext::close` los cancela. La cadencia es un periodo fijo
(`fixed_rate`/`fixed_delay`) o una regla de calendario escrita como expresión cron
(`cron = "0 30 8 * * MON-FRI"`, en UTC o en un huso fijo como `zone = "+02:00"`).
Cada trabajo puede reprogramarse desde configuración con `scheduling.jobs.<nombre>.*`,
sin recompilar, y una ejecución que falla puede reintentarse con espera entre intentos.
Un intento puede además llevar **límite de tiempo**, y el planificador se **controla en
caliente**: pausar un trabajo, reanudarlo o lanzarlo una vez sin sacarlo de su cadencia.
Cada trabajo lleva además un **historial acotado de sus últimas ejecuciones** y publica si
tiene una en curso.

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
| `fixed_rate = "30s"` | una de las tres | Se ejecuta cada periodo, medido desde el **inicio** de la ejecución anterior. |
| `fixed_delay = "30s"` | una de las tres | Espera el periodo tras **terminar** la ejecución anterior. |
| `cron = "0 30 8 * * MON-FRI"` | una de las tres | Se ejecuta en cada instante del calendario que acepta la expresión, en UTC. |
| `zone = "+02:00"` | no | Lee la expresión en ese huso: los mismos campos, otro reloj. Solo acompaña a `cron`; un periodo fijo no tiene calendario que leer. |
| `initial_delay = "5s"` | no | Retrasa la primera ejecución; vale para las tres cadencias. Por defecto el trabajo arranca de inmediato. |
| `name = "inventory"` | no | Nombre visible en `/actuator/jobs`; por defecto, el de la función. |
| `retry = 3` | no | Intentos por ciclo cuando una ejecución falla; por defecto uno, o sea sin reintentos. |
| `backoff = "500ms"` | no | Espera antes del segundo intento. Necesita `retry` mayor que uno. |
| `backoff_multiplier = 2` | no | Factor por el que crece esa espera tras cada fallo posterior; `1` la mantiene fija. |
| `timeout = "30s"` | no | Límite de **cada intento**; un intento que lo supera se corta y cuenta como fallo. Sin límite por defecto. |
| `paused = true` | no | Registra el trabajo aparcado: visible y contado, sin ciclar hasta que se reanude. `paused = false` se rechaza porque es lo que hace un trabajo sin la opción. |

Duraciones: `"250ms"`, `"30s"`, `"2m"`, `"1h"`, `"1d"` o un número suelto
interpretado como segundos. El literal se valida **al compilar**, así que un
`"5w"` o un `"-3s"` fallan el build en lugar de desactivarse en silencio. Las mismas
grafías las acepta `linda::core::parse_duration`.

Reglas que valida el macro: función `async`, sin genéricos, sin argumentos, y con
retorno `()` o `Result<(), E: Display>`.

## Expresiones cron

`cron = "…"` sustituye al periodo por una regla de calendario, y el macro la valida
**al compilar** con el mismo parser que usa el planificador en tiempo de ejecución:
una expresión que no se puede leer no se despliega.

Se aceptan cinco campos —`minuto hora día-del-mes mes día-de-la-semana`, con los
segundos en `0`, como escribe un crontab— o seis, con los segundos delante.
Quartz y Spring escriben la forma larga, así que `0 30 8 * * MON-FRI` y
`0 0 3 * * *` son la misma gramática con distinto número de campos. Cada campo admite:

| Forma | Significado |
| --- | --- |
| `*` | Todos los valores del campo. |
| `?` | «Sin valor concreto» (solo día-del-mes y día-de-la-semana). |
| `n` | Un valor. |
| `a-b` | Un rango, ambos extremos incluidos. |
| `a/n`, `*/n`, `a-b/n` | Desde `a` (o el mínimo del campo) cada `n`. |
| `a,b,c` | Una lista; cada elemento puede ser cualquier forma de arriba. |
| `L` | El último día del mes (solo día-del-mes). |

Los meses aceptan `JAN`–`DEC` y los días `SUN`–`SAT` (tres letras, cualquier caja)
además de sus números; en día-de-la-semana, `0` y `7` son domingo. La sintaxis que
este módulo **no** modela se rechaza nombrando el valor ofensor en lugar de leerse
como otra cosa: `W` (el día laborable más cercano), `#` (el enésimo día de la semana
del mes) y `L` fuera de día-del-mes.

Semántica que conviene tener presente:

- **Los días se suman.** Con día-del-mes y día-de-la-semana restringidos, un día vale
  si cumple *cualquiera* de los dos, que es lo que cron ha hecho siempre: `0 0 0 1 * MON`
  es «el día 1 del mes y todos los lunes». Si solo uno está restringido, decide ese.
- **El reloj se elige al registrar.** Sin `zone` la expresión se lee en UTC; con
  `zone = "+02:00"` se leen los mismos campos en ese huso fijo, así que
  `0 30 8 * * MON-FRI` a `+02:00` es `06:30` UTC y lo es toda la temporada, sin reglas
  de verano. El módulo no lleva base de datos de zonas horarias: un nombre como
  `Europe/Madrid` se rechaza con ese motivo en lugar de adivinarse (`CronZone::parse`,
  `ScheduleError::InvalidZone`), porque el offset de un nombre cambia con el calendario
  político y el del huso se escribe a mano en configuración.
- **La búsqueda está acotada.** `next_after` mira hasta `SEARCH_HORIZON_DAYS`
  (2 928 días) y devuelve `None` si nada encaja, que es también la respuesta para una
  expresión imposible como `0 0 0 30 2 *`.
- **Nunca se repite un instante.** La próxima ejecución es **estrictamente posterior**
  al instante de referencia, así que un momento que ya pasó no se recupera: el trabajo
  espera a la siguiente ocurrencia.

Sin macro, las mismas piezas están en `linda::core`:

```rust
use linda::core::JobTiming;

let nightly = JobTiming::cron("0 0 3 * * *")?;   // Result<JobTiming, CronError>
assert_eq!(nightly.period(), None);               // un cron no tiene periodo
assert_eq!(nightly.kind(), "cron");               // el `timing` del payload
let expression = nightly.cron_expression().unwrap();
assert_eq!(expression.expression(), "0 0 3 * * *");
let next = nightly.next_after(std::time::SystemTime::now());

context.scheduler().schedule_cron("nightly", "0 0 3 * * *", || async {
    Ok(())
})?;

// El mismo calendario en otro reloj: las 08:30 de Madrid son las 06:30 UTC.
let local = JobTiming::cron_in("0 30 8 * * MON-FRI", "+02:00")?;
assert_eq!(local.cron_expression().unwrap().zone().offset_seconds(), 7_200);
context.scheduler().schedule_cron_in(
    "morning_round",
    "0 30 8 * * MON-FRI",
    "+02:00",
    || async { Ok(()) },
)?;

// Reprogramar en marcha: el primer ciclo espera la nueva cadencia.
context.scheduler().reschedule("nightly", JobTiming::FixedRate(Duration::from_secs(90)), Duration::ZERO)?;
context.scheduler().reschedule_cron("nightly", "0 0 4 * * *")?;              // en UTC
context.scheduler().reschedule_cron_in("local", "0 30 8 * * *", "+01:00")?; // en invierno
```

`reschedule` recibe el `initial_delay` explícito; las dos variantes de cron conservan
el que el trabajo ya tenía, porque mover un trabajo al calendario no debería reiniciar
cuánto espera antes de su primera ejecución. Reprogramar marca el trabajo como
`overridden`, y una ejecución en curso se aborta y se relanza con la cadencia nueva:
los contadores viven en la entrada del trabajo y sobreviven.

`JobTiming::next_after(instant)` es la única pregunta que hace el bucle de ejecución:
para un periodo fijo contesta `instant + periodo` y para un cron, la siguiente
ocurrencia. Una expresión inválida llega como
`ScheduleError::InvalidCron { expression, reason }`.

Un trabajo cron **no se ejecuta al arrancar**: su primer ciclo espera la primera
ocurrencia. La expresión nombra instantes del calendario, y arrancar el proceso a las
14:00 no convierte las 03:00 en «ahora». Los periodos fijos sí empiezan de inmediato,
que es lo que significa un periodo sin origen en el calendario. Si la expresión no
puede volver a encajar nunca (`0 0 0 30 2 *`), el trabajo pasa a `stopped` con un aviso
en el log en lugar de girar sobre una búsqueda que no encontrará nada.

## Reintentos, límite por intento y espera entre intentos

Una ejecución que devuelve `Err` puede intentarse otra vez antes de que la cadencia
avance. La política es **por trabajo y por ciclo**: el primer intento, y solo si falla,
una espera y otro intento, hasta `max_attempts` veces.

```rust
use linda::core::{JobSettings, JobTiming, RetryPolicy};

context.scheduler().schedule_with_settings(
    "pet_inventory",
    JobTiming::FixedDelay(Duration::from_secs(30)),
    JobSettings::default()
        .with_timeout(Duration::from_secs(15))
        .with_retry(
            RetryPolicy::attempts(3)
                .with_backoff(Duration::from_secs(2))
                .with_multiplier(2),
        ),
    move || async move { sync_inventory().await.map_err(|e| e.to_string()) },
)?;
```

El segundo intento espera `backoff`, el tercero espera `backoff * multiplier`
—o sea, 2 s y 4 s en el ejemplo— y así sucesivamente: la espera crece de forma
geométrica y **satura** en vez de desbordar, así que una política ambiciosa frena el
trabajo en lugar de romperlo. `RetryPolicy::delay_before(intento)` es esa aritmética, y
`RetryPolicy::delay_before(1)` es siempre cero.

Semántica que conviene tener presente:

- **Cada intento es una ejecución.** `executions` cuenta intentos, `failures` cuenta los
  que fallaron y `last_error` guarda el último fallo; un intento que acierta limpia el
  error. Así un trabajo que necesitó tres vueltas se ve en `/actuator/jobs`, en vez de
  esconderse como un éxito más.
- **La cadencia se mide desde el primer intento.** Con `fixed_rate` de 30 s y dos
  reintentos de 2 s, la siguiente ejecución empieza 30 s después del primero, así que el
  reintento come del hueco en lugar de empujar el ciclo.
- **Los intentos están acotados y respetan la parada.** Entre intentos se comprueba el
  estado del planificador, de modo que un trabajo que falla siempre no impide que un
  `shutdown` o un drenaje terminen.
- **Sin política, un intento.** `RetryPolicy::default()` es `none()`: un trabajo
  registrado con `schedule` no reintenta nada.
- **Solo los errores se reintentan.** Un pánico no: mata la tarea, como siempre. Un
  trabajo que devuelve `()` no tiene error que reintentar, así que el macro solo acepta
  `retry` en funciones con un retorno `Result<(), E>`.

### Límite por intento

`with_timeout(plazo)` acota **cuánto puede durar un intento**, no el ciclo: el
planificador envuelve la ejecución en `tokio::time::timeout` y, si el handler no
termina a tiempo, el future se descarta y el intento se registra como un fallo con
`last_error` = `timed out after 15s`. A partir de ahí la política de reintentos decide
lo de siempre: sin política no hay segundo intento, y con ella la espera del `backoff`
y el siguiente intento siguen exactamente igual. Un `fixed_rate` de 30 s con límite de
15 s y dos reintentos nunca ocupa el hueco más de 45 s, que es la aritmética que hace
útil el límite: acota lo peor que puede pasar, no lo que suele pasar.

El límite corta el *future*; un handler que se quede bloqueado dentro de una llamada
síncrona (un `std::thread::sleep`, un driver que no cede) no se puede interrumpir desde
Tokio. Para trabajo de verdad pesado, usa operaciones async que respeten la
cancelación.

Desde configuración es un campo más de la tabla:

```toml
[scheduling.jobs.pet_inventory]
timeout = "15s"
```

Cero se **rechaza** al aplicar la tabla (`the timeout must be greater than zero`): un
límite de cero cortaría cada intento antes de empezar, que no es una configuración
sino una trampa.

Desde configuración, las mismas tres piezas:

```toml
[scheduling.jobs.pet_inventory]
max-attempts = 3
backoff = "2s"
backoff-multiplier = 2
```

`apply_schedules` mezcla la tabla con la política en vigor —retocar solo `backoff` de un
trabajo que ya reintenta funciona— y **rechaza** un `backoff` escrito para un trabajo que
acaba con un solo intento: sería una configuración que no decide nada, y se informa
dónde está escrita (`scheduling.jobs.<nombre>.max-attempts`). Lo mismo comprueba el
macro al expandir: `backoff` sin `retry` mayor que uno no compila.

## Control en caliente

Un planificador en producción necesita tres gestos, y ninguno exige recompilar ni
reiniciar:

```rust
let scheduler = context.scheduler();

scheduler.pause("pet_inventory")?;   // deja de arrancar ciclos; el trabajo sigue ahí
scheduler.run_now("pet_inventory")?; // ejecútalo una vez, en pausa o no
scheduler.resume("pet_inventory")?;  // devuélvelo a su cadencia
```

- **`pause(nombre) -> Result<JobState, ScheduleError>`** detiene la **cadencia**, no el
  intento en vuelo: si el trabajo está ejecutándose, ese intento termina (o se corta por
  su `timeout`) y después el trabajo se queda quieto. El estado `paused` sobrevive a
  `start()` y a `shutdown()`, así que arrancar el planificador no despierta a un trabajo
  que alguien mandó parar; `resume` es el único camino de vuelta.
- **`resume(nombre)`** es idempotente: un trabajo que no estaba en pausa sigue
  `scheduled` o `running` y la llamada no hace nada. Con el planificador en marcha, el
  trabajo se respawnea al momento; con el planificador parado vuelve a `scheduled` y lo
  arranca el siguiente `start()`. Sin runtime devuelve `ScheduleError::NoRuntime`.
- **`run_now(nombre)`** lanza una ejecución suelta con los mismos intentos, el mismo
  límite y los mismos contadores que un ciclo. Funciona sobre un trabajo en pausa y **no
  lo reanuda**: es el «hazlo ya, sin devolverlo a la cadencia» de quien arregla una
  incidencia.
- Un nombre desconocido devuelve `ScheduleError::UnknownJob(nombre)` en las tres, con el
  nombre dentro del error.

Un trabajo también puede **nacer aparcado**, sin pasar por `pause`: con
`JobSettings::default().with_paused(true)`, con `paused = true` en el atributo o con
`scheduling.jobs.<nombre>.paused = true` en la configuración. El estado es el mismo que
deja una pausa —`paused`, contadores y cadencia intactos—, con la diferencia de que el
trabajo nunca llega a arrancar, que es lo que quiere un despliegue que empieza con un
informe parado y lo arranca a mano. La tabla es la que manda en el arranque: un campo
`paused` que no aparece deja el estado como esté, así que un trabajo que un operador
aparcó a mano no lo despierta una recarga que solo retocaba su cadencia, y un
`paused = false` es el gesto explícito para devolverlo.

Desde el starter `actuator`, los tres gestos tienen ruta:

```
GET  /actuator/jobs/{name}
POST /actuator/jobs/{name}/run
POST /actuator/jobs/{name}/pause
POST /actuator/jobs/{name}/resume
```

La lectura de un trabajo suelto publica la misma fila que el listado, campo por campo:
el listado es un tablero y `GET /jobs/{name}` es la lectura de quien pregunta por uno,
y las dos salen de la misma foto para que no puedan discrepar.

La respuesta es el trabajo serializado tal como quedó, el mismo documento que publica
`/actuator/jobs` para esa fila. Estados de error: `404` con
``no job named `X` is registered`` si el nombre no existe, `501` con
`no application context` si el starter no tiene contexto adjunto, `500` con el mensaje
del planificador cuando la acción no pudo ejecutarse (por ejemplo, lanzar sin runtime
Tokio), y `202 Accepted` con `{"name": …, "state": "removed"}` si el trabajo desapareció
entre la acción y la lectura. Las rutas viven bajo la misma exposición que `/jobs`:
`management.endpoints.web.exposure.include = ["jobs"]` las publica juntas.

El panel **Tareas** del dashboard Angular tiene un botón por fila —*Ejecutar*, y
*Pausar* o *Reanudar* según el estado— y una línea de estado con la frase que devolvió el
backend; el estado `paused` se pinta como una etiqueta junto al nombre.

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
| `cron` | Cada instante que la expresión acepta, buscado con `next_after` desde la referencia; un momento que ya pasó no se recupera. |
| Reintentos | Un ciclo intenta la ejecución hasta `max_attempts` veces, esperando el backoff entre intentos; cada intento cuenta y la cadencia se mide desde el primero. |
| Límite por intento | Con `timeout`, cada intento se corta al vencer el plazo y cuenta como fallo (`timed out after …`), con la política de reintentos por encima. |
| Pausa | `pause(nombre)` deja el trabajo en `paused`: no vuelve a arrancar mientras siga así, y sus contadores y su cadencia se conservan. Un trabajo puede registrarse ya aparcado. |
| Historial | Cada trabajo recuerda sus últimas 8 ejecuciones (`JobScheduler::RUNS_KEPT`), la más reciente primero, con su instante de inicio, su duración y el error con el que terminó. Es un anillo: lo más viejo cae, así que la memoria no crece con el tiempo. |
| En curso | `description.in_flight` dice si un intento **de ese trabajo** está ejecutándose ahora; el contador global del planificador (`in_flight()`) sigue siendo el que espera un drenaje. |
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
| `scheduling.jobs.<nombre>.fixed-rate` | — | Reprograma el trabajo a ese periodo, medido desde el inicio de cada ejecución. |
| `scheduling.jobs.<nombre>.fixed-delay` | — | Reprograma el trabajo a ese periodo tras terminar cada ejecución. |
| `scheduling.jobs.<nombre>.cron` | — | Mueve el trabajo al calendario con esa expresión. |
| `scheduling.jobs.<nombre>.zone` | `UTC` | Huso fijo (`"+02:00"`, `"-03:30"`, `"UTC"`) en el que se lee la expresión de ese trabajo. |
| `scheduling.jobs.<nombre>.initial-delay` | — | Retraso de la primera ejecución; se puede retocar sin tocar la cadencia. |
| `scheduling.jobs.<nombre>.timeout` | — | Límite de cada intento; un intento que lo supere se corta y cuenta como fallo. Cero se rechaza. |
| `scheduling.jobs.<nombre>.paused` | — | `true` registra —o deja— el trabajo aparcado; `false` devuelve a su cadencia uno que lo estuviera. Si no aparece, el estado no se toca. |
| `scheduling.jobs.<nombre>.max-attempts` | `1` | Intentos por ciclo; por debajo de `2` no hay reintentos. |
| `scheduling.jobs.<nombre>.backoff` | — | Espera antes del segundo intento; con `max-attempts = 1` se rechaza al aplicar. |
| `scheduling.jobs.<nombre>.backoff-multiplier` | `1` | Factor por el que crece el backoff tras cada fallo. |
| `scheduling.jobs.<nombre>.enabled` | — | `false` cancela el trabajo; `true` no hace nada, porque un trabajo solo está registrado si el código lo registró. |

```toml
[scheduling]
enabled = true
drain-timeout = "2s"

[scheduling.jobs.heartbeat]
fixed-rate = "30s"          # en vez de cada minuto

[scheduling.jobs.morning_round]
cron = "0 30 8 * * MON-FRI"
zone = "+02:00"             # 08:30 en Madrid, 06:30 UTC

[scheduling.jobs.pet_inventory]
initial-delay = "0s"        # se queda con su fixed-delay de 30s
paused = true               # arranca aparcado; se reanuda a mano
timeout = "15s"             # ningún intento pasa de 15s
max-attempts = 3            # y con tres intentos de 2s, 4s…
backoff = "2s"

[scheduling.jobs.legacy_report]
enabled = false             # cancela un trabajo del build
```

Cada entrada es **parcial**: los campos que no escribe conservan el valor con el que el
trabajo se registró, así que una tabla puede retocar solo `initial-delay` sin reafirmar
la cadencia, y al revés. Un campo desconocido, dos cadencias en la misma entrada, un
`zone` sin `cron` o un valor mal formado **fallan el arranque** nombrando la clave
completa (`scheduling.jobs.heartbeat.freq`). Un nombre que ningún trabajo de este build
lleva **no** es un error: se informa como `notRegistered`, porque una entrada obsoleta
no debe impedir que la aplicación arranque.

El contexto aplica la tabla en `start()` —antes de lanzar nada, así que la cadencia en
vigor es la de configuración desde el primer ciclo— y también después de cada recarga:
`/actuator/refresh` y el vigilante de `configuration.refresh-interval` vuelven a
aplicarla, de modo que editar `scheduling.jobs.*` en un fichero mueve la cadencia en
caliente. A mano, `context.apply_schedules()` devuelve un informe por entrada:

```rust
for report in context.apply_schedules()? {
    println!("{}", report.summary());   // `heartbeat -> fixedRate every 30s`
}
```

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
      "overridden": true,
      "intervalMillis": 30000,
      "cron": null,
      "zone": null,
      "timeoutMillis": 20000,
      "maxAttempts": 3,
      "backoffMillis": 2000,
      "backoffMultiplier": 2,
      "nextRun": null,
      "nextRunMillis": null,
      "initialDelayMillis": 10000,
      "state": "running",
      "inFlight": false,
      "executions": 4,
      "failures": 1,
      "lastDurationMillis": 0,
      "lastError": "timed out after 20s",
      "runs": [
        {
          "started": "2026-10-08T06:30:00.000Z",
          "startedMillis": 1791444700000,
          "durationMillis": 0,
          "error": null
        },
        {
          "started": "2026-10-08T06:29:00.000Z",
          "startedMillis": 1791444640000,
          "durationMillis": 20000,
          "error": "timed out after 20s"
        }
      ]
    }
  ]
}
```

Un trabajo cron publica `"timing": "cron"` con `intervalMillis: null`, la expresión
tal como se escribió en `cron`, su huso en `zone` (`null` cuando lee UTC) y la siguiente
ocurrencia en `nextRun` (ISO-8601) y `nextRunMillis`; los trabajos de periodo fijo dejan
esos cuatro en `null`. `overridden` dice si la cadencia en vigor no es la del
registro —la movió un override o un `reschedule`—, que es la diferencia entre «así se
escribió» y «así se desplegó»; `maxAttempts`/`backoffMillis`/`backoffMultiplier`
publican la política de reintentos en vigor (`maxAttempts: 1` es «sin reintentos») y
`timeoutMillis` el límite de cada intento (`null` cuando no hay). Sin contexto
adjunto el endpoint responde `{"jobs":[]}`. El estado es `scheduled`, `running`,
`paused`, `draining` o `stopped`. `inFlight` dice si un intento de ese trabajo está
en curso ahora mismo, y `runs` publica el historial de ejecuciones —la más reciente
primero, con su instante en ISO-8601 y en milisegundos, su duración y su error— que es
lo que responde a «¿qué ha pasado con este trabajo?» sin esperar a que vuelva a fallar. El frontend de Petclinic suma las ejecuciones en el
footer (`N ejecuciones`) y su panel **Tareas** pinta una fila por trabajo con la
cadencia, la próxima ejecución del calendario, el límite por intento y el último fallo,
si lo hay.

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

`examples/petclinic-rust/src/main.rs` combina todas las vías: tres trabajos generados
por macro —`heartbeat` (`fixed_rate = "1m"`, `initial_delay = "10s"`), `morning_round`
(`cron = "0 30 8 * * MON-FRI"`, en UTC) y `local_morning` (la misma regla con
`zone = "+02:00"`, o sea 06:30 UTC)—, un trabajo con closure que captura el repositorio
(`pet_inventory`, `fixed_delay = "30s"`) y el barrido de caché que registra la
auto-configuración. Todos aparecen en `/actuator/jobs` y en el test del ejemplo, que
comprueba las descripciones, que cada trabajo de calendario publica su expresión y su
próxima ocurrencia —08:30 UTC y 06:30 UTC, ambas en día laborable—, que el huso viaja
en la expresión, y que el apagado detuvo el planificador.

El ejemplo arranca `pet_inventory` **aparcado** por configuración
(`paused = true`) y `local_morning` aparcado por el propio atributo (`paused = true`), y
su test comprueba que ninguno de los dos ha ciclado en absoluto, que `run_now` ejecuta el
primero una vez dejándolo en pausa, que el historial guarda esa ejecución sin error, y
que `resume` lo devuelve a su cadencia.

El ejemplo también demuestra los reintentos y el límite por las dos vías:
`morning_round` los lleva en el atributo
(`retry = 3, backoff = "1m", backoff_multiplier = 3, timeout = "30s"`) y
`pet_inventory` los recibe de la configuración (`timeout = "15s"` incluido). El test del
ejemplo, además, controla el planificador vivo: pausa `pet_inventory`, comprueba que su
estado es `paused`, lo lanza con `run_now` (el contador sube y el trabajo sigue en
pausa), lo reanuda y confirma que un nombre desconocido se rechaza. `application.toml` fija
`scheduling.drain-timeout = "2s"` y reprograma el despliegue con
`[scheduling.jobs.heartbeat] fixed-rate = "30s"` —el test comprueba que el periodo en
vigor es 30s y que el trabajo aparece como `overridden`— y
`[scheduling.jobs.pet_inventory] initial-delay = "0s"` más
`max-attempts = 3` con `backoff = "2s"`, que retocan la primera ejecución y la política
sin tocar la cadencia. Al recibir Ctrl-C la aplicación drena primero las peticiones
HTTP, después deja terminar la ejecución de `heartbeat` o `pet_inventory` que esté en
curso y cierra el contexto, informando en el log de cuántas ejecuciones se drenaron y
cuántas se abortaron.

## Límites actuales

- Husos por offset, no por nombre: `zone = "+02:00"` se honra exacto, pero
  `Europe/Madrid` no se resuelve (haría falta una base de datos de zonas y sus reglas
  de verano cambian; el offset sí se puede escribir en configuración).
- Reintentos con backoff por trabajo, pero sin circuit breaker, sin reparto entre
  instancias, sin prioridades ni límites de concurrencia, y sin ejecución garantizada
  una sola vez.
- Sin persistencia: los trabajos viven en el proceso y se pierden al parar.
- El límite por intento corta el future, no un bloqueo del sistema operativo: un handler
  que no cede el control no se puede interrumpir desde Tokio.
- La pausa y el historial viven en memoria, como el resto del planificador: un reinicio
  vuelve a registrar los trabajos en su estado de arranque —que `paused` puede fijar— y
  el historial empieza vacío. Para que un trabajo no se registre en absoluto está
  `enabled = false`.
- El drenaje espera a la ejecución en curso, no a la cola: no hay cola de trabajos ni
  reintentos de lo abortado.
