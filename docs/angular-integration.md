# Aplicación fullstack Angular + Linda

El repositorio incluye una app real de ejemplo en `examples/petclinic-angular` conectada con `examples/petclinic-rust`. Angular es el frontend SPA, Linda/Axum es la API JSON y SQLx/SQLite guarda los pacientes. Se despliegan como procesos separados y se comunican por HTTP; el workspace Rust no compila ni sirve los assets Angular automáticamente.

## Ejecutar localmente

Requisitos: Rust estable 1.88+, SQLite build prerequisites, Node.js 22.22.3+ y npm 10+. Para Angular se fijó CLI/framework 22.2.1; `.nvmrc` indica la versión de Node probada en el ejemplo.

Abre dos terminales desde la raíz del repositorio.

**API Rust:**

```sh
cargo run --manifest-path examples/petclinic-rust/Cargo.toml
```

Petclinic escucha en `0.0.0.0:8080`, ejecuta las migraciones y sirve `/api/v1/pets`, Actuator y OpenAPI. El proxy de desarrollo mantiene el mismo origen en el navegador y evita necesitar CORS.

**Frontend Angular:**

```sh
cd examples/petclinic-angular
npm ci
npm start
```

Abre <http://localhost:4200>. El script `start` enlaza `0.0.0.0:4200`, acepta el host del preview, activa `proxy.conf.json` y reenvía `/api/*`, `/actuator/*` y `/openapi.json` a Linda. En navegador las peticiones siempre usan rutas relativas; no hay `localhost` codificado en el servicio Angular. El proxy se ejecuta en el proceso servidor Angular, no en el browser.

Comprobaciones del frontend:

```sh
npm test -- --watch=false
npm run build
```

El detalle de componentes y ejecución está en [`examples/petclinic-angular/README.md`](../examples/petclinic-angular/README.md). Los endpoints de Actuator están documentados en [Operación](operacion.md); el ejemplo registra `app.name`/`app.version` con `Actuator::with_info` e instrumenta el router para que el counter de peticiones exista.

## Funcionalidad del ejemplo

La SPA proporciona listado en orden alfabético, búsqueda por nombre/especie/id, filtro por especie, vista de ficha, alta, edición y borrado con confirmación. Incluye skeleton/loading, estado vacío, reintento de red, un indicador que consulta `/actuator/health`, un footer que muestra la identidad, los perfiles activos y el uptime publicados en `/actuator/info` junto al counter `linda_http_requests_total` de `/actuator/metrics/{name}`, el total de eventos de `/actuator/events`, las ejecuciones de `/actuator/jobs`, el número de beans de `/actuator/beans`, el nivel del logger `ROOT` de `/actuator/loggers`, el ratio de condiciones evaluadas de `/actuator/conditions` (`3/4 reglas`), el número de propiedades y fuentes de `/actuator/env` (`15 propiedades en 4 fuentes`), un panel **Configuración** que lee `GET /actuator/env` y `GET /actuator/configprops` y muestra cada fuente con sus valores y cada prefijo enlazado con `#[configuration_properties]` (todo enmascarado por el backend y con recarga al abrir), un panel **Código QR** que pide `GET /actuator/qr?format=json` y muestra la imagen que dibuja el servidor para la dirección del backend (con enlaces para abrir el SVG o el PNG y un aviso explícito cuando el backend no expone el endpoint), las entradas en caché y el ratio de aciertos que resume `/actuator/caches` con un botón **Vaciar caché** que emite `DELETE /actuator/caches/{name}` por cada caché que el backend reporte (y avisa cuando el backend no expone el endpoint), un panel **Log** que pide `GET /actuator/logfile?format=json&lines=200` y lista la cola del archivo que el backend escribe con `logging.file.name` (una línea por registro, el resumen diciendo `2 de 3 líneas · logs/petclinic.log · solo la cola`, y un botón para releer; un backend sin archivo explica dónde se activa en vez de mostrar un cuadro vacío), un panel **Arranque** que pide `GET /actuator/startup` **una sola vez por sesión** y muestra la línea de tiempo del backend (una fila por paso con su duración y su porcentaje del tiempo grabado, los detalles en monoespaciado, y el resumen `3 pasos · 12.00 ms grabados · 07:31:40 · el más lento: database`; un backend que no grabó su arranque explica `with_startup_recording` en vez de mostrar una tabla vacía), un panel **Rutas** que pide `GET /actuator/mappings` al abrirse y lista lo que el backend responde —una fila por ruta y publicador con sus métodos y quién la publica (`app` o el id del endpoint)—, con el filtro `Todas`/`Aplicación`/`Actuator` enviado al backend como `?origin=` (no escondido en el cliente), el resumen `27 rutas · 32 métodos · 7 de la aplicación · 25 del actuator` y la explicación de un backend que no publica el endpoint, un panel **Endpoints** que pide `GET /actuator` al abrirse y lista los 18 endpoints con su ruta, sus métodos y una línea de qué sirven (los apagados por la exposición en gris y con la etiqueta `desactivado`; el resumen dice `1 de 2 endpoints · base /actuator` y las listas `include`/`exclude` cuando las hay, y un backend cuyo `base-path` está movido explica que no responde en `/actuator`), un panel **Peticiones** que pide `GET /actuator/httpexchanges?limit=20` al abrirse y muestra una fila por intercambio —hora, método, ruta, estado y duración—, con el resumen `2 de 3 peticiones · 50 en memoria` y los descartes y errores cuando los hay (un backend que no graba explica cómo activar `with_exchange_recording` en vez de mostrar una tabla vacía), un botón que llama a `POST /actuator/refresh` y resume la recarga (`Configuración recargada: 2 propiedades · 2 re-bindeados`) —el perfil `dev` del backend también relee sus archivos solo cada 5 s (`configuration.refresh-interval`), así que el footer refleja un archivo editado a mano en su siguiente consulta—, y navegación con deep links. La API de datos es real: no se usa un mock ni almacenamiento del navegador.

| Interacción | Request del frontend | Contrato de Petclinic |
| --- | --- | --- |
| Listar | `GET /api/v1/pets` | `Pet[]` |
| Ver ficha | `GET /api/v1/pets/{id}` | `Pet` o 404 |
| Alta | `POST /api/v1/pets` | JSON `{ name, species }` → 201 |
| Editar | `PUT /api/v1/pets/{id}` | JSON `{ name, species }` → 200 |
| Eliminar | `DELETE /api/v1/pets/{id}` | 204 |
| Conexión | `GET /actuator/health` | `UP` / `DOWN` |
| Identidad y uso (footer) | `GET /actuator/info`, `GET /actuator/metrics/linda_http_requests_total` | `{"app":{"name","version"}}` y `COUNT` del counter |
| Código QR (footer) | `GET /actuator/qr` y `GET /actuator/qr?format=json` | SVG del servidor y `{"url","svg"}` |
| Configuración (footer) | `GET /actuator/env`, `GET /actuator/configprops` | `propertySources` con `value`/`origin` y `prefixes` con `type` |
| Log (panel) | `GET /actuator/logfile?format=json&lines=200` | `{"path","size","lines","returned","truncated","content"}`; `404` sin archivo configurado |
| Arranque (panel) | `GET /actuator/startup` | `{"capacity","recorded","dropped","startedAt","totalDurationMicros","returned","steps":[…]}`; `404` sin grabación activada. Se lee una vez por sesión |
| Endpoints (panel) | `GET /actuator` | `{"basePath","exposed","total","exposure","endpoints":[{"id","path","href","methods","enabled","description"}]}`; `404` si el backend movió su `base-path`. Se lee al abrir el panel |
| Peticiones (panel) | `GET /actuator/httpexchanges?limit=20` | `{"capacity","recorded","dropped","errors","successes","returned","exchanges":[…]}`; `404` sin grabación activada. Se lee al abrir el panel, no en el sondeo |
| Cachés (footer) | `GET /actuator/caches`, `DELETE /actuator/caches/{name}` | `{"caches":[{"name","entries","statistics"}]}` y `204` |

El formulario verifica campos para orientar al usuario y el backend sigue siendo autoridad: `ValidatedJson` rechaza valores incorrectos con 422 RFC 9457 `application/problem+json`. Angular muestra el `detail`, marca los errores de `errors[]` en el campo y maneja 404, caída de red y fallos inesperados. El frontend nunca reemplaza seguridad/validación del servidor.

## Configuración y CORS

`src/environments/environment.ts` configura `apiBaseUrl: '/api/v1'`. Se deja relativo a propósito: el proxy de desarrollo y el reverse proxy de producción son los únicos que conocen el host interno de Linda.

El proxy basta para el flujo normal `ng serve`: Angular recibe la llamada en su propio origen y el servidor de desarrollo reenvía el request a Rust. No hace falta habilitar CORS en el perfil de desarrollo. Para desplegar Angular y la API en orígenes diferentes, configura `apiBaseUrl` y `actuatorBaseUrl` en `src/environments/environment.production.ts` para el host HTTPS de la API y añade al backend una allow-list exacta, por ejemplo `LINDA_CORS__ORIGINS=https://app.example.com`.

Petclinic aplica `CorsPolicy` solo cuando `cors.origins` contiene uno o más origins; la allow-list se ejecuta después de registrar también `/openapi.json`, health y métricas. También puedes declarar `origins = ["https://app.example.com"]` en la tabla `[cors]` de `application.toml`. No acepta `*` ni habilita credenciales por defecto. Mantener ambos en el mismo origen mediante proxy normalmente es más simple y seguro.

## Cachés en el footer

El panel **Log** lee la cola del archivo que el backend escribe: `ApiHealthService.loadLogFile(lines)` pide `/actuator/logfile?format=json&lines=<n>` —200 por defecto, y el sondeo de 30 s también trae esa cola— y el panel lista una línea por registro (el salto final del archivo no cuenta como línea), con el resumen `N de M líneas · ruta` y `solo la cola` cuando el endpoint recortó. Un `404` significa «este backend no escribe archivo»: no borra lo último leído y el panel explica que se activa con `logging.file.name`. El fallback de preview no tiene un archivo real, así que guarda la cola de su propia actividad en memoria y sirve el mismo contrato —mismo nombre de archivo, misma línea `LEVEL target message`, mismo `?lines=`— para que el panel se vea sin toolchain de Rust. Las pruebas del servicio cubren las líneas que pide el panel, el `truncated` del endpoint y el `404` de un backend sin archivo.

El panel **Arranque** lee la línea de tiempo que sirve `/actuator/startup` y es el único que **no vuelve a preguntar**: un arranque ya ocurrió, así que `toggleStartup()` lo lee la primera vez que se abre y las siguientes muestran lo leído; el botón `Leer de nuevo` está para cuando alguien quiere repetir la lectura a propósito. Cada fila es un paso con su duración en milisegundos y su porcentaje del **tiempo grabado** —no del reloj de pared, porque lo que no se grabó no se puede repartir—, y el resumen nombra el paso más lento, que es el dato que se lleva quien mira el panel. Las pruebas del servicio fijan el documento y el `404` como «no disponible»; las del componente, las filas, el orden, los detalles y que abrir el panel dos veces solo pide una lectura.

El panel **Endpoints** lee el índice de descubrimiento: `ApiHealthService.loadEndpoints()` pide `GET /actuator`, guarda el documento y marca `endpointsAvailable`. Como el registro de peticiones, **no entra en el sondeo de 30 s**: el índice solo cambia cuando alguien reconfigura y reinicia el backend, así que se lee al abrir el panel y con su botón. La tabla muestra el id, la ruta (con sus métodos en gris) y la descripción que publica el backend; las filas con `enabled: false` salen atenuadas y con la etiqueta `desactivado`, que es exactamente lo que el índice existe para contar. El resumen añade las listas `include`/`exclude` configuradas. Un `404` no borra lo último leído y explica la causa habitual: `management.endpoints.web.base-path` movió los endpoints a otro prefijo. Las pruebas del servicio fijan el documento, el `404` como «no disponible» y el estado de carga; las del componente, las filas, la etiqueta de desactivado y el mensaje del backend movido. El fallback de preview publica la misma tabla que el framework —mismos ids, rutas, métodos, orden y descripciones— y `npm run check:endpoints` lo comprueba leyendo las dos fuentes, así que el panel del preview no puede describir un backend distinto del real.

El panel **Rutas** lee el mapa que sirve `/actuator/mappings`: `ApiHealthService.loadMappings(origin)` pide el documento —con `?origin=` cuando el panel filtra— y marca `mappingsAvailable`. Se lee al abrir y con su botón, no en el sondeo: el mapa solo cambia cuando el backend reconfigura sus rutas. La tabla muestra la ruta, sus métodos y el publicador (`app` para la aplicación, el id del endpoint para el framework, destacado en una etiqueta), y el resumen separa las dos partes (`7 de la aplicación · 25 del actuator`) porque un total único no diría de quién es cada ruta; cuando hay filtro, la cabecera lo dice y los totales siguen siendo de los dos lados —el backend publica `routesByOrigin` completo aunque las filas vengan recortadas—. Un `404` explica que el backend no publica el endpoint (exposición o versión) sin borrar lo último leído. Las pruebas del servicio fijan el documento, el `?origin=` que se envía y el `404`; las del componente, las filas, el publicador, el filtro y el mensaje de un backend sin el endpoint.

El panel **Peticiones** lee el mismo registro que sirve `/actuator/httpexchanges`: `ApiHealthService.loadExchanges(limit)` pide `GET /actuator/httpexchanges?limit=<n>` —20 filas por defecto—, guarda el documento y marca `exchangesAvailable`. **No forma parte del sondeo de 30 s**: el registro cambia con cada petición y leerlo cada medio minuto solo para un panel que suele estar cerrado gastaría una llamada sin que nadie mire; se lee al abrir el panel y cuando el botón **Leer de nuevo** lo pide. La tabla muestra hora (`HH:MM:SS.mmm`), método, ruta, estado y la duración con dos decimales, y pinta en rojo las filas que el backend marca como error. El resumen dice `N de M peticiones · K en memoria` y añade `X descartadas` y `Y errores` cuando el recorder tuvo que descartar o vio fallos: son los números que evitan leer una lista recortada como si fuera todo lo que pasó. Un `404` significa «este backend arrancó sin `with_exchange_recording`»: el panel no borra lo último leído y publica las dos líneas de código que lo activan. Las pruebas del servicio fijan el límite que se pide, el `404` como «no disponible» y el contrato del documento; las del componente, una fila por intercambio con su color y el texto de un backend sin registro.

El panel **Tareas** lee el tablero del planificador: `ApiHealthService.loadJobsBoard()` pide `GET /actuator/jobs`, guarda el documento y marca `jobsBoardAvailable`, y, como el resto de paneles de descubrimiento, **no forma parte del sondeo de 30 s** —la lista de trabajos solo cambia al reconfigurar el backend—, se lee al abrir el panel y con su botón `Leer de nuevo`. La tabla muestra una fila por trabajo con la cadencia que un lector compara: `1m`, `30s` o `cron 0 30 8 * * MON-FRI @ +02:00`, esta última destacada en verde para que un calendario no se confunda con un periodo —el huso que el backend publica en `zone` viaja en la propia cadencia para que la expresión no sea ambigua—; la columna `Próxima` pinta la hora `HH:MM:SS` de `nextRun` cuando el backend la publica y `—` en los trabajos de periodo fijo, cuyo siguiente ciclo depende de la ejecución anterior: el instante llega en UTC y se suma el offset para leerlo en el reloj en que se escribió la expresión, así que `06:30` UTC con `+02:00` se muestra como `08:30:00`, que es lo que espera quien escribió las 08:30. Las ejecuciones llevan los fallos entre paréntesis y la marca `último fallo` con el error cuando lo hubo, y un trabajo cuya cadencia no es la del registro se marca con la etiqueta `reprogramada` (`overridden` en el payload). Un trabajo que reintenta lleva un `×N` junto a la cadencia, con la espera entre intentos en el `title` (`3 intentos, espera 2s antes del siguiente`), sacado de `maxAttempts`/`backoffMillis`; los que no reintentan no llevan chip. El resumen del encabezado dice `N tareas · M ejecuciones · K en el calendario` y añade `1 reprogramada por configuración`, `2 con reintentos` y los fallos totales cuando los hay. Un `404` significa «este backend no publica el endpoint»: no borra lo último leído y el panel explica que se revisa `management.endpoints.web.exposure.include`. Las pruebas del servicio fijan el documento, el cron con su próxima ejecución y el `404`; las del componente, las cadencias, la hora, el `—`, la relectura al reabrir y el texto de un backend sin el endpoint. El fallback de preview sirve cuatro trabajos —los tres de periodo fijo y el `morning_round` del calendario, con su `nextRun` calculado al vuelo saltando el fin de semana— para que el panel se vea sin toolchain de Rust.

El footer resume el estado de la caché del backend con dos datos de `/actuator/caches`: entradas almacenadas y el ratio de aciertos **ponderado** por número de consultas (una caché con 10 lecturas al 50% pesa diez veces más que otra con una, así que no es una media de medias), y lo omite mientras el backend no tenga gestor de caché. `ApiHealthService.clearCaches()` pide primero la lista de nombres y después un `DELETE /actuator/caches/{name}` por cada uno —los nombres se percent-encodean, así que un nombre con espacios sigue siendo un segmento válido—, informa del resultado (`2 cachés vaciadas`, `No hay cachés que vaciar`, o el motivo del fallo, incluido `el backend no expone /actuator/caches` en un 501) y provoca un sondeo inmediato para que las entradas se vean a cero sin esperar al tick (los contadores de aciertos son de toda la vida de la caché y solo sube `clears`). Un backend sin el endpoint no rompe el botón: lo explica. El fallback de preview modela la misma caché del listado, así que los contadores se mueven al crear y borrar mascotas.

## Panel de configuración

El botón `Configuración` del footer abre un panel que junta las dos vistas del actuator que responden «¿qué configuración está en uso y quién la aporta?». `ApiHealthService.loadConfiguration()` pide `/actuator/env` —cada fuente de mayor a menor prioridad con sus valores y su `origin`— y `/actuator/configprops` —los structs enlazados con `#[configuration_properties]`, con su tipo Rust— en un `forkJoin` tolerante: un backend sin el endpoint de configprops (404) sigue mostrando el entorno, y al revés. El resumen del encabezado cuenta valores, fuentes, prefijos y perfiles activos; los valores se pintan ya enmascarados porque el backend los enmascara antes de enviarlos, y cada apertura vuelve a leer, igual que el panel del QR, para que una recarga de `/actuator/refresh` se vea sin esperar al siguiente sondeo. El ejemplo Rust registra `CacheProperties` (prefijo `cache`, tabla `[cache]`) y `CorsProperties` (prefijo `cors`) y, en sus tests, `ClinicProperties`/`ContactProperties`, que es la forma que el panel hace visible; el fallback de preview sirve el mismo contrato, incluida la tabla `[cache]` en las fuentes del entorno y en los prefijos enlazados. El panel muestra así el mismo `cache.default-ttl = 30s` (y las overrides `cache.names.pets.ttl = 5s` y `cache.names.pets.sync = true`) que usa el gestor, y el barrido programado (`linda.cache-sweep`) aparece con los demás trabajos.

## Código QR del backend

El botón `Código QR` del footer abre un panel con el símbolo que dibuja `GET /actuator/qr`; `ApiHealthService.loadQrCode()` pide la variante JSON (`?format=json`) para conocer la dirección que el símbolo realmente codifica y distinguir un backend antiguo (404) de uno inalcanzable. La etiqueta `<img>` apunta a `/actuator/qr` en el mismo origen, así que el proxy de desarrollo y el reverse proxy de producción la reenvían como cualquier otro endpoint del actuator; cada apertura añade un token (`?t=`) para que el navegador no reutilice una imagen cacheada cuando una recarga cambió `server.address`. En el ejemplo Rust el destino sale de `server.address` reescrito a la IP de la máquina; para fijar una dirección pública, usa `Actuator::with_qr_url("https://petclinic.example.com")`. El fallback de preview (`scripts/preview-api.mjs`) sirve `scripts/qr-sample.svg`, generado por el encoder real para `http://localhost:4200`, de modo que el panel funciona sin toolchain de Rust.

## Contrato, errores y OpenAPI

`src/app/core/pet-api.service.ts` centraliza los verbs HTTP y modelos TypeScript. El servicio usa `/api/v1/pets`, y el detalle se solicita por id en vez de asumir que el listado siempre tiene datos frescos. Los formularios envían los nombres JSON Rust `name` y `species`.

El documento API está en <http://localhost:4200/openapi.json> durante desarrollo (reenviado por proxy) o en <http://localhost:8080/openapi.json>. `OpenApiOperation` en Linda documenta responses de forma manual; el derive de validación aún no infiere JSON Schema ni los contratos TS. No se regenera el frontend de forma automática al cambiar handlers: actualiza los modelos/servicios de Angular junto con la API.

## Producción

`npm run build` produce static assets en `examples/petclinic-angular/dist/petclinic-angular/browser`. Sirve esa carpeta en Nginx, CDN o un servidor estático y configura el mismo host para:

- servir Angular y devolver `index.html` para las rutas SPA;
- reenviar `/api/*` a la API Linda;
- reenviar `/actuator/*` y `/openapi.json` solo cuando deban exponerse.

Con mismo origen, conserva `apiBaseUrl: '/api/v1'` y no requiere CORS. Con orígenes distintos, usa una allow-list exacta y HTTPS; CORS no autentica clientes ni sustituye autorización. SQLite del ejemplo es apropiado para demo/desarrollo, pero revisa almacenamiento, backups, concurrencia, migraciones y disponibilidad antes de producción.

## Seguridad y alcance de Petclinic

El ejemplo conecta de extremo a extremo el CRUD de mascotas, persistencia SQLite, validación de request y UI. No incluye cuentas de usuario, login, sesiones ni refresh tokens. La ruta `/api/v1/pets/admin` es un ejemplo protegido y no aparece en la UI; los endpoints CRUD del demo son públicos. La app productiva debe decidir autenticación/autorización, secretos, rate limiting, auditoría y autorización por mascota/usuario antes de exponer datos reales.

Para una aplicación derivada, protege cada operación en el backend con `jwt_auth` o `jwt_rbac_auth`; un guard de Angular solo mejora la experiencia y no constituye una frontera de seguridad. `#[pre_authorize]` comprueba roles de claims ya verificadas, pero no valida por sí mismo la firma del JWT. Mantén secretos y sesiones en el servidor según el modelo de amenazas y usa un interceptor Angular para adjuntar bearer tokens únicamente si corresponde.

`WebApplication::with_openapi()` publica `/openapi.json`. Las operaciones protegidas pueden declararse con `.bearer_auth()` para documentar el esquema HTTP Bearer y el requisito en OpenAPI; eso documenta el contrato, pero no instala middleware ni protege la ruta. Linda no infiere automáticamente todos los esquemas ni genera el cliente Angular: mantén la especificación y los modelos del frontend sincronizados.
