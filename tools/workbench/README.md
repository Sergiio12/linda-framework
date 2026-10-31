# Linda Deep Testing Workbench (`tools/workbench/`)

Laboratorio web interactivo de pila completa diseñado para probar en profundidad todos los subsistemas reales de **Linda Framework** desde cualquier navegador (Windows 10, Linux, macOS o entornos aislados sin acceso a Internet).

## Arquitectura del Laboratorio

1. **Motor Nativo Rust (`engine.rs` + `autoconfig_probe.rs`)**:
   - Compilado directamente con `rustc 1.88+` contra los módulos reales de `linda-core`, `linda-autoconfigure` (`48` autoconfiguraciones `enterprise()`), `linda-starter-data` (`6` dialectos SQL + `QueryBuilder` + catálogos bitemporales/durables/ShedLock/Config-Epochs-DMN/SAML-AMQP-Directory/SOAP-FIX-Discovery/IoT-EDI-PQC/Payments-Attestation-Grid/Avionics-SupplyChain-ORAN), `linda-starter-validation` (`rules.rs` + RFC 9457) y `linda-cli` (auditor Clean Architecture, scaffolder `cargo linda new`, `45` SDKs políglotas y `46` plantillas de migración DDL).
2. **Servidor HTTP/1.1 Multi-Hilo (`server.py`)**:
   - Escucha en `0.0.0.0:4321` con soporte nativo para vistas previas embebidas (`iframe`) y cabeceras `Host` dinámicas.
   - Expone los **18 endpoints `/actuator/*`** (incluyendo `/actuator/prometheus`, `/actuator/conditions`, `/actuator/health/liveness` y `/actuator/health/readiness`), las **100 herramientas MCP** de `.agents/mcp/linda_mcp_server.py` y el **Grafo de Conocimiento SQLite** (`.agents/graph/knowledge_graph.sqlite`).
3. **Interfaz Web Interactiva (`static/index.html`, `styles.css`, `app.js`)**:
   - Cero dependencias externas de CDN (100 % funcional offline) y rutas API estrictamente relativas (`/api/workbench/*`, `/actuator/*`).

## Ejecución Rápida

```bash
python3 tools/workbench/server.py --host 0.0.0.0 --port 4321
```

En **Windows 10 PowerShell**:

```powershell
python .\tools\workbench\server.py --host 0.0.0.0 --port 4321
```

## Pruebas End-to-End Automatizadas

```bash
python3 tools/workbench/test_workbench_e2e.py
```
