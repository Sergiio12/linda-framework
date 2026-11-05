# Documentación de Linda

Linda es un backend framework Rust modular en versión `0.1.0`. El [README](../README.md) resume el proyecto; estas guías separan el uso, la arquitectura y las capacidades por módulo.

## Primeros pasos y uso

- [Instrucciones de instalación, generación y ejecución](../instrucciones.md)
- [Manual funcional, capacidades y límites](funcionalidades.md)
- [Configuración, perfiles y variables](configuracion.md)
- [Eventos de aplicación y ciclo de vida](eventos.md)
- [Tareas programadas](tareas-programadas.md)
- [Caché: TTL, capacidad y estadísticas](cache.md)
- [Logging y niveles en runtime](logging.md)
- [Autoconfiguración y condiciones](autoconfiguracion.md)
- [CLI, generación y starters](cli.md)
- [Distribución y releases: artefactos, checksums y cómo cortar una versión](distribucion.md)
- [Windows: qué instalar, dónde y cómo (MSVC, Rust, Git, Node.js)](windows.md)
- [Web, OpenAPI e integración Angular](angular-integration.md)

## Aplicación web Linda Studio

- [Web completa, playground e instrucciones de ejecución](../examples/linda-studio/README.md)
- [Análisis arquitectónico y decisiones de integración](linda-studio-analisis.md)

## Referencia técnica

- [Auditoría arquitectónica profunda (Fase 1)](auditoria-fase1.md)
- [Arquitectura interna y Clean Architecture (Fase 2)](arquitectura.md)
- [Macros de componentes, controllers, beans y tests](macros.md)
- [Datos multi-motor (PostgreSQL, MySQL, MariaDB, MSSQL, Oracle, SQLite) y DBeaver (Fase 3)](datos.md)
- [Entorno de Agentes IA, MCP y Grafo de Conocimiento `.agents` (Fase 5)](agentes-y-mcp.md)
- [Seguridad: JWT, RBAC, CORS, contraseñas y OAuth2](seguridad.md)
- [Validación de solicitudes y Problem Details](validacion.md)
- [Health checks, métricas, tracing y operación](operacion.md)
- [Testing, CI y desarrollo del workspace](testing-y-desarrollo.md)

## Principio de lectura

El código y sus pruebas son la referencia definitiva para las firmas exactas de las APIs. Los ejemplos de esta documentación explican la integración prevista, pero no sustituyen las comprobaciones `cargo fmt`, `cargo check`, `cargo test` y `cargo clippy` del workspace. La versión `0.1.x` no debe presentarse como una API estable.
