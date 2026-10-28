# Manual Técnico 05 — Servidor MCP, Plugins, Addons y Base de Datos de Grafos Local

## 1. Arquitectura de `.agents/`

```text
.agents/
├── mcp.json                              # Descriptor estándar MCP (Windows 10 + POSIX)
├── config/
│   ├── claude_desktop_config.json        # Preset para Claude Desktop / Claude Code en Windows 10
│   ├── vscode_mcp.json                   # Preset para VS Code GitHub Copilot MCP
│   └── cursor_mcp.json                   # Preset para Cursor / Windsurf / Zed
├── mcp/
│   ├── linda_mcp_server.py               # Servidor MCP JSON-RPC 2.0 open-source (0 dependencias externas)
│   ├── start-mcp.ps1                     # Lanzador nativo PowerShell (Windows 10)
│   └── start-mcp.sh                      # Lanzador POSIX (Linux / macOS)
├── graph/
│   ├── schema.sql                        # Esquema SQLite + vista recursiva v_crate_dependency_closure
│   ├── indexer.py                        # Indexador determinista Rust + Cargo + SQL + Angular
│   ├── query.py                          # Motor de consultas CLI y librería de grafos (BFS / caminos mínimos)
│   ├── knowledge_graph.sqlite            # Base de datos local indexada compatible con SQLite y DBeaver
│   └── knowledge_graph.json              # Instantánea JSON portable del grafo
├── plugins/
│   ├── clean_arch_guard.py               # Auditor de dirección de dependencias Clean Architecture
│   ├── sql_migration_auditor.py          # Auditor de migraciones SQL y checksums FNV-1a
│   └── endpoint_parity_inspector.py      # Inspector de paridad REST Rust <-> Frontend Angular
├── addons/
│   ├── windows10-dev-setup.ps1           # Diagnóstico y ajuste de entorno Windows 10
│   ├── dbeaver-workspace-sync.py         # Sincronizador de conexiones DBeaver + grafo SQLite
│   ├── pre-commit-hook.ps1               # Hook pre-commit para PowerShell
│   └── pre-commit-hook.sh                # Hook pre-commit POSIX
└── manuals/                              # Manuales técnicos 01..05 servidos también como MCP Resources
```

---

## 2. Herramientas Expuestas por `linda-context-mcp`

| Herramienta MCP | Propósito |
| --- | --- |
| `graph_summary` | Resumen instantáneo de nodos, aristas, capas Clean Architecture y violaciones. |
| `graph_query_entity` | Búsqueda de crates, módulos, structs, enums, traits, funciones, macros o endpoints con sus relaciones entrantes y salientes. |
| `graph_crate_dependencies` | Dependencias directas, clausura transitiva (`v_crate_dependency_closure`) y dependientes inversos. |
| `graph_impact_analysis` | Análisis de radio de impacto (*blast radius* BFS inverso) al modificar un símbolo o crate. |
| `graph_shortest_path` | Camino semántico más corto entre dos entidades cualesquiera del código. |
| `architecture_audit` | Verificación en vivo de reglas Clean Architecture sobre cualquier subproyecto. |
| `sql_dialect_helper` | Metadatos de placeholders, URLs, drivers DBeaver y notas Windows 10 para los 6 motores SQL. |
| `scaffold_command_builder` | Generador validado de comandos `cargo linda new` / `init` para PowerShell y POSIX. |

---

## 3. Uso Directo desde Terminal (Windows 10 PowerShell / Bash)

```powershell
# Reindexar la base de datos de grafos tras cambios en el código
python .agents/graph/indexer.py

# Consultar resumen, entidades, dependencias transitivas, impacto y caminos semánticos
python .agents/graph/query.py summary
python .agents/graph/query.py find DatabasePoolConfig
python .agents/graph/query.py deps linda-starter-data
python .agents/graph/query.py impact DomainError
python .agents/graph/query.py path PetApiService PetController

# Probar el servidor MCP en modo autodiagnóstico
python .agents/mcp/linda_mcp_server.py --self-test
```
