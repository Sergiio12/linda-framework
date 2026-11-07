# Linda Studio: análisis del proyecto y decisiones de integración

## Alcance de la revisión

Se han revisado los manifiestos del workspace y de la fachada, la arquitectura documentada, el contexto de aplicación, el entorno, los contratos de repositorio, el builder HTTP, las macros y sus consumidores de ejemplo (el antiguo Petclinic, ahora retirado), el extractor de validación, el cliente de pruebas y la configuración de Actuator. Este es un análisis arquitectónico orientado a construir una aplicación consumidora; no es una auditoría exhaustiva de seguridad ni una certificación de todos los algoritmos del repositorio.

## 1. Qué es realmente Linda

Linda es un framework backend escrito en Rust, inspirado en las convenciones de Spring/Spring Boot. **No es Spring Framework portado literalmente**, no ejecuta Java y no depende de una JVM. Utiliza bibliotecas del ecosistema Rust: Tokio para ejecución async, Axum para HTTP, serde para serialización y SQLx en los adaptadores que lo requieren.

El workspace separa doce paquetes publicables: Core, dos paquetes de macros, autoconfiguración, seis starters, la fachada y la CLI. Las aplicaciones de ejemplo tienen su propio workspace y no forman parte de los paquetes de la biblioteca. Linda Studio mantiene esa separación.

La versión declarada es `0.1.0` y el MSRV declarado es Rust `1.88`. Esto no prueba que una versión concreta esté publicada en crates.io ni promete estabilidad de API. La aplicación utiliza dependencias con versión y ruta al checkout.

## 2. Arquitectura observada

| Capa | Responsabilidad | Consecuencia para una aplicación |
| --- | --- | --- |
| `linda-core` | IoC, entorno, ciclo de vida, eventos, tareas, registros de operación y numerosas primitivas adicionales | Construir un composition root; no asumir que registrar metadatos crea instancias automáticamente. |
| `linda-macros` | Generación de código para componentes, controladores, repositorios, validación y más | Las macros eliminan repetición, pero no sustituyen el wiring explícito. |
| `linda-autoconfigure` | Condiciones y aplicación runtime de configuraciones | La aplicación decide qué configuraciones aplicar. |
| `linda-autoconfigure-macros` | Gates evaluados en compilación | No confundirlos con condiciones por petición o lectura runtime del TOML. |
| `linda-starter-web` | Reexports Axum, `WebApplication`, metadatos y OpenAPI | Reutilizar el router real del framework. |
| `linda-starter-data` | Contrato asíncrono `Repository<T, Id>`, memoria, SQL y catálogos | Elegir un adapter; no asumir ORM ni creación automática de esquema. |
| `linda-starter-validation` | Derive `Validate`, `ValidatedJson`, Problem Details | Validar DTOs en el límite de transporte. |
| `linda-starter-actuator` | Salud, métricas y diagnósticos operativos | Activar instrumentación y restringir exposición explícitamente. |
| `linda-starter-security` | Identidad y políticas de seguridad | No confundir documentación OpenAPI con autenticación instalada. |
| `linda-starter-test` | HTTP en proceso, contexto y mocks | Probar la misma función que construye el router ejecutable. |
| `linda` | Fachada condicionada por features | No habilitar `all` por comodidad en una aplicación pequeña. |
| `cargo-linda` | Generación y herramientas de desarrollo | La CLI no es una dependencia de ejecución del sitio. |

La superficie del repositorio es amplia: incluye numerosas primitivas especializadas y generadores. Que una primitiva o un catálogo exista no implica que esté instalado automáticamente, conectado a un proveedor externo o listo para un despliegue regulado. La web se centra en las capacidades básicas que puede explicar y ejercitar con claridad.

## 3. IoC y ciclo de vida

`ApplicationContext` comparte su registro mediante `Arc` y locks. Los beans son singleton; pueden registrarse por tipo o por nombre. La resolución por tipo puede ser ambigua si hay varios registros nombrados. `get_optional` devuelve `None` también ante ambigüedad, por lo que no conviene emplearlo para ocultar errores de wiring.

La secuencia es `Configuring → Running → Stopped`. `start()` verifica dependencias y ciclos y congela el registro; no descubre componentes, no instancia factories y no realiza escaneo de clases. `#[component]` genera `from_context`, pero la aplicación debe invocarlo.

Studio registra explícitamente:

```text
project_store
  └─ project_service
       └─ studio_controller
```

El router se construye una vez y los handlers comparten las instancias mediante `Arc`. Cada prueba crea su propio contexto y repositorio.

## 4. HTTP y datos

`#[rest_controller]` sobre un `impl` genera el registro de rutas y sus descripciones. `WebApplication` produce OpenAPI a partir de las rutas y los esquemas explícitos añadidos por la aplicación.

Studio utiliza `InMemoryRepository<Project, u64>` y el derive `Repository`. La memoria es deliberada: no necesita credenciales ni base de datos para aprender. Los datos se pierden al reiniciar el proceso. Como el adapter usa un `HashMap`, el servicio ordena por ID antes de publicar la lista. Los identificadores se asignan con un contador atómico. La edición se realiza con PUT, conserva el identificador y exige que exista el registro. Un mutex asíncrono serializa las mutaciones Rust para que un PUT no recree una fila eliminada concurrentemente. Las ediciones no tienen control optimista de versión: entre dos ediciones válidas gana la última.

`NewProject` requiere un nombre no vacío, de hasta 80 caracteres. `ValidatedJson` rechaza entradas inválidas con Problem Details. El servicio normaliza los espacios exteriores. Se limita el body a 16 KiB. Los nombres insertados se escapan antes de renderizarlos y se ha probado una entrada con apariencia de HTML para evitar una regresión XSS.

El backend Rust sirve el frontend compilado con `ServeDir` de tower-http sobre el router de Linda. Las rutas hash permiten recargar cualquier sección sin reescribir rutas de API hacia el HTML.

## 5. Operación y seguridad

Actuator incorpora el contexto, el mapa de rutas, un health check de uptime y métricas HTTP. El TOML expone únicamente `health`, `info`, `metrics` y `mappings`; no expone `env`, `refresh` ni controles de gestión mutables.

Studio es un **laboratorio público de ejemplo sin autenticación**, no una aplicación multiusuario lista para producción. Para publicarlo con escrituras reales se necesitarían, al menos:

- autenticación y autorización;
- almacenamiento persistente y política de retención;
- cuotas y límites de frecuencia/capacidad;
- TLS en el proxy de entrada;
- separación de endpoints operativos y red privada cuando corresponda;
- endurecimiento de cabeceras, CSP y observabilidad adaptada al despliegue;
- pruebas de carga, revisión de dependencias y política de actualizaciones.

No se presentan cifras de rendimiento inventadas ni se afirma que una feature documentada implemente por sí sola una política completa de seguridad.

## 6. Eventos, tareas y límites

El bus de eventos es síncrono y local al proceso; sus suscripciones tienen ciclo de vida y no son una cola persistente. El planificador no garantiza una sola ejecución distribuida. Los registros de arranque e intercambios necesitan instrumentación explícita y no persisten entre procesos. Estas limitaciones se explican en la web en lugar de atribuirle todas las propiedades de Spring.

Studio no instala tareas o eventos que no necesita: su demostración mínima cubre IoC, web, datos, validación y operación sin añadir comportamientos irrelevantes.

## 7. Frontend y modo de demostración

El frontend es TypeScript con Vite, CSS adaptable, fuentes locales e iconos SVG. No requiere servicios externos ni fuentes de Google. Incluye rutas navegables, cuatro guías, catálogo filtrable, modales con control de foco, búsqueda con teclado, cambio de tema persistente, estados vacíos y de error, ejemplos, playground y un panel operativo.

Todas las llamadas del navegador son relativas al origen (`/api`, `/actuator`). En desarrollo, Vite las reenvía a `127.0.0.1:8081` desde el servidor; el navegador del visitante nunca intenta alcanzar su propio localhost. El servidor escucha en `0.0.0.0` y admite los hosts de preview `*.e2b.app`.

Existe un proceso Node **opcional y explícito** porque el entorno de trabajo no dispone de Rust/Cargo. Se etiqueta como `mode: demo`, devuelve `X-Linda-Mode: demo` y la interfaz indica que **no ejecuta Rust**. No se activa por fallback silencioso, no forma parte del binario Rust y no pretende replicar todo Actuator. Su OpenAPI se identifica como subconjunto de demostración.

El panel **Estado del backend** lee `/actuator/health`, `/actuator/info`, `/actuator/metrics` y `/actuator/mappings` de forma independiente. Publica la hora de consulta, permite actualizar manualmente y cancela solicitudes al abandonar la página. No inventa valores ausentes ni replica formatos de Actuator en la demo. Una sonda `503` con un informe de salud válido se muestra como lectura degradada, no como fallo de transporte; un `404` de otro endpoint no oculta las lecturas disponibles.

## 8. Verificación y límites de lo comprobado

En este entorno se han ejecutado correctamente:

- comprobación TypeScript y build de producción con Vite;
- trece pruebas Node: diez del contrato de la API de demostración y tres del verificador de instancias;
- dieciséis pruebas E2E en Chromium: navegación, código, búsqueda, filtros, modales, tema, requests, validación, protección de URLs, CRUD, escape HTML, recuperación de errores, menú móvil, enlace de salto al contenido, diagnóstico operativo y ausencia de desbordamiento horizontal;
- inspección visual de la página en escritorio y móvil.

Se incluyen siete pruebas HTTP en Rust con `linda-starter-test`, además de un workflow específico que compila el consumidor y sus assets y ejecuta las mismas pruebas de navegador contra el binario real, sin Vite ni Node demo. Una prueba adicional de producción verifica HTML, JS, CSS y fuentes servidas por Rust, además del contrato HTTP completo; se omite explícitamente en modo demo. El verificador rechaza una identidad `demo` cuando se exige `rust`. **No se han ejecutado Cargo ni las pruebas Rust localmente** por ausencia de toolchain y acceso al registro Rust en este entorno. El workflow queda preparado, no se afirma que ya haya pasado. La suite existente completa del framework tampoco se ha ejecutado en esta sesión.

Consulta las instrucciones reproducibles en [`examples/linda-studio/README.md`](../examples/linda-studio/README.md).


### Ejecución remota observada

Tras subir los cambios se inspeccionaron los check runs de [Linda Studio 42116002699](https://github.com/Sergiio12/linda-framework/actions/runs/42116002699). Ambos jobs terminaron sin ejecutar pasos: GitHub anotó que los trabajos no se iniciaron por pagos recientes fallidos o por el límite de gasto de Actions. Esto bloquea la verificación remota de Rust; no constituye un resultado de compilación ni un fallo observado en las pruebas. La solución requiere revisar **Billing & plans** en la cuenta propietaria y volver a lanzar CI. No se han alterado los controles de facturación.
