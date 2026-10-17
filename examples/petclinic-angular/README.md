# Petclinic Angular

Frontend Angular standalone para el backend `examples/petclinic-rust`. Incluye listado/búsqueda por mascota, filtros por especie, ficha de paciente, alta, edición, borrado con confirmación, conexión al health check, estados de carga y errores RFC 9457 de Linda.

## Requisitos

- Node.js 22.22.3 o una versión que cumpla el requisito de Angular 22 (`.nvmrc`).
- npm 10 o posterior.
- Rust estable 1.88+, Cargo, SQLite build prerequisites y un compilador C para el backend.

## Ejecutar la app fullstack

Abre dos terminales desde la raíz del repositorio.

**Terminal 1 — API Linda**

```sh
cargo run --manifest-path examples/petclinic-rust/Cargo.toml
```

La API escucha en `http://localhost:8080`, aplica las migraciones SQLite y carga la configuración `dev`. El proxy de Angular conserva el mismo origen en el navegador, así que el flujo normal de desarrollo no necesita CORS.

**Terminal 2 — Angular**

```sh
cd examples/petclinic-angular
npm ci
npm start
```

Abre <http://localhost:4200>. Angular usa peticiones relativas (`/api/v1`, `/actuator`, `/openapi.json`); `proxy.conf.json` reenvía esas rutas a Linda. El browser nunca conecta directamente a `localhost:8080`.

Sin toolchain de Rust puedes explorar la UI con la API de desarrollo incluida, que implementa el mismo contrato (CRUD, actuator, contadores de eventos y OpenAPI):

```sh
cd examples/petclinic-angular
npm ci
npm run preview:api   # escucha en 127.0.0.1:8080
npm start             # en otra terminal
```

```sh
npm test -- --watch=false
npm run build
```

## Contrato con el backend

| Acción de UI | API Linda |
| --- | --- |
| Listar mascotas | `GET /api/v1/pets` |
| Abrir ficha | `GET /api/v1/pets/{id}` |
| Registrar | `POST /api/v1/pets` |
| Editar | `PUT /api/v1/pets/{id}` |
| Eliminar | `DELETE /api/v1/pets/{id}` |
| Indicador de conexión | `GET /actuator/health` |
| Sondas de salud (footer) | `GET /actuator/health/{grupo}` |
| Identidad, perfiles y uptime (footer) | `GET /actuator/info` (`app.*`, `spring.*`) |
| Peticiones al backend (footer) | `GET /actuator/metrics/linda_http_requests_total` |

El cliente muestra los errores `application/problem+json` y aplica los errores de campo de status 422 al formulario. Los controles del navegador mejoran la experiencia; Linda conserva la validación autoritativa.

El footer muestra `app.name`/`app.version`, los perfiles activos (`spring.profiles`) y el uptime (`spring.uptime`, formateado como `2m 05s` o `1d 02h`) de `/actuator/info`; el counter `linda_http_requests_total` de `/actuator/metrics/{name}`, con un `title` que nombra las etiquetas de la serie (`application`, `instance`, `method`, `status`, `uri`) y recuerda que `?tag=key:value` acota la lectura — la misma lectura sirve las dos cosas, así que el tooltip no cuesta una petición más; el total de publicaciones sumado de `/actuator/events` (`N eventos`); las ejecuciones de `/actuator/jobs` (`N ejecuciones`); el número de beans de `/actuator/beans` (`N beans`), que crece cuando los beans condicionales por perfil entran en juego; el nivel efectivo del logger `ROOT` de `/actuator/loggers` (`log INFO`), el ratio de condiciones evaluadas de `/actuator/conditions` (`6/6 reglas`) y las propiedades efectivas de `/actuator/env` (`29 propiedades en 3 fuentes`), que resume la atribución por origen de la configuración. El botón `Recargar configuración` envía `POST /actuator/refresh`: el backend relee sus archivos, re-enlaza sus `#[configuration_properties]`, publica `EnvironmentChangeEvent` y el footer muestra el resumen (`Configuración recargada: 1 propiedad`, los re-bindeados y los que no lo consiguieron); la app refresca sus datos al instante y, si el backend no expone el endpoint, informa del `501` sin perder los valores conocidos. El perfil `dev` del backend tiene además `configuration.refresh-interval = "5s"`, así que editar `application-dev.toml` aplica la configuración sin pulsar nada: el job `linda.configuration-watch` lo detecta y el footer muestra los valores nuevos en su siguiente consulta. El botón `Log` abre un panel con la cola del archivo que escribe el backend (`GET /actuator/logfile?format=json&lines=200`): una línea por registro, el resumen con `N de M líneas`, la ruta y si el endpoint recortó, un botón para releer, y una explicación cuando el backend arrancó sin `logging.file.name` en vez de un cuadro vacío. El footer añade un chip por sonda de salud: el health agregado anuncia sus grupos en `groups`, cada uno se consulta con el resto del sondeo y el chip lleva el color de su respuesta (verde arriba, coral caído, gris sin lectura) y un `title` con lo que preguntó la sonda y los componentes que fallaron cuando contesta que no. Una sonda que responde `503` es una lectura —el mismo documento viaja en el cuerpo—, no un error. La tabla de endpoints del stub y la del framework (`linda_core::endpoints::ACTUATOR_ENDPOINTS`) están obligadas a coincidir: `npm run check:endpoints` compara ids, rutas, métodos, **las rutas declaradas de cada endpoint**, orden y descripciones, y falla nombrando la primera diferencia, así que el panel no puede describir un backend que no existe. `npm run check:stub` cierra el otro lado: arranca el stub en un puerto libre y comprueba que responde **todas** las rutas que declara (una ruta anunciada sin manejador sale como `is not mapped`), que el health agregado anuncia al menos una sonda y que **cada grupo anunciado responde un informe de salud** —200 o el `503` de una sonda caída—, que `GET /actuator/jobs/{name}` publica la misma fila que el listado y que un nombre desconocido da el `404` del backend real. El stub modela además las métricas como series: cada respuesta que escribe se registra con `method`, `status` y la plantilla de ruta que casó (o `none`), las etiquetas comunes de `[management.metrics.tags]` viajan con cada serie y `?tag=key:value` filtra de verdad —el mismo `400` para un filtro que no se puede leer, el mismo `404` para uno que no casa—, así que `check:stub` comprueba también que una lectura publica sus etiquetas, que el filtro acota el contador y que el contador que registra la aplicación (`petclinic_pets_saved_total`) aparece al guardar una mascota.

El botón `Arranque` abre la línea de tiempo del backend (`GET /actuator/startup`): una fila por paso con su duración y su porcentaje del tiempo grabado, los detalles de cada uno, y el resumen con el número de pasos, los milisegundos grabados, la hora de arranque y el paso más lento. Este panel se lee **una sola vez por sesión** —un arranque ya ocurrió— y su botón `Leer de nuevo` repite la lectura cuando se pide. El botón `Rutas` abre el mapa que publica el backend (`GET /actuator/mappings`): una fila por ruta y publicador —la ruta, sus métodos y quién la registró (`app` o el id del endpoint)—, el filtro `Todas`/`Aplicación`/`Actuator` que se envía al backend como `?origin=`, y el resumen con las dos partes (`32 rutas · 37 métodos · 7 de la aplicación · 30 del actuator`) que sigue siendo de ambas aunque el filtro recorte las filas. El botón `Endpoints` abre el índice que publica el backend (`GET /actuator`): una fila por endpoint con su id, su ruta, sus métodos y una línea de qué sirve, los apagados por `management.endpoints.web.exposure.*` en gris y con la etiqueta `desactivado`, el resumen con `N de M endpoints`, el `base-path` y las listas de exposición configuradas, y una explicación cuando el backend movió su `base-path` y ya no responde en `/actuator`. Se lee al abrir el panel y con su botón, no en el sondeo: el índice solo cambia al reconfigurar. El botón `Peticiones` abre el registro de lo servido (`GET /actuator/httpexchanges?limit=20`): una fila por intercambio con hora, método, ruta, estado y duración en milisegundos, las filas de error en rojo, el resumen `N de M peticiones · K en memoria` con los descartes y los errores cuando los hay, y las dos líneas de código que activan la grabación cuando el backend no la trae. Este panel no entra en el sondeo de 30 s: se lee al abrirlo y con su botón `Leer de nuevo`, porque el registro cambia con cada petición. El botón `Tareas` abre el tablero del planificador (`GET /actuator/jobs`): una fila por trabajo con su cadencia —`1m`, `30s` o `cron 0 30 8 * * MON-FRI`—, la hora `HH:MM:SS` de su próxima ejecución cuando el backend la calcula (los trabajos de periodo fijo muestran `—`), su estado, sus ejecuciones —con los fallos entre paréntesis cuando los hay— y la marca `último fallo` con el error del backend; el resumen dice `N tareas · M ejecuciones · K en el calendario`. Se lee al abrir y con su botón `Leer de nuevo`, no en el sondeo, y un `404` explica que el backend no expone `/actuator/jobs`. Todas las llamadas son tolerantes a fallos: si el backend no publica esos endpoints, el indicador de conexión sigue funcionando y el footer oculta lo que no tenga datos. `ApiHealthService` refresca health y el resto de endpoints cada 30 segundos con `forkJoin`; los tests usan `HttpTestingController` para fijar ese contrato.

## Producción

`npm run build` genera archivos estáticos en `dist/petclinic-angular/browser`. Sirve esa carpeta desde un CDN o servidor web y configura el reverse proxy para reenviar `/api/*`, `/actuator/*` y `/openapi.json` a Petclinic. El frontend queda en mismo origen y no requiere CORS. Para un dominio independiente, establece `apiBaseUrl` y `actuatorBaseUrl` en `src/environments/environment.production.ts` para la URL HTTPS de la API y configura `LINDA_CORS__ORIGINS=https://<origen-angular>` en el backend. No añadas comodines ni credenciales si usas bearer tokens.
