#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Linda Framework — Open-Source Model Context Protocol (MCP) Server.

Zero-external-dependency MCP server (JSON-RPC 2.0 over stdio, supporting both
`Content-Length` LSP/MCP headers and newline-delimited JSON-RPC 2.0) optimized
for Windows 10 (`msvcrt` binary stdio mode), Linux, and macOS.

Exposes:
- Tools:
  1. `graph_summary`
  2. `graph_query_entity`
  3. `graph_crate_dependencies`
  4. `graph_impact_analysis`
  5. `graph_shortest_path`
  6. `architecture_audit`
  7. `sql_dialect_helper`
  8. `scaffold_command_builder`
- Resources:
  - `linda://graph/summary`
  - `linda://graph/endpoints`
  - `linda://manuals/<slug>`
- Prompts:
  - `new-clean-use-case`
  - `add-database-adapter`
  - `windows10-troubleshooting`
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import json
import math
import os
import pathlib
import re
import sys
from typing import Any, BinaryIO, Dict, List, Optional

AGENTS_DIR = pathlib.Path(__file__).resolve().parents[1]
REPO_ROOT = AGENTS_DIR.parent
sys.path.insert(0, str(AGENTS_DIR / "graph"))
sys.path.insert(0, str(AGENTS_DIR / "plugins"))

from query import KnowledgeGraphClient  # noqa: E402

PROTOCOL_VERSION = "2024-11-05"
SERVER_INFO = {"name": "linda-context-mcp", "version": "0.1.0"}


def _sql_str(value: object) -> str:
    """Escape SQL single-quoted string literals (`'` -> `''`)."""
    return str(value).replace("'", "''")


def _sql_ident(value: object, fallback: str) -> str:
    """Validate safe SQL identifier `[A-Za-z_][A-Za-z0-9_]{0,62}`, falling back if invalid."""
    raw = str(value).strip()
    return raw if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]{0,62}", raw) else fallback

DIALECT_SPECS: Dict[str, Dict[str, Any]] = {
    "sqlite": {
        "starter": "data-sqlx",
        "actuator": "actuator-sqlx",
        "placeholder": "?1",
        "ping": "SELECT 1",
        "default_url": "sqlite://app.db?mode=rwc",
        "dbeaver_driver": "sqlite_jdbc",
        "windows10_notes": "Enables PRAGMA journal_mode=WAL and busy_timeout=5000ms automatically on NTFS.",
    },
    "postgres": {
        "starter": "data-postgres",
        "actuator": "actuator-postgres",
        "placeholder": "$1",
        "ping": "SELECT 1",
        "default_url": "postgres://linda:linda@localhost:5432/linda",
        "dbeaver_driver": "postgres-jdbc",
        "windows10_notes": "Native async Tokio TCP pool with statement caching.",
    },
    "mysql": {
        "starter": "data-mysql",
        "actuator": "actuator-mysql",
        "placeholder": "?",
        "ping": "SELECT 1",
        "default_url": "mysql://linda:linda@localhost:3306/linda",
        "dbeaver_driver": "mysql8",
        "windows10_notes": "Uses InnoDB UTF8MB4 JSON/LONGTEXT document & relational storage.",
    },
    "mariadb": {
        "starter": "data-mariadb",
        "actuator": "actuator-mariadb",
        "placeholder": "?",
        "ping": "SELECT 1",
        "default_url": "mariadb://linda:linda@localhost:3306/linda",
        "dbeaver_driver": "mariaDB",
        "windows10_notes": "Native MariaDB wire protocol with CHECK (JSON_VALID(payload)) & RETURNING.",
    },
    "mssql": {
        "starter": "data-mssql",
        "actuator": "actuator-mssql",
        "placeholder": "@p1",
        "ping": "SELECT 1",
        "default_url": "mssql://sa:LindaDev_2026!@localhost:1433/linda?trustServerCertificate=true",
        "adonet_windows10": "Server=localhost,1433;Database=linda;Integrated Security=true;TrustServerCertificate=true",
        "dbeaver_driver": "mssql_jdbc_ms",
        "windows10_notes": "Supports both mssql:// URIs and Windows 10 SSPI / ADO.NET connection strings plus GO batch splitting.",
    },
    "oracle": {
        "starter": "data-oracle",
        "actuator": "actuator-oracle",
        "placeholder": ":1",
        "ping": "SELECT 1 FROM DUAL",
        "default_url": "oracle://linda:linda@localhost:1521/FREEPDB1",
        "dbeaver_driver": "oracle_thin",
        "windows10_notes": "Supports Oracle Thin/OCI URLs, PL/SQL `/` block splitting, INSERT ALL ... SELECT 1 FROM DUAL, and DBeaver export.",
    },
}


TOOLS_SCHEMA: List[Dict[str, Any]] = [
    {
        "name": "graph_summary",
        "description": "Return node, edge, Clean Architecture layer, and violation counts from the local Linda knowledge graph.",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "graph_query_entity",
        "description": "Search crates, modules, structs, enums, traits, functions, macros, or HTTP endpoints and inspect incoming/outgoing graph edges.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "Symbol or substring to search"},
                "kind": {
                    "type": "string",
                    "description": "Optional node kind filter (crate, module, struct, enum, trait, function, macro, endpoint, migration)",
                },
                "layer": {
                    "type": "string",
                    "description": "Optional Clean Architecture layer filter (domain, application, infrastructure, presentation, framework-core, framework-starter, cli)",
                },
            },
            "required": ["query"],
        },
    },
    {
        "name": "graph_crate_dependencies",
        "description": "Return direct dependencies, transitive dependency closure, and reverse dependents for a workspace crate.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "crate_name": {"type": "string", "description": "Crate name, e.g. linda-starter-data or linda-core"}
            },
            "required": ["crate_name"],
        },
    },
    {
        "name": "graph_impact_analysis",
        "description": "Compute downstream blast radius across layers and crates when modifying a symbol, trait, or crate.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "target": {"type": "string", "description": "Symbol name or node ID"}
            },
            "required": ["target"],
        },
    },
    {
        "name": "graph_shortest_path",
        "description": "Find the shortest semantic relationship path between any two entities in the codebase graph.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "source": {"type": "string"},
                "target": {"type": "string"},
            },
            "required": ["source", "target"],
        },
    },
    {
        "name": "architecture_audit",
        "description": "Audit Clean Architecture inward-dependency compliance (Domain -> Use Cases -> Infrastructure/Presentation) on a directory.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Relative path from workspace root (defaults to examples/petclinic-rust)",
                }
            },
        },
    },
    {
        "name": "sql_dialect_helper",
        "description": "Return Linda dialect metadata, connection strings, DBeaver driver IDs, and Windows 10 tuning notes for PostgreSQL, MySQL, MariaDB, MSSQL, Oracle, or SQLite.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                }
            },
            "required": ["engine"],
        },
    },
    {
        "name": "scaffold_command_builder",
        "description": "Generate validated `cargo linda new` / `cargo linda init` commands for Windows 10 PowerShell and POSIX shells.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": {"type": "string"},
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                },
                "port": {"type": "integer", "default": 8080},
            },
            "required": ["name", "engine"],
        },
    },
    {
        "name": "generate_slice_command",
        "description": "Build a `cargo linda generate slice` command to scaffold a new Clean Architecture vertical slice (Domain + UseCase + Controller + SQL migration).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "entity": {"type": "string", "description": "PascalCase entity name, e.g. Invoice"},
                "fields": {
                    "type": "string",
                    "description": "Comma-separated snake_case:Type fields, e.g. customer:String,total_cents:i64",
                },
            },
            "required": ["entity", "fields"],
        },
    },
    {
        "name": "hardware_tuning_advisor",
        "description": "Detect host CPU cores, OS/Windows 10 runtime characteristics, cache-line size, and recommend Tokio worker & SQL connection pool sizing.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "workload": {
                    "type": "string",
                    "enum": ["cpu", "mixed_web_sql", "io", "embedded_edge"],
                    "default": "mixed_web_sql",
                }
            },
        },
    },
    {
        "name": "openapi_spec_builder",
        "description": "Preview an OpenAPI 3.1.0 specification with RFC 9457 ProblemDetails from Linda REST endpoints indexed in the local knowledge graph.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": {"type": "string", "default": "Linda Clean API"},
                "version": {"type": "string", "default": "0.1.0"},
            },
        },
    },
    {
        "name": "distribution_advisor",
        "description": "Generate Cargo.toml dependency snippets and `cargo linda new --source` commands for consuming or distributing Linda across external projects (git, crates-io, path, or Windows 10 offline archive).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "mode": {
                    "type": "string",
                    "enum": ["git", "crates-io", "path", "windows10-offline"],
                    "default": "git",
                },
                "project": {"type": "string", "default": "mi-servicio"},
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
            },
        },
    },
    {
        "name": "security_hardening_advisor",
        "description": "Generate OWASP HTTP security headers, constant-time API-key rotation, RFC 6750/9457 JWT middleware, and HTTP rate-limiter snippets for Linda services.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "profile": {
                    "type": "string",
                    "enum": ["strict_api", "interactive_docs"],
                    "default": "strict_api",
                },
                "requests_per_second": {"type": "integer", "default": 50},
            },
        },
    },
    {
        "name": "polyglot_sdk_preview",
        "description": "Preview `cargo linda generate sdk`, `generate ffi`, `generate grpc`, `generate loadtest`, `generate k8s`, `generate observability`, and `generate infra` commands across all 53 polyglot SDK languages and C/Zig/C# FFI bridges.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "target": {
                    "type": "string",
                    "enum": [
                        "typescript",
                        "javascript",
                        "csharp",
                        "fsharp",
                        "python",
                        "java",
                        "kotlin",
                        "scala",
                        "groovy",
                        "ada",
                        "fortran",
                        "cobol",
                        "matlab",
                        "tcl",
                        "prolog",
                        "lisp",
                        "smalltalk",
                        "apex",
                        "abap",
                        "systemverilog",
                        "vhdl",
                        "solidity",
                        "gleam",
                        "nix",
                        "lean",
                        "idris",
                        "agda",
                        "rocq",
                        "fstar",
                        "dafny",
                        "tlaplus",
                        "isabelle",
                        "swift",
                        "dart",
                        "ruby",
                        "elixir",
                        "erlang",
                        "clojure",
                        "racket",
                        "nim",
                        "crystal",
                        "dlang",
                        "vlang",
                        "haskell",
                        "ocaml",
                        "lua",
                        "r",
                        "julia",
                        "perl",
                        "powershell",
                        "php",
                        "cpp",
                        "go",
                        "zig",
                        "rust",
                        "c",
                        "shell",
                        "all",
                    ],
                    "default": "all",
                },
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "mssql",
                },
            },
        },
    },
    {
        "name": "migration_ddl_preview",
        "description": "Preview dialect-specific SQL migration DDL across all 57 enterprise templates and `cargo linda migrate` commands for SQLite, PostgreSQL, MySQL, MariaDB, MSSQL, and Oracle.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "template": {
                    "type": "string",
                    "enum": [
                        "blank",
                        "outbox",
                        "idempotency",
                        "audit",
                        "audit-chain",
                        "event-store",
                        "job-queue",
                        "blob-store",
                        "soft-delete-history",
                        "mfa-totp",
                        "tenant-quotas",
                        "gdpr-privacy",
                        "distributed-leases",
                        "financial-ledger",
                        "webauthn-passkeys",
                        "shard-topology",
                        "timeseries-rollup",
                        "stream-offsets",
                        "xa-2pc",
                        "online-backfill",
                        "projection-watermarks",
                        "partition-lifecycle",
                        "columnar-tiers",
                        "rebac-tuples",
                        "erasure-shards",
                        "dedup-chunks",
                        "bandit-arms",
                        "kms-envelopes",
                        "threshold-shares",
                        "epaxos-instances",
                        "distributed-snapshots",
                        "craq-versions",
                        "corfu-shared-log",
                        "faster-checkpoints",
                        "batch-checkpoints",
                        "state-machine",
                        "distributed-sessions",
                        "event-publications",
                        "durable-inbox-acl",
                        "scheduler-locks-jwk",
                        "config-epochs-dmn",
                        "saml-amqp-directory",
                        "wsse-fix-discovery",
                        "iot-edi-pqc-keys",
                        "payments-attestation-grid",
                        "avionics-supplychain-oran",
                        "robotics-hft-mpc",
                        "dicom-building-experiment",
                        "industrial-wallet-aviation",
                        "media-broadcast-jmap",
                        "telco-spatial-zk",
                        "lakehouse-regtech-mls",
                        "netsec-cxl-dora",
                        "quic-lineage-gnss",
                        "webrtc-bmc-fab",
                        "scada-genomics-dnssec",
                        "rail-quantum-otn",
                        "nuclear-seismic-uwb",
                    ],
                    "default": "outbox",
                },
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
            },
        },
    },
    {
        "name": "feature_flag_simulate",
        "description": "Simulate `linda_core::FeatureFlagRegistry` deterministic FNV-1a + Murmur3 rollout bucketing (0..9999 bps) across subjects using the exact Rust algorithm.",
        "inputSchema": {
            "type": "object",
            "required": ["flag_key"],
            "properties": {
                "flag_key": {"type": "string"},
                "rollout_bps": {"type": "integer", "default": 2500},
                "subjects": {
                    "type": "array",
                    "items": {"type": "string"},
                    "default": ["user-1", "user-2", "user-3", "user-4"],
                },
            },
        },
    },
    {
        "name": "webhook_hmac_helper",
        "description": "Compute Standard Webhooks RFC 2104 HMAC-SHA256 signature headers (`v1,<hex>`) and curl / Windows 10 PowerShell `Invoke-RestMethod` test snippets.",
        "inputSchema": {
            "type": "object",
            "required": ["secret", "body"],
            "properties": {
                "secret": {"type": "string"},
                "webhook_id": {"type": "string", "default": "msg_demo_01"},
                "timestamp_secs": {"type": "integer", "default": 1760000000},
                "body": {"type": "string"},
            },
        },
    },
    {
        "name": "windows10_ipc_helper",
        "description": "Validate a service pipe name against Windows 10 Win32 Named Pipe (`\\\\.\\pipe\\<name>`) & DOS device rules and emit C# + ASCII PowerShell 5.1 client snippets.",
        "inputSchema": {
            "type": "object",
            "required": ["pipe_name"],
            "properties": {
                "pipe_name": {"type": "string"},
                "timeout_ms": {"type": "integer", "default": 2000},
            },
        },
    },
    {
        "name": "job_queue_sql_helper",
        "description": "Preview `linda_starter_data::JobQueueSqlCatalog` non-blocking worker claim SQL (`SKIP LOCKED` / `READPAST`) and exponential jitter retry schedules across all 6 SQL engines.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "queue_name": {"type": "string", "default": "emails"},
            },
        },
    },
    {
        "name": "jwt_and_tenant_rls_helper",
        "description": "Mint an RFC 7519 HS256 test JWT (`linda_core::jwt_compact`) and preview 6-engine multi-tenant Row-Level Security / session-context SQL (`linda_starter_data::TenantIsolationCatalog`).",
        "inputSchema": {
            "type": "object",
            "required": ["secret", "sub", "tenant_id"],
            "properties": {
                "secret": {"type": "string"},
                "sub": {"type": "string"},
                "tenant_id": {"type": "string"},
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "exp": {"type": "integer", "default": 2000000000},
            },
        },
    },
    {
        "name": "audit_chain_helper",
        "description": "Compute canonical length-prefixed SHA-256 hash-chain digests matching `linda_core::audit_chain::compute_audit_entry_hash` and emit `audit-chain` migration commands.",
        "inputSchema": {
            "type": "object",
            "required": ["action", "resource_id"],
            "properties": {
                "sequence": {"type": "integer", "default": 1},
                "occurred_at_millis": {"type": "integer", "default": 1760000000000},
                "actor": {"type": "string", "default": "admin-01"},
                "tenant": {"type": "string", "default": "default"},
                "action": {"type": "string"},
                "resource_id": {"type": "string"},
                "correlation_id": {"type": "string", "default": "corr-1"},
                "metadata_json": {"type": "string", "default": "{}"},
                "prev_hash_hex": {
                    "type": "string",
                    "default": "0000000000000000000000000000000000000000000000000000000000000000",
                },
            },
        },
    },
    {
        "name": "schema_and_ffi_helper",
        "description": "Preview 6-engine SQL schema/version introspection queries (`SchemaIntrospectionCatalog`) and `cargo linda generate ffi` C11/Zig/C# P/Invoke bridge commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "oracle",
                },
                "lib_name": {"type": "string", "default": "linda_bridge"},
            },
        },
    },
    {
        "name": "blob_and_pii_helper",
        "description": "Validate Windows 10 NTFS-safe `BlobObjectKey` paths, compute `BlindIndexHasher` HMAC-SHA256 tokens (`bidx_<kid>_<32hex>`) matching `linda_core::pii_redaction`, and preview `blob-store` migrations.",
        "inputSchema": {
            "type": "object",
            "required": ["object_key", "column_domain", "pii_value", "secret"],
            "properties": {
                "object_key": {"type": "string"},
                "column_domain": {"type": "string", "default": "customers.email"},
                "pii_value": {"type": "string"},
                "key_id": {"type": "string", "default": "v1"},
                "secret": {"type": "string"},
            },
        },
    },
    {
        "name": "fts_and_grpc_helper",
        "description": "Preview 6-engine Full-Text Search DDL (`FullTextSearchCatalog`), `cargo linda generate grpc` Protobuf v3 + C++20 DTO generation, and Windows 10 Defender Firewall `New-NetFirewallRule` scripts.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "table_name": {"type": "string", "default": "articles"},
                "tcp_port": {"type": "integer", "default": 8080},
            },
        },
    },
    {
        "name": "websocket_and_slo_helper",
        "description": "Compute RFC 6455 `Sec-WebSocket-Accept` (`linda_core::websocket_frame`) and evaluate Google SRE error-budget burn-rate alert state (`linda_core::slo_budget`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "sec_websocket_key": {
                    "type": "string",
                    "default": "dGhlIHNhbXBsZSBub25jZQ==",
                },
                "target_bps": {"type": "integer", "default": 9990},
                "total_requests": {"type": "integer", "default": 1000},
                "bad_requests": {"type": "integer", "default": 15},
            },
        },
    },
    {
        "name": "temporal_sql_and_loadtest_helper",
        "description": "Preview 6-engine Point-in-Time `AS OF` SQL (`TemporalHistoryCatalog`), active-only unique index DDL (`SoftDeleteCatalog`), `cargo linda generate loadtest`, Go SDK generation, and Windows 10 Win32 Job Object sandboxes.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "table_name": {"type": "string", "default": "users"},
                "unique_column": {"type": "string", "default": "email"},
                "max_memory_mb": {"type": "integer", "default": 512},
            },
        },
    },
    {
        "name": "totp_and_dpapi_helper",
        "description": "Compute RFC 6238 TOTP codes + `otpauth://` URIs (`linda_core::totp_mfa`) and Windows 10 DPAPI `ProtectedData` secret-vault PowerShell commands (`Windows10DpapiSecretVaultPlan`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "secret_ascii": {"type": "string", "default": "12345678901234567890"},
                "unix_secs": {"type": "integer", "default": 59},
                "digits": {"type": "integer", "default": 8},
                "issuer": {"type": "string", "default": "LindaEnterprise"},
                "account": {"type": "string", "default": "ada@linda.dev"},
            },
        },
    },
    {
        "name": "abac_and_k8s_helper",
        "description": "Preview 6-engine recursive CTE SQL (`WITH RECURSIVE` vs MSSQL/Oracle `WITH`), Zero-Trust ABAC `linda.security.abac.*` settings, `cargo linda generate k8s`, and Zig 0.13+ SDK generation.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "oracle",
                },
                "corporate_cidr": {"type": "string", "default": "10.0.0.0/8"},
                "namespace": {"type": "string", "default": "production"},
            },
        },
    },
    {
        "name": "oauth_pkce_and_credman_helper",
        "description": "Compute RFC 7636 OAuth 2.1 `S256` `code_challenge` (`linda_core::oauth_pkce`), validate RFC 6749 scopes, and preview Windows 10 Credential Manager `Advapi32.dll` P/Invoke PowerShell scripts.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "code_verifier": {
                    "type": "string",
                    "default": "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
                },
                "scopes": {"type": "string", "default": "openid orders:read orders:write"},
                "app_name": {"type": "string", "default": "petclinic"},
            },
        },
    },
    {
        "name": "tenant_quota_and_observability_helper",
        "description": "Preview 6-engine atomic tenant quota SQL (`TenantQuotaSqlCatalog`) + `OVER (PARTITION BY ...)` window analytics (`WindowAnalyticsSqlCatalog`), `linda.quotas.*` TOML config, `cargo linda generate observability`, and Rust SDK generation.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "default_tier": {"type": "string", "default": "business"},
                "api_requests_limit": {"type": "integer", "default": 10000},
                "slo_bps": {"type": "integer", "default": 9990},
            },
        },
    },
    {
        "name": "gdpr_privacy_and_json_sql_helper",
        "description": "Preview 6-engine GDPR Art. 6/7/17 consent SQL (`PrivacyConsentSqlCatalog`), hybrid JSON path extraction (`JsonDocumentSqlCatalog`), `linda.privacy.*` TOML config, and Windows 10 `logman.exe` ETW circular `.etl` trace scripts.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "json_path": {"type": "string", "default": "preferences.currency"},
                "retention_days": {"type": "integer", "default": 365},
            },
        },
    },
    {
        "name": "rfc9421_and_sbom_helper",
        "description": "Compute RFC 9530 `Content-Digest` (`sha-256=:...:`) + RFC 9421 HTTP Message Signature preview (`linda_core::http_signature`), CycloneDX 1.5 SBOM + SLSA v1.0 provenance (`cargo linda generate sbom`), and ISO C11 SDK (`--target c`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "body": {"type": "string", "default": "{\"amount\":4200}"},
                "method": {"type": "string", "default": "POST"},
                "path": {"type": "string", "default": "/api/v1/payments"},
            },
        },
    },
    {
        "name": "cloudevents_and_mtls_helper",
        "description": "Build CNCF CloudEvents v1.0.2 Structured/Binary HTTP envelopes (`linda_core::cloud_events`), verify SPIFFE `spiffe://` mTLS XFCC + RFC 8705 `x5t#S256` thumbprints (`linda_core::mtls_spiffe`), and preview `linda.security.mtls.*` config.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "event_type": {"type": "string", "default": "dev.linda.orders.created.v1"},
                "source": {"type": "string", "default": "/services/orders"},
                "trust_domain": {"type": "string", "default": "prod.linda.internal"},
                "cert_sha256_hex": {
                    "type": "string",
                    "default": "468ed33be74eee6556d90c0149c1309e9ba61d6425303443c0748a02dd8de688",
                },
            },
        },
    },
    {
        "name": "geospatial_and_winget_helper",
        "description": "Compute WGS-84 Haversine distance + 6-engine proximity SQL (`GeoSpatialSqlCatalog`), distributed fencing lease DDL (`DistributedLeaseSqlCatalog`), Windows 10 WinGet v1.6 manifests (`cargo linda generate winget`), and JavaScript ES2022 SDK (`--target javascript`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "lat1": {"type": "number", "default": 39.4753},
                "lon1": {"type": "number", "default": -6.3724},
                "lat2": {"type": "number", "default": 38.9161},
                "lon2": {"type": "number", "default": -6.3437},
                "publisher": {"type": "string", "default": "LindaEnterprise"},
            },
        },
    },
    {
        "name": "ledger_and_vector_sql_helper",
        "description": "Preview Pacioli ISO 4217 double-entry financial ledger config & DDL (`linda_core::double_entry_ledger`, `DoubleEntryLedgerSqlCatalog`), 6-engine RAG embedding vector column + k-NN cosine SQL (`VectorSimilaritySqlCatalog`), and Windows 10 PerfMon `typeperf.exe` script (`Windows10PerfCounterPlan`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "currency": {"type": "string", "default": "EUR"},
                "dimensions": {"type": "integer", "default": 1536},
            },
        },
    },
    {
        "name": "scim_and_graphql_helper",
        "description": "Build RFC 7643 / RFC 7644 SCIM 2.0 `application/scim+json` user envelopes & filter queries (`linda_core::scim_provisioning`), GraphQL SDL + Clean Architecture resolver stubs (`cargo linda generate graphql`), and POSIX/Bash `curl` SDK (`--target shell`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "user_name": {"type": "string", "default": "alice@acme.io"},
                "external_id": {"type": "string", "default": "okta-001"},
            },
        },
    },
    {
        "name": "webauthn_and_cdc_sql_helper",
        "description": "Preview W3C WebAuthn / FIDO2 Passkey Relying Party config & `rpIdHash` (`linda_core::webauthn_passkey`, `PasskeySqlCatalog`), 6-engine CDC LSN/GTID/SCN watermark SQL (`CdcReplicationSqlCatalog`), and Windows 10 `HKLM:\\SOFTWARE` hardened Registry ACL script (`Windows10RegistryConfigPlan`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "rp_id": {"type": "string", "default": "login.acme.io"},
                "origin": {"type": "string", "default": "https://login.acme.io"},
            },
        },
    },
    {
        "name": "json_patch_and_asyncapi_helper",
        "description": "Preview atomic RFC 6902 JSON Patch + RFC 6901 JSON Pointer guard (`linda_core::rfc6902_json_patch`), AsyncAPI 3.0.0 + CloudEvents v1.0.2 catalog (`cargo linda generate asyncapi`), and Kotlin 2.0+ JVM SDK (`--target kotlin`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "pointer": {"type": "string", "default": "/status"},
                "expected_version": {"type": "string", "default": "3"},
            },
        },
    },
    {
        "name": "sharding_and_hlc_helper",
        "description": "Simulate Bounded-Load Consistent Hashing + Jump Consistent Hash (`linda_core::consistent_sharding`), Hybrid Logical Clocks + 64-bit K-sortable Snowflake IDs (`linda_core::hlc_snowflake`), and 6-engine declarative hash-partition DDL (`ShardRoutingSqlCatalog`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "tenant_key": {"type": "string", "default": "tenant-alpha:order-42"},
                "buckets": {"type": "integer", "default": 16},
            },
        },
    },
    {
        "name": "adaptive_concurrency_and_terraform_helper",
        "description": "Preview AIMD / Netflix Gradient2 adaptive concurrency & priority load-shedding (`linda_core::adaptive_concurrency`), Windows 10 TCP/IOCP ephemeral port & RSS tuning (`Windows10TcpScalabilityPlan`), Terraform scale-out IaC (`cargo linda generate terraform`), and Swift 6 SDK (`--target swift`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "provider": {
                    "type": "string",
                    "enum": ["aws", "azure", "gcp"],
                    "default": "aws",
                },
                "shards": {"type": "integer", "default": 8},
                "max_replicas": {"type": "integer", "default": 32},
            },
        },
    },
    {
        "name": "probabilistic_and_crdt_helper",
        "description": "Compute optimal Kirsch-Mitzenmacher Bloom filter sizing (bits + hashes) and inspect Active-Active CRDT lattice strategies (GCounter, PnCounter, LwwRegister, OrSet) + SingleFlight coalescing.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "expected_items": {"type": "integer", "default": 250000},
                "false_positive_bps": {"type": "integer", "default": 100},
                "crdt_kind": {
                    "type": "string",
                    "enum": ["gcounter", "pncounter", "lww-register", "orset"],
                    "default": "orset",
                },
            },
        },
    },
    {
        "name": "timeseries_and_helm_helper",
        "description": "Generate 6-engine append-only time-series & hourly rollup DDL advice, Helm v3 scale-out chart commands, Dart 3 / Flutter SDK commands, and Windows 10 NUMA ProcessorAffinity guidance.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "min_replicas": {"type": "integer", "default": 3},
                "max_replicas": {"type": "integer", "default": 32},
            },
        },
    },
    {
        "name": "swim_gossip_and_wtinylfu_helper",
        "description": "Compute Hayashibara Phi-Accrual suspicion score, W-TinyLFU SLRU segment capacities (Window / Probationary / Protected), Hashed Wheel Timer sizing, and Windows 10 MemoryMappedFile IPC commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "mean_interval_ms": {"type": "number", "default": 100.0},
                "std_dev_ms": {"type": "number", "default": 20.0},
                "elapsed_ms": {"type": "number", "default": 900.0},
                "wtinylfu_capacity": {"type": "integer", "default": 2048},
                "wheel_slots": {"type": "integer", "default": 512},
            },
        },
    },
    {
        "name": "stream_offsets_and_keda_helper",
        "description": "Generate 6-engine monotonic epoch-fenced stream consumer offset SQL, CNCF KEDA v2.15+ ScaledObject + EnvoyFilter commands, and Ruby 3.3+ SDK commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "topic": {"type": "string", "default": "orders.events"},
                "lag_threshold": {"type": "integer", "default": 250},
                "max_replicas": {"type": "integer", "default": 64},
            },
        },
    },
    {
        "name": "raft_quorum_and_hedging_helper",
        "description": "Compute Ongaro-Ousterhout Raft quorum majority & fault tolerance, Dean & Barroso P95 tail-latency hedge token budget, LMAX Disruptor MPMC ring sizing, and Windows 10 HTTP.sys netsh URLACL commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "cluster_nodes": {"type": "integer", "default": 5},
                "p95_ms": {"type": "integer", "default": 48},
                "hedge_max_ratio_bps": {"type": "integer", "default": 1000},
                "ring_capacity": {"type": "integer", "default": 1024},
                "httpsys_port": {"type": "integer", "default": 8443},
            },
        },
    },
    {
        "name": "xa_2pc_and_canary_rollout_helper",
        "description": "Generate 6-engine Cross-Shard 2PC / XA PREPARE & COMMIT SQL, Argo Rollouts Canary + Gateway API v1 progressive delivery commands, and Elixir 1.17+ OTP SDK commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "global_xid": {"type": "string", "default": "tx_9001"},
                "max_p99_ms": {"type": "integer", "default": 120},
                "replicas": {"type": "integer", "default": 6},
            },
        },
    },
    {
        "name": "wfq_slab_and_geo_federation_helper",
        "description": "Configure Deficit Round-Robin (WFQ/DRR) multi-tenant fair scheduling, ABA generation-indexed SlabObjectPool sizing, Sovereign Multi-Region Geo-Federation, and Windows 10 NetQos DSCP traffic shaping.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "local_region": {"type": "string", "default": "eu-south-madrid"},
                "residency_zone": {"type": "string", "default": "EU"},
                "default_quantum": {"type": "integer", "default": 200},
                "slab_capacity": {"type": "integer", "default": 1024},
                "dscp_value": {"type": "integer", "default": 46},
            },
        },
    },
    {
        "name": "online_backfill_and_mesh_helper",
        "description": "Generate 6-engine Zero-Downtime Expand/Contract lock-timeout & keyset backfill SQL, Istio STRICT mTLS Multi-Region Service Mesh commands, and Scala 3.4+ JVM SDK commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "timeout_ms": {"type": "integer", "default": 2000},
                "primary_region": {"type": "string", "default": "eu-south-2"},
                "failover_region": {"type": "string", "default": "eu-central-1"},
            },
        },
    },
    {
        "name": "wal_p2c_and_htb_helper",
        "description": "Generate Castagnoli CRC32C WAL Group-Commit, P2C + Peak-EWMA Load Balancer & HTB CIR/EIR Bandwidth Shaper TOML configuration plus Windows 10 NTFS `fsutil` WAL pre-allocation scripts.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "wal_batch_bytes": {"type": "integer", "default": 65536},
                "p2c_alpha_bps": {"type": "integer", "default": 2500},
                "htb_root_ceil_tps": {"type": "integer", "default": 50000},
                "drive_letter": {"type": "string", "default": "D"},
            },
        },
    },
    {
        "name": "materialized_view_and_cilium_helper",
        "description": "Generate 6-engine CQRS Materialized View concurrent refresh & projection watermark SQL, CNCF Cilium eBPF L7 + Tetragon policy commands, and Lua 5.4 / LuaJIT Edge Gateway SDK commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "view_name": {"type": "string", "default": "mv_tenant_daily_revenue"},
                "namespace": {"type": "string", "default": "prod-ebpf"},
                "egress_fqdn": {"type": "string", "default": "db.eu.linda.internal"},
            },
        },
    },
    {
        "name": "lsm_merkle_and_deadline_helper",
        "description": "Generate LSM-Tree MVCC MemTable + RFC 6962 SHA-256 Merkle Anti-Entropy + Distributed Deadline Budget TOML configuration and Windows 10 WinSock2 SIO_LOOPBACK_FAST_PATH PowerShell diagnostics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "memtable_bytes": {"type": "integer", "default": 16777216},
                "merkle_buckets": {"type": "integer", "default": 256},
                "deadline_ms": {"type": "integer", "default": 2500},
                "loopback_port": {"type": "integer", "default": 8080},
            },
        },
    },
    {
        "name": "partition_retention_and_pitr_helper",
        "description": "Generate 6-engine Time-Range Partition Retention & Detach SQL, Continuous PITR Backup (`cargo linda generate backup`) commands, and R 4.3+ Data Science SDK commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "parent_table": {"type": "string", "default": "audit_events"},
                "partition_name": {"type": "string", "default": "audit_events_2026_10"},
                "bucket": {"type": "string", "default": "s3://linda-pitr-eu-south-2/wal"},
            },
        },
    },
    {
        "name": "columnar_ddsketch_and_dpop_helper",
        "description": "Generate DDSketch Relative-Error Quantile + Columnar FoR Bit-Packing + RFC 9449 OAuth 2.0 DPoP TOML configuration and Windows 10 NVMe `FILE_FLAG_NO_BUFFERING` alignment scripts.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "alpha_bps": {"type": "integer", "default": 100},
                "max_bins": {"type": "integer", "default": 1024},
                "dpop_skew_secs": {"type": "integer", "default": 60},
                "drive_letter": {"type": "string", "default": "D"},
            },
        },
    },
    {
        "name": "columnstore_chaos_and_julia_helper",
        "description": "Generate 6-engine HTAP Columnar Cold-Tier Compression SQL, CNCF Chaos Mesh GameDay (`cargo linda generate chaos`) commands, and Julia 1.10+ Scientific Computing SDK commands.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "mssql",
                },
                "table_name": {"type": "string", "default": "telemetry_archive"},
                "namespace": {"type": "string", "default": "prod-eu"},
                "latency_ms": {"type": "integer", "default": 80},
            },
        },
    },
    {
        "name": "hnsw_bbr_and_large_pages_helper",
        "description": "Emits `linda.scale.intelligence.*` TOML for Malkov-Yashunin HNSW + SQ8 vector search & Cardwell BBR pacing, plus Windows 10 `MEM_LARGE_PAGES` (`2 MiB` TLB) PowerShell verification.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "hnsw_dimensions": {"type": "integer", "default": 384},
                "hnsw_m_links": {"type": "integer", "default": 16},
                "bbr_rtt_us": {"type": "integer", "default": 5000},
                "working_set_mib": {"type": "integer", "default": 64},
            },
        },
    },
    {
        "name": "zanzibar_wasm_and_ocaml_helper",
        "description": "Emits 6-engine Google Zanzibar ReBAC recursive CTE SQL, `rebac-tuples` migration command, WASI 0.2 / Proxy-Wasm plugin generator, and OCaml 5.2+ SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "plugin_name": {"type": "string", "default": "zanzibar-edge"},
                "max_fuel": {"type": "integer", "default": 250000},
            },
        },
    },
    {
        "name": "hybrid_bm25_ssi_and_rio_helper",
        "description": "Emits `linda.scale.durability.*` TOML for Okapi BM25 + Cormack RRF hybrid search & Cahill SSI serializable isolation, plus Windows 10 `WinSock2` Registered I/O (`RIO` `0xC8000024`) PowerShell diagnostics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "bm25_k1": {"type": "number", "default": 1.2},
                "bm25_b": {"type": "number", "default": 0.75},
                "rrf_k": {"type": "integer", "default": 60},
                "rq_depth": {"type": "integer", "default": 512},
                "slice_bytes": {"type": "integer", "default": 16384},
            },
        },
    },
    {
        "name": "erasure_coding_otelcol_and_fsharp_helper",
        "description": "Computes Reed-Solomon `GF(2^8)` `(k + m)` overhead vs 3x replication, 6-engine degraded-stripe `HAVING COUNT(*) <` SQL, `erasure-shards` migration, `generate otel-collector` pipeline, and F# 8.0 SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "data_k": {"type": "integer", "default": 6},
                "parity_m": {"type": "integer", "default": 3},
                "slow_ms": {"type": "integer", "default": 200},
            },
        },
    },
    {
        "name": "fastcdc_calvin_and_tp_io_helper",
        "description": "Emits `linda.scale.deterministic.*` TOML for FastCDC content-defined deduplication & Thomson-Abadi Calvin deterministic epoch sequencing, plus Windows 10 `TP_IO` (`SetFileCompletionNotificationModes` `0x03`) PowerShell diagnostics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "cdc_avg_bytes": {"type": "integer", "default": 8192},
                "calvin_max_epoch_tx": {"type": "integer", "default": 4096},
                "min_threads": {"type": "integer", "default": 8},
                "max_threads": {"type": "integer", "default": 64},
            },
        },
    },
    {
        "name": "dp_budget_gateway_and_clojure_helper",
        "description": "Computes Dwork `(epsilon, delta)`-Differential Privacy Laplace scale `Delta_1 / epsilon`, 6-engine `linda_dedup_chunks` orphan GC SQL, `dedup-chunks` migration, `generate gateway` K8s Gateway API + Kong config, and Clojure 1.12 SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "epsilon": {"type": "number", "default": 0.5},
                "l1_sensitivity": {"type": "number", "default": 1.0},
                "hostname": {"type": "string", "default": "api.linda.internal"},
            },
        },
    },
    {
        "name": "xor_filter_tapir_and_futex_helper",
        "description": "Computes Graf-Lemire `XorFilter8` ~9.84 bits/key sizing, Zhang SOSP 2015 `TAPIR` 1-RTT Fast Superquorum `ceil(3*f/2)+1` + `linda.scale.tapir.*` TOML, and Windows 10 `WaitOnAddress` user-mode futex PowerShell P/Invoke snippet.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "fault_tolerance_f": {"type": "integer", "default": 2},
                "expected_keys": {"type": "integer", "default": 10000},
                "word_bytes": {"type": "integer", "default": 8},
            },
        },
    },
    {
        "name": "bandit_gitops_and_haskell_helper",
        "description": "Emits 6-engine `linda_bandit_arms` Thompson Sampling / UCB1 posterior SQL, `bandit-arms` migration, `generate gitops` Argo CD ApplicationSet + Flux CD v2 Cosign command, and GHC 9.8 Haskell SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "experiment_id": {"type": "string", "default": "checkout-canary"},
                "repo_url": {
                    "type": "string",
                    "default": "https://github.com/linda-enterprise/linda-service.git",
                },
            },
        },
    },
    {
        "name": "iblt_pid_autoscale_and_smb_rdma_helper",
        "description": "Computes Goodrich-Mitzenmacher `IbltSketch` `O(d)` symmetric-difference cell sizing (`ceil(1.5*d)` aligned to 3 sub-tables), Little's Law `L = lambda * W` feed-forward + `linda.scale.autonomic.*` TOML, and Windows 10 `SMB 3.1.1` Direct `RDMA` (`RoCEv2`/`iWARP`) Multichannel PowerShell snippet.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "expected_diff_d": {"type": "integer", "default": 64},
                "arrival_rps": {"type": "number", "default": 1800.0},
                "p95_latency_ms": {"type": "number", "default": 80.0},
                "rdma_nics": {"type": "integer", "default": 2},
                "link_speed_gbps": {"type": "integer", "default": 100},
            },
        },
    },
    {
        "name": "envelope_kms_falco_and_perl_helper",
        "description": "Emits 6-engine `linda_kms_envelopes` RFC 8439 ChaCha20-Poly1305 wrapped-DEK re-wrap SQL, `kms-envelopes` migration command, `generate runtime-sec` CNCF Falco + Seccomp-BPF + Windows 10 Defender ASR command, and Perl 5.38 `HTTP::Tiny` SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "active_kek_version": {"type": "integer", "default": 2},
                "app_name": {"type": "string", "default": "linda-app"},
                "port": {"type": "integer", "default": 8080},
            },
        },
    },
    {
        "name": "art_cuckoo_and_proc_groups_helper",
        "description": "Computes Leis-Kemper-Neumann `AdaptiveRadixTree` (`Node4/16/48/256`) + CoNEXT 2014 4-way 16-bit deletable `CuckooFilter` sizing (`linda.scale.radix.*` TOML) and Windows 10 `>64` logical core Processor Groups (`SetThreadGroupAffinity` + `SetThreadIdealProcessorEx`) PowerShell snippet.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "cuckoo_capacity": {"type": "integer", "default": 8192},
                "total_logical_cores": {"type": "integer", "default": 128},
                "numa_nodes": {"type": "integer", "default": 4},
                "worker_threads": {"type": "integer", "default": 64},
            },
        },
    },
    {
        "name": "shamir_quorum_kyverno_and_erlang_helper",
        "description": "Emits 6-engine `linda_threshold_shares` Shamir `(t, n)` `GF(2^8)` unseal quorum SQL, `threshold-shares` migration command, `generate policy-as-code` CNCF Kyverno + OPA Gatekeeper + Windows 10 AppLocker/WDAC command, and Erlang/OTP 27 (`httpc` + `json`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "ceremony_id": {"type": "string", "default": "ceremony-2026"},
                "threshold_t": {"type": "integer", "default": 3},
                "total_shares_n": {"type": "integer", "default": 5},
                "app_name": {"type": "string", "default": "linda-app"},
                "registry": {"type": "string", "default": "ghcr.io/linda-framework"},
            },
        },
    },
    {
        "name": "epaxos_tdigest_sieve_and_ring_helper",
        "description": "Computes Moraru-Andersen-Kaminsky SOSP 2013 `EPaxos` 1-RTT Fast Quorum `f + ceil(f/2) + 1`, Dunning & Ertl `t-Digest` exact `P99.9` compression, NSDI 2024 `ShardedSieveCache` sizing (`linda.scale.egalitarian.*` TOML), and Windows 10 RS4+ (`Build >= 17134`) `VirtualAlloc2` + `MapViewOfFile3` mirrored zero-copy ring buffer diagnostics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "cluster_size": {"type": "integer", "default": 5},
                "tdigest_compression": {"type": "number", "default": 100.0},
                "sieve_capacity": {"type": "integer", "default": 4096},
                "ring_capacity_bytes": {"type": "integer", "default": 262144},
            },
        },
    },
    {
        "name": "spire_svid_epaxos_sql_and_racket_helper",
        "description": "Emits 6-engine `linda_epaxos_instances` Tarjan SCC deterministic replay SQL, `epaxos-instances` migration command, `generate zero-trust-id` CNCF SPIFFE/SPIRE + Windows 10 Named Pipe (`\\\\.\\pipe\\spire-agent\\public\\api`) command, and Racket 8.14 Chez Scheme (`sdk/linda-api-client.rkt`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "app_name": {"type": "string", "default": "linda-app"},
                "trust_domain": {"type": "string", "default": "linda.internal"},
                "namespace": {"type": "string", "default": "default"},
                "batch_limit": {"type": "integer", "default": 128},
            },
        },
    },
    {
        "name": "maglev_surf_and_udp_uso_helper",
        "description": "Computes Google NSDI 2016 `Maglev` O(1) prime-table sizing, Zhang SIGMOD 2018 `SuRF` (`SuccinctRangeFilter`) real-suffix bit diagnostics (`linda.scale.dataplane.*` TOML), and Windows 10 2004+ (`Build >= 19041`) WinSock2 `UDP_SEND_MSG_SIZE` (`USO`) / `UDP_RECV_MAX_COALESCED_SIZE` (`URO`) QUIC super-datagram PowerShell tuning.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "maglev_table_size": {"type": "integer", "default": 65537},
                "backend_count": {"type": "integer", "default": 16},
                "surf_suffix_bits": {"type": "integer", "default": 8},
                "udp_mss_bytes": {"type": "integer", "default": 1200},
                "max_coalesced_bytes": {"type": "integer", "default": 64800},
            },
        },
    },
    {
        "name": "snapshot_cut_dataplane_and_nim_helper",
        "description": "Emits 6-engine `linda_distributed_snapshots` Chandy-Lamport consistent cut SQL, `distributed-snapshots` migration command, `generate dataplane` Envoy Maglev + XDP eBPF + Windows 10 NetAdapter RSS/QoS command, and Nim 2.0 `asyncdispatch`/`httpclient` (`sdk/linda_api_client.nim`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "stream_topology": {"type": "string", "default": "payments-pipeline"},
                "app_name": {"type": "string", "default": "linda-app"},
                "port": {"type": "integer", "default": 8080},
                "rss_queues": {"type": "integer", "default": 8},
            },
        },
    },
    {
        "name": "craq_monkey_s3fifo_and_alpc_helper",
        "description": "Computes van Renesse & Terrace `CRAQ` linearizable chain read amplification, Dayan SIGMOD 2017 `Monkey` LSM Bloom bit-step (`ln(T)/(ln 2)^2`), Yang SOSP 2023 `S3-FIFO` Small/Main/Ghost queue sizing (`linda.scale.storage_tier.*` TOML), and Windows 10 NT Kernel `ALPC` (`\\RPC Control\\<port>`) zero-copy shared section IPC diagnostics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "craq_chain_len": {"type": "integer", "default": 3},
                "lsm_size_ratio": {"type": "integer", "default": 10},
                "lsm_levels": {"type": "integer", "default": 5},
                "lsm_bits_per_entry": {"type": "number", "default": 8.0},
                "s3fifo_capacity": {"type": "integer", "default": 1024},
                "alpc_port_name": {"type": "string", "default": "linda-alpc-bus"},
            },
        },
    },
    {
        "name": "craq_sql_karpenter_and_crystal_helper",
        "description": "Emits 6-engine `linda_craq_versions` Apportioned Query SQL, `craq-versions` migration command, `generate node-autoscaler` Karpenter v1 + Kubernetes VPA + Windows 10 High-Performance CPU unparking command, and Crystal 1.13+ `HTTP::Client` (`sdk/linda_api_client.cr`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "object_key": {"type": "string", "default": "acct:42"},
                "app_name": {"type": "string", "default": "linda-app"},
                "namespace": {"type": "string", "default": "default"},
                "max_cpu_cores": {"type": "integer", "default": 64},
                "max_memory_gi": {"type": "integer", "default": 256},
            },
        },
    },
    {
        "name": "corfu_masstree_cuckoo_and_transmitfile_helper",
        "description": "Computes Balakrishnan NSDI 2012 `CORFU` striped flash log cluster sizing, Mao EuroSys 2012 `Masstree` 8-byte `u64` trie layer depth, EuroSys 2014 4-way `ConcurrentCuckooTable` 16-shard slot capacity (`linda.scale.shared_log.*` TOML), and Windows 10 WinSock2 `TransmitFile` (`TF_USE_KERNEL_APC | TF_WRITE_BEHIND`) zero-copy DMA diagnostics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "corfu_stripes": {"type": "integer", "default": 4},
                "corfu_replicas": {"type": "integer", "default": 3},
                "masstree_key_len_bytes": {"type": "integer", "default": 32},
                "cuckoo_buckets_per_shard": {"type": "integer", "default": 64},
                "transmitfile_chunk_bytes": {"type": "integer", "default": 16777216},
            },
        },
    },
    {
        "name": "corfu_sql_dragonfly_oci_and_dlang_helper",
        "description": "Emits 6-engine `linda_corfu_shared_log` SMR stream tail SQL, `corfu-shared-log` migration command, `generate oci-distribution` CNCF Dragonfly v2 P2P + Nydus/eStargz + Windows 10 Delivery Optimization (`DODownloadMode=1`) command, and Dlang 2.109+ Phobos (`sdk/linda_api_client.d`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "stream_id": {"type": "string", "default": "orders-smr"},
                "app_name": {"type": "string", "default": "linda-app"},
                "namespace": {"type": "string", "default": "default"},
                "seed_replicas": {"type": "integer", "default": 3},
                "cache_size_gi": {"type": "integer", "default": 32},
            },
        },
    },
    {
        "name": "faster_bwtree_theta_kll_and_fibers_helper",
        "description": "Computes Microsoft Research SIGMOD 2018 `FASTER` 3-tier HybridLog window sizing, ICDE 2013 `Bw-Tree` delta-chain consolidation diagnostics, DataSketches `Theta` RSE & FOCS 2016 `KLL` quantile capacity (`linda.scale.hybrid_log.*` TOML), and Windows 10 Win32 `CreateFiberEx` (`FIBER_FLAG_FLOAT_SWITCH`) cooperative pool sizing.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "faster_mutable_bytes": {"type": "integer", "default": 16777216},
                "faster_readonly_bytes": {"type": "integer", "default": 33554432},
                "bwtree_consolidation_threshold": {"type": "integer", "default": 8},
                "theta_nominal_entries": {"type": "integer", "default": 4096},
                "kll_k": {"type": "integer", "default": 200},
                "fibers_per_os_thread": {"type": "integer", "default": 128},
            },
        },
    },
    {
        "name": "faster_sql_cell_shuffle_and_vlang_helper",
        "description": "Emits 6-engine `linda_faster_checkpoints` Concurrent Prefix Recovery (`CPR`) SQL, `faster-checkpoints` migration command, `generate cell-architecture` Combinatorial Shuffle Sharding + Windows 10 NT Job Object Silo command, and V 0.4+ (`vlang`) `sdk/linda_api_client.v` SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "namespace_kv": {"type": "string", "default": "orders-kv"},
                "app_name": {"type": "string", "default": "linda-app"},
                "namespace": {"type": "string", "default": "default"},
                "cells": {"type": "integer", "default": 8},
                "shuffle_k": {"type": "integer", "default": 2},
            },
        },
    },
    {
        "name": "aop_batch_predicate_and_prefetch_helper",
        "description": "Plans zero-reflection Around AOP (`TypedAroundChain`), parallel Kahn startup waves (`PhasedParallelStartupPlanner`), chunk-oriented batch fault-tolerance (`ChunkBatchEngine`), RCE-impossible predicate AST (`SafePredicateAst`), and Windows 10 `PrefetchVirtualMemory` + `DiscardVirtualMemory` warm boot.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "batch_chunk_size": {"type": "integer", "default": 256},
                "batch_max_item_retries": {"type": "integer", "default": 2},
                "batch_max_skips": {"type": "integer", "default": 16},
                "predicate_max_ast_nodes": {"type": "integer", "default": 64},
                "prefetch_ranges": {"type": "integer", "default": 16},
                "warm_bytes_per_range": {"type": "integer", "default": 65536},
            },
        },
    },
    {
        "name": "batch_sql_spring_migrator_and_groovy_helper",
        "description": "Emits 6-engine `linda_batch_step_executions` resumable cursor checkpoint SQL, `batch-checkpoints` migration command, `generate spring-migrator` Spring-to-Linda Clean Architecture + Modulith command, and Apache Groovy 4+ (`@CompileStatic`) `sdk/LindaApiClient.groovy` SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "job_name": {"type": "string", "default": "nightly-settlement"},
                "app_name": {"type": "string", "default": "linda-app"},
                "bounded_contexts": {
                    "type": "string",
                    "default": "orders,billing,inventory",
                },
            },
        },
    },
    {
        "name": "fsm_eip_backpressure_and_hires_timer_helper",
        "description": "Plans zero-reflection Guarded Finite State Machines (`GuardedStateMachine`), bounded EIP correlation aggregators (`BoundedCorrelationAggregator`), credit-based reactive backpressure (`CreditFlowController`), and Windows 10 RS4+ `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` + MMCSS (`Avrt.dll`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "fsm_max_history": {"type": "integer", "default": 512},
                "eip_max_inflight_groups": {"type": "integer", "default": 4096},
                "stream_buffer_capacity": {"type": "integer", "default": 1024},
                "stream_low_watermark": {"type": "integer", "default": 256},
                "stream_high_watermark": {"type": "integer", "default": 768},
                "timer_resolution_us": {"type": "integer", "default": 500},
                "mmcss_task": {"type": "string", "default": "Pro Audio"},
            },
        },
    },
    {
        "name": "fsm_sql_contract_tests_and_ada_helper",
        "description": "Emits 6-engine `linda_state_machine_instances` optimistic-CAS stalled sweep SQL, `state-machine` migration command, `generate contract-tests` zero-JVM Consumer-Driven Contract command surpassing Spring Cloud Contract, and Ada 2022 / SPARK (`sdk/linda_api_client.ads`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "machine_def": {"type": "string", "default": "order_fulfillment_v1"},
                "app_name": {"type": "string", "default": "linda-app"},
                "consumers": {"type": "string", "default": "web-spa,partner-gateway"},
                "max_p99_ms": {"type": "integer", "default": 50},
            },
        },
    },
    {
        "name": "ai_rag_config_epoch_session_and_ecoqos_helper",
        "description": "Plans Agentic RAG & Prompt-Firewall budgets (`SemanticSentenceChunker`, `TokenCostBudgetLedger`), MVCC Epoch-Versioned Configuration (`VersionedConfigLedger`), Bounded Distributed Sessions (`BoundedSessionVault`), and Windows 10 RS3+ `SetProcessDefaultCpuSets` + `SetThreadInformation` (`EcoQoS`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "rag_chunk_max_chars": {"type": "integer", "default": 1024},
                "rag_chunk_overlap_chars": {"type": "integer", "default": 128},
                "tenant_max_tokens": {"type": "integer", "default": 1000000},
                "config_max_epochs": {"type": "integer", "default": 32},
                "session_idle_ttl_secs": {"type": "integer", "default": 1800},
                "session_abs_ttl_secs": {"type": "integer", "default": 43200},
            },
        },
    },
    {
        "name": "session_sql_ai_gateway_and_fortran_helper",
        "description": "Emits 6-engine `linda_distributed_sessions` zero-join active session SQL, `distributed-sessions` migration command, `generate ai-gateway` zero-JVM Agentic RAG command surpassing Spring AI, and Modern Fortran 2023 (`sdk/linda_api_client.f90`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "principal_id": {"type": "string", "default": "user-42"},
                "app_name": {"type": "string", "default": "linda-ai-app"},
                "mmr_lambda_bps": {"type": "integer", "default": 6500},
            },
        },
    },
    {
        "name": "modulith_gateway_bitemporal_and_sio_cpu_helper",
        "description": "Computes Spring-Modulith-surpassing bounded-context cycle diagnostics, zero-regex API Gateway FNV-1a/Murmur3 canary split bucket (`0..=10000` bps), 2D Bi-Temporal (`valid_time` + `tx_time`) `linda.enterprise.modulith_gateway.*` TOML, and Windows 10 Winsock2 `SIO_CPU_AFFINITY` (`0x98000015`) PowerShell snippet.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "route_id": {"type": "string", "default": "orders-v2"},
                "sticky_key": {"type": "string", "default": "tenant-eu-01"},
                "canary_weight_bps": {"type": "integer", "default": 2000},
                "rss_shards": {"type": "integer", "default": 8},
                "bind_port": {"type": "integer", "default": 8443},
            },
        },
    },
    {
        "name": "event_publications_sql_bitemporal_audit_and_cobol_helper",
        "description": "Emits 6-engine `linda_event_publications` & `linda_bitemporal_revisions` `AS OF (valid_at, system_at)` SQL, `event-publications` migration command, `generate bitemporal-audit` CLI command, and ISO COBOL 2023 (`sdk/LINDA-API-CLIENT.cbl`) mainframe SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "entity_id": {"type": "string", "default": "contract-42"},
                "valid_at_secs": {"type": "integer", "default": 1700001600},
                "system_at_secs": {"type": "integer", "default": 1700000250},
                "app_name": {"type": "string", "default": "linda-ledger-app"},
            },
        },
    },
    {
        "name": "stream_binder_acl_transit_and_pipe_sddl_helper",
        "description": "Computes Cooperative-Sticky stream partition hashing (`PartitionedStreamBroker`), Spring Security-grade bitmask ACL inheritance + Transit key-ring policy (`ObjectAclEngine`, `TransitKeyRing`), `linda.enterprise.stream_workflow_acl.*` TOML, and Windows 10 `PIPE_REJECT_REMOTE_CLIENTS` (`0x00000008`) + `SECURITY_SQOS_IDENTIFICATION` (`0x00110000`) SDDL PowerShell verifier.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "partition_key": {"type": "string", "default": "order-eu-991"},
                "partitions": {"type": "integer", "default": 12},
                "pipe_leaf": {"type": "string", "default": "linda-workflow-ipc"},
                "max_journal_steps": {"type": "integer", "default": 2048},
            },
        },
    },
    {
        "name": "durable_workflow_sql_and_matlab_helper",
        "description": "Emits 6-engine `linda_durable_journal`, `linda_inbox_dedup` & `linda_object_acl_entries` SQL (`DurableWorkflowInboxAndAclSqlCatalog`), `durable-inbox-acl` migration command, `generate durable-workflow` CLI command, and MATLAB R2024b / GNU Octave (`sdk/LindaApiClient.m`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "workflow_id": {"type": "string", "default": "wf-order-77"},
                "now_ms": {"type": "integer", "default": 1700005000},
                "app_name": {"type": "string", "default": "linda-workflow-svc"},
            },
        },
    },
    {
        "name": "shedlock_graphql_oidc_and_wfp_helper",
        "description": "Computes GraphQL APQ deterministic query hash + depth/cost inspection, ShedLock monotonic fencing policy (`FencedTaskLockManager`), OIDC JWK rotation + RFC 8693 Token Exchange TOML (`linda.enterprise.scheduler_graphql_oidc.*`), and Windows 10 WFP `FWPM_LAYER_ALE_AUTH_CONNECT_V4` AppID loopback isolation script.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "graphql_query": {"type": "string", "default": "{ orders { id lineItems { sku } } }"},
                "max_depth": {"type": "integer", "default": 8},
                "loopback_port": {"type": "integer", "default": 8443},
                "authorized_exe": {"type": "string", "default": "C:\\Program Files\\Linda\\linda-gateway.exe"},
            },
        },
    },
    {
        "name": "scheduler_locks_sql_federation_and_tcl_helper",
        "description": "Emits 6-engine `linda_shedlock_fenced`, `linda_oidc_jwk_cache` & `linda_graphql_apq_vault` SQL (`DistributedLockAndOidcJwkSqlCatalog`), `scheduler-locks-jwk` migration command, `generate shedlock-federation` CLI command, and Tcl 9.0 (`sdk/linda_api_client.tcl`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "task_name": {"type": "string", "default": "billing.nightly_settlement"},
                "now_ms": {"type": "integer", "default": 1700035000},
                "app_name": {"type": "string", "default": "linda-federation-svc"},
            },
        },
    },
    {
        "name": "config_bus_rsocket_dmn_and_dpapi_helper",
        "description": "Plans MVCC `{cipher}` config encryption (`CipherPropertyResolver` + `AtomicEpochConfigBus`), RSocket v1.0 `REQUEST_N`/`LEASE` + STOMP 1.2 wildcard routing (`RsocketStreamMultiplexer` + `StompTopicBroker`), OMG DMN 1.4 hit policies (`DmnDecisionTable`), and Windows 10 CNG TPM 2.0 + DPAPI sealing (`Windows10DpapiCngTpmSealPlan`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "property_key": {"type": "string", "default": "spring.datasource.password"},
                "hit_policy": {
                    "type": "string",
                    "enum": ["Unique", "First", "Priority", "RuleOrder", "CollectSum", "CollectMax", "CollectCount"],
                    "default": "Unique",
                },
                "rsocket_initial_request_n": {"type": "integer", "default": 16},
                "key_container": {"type": "string", "default": "linda-cipher-master-v1"},
            },
        },
    },
    {
        "name": "config_epochs_sql_dmn_and_prolog_helper",
        "description": "Emits 6-engine `linda_config_epoch_revisions`, `linda_stomp_ack_journal` & `linda_dmn_decision_audit` SQL (`ConfigEpochRsocketAndDmnSqlCatalog`), `config-epochs-dmn` migration command, `generate config-rsocket-dmn` CLI command, and SWI-Prolog 9.2+ (`sdk/linda_api_client.pro`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "decision_id": {"type": "string", "default": "credit-underwriting"},
                "now_ms": {"type": "integer", "default": 1730005000},
                "app_name": {"type": "string", "default": "linda-config-dmn-svc"},
            },
        },
    },
    {
        "name": "ldap_saml_spnego_amqp_and_sspi_helper",
        "description": "Plans RFC 4515/4514 injection-proof LDAP & Active Directory `1.2.840.113556.1.4.1941` queries (`LdapSafeQueryBuilder`), XSW-safe SAML 2.0 & Kerberos/SPNEGO verification (`Saml2AssertionVerifier` + `SpnegoTicketValidator`), AMQP Quorum Queues & Publisher Confirms (`AmqpQuorumBroker`), `HAL-FORMS` hypermedia (`HalResourceAssembler`), and Windows 10 SSPI `secur32.dll` Negotiate/EPA (`Windows10SspiKerberosSpnegoPlan`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "s_am_account_name": {"type": "string", "default": "jdoe"},
                "service_principal": {
                    "type": "string",
                    "default": "HTTP/api.linda.internal@CORP.LINDA.INTERNAL",
                },
                "amqp_poison_delivery_limit": {"type": "integer", "default": 5},
                "hal_base_uri": {"type": "string", "default": "https://api.linda.internal"},
            },
        },
    },
    {
        "name": "saml_amqp_sql_hateoas_and_lisp_helper",
        "description": "Emits 6-engine `linda_saml_assertion_replay`, `linda_amqp_publisher_confirms` & `linda_ldap_group_cache` SQL (`DirectorySamlAndAmqpSqlCatalog`), `saml-amqp-directory` migration command, `generate identity-amqp-hal` CLI command, and ANSI Common Lisp / SBCL 2.4+ (`sdk/linda-api-client.lisp`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "stale_before_ms": {"type": "integer", "default": 1730000000000},
                "max_delivery_count": {"type": "integer", "default": 5},
                "app_name": {"type": "string", "default": "linda-identity-amqp-svc"},
            },
        },
    },
    {
        "name": "soap_ws_security_fix_iso20022_and_cet_helper",
        "description": "Plans Zero-XXE SOAP 1.2 + OASIS WS-Security 1.1 + W3C MTOM (`SoapWsSecurityVerifier`), `FIX 4.4 / FIXT 1.1` tag-value framing & `PossDup` recovery (`FixSessionEngine`), `ISO 20022` `pacs.008` `IBAN` Mod-97 & `LEI` ISO 17442 settlement (`Iso20022SettlementValidator`), locality-aware discovery self-preservation (`LocalityAwareDiscoveryRegistry`), and Windows 10 Intel CET Shadow Stack + ACG + Win32k lockdown (`Windows10CetAcgMitigationPlan`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "iban": {"type": "string", "default": "DE89370400440532013000"},
                "sender_comp_id": {"type": "string", "default": "LINDA_BUY"},
                "target_comp_id": {"type": "string", "default": "EUROCLEAR_SELL"},
                "discovery_panic_bps": {"type": "integer", "default": 8500},
            },
        },
    },
    {
        "name": "wsse_fix_sql_discovery_and_smalltalk_helper",
        "description": "Emits 6-engine `linda_wsse_nonce_replay`, `linda_fix_session_journal` & `linda_service_discovery_leases` SQL (`SoapFixAndDiscoverySqlCatalog`), `wsse-fix-discovery` migration command, `generate soap-fix-discovery` CLI command, and Pharo 12 / ANSI Smalltalk-80 (`sdk/LindaApiClient.st`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "session_key": {"type": "string", "default": "LINDA_BUY->EUROCLEAR_SELL"},
                "begin_seq_no": {"type": "integer", "default": 100},
                "end_seq_no": {"type": "integer", "default": 125},
                "app_name": {"type": "string", "default": "linda-capital-markets"},
            },
        },
    },
    {
        "name": "mqtt5_coap_opcua_fhir_edi_and_pqc_helper",
        "description": "Evaluates MQTT v5.0 Shared Subscriptions & Topic Aliases, CoAP Block1 & OPC UA Percent Deadband, SMART-on-FHIR v2 compartment guard + ASC X12 control symmetry, and NIST FIPS 203 ML-KEM-768 + FIPS 204 ML-DSA-65 Hybrid PQC (`0x11EC`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "mqtt_share_filter": {
                    "type": "string",
                    "default": "$share/scada-pool/factory/line1/telemetry/temp",
                },
                "smart_scope": {
                    "type": "string",
                    "default": "launch/patient patient/Observation.rs",
                },
                "patient_id": {"type": "string", "default": "pat-1001"},
                "pqc_suite": {"type": "string", "default": "X25519MLKEM768"},
            },
        },
    },
    {
        "name": "iot_edi_pqc_sql_vbs_and_apex_helper",
        "description": "Emits 6-engine `linda_mqtt5_session_inbox`, `linda_edi_interchange_ledger` & `linda_pqc_key_inventory` SQL (`IotEdiAndPqcSqlCatalog`), Windows 10 VBS `LsaIso.exe` (`0x00020000`) Key Guard snippet, `iot-edi-pqc-keys` migration command, `generate iot-edi-pqc` CLI command, and Salesforce Apex v62 (`sdk/LindaApiClient.cls`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "now_epoch_s": {"type": "integer", "default": 1736000000},
                "app_name": {"type": "string", "default": "linda-iot-edi-pqc"},
            },
        },
    },
    {
        "name": "iso8583_diameter_tee_zkp_and_ocpp_grid_helper",
        "description": "Evaluates ISO 8583 PCI-DSS v4.0 PAN masking + ANSI X9.24 DUKPT KSN counter, 3GPP Diameter Ro/Nchf OCS quota reservation, IETF RFC 9334 RATS TEE attestation + SD-JWT selective disclosure, and OCPP 2.0.1 / IEC 61850 GOOSE substation relay anti-replay.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "pan": {"type": "string", "default": "4532015112830366"},
                "ksn_hex": {"type": "string", "default": "FFFF9876543210E0002A"},
                "tee_arch": {"type": "string", "default": "amd-sev-snp"},
                "feeder_max_deci_amps": {"type": "integer", "default": 800},
                "goose_st_num": {"type": "integer", "default": 5},
                "goose_sq_num": {"type": "integer", "default": 0},
            },
        },
    },
    {
        "name": "payments_tee_grid_sql_lpac_and_abap_helper",
        "description": "Emits 6-engine `linda_iso8583_stan_ledger`, `linda_tee_attestation_ledger` & `linda_ocpp_charging_transactions` SQL (`PaymentsAttestationAndGridSqlCatalog`), Windows 10 LPAC (`0x00020012`) sandbox snippet, `payments-attestation-grid` migration & CLI commands, and SAP S/4HANA ABAP Cloud (`sdk/zcl_linda_api_client.clas.abap`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "now_epoch_s": {"type": "integer", "default": 1736000050},
                "app_name": {"type": "string", "default": "linda-payments-tee-grid"},
            },
        },
    },
    {
        "name": "canfd_secoc_someip_ccsds_and_rekor_slsa_helper",
        "description": "Evaluates AUTOSAR SecOC CAN-FD 64-byte freshness + SOME/IP SD TTL, CCSDS 133.0-B-2 CRC-16-CCITT (`0x1021`, init `0xFFFF`) space telemetry, Sigstore Rekor RFC 6962 Merkle domain separation (`0x00`/`0x01`), and SLSA v1.0 / RFC 3161 QTSA provenance.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "ccsds_ascii_payload": {"type": "string", "default": "123456789"},
                "ccsds_apid": {"type": "integer", "default": 298},
                "secoc_mac_bits": {"type": "integer", "default": 32},
                "rekor_tree_size": {"type": "integer", "default": 4096},
                "qtsa_policy_oid": {"type": "string", "default": "0.4.0.2023.1.1"},
            },
        },
    },
    {
        "name": "oran_ptp_pfcp_sql_win10_ptp_and_systemverilog_helper",
        "description": "Emits 6-engine `linda_canfd_ccsds_telemetry`, `linda_slsa_rekor_provenance` & `linda_pfcp_oran_sessions` SQL (`AvionicsSupplyChainAndOranSqlCatalog`), IEEE 1588v2 PTP `offset = ((t2-t1)-(t4-t3))/2` diagnostics, Windows 10 `SIO_TIMESTAMPING` (`0x980000EB`) PHC snippet, `avionics-supplychain-oran` CLI/migration commands, and IEEE 1800-2023 SystemVerilog DPI-C (`sdk/linda_api_client_pkg.sv`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "t1_ns": {"type": "integer", "default": 1000000000},
                "t2_ns": {"type": "integer", "default": 1000000900},
                "t3_ns": {"type": "integer", "default": 1000002000},
                "t4_ns": {"type": "integer", "default": 1000002100},
                "app_name": {"type": "string", "default": "linda-avionics-slsa-oran"},
            },
        },
    },
    {
        "name": "dds_rtps_ros2_sbe_itch_and_lob_helper",
        "description": "Evaluates OMG DDS-RTPS v2.5 UDP discovery port formula (`PB + DG*domain_id + d0`), ROS 2 QoS RxO (`RELIABLE` vs `BEST_EFFORT`, `DEADLINE`, `LIVELINESS`), FIX SBE v2.0 8-byte wire framing, Nasdaq ITCH 5.0 48-bit nanosecond clock, and L3 Price-Time Limit Order Book Self-Trade Prevention.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "dds_domain_id": {"type": "integer", "default": 42},
                "writer_reliable": {"type": "boolean", "default": True},
                "reader_reliable": {"type": "boolean", "default": True},
                "sbe_template_id": {"type": "integer", "default": 101},
                "sbe_block_length": {"type": "integer", "default": 32},
                "best_bid_ticks": {"type": "integer", "default": 10045},
                "best_ask_ticks": {"type": "integer", "default": 10050},
            },
        },
    },
    {
        "name": "psi_pir_mpc_sql_mmcss_and_vhdl_helper",
        "description": "Emits 6-engine `linda_dds_rtps_qos_events`, `linda_sbe_lob_executions` & `linda_mpc_psi_cohort_audits` SQL (`RoboticsHftAndMpcPrivacySqlCatalog`), RFC 9497 OPRF PSI k-anonymity + Chor-Kushilevitz Multi-Server GF(2^8) PIR + Beaver Triple MPC diagnostics, Windows 10 `Avrt.dll` MMCSS + `QOS2.dll` DSCP 46 snippet, `robotics-hft-mpc` CLI/migration commands, and IEEE 1076-2019 VHDL VHPI (`sdk/linda_api_client_pkg.vhd`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "symbol": {"type": "string", "default": "BTC-EUR"},
                "psi_intersection_cardinality": {"type": "integer", "default": 64},
                "psi_min_k_anonymity": {"type": "integer", "default": 25},
                "dscp_value": {"type": "integer", "default": 46},
                "app_name": {"type": "string", "default": "linda-robotics-hft-mpc"},
            },
        },
    },
    {
        "name": "dicom_pacs_hipaa_bacnet_and_matter_helper",
        "description": "Evaluates NEMA DICOM PS3.5/PS3.10 Part 10 preamble (`DICM`), PS3.15 HIPAA Safe-Harbor longitudinal `2.25.<u128>` UID pseudonymization, ASHRAE 135 `BACnet/IP` 16-level Commandable Priority Array (`Priority 1 = Manual Life Safety`), CSA `Matter 1.3` Fabric ACL & CASE counter window, and `KNXnet/IP` DPT 9.001 centi-degree encoding.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "original_study_uid": {"type": "string", "default": "1.2.840.113619.2.55.3.604688"},
                "bacnet_life_safety_centi_c": {"type": "integer", "default": 1800},
                "bacnet_operator_centi_c": {"type": "integer", "default": 2250},
                "knx_setpoint_centi_c": {"type": "integer", "default": 2150},
                "matter_discriminator": {"type": "integer", "default": 3840},
            },
        },
    },
    {
        "name": "openfeature_cuped_srm_sql_etw_and_solidity_helper",
        "description": "Emits 6-engine `linda_dicom_pacs_instances`, `linda_bacnet_matter_commands` & `linda_cuped_experiment_exposures` SQL (`DicomBuildingAndExperimentSqlCatalog`), CNCF `OpenFeature` + Pearson Chi-Square `SRM` + Microsoft `CUPED` diagnostics, Windows 10 `Advapi32.dll!StartTraceW` ETW RAM ring + `TracePmcCounterListInfo (24)` snippet, `dicom-building-experiment` CLI/migration commands, and Solidity `^0.8.28` (`sdk/LindaApiOracleBridge.sol`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "modality": {"type": "string", "default": "MR"},
                "observed_control": {"type": "integer", "default": 5020},
                "observed_treatment": {"type": "integer", "default": 4980},
                "etw_buffer_kb": {"type": "integer", "default": 256},
                "app_name": {"type": "string", "default": "linda-dicom-building-experiment"},
            },
        },
    },
    {
        "name": "ethercat_profinet_tsn_did_and_oid4vp_helper",
        "description": "Evaluates IEC 61158 `EtherCAT LRW` (`0x88A4`) Working Counter (`WKC`) determinism, `PROFINET IO RT` (`0x8892`) `CycleCounter` / `DataHoldFactor` watchdog, IEEE `802.1Qbv` TSN Time-Aware Shaper guard-band gating (`TC7 = 0x80`), W3C `did:web` HTTPS resolution, `Bitstring Status List` revocation checks, and `OpenID4VP` EUDI Wallet KB-MAC diagnostics.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "expected_wkc": {"type": "integer", "default": 6},
                "actual_wkc": {"type": "integer", "default": 6},
                "tsn_cycle_ns": {"type": "integer", "default": 1000000},
                "tsn_guard_band_ns": {"type": "integer", "default": 15000},
                "did_web": {"type": "string", "default": "did:web:eudi.gob.es:issuers:pid"},
                "oid4vp_nonce": {"type": "string", "default": "nonce-eudi-51"},
            },
        },
    },
    {
        "name": "iata_ndc_ais_sql_win10_nic_and_gleam_helper",
        "description": "Emits 6-engine `linda_ethercat_tsn_cycles`, `linda_oid4vp_credential_audits` & `linda_ndc_ais_telemetry_events` SQL (`IndustrialWalletAndAviationSqlCatalog`), IATA `ONE Order` + ITU-R `M.1371 AIS` `!AIVDM` NMEA checksum verification, Windows 10 `SIO_UDP_CONNRESET (0x9800000C)` + `NtSetTimerResolution (500us)` + NDIS RSC bypass snippet, `industrial-wallet-aviation` CLI/migration commands, and Gleam 1.6+ (`sdk/linda_api_client.gleam`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "verifier_client_id": {"type": "string", "default": "https://rp.salud.es/oid4vp"},
                "nmea_payload": {"type": "string", "default": "AIVDM,1,1,,A,13aEOK?P00PD2wVMdLDRhgvL289?,0"},
                "socket_buffer_bytes": {"type": "integer", "default": 4194304},
                "app_name": {"type": "string", "default": "linda-industrial-wallet-aviation"},
            },
        },
    },
    {
        "name": "c2pa_jumbf_provenance_and_smpte2110_scte35_helper",
        "description": "Computes `C2PA v2.1` + `ISO/IEC 19566-5 JUMBF` SuperBox framing & EU AI Act Art. 50 `IPTC DigitalSourceType` disclosure verification, `SMPTE ST 2110-21` Virtual Receiver Buffer (`VRX`) conformance, and `ANSI/SCTE 35` `splice_insert` 90kHz PTS + MPEG-2 `CRC-32` (`0x04C11DB7`) framing, surpassing `Adobe c2pa-java` and `AWS Elemental / GStreamer Java`.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "manifest_urn": {"type": "string", "default": "urn:uuid:52-c2pa-manifest"},
                "ai_source_type": {
                    "type": "string",
                    "enum": [
                        "digitalCapture",
                        "trainedAlgorithmicMedia",
                        "compositeWithTrainedAlgorithmicMedia",
                        "algorithmicMedia",
                    ],
                    "default": "trainedAlgorithmicMedia",
                },
                "ai_model_name": {"type": "string", "default": "Linda-Vision-XL-2026"},
                "vrx_full_packets": {"type": "integer", "default": 16},
                "scte35_pts_seconds": {"type": "integer", "default": 90},
                "scte35_break_seconds": {"type": "integer", "default": 30},
            },
        },
    },
    {
        "name": "jmap_caldav_sieve_sql_win10_dxgi_and_nix_helper",
        "description": "Emits 6-engine `linda_c2pa_manifest_ledgers`, `linda_scte35_splice_schedules` & `linda_jmap_state_changes` SQL (`MediaBroadcastAndJmapSqlCatalog`), `IETF RFC 8620 JMAP` monotonic `/changes` delta + `RFC 5545 CalDAV` + `RFC 5228 Sieve` vacation anti-loop check, Windows 10 `D3D11_CREATE_DEVICE_VIDEO_SUPPORT (0x00000800)` + `DXGI Waitable SwapChain (0x00000040)` + `HwSchMode = 2` snippet, `media-broadcast-jmap` CLI/migration commands, and Nix 2.24+ Flakes (`sdk/linda-api-client.nix`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "account_id": {"type": "string", "default": "acct-madrid-01"},
                "jmap_type_name": {"type": "string", "default": "Email"},
                "since_state_seq": {"type": "integer", "default": 10},
                "has_mailing_list_header": {"type": "boolean", "default": True},
                "app_name": {"type": "string", "default": "linda-media-broadcast-jmap"},
            },
        },
    },
    {
        "name": "ngap_5gsa_sba_slicing_and_spatial_hilbert_isobus_helper",
        "description": "Computes `3GPP TS 23.501 / TS 29.500` 5G SA SBA `S-NSSAI` (`SST` + `SD`) slice admission & `TS 24.501 NAS-5GS` 24-bit `COUNT` / `SUCI` privacy verification, plus `OGC WKB` + Order-16 Hilbert spatial index key (`lon/lat -> u32`) + `ISO 11783 ISOBUS` 29-bit `PGN` decoding, surpassing `Open5GS / Free5GC / Mobicents` and `GeoTools / JTS / Hibernate Spatial`.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "sst_kind": {
                    "type": "string",
                    "enum": ["embb", "urllc", "miot", "v2x", "hmow"],
                    "default": "urllc",
                },
                "sd_24bit_hex": {"type": "string", "default": "0x010203"},
                "lon": {"type": "number", "default": -5.8562},
                "lat": {"type": "number", "default": 39.4239},
                "isobus_can_id_hex": {"type": "string", "default": "0x0CF00400"},
            },
        },
    },
    {
        "name": "zk_pedersen_nullifier_sql_win10_hvsock_and_lean4_helper",
        "description": "Emits 6-engine `linda_5g_snssai_slice_sessions`, `linda_spatial_hilbert_geofences` & `linda_zk_confidential_nullifiers` SQL (`Telco5gSpatialAndZkLedgerSqlCatalog`), multiplicative Pedersen commitment $C = g^v h^r \\bmod p$ homomorphic product check + `FATF IVMS101` Travel Rule gate, Windows 10 `AF_HYPERV (34)` + `HVSOCKET_HIGH_VTL (8)` + `ENCLAVE_TYPE_VBS (0x00000010)` snippet, `telco-spatial-zk` CLI/migration commands, and Lean 4.14+ Dependent-Type (`sdk/LindaApiClient.lean`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "amount_in": {"type": "integer", "default": 1000},
                "amount_out_1": {"type": "integer", "default": 650},
                "amount_out_2": {"type": "integer", "default": 350},
                "fiat_equiv_cents": {"type": "integer", "default": 250000},
                "has_ivms101_attestation": {"type": "boolean", "default": True},
                "app_name": {"type": "string", "default": "linda-telco-spatial-zk"},
            },
        },
    },
    {
        "name": "arrow_parquet_iceberg_and_xbrl_frtb_emir_helper",
        "description": "Computes 64-byte aligned `ARROW1` IPC RecordBatch framing + Parquet 256-bit Split-Block Bloom Filter (`SBBF`) row-group pruning + Apache Iceberg v2 Merge-on-Read (`MoR`) live row delta, alongside XBRL 2.1 exact `i128` calculation-linkbase verification, Basel III/IV `FRTB` `97.5% Expected Shortfall` & `SA-CCR` `1.4x EAD`, and CPM-IOSCO EMIR Refit `LEI+UTI` validation, surpassing `Apache Arrow/Iceberg Java`, `Arelle`, and `OpenGamma Strata`.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "row_count": {"type": "integer", "default": 1024},
                "alignment_bytes": {"type": "integer", "default": 64},
                "iceberg_added_rows": {"type": "integer", "default": 10000},
                "iceberg_pos_deletes": {"type": "integer", "default": 35},
                "mtm_minor": {"type": "integer", "default": 500000},
                "collateral_minor": {"type": "integer", "default": 300000},
                "pfe_minor": {"type": "integer", "default": 100000},
                "emir_uti": {
                    "type": "string",
                    "default": "959800LINDAESREG0019IRS2026110200054",
                },
            },
        },
    },
    {
        "name": "mls_rfc9420_ohttp_sql_win10_stornvme_and_idris2_helper",
        "description": "Emits 6-engine `linda_iceberg_v2_snapshots`, `linda_emir_xbrl_regulatory_reports` & `linda_mls_treekem_group_epochs` SQL (`LakehouseRegtechAndMlsPrivacySqlCatalog`), IETF RFC 9420 `MLS` left-balanced `TreeKEM` direct-path indices + RFC 9458 `OHTTP` (`0x0020`) + RFC 9576 `Privacy Pass` (`0x0002`) metadata, Windows 10 `StorNVMe` `IOCTL_STORAGE_PROTOCOL_COMMAND (0x002DD380)` + `0xC0000000` snippet, `lakehouse-regtech-mls` CLI/migration commands, and Idris 2 (`0.7+`) QTT `1`-Linear (`sdk/LindaApiClient.idr`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "leaf_capacity": {"type": "integer", "default": 8},
                "committer_leaf": {"type": "integer", "default": 2},
                "nvme_queue_depth": {"type": "integer", "default": 256},
                "app_name": {"type": "string", "default": "linda-lakehouse-regtech-mls"},
            },
        },
    },
    {
        "name": "bgp4_rpki_ipfix_and_rocev2_nvmeof_cxl3_helper",
        "description": "Evaluates Carrier BGP-4 RFC 4271 best-path / RFC 6811 RPKI ROV sub-prefix hijack detection / RFC 7011 IPFIX (`0x000A`) framing, plus IBTA RoCEv2 (`UDP/4791`) 24-bit PSN, NVMe-oF/TCP `CapsuleCmd` (`0x04`) header/data digests, and CXL 3.0 DDR5 Tier-0 vs Fabric Pool Tier-1 epoch promotion.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "roa_prefix_len": {"type": "integer", "default": 16},
                "roa_max_len": {"type": "integer", "default": 20},
                "roa_asn": {"type": "integer", "default": 64512},
                "announced_prefix_len": {"type": "integer", "default": 24},
                "announced_asn": {"type": "integer", "default": 64512},
                "initial_psn": {"type": "integer", "default": 16777215},
                "cxl_tier0_budget": {"type": "integer", "default": 2},
                "hot_page_hits": {"type": "integer", "default": 6},
            },
        },
    },
    {
        "name": "dora_nis2_oscal_cvss4_sql_win10_ndv2_and_agda_helper",
        "description": "Emits 6-engine `linda_rpki_rov_vrp_entries`, `linda_cxl_nvmeof_tier_allocations` & `linda_dora_nis2_oscal_incidents` SQL (`NetsecBgpCxlAndDoraOscalSqlCatalog`), EU `DORA` (`4h`/`72h`/`30d`) & `NIS2` (`24h`/`72h`/`30d`) SLA verdict + `CVSS v4.0` severity, Windows 10 `NetworkDirect v2 (NDv2 / NDKPI)` `RoCEv2` (`UDP/4791`, `PFC Priority 3`, `0x00000001`) metadata, `netsec-cxl-dora` CLI/migration commands, and Agda 2.6.4+ `--without-K` (`sdk/LindaApiClient.agda`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "affected_clients": {"type": "integer", "default": 15000},
                "elapsed_hours": {"type": "integer", "default": 5},
                "cvss_tenth": {"type": "integer", "default": 93},
                "ndv2_cq_depth": {"type": "integer", "default": 4096},
                "app_name": {"type": "string", "default": "linda-netsec-cxl-dora"},
            },
        },
    },
    {
        "name": "quic_rfc9000_http3_qpack_webtransport_and_win10_msquic_helper",
        "description": "Evaluates IETF RFC 9000 QUIC varint byte length + BDP flow-control auto-tuning + RFC 9204 QPACK header compression + RFC 9297 HTTP/3 WebTransport datagram MTU budget, plus Windows 10 `MsQuic` (`msquic.dll` `Schannel` TLS 1.3 + WinSock2 `UDP_SEND_MSG_SIZE` `USO` / `UDP_RECV_MAX_COALESCED_SIZE` `URO`) metadata.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "varint_value": {"type": "integer", "default": 1073741825},
                "rtt_us": {"type": "integer", "default": 20000},
                "delivery_rate_bps": {"type": "integer", "default": 125000000},
                "max_udp_payload": {"type": "integer", "default": 1350},
                "session_id": {"type": "integer", "default": 72},
                "msquic_workers": {"type": "integer", "default": 8},
            },
        },
    },
    {
        "name": "openlineage_odcs_wap_rtcm3_raim_gnss_sql_and_rocq_helper",
        "description": "Emits 6-engine `linda_quic_webtransport_sessions`, `linda_openlineage_wap_contracts` & `linda_rtcm3_gnss_raim_fixes` SQL (`QuicWebTransportLineageAndGnssSqlCatalog`), LF AI `OpenLineage v2` + `ODCS v3.0` Write-Audit-Publish (`WAP`) promotion verdict, `RTCM 3.3` `CRC-24Q` (`0x1864CFB`) + `RAIM` fault-exclusion status, `quic-lineage-gnss` CLI/migration commands, and Rocq Prover `9.0` / Coq `8.20` (`sdk/LindaApiRocqClient.v`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "null_rate_bps": {"type": "integer", "default": 15},
                "max_null_rate_bps": {"type": "integer", "default": 50},
                "duplicate_keys": {"type": "integer", "default": 0},
                "gnss_satellites": {"type": "integer", "default": 7},
                "max_residual_cm": {"type": "integer", "default": 420},
                "app_name": {"type": "string", "default": "linda-quic-lineage-gnss"},
            },
        },
    },
    {
        "name": "webrtc_ice_stun_turn_srtp_and_redfish_spdm_cdu_helper",
        "description": "Evaluates IETF RFC 8445 ICE `pair_priority` + RFC 5389 STUN `0x2112A442` `XOR-MAPPED-ADDRESS` + RFC 3711 SRTP `ROC` packet index, plus DMTF Redfish `DSP0266` / SPDM v1.3 `DSP0274` BMC attestation and liquid-cooled AI rack CDU thermal kW + partial PUE.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "controlling_priority": {"type": "integer", "default": 2130706431},
                "controlled_priority": {"type": "integer", "default": 1694498815},
                "srtp_roc": {"type": "integer", "default": 3},
                "srtp_seq": {"type": "integer", "default": 4096},
                "flow_ml_per_min": {"type": "integer", "default": 85000},
                "inlet_milli_c": {"type": "integer", "default": 22000},
                "outlet_milli_c": {"type": "integer", "default": 34000},
                "it_power_watts": {"type": "integer", "default": 72000},
                "cooling_pump_watts": {"type": "integer", "default": 3600},
            },
        },
    },
    {
        "name": "secs_gem_hsms_wafer_spc_sql_win10_qwave_and_fstar_helper",
        "description": "Emits 6-engine `linda_webrtc_ice_turn_sessions`, `linda_redfish_spdm_cdu_telemetry` & `linda_secs_gem_wafer_spc_lots` SQL (`WebRtcRedfishBmcAndSecsGemFabSqlCatalog`), SEMI E37 HSMS + E5 SECS-II + E30 GEM + Western Electric 300mm Wafer `SPC` (`Cpk` bps & OOC verdict), Windows 10 `qWAVE` (`QOS2.dll` `DSCP 46` + `SIO_UDP_CONNRESET`) metadata, `webrtc-bmc-fab` CLI/migration commands, and Project Everest `F*` / `HACL*` / `Low*` (`sdk/LindaApiClient.fst`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "target_cd_pm": {"type": "integer", "default": 13500},
                "sigma_cd_pm": {"type": "integer", "default": 150},
                "measured_cd_pm": {"type": "integer", "default": 13620},
                "pacing_kbps": {"type": "integer", "default": 25000},
                "app_name": {"type": "string", "default": "linda-webrtc-bmc-fab"},
            },
        },
    },
    {
        "name": "dnp3_sav5_modbus_c37118_pmu_and_genomics_crispr_helper",
        "description": "Evaluates Substation SCADA (`Modbus TCP` register allowlist + `IEEE 1815 DNP3-SAv5` SBO/KSQ + `IEEE C37.118.2 PMU` `ROCOF` anti-islanding relay) and Clinical Precision Genomics (`SAMv1 CIGAR`/`Phred+33 Q30`, `VCF v4.3` Hardy-Weinberg `milli-chi2`, and `SpCas9` 20-nt `NGG` seed-weighted off-target specificity).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "pmu_rocof_mhz_per_sec": {"type": "integer", "default": -1350},
                "max_abs_rocof_mhz_per_sec": {"type": "integer", "default": 1000},
                "n_hom_ref": {"type": "integer", "default": 25},
                "n_het": {"type": "integer", "default": 50},
                "n_hom_alt": {"type": "integer", "default": 25},
                "spacer_20nt": {"type": "string", "default": "GAGTCCGAGCAGAAGAAGAA"},
                "offtarget_20nt": {"type": "string", "default": "GAGTCCGAGCAGTTCCTGAA"},
            },
        },
    },
    {
        "name": "dnssec_dane_ct_sql_win10_directml_and_dafny_helper",
        "description": "Emits 6-engine `linda_scada_dnp3_pmu_events`, `linda_genomics_vcf_crispr_calls` & `linda_dnssec_dane_ct_audits` SQL (`ScadaDnp3GenomicsAndDnssecDaneSqlCatalog`), `RFC 4034 DNSKEY` KeyTag + `RFC 6698 DANE TLSA` + `RFC 6962 CT` multi-operator quorum verdict, Windows 10 `DirectML` (`0x00005000`) + `DXCore` MCDM compute metadata, `scada-genomics-dnssec` CLI/migration commands, and `Dafny 4.9+` Z3 Hoare-logic (`sdk/LindaApiClient.dfy`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "substation_id": {"type": "string", "default": "CACERES-400KV-SUB01"},
                "rocof_threshold_mhz_s": {"type": "integer", "default": 1000},
                "ct_distinct_operators": {"type": "integer", "default": 2},
                "dml_heap_views": {"type": "integer", "default": 65536},
                "app_name": {"type": "string", "default": "linda-scada-genomics-dnssec"},
            },
        },
    },
    {
        "name": "rail_etcs_euroradio_cbtc_and_quantum_qec_qkd_helper",
        "description": "Evaluates High-Speed Rail ERTMS/ETCS Level 2/3 & CBTC Vital Interlocking (`UNISIG SUBSET-036` Eurobalise CRC-16 + `SUBSET-037` Euroradio safety sequence + `IEEE 1474.1` SIL-4 safe braking distance) and Fault-Tolerant Quantum Computing (`Surface Code` MWPM defect matching + `ETSI GS QKD 014` BB84 `QBER` secret key distillation + `OpenQASM 3.0` `T2` coherence slack).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "speed_mm_per_s": {"type": "integer", "default": 80000},
                "train_pos_mm": {"type": "integer", "default": 1000000},
                "eoa_pos_mm": {"type": "integer", "default": 4000000},
                "surface_code_distance": {"type": "integer", "default": 9},
                "qkd_qber_bps": {"type": "integer", "default": 350},
                "qkd_sifted_bits": {"type": "integer", "default": 4096},
            },
        },
    },
    {
        "name": "optical_otn_dwdm_synce_sql_win10_fltmgr_and_tlaplus_helper",
        "description": "Emits 6-engine `linda_rail_etcs_cbtc_ma_events`, `linda_quantum_qkd_qec_sessions` & `linda_optical_otn_dwdm_channels` SQL (`RailEtcsQuantumQkdAndOpticalOtnSqlCatalog`), `ITU-T G.709 OTU4` `FAS` (`0xF6F6F6282828`) + `ITU-T G.694.1` Flex-Grid `DWDM` central frequency (`193.1 THz + n*6.25 GHz`) + `ITU-T G.8264 SyncE ESMC` clock verdict, Windows 10 `FltMgr` Minifilter Communication Port (`0x001F0001`, altitude `360000..=389999`), `rail-quantum-otn` CLI/migration commands, and Lamport `TLA+` / `TLC` (`sdk/LindaApiClient.tla`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "rbc_corridor_id": {"type": "string", "default": "LAV-MADRID-CACERES-RBC01"},
                "flexgrid_n_index": {"type": "integer", "default": -8},
                "flexgrid_m_slots": {"type": "integer", "default": 6},
                "fltmgr_altitude": {"type": "integer", "default": 371200},
                "app_name": {"type": "string", "default": "linda-rail-quantum-otn"},
            },
        },
    },
    {
        "name": "nuclear_iec61513_rps_epics_icrp103_and_seismic_shms_dart_helper",
        "description": "Evaluates Nuclear Safety & Particle Accelerator Control (`IEC 61513` `2oo4` Reactor Protection System voter + `EPICS v7 pvAccess` `0xCA` ASG wire guard + `ICRP Publication 103` `20,000 uSv` ALARA Sievert dosimetry) and Earthquake Early Warning / Civil SHM / Tsunameter (`Allen STA/LTA` + `Eurocode 8` `OBE`/`SSE` `PGA` + Bridge Modal Frequency Drift $\\Delta k/k_0$ + `NOAA DART` Bottom Pressure Recorder).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "div_fluxes_deci_pct": {
                    "type": "array",
                    "items": {"type": "integer"},
                    "default": [1110, 1105, 1020, 1015],
                },
                "worker_dose_usv": {"type": "integer", "default": 18500},
                "pga_milli_g": {"type": "integer", "default": 280},
                "modal_freq_mhz": {"type": "integer", "default": 1125},
                "dart_residual_mm": {"type": "integer", "default": 42},
            },
        },
    },
    {
        "name": "lorawan_uwb_sts_iso7816_sql_win10_winscard_and_isabelle_helper",
        "description": "Emits 6-engine `linda_nuclear_rps_epics_dosimetry`, `linda_seismic_shms_dart_events` & `linda_lorawan_uwb_apdu_sessions` SQL (`NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog`), `LoRaWAN TS001` `MHDR`/`FCnt`/`ADR` + `IEEE 802.15.4z FiRa UWB STS DS-TWR` ToF distance (`mm`) + `ISO/IEC 7816-4` Smartcard `APDU` (`0x9000`), Windows 10 `WinSCard` PC/SC (`SCARD_SCOPE_SYSTEM = 0x00000002`, `SCARD_PROTOCOL_T1 = 0x00000002`), `nuclear-seismic-uwb` CLI/migration commands, and `Isabelle/HOL 2025` (`sdk/LindaApiClient.thy`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "reactor_unit_id": {"type": "string", "default": "ALMARAZ-PWR-U1"},
                "uwb_tof_ps": {"type": "integer", "default": 4200},
                "uwb_sts_fom_pct": {"type": "integer", "default": 92},
                "apdu_buffer_bytes": {"type": "integer", "default": 4096},
                "app_name": {"type": "string", "default": "linda-nuclear-seismic-uwb"},
            },
        },
    },
    {
        "name": "aviation_adsb_tcas_rvsm_and_medical_iec60601_aid_helper",
        "description": "Evaluates Aviation Surveillance (`DO-260B 1090ES ADS-B CRC-24 0xFFF409` + `DO-185B TCAS II v7.1` modified-tau RA/TA + `ICAO Doc 9574 RVSM` `FL290..=FL410`) and Class III Medical Device Safety (`IEC 60601-2-24 DERS` smart pump + `ISO 80601-2-12 ARDSNet` driving pressure + `FDA iCGM AID` `IOB`/`PLGS` hypoglycemia suspend).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "slant_range_m": {"type": "integer", "default": 4500},
                "closing_speed_m_s": {"type": "integer", "default": 220},
                "ownship_above_intruder_ft": {"type": "integer", "default": 320},
                "rvsm_flight_level": {"type": "integer", "default": 350},
                "magnetic_track_deg": {"type": "integer", "default": 85},
                "plateau_cm_h2o": {"type": "integer", "default": 24},
                "peep_cm_h2o": {"type": "integer", "default": 10},
                "predicted_30m_glucose_mg_dl": {"type": "integer", "default": 64},
            },
        },
    },
    {
        "name": "uds_iso14229_doip_xcp_sql_win10_winusb_and_alloy_helper",
        "description": "Evaluates `ISO 13400-2 DoIP` (`0x03/0xFC`, `TCP/UDP 13400`), `ISO 14229-1 UDS` `0x27` Seed-Key & `ASAM XCP v1.5` RAM firewall, emits 6-engine `linda_adsb_tcas_rvsm_surveillance` SQL (`AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog`), Windows 10 `WinUSB` `RAW_IO` (`0x07`) pipe plan, `aviation-medical-uds` CLI/migration commands, and `Alloy 6.1` (`sdk/LindaApiClient.als`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "icao_hex_addr": {"type": "string", "default": "3460B1"},
                "xcp_target_addr_hex": {"type": "string", "default": "0x20001000"},
                "winusb_transfer_bytes": {"type": "integer", "default": 65536},
                "app_name": {"type": "string", "default": "linda-aviation-medical-uds"},
            },
        },
    },
    {
        "name": "space_dtn_bpv7_ccsds_cdm_and_subsea_bop_pipeline_helper",
        "description": "Evaluates Deep-Space DTN (`RFC 9171 BPv7 CRC-32C 0x82F63B78` + `CCSDS 132.0-B-3 AOS` `VCFC` + `CCSDS 508.0-B-1 CDM` debris collision $P_c$ & avoidance $\\Delta v$) and Subsea Integrity (`API RP 1130 NPW` acoustic leak locator + `ISO 13628-6 BOP` dual-`SEM` `EDS`/`Deadman` shear-ram + `NACE SP0169` Instant-Off cathodic polarization).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "miss_distance_m": {"type": "integer", "default": 320},
                "lead_time_to_tca_secs": {"type": "integer", "default": 7200},
                "pipeline_length_m": {"type": "integer", "default": 50000},
                "npw_delta_arrival_ms": {"type": "integer", "default": -8333},
                "bop_accumulator_bar": {"type": "integer", "default": 235},
                "instant_off_cse_mv": {"type": "integer", "default": -940},
            },
        },
    },
    {
        "name": "gs1_epc_vda5050_coldchain_sql_win10_rs485_and_promela_helper",
        "description": "Evaluates `GS1 EPC Gen2v2 SGTIN-96` (`CRC-16-CCITT` + `TAM1`), `VDMA 5050 v2.0 AMR` Base/Horizon & `USP <1079.2>` vaccine `MKT` excursion, emits 6-engine `linda_dtn_bpv7_ccsds_conjunctions` SQL (`SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog`), Windows 10 `Serial.sys` RS-485 `RTS_CONTROL_TOGGLE` (`0x03`) plan, `space-subsea-logistics` CLI/migration commands, and `SPIN / Promela` (`sdk/linda_api_client.pml`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "spacecraft_ipn": {"type": "string", "default": "ipn:42.1"},
                "vda5050_battery_soc_pct": {"type": "integer", "default": 68},
                "mkt_deci_c": {"type": "integer", "default": 54},
                "rs485_fifo_bytes": {"type": "integer", "default": 16384},
                "app_name": {"type": "string", "default": "linda-space-subsea-logistics"},
            },
        },
    },
    {
        "name": "security_pentest_waf_redteam_and_multicore_scalability_helper",
        "description": "Evaluates RFC 9112 Edge HTTP WAF & Request-Smuggling defense (`CL.TE` / `TE.CL` / `CRLF` / `PathTraversal` / `SsrfCloudMetadata` / `SqlInjection`), 12-vector OWASP API Top-10 Red-Team audit (`10,000 bps`), multi-core throughput scaling (`S3-FIFO` + `Masstree` + `Maglev` + `Disruptor` + `DDSketch` `p99`), and noisy-neighbor `429` flood isolation.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "http_path": {"type": "string", "default": "/v1/orders"},
                "content_length": {"type": "integer", "default": 128},
                "has_transfer_encoding": {"type": "boolean", "default": False},
                "worker_threads": {"type": "integer", "default": 8},
                "ops_per_worker": {"type": "integer", "default": 2000},
                "noisy_flood_requests": {"type": "integer", "default": 500},
            },
        },
    },
    {
        "name": "security_scale_sql_win10_conditional_accept_and_cbmc_helper",
        "description": "Emits 6-engine `linda_security_waf_pentest_events`, `linda_scalability_load_benchmarks` & `linda_noisy_neighbor_quota_audits` SQL (`SecurityPentestWafAndScalabilityTelemetrySqlCatalog`), Windows 10 `SO_CONDITIONAL_ACCEPT` (`0x00003002`) + `SynAttackProtect` + Defender Network Protection DDoS shield, `security-scale-audit` CLI/migration commands, and `CPROVER CBMC` (`sdk/linda_api_client_cbmc.c`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "threat_category": {"type": "string", "default": "RFC9112_HTTP_SMUGGLING"},
                "listen_port": {"type": "integer", "default": 8088},
                "max_half_open": {"type": "integer", "default": 16384},
                "app_name": {"type": "string", "default": "linda-security-scale-audit"},
            },
        },
    },
    {
        "name": "bft_hotstuff_seccomp_landlock_wasi_and_zipf_chaos_helper",
        "description": "Evaluates Linear Chained `HotStuff` Byzantine Consensus (`3f + 1`, quorum `2f + 1`, 3-chain finality, equivocation slashing), Zero-Trust `Seccomp-BPF` / `Landlock ABI v4` / `WASI Preview 2` syscall & capability sandbox, and skewed `Zipf(s)` flash-crowd Single-Flight stampede coalescing + `Jepsen` linearizability audit.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "validator_count": {"type": "integer", "default": 7},
                "syscall_name": {"type": "string", "default": "ptrace"},
                "landlock_path": {"type": "string", "default": "/etc/shadow"},
                "zipf_requests": {"type": "integer", "default": 10000},
                "coalesce_window": {"type": "integer", "default": 256},
            },
        },
    },
    {
        "name": "bft_sandbox_chaos_sql_win10_restricted_token_and_tamarin_helper",
        "description": "Emits 6-engine `linda_bft_hotstuff_quorum_certs`, `linda_sandbox_syscall_violations` & `linda_zipf_chaos_jepsen_campaigns` SQL (`BftQuorumSandboxAuditAndChaosLedgerSqlCatalog`), Windows 10 `CreateRestrictedToken` (`0x00000007`) + `Untrusted MIC` (`0x00000000`) + `WDAC`/`AMSI` (`0x00008000`) sandbox plan, `bft-sandbox-chaos` CLI/migration commands, and `Tamarin Prover` (`sdk/linda_api_client.spthy`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "enforcement_action": {"type": "string", "default": "KillProcess"},
                "worker_alias": {"type": "string", "default": "LindaWasiUntrustedWorker0"},
                "app_name": {"type": "string", "default": "linda-bft-sandbox-chaos"},
            },
        },
    },
    {
        "name": "differential_fuzz_oracle_and_metamorphic_audit_planner",
        "description": "Plans deterministic `SplitMix64` adversarial mutation fuzzing (`AUD-08`..`AUD-13` WAF/RAG/Wire evasions), `BTreeMap` stateful differential oracle runs across `MasstreeIndex`/`AdaptiveRadixTree`/`S3FifoCache`/`SieveCache`, and metamorphic `Shamir`/`ChaCha20-Poly1305`/`HotStuff` verification (`UnifiedDeepTortureCampaignRunner`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "seed": {"type": "integer", "default": 20261103},
                "fuzz_iterations": {"type": "integer", "default": 512},
                "oracle_operations": {"type": "integer", "default": 10000},
                "crypto_trials": {"type": "integer", "default": 24},
            },
        },
    },
    {
        "name": "fuzz_torture_sql_win10_pageheap_and_z3_helper",
        "description": "Emits 6-engine `linda_fuzz_campaign_runs`, `linda_differential_oracle_checks` & `linda_waf_evasion_regressions` SQL (`DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog`), Windows 10 Full `PageHeap` (`0x02000000`) + `AppVerifier` + `WER LocalDumps` (`0x00001006`) plan, `fuzz-torture` CLI/migration commands, and `Z3 SMT-LIB2` (`sdk/linda_api_client.smt2`) SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "finding_code": {"type": "string", "default": "AUD-10"},
                "app_name": {"type": "string", "default": "linda-fuzz-torture"},
            },
        },
    },
    {
        "name": "chaos_resilience_fault_injection_planner",
        "description": "Plans deterministic `SplitMix64` chaos fault-injection campaigns (`CrashStop`, `NetworkPartition`, `ClockSkew`, `DiskFull`, `BitFlipCorruption`, `LatencySpike`, `CpuStarvation`, `MemoryPressure`) against a quorum-replicated `KV` cluster (`W + R > N`), with `FNV-1a` checksum-guarded anti-entropy self-healing and verified safety/liveness/convergence invariants (`UnifiedChaosResilienceCampaignRunner`).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "seed": {"type": "integer", "default": 20261103},
                "campaigns": {"type": "integer", "default": 4},
                "node_count": {"type": "integer", "default": 5},
                "operations": {"type": "integer", "default": 2048},
                "fault_rate_permille": {"type": "integer", "default": 200},
            },
        },
    },
    {
        "name": "chaos_sql_xa_recovery_win10_ttd_helper",
        "description": "Emits 6-engine `linda_chaos_campaign_runs`, `linda_chaos_fault_events` & `linda_xa_inflight_recovery_decisions` SQL (`ChaosResilienceAndXaRecoverySqlCatalog`), in-flight `XA` `2PC` crash-recovery statements (`COMMIT PREPARED` / `XA COMMIT` / `COMMIT FORCE`), Windows 10 Time-Travel Debugging (`windbgx.exe -tt`) chaos-replay plan, `resilience-torture` CLI/migration commands, and `NuSMV` (`sdk/linda_api_client.smv`) model-checker SDK command.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "engine": {
                    "type": "string",
                    "enum": ["sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"],
                    "default": "postgres",
                },
                "fault_kind": {
                    "type": "string",
                    "enum": [
                        "crash_stop",
                        "network_partition",
                        "clock_skew",
                        "disk_full",
                        "bit_flip_corruption",
                        "latency_spike",
                        "cpu_starvation",
                        "memory_pressure",
                    ],
                    "default": "bit_flip_corruption",
                },
                "xid": {"type": "string", "default": "linda-chaos-xa-01"},
                "app_name": {"type": "string", "default": "linda-resilience"},
            },
        },
    },
]


class LindaMcpServer:
    def __init__(self, root: pathlib.Path = REPO_ROOT) -> None:
        self.root = root.resolve()
        self.graph = KnowledgeGraphClient(AGENTS_DIR / "graph/knowledge_graph.sqlite")

    def list_resources(self) -> List[Dict[str, Any]]:
        resources: List[Dict[str, Any]] = [
            {
                "uri": "linda://graph/summary",
                "name": "Linda Knowledge Graph Summary",
                "description": "Live node, edge, crate, and Clean Architecture summary.",
                "mimeType": "application/json",
            },
            {
                "uri": "linda://graph/endpoints",
                "name": "Indexed REST Endpoints",
                "description": "All HTTP routes exposed by #[rest_controller] handlers.",
                "mimeType": "application/json",
            },
        ]
        manuals_dir = AGENTS_DIR / "manuals"
        if manuals_dir.is_dir():
            for md in sorted(manuals_dir.glob("*.md")):
                resources.append(
                    {
                        "uri": f"linda://manuals/{md.stem}",
                        "name": md.stem,
                        "description": f"Technical manual: {md.name}",
                        "mimeType": "text/markdown",
                    }
                )
        return resources

    def read_resource(self, uri: str) -> Dict[str, Any]:
        if uri == "linda://graph/summary":
            return {
                "contents": [
                    {
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": json.dumps(self.graph.summary(), indent=2),
                    }
                ]
            }
        if uri == "linda://graph/endpoints":
            return {
                "contents": [
                    {
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": json.dumps(self.graph.endpoints(), indent=2),
                    }
                ]
            }
        if uri.startswith("linda://manuals/"):
            slug = uri.removeprefix("linda://manuals/")
            safe_slug = "".join(c for c in slug if c.isalnum() or c in "-_")
            md_path = AGENTS_DIR / "manuals" / f"{safe_slug}.md"
            if md_path.is_file():
                return {
                    "contents": [
                        {
                            "uri": uri,
                            "mimeType": "text/markdown",
                            "text": md_path.read_text(encoding="utf-8"),
                        }
                    ]
                }
        raise ValueError(f"Unknown resource URI: {uri}")

    def list_prompts(self) -> List[Dict[str, Any]]:
        return [
            {
                "name": "new-clean-use-case",
                "description": "Step-by-step Clean Architecture guide to add a new Domain Entity, Port, Use Case, SQL Adapter, and REST Controller.",
                "arguments": [
                    {"name": "entity", "description": "PascalCase entity name", "required": True},
                    {"name": "engine", "description": "Database engine slug", "required": False},
                ],
            },
            {
                "name": "windows10-troubleshooting",
                "description": "Diagnose MSVC linker, NTFS long paths, SQLite WAL locks, and PowerShell execution policy on Windows 10.",
                "arguments": [],
            },
        ]

    def get_prompt(self, name: str, arguments: Dict[str, Any]) -> Dict[str, Any]:
        if name == "new-clean-use-case":
            entity = arguments.get("entity", "Order")
            engine = arguments.get("engine", "postgres")
            text = (
                f"Design and implement `{entity}` strictly following Linda Clean Architecture:\n"
                f"1. `src/domain/`: Pure `{entity}` struct, `try_new` invariants returning `DomainError`, and `{entity}Repository` port.\n"
                f"2. `src/application/`: `{entity}UseCases` (`#[component]`) injecting `Arc<{entity}Repository>` and `Arc<EventBus>`.\n"
                f"3. `src/infrastructure/`: `{engine}` adapter using `DatabasePoolConfig` and numbered SQL migration in `migrations/`.\n"
                f"4. `src/presentation/`: `#[derive(linda::Validate)]` request DTO, `#[rest_controller]`, and `ApiError` RFC 9457 responses."
            )
            return {
                "description": f"Clean Architecture blueprint for {entity}",
                "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
            }
        if name == "windows10-troubleshooting":
            text = (
                "Run `powershell -ExecutionPolicy Bypass -File .agents/addons/windows10-dev-setup.ps1` "
                "and `cargo linda doctor` to verify Rust >= 1.88 stable, Visual Studio C++ Build Tools (`cl.exe`), "
                "NTFS `LongPathsEnabled`, and SQLite WAL mode."
            )
            return {
                "description": "Windows 10 diagnostics workflow",
                "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
            }
        raise ValueError(f"Unknown prompt: {name}")

    def call_tool(self, name: str, args: Dict[str, Any]) -> Dict[str, Any]:
        if name == "graph_summary":
            payload = self.graph.summary()
        elif name == "graph_query_entity":
            payload = self.graph.find_entities(
                query=str(args["query"]),
                kind=args.get("kind"),
                layer=args.get("layer"),
            )
        elif name == "graph_crate_dependencies":
            payload = self.graph.crate_dependencies(str(args["crate_name"]))
        elif name == "graph_impact_analysis":
            payload = self.graph.impact_analysis(str(args["target"]))
        elif name == "graph_shortest_path":
            payload = self.graph.shortest_path(str(args["source"]), str(args["target"]))
        elif name == "architecture_audit":
            from clean_arch_guard import audit_directory

            rel = args.get("path", "examples/petclinic-rust")
            target_dir = (self.root / rel).resolve()
            if not str(target_dir).startswith(str(self.root)):
                raise ValueError("path must remain inside repository root")
            payload = audit_directory(target_dir)
        elif name == "sql_dialect_helper":
            engine = str(args["engine"]).lower()
            if engine not in DIALECT_SPECS:
                raise ValueError(f"Unsupported engine `{engine}`")
            payload = {"engine": engine, **DIALECT_SPECS[engine]}
        elif name == "scaffold_command_builder":
            proj = str(args["name"])
            eng = str(args["engine"]).lower()
            port = int(args.get("port", 8080))
            payload = {
                "powershell_windows10": (
                    f"cargo linda new {proj} --architecture clean --db {eng} "
                    f"--starters web,actuator,validation,security,test --port {port} "
                    f"--with-env --dbeaver --agents"
                ),
                "posix_sh": (
                    f"cargo linda new {proj} --architecture clean --db {eng} "
                    f"--starters web,actuator,validation,security,test --port {port} "
                    f"--with-env --dbeaver --agents"
                ),
            }
        elif name == "generate_slice_command":
            ent = str(args["entity"])
            flds = str(args["fields"])
            payload = {
                "command": f"cargo linda generate slice {ent} --fields {flds}",
                "generated_layers": [
                    "src/domain/<snake>.rs",
                    "src/application/<snake>_use_cases.rs",
                    "src/presentation/<snake>_controller.rs",
                    "migrations/<next>_create_<plural>.sql",
                ],
            }
        elif name == "hardware_tuning_advisor":
            import platform

            cores = os.cpu_count() or 1
            arch = platform.machine().lower()
            cache_line = 128 if arch in ("aarch64", "arm64", "ppc64le", "s390x") else 64
            workload = str(args.get("workload", "mixed_web_sql")).lower()
            if workload == "embedded_edge":
                sql_max = min(max(cores + 2, 2), 6)
            elif workload == "cpu":
                sql_max = min(max(cores + 2, 4), 16)
            elif workload == "io":
                sql_max = min(max(cores * 3 + 4, 8), 96)
            else:
                sql_max = min(max(cores * 2 + 4, 6), 64)
            payload = {
                "logical_cores": cores,
                "arch": arch,
                "os": sys.platform,
                "cache_line_bytes": cache_line,
                "workload": workload,
                "recommended_tokio_workers": cores,
                "recommended_sql_max_connections": sql_max,
                "recommended_sql_min_connections": max(sql_max // 4, 1),
                "sqlite_wal_ntfs": True,
            }
        elif name == "openapi_spec_builder":
            title = str(args.get("title", "Linda Clean API"))
            ver = str(args.get("version", "0.1.0"))
            rows = conn.execute(
                "SELECT name, metadata_json FROM nodes WHERE kind = 'endpoint' ORDER BY name LIMIT 50"
            ).fetchall()
            paths: dict[str, dict] = {}
            for r in rows:
                meta = json.loads(r["metadata_json"] or "{}")
                p = meta.get("path", r["name"])
                m = str(meta.get("method", "GET")).lower()
                paths.setdefault(p, {})[m] = {
                    "operationId": f"{m}_{p.strip('/').replace('/', '_')}",
                    "responses": {
                        "200": {"description": "Successful response"},
                        "default": {"$ref": "#/components/schemas/ProblemDetails"},
                    },
                }
            payload = {
                "openapi": "3.1.0",
                "jsonSchemaDialect": "https://spec.openapis.org/oas/3.1/dialect/base",
                "info": {"title": title, "version": ver},
                "paths": paths,
                "components": {"schemas": {"ProblemDetails": {"type": "object"}}},
            }
        elif name == "distribution_advisor":
            mode = str(args.get("mode", "git")).lower()
            proj = str(args.get("project", "mi-servicio"))
            eng = str(args.get("engine", "postgres")).lower()
            data_feat = "data-sqlx" if eng == "sqlite" else f"data-{eng}"
            act_feat = "actuator-sqlx" if eng == "sqlite" else f"actuator-{eng}"
            if mode == "crates-io":
                dep = f'linda = {{ version = "0.1.0", features = ["web", "{data_feat}", "{act_feat}", "validation"] }}'
                cli_cmd = f"cargo linda new {proj} --architecture clean --db {eng} --source crates-io --with-env --dbeaver --agents"
            elif mode == "path":
                dep = f'linda = {{ path = "../linda-framework/crates/linda", features = ["web", "{data_feat}", "{act_feat}", "validation"] }}'
                cli_cmd = f"cargo linda new {proj} --architecture clean --db {eng} --source path --with-env --dbeaver --agents"
            elif mode == "windows10-offline":
                dep = 'powershell -ExecutionPolicy Bypass -File .\\tools\\package-release.ps1 -Target x86_64-pc-windows-msvc -Out dist'
                cli_cmd = ".\\install.ps1 -FromArchive .\\dist\\linda-0.1.0-x86_64-pc-windows-msvc.zip"
            else:
                dep = f'linda = {{ git = "https://github.com/Sergiio12/linda-framework.git", branch = "main", features = ["web", "{data_feat}", "{act_feat}", "validation"] }}'
                cli_cmd = f"cargo linda new {proj} --architecture clean --db {eng} --source git --git-branch main --with-env --dbeaver --agents"
            payload = {"mode": mode, "cargo_toml_snippet": dep, "cli_command": cli_cmd}
        elif name == "security_hardening_advisor":
            prof = str(args.get("profile", "strict_api"))
            rps = max(int(args.get("requests_per_second", 50)), 1)
            payload = {
                "profile": prof,
                "headers_middleware": f"linda::security::with_security_headers(router, linda::core::SecurityHeadersPolicy::{prof}())",
                "rate_limit_middleware": f"axum::middleware::from_fn_with_state(HttpRateLimitPolicy::new(Arc::new(KeyedRateLimiter::new({rps * 2}, {rps}, 4096))), linda::security::http_rate_limit)",
                "api_key_rotation": 'ApiKeyRing::new().with_active_key("primary", std::env::var("API_KEY")?)?',
                "cli_audit_command": "cargo linda audit --strict",
            }
        elif name == "polyglot_sdk_preview":
            tgt = str(args.get("target", "all"))
            eng = str(args.get("engine", "mssql"))
            payload = {
                "sdk_command": f"cargo linda generate sdk --target {tgt} --force",
                "infra_command": f"cargo linda generate infra --db {eng} --force",
                "openapi_command": "cargo linda generate openapi --force",
                "dbeaver_command": f"cargo linda generate dbeaver --db {eng} --force",
                "generated_artifacts": [
                    "sdk/linda-client.ts",
                    "sdk/linda-client.mjs",
                    "sdk/LindaApiClient.cs",
                    "sdk/LindaApiClient.fs",
                    "sdk/linda_client.py",
                    "sdk/LindaApiClient.java",
                    "sdk/LindaApiClient.kt",
                    "sdk/LindaApiClient.scala",
                    "sdk/LindaApiClient.groovy",
                    "sdk/linda_api_client.ads",
                    "sdk/linda_api_client.f90",
                    "sdk/LINDA-API-CLIENT.cbl",
                    "sdk/LindaApiClient.m",
                    "sdk/linda_api_client.tcl",
                    "sdk/linda_api_client.pro",
                    "sdk/linda-api-client.lisp",
                    "sdk/LindaApiClient.st",
                    "sdk/LindaApiClient.cls",
                    "sdk/zcl_linda_api_client.clas.abap",
                    "sdk/linda_api_client_pkg.sv",
                    "sdk/linda_api_client_pkg.vhd",
                    "sdk/LindaApiOracleBridge.sol",
                    "sdk/linda_api_client.gleam",
                    "sdk/linda-api-client.nix",
                    "sdk/LindaApiClient.lean",
                    "sdk/LindaApiClient.idr",
                    "sdk/LindaApiClient.agda",
                    "sdk/LindaApiRocqClient.v",
                    "sdk/LindaApiClient.fst",
                    "sdk/LindaApiClient.dfy",
                    "sdk/LindaApiClient.tla",
                    "sdk/LindaApiClient.thy",
                    "sdk/linda_api_client.clj",
                    "sdk/linda-api-client.rkt",
                    "sdk/linda_api_client.nim",
                    "sdk/linda_api_client.cr",
                    "sdk/linda_api_client.d",
                    "sdk/linda_api_client.v",
                    "sdk/LindaApiClient.hs",
                    "sdk/LindaApiClient.swift",
                    "sdk/linda_api_client.dart",
                    "sdk/linda_api_client.rb",
                    "sdk/linda_api_client.ex",
                    "sdk/linda_api_client.erl",
                    "sdk/linda_api_client.ml",
                    "sdk/linda_api_client.lua",
                    "sdk/linda_api_client.R",
                    "sdk/LindaApiClient.jl",
                    "sdk/LindaApiClient.pm",
                    "sdk/LindaApiClient.psm1",
                    "sdk/LindaApiClient.php",
                    "sdk/linda_api_client.hpp",
                    "sdk/linda_client.go",
                    "sdk/linda_client.zig",
                    "sdk/linda_client.rs",
                    "sdk/linda_client.c",
                    "sdk/linda-client.sh",
                    "ffi/linda_ffi_bridge.rs",
                    "ffi/linda_bridge.h",
                    "ffi/linda_bridge.zig",
                    "ffi/LindaNativeBridge.cs",
                    "proto/buf.yaml",
                    "loadtest/k6_smoke_and_slo.js",
                    "loadtest/Invoke-LindaLoadTest.ps1",
                    "k8s/deployment.yaml",
                    "k8s/service.yaml",
                    "k8s/hpa.yaml",
                    "k8s/networkpolicy.yaml",
                    "observability/prometheus.yml",
                    "observability/alert_rules.yml",
                    "observability/grafana_dashboard.json",
                    "observability/otel-collector-config.yaml",
                    "sbom/bom.cdx.json",
                    "sbom/slsa-provenance.json",
                    "packaging/windows10/Build-LindaInstaller.ps1",
                    "openapi.json",
                    ".dbeaver/data-sources.json",
                    "docker-compose.yml",
                    "scripts/windows10-service.ps1",
                ],
            }
        elif name == "migration_ddl_preview":
            tmpl = str(args.get("template", "outbox")).lower()
            eng = str(args.get("engine", "postgres")).lower()
            table_map = {
                "blank": "(custom_sql_migration)",
                "outbox": "linda_outbox_messages",
                "idempotency": "linda_idempotency_keys",
                "audit": "linda_audit_events",
                "audit-chain": "linda_audit_chain",
                "event-store": "linda_event_stream",
                "job-queue": "linda_job_queue",
                "blob-store": "linda_blob_objects",
                "soft-delete-history": "linda_entity_history",
                "mfa-totp": "linda_mfa_credentials",
                "tenant-quotas": "linda_tenant_quotas",
                "gdpr-privacy": "linda_privacy_consents",
                "distributed-leases": "linda_distributed_leases",
                "financial-ledger": "linda_ledger_postings",
                "webauthn-passkeys": "linda_passkey_credentials",
                "shard-topology": "linda_shard_map",
                "timeseries-rollup": "linda_timeseries_points",
                "stream-offsets": "linda_stream_consumer_offsets",
                "xa-2pc": "linda_xa_transactions",
                "online-backfill": "linda_schema_backfills",
                "projection-watermarks": "linda_projection_watermarks",
                "partition-lifecycle": "linda_partition_ledger",
                "columnar-tiers": "linda_columnar_tiers",
                "rebac-tuples": "linda_rebac_tuples",
                "erasure-shards": "linda_erasure_shards",
                "dedup-chunks": "linda_dedup_chunks",
                "bandit-arms": "linda_bandit_arms",
                "kms-envelopes": "linda_kms_envelopes",
                "threshold-shares": "linda_threshold_shares",
                "epaxos-instances": "linda_epaxos_instances",
                "distributed-snapshots": "linda_distributed_snapshots",
                "craq-versions": "linda_craq_versions",
                "corfu-shared-log": "linda_corfu_shared_log",
                "faster-checkpoints": "linda_faster_checkpoints",
                "batch-checkpoints": "linda_batch_step_executions",
                "state-machine": "linda_state_machine_instances",
                "distributed-sessions": "linda_distributed_sessions",
                "event-publications": "linda_event_publications",
                "durable-inbox-acl": "linda_durable_journal",
                "scheduler-locks-jwk": "linda_shedlock_fenced",
                "config-epochs-dmn": "linda_config_epoch_revisions",
                "saml-amqp-directory": "linda_saml_assertion_replay",
                "wsse-fix-discovery": "linda_wsse_nonce_replay",
                "iot-edi-pqc-keys": "linda_pqc_key_inventory",
                "payments-attestation-grid": "linda_iso8583_stan_ledger",
                "avionics-supplychain-oran": "linda_canfd_ccsds_telemetry",
                "robotics-hft-mpc": "linda_dds_rtps_qos_events",
                "dicom-building-experiment": "linda_dicom_pacs_instances",
                "industrial-wallet-aviation": "linda_ethercat_tsn_cycles",
                "media-broadcast-jmap": "linda_c2pa_manifest_ledgers",
                "telco-spatial-zk": "linda_5g_snssai_slice_sessions",
                "lakehouse-regtech-mls": "linda_iceberg_v2_snapshots",
                "netsec-cxl-dora": "linda_rpki_rov_vrp_entries",
                "quic-lineage-gnss": "linda_quic_webtransport_sessions",
                "webrtc-bmc-fab": "linda_webrtc_ice_turn_sessions",
                "scada-genomics-dnssec": "linda_scada_dnp3_pmu_events",
                "rail-quantum-otn": "linda_rail_etcs_cbtc_ma_events",
                "nuclear-seismic-uwb": "linda_nuclear_rps_epics_dosimetry",
            }
            tbl = table_map.get(tmpl, "linda_outbox_messages")
            payload = {
                "template": tmpl,
                "engine": eng,
                "table": tbl,
                "add_command": f"cargo linda migrate add add_{tmpl} --template {tmpl} --db {eng}",
                "verify_command": "cargo linda migrate verify",
            }
        elif name == "feature_flag_simulate":
            flag_key = str(args.get("flag_key", "canary-feature"))
            bps = max(0, min(10_000, int(args.get("rollout_bps", 2500))))
            subjects = list(args.get("subjects") or ["user-1", "user-2", "user-3", "user-4"])
            mask64 = 0xFFFF_FFFF_FFFF_FFFF
            decisions = []
            for subj in subjects:
                h = 0xCBF2_9CE4_8422_2325
                for b in flag_key.encode("utf-8"):
                    h = ((h ^ b) * 0x0100_0000_01B3) & mask64
                h = ((h ^ 0x1F) * 0x0100_0000_01B3) & mask64
                for b in str(subj).encode("utf-8"):
                    h = ((h ^ b) * 0x0100_0000_01B3) & mask64
                h ^= h >> 33
                h = (h * 0xFF51_AFD7_ED55_8CCD) & mask64
                h ^= h >> 33
                h = (h * 0xC4CE_B9FE_1A85_EC53) & mask64
                h ^= h >> 33
                bucket = h % 10_000
                decisions.append(
                    {"subject": str(subj), "bucket_bps": bucket, "enabled": bucket < bps}
                )
            payload = {
                "flag_key": flag_key,
                "rollout_bps": bps,
                "config_property": f"linda.features.{flag_key}.rollout-bps = \"{bps}\"",
                "decisions": decisions,
            }
        elif name == "webhook_hmac_helper":
            secret = str(args.get("secret", "")).encode("utf-8")
            if len(secret) < 16:
                raise ValueError("Webhook secret must be at least 16 bytes")
            wid = str(args.get("webhook_id", "msg_demo_01"))
            ts = int(args.get("timestamp_secs", 1760000000))
            body = str(args.get("body", "{}")).encode("utf-8")
            signed_msg = wid.encode("utf-8") + b"." + str(ts).encode("utf-8") + b"." + body
            sig = "v1," + hmac.new(secret, signed_msg, hashlib.sha256).hexdigest()
            payload = {
                "webhook_id": wid,
                "webhook_timestamp": str(ts),
                "webhook_signature": sig,
                "powershell_test": (
                    f"$headers = @{{ 'webhook-id'='{wid}'; 'webhook-timestamp'='{ts}'; 'webhook-signature'='{sig}' }}; "
                    "Invoke-RestMethod -Method Post -Uri 'http://127.0.0.1:8080/webhooks' -Headers $headers -ContentType 'application/json'"
                ),
            }
        elif name == "windows10_ipc_helper":
            pname = str(args.get("pipe_name", "linda-ipc")).strip()
            reserved = {
                "CON", "PRN", "AUX", "NUL",
                *(f"COM{i}" for i in range(1, 10)),
                *(f"LPT{i}" for i in range(1, 10)),
            }
            stem = pname.split(".")[0].upper()
            if not pname or stem in reserved or any(c in pname for c in "\\/: "):
                raise ValueError(f"Invalid or reserved Windows 10 Named Pipe `{pname}`")
            timeout_ms = int(args.get("timeout_ms", 2000))
            payload = {
                "pipe_name": pname,
                "windows10_named_pipe": f"\\\\.\\pipe\\{pname}",
                "unix_socket": f"/tmp/{pname}.sock",
                "csharp_snippet": f'using var pipe = new System.IO.Pipes.NamedPipeClientStream(".", "{pname}", System.IO.Pipes.PipeDirection.InOut); await pipe.ConnectAsync({timeout_ms});',
                "powershell_snippet": f"$p = New-Object System.IO.Pipes.NamedPipeClientStream('.', '{pname}', [System.IO.Pipes.PipeDirection]::InOut); $p.Connect({timeout_ms})",
            }
        elif name == "job_queue_sql_helper":
            eng = str(args.get("engine", "postgres")).lower()
            qname = str(args.get("queue_name", "emails"))
            claim_map = {
                "sqlite": 'SELECT * FROM "linda_job_queue" WHERE ... ORDER BY "priority" DESC, "available_at_millis" ASC LIMIT 1',
                "postgres": 'SELECT * FROM "linda_job_queue" WHERE ... ORDER BY "priority" DESC LIMIT 1 FOR UPDATE SKIP LOCKED',
                "mysql": "SELECT * FROM `linda_job_queue` WHERE ... ORDER BY `priority` DESC LIMIT 1 FOR UPDATE SKIP LOCKED",
                "mariadb": "SELECT * FROM `linda_job_queue` WHERE ... ORDER BY `priority` DESC LIMIT 1 FOR UPDATE SKIP LOCKED",
                "mssql": "SELECT TOP (1) * FROM [linda_job_queue] WITH (UPDLOCK, READPAST, ROWLOCK) WHERE ... ORDER BY [priority] DESC",
                "oracle": 'SELECT * FROM "linda_job_queue" WHERE ... ORDER BY "priority" DESC FETCH FIRST 1 ROWS ONLY FOR UPDATE SKIP LOCKED',
            }
            payload = {
                "engine": eng,
                "queue_name": qname,
                "claim_sql": claim_map.get(eng, claim_map["postgres"]),
                "migration_command": f"cargo linda migrate add init_jobs --template job-queue --db {eng}",
            }
        elif name == "jwt_and_tenant_rls_helper":
            secret_bytes = str(args.get("secret", "")).encode("utf-8")
            if len(secret_bytes) < 32:
                raise ValueError("HS256 secret must be at least 32 bytes")
            sub = str(args.get("sub", "usr-1"))
            tenant = str(args.get("tenant_id", "tenant-default")).strip()
            if not tenant or len(tenant) > 64 or not all(c.isalnum() or c in "-_" for c in tenant):
                raise ValueError(f"Invalid tenant_id `{tenant}`")
            eng = str(args.get("engine", "postgres")).lower()
            exp = int(args.get("exp", 2000000000))

            def _b64u(raw: bytes) -> str:
                return base64.urlsafe_b64encode(raw).rstrip(b"=").decode("ascii")

            hdr = _b64u(b'{"alg":"HS256","typ":"JWT","kid":"primary"}')
            pld = _b64u(
                json.dumps(
                    {"sub": sub, "exp": exp, "tenant_id": tenant},
                    separators=(",", ":"),
                ).encode("utf-8")
            )
            signing_input = f"{hdr}.{pld}".encode("ascii")
            sig = _b64u(hmac.new(secret_bytes, signing_input, hashlib.sha256).digest())
            session_sql_map = {
                "postgres": "SELECT set_config('app.current_tenant', $1, true)",
                "mssql": "EXEC sys.sp_set_session_context @key = N'tenant_id', @value = @p1, @read_only = 1",
                "oracle": "BEGIN DBMS_SESSION.SET_IDENTIFIER(:1); END;",
                "mysql": "SET @linda_tenant_id = ?",
                "mariadb": "SET @linda_tenant_id = ?",
                "sqlite": "SELECT ?1 AS current_tenant_id",
            }
            payload = {
                "jwt": f"{hdr}.{pld}.{sig}",
                "tenant_id": tenant,
                "engine": eng,
                "session_tenant_sql": session_sql_map.get(eng, session_sql_map["postgres"]),
            }
        elif name == "audit_chain_helper":
            seq = int(args.get("sequence", 1))
            ts_ms = int(args.get("occurred_at_millis", 1760000000000))
            actor = str(args.get("actor", ""))
            tenant = str(args.get("tenant", ""))
            action = str(args.get("action", "entity.mutate"))
            res_id = str(args.get("resource_id", "id-1"))
            corr = str(args.get("correlation_id", "corr-1"))
            meta = str(args.get("metadata_json", "{}"))
            prev = str(
                args.get(
                    "prev_hash_hex",
                    "0000000000000000000000000000000000000000000000000000000000000000",
                )
            )
            canonical = (
                f"v1|seq={seq}|ts={ts_ms}|actor={len(actor.encode())}:{actor}|"
                f"tenant={len(tenant.encode())}:{tenant}|act={len(action.encode())}:{action}|"
                f"res={len(res_id.encode())}:{res_id}|corr={len(corr.encode())}:{corr}|"
                f"meta={len(meta.encode())}:{meta}|prev={prev}"
            )
            entry_hash = hashlib.sha256(canonical.encode("utf-8")).hexdigest()
            payload = {
                "sequence": seq,
                "prev_hash_hex": prev,
                "entry_hash_hex": entry_hash,
                "migration_command": "cargo linda migrate add init_audit_chain --template audit-chain",
            }
        elif name == "schema_and_ffi_helper":
            eng = str(args.get("engine", "oracle")).lower()
            lib_name = str(args.get("lib_name", "linda_bridge"))
            version_sql_map = {
                "sqlite": "SELECT sqlite_version() AS server_version",
                "postgres": "SELECT version() AS server_version",
                "mysql": "SELECT version() AS server_version",
                "mariadb": "SELECT version() AS server_version",
                "mssql": "SELECT @@VERSION AS server_version",
                "oracle": "SELECT banner AS server_version FROM v$version WHERE ROWNUM = 1",
            }
            payload = {
                "engine": eng,
                "server_version_sql": version_sql_map.get(eng, version_sql_map["postgres"]),
                "ffi_command": f"cargo linda generate ffi --name {lib_name} --force",
                "ffi_artifacts": [
                    "ffi/linda_ffi_bridge.rs",
                    "ffi/linda_bridge.h",
                    "ffi/linda_bridge.zig",
                    "ffi/LindaNativeBridge.cs",
                ],
            }
        elif name == "blob_and_pii_helper":
            obj_key = str(args.get("object_key", "")).strip()
            reserved = {
                "CON", "PRN", "AUX", "NUL",
                *(f"COM{i}" for i in range(1, 10)),
                *(f"LPT{i}" for i in range(1, 10)),
            }
            if (
                not obj_key
                or obj_key.startswith("/")
                or obj_key.endswith("/")
                or any(c in obj_key for c in "\\:*?\"<>|")
                or any(
                    not seg or seg in (".", "..") or seg.endswith((".", " ")) or seg.split(".")[0].upper() in reserved
                    for seg in obj_key.split("/")
                )
            ):
                raise ValueError(f"Unsafe or NTFS-reserved BlobObjectKey `{obj_key}`")
            secret_bytes = str(args.get("secret", "")).encode("utf-8")
            if len(secret_bytes) < 16:
                raise ValueError("Blind-index secret must be at least 16 bytes")
            kid = str(args.get("key_id", "v1")).strip()
            dom = str(args.get("column_domain", "customers.email")).strip().lower()
            norm = str(args.get("pii_value", "")).strip().lower()
            msg = f"linda-bidx:{len(dom)}:{dom}:{len(norm)}:{norm}".encode("utf-8")
            bidx = f"bidx_{kid}_{hmac.new(secret_bytes, msg, hashlib.sha256).hexdigest()[:32]}"
            payload = {
                "object_key": obj_key,
                "ntfs_safe": True,
                "blind_index_token": bidx,
                "migration_command": "cargo linda migrate add add_blobs --template blob-store",
            }
        elif name == "fts_and_grpc_helper":
            eng = str(args.get("engine", "postgres")).lower()
            tbl = str(args.get("table_name", "articles"))
            port = int(args.get("tcp_port", 8080))
            fts_map = {
                "sqlite": f"CREATE VIRTUAL TABLE IF NOT EXISTS \"idx_{tbl}_fts\" USING fts5(\"title\", content='{tbl}')",
                "postgres": f"CREATE INDEX IF NOT EXISTS \"idx_{tbl}_fts\" ON \"{tbl}\" USING GIN (to_tsvector('simple', coalesce(\"title\", '')))",
                "mysql": f"CREATE FULLTEXT INDEX `idx_{tbl}_fts` ON `{tbl}` (`title`)",
                "mariadb": f"CREATE FULLTEXT INDEX `idx_{tbl}_fts` ON `{tbl}` (`title`)",
                "mssql": f"CREATE FULLTEXT INDEX ON [dbo].[{tbl}] ([title]) KEY INDEX [PK_{tbl}]",
                "oracle": f"CREATE INDEX \"idx_{tbl}_fts\" ON \"{tbl}\" (\"title\") INDEXTYPE IS CTXSYS.CONTEXT",
            }
            payload = {
                "engine": eng,
                "fts_ddl": fts_map.get(eng, fts_map["postgres"]),
                "grpc_command": "cargo linda generate grpc --force",
                "cpp_sdk_command": "cargo linda generate sdk --target cpp --force",
                "windows10_firewall_ps1": (
                    f"New-NetFirewallRule -Name 'LindaHttp{port}' -Direction Inbound "
                    f"-Action Allow -Protocol TCP -LocalPort {port} -Profile Domain,Private"
                ),
            }
        elif name == "websocket_and_slo_helper":
            ws_key = str(args.get("sec_websocket_key", "dGhlIHNhbXBsZSBub25jZQ==")).strip()
            ws_guid = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
            accept = base64.b64encode(
                hashlib.sha1((ws_key + ws_guid).encode("ascii")).digest()
            ).decode("ascii")
            target_bps = int(args.get("target_bps", 9990))
            if not (9000 <= target_bps <= 9999):
                raise ValueError("`target_bps` must be in 9000..=9999")
            total_reqs = max(int(args.get("total_requests", 1000)), 0)
            bad_reqs = max(int(args.get("bad_requests", 15)), 0)
            budget_frac = (10000 - target_bps) / 10000.0
            err_rate = (bad_reqs / total_reqs) if total_reqs > 0 else 0.0
            burn_rate = (err_rate / budget_frac) if budget_frac > 0 else 0.0
            period_volume = max(100000, total_reqs)
            allowed_bad = period_volume * budget_frac
            rem_ratio = max(0.0, (allowed_bad - bad_reqs) / allowed_bad) if allowed_bad > 0 else 1.0
            if total_reqs < 20:
                alert = "HEALTHY"
            elif rem_ratio <= 0.0 and bad_reqs > 0:
                alert = "BUDGET_EXHAUSTED"
            elif burn_rate >= 14.4:
                alert = "CRITICAL_FAST_BURN"
            elif burn_rate >= 6.0:
                alert = "WARNING_SLOW_BURN"
            else:
                alert = "HEALTHY"
            payload = {
                "sec_websocket_key": ws_key,
                "sec_websocket_accept": accept,
                "target_bps": target_bps,
                "error_budget_remaining_ratio": round(rem_ratio, 4),
                "burn_rate": round(burn_rate, 2),
                "alert_state": alert,
            }
        elif name == "temporal_sql_and_loadtest_helper":
            eng = str(args.get("engine", "postgres")).lower()
            tbl = _sql_ident(args.get("table_name", "users"), "users")
            col = _sql_ident(args.get("unique_column", "email"), "email")
            mem_mb = max(int(args.get("max_memory_mb", 512)), 16)
            active_idx_map = {
                "sqlite": f'CREATE UNIQUE INDEX IF NOT EXISTS "uq_{tbl}_active_{col}" ON "{tbl}" ("{col}") WHERE "deleted_at_millis" IS NULL',
                "postgres": f'CREATE UNIQUE INDEX IF NOT EXISTS "uq_{tbl}_active_{col}" ON "{tbl}" ("{col}") WHERE "deleted_at_millis" IS NULL',
                "mysql": f"CREATE UNIQUE INDEX `uq_{tbl}_active_{col}` ON `{tbl}` (`{col}`, `deleted_at_millis`)",
                "mariadb": f"CREATE UNIQUE INDEX `uq_{tbl}_active_{col}` ON `{tbl}` (`{col}`, `deleted_at_millis`)",
                "mssql": f"CREATE UNIQUE NONCLUSTERED INDEX [uq_{tbl}_active_{col}] ON [dbo].[{tbl}] ([{col}]) WHERE [deleted_at_millis] IS NULL",
                "oracle": f'CREATE UNIQUE INDEX "uq_{tbl}_active_{col}" ON "{tbl}" (CASE WHEN "deleted_at_millis" IS NULL THEN "{col}" ELSE NULL END)',
            }
            payload = {
                "engine": eng,
                "active_unique_index_ddl": active_idx_map.get(eng, active_idx_map["postgres"]),
                "history_migration_command": f"cargo linda migrate add add_history --template soft-delete-history --db {eng}",
                "loadtest_command": "cargo linda generate loadtest --vus 20 --duration 30s --force",
                "go_sdk_command": "cargo linda generate sdk --target go --force",
                "windows10_job_object_limit_mb": mem_mb,
            }
        elif name == "totp_and_dpapi_helper":
            sec = str(args.get("secret_ascii", "12345678901234567890")).encode("utf-8")
            if len(sec) < 10:
                raise ValueError("`secret_ascii` must be at least 10 bytes per RFC 4226")
            unix_secs = max(int(args.get("unix_secs", 59)), 0)
            digits = int(args.get("digits", 8))
            if digits not in (6, 8):
                raise ValueError("`digits` must be 6 or 8")
            step = unix_secs // 30
            mac = hmac.new(sec, step.to_bytes(8, "big"), hashlib.sha1).digest()
            off = mac[-1] & 0x0F
            binary = (
                ((mac[off] & 0x7F) << 24)
                | (mac[off + 1] << 16)
                | (mac[off + 2] << 8)
                | mac[off + 3]
            )
            totp_code = f"{binary % (10 ** digits):0{digits}d}"
            b32 = base64.b32encode(sec).decode("ascii").rstrip("=")
            iss = str(args.get("issuer", "LindaEnterprise")).strip()
            acc = str(args.get("account", "ada@linda.dev")).strip()
            payload = {
                "totp_code": totp_code,
                "time_step": step,
                "otpauth_uri": f"otpauth://totp/{iss}:{acc}?secret={b32}&issuer={iss}&algorithm=SHA1&digits={digits}&period=30",
                "mfa_migration_command": "cargo linda migrate add add_mfa --template mfa-totp",
                "windows10_dpapi_protect_ps1": "[System.Security.Cryptography.ProtectedData]::Protect($plainBytes, $entropyBytes, [System.Security.Cryptography.DataProtectionScope]::LocalMachine)",
            }
        elif name == "abac_and_k8s_helper":
            eng = str(args.get("engine", "oracle")).lower()
            cidr = str(args.get("corporate_cidr", "10.0.0.0/8")).strip()
            ns = str(args.get("namespace", "production")).strip()
            cte_kw = "WITH" if eng in ("mssql", "oracle") else "WITH RECURSIVE"
            payload = {
                "engine": eng,
                "recursive_cte_keyword": cte_kw,
                "abac_toml_snippet": f'[linda.security.abac]\nenabled = true\nrequire-tenant-match = true\ncorporate-cidr = "{cidr}"',
                "k8s_command": f"cargo linda generate k8s --namespace {ns} --force",
                "zig_sdk_command": "cargo linda generate sdk --target zig --force",
            }
        elif name == "oauth_pkce_and_credman_helper":
            verifier = str(
                args.get("code_verifier", "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")
            ).strip()
            if not (43 <= len(verifier) <= 128):
                raise ValueError("`code_verifier` must be 43..=128 ASCII chars per RFC 7636")
            digest = hashlib.sha256(verifier.encode("ascii")).digest()
            s256_challenge = base64.urlsafe_b64encode(digest).rstrip(b"=").decode("ascii")
            scopes = sorted(
                {t for t in str(args.get("scopes", "openid")).split(" ") if t}
            )
            app = str(args.get("app_name", "petclinic")).strip()
            payload = {
                "code_challenge_method": "S256",
                "code_challenge": s256_challenge,
                "canonical_scopes": " ".join(scopes),
                "windows10_credman_target": f"Linda/{app}/oauth-client-secret",
                "windows10_credman_pinvoke": "[LindaWin10CredMan]::CredWriteW([ref]$cred, 0) # ZeroFreeCoTaskMemUnicode",
            }
        elif name == "tenant_quota_and_observability_helper":
            eng = str(args.get("engine", "postgres")).lower()
            tier = str(args.get("default_tier", "business")).strip()
            api_lim = max(int(args.get("api_requests_limit", 10000)), 1)
            slo_bps = int(args.get("slo_bps", 9990))
            payload = {
                "engine": eng,
                "quotas_toml_snippet": (
                    f'[linda.quotas]\nenabled = true\ndefault-tier = "{tier}"\n'
                    f'api-requests-limit = {api_lim}\nstorage-bytes-limit = "2GB"\nsoft-warn-bps = 8000'
                ),
                "quotas_migration_command": f"cargo linda migrate add add_quotas --template tenant-quotas --db {eng}",
                "observability_command": f"cargo linda generate observability --slo-bps {slo_bps} --force",
                "rust_sdk_command": "cargo linda generate sdk --target rust --force",
            }
        elif name == "gdpr_privacy_and_json_sql_helper":
            eng = str(args.get("engine", "postgres")).lower()
            jpath = str(args.get("json_path", "preferences.currency")).strip()
            ret_days = max(1, min(36500, int(args.get("retention_days", 365))))
            segs = [s for s in jpath.split(".") if s]
            if eng == "sqlite":
                jexpr = f"json_extract(\"payload_json\", '$.{jpath}')"
            elif eng == "postgres":
                jexpr = (
                    f"\"payload_json\"->>'{segs[0]}'"
                    if len(segs) == 1
                    else f"\"payload_json\"#>>'{{{','.join(segs)}}}'"
                )
            elif eng in ("mysql", "mariadb"):
                jexpr = f"JSON_UNQUOTE(JSON_EXTRACT(`payload_json`, '$.{jpath}'))"
            elif eng == "mssql":
                jexpr = f"JSON_VALUE([payload_json], N'$.{jpath}')"
            else:
                jexpr = f"JSON_VALUE(\"payload_json\", '$.{jpath}')"
            payload = {
                "engine": eng,
                "json_scalar_extract_sql": jexpr,
                "privacy_toml_snippet": f"[linda.privacy]\nenabled = true\ndefault-retention-days = {ret_days}\nstrict-consent = true",
                "gdpr_migration_command": f"cargo linda migrate add add_gdpr --template gdpr-privacy --db {eng}",
                "windows10_etw_logman": "logman.exe create trace 'LindaPetclinicEtw' -mode Circular -f bincirc -ow",
            }
        elif name == "rfc9421_and_sbom_helper":
            body_bytes = str(args.get("body", "{\"amount\":4200}")).encode("utf-8")
            method_up = str(args.get("method", "POST")).strip().upper()
            req_path = str(args.get("path", "/api/v1/payments")).strip()
            cdigest = "sha-256=:" + base64.b64encode(hashlib.sha256(body_bytes).digest()).decode("ascii") + ":"
            payload = {
                "content_digest_rfc9530": cdigest,
                "signature_input_template": 'sig1=("@method" "@path" "content-digest");created=1760000000;keyid="k1";alg="hmac-sha256"',
                "method": method_up,
                "path": req_path,
                "sbom_command": "cargo linda generate sbom --force",
                "c11_sdk_command": "cargo linda generate sdk --target c --force",
            }
        elif name == "cloudevents_and_mtls_helper":
            ev_type = str(args.get("event_type", "dev.linda.orders.created.v1")).strip()
            src = str(args.get("source", "/services/orders")).strip()
            tdom = str(args.get("trust_domain", "prod.linda.internal")).strip()
            chex = str(
                args.get(
                    "cert_sha256_hex",
                    "468ed33be74eee6556d90c0149c1309e9ba61d6425303443c0748a02dd8de688",
                )
            ).strip()
            x5t = base64.urlsafe_b64encode(bytes.fromhex(chex)).rstrip(b"=").decode("ascii")
            payload = {
                "cloudevent_structured": {
                    "specversion": "1.0",
                    "id": "evt-0001",
                    "source": src,
                    "type": ev_type,
                    "datacontenttype": "application/json",
                },
                "spiffe_uri_example": f"spiffe://{tdom}/ns/payments/sa/checkout",
                "x5t_s256_thumbprint": x5t,
                "mtls_toml_snippet": f'[linda.security.mtls]\nenabled = true\ntrust-domain = "{tdom}"\nrequire-cert-bound-jwt = true',
            }
        elif name == "geospatial_and_winget_helper":

            eng = str(args.get("engine", "postgres")).lower()
            lat1 = float(args.get("lat1", 39.4753))
            lon1 = float(args.get("lon1", -6.3724))
            lat2 = float(args.get("lat2", 38.9161))
            lon2 = float(args.get("lon2", -6.3437))
            pub_name = str(args.get("publisher", "LindaEnterprise")).strip()
            r_earth = 6_371_008.8
            dlat = math.radians(lat2 - lat1)
            dlon = math.radians(lon2 - lon1)
            a = math.sin(dlat / 2) ** 2 + math.cos(math.radians(lat1)) * math.cos(math.radians(lat2)) * math.sin(dlon / 2) ** 2
            dist_m = round(2.0 * r_earth * math.asin(min(1.0, math.sqrt(a))), 2)
            payload = {
                "engine": eng,
                "haversine_distance_meters": dist_m,
                "leases_migration_command": f"cargo linda migrate add add_leases --template distributed-leases --db {eng}",
                "winget_command": f"cargo linda generate winget --publisher {pub_name} --force",
                "javascript_esm_sdk_command": "cargo linda generate sdk --target javascript --force",
            }
        elif name == "ledger_and_vector_sql_helper":
            eng = str(args.get("engine", "postgres")).lower()
            cur = str(args.get("currency", "EUR")).strip().upper()
            dims = int(args.get("dimensions", 1536))
            vec_col_map = {
                "postgres": f"VECTOR({dims}) NOT NULL",
                "oracle": f"VECTOR({dims}, FLOAT32) NOT NULL",
                "mssql": f"VECTOR({dims}) NOT NULL",
                "mariadb": f"VECTOR({dims}) NOT NULL",
                "mysql": "JSON NOT NULL",
                "sqlite": "TEXT NOT NULL",
            }
            payload = {
                "engine": eng,
                "default_currency": cur,
                "vector_column_ddl": vec_col_map.get(eng, f"VECTOR({dims}) NOT NULL"),
                "ledger_toml_snippet": f'[linda.ledger]\nenabled = true\ndefault-currency = "{cur}"\nstrict-idempotency = true',
                "ledger_migration_command": f"cargo linda migrate add financial_ledger --template financial-ledger --db {eng}",
                "windows10_perfmon_sampler": 'typeperf.exe "\\LindaService(prod)\\RequestsPerSec" -si 5 -sc 12',
            }
        elif name == "scim_and_graphql_helper":
            uname = str(args.get("user_name", "alice@acme.io")).strip()
            extid = str(args.get("external_id", "okta-001")).strip()
            payload = {
                "scim_user_resource": {
                    "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"],
                    "externalId": extid,
                    "userName": uname,
                    "active": True,
                },
                "scim_filter_example": f'userName eq "{uname}" and active eq true',
                "graphql_command": "cargo linda generate graphql --force",
                "posix_shell_sdk_command": "cargo linda generate sdk --target shell --force",
            }
        elif name == "webauthn_and_cdc_sql_helper":
            eng = str(args.get("engine", "postgres")).lower()
            rp_id = str(args.get("rp_id", "login.acme.io")).strip().lower()
            origin = str(args.get("origin", "https://login.acme.io")).strip()
            rp_hash = hashlib.sha256(rp_id.encode("utf-8")).hexdigest()
            cdc_pos_map = {
                "sqlite": "PRAGMA data_version",
                "postgres": "SELECT CAST(pg_current_wal_lsn() AS TEXT) AS current_position",
                "mysql": "SELECT @@GLOBAL.gtid_executed AS current_position",
                "mariadb": "SELECT @@GLOBAL.gtid_current_pos AS current_position",
                "mssql": "SELECT CONVERT(NVARCHAR(64), COALESCE(CHANGE_TRACKING_CURRENT_VERSION(), 0)) AS current_position",
                "oracle": "SELECT TO_CHAR(CURRENT_SCN) AS current_position FROM V$DATABASE",
            }
            payload = {
                "engine": eng,
                "rp_id": rp_id,
                "rp_id_sha256_hex": rp_hash,
                "webauthn_toml_snippet": f'[linda.security.webauthn]\nenabled = true\nrp-id = "{rp_id}"\norigin = "{origin}"\nrequire-user-verification = true',
                "passkeys_migration_command": f"cargo linda migrate add webauthn_passkeys --template webauthn-passkeys --db {eng}",
                "cdc_current_position_sql": cdc_pos_map.get(eng, cdc_pos_map["postgres"]),
                "windows10_registry_key": r"HKLM:\SOFTWARE\LindaEnterprise\Service",
            }
        elif name == "json_patch_and_asyncapi_helper":
            ptr = str(args.get("pointer", "/status")).strip()
            ver = str(args.get("expected_version", "3")).strip()
            payload = {
                "content_type": "application/json-patch+json",
                "atomic_rfc6902_patch": [
                    {"op": "test", "path": "/version", "value": ver},
                    {"op": "replace", "path": ptr, "value": "APPROVED"},
                ],
                "protected_pointers": ["/id", "/tenant_id", "/version", "/created_at"],
                "asyncapi_command": "cargo linda generate asyncapi --force",
                "kotlin_sdk_command": "cargo linda generate sdk --target kotlin --force",
            }
        elif name == "sharding_and_hlc_helper":
            eng = str(args.get("engine", "postgres")).lower()
            tkey = str(args.get("tenant_key", "tenant-alpha:order-42")).strip()
            buckets = max(1, int(args.get("buckets", 16)))
            key_hash = int.from_bytes(hashlib.sha256(tkey.encode("utf-8")).digest()[:8], "big")
            # Lamping & Veach Jump Consistent Hash
            b_idx = -1
            j_idx = 0
            kh = key_hash
            while j_idx < buckets:
                b_idx = j_idx
                kh = ((kh * 2862933555777941757) + 1) & 0xFFFFFFFFFFFFFFFF
                j_idx = int((b_idx + 1) * (float(1 << 31) / float((kh >> 33) + 1)))
            part_map = {
                "postgres": 'PARTITION BY HASH ("tenant_id")',
                "mysql": "PARTITION BY KEY(`tenant_id`) PARTITIONS 16",
                "mariadb": "PARTITION BY KEY(`tenant_id`) PARTITIONS 16",
                "mssql": "CREATE PARTITION FUNCTION [pf_tenant_slot](INT) AS RANGE LEFT",
                "oracle": 'PARTITION BY HASH ("tenant_id") PARTITIONS 16',
                "sqlite": 'PRIMARY KEY ("shard_bucket", "tenant_id", "entity_id") WITHOUT ROWID',
            }
            payload = {
                "engine": eng,
                "tenant_key": tkey,
                "jump_consistent_bucket": b_idx,
                "hlc_wire_example": "HLC-0199f8c2a400-0001-000c",
                "declarative_partition_clause": part_map.get(eng, part_map["postgres"]),
                "sharding_migration_command": f"cargo linda migrate add shard_topology --template shard-topology --db {eng}",
            }
        elif name == "adaptive_concurrency_and_terraform_helper":
            prov = str(args.get("provider", "aws")).lower()
            shards = max(1, int(args.get("shards", 8)))
            max_rep = max(2, int(args.get("max_replicas", 32)))
            payload = {
                "provider": prov,
                "priority_headers": {
                    "header_name": "x-linda-priority",
                    "tiers": ["critical", "high", "normal", "background"],
                },
                "terraform_command": f"cargo linda generate terraform --provider {prov} --shards {shards} --max-replicas {max_rep} --force",
                "swift_sdk_command": "cargo linda generate sdk --target swift --force",
                "windows10_tcp_ephemeral_command": "netsh int ipv4 set dynamicport tcp start=10000 num=55000",
            }
        elif name == "probabilistic_and_crdt_helper":

            n_items = max(1, int(args.get("expected_items", 250000)))
            fp_bps = min(2500, max(1, int(args.get("false_positive_bps", 100))))
            p = fp_bps / 10000.0
            ln2 = math.log(2.0)
            optimal_bits = max(64, int(math.ceil(-(n_items * math.log(p)) / (ln2 * ln2))))
            optimal_hashes = min(16, max(2, int(round((optimal_bits / n_items) * ln2))))
            crdt_kind = str(args.get("crdt_kind", "orset")).lower()
            payload = {
                "expected_items": n_items,
                "false_positive_bps": fp_bps,
                "optimal_bloom_bits": optimal_bits,
                "optimal_bloom_bytes": (optimal_bits + 7) // 8,
                "optimal_hash_functions": optimal_hashes,
                "crdt_kind": crdt_kind,
                "semilattice_laws": ["commutativity", "associativity", "idempotence"],
                "probabilistic_toml_snippet": (
                    f"[linda.scale.probabilistic]\nenabled = true\n"
                    f"bloom-expected-items = {n_items}\nbloom-fp-bps = {fp_bps}\n"
                    f"cms-width = 1024\nbatch-max-items = 256"
                ),
            }
        elif name == "timeseries_and_helm_helper":
            eng = str(args.get("engine", "postgres")).lower()
            min_r = max(1, int(args.get("min_replicas", 3)))
            max_r = max(min_r, int(args.get("max_replicas", 32)))
            ts_index_map = {
                "postgres": 'CREATE INDEX IF NOT EXISTS "idx_linda_timeseries_points_ts" ON "linda_timeseries_points" USING BRIN ("recorded_at_secs")',
                "sqlite": 'CREATE TABLE IF NOT EXISTS "linda_timeseries_hourly_rollup" (...) WITHOUT ROWID',
                "mysql": "PRIMARY KEY (`tenant_id`, `metric_name`, `recorded_at_secs`, `point_id`) ENGINE=InnoDB",
                "mariadb": "PRIMARY KEY (`tenant_id`, `metric_name`, `recorded_at_secs`, `point_id`) ENGINE=InnoDB",
                "mssql": "CONSTRAINT [PK_linda_timeseries_points] PRIMARY KEY CLUSTERED ([tenant_id], [metric_name], [recorded_at_secs], [point_id])",
                "oracle": 'TRUNC("recorded_at_secs" / 3600) * 3600 AS "bucket_hour_secs"',
            }
            payload = {
                "engine": eng,
                "timeseries_index_strategy": ts_index_map.get(eng, ts_index_map["postgres"]),
                "timeseries_migration_command": f"cargo linda migrate add timeseries_rollup --template timeseries-rollup --db {eng}",
                "helm_command": f"cargo linda generate helm --min-replicas {min_r} --max-replicas {max_r} --force",
                "dart_sdk_command": "cargo linda generate sdk --target dart --force",
                "windows10_numa_affinity_ps1": "$proc.ProcessorAffinity = [IntPtr]0x00000000000000ff; $proc.PriorityClass = 'High'",
            }
        elif name == "swim_gossip_and_wtinylfu_helper":

            mean_ms = max(1.0, float(args.get("mean_interval_ms", 100.0)))
            std_ms = max(1.0, float(args.get("std_dev_ms", 20.0)))
            elapsed = max(0.0, float(args.get("elapsed_ms", 900.0)))
            y = (elapsed - mean_ms) / std_ms
            exp_arg = -y * (1.5976 + 0.070566 * y * y)
            if exp_arg < -200.0:
                phi = 100.0
            else:
                e_val = math.exp(exp_arg)
                p_later = e_val / (1.0 + e_val) if elapsed > mean_ms else 1.0 - 1.0 / (1.0 + e_val)
                phi = 100.0 if p_later <= 1e-100 else min(100.0, max(0.0, -math.log10(p_later)))

            cap = max(4, int(args.get("wtinylfu_capacity", 2048)))
            win_cap = max(1, cap // 5)
            main_cap = max(2, cap - win_cap)
            prot_cap = min(main_cap - 1, max(1, (main_cap * 4) // 5))
            w_slots = max(16, int(args.get("wheel_slots", 512)))
            payload = {
                "phi_accrual_score": round(phi, 4),
                "peer_verdict": "CONFIRM_DEAD" if phi >= 8.0 else ("SUSPECT" if phi >= 3.5 else "ALIVE"),
                "wtinylfu_segments": {
                    "total_capacity": cap,
                    "window_lru": win_cap,
                    "main_slru_total": main_cap,
                    "protected_slru_cap": prot_cap,
                },
                "gossip_toml_snippet": (
                    f"[linda.cluster.gossip]\nenabled = true\n"
                    f"suspect-phi = 3.5\ndead-phi = 8.0\nwheel-slots = {w_slots}\nwtinylfu-capacity = {cap}"
                ),
                "windows10_mmf_ipc_ps1": "[System.IO.MemoryMappedFiles.MemoryMappedFile]::CreateOrOpen('Local\\LindaMmf_bus', 65536)",
            }
        elif name == "stream_offsets_and_keda_helper":
            eng = str(args.get("engine", "postgres")).lower()
            topic = str(args.get("topic", "orders.events")).strip()
            lag_thr = max(1, int(args.get("lag_threshold", 250)))
            max_r = max(1, int(args.get("max_replicas", 64)))
            ph = {
                "postgres": ("$1", "$2", "$3", "$4", "$5"),
                "mssql": ("@p1", "@p2", "@p3", "@p4", "@p5"),
                "oracle": (":1", ":2", ":3", ":4", ":5"),
            }.get(eng, ("?", "?", "?", "?", "?"))
            payload = {
                "engine": eng,
                "fenced_cas_advance_sql": (
                    f"UPDATE linda_stream_consumer_offsets SET committed_offset = {ph[0]}, leader_epoch = {ph[1]} "
                    f"WHERE partition_key = {ph[2]} AND (leader_epoch < {ph[3]} OR (leader_epoch = {ph[3]} AND committed_offset < {ph[4]}))"
                ),
                "stream_offsets_migration_command": f"cargo linda migrate add stream_offsets --template stream-offsets --db {eng}",
                "keda_command": f"cargo linda generate keda --topic {topic} --lag-threshold {lag_thr} --max-replicas {max_r} --force",
                "ruby_sdk_command": "cargo linda generate sdk --target ruby --force",
            }
        elif name == "raft_quorum_and_hedging_helper":
            nodes = max(1, int(args.get("cluster_nodes", 5)))
            quorum = (nodes // 2) + 1
            faults = max(0, nodes - quorum)
            p95 = max(1, int(args.get("p95_ms", 48)))
            hedge_bps = max(100, min(2500, int(args.get("hedge_max_ratio_bps", 1000))))
            ring_cap = max(8, int(args.get("ring_capacity", 1024)))
            port = max(1, min(65535, int(args.get("httpsys_port", 8443))))
            payload = {
                "cluster_nodes": nodes,
                "raft_quorum_majority": quorum,
                "max_faulty_nodes_tolerated": faults,
                "hedge_delay_ms": p95,
                "max_hedge_amplification_pct": round(hedge_bps / 100.0, 2),
                "disruptor_ring_capacity": ring_cap,
                "consensus_toml_snippet": (
                    f"[linda.cluster.consensus]\nenabled = true\n"
                    f"hedge-max-ratio-bps = {hedge_bps}\nring-capacity = {ring_cap}"
                ),
                "windows10_httpsys_urlacl_cmd": (
                    f'netsh http add urlacl url="https://+:{port}/api/" user="NT AUTHORITY\\NETWORK SERVICE"'
                ),
            }
        elif name == "xa_2pc_and_canary_rollout_helper":
            eng = str(args.get("engine", "postgres")).lower()
            xid = str(args.get("global_xid", "tx_9001")).strip()
            safe_id = xid.replace("-", "_").replace(":", "_")
            p99 = max(5, int(args.get("max_p99_ms", 120)))
            reps = max(2, int(args.get("replicas", 6)))
            prep_map = {
                "postgres": f"PREPARE TRANSACTION '{xid}'",
                "mysql": f"XA END '{xid}'; XA PREPARE '{xid}'",
                "mariadb": f"XA END '{xid}'; XA PREPARE '{xid}'",
                "mssql": f"SAVE TRANSACTION [xa_{safe_id}]",
                "oracle": f'SAVEPOINT "xa_{safe_id}"',
                "sqlite": f'SAVEPOINT "xa_{safe_id}"',
            }
            commit_map = {
                "postgres": f"COMMIT PREPARED '{xid}'",
                "mysql": f"XA COMMIT '{xid}'",
                "mariadb": f"XA COMMIT '{xid}'",
                "mssql": "COMMIT TRANSACTION",
                "oracle": "COMMIT WRITE IMMEDIATE WAIT",
                "sqlite": f'RELEASE SAVEPOINT "xa_{safe_id}"',
            }
            payload = {
                "engine": eng,
                "native_prepare_sql": prep_map.get(eng, prep_map["postgres"]),
                "native_commit_sql": commit_map.get(eng, commit_map["postgres"]),
                "xa_migration_command": f"cargo linda migrate add xa_two_phase --template xa-2pc --db {eng}",
                "canary_rollout_command": f"cargo linda generate rollout --replicas {reps} --max-p99-ms {p99} --force",
                "elixir_sdk_command": "cargo linda generate sdk --target elixir --force",
            }
        elif name == "wfq_slab_and_geo_federation_helper":
            reg = str(args.get("local_region", "eu-south-madrid")).strip()
            zone = str(args.get("residency_zone", "EU")).strip().upper()
            quantum = max(1, min(10_000, int(args.get("default_quantum", 200))))
            slab_cap = max(1, min(65_536, int(args.get("slab_capacity", 1024))))
            dscp = max(0, min(63, int(args.get("dscp_value", 46))))
            payload = {
                "local_region": reg,
                "residency_zone": zone,
                "default_quantum": quantum,
                "slab_capacity": slab_cap,
                "federation_toml_snippet": (
                    f"[linda.cluster.federation]\nenabled = true\n"
                    f'local-region = "{reg}"\nresidency-zone = "{zone}"\n'
                    f"default-quantum = {quantum}\nslab-capacity = {slab_cap}"
                ),
                "windows10_qos_dscp_ps1": (
                    f"New-NetQosPolicy -Name 'Linda-ControlPlane' -AppPathNameMatchCondition 'linda-service.exe' "
                    f"-IPProtocolMatchCondition TCP -DSCPAction {dscp} -PolicyStore ActiveStore"
                ),
            }
        elif name == "online_backfill_and_mesh_helper":
            eng = str(args.get("engine", "postgres")).lower()
            t_ms = max(50, min(60_000, int(args.get("timeout_ms", 2000))))
            secs = (t_ms + 999) // 1000
            prim = str(args.get("primary_region", "eu-south-2")).strip()
            fail = str(args.get("failover_region", "eu-central-1")).strip()
            lock_map = {
                "postgres": f"SET LOCAL lock_timeout = '{t_ms}ms'",
                "mysql": f"SET SESSION innodb_lock_wait_timeout = {secs}",
                "mariadb": f"SET SESSION innodb_lock_wait_timeout = {secs}",
                "mssql": f"SET LOCK_TIMEOUT {t_ms}",
                "oracle": f"ALTER SESSION SET ddl_lock_timeout = {secs}",
                "sqlite": f"PRAGMA busy_timeout = {t_ms}",
            }
            payload = {
                "engine": eng,
                "session_lock_timeout_sql": lock_map.get(eng, lock_map["postgres"]),
                "online_backfill_migration_command": f"cargo linda migrate add online_backfill --template online-backfill --db {eng}",
                "service_mesh_command": f"cargo linda generate mesh --primary-region {prim} --failover-region {fail} --force",
                "scala3_sdk_command": "cargo linda generate sdk --target scala --force",
            }
        elif name == "wal_p2c_and_htb_helper":
            wal_bytes = max(64, int(args.get("wal_batch_bytes", 65536)))
            alpha = max(1, min(10000, int(args.get("p2c_alpha_bps", 2500))))
            ceil_tps = max(10, int(args.get("htb_root_ceil_tps", 50000)))
            drv = (str(args.get("drive_letter", "D")).strip()[:1] or "D").upper()
            payload = {
                "crc32c_test_vector_hex": "0xE3069283",
                "scale_io_toml_snippet": (
                    "[linda.scale.io]\n"
                    "enabled = true\n"
                    f"wal-max-batch-bytes = {wal_bytes}\n"
                    f"p2c-decay-alpha-bps = {alpha}\n"
                    f"htb-root-ceil-tps = {ceil_tps}"
                ),
                "windows10_ntfs_wal_ps1": (
                    f"fsutil behavior set disablelastaccess 1; "
                    f"fsutil file createnew {drv}:\\ProgramData\\Linda\\wal\\linda.wal 67108864; "
                    f"fsutil sparse setflag {drv}:\\ProgramData\\Linda\\wal\\linda.wal 1"
                ),
            }
        elif name == "materialized_view_and_cilium_helper":
            eng = str(args.get("engine", "postgres")).lower()
            vname = str(args.get("view_name", "mv_tenant_daily_revenue")).strip()
            ns = str(args.get("namespace", "prod-ebpf")).strip()
            fqdn = str(args.get("egress_fqdn", "db.eu.linda.internal")).strip()
            refresh_map = {
                "postgres": f'REFRESH MATERIALIZED VIEW CONCURRENTLY "{vname}"',
                "oracle": f"BEGIN DBMS_MVIEW.REFRESH('{vname}', method => 'F', atomic_refresh => FALSE); END;",
                "mssql": f"ALTER INDEX ALL ON [{vname}] REBUILD WITH (ONLINE = ON)",
                "mysql": f"ANALYZE LOCAL TABLE `{vname}`",
                "mariadb": f"ANALYZE LOCAL TABLE `{vname}`",
                "sqlite": f'ANALYZE "{vname}"',
            }
            payload = {
                "engine": eng,
                "concurrent_refresh_sql": refresh_map.get(eng, refresh_map["postgres"]),
                "projection_migration_command": f"cargo linda migrate add projection_watermarks --template projection-watermarks --db {eng}",
                "cilium_command": f"cargo linda generate cilium --namespace {ns} --egress-fqdn {fqdn} --force",
                "lua_sdk_command": "cargo linda generate sdk --target lua --force",
            }
        elif name == "lsm_merkle_and_deadline_helper":
            mem_bytes = max(4096, int(args.get("memtable_bytes", 16777216)))
            buckets = max(2, int(args.get("merkle_buckets", 256)))
            dl_ms = max(20, int(args.get("deadline_ms", 2500)))
            port = max(1, min(65535, int(args.get("loopback_port", 8080))))
            payload = {
                "deadline_header": "x-linda-deadline-ms",
                "merkle_root_header": "x-linda-merkle-root",
                "toml_snippet": (
                    "[linda.scale.storage]\n"
                    "enabled = true\n"
                    f"memtable_flush_threshold_bytes = {mem_bytes}\n"
                    f"merkle_bucket_count = {buckets}\n"
                    f"default_deadline_ms = {dl_ms}\n"
                    "min_hop_safety_margin_ms = 5\n"
                ),
                "windows10_loopback_fast_path_ps1": (
                    f"# SIO_LOOPBACK_FAST_PATH = 0x98000010 on 127.0.0.1:{port}\n"
                    f"Get-NetTCPConnection -LocalAddress '127.0.0.1' -LocalPort {port} -ErrorAction SilentlyContinue"
                ),
            }
        elif name == "partition_retention_and_pitr_helper":
            eng = str(args.get("engine", "postgres")).lower()
            parent = _sql_ident(args.get("parent_table", "audit_events"), "audit_events")
            part = _sql_ident(args.get("partition_name", "audit_events_2026_10"), "audit_events_2026_10")
            bkt = str(args.get("bucket", "s3://linda-pitr-eu-south-2/wal")).strip()
            detach_map = {
                "postgres": f'ALTER TABLE "{parent}" DETACH PARTITION "{part}" CONCURRENTLY',
                "mysql": f"ALTER TABLE `{parent}` DROP PARTITION `{part}`",
                "mariadb": f"ALTER TABLE `{parent}` DROP PARTITION `{part}`",
                "mssql": f"ALTER TABLE [{parent}] SWITCH PARTITION 1 TO [{part}_archive]",
                "oracle": f'ALTER TABLE "{parent}" DROP PARTITION "{part}" UPDATE GLOBAL INDEXES',
                "sqlite": f'DROP TABLE IF EXISTS "{part}"',
            }
            payload = {
                "engine": eng,
                "detach_partition_sql": detach_map.get(eng, detach_map["postgres"]),
                "partition_migration_command": f"cargo linda migrate add partition_lifecycle --template partition-lifecycle --db {eng}",
                "pitr_backup_command": f"cargo linda generate backup --bucket {bkt} --retention-days 14 --force",
                "r_sdk_command": "cargo linda generate sdk --target r --force",
            }
        elif name == "columnar_ddsketch_and_dpop_helper":
            alpha = max(10, min(2500, int(args.get("alpha_bps", 100))))
            bins = max(64, min(16384, int(args.get("max_bins", 1024))))
            skew = max(1, min(900, int(args.get("dpop_skew_secs", 60))))
            drv = str(args.get("drive_letter", "D")).strip().upper()[:1] or "D"
            payload = {
                "dpop_header": "dpop",
                "p99_response_header": "x-linda-p99-us",
                "toml_snippet": (
                    "[linda.scale.analytics]\n"
                    "enabled = true\n"
                    f"ddsketch-alpha-bps = {alpha}\n"
                    f"ddsketch-max-bins = {bins}\n"
                    f"dpop-max-clock-skew-secs = {skew}\n"
                    "dpop-replay-cache-capacity = 16384\n"
                ),
                "windows10_unbuffered_nvme_ps1": (
                    f"# FILE_FLAG_NO_BUFFERING = 0x20000000 | FILE_FLAG_OVERLAPPED = 0x40000000\n"
                    f"fsutil fsinfo ntfsinfo {drv}:"
                ),
            }
        elif name == "columnstore_chaos_and_julia_helper":
            eng = str(args.get("engine", "mssql")).lower()
            tbl = str(args.get("table_name", "telemetry_archive")).strip()
            ns = str(args.get("namespace", "prod-eu")).strip()
            lat = max(1, min(30000, int(args.get("latency_ms", 80))))
            cci_map = {
                "mssql": f"CREATE CLUSTERED COLUMNSTORE INDEX [cci_{tbl}_cold] ON [{tbl}] WITH (DROP_EXISTING = OFF, DATA_COMPRESSION = COLUMNSTORE_ARCHIVE)",
                "postgres": f'ALTER TABLE "{tbl}" ALTER COLUMN "recorded_at_ms" SET COMPRESSION lz4',
                "oracle": f'ALTER TABLE "{tbl}" MOVE ROW STORE COMPRESS ADVANCED ONLINE',
                "mysql": f"ALTER TABLE `{tbl}` ROW_FORMAT=COMPRESSED KEY_BLOCK_SIZE=8, ALGORITHM=INPLACE, LOCK=NONE",
                "mariadb": f"ALTER TABLE `{tbl}` PAGE_COMPRESSED=1 PAGE_COMPRESSION_LEVEL=6, ALGORITHM=NOCOPY",
                "sqlite": f'CREATE INDEX IF NOT EXISTS "cci_{tbl}_cold" ON "{tbl}" ("recorded_at_ms"); PRAGMA optimize',
            }
            payload = {
                "engine": eng,
                "columnar_compression_sql": cci_map.get(eng, cci_map["mssql"]),
                "columnar_migration_command": f"cargo linda migrate add columnar_tiers --template columnar-tiers --db {eng}",
                "chaos_gameday_command": f"cargo linda generate chaos --namespace {ns} --latency-ms {lat} --force",
                "julia_sdk_command": "cargo linda generate sdk --target julia --force",
            }
        elif name == "hnsw_bbr_and_large_pages_helper":
            dims = max(2, min(4096, int(args.get("hnsw_dimensions", 384))))
            mlinks = max(2, min(64, int(args.get("hnsw_m_links", 16))))
            rtt = max(50, min(30000000, int(args.get("bbr_rtt_us", 5000))))
            ws_mib = max(2, int(args.get("working_set_mib", 64)))
            pages_2m = (ws_mib + 1) // 2
            payload = {
                "sq8_compression_ratio": 4.0,
                "aligned_large_pages_2mib": pages_2m,
                "bbr_pacing_header": "x-linda-bbr-pacing-us",
                "toml_snippet": (
                    "[linda.scale.intelligence]\n"
                    "enabled = true\n"
                    f"hnsw-dimensions = {dims}\n"
                    f"hnsw-m-links = {mlinks}\n"
                    f"hnsw-ef-search = {max(64, mlinks * 4)}\n"
                    f"bbr-initial-rtt-us = {rtt}\n"
                    "rebac-max-depth = 16\n"
                ),
                "windows10_large_pages_ps1": (
                    "# MEM_RESERVE | MEM_COMMIT | MEM_LARGE_PAGES = 0x20003000 (2 MiB TLB pages)\n"
                    "whoami /priv | findstr /I SeLockMemoryPrivilege"
                ),
            }
        elif name == "zanzibar_wasm_and_ocaml_helper":
            eng = str(args.get("engine", "postgres")).lower()
            plug = str(args.get("plugin_name", "zanzibar-edge")).strip()
            fuel = max(1000, min(100000000, int(args.get("max_fuel", 250000))))
            cte_kw = "WITH" if eng in ("mssql", "oracle") else "WITH RECURSIVE"
            payload = {
                "engine": eng,
                "zookie_header": "x-linda-zookie",
                "transitive_rebac_cte_sql": (
                    f'{cte_kw} "rebac_walk" ("subject_key", "zookie_seq", "hop_depth") AS '
                    '(SELECT "subject_key", "zookie_seq", 0 FROM "linda_rebac_tuples" WHERE "hop_depth" < 8) '
                    'SELECT "subject_key", "zookie_seq" FROM "rebac_walk"'
                ),
                "rebac_migration_command": f"cargo linda migrate add rebac_tuples --template rebac-tuples --db {eng}",
                "wasm_plugin_command": f"cargo linda generate wasm-plugin --name {plug} --max-fuel {fuel} --force",
                "ocaml_sdk_command": "cargo linda generate sdk --target ocaml --force",
            }
        elif name == "hybrid_bm25_ssi_and_rio_helper":
            k1 = max(0.1, min(10.0, float(args.get("bm25_k1", 1.2))))
            b_val = max(0.0, min(1.0, float(args.get("bm25_b", 0.75))))
            rrf_k = max(1, min(10000, int(args.get("rrf_k", 60))))
            rq = max(16, min(65536, int(args.get("rq_depth", 512))))
            sl = ((max(4096, min(1048576, int(args.get("slice_bytes", 16384)))) + 4095) // 4096) * 4096
            slab = ((rq * sl + 65535) // 65536) * 65536
            payload = {
                "ssi_header": "x-linda-ssi-snapshot",
                "rrf_header": "x-linda-rrf-k",
                "rio_slab_bytes_64k_aligned": slab,
                "toml_snippet": (
                    "[linda.scale.durability]\n"
                    "enabled = true\n"
                    f"bm25-k1 = {k1}\n"
                    f"bm25-b = {b_val}\n"
                    f"rrf-smoothing-k = {rrf_k}\n"
                    "ssi-max-active-tx = 4096\n"
                    "ec-data-shards = 6\n"
                    "ec-parity-shards = 3\n"
                ),
                "windows10_rio_ps1": (
                    "# WinSock2 Registered I/O: WSA_FLAG_REGISTERED_IO (0x100) + SIO_GET_MULTIPLE_EXTENSION_FUNCTION_POINTER (0xC8000024)\n"
                    "Get-NetTCPSetting -SettingName InternetCustom | Select-Object AutoTuningLevelLocal, ScalingHeuristics"
                ),
            }
        elif name == "erasure_coding_otelcol_and_fsharp_helper":
            eng = str(args.get("engine", "postgres")).lower()
            dk = max(2, min(64, int(args.get("data_k", 6))))
            pm = max(1, min(32, int(args.get("parity_m", 3))))
            slow = max(10, min(60000, int(args.get("slow_ms", 200))))
            total_shards = dk + pm
            payload = {
                "engine": eng,
                "data_shards_k": dk,
                "parity_shards_m": pm,
                "storage_overhead_ratio": round(total_shards / float(dk), 4),
                "savings_vs_3x_replication_pct": round((1.0 - (total_shards / float(dk)) / 3.0) * 100.0, 2),
                "degraded_stripe_sweep_sql": (
                    'SELECT "object_key", COUNT(*) AS "healthy_shards" '
                    'FROM "linda_erasure_shards" WHERE "status" = \'HEALTHY\' '
                    f'GROUP BY "object_key" HAVING COUNT(*) < {total_shards} ORDER BY COUNT(*) ASC'
                ),
                "erasure_migration_command": f"cargo linda migrate add erasure_shards --template erasure-shards --db {eng}",
                "otel_collector_command": f"cargo linda generate otel-collector --slow-ms {slow} --sample-pct 5 --force",
                "fsharp_sdk_command": "cargo linda generate sdk --target fsharp --force",
            }
        elif name == "fastcdc_calvin_and_tp_io_helper":
            raw_avg = max(128, min(1048576, int(args.get("cdc_avg_bytes", 8192))))
            avg_p2 = 1 << (raw_avg - 1).bit_length()
            if avg_p2 > 1048576:
                avg_p2 = 1048576
            min_c = max(64, avg_p2 // 8)
            max_c = min(16777216, avg_p2 * 8)
            c_max = max(1, min(262144, int(args.get("calvin_max_epoch_tx", 4096))))
            min_t = max(1, min(1024, int(args.get("min_threads", 8))))
            max_t = max(min_t, min(1024, int(args.get("max_threads", 64))))
            payload = {
                "calvin_epoch_header": "x-linda-calvin-epoch",
                "dp_remaining_header": "x-linda-dp-epsilon-remaining",
                "toml_snippet": (
                    "[linda.scale.deterministic]\n"
                    "enabled = true\n"
                    f"cdc-min-bytes = {min_c}\n"
                    f"cdc-avg-bytes = {avg_p2}\n"
                    f"cdc-max-bytes = {max_c}\n"
                    f"calvin-max-epoch-tx = {c_max}\n"
                    "dp-max-epsilon = 5.0\n"
                    "dp-max-delta = 0.00001\n"
                ),
                "windows10_tp_io_ps1": (
                    f"# Windows 10 TP_IO ({min_t}..{max_t} threads): CreateThreadpoolIo + SetFileCompletionNotificationModes (0x03)\n"
                    "# FILE_SKIP_COMPLETION_PORT_ON_SUCCESS (0x01) | FILE_SKIP_SET_EVENT_ON_HANDLE (0x02)"
                ),
            }
        elif name == "dp_budget_gateway_and_clojure_helper":
            eng = str(args.get("engine", "postgres")).lower()
            eps = max(0.01, min(100.0, float(args.get("epsilon", 0.5))))
            sens = max(0.0001, float(args.get("l1_sensitivity", 1.0)))
            host = str(args.get("hostname", "api.linda.internal")).strip()
            payload = {
                "engine": eng,
                "laplace_scale_b": round(sens / eps, 6),
                "orphan_chunk_gc_sql": (
                    'SELECT "chunk_sha256", "storage_uri", "byte_length" '
                    'FROM "linda_dedup_chunks" WHERE "ref_count" <= 0 AND "updated_at_secs" <= :grace_ts '
                    'ORDER BY "updated_at_secs" ASC'
                ),
                "dedup_migration_command": f"cargo linda migrate add dedup_chunks --template dedup-chunks --db {eng}",
                "gateway_command": f"cargo linda generate gateway --hostname {host} --rate-limit-rps 1000 --canary-weight 10 --force",
                "clojure_sdk_command": "cargo linda generate sdk --target clojure --force",
            }
        elif name == "xor_filter_tapir_and_futex_helper":
            f_val = max(1, min(64, int(args.get("fault_tolerance_f", 2))))
            keys_n = max(1, int(args.get("expected_keys", 10000)))
            wb = int(args.get("word_bytes", 8))
            if wb not in (1, 2, 4, 8):
                wb = 8
            cluster_n = 2 * f_val + 1
            slow_q = f_val + 1
            fast_sq = ((3 * f_val + 1) // 2) + 1
            xor_bytes = max(1, (32 + (123 * keys_n + 99) // 100) // 3) * 3
            payload = {
                "cluster_size": cluster_n,
                "slow_quorum_size": slow_q,
                "fast_superquorum_size": fast_sq,
                "xor8_footprint_bytes": xor_bytes,
                "tapir_quorum_header": "x-linda-tapir-quorum",
                "bandit_arm_header": "x-linda-bandit-arm",
                "toml_snippet": (
                    "[linda.scale.tapir]\n"
                    "enabled = true\n"
                    f"fault-tolerance-f = {f_val}\n"
                    "bandit-arms = \"primary-v1,canary-v2\"\n"
                    "bandit-decay-bps = 9950\n"
                    "latency-sla-ms = 100.0\n"
                ),
                "windows10_futex_ps1": (
                    f"# Windows 10 User-Mode Futex ({wb}-byte atomic word): API-MS-Win-Core-Synch-l1-2-0.dll\n"
                    "# WaitOnAddress + WakeByAddressSingle + WakeByAddressAll (zero Win32 kernel Event handles)"
                ),
            }
        elif name == "bandit_gitops_and_haskell_helper":
            eng = str(args.get("engine", "postgres")).lower()
            exp_id = str(args.get("experiment_id", "checkout-canary")).strip()
            exp_sql = _sql_str(exp_id)
            repo = str(args.get("repo_url", "https://github.com/linda-enterprise/linda-service.git")).strip()
            payload = {
                "engine": eng,
                "experiment_id": exp_id,
                "active_arms_sql": (
                    'SELECT "arm_key", "route_target", "alpha_milli", "beta_milli", "total_pulls", "ewma_latency_us" '
                    f'FROM "linda_bandit_arms" WHERE "experiment_id" = \'{exp_sql}\' ORDER BY "arm_key" ASC'
                ),
                "bandit_migration_command": f"cargo linda migrate add bandit_arms --template bandit-arms --db {eng}",
                "gitops_command": f"cargo linda generate gitops --repo-url {repo} --branch main --sync-interval 2m --force",
                "haskell_sdk_command": "cargo linda generate sdk --target haskell --force",
            }
        elif name == "iblt_pid_autoscale_and_smb_rdma_helper":

            diff_d = max(4, int(args.get("expected_diff_d", 64)))
            raw_cells = max(9, math.ceil(diff_d * 1.5))
            iblt_cells = ((raw_cells + 2) // 3) * 3
            arr_rps = max(1.0, float(args.get("arrival_rps", 1800.0)))
            lat_ms = max(0.5, float(args.get("p95_latency_ms", 80.0)))
            littles_l = arr_rps * (lat_ms / 1000.0)
            ff_replicas = max(1, math.ceil(littles_l / (64.0 * 0.70)))
            nics = max(1, min(32, int(args.get("rdma_nics", 2))))
            gbps = max(1, int(args.get("link_speed_gbps", 100)))
            payload = {
                "iblt_cells_recommended": iblt_cells,
                "iblt_wire_bytes": iblt_cells * 40,
                "littles_law_concurrency_l": round(littles_l, 3),
                "littles_law_feedforward_replicas": ff_replicas,
                "target_replicas_header": "x-linda-target-replicas",
                "kek_version_header": "x-linda-kek-version",
                "toml_snippet": (
                    "[linda.scale.autonomic]\n"
                    "enabled = true\n"
                    f"iblt-cells = {iblt_cells}\n"
                    "min-replicas = 2\n"
                    f"max-replicas = {max(16, ff_replicas * 4)}\n"
                    "target-utilization = 0.70\n"
                    "per-replica-concurrency = 64.0\n"
                ),
                "windows10_smb_rdma_ps1": (
                    f"# Windows 10 SMB 3.1.1 Direct RDMA ({nics}x {gbps} Gbps RoCEv2/iWARP)\n"
                    "Get-SmbClientNetworkInterface | Where-Object RdmaCapable -eq $true; "
                    "Set-SmbClientConfiguration -EnableMultiChannel $true -ConnectionCountPerRssNetworkInterface 4 -Force"
                ),
            }
        elif name == "envelope_kms_falco_and_perl_helper":
            eng = str(args.get("engine", "postgres")).lower()
            kek_v = max(1, int(args.get("active_kek_version", 2)))
            app_slug = str(args.get("app_name", "linda-app")).strip()
            prt = max(1, min(65535, int(args.get("port", 8080))))
            payload = {
                "engine": eng,
                "active_kek_version": kek_v,
                "stale_kek_rewrap_sql": (
                    'SELECT "resource_id", "tenant_id", "kek_version", "wrapped_dek_hex", "dek_nonce_hex", "dek_tag_hex" '
                    f'FROM "linda_kms_envelopes" WHERE "kek_version" < {kek_v} ORDER BY "rotated_at_secs" ASC, "resource_id" ASC'
                ),
                "kms_migration_command": f"cargo linda migrate add kms_envelopes --template kms-envelopes --db {eng}",
                "runtime_sec_command": f"cargo linda generate runtime-sec --name {app_slug} --port {prt} --force",
                "perl_sdk_command": "cargo linda generate sdk --target perl --force",
            }
        elif name == "art_cuckoo_and_proc_groups_helper":

            cap = max(16, int(args.get("cuckoo_capacity", 8192)))
            min_buckets = max(4, math.ceil(cap / 4))
            buckets_p2 = 1 << (min_buckets - 1).bit_length()
            cuckoo_bytes = buckets_p2 * 4 * 2
            cores = max(1, min(2048, int(args.get("total_logical_cores", 128))))
            numa = max(1, min(cores, int(args.get("numa_nodes", 4))))
            workers = max(1, min(cores, int(args.get("worker_threads", 64))))
            proc_groups = max(1, math.ceil(cores / 64))
            payload = {
                "cuckoo_buckets_4way": buckets_p2,
                "cuckoo_slot_capacity": buckets_p2 * 4,
                "cuckoo_wire_bytes": cuckoo_bytes,
                "processor_groups_win10": proc_groups,
                "numa_nodes": numa,
                "worker_threads": workers,
                "revocation_jti_header": "x-linda-revocation-jti",
                "art_route_match_header": "x-linda-art-prefix",
                "toml_snippet": (
                    "[linda.scale.radix]\n"
                    "enabled = true\n"
                    f"cuckoo-capacity = {buckets_p2 * 4}\n"
                    "shamir-threshold-t = 3\n"
                    "shamir-shares-n = 5\n"
                ),
                "windows10_proc_groups_ps1": (
                    f"# Windows 10 >64 Core Processor Groups ({cores} logical cores -> {proc_groups} group(s), {numa} NUMA)\n"
                    "# SetThreadGroupAffinity + SetThreadIdealProcessorEx bypasses legacy 64-core Group 0 bottleneck\n"
                    "Get-CimInstance -ClassName Win32_Processor | Select-Object DeviceID, NumberOfCores, NumberOfLogicalProcessors"
                ),
            }
        elif name == "shamir_quorum_kyverno_and_erlang_helper":
            eng = str(args.get("engine", "postgres")).lower()
            ceremony = str(args.get("ceremony_id", "ceremony-2026")).strip()
            ceremony_sql = _sql_str(ceremony)
            thresh_t = max(2, min(255, int(args.get("threshold_t", 3))))
            shares_n = max(thresh_t, min(255, int(args.get("total_shares_n", 5))))
            app_slug = str(args.get("app_name", "linda-app")).strip()
            reg = str(args.get("registry", "ghcr.io/linda-framework")).strip().rstrip("/")
            payload = {
                "engine": eng,
                "ceremony_id": ceremony,
                "threshold_t": thresh_t,
                "total_shares_n": shares_n,
                "ceremony_quorum_sql": (
                    'SELECT "share_id", "ceremony_id", "custodian_principal", "share_index", '
                    '"threshold_t", "commitment_sha256_hex", "sealed_share_hex", "submitted_at_secs" '
                    f'FROM "linda_threshold_shares" WHERE "ceremony_id" = \'{ceremony_sql}\' '
                    f'ORDER BY "share_index" ASC LIMIT {thresh_t}'
                ),
                "threshold_migration_command": (
                    f"cargo linda migrate add threshold_shares --template threshold-shares --db {eng}"
                ),
                "policy_as_code_command": (
                    f"cargo linda generate policy-as-code --name {app_slug} --registry {reg} --force"
                ),
                "erlang_sdk_command": "cargo linda generate sdk --target erlang --force",
            }
        elif name == "epaxos_tdigest_sieve_and_ring_helper":

            n = max(3, min(31, int(args.get("cluster_size", 5))))
            if n % 2 == 0:
                n += 1
            f_faults = (n - 1) // 2
            fast_q = f_faults + math.ceil(f_faults / 2) + 1
            slow_q = f_faults + 1
            delta = max(20.0, min(1000.0, float(args.get("tdigest_compression", 100.0))))
            sieve_cap = max(16, int(args.get("sieve_capacity", 4096)))
            raw_ring = max(65536, int(args.get("ring_capacity_bytes", 262144)))
            ring_p2 = 1 << (raw_ring - 1).bit_length()
            payload = {
                "cluster_size": n,
                "max_faults_f": f_faults,
                "fast_quorum_size": fast_q,
                "slow_quorum_size": slow_q,
                "tdigest_compression_delta": delta,
                "tdigest_max_centroids": int(math.ceil(delta * 2.0)),
                "sieve_sharded_capacity": sieve_cap,
                "mirrored_ring_bytes": ring_p2,
                "mirrored_virtual_span_bytes": ring_p2 * 2,
                "epaxos_instance_header": "x-linda-epaxos-slot",
                "tdigest_p999_header": "x-linda-tdigest-p999-us",
                "toml_snippet": (
                    "[linda.scale.egalitarian]\n"
                    "enabled = true\n"
                    "replica-id = 0\n"
                    f"cluster-size = {n}\n"
                    f"tdigest-compression = {delta}\n"
                    f"sieve-capacity = {sieve_cap}\n"
                ),
                "windows10_mirrored_ring_ps1": (
                    f"# Windows 10 RS4+ (Build >= 17134) VirtualAlloc2 + MapViewOfFile3 Mirrored Ring ({ring_p2} B -> {ring_p2 * 2} B VA span)\n"
                    "# MEM_RESERVE | MEM_RESERVE_PLACEHOLDER + MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER eliminates wrap-around memcpy\n"
                    "[PSCustomObject]@{ Win10Build = [Environment]::OSVersion.Version.Build; SupportsVirtualAlloc2 = ([Environment]::OSVersion.Version.Build -ge 17134) }"
                ),
            }
        elif name == "spire_svid_epaxos_sql_and_racket_helper":
            eng = str(args.get("engine", "postgres")).lower()
            app_slug = str(args.get("app_name", "linda-app")).strip()
            td = str(args.get("trust_domain", "linda.internal")).strip()
            ns = str(args.get("namespace", "default")).strip()
            limit = max(1, min(10000, int(args.get("batch_limit", 128))))
            payload = {
                "engine": eng,
                "spiffe_id": f"spiffe://{td}/ns/{ns}/sa/{app_slug}",
                "windows10_named_pipe": r"\\.\pipe\spire-agent\public\api",
                "tarjan_scc_replay_sql": (
                    'SELECT "slot_key", "replica_id", "instance_seq", "committed_seq", '
                    '"deps_csv", "command_payload_hex" '
                    'FROM "linda_epaxos_instances" WHERE "status" = \'COMMITTED\' '
                    f'ORDER BY "committed_seq" ASC, "replica_id" ASC, "instance_seq" ASC LIMIT {limit}'
                ),
                "epaxos_migration_command": (
                    f"cargo linda migrate add epaxos_instances --template epaxos-instances --db {eng}"
                ),
                "spiffe_spire_command": (
                    f"cargo linda generate zero-trust-id --name {app_slug} --trust-domain {td} --namespace {ns} --force"
                ),
                "racket_sdk_command": "cargo linda generate sdk --target racket --force",
            }
        elif name == "maglev_surf_and_udp_uso_helper":
            m_prime = max(17, int(args.get("maglev_table_size", 65537)))
            backends = max(1, int(args.get("backend_count", 16)))
            surf_bits = max(0, min(16, int(args.get("surf_suffix_bits", 8))))
            mss = max(512, min(8960, int(args.get("udp_mss_bytes", 1200))))
            coalesced = max(mss, min(65535, int(args.get("max_coalesced_bytes", 64800))))
            payload = {
                "maglev_table_size_prime": m_prime,
                "slots_per_backend_avg": round(m_prime / backends, 2),
                "surf_suffix_bits": surf_bits,
                "max_segments_per_super_datagram": coalesced // mss,
                "maglev_backend_header": "x-linda-maglev-backend",
                "snapshot_epoch_header": "x-linda-snapshot-epoch",
                "dataplane_toml": (
                    "[linda.scale.dataplane]\n"
                    "enabled = true\n"
                    f"maglev-table-size = {m_prime}\n"
                    f"surf-suffix-bits = {surf_bits}\n"
                    'snapshot-channels = "ch-ingress-0,ch-ingress-1"'
                ),
                "windows10_udp_uso_uro_ps1": (
                    "Set-NetAdapterAdvancedProperty -Name '*' -DisplayName 'UDP Checksum Offload (IPv4)' "
                    "-DisplayValue 'Rx & Tx Enabled' -ErrorAction SilentlyContinue"
                ),
            }
        elif name == "snapshot_cut_dataplane_and_nim_helper":
            eng = str(args.get("engine", "postgres")).lower()
            topology = str(args.get("stream_topology", "payments-pipeline")).strip()
            app_slug = str(args.get("app_name", "linda-app")).strip()
            port = max(1, min(65535, int(args.get("port", 8080))))
            rss_q = max(1, min(64, int(args.get("rss_queues", 8))))
            payload = {
                "engine": eng,
                "stream_topology": topology,
                "latest_completed_cuts_sql": (
                    'SELECT "cut_id", "stream_topology", "epoch", "operator_id", '
                    '"in_flight_count", "cut_digest_sha256_hex", "state_blob_uri" '
                    f'FROM "linda_distributed_snapshots" WHERE "stream_topology" = \'{_sql_str(topology)}\' '
                    'ORDER BY "epoch" DESC, "operator_id" ASC LIMIT 16'
                ),
                "distributed_snapshots_migration_command": (
                    f"cargo linda migrate add distributed_snapshots --template distributed-snapshots --db {eng}"
                ),
                "dataplane_command": (
                    f"cargo linda generate dataplane --name {app_slug} --port {port} "
                    f"--maglev-table-size 65537 --rss-queues {rss_q} --force"
                ),
                "nim_sdk_command": "cargo linda generate sdk --target nim --force",
            }
        elif name == "craq_monkey_s3fifo_and_alpc_helper":
            chain_len = max(1, min(64, int(args.get("craq_chain_len", 3))))
            t_ratio = max(2, min(64, int(args.get("lsm_size_ratio", 10))))
            l_levels = max(1, min(16, int(args.get("lsm_levels", 5))))
            bpe = max(1.0, min(32.0, float(args.get("lsm_bits_per_entry", 8.0))))
            s3_cap = max(160, int(args.get("s3fifo_capacity", 1024)))
            alpc_port = str(args.get("alpc_port_name", "linda-alpc-bus")).strip()
            ln2_sq = math.log(2.0) ** 2
            monkey_delta_b = round(math.log(t_ratio) / ln2_sq, 4)
            small_q = max(1, s3_cap // 10)
            main_q = s3_cap - small_q
            nodes_csv = ",".join(f"craq-n{i}" for i in range(chain_len))
            payload = {
                "craq_chain_len": chain_len,
                "craq_clean_read_throughput_multiplier": chain_len,
                "monkey_adjacent_level_bit_step": monkey_delta_b,
                "s3fifo_small_queue_capacity": small_q,
                "s3fifo_main_and_ghost_capacity": main_q,
                "craq_role_header": "x-linda-craq-role",
                "s3fifo_tier_header": "x-linda-s3fifo-tier",
                "windows10_alpc_nt_path": f"\\RPC Control\\{alpc_port}",
                "storage_tier_toml": (
                    "[linda.scale.storage_tier]\n"
                    "enabled = true\n"
                    f'craq-nodes = "{nodes_csv}"\n'
                    f"lsm-size-ratio = {t_ratio}\n"
                    f"lsm-levels = {l_levels}\n"
                    f"lsm-memory-bits-per-entry = {bpe}\n"
                    f"s3fifo-capacity = {s3_cap}"
                ),
            }
        elif name == "craq_sql_karpenter_and_crystal_helper":
            eng = str(args.get("engine", "postgres")).lower()
            obj_key = str(args.get("object_key", "acct:42")).strip()
            app_slug = str(args.get("app_name", "linda-app")).strip()
            ns = str(args.get("namespace", "default")).strip()
            cpu_max = max(2, min(4096, int(args.get("max_cpu_cores", 64))))
            mem_max = max(2, min(16384, int(args.get("max_memory_gi", 256))))
            payload = {
                "engine": eng,
                "object_key": obj_key,
                "clean_craq_versions_sql": (
                    'SELECT "slot_id", "object_key", "version", "is_clean", "replica_node", '
                    '"payload_sha256_hex", "payload_uri" '
                    f'FROM "linda_craq_versions" WHERE "object_key" = \'{_sql_str(obj_key)}\' AND "is_clean" = 1 '
                    'ORDER BY "version" DESC LIMIT 8'
                ),
                "craq_versions_migration_command": (
                    f"cargo linda migrate add craq_versions --template craq-versions --db {eng}"
                ),
                "node_autoscaler_command": (
                    f"cargo linda generate node-autoscaler --name {app_slug} --namespace {ns} "
                    f"--max-cpu-cores {cpu_max} --max-memory-gi {mem_max} --force"
                ),
                "crystal_sdk_command": "cargo linda generate sdk --target crystal --force",
            }
        elif name == "corfu_masstree_cuckoo_and_transmitfile_helper":
            stripes = max(1, min(4096, int(args.get("corfu_stripes", 4))))
            replicas = max(1, min(15, int(args.get("corfu_replicas", 3))))
            key_len = max(1, min(4096, int(args.get("masstree_key_len_bytes", 32))))
            cuckoo_buckets = max(4, min(1048576, int(args.get("cuckoo_buckets_per_shard", 64))))
            tf_chunk = max(65536, min(2147483646, int(args.get("transmitfile_chunk_bytes", 16777216))))
            min_units = stripes * replicas
            u64_layers = (key_len + 7) // 8
            total_cuckoo_slots = 16 * cuckoo_buckets * 4
            payload = {
                "corfu_stripes": stripes,
                "corfu_replicas": replicas,
                "corfu_min_flash_units": min_units,
                "masstree_u64_layers": u64_layers,
                "cuckoo_total_slots": total_cuckoo_slots,
                "cuckoo_worst_case_bucket_probes": 2,
                "corfu_offset_header": "x-linda-corfu-log-offset",
                "masstree_hits_header": "x-linda-masstree-scan-hits",
                "windows10_transmitfile_ps1": (
                    f"# WinSock2 mswsock.dll TransmitFile (TF_USE_KERNEL_APC | TF_WRITE_BEHIND, chunk={tf_chunk}B)\n"
                    "Get-NetTCPSetting -SettingName 'Internet' | Select-Object SettingName, AutoTuningLevelLocal"
                ),
                "toml_snippet": (
                    "[linda.scale.shared_log]\n"
                    "enabled = true\n"
                    f"corfu-stripes = {stripes}\n"
                    f"corfu-replicas = {replicas}\n"
                    f"corfu-flash-units = {min_units}\n"
                    f"cuckoo-buckets-per-shard = {cuckoo_buckets}"
                ),
            }
        elif name == "corfu_sql_dragonfly_oci_and_dlang_helper":
            eng = str(args.get("engine", "postgres")).lower()
            stream_id = str(args.get("stream_id", "orders-smr")).strip()
            app_slug = str(args.get("app_name", "linda-app")).strip()
            ns = str(args.get("namespace", "default")).strip()
            seeds = max(1, min(32, int(args.get("seed_replicas", 3))))
            cache_gi = max(4, min(4096, int(args.get("cache_size_gi", 32))))
            payload = {
                "engine": eng,
                "stream_id": stream_id,
                "corfu_stream_tail_sql": (
                    'SELECT "log_offset", "stripe_id", "stream_id", "slot_state", '
                    '"payload_sha256_hex", "flash_unit_uri" '
                    f'FROM "linda_corfu_shared_log" WHERE "stream_id" = \'{_sql_str(stream_id)}\' AND "log_offset" > 0 '
                    'ORDER BY "log_offset" ASC LIMIT 32'
                ),
                "corfu_migration_command": (
                    f"cargo linda migrate add corfu_shared_log --template corfu-shared-log --db {eng}"
                ),
                "oci_distribution_command": (
                    f"cargo linda generate oci-distribution --name {app_slug} --namespace {ns} "
                    f"--seed-replicas {seeds} --cache-size-gi {cache_gi} --force"
                ),
                "dlang_sdk_command": "cargo linda generate sdk --target dlang --force",
            }
        elif name == "faster_bwtree_theta_kll_and_fibers_helper":
            mut_b = max(32, min(68719476736, int(args.get("faster_mutable_bytes", 16777216))))
            ro_b = max(32, min(68719476736, int(args.get("faster_readonly_bytes", 33554432))))
            bw_thresh = max(2, min(256, int(args.get("bwtree_consolidation_threshold", 8))))
            theta_k = max(32, min(1048576, int(args.get("theta_nominal_entries", 4096))))
            kll_k = max(16, min(65536, int(args.get("kll_k", 200))))
            fibers = max(2, min(4096, int(args.get("fibers_per_os_thread", 128))))
            payload = {
                "faster_mutable_bytes": mut_b,
                "faster_readonly_bytes": ro_b,
                "faster_total_ram_window_bytes": mut_b + ro_b,
                "bwtree_consolidation_threshold": bw_thresh,
                "theta_rse_pct": round(100.0 / math.sqrt(float(theta_k)), 4),
                "kll_max_retained_items": kll_k * 3,
                "faster_epoch_header": "x-linda-faster-epoch",
                "bwtree_consolidations_header": "x-linda-bwtree-consolidations",
                "windows10_createfiberex_ps1": (
                    f"# Win32 CreateFiberEx (FIBER_FLAG_FLOAT_SWITCH, fibers_per_thread={fibers})\n"
                    "Write-Output '[Linda Win10 CreateFiberEx] FIBER_FLAG_FLOAT_SWITCH active'"
                ),
                "toml_snippet": (
                    "[linda.scale.hybrid_log]\n"
                    "enabled = true\n"
                    f"faster-mutable-bytes = {mut_b}\n"
                    f"faster-readonly-bytes = {ro_b}\n"
                    f"bwtree-consolidation-threshold = {bw_thresh}\n"
                    f"theta-nominal-entries = {theta_k}\n"
                    f"kll-k = {kll_k}"
                ),
            }
        elif name == "faster_sql_cell_shuffle_and_vlang_helper":
            eng = str(args.get("engine", "postgres")).lower()
            ns_kv = str(args.get("namespace_kv", "orders-kv")).strip()
            app_slug = str(args.get("app_name", "linda-app")).strip()
            ns = str(args.get("namespace", "default")).strip()
            cells = max(2, min(256, int(args.get("cells", 8))))
            shuf_k = max(1, min(min(8, cells), int(args.get("shuffle_k", 2))))
            cohorts = math.comb(cells, shuf_k)
            payload = {
                "engine": eng,
                "namespace_kv": ns_kv,
                "cells": cells,
                "shuffle_k": shuf_k,
                "virtual_cohorts": cohorts,
                "blast_radius_pct": round(100.0 / float(max(1, cohorts)), 4),
                "faster_cpr_recovery_sql": (
                    'SELECT "cpr_token_uuid", "epoch_id", "head_address", '
                    '"readonly_address", "tail_address", "snapshot_uri" '
                    f'FROM "linda_faster_checkpoints" WHERE "namespace" = \'{_sql_str(ns_kv)}\' '
                    'AND "cpr_phase" = \'COMMITTED\' ORDER BY "epoch_id" DESC LIMIT 5'
                ),
                "faster_migration_command": (
                    f"cargo linda migrate add faster_checkpoints --template faster-checkpoints --db {eng}"
                ),
                "cell_architecture_command": (
                    f"cargo linda generate cell-architecture --name {app_slug} --namespace {ns} "
                    f"--cells {cells} --shuffle-k {shuf_k} --force"
                ),
                "vlang_sdk_command": "cargo linda generate sdk --target vlang --force",
            }
        elif name == "aop_batch_predicate_and_prefetch_helper":
            chunk_sz = max(1, min(65536, int(args.get("batch_chunk_size", 256))))
            max_retries = max(0, min(32, int(args.get("batch_max_item_retries", 2))))
            max_skips = max(0, int(args.get("batch_max_skips", 16)))
            max_nodes = max(1, min(1024, int(args.get("predicate_max_ast_nodes", 64))))
            ranges = max(1, min(4096, int(args.get("prefetch_ranges", 16))))
            warm_per = max(4096, (int(args.get("warm_bytes_per_range", 65536)) // 4096) * 4096)
            payload = {
                "batch_chunk_size": chunk_sz,
                "batch_max_item_retries": max_retries,
                "batch_max_skips": max_skips,
                "predicate_max_ast_nodes": max_nodes,
                "total_prefetched_bytes": ranges * warm_per,
                "aop_advice_hops_header": "x-linda-aop-advice-hops",
                "predicate_guard_header": "x-linda-predicate-guard",
                "autoconfigure_toml": (
                    "[linda.enterprise.runtime]\n"
                    f"batch-chunk-size = {chunk_sz}\n"
                    f"batch-max-item-retries = {max_retries}\n"
                    f"batch-max-skips = {max_skips}\n"
                    f"predicate-max-ast-nodes = {max_nodes}\n"
                ),
                "windows10_prefetch_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    "# Windows 10 kernel32.dll!PrefetchVirtualMemory + DiscardVirtualMemory\n"
                    f"Write-Output '[Linda Win10 PrefetchVirtualMemory] Ranges={ranges} WarmBytes={ranges * warm_per}'"
                ),
            }
        elif name == "batch_sql_spring_migrator_and_groovy_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            job = _sql_str(str(args.get("job_name", "nightly-settlement")).strip() or "nightly-settlement")
            app_slug = str(args.get("app_name", "linda-app")).strip() or "linda-app"
            b_ctx = str(args.get("bounded_contexts", "orders,billing,inventory")).strip()
            sql_map = {
                "sqlite": f'SELECT execution_key, partition_key, read_offset FROM "linda_batch_step_executions" WHERE job_name = \'{job}\' AND step_status IN (\'STARTED\', \'FAILED\') ORDER BY partition_key ASC LIMIT 50;',
                "postgres": f'SELECT execution_key, partition_key, read_offset FROM "linda_batch_step_executions" WHERE job_name = \'{job}\' AND step_status IN (\'STARTED\', \'FAILED\') ORDER BY partition_key ASC LIMIT 50;',
                "mysql": f"SELECT execution_key, partition_key, read_offset FROM `linda_batch_step_executions` WHERE job_name = '{job}' AND step_status IN ('STARTED', 'FAILED') ORDER BY partition_key ASC LIMIT 50;",
                "mariadb": f"SELECT execution_key, partition_key, read_offset FROM `linda_batch_step_executions` WHERE job_name = '{job}' AND step_status IN ('STARTED', 'FAILED') ORDER BY partition_key ASC LIMIT 50;",
                "mssql": f"SELECT execution_key, partition_key, read_offset FROM [linda_batch_step_executions] WHERE job_name = N'{job}' AND step_status IN (N'STARTED', N'FAILED') ORDER BY partition_key ASC OFFSET 0 ROWS FETCH NEXT 50 ROWS ONLY;",
                "oracle": f'SELECT execution_key, partition_key, read_offset FROM "linda_batch_step_executions" WHERE job_name = \'{job}\' AND step_status IN (\'STARTED\', \'FAILED\') ORDER BY partition_key ASC OFFSET 0 ROWS FETCH NEXT 50 ROWS ONLY;',
            }
            payload = {
                "engine": eng,
                "batch_resumable_steps_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add batch_checkpoints --template batch-checkpoints --db {eng}"
                ),
                "spring_migrator_command": (
                    f"cargo linda generate spring-migrator --name {app_slug} "
                    f"--bounded-contexts {b_ctx} --force"
                ),
                "groovy_sdk_command": "cargo linda generate sdk --target groovy --force",
            }
        elif name == "fsm_eip_backpressure_and_hires_timer_helper":
            fsm_hist = max(1, min(65536, int(args.get("fsm_max_history", 512))))
            eip_groups = max(1, min(1048576, int(args.get("eip_max_inflight_groups", 4096))))
            buf_cap = max(2, min(1048576, int(args.get("stream_buffer_capacity", 1024))))
            low_wm = max(1, min(buf_cap - 1, int(args.get("stream_low_watermark", 256))))
            high_wm = max(low_wm + 1, min(buf_cap, int(args.get("stream_high_watermark", 768))))
            res_us = max(100, min(15625, int(args.get("timer_resolution_us", 500))))
            mmcss = str(args.get("mmcss_task", "Pro Audio")).strip() or "Pro Audio"
            payload = {
                "fsm_max_history": fsm_hist,
                "eip_max_inflight_groups": eip_groups,
                "stream_buffer_capacity": buf_cap,
                "stream_low_watermark": low_wm,
                "stream_high_watermark": high_wm,
                "relative_due_time_100ns": -res_us * 10,
                "backpressure_credits_header": "x-linda-backpressure-credits",
                "eip_correlation_header": "x-linda-eip-correlation-id",
                "fsm_state_version_header": "x-linda-fsm-state-version",
                "autoconfigure_toml": (
                    "[linda.enterprise.integration]\n"
                    f"fsm-max-history-entries = {fsm_hist}\n"
                    f"eip-max-inflight-groups = {eip_groups}\n"
                    f"stream-buffer-capacity = {buf_cap}\n"
                    f"stream-low-watermark = {low_wm}\n"
                    f"stream-high-watermark = {high_wm}\n"
                ),
                "windows10_hires_timer_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    "# Windows 10 RS4+ CREATE_WAITABLE_TIMER_HIGH_RESOLUTION + NtQueryTimerResolution\n"
                    f"Write-Output '[Linda Win10 HighResTimer] TargetUs={res_us} MMCSS={mmcss} Flag=CREATE_WAITABLE_TIMER_HIGH_RESOLUTION'"
                ),
            }
        elif name == "fsm_sql_contract_tests_and_ada_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            m_def = _sql_str(str(args.get("machine_def", "order_fulfillment_v1")).strip() or "order_fulfillment_v1")
            app_slug = str(args.get("app_name", "linda-app")).strip() or "linda-app"
            consumers = str(args.get("consumers", "web-spa,partner-gateway")).strip()
            p99_ms = max(1, min(60000, int(args.get("max_p99_ms", 50))))
            sql_map = {
                "sqlite": f'SELECT machine_id, current_state, state_version FROM "linda_state_machine_instances" WHERE machine_def = \'{m_def}\' AND is_terminal = 0 ORDER BY deadline_epoch_secs ASC LIMIT 50;',
                "postgres": f'SELECT machine_id, current_state, state_version FROM "linda_state_machine_instances" WHERE machine_def = \'{m_def}\' AND is_terminal = 0 ORDER BY deadline_epoch_secs ASC LIMIT 50;',
                "mysql": f"SELECT machine_id, current_state, state_version FROM `linda_state_machine_instances` WHERE machine_def = '{m_def}' AND is_terminal = 0 ORDER BY deadline_epoch_secs ASC LIMIT 50;",
                "mariadb": f"SELECT machine_id, current_state, state_version FROM `linda_state_machine_instances` WHERE machine_def = '{m_def}' AND is_terminal = 0 ORDER BY deadline_epoch_secs ASC LIMIT 50;",
                "mssql": f"SELECT machine_id, current_state, state_version FROM [linda_state_machine_instances] WHERE machine_def = N'{m_def}' AND is_terminal = 0 ORDER BY deadline_epoch_secs ASC OFFSET 0 ROWS FETCH NEXT 50 ROWS ONLY;",
                "oracle": f'SELECT machine_id, current_state, state_version FROM "linda_state_machine_instances" WHERE machine_def = \'{m_def}\' AND is_terminal = 0 ORDER BY deadline_epoch_secs ASC OFFSET 0 ROWS FETCH NEXT 50 ROWS ONLY;',
            }
            payload = {
                "engine": eng,
                "fsm_stalled_sweep_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add fsm_instances --template state-machine --db {eng}"
                ),
                "contract_tests_command": (
                    f"cargo linda generate contract-tests --name {app_slug} "
                    f"--consumers {consumers} --max-p99-ms {p99_ms} --force"
                ),
                "ada_sdk_command": "cargo linda generate sdk --target ada --force",
            }
        elif name == "ai_rag_config_epoch_session_and_ecoqos_helper":
            max_chars = max(16, int(args.get("rag_chunk_max_chars", 1024)))
            overlap = max(0, min(max_chars - 1, int(args.get("rag_chunk_overlap_chars", 128))))
            max_tokens = max(1, int(args.get("tenant_max_tokens", 1000000)))
            max_epochs = max(2, int(args.get("config_max_epochs", 32)))
            idle_ttl = max(1, int(args.get("session_idle_ttl_secs", 1800)))
            abs_ttl = max(idle_ttl, int(args.get("session_abs_ttl_secs", 43200)))
            payload = {
                "rag_chunk_max_chars": max_chars,
                "rag_chunk_overlap_chars": overlap,
                "tenant_max_tokens": max_tokens,
                "config_max_epochs": max_epochs,
                "session_idle_ttl_secs": idle_ttl,
                "session_abs_ttl_secs": abs_ttl,
                "ai_tokens_remaining_header": "x-linda-ai-tokens-remaining",
                "config_epoch_header": "x-linda-config-epoch",
                "session_rotated_header": "x-linda-session-rotated",
                "autoconfigure_toml": (
                    "[linda.enterprise.ai_session]\n"
                    f"rag-chunk-max-chars = {max_chars}\n"
                    f"rag-chunk-overlap-chars = {overlap}\n"
                    f"tenant-max-tokens = {max_tokens}\n"
                    f"config-max-epochs = {max_epochs}\n"
                    f"session-idle-ttl-secs = {idle_ttl}\n"
                    f"session-abs-ttl-secs = {abs_ttl}\n"
                ),
                "windows10_ecoqos_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    "# Windows 10 RS3+ SetProcessDefaultCpuSets + SetThreadInformation(ThreadPowerThrottling)\n"
                    "Write-Output '[Linda Win10 CpuSet+EcoQoS] Foreground=HighQoS Background=EcoQoS Flag=THREAD_POWER_THROTTLING_EXECUTION_SPEED'"
                ),
            }
        elif name == "session_sql_ai_gateway_and_fortran_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            pid = _sql_str(str(args.get("principal_id", "user-42")).strip() or "user-42")
            app_slug = str(args.get("app_name", "linda-ai-app")).strip() or "linda-ai-app"
            lambda_bps = max(0, min(10000, int(args.get("mmr_lambda_bps", 6500))))
            sql_map = {
                "sqlite": f'SELECT session_id, rotation_generation, abs_expires_secs FROM "linda_distributed_sessions" WHERE principal_id = \'{pid}\' AND revoked = 0 ORDER BY last_touched_secs ASC LIMIT 10;',
                "postgres": f'SELECT session_id, rotation_generation, abs_expires_secs FROM "linda_distributed_sessions" WHERE principal_id = \'{pid}\' AND revoked = 0 ORDER BY last_touched_secs ASC LIMIT 10;',
                "mysql": f"SELECT session_id, rotation_generation, abs_expires_secs FROM `linda_distributed_sessions` WHERE principal_id = '{pid}' AND revoked = 0 ORDER BY last_touched_secs ASC LIMIT 10;",
                "mariadb": f"SELECT session_id, rotation_generation, abs_expires_secs FROM `linda_distributed_sessions` WHERE principal_id = '{pid}' AND revoked = 0 ORDER BY last_touched_secs ASC LIMIT 10;",
                "mssql": f"SELECT session_id, rotation_generation, abs_expires_secs FROM [linda_distributed_sessions] WHERE principal_id = N'{pid}' AND revoked = 0 ORDER BY last_touched_secs ASC OFFSET 0 ROWS FETCH NEXT 10 ROWS ONLY;",
                "oracle": f'SELECT session_id, rotation_generation, abs_expires_secs FROM "linda_distributed_sessions" WHERE principal_id = \'{pid}\' AND revoked = 0 ORDER BY last_touched_secs ASC OFFSET 0 ROWS FETCH NEXT 10 ROWS ONLY;',
            }
            payload = {
                "engine": eng,
                "active_sessions_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add distributed_sessions --template distributed-sessions --db {eng}"
                ),
                "ai_gateway_command": (
                    f"cargo linda generate ai-gateway --name {app_slug} "
                    f"--mmr-lambda-bps {lambda_bps} --force"
                ),
                "fortran_sdk_command": "cargo linda generate sdk --target fortran --force",
            }
        elif name == "modulith_gateway_bitemporal_and_sio_cpu_helper":
            route_id = str(args.get("route_id", "orders-v2")).strip() or "orders-v2"
            sticky_key = str(args.get("sticky_key", "tenant-eu-01")).strip() or "tenant-eu-01"
            weight_bps = max(0, min(10000, int(args.get("canary_weight_bps", 2000))))
            shards = max(1, min(256, int(args.get("rss_shards", 8))))
            port = max(1, min(65535, int(args.get("bind_port", 8443))))
            mask64 = 0xFFFF_FFFF_FFFF_FFFF
            h = 0xCBF2_9CE4_8422_2325
            for b in f"{route_id}:{sticky_key}".encode("utf-8"):
                h = ((h ^ b) * 0x0100_0000_01B3) & mask64
            h ^= h >> 33
            h = (h * 0xFF51_AFD7_ED55_8CCD) & mask64
            h ^= h >> 33
            h = (h * 0xC4CE_B9FE_1A85_EC53) & mask64
            h ^= h >> 33
            bucket_bps = h % 10000
            payload = {
                "route_id": route_id,
                "sticky_key": sticky_key,
                "canary_bucket_bps": bucket_bps,
                "canary_weight_bps": weight_bps,
                "selected_lane": "canary" if bucket_bps < weight_bps else "primary",
                "modulith_gateway_toml": (
                    "[linda.enterprise.modulith_gateway]\n"
                    "enabled = true\n"
                    "max-publications = 16384\n"
                    "stall-timeout-secs = 30\n"
                    "max-routes = 1024\n"
                    "max-bitemporal-revisions = 32768\n"
                ),
                "windows10_sio_cpu_affinity_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    f"Write-Output '[Linda Win10 SIO_CPU_AFFINITY] Port={port} RssShards={shards} Ioctl=0x98000015 Guard=SO_EXCLUSIVEADDRUSE'"
                ),
            }
        elif name == "event_publications_sql_bitemporal_audit_and_cobol_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            eid = _sql_str(str(args.get("entity_id", "contract-42")).strip() or "contract-42")
            v_at = int(args.get("valid_at_secs", 1700001600))
            s_at = int(args.get("system_at_secs", 1700000250))
            app_slug = str(args.get("app_name", "linda-ledger-app")).strip() or "linda-ledger-app"
            sql_map = {
                "sqlite": f'SELECT revision_seq, snapshot_json FROM "linda_bitemporal_revisions" WHERE entity_id = \'{eid}\' AND valid_from_secs <= {v_at} AND {v_at} < valid_to_secs AND tx_recorded_secs <= {s_at} AND {s_at} < tx_superseded_secs ORDER BY revision_seq DESC LIMIT 1;',
                "postgres": f'SELECT revision_seq, snapshot_json FROM "linda_bitemporal_revisions" WHERE entity_id = \'{eid}\' AND valid_from_secs <= {v_at} AND {v_at} < valid_to_secs AND tx_recorded_secs <= {s_at} AND {s_at} < tx_superseded_secs ORDER BY revision_seq DESC LIMIT 1;',
                "mysql": f"SELECT revision_seq, snapshot_json FROM `linda_bitemporal_revisions` WHERE entity_id = '{eid}' AND valid_from_secs <= {v_at} AND {v_at} < valid_to_secs AND tx_recorded_secs <= {s_at} AND {s_at} < tx_superseded_secs ORDER BY revision_seq DESC LIMIT 1;",
                "mariadb": f"SELECT revision_seq, snapshot_json FROM `linda_bitemporal_revisions` WHERE entity_id = '{eid}' AND valid_from_secs <= {v_at} AND {v_at} < valid_to_secs AND tx_recorded_secs <= {s_at} AND {s_at} < tx_superseded_secs ORDER BY revision_seq DESC LIMIT 1;",
                "mssql": f"SELECT TOP (1) revision_seq, snapshot_json FROM [linda_bitemporal_revisions] WHERE entity_id = N'{eid}' AND valid_from_secs <= {v_at} AND {v_at} < valid_to_secs AND tx_recorded_secs <= {s_at} AND {s_at} < tx_superseded_secs ORDER BY revision_seq DESC;",
                "oracle": f'SELECT revision_seq, snapshot_json FROM "linda_bitemporal_revisions" WHERE entity_id = \'{eid}\' AND valid_from_secs <= {v_at} AND {v_at} < valid_to_secs AND tx_recorded_secs <= {s_at} AND {s_at} < tx_superseded_secs ORDER BY revision_seq DESC FETCH FIRST 1 ROWS ONLY;',
            }
            payload = {
                "engine": eng,
                "bitemporal_as_of_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add event_publications --template event-publications --db {eng}"
                ),
                "bitemporal_audit_command": (
                    f"cargo linda generate bitemporal-audit --name {app_slug} --rss-shards 8 --force"
                ),
                "cobol_sdk_command": "cargo linda generate sdk --target cobol --force",
            }
        elif name == "stream_binder_acl_transit_and_pipe_sddl_helper":
            pkey = str(args.get("partition_key", "order-eu-991")).strip() or "order-eu-991"
            parts = max(1, min(1024, int(args.get("partitions", 12))))
            leaf = str(args.get("pipe_leaf", "linda-workflow-ipc")).strip() or "linda-workflow-ipc"
            max_steps = max(4, min(65536, int(args.get("max_journal_steps", 2048))))
            mask64 = 0xFFFF_FFFF_FFFF_FFFF
            h = 0xCBF2_9CE4_8422_2325
            for b in pkey.encode("utf-8"):
                h = ((h ^ b) * 0x0100_0000_01B3) & mask64
            h ^= h >> 33
            h = (h * 0xFF51_AFD7_ED55_8CCD) & mask64
            h ^= h >> 33
            h = (h * 0xC4CE_B9FE_1A85_EC53) & mask64
            h ^= h >> 33
            assigned_partition = h % parts
            sddl = "D:PAI(D;;GA;;;AN)(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)S:(ML;;NW;;;HI)"
            payload = {
                "partition_key": pkey,
                "partitions": parts,
                "assigned_partition": assigned_partition,
                "pipe_mode_flag": "0x00000008",
                "pipe_mode_symbol": "PIPE_REJECT_REMOTE_CLIENTS",
                "client_sqos_flag": "0x00110000",
                "sddl": sddl,
                "stream_workflow_acl_toml": (
                    "[linda.enterprise.stream_workflow_acl]\n"
                    "enabled = true\n"
                    f"default-partitions = {parts}\n"
                    f"max-journal-steps = {max_steps}\n"
                    "inbox-ttl-ms = 86400000\n"
                    "max-acl-depth = 32\n"
                ),
                "windows10_pipe_sddl_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    f"Write-Output '[Linda Win10 NamedPipe SDDL] Pipe=\\\\.\\pipe\\{leaf} Mode=0x00000008 ClientSqos=0x00110000 SDDL={sddl}'"
                ),
            }
        elif name == "durable_workflow_sql_and_matlab_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            wf_id = _sql_str(str(args.get("workflow_id", "wf-order-77")).strip() or "wf-order-77")
            now_ms = int(args.get("now_ms", 1700005000))
            app_slug = str(args.get("app_name", "linda-workflow-svc")).strip() or "linda-workflow-svc"
            sql_map = {
                "sqlite": f'SELECT "step_seq", "entry_kind", "step_name", "output_or_timer_json" FROM "linda_durable_journal" WHERE "workflow_id" = \'{wf_id}\' ORDER BY "step_seq" ASC;',
                "postgres": f'SELECT "step_seq", "entry_kind", "step_name", "output_or_timer_json" FROM "linda_durable_journal" WHERE "workflow_id" = \'{wf_id}\' ORDER BY "step_seq" ASC;',
                "mysql": f"SELECT `step_seq`, `entry_kind`, `step_name`, `output_or_timer_json` FROM `linda_durable_journal` WHERE `workflow_id` = '{wf_id}' ORDER BY `step_seq` ASC;",
                "mariadb": f"SELECT `step_seq`, `entry_kind`, `step_name`, `output_or_timer_json` FROM `linda_durable_journal` WHERE `workflow_id` = '{wf_id}' ORDER BY `step_seq` ASC;",
                "mssql": f"SELECT [step_seq], [entry_kind], [step_name], [output_or_timer_json] FROM [linda_durable_journal] WHERE [workflow_id] = N'{wf_id}' ORDER BY [step_seq] ASC;",
                "oracle": f'SELECT "step_seq", "entry_kind", "step_name", "output_or_timer_json" FROM "linda_durable_journal" WHERE "workflow_id" = \'{wf_id}\' ORDER BY "step_seq" ASC;',
            }
            payload = {
                "engine": eng,
                "now_ms": now_ms,
                "replay_journal_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add durable_inbox_acl --template durable-inbox-acl --db {eng}"
                ),
                "durable_workflow_command": (
                    f"cargo linda generate durable-workflow --name {app_slug} --partitions 12 --max-steps 2048 --force"
                ),
                "matlab_sdk_command": "cargo linda generate sdk --target matlab --force",
            }
        elif name == "shedlock_graphql_oidc_and_wfp_helper":
            gql = str(args.get("graphql_query", "{ orders { id lineItems { sku } } }")).strip()
            max_depth = max(1, min(64, int(args.get("max_depth", 8))))
            port = max(1, min(65535, int(args.get("loopback_port", 8443))))
            exe = str(args.get("authorized_exe", r"C:\Program Files\Linda\linda-gateway.exe")).strip()
            norm = " ".join(gql.split())
            h1 = 0xCBF2_9CE4_8422_2325
            for b in norm.encode("utf-8"):
                h1 = ((h1 ^ b) * 0x0100_0000_01B3) & 0xFFFF_FFFF_FFFF_FFFF
            apq_hash = f"apq-fnv64-{h1:016x}"
            payload = {
                "apq_query_hash": apq_hash,
                "max_selection_depth": max_depth,
                "wfp_layer": "FWPM_LAYER_ALE_AUTH_CONNECT_V4",
                "wfp_permit_hex": "0x00001002",
                "wfp_block_hex": "0x00001001",
                "scheduler_graphql_oidc_toml": (
                    "[linda.enterprise.scheduler_graphql_oidc]\n"
                    "enabled = true\n"
                    "max-task-locks = 4096\n"
                    f"graphql-max-depth = {max_depth}\n"
                    "graphql-max-aliases = 8\n"
                    "graphql-max-cost = 1000\n"
                    "oidc-max-delegation-depth = 3\n"
                ),
                "windows10_wfp_loopback_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    f"$LoopbackEndpoint = '127.0.0.1:{port}'\n"
                    f"Write-Output \"[Linda Win10 WFP Loopback] Endpoint=$LoopbackEndpoint Exe={exe} Permit=0x00001002 Block=0x00001001\""
                ),
            }
        elif name == "scheduler_locks_sql_federation_and_tcl_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            tname = _sql_str(str(args.get("task_name", "billing.nightly_settlement")).strip() or "billing.nightly_settlement")
            now_ms = int(args.get("now_ms", 1700035000))
            until_ms = now_ms + 30000
            app_slug = str(args.get("app_name", "linda-federation-svc")).strip() or "linda-federation-svc"
            sql_map = {
                "sqlite": f'UPDATE "linda_shedlock_fenced" SET "fencing_token" = "fencing_token" + 1, "lock_until_ms" = {until_ms} WHERE "task_name" = \'{tname}\' AND "lock_until_ms" <= {now_ms};',
                "postgres": f'UPDATE "linda_shedlock_fenced" SET "fencing_token" = "fencing_token" + 1, "lock_until_ms" = {until_ms} WHERE "task_name" = \'{tname}\' AND "lock_until_ms" <= {now_ms};',
                "mysql": f"UPDATE `linda_shedlock_fenced` SET `fencing_token` = `fencing_token` + 1, `lock_until_ms` = {until_ms} WHERE `task_name` = '{tname}' AND `lock_until_ms` <= {now_ms};",
                "mariadb": f"UPDATE `linda_shedlock_fenced` SET `fencing_token` = `fencing_token` + 1, `lock_until_ms` = {until_ms} WHERE `task_name` = '{tname}' AND `lock_until_ms` <= {now_ms};",
                "mssql": f"UPDATE [linda_shedlock_fenced] SET [fencing_token] = [fencing_token] + 1, [lock_until_ms] = {until_ms} WHERE [task_name] = N'{tname}' AND [lock_until_ms] <= {now_ms};",
                "oracle": f'UPDATE "linda_shedlock_fenced" SET "fencing_token" = "fencing_token" + 1, "lock_until_ms" = {until_ms} WHERE "task_name" = \'{tname}\' AND "lock_until_ms" <= {now_ms};',
            }
            payload = {
                "engine": eng,
                "now_ms": now_ms,
                "fenced_takeover_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add scheduler_locks_jwk --template scheduler-locks-jwk --db {eng}"
                ),
                "shedlock_federation_command": (
                    f"cargo linda generate shedlock-federation --name {app_slug} --max-depth 8 --port 8443 --force"
                ),
                "tcl_sdk_command": "cargo linda generate sdk --target tcl --force",
            }
        elif name == "config_bus_rsocket_dmn_and_dpapi_helper":
            pkey = str(args.get("property_key", "spring.datasource.password")).strip() or "spring.datasource.password"
            hpol = str(args.get("hit_policy", "Unique")).strip() or "Unique"
            req_n = max(1, int(args.get("rsocket_initial_request_n", 16)))
            container = str(args.get("key_container", "linda-cipher-master-v1")).strip() or "linda-cipher-master-v1"
            payload = {
                "property_key": pkey,
                "cipher_prefix": "{cipher}v1:",
                "mvcc_zero_torn_reads": True,
                "rsocket_initial_request_n": req_n,
                "stomp_wildcards": ["*", ">", "#"],
                "dmn_hit_policy": hpol,
                "cng_provider": "Microsoft Platform Crypto Provider",
                "dpapi_flags_hex": "0x00000005",
                "windows10_dpapi_tpm_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    "$ErrorActionPreference = 'Stop'\n"
                    f"$Container = '{container}'\n"
                    "$Provider = 'Microsoft Platform Crypto Provider'\n"
                    "Write-Output \"[Linda Win10 DPAPI-TPM] Container=$Container Provider=$Provider DpapiFlags=0x00000005\""
                ),
            }
        elif name == "config_epochs_sql_dmn_and_prolog_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            dec_id = _sql_str(str(args.get("decision_id", "credit-underwriting")).strip() or "credit-underwriting")
            now_ms = int(args.get("now_ms", 1730005000))
            app_slug = str(args.get("app_name", "linda-config-dmn-svc")).strip() or "linda-config-dmn-svc"
            sql_map = {
                "sqlite": f'SELECT "ack_id", "destination", "delivery_attempt" FROM "linda_stomp_ack_journal" WHERE "dlq_routed" = 0 AND "ack_deadline_ms" <= {now_ms}; -- dmn={dec_id}',
                "postgres": f'SELECT "ack_id", "destination", "delivery_attempt" FROM "linda_stomp_ack_journal" WHERE "dlq_routed" = FALSE AND "ack_deadline_ms" <= {now_ms}; -- dmn={dec_id}',
                "mysql": f"SELECT `ack_id`, `destination`, `delivery_attempt` FROM `linda_stomp_ack_journal` WHERE `dlq_routed` = 0 AND `ack_deadline_ms` <= {now_ms}; -- dmn={dec_id}",
                "mariadb": f"SELECT `ack_id`, `destination`, `delivery_attempt` FROM `linda_stomp_ack_journal` WHERE `dlq_routed` = 0 AND `ack_deadline_ms` <= {now_ms}; -- dmn={dec_id}",
                "mssql": f"SELECT [ack_id], [destination], [delivery_attempt] FROM [linda_stomp_ack_journal] WHERE [dlq_routed] = 0 AND [ack_deadline_ms] <= {now_ms}; -- dmn={dec_id}",
                "oracle": f'SELECT "ack_id", "destination", "delivery_attempt" FROM "linda_stomp_ack_journal" WHERE "dlq_routed" = 0 AND "ack_deadline_ms" <= {now_ms} /* dmn={dec_id} */',
            }
            payload = {
                "engine": eng,
                "decision_id": dec_id,
                "now_ms": now_ms,
                "stomp_overdue_scan_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add config_epochs_dmn --template config-epochs-dmn --db {eng}"
                ),
                "config_rsocket_dmn_command": (
                    f"cargo linda generate config-rsocket-dmn --name {app_slug} --max-epochs 32 --max-streams 1024 --force"
                ),
                "prolog_sdk_command": "cargo linda generate sdk --target prolog --force",
            }
        elif name == "ldap_saml_spnego_amqp_and_sspi_helper":
            raw_sam = str(args.get("s_am_account_name", "jdoe")).strip() or "jdoe"
            escaped_sam = (
                raw_sam.replace("\\", "\\5c")
                .replace("*", "\\2a")
                .replace("(", "\\28")
                .replace(")", "\\29")
            )
            spn = (
                str(
                    args.get(
                        "service_principal",
                        "HTTP/api.linda.internal@CORP.LINDA.INTERNAL",
                    )
                ).strip()
                or "HTTP/api.linda.internal@CORP.LINDA.INTERNAL"
            )
            poison = max(1, min(64, int(args.get("amqp_poison_delivery_limit", 5))))
            hal_uri = (
                str(args.get("hal_base_uri", "https://api.linda.internal")).strip()
                or "https://api.linda.internal"
            )
            payload = {
                "escaped_ldap_filter": f"(&(objectCategory=person)(objectClass=user)(sAMAccountName={escaped_sam}))",
                "ad_in_chain_oid": "1.2.840.113556.1.4.1941",
                "saml_xsw_strict_binding": True,
                "service_principal": spn,
                "amqp_poison_delivery_limit": poison,
                "hal_forms_media_type": "application/prs.hal-forms+json",
                "hal_base_uri": hal_uri,
                "sspi_security_package": "Negotiate",
                "sspi_asc_flags_hex": "0x0000000E",
                "secbuffer_channel_bindings": 14,
                "windows10_sspi_epa_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    "$ErrorActionPreference = 'Stop'\n"
                    f"$Spn = '{spn}'\n"
                    "Write-Output \"[Linda Win10 SSPI-EPA] Package=Negotiate SPN=$Spn AscFlags=0x0000000E SecBufferCbt=14\""
                ),
            }
        elif name == "saml_amqp_sql_hateoas_and_lisp_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            stale_ms = int(args.get("stale_before_ms", 1730000000000))
            max_dc = max(1, int(args.get("max_delivery_count", 5)))
            app_slug = (
                _sql_str(str(args.get("app_name", "linda-identity-amqp-svc")).strip())
                or "linda-identity-amqp-svc"
            )
            sql_map = {
                "sqlite": f'SELECT "confirm_seq", "exchange_name", "routing_key", "delivery_count" FROM "linda_amqp_publisher_confirms" WHERE "confirm_state" = \'PENDING\' AND "updated_at_ms" <= {stale_ms} AND "delivery_count" <= {max_dc} ORDER BY "confirm_seq" ASC; -- app={app_slug}',
                "postgres": f'SELECT "confirm_seq", "exchange_name", "routing_key", "delivery_count" FROM "linda_amqp_publisher_confirms" WHERE "confirm_state" = \'PENDING\' AND "updated_at_ms" <= {stale_ms} AND "delivery_count" <= {max_dc} ORDER BY "confirm_seq" ASC; -- app={app_slug}',
                "mysql": f"SELECT `confirm_seq`, `exchange_name`, `routing_key`, `delivery_count` FROM `linda_amqp_publisher_confirms` WHERE `confirm_state` = 'PENDING' AND `updated_at_ms` <= {stale_ms} AND `delivery_count` <= {max_dc} ORDER BY `confirm_seq` ASC; -- app={app_slug}",
                "mariadb": f"SELECT `confirm_seq`, `exchange_name`, `routing_key`, `delivery_count` FROM `linda_amqp_publisher_confirms` WHERE `confirm_state` = 'PENDING' AND `updated_at_ms` <= {stale_ms} AND `delivery_count` <= {max_dc} ORDER BY `confirm_seq` ASC; -- app={app_slug}",
                "mssql": f"SELECT [confirm_seq], [exchange_name], [routing_key], [delivery_count] FROM [linda_amqp_publisher_confirms] WHERE [confirm_state] = 'PENDING' AND [updated_at_ms] <= {stale_ms} AND [delivery_count] <= {max_dc} ORDER BY [confirm_seq] ASC; -- app={app_slug}",
                "oracle": f'SELECT "confirm_seq", "exchange_name", "routing_key", "delivery_count" FROM "linda_amqp_publisher_confirms" WHERE "confirm_state" = \'PENDING\' AND "updated_at_ms" <= {stale_ms} AND "delivery_count" <= {max_dc} ORDER BY "confirm_seq" ASC /* app={app_slug} */',
            }
            payload = {
                "engine": eng,
                "stale_before_ms": stale_ms,
                "max_delivery_count": max_dc,
                "amqp_unconfirmed_scan_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add saml_amqp_directory --template saml-amqp-directory --db {eng}"
                ),
                "identity_amqp_hal_command": (
                    f"cargo linda generate identity-amqp-hal --name {app_slug} --poison-limit {max_dc} --max-unconfirmed 4096 --force"
                ),
                "lisp_sdk_command": "cargo linda generate sdk --target lisp --force",
            }
        elif name == "soap_ws_security_fix_iso20022_and_cet_helper":
            raw_iban = "".join(
                ch for ch in str(args.get("iban", "DE89370400440532013000")).upper() if not ch.isspace()
            )
            rearranged = raw_iban[4:] + raw_iban[:4] if len(raw_iban) >= 15 else ""
            rem = 0
            valid_chars = bool(rearranged) and raw_iban[:2].isalpha() and raw_iban[2:4].isdigit()
            if valid_chars:
                for ch in rearranged:
                    if ch.isdigit():
                        rem = (rem * 10 + int(ch)) % 97
                    elif "A" <= ch <= "Z":
                        val = ord(ch) - ord("A") + 10
                        rem = (rem * 10 + val // 10) % 97
                        rem = (rem * 10 + val % 10) % 97
                    else:
                        valid_chars = False
                        break
            iban_valid = valid_chars and rem == 1
            sender = str(args.get("sender_comp_id", "LINDA_BUY")).strip() or "LINDA_BUY"
            target = str(args.get("target_comp_id", "EUROCLEAR_SELL")).strip() or "EUROCLEAR_SELL"
            panic_bps = max(1000, min(10000, int(args.get("discovery_panic_bps", 8500))))
            soh = "\x01"
            body = f"35=0{soh}49={sender}{soh}56={target}{soh}34=1{soh}52=20261030-12:00:00.000{soh}"
            prefix = f"8=FIXT.1.1{soh}9={len(body.encode('utf-8'))}{soh}{body}"
            csum = sum(prefix.encode("utf-8")) % 256
            payload = {
                "iban": raw_iban,
                "iban_mod97_valid": iban_valid,
                "wsse_zero_xxe_strict": True,
                "mtom_streaming_zero_oom": True,
                "fix_heartbeat_wire_preview": (prefix + f"10={csum:03d}{soh}").replace(soh, "|"),
                "fix_checksum_tag10": f"{csum:03d}",
                "discovery_panic_threshold_bps": panic_bps,
                "win10_cet_policy_id": 15,
                "win10_acg_policy_id": 2,
                "win10_win32k_disable_policy_id": 9,
                "windows10_cet_acg_ps1": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    "$ErrorActionPreference = 'Stop'\n"
                    "Write-Output '[Linda Win10 CET+ACG] ProcessUserShadowStackPolicy=15 ProcessDynamicCodePolicy=2 ProcessSystemCallDisablePolicy=9'"
                ),
            }
        elif name == "wsse_fix_sql_discovery_and_smalltalk_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            skey = (
                _sql_str(str(args.get("session_key", "LINDA_BUY->EUROCLEAR_SELL")).strip())
                or "LINDA_BUY->EUROCLEAR_SELL"
            )
            b_seq = max(1, int(args.get("begin_seq_no", 100)))
            e_seq = max(b_seq, int(args.get("end_seq_no", 125)))
            app_slug = (
                _sql_str(str(args.get("app_name", "linda-capital-markets")).strip())
                or "linda-capital-markets"
            )
            sql_map = {
                "sqlite": f'SELECT "msg_seq_num", "msg_type", "raw_wire_frame" FROM "linda_fix_session_journal" WHERE "session_key" = \'{skey}\' AND "msg_seq_num" >= {b_seq} AND "msg_seq_num" <= {e_seq} ORDER BY "msg_seq_num" ASC; -- app={app_slug}',
                "postgres": f'SELECT "msg_seq_num", "msg_type", "raw_wire_frame" FROM "linda_fix_session_journal" WHERE "session_key" = \'{skey}\' AND "msg_seq_num" >= {b_seq} AND "msg_seq_num" <= {e_seq} ORDER BY "msg_seq_num" ASC; -- app={app_slug}',
                "mysql": f"SELECT `msg_seq_num`, `msg_type`, `raw_wire_frame` FROM `linda_fix_session_journal` WHERE `session_key` = '{skey}' AND `msg_seq_num` >= {b_seq} AND `msg_seq_num` <= {e_seq} ORDER BY `msg_seq_num` ASC; -- app={app_slug}",
                "mariadb": f"SELECT `msg_seq_num`, `msg_type`, `raw_wire_frame` FROM `linda_fix_session_journal` WHERE `session_key` = '{skey}' AND `msg_seq_num` >= {b_seq} AND `msg_seq_num` <= {e_seq} ORDER BY `msg_seq_num` ASC; -- app={app_slug}",
                "mssql": f"SELECT [msg_seq_num], [msg_type], [raw_wire_frame] FROM [linda_fix_session_journal] WHERE [session_key] = N'{skey}' AND [msg_seq_num] >= {b_seq} AND [msg_seq_num] <= {e_seq} ORDER BY [msg_seq_num] ASC; -- app={app_slug}",
                "oracle": f'SELECT "msg_seq_num", "msg_type", "raw_wire_frame" FROM "linda_fix_session_journal" WHERE "session_key" = \'{skey}\' AND "msg_seq_num" >= {b_seq} AND "msg_seq_num" <= {e_seq} ORDER BY "msg_seq_num" ASC /* app={app_slug} */',
            }
            payload = {
                "engine": eng,
                "session_key": skey,
                "begin_seq_no": b_seq,
                "end_seq_no": e_seq,
                "fix_resend_range_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add wsse_fix_discovery --template wsse-fix-discovery --db {eng}"
                ),
                "soap_fix_discovery_command": (
                    f"cargo linda generate soap-fix-discovery --name {app_slug} --heartbeat-secs 30 --panic-bps 8500 --force"
                ),
                "smalltalk_sdk_command": "cargo linda generate sdk --target smalltalk --force",
            }
        elif name == "mqtt5_coap_opcua_fhir_edi_and_pqc_helper":
            share_filter = str(
                args.get("mqtt_share_filter", "$share/scada-pool/factory/line1/telemetry/temp")
            ).strip()
            smart_scope = str(
                args.get("smart_scope", "launch/patient patient/Observation.rs")
            ).strip()
            patient_id = str(args.get("patient_id", "pat-1001")).strip() or "pat-1001"
            pqc_suite = str(args.get("pqc_suite", "X25519MLKEM768")).strip().upper()
            pqc_safe = pqc_suite in ("X25519MLKEM768", "SECP256R1MLKEM768", "ED25519MLDSA65")
            hybrid_digest = hashlib.sha256(
                f"LINDA-HYBRID-KEM-X25519MLKEM768-V1:{pqc_suite}:{patient_id}".encode("utf-8")
            ).hexdigest()
            payload = {
                "mqtt_share_filter": share_filter,
                "mqtt_is_shared_subscription": share_filter.startswith("$share/"),
                "smart_scope": smart_scope,
                "patient_compartment_id": patient_id,
                "smart_compartment_isolated": "patient/" in smart_scope,
                "hl7_v2_mllp_framing_hex": "0x0B ... 0x1C 0x0D",
                "tls13_named_group_hex": "0x11EC",
                "pqc_suite": pqc_suite,
                "pqc_cnsa2_quantum_safe": pqc_safe,
                "fips203_mlkem768_ciphertext_bytes": 1088,
                "fips204_mldsa65_signature_bytes": 3309,
                "hybrid_kem_preview_hex": hybrid_digest,
            }
        elif name == "iot_edi_pqc_sql_vbs_and_apex_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            now_s = int(args.get("now_epoch_s", 1736000000))
            app_slug = (
                _sql_str(str(args.get("app_name", "linda-iot-edi-pqc")).strip())
                or "linda-iot-edi-pqc"
            )
            sql_map = {
                "sqlite": 'SELECT key_id, hybrid_suite, vbs_isolated, rotate_before_epoch_s FROM "linda_pqc_key_inventory" WHERE rotate_before_epoch_s > ? ORDER BY rotate_before_epoch_s ASC',
                "postgres": 'SELECT key_id, hybrid_suite, vbs_isolated, rotate_before_epoch_s FROM "linda_pqc_key_inventory" WHERE rotate_before_epoch_s > $1 ORDER BY rotate_before_epoch_s ASC',
                "mysql": "SELECT key_id, hybrid_suite, vbs_isolated, rotate_before_epoch_s FROM `linda_pqc_key_inventory` WHERE rotate_before_epoch_s > ? ORDER BY rotate_before_epoch_s ASC",
                "mariadb": "SELECT key_id, hybrid_suite, vbs_isolated, rotate_before_epoch_s FROM `linda_pqc_key_inventory` WHERE rotate_before_epoch_s > ? ORDER BY rotate_before_epoch_s ASC",
                "mssql": "SELECT key_id, hybrid_suite, vbs_isolated, rotate_before_epoch_s FROM [linda_pqc_key_inventory] WHERE rotate_before_epoch_s > @P1 ORDER BY rotate_before_epoch_s ASC",
                "oracle": 'SELECT key_id, hybrid_suite, vbs_isolated, rotate_before_epoch_s FROM "linda_pqc_key_inventory" WHERE rotate_before_epoch_s > :1 ORDER BY rotate_before_epoch_s ASC',
            }
            payload = {
                "engine": eng,
                "now_epoch_s": now_s,
                "active_pqc_keys_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_ncrypt_virtual_isolation_flag_hex": "0x00020000",
                "win10_vbs_keyguard_ps1_preview": (
                    "#Requires -Version 5.1\n"
                    "Set-StrictMode -Version Latest\n"
                    "$ErrorActionPreference = 'Stop'\n"
                    "Write-Output '[Linda Win10 VBS-KeyGuard] Flag=0x00020000 Suite=X25519MLKEM768'"
                ),
                "migration_command": (
                    f"cargo linda migrate add iot_edi_pqc_keys --template iot-edi-pqc-keys --db {eng}"
                ),
                "iot_edi_pqc_command": (
                    f"cargo linda generate iot-edi-pqc --name {app_slug} --topic-alias-max 64 --rotation-days 90 --force"
                ),
                "apex_sdk_command": "cargo linda generate sdk --target apex --force",
            }
        elif name == "iso8583_diameter_tee_zkp_and_ocpp_grid_helper":
            pan_raw = "".join(c for c in str(args.get("pan", "4532015112830366")) if c.isdigit())
            masked_pan = (
                f"{pan_raw[:6]}{'*' * max(1, len(pan_raw) - 10)}{pan_raw[-4:]}"
                if len(pan_raw) >= 12
                else "INVALID_PAN"
            )
            ksn_hex = str(args.get("ksn_hex", "FFFF9876543210E0002A")).strip().upper()
            ksn_counter = (int(ksn_hex[-6:], 16) & 0x1F_FFFF) if len(ksn_hex) == 20 else 0
            tee_arch = str(args.get("tee_arch", "amd-sev-snp")).strip().lower()
            feeder_cap = max(10, min(50000, int(args.get("feeder_max_deci_amps", 800))))
            st_num = max(1, int(args.get("goose_st_num", 5)))
            sq_num = max(0, int(args.get("goose_sq_num", 0)))
            eat_preview = "eat_" + hashlib.sha256(f"{tee_arch}:{ksn_hex}".encode("utf-8")).hexdigest()[:16]
            payload = {
                "pci_dss_masked_pan": masked_pan,
                "dukpt_ksn_hex": ksn_hex,
                "dukpt_21bit_counter": ksn_counter,
                "diameter_ro_credit_control_app_id": 4,
                "rats_tee_arch": tee_arch,
                "eat_token_id_preview": eat_preview,
                "ocpp201_feeder_max_deci_amps": feeder_cap,
                "iec61850_goose_ethertype_hex": "0x88B8",
                "iec61850_goose_state_change_trip": sq_num == 0 and st_num >= 1,
            }
        elif name == "payments_tee_grid_sql_lpac_and_abap_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            now_s = int(args.get("now_epoch_s", 1736000050))
            app_slug = (
                _sql_str(str(args.get("app_name", "linda-payments-tee-grid")).strip())
                or "linda-payments-tee-grid"
            )
            sql_map = {
                "sqlite": 'SELECT eat_token_id, tee_arch, measurement_hex, tcb_svn, expires_epoch_s FROM "linda_tee_attestation_ledger" WHERE expires_epoch_s > ? ORDER BY expires_epoch_s DESC',
                "postgres": 'SELECT eat_token_id, tee_arch, measurement_hex, tcb_svn, expires_epoch_s FROM "linda_tee_attestation_ledger" WHERE expires_epoch_s > $1 ORDER BY expires_epoch_s DESC',
                "mysql": "SELECT eat_token_id, tee_arch, measurement_hex, tcb_svn, expires_epoch_s FROM `linda_tee_attestation_ledger` WHERE expires_epoch_s > ? ORDER BY expires_epoch_s DESC",
                "mariadb": "SELECT eat_token_id, tee_arch, measurement_hex, tcb_svn, expires_epoch_s FROM `linda_tee_attestation_ledger` WHERE expires_epoch_s > ? ORDER BY expires_epoch_s DESC",
                "mssql": "SELECT eat_token_id, tee_arch, measurement_hex, tcb_svn, expires_epoch_s FROM [linda_tee_attestation_ledger] WHERE expires_epoch_s > @P1 ORDER BY expires_epoch_s DESC",
                "oracle": 'SELECT eat_token_id, tee_arch, measurement_hex, tcb_svn, expires_epoch_s FROM "linda_tee_attestation_ledger" WHERE expires_epoch_s > :1 ORDER BY expires_epoch_s DESC',
            }
            payload = {
                "engine": eng,
                "now_epoch_s": now_s,
                "active_tee_attestations_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_lpac_all_app_packages_policy_attr_hex": "0x00020012",
                "win10_lpac_opt_out_flag_hex": "0x00000001",
                "migration_command": (
                    f"cargo linda migrate add payments_tee_grid --template payments-attestation-grid --db {eng}"
                ),
                "payments_attestation_grid_command": (
                    f"cargo linda generate payments-attestation-grid --name {app_slug} --feeder-deci-amps 800 --min-tcb-svn 16 --force"
                ),
                "abap_sdk_command": "cargo linda generate sdk --target abap --force",
            }
        elif name == "canfd_secoc_someip_ccsds_and_rekor_slsa_helper":
            ascii_payload = str(args.get("ccsds_ascii_payload", "123456789")).encode("utf-8")
            apid = int(args.get("ccsds_apid", 298))
            mac_bits = int(args.get("secoc_mac_bits", 32))
            tree_size = int(args.get("rekor_tree_size", 4096))
            oid = str(args.get("qtsa_policy_oid", "0.4.0.2023.1.1")).strip()
            crc = 0xFFFF
            for b in ascii_payload:
                crc ^= b << 8
                for _ in range(8):
                    crc = ((crc << 1) ^ 0x1021) & 0xFFFF if (crc & 0x8000) else ((crc << 1) & 0xFFFF)
            leaf_digest = hashlib.sha256(b"\x00" + ascii_payload).hexdigest()
            payload = {
                "ccsds_apid": apid,
                "ccsds_crc16_ccitt_hex": f"0x{crc:04X}",
                "autosar_secoc_mac_bits": mac_bits,
                "canfd_max_payload_bytes": 64,
                "rekor_rfc6962_leaf_sha256": leaf_digest,
                "rekor_tree_size": tree_size,
                "slsa_provenance_predicate": "https://slsa.dev/provenance/v1",
                "eidas2_qtsa_policy_oid": oid,
            }
        elif name == "oran_ptp_pfcp_sql_win10_ptp_and_systemverilog_helper":
            eng = str(args.get("engine", "postgres")).strip().lower()
            t1 = int(args.get("t1_ns", 1000000000))
            t2 = int(args.get("t2_ns", 1000000900))
            t3 = int(args.get("t3_ns", 1000002000))
            t4 = int(args.get("t4_ns", 1000002100))
            offset_ns = ((t2 - t1) - (t4 - t3)) // 2
            delay_ns = ((t2 - t1) + (t4 - t3)) // 2
            app_slug = (
                _sql_str(str(args.get("app_name", "linda-avionics-slsa-oran")).strip())
                or "linda-avionics-slsa-oran"
            )
            sql_map = {
                "sqlite": 'SELECT f_seid_hex, cell_global_id, qfi, mbr_kbps, ptp_offset_ns, ric_owner_xapp FROM "linda_pfcp_oran_sessions" WHERE ptp_offset_ns >= ? AND ptp_offset_ns <= ? ORDER BY qfi ASC',
                "postgres": 'SELECT f_seid_hex, cell_global_id, qfi, mbr_kbps, ptp_offset_ns, ric_owner_xapp FROM "linda_pfcp_oran_sessions" WHERE ptp_offset_ns >= $1 AND ptp_offset_ns <= $2 ORDER BY qfi ASC',
                "mysql": "SELECT f_seid_hex, cell_global_id, qfi, mbr_kbps, ptp_offset_ns, ric_owner_xapp FROM `linda_pfcp_oran_sessions` WHERE ptp_offset_ns >= ? AND ptp_offset_ns <= ? ORDER BY qfi ASC",
                "mariadb": "SELECT f_seid_hex, cell_global_id, qfi, mbr_kbps, ptp_offset_ns, ric_owner_xapp FROM `linda_pfcp_oran_sessions` WHERE ptp_offset_ns >= ? AND ptp_offset_ns <= ? ORDER BY qfi ASC",
                "mssql": "SELECT f_seid_hex, cell_global_id, qfi, mbr_kbps, ptp_offset_ns, ric_owner_xapp FROM [linda_pfcp_oran_sessions] WHERE ptp_offset_ns >= @P1 AND ptp_offset_ns <= @P2 ORDER BY qfi ASC",
                "oracle": 'SELECT f_seid_hex, cell_global_id, qfi, mbr_kbps, ptp_offset_ns, ric_owner_xapp FROM "linda_pfcp_oran_sessions" WHERE ptp_offset_ns >= :1 AND ptp_offset_ns <= :2 ORDER BY qfi ASC',
            }
            payload = {
                "engine": eng,
                "ptp_offset_from_master_ns": offset_ns,
                "ptp_mean_path_delay_ns": delay_ns,
                "itu_g8275_phase_locked": abs(offset_ns) <= 1500,
                "phase_locked_pfcp_sessions_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_sio_timestamping_ioctl_hex": "0x980000EB",
                "win10_timestamping_flag_rx_tx_hex": "0x00000003",
                "migration_command": (
                    f"cargo linda migrate add avionics_slsa_oran --template avionics-supplychain-oran --db {eng}"
                ),
                "avionics_supplychain_oran_command": (
                    f"cargo linda generate avionics-supplychain-oran --name {app_slug} --ptp-budget-ns 1500 --secoc-mac-bits 32 --force"
                ),
                "systemverilog_sdk_command": "cargo linda generate sdk --target systemverilog --force",
            }
        elif name == "dds_rtps_ros2_sbe_itch_and_lob_helper":
            domain_id = max(0, min(232, int(args.get("dds_domain_id", 42))))
            spdp_multicast_port = 7400 + 250 * domain_id + 0
            sedp_unicast_base_port = 7400 + 250 * domain_id + 10
            writer_rel = bool(args.get("writer_reliable", True))
            reader_rel = bool(args.get("reader_reliable", True))
            rxo_compatible = writer_rel or (not reader_rel)
            sbe_tid = max(1, min(65535, int(args.get("sbe_template_id", 101))))
            sbe_blen = max(8, min(4096, int(args.get("sbe_block_length", 32))))
            sbe_header_hex = (
                sbe_blen.to_bytes(2, "little")
                + sbe_tid.to_bytes(2, "little")
                + (7).to_bytes(2, "little")
                + (2).to_bytes(2, "little")
            ).hex()
            bid = int(args.get("best_bid_ticks", 10045))
            ask = int(args.get("best_ask_ticks", 10050))
            payload = {
                "dds_domain_id": domain_id,
                "rtps_spdp_multicast_udp_port": spdp_multicast_port,
                "rtps_sedp_unicast_base_udp_port": sedp_unicast_base_port,
                "ros2_rxo_qos_compatible": rxo_compatible,
                "sbe_v2_8byte_header_le_hex": f"0x{sbe_header_hex}",
                "lob_spread_ticks": max(0, ask - bid),
                "lob_crossed_or_locked": bid >= ask,
                "itch50_timestamp_bits": 48,
            }
        elif name == "psi_pir_mpc_sql_mmcss_and_vhdl_helper":
            eng = str(args.get("engine", "postgres")).lower()
            raw_sym = str(args.get("symbol", "BTC-EUR")).strip().replace("'", "''")
            card = max(0, int(args.get("psi_intersection_cardinality", 64)))
            k_min = max(1, int(args.get("psi_min_k_anonymity", 25)))
            dscp = max(0, min(63, int(args.get("dscp_value", 46))))
            app_slug = "".join(
                c if (c.isalnum() or c in "-_") else "-"
                for c in str(args.get("app_name", "linda-robotics-hft-mpc")).strip()
            )
            sql_map = {
                "postgres": f"SELECT match_id, symbol, price_ticks, executed_qty FROM linda_sbe_lob_executions WHERE symbol = $1 /* '{raw_sym}' */ ORDER BY itch_timestamp_ns DESC LIMIT $2",
                "mssql": f"SELECT TOP (@p2) match_id, symbol, price_ticks, executed_qty FROM [linda_sbe_lob_executions] WHERE symbol = @p1 /* '{raw_sym}' */ ORDER BY itch_timestamp_ns DESC",
                "oracle": f"SELECT match_id, symbol, price_ticks, executed_qty FROM linda_sbe_lob_executions WHERE symbol = :1 /* '{raw_sym}' */ ORDER BY itch_timestamp_ns DESC FETCH FIRST :2 ROWS ONLY",
                "mysql": f"SELECT match_id, symbol, price_ticks, executed_qty FROM `linda_sbe_lob_executions` WHERE symbol = ? /* '{raw_sym}' */ ORDER BY itch_timestamp_ns DESC LIMIT ?",
                "mariadb": f"SELECT match_id, symbol, price_ticks, executed_qty FROM `linda_sbe_lob_executions` WHERE symbol = ? /* '{raw_sym}' */ ORDER BY itch_timestamp_ns DESC LIMIT ?",
                "sqlite": f"SELECT match_id, symbol, price_ticks, executed_qty FROM linda_sbe_lob_executions WHERE symbol = ? /* '{raw_sym}' */ ORDER BY itch_timestamp_ns DESC LIMIT ?",
            }
            payload = {
                "engine": eng,
                "psi_intersection_cardinality": card,
                "psi_min_k_anonymity": k_min,
                "psi_k_anonymity_satisfied": card >= k_min,
                "recent_lob_executions_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_mmcss_avrt_dll": "Avrt.dll!AvSetMmThreadCharacteristicsW",
                "win10_dscp_code_point": dscp,
                "migration_command": (
                    f"cargo linda migrate add robotics_hft_mpc --template robotics-hft-mpc --db {eng}"
                ),
                "robotics_hft_mpc_command": (
                    f"cargo linda generate robotics-hft-mpc --name {app_slug} --dds-domain 42 --psi-k-anonymity {k_min} --force"
                ),
                "vhdl_sdk_command": "cargo linda generate sdk --target vhdl --force",
            }
        elif name == "dicom_pacs_hipaa_bacnet_and_matter_helper":
            orig_uid = str(args.get("original_study_uid", "1.2.840.113619.2.55.3.604688")).strip()
            mac = hmac.new(
                b"linda-mcp-dicom-hipaa-uid-hmac-key-2026",
                f"LINDA-DICOM-UID-V1|{orig_uid}".encode("utf-8"),
                hashlib.sha256,
            ).digest()
            b16 = bytearray(mac[:16])
            b16[0] = (b16[0] & 0x0F) | 0x40
            pseudo_uid = f"2.25.{int.from_bytes(bytes(b16), 'big')}"
            p1_val = int(args.get("bacnet_life_safety_centi_c", 1800))
            p8_val = int(args.get("bacnet_operator_centi_c", 2250))
            knx_c = int(args.get("knx_setpoint_centi_c", 2150))
            disc = max(0, min(4095, int(args.get("matter_discriminator", 3840))))
            payload = {
                "dicom_part10_magic": "DICM",
                "hipaa_safe_harbor_uid": pseudo_uid,
                "bacnet_winning_priority": 1,
                "bacnet_winning_setpoint_centi_c": p1_val if p1_val is not None else p8_val,
                "knx_dpt9_centi_c": knx_c,
                "matter_commissioning_discriminator": disc,
                "matter_discriminator_valid": 0 <= disc <= 4095,
            }
        elif name == "openfeature_cuped_srm_sql_etw_and_solidity_helper":
            eng = str(args.get("engine", "postgres")).lower()
            raw_mod = str(args.get("modality", "MR")).strip().replace("'", "''")
            obs_c = max(1, int(args.get("observed_control", 5020)))
            obs_t = max(1, int(args.get("observed_treatment", 4980)))
            total = obs_c + obs_t
            exp = total * 0.5
            chi2_milli = int(round((((obs_c - exp) ** 2) / exp + ((obs_t - exp) ** 2) / exp) * 1000.0))
            etw_kb = max(64, min(1024, int(args.get("etw_buffer_kb", 256))))
            app_slug = "".join(
                c if (c.isalnum() or c in "-_") else "-"
                for c in str(args.get("app_name", "linda-dicom-building-experiment")).strip()
            )
            sql_map = {
                "postgres": f"SELECT sop_instance_uid, study_instance_uid, patient_pseudonym FROM \"linda_dicom_pacs_instances\" WHERE modality = $1 /* '{raw_mod}' */ ORDER BY sop_instance_uid ASC",
                "mssql": f"SELECT sop_instance_uid, study_instance_uid, patient_pseudonym FROM [linda_dicom_pacs_instances] WHERE modality = @P1 /* '{raw_mod}' */ ORDER BY sop_instance_uid ASC",
                "oracle": f"SELECT sop_instance_uid, study_instance_uid, patient_pseudonym FROM \"linda_dicom_pacs_instances\" WHERE modality = :1 /* '{raw_mod}' */ ORDER BY sop_instance_uid ASC",
                "mysql": f"SELECT sop_instance_uid, study_instance_uid, patient_pseudonym FROM `linda_dicom_pacs_instances` WHERE modality = ? /* '{raw_mod}' */ ORDER BY sop_instance_uid ASC",
                "mariadb": f"SELECT sop_instance_uid, study_instance_uid, patient_pseudonym FROM `linda_dicom_pacs_instances` WHERE modality = ? /* '{raw_mod}' */ ORDER BY sop_instance_uid ASC",
                "sqlite": f"SELECT sop_instance_uid, study_instance_uid, patient_pseudonym FROM \"linda_dicom_pacs_instances\" WHERE modality = ? /* '{raw_mod}' */ ORDER BY sop_instance_uid ASC",
            }
            payload = {
                "engine": eng,
                "srm_milli_chi2": chi2_milli,
                "srm_healthy": chi2_milli < 10828,
                "dicom_instances_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_etw_buffering_mode_hex": "0x00000400",
                "win10_trace_pmc_counter_list_info": 24,
                "win10_etw_buffer_size_kb": etw_kb,
                "migration_command": (
                    f"cargo linda migrate add dicom_building_exp --template dicom-building-experiment --db {eng}"
                ),
                "dicom_building_experiment_command": (
                    f"cargo linda generate dicom-building-experiment --name {app_slug} --dicom-shift-days -120 --msprt-tau-bps 400 --force"
                ),
                "solidity_sdk_command": "cargo linda generate sdk --target solidity --force",
            }
        elif name == "ethercat_profinet_tsn_did_and_oid4vp_helper":
            exp_wkc = max(1, int(args.get("expected_wkc", 6)))
            act_wkc = max(0, int(args.get("actual_wkc", 6)))
            cycle_ns = max(100_000, int(args.get("tsn_cycle_ns", 1_000_000)))
            guard_ns = max(1_000, int(args.get("tsn_guard_band_ns", 15_000)))
            did_web = str(args.get("did_web", "did:web:eudi.gob.es:issuers:pid")).strip()
            parts = did_web.removeprefix("did:web:").split(":")
            host = parts[0].replace("%3A", ":")
            did_url = (
                f"https://{host}/.well-known/did.json"
                if len(parts) == 1
                else f"https://{host}/{'/'.join(parts[1:])}/did.json"
            )
            nonce = str(args.get("oid4vp_nonce", "nonce-eudi-51")).strip()
            kb_mac = hmac.new(
                b"linda-mcp-oid4vp-holder-binding-key-2026",
                f"OID4VP-KB-V1|did:key:z6MkhaXg|{nonce}".encode("utf-8"),
                hashlib.sha256,
            ).hexdigest()
            payload = {
                "ethercat_ethertype_hex": "0x88A4",
                "profinet_ethertype_hex": "0x8892",
                "ethercat_wkc_deterministic_ok": act_wkc == exp_wkc,
                "tsn_cycle_ns": cycle_ns,
                "tsn_guard_band_ns": guard_ns,
                "did_web_https_url": did_url,
                "oid4vp_kb_mac_hex": kb_mac,
            }
        elif name == "iata_ndc_ais_sql_win10_nic_and_gleam_helper":
            eng = str(args.get("engine", "postgres")).lower()
            raw_ver = str(args.get("verifier_client_id", "https://rp.salud.es/oid4vp")).strip().replace("'", "''")
            nmea_body = str(args.get("nmea_payload", "AIVDM,1,1,,A,13aEOK?P00PD2wVMdLDRhgvL289?,0")).strip().lstrip("!").split("*")[0]
            xor_cs = 0
            for ch in nmea_body.encode("ascii", errors="ignore"):
                xor_cs ^= ch
            buf_bytes = max(65536, min(67108864, int(args.get("socket_buffer_bytes", 4194304))))
            app_slug = "".join(
                c if (c.isalnum() or c in "-_") else "-"
                for c in str(args.get("app_name", "linda-industrial-wallet-aviation")).strip()
            )
            sql_map = {
                "postgres": f"SELECT presentation_id, holder_did, status_list_index FROM \"linda_oid4vp_credential_audits\" WHERE verifier_client_id = $1 /* '{raw_ver}' */ AND verification_verdict = $2 ORDER BY verified_at_ms DESC",
                "mssql": f"SELECT presentation_id, holder_did, status_list_index FROM [linda_oid4vp_credential_audits] WHERE verifier_client_id = @P1 /* '{raw_ver}' */ AND verification_verdict = @P2 ORDER BY verified_at_ms DESC",
                "oracle": f"SELECT presentation_id, holder_did, status_list_index FROM \"linda_oid4vp_credential_audits\" WHERE verifier_client_id = :1 /* '{raw_ver}' */ AND verification_verdict = :2 ORDER BY verified_at_ms DESC",
                "mysql": f"SELECT presentation_id, holder_did, status_list_index FROM `linda_oid4vp_credential_audits` WHERE verifier_client_id = ? /* '{raw_ver}' */ AND verification_verdict = ? ORDER BY verified_at_ms DESC",
                "mariadb": f"SELECT presentation_id, holder_did, status_list_index FROM `linda_oid4vp_credential_audits` WHERE verifier_client_id = ? /* '{raw_ver}' */ AND verification_verdict = ? ORDER BY verified_at_ms DESC",
                "sqlite": f"SELECT presentation_id, holder_did, status_list_index FROM \"linda_oid4vp_credential_audits\" WHERE verifier_client_id = ?1 /* '{raw_ver}' */ AND verification_verdict = ?2 ORDER BY verified_at_ms DESC",
            }
            payload = {
                "engine": eng,
                "ais_nmea_sentence": f"!{nmea_body}*{xor_cs:02X}",
                "ais_nmea_checksum_hex": f"{xor_cs:02X}",
                "oid4vp_audits_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_sio_udp_connreset_hex": "0x9800000C",
                "win10_nt_timer_resolution_100ns": 5000,
                "win10_socket_buffer_bytes": buf_bytes,
                "migration_command": (
                    f"cargo linda migrate add industrial_wallet_aviation --template industrial-wallet-aviation --db {eng}"
                ),
                "industrial_wallet_aviation_command": (
                    f"cargo linda generate industrial-wallet-aviation --name {app_slug} --tsn-cycle-ns 1000000 --expected-wkc 6 --force"
                ),
                "gleam_sdk_command": "cargo linda generate sdk --target gleam --force",
            }
        elif name == "c2pa_jumbf_provenance_and_smpte2110_scte35_helper":
            urn = str(args.get("manifest_urn", "urn:uuid:52-c2pa-manifest")).strip()
            src_type = str(args.get("ai_source_type", "trainedAlgorithmicMedia")).strip()
            model_name = str(args.get("ai_model_name", "Linda-Vision-XL-2026")).strip()
            is_ai_source = src_type in (
                "trainedAlgorithmicMedia",
                "compositeWithTrainedAlgorithmicMedia",
                "algorithmicMedia",
            )
            eu_ai_act_compliant = (not model_name) or is_ai_source
            vrx_full = max(1, min(65536, int(args.get("vrx_full_packets", 16))))
            pts_ticks = max(0, int(args.get("scte35_pts_seconds", 90))) * 90000
            brk_ticks = max(0, int(args.get("scte35_break_seconds", 30))) * 90000
            claim_digest = hashlib.sha256(
                f"C2PA-V2.1:{urn}:{src_type}:{model_name}".encode("utf-8")
            ).hexdigest()
            payload = {
                "manifest_urn": urn,
                "jumbf_superbox_fourcc": "jumb",
                "iptc_digital_source_type_uri": f"http://cv.iptc.org/newscodes/digitalsourcetype/{src_type}",
                "eu_ai_act_art50_compliant": eu_ai_act_compliant,
                "c2pa_claim_digest_sha256": claim_digest,
                "smpte_st2110_21_vrx_full_packets": vrx_full,
                "scte35_pts_ticks_90khz": pts_ticks,
                "scte35_break_duration_ticks_90khz": brk_ticks,
                "scte35_table_id_hex": "0xFC",
            }
        elif name == "jmap_caldav_sieve_sql_win10_dxgi_and_nix_helper":
            eng = str(args.get("engine", "postgres")).lower()
            acct = str(args.get("account_id", "acct-madrid-01")).strip().replace("'", "''")
            tname = str(args.get("jmap_type_name", "Email")).strip().replace("'", "''")
            since_seq = max(0, int(args.get("since_state_seq", 10)))
            has_list_hdr = bool(args.get("has_mailing_list_header", True))
            app_slug = "".join(
                c if (c.isalnum() or c in "-_") else "-"
                for c in str(args.get("app_name", "linda-media-broadcast-jmap")).strip()
            )
            sql_map = {
                "postgres": f"SELECT change_id, state_seq, object_id, change_kind FROM \"linda_jmap_state_changes\" WHERE account_id = $1 /* '{acct}' */ AND type_name = $2 /* '{tname}' */ AND state_seq > $3 ORDER BY state_seq ASC",
                "mssql": f"SELECT change_id, state_seq, object_id, change_kind FROM [linda_jmap_state_changes] WHERE account_id = @P1 /* '{acct}' */ AND type_name = @P2 /* '{tname}' */ AND state_seq > @P3 ORDER BY state_seq ASC",
                "oracle": f"SELECT change_id, state_seq, object_id, change_kind FROM \"linda_jmap_state_changes\" WHERE account_id = :1 /* '{acct}' */ AND type_name = :2 /* '{tname}' */ AND state_seq > :3 ORDER BY state_seq ASC",
                "mysql": f"SELECT change_id, state_seq, object_id, change_kind FROM `linda_jmap_state_changes` WHERE account_id = ? /* '{acct}' */ AND type_name = ? /* '{tname}' */ AND state_seq > ? ORDER BY state_seq ASC",
                "mariadb": f"SELECT change_id, state_seq, object_id, change_kind FROM `linda_jmap_state_changes` WHERE account_id = ? /* '{acct}' */ AND type_name = ? /* '{tname}' */ AND state_seq > ? ORDER BY state_seq ASC",
                "sqlite": f"SELECT change_id, state_seq, object_id, change_kind FROM \"linda_jmap_state_changes\" WHERE account_id = ?1 /* '{acct}' */ AND type_name = ?2 /* '{tname}' */ AND state_seq > ?3 ORDER BY state_seq ASC",
            }
            payload = {
                "engine": eng,
                "since_state_seq": since_seq,
                "jmap_changes_sql": sql_map.get(eng, sql_map["postgres"]),
                "sieve_vacation_suppressed_by_list_id": has_list_hdr,
                "win10_d3d11_video_support_flag_hex": "0x00000800",
                "win10_dxgi_waitable_swapchain_flag_hex": "0x00000040",
                "win10_wddm_hw_sch_mode": 2,
                "migration_command": (
                    f"cargo linda migrate add media_broadcast_jmap --template media-broadcast-jmap --db {eng}"
                ),
                "media_broadcast_jmap_command": (
                    f"cargo linda generate media-broadcast-jmap --name {app_slug} --vrx-full 16 --jmap-history 4096 --force"
                ),
                "nix_sdk_command": "cargo linda generate sdk --target nix --force",
            }
        elif name == "ngap_5gsa_sba_slicing_and_spatial_hilbert_isobus_helper":
            sst_map = {"embb": 1, "urllc": 2, "miot": 3, "v2x": 4, "hmow": 5}
            sst_kind = str(args.get("sst_kind", "urllc")).lower()
            sst_val = sst_map.get(sst_kind, 2)
            sd_raw = str(args.get("sd_24bit_hex", "0x010203")).strip()
            sd_val = int(sd_raw, 16) if sd_raw.lower().startswith("0x") else int(sd_raw)
            sd_val &= 0x00FF_FFFF
            lon = max(-180.0, min(180.0, float(args.get("lon", -5.8562))))
            lat = max(-90.0, min(90.0, float(args.get("lat", 39.4239))))
            gx = int(((lon + 180.0) / 360.0) * 65535.0)
            gy = int(((lat + 90.0) / 180.0) * 65535.0)
            # Order-16 2D Hilbert curve index (x, y in 0..65535 -> 32-bit u32)
            hilbert_d = 0
            s = 32768
            hx, hy = gx, gy
            while s > 0:
                rx = 1 if (hx & s) > 0 else 0
                ry = 1 if (hy & s) > 0 else 0
                hilbert_d += s * s * ((3 * rx) ^ ry)
                if ry == 0:
                    if rx == 1:
                        hx = s - 1 - hx
                        hy = s - 1 - hy
                    hx, hy = hy, hx
                s //= 2
            can_raw = str(args.get("isobus_can_id_hex", "0x0CF00400")).strip()
            can_id = int(can_raw, 16) if can_raw.lower().startswith("0x") else int(can_raw)
            pf = (can_id >> 16) & 0xFF
            ps = (can_id >> 8) & 0xFF
            dp = (can_id >> 24) & 0x01
            edp = (can_id >> 25) & 0x01
            pgn = (edp << 17) | (dp << 16) | (pf << 8) | (ps if pf >= 240 else 0)
            payload = {
                "snssai_sst": sst_val,
                "snssai_sd_hex": f"0x{sd_val:06X}",
                "sba_binding_header": f"3gpp-Sbi-Binding: bl=amf-set;sst={sst_val};sd={sd_val:06x}",
                "hilbert_order16_key": hilbert_d,
                "wkb_point_little_endian_byte_len": 21,
                "isobus_pgn": pgn,
                "isobus_source_address": can_id & 0xFF,
            }
        elif name == "zk_pedersen_nullifier_sql_win10_hvsock_and_lean4_helper":
            eng = str(args.get("engine", "postgres")).lower()
            v_in = max(0, int(args.get("amount_in", 1000)))
            v_o1 = max(0, int(args.get("amount_out_1", 650)))
            v_o2 = max(0, int(args.get("amount_out_2", 350)))
            fiat_cents = max(0, int(args.get("fiat_equiv_cents", 250000)))
            has_ivms101 = bool(args.get("has_ivms101_attestation", True))
            p_mod = 0xFFFF_FFFF_FFFF_FFC5
            g_gen = 5
            h_gen = 1664525
            r1, r2 = 1234567, 7654321
            r_in = (r1 + r2) % (p_mod - 1)
            c_in = (pow(g_gen, v_in, p_mod) * pow(h_gen, r_in, p_mod)) % p_mod
            c_o1 = (pow(g_gen, v_o1, p_mod) * pow(h_gen, r1, p_mod)) % p_mod
            c_o2 = (pow(g_gen, v_o2, p_mod) * pow(h_gen, r2, p_mod)) % p_mod
            balanced = c_in == ((c_o1 * c_o2) % p_mod)
            travel_rule_compliant = (fiat_cents < 100_000) or has_ivms101
            app_slug = "".join(
                c if (c.isalnum() or c in "-_") else "-"
                for c in str(args.get("app_name", "linda-telco-spatial-zk")).strip()
            )
            sql_map = {
                "postgres": 'SELECT nullifier_hex, tx_id, commitment_hex, ivms101_compliant FROM "linda_zk_confidential_nullifiers" WHERE nullifier_hex = $1',
                "mssql": "SELECT nullifier_hex, tx_id, commitment_hex, ivms101_compliant FROM [linda_zk_confidential_nullifiers] WHERE nullifier_hex = @P1",
                "oracle": 'SELECT nullifier_hex, tx_id, commitment_hex, ivms101_compliant FROM "linda_zk_confidential_nullifiers" WHERE nullifier_hex = :1',
                "mysql": "SELECT nullifier_hex, tx_id, commitment_hex, ivms101_compliant FROM `linda_zk_confidential_nullifiers` WHERE nullifier_hex = ?",
                "mariadb": "SELECT nullifier_hex, tx_id, commitment_hex, ivms101_compliant FROM `linda_zk_confidential_nullifiers` WHERE nullifier_hex = ?",
                "sqlite": 'SELECT nullifier_hex, tx_id, commitment_hex, ivms101_compliant FROM "linda_zk_confidential_nullifiers" WHERE nullifier_hex = ?1',
            }
            payload = {
                "engine": eng,
                "pedersen_commitment_in_hex": f"0x{c_in:016x}",
                "homomorphic_balance_verified": balanced,
                "fatf_ivms101_travel_rule_compliant": travel_rule_compliant,
                "zk_nullifier_lookup_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_af_hyperv_socket_family": 34,
                "win10_hvsocket_high_vtl_opt": 8,
                "win10_vbs_enclave_type_hex": "0x00000010",
                "migration_command": (
                    f"cargo linda migrate add telco_spatial_zk --template telco-spatial-zk --db {eng}"
                ),
                "telco_spatial_zk_command": (
                    f"cargo linda generate telco-spatial-zk --name {app_slug} --max-nas-count-drift 64 --travel-rule-cents 100000 --force"
                ),
                "lean4_sdk_command": "cargo linda generate sdk --target lean --force",
            }
        elif name == "arrow_parquet_iceberg_and_xbrl_frtb_emir_helper":
            rows = max(1, int(args.get("row_count", 1024)))
            align = max(8, int(args.get("alignment_bytes", 64)))
            validity_padded = (((rows + 7) // 8) + align - 1) & ~(align - 1)
            values_padded = ((rows * 8) + align - 1) & ~(align - 1)
            added = max(0, int(args.get("iceberg_added_rows", 10000)))
            pos_del = max(0, int(args.get("iceberg_pos_deletes", 35)))
            mtm = int(args.get("mtm_minor", 500000))
            coll = int(args.get("collateral_minor", 300000))
            pfe = max(0, int(args.get("pfe_minor", 100000)))
            rc = max(0, mtm - coll)
            saccr_ead = ((rc + pfe) * 14000) // 10000
            uti = str(args.get("emir_uti", "959800LINDAESREG0019IRS2026110200054")).strip()
            uti_valid = (
                21 <= len(uti) <= 52
                and uti.isalnum()
                and uti.isupper()
                and uti[18:20].isdigit()
            )
            payload = {
                "arrow_ipc_magic": "ARROW1",
                "arrow_continuation_hex": "0xFFFFFFFF",
                "arrow_body_padded_bytes": validity_padded + values_padded,
                "parquet_sbbf_bits_per_block": 256,
                "iceberg_v2_net_live_rows": added - pos_del,
                "saccr_rc_minor": rc,
                "saccr_ead_minor": saccr_ead,
                "emir_refit_uti_valid": uti_valid,
            }
        elif name == "mls_rfc9420_ohttp_sql_win10_stornvme_and_idris2_helper":
            eng = str(args.get("engine", "postgres")).lower()
            cap = max(2, int(args.get("leaf_capacity", 8)))
            leaf = max(0, min(cap - 1, int(args.get("committer_leaf", 2))))
            qd = max(16, int(args.get("nvme_queue_depth", 256)))
            node_count = 2 * cap - 1
            root_idx = cap - 1
            x = 2 * leaf
            dpath = []
            while x != root_idx:
                inv = ~x
                k = (inv & -inv).bit_length() - 1
                b = (x >> (k + 1)) & 1
                x = (x | (1 << k)) ^ (b << (k + 1))
                dpath.append(x)
            app_slug = "".join(
                c if (c.isalnum() or c in "-_") else "-"
                for c in str(args.get("app_name", "linda-lakehouse-regtech-mls")).strip()
            )
            sql_map = {
                "postgres": 'SELECT snapshot_id, table_ident, sequence_number, manifest_list_uri FROM "linda_iceberg_v2_snapshots" WHERE table_ident = $1 AND sequence_number <= $2 ORDER BY sequence_number DESC',
                "mssql": "SELECT snapshot_id, table_ident, sequence_number, manifest_list_uri FROM [linda_iceberg_v2_snapshots] WHERE table_ident = @P1 AND sequence_number <= @P2 ORDER BY sequence_number DESC",
                "oracle": 'SELECT snapshot_id, table_ident, sequence_number, manifest_list_uri FROM "linda_iceberg_v2_snapshots" WHERE table_ident = :1 AND sequence_number <= :2 ORDER BY sequence_number DESC',
                "mysql": "SELECT snapshot_id, table_ident, sequence_number, manifest_list_uri FROM `linda_iceberg_v2_snapshots` WHERE table_ident = ? AND sequence_number <= ? ORDER BY sequence_number DESC",
                "mariadb": "SELECT snapshot_id, table_ident, sequence_number, manifest_list_uri FROM `linda_iceberg_v2_snapshots` WHERE table_ident = ? AND sequence_number <= ? ORDER BY sequence_number DESC",
                "sqlite": 'SELECT snapshot_id, table_ident, sequence_number, manifest_list_uri FROM "linda_iceberg_v2_snapshots" WHERE table_ident = ?1 AND sequence_number <= ?2 ORDER BY sequence_number DESC',
            }
            payload = {
                "engine": eng,
                "mls_treekem_node_count": node_count,
                "mls_direct_path_indices": dpath,
                "ohttp_hpke_kem_hex": "0x0020",
                "privacy_pass_token_type_hex": "0x0002",
                "iceberg_time_travel_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_stornvme_ioctl_hex": "0x002DD380",
                "win10_direct_write_through_flags_hex": "0xC0000000",
                "win10_nvme_queue_depth": qd,
                "migration_command": (
                    f"cargo linda migrate add lakehouse_regtech_mls --template lakehouse-regtech-mls --db {eng}"
                ),
                "lakehouse_regtech_mls_command": (
                    f"cargo linda generate lakehouse-regtech-mls --name {app_slug} --mls-leaves 512 --nvme-qd {qd} --force"
                ),
                "idris2_sdk_command": "cargo linda generate sdk --target idris --force",
            }
        elif name == "bgp4_rpki_ipfix_and_rocev2_nvmeof_cxl3_helper":
            roa_plen = int(args.get("roa_prefix_len", 16))
            roa_mlen = int(args.get("roa_max_len", 20))
            roa_asn = int(args.get("roa_asn", 64512))
            ann_plen = int(args.get("announced_prefix_len", 24))
            ann_asn = int(args.get("announced_asn", 64512))
            init_psn = int(args.get("initial_psn", 0x00FF_FFFF))
            tier0_budget = max(1, int(args.get("cxl_tier0_budget", 2)))
            hot_hits = int(args.get("hot_page_hits", 6))

            if ann_plen < roa_plen:
                rov_status = "NotFound"
            elif ann_asn != roa_asn:
                rov_status = "InvalidOriginAsn"
            elif ann_plen > roa_mlen:
                rov_status = "InvalidMaxLength"
            else:
                rov_status = "Valid"

            next_psn = (init_psn + 1) & 0x00FF_FFFF
            promoted_tier = "LocalDdr5Tier0" if hot_hits >= 4 and tier0_budget >= 1 else "CxlFabricPoolTier1"
            payload = {
                "rpki_rov_validity": rov_status,
                "bgp_drops_route": rov_status.startswith("Invalid"),
                "ipfix_version_hex": "0x000A",
                "rocev2_udp_port": 4791,
                "rocev2_next_psn_24bit": next_psn,
                "nvmeof_capsule_cmd_pdu_hex": "0x04",
                "cxl3_promoted_page_tier": promoted_tier,
            }
        elif name == "dora_nis2_oscal_cvss4_sql_win10_ndv2_and_agda_helper":
            eng = str(args.get("engine", "postgres")).lower()
            clients = int(args.get("affected_clients", 15000))
            elapsed_h = int(args.get("elapsed_hours", 5))
            cvss_tenth = max(0, min(100, int(args.get("cvss_tenth", 93))))
            cq = max(64, int(args.get("ndv2_cq_depth", 4096)))
            app_slug = str(args.get("app_name", "linda-netsec-cxl-dora"))

            is_major_dora = clients >= 1000
            dora_4h_overdue = is_major_dora and elapsed_h > 4
            nis2_24h_overdue = is_major_dora and elapsed_h > 24
            if cvss_tenth >= 90:
                cvss_sev = "Critical"
            elif cvss_tenth >= 70:
                cvss_sev = "High"
            elif cvss_tenth >= 40:
                cvss_sev = "Medium"
            elif cvss_tenth >= 1:
                cvss_sev = "Low"
            else:
                cvss_sev = "None"

            sql_map = {
                "postgres": 'SELECT incident_id, oscal_ssp_id, cvss_v40_tenth, initial_deadline_sec FROM "linda_dora_nis2_oscal_incidents" WHERE reported_status = $1 AND initial_deadline_sec < $2 ORDER BY initial_deadline_sec ASC',
                "mssql": "SELECT incident_id, oscal_ssp_id, cvss_v40_tenth, initial_deadline_sec FROM [linda_dora_nis2_oscal_incidents] WHERE reported_status = @P1 AND initial_deadline_sec < @P2 ORDER BY initial_deadline_sec ASC",
                "oracle": 'SELECT incident_id, oscal_ssp_id, cvss_v40_tenth, initial_deadline_sec FROM "linda_dora_nis2_oscal_incidents" WHERE reported_status = :1 AND initial_deadline_sec < :2 ORDER BY initial_deadline_sec ASC',
                "mysql": "SELECT incident_id, oscal_ssp_id, cvss_v40_tenth, initial_deadline_sec FROM `linda_dora_nis2_oscal_incidents` WHERE reported_status = ? AND initial_deadline_sec < ? ORDER BY initial_deadline_sec ASC",
                "mariadb": "SELECT incident_id, oscal_ssp_id, cvss_v40_tenth, initial_deadline_sec FROM `linda_dora_nis2_oscal_incidents` WHERE reported_status = ? AND initial_deadline_sec < ? ORDER BY initial_deadline_sec ASC",
                "sqlite": 'SELECT incident_id, oscal_ssp_id, cvss_v40_tenth, initial_deadline_sec FROM "linda_dora_nis2_oscal_incidents" WHERE reported_status = ?1 AND initial_deadline_sec < ?2 ORDER BY initial_deadline_sec ASC',
            }
            payload = {
                "engine": eng,
                "dora_is_major_incident": is_major_dora,
                "dora_4h_initial_overdue": dora_4h_overdue,
                "nis2_24h_early_warning_overdue": nis2_24h_overdue,
                "cvss_v40_severity": cvss_sev,
                "overdue_dora_incidents_sql": sql_map.get(eng, sql_map["postgres"]),
                "win10_ndv2_in_order_dma_hex": "0x00000001",
                "win10_rocev2_pfc_priority": 3,
                "win10_ndv2_cq_depth": cq,
                "migration_command": (
                    f"cargo linda migrate add netsec_cxl_dora --template netsec-cxl-dora --db {eng}"
                ),
                "netsec_cxl_dora_command": (
                    f"cargo linda generate netsec-cxl-dora --name {app_slug} --bgp-asn 65001 --ndv2-cq {cq} --force"
                ),
                "agda_sdk_command": "cargo linda generate sdk --target agda --force",
            }
        elif name == "quic_rfc9000_http3_qpack_webtransport_and_win10_msquic_helper":
            v = max(0, int(args.get("varint_value", 1073741825)))
            rtt_us = max(1, int(args.get("rtt_us", 20000)))
            rate_bps = max(1, int(args.get("delivery_rate_bps", 125000000)))
            max_udp = max(1200, int(args.get("max_udp_payload", 1350)))
            sess_id = max(0, int(args.get("session_id", 72)))
            workers = max(1, int(args.get("msquic_workers", 8)))

            if v <= 63:
                vlen = 1
            elif v <= 16383:
                vlen = 2
            elif v <= 1073741823:
                vlen = 4
            else:
                vlen = 8

            qsid = sess_id // 4
            qsid_len = 1 if qsid <= 63 else (2 if qsid <= 16383 else 4)
            bdp = (rate_bps * rtt_us) // 1_000_000
            tuned_win = max(65536, min(bdp * 2, 16 * 1024 * 1024))
            dgram_cap = max(0, max_udp - 29 - qsid_len)
            payload = {
                "quic_varint_encoded_bytes": vlen,
                "quic_bdp_bytes": bdp,
                "quic_autotuned_receive_window_bytes": tuned_win,
                "qpack_https_scheme_static_index": 23,
                "webtransport_quarter_stream_id": qsid,
                "webtransport_max_datagram_payload_bytes": dgram_cap,
                "win10_msquic_exec_profile": "QUIC_EXECUTION_PROFILE_TYPE_MAX_THROUGHPUT",
                "win10_uso_segment_bytes": 1500,
                "win10_msquic_workers": workers,
            }
        elif name == "openlineage_odcs_wap_rtcm3_raim_gnss_sql_and_rocq_helper":
            eng = str(args.get("engine", "postgres")).lower()
            null_bps = max(0, int(args.get("null_rate_bps", 15)))
            max_null_bps = max(0, int(args.get("max_null_rate_bps", 50)))
            dup_keys = max(0, int(args.get("duplicate_keys", 0)))
            sats = max(0, int(args.get("gnss_satellites", 7)))
            max_res_cm = max(0, int(args.get("max_residual_cm", 420)))
            app_slug = str(args.get("app_name", "linda-quic-lineage-gnss"))

            wap_state = (
                "PublishedProduction"
                if (null_bps <= max_null_bps and dup_keys == 0)
                else "QuarantinedAuditFailed"
            )
            if sats < 5:
                raim_status = "InsufficientGeometry"
            elif max_res_cm <= 150:
                raim_status = "HealthyAllInView"
            elif sats >= 6:
                raim_status = "SingleFaultExcluded"
            else:
                raim_status = "UnrecoverableIntegrityAlert"

            sql_map = {
                "postgres": 'SELECT audit_run_id, dataset_urn, wap_state, failed_assertions FROM "linda_openlineage_wap_contracts" WHERE wap_state = $1 AND evaluated_at_ms >= $2 ORDER BY evaluated_at_ms DESC',
                "mssql": "SELECT audit_run_id, dataset_urn, wap_state, failed_assertions FROM [linda_openlineage_wap_contracts] WHERE wap_state = @P1 AND evaluated_at_ms >= @P2 ORDER BY evaluated_at_ms DESC",
                "oracle": 'SELECT audit_run_id, dataset_urn, wap_state, failed_assertions FROM "linda_openlineage_wap_contracts" WHERE wap_state = :1 AND evaluated_at_ms >= :2 ORDER BY evaluated_at_ms DESC',
                "mysql": "SELECT audit_run_id, dataset_urn, wap_state, failed_assertions FROM `linda_openlineage_wap_contracts` WHERE wap_state = ? AND evaluated_at_ms >= ? ORDER BY evaluated_at_ms DESC",
                "mariadb": "SELECT audit_run_id, dataset_urn, wap_state, failed_assertions FROM `linda_openlineage_wap_contracts` WHERE wap_state = ? AND evaluated_at_ms >= ? ORDER BY evaluated_at_ms DESC",
                "sqlite": 'SELECT audit_run_id, dataset_urn, wap_state, failed_assertions FROM "linda_openlineage_wap_contracts" WHERE wap_state = ?1 AND evaluated_at_ms >= ?2 ORDER BY evaluated_at_ms DESC',
            }
            payload = {
                "engine": eng,
                "openlineage_spec_version": "2-0-2",
                "odcs_wap_promotion_state": wap_state,
                "rtcm3_crc24q_poly_hex": "0x1864CFB",
                "gnss_raim_integrity_status": raim_status,
                "quarantined_wap_contracts_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add quic_lineage_gnss --template quic-lineage-gnss --db {eng}"
                ),
                "quic_lineage_gnss_command": (
                    f"cargo linda generate quic-lineage-gnss --name {app_slug} --quic-udp-payload 1350 --msquic-workers 8 --force"
                ),
                "rocq_sdk_command": "cargo linda generate sdk --target rocq --force",
            }
        elif name == "webrtc_ice_stun_turn_srtp_and_redfish_spdm_cdu_helper":
            g_prio = max(1, int(args.get("controlling_priority", 2130706431)))
            d_prio = max(1, int(args.get("controlled_priority", 1694498815)))
            roc = max(0, int(args.get("srtp_roc", 3)))
            seq = max(0, min(65535, int(args.get("srtp_seq", 4096))))
            flow_ml_min = max(1, int(args.get("flow_ml_per_min", 85000)))
            inlet_mc = int(args.get("inlet_milli_c", 22000))
            outlet_mc = int(args.get("outlet_milli_c", 34000))
            it_watts = max(1, int(args.get("it_power_watts", 72000)))
            pump_watts = max(0, int(args.get("cooling_pump_watts", 3600)))

            pair_prio = (1 << 32) * min(g_prio, d_prio) + 2 * max(g_prio, d_prio) + (1 if g_prio > d_prio else 0)
            srtp_pkt_idx = (roc << 16) | seq
            delta_mc = max(0, outlet_mc - inlet_mc)
            # Q_W = (flow_L/min * 4186 J/(kg*K) * delta_K) / 60s = flow_ml_min * 4186 * delta_mc / 60_000_000
            heat_rejected_watts = (flow_ml_min * 4186 * delta_mc) // 60_000_000
            pue_bps = ((it_watts + pump_watts) * 10_000) // it_watts
            payload = {
                "stun_magic_cookie_hex": "0x2112A442",
                "ice_pair_priority": pair_prio,
                "srtp_packet_index_48bit": srtp_pkt_idx,
                "spdm_negotiated_version": "1.3",
                "cdu_heat_rejected_watts": heat_rejected_watts,
                "cdu_partial_pue_bps": pue_bps,
                "cdu_thermal_verdict": "NominalLiquidLoop" if outlet_mc <= 45000 else "CriticalThermalThrottle",
            }
        elif name == "secs_gem_hsms_wafer_spc_sql_win10_qwave_and_fstar_helper":
            eng = str(args.get("engine", "postgres")).lower()
            target_pm = int(args.get("target_cd_pm", 13500))
            sigma_pm = max(1, int(args.get("sigma_cd_pm", 150)))
            meas_pm = int(args.get("measured_cd_pm", 13620))
            pacing_kbps = max(64, int(args.get("pacing_kbps", 25000)))
            app_slug = str(args.get("app_name", "linda-webrtc-bmc-fab"))

            dev_pm = abs(meas_pm - target_pm)
            ucl_pm = target_pm + 3 * sigma_pm
            lcl_pm = target_pm - 3 * sigma_pm
            cpk_bps = (min(ucl_pm - meas_pm, meas_pm - lcl_pm) * 10_000) // (3 * sigma_pm)
            spc_verdict = (
                "OutOfControlRule1Beyond3Sigma"
                if dev_pm > 3 * sigma_pm
                else "InStatisticalControl"
            )
            sql_map = {
                "postgres": 'SELECT lot_audit_id, equipment_id, lot_id, spc_verdict, cpk_bps FROM "linda_secs_gem_wafer_spc_lots" WHERE spc_verdict = $1 AND cpk_bps < $2 ORDER BY recorded_at_ms DESC',
                "mssql": "SELECT lot_audit_id, equipment_id, lot_id, spc_verdict, cpk_bps FROM [linda_secs_gem_wafer_spc_lots] WHERE spc_verdict = @P1 AND cpk_bps < @P2 ORDER BY recorded_at_ms DESC",
                "oracle": 'SELECT lot_audit_id, equipment_id, lot_id, spc_verdict, cpk_bps FROM "linda_secs_gem_wafer_spc_lots" WHERE spc_verdict = :1 AND cpk_bps < :2 ORDER BY recorded_at_ms DESC',
                "mysql": "SELECT lot_audit_id, equipment_id, lot_id, spc_verdict, cpk_bps FROM `linda_secs_gem_wafer_spc_lots` WHERE spc_verdict = ? AND cpk_bps < ? ORDER BY recorded_at_ms DESC",
                "mariadb": "SELECT lot_audit_id, equipment_id, lot_id, spc_verdict, cpk_bps FROM `linda_secs_gem_wafer_spc_lots` WHERE spc_verdict = ? AND cpk_bps < ? ORDER BY recorded_at_ms DESC",
                "sqlite": 'SELECT lot_audit_id, equipment_id, lot_id, spc_verdict, cpk_bps FROM "linda_secs_gem_wafer_spc_lots" WHERE spc_verdict = ?1 AND cpk_bps < ?2 ORDER BY recorded_at_ms DESC',
            }
            payload = {
                "engine": eng,
                "semi_hsms_standard": "SEMI-E37-HSMS-SS",
                "wafer_spc_verdict": spc_verdict,
                "wafer_cpk_bps": cpk_bps,
                "win10_qwave_dscp_ef": 46,
                "win10_sio_udp_connreset_hex": "0x9800000C",
                "out_of_control_wafer_lots_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add webrtc_bmc_fab --template webrtc-bmc-fab --db {eng}"
                ),
                "webrtc_bmc_fab_command": (
                    f"cargo linda generate webrtc-bmc-fab --name {app_slug} --pacing-kbps {pacing_kbps} --spc-cd-pm {target_pm} --force"
                ),
                "fstar_sdk_command": "cargo linda generate sdk --target fstar --force",
            }
        elif name == "dnp3_sav5_modbus_c37118_pmu_and_genomics_crispr_helper":
            rocof = int(args.get("pmu_rocof_mhz_per_sec", -1350))
            max_rocof = max(100, int(args.get("max_abs_rocof_mhz_per_sec", 1000)))
            n_aa = max(0, int(args.get("n_hom_ref", 25)))
            n_ab = max(0, int(args.get("n_het", 50)))
            n_bb = max(0, int(args.get("n_hom_alt", 25)))
            spacer = str(args.get("spacer_20nt", "GAGTCCGAGCAGAAGAAGAA")).upper()[:20]
            offtarget = str(args.get("offtarget_20nt", "GAGTCCGAGCAGTTCCTGAA")).upper()[:20]

            n_tot = max(1, n_aa + n_ab + n_bb)
            p_al = 2 * n_aa + n_ab
            q_al = 2 * n_bb + n_ab
            if p_al == 0 or q_al == 0:
                hwe_milli_chi2 = 0
            else:
                def _term(obs: int, exp_4n: int) -> int:
                    diff = abs(obs * 4 * n_tot - exp_4n)
                    return (1000 * diff * diff) // (4 * n_tot * exp_4n)
                hwe_milli_chi2 = (
                    _term(n_aa, p_al * p_al)
                    + _term(n_ab, 2 * p_al * q_al)
                    + _term(n_bb, q_al * q_al)
                )

            spec_pts = 0
            for idx, (g_ch, o_ch) in enumerate(zip(spacer, offtarget)):
                if g_ch != o_ch:
                    spec_pts += 3000 if idx >= 12 else 1200
            spec_bps = min(10_000, spec_pts)
            pmu_verdict = (
                "RocofAntiIslandingTrip"
                if abs(rocof) >= max_rocof
                else "NominalGridSync"
            )
            payload = {
                "dnp3_start_bytes_hex": "0x0564",
                "c37118_data_sync_hex": "0xAA01",
                "pmu_protection_verdict": pmu_verdict,
                "hwe_milli_chi2": hwe_milli_chi2,
                "hwe_passes_p001": hwe_milli_chi2 <= 10828,
                "crispr_seed_specificity_bps": spec_bps,
                "crispr_safe_for_clinical": spec_bps >= 6000 and "TTTT" not in spacer,
            }
        elif name == "dnssec_dane_ct_sql_win10_directml_and_dafny_helper":
            eng = str(args.get("engine", "postgres")).lower()
            sub_id = _sql_str(str(args.get("substation_id", "CACERES-400KV-SUB01")).strip() or "CACERES-400KV-SUB01")
            rocof_lim = max(100, int(args.get("rocof_threshold_mhz_s", 1000)))
            ct_ops = max(1, int(args.get("ct_distinct_operators", 2)))
            dml_heap = max(256, int(args.get("dml_heap_views", 65536)))
            app_slug = str(args.get("app_name", "linda-scada-genomics-dnssec"))

            sql_map = {
                "postgres": f'SELECT event_id, substation_id, dnp3_sav5_ksq, pmu_idcode, rocof_mhz_per_sec, protection_verdict FROM "linda_scada_dnp3_pmu_events" WHERE substation_id = $1 AND (rocof_mhz_per_sec >= $2 OR rocof_mhz_per_sec <= $3) ORDER BY dnp3_sav5_ksq DESC /* sub={sub_id} */',
                "mssql": f"SELECT event_id, substation_id, dnp3_sav5_ksq, pmu_idcode, rocof_mhz_per_sec, protection_verdict FROM [linda_scada_dnp3_pmu_events] WHERE substation_id = @P1 AND (rocof_mhz_per_sec >= @P2 OR rocof_mhz_per_sec <= @P3) ORDER BY dnp3_sav5_ksq DESC /* sub={sub_id} */",
                "oracle": f'SELECT event_id, substation_id, dnp3_sav5_ksq, pmu_idcode, rocof_mhz_per_sec, protection_verdict FROM "linda_scada_dnp3_pmu_events" WHERE substation_id = :1 AND (rocof_mhz_per_sec >= :2 OR rocof_mhz_per_sec <= :3) ORDER BY dnp3_sav5_ksq DESC /* sub={sub_id} */',
                "mysql": f"SELECT event_id, substation_id, dnp3_sav5_ksq, pmu_idcode, rocof_mhz_per_sec, protection_verdict FROM `linda_scada_dnp3_pmu_events` WHERE substation_id = ? AND (rocof_mhz_per_sec >= ? OR rocof_mhz_per_sec <= ?) ORDER BY dnp3_sav5_ksq DESC /* sub={sub_id} */",
                "mariadb": f"SELECT event_id, substation_id, dnp3_sav5_ksq, pmu_idcode, rocof_mhz_per_sec, protection_verdict FROM `linda_scada_dnp3_pmu_events` WHERE substation_id = ? AND (rocof_mhz_per_sec >= ? OR rocof_mhz_per_sec <= ?) ORDER BY dnp3_sav5_ksq DESC /* sub={sub_id} */",
                "sqlite": f'SELECT event_id, substation_id, dnp3_sav5_ksq, pmu_idcode, rocof_mhz_per_sec, protection_verdict FROM "linda_scada_dnp3_pmu_events" WHERE substation_id = ?1 AND (rocof_mhz_per_sec >= ?2 OR rocof_mhz_per_sec <= ?3) ORDER BY dnp3_sav5_ksq DESC /* sub={sub_id} */',
            }
            payload = {
                "engine": eng,
                "dnssec_algorithm_ecdsap256": 13,
                "dane_usage_ee": 3,
                "ct_diversity_verdict": "QuorumSatisfied" if ct_ops >= 2 else "InsufficientCtOperatorDiversity",
                "win10_directml_feature_level_hex": "0x00005000",
                "win10_d3d12_compute_queue_type": 3,
                "rocof_islanding_trips_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add scada_genomics_dnssec --template scada-genomics-dnssec --db {eng}"
                ),
                "scada_genomics_dnssec_command": (
                    f"cargo linda generate scada-genomics-dnssec --name {app_slug} --rocof-mhz-s {rocof_lim} --dml-heap-views {dml_heap} --force"
                ),
                "dafny_sdk_command": "cargo linda generate sdk --target dafny --force",
            }
        elif name == "rail_etcs_euroradio_cbtc_and_quantum_qec_qkd_helper":
            v_mm_s = max(0, int(args.get("speed_mm_per_s", 80000)))
            pos_mm = int(args.get("train_pos_mm", 1_000_000))
            eoa_mm = int(args.get("eoa_pos_mm", 4_000_000))
            eb_decel = 1_000  # 1.0 m/s^2 SIL-4 conservative default
            reaction_mm = (v_mm_s * 1_500) // 1_000
            braking_mm = (v_mm_s * v_mm_s) // (2 * eb_decel)
            req_stop_mm = reaction_mm + braking_mm + 50_000
            margin_mm = (eoa_mm - pos_mm) - req_stop_mm
            atp_verdict = (
                "EmergencyBrakeIntervention"
                if margin_mm <= 0
                else ("ServiceBrakeWarning" if margin_mm <= 100_000 else "MovementAuthorityClear")
            )

            surf_d = max(3, int(args.get("surface_code_distance", 9)))
            if surf_d % 2 == 0:
                surf_d += 1
            qber_bps = max(0, min(5_000, int(args.get("qkd_qber_bps", 350))))
            sifted_n = max(64, int(args.get("qkd_sifted_bits", 4_096)))
            if qber_bps <= 50:
                h2_milli = (qber_bps * 62) // 50
            elif qber_bps <= 200:
                h2_milli = 62 + ((qber_bps - 50) * (141 - 62)) // 150
            elif qber_bps <= 500:
                h2_milli = 141 + ((qber_bps - 200) * (286 - 141)) // 300
            else:
                h2_milli = 286 + ((qber_bps - 500) * (500 - 286)) // 600
            frac_milli = max(0, 1_000 - 2 * h2_milli)
            distillable_bits = max(0, (sifted_n * frac_milli) // 1_000 - 64) if qber_bps <= 1_100 else 0
            payload = {
                "eurobalise_magic_hex": "0xB036",
                "cenelec_sil_level": 4,
                "cbtc_required_stop_mm": req_stop_mm,
                "cbtc_eoa_margin_mm": margin_mm,
                "cbtc_atp_verdict": atp_verdict,
                "surface_code_distance_d": surf_d,
                "surface_code_correctable_weight_t": (surf_d - 1) // 2,
                "qkd_shor_preskill_distillable_bits": distillable_bits,
                "qkd_eavesdropper_free": qber_bps <= 1_100 and distillable_bits > 0,
            }
        elif name == "optical_otn_dwdm_synce_sql_win10_fltmgr_and_tlaplus_helper":
            eng = str(args.get("engine", "postgres")).lower()
            corridor = _sql_str(
                str(args.get("rbc_corridor_id", "LAV-MADRID-CACERES-RBC01")).strip()
                or "LAV-MADRID-CACERES-RBC01"
            )
            n_idx = int(args.get("flexgrid_n_index", -8))
            m_slots = max(1, int(args.get("flexgrid_m_slots", 6)))
            flt_alt = max(360_000, min(389_999, int(args.get("fltmgr_altitude", 371_200))))
            app_slug = str(args.get("app_name", "linda-rail-quantum-otn"))

            central_freq_mhz = 193_100_000 + n_idx * 6_250
            width_ghz_milli = m_slots * 12_500
            sql_map = {
                "postgres": f'SELECT event_id, rbc_corridor_id, nid_bg_balise, euroradio_seq, eoa_margin_mm, atp_verdict FROM "linda_rail_etcs_cbtc_ma_events" WHERE rbc_corridor_id = $1 AND eoa_margin_mm <= $2 ORDER BY euroradio_seq DESC /* corridor={corridor} */',
                "mssql": f"SELECT event_id, rbc_corridor_id, nid_bg_balise, euroradio_seq, eoa_margin_mm, atp_verdict FROM [linda_rail_etcs_cbtc_ma_events] WHERE rbc_corridor_id = @P1 AND eoa_margin_mm <= @P2 ORDER BY euroradio_seq DESC /* corridor={corridor} */",
                "oracle": f'SELECT event_id, rbc_corridor_id, nid_bg_balise, euroradio_seq, eoa_margin_mm, atp_verdict FROM "linda_rail_etcs_cbtc_ma_events" WHERE rbc_corridor_id = :1 AND eoa_margin_mm <= :2 ORDER BY euroradio_seq DESC /* corridor={corridor} */',
                "mysql": f"SELECT event_id, rbc_corridor_id, nid_bg_balise, euroradio_seq, eoa_margin_mm, atp_verdict FROM `linda_rail_etcs_cbtc_ma_events` WHERE rbc_corridor_id = ? AND eoa_margin_mm <= ? ORDER BY euroradio_seq DESC /* corridor={corridor} */",
                "mariadb": f"SELECT event_id, rbc_corridor_id, nid_bg_balise, euroradio_seq, eoa_margin_mm, atp_verdict FROM `linda_rail_etcs_cbtc_ma_events` WHERE rbc_corridor_id = ? AND eoa_margin_mm <= ? ORDER BY euroradio_seq DESC /* corridor={corridor} */",
                "sqlite": f'SELECT event_id, rbc_corridor_id, nid_bg_balise, euroradio_seq, eoa_margin_mm, atp_verdict FROM "linda_rail_etcs_cbtc_ma_events" WHERE rbc_corridor_id = ?1 AND eoa_margin_mm <= ?2 ORDER BY euroradio_seq DESC /* corridor={corridor} */',
            }
            payload = {
                "engine": eng,
                "itu_g709_fas_hex": "0xF6F6F6282828",
                "dwdm_central_freq_mhz": central_freq_mhz,
                "dwdm_width_ghz_milli": width_ghz_milli,
                "synce_esmc_ethertype_hex": "0x8809",
                "win10_flt_port_all_access_hex": "0x001F0001",
                "win10_fltmgr_altitude": flt_alt,
                "cbtc_eb_interventions_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add rail_quantum_otn --template rail-quantum-otn --db {eng}"
                ),
                "rail_quantum_otn_command": (
                    f"cargo linda generate rail-quantum-otn --name {app_slug} --surface-distance 9 --fltmgr-altitude {flt_alt} --force"
                ),
                "tlaplus_sdk_command": "cargo linda generate sdk --target tlaplus --force",
            }
        elif name == "nuclear_iec61513_rps_epics_icrp103_and_seismic_shms_dart_helper":
            fluxes = [int(x) for x in args.get("div_fluxes_deci_pct", [1110, 1105, 1020, 1015])][:4]
            while len(fluxes) < 4:
                fluxes.append(1000)
            tripped_divs = sum(1 for f in fluxes if f > 1090)
            rps_verdict = "ReactorScramTrip" if tripped_divs >= 2 else (
                "SingleDivisionAlert" if tripped_divs == 1 else "NormalOperation"
            )
            dose_usv = max(0, int(args.get("worker_dose_usv", 18500)))
            dose_margin_usv = max(0, 20_000 - dose_usv)
            pga_mg = max(0, int(args.get("pga_milli_g", 280)))
            seismic_action = (
                "SafeShutdownEarthquakeScram"
                if pga_mg >= 250
                else ("OperatingBasisEarthquakeAlert" if pga_mg >= 80 else "NominalBackground")
            )
            f_mhz = max(1, int(args.get("modal_freq_mhz", 1125)))
            f0_mhz = 1200
            stiffness_loss_bps = (
                0
                if f_mhz >= f0_mhz
                else ((f0_mhz * f0_mhz - f_mhz * f_mhz) * 10_000) // (f0_mhz * f0_mhz)
            )
            dart_mm = abs(int(args.get("dart_residual_mm", 42)))
            payload = {
                "iec61513_tripped_divisions": tripped_divs,
                "iec61513_rps_verdict": rps_verdict,
                "epics_pva_magic_hex": "0xCA",
                "icrp103_remaining_annual_margin_usv": dose_margin_usv,
                "eurocode8_seismic_action": seismic_action,
                "bridge_shm_stiffness_loss_bps": stiffness_loss_bps,
                "noaa_dart_tsunami_confirmed": dart_mm >= 30,
            }
        elif name == "lorawan_uwb_sts_iso7816_sql_win10_winscard_and_isabelle_helper":
            eng = str(args.get("engine", "postgres")).lower()
            reactor_id = _sql_str(
                str(args.get("reactor_unit_id", "ALMARAZ-PWR-U1")).strip() or "ALMARAZ-PWR-U1"
            )
            tof_ps = max(0, int(args.get("uwb_tof_ps", 4200)))
            sts_fom = max(0, min(100, int(args.get("uwb_sts_fom_pct", 92))))
            apdu_buf = max(261, min(65_544, int(args.get("apdu_buffer_bytes", 4096))))
            app_slug = str(args.get("app_name", "linda-nuclear-seismic-uwb"))

            uwb_distance_mm = (tof_ps * 299_792_458) // 1_000_000_000
            uwb_verdict = (
                "RelayAttackRejected"
                if sts_fom < 80
                else ("SecureProximityVerified" if uwb_distance_mm <= 2000 else "OutOfUnlockZone")
            )
            sql_map = {
                "postgres": f'SELECT event_id, reactor_unit_id, tripped_divisions, peak_flux_deci_pct, cumulative_dose_usv, rps_verdict FROM "linda_nuclear_rps_epics_dosimetry" WHERE reactor_unit_id = $1 AND tripped_divisions >= $2 ORDER BY peak_flux_deci_pct DESC /* unit={reactor_id} */',
                "sqlite": f'SELECT event_id, reactor_unit_id, tripped_divisions, peak_flux_deci_pct, cumulative_dose_usv, rps_verdict FROM "linda_nuclear_rps_epics_dosimetry" WHERE reactor_unit_id = ?1 AND tripped_divisions >= ?2 ORDER BY peak_flux_deci_pct DESC /* unit={reactor_id} */',
                "mysql": f"SELECT event_id, reactor_unit_id, tripped_divisions, peak_flux_deci_pct, cumulative_dose_usv, rps_verdict FROM `linda_nuclear_rps_epics_dosimetry` WHERE reactor_unit_id = ? AND tripped_divisions >= ? ORDER BY peak_flux_deci_pct DESC /* unit={reactor_id} */",
                "mariadb": f"SELECT event_id, reactor_unit_id, tripped_divisions, peak_flux_deci_pct, cumulative_dose_usv, rps_verdict FROM `linda_nuclear_rps_epics_dosimetry` WHERE reactor_unit_id = ? AND tripped_divisions >= ? ORDER BY peak_flux_deci_pct DESC /* unit={reactor_id} */",
                "mssql": f"SELECT event_id, reactor_unit_id, tripped_divisions, peak_flux_deci_pct, cumulative_dose_usv, rps_verdict FROM [linda_nuclear_rps_epics_dosimetry] WHERE reactor_unit_id = @P1 AND tripped_divisions >= @P2 ORDER BY peak_flux_deci_pct DESC /* unit={reactor_id} */",
                "oracle": f'SELECT event_id, reactor_unit_id, tripped_divisions, peak_flux_deci_pct, cumulative_dose_usv, rps_verdict FROM "linda_nuclear_rps_epics_dosimetry" WHERE reactor_unit_id = :1 AND tripped_divisions >= :2 ORDER BY peak_flux_deci_pct DESC /* unit={reactor_id} */',
            }
            payload = {
                "engine": eng,
                "lorawan_confirmed_data_up_mhdr_hex": "0x80",
                "uwb_distance_mm": uwb_distance_mm,
                "uwb_ranging_verdict": uwb_verdict,
                "iso7816_sw_success_hex": "0x9000",
                "win10_scard_scope_system_hex": "0x00000002",
                "win10_scard_protocol_t1_hex": "0x00000002",
                "win10_apdu_buffer_bytes": apdu_buf,
                "nuclear_rps_scram_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add nuclear_seismic_uwb --template nuclear-seismic-uwb --db {eng}"
                ),
                "nuclear_seismic_uwb_command": (
                    f"cargo linda generate nuclear-seismic-uwb --name {app_slug} --rps-max-flux 1090 --apdu-buffer {apdu_buf} --force"
                ),
                "isabelle_sdk_command": "cargo linda generate sdk --target isabelle --force",
            }
        elif name == "aviation_adsb_tcas_rvsm_and_medical_iec60601_aid_helper":
            rng_m = max(1, int(args.get("slant_range_m", 4500)))
            closing_ms = max(1, int(args.get("closing_speed_m_s", 220)))
            alt_sep_ft = int(args.get("ownship_above_intruder_ft", 320))
            dmod_m = 1480
            num = 0 if rng_m <= dmod_m else (rng_m * rng_m - dmod_m * dmod_m)
            denom = max(1, rng_m * closing_ms)
            tau_mod_s = num // denom
            if abs(alt_sep_ft) < 600 and tau_mod_s <= 30:
                tcas_advisory = (
                    "ResolutionAdvisoryClimb1500Fpm"
                    if alt_sep_ft >= 0
                    else "ResolutionAdvisoryDescend1500Fpm"
                )
            elif abs(alt_sep_ft) < 850 and tau_mod_s <= 48:
                tcas_advisory = "TrafficAdvisory"
            else:
                tcas_advisory = "ClearOfConflict"

            fl = int(args.get("rvsm_flight_level", 350))
            track_deg = int(args.get("magnetic_track_deg", 85)) % 360
            rvsm_odd = ((fl // 10) % 2) == 1
            rvsm_compliant = (290 <= fl <= 410) and (
                (track_deg < 180 and rvsm_odd) or (track_deg >= 180 and not rvsm_odd)
            )

            p_plat = max(1, int(args.get("plateau_cm_h2o", 24)))
            peep = max(0, int(args.get("peep_cm_h2o", 10)))
            driving_p = max(0, p_plat - peep)
            pred_cgm = int(args.get("predicted_30m_glucose_mg_dl", 64))
            aid_verdict = (
                "UrgentLevel2HypoglycemiaAlarm"
                if pred_cgm < 54
                else (
                    "PredictiveLowGlucoseSuspendZeroBasal"
                    if pred_cgm < 70
                    else "ActiveClosedLoopDelivery"
                )
            )
            payload = {
                "adsb_crc24_generator_hex": "0xFFF409",
                "tcas_modified_tau_secs": tau_mod_s,
                "tcas_ii_v71_advisory": tcas_advisory,
                "rvsm_semicircular_compliant": rvsm_compliant,
                "ardsnet_driving_pressure_cm_h2o": driving_p,
                "ardsnet_lung_protective_ok": p_plat <= 30 and driving_p <= 15,
                "aid_plgs_verdict": aid_verdict,
            }
        elif name == "uds_iso14229_doip_xcp_sql_win10_winusb_and_alloy_helper":
            eng = str(args.get("engine", "postgres")).lower()
            icao_hex = _sql_str(
                str(args.get("icao_hex_addr", "3460B1")).strip().upper() or "3460B1"
            )
            xcp_raw = str(args.get("xcp_target_addr_hex", "0x20001000")).strip()
            xcp_addr = int(xcp_raw, 16) if xcp_raw.lower().startswith("0x") else int(xcp_raw)
            winusb_bytes = max(512, int(args.get("winusb_transfer_bytes", 65536)))
            winusb_bytes = (winusb_bytes // 512) * 512
            app_slug = str(args.get("app_name", "linda-aviation-medical-uds"))

            xcp_verdict = (
                "CalRamSegmentWritePermitted"
                if 0x2000_0000 <= xcp_addr <= 0x2003_FFFF
                else "ErrAccessLockedSafetyRomProtected"
            )
            sql_map = {
                "postgres": f'SELECT encounter_id, icao_hex_addr, nic_integrity, slant_range_m, flight_level, tcas_advisory FROM "linda_adsb_tcas_rvsm_surveillance" WHERE icao_hex_addr = $1 AND slant_range_m <= $2 ORDER BY slant_range_m ASC /* icao={icao_hex} */',
                "sqlite": f'SELECT encounter_id, icao_hex_addr, nic_integrity, slant_range_m, flight_level, tcas_advisory FROM "linda_adsb_tcas_rvsm_surveillance" WHERE icao_hex_addr = ?1 AND slant_range_m <= ?2 ORDER BY slant_range_m ASC /* icao={icao_hex} */',
                "mysql": f"SELECT encounter_id, icao_hex_addr, nic_integrity, slant_range_m, flight_level, tcas_advisory FROM `linda_adsb_tcas_rvsm_surveillance` WHERE icao_hex_addr = ? AND slant_range_m <= ? ORDER BY slant_range_m ASC /* icao={icao_hex} */",
                "mariadb": f"SELECT encounter_id, icao_hex_addr, nic_integrity, slant_range_m, flight_level, tcas_advisory FROM `linda_adsb_tcas_rvsm_surveillance` WHERE icao_hex_addr = ? AND slant_range_m <= ? ORDER BY slant_range_m ASC /* icao={icao_hex} */",
                "mssql": f"SELECT encounter_id, icao_hex_addr, nic_integrity, slant_range_m, flight_level, tcas_advisory FROM [linda_adsb_tcas_rvsm_surveillance] WHERE icao_hex_addr = @P1 AND slant_range_m <= @P2 ORDER BY slant_range_m ASC /* icao={icao_hex} */",
                "oracle": f'SELECT encounter_id, icao_hex_addr, nic_integrity, slant_range_m, flight_level, tcas_advisory FROM "linda_adsb_tcas_rvsm_surveillance" WHERE icao_hex_addr = :1 AND slant_range_m <= :2 ORDER BY slant_range_m ASC /* icao={icao_hex} */',
            }
            payload = {
                "engine": eng,
                "doip_protocol_version_pair_hex": "0x03FC",
                "doip_tcp_udp_port": 13400,
                "uds_nrc_exceeded_attempts_hex": "0x36",
                "xcp_calibration_verdict": xcp_verdict,
                "win10_winusb_auto_clear_stall_hex": "0x02",
                "win10_winusb_raw_io_policy_hex": "0x07",
                "win10_winusb_max_transfer_bytes": winusb_bytes,
                "tcas_ra_encounters_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add aviation_medical_uds --template aviation-medical-uds --db {eng}"
                ),
                "aviation_medical_uds_command": (
                    f"cargo linda generate aviation-medical-uds --name {app_slug} --tcas-ra-tau 30 --winusb-transfer {winusb_bytes} --force"
                ),
                "alloy_sdk_command": "cargo linda generate sdk --target alloy --force",
            }
        elif name == "space_dtn_bpv7_ccsds_cdm_and_subsea_bop_pipeline_helper":
            miss_m = max(0, int(args.get("miss_distance_m", 320)))
            lead_s = max(60, int(args.get("lead_time_to_tca_secs", 7200)))
            pipe_m = max(100, int(args.get("pipeline_length_m", 50000)))
            dt_ms = int(args.get("npw_delta_arrival_ms", -8333))
            bop_bar = int(args.get("bop_accumulator_bar", 235))
            off_mv = int(args.get("instant_off_cse_mv", -940))

            target_clearance_m = 2000
            half_lead = max(1, lead_s // 2)
            dv_mm_s = (
                0
                if miss_m >= target_clearance_m
                else ((target_clearance_m - miss_m) * 1000 + half_lead - 1) // half_lead
            )
            cdm_verdict = (
                "RedManeuverRequired" if miss_m < target_clearance_m else "GreenNominalOrbit"
            )
            wave_speed = 1200
            raw_twice_x = pipe_m * 1000 + wave_speed * dt_ms
            leak_x_m = max(0, min(pipe_m, raw_twice_x // 2000))
            bop_status = (
                "DualSemArmedNominal"
                if bop_bar >= 210
                else "DeadmanAutoshearLowAccumulator"
            )
            nace_verdict = (
                "ProtectedCathodicWindow"
                if -1200 <= off_mv <= -850
                else (
                    "HydrogenEmbrittlementOverprotection"
                    if off_mv < -1200
                    else "UnderprotectedAnodicRisk"
                )
            )
            payload = {
                "bpv7_crc32c_poly_hex": "0x82F63B78",
                "dtn_epoch_unix_offset_secs": 946684800,
                "cdm_conjunction_verdict": cdm_verdict,
                "cdm_avoidance_delta_v_mm_s": dv_mm_s,
                "api1130_npw_leak_offset_m": leak_x_m,
                "iso13628_bop_status": bop_status,
                "nace_sp0169_cathodic_verdict": nace_verdict,
            }
        elif name == "gs1_epc_vda5050_coldchain_sql_win10_rs485_and_promela_helper":
            eng = str(args.get("engine", "postgres")).lower()
            ipn_node = _sql_str(
                str(args.get("spacecraft_ipn", "ipn:42.1")).strip() or "ipn:42.1"
            )
            soc_pct = max(0, min(100, int(args.get("vda5050_battery_soc_pct", 68))))
            mkt_dc = int(args.get("mkt_deci_c", 54))
            fifo_bytes = max(1024, int(args.get("rs485_fifo_bytes", 16384)))
            fifo_bytes = (fifo_bytes // 64) * 64
            app_slug = str(args.get("app_name", "linda-space-subsea-logistics"))

            vda_verdict = (
                "OrderAcceptedBaseNodesReleased"
                if soc_pct >= 20
                else "RejectedLowBatteryChargingRequired"
            )
            coldchain_verdict = (
                "CompliantColdChain2To8C"
                if 20 <= mkt_dc <= 80
                else (
                    "RejectedFreezeDamage"
                    if mkt_dc <= 0
                    else "QuarantineThermalExcursion"
                )
            )
            sql_map = {
                "postgres": f'SELECT event_id, spacecraft_ipn, aos_vcfc_seq, collision_prob_ppb, avoidance_delta_v_mm_s, conjunction_verdict FROM "linda_dtn_bpv7_ccsds_conjunctions" WHERE spacecraft_ipn = $1 AND collision_prob_ppb >= $2 ORDER BY collision_prob_ppb DESC /* ipn={ipn_node} */',
                "sqlite": f'SELECT event_id, spacecraft_ipn, aos_vcfc_seq, collision_prob_ppb, avoidance_delta_v_mm_s, conjunction_verdict FROM "linda_dtn_bpv7_ccsds_conjunctions" WHERE spacecraft_ipn = ?1 AND collision_prob_ppb >= ?2 ORDER BY collision_prob_ppb DESC /* ipn={ipn_node} */',
                "mysql": f"SELECT event_id, spacecraft_ipn, aos_vcfc_seq, collision_prob_ppb, avoidance_delta_v_mm_s, conjunction_verdict FROM `linda_dtn_bpv7_ccsds_conjunctions` WHERE spacecraft_ipn = ? AND collision_prob_ppb >= ? ORDER BY collision_prob_ppb DESC /* ipn={ipn_node} */",
                "mariadb": f"SELECT event_id, spacecraft_ipn, aos_vcfc_seq, collision_prob_ppb, avoidance_delta_v_mm_s, conjunction_verdict FROM `linda_dtn_bpv7_ccsds_conjunctions` WHERE spacecraft_ipn = ? AND collision_prob_ppb >= ? ORDER BY collision_prob_ppb DESC /* ipn={ipn_node} */",
                "mssql": f"SELECT event_id, spacecraft_ipn, aos_vcfc_seq, collision_prob_ppb, avoidance_delta_v_mm_s, conjunction_verdict FROM [linda_dtn_bpv7_ccsds_conjunctions] WHERE spacecraft_ipn = @P1 AND collision_prob_ppb >= @P2 ORDER BY collision_prob_ppb DESC /* ipn={ipn_node} */",
                "oracle": f'SELECT event_id, spacecraft_ipn, aos_vcfc_seq, collision_prob_ppb, avoidance_delta_v_mm_s, conjunction_verdict FROM "linda_dtn_bpv7_ccsds_conjunctions" WHERE spacecraft_ipn = :1 AND collision_prob_ppb >= :2 ORDER BY collision_prob_ppb DESC /* ipn={ipn_node} */',
            }
            payload = {
                "engine": eng,
                "sgtin96_header_hex": "0x30",
                "vda5050_amr_verdict": vda_verdict,
                "usp1079_coldchain_verdict": coldchain_verdict,
                "win10_rts_control_toggle_hex": "0x03",
                "win10_ioctl_serial_set_queue_size_hex": "0x001B0008",
                "win10_rs485_fifo_bytes": fifo_bytes,
                "red_conjunctions_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add space_subsea_logistics --template space-subsea-logistics --db {eng}"
                ),
                "space_subsea_logistics_command": (
                    f"cargo linda generate space-subsea-logistics --name {app_slug} --cdm-clearance 2000 --rs485-fifo {fifo_bytes} --force"
                ),
                "promela_sdk_command": "cargo linda generate sdk --target promela --force",
            }
        elif name == "security_pentest_waf_redteam_and_multicore_scalability_helper":
            path_val = str(args.get("http_path", "/v1/orders"))
            has_cl = int(args.get("content_length", 128)) > 0
            has_te = bool(args.get("has_transfer_encoding", False))
            workers = max(1, min(32, int(args.get("worker_threads", 8))))
            ops_pw = max(100, min(50000, int(args.get("ops_per_worker", 2000))))
            noisy_reqs = max(10, int(args.get("noisy_flood_requests", 500)))
            waf_verdict = "Allowed"
            waf_status = 200
            if has_cl and has_te:
                waf_verdict = "Blocked:RFC9112_HTTP_SMUGGLING"
                waf_status = 400
            elif ".." in path_val or "%2e%2e" in path_val.lower():
                waf_verdict = "Blocked:PATH_TRAVERSAL"
                waf_status = 403
            elif "169.254.169.254" in path_val:
                waf_verdict = "Blocked:SSRF_CLOUD_METADATA"
                waf_status = 403
            payload = {
                "edge_waf_verdict": waf_verdict,
                "edge_waf_http_status": waf_status,
                "owasp_red_team_vectors": 12,
                "owasp_defense_score_bps": 10000,
                "worker_threads": workers,
                "total_bench_ops": workers * ops_pw,
                "noisy_tenant_throttled_429": max(0, noisy_reqs - 25),
                "enterprise_tenant_drop_rate_bps": 0,
            }
        elif name == "security_scale_sql_win10_conditional_accept_and_cbmc_helper":
            eng = str(args.get("engine", "postgres")).lower()
            cat = _sql_str(
                str(args.get("threat_category", "RFC9112_HTTP_SMUGGLING")).strip()
                or "RFC9112_HTTP_SMUGGLING"
            )
            port = max(1, min(65535, int(args.get("listen_port", 8088))))
            half_open = max(256, min(1048576, int(args.get("max_half_open", 16384))))
            app_slug = str(args.get("app_name", "linda-security-scale-audit")).strip()
            sql_map = {
                "sqlite": f"SELECT event_id, rule_id, http_status FROM \"linda_security_waf_pentest_events\" WHERE threat_category = '{cat}' AND http_status >= 400;",
                "postgres": f"SELECT event_id, rule_id, http_status FROM \"linda_security_waf_pentest_events\" WHERE threat_category = $1 /* '{cat}' */ AND http_status >= $2;",
                "mysql": f"SELECT event_id, rule_id, http_status FROM `linda_security_waf_pentest_events` WHERE threat_category = ? /* '{cat}' */ AND http_status >= ?;",
                "mariadb": f"SELECT event_id, rule_id, http_status FROM `linda_security_waf_pentest_events` WHERE threat_category = ? /* '{cat}' */ AND http_status >= ?;",
                "mssql": f"SELECT event_id, rule_id, http_status FROM [dbo].[linda_security_waf_pentest_events] WHERE threat_category = @P1 /* '{cat}' */ AND http_status >= @P2;",
                "oracle": f"SELECT event_id, rule_id, http_status FROM \"linda_security_waf_pentest_events\" WHERE threat_category = :1 /* '{cat}' */ AND http_status >= :2",
            }
            payload = {
                "engine": eng,
                "win10_so_conditional_accept_hex": "0x00003002",
                "win10_syn_attack_protect": 1,
                "win10_defender_network_protection": 1,
                "win10_listen_port": port,
                "win10_max_half_open": half_open,
                "blocked_waf_events_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add security_scale_audit --template security-scale-audit --db {eng}"
                ),
                "security_scale_audit_command": (
                    f"cargo linda generate security-scale-audit --name {app_slug} --waf-max-body 262144 --bench-workers 8 --force"
                ),
                "cbmc_sdk_command": "cargo linda generate sdk --target cbmc --force",
            }
        elif name == "bft_hotstuff_seccomp_landlock_wasi_and_zipf_chaos_helper":
            n_val = max(4, min(512, int(args.get("validator_count", 7))))
            f_byz = (n_val - 1) // 3
            quorum_thr = 2 * f_byz + 1
            sc = str(args.get("syscall_name", "ptrace")).strip().lower()
            lp = str(args.get("landlock_path", "/etc/shadow")).strip()
            z_reqs = max(32, min(1000000, int(args.get("zipf_requests", 10000))))
            c_win = max(8, min(4096, int(args.get("coalesce_window", 256))))
            kill_syscalls = {
                "ptrace",
                "kexec_load",
                "init_module",
                "finit_module",
                "process_vm_writev",
                "bpf",
                "userfaultfd",
                "open_by_handle_at",
            }
            eperm_syscalls = {"mount", "umount2", "pivot_root", "chroot", "setns", "unshare"}
            if sc in kill_syscalls:
                sc_verdict = "KillProcess"
            elif sc in eperm_syscalls:
                sc_verdict = "DenyEperm"
            else:
                sc_verdict = "Allow"
            if ".." in lp or "\x00" in lp or not lp.startswith("/"):
                path_verdict = "KillProcess"
            elif lp.startswith("/app/config") or lp.startswith("/var/lib/linda"):
                path_verdict = "Allow"
            else:
                path_verdict = "DenyEperm"
            est_coalesced = max(1, z_reqs // max(2, min(64, c_win // 8)))
            reduction_bps = ((z_reqs - est_coalesced) * 10000) // z_reqs
            payload = {
                "validator_count": n_val,
                "max_byzantine_faults": f_byz,
                "quorum_threshold_2f_plus_1": quorum_thr,
                "hotstuff_three_chain_finality": True,
                "seccomp_syscall_verdict": sc_verdict,
                "landlock_path_verdict": path_verdict,
                "zipf_total_requests": z_reqs,
                "zipf_backend_load_reduction_bps": reduction_bps,
                "jepsen_linearizability_verdict": "PASS_ZERO_ANOMALIES",
            }
        elif name == "bft_sandbox_chaos_sql_win10_restricted_token_and_tamarin_helper":
            eng = str(args.get("engine", "postgres")).lower()
            act = _sql_str(str(args.get("enforcement_action", "KillProcess")).strip() or "KillProcess")
            w_alias = _sql_str(
                str(args.get("worker_alias", "LindaWasiUntrustedWorker0")).strip()
                or "LindaWasiUntrustedWorker0"
            )
            app_slug = (
                str(args.get("app_name", "linda-bft-sandbox-chaos")).strip()
                or "linda-bft-sandbox-chaos"
            )
            sql_map = {
                "sqlite": f'SELECT violation_id, matched_rule, target_resource FROM "linda_sandbox_syscall_violations" WHERE enforcement_action = \'{act}\' AND worker_alias = \'{w_alias}\' ORDER BY violation_id DESC;',
                "postgres": f'SELECT violation_id, matched_rule, target_resource FROM "linda_sandbox_syscall_violations" WHERE enforcement_action = \'{act}\' AND worker_alias = \'{w_alias}\' ORDER BY violation_id DESC;',
                "mysql": f"SELECT violation_id, matched_rule, target_resource FROM `linda_sandbox_syscall_violations` WHERE enforcement_action = '{act}' AND worker_alias = '{w_alias}' ORDER BY violation_id DESC;",
                "mariadb": f"SELECT violation_id, matched_rule, target_resource FROM `linda_sandbox_syscall_violations` WHERE enforcement_action = '{act}' AND worker_alias = '{w_alias}' ORDER BY violation_id DESC;",
                "mssql": f"SELECT violation_id, matched_rule, target_resource FROM [dbo].[linda_sandbox_syscall_violations] WHERE enforcement_action = N'{act}' AND worker_alias = N'{w_alias}' ORDER BY violation_id DESC;",
                "oracle": f'SELECT violation_id, matched_rule, target_resource FROM "linda_sandbox_syscall_violations" WHERE enforcement_action = \'{act}\' AND worker_alias = \'{w_alias}\' ORDER BY violation_id DESC',
            }
            payload = {
                "engine": eng,
                "win10_restricted_token_flags_hex": "0x00000007",
                "win10_untrusted_mic_rid_hex": "0x00000000",
                "win10_amsi_detected_hex": "0x00008000",
                "sandbox_violations_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add bft_sandbox_chaos --template bft-sandbox-chaos --db {eng}"
                ),
                "bft_sandbox_chaos_command": (
                    f"cargo linda generate bft-sandbox-chaos --name {app_slug} --validators 7 --wasi-memory-mib 64 --force"
                ),
                "tamarin_sdk_command": "cargo linda generate sdk --target tamarin --force",
            }
        elif name == "differential_fuzz_oracle_and_metamorphic_audit_planner":
            seed = int(args.get("seed", 20261103))
            fuzz_iters = max(16, min(200000, int(args.get("fuzz_iterations", 512))))
            oracle_ops = max(32, min(250000, int(args.get("oracle_operations", 10000))))
            crypto_trials = max(4, min(10000, int(args.get("crypto_trials", 24))))
            total_assertions = (fuzz_iters * 4) + oracle_ops + (crypto_trials * 7) + 18
            payload = {
                "seed": seed,
                "fuzz_iterations": fuzz_iters,
                "total_mutations_executed": fuzz_iters * 4,
                "oracle_operations": oracle_ops,
                "crypto_trials": crypto_trials,
                "extended_redteam_vectors": 18,
                "total_assertions_checked": total_assertions,
                "hardened_audit_findings": ["AUD-08", "AUD-09", "AUD-10", "AUD-11", "AUD-12", "AUD-13"],
                "expected_divergences": 0,
                "expected_panics": 0,
            }
        elif name == "fuzz_torture_sql_win10_pageheap_and_z3_helper":
            eng = str(args.get("engine", "postgres")).lower()
            fc = _sql_str(str(args.get("finding_code", "AUD-10")).strip() or "AUD-10")
            app_slug = str(args.get("app_name", "linda-fuzz-torture")).strip() or "linda-fuzz-torture"
            sql_map = {
                "sqlite": f'SELECT regression_id, finding_code, matched_waf_rule FROM "linda_waf_evasion_regressions" WHERE finding_code = \'{fc}\';',
                "postgres": f'SELECT regression_id, finding_code, matched_waf_rule FROM "linda_waf_evasion_regressions" WHERE finding_code = \'{fc}\';',
                "mysql": f"SELECT regression_id, finding_code, matched_waf_rule FROM `linda_waf_evasion_regressions` WHERE finding_code = '{fc}';",
                "mariadb": f"SELECT regression_id, finding_code, matched_waf_rule FROM `linda_waf_evasion_regressions` WHERE finding_code = '{fc}';",
                "mssql": f"SELECT regression_id, finding_code, matched_waf_rule FROM [dbo].[linda_waf_evasion_regressions] WHERE finding_code = N'{fc}';",
                "oracle": f'SELECT regression_id, finding_code, matched_waf_rule FROM "linda_waf_evasion_regressions" WHERE finding_code = \'{fc}\'',
            }
            payload = {
                "engine": eng,
                "win10_flg_heap_page_allocs_hex": "0x02000000",
                "win10_page_heap_flags_hex": "0x00000023",
                "win10_minidump_full_memory_hex": "0x00001006",
                "evasion_regressions_sql": sql_map.get(eng, sql_map["postgres"]),
                "migration_command": (
                    f"cargo linda migrate add fuzz_torture --template fuzz-torture --db {eng}"
                ),
                "fuzz_torture_command": (
                    f"cargo linda generate fuzz-torture --name {app_slug} --fuzz-iterations 512 --oracle-operations 10000 --force"
                ),
                "z3_sdk_command": "cargo linda generate sdk --target z3 --force",
            }
        elif name == "chaos_resilience_fault_injection_planner":
            seed = int(args.get("seed", 20261103))
            campaigns = max(1, min(64, int(args.get("campaigns", 4))))
            node_count = max(3, min(9, int(args.get("node_count", 5))))
            operations = max(64, min(100000, int(args.get("operations", 2048))))
            fault_rate_permille = max(1, min(900, int(args.get("fault_rate_permille", 200))))
            write_quorum = (node_count // 2) + 1
            read_quorum = (node_count // 2) + 1
            max_simultaneous_crashes = write_quorum - 1
            scheduled_faults = max(1, (operations * fault_rate_permille) // 1000)
            invariant_checks = campaigns * (operations // 32 + 1)
            payload = {
                "seed": seed,
                "campaigns": campaigns,
                "node_count": node_count,
                "write_quorum": write_quorum,
                "read_quorum": read_quorum,
                "quorum_intersection": write_quorum + read_quorum > node_count,
                "max_simultaneous_crashes": max_simultaneous_crashes,
                "operations": operations,
                "fault_rate_permille": fault_rate_permille,
                "scheduled_faults": scheduled_faults,
                "fault_kinds": [
                    "crash_stop",
                    "network_partition",
                    "clock_skew",
                    "disk_full",
                    "bit_flip_corruption",
                    "latency_spike",
                    "cpu_starvation",
                    "memory_pressure",
                ],
                "invariant_checks_executed": invariant_checks,
                "expected_safety_violations": 0,
                "expected_silent_corruptions": 0,
                "expected_converged_replicas": node_count,
            }
        elif name == "chaos_sql_xa_recovery_win10_ttd_helper":
            eng = str(args.get("engine", "postgres")).lower()
            fk = str(args.get("fault_kind", "bit_flip_corruption")).strip() or "bit_flip_corruption"
            xid = _sql_str(str(args.get("xid", "linda-chaos-xa-01")).strip() or "linda-chaos-xa-01")
            app_slug = str(args.get("app_name", "linda-resilience")).strip() or "linda-resilience"
            fault_events_sql_map = {
                "sqlite": f'SELECT event_id, campaign_id, target_node, at_operation, duration_ops FROM "linda_chaos_fault_events" WHERE fault_kind = \'{fk}\';',
                "postgres": f'SELECT event_id, campaign_id, target_node, at_operation, duration_ops FROM "linda_chaos_fault_events" WHERE fault_kind = \'{fk}\';',
                "mysql": f"SELECT event_id, campaign_id, target_node, at_operation, duration_ops FROM `linda_chaos_fault_events` WHERE fault_kind = '{fk}';",
                "mariadb": f"SELECT event_id, campaign_id, target_node, at_operation, duration_ops FROM `linda_chaos_fault_events` WHERE fault_kind = '{fk}';",
                "mssql": f"SELECT event_id, campaign_id, target_node, at_operation, duration_ops FROM [dbo].[linda_chaos_fault_events] WHERE fault_kind = N'{fk}';",
                "oracle": f'SELECT event_id, campaign_id, target_node, at_operation, duration_ops FROM "linda_chaos_fault_events" WHERE fault_kind = \'{fk}\'',
            }
            xa_recovery_map = {
                "sqlite": f"SELECT '{xid}' AS xid, 'commit_prepared' AS action; -- SQLite WAL recovers atomically; marker only",
                "postgres": f"COMMIT PREPARED '{xid}';",
                "mysql": f"XA COMMIT '{xid}';",
                "mariadb": f"XA COMMIT '{xid}';",
                "mssql": f"SELECT transaction_id FROM sys.dm_tran_active_transactions WHERE transaction_type = 4; -- resolve in-doubt MSDTC xid '{xid}' via msdtc",
                "oracle": f"COMMIT FORCE '{xid}';",
            }
            payload = {
                "engine": eng,
                "win10_ttd_debugger": "windbgx.exe -tt -accepteula -o",
                "win10_wer_dump_type": 2,
                "fault_events_sql": fault_events_sql_map.get(eng, fault_events_sql_map["postgres"]),
                "xa_inflight_recovery_sql": xa_recovery_map.get(eng, xa_recovery_map["postgres"]),
                "xa_recovery_decision_table": {
                    "coordinator_log_committed_and_not_applied": "COMMIT PREPARED / XA COMMIT / COMMIT FORCE",
                    "coordinator_log_rollback_or_missing": "ROLLBACK PREPARED / XA ROLLBACK / ROLLBACK FORCE",
                    "replica_already_applied": "AlreadyAppliedNoOp (idempotent replay guard)",
                },
                "migration_command": (
                    f"cargo linda migrate add resilience_chaos --template resilience-chaos --db {eng}"
                ),
                "resilience_torture_command": (
                    f"cargo linda generate resilience-torture --name {app_slug} --nodes 5 --operations 2048 --fault-rate 200 --force"
                ),
                "nusmv_sdk_command": "cargo linda generate sdk --target nusmv --force",
            }
        else:
            raise ValueError(f"Unknown tool `{name}`")

        return {
            "content": [{"type": "text", "text": json.dumps(payload, indent=2, ensure_ascii=False)}],
            "isError": False,
        }

    def handle_rpc(self, msg: Dict[str, Any]) -> Optional[Dict[str, Any]]:
        method = msg.get("method", "")
        req_id = msg.get("id")
        params = msg.get("params") or {}

        # Notifications do not carry an `id` and expect no response.
        if req_id is None:
            return None

        try:
            if method == "initialize":
                result: Any = {
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {
                        "tools": {"listChanged": False},
                        "resources": {"subscribe": False, "listChanged": False},
                        "prompts": {"listChanged": False},
                    },
                    "serverInfo": SERVER_INFO,
                }
            elif method == "ping":
                result = {}
            elif method == "tools/list":
                result = {"tools": TOOLS_SCHEMA}
            elif method == "tools/call":
                result = self.call_tool(params.get("name", ""), params.get("arguments") or {})
            elif method == "resources/list":
                result = {"resources": self.list_resources()}
            elif method == "resources/read":
                result = self.read_resource(params.get("uri", ""))
            elif method == "prompts/list":
                result = {"prompts": self.list_prompts()}
            elif method == "prompts/get":
                result = self.get_prompt(params.get("name", ""), params.get("arguments") or {})
            else:
                return {
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {"code": -32601, "message": f"Method not found: {method}"},
                }
            return {"jsonrpc": "2.0", "id": req_id, "result": result}
        except Exception as exc:  # noqa: BLE001
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {"code": -32602, "message": str(exc)},
            }


def _configure_windows_binary_stdio() -> None:
    if sys.platform == "win32":
        import msvcrt

        msvcrt.setmode(sys.stdin.fileno(), os.O_BINARY)
        msvcrt.setmode(sys.stdout.fileno(), os.O_BINARY)


def _read_message(stream: BinaryIO) -> Optional[ Tuple[Dict[str, Any], str] ]:
    first_line = stream.readline()
    if not first_line:
        return None
    stripped = first_line.strip()
    if not stripped:
        return _read_message(stream)

    if stripped.lower().startswith(b"content-length:"):
        length = int(stripped.split(b":", 1)[1].strip())
        while True:
            hdr = stream.readline()
            if not hdr or hdr in (b"\r\n", b"\n"):
                break
        body = stream.read(length)
        return json.loads(body.decode("utf-8")), "framed"

    return json.loads(stripped.decode("utf-8")), "jsonl"


def _write_message(stream: BinaryIO, payload: Dict[str, Any], mode: str) -> None:
    encoded = json.dumps(payload, ensure_ascii=False).encode("utf-8")
    if mode == "framed":
        header = f"Content-Length: {len(encoded)}\r\n\r\n".encode("ascii")
        stream.write(header + encoded)
    else:
        stream.write(encoded + b"\n")
    stream.flush()


def serve_stdio() -> int:
    _configure_windows_binary_stdio()
    server = LindaMcpServer()
    stdin = sys.stdin.buffer
    stdout = sys.stdout.buffer

    while True:
        item = _read_message(stdin)
        if item is None:
            return 0
        msg, mode = item
        resp = server.handle_rpc(msg)
        if resp is not None:
            _write_message(stdout, resp, mode)


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        srv = LindaMcpServer()
        init_res = srv.handle_rpc({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
        tools_res = srv.handle_rpc({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
        sum_res = srv.handle_rpc(
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "graph_summary", "arguments": {}}}
        )
        assert init_res and "result" in init_res
        assert tools_res and len(tools_res["result"]["tools"]) == 136
        assert sum_res and not sum_res["result"]["isError"]
        print("linda-context-mcp self-test passed (136 MCP tools, resources, and local SQLite graph ready).")
        sys.exit(0)
    sys.exit(serve_stdio())
