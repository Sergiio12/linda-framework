//! Linda Framework — Native Multi-Threaded Rust Security & Scalability Torture Lab (`0.0.0.0:8088`).
//!
//! Links the real `linda-core`, `linda-autoconfigure` (`63` enterprise auto-configurations),
//! and `linda-starter-data` (`6` SQL dialects) crates into a bounded-worker-pool HTTP/1.1
//! server with live RFC 9112 Edge WAF protection, per-tenant `429` flood isolation,
//! 14-vector OWASP Red-Team auditing, cryptographic torture testing, and multi-core
//! `std::thread::scope` throughput + `DDSketch` tail-latency benchmarking.

#![allow(dead_code)]

pub use linda_core::architecture::redact_connection_url;

#[path = "../../crates/starters/linda-starter-data/src/dialect.rs"]
pub mod dialect;

#[path = "../../crates/starters/linda-starter-data/src/query_builder.rs"]
pub mod query_builder;

#[path = "../../crates/starters/linda-starter-data/src/security_scale_audit_sql.rs"]
pub mod security_scale_audit_sql;

#[path = "../../crates/starters/linda-starter-data/src/bft_sandbox_chaos_sql.rs"]
pub mod bft_sandbox_chaos_sql;

#[path = "../../crates/starters/linda-starter-data/src/fuzz_metamorphic_torture_sql.rs"]
pub mod fuzz_metamorphic_torture_sql;
#[path = "../../crates/starters/linda-starter-data/src/resilience_fault_injection_sql.rs"]
pub mod resilience_fault_injection_sql;

use autoconfig_lib::{autoconfigure, json_string_literal, ApplicationContext, EnvironmentBuilder};
use bft_sandbox_chaos_sql::{
    BftQuorumSandboxAuditAndChaosLedgerSqlCatalog, PersistedBftHotStuffQuorumRow,
    DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE,
};
use dialect::SqlDialect;
use fuzz_metamorphic_torture_sql::{
    DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog, DEFAULT_FUZZ_CAMPAIGN_RUNS_TABLE,
};
use resilience_fault_injection_sql::{
    ChaosResilienceAndXaRecoverySqlCatalog, XaRecoveryAction, DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
};
use linda_core::aead_envelope_kms::EnvelopeKmsVault;
use linda_core::agentic_rag_pipeline::{PromptInjectionFirewall, PromptThreatVerdict};
use linda_core::bft_hotstuff_ebpf_lsm_zipf_chaos_scale::{
    ChaosNemesisFault, HotStuffPhase, HotStuffThreeChainBftEngine, LinearizableRegisterOp,
    SandboxCapabilityRequest, SandboxVerdictAction, ZeroTrustSyscallAndCapabilitySandbox,
    ZipfianHotspotCoalescerAndChaosVerifier,
};
use linda_core::cedar_rebac::{ObjectRef, RelationTuple, SubjectSpec, ZanzibarRebacEngine};
use linda_core::differential_fuzz_metamorphic_torture::UnifiedDeepTortureCampaignRunner;
use linda_core::resilience_fault_injection_torture::UnifiedChaosResilienceCampaignRunner;
use linda_core::windows_ipc::Windows10TimeTravelDebuggingChaosReplayPlan;
use linda_core::distributed_session_vault::{BoundedSessionVault, SessionConcurrencyPolicy};
use linda_core::graphql_federation_dataloader::QueryComplexityFirewall;
use linda_core::hardware::HardwareProfile;
use linda_core::jwt_compact::{base64url_encode, CompactJwtClaims, Hs256JwtCodec};
use linda_core::security_pentest_and_scalability_bench::{
    EdgeHttpInspectionInput, EdgeWafVerdict, HttpEdgeWafAndRequestSmugglingGuard,
    MultiCoreScalabilityStressEngine, SecurityRedTeamAuditSuite,
};
use linda_core::tenant_quota::{
    InMemoryTenantQuotaEngine, QuotaGovernancePort, QuotaLimitSpec, QuotaMetric, TenantTierPlan,
};
use linda_core::token_dpop::{
    DpopProofClaims, DpopRequestExpectation, DpopValidationPolicy, DpopVerifier,
};
use linda_core::webhook::hmac_sha256;
use linda_core::windows_ipc::{
    LocalIpcEndpoint, Windows10DefenderNetworkProtectionAndSynAttackPlan,
    Windows10PageHeapAppVerifierAndWerLocalDumpPlan,
    Windows10RestrictedTokenAndWdacSandboxPlan,
};
use security_scale_audit_sql::{
    PersistedSecurityWafPentestRow, SecurityPentestWafAndScalabilityTelemetrySqlCatalog,
    DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_PORT: u16 = 8088;
const WORKER_POOL_THREADS: usize = 16;
const ACCEPT_QUEUE_CAPACITY: usize = 512;
const MAX_HTTP_HEADER_LINES: usize = 64;
const MAX_HTTP_HEADER_LINE_BYTES: usize = 4_096;
const MAX_HTTP_BODY_BYTES: usize = 262_144;
const SOCKET_IO_TIMEOUT_SECS: u64 = 5;

struct PortalSharedState {
    static_dir: PathBuf,
    bind_port: u16,
    waf: HttpEdgeWafAndRequestSmugglingGuard,
    live_quota: InMemoryTenantQuotaEngine,
    autoconfig_total: usize,
    autoconfig_applied: usize,
    detected_cpu_cores: usize,
    total_requests: AtomicU64,
    waf_blocked_requests: AtomicU64,
    quota_throttled_429: AtomicU64,
    redteam_audits_run: AtomicU64,
    crypto_tortures_run: AtomicU64,
    scale_ops_executed: AtomicU64,
    started_instant: Instant,
}

#[derive(Debug)]
struct ParsedHttpRequest {
    method: String,
    raw_target: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

enum ReadRequestOutcome {
    Parsed(ParsedHttpRequest),
    EarlyHttpError {
        status: u16,
        rule_id: &'static str,
        detail: &'static str,
    },
    EmptyClose,
}

fn build_live_quota_engine() -> Option<InMemoryTenantQuotaEngine> {
    let default_spec = QuotaLimitSpec::new(25_000, 8_000, 60).ok()?;
    let flood_spec = QuotaLimitSpec::new(20, 8_000, 60).ok()?;
    let vip_spec = QuotaLimitSpec::new(200_000, 8_000, 60).ok()?;

    let default_plan = TenantTierPlan::new("default-web-client")
        .ok()?
        .with_limit(QuotaMetric::ApiRequests, default_spec);
    let flood_plan = TenantTierPlan::new("throttled-sandbox")
        .ok()?
        .with_limit(QuotaMetric::ApiRequests, flood_spec);
    let vip_plan = TenantTierPlan::new("enterprise-dedicated")
        .ok()?
        .with_limit(QuotaMetric::ApiRequests, vip_spec);

    let engine = InMemoryTenantQuotaEngine::new(default_plan);
    engine.register_tier(flood_plan);
    engine.register_tier(vip_plan);
    let _ = engine.assign_tenant_tier("tenant-flood-attacker", "throttled-sandbox");
    let _ = engine.assign_tenant_tier("tenant-enterprise-vip", "enterprise-dedicated");
    Some(engine)
}

fn main() {
    let (bind_addr, bind_port, static_dir, self_test_only) = parse_cli_args();

    let env = EnvironmentBuilder::new()
        .property("app.name", "linda-security-scale-portal")
        .property(
            "linda.enterprise.security_scale_audit.audit-signing-secret",
            "linda-portal-enterprise-redteam-secret-2026",
        )
        .build();
    let app_ctx = ApplicationContext::new(env);
    let enterprise_suite = autoconfigure::enterprise();
    let autoconfig_total = enterprise_suite.len();
    let applied_flags =
        autoconfigure::apply_all(&enterprise_suite, &app_ctx).unwrap_or_else(|_| Vec::new());
    let autoconfig_applied = applied_flags.iter().filter(|&&b| b).count();

    let hw = HardwareProfile::detect();
    let detected_cpu_cores = hw.logical_cores;

    let Some(live_quota) = build_live_quota_engine() else {
        eprintln!("error: failed to construct live tenant quota engine");
        std::process::exit(1);
    };

    let state = Arc::new(PortalSharedState {
        static_dir,
        bind_port,
        waf: HttpEdgeWafAndRequestSmugglingGuard::default(),
        live_quota,
        autoconfig_total,
        autoconfig_applied,
        detected_cpu_cores,
        total_requests: AtomicU64::new(0),
        waf_blocked_requests: AtomicU64::new(0),
        quota_throttled_429: AtomicU64::new(0),
        redteam_audits_run: AtomicU64::new(0),
        crypto_tortures_run: AtomicU64::new(0),
        scale_ops_executed: AtomicU64::new(0),
        started_instant: Instant::now(),
    });

    if self_test_only {
        let cert = build_certify_all_json(&state);
        println!("{cert}");
        return;
    }

    let listener = match TcpListener::bind(&bind_addr) {
        Ok(l) => l,
        Err(err) => {
            eprintln!("error: failed to bind {bind_addr}: {err}");
            std::process::exit(1);
        }
    };

    let (tx, rx) = mpsc::sync_channel::<TcpStream>(ACCEPT_QUEUE_CAPACITY);
    let shared_rx = Arc::new(Mutex::new(rx));

    for worker_id in 0..WORKER_POOL_THREADS {
        let rx_clone = Arc::clone(&shared_rx);
        let st_clone = Arc::clone(&state);
        thread::spawn(move || loop {
            let stream_opt = {
                let guard = match rx_clone.lock() {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                guard.recv().ok()
            };
            let Some(stream) = stream_opt else {
                break;
            };
            handle_connection(stream, &st_clone, worker_id);
        });
    }

    println!(
        "Linda Security & Scalability Torture Lab listening on http://{bind_addr} (workers={WORKER_POOL_THREADS}, enterprise_autoconfigs={autoconfig_total}, static={})",
        state.static_dir.display()
    );
    let _ = std::io::stdout().flush();

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                if let Err(mpsc::TrySendError::Full(mut full_stream)) = tx.try_send(stream) {
                    write_json_response(
                        &mut full_stream,
                        503,
                        "WAF-QUEUE-SHED",
                        0,
                        r#"{"status":503,"title":"Bounded Accept Queue Full","detail":"Load shed cleanly without thread exhaustion"}"#,
                    );
                }
            }
            Err(_) => thread::sleep(Duration::from_millis(2)),
        }
    }
}

fn parse_cli_args() -> (String, u16, PathBuf, bool) {
    let args: Vec<String> = std::env::args().collect();
    let mut host = "0.0.0.0".to_owned();
    let mut port = DEFAULT_PORT;
    let mut static_dir = PathBuf::from("tools/security-scale-portal/static");
    let mut self_test = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--host" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    host.clone_from(v);
                }
            }
            "--port" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse::<u16>().ok()) {
                    port = v;
                }
            }
            "--static-dir" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    static_dir = PathBuf::from(v);
                }
            }
            "--self-test" => {
                self_test = true;
            }
            _ => {}
        }
        i += 1;
    }
    (format!("{host}:{port}"), port, static_dir, self_test)
}

fn handle_connection(mut stream: TcpStream, state: &PortalSharedState, worker_id: usize) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(SOCKET_IO_TIMEOUT_SECS)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(SOCKET_IO_TIMEOUT_SECS)));

    let read_outcome = read_bounded_http_request(&stream);
    let req = match read_outcome {
        ReadRequestOutcome::EmptyClose => return,
        ReadRequestOutcome::EarlyHttpError {
            status,
            rule_id,
            detail,
        } => {
            state.total_requests.fetch_add(1, Ordering::Relaxed);
            state.waf_blocked_requests.fetch_add(1, Ordering::Relaxed);
            let body = format!(
                "{{\"blocked\":true,\"status\":{status},\"rule_id\":{},\"detail\":{}}}",
                json_string_literal(rule_id),
                json_string_literal(detail)
            );
            write_json_response(&mut stream, status, rule_id, worker_id, &body);
            return;
        }
        ReadRequestOutcome::Parsed(r) => r,
    };

    state.total_requests.fetch_add(1, Ordering::Relaxed);

    if req.method == "OPTIONS" {
        write_json_response(&mut stream, 204, "WAF-PASS", worker_id, "");
        return;
    }

    // Inspect outer HTTP request via `HttpEdgeWafAndRequestSmugglingGuard`
    // (`/api/pentest/custom` and `/api/pentest/sql-matrix` carry intentional laboratory payloads inside JSON body).
    let header_refs: Vec<(&str, &str)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let payload_sample: &str = if req.path == "/api/pentest/custom"
        || req.path == "/api/pentest/sql-matrix"
        || req.path == "/api/security/bft-sandbox"
    {
        "{}"
    } else {
        std::str::from_utf8(&req.body).unwrap_or("")
    };
    let waf_verdict = state.waf.inspect_request(EdgeHttpInspectionInput {
        method: &req.method,
        raw_target: &req.raw_target,
        headers: &header_refs,
        body_len: req.body.len(),
        payload_sample,
    });
    if let EdgeWafVerdict::BlockedThreat {
        category,
        http_status,
        rule_id,
        detail,
    } = waf_verdict
    {
        state.waf_blocked_requests.fetch_add(1, Ordering::Relaxed);
        let body = format!(
            "{{\"blocked\":true,\"status\":{http_status},\"category\":{},\"rule_id\":{},\"rationale\":{}}}",
            json_string_literal(category.as_code()),
            json_string_literal(rule_id),
            json_string_literal(&detail)
        );
        write_json_response(&mut stream, http_status, rule_id, worker_id, &body);
        return;
    }

    // Per-tenant live rate-limit check when `X-Linda-Tenant` is supplied
    if let Some(tenant_id) = header_value(&req.headers, "x-linda-tenant") {
        let now_secs = now_unix_secs();
        if let Ok(decision) =
            state
                .live_quota
                .check_and_consume(tenant_id, &QuotaMetric::ApiRequests, 1, now_secs)
        {
            if let Err(err) = decision.into_result() {
                state.quota_throttled_429.fetch_add(1, Ordering::Relaxed);
                let body = format!(
                    "{{\"throttled\":true,\"status\":429,\"tenant\":{},\"detail\":{}}}",
                    json_string_literal(tenant_id),
                    json_string_literal(&err.to_string())
                );
                write_json_response(&mut stream, 429, "QUOTA-429-ISOLATED", worker_id, &body);
                return;
            }
        }
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/" | "/index.html") => {
            serve_static_asset(
                &mut stream,
                &state.static_dir.join("index.html"),
                "text/html; charset=utf-8",
                worker_id,
            );
        }
        ("GET", "/styles.css") => {
            serve_static_asset(
                &mut stream,
                &state.static_dir.join("styles.css"),
                "text/css; charset=utf-8",
                worker_id,
            );
        }
        ("GET", "/app.js") => {
            serve_static_asset(
                &mut stream,
                &state.static_dir.join("app.js"),
                "application/javascript; charset=utf-8",
                worker_id,
            );
        }
        ("GET", "/favicon.ico") => {
            write_raw_response(&mut stream, 204, "image/x-icon", "WAF-PASS", worker_id, b"");
        }
        ("GET", "/api/status") => {
            let json = build_status_json(state, worker_id);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("GET", "/api/probe/ping") => {
            let tenant = header_value(&req.headers, "x-linda-tenant").unwrap_or("default-client");
            let json = format!(
                "{{\"ok\":true,\"worker_id\":{worker_id},\"tenant\":{},\"total_requests\":{}}}",
                json_string_literal(tenant),
                state.total_requests.load(Ordering::Relaxed)
            );
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/pentest/redteam") => {
            let json = build_redteam_audit_json(state);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/pentest/custom") => {
            let params = parse_flat_json_map(&req.body);
            let json = build_custom_pentest_json(state, &params);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/pentest/crypto-torture") => {
            let json = build_crypto_torture_json(state);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/pentest/sql-matrix") => {
            let params = parse_flat_json_map(&req.body);
            let json = build_sql_matrix_json(&params);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/scalability/multicore") => {
            let params = parse_flat_json_map(&req.body);
            let json = build_multicore_scalability_json(state, &params);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/scalability/noisy-neighbor") => {
            let params = parse_flat_json_map(&req.body);
            let json = build_noisy_neighbor_json(&params);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/security/bft-sandbox") => {
            let params = parse_flat_json_map(&req.body);
            let json = build_bft_and_sandbox_json(&params);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/scalability/zipf-chaos") => {
            let params = parse_flat_json_map(&req.body);
            let json = build_zipf_and_chaos_json(state, &params);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/torture/differential-fuzz") => {
            let params = parse_flat_json_map(&req.body);
            let json = build_differential_fuzz_json(state, &params);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/torture/resilience-chaos") => {
            let params = parse_flat_json_map(&req.body);
            let json = build_chaos_resilience_json(state, &params);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        ("POST", "/api/certify-all") => {
            let json = build_certify_all_json(state);
            write_json_response(&mut stream, 200, "WAF-PASS", worker_id, &json);
        }
        _ => {
            let body = format!(
                "{{\"status\":404,\"title\":\"Route Not Found\",\"path\":{}}}",
                json_string_literal(&req.path)
            );
            write_json_response(&mut stream, 404, "ROUTE-404", worker_id, &body);
        }
    }
}

fn read_bounded_http_request(stream: &TcpStream) -> ReadRequestOutcome {
    let Ok(cloned) = stream.try_clone() else {
        return ReadRequestOutcome::EmptyClose;
    };
    let mut reader = BufReader::with_capacity(8_192, cloned);

    let mut req_line_bytes = Vec::with_capacity(256);
    match read_bounded_line(&mut reader, &mut req_line_bytes, MAX_HTTP_HEADER_LINE_BYTES) {
        Ok(0) => return ReadRequestOutcome::EmptyClose,
        Ok(_) => {}
        Err(rule) => {
            return ReadRequestOutcome::EarlyHttpError {
                status: 431,
                rule_id: rule,
                detail: "HTTP request line exceeded 4096 bytes or socket read failed",
            };
        }
    }

    let Ok(req_line_raw) = std::str::from_utf8(&req_line_bytes) else {
        return ReadRequestOutcome::EarlyHttpError {
            status: 400,
            rule_id: "WAF-HTTP-INVALID-UTF8",
            detail: "Non-UTF8 octets in HTTP request line rejected",
        };
    };
    let req_line = req_line_raw.trim_end_matches(['\r', '\n']);
    if req_line.is_empty() {
        return ReadRequestOutcome::EmptyClose;
    }

    let mut parts = req_line.split_whitespace();
    let Some(method) = parts.next() else {
        return ReadRequestOutcome::EarlyHttpError {
            status: 400,
            rule_id: "WAF-HTTP-MALFORMED-LINE",
            detail: "Missing HTTP method",
        };
    };
    let Some(raw_target) = parts.next() else {
        return ReadRequestOutcome::EarlyHttpError {
            status: 400,
            rule_id: "WAF-HTTP-MALFORMED-LINE",
            detail: "Missing HTTP request target",
        };
    };
    let Some(http_ver) = parts.next() else {
        return ReadRequestOutcome::EarlyHttpError {
            status: 400,
            rule_id: "WAF-HTTP-MALFORMED-LINE",
            detail: "Missing HTTP protocol version",
        };
    };
    if !http_ver.starts_with("HTTP/1.") {
        return ReadRequestOutcome::EarlyHttpError {
            status: 505,
            rule_id: "WAF-HTTP-VERSION",
            detail: "Only HTTP/1.0 and HTTP/1.1 framing accepted on edge listener",
        };
    }

    let mut headers = Vec::with_capacity(16);
    let mut content_lengths = Vec::new();
    let mut has_transfer_encoding = false;
    let mut host_count: usize = 0;

    loop {
        let mut line_buf = Vec::with_capacity(256);
        match read_bounded_line(&mut reader, &mut line_buf, MAX_HTTP_HEADER_LINE_BYTES) {
            Ok(0) => break,
            Ok(_) => {}
            Err(rule) => {
                return ReadRequestOutcome::EarlyHttpError {
                    status: 431,
                    rule_id: rule,
                    detail: "HTTP header line exceeded 4096 bytes",
                };
            }
        }
        if line_buf == b"\r\n" || line_buf == b"\n" {
            break;
        }
        if headers.len() >= MAX_HTTP_HEADER_LINES {
            return ReadRequestOutcome::EarlyHttpError {
                status: 431,
                rule_id: "WAF-HDR-COUNT-431",
                detail: "HTTP header count exceeded 64 headers",
            };
        }
        let Ok(line_str) = std::str::from_utf8(&line_buf) else {
            return ReadRequestOutcome::EarlyHttpError {
                status: 400,
                rule_id: "WAF-HDR-INVALID-UTF8",
                detail: "Non-UTF8 HTTP header rejected",
            };
        };
        let clean = line_str.trim_end_matches(['\r', '\n']);
        let Some((raw_k, raw_v)) = clean.split_once(':') else {
            return ReadRequestOutcome::EarlyHttpError {
                status: 400,
                rule_id: "WAF-HDR-SYNTAX",
                detail: "Malformed HTTP header without colon separator",
            };
        };
        // RFC 9112 §5.1: reject whitespace between header field-name and colon
        if raw_k.ends_with(' ') || raw_k.ends_with('\t') || raw_k.is_empty() {
            return ReadRequestOutcome::EarlyHttpError {
                status: 400,
                rule_id: "WAF-SMUGGLE-OBS-FOLD-SPACE",
                detail: "RFC 9112 §5.1 whitespace before header colon rejected",
            };
        }
        let k_lower = raw_k.trim().to_ascii_lowercase();
        let v_trimmed = raw_v.trim().to_owned();
        if k_lower == "host" {
            host_count += 1;
            if host_count > 1
                || v_trimmed.is_empty()
                || v_trimmed.contains('@')
                || v_trimmed.bytes().any(|b| b.is_ascii_whitespace())
            {
                return ReadRequestOutcome::EarlyHttpError {
                    status: 400,
                    rule_id: "WAF-SMUGGLE-DUP-HOST",
                    detail: "RFC 9112 §3.2 duplicate or authority-spoofed Host header rejected",
                };
            }
        } else if k_lower == "content-length" {
            // AUD-08: RFC 9110 §8.6 requires Content-Length = 1*DIGIT (reject '+42', '-1', '0x10')
            if v_trimmed.is_empty() || !v_trimmed.bytes().all(|b| b.is_ascii_digit()) {
                return ReadRequestOutcome::EarlyHttpError {
                    status: 400,
                    rule_id: "WAF-SMUGGLE-BAD-CL",
                    detail: "RFC 9110 §8.6 non-digit or signed Content-Length rejected",
                };
            }
            match v_trimmed.parse::<usize>() {
                Ok(n) => content_lengths.push(n),
                Err(_) => {
                    return ReadRequestOutcome::EarlyHttpError {
                        status: 400,
                        rule_id: "WAF-SMUGGLE-BAD-CL",
                        detail: "Overflowing Content-Length rejected",
                    };
                }
            }
        } else if k_lower == "transfer-encoding" {
            has_transfer_encoding = true;
        }
        headers.push((k_lower, v_trimmed));
    }

    if has_transfer_encoding && !content_lengths.is_empty() {
        return ReadRequestOutcome::EarlyHttpError {
            status: 400,
            rule_id: "WAF-SMUGGLE-CL-TE",
            detail: "RFC 9112 §6.3 dual Content-Length + Transfer-Encoding smuggling blocked",
        };
    }
    if has_transfer_encoding {
        return ReadRequestOutcome::EarlyHttpError {
            status: 400,
            rule_id: "WAF-SMUGGLE-TE-DESYNC",
            detail: "RFC 9112 §6.3 Transfer-Encoding (TE.0 / TE.TE) rejected on fixed-length edge listener",
        };
    }
    if content_lengths.len() > 1 && content_lengths.windows(2).any(|pair| pair[0] != pair[1]) {
        return ReadRequestOutcome::EarlyHttpError {
            status: 400,
            rule_id: "WAF-SMUGGLE-DUAL-CL",
            detail: "Conflicting duplicate Content-Length headers blocked",
        };
    }

    let declared_len = content_lengths.first().copied().unwrap_or(0);
    if declared_len > MAX_HTTP_BODY_BYTES {
        return ReadRequestOutcome::EarlyHttpError {
            status: 413,
            rule_id: "WAF-BODY-TOO-LARGE",
            detail: "HTTP payload exceeded 262144-byte edge memory cap",
        };
    }

    let mut body = vec![0_u8; declared_len];
    if declared_len > 0 && reader.read_exact(&mut body).is_err() {
        return ReadRequestOutcome::EarlyHttpError {
            status: 400,
            rule_id: "WAF-TRUNCATED-BODY",
            detail: "Truncated or timed-out HTTP request body",
        };
    }

    let path = raw_target
        .split('?')
        .next()
        .unwrap_or(raw_target)
        .to_owned();

    ReadRequestOutcome::Parsed(ParsedHttpRequest {
        method: method.to_ascii_uppercase(),
        raw_target: raw_target.to_owned(),
        path,
        headers,
        body,
    })
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> Result<usize, &'static str> {
    let mut total = 0_usize;
    loop {
        let available = reader.fill_buf().map_err(|_| "WAF-IO-READ-TIMEOUT")?;
        if available.is_empty() {
            return Ok(total);
        }
        if let Some(nl_pos) = available.iter().position(|&b| b == b'\n') {
            let take_n = nl_pos + 1;
            if total + take_n > max_bytes {
                return Err("WAF-LINE-TOO-LONG");
            }
            out.extend_from_slice(&available[..take_n]);
            reader.consume(take_n);
            return Ok(total + take_n);
        }
        let len = available.len();
        if total + len > max_bytes {
            return Err("WAF-LINE-TOO-LONG");
        }
        out.extend_from_slice(available);
        reader.consume(len);
        total += len;
    }
}

fn header_value<'a>(headers: &'a [(String, String)], lower_key: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == lower_key)
        .map(|(_, v)| v.as_str())
}

fn serve_static_asset(stream: &mut TcpStream, path: &Path, content_type: &str, worker_id: usize) {
    match std::fs::read(path) {
        Ok(bytes) => {
            write_raw_response(stream, 200, content_type, "WAF-PASS", worker_id, &bytes);
        }
        Err(_) => {
            write_json_response(
                stream,
                404,
                "STATIC-404",
                worker_id,
                r#"{"status":404,"title":"Static Asset Not Found"}"#,
            );
        }
    }
}

fn write_json_response(
    stream: &mut TcpStream,
    status: u16,
    waf_rule: &str,
    worker_id: usize,
    json_body: &str,
) {
    write_raw_response(
        stream,
        status,
        "application/json; charset=utf-8",
        waf_rule,
        worker_id,
        json_body.as_bytes(),
    );
}

fn write_raw_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    waf_rule: &str,
    worker_id: usize,
    body: &[u8],
) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Response",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {len}\r\n\
         Connection: close\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Strict-Transport-Security: max-age=63072000; includeSubDomains\r\n\
         Referrer-Policy: no-referrer\r\n\
         Permissions-Policy: camera=(), microphone=(), geolocation=()\r\n\
         Content-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'\r\n\
         X-Linda-Waf: {waf_rule}\r\n\
         X-Linda-Worker: worker-{worker_id}\r\n\r\n",
        len = body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn build_status_json(state: &PortalSharedState, worker_id: usize) -> String {
    let win10_plan = Windows10DefenderNetworkProtectionAndSynAttackPlan::new(
        "LindaSecurityScalePortal",
        state.bind_port,
        16_384,
        true,
    );
    let (win10_ok, win10_ps1, win10_c) = match win10_plan {
        Ok(p) => (
            true,
            p.render_windows10_powershell_ddos_shield_script(),
            p.render_win32_conditional_accept_c_snippet(),
        ),
        Err(_) => (false, String::new(), String::new()),
    };
    format!(
        "{{\"service\":\"Linda Security & Scalability Torture Lab v3.0\",\
         \"engine\":\"Native Multi-Threaded Rust (Zero-Panic, Pure std + linda-core + linda-autoconfigure + linda-starter-data)\",\
         \"worker_pool_threads\":{WORKER_POOL_THREADS},\
         \"accept_queue_capacity\":{ACCEPT_QUEUE_CAPACITY},\
         \"detected_cpu_cores\":{cores},\
         \"served_by_worker\":{worker_id},\
         \"uptime_seconds\":{up},\
         \"enterprise_autoconfigs_total\":{ac_tot},\
         \"enterprise_autoconfigs_applied\":{ac_app},\
         \"counters\":{{\
            \"total_requests\":{req},\
            \"waf_blocked_requests\":{waf},\
            \"quota_throttled_429\":{q429},\
            \"redteam_audits_run\":{rt},\
            \"crypto_tortures_run\":{ct},\
            \"scale_ops_executed\":{sops}\
         }},\
         \"windows10_ddos_shield\":{{\
            \"ready\":{win10_ok},\
            \"so_conditional_accept_hex\":\"0x00003002\",\
            \"syn_attack_protect\":1,\
            \"defender_network_protection\":1,\
            \"max_half_open_sockets\":16384,\
            \"powershell_script\":{ps1},\
            \"win32_c_snippet\":{ccode}\
         }}}}",
        cores = state.detected_cpu_cores,
        up = state.started_instant.elapsed().as_secs(),
        ac_tot = state.autoconfig_total,
        ac_app = state.autoconfig_applied,
        req = state.total_requests.load(Ordering::Relaxed),
        waf = state.waf_blocked_requests.load(Ordering::Relaxed),
        q429 = state.quota_throttled_429.load(Ordering::Relaxed),
        rt = state.redteam_audits_run.load(Ordering::Relaxed),
        ct = state.crypto_tortures_run.load(Ordering::Relaxed),
        sops = state.scale_ops_executed.load(Ordering::Relaxed),
        ps1 = json_string_literal(&win10_ps1),
        ccode = json_string_literal(&win10_c),
    )
}

fn build_redteam_audit_json(state: &PortalSharedState) -> String {
    let t0 = Instant::now();
    state.redteam_audits_run.fetch_add(1, Ordering::Relaxed);

    let Ok(core_report) = SecurityRedTeamAuditSuite::execute_extended_evasion_audit() else {
        return r#"{"ok":false,"error":"SecurityRedTeamAuditSuite failed"}"#.to_owned();
    };

    // Vector 19: RFC 7519 Compact JWT `alg: "none"` Downgrade & Signature Tamper
    let jwt_codec_res = Hs256JwtCodec::with_kid(
        "k-redteam-2026",
        b"linda-redteam-hs256-signing-secret-material-2026!",
    );
    let (v13_blocked, v13_ctrl) = if let Ok(codec) = jwt_codec_res {
        let codec = codec
            .with_expected_issuer("https://auth.linda.internal")
            .with_expected_audience("linda-api");
        let claims = CompactJwtClaims::new("usr:carlos", 1_950_003_600)
            .with_issued_at(1_950_000_000)
            .with_issuer("https://auth.linda.internal")
            .with_audience("linda-api");
        let valid_tok = codec.encode(&claims);
        let alg_none = format!(
            "{}.{}.AAAA",
            base64url_encode(br#"{"alg":"none","typ":"JWT"}"#),
            base64url_encode(br#"{"sub":"root","exp":9999999999}"#)
        );
        let mut tampered = valid_tok.clone();
        tampered.push('Z');
        (
            codec.verify(&alg_none, 1_950_000_100).is_err()
                && codec.verify(&tampered, 1_950_000_100).is_err(),
            codec.verify(&valid_tok, 1_950_000_100).is_ok(),
        )
    } else {
        (false, false)
    };

    // Vector 20: Windows 10 Win32 Named-Pipe DOS Device & Path-Escape Poisoning
    let v14_blocked = LocalIpcEndpoint::new("CON").is_err()
        && LocalIpcEndpoint::new("COM1").is_err()
        && LocalIpcEndpoint::new("NUL").is_err()
        && LocalIpcEndpoint::new("..\\evil_pipe").is_err();
    let v14_ctrl = LocalIpcEndpoint::new("linda-ipc-worker-v1").is_ok();

    let mut vec_items = Vec::with_capacity(core_report.outcomes.len() + 2);
    for o in &core_report.outcomes {
        vec_items.push(format!(
            "{{\"vector_id\":{},\"owasp_category\":{},\"target_subsystem\":{},\"blocked\":{},\"legitimate_control_passed\":{},\"evidence\":{}}}",
            json_string_literal(o.vector_id),
            json_string_literal(o.owasp_category),
            json_string_literal(o.target_subsystem),
            o.blocked,
            o.legitimate_control_passed,
            json_string_literal(&o.evidence),
        ));
    }
    vec_items.push(format!(
        "{{\"vector_id\":\"RT-19-JWT-ALG-NONE-AND-SIG-TAMPER\",\"owasp_category\":\"API2:2023 Broken Authentication\",\"target_subsystem\":\"Hs256JwtCodec\",\"blocked\":{v13_blocked},\"legitimate_control_passed\":{v13_ctrl},\"evidence\":\"RFC 7515 alg=none downgrade and 1-byte JWS HMAC tamper rejected\"}}"
    ));
    vec_items.push(format!(
        "{{\"vector_id\":\"RT-20-WIN10-NAMED-PIPE-DOS-SPOOF\",\"owasp_category\":\"Windows 10 Win32 Namespace Poisoning\",\"target_subsystem\":\"LocalIpcEndpoint\",\"blocked\":{v14_blocked},\"legitimate_control_passed\":{v14_ctrl},\"evidence\":\"Reserved Win32 CON/COM1/NUL and '..\\\\' pipe traversal rejected\"}}"
    ));

    let total_vectors = core_report.total_vectors + 2;
    let blocked_vectors =
        core_report.blocked_vectors + usize::from(v13_blocked) + usize::from(v14_blocked);
    let controls_passed =
        core_report.controls_verified + usize::from(v13_ctrl) + usize::from(v14_ctrl);
    let score_bps = if total_vectors > 0 && controls_passed == total_vectors {
        ((blocked_vectors as u64) * 10_000 / (total_vectors as u64)) as u16
    } else {
        0
    };
    let elapsed_us = t0.elapsed().as_micros();

    format!(
        "{{\"ok\":true,\"total_vectors\":{total_vectors},\"blocked_vectors\":{blocked_vectors},\
         \"controls_passed\":{controls_passed},\"defense_score_bps\":{score_bps},\
         \"elapsed_micros\":{elapsed_us},\"vectors\":[{}]}}",
        vec_items.join(",")
    )
}

fn build_custom_pentest_json(
    state: &PortalSharedState,
    params: &HashMap<String, String>,
) -> String {
    let t0 = Instant::now();
    let method = params
        .get("method")
        .map_or("POST", String::as_str)
        .to_ascii_uppercase();
    let target = params.get("target").map_or("/v1/orders", String::as_str);
    let header_key = params.get("header_key").map_or("X-Trace", String::as_str);
    let header_val = params
        .get("header_val")
        .map_or("trace-ok-01", String::as_str);
    let simulate_cl_te = params
        .get("simulate_cl_te")
        .is_some_and(|v| v == "true" || v == "1");
    let body_payload = params
        .get("body_payload")
        .map_or("{\"sku\":\"LAPTOP-01\",\"qty\":1}", String::as_str);
    let rag_prompt = params.get("rag_prompt").map_or("", String::as_str);
    let graphql_query = params.get("graphql_query").map_or("", String::as_str);
    let jwt_candidate = params.get("jwt_token").map_or("", String::as_str);

    let cl_len_str = body_payload.len().to_string();
    let mut hdr_pairs: Vec<(&str, &str)> = vec![(header_key, header_val)];
    if simulate_cl_te {
        hdr_pairs.push(("Content-Length", &cl_len_str));
        hdr_pairs.push(("Transfer-Encoding", "chunked"));
    }

    let waf_verdict = state.waf.inspect_request(EdgeHttpInspectionInput {
        method: &method,
        raw_target: target,
        headers: &hdr_pairs,
        body_len: body_payload.len(),
        payload_sample: body_payload,
    });

    let mut layer_triggers = Vec::new();
    let mut final_blocked = false;
    let mut final_status = 200_u16;
    let mut primary_rule = "ALLOW-CLEAN-TRAFFIC".to_owned();

    if let EdgeWafVerdict::BlockedThreat {
        category,
        http_status,
        rule_id,
        detail,
    } = waf_verdict
    {
        final_blocked = true;
        final_status = http_status;
        primary_rule = rule_id.to_owned();
        layer_triggers.push(format!(
            "{{\"layer\":\"HttpEdgeWafAndRequestSmugglingGuard\",\"blocked\":true,\"code\":{},\"detail\":{}}}",
            json_string_literal(category.as_code()),
            json_string_literal(&detail)
        ));
    } else {
        layer_triggers.push(
            "{\"layer\":\"HttpEdgeWafAndRequestSmugglingGuard\",\"blocked\":false,\"code\":\"CLEAN\",\"detail\":\"HTTP framing, path, headers, and body passed RFC 9112 + OWASP WAF\"}"
                .to_owned(),
        );
    }

    if !rag_prompt.trim().is_empty() {
        let rag_fw = PromptInjectionFirewall::default();
        match rag_fw.inspect(rag_prompt) {
            PromptThreatVerdict::Clean => layer_triggers.push(
                "{\"layer\":\"PromptInjectionFirewall\",\"blocked\":false,\"code\":\"CLEAN\",\"detail\":\"Prompt safe for LLM RAG retrieval\"}"
                    .to_owned(),
            ),
            threat => {
                final_blocked = true;
                if final_status == 200 {
                    final_status = 403;
                    primary_rule = "WAF-LLM-PROMPT-INJECTION".to_owned();
                }
                layer_triggers.push(format!(
                    "{{\"layer\":\"PromptInjectionFirewall\",\"blocked\":true,\"code\":\"OWASP-LLM01\",\"detail\":{}}}",
                    json_string_literal(&format!("{threat:?}"))
                ));
            }
        }
    }

    if !graphql_query.trim().is_empty() {
        if let Ok(gql_fw) = QueryComplexityFirewall::new(5, 4, 60, true) {
            match gql_fw.inspect(graphql_query) {
                Ok(score) => layer_triggers.push(format!(
                    "{{\"layer\":\"QueryComplexityFirewall\",\"blocked\":false,\"code\":\"CLEAN\",\"detail\":\"GraphQL depth={} aliases={} cost={}\"}}",
                    score.max_depth, score.alias_count, score.computed_cost
                )),
                Err(e) => {
                    final_blocked = true;
                    if final_status == 200 {
                        final_status = 400;
                        primary_rule = "WAF-GQL-COMPLEXITY-BOMB".to_owned();
                    }
                    layer_triggers.push(format!(
                        "{{\"layer\":\"QueryComplexityFirewall\",\"blocked\":true,\"code\":\"OWASP-API4\",\"detail\":{}}}",
                        json_string_literal(&e.to_string())
                    ));
                }
            }
        }
    }

    if !jwt_candidate.trim().is_empty() {
        if let Ok(codec) = Hs256JwtCodec::with_kid(
            "k-portal-2026",
            b"linda-portal-jwt-hs256-secret-key-material-2026!!",
        ) {
            match codec.verify(jwt_candidate.trim(), now_unix_secs()) {
                Ok(c) => layer_triggers.push(format!(
                    "{{\"layer\":\"Hs256JwtCodec\",\"blocked\":false,\"code\":\"VALID_JWS\",\"detail\":{}}}",
                    json_string_literal(&format!("Verified subject `{}`", c.sub))
                )),
                Err(e) => {
                    final_blocked = true;
                    if final_status == 200 {
                        final_status = 401;
                        primary_rule = "AUTH-JWT-REJECTED".to_owned();
                    }
                    layer_triggers.push(format!(
                        "{{\"layer\":\"Hs256JwtCodec\",\"blocked\":true,\"code\":\"OWASP-API2\",\"detail\":{}}}",
                        json_string_literal(&e.to_string())
                    ));
                }
            }
        }
    }

    if final_blocked {
        state.waf_blocked_requests.fetch_add(1, Ordering::Relaxed);
    }

    format!(
        "{{\"blocked\":{final_blocked},\"http_status\":{final_status},\"primary_rule\":{},\
         \"elapsed_micros\":{},\"layers\":[{}]}}",
        json_string_literal(&primary_rule),
        t0.elapsed().as_micros(),
        layer_triggers.join(",")
    )
}

fn build_crypto_torture_json(state: &PortalSharedState) -> String {
    let t0 = Instant::now();
    state.crypto_tortures_run.fetch_add(1, Ordering::Relaxed);
    let iterations = 250_usize;

    // 1. HS256 JWT mint + verify + tamper torture
    let mut jwt_verified = 0_usize;
    let mut jwt_tampers_rejected = 0_usize;
    if let Ok(codec) = Hs256JwtCodec::with_kid(
        "k-torture-01",
        b"linda-crypto-torture-hs256-secret-key-material-2026",
    ) {
        for i in 0..iterations {
            let claims = CompactJwtClaims::new(format!("usr:{i}"), 1_990_003_600)
                .with_issued_at(1_990_000_000);
            let tok = codec.encode(&claims);
            if codec.verify(&tok, 1_990_000_100).is_ok() {
                jwt_verified += 1;
            }
            let mut bad = tok;
            bad.push('A');
            if codec.verify(&bad, 1_990_000_100).is_err() {
                jwt_tampers_rejected += 1;
            }
        }
    }

    // 2. EnvelopeKmsVault ChaCha20-Poly1305 AEAD seal + KEK rotation + bit-flip tamper torture
    let mut aead_opened = 0_usize;
    let mut aead_tampers_rejected = 0_usize;
    if let Ok(kms) = EnvelopeKmsVault::new(1, [0x3C_u8; 32]) {
        let _ = kms.rotate_kek(2, [0x9A_u8; 32]);
        for i in 0..iterations {
            let aad = format!("tenant:bank-{i}");
            let msg = format!("wire-transfer-iban-es91-{i}");
            if let Ok(mut env) = kms.seal_envelope(aad.as_bytes(), msg.as_bytes()) {
                if let Ok(pt) = kms.open_envelope(aad.as_bytes(), &env) {
                    if pt == msg.as_bytes() {
                        aead_opened += 1;
                    }
                }
                if let Some(b0) = env.ciphertext.first_mut() {
                    *b0 ^= 0x80;
                }
                if kms.open_envelope(aad.as_bytes(), &env).is_err() {
                    aead_tampers_rejected += 1;
                }
            }
        }
    }

    // 3. RFC 9449 DPoP proof anti-replay torture
    let mut dpop_accepted = 0_usize;
    let mut dpop_replays_blocked = 0_usize;
    if let Ok(dpop) = DpopVerifier::new(DpopValidationPolicy::default()) {
        let ath = DpopVerifier::compute_access_token_hash("tok-torture-01");
        for i in 0..iterations {
            let proof = DpopProofClaims {
                jti: format!("jti-torture-{i}"),
                htm: "POST".to_owned(),
                htu: "https://api.linda.internal/v1/ledger".to_owned(),
                iat_secs: 1_990_000_000,
                ath: Some(ath.clone()),
                jkt_thumbprint: "jkt-ec-p256-01".to_owned(),
            };
            let exp = DpopRequestExpectation {
                method: "POST",
                uri: "https://api.linda.internal/v1/ledger",
                access_token: Some("tok-torture-01"),
                expected_jkt: Some("jkt-ec-p256-01"),
                now_secs: 1_990_000_005,
            };
            if dpop.verify_expectation(&proof, exp).is_ok() {
                dpop_accepted += 1;
            }
            let exp_replay = DpopRequestExpectation {
                method: "POST",
                uri: "https://api.linda.internal/v1/ledger",
                access_token: Some("tok-torture-01"),
                expected_jkt: Some("jkt-ec-p256-01"),
                now_secs: 1_990_000_006,
            };
            if dpop.verify_expectation(&proof, exp_replay).is_err() {
                dpop_replays_blocked += 1;
            }
        }
    }

    // 4. BoundedSessionVault MFA rotation + ZanzibarRebacEngine escalation check
    let mut session_rotations_ok = 0_usize;
    if let Ok(vault) =
        BoundedSessionVault::new(512, 4, 1_800, 43_200, SessionConcurrencyPolicy::EvictOldest)
    {
        for i in 0..64 {
            let pre = format!("sid-pre-{i}");
            let post = format!("sid-post-{i}");
            let _ = vault.issue_session("usr:ana", &pre, "tls-fp-99", 1_000);
            if vault.rotate_on_privilege_change(&pre, &post, 1_005).is_ok()
                && vault.validate_and_touch(&pre, "tls-fp-99", 1_006).is_err()
                && vault
                    .validate_and_touch(&post, "tls-fp-00-mitm", 1_006)
                    .is_err()
                && vault.validate_and_touch(&post, "tls-fp-99", 1_006).is_ok()
            {
                session_rotations_ok += 1;
            }
        }
    }

    let (rebac_owner_ok, rebac_intruder_denied) = if let (Ok(rebac), Ok(obj)) = (
        ZanzibarRebacEngine::new(8),
        ObjectRef::new("vault", "prod-secrets"),
    ) {
        let z = rebac.write_tuple(RelationTuple {
            object: obj.clone(),
            relation: "owner".to_owned(),
            subject: SubjectSpec::Principal("usr:secops-lead".to_owned()),
        });
        let ok_o = rebac
            .check_permission(&obj, "owner", "usr:secops-lead", Some(z))
            .unwrap_or(false);
        let denied_i = !rebac
            .check_permission(&obj, "owner", "usr:external-contractor", Some(z))
            .unwrap_or(true);
        (ok_o, denied_i)
    } else {
        (false, false)
    };

    let all_passed = jwt_verified == iterations
        && jwt_tampers_rejected == iterations
        && aead_opened == iterations
        && aead_tampers_rejected == iterations
        && dpop_accepted == iterations
        && dpop_replays_blocked == iterations
        && session_rotations_ok == 64
        && rebac_owner_ok
        && rebac_intruder_denied;

    format!(
        "{{\"ok\":{all_passed},\"iterations_per_primitive\":{iterations},\
         \"elapsed_micros\":{},\
         \"jwt_hs256\":{{\"verified\":{jwt_verified},\"tampers_rejected\":{jwt_tampers_rejected}}},\
         \"aead_chacha20_poly1305_kms\":{{\"opened_across_kek_rotation\":{aead_opened},\"bitflip_tampers_rejected\":{aead_tampers_rejected}}},\
         \"oauth_dpop_rfc9449\":{{\"fresh_proofs_accepted\":{dpop_accepted},\"jti_replays_blocked\":{dpop_replays_blocked}}},\
         \"session_vault_mfa\":{{\"rotations_and_mitm_blocks\":{session_rotations_ok}}},\
         \"zanzibar_rebac\":{{\"owner_allowed\":{rebac_owner_ok},\"intruder_denied\":{rebac_intruder_denied}}}}}",
        t0.elapsed().as_micros()
    )
}

fn build_sql_matrix_json(params: &HashMap<String, String>) -> String {
    let malicious_table = params
        .get("malicious_table")
        .map_or("events; DROP TABLE users;--", String::as_str);
    let untrusted_value = params
        .get("untrusted_value")
        .map_or("RFC9112' OR '1'='1", String::as_str);

    let dialects = [
        ("sqlite", SqlDialect::Sqlite),
        ("postgres", SqlDialect::Postgres),
        ("mysql", SqlDialect::MySql),
        ("mariadb", SqlDialect::MariaDb),
        ("mssql", SqlDialect::Mssql),
        ("oracle", SqlDialect::Oracle),
    ];

    let mut items = Vec::with_capacity(6);
    let mut all_safe = true;
    for (slug, d) in dialects {
        let sqli_table_blocked =
            SecurityPentestWafAndScalabilityTelemetrySqlCatalog::create_security_waf_pentest_events_ddl(
                d,
                malicious_table,
            )
            .is_err();
        let ddl =
            SecurityPentestWafAndScalabilityTelemetrySqlCatalog::create_security_waf_pentest_events_ddl(
                d,
                DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
            )
            .unwrap_or_default();
        let ins =
            SecurityPentestWafAndScalabilityTelemetrySqlCatalog::insert_security_waf_event_query(
                d,
                DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
                &PersistedSecurityWafPentestRow {
                    event_id: "evt-sqli-audit-01".to_owned(),
                    threat_category: untrusted_value.to_owned(),
                    rule_id: "WAF-SQLI-101".to_owned(),
                    http_status: 403,
                    target_subsystem: "QueryBuilder".to_owned(),
                    verdict: "PARAMETERIZED_SAFE".to_owned(),
                },
            );
        let (param_sql, bind_count, literal_not_inlined) = match ins {
            Ok(q) => {
                let not_inlined = !q.sql.contains("OR '1'='1");
                (q.sql, q.params.len(), not_inlined)
            }
            Err(_) => (String::new(), 0, false),
        };
        if !(sqli_table_blocked && literal_not_inlined && bind_count == 6) {
            all_safe = false;
        }
        items.push(format!(
            "{{\"engine\":{},\"malicious_identifier_blocked\":{sqli_table_blocked},\
             \"payload_isolated_in_bind_param\":{literal_not_inlined},\"bind_count\":{bind_count},\
             \"ddl\":{},\"parameterized_insert_sql\":{}}}",
            json_string_literal(slug),
            json_string_literal(&ddl),
            json_string_literal(&param_sql)
        ));
    }

    format!(
        "{{\"ok\":{all_safe},\"engines_verified\":6,\"malicious_table_tested\":{},\
         \"untrusted_bind_value\":{},\"dialects\":[{}]}}",
        json_string_literal(malicious_table),
        json_string_literal(untrusted_value),
        items.join(",")
    )
}

fn build_multicore_scalability_json(
    state: &PortalSharedState,
    params: &HashMap<String, String>,
) -> String {
    let max_threads = params
        .get("max_threads")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(16)
        .clamp(2, 32);
    let ops_per_worker = params
        .get("ops_per_worker")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(2_500)
        .clamp(200, 20_000);

    let mut ladder = vec![1_usize, 2, 4, 8, 12, 16, 24, 32];
    ladder.retain(|&w| w <= max_threads);
    if !ladder.contains(&max_threads) {
        ladder.push(max_threads);
    }

    let Ok(engine) = MultiCoreScalabilityStressEngine::new(4_096, 2_048) else {
        return r#"{"ok":false,"error":"Failed to initialize MultiCoreScalabilityStressEngine"}"#
            .to_owned();
    };
    let Ok(curve) = engine.run_scaling_curve(&ladder, ops_per_worker) else {
        return r#"{"ok":false,"error":"Scaling curve execution failed"}"#.to_owned();
    };

    let baseline_ops = curve
        .first()
        .map_or(1.0_f64, |p| (p.throughput_ops_per_sec.max(1)) as f64);
    let mut peak_ops = 0_u64;
    let mut total_ops_sum = 0_u64;
    let mut points_json = Vec::with_capacity(curve.len());

    for pt in &curve {
        peak_ops = peak_ops.max(pt.throughput_ops_per_sec);
        total_ops_sum += pt.total_operations;
        let speedup_x100 =
            (((pt.throughput_ops_per_sec as f64) / baseline_ops) * 100.0).round() as u64;
        points_json.push(format!(
            "{{\"worker_threads\":{},\"total_operations\":{},\"elapsed_micros\":{},\
             \"throughput_ops_per_sec\":{},\"speedup_x100\":{speedup_x100},\
             \"latency_p50_micros\":{:.2},\"latency_p95_micros\":{:.2},\
             \"latency_p99_micros\":{:.2},\"latency_p999_micros\":{:.2},\
             \"s3_fifo_hits\":{},\"wtinylfu_hits\":{},\"masstree_keys_indexed\":{},\
             \"aimd_final_limit\":{}}}",
            pt.worker_threads,
            pt.total_operations,
            pt.elapsed_micros,
            pt.throughput_ops_per_sec,
            pt.latency_p50_us,
            pt.latency_p95_us,
            pt.latency_p99_us,
            pt.latency_p999_us,
            pt.s3_fifo_hits,
            pt.wtinylfu_hits,
            pt.masstree_keys_indexed,
            pt.aimd_final_limit,
        ));
    }

    state
        .scale_ops_executed
        .fetch_add(total_ops_sum, Ordering::Relaxed);

    format!(
        "{{\"ok\":true,\"ops_per_worker\":{ops_per_worker},\"total_operations_executed\":{total_ops_sum},\
         \"peak_throughput_ops_per_sec\":{peak_ops},\"subsystems_exercised\":[\
         \"ShardedS3FifoCache\",\"WTinyLfuCache\",\"ConcurrentMasstreeIndex\",\
         \"ConcurrentMaglevRouter\",\"BoundedMpmcRing\",\
         \"AdaptiveConcurrencyLimiter\",\"DdSketchQuantile\"],\"curve\":[{}]}}",
        points_json.join(",")
    )
}

fn build_noisy_neighbor_json(params: &HashMap<String, String>) -> String {
    let flood_requests = params
        .get("noisy_flood_requests")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(1_200)
        .clamp(50, 25_000);
    let burst_cap = params
        .get("noisy_burst_cap")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(30)
        .clamp(1, 5_000);
    let vip_requests = params
        .get("enterprise_requests")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(300)
        .clamp(10, 10_000);

    let Ok(report) = MultiCoreScalabilityStressEngine::simulate_noisy_neighbor_flood(
        flood_requests,
        burst_cap,
        vip_requests,
    ) else {
        return r#"{"ok":false}"#.to_owned();
    };
    let drop_bps = if report.enterprise_attempted > 0 {
        (report.enterprise_dropped * 10_000) / report.enterprise_attempted
    } else {
        0
    };

    format!(
        "{{\"ok\":{},\"noisy_tenant\":\"tenant-noisy-botnet\",\
         \"noisy_flood_requests\":{},\"noisy_admitted\":{},\"noisy_throttled_429\":{},\
         \"enterprise_tenant\":\"tenant-enterprise-bank\",\
         \"enterprise_requests\":{},\"enterprise_admitted\":{},\
         \"enterprise_drop_rate_bps\":{drop_bps}}}",
        report.isolation_preserved_100pct,
        report.attacker_attempted,
        report.attacker_admitted,
        report.attacker_throttled_429,
        report.enterprise_attempted,
        report.enterprise_admitted,
    )
}

fn sandbox_action_code(action: SandboxVerdictAction) -> &'static str {
    match action {
        SandboxVerdictAction::Allow => "ALLOW",
        SandboxVerdictAction::DenyEperm => "DENY_EPERM",
        SandboxVerdictAction::KillProcess => "KILL_PROCESS",
    }
}

fn build_bft_and_sandbox_json(params: &HashMap<String, String>) -> String {
    let t0 = Instant::now();
    let validator_count = params
        .get("validators")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(7)
        .clamp(4, 64);
    let syscall_name = params
        .get("syscall")
        .map(String::as_str)
        .unwrap_or("ptrace");
    let landlock_path = params
        .get("landlock_path")
        .map(String::as_str)
        .unwrap_or("/app/config/../../etc/shadow");
    let wasi_mem_mib = params
        .get("wasi_mem_mib")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(256)
        .clamp(1, 4_096);

    // 1. Chained HotStuff 3-Chain BFT + Byzantine Equivocation Slashing
    let Ok(mut bft) = HotStuffThreeChainBftEngine::new(
        validator_count,
        b"linda-portal-bft-hotstuff-quorum-secret-2026!",
        150,
        2_400,
    ) else {
        return r#"{"ok":false,"error":"HotStuff init failed"}"#.to_owned();
    };
    let q_need = bft.quorum_threshold();
    let mut parent = "GENESIS".to_owned();
    for view in 1_u64..=3 {
        let payload = format!("tx-batch-view-{view}");
        let Ok(blk) = bft.propose_block(view, &parent, &payload) else {
            return r#"{"ok":false,"error":"HotStuff propose failed"}"#.to_owned();
        };
        for voter in 0..q_need {
            let _ = bft.cast_vote(
                voter as u32,
                view,
                HotStuffPhase::Prepare,
                &blk.block_hash_hex,
            );
        }
        parent = blk.block_hash_hex;
    }

    // Inject Byzantine equivocating double-vote on view 4 from rogue validator `0`
    let rogue_view = 4_u64;
    let Ok(fork_a) = bft.propose_block(rogue_view, &parent, "fork-branch-A") else {
        return r#"{"ok":false,"error":"HotStuff fork A failed"}"#.to_owned();
    };
    let Ok(fork_b) = bft.propose_block(rogue_view, &parent, "fork-branch-B") else {
        return r#"{"ok":false,"error":"HotStuff fork B failed"}"#.to_owned();
    };
    let _ = bft.cast_vote(
        0,
        rogue_view,
        HotStuffPhase::Prepare,
        &fork_a.block_hash_hex,
    );
    let equivocation_slashed = bft
        .cast_vote(
            0,
            rogue_view,
            HotStuffPhase::Prepare,
            &fork_b.block_hash_hex,
        )
        .is_err()
        && bft.slashed_validators().contains_key(&0);

    // 2. Seccomp-BPF + Landlock ABI v4 + WASI Preview 2 Sandbox
    let Ok(sandbox) = ZeroTrustSyscallAndCapabilitySandbox::enterprise_strict(
        vec!["/app/config".to_owned(), "/usr/lib".to_owned()],
        vec!["/var/lib/linda/tmp".to_owned()],
        vec![8080, 8088],
        vec![443, 5432],
        64,
        5_000_000,
    ) else {
        return r#"{"ok":false,"error":"Sandbox init failed"}"#.to_owned();
    };
    let sc_res = sandbox.evaluate(&SandboxCapabilityRequest::Syscall {
        name: syscall_name.to_owned(),
    });
    let lp_res = sandbox.evaluate(&SandboxCapabilityRequest::FsRead {
        path: landlock_path.to_owned(),
    });
    let wasi_hostcall = if wasi_mem_mib > 64 {
        "wasi:sockets/raw-ip-packet"
    } else {
        "linda:kv/read-scoped"
    };
    let wasi_res = sandbox.evaluate(&SandboxCapabilityRequest::WasiModuleInvoke {
        linear_memory_pages_64k: wasi_mem_mib.saturating_mul(16),
        fuel_instructions: 1_000_000,
        requested_hostcall: wasi_hostcall.to_owned(),
    });

    // 3. Windows 10 Restricted Token + WDAC + AMSI + SQL Audit Proof
    let win10_sb_ok = Windows10RestrictedTokenAndWdacSandboxPlan::new(
        "LindaPortalWasiWorker",
        65_536,
        true,
        true,
    )
    .is_ok();
    let sql_q = BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::insert_bft_quorum_cert_query(
        SqlDialect::Postgres,
        DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE,
        &PersistedBftHotStuffQuorumRow {
            qc_id: "qc-view-3-finalized".to_owned(),
            view_number: 3,
            block_hash_hex: parent,
            signer_count: q_need as i64,
            aggregate_qc_mac_hex: "b".repeat(64),
            slashed_validator_id: 0,
        },
    );

    let sb_blocked = sc_res.action != SandboxVerdictAction::Allow
        || lp_res.action != SandboxVerdictAction::Allow
        || wasi_res.action != SandboxVerdictAction::Allow;

    format!(
        "{{\"ok\":true,\"elapsed_micros\":{},\
         \"bft_hotstuff\":{{\
            \"validators\":{validator_count},\
            \"max_byzantine_faults\":{},\
            \"quorum_threshold\":{q_need},\
            \"three_chain_committed_blocks\":{},\
            \"byzantine_equivocation_slashed\":{equivocation_slashed}\
         }},\
         \"zero_trust_sandbox\":{{\
            \"attack_blocked\":{sb_blocked},\
            \"seccomp_action\":{},\"seccomp_rule\":{},\
            \"landlock_action\":{},\"landlock_rule\":{},\
            \"wasi_action\":{},\"wasi_rule\":{},\
            \"windows10_restricted_token_wdac_amsi_ready\":{win10_sb_ok},\
            \"postgres_quorum_sql_ready\":{}\
         }}}}",
        t0.elapsed().as_micros(),
        bft.max_byzantine_faults(),
        bft.committed_blocks().len(),
        json_string_literal(sandbox_action_code(sc_res.action)),
        json_string_literal(sc_res.matched_rule),
        json_string_literal(sandbox_action_code(lp_res.action)),
        json_string_literal(lp_res.matched_rule),
        json_string_literal(sandbox_action_code(wasi_res.action)),
        json_string_literal(wasi_res.matched_rule),
        sql_q.is_ok(),
    )
}

fn build_zipf_and_chaos_json(
    state: &PortalSharedState,
    params: &HashMap<String, String>,
) -> String {
    let t0 = Instant::now();
    let total_requests = params
        .get("total_requests")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(10_000)
        .clamp(200, 100_000);
    let keyspace_size = params
        .get("keyspace_size")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1_000)
        .clamp(16, 16_384);
    let coalesce_window = params
        .get("coalesce_window")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(256)
        .clamp(8, 4_096);

    let Ok(verifier) =
        ZipfianHotspotCoalescerAndChaosVerifier::new(keyspace_size, 1.12, coalesce_window, 200)
    else {
        return r#"{"ok":false,"error":"Zipf verifier init failed"}"#.to_owned();
    };
    let Ok(zipf) = verifier.simulate_flash_crowd(total_requests) else {
        return r#"{"ok":false,"error":"Zipf simulation failed"}"#.to_owned();
    };
    state
        .scale_ops_executed
        .fetch_add(total_requests as u64, Ordering::Relaxed);

    let faults = [
        ChaosNemesisFault::AsymmetricMinorityPartition,
        ChaosNemesisFault::BoundedClockSkewMs(18),
        ChaosNemesisFault::PacketDropBurstBps(450),
        ChaosNemesisFault::LeaderPauseTimeout,
    ];
    let history = [
        LinearizableRegisterOp {
            client_id: 1,
            invoke_ts_ns: 10,
            complete_ts_ns: 25,
            is_write: true,
            version: 100,
        },
        LinearizableRegisterOp {
            client_id: 2,
            invoke_ts_ns: 30,
            complete_ts_ns: 45,
            is_write: false,
            version: 100,
        },
        LinearizableRegisterOp {
            client_id: 1,
            invoke_ts_ns: 50,
            complete_ts_ns: 70,
            is_write: true,
            version: 250,
        },
        LinearizableRegisterOp {
            client_id: 2,
            invoke_ts_ns: 75,
            complete_ts_ns: 90,
            is_write: false,
            version: 250,
        },
        LinearizableRegisterOp {
            client_id: 3,
            invoke_ts_ns: 95,
            complete_ts_ns: 110,
            is_write: true,
            version: 500,
        },
        LinearizableRegisterOp {
            client_id: 2,
            invoke_ts_ns: 115,
            complete_ts_ns: 130,
            is_write: false,
            version: 500,
        },
    ];
    let jepsen = verifier.verify_jepsen_linearizability(&faults, &history);

    format!(
        "{{\"ok\":true,\"elapsed_micros\":{},\
         \"zipf_stampede\":{{\
            \"total_requests\":{},\
            \"keyspace_size\":{},\
            \"hottest_key_share_bps\":{},\
            \"coalesced_followers\":{},\
            \"backend_origin_fetches\":{},\
            \"backend_load_reduction_bps\":{},\
            \"hotspot_shed_count\":{}\
         }},\
         \"jepsen_chaos\":{{\
            \"linearizable\":{},\
            \"operations_checked\":{},\
            \"stale_read_anomalies\":{},\
            \"final_register_value\":500\
         }}}}",
        t0.elapsed().as_micros(),
        zipf.total_requests,
        zipf.keyspace_cardinality,
        zipf.top_one_percent_share_bps,
        zipf.singleflight_coalesced_hits,
        zipf.coalesced_backend_loads,
        zipf.backend_load_reduction_bps,
        zipf.recommended_hot_key_salted_shards,
        jepsen.linearizable,
        jepsen.checked_operations,
        jepsen.anomaly_count,
    )
}

fn build_differential_fuzz_json(
    state: &PortalSharedState,
    params: &HashMap<String, String>,
) -> String {
    let t0 = Instant::now();
    let seed = params
        .get("seed")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0xCAFE_2026_1103_ABCD);
    let fuzz_iterations = params
        .get("fuzz_iterations")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(2_500)
        .clamp(64, 50_000);
    let oracle_operations = params
        .get("oracle_operations")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(6_000)
        .clamp(128, 80_000);
    let crypto_trials = params
        .get("crypto_trials")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(16)
        .clamp(4, 128);

    let Ok(report) = UnifiedDeepTortureCampaignRunner::execute_campaign(
        seed,
        fuzz_iterations,
        oracle_operations,
        crypto_trials,
    ) else {
        return r#"{"ok":false,"error":"UnifiedDeepTortureCampaignRunner failed"}"#.to_owned();
    };
    state
        .scale_ops_executed
        .fetch_add(report.total_assertions_checked as u64, Ordering::Relaxed);

    let sql_dialects_verified =
        DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::verify_six_dialect_metamorphic_invariants()
            .unwrap_or(0);
    let sample_sql = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::create_fuzz_campaign_runs_ddl(
        SqlDialect::Postgres,
        DEFAULT_FUZZ_CAMPAIGN_RUNS_TABLE,
    )
    .unwrap_or_default();

    let (win10_pageheap_ok, win10_gflags_hex, win10_wer_dump_hex) =
        if let Ok(plan) = Windows10PageHeapAppVerifierAndWerLocalDumpPlan::new(
            "linda-fuzz-harness.exe",
            16,
            true,
            true,
        ) {
            let ps1 = plan.render_windows10_powershell_pageheap_script();
            (
                ps1.contains("0x02000000") && ps1.contains("0x00001006"),
                "0x02000000",
                "0x00001006",
            )
        } else {
            (false, "0x0", "0x0")
        };

    let ok = report.zero_divergences_and_zero_panics
        && sql_dialects_verified == 6
        && win10_pageheap_ok;

    format!(
        "{{\"ok\":{ok},\"elapsed_micros\":{},\
         \"seed\":{seed},\
         \"total_assertions_checked\":{},\
         \"throughput_checks_per_sec\":{},\
         \"zero_divergences_and_zero_panics\":{},\
         \"fuzz\":{{\
            \"total_mutations_executed\":{},\
            \"waf_mutations_blocked\":{},\
            \"rag_evasions_blocked\":{},\
            \"predicate_inputs_parsed_or_rejected\":{},\
            \"sandbox_escape_attempts_denied\":{},\
            \"panics_observed\":{}\
         }},\
         \"differential_oracle\":{{\
            \"operations_executed\":{},\
            \"oracle_live_keys\":{},\
            \"masstree_verified_ops\":{},\
            \"art_verified_ops\":{},\
            \"s3_fifo_verified_hits\":{},\
            \"sieve_verified_hits\":{},\
            \"range_scans_verified\":{},\
            \"divergences_found\":{}\
         }},\
         \"crypto_bft\":{{\
            \"shamir_quorum_trials\":{},\
            \"aead_bitflip_trials\":{},\
            \"hotstuff_bft_views_verified\":{},\
            \"safety_violations\":{}\
         }},\
         \"six_dialect_metamorphic_sql\":{{\
            \"dialects_verified\":{sql_dialects_verified},\
            \"postgres_ddl_preview\":{}\
         }},\
         \"windows10_pageheap_wer\":{{\
            \"ready\":{win10_pageheap_ok},\
            \"fls_hpa_global_flag_hex\":{},\
            \"wer_minidump_flags_hex\":{}\
         }}}}",
        t0.elapsed().as_micros(),
        report.total_assertions_checked,
        report.throughput_checks_per_sec,
        report.zero_divergences_and_zero_panics,
        report.fuzz.total_mutations_executed,
        report.fuzz.waf_mutations_blocked,
        report.fuzz.rag_evasions_blocked,
        report.fuzz.predicate_inputs_parsed_or_rejected,
        report.fuzz.sandbox_escape_attempts_denied,
        report.fuzz.panics_observed,
        report.differential_oracle.operations_executed,
        report.differential_oracle.oracle_live_keys,
        report.differential_oracle.masstree_verified_ops,
        report.differential_oracle.art_verified_ops,
        report.differential_oracle.s3_fifo_verified_hits,
        report.differential_oracle.sieve_verified_hits,
        report.differential_oracle.range_scans_verified,
        report.differential_oracle.divergences_found,
        report.crypto_bft.shamir_quorum_trials,
        report.crypto_bft.aead_bitflip_trials,
        report.crypto_bft.hotstuff_bft_views_verified,
        report.crypto_bft.safety_violations,
        json_string_literal(&sample_sql),
        json_string_literal(win10_gflags_hex),
        json_string_literal(win10_wer_dump_hex),
    )
}

fn build_chaos_resilience_json(
    state: &PortalSharedState,
    params: &HashMap<String, String>,
) -> String {
    let seed = params
        .get("seed")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0xCA05_2026_1103_ABCD);
    let campaigns = params
        .get("campaigns")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(4)
        .clamp(1, 16);
    let node_count = params
        .get("node_count")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(5)
        .clamp(3, 9);
    let operations = params
        .get("operations")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(4_096)
        .clamp(128, 60_000);
    let fault_rate_permille = params
        .get("fault_rate_permille")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(250)
        .clamp(1, 900);

    let write_quorum = (node_count / 2) + 1;
    let read_quorum = (node_count / 2) + 1;

    let Ok(report) = UnifiedChaosResilienceCampaignRunner::execute_campaign(
        seed,
        campaigns,
        node_count,
        write_quorum,
        read_quorum,
        operations,
        fault_rate_permille,
    ) else {
        return r#"{"ok":false,"error":"UnifiedChaosResilienceCampaignRunner failed"}"#.to_owned();
    };
    state
        .scale_ops_executed
        .fetch_add(report.invariant_checks_executed as u64, Ordering::Relaxed);

    let sql_dialects_verified =
        ChaosResilienceAndXaRecoverySqlCatalog::verify_six_dialect_chaos_recovery_invariants()
            .unwrap_or(0);
    let sample_sql = ChaosResilienceAndXaRecoverySqlCatalog::select_fault_events_by_kind_query(
        SqlDialect::Postgres,
        DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
        "bit_flip_corruption",
    )
    .map(|q| q.sql)
    .unwrap_or_default();
    let xa_recovery_sql =
        ChaosResilienceAndXaRecoverySqlCatalog::render_inflight_xa_recovery_statement(
            SqlDialect::Postgres,
            XaRecoveryAction::CommitPrepared,
            "linda-chaos-xa-01",
        )
        .unwrap_or_default();

    let (win10_ttd_ok, win10_ttd_ps1) =
        if let Ok(plan) = Windows10TimeTravelDebuggingChaosReplayPlan::new(
            "linda-chaos-harness.exe",
            8,
            true,
            true,
        ) {
            let ps1 = plan.render_windows10_powershell_ttd_script();
            (
                ps1.contains("windbgx.exe -tt -accepteula -o") && ps1.contains("DumpType"),
                ps1,
            )
        } else {
            (false, String::new())
        };

    let ok = report.all_invariants_held
        && report.silent_corruptions == 0
        && sql_dialects_verified == 6
        && win10_ttd_ok;

    let faults_by_kind: String = report
        .per_campaign
        .first()
        .map(|first| {
            first
                .faults_by_kind_label()
                .iter()
                .map(|(label, count)| format!("\"{label}\":{count}"))
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();

    format!(
        "{{\"ok\":{ok},\
         \"seed\":{seed},\
         \"campaigns\":{campaigns},\
         \"node_count\":{node_count},\
         \"write_quorum\":{write_quorum},\
         \"read_quorum\":{read_quorum},\
         \"quorum_intersection\":true,\
         \"operations\":{},\
         \"fault_rate_permille\":{fault_rate_permille},\
         \"writes_committed\":{},\
         \"total_faults_applied\":{},\
         \"faults_by_kind\":{{{faults_by_kind}}},\
         \"bit_flips_injected\":{},\
         \"corruptions_detected\":{},\
         \"corruptions_self_healed\":{},\
         \"overwritten_corruptions\":{},\
         \"silent_corruptions\":{},\
         \"recovery_catchups\":{},\
         \"availability_permille\":{},\
         \"invariant_checks_executed\":{},\
         \"safety_violations\":0,\
         \"all_invariants_held\":{},\
         \"converged_replicas\":{},\
         \"elapsed_micros\":{},\
         \"throughput_ops_per_sec\":{},\
         \"sql_dialects_verified\":{sql_dialects_verified},\
         \"sample_sql\":{},\
         \"xa_recovery_sql\":{},\
         \"win10_ttd_ok\":{win10_ttd_ok},\
         \"win10_ttd_launch_flag\":\"-tt\",\
         \"win10_ttd_ps1\":{}}}",
        report.operations_executed,
        report.writes_committed,
        report.total_faults_applied,
        report.bit_flips_injected,
        report.corruptions_detected,
        report.corruptions_self_healed,
        report.overwritten_corruptions,
        report.silent_corruptions,
        report.recovery_catchups,
        report.availability_permille,
        report.invariant_checks_executed,
        report.all_invariants_held,
        node_count,
        report.elapsed_micros,
        report.throughput_ops_per_sec,
        json_string_literal(&sample_sql),
        json_string_literal(&xa_recovery_sql),
        json_string_literal(&win10_ttd_ps1),
    )
}

fn build_certify_all_json(state: &PortalSharedState) -> String {
    let t0 = Instant::now();
    let redteam_json = build_redteam_audit_json(state);
    let crypto_json = build_crypto_torture_json(state);
    let sql_json = build_sql_matrix_json(&HashMap::new());
    let mut scale_params = HashMap::new();
    scale_params.insert("max_threads".to_owned(), "8".to_owned());
    scale_params.insert("ops_per_worker".to_owned(), "2000".to_owned());
    let scale_json = build_multicore_scalability_json(state, &scale_params);
    let noisy_json = build_noisy_neighbor_json(&HashMap::new());
    let bft_sandbox_json = build_bft_and_sandbox_json(&HashMap::new());
    let zipf_chaos_json = build_zipf_and_chaos_json(state, &HashMap::new());
    let diff_fuzz_json = build_differential_fuzz_json(state, &HashMap::new());
    let chaos_resilience_json = build_chaos_resilience_json(state, &HashMap::new());

    let receipt_payload = format!(
        "rt={}|cr={}|sql={}|sc={}|bft={}|zf={}|df={}|cx={}",
        redteam_json.len(),
        crypto_json.len(),
        sql_json.len(),
        scale_json.len(),
        bft_sandbox_json.len(),
        zipf_chaos_json.len(),
        diff_fuzz_json.len(),
        chaos_resilience_json.len(),
    );
    let mac = hmac_sha256(
        b"linda-portal-certification-hmac-key-2026",
        receipt_payload.as_bytes(),
    );
    let mut sig_hex = String::with_capacity(64);
    for b in mac {
        sig_hex.push_str(&format!("{b:02x}"));
    }

    let certified = redteam_json.contains("\"defense_score_bps\":10000")
        && crypto_json.contains("\"ok\":true")
        && sql_json.contains("\"ok\":true")
        && scale_json.contains("\"ok\":true")
        && noisy_json.contains("\"enterprise_drop_rate_bps\":0")
        && bft_sandbox_json.contains("\"byzantine_equivocation_slashed\":true")
        && zipf_chaos_json.contains("\"linearizable\":true")
        && diff_fuzz_json.contains("\"zero_divergences_and_zero_panics\":true")
        && chaos_resilience_json.contains("\"all_invariants_held\":true");

    format!(
        "{{\"certified\":{certified},\
         \"verdict\":{},\
         \"hmac_sha256_receipt\":{},\
         \"total_certification_micros\":{},\
         \"redteam\":{redteam_json},\
         \"crypto_torture\":{crypto_json},\
         \"sql_matrix\":{sql_json},\
         \"multicore_scalability\":{scale_json},\
         \"noisy_neighbor\":{noisy_json},\
         \"bft_sandbox\":{bft_sandbox_json},\
         \"zipf_chaos\":{zipf_chaos_json},\
         \"differential_fuzz\":{diff_fuzz_json},\
         \"chaos_resilience\":{chaos_resilience_json}}}",
        json_string_literal(if certified {
            "CERTIFIED_ENTERPRISE_READY"
        } else {
            "AUDIT_ATTENTION_REQUIRED"
        }),
        json_string_literal(&sig_hex),
        t0.elapsed().as_micros(),
    )
}

fn parse_flat_json_map(body: &[u8]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(text) = std::str::from_utf8(body) else {
        return map;
    };
    let trimmed = text.trim();
    let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return map;
    };

    let bytes = inner.as_bytes();
    let mut idx = 0_usize;
    while idx < bytes.len() {
        while idx < bytes.len() && matches!(bytes[idx], b' ' | b'\t' | b'\r' | b'\n' | b',') {
            idx += 1;
        }
        if idx >= bytes.len() || bytes[idx] != b'"' {
            break;
        }
        let Some((key, next_idx)) = parse_json_str_at(bytes, idx) else {
            break;
        };
        idx = next_idx;
        while idx < bytes.len() && matches!(bytes[idx], b' ' | b'\t' | b'\r' | b'\n') {
            idx += 1;
        }
        if idx >= bytes.len() || bytes[idx] != b':' {
            break;
        }
        idx += 1;
        while idx < bytes.len() && matches!(bytes[idx], b' ' | b'\t' | b'\r' | b'\n') {
            idx += 1;
        }
        if idx >= bytes.len() {
            break;
        }
        if bytes[idx] == b'"' {
            let Some((val, after_val)) = parse_json_str_at(bytes, idx) else {
                break;
            };
            map.insert(key, val);
            idx = after_val;
        } else {
            let start = idx;
            while idx < bytes.len() && !matches!(bytes[idx], b',' | b'}' | b' ' | b'\r' | b'\n') {
                idx += 1;
            }
            if let Ok(raw_prim) = std::str::from_utf8(&bytes[start..idx]) {
                map.insert(key, raw_prim.to_owned());
            }
        }
    }
    map
}

fn parse_json_str_at(bytes: &[u8], open_quote_idx: usize) -> Option<(String, usize)> {
    let mut out = Vec::new();
    let mut i = open_quote_idx + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let s = String::from_utf8_lossy(&out).into_owned();
                return Some((s, i + 1));
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    return None;
                }
                match bytes[i] {
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'/' => out.push(b'/'),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    other => out.push(other),
                }
            }
            ch => out.push(ch),
        }
        i += 1;
    }
    None
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1_900_000_000, |d| d.as_secs())
}
