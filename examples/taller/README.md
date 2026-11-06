# Nexo Taller

Aplicación nueva de gestión de un taller y reservas online, construida como **consumidora de Linda**. Sustituye a los ejemplos Petclinic Rust y Angular; no modifica los crates del framework. El frontend es TypeScript + Vite, no Angular.

## Qué funciona

- **Vista general:** citas del día, órdenes activas, ingresos efectivamente marcados como cobrados, alertas de stock, agenda y carga por técnico. Gráfica de los últimos siete días calculada con los documentos existentes, sin tendencias inventadas.
- **Agenda:** altas administrativas con vehículo filtrado por propietario; búsqueda, navegación por fecha y estados confirmada → en taller → completada, o cancelación de una cita confirmada.
- **Clientes y vehículos:** alta, edición de datos, búsqueda, contacto, ficha de cliente e historial por vehículo.
- **Órdenes de trabajo:** alta y edición con responsable y presupuesto (solo pendiente/en curso); búsqueda y filtros; avance pendiente → en curso → listo → entregado.
- **Inventario:** alta y edición de referencias, ajustes manuales de existencias y alertas de reposición. Rechaza stock negativo y referencias duplicadas.
- **Cobros:** un documento por orden lista/entregada, IVA 21 % calculado en céntimos enteros, impresión/PDF mediante el navegador y registro manual del cobro. **No son facturas fiscales ni realizan cargos bancarios.**
- **Informes:** cobros, distribución de estados y reservas por canal.
- **Configuración:** nombre, contacto y dirección del taller.
- **Portal público `/#/reservar`:** selección de servicio, disponibilidad por fecha, datos del cliente/coche, consentimiento, confirmación con referencia aleatoria UUID y consulta privada mediante referencia + teléfono. La reserva aparece en la agenda del administrador.

No se simulan correos, SMS, pagos ni integraciones con terceros: la interfaz avisa expresamente de que no se envían notificaciones.

## Ejecutar el servidor real (Linda / Rust + SQLite)

Requisitos: Rust ≥ 1.88, Node ≥ 22 y acceso a los registros de dependencias.

```sh
# Desde la raíz del repositorio:
npm ci --prefix examples/taller/frontend
npm run build --prefix examples/taller/frontend
# Genera una clave aleatoria propia de al menos 32 bytes. No uses la de demo.
export LINDA_WORKSHOP__ADMIN_TOKEN="$(node -e 'console.log(require("crypto").randomBytes(32).toString("hex"))')"
cargo run --manifest-path examples/taller/Cargo.toml
```

Abre **http://localhost:8082** y pega esa clave en el acceso de administración. Los clientes abren **http://localhost:8082/#/reservar** sin clave. En PowerShell, genera el valor con Node y asígnalo a `$env:LINDA_WORKSHOP__ADMIN_TOKEN` antes de ejecutar Cargo.

`application.toml` se carga desde el directorio del consumidor, incluso al ejecutar desde la raíz. Variables opcionales:

| Variable | Valor por defecto |
| --- | --- |
| `LINDA_SERVER__ADDRESS` | `0.0.0.0:8082` |
| `LINDA_DATABASE__URL` | `sqlite://<directorio del ejemplo>/data/taller.db?mode=rwc` |
| `LINDA_WORKSHOP__ADMIN_TOKEN` | Obligatoria; mínimo 32 bytes |

El servidor Rust sirve `frontend/dist` y la API en el mismo origen. La base se siembra **solo al crear el primer estado** con datos ficticios de `data/seed.json`. El archivo persiste tras reiniciar; no se resetea al abrir la web. Las fechas del fixture se resuelven al primer arranque en la zona Europe/Madrid. Para un reinicio de datos de desarrollo, detén el servidor, haz copia y elimina la base y sus archivos auxiliares. No lo hagas con datos reales.

### Desarrollo del frontend con Rust

Deja Rust en 8082 y ejecuta en otra terminal:

```sh
cd examples/taller/frontend
npm run dev
```

Abre **http://localhost:5174**. Vite reenvía `/api` y `/actuator` a Rust; el navegador utiliza URLs relativas. El servidor escucha en `0.0.0.0` y permite el host de las vistas previas de Arena.

## Vista previa sin Rust — sustituto explícito

```sh
cd examples/taller/frontend
npm ci
npm run demo:api   # Terminal 1, puerto 8082
npm run dev        # Terminal 2, puerto 5174
```

Esta API **es Node en memoria, no ejecuta Linda ni prueba la persistencia SQLite**. La cabecera y el pie indican «Demo · datos ficticios» / «Vista previa Node». `/api/hello` devuelve `mode: "demo"` y las respuestas llevan `X-Nexo-Mode: demo`. Los datos desaparecen al reiniciar ese proceso. El panel entra automáticamente solo cuando el backend se identifica como demo. Clave pública del sustituto: `demo-workshop-only-not-production`. **Nunca usarlo para datos reales ni exponerlo como sistema de producción.**

## Arquitectura y contrato

- `src/main.rs`: carga de `Environment`, secreto obligatorio, conexión SQLite, servidor HTTP y cierre del contexto.
- `src/lib.rs`: componentes `WorkshopService` / `WorkshopController`, inyección con `#[inject]`, rutas `#[rest_controller]`, Actuator (solo health/info expuestos) y OpenAPI.
- `src/domain.rs`: reglas y validaciones de negocio; importes enteros y transiciones explícitas.
- `SqliteJsonRepository<Document, u64>` de Linda: agregado en `workshop_state`, fila 1, con datos JSON. Las escrituras se serializan con un mutex asíncrono: clonar → validar/modificar → guardar → sustituir el estado visible. Un error de validación o persistencia no confirma cambios parciales.
- `frontend/src/main.ts`: interfaz sin persistencia de negocio en el navegador; todas las mutaciones pasan por la API. La clave validada se guarda en `sessionStorage`, nunca en los assets. Fuentes locales y sus licencias en `frontend/public/licenses`.
- `frontend/scripts`: implementación alternativa de dominio y HTTP **solo para la demo**; comparte el fixture, no sustituye al ejecutable Rust.

| Método y ruta | Acceso |
| --- | --- |
| `GET /api/hello` | Identidad y fecha local, público |
| `GET /api/public/meta` | Contacto público y servicios activos |
| `GET /api/public/slots?date=AAAA-MM-DD&service_id=1` | Horarios disponibles |
| `POST /api/public/bookings` | Crear reserva |
| `POST /api/public/lookup` | Consultar con referencia + teléfono |
| `GET /api/admin/state` | Estado completo, Bearer obligatorio |
| `POST /api/admin/actions` | Mutación validada, Bearer obligatorio |
| `GET /actuator/health`, `GET /actuator/info` | Diagnóstico básico |
| `GET /openapi.json` | Metadata de rutas en Rust; no esquemas completos de los JSON dinámicos |

La edición de un vehículo conserva su propietario y una orden lista, entregada o facturada queda bloqueada para proteger los importes. Las acciones admitidas son `create_customer`, `create_vehicle`, `create_order`, `create_appointment`, `update_customer`, `update_vehicle`, `update_order`, `update_inventory`, `set_order_status`, `set_appointment_status`, `create_invoice`, `pay_invoice`, `save_inventory`, `adjust_stock` y `save_settings`. Los errores de negocio devuelven `application/problem+json` con `status` y `detail`. Los extractores de Axum validan JSON/query antes de entrar al dominio. Tamaño máximo de JSON: 64 KiB.

### Reglas de las reservas

Horario fijo de lunes a viernes, **09:00–18:00**, dos puestos simultáneos, intervalos de 30 minutos, duraciones de 30/60/90 minutos. Comprueba el solapamiento durante **toda** la duración del servicio, no solo al empezar. Horizonte de hoy a 90 días y sin horas pasadas. No permite dos citas no canceladas para el mismo vehículo en el mismo día. Cancela desde administración; para cambios desde el portal, el cliente debe llamar al taller.

Los clientes se reutilizan por teléfono sin sobrescribir sus datos; las matrículas son únicas y una matrícula existente de otro propietario se rechaza. La API pública nunca lista clientes, coches ni citas de otras personas.

## Pruebas

```sh
npm test --prefix examples/taller/frontend
npm run format:check --prefix examples/taller/frontend
npm run build --prefix examples/taller/frontend
cd examples/taller/frontend
npx playwright install chromium
npm run test:e2e
# Desde la raíz, sobre el servidor real en proceso:
cargo fmt --manifest-path examples/taller/Cargo.toml -- --check
cargo test --manifest-path examples/taller/Cargo.toml
# Tras compilar los assets, navegador contra Rust sin Vite ni sustituto:
TALLER_BACKEND=rust npm run test:e2e --prefix examples/taller/frontend
```

Playwright inicia los servidores necesarios. El modo real utiliza SQLite en memoria aislado y un secreto de CI, no la base de desarrollo. `tests/api.rs` incluye autenticación, privacidad pública, reservas concurrentes, rollback, transiciones/IVA/stock y reapertura de una SQLite temporal en disco. CI ejecuta los tests Rust y el frontend; `.github/workflows/taller.yml` añade la integración navegador + servidor real.

**Verificación en el entorno de desarrollo de esta entrega:** build TypeScript/Vite, formato, tests Node y navegador con demo ejecutados. No está disponible una toolchain Rust completa con Cargo para compilar esta aplicación aquí: las pruebas Rust y el navegador contra Rust están escritas pero **no ejecutadas localmente**. El código está analizado/formateado con rustfmt; eso no es una compilación.

## Límites antes de producción

Es una primera aplicación funcional, no un ERP homologado ni un despliegue endurecido:

- Altas, edición de clientes/vehículos/órdenes abiertas/inventario y acciones de negocio; no hay borrado de fichas ni gestión del catálogo de servicios/equipo, proveedores, pedidos de compra, nóminas ni permisos por usuario. El catálogo, los técnicos y el horario inicial proceden del fixture. El stock no se descuenta automáticamente desde una orden.
- Un único secreto administrativo compartido, sin cuentas, sesiones revocables, roles ni MFA. `sessionStorage` implica exposición ante XSS: aplica HTTPS, política de contenido y controles de acceso antes de usarlo con datos reales.
- No hay rate limiting, CAPTCHA, verificación del teléfono ni antispam. La referencia es aleatoria, pero debes limitar `/api/public/*` en el reverse proxy y valorar OTP y políticas de retención/consentimiento. No se ha realizado una auditoría RGPD.
- Una sola instancia de la aplicación por base. El mutex evita conflictos dentro del proceso, no entre dos servidores. No ejecutar múltiples réplicas sobre el mismo archivo; hacen falta transacciones/bloqueos compartidos y un modelo de datos/migraciones más granular.
- Fixture con `schema_version: 1`, sin migrador de versiones ni importación de estados externos. No editar el JSON persistido a mano.
- Documentos y cobros manuales de ejemplo, sin VeriFactu, numeración fiscal homologada, pasarela bancaria ni contabilidad oficial.
- Añadir copias de seguridad verificadas, monitorización, recuperación y pruebas de carga antes de explotación real. La salud básica no comprueba la base en cada petición.
