# Linda Studio

Una web completa en español para conocer y utilizar Linda Framework. Incluye documentación, arquitectura, catálogo de módulos y un playground conectado a un consumidor **real de Linda en Rust**.

> El frontend no es el framework: TypeScript dibuja la interfaz; Linda atiende HTTP, resuelve dependencias, valida DTOs, opera el repositorio y publica Actuator/OpenAPI. Existe una API Node opcional para previews sin Rust, claramente identificada como demostración. No se sustituye el backend de forma automática.

## Qué incluye

- Vista general con diagrama modular y ejemplos de código intercambiables.
- Ocho áreas de capacidad, filtrables y con detalles de sus límites.
- Cuatro guías: primeros pasos, IoC, REST y configuración.
- Arquitectura, ejemplos Nexo Taller/Studio, resumen de versión y comunidad.
- Búsqueda con `Ctrl/⌘ K`, navegación por teclado y modales con foco acotado.
- Tema claro/oscuro persistente, diseño adaptable y fuentes servidas localmente.
- Playground GET/POST/PUT/DELETE con estado, duración, cuerpo JSON, validación y errores.
- Creación, listado, edición y eliminación de proyectos compartidos en memoria por instancia.
- Panel de estado con salud, información, métricas y rutas leídas del servidor; manejo independiente de errores y sondas degradadas (`503`).
- Backend Rust con `#[component]`, `#[rest_controller]`, `Repository`, `Validate`, `ValidatedJson`, `ApplicationContext`, `WebApplication` y Actuator.

## Requisitos

- Node.js 22 o posterior y npm.
- Para el backend real: Rust 1.88 o posterior, Cargo y acceso al registro de dependencias.
- Para pruebas de navegador: Chromium de Playwright y sus dependencias del sistema.

## Ejecutar con Linda real (recomendado)

Desde la raíz del repositorio:

```sh
cd examples/linda-studio/frontend
npm ci
npm run build
cd ..
cargo run
```

Abre **http://localhost:8081**. El binario sirve tanto la API como `frontend/dist`; no necesitas Node en ejecución después de compilar los assets. Las rutas hash (`/#/docs`, `/#/playground`) permiten recarga directa sin reglas especiales del proxy.

Para desarrollo con recarga del frontend, deja `cargo run` en una terminal y ejecuta en otra:

```sh
cd examples/linda-studio/frontend
npm ci
npm run dev -- --port 5173
```

Abre **http://localhost:5173**. Vite reenvía `/api`, `/actuator` y `/openapi.json` a la API de Rust en el puerto 8081. El navegador siempre usa rutas relativas: no llama a localhost del visitante.

La dirección se configura en `application.toml` o con:

```sh
LINDA_SERVER__ADDRESS=0.0.0.0:8081 cargo run
```

Si cambias el puerto del backend, ajusta también el destino del proxy en `frontend/vite.config.ts`. Los servidores escuchan en `0.0.0.0`; Vite admite los hosts de preview `*.e2b.app`.

## Preview sin Rust (opcional, NO ejecuta Linda)

En dos terminales:

```sh
cd examples/linda-studio/frontend
npm ci
npm run demo:api
```

```sh
cd examples/linda-studio/frontend
npm run dev -- --port 5173
```

La web muestra **“Modo demostración · API Node · no ejecuta Rust”** en el playground. `/api/hello` devuelve `mode: demo` y cada respuesta de la demo lleva `X-Linda-Mode: demo`. El backend Rust devuelve `mode: rust`. No arranques ambos en el puerto 8081 al mismo tiempo.

La demo implementa el contrato de proyectos, saludo y un subconjunto diagnóstico identificado como demo. No replica todos los endpoints, series, esquemas ni semánticas de Actuator. Su OpenAPI también se identifica como subconjunto de preview.

`npm run preview` solo sirve el build estático; **no incluye el proxy API de desarrollo**. Para explorar el playground utiliza Vite dev + backend o el binario Rust que sirve ambos. En producción con servidor estático independiente, configura un reverse proxy de mismo origen.

## Contrato de aplicación

| Método | Ruta | Resultado |
| --- | --- | --- |
| GET | `/api/hello` | Saludo, versión y `mode` (`rust`/`demo`). |
| GET | `/api/projects` | Proyectos ordenados por ID. |
| POST | `/api/projects` | `{ "name": "Una idea" }` → `201` y proyecto creado. |
| PUT | `/api/projects/:id` | `{ "name": "Nuevo nombre" }` → `200`; solo actualiza proyectos existentes. |
| DELETE | `/api/projects/:id` | `204` si existe, `404` si no existe, `400` si el ID no es válido. |
| GET | `/openapi.json` | Documento generado por `WebApplication` en Rust. |
| GET | `/actuator/health` | Estado de salud. |
| GET | `/actuator/info` | Información de aplicación. |
| GET | `/actuator/metrics` | Métricas; formato real de Linda en Rust, resumen demo en Node. |
| GET | `/actuator/mappings` | Mapa de rutas; formato real de Linda en Rust, subconjunto demo en Node. |

La edición conserva el ID. Un PUT a un ID inexistente devuelve `404` y no crea filas. Las mutaciones Rust se serializan con un mutex asíncrono para impedir que una actualización recree un proyecto eliminado concurrentemente. No hay control de versión: entre dos ediciones válidas gana la última.

El nombre es una cadena de 1–80 caracteres, no puede contener solo espacios y se recorta al guardar. El body máximo es de 16 KiB. Los errores de validación son `422` con `application/problem+json`. No hay persistencia: al reiniciar vuelven los dos proyectos iniciales. Distintas personas usando la misma instancia comparten su repositorio.

## Estructura

```text
linda-studio/
├── Cargo.toml                  # Consumidor independiente, fuera del workspace publicable
├── application.toml            # Dirección y exposición operativa restringida
├── src/
│   ├── lib.rs                  # Entidad, DTO, servicio, controlador y composition root
│   └── main.rs                 # Assets, listener y cierre ordenado
├── tests/api.rs                # Siete pruebas HTTP reales con linda-starter-test
└── frontend/
    ├── src/content.ts          # Guías, módulos y snippets
    ├── src/main.ts             # Vistas, navegación, búsqueda y cliente API
    ├── src/diagnostics.ts      # Lecturas de Actuator con cancelación al navegar
    ├── src/style.css           # Diseño adaptable y temas
    ├── scripts/demo-api.mjs    # Sustituto Node explícito, independiente de Rust
    ├── scripts/demo-api.test.mjs
    ├── scripts/verify-server.mjs # Verificación HTTP de una instancia real
    ├── tests/studio.spec.ts    # Dieciséis pruebas E2E
    └── tests/production.spec.ts # Contrato HTTP y assets, solo con Rust
```

## Verificación reproducible

```sh
# Frontend, desde frontend/
npm ci
npm run format:check
npm run build
npm test
npx playwright install --with-deps chromium
npm run test:e2e

# Backend, desde examples/linda-studio/
cargo test
cargo build
```

Playwright inicia API demo y Vite si no están activos. En local puede reutilizar los procesos existentes. Las pruebas admiten un Chromium instalado externamente mediante `CHROMIUM_EXECUTABLE_PATH`.

Para probar la web **servida por Rust**, y no por Vite, compila primero el frontend y el binario. Detén cualquier API demo que ocupe el puerto 8081 y ejecuta desde `frontend/`:

```sh
# POSIX (Linux/macOS): Playwright inicia cargo run; no inicia Node demo ni Vite.
STUDIO_BACKEND=rust npm run test:e2e
```

En PowerShell:

```powershell
$env:STUDIO_BACKEND = "rust"
npm run test:e2e
Remove-Item Env:STUDIO_BACKEND
```

Para comprobar un servidor Rust que ya está arrancado, sin navegador:

```sh
npm run verify:server
# Otro origen:
STUDIO_BASE_URL=http://127.0.0.1:8081 npm run verify:server
```

Este verificador exige `mode: rust` por defecto y comprueba HTML de producción, JS, CSS, fuentes locales, CRUD, validación, límite de body, OpenAPI y exclusión de endpoints operativos. No confunde la demo con Rust. Para verificar expresamente solo el contrato de la demo: `STUDIO_EXPECT_MODE=demo npm run verify:server -- --api-only`.

El workflow `.github/workflows/linda-studio.yml` ejecuta dos recorridos: frontend con demo, y consumidor Rust con sus pruebas HTTP, assets compilados y las diecisiete pruebas de navegador/producción contra `cargo run`, sin Vite. No incluye esta aplicación en los paquetes publicados del framework.

### Estado de la verificación en el entorno de creación

- `npm run build`: correcto.
- Trece pruebas Node: correctas (diez de la demo y tres del verificador HTTP).
- Dieciséis pruebas E2E Chromium: correctas, incluyendo vista móvil, edición con validación, diagnósticos, errores parciales y recuperación. La prueba adicional de producción Rust se omite explícitamente en modo demo.
- Inspección visual en escritorio y móvil: realizada.
- Compilación/pruebas Rust: **no ejecutadas localmente**, porque el entorno no tiene Rust/Cargo y no permite acceder al registro Rust. Se han contrastado las llamadas con las firmas del checkout; quedan pendientes de ejecución en un entorno con toolchain o en CI. No se ha ejecutado la suite completa del framework.

### Estado de CI tras subir la rama

Los cambios se han subido a `arena/4c732454-linda-framework`. La ejecución [Linda Studio 42116002699](https://github.com/Sergiio12/linda-framework/actions/runs/42116002699) no llegó a iniciar los jobs: GitHub informa de pagos recientes fallidos o límite de gasto de Actions insuficiente. La compilación Rust y el recorrido de producción siguen **pendientes**, no fallidos por un error de código observado. Hay que revisar **Billing & plans** de la cuenta propietaria y volver a ejecutar el workflow. No se ha cambiado ninguna configuración de facturación.

## Límites y publicación

Este laboratorio no requiere autenticación. No introduzcas secretos o datos personales. Antes de exponer escrituras en producción añade autenticación, autorización, cuotas, protección de abuso y almacenamiento persistente. El health check solo mide el proceso; no garantiza la salud de servicios externos.

Solo se exponen `health,info,metrics,mappings` de Actuator; el resto queda excluido por TOML. Si activas endpoints adicionales, revisa su contenido y protégelos. OpenAPI no instala seguridad por sí mismo.

Los enlaces a secciones existentes de la biblioteca apuntan a GitHub. El enlace al código nuevo de Studio apunta a la rama de trabajo y estará disponible allí después de publicar la rama. El contenido web es una selección cuidada, no una copia completa de toda la referencia.

El [análisis arquitectónico y las decisiones](../../docs/linda-studio-analisis.md) documentan en detalle la relación con el framework y las limitaciones observadas.
