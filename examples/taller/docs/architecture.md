# Arquitectura y guía de ampliación

## Decisiones

Esta aplicación consume Linda: DI y controladores en el adaptador de entrada, reglas de negocio sin dependencias HTTP/SQL y persistencia mediante el repositorio SQLite del framework. El frontend no es otro backend: solicita y presenta datos, sin guardar el negocio en localStorage.

### Backend

```text
src/
  main.rs                  configuración, secreto, arranque y cierre
  lib.rs                   composición Linda, controladores y escritura serializada
  domain/
    mod.rs                 fachada pública y despacho de acciones
    shared.rs              validación y operaciones del agregado
    migration.rs           v1/v2/v3 -> v4, validación antes de guardar
    contacts.rs            clientes y vehículos
    scheduling.rs          disponibilidad, citas y consulta pública
    catalogue.rs           servicios y equipo
    orders.rs              órdenes de trabajo y transiciones
    order_materials.rs     desglose, consumo y validación de sus enlaces
    billing.rs             documentos y cobros de ejemplo
    inventory.rs           stock y creación de movimientos
    purchasing.rs          proveedores, pedidos, recepción y validación de compras
```

Se mantiene el contrato público `domain::{act, booking, available, lookup, upgrade_state, today, text}`. Los módulos de negocio no conocen routers, cabeceras HTTP ni conexiones SQL. Los errores de negocio siguen siendo `(status, detail)` para conservar compatibilidad con el adaptador existente; migrar a un enum de errores tipado sería una mejora posterior.

`lib.rs` mantiene la composición y los adaptadores existentes en un archivo acotado. La separación por módulos no cambia las garantías de persistencia: cada escritura bloquea el agregado, clona, valida/modifica, guarda una fila JSON y solo entonces confirma la copia en memoria. No se publican cambios parciales si falla la operación o el guardado.

**Decisión de almacenamiento:** un agregado JSON en una fila facilita este ejemplo y las migraciones atómicas, pero no reemplaza un esquema relacional ni una transacción distribuida. No ejecutar varias instancias contra la misma base. El historial creciente requiere paginación, tablas específicas y políticas de archivo antes de crecer en producción.

### Frontend

```text
src/
  main.ts                  estado de sesión, navegación y composición de vistas
  core/
    models.ts              contratos explícitos de entidades, estados e importes
    api.ts                 transporte same-origin, timeout y errores HTTP
  shared/
    ui.ts                  escape HTML, fechas, moneda y utilidades visuales
    components.ts          tablas, cabeceras, campos y estados vacíos
    dialog.ts              apertura/cierre y restauración de foco
    icons.ts               registro de iconos
    csv.ts                 exportación con neutralización de fórmulas
    material-lines.ts      editor de líneas reutilizado por compras y órdenes
  features/
    booking/page.ts        portal público y sus eventos
    records/editor.ts      formularios administrativos existentes
    work-orders/           ficha/desglose/consumo e impresión de líneas
    purchasing/
      types.ts             dependencias explícitas de la vista/controlador
      views.ts             renderizado y selectores puros
      controller.ts        formularios, confirmaciones y eventos
      style.css            estilos propios y adaptación móvil
      index.ts             fachada del módulo
```

Las colecciones de `State` tienen interfaces explícitas; los pedidos usan un conjunto cerrado de estados. El alias `Row` se conserva en las fronteras de formularios dinámicos heredados: no equivale a un validador de respuestas en tiempo de ejecución. Las vistas administrativas anteriores todavía se componen desde `main.ts`; la extracción es incremental, no una reescritura completa del sistema.

Compras recibe un contexto con el estado, selectores y callbacks de mutación. No importa el entry point ni modifica variables globales de negocio. Las peticiones siguen siendo relativas al origen, y solo el cliente HTTP adjunta automáticamente la clave a las rutas administrativas.

### Desglose y consumo

Las órdenes anteriores pasan a v4 en modo `manual`: no se redistribuye su precio ni se reconstruyen consumos. `save_order_breakdown` activa el modo `detailed` y calcula la base de servicios y hasta 25 piezas. La cantidad presupuestada no reserva existencias: la confirmación `consume_order_materials` comprueba todo el stock actual y aplica todas las salidas una sola vez, junto con la fecha de consumo y enlaces del historial. No se permite terminar una orden con piezas pendientes de consumo.

El origen de movimientos en Rust es un enum (`MovementOrigin`), que genera el tipo y los enlaces de pedido/orden correspondientes. La demo usa un escritor de historial separado en `domain/stock.mjs`. La validación v4 comprueba coherencia de importes, estado de consumo y correspondencia uno a uno entre piezas consumidas y movimientos negativos; rechaza inconsistencias antes de guardar una migración.

El consumo bloquea desglose y vehículo. Las facturas/documentos nuevos copian piezas, precios y servicios de la orden; los documentos antiguos no reciben un desglose inventado. Esto no es un presupuesto aprobado por el cliente ni una factura homologada. No hay reservas, consumo parcial ni devolución automática: las correcciones se registran con ajustes de inventario.

### Demo y pruebas

`scripts/demo-api.mjs` es un adaptador HTTP Node **solo para vista previa**. `scripts/domain.mjs` conserva su fachada y delega migración, catálogo, compras y materiales a `scripts/domain/`. La implementación duplicada no se comparte con Rust: ambas requieren pruebas de contrato, no solo que el frontend funcione contra Node.

Los tests de navegador se separan por área (taller, compras, materiales) y comparten helpers de navegación/autenticación.

- Tests Node: reglas, validaciones, rollback, migraciones y carreras HTTP de la demo.
- Playwright: recorridos, móvil, teclado, errores y descarga CSV; tests adicionales de helpers TypeScript y transporte HTTP.
- Tests Rust escritos: rutas Linda, concurrencia, migración, recepción, consumo y reapertura de SQLite. Su ejecución requiere resolver las dependencias de Cargo; Node no demuestra que Rust compile.

## Circuito de compras

1. Alta de proveedor y referencias de inventario.
2. Borrador con entre 1 y 25 referencias distintas y coste unitario previsto sin IVA.
3. Edición permitida solo en borrador. Se congelan nombre del proveedor, SKU, nombre y coste de las líneas al guardar; una edición deliberada del borrador vuelve a tomar los datos actuales.
4. Marcar como pedido bloquea la edición. Es un registro interno: no envía el pedido al proveedor.
5. Recepción completa: comprobar **todas** las líneas contra el stock actual, aplicar incrementos y crear un movimiento por línea en la misma escritura del agregado.
6. Una segunda recepción o una transición posterior desde recibido devuelve 409. Las solicitudes concurrentes dentro de la instancia no duplican existencias.
7. Un borrador o pedido se puede cancelar sin tocar stock. Un proveedor con pedidos abiertos no puede desactivarse.

Los costes son previsiones, no facturas de proveedor, pagos, valoración FIFO ni contabilidad. La recepción no cambia el precio de venta. No hay recepciones parciales ni devoluciones; una corrección posterior exige un ajuste manual registrado. El historial no es un registro de auditoría inviolable. Las órdenes consumen material en una confirmación separada, nunca al guardar el presupuesto o avanzar de estado.

## Añadir una funcionalidad

1. Definir invariantes, límites y transiciones antes de crear botones.
2. Crear el módulo del dominio y despacharlo desde `domain/mod.rs`; evitar HTTP/SQL dentro del dominio.
3. Si cambia el estado persistido, ampliar la migración en una copia y probar v1, v2, v3, estado actual, idempotencia, rechazo de versiones futuras y rollback. No editar el fixture de forma que deje de probar la migración inicial.
4. Implementar la misma semántica en la demo, con tests negativos y de concurrencia cuando haya stock, capacidad o dinero.
5. Definir contratos TypeScript y encapsular vistas/eventos en `features/<área>` usando las utilidades compartidas. Escapar cualquier contenido procedente de usuarios.
6. Validar en servidor: los tipos TS y las restricciones HTML son ayuda al usuario, no una barrera de seguridad.
7. Probar escritorio, 375 px, navegación con teclado, errores reales y reintentos. No usar esperas temporales fijas en las pruebas.
8. Ejecutar formato, build, suites, verificación arquitectónica y pruebas reales Linda/SQLite antes de desplegar. Actualizar contrato, límites y documentación.

## Exportaciones

Los CSV de proveedores, pedidos y movimientos contienen **los registros visibles según búsqueda/filtros**, con BOM UTF-8, separador `;` y celdas entrecomilladas. Las cadenas que empiezan por una fórmula (incluyendo espacios iniciales) se prefijan con apóstrofo. Los importes de pedidos se exportan en céntimos enteros con la unidad en la cabecera. No es un backup completo ni un formato de importación. Contiene datos administrativos: custodiar los archivos descargados y definir una política de retención.
