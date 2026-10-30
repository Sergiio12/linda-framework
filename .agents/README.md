# `.agents` — Entorno Contextual de Agentes IA, MCP y Grafo de Conocimiento de Linda Framework

Esta carpeta proporciona a desarrolladores y agentes de IA comprensión contextual completa, herramientas abiertas **MCP (Model Context Protocol)**, plugins de verificación arquitectónica, addons optimizados para **Windows 10** y una **base de datos de grafos local** (`graph/knowledge_graph.sqlite` + `graph/knowledge_graph.json`) sin requerir dependencias externas ni conexión a internet.

## Inicio Rápido

### En Windows 10 / 11 (PowerShell)
```powershell
powershell -ExecutionPolicy Bypass -File .\.agents\addons\windows10-dev-setup.ps1 -RefreshGraph
python .\.agents\graph\query.py summary
```

### En Linux / macOS
```sh
python3 .agents/graph/indexer.py
python3 .agents/mcp/linda_mcp_server.py --self-test
python3 .agents/graph/query.py summary
```

## Contenido

- **`mcp.json` y `config/`**: Configuraciones listas para conectar `linda-context-mcp` y servidores MCP open-source (`filesystem`, `git`, `sqlite`) en Claude Code/Desktop, VS Code Copilot, Cursor, Windsurf y Zed.
- **`mcp/`**: Servidor MCP JSON-RPC 2.0 (`linda_mcp_server.py`, licencia MIT/Apache-2.0, compatible con framing `Content-Length` y JSONL, modo binario `msvcrt` en Windows 10) con 94 tools (`graph_summary`, `graph_query_entity`, `graph_crate_dependencies`, `graph_impact_analysis`, `graph_shortest_path`, `architecture_audit`, `sql_dialect_helper`, `scaffold_command_builder`, `generate_slice_command`, `hardware_tuning_advisor`, `openapi_spec_builder`, `distribution_advisor`, `security_hardening_advisor`, `polyglot_sdk_preview`, `migration_ddl_preview`, `feature_flag_simulate`, `webhook_hmac_helper`, `windows10_ipc_helper`, `job_queue_sql_helper`, `jwt_and_tenant_rls_helper`, `audit_chain_helper`, `schema_and_ffi_helper`, `blob_and_pii_helper`, `fts_and_grpc_helper`, `websocket_and_slo_helper`, `temporal_sql_and_loadtest_helper`, `totp_and_dpapi_helper`, `abac_and_k8s_helper`, `oauth_pkce_and_credman_helper`, `tenant_quota_and_observability_helper`, `gdpr_privacy_and_json_sql_helper`, `rfc9421_and_sbom_helper`, `cloudevents_and_mtls_helper`, `geospatial_and_winget_helper`, `ledger_and_vector_sql_helper`, `scim_and_graphql_helper`, `webauthn_and_cdc_sql_helper`, `json_patch_and_asyncapi_helper`, `sharding_and_hlc_helper`, `adaptive_concurrency_and_terraform_helper`, `probabilistic_and_crdt_helper`, `timeseries_and_helm_helper`, `swim_gossip_and_wtinylfu_helper`, `stream_offsets_and_keda_helper`, `raft_quorum_and_hedging_helper`, `xa_2pc_and_canary_rollout_helper`, `wfq_slab_and_geo_federation_helper`, `online_backfill_and_mesh_helper`, `wal_p2c_and_htb_helper`, `materialized_view_and_cilium_helper`, `lsm_merkle_and_deadline_helper`, `partition_retention_and_pitr_helper`, `columnar_ddsketch_and_dpop_helper`, `columnstore_chaos_and_julia_helper`, `hnsw_bbr_and_large_pages_helper`, `zanzibar_wasm_and_ocaml_helper`, `hybrid_bm25_ssi_and_rio_helper`, `erasure_coding_otelcol_and_fsharp_helper`, `fastcdc_calvin_and_tp_io_helper`, `dp_budget_gateway_and_clojure_helper`, `xor_filter_tapir_and_futex_helper`, `bandit_gitops_and_haskell_helper`, `iblt_pid_autoscale_and_smb_rdma_helper`, `envelope_kms_falco_and_perl_helper`, `art_cuckoo_and_proc_groups_helper`, `shamir_quorum_kyverno_and_erlang_helper`, `epaxos_tdigest_sieve_and_ring_helper`, `spire_svid_epaxos_sql_and_racket_helper`, `maglev_surf_and_udp_uso_helper`, `snapshot_cut_dataplane_and_nim_helper`, `craq_monkey_s3fifo_and_alpc_helper`, `craq_sql_karpenter_and_crystal_helper`, `corfu_masstree_cuckoo_and_transmitfile_helper`, `corfu_sql_dragonfly_oci_and_dlang_helper`, `faster_bwtree_theta_kll_and_fibers_helper`, `faster_sql_cell_shuffle_and_vlang_helper`, `aop_batch_predicate_and_prefetch_helper`, `batch_sql_spring_migrator_and_groovy_helper`, `fsm_eip_backpressure_and_hires_timer_helper`, `fsm_sql_contract_tests_and_ada_helper`, `ai_rag_config_epoch_session_and_ecoqos_helper`, `session_sql_ai_gateway_and_fortran_helper`, `modulith_gateway_bitemporal_and_sio_cpu_helper`, `event_publications_sql_bitemporal_audit_and_cobol_helper`, `stream_binder_acl_transit_and_pipe_sddl_helper`, `durable_workflow_sql_and_matlab_helper`, `shedlock_graphql_oidc_and_wfp_helper`, `scheduler_locks_sql_federation_and_tcl_helper`, `config_bus_rsocket_dmn_and_dpapi_helper`, `config_epochs_sql_dmn_and_prolog_helper`, `ldap_saml_spnego_amqp_and_sspi_helper`, `saml_amqp_sql_hateoas_and_lisp_helper`, `soap_ws_security_fix_iso20022_and_cet_helper`, `wsse_fix_sql_discovery_and_smalltalk_helper`), recursos `linda://manuals/*` y prompts guiados.
- **`graph/`**: Base de datos local de grafos en SQLite (`knowledge_graph.sqlite`, inspeccionable también desde **DBeaver**) e instantánea JSON (`knowledge_graph.json`), indexando los crates, módulos, capas Clean Architecture, tipos, traits, inyecciones `#[inject]`, endpoints REST, migraciones SQL y llamadas del frontend Angular.
- **`plugins/`**: `clean_arch_guard.py`, `sql_migration_auditor.py` y `endpoint_parity_inspector.py`.
- **`addons/`**: `windows10-dev-setup.ps1`, `dbeaver-workspace-sync.py` y hooks `pre-commit-hook.{ps1,sh}`.
- **`manuals/`**: 5 manuales técnicos exhaustivos sobre Clean Architecture & SOLID, catálogo de crates, conectividad multi-motor SQL + DBeaver, CLI/instalador Windows 10 y protocolo MCP.
