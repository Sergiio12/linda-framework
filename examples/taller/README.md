# Nexo Taller

Aplicación nueva de gestión de un taller y reservas online, construida como **consumidora de Linda**. Sustituye a los ejemplos Petclinic Rust y Angular; no modifica los crates del framework. El frontend es TypeScript + Vite, no Angular.

## Qué funciona

- **Vista general:** citas del día, órdenes activas, ingresos efectivamente marcados como cobrados, alertas de stock, agenda y carga por técnico. Gráfica de los últimos siete días calculada con los documentos existentes, sin tendencias inventadas.
- **Agenda:** altas administrativas con vehículo filtrado por propietario; búsqueda, navegación por fecha y estados confirmada → en taller → completada, o cancelación de una cita confirmada.
- **Clientes y vehículos:** alta, edición de datos, búsqueda, contacto, ficha de cliente e historial por vehículo.
- **Órdenes de trabajo:** alta y edición con responsable y presupuesto (solo pendiente/en curso); ficha con mano de obra/servicios y piezas, precios de venta congelados, consumo explícito de materiales y documento de cobro desglosado. Búsqueda/filtros y avance pendiente → en curso → listo → entregado.
- **Servicios:** alta, edición, búsqueda y filtros; duración de 30/60/90 minutos, precio orientativo con IVA, icono y activación/desactivación. Solo los activos admiten nuevas citas; las existentes conservan nombre, duración y precio originales.
- **Equipo:** alta, edición, búsqueda, especialidad, color y disponibilidad. Impide desactivar técnicos con órdenes pendientes/en curso y asignar nuevos trabajos a inactivos. Las fichas de equipo no son cuentas de acceso.
- **Inventario:** alta y edición de referencias, ajustes manuales de existencias y alertas de reposición. Rechaza stock negativo y referencias duplicadas.
- **Proveedores:** alta, edición, contactos y activación/desactivación; bloquea la desactivación si hay pedidos abiertos.
- **Compras:** borradores con varias referencias, costes unitarios sin IVA, edición, confirmación de pedido, cancelación y recepción completa que actualiza stock una sola vez.
- **Movimientos:** entradas iniciales, ajustes manuales, correcciones y recepciones y consumos de órdenes con referencia, motivo, variación y saldo. Empieza en v3, sin inventar el pasado.
- **Exportaciones CSV:** proveedores, pedidos y movimientos filtrados, con protección frente a fórmulas de hoja de cálculo. No equivalen a un backup.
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
- `src/domain/`: fachada y módulos de contactos, agenda, catálogo/equipo, órdenes, inventario, compras, cobros, validación y migración v1/v2/v3 → v4. No depende de HTTP ni de SQL.
- `SqliteJsonRepository<Document, u64>` de Linda: agregado en `workshop_state`, fila 1, con datos JSON. Las escrituras se serializan con un mutex asíncrono: clonar → validar/modificar → guardar → sustituir el estado visible. Un error de validación o persistencia no confirma cambios parciales.
- `frontend/src/main.ts`: composición, sesión y rutas. `core/` contiene contratos de entidades y transporte HTTP; `shared/`, componentes/utilidades; `features/`, reservas, formularios y compras (vistas/controlador/estilos separados). Todas las mutaciones pasan por la API. La clave se guarda en `sessionStorage`, nunca en los assets. Fuentes locales y sus licencias en `frontend/public/licenses`.
- [Arquitectura y guía de ampliación](docs/architecture.md): decisiones, árbol de módulos, invariantes y receta para añadir funcionalidades.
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

La edición de un vehículo conserva su propietario y una orden lista, entregada o facturada queda bloqueada para proteger los importes. Las acciones admitidas son `create_customer`, `create_vehicle`, `create_order`, `create_appointment`, `update_customer`, `update_vehicle`, `update_order`, `update_inventory`, `set_order_status`, `set_appointment_status`, `create_invoice`, `pay_invoice`, `save_inventory`, `adjust_stock`, `save_service`, `save_technician`, `save_supplier`, `save_purchase_order`, `set_purchase_status`, `save_order_breakdown`, `consume_order_materials` y `save_settings`. Los errores de negocio devuelven `application/problem+json` con `status` y `detail`. Los extractores de Axum validan JSON/query antes de entrar al dominio. Tamaño máximo de JSON: 64 KiB.

### Catálogo, equipo y migración de datos

`save_service` crea un servicio si no recibe `id`, o edita el registro existente conservando ese identificador. Requiere `name` (2–100 caracteres), `description` (5–240), `duration` (30/60/90), `price_cents` (entero entre 0 y 100000000), `icon` (`wrench`, `circle-dot`, `scan-line`, `shield-check`) y `active` (booleano). `save_technician` funciona igual con `name` (2–100), `role` (2–80), `color` (`orange`, `purple`, `blue`, `green`) y `active`. IDs inexistentes devuelven 404; datos no válidos, 422; desactivación o asignación incompatible con el trabajo abierto, 409. No se borran registros ni se cancelan citas al desactivarlos.

Al arrancar, los documentos v1/v2/v3 se migran a **`schema_version: 4`** antes de registrar los controladores. Se activa por defecto el equipo anterior (sin sobrescribir un `active` ya presente) y cada cita guarda `service_name`, `duration` y `quoted_price_cents`. Si esos valores ya existen en v1, se respetan. Los nuevos registros también congelan esas condiciones; capacidad, agenda y consulta usan el histórico, no el catálogo actualizado. La agenda muestra el precio orientativo guardado; no constituye un presupuesto fiscal ni el importe de una orden.

La migración trabaja sobre una copia, valida las colecciones y los campos implicados y guarda el agregado solo si cambió. Una v4 válida no se reescribe; una versión futura o una migración no válida impide el arranque sin guardar el documento parcialmente modificado. Esto **no es un validador completo de todas las columnas ni un importador genérico**. Antes de actualizar una instalación, detén la aplicación y haz una copia coherente de SQLite; conserva esa copia para cualquier reversión. Los documentos v2 conservan las citas tal como estaban y añaden las colecciones de proveedores, pedidos y movimientos vacías. No se fabrican proveedores ni movimientos anteriores. El fixture permanece deliberadamente en v1 para ejercitar la migración de primera instalación.

### Proveedores, pedidos y existencias

- `save_supplier`: alta/edición con `id` opcional, `name` (2–100), `phone`, `email`, `address` (5–180), `notes` opcional (máximo 500) y `active` booleano. Con pedidos en borrador o pedidos al proveedor no se puede desactivar.
- `save_purchase_order`: `id` opcional (solo editable en borrador), `supplier_id` activo, `notes` opcional y `lines`: entre 1 y 25 objetos con **solo** `inventory_id`, `quantity` (entero 1–100000) y `unit_cost_cents` (entero 0–100000000). Rechaza referencias repetidas o inexistentes. Base total máxima: 100000000 céntimos, sin IVA.
- `set_purchase_status`: `id` y `status`. Transiciones: `borrador` → `pedido` o `cancelado`; `pedido` → `recibido` o `cancelado`. Un documento recibido/cancelado no admite más transiciones. Marcar como pedido no envía mensajes al proveedor.
- La recepción valida todas las líneas antes de sumar stock, no altera el precio de venta y genera un movimiento por referencia. Stock máximo por referencia: 100000. Una recepción repetida/concurrente devuelve 409 sin duplicar cantidades dentro de la instancia.
- `adjust_stock` admite `reason` opcional (2–240). Altas con stock inicial, ajustes no nulos y correcciones de cantidades generan movimientos con fecha, datos de la referencia, variación y saldo. Editar solo nombre/precio no inventa movimientos.
- Los costes y bases de compra son orientativos **sin IVA**. No son pagos ni facturas de proveedor ni forman parte de los ingresos cobrados. No hay recepción parcial, devoluciones, valoración contable ni consumo automático desde las órdenes.

La UI ofrece confirmación explícita antes de recibir/cancelar. Las tres pantallas exportan CSV de su filtro actual, no un backup ni un formato de importación. Custodia esos archivos: pueden incluir datos de contacto privados.

### Desglose y consumo en órdenes de trabajo

- `save_order_breakdown`: `id`, `labor_cents` (servicios/mano de obra sin IVA, entero 0–100000000) y `parts` (0–25 referencias distintas). Cada línea admite solo `inventory_id`, `quantity` (entero 1–100000) y `unit_price_cents` (precio de venta sin IVA, entero 0–100000000). La base total máxima también es 100000000 céntimos. Solo se puede guardar en órdenes pendientes/en curso, no facturadas y sin consumo confirmado.
- Guardar congela SKU, nombre y precio de las piezas y calcula `estimate_cents = labor_cents + suma(cantidad × precio)`. **No reserva ni descuenta stock.** Permite presupuestar material que todavía no está disponible. Un desglose sin piezas es válido para servicios.
- `consume_order_materials`: `id`. Requiere orden en curso, técnico activo, piezas guardadas y stock suficiente para **todas** las referencias. Descuenta una sola vez, registra movimientos negativos con `work_order_id` y guarda la fecha de consumo en la misma escritura. Errores y reintentos concurrentes no confirman cantidades parciales ni duplican consumos dentro de la instancia.
- Tras consumir, el desglose y el vehículo quedan bloqueados. Se pueden corregir título/notas/responsable activo mientras la orden siga abierta; el importe no se puede sobreescribir desde la edición genérica.
- Una orden con piezas no puede marcarse lista ni generar documento de cobro sin registrar antes su consumo. El documento nuevo copia el desglose y calcula el IVA del 21 % sobre la base entera. No tiene validez fiscal.
- La migración conserva las órdenes anteriores como presupuesto **manual**, con su importe original, sin inventar piezas, mano de obra ni consumo. Los documentos anteriores mantienen sus cifras y su presentación sin desglose; no se reconstruyen detalles históricos desconocidos.
- No hay consumo parcial, reserva de stock, reversión automática, devoluciones ni aprobación del presupuesto por parte del cliente. Las correcciones posteriores requieren un ajuste manual registrado. El presupuesto guardado no equivale a un consentimiento del cliente.

### Reglas de las reservas

Horario fijo de lunes a viernes, **09:00–18:00**, dos puestos simultáneos, intervalos de 30 minutos, duraciones de 30/60/90 minutos. Comprueba el solapamiento durante **toda** la duración del servicio, no solo al empezar. Horizonte de hoy a 90 días y sin horas pasadas. No permite dos citas no canceladas para el mismo vehículo en el mismo día. Cancela desde administración; para cambios desde el portal, el cliente debe llamar al taller.

Los clientes se reutilizan por teléfono sin sobrescribir sus datos; las matrículas son únicas y una matrícula existente de otro propietario se rechaza. La API pública nunca lista clientes, coches ni citas de otras personas.

## Pruebas

Comprobación local agrupada: `npm run check --prefix examples/taller/frontend` (formato, tipos/build y pruebas Node). El navegador y Rust se comprueban por separado:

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

Playwright inicia los servidores necesarios. El modo real utiliza SQLite en memoria aislado y un secreto de CI, no la base de desarrollo. `tests/api.rs` incluye autenticación, privacidad pública, reservas concurrentes, rollback, transiciones/IVA/stock, catálogo/equipo, conservación de condiciones, migración/reapertura de SQLite y rechazo de una versión futura sin sobrescribirla. CI ejecuta los tests Rust y el frontend; `.github/workflows/taller.yml` añade la integración navegador + servidor real.

**Verificación en el entorno de desarrollo de esta entrega:** build TypeScript/Vite, formato, 45 pruebas Node, 28 pruebas de navegador con demo y 5 comprobaciones de helpers TypeScript/transporte ejecutadas; la comprobación exclusiva del backend real se omite en modo demo. Cargo/rustc/rustfmt 1.88 están instalados y `cargo fmt --check` pasa, pero `cargo test --offline` se detiene antes de compilar porque no encuentra `chrono` en el índice local. El acceso de red de este entorno no permite descargar dependencias desde crates.io. Por tanto, las pruebas Rust y el navegador contra Rust están escritos pero **no ejecutados localmente**; rustfmt no demuestra una compilación. El último intento de CI previo a esta entrega quedó bloqueado antes de ejecutar pasos por el límite de facturación de GitHub Actions.

## Límites antes de producción

Es una primera aplicación funcional, no un ERP homologado ni un despliegue endurecido:

- Altas y edición de clientes/vehículos/órdenes abiertas/inventario/servicios/equipo/proveedores y pedidos de compra; no hay borrado de fichas, nóminas ni permisos por usuario. El horario sigue fijo; el consumo de piezas requiere confirmación explícita en una orden en curso y no puede revertirse automáticamente. Las compras solo tienen recepción completa; no hay devoluciones ni contabilidad de proveedores.
- Un único secreto administrativo compartido, sin cuentas, sesiones revocables, roles ni MFA. `sessionStorage` implica exposición ante XSS: aplica HTTPS, política de contenido y controles de acceso antes de usarlo con datos reales.
- No hay rate limiting, CAPTCHA, verificación del teléfono ni antispam. La referencia es aleatoria, pero debes limitar `/api/public/*` en el reverse proxy y valorar OTP y políticas de retención/consentimiento. No se ha realizado una auditoría RGPD.
- Una sola instancia de la aplicación por base. El mutex evita conflictos dentro del proceso, no entre dos servidores. No ejecutar múltiples réplicas sobre el mismo archivo; hacen falta transacciones/bloqueos compartidos y un modelo de datos/migraciones más granular. El historial de stock crece en el agregado: hacen falta tablas/paginación/archivo para grandes volúmenes.
- Migración específica v1/v2/v3 → v4, sin importación de estados externos ni soporte para versiones futuras. No editar el JSON persistido a mano ni volver a una versión anterior del binario sin restaurar una copia compatible.
- Documentos y cobros manuales de ejemplo, sin VeriFactu, numeración fiscal homologada, pasarela bancaria ni contabilidad oficial.
- Añadir copias de seguridad verificadas, monitorización, recuperación y pruebas de carga antes de explotación real. La salud básica no comprueba la base en cada petición.
