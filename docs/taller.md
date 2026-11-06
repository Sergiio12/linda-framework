# Nexo Taller: administración y reservas con Linda

La aplicación de referencia actual está en [`examples/taller`](../examples/taller/README.md). Sustituye a Petclinic Rust y Angular, que se han retirado. No es una web de documentación del framework: permite gestionar la actividad de un taller y que sus clientes reserven por Internet.

## Recorrido

1. Abre la **vista general** para ver la agenda de hoy, trabajos pendientes, cobros y referencias por debajo del mínimo.
2. Da de alta un **cliente** y su **vehículo**, o deja que se registren mediante una reserva pública.
3. Crea una **cita**, seleccionando propietario, coche, servicio y un horario que tenga capacidad.
4. Recibe el vehículo y crea una **orden de trabajo**, asignando técnico y presupuesto sin IVA. Desde «Ver orden» puedes definir mano de obra/servicios y piezas con precios de venta congelados. Guardar el desglose no reserva ni descuenta stock: inicia el trabajo y confirma el consumo explícitamente antes de marcarlo como listo. El consumo queda vinculado al historial y no se puede repetir. Las citas y las órdenes tienen estados independientes: recibir una cita no crea una orden automáticamente.
5. Avanza la orden hasta «Listo para entregar». Emite un **documento de cobro** y registra el pago manualmente. El documento puede imprimirse o guardarse como PDF, pero no tiene validez fiscal.
6. Ajusta el **inventario** manualmente y consulta los **informes**. Los gráficos usan únicamente cobros registrados, con fecha de cobro.
7. Mantén el catálogo de **servicios** y el **equipo**: alta, edición, búsquedas y activación/desactivación. Los técnicos con órdenes pendientes o en curso no se pueden desactivar; los inactivos no reciben nuevos trabajos. Estas fichas no crean usuarios de administración.
8. Gestiona **proveedores y compras**: guarda borradores con referencias/costes, márcalos como pedidos y confirma la recepción completa para actualizar stock una sola vez. Consulta **movimientos** y exporta las vistas filtradas a CSV. No son facturas ni pagos al proveedor; no se envían pedidos automáticamente.
9. Comparte `/#/reservar`. El cliente selecciona un servicio y una hora disponible, introduce los datos y acepta el uso para gestionar la cita. Recibe una referencia aleatoria en pantalla, no un SMS ni un email.

## Integración técnica

Frontend TypeScript/Vite → HTTP/JSON del mismo origen → controladores y servicios Linda → repositorio SQLite de Linda. La aplicación está fuera del workspace publicable de la biblioteca y declara sus propias dependencias versionadas.

El servidor real escucha en 8082, sirve los assets de `frontend/dist`, carga la configuración de `application.toml` y exige `LINDA_WORKSHOP__ADMIN_TOKEN` de al menos 32 bytes. El administrador introduce ese valor al acceder; las rutas públicas no entregan el estado completo ni reciben la clave. Solo health/info de Actuator están expuestos por defecto.

En desarrollo, Vite escucha en 5174 y hace proxy hacia 8082. El navegador siempre pide `/api/...` a su propio origen; no debe llamar a `localhost` como si fuese el servidor del usuario.

La reserva comprueba los dos puestos durante toda la duración del servicio, en Europe/Madrid, de lunes a viernes 09:00–18:00, pasos de 30 minutos y hasta 90 días. Las escrituras usan clonar → validar → guardar en SQLite → confirmar en memoria. Un mutex serializa las operaciones **dentro de una instancia**; no proporciona coordinación entre réplicas.

El estado persistido se migra de v1/v2/v3 a v4 al arrancar, antes de habilitar las rutas. Las citas guardan su nombre de servicio, duración y precio orientativo; editar el catálogo no cambia esas condiciones ni libera ocupación histórica. Una versión futura o una migración inválida detiene el arranque sin guardar cambios parciales. Los proveedores/pedidos/movimientos se añaden vacíos en estados anteriores a v3. Al pasar a v4, las órdenes previas conservan su importe manual, sin inventar materiales ni consumos. Haz una copia coherente de SQLite antes de actualizar. Consulta los detalles y límites de la validación en el README.

La estructura de código, las decisiones y la receta para ampliar funcionalidades están en la [guía de arquitectura](../examples/taller/docs/architecture.md). El dominio Rust está separado por áreas; el frontend cuenta con contratos, transporte y componentes compartidos y módulos de reservas, formularios y compras.

## Ejecución, pruebas y límites

Consulta el [README de la aplicación](../examples/taller/README.md) para los comandos completos, las variables, el contrato HTTP, las acciones soportadas y las limitaciones antes de producción.

Hay un sustituto Node **solo para vista previa sin Rust**, identificado como demo en UI y API. Guarda el estado en memoria, se reinicia al detenerlo y no demuestra que el servidor Rust compile ni que SQLite persista. No usarlo para datos reales.

Los tests Node y de navegador con demo se ejecutan sin toolchain Rust. Las pruebas Rust escritas cubren autorización, rollback, concurrencia, IVA/stock, servicios/equipo, condiciones históricas y migración/reapertura de SQLite. Localmente Cargo funciona, pero faltan dependencias del índice de crates.io y no se ha compilado el servidor: no confundir los tests Node con validación del backend Linda. CI incluye un navegador contra el binario real; no debe confundirse su mera configuración con una ejecución satisfactoria.

El alcance actual incluye catorce secciones administrativas con altas, consultas, edición de clientes/vehículos/órdenes abiertas/inventario/servicios/técnicos/proveedores y pedidos de compra y acciones de negocio; no incluye borrado de registros ni horarios configurables. Tampoco hay multiusuario/roles, antispam, envíos automáticos, contabilidad o facturación homologada. Antes de ponerlo en explotación hacen falta HTTPS, acceso administrativo adecuado, límites de peticiones, copias, política de datos y verificación del servidor real.
