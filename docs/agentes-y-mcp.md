# Entorno de Agentes IA, Servidor MCP y Grafo de Conocimiento (`.agents`)

La carpeta [`.agents/`](../.agents/README.md) en la raíz del repositorio integra un entorno completo y de código abierto (MIT / Apache-2.0) para desarrollo asistido por agentes IA, auditoría arquitectónica continua y exploración semántica del código en **Windows 10**, Linux y macOS.

## Componentes Principales

1. **Servidor MCP Open-Source (`.agents/mcp/linda_mcp_server.py`)**:
   - Implementa el protocolo estándar **Model Context Protocol (JSON-RPC 2.0 sobre `stdio`)** con soporte simultáneo para encabezados `Content-Length` y líneas JSONL, además de modo binario `msvcrt` nativo en Windows 10.
   - Expone **52 herramientas MCP** (`graph_summary`, `graph_query_entity`, `graph_crate_dependencies`, `graph_impact_analysis`, `graph_shortest_path`, `architecture_audit`, `sql_dialect_helper`, `scaffold_command_builder`, `generate_slice_command`, `hardware_tuning_advisor`, `openapi_spec_builder`, `distribution_advisor`, `security_hardening_advisor`, `polyglot_sdk_preview`, `migration_ddl_preview`, `feature_flag_simulate`, `webhook_hmac_helper`, `windows10_ipc_helper`, `job_queue_sql_helper`, `jwt_and_tenant_rls_helper`, `audit_chain_helper`, `schema_and_ffi_helper`, `blob_and_pii_helper`, `fts_and_grpc_helper`, `websocket_and_slo_helper`, `temporal_sql_and_loadtest_helper`, `totp_and_dpapi_helper`, `abac_and_k8s_helper`, `oauth_pkce_and_credman_helper`, `tenant_quota_and_observability_helper`, `gdpr_privacy_and_json_sql_helper`, `rfc9421_and_sbom_helper`, `cloudevents_and_mtls_helper`, `geospatial_and_winget_helper`, `ledger_and_vector_sql_helper`, `scim_and_graphql_helper`, `webauthn_and_cdc_sql_helper`, `json_patch_and_asyncapi_helper`, `sharding_and_hlc_helper`, `adaptive_concurrency_and_terraform_helper`, `probabilistic_and_crdt_helper`, `timeseries_and_helm_helper`, `swim_gossip_and_wtinylfu_helper`, `stream_offsets_and_keda_helper`, `raft_quorum_and_hedging_helper`, `xa_2pc_and_canary_rollout_helper`, `wfq_slab_and_geo_federation_helper`, `online_backfill_and_mesh_helper`, `wal_p2c_and_htb_helper`, `materialized_view_and_cilium_helper`, `lsm_merkle_and_deadline_helper`, `partition_retention_and_pitr_helper`), recursos documentales (`linda://manuals/*`, `linda://graph/*`) y prompts arquitectónicos.
   - Incluye descriptores listos en `.agents/mcp.json` y `.agents/config/{claude_desktop_config,vscode_mcp,cursor_mcp}.json`, junto con lanzadores `.agents/mcp/start-mcp.{ps1,sh}`.

2. **Base de Datos de Grafos Local (`.agents/graph/`)**:
   - `indexer.py` analiza de forma determinista los crates del workspace, `examples/petclinic-rust`, migraciones SQL y el frontend Angular, generando `knowledge_graph.sqlite` (con índices y vista recursiva `v_crate_dependency_closure`, inspeccionable desde **DBeaver**) y `knowledge_graph.json`.
   - `query.py` ofrece consultas de sub-milisegundo desde terminal (`summary`, `find`, `deps`, `impact`, `path`, `endpoints`, `violations`).

3. **Plugins, Addons y Manuales Técnicos (`.agents/{plugins,addons,manuals}/`)**:
   - **Plugins**: `clean_arch_guard.py` (regla de dependencias Clean Architecture), `sql_migration_auditor.py` (ordenación y checksums `FNV-1a` normalizando `CRLF`/`LF`) y `endpoint_parity_inspector.py`.
   - **Addons**: `windows10-dev-setup.ps1` (diagnóstico de `rustc`, `cl.exe`, `LongPathsEnabled` en NTFS y DBeaver), `dbeaver-workspace-sync.py` y hooks `pre-commit-hook.{ps1,sh}`.
   - **Manuales**: 5 guías técnicas en `.agents/manuals/` cubriendo Clean Architecture & SOLID, catálogo de los 12 crates, conectividad multi-motor SQL (`PostgreSQL`, `MySQL`, `MariaDB`, `MSSQL`, `Oracle`, `SQLite`) + DBeaver, CLI/instalador en Windows 10 y protocolo MCP.
