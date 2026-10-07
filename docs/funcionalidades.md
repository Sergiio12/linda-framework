# Manual funcional y alcance

## Qué es Linda

Linda es una base de framework para implementar **servicios backend en Rust**. Combina un contenedor IoC ligero, macros de conveniencia, configuración por perfiles, endpoints Axum, un contrato de persistencia y starters opcionales para seguridad, operación y pruebas. Está inspirada en convenciones de Spring, pero conserva el registro explícito y las limitaciones de compilación/reflexión de Rust.

Linda sigue siendo un framework de backend: no compila ni sirve Angular ni administra automáticamente el ciclo de vida de usuarios, una base de datos de identidad o infraestructura de despliegue. El repositorio sí incluye una aplicación fullstack de referencia (`examples/petclinic-angular` + `examples/petclinic-rust`), integrada mediante HTTP/JSON; consulta [Integración con Angular](angular-integration.md).

## Qué puede construir una aplicación

- APIs HTTP JSON usando Axum, extractores y handlers/controller impls.
- Servicios organizados como componentes con dependencias explícitas.
- Configuraciones que registran factories como beans con dependencias nombradas.
- Acceso a datos detrás de `Repository<T, Id>` y adapters con `RepositoryHandle`.
- Persistencia de desarrollo o aplicaciones pequeñas con SQLite/SQLx.
- Autenticación de bearer JWT, autorización RBAC, hashing Argon2 y helpers OAuth2 PKCE.
- Endpoints de health, readiness/liveness y métricas Prometheus.
- Tests HTTP en proceso y mocks de repositorio.
- Validación de payloads JSON en el límite HTTP con errores estructurados RFC 9457.
- Clientes web independientes, incluido Angular, a través de contratos HTTP.

## Matriz de starters

| Starter | Qué añade | Qué no hace automáticamente |
| --- | --- | --- |
| `web` | Axum, builder `WebApplication`, controllers/macros, metadata OpenAPI. | No infiere todos los schemas, no genera cliente TypeScript y no registra controllers sin código de arranque. |
| `data` | `Entity`, `Repository`, `InMemoryRepository`, `RepositoryHandle`. | El almacenamiento en memoria no persiste entre ejecuciones y el orden de `HashMap` no es un contrato estable. |
| `data-sqlx` | Pool SQLx y repositorios JSON/relacional para SQLite. | No incluye PostgreSQL/MySQL, ORM ni creación automática de tablas relacionales. |
| `security` | Middleware JWT, RBAC, Argon2, OAuth2 Authorization Code + PKCE y CORS allow-list. | No crea endpoints de registro/login, usuarios, sesiones servidoras ni política completa de refresh tokens. |
| `actuator` | Health, liveness/readiness y endpoint Prometheus. | No protege endpoints ni instala automáticamente métricas HTTP en un router. |
| `actuator-sqlx` | Lo anterior más SQLx SQLite y health check `SELECT 1`. | No incluye otros drivers SQL. |
| `validation` | Derive `Validate`, extractor `ValidatedJson` y respuestas RFC 9457. Implica `web`. | No hace reglas entre campos, sanitización ni validación RFC completa de correo. |
| `test` | TestContext, TestClient, macros de test y MockRepository. | No es un generador de mocks universal ni sustituye tests con infraestructura real. |

La opción `all` de la fachada incluye `web`, `data`, `security`, `actuator`, `validation` y `test`, pero no `data-sqlx` ni `actuator-sqlx`.

## Flujo funcional de arranque

Una app generada carga propiedades de `application.toml` y perfiles, construye un contexto, crea sus adapters/servicios/controllers, registra beans y llama `ApplicationContext::start()`. Después combina el router de API con los endpoints operativos y sirve el router. El arranque es código Rust visible, no escaneo automático.

La CLI crea una app de ejemplo para cada combinación de starters: `data` guarda/lee un registro en memoria; SQLx crea migración y usa SQLite; `actuator-sqlx` añade un health check de base de datos; `validation` habilita el extractor sin generar un modelo de negocio; `test` genera un test de ruta. Seleccionar `security` activa la feature pero no instala auth middleware ni crea login en `main.rs`.

## Escenarios adecuados hoy

- Aprendizaje y prototipos de arquitectura backend en Rust.
- MVPs, servicios internos o APIs con alcance controlado, siempre que SQLite cubra persistencia y el equipo acepte cambios de API.
- Aplicaciones Angular separadas que consumen endpoints Linda mediante HTTP/JSON.
- Tests rápidos de componentes, repositorios y rutas con doubles en proceso.

## Lo que debe evaluarse antes de producción

1. **Madurez:** paquete `0.1.0`; no existe promesa de estabilidad ni guía de migración entre versiones.
2. **Persistencia:** adapters SQLx únicamente para SQLite. Concurrencia multi-nodo o requisitos de PostgreSQL necesitan otro adapter, que no está incluido.
3. **Identidad:** la app debe diseñar almacenamiento de usuarios, login, sesiones, expiración/renovación y revocación de credenciales.
4. **Contrato HTTP:** varios schemas OpenAPI son manuales; se debe mantener el contrato y cubrir errores/validación.
5. **Operación:** proteger métricas/health según el entorno, configurar TLS/proxy, secretos, logging, backups y alertas.
6. **Verificación:** ejecutar Rust tests, Clippy y macros en un entorno con toolchain; exigir CI verde antes de un release.
7. **Pruebas de carga y seguridad:** los starters no sustituyen threat modeling, rate limiting, auditoría ni pruebas de despliegue.

## Semántica importante para el usuario

- El `Repository` por defecto puede cargar toda la tabla en memoria y hacer varias llamadas; los adapters optimizados solo cubren los adapters incluidos.
- El `find_all` de `InMemoryRepository` itera `HashMap`: no asumas orden determinista.
- La política RBAC es de **cualquier rol** (OR). Una política vacía deniega.
- `pre_authorize` no verifica tokens por sí sola; requiere que middleware ponga `Claims` en request extensions.
- CORS no es autorización; restringe lo que los navegadores permiten leer desde otros orígenes.
- `OpenApiOperation::bearer_auth()` documenta bearer JWT pero no instala un guard/middleware.
- `Validate::email` es una comprobación estructural acotada, no verificación de dominio ni de entrega; valida solo reglas de campo, no invariantes entre varios campos.
- `ValidatedJson<T>` responde 422 para constraints; no infiere schemas OpenAPI ni conserva el valor rechazado en errores.
- Los datos del adapter `sqlite::memory:` se pierden al terminar el proceso.
