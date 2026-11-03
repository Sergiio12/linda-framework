#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Automated End-to-End Test Suite for Fase 5 (`.agents`).

Verifies:
1. Knowledge graph SQLite & JSON indexing, zero Clean Architecture violations,
   recursive CTE `v_crate_dependency_closure`, and cross-stack `CALLS_ENDPOINT`.
2. Graph query engine (`summary`, `find`, `deps`, `impact`, `path`, `endpoints`).
3. Full MCP JSON-RPC 2.0 protocol over both `Content-Length` framed stdio and
   JSONL stdio (`initialize`, `tools/list`, all 8 tools, `resources/*`, `prompts/*`).
4. Open-source plugins (`clean_arch_guard`, `sql_migration_auditor`,
   `endpoint_parity_inspector`) and DBeaver addon (`dbeaver-workspace-sync`).
"""

from __future__ import annotations

import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

AGENTS_DIR = pathlib.Path(__file__).resolve().parents[1]
REPO_ROOT = AGENTS_DIR.parent
sys.path.insert(0, str(AGENTS_DIR / "graph"))
sys.path.insert(0, str(AGENTS_DIR / "plugins"))
sys.path.insert(0, str(AGENTS_DIR / "addons"))
sys.path.insert(0, str(AGENTS_DIR / "mcp"))

from query import KnowledgeGraphClient  # noqa: E402
from clean_arch_guard import audit_directory  # noqa: E402
from sql_migration_auditor import audit_migrations  # noqa: E402


def encode_framed_rpc(msg: dict) -> bytes:
    raw = json.dumps(msg).encode("utf-8")
    return f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw


def decode_framed_stream(data: bytes) -> list[dict]:
    out = []
    idx = 0
    while idx < len(data):
        hdr_end = data.find(b"\r\n\r\n", idx)
        if hdr_end == -1:
            break
        header = data[idx:hdr_end].decode("ascii")
        length = int(header.split(":", 1)[1].strip())
        body_start = hdr_end + 4
        body = data[body_start : body_start + length]
        out.append(json.loads(body.decode("utf-8")))
        idx = body_start + length
    return out


class AgentsEnvironmentTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        res = subprocess.run(
            [sys.executable, str(AGENTS_DIR / "graph/indexer.py")],
            cwd=str(REPO_ROOT),
            capture_output=True,
            text=True,
            check=True,
        )
        assert "0 Clean Architecture violations" in res.stdout, res.stdout
        cls.client = KnowledgeGraphClient(AGENTS_DIR / "graph/knowledge_graph.sqlite")

    def test_knowledge_graph_summary_and_schema(self) -> None:
        summary = self.client.summary()
        self.assertGreater(summary["total_nodes"], 3000)
        self.assertGreater(summary["total_edges"], 3200)
        self.assertEqual(summary["layer_violations"], 0)
        self.assertGreaterEqual(summary["nodes_by_kind"]["crate"], 13)
        self.assertIn("CALLS_ENDPOINT", summary["edges_by_relation"])

    def test_crate_dependency_closure_and_impact_analysis(self) -> None:
        deps = self.client.crate_dependencies("linda")
        self.assertIn("linda-core", deps["direct_dependencies"])
        self.assertIn("linda-starter-data", deps["direct_dependencies"])

        core_deps = self.client.crate_dependencies("linda-core")
        reverse_names = {item["crate"] for item in core_deps["reverse_dependents"]}
        self.assertIn("linda-starter-web", reverse_names)
        self.assertIn("linda-starter-data", reverse_names)

        impact = self.client.impact_analysis("DomainError")
        self.assertGreaterEqual(len(impact["seeds"]), 1)

        path_res = self.client.shortest_path("crate:linda", "crate:linda-core")
        self.assertTrue(path_res["found"])

    def test_mcp_server_content_length_framed_protocol(self) -> None:
        requests = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
            {
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {"name": "sql_dialect_helper", "arguments": {"engine": "oracle"}},
            },
            {
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {"name": "graph_query_entity", "arguments": {"query": "DatabasePoolConfig"}},
            },
            {
                "jsonrpc": "2.0",
                "id": 5,
                "method": "resources/read",
                "params": {"uri": "linda://manuals/01-arquitectura-limpia-y-solid"},
            },
            {
                "jsonrpc": "2.0",
                "id": 6,
                "method": "prompts/get",
                "params": {
                    "name": "new-clean-use-case",
                    "arguments": {"entity": "Invoice", "engine": "mssql"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/call",
                "params": {
                    "name": "migration_ddl_preview",
                    "arguments": {"template": "audit", "engine": "mssql"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 8,
                "method": "tools/call",
                "params": {
                    "name": "feature_flag_simulate",
                    "arguments": {"flag_key": "canary-billing", "rollout_bps": 2500},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 9,
                "method": "tools/call",
                "params": {
                    "name": "webhook_hmac_helper",
                    "arguments": {
                        "secret": "whsec_new_primary_secret_key_0002",
                        "webhook_id": "msg_29Oct2026_01",
                        "timestamp_secs": 1760000000,
                        "body": "{\"event\":\"invoice.paid\"}",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 10,
                "method": "tools/call",
                "params": {
                    "name": "windows10_ipc_helper",
                    "arguments": {"pipe_name": "linda-orders-ipc"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 11,
                "method": "tools/call",
                "params": {
                    "name": "job_queue_sql_helper",
                    "arguments": {"engine": "mssql", "queue_name": "invoices"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 12,
                "method": "tools/call",
                "params": {
                    "name": "jwt_and_tenant_rls_helper",
                    "arguments": {
                        "secret": "0123456789abcdef0123456789abcdef",
                        "sub": "usr-42",
                        "tenant_id": "clinica-caceres",
                        "engine": "postgres",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 13,
                "method": "tools/call",
                "params": {
                    "name": "audit_chain_helper",
                    "arguments": {"action": "invoice.approve", "resource_id": "inv-99"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 14,
                "method": "tools/call",
                "params": {
                    "name": "schema_and_ffi_helper",
                    "arguments": {"engine": "oracle", "lib_name": "petclinic_ffi"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 15,
                "method": "tools/call",
                "params": {
                    "name": "blob_and_pii_helper",
                    "arguments": {
                        "object_key": "tenants/acme/invoices/2026-10.pdf",
                        "column_domain": "customers.email",
                        "pii_value": "Ada@Linda.DEV",
                        "secret": "blind_index_master_key_0123456789",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 16,
                "method": "tools/call",
                "params": {
                    "name": "fts_and_grpc_helper",
                    "arguments": {"engine": "postgres", "table_name": "articles", "tcp_port": 8080},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 17,
                "method": "tools/call",
                "params": {
                    "name": "websocket_and_slo_helper",
                    "arguments": {
                        "sec_websocket_key": "dGhlIHNhbXBsZSBub25jZQ==",
                        "target_bps": 9990,
                        "total_requests": 1000,
                        "bad_requests": 8,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 18,
                "method": "tools/call",
                "params": {
                    "name": "temporal_sql_and_loadtest_helper",
                    "arguments": {"engine": "mssql", "table_name": "users", "unique_column": "email"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 19,
                "method": "tools/call",
                "params": {
                    "name": "totp_and_dpapi_helper",
                    "arguments": {
                        "secret_ascii": "12345678901234567890",
                        "unix_secs": 59,
                        "digits": 8,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 20,
                "method": "tools/call",
                "params": {
                    "name": "abac_and_k8s_helper",
                    "arguments": {"engine": "oracle", "corporate_cidr": "10.20.0.0/16", "namespace": "sec"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 21,
                "method": "tools/call",
                "params": {
                    "name": "oauth_pkce_and_credman_helper",
                    "arguments": {
                        "code_verifier": "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
                        "scopes": "orders:write openid",
                        "app_name": "petclinic",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 22,
                "method": "tools/call",
                "params": {
                    "name": "tenant_quota_and_observability_helper",
                    "arguments": {"engine": "oracle", "default_tier": "enterprise", "slo_bps": 9995},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 23,
                "method": "tools/call",
                "params": {
                    "name": "gdpr_privacy_and_json_sql_helper",
                    "arguments": {"engine": "postgres", "json_path": "preferences.currency", "retention_days": 730},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 24,
                "method": "tools/call",
                "params": {
                    "name": "rfc9421_and_sbom_helper",
                    "arguments": {"body": "hello world", "method": "POST", "path": "/api/v1/payments"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 25,
                "method": "tools/call",
                "params": {
                    "name": "cloudevents_and_mtls_helper",
                    "arguments": {"trust_domain": "prod.linda.internal"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 26,
                "method": "tools/call",
                "params": {
                    "name": "geospatial_and_winget_helper",
                    "arguments": {"engine": "mssql", "publisher": "AcmeCorp"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 27,
                "method": "tools/call",
                "params": {
                    "name": "ledger_and_vector_sql_helper",
                    "arguments": {"engine": "oracle", "currency": "EUR", "dimensions": 1536},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 28,
                "method": "tools/call",
                "params": {
                    "name": "scim_and_graphql_helper",
                    "arguments": {"user_name": "alice@acme.io", "external_id": "okta-42"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 29,
                "method": "tools/call",
                "params": {
                    "name": "webauthn_and_cdc_sql_helper",
                    "arguments": {"engine": "oracle", "rp_id": "login.acme.io", "origin": "https://login.acme.io"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 30,
                "method": "tools/call",
                "params": {
                    "name": "json_patch_and_asyncapi_helper",
                    "arguments": {"pointer": "/status", "expected_version": "7"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 31,
                "method": "tools/call",
                "params": {
                    "name": "sharding_and_hlc_helper",
                    "arguments": {"engine": "postgres", "tenant_key": "t1:ord-9", "buckets": 16},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 32,
                "method": "tools/call",
                "params": {
                    "name": "adaptive_concurrency_and_terraform_helper",
                    "arguments": {"provider": "gcp", "shards": 12, "max_replicas": 48},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 33,
                "method": "tools/call",
                "params": {
                    "name": "probabilistic_and_crdt_helper",
                    "arguments": {"expected_items": 100000, "false_positive_bps": 100, "crdt_kind": "orset"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 34,
                "method": "tools/call",
                "params": {
                    "name": "timeseries_and_helm_helper",
                    "arguments": {"engine": "postgres", "min_replicas": 4, "max_replicas": 48},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 35,
                "method": "tools/call",
                "params": {
                    "name": "swim_gossip_and_wtinylfu_helper",
                    "arguments": {
                        "mean_interval_ms": 100.0,
                        "std_dev_ms": 20.0,
                        "elapsed_ms": 950.0,
                        "wtinylfu_capacity": 2048,
                        "wheel_slots": 512,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 36,
                "method": "tools/call",
                "params": {
                    "name": "stream_offsets_and_keda_helper",
                    "arguments": {
                        "engine": "postgres",
                        "topic": "orders.events",
                        "lag_threshold": 250,
                        "max_replicas": 64,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 37,
                "method": "tools/call",
                "params": {
                    "name": "raft_quorum_and_hedging_helper",
                    "arguments": {
                        "cluster_nodes": 5,
                        "p95_ms": 48,
                        "hedge_max_ratio_bps": 1000,
                        "ring_capacity": 1024,
                        "httpsys_port": 8443,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 38,
                "method": "tools/call",
                "params": {
                    "name": "xa_2pc_and_canary_rollout_helper",
                    "arguments": {
                        "engine": "postgres",
                        "global_xid": "tx_9001",
                        "max_p99_ms": 120,
                        "replicas": 6,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 39,
                "method": "tools/call",
                "params": {
                    "name": "wfq_slab_and_geo_federation_helper",
                    "arguments": {
                        "local_region": "eu-south-madrid",
                        "residency_zone": "EU",
                        "default_quantum": 200,
                        "slab_capacity": 1024,
                        "dscp_value": 46,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 40,
                "method": "tools/call",
                "params": {
                    "name": "online_backfill_and_mesh_helper",
                    "arguments": {
                        "engine": "postgres",
                        "timeout_ms": 2000,
                        "primary_region": "eu-south-2",
                        "failover_region": "eu-central-1",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 40,
                "method": "tools/call",
                "params": {
                    "name": "wal_p2c_and_htb_helper",
                    "arguments": {
                        "wal_batch_bytes": 65536,
                        "p2c_alpha_bps": 2500,
                        "htb_root_ceil_tps": 50000,
                        "drive_letter": "D",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 41,
                "method": "tools/call",
                "params": {
                    "name": "materialized_view_and_cilium_helper",
                    "arguments": {
                        "engine": "postgres",
                        "view_name": "mv_tenant_daily_revenue",
                        "namespace": "prod-ebpf",
                        "egress_fqdn": "db.eu.linda.internal",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 42,
                "method": "tools/call",
                "params": {
                    "name": "lsm_merkle_and_deadline_helper",
                    "arguments": {
                        "memtable_bytes": 16777216,
                        "merkle_buckets": 256,
                        "deadline_ms": 2500,
                        "loopback_port": 8080,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 43,
                "method": "tools/call",
                "params": {
                    "name": "partition_retention_and_pitr_helper",
                    "arguments": {
                        "engine": "postgres",
                        "parent_table": "audit_events",
                        "partition_name": "audit_events_2026_10",
                        "bucket": "s3://linda-pitr-eu-south-2/wal",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 44,
                "method": "tools/call",
                "params": {
                    "name": "columnar_ddsketch_and_dpop_helper",
                    "arguments": {
                        "alpha_bps": 100,
                        "max_bins": 1024,
                        "dpop_skew_secs": 45,
                        "drive_letter": "D",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 45,
                "method": "tools/call",
                "params": {
                    "name": "columnstore_chaos_and_julia_helper",
                    "arguments": {
                        "engine": "mssql",
                        "table_name": "telemetry_archive",
                        "namespace": "prod-eu",
                        "latency_ms": 95,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 46,
                "method": "tools/call",
                "params": {
                    "name": "hnsw_bbr_and_large_pages_helper",
                    "arguments": {
                        "hnsw_dimensions": 384,
                        "hnsw_m_links": 16,
                        "bbr_rtt_us": 4000,
                        "working_set_mib": 64,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 47,
                "method": "tools/call",
                "params": {
                    "name": "zanzibar_wasm_and_ocaml_helper",
                    "arguments": {
                        "engine": "postgres",
                        "plugin_name": "zanzibar-edge",
                        "max_fuel": 400000,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 48,
                "method": "tools/call",
                "params": {
                    "name": "hybrid_bm25_ssi_and_rio_helper",
                    "arguments": {
                        "bm25_k1": 1.2,
                        "rrf_k": 60,
                        "rq_depth": 512,
                        "slice_bytes": 16384,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 49,
                "method": "tools/call",
                "params": {
                    "name": "erasure_coding_otelcol_and_fsharp_helper",
                    "arguments": {
                        "engine": "oracle",
                        "data_k": 6,
                        "parity_m": 3,
                        "slow_ms": 200,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 50,
                "method": "tools/call",
                "params": {
                    "name": "fastcdc_calvin_and_tp_io_helper",
                    "arguments": {
                        "cdc_avg_bytes": 8192,
                        "calvin_max_epoch_tx": 4096,
                        "min_threads": 8,
                        "max_threads": 64,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 51,
                "method": "tools/call",
                "params": {
                    "name": "dp_budget_gateway_and_clojure_helper",
                    "arguments": {
                        "engine": "postgres",
                        "epsilon": 0.5,
                        "l1_sensitivity": 1.0,
                        "hostname": "edge.linda.internal",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 52,
                "method": "tools/call",
                "params": {
                    "name": "xor_filter_tapir_and_futex_helper",
                    "arguments": {
                        "fault_tolerance_f": 2,
                        "expected_keys": 10000,
                        "word_bytes": 8,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 53,
                "method": "tools/call",
                "params": {
                    "name": "bandit_gitops_and_haskell_helper",
                    "arguments": {
                        "engine": "postgres",
                        "experiment_id": "checkout-canary",
                        "repo_url": "https://github.com/acme/orders.git",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 54,
                "method": "tools/call",
                "params": {
                    "name": "iblt_pid_autoscale_and_smb_rdma_helper",
                    "arguments": {
                        "expected_diff_d": 64,
                        "arrival_rps": 1800.0,
                        "p95_latency_ms": 80.0,
                        "rdma_nics": 2,
                        "link_speed_gbps": 100,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 55,
                "method": "tools/call",
                "params": {
                    "name": "envelope_kms_falco_and_perl_helper",
                    "arguments": {
                        "engine": "postgres",
                        "active_kek_version": 3,
                        "app_name": "vault-api",
                        "port": 8443,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 56,
                "method": "tools/call",
                "params": {
                    "name": "art_cuckoo_and_proc_groups_helper",
                    "arguments": {
                        "cuckoo_capacity": 8192,
                        "total_logical_cores": 192,
                        "numa_nodes": 4,
                        "worker_threads": 64,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 57,
                "method": "tools/call",
                "params": {
                    "name": "shamir_quorum_kyverno_and_erlang_helper",
                    "arguments": {
                        "engine": "postgres",
                        "ceremony_id": "ceremony-2026-q4",
                        "threshold_t": 3,
                        "total_shares_n": 5,
                        "app_name": "quorum-vault",
                        "registry": "ghcr.io/linda-enterprise",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 58,
                "method": "tools/call",
                "params": {
                    "name": "epaxos_tdigest_sieve_and_ring_helper",
                    "arguments": {
                        "cluster_size": 5,
                        "tdigest_compression": 150.0,
                        "sieve_capacity": 8192,
                        "ring_capacity_bytes": 262144,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 59,
                "method": "tools/call",
                "params": {
                    "name": "spire_svid_epaxos_sql_and_racket_helper",
                    "arguments": {
                        "engine": "postgres",
                        "app_name": "egalitarian-api",
                        "trust_domain": "prod.linda.internal",
                        "namespace": "zero-trust",
                        "batch_limit": 128,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 60,
                "method": "tools/call",
                "params": {
                    "name": "maglev_surf_and_udp_uso_helper",
                    "arguments": {
                        "maglev_table_size": 65537,
                        "backend_count": 16,
                        "surf_suffix_bits": 8,
                        "udp_mss_bytes": 1200,
                        "max_coalesced_bytes": 64800,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 61,
                "method": "tools/call",
                "params": {
                    "name": "snapshot_cut_dataplane_and_nim_helper",
                    "arguments": {
                        "engine": "postgres",
                        "stream_topology": "payments-pipeline",
                        "app_name": "edge-gateway",
                        "port": 8443,
                        "rss_queues": 8,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 62,
                "method": "tools/call",
                "params": {
                    "name": "craq_monkey_s3fifo_and_alpc_helper",
                    "arguments": {
                        "craq_chain_len": 5,
                        "lsm_size_ratio": 10,
                        "lsm_levels": 5,
                        "lsm_bits_per_entry": 8.0,
                        "s3fifo_capacity": 1024,
                        "alpc_port_name": "linda-alpc-bus",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 63,
                "method": "tools/call",
                "params": {
                    "name": "craq_sql_karpenter_and_crystal_helper",
                    "arguments": {
                        "engine": "postgres",
                        "object_key": "acct:42",
                        "app_name": "craq-storage-api",
                        "namespace": "production",
                        "max_cpu_cores": 64,
                        "max_memory_gi": 256,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 64,
                "method": "tools/call",
                "params": {
                    "name": "corfu_masstree_cuckoo_and_transmitfile_helper",
                    "arguments": {
                        "corfu_stripes": 4,
                        "corfu_replicas": 3,
                        "masstree_key_len_bytes": 37,
                        "cuckoo_buckets_per_shard": 64,
                        "transmitfile_chunk_bytes": 16777216,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 65,
                "method": "tools/call",
                "params": {
                    "name": "corfu_sql_dragonfly_oci_and_dlang_helper",
                    "arguments": {
                        "engine": "postgres",
                        "stream_id": "orders-smr",
                        "app_name": "corfu-dlang-app",
                        "namespace": "production",
                        "seed_replicas": 3,
                        "cache_size_gi": 32,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 66,
                "method": "tools/call",
                "params": {
                    "name": "faster_bwtree_theta_kll_and_fibers_helper",
                    "arguments": {
                        "faster_mutable_bytes": 16777216,
                        "faster_readonly_bytes": 33554432,
                        "bwtree_consolidation_threshold": 8,
                        "theta_nominal_entries": 4096,
                        "kll_k": 200,
                        "fibers_per_os_thread": 128,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 67,
                "method": "tools/call",
                "params": {
                    "name": "faster_sql_cell_shuffle_and_vlang_helper",
                    "arguments": {
                        "engine": "postgres",
                        "namespace_kv": "orders-kv",
                        "app_name": "cell-arch-app",
                        "namespace": "production",
                        "cells": 8,
                        "shuffle_k": 2,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 68,
                "method": "tools/call",
                "params": {
                    "name": "aop_batch_predicate_and_prefetch_helper",
                    "arguments": {
                        "batch_chunk_size": 512,
                        "batch_max_item_retries": 3,
                        "batch_max_skips": 20,
                        "predicate_max_ast_nodes": 96,
                        "prefetch_ranges": 16,
                        "warm_bytes_per_range": 65536,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 69,
                "method": "tools/call",
                "params": {
                    "name": "batch_sql_spring_migrator_and_groovy_helper",
                    "arguments": {
                        "engine": "postgres",
                        "job_name": "nightly-settlement",
                        "app_name": "orders-platform",
                        "bounded_contexts": "orders,billing,settlement",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 70,
                "method": "tools/call",
                "params": {
                    "name": "fsm_eip_backpressure_and_hires_timer_helper",
                    "arguments": {
                        "fsm_max_history": 256,
                        "eip_max_inflight_groups": 2048,
                        "stream_buffer_capacity": 1024,
                        "stream_low_watermark": 256,
                        "stream_high_watermark": 768,
                        "timer_resolution_us": 500,
                        "mmcss_task": "Pro Audio",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 71,
                "method": "tools/call",
                "params": {
                    "name": "fsm_sql_contract_tests_and_ada_helper",
                    "arguments": {
                        "engine": "postgres",
                        "machine_def": "order_fulfillment_v1",
                        "app_name": "orders-platform",
                        "consumers": "checkout-spa,mobile-bff",
                        "max_p99_ms": 45,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 72,
                "method": "tools/call",
                "params": {
                    "name": "ai_rag_config_epoch_session_and_ecoqos_helper",
                    "arguments": {
                        "rag_chunk_max_chars": 1024,
                        "rag_chunk_overlap_chars": 128,
                        "tenant_max_tokens": 500000,
                        "config_max_epochs": 16,
                        "session_idle_ttl_secs": 900,
                        "session_abs_ttl_secs": 28800,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 73,
                "method": "tools/call",
                "params": {
                    "name": "session_sql_ai_gateway_and_fortran_helper",
                    "arguments": {
                        "engine": "postgres",
                        "principal_id": "user-42",
                        "app_name": "rag-gateway-app",
                        "mmr_lambda_bps": 7000,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 75,
                "method": "tools/call",
                "params": {
                    "name": "stream_binder_acl_transit_and_pipe_sddl_helper",
                    "arguments": {
                        "partition_key": "order-eu-991",
                        "partitions": 12,
                        "pipe_leaf": "linda-workflow-ipc",
                        "max_journal_steps": 2048,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 76,
                "method": "tools/call",
                "params": {
                    "name": "durable_workflow_sql_and_matlab_helper",
                    "arguments": {
                        "engine": "postgres",
                        "workflow_id": "wf-order-77",
                        "now_ms": 1700005000,
                        "app_name": "linda-workflow-svc",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 77,
                "method": "tools/call",
                "params": {
                    "name": "shedlock_graphql_oidc_and_wfp_helper",
                    "arguments": {
                        "graphql_query": "{ orders { id lineItems { sku } } }",
                        "max_depth": 8,
                        "loopback_port": 8443,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 78,
                "method": "tools/call",
                "params": {
                    "name": "scheduler_locks_sql_federation_and_tcl_helper",
                    "arguments": {
                        "engine": "postgres",
                        "task_name": "billing.nightly_settlement",
                        "now_ms": 1700035000,
                        "app_name": "linda-federation-svc",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 79,
                "method": "tools/call",
                "params": {
                    "name": "config_bus_rsocket_dmn_and_dpapi_helper",
                    "arguments": {
                        "property_key": "spring.datasource.password",
                        "hit_policy": "Unique",
                        "rsocket_initial_request_n": 16,
                        "key_container": "linda-cipher-master-v1",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 80,
                "method": "tools/call",
                "params": {
                    "name": "config_epochs_sql_dmn_and_prolog_helper",
                    "arguments": {
                        "engine": "postgres",
                        "decision_id": "credit-underwriting",
                        "now_ms": 1730005000,
                        "app_name": "linda-config-dmn-svc",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 81,
                "method": "tools/call",
                "params": {
                    "name": "ldap_saml_spnego_amqp_and_sspi_helper",
                    "arguments": {
                        "s_am_account_name": "jdoe*)(uid=*",
                        "service_principal": "HTTP/api.linda.internal@CORP.LINDA.INTERNAL",
                        "amqp_poison_delivery_limit": 5,
                        "hal_base_uri": "https://api.linda.internal",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 82,
                "method": "tools/call",
                "params": {
                    "name": "saml_amqp_sql_hateoas_and_lisp_helper",
                    "arguments": {
                        "engine": "postgres",
                        "stale_before_ms": 1730000000000,
                        "max_delivery_count": 5,
                        "app_name": "linda-identity-amqp-svc",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 83,
                "method": "tools/call",
                "params": {
                    "name": "soap_ws_security_fix_iso20022_and_cet_helper",
                    "arguments": {
                        "iban": "DE89370400440532013000",
                        "sender_comp_id": "LINDA_BUY",
                        "target_comp_id": "EUROCLEAR_SELL",
                        "discovery_panic_bps": 8500,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 84,
                "method": "tools/call",
                "params": {
                    "name": "wsse_fix_sql_discovery_and_smalltalk_helper",
                    "arguments": {
                        "engine": "postgres",
                        "session_key": "LINDA_BUY->EUROCLEAR_SELL",
                        "begin_seq_no": 100,
                        "end_seq_no": 125,
                        "app_name": "linda-capital-markets",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 85,
                "method": "tools/call",
                "params": {
                    "name": "mqtt5_coap_opcua_fhir_edi_and_pqc_helper",
                    "arguments": {
                        "mqtt_share_filter": "$share/scada-pool/factory/line1/telemetry/temp",
                        "smart_scope": "launch/patient patient/Observation.rs",
                        "patient_id": "pat-1001",
                        "pqc_suite": "X25519MLKEM768",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 86,
                "method": "tools/call",
                "params": {
                    "name": "iot_edi_pqc_sql_vbs_and_apex_helper",
                    "arguments": {
                        "engine": "postgres",
                        "now_epoch_s": 1736000000,
                        "app_name": "linda-iot-edi-pqc",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 87,
                "method": "tools/call",
                "params": {
                    "name": "iso8583_diameter_tee_zkp_and_ocpp_grid_helper",
                    "arguments": {
                        "pan": "4532015112830366",
                        "ksn_hex": "FFFF9876543210E0002A",
                        "tee_arch": "amd-sev-snp",
                        "feeder_max_deci_amps": 800,
                        "goose_st_num": 5,
                        "goose_sq_num": 0,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 88,
                "method": "tools/call",
                "params": {
                    "name": "payments_tee_grid_sql_lpac_and_abap_helper",
                    "arguments": {
                        "engine": "postgres",
                        "now_epoch_s": 1736000050,
                        "app_name": "linda-payments-tee-grid",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 89,
                "method": "tools/call",
                "params": {
                    "name": "canfd_secoc_someip_ccsds_and_rekor_slsa_helper",
                    "arguments": {
                        "ccsds_ascii_payload": "123456789",
                        "ccsds_apid": 298,
                        "secoc_mac_bits": 32,
                        "rekor_tree_size": 4096,
                        "qtsa_policy_oid": "0.4.0.2023.1.1",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 90,
                "method": "tools/call",
                "params": {
                    "name": "oran_ptp_pfcp_sql_win10_ptp_and_systemverilog_helper",
                    "arguments": {
                        "engine": "postgres",
                        "t1_ns": 1000000000,
                        "t2_ns": 1000000900,
                        "t3_ns": 1000002000,
                        "t4_ns": 1000002100,
                        "app_name": "linda-avionics-slsa-oran",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 91,
                "method": "tools/call",
                "params": {
                    "name": "dds_rtps_ros2_sbe_itch_and_lob_helper",
                    "arguments": {
                        "dds_domain_id": 42,
                        "writer_reliable": True,
                        "reader_reliable": True,
                        "sbe_template_id": 101,
                        "sbe_block_length": 32,
                        "best_bid_ticks": 10045,
                        "best_ask_ticks": 10050,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 92,
                "method": "tools/call",
                "params": {
                    "name": "psi_pir_mpc_sql_mmcss_and_vhdl_helper",
                    "arguments": {
                        "engine": "postgres",
                        "symbol": "BTC-EUR",
                        "psi_intersection_cardinality": 64,
                        "psi_min_k_anonymity": 25,
                        "dscp_value": 46,
                        "app_name": "linda-robotics-hft-mpc",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 93,
                "method": "tools/call",
                "params": {
                    "name": "dicom_pacs_hipaa_bacnet_and_matter_helper",
                    "arguments": {
                        "original_study_uid": "1.2.840.113619.2.55.3.604688",
                        "bacnet_life_safety_centi_c": 1800,
                        "bacnet_operator_centi_c": 2250,
                        "knx_setpoint_centi_c": 2150,
                        "matter_discriminator": 3840,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 94,
                "method": "tools/call",
                "params": {
                    "name": "openfeature_cuped_srm_sql_etw_and_solidity_helper",
                    "arguments": {
                        "engine": "postgres",
                        "modality": "MR",
                        "observed_control": 5020,
                        "observed_treatment": 4980,
                        "etw_buffer_kb": 256,
                        "app_name": "linda-dicom-building-experiment",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 95,
                "method": "tools/call",
                "params": {
                    "name": "ethercat_profinet_tsn_did_and_oid4vp_helper",
                    "arguments": {
                        "expected_wkc": 6,
                        "actual_wkc": 6,
                        "tsn_cycle_ns": 1000000,
                        "tsn_guard_band_ns": 15000,
                        "did_web": "did:web:eudi.gob.es:issuers:pid",
                        "oid4vp_nonce": "nonce-eudi-51",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 96,
                "method": "tools/call",
                "params": {
                    "name": "iata_ndc_ais_sql_win10_nic_and_gleam_helper",
                    "arguments": {
                        "engine": "postgres",
                        "verifier_client_id": "https://rp.salud.es/oid4vp",
                        "nmea_payload": "AIVDM,1,1,,A,13aEOK?P00PD2wVMdLDRhgvL289?,0",
                        "socket_buffer_bytes": 4194304,
                        "app_name": "linda-industrial-wallet-aviation",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 97,
                "method": "tools/call",
                "params": {
                    "name": "c2pa_jumbf_provenance_and_smpte2110_scte35_helper",
                    "arguments": {
                        "manifest_urn": "urn:uuid:52-c2pa-manifest",
                        "ai_source_type": "trainedAlgorithmicMedia",
                        "ai_model_name": "Linda-Vision-XL-2026",
                        "vrx_full_packets": 16,
                        "scte35_pts_seconds": 90,
                        "scte35_break_seconds": 30,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 98,
                "method": "tools/call",
                "params": {
                    "name": "jmap_caldav_sieve_sql_win10_dxgi_and_nix_helper",
                    "arguments": {
                        "engine": "postgres",
                        "account_id": "acct-madrid-01",
                        "jmap_type_name": "Email",
                        "since_state_seq": 10,
                        "has_mailing_list_header": True,
                        "app_name": "linda-media-broadcast-jmap",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 99,
                "method": "tools/call",
                "params": {
                    "name": "ngap_5gsa_sba_slicing_and_spatial_hilbert_isobus_helper",
                    "arguments": {
                        "sst_kind": "urllc",
                        "sd_24bit_hex": "0x010203",
                        "lon": -5.8562,
                        "lat": 39.4239,
                        "isobus_can_id_hex": "0x0CF00400",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 100,
                "method": "tools/call",
                "params": {
                    "name": "zk_pedersen_nullifier_sql_win10_hvsock_and_lean4_helper",
                    "arguments": {
                        "engine": "postgres",
                        "amount_in": 1000,
                        "amount_out_1": 650,
                        "amount_out_2": 350,
                        "fiat_equiv_cents": 250000,
                        "has_ivms101_attestation": True,
                        "app_name": "linda-telco-spatial-zk",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 101,
                "method": "tools/call",
                "params": {
                    "name": "arrow_parquet_iceberg_and_xbrl_frtb_emir_helper",
                    "arguments": {
                        "row_count": 1024,
                        "alignment_bytes": 64,
                        "iceberg_added_rows": 10000,
                        "iceberg_pos_deletes": 35,
                        "mtm_minor": 500000,
                        "collateral_minor": 300000,
                        "pfe_minor": 100000,
                        "emir_uti": "959800LINDAESREG0019IRS2026110200054",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 102,
                "method": "tools/call",
                "params": {
                    "name": "mls_rfc9420_ohttp_sql_win10_stornvme_and_idris2_helper",
                    "arguments": {
                        "engine": "postgres",
                        "leaf_capacity": 8,
                        "committer_leaf": 2,
                        "nvme_queue_depth": 256,
                        "app_name": "linda-lakehouse-regtech-mls",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 103,
                "method": "tools/call",
                "params": {
                    "name": "bgp4_rpki_ipfix_and_rocev2_nvmeof_cxl3_helper",
                    "arguments": {
                        "roa_prefix_len": 16,
                        "roa_max_len": 20,
                        "roa_asn": 64512,
                        "announced_prefix_len": 24,
                        "announced_asn": 64512,
                        "initial_psn": 16777215,
                        "cxl_tier0_budget": 2,
                        "hot_page_hits": 6,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 104,
                "method": "tools/call",
                "params": {
                    "name": "dora_nis2_oscal_cvss4_sql_win10_ndv2_and_agda_helper",
                    "arguments": {
                        "engine": "postgres",
                        "affected_clients": 15000,
                        "elapsed_hours": 5,
                        "cvss_tenth": 93,
                        "ndv2_cq_depth": 4096,
                        "app_name": "linda-netsec-cxl-dora",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 105,
                "method": "tools/call",
                "params": {
                    "name": "quic_rfc9000_http3_qpack_webtransport_and_win10_msquic_helper",
                    "arguments": {
                        "varint_value": 1073741825,
                        "rtt_us": 20000,
                        "delivery_rate_bps": 125000000,
                        "max_udp_payload": 1350,
                        "session_id": 72,
                        "msquic_workers": 8,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 106,
                "method": "tools/call",
                "params": {
                    "name": "openlineage_odcs_wap_rtcm3_raim_gnss_sql_and_rocq_helper",
                    "arguments": {
                        "engine": "postgres",
                        "null_rate_bps": 15,
                        "max_null_rate_bps": 50,
                        "duplicate_keys": 0,
                        "gnss_satellites": 7,
                        "max_residual_cm": 420,
                        "app_name": "linda-quic-lineage-gnss",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 107,
                "method": "tools/call",
                "params": {
                    "name": "webrtc_ice_stun_turn_srtp_and_redfish_spdm_cdu_helper",
                    "arguments": {
                        "controlling_priority": 2130706431,
                        "controlled_priority": 1694498815,
                        "srtp_roc": 3,
                        "srtp_seq": 4096,
                        "flow_ml_per_min": 85000,
                        "inlet_milli_c": 22000,
                        "outlet_milli_c": 34000,
                        "it_power_watts": 72000,
                        "cooling_pump_watts": 3600,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 108,
                "method": "tools/call",
                "params": {
                    "name": "secs_gem_hsms_wafer_spc_sql_win10_qwave_and_fstar_helper",
                    "arguments": {
                        "engine": "postgres",
                        "target_cd_pm": 13500,
                        "sigma_cd_pm": 150,
                        "measured_cd_pm": 13620,
                        "pacing_kbps": 25000,
                        "app_name": "linda-webrtc-bmc-fab",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 109,
                "method": "tools/call",
                "params": {
                    "name": "dnp3_sav5_modbus_c37118_pmu_and_genomics_crispr_helper",
                    "arguments": {
                        "pmu_rocof_mhz_per_sec": -1350,
                        "max_abs_rocof_mhz_per_sec": 1000,
                        "n_hom_ref": 25,
                        "n_het": 50,
                        "n_hom_alt": 25,
                        "spacer_20nt": "GAGTCCGAGCAGAAGAAGAA",
                        "offtarget_20nt": "GAGTCCGAGCAGTTCCTGAA",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 110,
                "method": "tools/call",
                "params": {
                    "name": "dnssec_dane_ct_sql_win10_directml_and_dafny_helper",
                    "arguments": {
                        "engine": "postgres",
                        "substation_id": "CACERES-400KV-SUB01",
                        "rocof_threshold_mhz_s": 1000,
                        "ct_distinct_operators": 2,
                        "dml_heap_views": 65536,
                        "app_name": "linda-scada-genomics-dnssec",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 111,
                "method": "tools/call",
                "params": {
                    "name": "rail_etcs_euroradio_cbtc_and_quantum_qec_qkd_helper",
                    "arguments": {
                        "speed_mm_per_s": 80000,
                        "train_pos_mm": 1000000,
                        "eoa_pos_mm": 4000000,
                        "surface_code_distance": 9,
                        "qkd_qber_bps": 350,
                        "qkd_sifted_bits": 4096,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 112,
                "method": "tools/call",
                "params": {
                    "name": "optical_otn_dwdm_synce_sql_win10_fltmgr_and_tlaplus_helper",
                    "arguments": {
                        "engine": "postgres",
                        "rbc_corridor_id": "LAV-MADRID-CACERES-RBC01",
                        "flexgrid_n_index": -8,
                        "flexgrid_m_slots": 6,
                        "fltmgr_altitude": 371200,
                        "app_name": "linda-rail-quantum-otn",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 113,
                "method": "tools/call",
                "params": {
                    "name": "nuclear_iec61513_rps_epics_icrp103_and_seismic_shms_dart_helper",
                    "arguments": {
                        "div_fluxes_deci_pct": [1110, 1105, 1020, 1015],
                        "worker_dose_usv": 18500,
                        "pga_milli_g": 280,
                        "modal_freq_mhz": 1125,
                        "dart_residual_mm": 42,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 114,
                "method": "tools/call",
                "params": {
                    "name": "lorawan_uwb_sts_iso7816_sql_win10_winscard_and_isabelle_helper",
                    "arguments": {
                        "engine": "postgres",
                        "reactor_unit_id": "ALMARAZ-PWR-U1",
                        "uwb_tof_ps": 4200,
                        "uwb_sts_fom_pct": 92,
                        "apdu_buffer_bytes": 4096,
                        "app_name": "linda-nuclear-seismic-uwb",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 115,
                "method": "tools/call",
                "params": {
                    "name": "aviation_adsb_tcas_rvsm_and_medical_iec60601_aid_helper",
                    "arguments": {
                        "slant_range_m": 4500,
                        "closing_speed_m_s": 220,
                        "ownship_above_intruder_ft": 320,
                        "rvsm_flight_level": 350,
                        "magnetic_track_deg": 85,
                        "plateau_cm_h2o": 24,
                        "peep_cm_h2o": 10,
                        "predicted_30m_glucose_mg_dl": 64,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 116,
                "method": "tools/call",
                "params": {
                    "name": "uds_iso14229_doip_xcp_sql_win10_winusb_and_alloy_helper",
                    "arguments": {
                        "engine": "postgres",
                        "icao_hex_addr": "3460B1",
                        "xcp_target_addr_hex": "0x20001000",
                        "winusb_transfer_bytes": 65536,
                        "app_name": "linda-aviation-medical-uds",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 117,
                "method": "tools/call",
                "params": {
                    "name": "space_dtn_bpv7_ccsds_cdm_and_subsea_bop_pipeline_helper",
                    "arguments": {
                        "miss_distance_m": 320,
                        "lead_time_to_tca_secs": 7200,
                        "pipeline_length_m": 50000,
                        "npw_delta_arrival_ms": -8333,
                        "bop_accumulator_bar": 235,
                        "instant_off_cse_mv": -940,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 118,
                "method": "tools/call",
                "params": {
                    "name": "gs1_epc_vda5050_coldchain_sql_win10_rs485_and_promela_helper",
                    "arguments": {
                        "engine": "postgres",
                        "spacecraft_ipn": "ipn:42.1",
                        "vda5050_battery_soc_pct": 68,
                        "mkt_deci_c": 54,
                        "rs485_fifo_bytes": 16384,
                        "app_name": "linda-space-subsea-logistics",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 119,
                "method": "tools/call",
                "params": {
                    "name": "security_pentest_waf_redteam_and_multicore_scalability_helper",
                    "arguments": {
                        "http_path": "/v1/orders",
                        "content_length": 128,
                        "has_transfer_encoding": True,
                        "worker_threads": 8,
                        "ops_per_worker": 2000,
                        "noisy_flood_requests": 500,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 120,
                "method": "tools/call",
                "params": {
                    "name": "security_scale_sql_win10_conditional_accept_and_cbmc_helper",
                    "arguments": {
                        "engine": "postgres",
                        "threat_category": "RFC9112_HTTP_SMUGGLING",
                        "listen_port": 8088,
                        "max_half_open": 16384,
                        "app_name": "linda-security-scale-audit",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 121,
                "method": "tools/call",
                "params": {
                    "name": "bft_hotstuff_seccomp_landlock_wasi_and_zipf_chaos_helper",
                    "arguments": {
                        "validator_count": 7,
                        "syscall_name": "ptrace",
                        "landlock_path": "/etc/shadow",
                        "zipf_requests": 10000,
                        "coalesce_window": 256,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 122,
                "method": "tools/call",
                "params": {
                    "name": "bft_sandbox_chaos_sql_win10_restricted_token_and_tamarin_helper",
                    "arguments": {
                        "engine": "postgres",
                        "enforcement_action": "KillProcess",
                        "worker_alias": "LindaWasiUntrustedWorker0",
                        "app_name": "linda-bft-sandbox-chaos",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 123,
                "method": "tools/call",
                "params": {
                    "name": "differential_fuzz_oracle_and_metamorphic_audit_planner",
                    "arguments": {
                        "seed": 20261103,
                        "fuzz_iterations": 512,
                        "oracle_operations": 10000,
                        "crypto_trials": 24,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 124,
                "method": "tools/call",
                "params": {
                    "name": "fuzz_torture_sql_win10_pageheap_and_z3_helper",
                    "arguments": {
                        "engine": "postgres",
                        "finding_code": "AUD-10",
                        "app_name": "linda-fuzz-torture",
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 125,
                "method": "tools/call",
                "params": {
                    "name": "chaos_resilience_fault_injection_planner",
                    "arguments": {
                        "seed": 20261103,
                        "campaigns": 4,
                        "node_count": 5,
                        "operations": 2048,
                        "fault_rate_permille": 200,
                    },
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 126,
                "method": "tools/call",
                "params": {
                    "name": "chaos_sql_xa_recovery_win10_ttd_helper",
                    "arguments": {
                        "engine": "postgres",
                        "fault_kind": "bit_flip_corruption",
                        "xid": "linda-chaos-xa-01",
                        "app_name": "linda-resilience",
                    },
                },
            },
        ]
        stdin_bytes = b"".join(encode_framed_rpc(r) for r in requests)
        proc = subprocess.run(
            [sys.executable, str(AGENTS_DIR / "mcp/linda_mcp_server.py")],
            input=stdin_bytes,
            capture_output=True,
            check=True,
        )
        responses = decode_framed_stream(proc.stdout)
        self.assertEqual(len(responses), 126)  # notification yields no response
        self.assertEqual(responses[0]["result"]["serverInfo"]["name"], "linda-context-mcp")
        self.assertEqual(len(responses[1]["result"]["tools"]), 136)
        space_subsea = json.loads(responses[116]["result"]["content"][0]["text"])
        self.assertEqual(space_subsea["cdm_conjunction_verdict"], "RedManeuverRequired")
        self.assertEqual(space_subsea["api1130_npw_leak_offset_m"], 20000)
        self.assertEqual(space_subsea["nace_sp0169_cathodic_verdict"], "ProtectedCathodicWindow")
        logistics_pml = json.loads(responses[117]["result"]["content"][0]["text"])
        self.assertEqual(logistics_pml["win10_ioctl_serial_set_queue_size_hex"], "0x001B0008")
        self.assertIn("--target promela", logistics_pml["promela_sdk_command"])
        sec_scale = json.loads(responses[118]["result"]["content"][0]["text"])
        self.assertEqual(sec_scale["edge_waf_verdict"], "Blocked:RFC9112_HTTP_SMUGGLING")
        self.assertEqual(sec_scale["owasp_defense_score_bps"], 10000)
        sec_cbmc = json.loads(responses[119]["result"]["content"][0]["text"])
        self.assertEqual(sec_cbmc["win10_so_conditional_accept_hex"], "0x00003002")
        self.assertIn("--target cbmc", sec_cbmc["cbmc_sdk_command"])
        bft_sb = json.loads(responses[120]["result"]["content"][0]["text"])
        self.assertEqual(bft_sb["quorum_threshold_2f_plus_1"], 5)
        self.assertEqual(bft_sb["seccomp_syscall_verdict"], "KillProcess")
        bft_tamarin = json.loads(responses[121]["result"]["content"][0]["text"])
        self.assertEqual(bft_tamarin["win10_restricted_token_flags_hex"], "0x00000007")
        self.assertIn("--target tamarin", bft_tamarin["tamarin_sdk_command"])
        fuzz_plan = json.loads(responses[122]["result"]["content"][0]["text"])
        self.assertEqual(fuzz_plan["expected_divergences"], 0)
        self.assertEqual(fuzz_plan["extended_redteam_vectors"], 18)
        fuzz_z3 = json.loads(responses[123]["result"]["content"][0]["text"])
        self.assertEqual(fuzz_z3["win10_flg_heap_page_allocs_hex"], "0x02000000")
        self.assertIn("--target z3", fuzz_z3["z3_sdk_command"])
        chaos_plan = json.loads(responses[124]["result"]["content"][0]["text"])
        self.assertEqual(chaos_plan["write_quorum"], 3)
        self.assertTrue(chaos_plan["quorum_intersection"])
        self.assertEqual(chaos_plan["expected_safety_violations"], 0)
        self.assertEqual(chaos_plan["expected_converged_replicas"], 5)
        chaos_xa = json.loads(responses[125]["result"]["content"][0]["text"])
        self.assertEqual(chaos_xa["win10_ttd_debugger"], "windbgx.exe -tt -accepteula -o")
        self.assertEqual(chaos_xa["xa_inflight_recovery_sql"], "COMMIT PREPARED 'linda-chaos-xa-01';")
        self.assertIn("--target nusmv", chaos_xa["nusmv_sdk_command"])

        oracle_info = json.loads(responses[2]["result"]["content"][0]["text"])
        self.assertEqual(oracle_info["ping"], "SELECT 1 FROM DUAL")
        self.assertEqual(oracle_info["dbeaver_driver"], "oracle_thin")

        pool_entities = json.loads(responses[3]["result"]["content"][0]["text"])
        self.assertGreaterEqual(len(pool_entities), 1)

        manual_text = responses[4]["result"]["contents"][0]["text"]
        self.assertIn("Clean Architecture", manual_text)

        prompt_msg = responses[5]["result"]["messages"][0]["content"]["text"]
        self.assertIn("Invoice", prompt_msg)

        mig_preview = json.loads(responses[6]["result"]["content"][0]["text"])
        self.assertEqual(mig_preview["table"], "linda_audit_events")

        ff_sim = json.loads(responses[7]["result"]["content"][0]["text"])
        self.assertEqual(ff_sim["rollout_bps"], 2500)
        self.assertEqual(len(ff_sim["decisions"]), 4)

        ws_slo = json.loads(responses[16]["result"]["content"][0]["text"])
        self.assertEqual(ws_slo["sec_websocket_accept"], "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")
        self.assertEqual(ws_slo["alert_state"], "WARNING_SLOW_BURN")

        temporal_info = json.loads(responses[17]["result"]["content"][0]["text"])
        self.assertIn("WHERE [deleted_at_millis] IS NULL", temporal_info["active_unique_index_ddl"])
        self.assertIn("loadtest", temporal_info["loadtest_command"])

        totp_info = json.loads(responses[18]["result"]["content"][0]["text"])
        self.assertEqual(totp_info["totp_code"], "94287082")
        self.assertIn("ProtectedData", totp_info["windows10_dpapi_protect_ps1"])

        abac_k8s = json.loads(responses[19]["result"]["content"][0]["text"])
        self.assertEqual(abac_k8s["recursive_cte_keyword"], "WITH")
        self.assertIn("generate k8s", abac_k8s["k8s_command"])

        pkce_info = json.loads(responses[20]["result"]["content"][0]["text"])
        self.assertEqual(
            pkce_info["code_challenge"],
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM",
        )
        self.assertIn("CredWriteW", pkce_info["windows10_credman_pinvoke"])

        quota_obs = json.loads(responses[21]["result"]["content"][0]["text"])
        self.assertIn("tenant-quotas", quota_obs["quotas_migration_command"])
        self.assertIn("generate observability", quota_obs["observability_command"])

        gdpr_json = json.loads(responses[22]["result"]["content"][0]["text"])
        self.assertIn("#>>'{preferences,currency}'", gdpr_json["json_scalar_extract_sql"])
        self.assertIn("logman.exe", gdpr_json["windows10_etw_logman"])

        sig_sbom = json.loads(responses[23]["result"]["content"][0]["text"])
        self.assertEqual(
            sig_sbom["content_digest_rfc9530"],
            "sha-256=:uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=:",
        )
        self.assertIn("generate sbom", sig_sbom["sbom_command"])

        ce_mtls = json.loads(responses[24]["result"]["content"][0]["text"])
        self.assertEqual(ce_mtls["cloudevent_structured"]["specversion"], "1.0")
        self.assertIn("spiffe://prod.linda.internal", ce_mtls["spiffe_uri_example"])

        geo_winget = json.loads(responses[25]["result"]["content"][0]["text"])
        self.assertGreater(geo_winget["haversine_distance_meters"], 61000)
        self.assertIn("generate winget", geo_winget["winget_command"])

        ledger_vec = json.loads(responses[26]["result"]["content"][0]["text"])
        self.assertEqual(ledger_vec["vector_column_ddl"], "VECTOR(1536, FLOAT32) NOT NULL")
        self.assertIn("financial-ledger", ledger_vec["ledger_migration_command"])

        scim_gql = json.loads(responses[27]["result"]["content"][0]["text"])
        self.assertEqual(
            scim_gql["scim_user_resource"]["schemas"],
            ["urn:ietf:params:scim:schemas:core:2.0:User"],
        )
        self.assertIn("generate graphql", scim_gql["graphql_command"])

        wa_cdc = json.loads(responses[28]["result"]["content"][0]["text"])
        self.assertIn("CURRENT_SCN", wa_cdc["cdc_current_position_sql"])
        self.assertIn("webauthn-passkeys", wa_cdc["passkeys_migration_command"])

        jp_async = json.loads(responses[29]["result"]["content"][0]["text"])
        self.assertEqual(jp_async["content_type"], "application/json-patch+json")
        self.assertIn("generate asyncapi", jp_async["asyncapi_command"])

        shard_hlc = json.loads(responses[30]["result"]["content"][0]["text"])
        self.assertTrue(0 <= shard_hlc["jump_consistent_bucket"] < 16)
        self.assertIn("PARTITION BY HASH", shard_hlc["declarative_partition_clause"])

        adapt_tf = json.loads(responses[31]["result"]["content"][0]["text"])
        self.assertIn("generate terraform", adapt_tf["terraform_command"])
        self.assertIn("dynamicport tcp", adapt_tf["windows10_tcp_ephemeral_command"])

        prob_crdt = json.loads(responses[32]["result"]["content"][0]["text"])
        self.assertGreater(prob_crdt["optimal_bloom_bits"], 900000)
        self.assertIn("idempotence", prob_crdt["semilattice_laws"])

        ts_helm = json.loads(responses[33]["result"]["content"][0]["text"])
        self.assertIn("USING BRIN", ts_helm["timeseries_index_strategy"])
        self.assertIn("generate helm", ts_helm["helm_command"])
        self.assertIn("ProcessorAffinity", ts_helm["windows10_numa_affinity_ps1"])

        swim_wtiny = json.loads(responses[34]["result"]["content"][0]["text"])
        self.assertEqual(swim_wtiny["peer_verdict"], "CONFIRM_DEAD")
        self.assertEqual(swim_wtiny["wtinylfu_segments"]["total_capacity"], 2048)
        self.assertIn("MemoryMappedFile", swim_wtiny["windows10_mmf_ipc_ps1"])

        offsets_keda = json.loads(responses[35]["result"]["content"][0]["text"])
        self.assertIn("leader_epoch", offsets_keda["fenced_cas_advance_sql"])
        self.assertIn("generate keda", offsets_keda["keda_command"])
        self.assertIn("--target ruby", offsets_keda["ruby_sdk_command"])

        raft_hedge = json.loads(responses[36]["result"]["content"][0]["text"])
        self.assertEqual(raft_hedge["raft_quorum_majority"], 3)
        self.assertEqual(raft_hedge["max_faulty_nodes_tolerated"], 2)
        self.assertIn("netsh http add urlacl", raft_hedge["windows10_httpsys_urlacl_cmd"])

        xa_rollout = json.loads(responses[37]["result"]["content"][0]["text"])
        self.assertEqual(xa_rollout["native_prepare_sql"], "PREPARE TRANSACTION 'tx_9001'")
        self.assertIn("generate rollout", xa_rollout["canary_rollout_command"])
        self.assertIn("--target elixir", xa_rollout["elixir_sdk_command"])

        wfq_geo = json.loads(responses[38]["result"]["content"][0]["text"])
        self.assertEqual(wfq_geo["residency_zone"], "EU")
        self.assertIn("New-NetQosPolicy", wfq_geo["windows10_qos_dscp_ps1"])

        backfill_mesh = json.loads(responses[39]["result"]["content"][0]["text"])
        self.assertEqual(backfill_mesh["session_lock_timeout_sql"], "SET LOCAL lock_timeout = '2000ms'")
        self.assertIn("generate mesh", backfill_mesh["service_mesh_command"])
        self.assertIn("--target scala", backfill_mesh["scala3_sdk_command"])

        wal_p2c = json.loads(responses[40]["result"]["content"][0]["text"])
        self.assertEqual(wal_p2c["crc32c_test_vector_hex"], "0xE3069283")
        self.assertIn("fsutil sparse setflag", wal_p2c["windows10_ntfs_wal_ps1"])

        mv_cilium = json.loads(responses[41]["result"]["content"][0]["text"])
        self.assertEqual(
            mv_cilium["concurrent_refresh_sql"],
            'REFRESH MATERIALIZED VIEW CONCURRENTLY "mv_tenant_daily_revenue"',
        )
        self.assertIn("generate cilium", mv_cilium["cilium_command"])
        self.assertIn("--target lua", mv_cilium["lua_sdk_command"])

        lsm_merkle = json.loads(responses[42]["result"]["content"][0]["text"])
        self.assertIn("memtable_flush_threshold_bytes = 16777216", lsm_merkle["toml_snippet"])
        self.assertIn("SIO_LOOPBACK_FAST_PATH", lsm_merkle["windows10_loopback_fast_path_ps1"])
        self.assertEqual(lsm_merkle["deadline_header"], "x-linda-deadline-ms")

        part_pitr = json.loads(responses[43]["result"]["content"][0]["text"])
        self.assertIn("DETACH PARTITION", part_pitr["detach_partition_sql"])
        self.assertIn("generate backup", part_pitr["pitr_backup_command"])
        self.assertIn("--target r", part_pitr["r_sdk_command"])

        col_dpop = json.loads(responses[44]["result"]["content"][0]["text"])
        self.assertIn("ddsketch-alpha-bps = 100", col_dpop["toml_snippet"])
        self.assertEqual(col_dpop["dpop_header"], "dpop")
        self.assertIn("FILE_FLAG_NO_BUFFERING", col_dpop["windows10_unbuffered_nvme_ps1"])

        cci_chaos = json.loads(responses[45]["result"]["content"][0]["text"])
        self.assertIn("CLUSTERED COLUMNSTORE INDEX", cci_chaos["columnar_compression_sql"])
        self.assertIn("generate chaos", cci_chaos["chaos_gameday_command"])
        self.assertIn("--target julia", cci_chaos["julia_sdk_command"])

        hnsw_bbr = json.loads(responses[46]["result"]["content"][0]["text"])
        self.assertIn("hnsw-dimensions = 384", hnsw_bbr["toml_snippet"])
        self.assertEqual(hnsw_bbr["sq8_compression_ratio"], 4.0)
        self.assertIn("MEM_LARGE_PAGES", hnsw_bbr["windows10_large_pages_ps1"])

        rebac_wasm = json.loads(responses[47]["result"]["content"][0]["text"])
        self.assertIn("WITH RECURSIVE", rebac_wasm["transitive_rebac_cte_sql"])
        self.assertIn("generate wasm-plugin", rebac_wasm["wasm_plugin_command"])
        self.assertIn("--target ocaml", rebac_wasm["ocaml_sdk_command"])

        bm25_ssi = json.loads(responses[48]["result"]["content"][0]["text"])
        self.assertIn("rrf-smoothing-k = 60", bm25_ssi["toml_snippet"])
        self.assertEqual(bm25_ssi["ssi_header"], "x-linda-ssi-snapshot")
        self.assertIn("SIO_GET_MULTIPLE_EXTENSION_FUNCTION_POINTER", bm25_ssi["windows10_rio_ps1"])

        ec_otel = json.loads(responses[49]["result"]["content"][0]["text"])
        self.assertAlmostEqual(ec_otel["storage_overhead_ratio"], 1.5)
        self.assertIn("HAVING COUNT(*) <", ec_otel["degraded_stripe_sweep_sql"])
        self.assertIn("generate otel-collector", ec_otel["otel_collector_command"])
        self.assertIn("--target fsharp", ec_otel["fsharp_sdk_command"])

        cdc_calvin = json.loads(responses[50]["result"]["content"][0]["text"])
        self.assertIn("cdc-avg-bytes = 8192", cdc_calvin["toml_snippet"])
        self.assertEqual(cdc_calvin["calvin_epoch_header"], "x-linda-calvin-epoch")
        self.assertIn("SetFileCompletionNotificationModes", cdc_calvin["windows10_tp_io_ps1"])

        dp_gw = json.loads(responses[51]["result"]["content"][0]["text"])
        self.assertAlmostEqual(dp_gw["laplace_scale_b"], 2.0)
        self.assertIn("ref_count", dp_gw["orphan_chunk_gc_sql"])
        self.assertIn("generate gateway", dp_gw["gateway_command"])
        self.assertIn("--target clojure", dp_gw["clojure_sdk_command"])

        xor_tapir = json.loads(responses[52]["result"]["content"][0]["text"])
        self.assertEqual(xor_tapir["fast_superquorum_size"], 4)
        self.assertEqual(xor_tapir["tapir_quorum_header"], "x-linda-tapir-quorum")
        self.assertIn("WaitOnAddress", xor_tapir["windows10_futex_ps1"])

        mab_gitops = json.loads(responses[53]["result"]["content"][0]["text"])
        self.assertIn("linda_bandit_arms", mab_gitops["active_arms_sql"])
        self.assertIn("generate gitops", mab_gitops["gitops_command"])
        self.assertIn("--target haskell", mab_gitops["haskell_sdk_command"])

        iblt_pid = json.loads(responses[54]["result"]["content"][0]["text"])
        self.assertGreaterEqual(iblt_pid["iblt_cells_recommended"], 96)
        self.assertEqual(iblt_pid["target_replicas_header"], "x-linda-target-replicas")
        self.assertIn("Get-SmbClientNetworkInterface", iblt_pid["windows10_smb_rdma_ps1"])

        kms_falco = json.loads(responses[55]["result"]["content"][0]["text"])
        self.assertIn("linda_kms_envelopes", kms_falco["stale_kek_rewrap_sql"])
        self.assertIn("generate runtime-sec", kms_falco["runtime_sec_command"])
        self.assertIn("--target perl", kms_falco["perl_sdk_command"])

        art_cuckoo = json.loads(responses[56]["result"]["content"][0]["text"])
        self.assertEqual(art_cuckoo["cuckoo_buckets_4way"], 2048)
        self.assertEqual(art_cuckoo["processor_groups_win10"], 3)
        self.assertEqual(art_cuckoo["revocation_jti_header"], "x-linda-revocation-jti")
        self.assertIn("SetThreadGroupAffinity", art_cuckoo["windows10_proc_groups_ps1"])

        shamir_kyv = json.loads(responses[57]["result"]["content"][0]["text"])
        self.assertIn("linda_threshold_shares", shamir_kyv["ceremony_quorum_sql"])
        self.assertIn("generate policy-as-code", shamir_kyv["policy_as_code_command"])
        self.assertIn("--target erlang", shamir_kyv["erlang_sdk_command"])

        epaxos_ring = json.loads(responses[58]["result"]["content"][0]["text"])
        self.assertEqual(epaxos_ring["fast_quorum_size"], 4)
        self.assertEqual(epaxos_ring["slow_quorum_size"], 3)
        self.assertEqual(epaxos_ring["epaxos_instance_header"], "x-linda-epaxos-slot")
        self.assertIn("VirtualAlloc2", epaxos_ring["windows10_mirrored_ring_ps1"])

        spire_rkt = json.loads(responses[59]["result"]["content"][0]["text"])
        self.assertIn("linda_epaxos_instances", spire_rkt["tarjan_scc_replay_sql"])
        self.assertIn("generate zero-trust-id", spire_rkt["spiffe_spire_command"])
        self.assertIn("--target racket", spire_rkt["racket_sdk_command"])

        maglev_uso = json.loads(responses[60]["result"]["content"][0]["text"])
        self.assertEqual(maglev_uso["maglev_table_size_prime"], 65537)
        self.assertEqual(maglev_uso["max_segments_per_super_datagram"], 54)
        self.assertEqual(maglev_uso["maglev_backend_header"], "x-linda-maglev-backend")
        self.assertIn("UDP Checksum Offload", maglev_uso["windows10_udp_uso_uro_ps1"])

        snap_nim = json.loads(responses[61]["result"]["content"][0]["text"])
        self.assertIn("linda_distributed_snapshots", snap_nim["latest_completed_cuts_sql"])
        self.assertIn("generate dataplane", snap_nim["dataplane_command"])
        self.assertIn("--target nim", snap_nim["nim_sdk_command"])

        craq_alpc = json.loads(responses[62]["result"]["content"][0]["text"])
        self.assertEqual(craq_alpc["craq_chain_len"], 5)
        self.assertEqual(craq_alpc["s3fifo_small_queue_capacity"], 102)
        self.assertEqual(craq_alpc["craq_role_header"], "x-linda-craq-role")
        self.assertIn("\\RPC Control\\linda-alpc-bus", craq_alpc["windows10_alpc_nt_path"])

        karpenter_cr = json.loads(responses[63]["result"]["content"][0]["text"])
        self.assertIn("linda_craq_versions", karpenter_cr["clean_craq_versions_sql"])
        self.assertIn("generate node-autoscaler", karpenter_cr["node_autoscaler_command"])
        self.assertIn("--target crystal", karpenter_cr["crystal_sdk_command"])

        corfu_tf = json.loads(responses[64]["result"]["content"][0]["text"])
        self.assertEqual(corfu_tf["corfu_min_flash_units"], 12)
        self.assertEqual(corfu_tf["masstree_u64_layers"], 5)
        self.assertEqual(corfu_tf["cuckoo_total_slots"], 4096)
        self.assertEqual(corfu_tf["corfu_offset_header"], "x-linda-corfu-log-offset")
        self.assertIn("TF_USE_KERNEL_APC", corfu_tf["windows10_transmitfile_ps1"])

        dragonfly_d = json.loads(responses[65]["result"]["content"][0]["text"])
        self.assertIn("linda_corfu_shared_log", dragonfly_d["corfu_stream_tail_sql"])
        self.assertIn("generate oci-distribution", dragonfly_d["oci_distribution_command"])
        self.assertIn("--target dlang", dragonfly_d["dlang_sdk_command"])

        faster_fibers = json.loads(responses[66]["result"]["content"][0]["text"])
        self.assertEqual(faster_fibers["faster_total_ram_window_bytes"], 50331648)
        self.assertEqual(faster_fibers["faster_epoch_header"], "x-linda-faster-epoch")
        self.assertEqual(faster_fibers["bwtree_consolidations_header"], "x-linda-bwtree-consolidations")
        self.assertIn("FIBER_FLAG_FLOAT_SWITCH", faster_fibers["windows10_createfiberex_ps1"])

        cell_vlang = json.loads(responses[67]["result"]["content"][0]["text"])
        self.assertEqual(cell_vlang["virtual_cohorts"], 28)
        self.assertIn("linda_faster_checkpoints", cell_vlang["faster_cpr_recovery_sql"])
        self.assertIn("generate cell-architecture", cell_vlang["cell_architecture_command"])
        self.assertIn("--target vlang", cell_vlang["vlang_sdk_command"])

        aop_batch = json.loads(responses[68]["result"]["content"][0]["text"])
        self.assertEqual(aop_batch["total_prefetched_bytes"], 1048576)
        self.assertEqual(aop_batch["aop_advice_hops_header"], "x-linda-aop-advice-hops")
        self.assertEqual(aop_batch["predicate_guard_header"], "x-linda-predicate-guard")
        self.assertIn("PrefetchVirtualMemory", aop_batch["windows10_prefetch_ps1"])

        spring_groovy = json.loads(responses[69]["result"]["content"][0]["text"])
        self.assertIn("linda_batch_step_executions", spring_groovy["batch_resumable_steps_sql"])
        self.assertIn("generate spring-migrator", spring_groovy["spring_migrator_command"])
        self.assertIn("--target groovy", spring_groovy["groovy_sdk_command"])

        fsm_eip = json.loads(responses[70]["result"]["content"][0]["text"])
        self.assertEqual(fsm_eip["relative_due_time_100ns"], -5000)
        self.assertEqual(fsm_eip["backpressure_credits_header"], "x-linda-backpressure-credits")
        self.assertEqual(fsm_eip["fsm_state_version_header"], "x-linda-fsm-state-version")
        self.assertIn("CREATE_WAITABLE_TIMER_HIGH_RESOLUTION", fsm_eip["windows10_hires_timer_ps1"])

        fsm_cdc_ada = json.loads(responses[71]["result"]["content"][0]["text"])
        self.assertIn("linda_state_machine_instances", fsm_cdc_ada["fsm_stalled_sweep_sql"])
        self.assertIn("generate contract-tests", fsm_cdc_ada["contract_tests_command"])
        self.assertIn("--target ada", fsm_cdc_ada["ada_sdk_command"])

        ai_cfg_sess = json.loads(responses[72]["result"]["content"][0]["text"])
        self.assertEqual(ai_cfg_sess["ai_tokens_remaining_header"], "x-linda-ai-tokens-remaining")
        self.assertEqual(ai_cfg_sess["config_epoch_header"], "x-linda-config-epoch")
        self.assertEqual(ai_cfg_sess["session_rotated_header"], "x-linda-session-rotated")
        self.assertIn("THREAD_POWER_THROTTLING_EXECUTION_SPEED", ai_cfg_sess["windows10_ecoqos_ps1"])

        sess_ai_f90 = json.loads(responses[73]["result"]["content"][0]["text"])
        self.assertIn("linda_distributed_sessions", sess_ai_f90["active_sessions_sql"])
        self.assertIn("generate ai-gateway", sess_ai_f90["ai_gateway_command"])
        self.assertIn("--target fortran", sess_ai_f90["fortran_sdk_command"])

        stream_acl_sddl = json.loads(responses[74]["result"]["content"][0]["text"])
        self.assertEqual(stream_acl_sddl["pipe_mode_flag"], "0x00000008")
        self.assertEqual(stream_acl_sddl["pipe_mode_symbol"], "PIPE_REJECT_REMOTE_CLIENTS")
        self.assertIn("S:(ML;;NW;;;HI)", stream_acl_sddl["sddl"])

        dur_matlab = json.loads(responses[75]["result"]["content"][0]["text"])
        self.assertIn("linda_durable_journal", dur_matlab["replay_journal_sql"])
        self.assertIn("generate durable-workflow", dur_matlab["durable_workflow_command"])
        self.assertIn("--target matlab", dur_matlab["matlab_sdk_command"])

        shed_wfp = json.loads(responses[76]["result"]["content"][0]["text"])
        self.assertEqual(shed_wfp["wfp_layer"], "FWPM_LAYER_ALE_AUTH_CONNECT_V4")
        self.assertEqual(shed_wfp["wfp_permit_hex"], "0x00001002")
        self.assertTrue(shed_wfp["apq_query_hash"].startswith("apq-fnv64-"))

        shed_tcl = json.loads(responses[77]["result"]["content"][0]["text"])
        self.assertIn("linda_shedlock_fenced", shed_tcl["fenced_takeover_sql"])
        self.assertIn("generate shedlock-federation", shed_tcl["shedlock_federation_command"])
        self.assertIn("--target tcl", shed_tcl["tcl_sdk_command"])

        cfg_dmn = json.loads(responses[78]["result"]["content"][0]["text"])
        self.assertEqual(cfg_dmn["cng_provider"], "Microsoft Platform Crypto Provider")
        self.assertEqual(cfg_dmn["dpapi_flags_hex"], "0x00000005")
        self.assertTrue(cfg_dmn["mvcc_zero_torn_reads"])

        cfg_prolog = json.loads(responses[79]["result"]["content"][0]["text"])
        self.assertIn("linda_stomp_ack_journal", cfg_prolog["stomp_overdue_scan_sql"])
        self.assertIn("generate config-rsocket-dmn", cfg_prolog["config_rsocket_dmn_command"])
        self.assertIn("--target prolog", cfg_prolog["prolog_sdk_command"])

        ldap_sspi = json.loads(responses[80]["result"]["content"][0]["text"])
        self.assertIn("\\2a\\29\\28uid=\\2a", ldap_sspi["escaped_ldap_filter"])
        self.assertEqual(ldap_sspi["sspi_asc_flags_hex"], "0x0000000E")
        self.assertEqual(ldap_sspi["secbuffer_channel_bindings"], 14)

        saml_lisp = json.loads(responses[81]["result"]["content"][0]["text"])
        self.assertIn("linda_amqp_publisher_confirms", saml_lisp["amqp_unconfirmed_scan_sql"])
        self.assertIn("generate identity-amqp-hal", saml_lisp["identity_amqp_hal_command"])
        self.assertIn("--target lisp", saml_lisp["lisp_sdk_command"])

        soap_cet = json.loads(responses[82]["result"]["content"][0]["text"])
        self.assertTrue(soap_cet["iban_mod97_valid"])
        self.assertEqual(soap_cet["win10_cet_policy_id"], 15)
        self.assertIn("8=FIXT.1.1|", soap_cet["fix_heartbeat_wire_preview"])

        fix_smalltalk = json.loads(responses[83]["result"]["content"][0]["text"])
        self.assertIn("linda_fix_session_journal", fix_smalltalk["fix_resend_range_sql"])
        self.assertIn("generate soap-fix-discovery", fix_smalltalk["soap_fix_discovery_command"])
        self.assertIn("--target smalltalk", fix_smalltalk["smalltalk_sdk_command"])

        iot_pqc = json.loads(responses[84]["result"]["content"][0]["text"])
        self.assertTrue(iot_pqc["mqtt_is_shared_subscription"])
        self.assertTrue(iot_pqc["pqc_cnsa2_quantum_safe"])
        self.assertEqual(iot_pqc["tls13_named_group_hex"], "0x11EC")

        pqc_apex = json.loads(responses[85]["result"]["content"][0]["text"])
        self.assertIn("linda_pqc_key_inventory", pqc_apex["active_pqc_keys_sql"])
        self.assertIn("generate iot-edi-pqc", pqc_apex["iot_edi_pqc_command"])
        self.assertIn("--target apex", pqc_apex["apex_sdk_command"])

        iso_grid = json.loads(responses[86]["result"]["content"][0]["text"])
        self.assertEqual(iso_grid["pci_dss_masked_pan"], "453201******0366")
        self.assertEqual(iso_grid["dukpt_21bit_counter"], 42)
        self.assertTrue(iso_grid["iec61850_goose_state_change_trip"])

        tee_abap = json.loads(responses[87]["result"]["content"][0]["text"])
        self.assertIn("linda_tee_attestation_ledger", tee_abap["active_tee_attestations_sql"])
        self.assertIn("generate payments-attestation-grid", tee_abap["payments_attestation_grid_command"])
        self.assertIn("--target abap", tee_abap["abap_sdk_command"])

        canfd_rekor = json.loads(responses[88]["result"]["content"][0]["text"])
        self.assertEqual(canfd_rekor["ccsds_crc16_ccitt_hex"], "0x29B1")
        self.assertEqual(canfd_rekor["canfd_max_payload_bytes"], 64)

        oran_sv = json.loads(responses[89]["result"]["content"][0]["text"])
        self.assertEqual(oran_sv["ptp_offset_from_master_ns"], 400)
        self.assertTrue(oran_sv["itu_g8275_phase_locked"])
        self.assertIn("linda_pfcp_oran_sessions", oran_sv["phase_locked_pfcp_sessions_sql"])
        self.assertIn("generate avionics-supplychain-oran", oran_sv["avionics_supplychain_oran_command"])
        self.assertIn("--target systemverilog", oran_sv["systemverilog_sdk_command"])

        dds_sbe = json.loads(responses[90]["result"]["content"][0]["text"])
        self.assertEqual(dds_sbe["rtps_spdp_multicast_udp_port"], 17900)
        self.assertTrue(dds_sbe["ros2_rxo_qos_compatible"])
        self.assertEqual(dds_sbe["lob_spread_ticks"], 5)

        mpc_vhdl = json.loads(responses[91]["result"]["content"][0]["text"])
        self.assertTrue(mpc_vhdl["psi_k_anonymity_satisfied"])
        self.assertIn("linda_sbe_lob_executions", mpc_vhdl["recent_lob_executions_sql"])
        self.assertIn("generate robotics-hft-mpc", mpc_vhdl["robotics_hft_mpc_command"])
        self.assertIn("--target vhdl", mpc_vhdl["vhdl_sdk_command"])

        dicom_matter = json.loads(responses[92]["result"]["content"][0]["text"])
        self.assertTrue(dicom_matter["hipaa_safe_harbor_uid"].startswith("2.25."))
        self.assertEqual(dicom_matter["bacnet_winning_priority"], 1)
        self.assertTrue(dicom_matter["matter_discriminator_valid"])

        cuped_sol = json.loads(responses[93]["result"]["content"][0]["text"])
        self.assertTrue(cuped_sol["srm_healthy"])
        self.assertIn("linda_dicom_pacs_instances", cuped_sol["dicom_instances_sql"])
        self.assertIn("generate dicom-building-experiment", cuped_sol["dicom_building_experiment_command"])
        self.assertIn("--target solidity", cuped_sol["solidity_sdk_command"])

        ecat_oid4vp = json.loads(responses[94]["result"]["content"][0]["text"])
        self.assertEqual(ecat_oid4vp["ethercat_ethertype_hex"], "0x88A4")
        self.assertTrue(ecat_oid4vp["ethercat_wkc_deterministic_ok"])
        self.assertEqual(
            ecat_oid4vp["did_web_https_url"],
            "https://eudi.gob.es/issuers/pid/did.json",
        )

        ais_gleam = json.loads(responses[95]["result"]["content"][0]["text"])
        self.assertTrue(ais_gleam["ais_nmea_sentence"].startswith("!AIVDM"))
        self.assertIn("linda_oid4vp_credential_audits", ais_gleam["oid4vp_audits_sql"])
        self.assertIn(
            "generate industrial-wallet-aviation",
            ais_gleam["industrial_wallet_aviation_command"],
        )
        self.assertIn("--target gleam", ais_gleam["gleam_sdk_command"])

        c2pa_scte = json.loads(responses[96]["result"]["content"][0]["text"])
        self.assertEqual(c2pa_scte["jumbf_superbox_fourcc"], "jumb")
        self.assertTrue(c2pa_scte["eu_ai_act_art50_compliant"])
        self.assertEqual(c2pa_scte["scte35_table_id_hex"], "0xFC")

        jmap_nix = json.loads(responses[97]["result"]["content"][0]["text"])
        self.assertIn("linda_jmap_state_changes", jmap_nix["jmap_changes_sql"])
        self.assertIn("generate media-broadcast-jmap", jmap_nix["media_broadcast_jmap_command"])
        self.assertIn("--target nix", jmap_nix["nix_sdk_command"])

        ngap_spatial = json.loads(responses[98]["result"]["content"][0]["text"])
        self.assertEqual(ngap_spatial["snssai_sst"], 2)
        self.assertEqual(ngap_spatial["wkb_point_little_endian_byte_len"], 21)
        self.assertEqual(ngap_spatial["isobus_pgn"], 61444)

        zk_lean = json.loads(responses[99]["result"]["content"][0]["text"])
        self.assertTrue(zk_lean["homomorphic_balance_verified"])
        self.assertTrue(zk_lean["fatf_ivms101_travel_rule_compliant"])
        self.assertEqual(zk_lean["win10_af_hyperv_socket_family"], 34)
        self.assertIn("linda_zk_confidential_nullifiers", zk_lean["zk_nullifier_lookup_sql"])
        self.assertIn("generate telco-spatial-zk", zk_lean["telco_spatial_zk_command"])
        self.assertIn("--target lean", zk_lean["lean4_sdk_command"])

        lake_reg = json.loads(responses[100]["result"]["content"][0]["text"])
        self.assertEqual(lake_reg["arrow_ipc_magic"], "ARROW1")
        self.assertEqual(lake_reg["iceberg_v2_net_live_rows"], 9965)
        self.assertEqual(lake_reg["saccr_ead_minor"], 420000)
        self.assertTrue(lake_reg["emir_refit_uti_valid"])

        mls_idr = json.loads(responses[101]["result"]["content"][0]["text"])
        self.assertEqual(mls_idr["mls_direct_path_indices"], [5, 3, 7])
        self.assertEqual(mls_idr["win10_stornvme_ioctl_hex"], "0x002DD380")
        self.assertIn("linda_iceberg_v2_snapshots", mls_idr["iceberg_time_travel_sql"])
        self.assertIn("generate lakehouse-regtech-mls", mls_idr["lakehouse_regtech_mls_command"])
        self.assertIn("--target idris", mls_idr["idris2_sdk_command"])

        bgp_cxl = json.loads(responses[102]["result"]["content"][0]["text"])
        self.assertEqual(bgp_cxl["rpki_rov_validity"], "InvalidMaxLength")
        self.assertTrue(bgp_cxl["bgp_drops_route"])
        self.assertEqual(bgp_cxl["rocev2_next_psn_24bit"], 0)
        self.assertEqual(bgp_cxl["cxl3_promoted_page_tier"], "LocalDdr5Tier0")

        dora_agda = json.loads(responses[103]["result"]["content"][0]["text"])
        self.assertTrue(dora_agda["dora_4h_initial_overdue"])
        self.assertEqual(dora_agda["cvss_v40_severity"], "Critical")
        self.assertEqual(dora_agda["win10_ndv2_in_order_dma_hex"], "0x00000001")
        self.assertIn("linda_dora_nis2_oscal_incidents", dora_agda["overdue_dora_incidents_sql"])
        self.assertIn("generate netsec-cxl-dora", dora_agda["netsec_cxl_dora_command"])
        self.assertIn("--target agda", dora_agda["agda_sdk_command"])

        quic_msquic = json.loads(responses[104]["result"]["content"][0]["text"])
        self.assertEqual(quic_msquic["quic_varint_encoded_bytes"], 8)
        self.assertEqual(quic_msquic["webtransport_quarter_stream_id"], 18)
        self.assertEqual(quic_msquic["win10_uso_segment_bytes"], 1500)

        wap_rocq = json.loads(responses[105]["result"]["content"][0]["text"])
        self.assertEqual(wap_rocq["odcs_wap_promotion_state"], "PublishedProduction")
        self.assertEqual(wap_rocq["gnss_raim_integrity_status"], "SingleFaultExcluded")
        self.assertIn("linda_openlineage_wap_contracts", wap_rocq["quarantined_wap_contracts_sql"])
        self.assertIn("generate quic-lineage-gnss", wap_rocq["quic_lineage_gnss_command"])
        self.assertIn("--target rocq", wap_rocq["rocq_sdk_command"])

        webrtc_bmc = json.loads(responses[106]["result"]["content"][0]["text"])
        self.assertEqual(webrtc_bmc["stun_magic_cookie_hex"], "0x2112A442")
        self.assertEqual(webrtc_bmc["srtp_packet_index_48bit"], (3 << 16) | 4096)
        self.assertEqual(webrtc_bmc["cdu_partial_pue_bps"], 10500)

        fab_fstar = json.loads(responses[107]["result"]["content"][0]["text"])
        self.assertEqual(fab_fstar["wafer_spc_verdict"], "InStatisticalControl")
        self.assertEqual(fab_fstar["win10_qwave_dscp_ef"], 46)
        self.assertIn("linda_secs_gem_wafer_spc_lots", fab_fstar["out_of_control_wafer_lots_sql"])
        self.assertIn("generate webrtc-bmc-fab", fab_fstar["webrtc_bmc_fab_command"])
        self.assertIn("--target fstar", fab_fstar["fstar_sdk_command"])

        scada_gen = json.loads(responses[108]["result"]["content"][0]["text"])
        self.assertEqual(scada_gen["dnp3_start_bytes_hex"], "0x0564")
        self.assertEqual(scada_gen["pmu_protection_verdict"], "RocofAntiIslandingTrip")
        self.assertEqual(scada_gen["hwe_milli_chi2"], 0)
        self.assertTrue(scada_gen["crispr_safe_for_clinical"])

        dnssec_dafny = json.loads(responses[109]["result"]["content"][0]["text"])
        self.assertEqual(dnssec_dafny["ct_diversity_verdict"], "QuorumSatisfied")
        self.assertEqual(dnssec_dafny["win10_directml_feature_level_hex"], "0x00005000")
        self.assertIn("linda_scada_dnp3_pmu_events", dnssec_dafny["rocof_islanding_trips_sql"])
        self.assertIn("generate scada-genomics-dnssec", dnssec_dafny["scada_genomics_dnssec_command"])
        self.assertIn("--target dafny", dnssec_dafny["dafny_sdk_command"])

        rail_qkd = json.loads(responses[110]["result"]["content"][0]["text"])
        self.assertEqual(rail_qkd["eurobalise_magic_hex"], "0xB036")
        self.assertEqual(rail_qkd["cbtc_atp_verdict"], "EmergencyBrakeIntervention")
        self.assertEqual(rail_qkd["surface_code_correctable_weight_t"], 4)
        self.assertTrue(rail_qkd["qkd_eavesdropper_free"])

        otn_tla = json.loads(responses[111]["result"]["content"][0]["text"])
        self.assertEqual(otn_tla["itu_g709_fas_hex"], "0xF6F6F6282828")
        self.assertEqual(otn_tla["dwdm_central_freq_mhz"], 193050000)
        self.assertEqual(otn_tla["win10_flt_port_all_access_hex"], "0x001F0001")
        self.assertIn("linda_rail_etcs_cbtc_ma_events", otn_tla["cbtc_eb_interventions_sql"])
        self.assertIn("generate rail-quantum-otn", otn_tla["rail_quantum_otn_command"])
        self.assertIn("--target tlaplus", otn_tla["tlaplus_sdk_command"])

        nuc_seis = json.loads(responses[112]["result"]["content"][0]["text"])
        self.assertEqual(nuc_seis["iec61513_rps_verdict"], "ReactorScramTrip")
        self.assertEqual(nuc_seis["eurocode8_seismic_action"], "SafeShutdownEarthquakeScram")
        self.assertTrue(nuc_seis["noaa_dart_tsunami_confirmed"])

        uwb_isa = json.loads(responses[113]["result"]["content"][0]["text"])
        self.assertEqual(uwb_isa["uwb_ranging_verdict"], "SecureProximityVerified")
        self.assertEqual(uwb_isa["win10_scard_protocol_t1_hex"], "0x00000002")
        self.assertIn("linda_nuclear_rps_epics_dosimetry", uwb_isa["nuclear_rps_scram_sql"])
        self.assertIn("generate nuclear-seismic-uwb", uwb_isa["nuclear_seismic_uwb_command"])
        self.assertIn("--target isabelle", uwb_isa["isabelle_sdk_command"])

        av_med = json.loads(responses[114]["result"]["content"][0]["text"])
        self.assertEqual(av_med["tcas_ii_v71_advisory"], "ResolutionAdvisoryClimb1500Fpm")
        self.assertTrue(av_med["rvsm_semicircular_compliant"])
        self.assertEqual(av_med["aid_plgs_verdict"], "PredictiveLowGlucoseSuspendZeroBasal")

        uds_alloy = json.loads(responses[115]["result"]["content"][0]["text"])
        self.assertEqual(uds_alloy["xcp_calibration_verdict"], "CalRamSegmentWritePermitted")
        self.assertEqual(uds_alloy["win10_winusb_raw_io_policy_hex"], "0x07")
        self.assertIn("linda_adsb_tcas_rvsm_surveillance", uds_alloy["tcas_ra_encounters_sql"])
        self.assertIn("generate aviation-medical-uds", uds_alloy["aviation_medical_uds_command"])
        self.assertIn("--target alloy", uds_alloy["alloy_sdk_command"])

    def test_plugins_and_dbeaver_addon(self) -> None:
        petclinic_audit = audit_directory(REPO_ROOT / "examples/petclinic-rust")
        self.assertTrue(petclinic_audit["compliant"])

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = pathlib.Path(tmp)
            bad_domain = tmp_path / "src/domain"
            bad_domain.mkdir(parents=True)
            (bad_domain / "mod.rs").write_text("use sqlx::SqlitePool;\n", encoding="utf-8")
            bad_report = audit_directory(tmp_path)
            self.assertFalse(bad_report["compliant"])
            self.assertEqual(len(bad_report["violations"]), 1)

            mig_dir = tmp_path / "migrations"
            mig_dir.mkdir()
            (mig_dir / "1_init.sql").write_text("CREATE TABLE t (id INT);\r\n", encoding="utf-8")
            mig_report = audit_migrations(mig_dir)
            self.assertTrue(mig_report["valid"])
            self.assertEqual(mig_report["count"], 1)

            subprocess.run(
                [
                    sys.executable,
                    str(AGENTS_DIR / "addons/dbeaver-workspace-sync.py"),
                    "--output-root",
                    str(tmp_path),
                ],
                check=True,
                capture_output=True,
            )
            ds = json.loads((tmp_path / ".dbeaver/data-sources.json").read_text(encoding="utf-8"))
            self.assertEqual(len(ds["connections"]), 7)
            for conn_cfg in ds["connections"].values():
                self.assertFalse(conn_cfg["save-password"])

    def test_mcp_sdk_migration_catalog_parity_and_sql_escaping(self) -> None:
        from linda_mcp_server import LindaMcpServer

        srv = LindaMcpServer()
        handle_request = srv.handle_rpc

        # 1. All 56 SDK files must appear in polyglot_sdk_preview and all 56+all in enum
        tools_resp = handle_request({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
        tools_by_name = {t["name"]: t for t in tools_resp["result"]["tools"]}
        sdk_enum = tools_by_name["polyglot_sdk_preview"]["inputSchema"]["properties"]["target"]["enum"]
        self.assertEqual(len(sdk_enum), 58)  # 57 languages + "all"
        for lang in ("isabelle", "tlaplus", "dafny", "fstar", "rocq", "agda", "idris", "lean", "nix", "gleam", "solidity", "vhdl", "systemverilog", "abap", "apex", "smalltalk", "lisp", "prolog", "tcl", "matlab", "cobol", "fortran", "ada", "groovy", "vlang", "dlang", "crystal", "nim", "racket", "erlang"):
            self.assertIn(lang, sdk_enum)

        sdk_prev = json.loads(
            handle_request(
                {
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": {"name": "polyglot_sdk_preview", "arguments": {"target": "isabelle", "engine": "postgres"}},
                }
            )["result"]["content"][0]["text"]
        )
        sdk_files = [p for p in sdk_prev["generated_artifacts"] if p.startswith("sdk/")]
        self.assertEqual(len(sdk_files), 57)
        self.assertIn("sdk/LindaApiClient.thy", sdk_files)
        self.assertIn("sdk/LindaApiClient.tla", sdk_files)
        self.assertIn("sdk/LindaApiClient.dfy", sdk_files)
        self.assertIn("sdk/LindaApiClient.fst", sdk_files)
        self.assertIn("sdk/LindaApiRocqClient.v", sdk_files)
        self.assertIn("sdk/LindaApiClient.agda", sdk_files)
        self.assertIn("sdk/LindaApiClient.idr", sdk_files)
        self.assertIn("sdk/LindaApiClient.lean", sdk_files)
        self.assertIn("sdk/linda-api-client.nix", sdk_files)
        self.assertIn("sdk/linda_api_client.gleam", sdk_files)
        self.assertIn("sdk/LindaApiOracleBridge.sol", sdk_files)
        self.assertIn("sdk/linda_api_client_pkg.vhd", sdk_files)
        self.assertIn("sdk/linda_api_client_pkg.sv", sdk_files)
        self.assertIn("sdk/zcl_linda_api_client.clas.abap", sdk_files)
        self.assertIn("sdk/LindaApiClient.cls", sdk_files)
        self.assertIn("sdk/LindaApiClient.st", sdk_files)
        self.assertIn("sdk/linda-api-client.lisp", sdk_files)
        self.assertIn("sdk/linda_api_client.pro", sdk_files)
        self.assertIn("sdk/linda_api_client.tcl", sdk_files)
        self.assertIn("sdk/LindaApiClient.m", sdk_files)
        self.assertIn("sdk/LINDA-API-CLIENT.cbl", sdk_files)
        self.assertIn("sdk/linda_api_client.f90", sdk_files)
        self.assertIn("sdk/linda_api_client.ads", sdk_files)

        # 2. All 57 migration templates must be mapped accurately in migration_ddl_preview
        mig_enum = tools_by_name["migration_ddl_preview"]["inputSchema"]["properties"]["template"]["enum"]
        self.assertEqual(len(mig_enum), 58)
        for tmpl, expected_table in [
            ("nuclear-seismic-uwb", "linda_nuclear_rps_epics_dosimetry"),
            ("rail-quantum-otn", "linda_rail_etcs_cbtc_ma_events"),
            ("scada-genomics-dnssec", "linda_scada_dnp3_pmu_events"),
            ("webrtc-bmc-fab", "linda_webrtc_ice_turn_sessions"),
            ("quic-lineage-gnss", "linda_quic_webtransport_sessions"),
            ("netsec-cxl-dora", "linda_rpki_rov_vrp_entries"),
            ("lakehouse-regtech-mls", "linda_iceberg_v2_snapshots"),
            ("telco-spatial-zk", "linda_5g_snssai_slice_sessions"),
            ("media-broadcast-jmap", "linda_c2pa_manifest_ledgers"),
            ("industrial-wallet-aviation", "linda_ethercat_tsn_cycles"),
            ("dicom-building-experiment", "linda_dicom_pacs_instances"),
            ("robotics-hft-mpc", "linda_dds_rtps_qos_events"),
            ("avionics-supplychain-oran", "linda_canfd_ccsds_telemetry"),
            ("payments-attestation-grid", "linda_iso8583_stan_ledger"),
            ("iot-edi-pqc-keys", "linda_pqc_key_inventory"),
            ("wsse-fix-discovery", "linda_wsse_nonce_replay"),
            ("saml-amqp-directory", "linda_saml_assertion_replay"),
            ("config-epochs-dmn", "linda_config_epoch_revisions"),
            ("scheduler-locks-jwk", "linda_shedlock_fenced"),
            ("durable-inbox-acl", "linda_durable_journal"),
            ("event-publications", "linda_event_publications"),
            ("distributed-sessions", "linda_distributed_sessions"),
            ("state-machine", "linda_state_machine_instances"),
            ("batch-checkpoints", "linda_batch_step_executions"),
            ("epaxos-instances", "linda_epaxos_instances"),
            ("financial-ledger", "linda_ledger_postings"),
        ]:
            mig_prev = json.loads(
                handle_request(
                    {
                        "jsonrpc": "2.0",
                        "id": 3,
                        "method": "tools/call",
                        "params": {"name": "migration_ddl_preview", "arguments": {"template": tmpl, "engine": "postgres"}},
                    }
                )["result"]["content"][0]["text"]
            )
            self.assertEqual(mig_prev["table"], expected_table)

        # 3. Single quotes in caller strings must be SQL-escaped (' -> '') to prevent broken/injectable SQL
        sess_inj = json.loads(
            handle_request(
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "tools/call",
                    "params": {
                        "name": "session_sql_ai_gateway_and_fortran_helper",
                        "arguments": {"principal_id": "O'Reilly'; DROP TABLE users;--", "engine": "postgres"},
                    },
                }
            )["result"]["content"][0]["text"]
        )
        self.assertIn("O''Reilly''; DROP TABLE users;--", sess_inj["active_sessions_sql"])

    def test_zero_panic_workspace_production_code_guard(self) -> None:
        """AUD-07: Enforce 0 non-test .unwrap(), .expect(), or panic!() across all 12 crates."""
        import tree_sitter_rust as tsrust
        from tree_sitter import Language, Parser

        parser = Parser(Language(tsrust.language()))

        def is_cfg_test(node) -> bool:
            prev = node.prev_sibling
            while prev is not None and prev.type in ("attribute_item", "line_comment", "block_comment"):
                if prev.type == "attribute_item":
                    txt = prev.text.decode("utf-8", errors="ignore").replace(" ", "")
                    if "cfg(test)" in txt or txt == "#[test]" or "tokio::test" in txt:
                        return True
                prev = prev.prev_sibling
            return False

        violations = []

        def walk(node, rel: str, in_test: bool) -> None:
            if node.type in ("mod_item", "function_item", "impl_item") and is_cfg_test(node):
                in_test = True
            if not in_test:
                if node.type == "call_expression":
                    fn = node.child_by_field_name("function")
                    if fn and fn.type == "field_expression":
                        field = fn.child_by_field_name("field")
                        if field and field.text in (b"unwrap", b"expect"):
                            violations.append(f"{rel}:{node.start_point[0] + 1}:{field.text.decode()}")
                elif node.type == "macro_invocation":
                    mac = node.child_by_field_name("macro")
                    if mac and mac.text in (b"panic", b"todo", b"unimplemented"):
                        violations.append(f"{rel}:{node.start_point[0] + 1}:{mac.text.decode()}!")
            for ch in node.children:
                walk(ch, rel, in_test)

        for rs_file in sorted((REPO_ROOT / "crates").rglob("*.rs")):
            rel = str(rs_file.relative_to(REPO_ROOT))
            if rel.endswith("/tests.rs") or "/tests/" in rel or "/examples/" in rel:
                continue
            tree = parser.parse(rs_file.read_bytes())
            walk(tree.root_node, rel, False)

        self.assertEqual(violations, [], f"Production code panic/unwrap/expect sites found: {violations}")


if __name__ == "__main__":
    unittest.main(verbosity=2)
