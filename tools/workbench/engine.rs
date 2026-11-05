//! Native Rust execution engine backing the Linda Deep Framework Workbench.
//! Links the real `linda-core`, `linda-starter-data`, `linda-starter-validation`,
//! and `linda-cli` modules so every browser experiment runs genuine compiled Rust.

#![allow(dead_code)]

// --- Real `linda-starter-validation` rules ---
#[path = "../../crates/starters/linda-starter-validation/src/rules.rs"]
pub mod rules;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationViolation {
    pub field: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationErrors {
    pub errors: Vec<ValidationViolation>,
}

impl ValidationErrors {
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

// --- Real `linda-starter-data` dialect & query builder ---
pub use linda_core::architecture::redact_connection_url;

#[path = "../../crates/starters/linda-starter-data/src/dialect.rs"]
pub mod dialect;

#[path = "../../crates/starters/linda-starter-data/src/query_builder.rs"]
pub mod query_builder;

#[path = "../../crates/starters/linda-starter-data/src/durable_inbox_acl_sql.rs"]
pub mod durable_inbox_acl_sql;

#[path = "../../crates/starters/linda-starter-data/src/scheduler_lock_oidc_sql.rs"]
pub mod scheduler_lock_oidc_sql;

#[path = "../../crates/starters/linda-starter-data/src/config_bus_dmn_sql.rs"]
pub mod config_bus_dmn_sql;

#[path = "../../crates/starters/linda-starter-data/src/identity_amqp_hal_sql.rs"]
pub mod identity_amqp_hal_sql;

#[path = "../../crates/starters/linda-starter-data/src/soap_fix_discovery_sql.rs"]
pub mod soap_fix_discovery_sql;

#[path = "../../crates/starters/linda-starter-data/src/iot_edi_pqc_sql.rs"]
pub mod iot_edi_pqc_sql;

#[path = "../../crates/starters/linda-starter-data/src/aviation_medical_uds_sql.rs"]
pub mod aviation_medical_uds_sql;
#[path = "../../crates/starters/linda-starter-data/src/avionics_supplychain_oran_sql.rs"]
pub mod avionics_supplychain_oran_sql;
#[path = "../../crates/starters/linda-starter-data/src/bft_sandbox_chaos_sql.rs"]
pub mod bft_sandbox_chaos_sql;
#[path = "../../crates/starters/linda-starter-data/src/dicom_building_experiment_sql.rs"]
pub mod dicom_building_experiment_sql;
#[path = "../../crates/starters/linda-starter-data/src/fuzz_metamorphic_torture_sql.rs"]
pub mod fuzz_metamorphic_torture_sql;
#[path = "../../crates/starters/linda-starter-data/src/industrial_wallet_aviation_sql.rs"]
pub mod industrial_wallet_aviation_sql;
#[path = "../../crates/starters/linda-starter-data/src/lakehouse_regtech_mls_sql.rs"]
pub mod lakehouse_regtech_mls_sql;
#[path = "../../crates/starters/linda-starter-data/src/media_broadcast_jmap_sql.rs"]
pub mod media_broadcast_jmap_sql;
#[path = "../../crates/starters/linda-starter-data/src/netsec_cxl_dora_sql.rs"]
pub mod netsec_cxl_dora_sql;
#[path = "../../crates/starters/linda-starter-data/src/nuclear_seismic_uwb_sql.rs"]
pub mod nuclear_seismic_uwb_sql;
#[path = "../../crates/starters/linda-starter-data/src/payments_attestation_grid_sql.rs"]
pub mod payments_attestation_grid_sql;
#[path = "../../crates/starters/linda-starter-data/src/quic_lineage_gnss_sql.rs"]
pub mod quic_lineage_gnss_sql;
#[path = "../../crates/starters/linda-starter-data/src/rail_quantum_otn_sql.rs"]
pub mod rail_quantum_otn_sql;
#[path = "../../crates/starters/linda-starter-data/src/resilience_fault_injection_sql.rs"]
pub mod resilience_fault_injection_sql;
#[path = "../../crates/starters/linda-starter-data/src/robotics_hft_mpc_sql.rs"]
pub mod robotics_hft_mpc_sql;
#[path = "../../crates/starters/linda-starter-data/src/scada_genomics_dnssec_sql.rs"]
pub mod scada_genomics_dnssec_sql;
#[path = "../../crates/starters/linda-starter-data/src/security_scale_audit_sql.rs"]
pub mod security_scale_audit_sql;
#[path = "../../crates/starters/linda-starter-data/src/space_subsea_logistics_sql.rs"]
pub mod space_subsea_logistics_sql;
#[path = "../../crates/starters/linda-starter-data/src/telco_spatial_zk_sql.rs"]
pub mod telco_spatial_zk_sql;
#[path = "../../crates/starters/linda-starter-data/src/webrtc_bmc_fab_sql.rs"]
pub mod webrtc_bmc_fab_sql;

// --- Real `linda-cli` generators, auditor & migration engine ---
#[path = "../../crates/linda-cli/src/ai_gateway_gen.rs"]
mod ai_gateway_gen;
#[path = "../../crates/linda-cli/src/argocd_gitops_gen.rs"]
mod argocd_gitops_gen;
#[path = "../../crates/linda-cli/src/asyncapi_gen.rs"]
mod asyncapi_gen;
#[path = "../../crates/linda-cli/src/audit.rs"]
mod audit;
#[path = "../../crates/linda-cli/src/aviation_medical_uds_gen.rs"]
mod aviation_medical_uds_gen;
#[path = "../../crates/linda-cli/src/avionics_supplychain_oran_gen.rs"]
mod avionics_supplychain_oran_gen;
#[path = "../../crates/linda-cli/src/bench_gen.rs"]
mod bench_gen;
#[path = "../../crates/linda-cli/src/bft_sandbox_chaos_gen.rs"]
mod bft_sandbox_chaos_gen;
#[path = "../../crates/linda-cli/src/bitemporal_audit_gen.rs"]
mod bitemporal_audit_gen;
#[path = "../../crates/linda-cli/src/cell_shuffle_shard_gen.rs"]
mod cell_shuffle_shard_gen;
#[path = "../../crates/linda-cli/src/chaos_gen.rs"]
mod chaos_gen;
#[path = "../../crates/linda-cli/src/ci_gen.rs"]
mod ci_gen;
#[path = "../../crates/linda-cli/src/cilium_gen.rs"]
mod cilium_gen;
#[path = "../../crates/linda-cli/src/clean_scaffold.rs"]
mod clean_scaffold;
#[path = "../../crates/linda-cli/src/codegen.rs"]
mod codegen;
#[path = "../../crates/linda-cli/src/config.rs"]
mod config;
#[path = "../../crates/linda-cli/src/config_rsocket_dmn_gen.rs"]
mod config_rsocket_dmn_gen;
#[path = "../../crates/linda-cli/src/contract_verifier_gen.rs"]
mod contract_verifier_gen;
#[path = "../../crates/linda-cli/src/dicom_building_experiment_gen.rs"]
mod dicom_building_experiment_gen;
#[path = "../../crates/linda-cli/src/doctor.rs"]
mod doctor;
#[path = "../../crates/linda-cli/src/dragonfly_p2p_oci_gen.rs"]
mod dragonfly_p2p_oci_gen;
#[path = "../../crates/linda-cli/src/durable_workflow_gen.rs"]
mod durable_workflow_gen;
#[path = "../../crates/linda-cli/src/envoy_xdp_dataplane_gen.rs"]
mod envoy_xdp_dataplane_gen;
#[path = "../../crates/linda-cli/src/error.rs"]
mod error;
#[path = "../../crates/linda-cli/src/falco_tetragon_gen.rs"]
mod falco_tetragon_gen;
#[path = "../../crates/linda-cli/src/ffi_gen.rs"]
mod ffi_gen;
#[path = "../../crates/linda-cli/src/fuzz_metamorphic_torture_gen.rs"]
mod fuzz_metamorphic_torture_gen;
#[path = "../../crates/linda-cli/src/gateway_gen.rs"]
mod gateway_gen;
#[path = "../../crates/linda-cli/src/graphql_gen.rs"]
mod graphql_gen;
#[path = "../../crates/linda-cli/src/helm_gen.rs"]
mod helm_gen;
#[path = "../../crates/linda-cli/src/identity_amqp_hal_gen.rs"]
mod identity_amqp_hal_gen;
#[path = "../../crates/linda-cli/src/industrial_wallet_aviation_gen.rs"]
mod industrial_wallet_aviation_gen;
#[path = "../../crates/linda-cli/src/infra_gen.rs"]
mod infra_gen;
#[path = "../../crates/linda-cli/src/iot_edi_pqc_gen.rs"]
mod iot_edi_pqc_gen;
#[path = "../../crates/linda-cli/src/k8s_gen.rs"]
mod k8s_gen;
#[path = "../../crates/linda-cli/src/karpenter_vpa_gen.rs"]
mod karpenter_vpa_gen;
#[path = "../../crates/linda-cli/src/keda_gen.rs"]
mod keda_gen;
#[path = "../../crates/linda-cli/src/kyverno_opa_gen.rs"]
mod kyverno_opa_gen;
#[path = "../../crates/linda-cli/src/lakehouse_regtech_mls_gen.rs"]
mod lakehouse_regtech_mls_gen;
#[path = "../../crates/linda-cli/src/media_broadcast_jmap_gen.rs"]
mod media_broadcast_jmap_gen;
#[path = "../../crates/linda-cli/src/mesh_gen.rs"]
mod mesh_gen;
#[path = "../../crates/linda-cli/src/migration.rs"]
mod migration;
#[path = "../../crates/linda-cli/src/netsec_cxl_dora_gen.rs"]
mod netsec_cxl_dora_gen;
#[path = "../../crates/linda-cli/src/nuclear_seismic_uwb_gen.rs"]
mod nuclear_seismic_uwb_gen;
#[path = "../../crates/linda-cli/src/obs_gen.rs"]
mod obs_gen;
#[path = "../../crates/linda-cli/src/openapi_gen.rs"]
mod openapi_gen;
#[path = "../../crates/linda-cli/src/otelcol_gen.rs"]
mod otelcol_gen;
#[path = "../../crates/linda-cli/src/payments_attestation_grid_gen.rs"]
mod payments_attestation_grid_gen;
#[path = "../../crates/linda-cli/src/pitr_gen.rs"]
mod pitr_gen;
#[path = "../../crates/linda-cli/src/project.rs"]
mod project;
#[path = "../../crates/linda-cli/src/proto_gen.rs"]
mod proto_gen;
#[path = "../../crates/linda-cli/src/qr.rs"]
mod qr;
#[path = "../../crates/linda-cli/src/quic_lineage_gnss_gen.rs"]
mod quic_lineage_gnss_gen;
#[path = "../../crates/linda-cli/src/rail_quantum_otn_gen.rs"]
mod rail_quantum_otn_gen;
#[path = "../../crates/linda-cli/src/resilience_gen.rs"]
mod resilience_gen;
#[path = "../../crates/linda-cli/src/robotics_hft_mpc_gen.rs"]
mod robotics_hft_mpc_gen;
#[path = "../../crates/linda-cli/src/rollout_gen.rs"]
mod rollout_gen;
#[path = "../../crates/linda-cli/src/sbom_gen.rs"]
mod sbom_gen;
#[path = "../../crates/linda-cli/src/scada_genomics_dnssec_gen.rs"]
mod scada_genomics_dnssec_gen;
#[path = "../../crates/linda-cli/src/sdk_gen.rs"]
mod sdk_gen;
#[path = "../../crates/linda-cli/src/security_scale_audit_gen.rs"]
mod security_scale_audit_gen;
#[path = "../../crates/linda-cli/src/shedlock_federation_gen.rs"]
mod shedlock_federation_gen;
#[path = "../../crates/linda-cli/src/soap_fix_discovery_gen.rs"]
mod soap_fix_discovery_gen;
#[path = "../../crates/linda-cli/src/space_subsea_logistics_gen.rs"]
mod space_subsea_logistics_gen;
#[path = "../../crates/linda-cli/src/spiffe_spire_gen.rs"]
mod spiffe_spire_gen;
#[path = "../../crates/linda-cli/src/spring_migrator_gen.rs"]
mod spring_migrator_gen;
#[path = "../../crates/linda-cli/src/telco_spatial_zk_gen.rs"]
mod telco_spatial_zk_gen;
#[path = "../../crates/linda-cli/src/terraform_gen.rs"]
mod terraform_gen;
#[path = "../../crates/linda-cli/src/wasm_plugin_gen.rs"]
mod wasm_plugin_gen;
#[path = "../../crates/linda-cli/src/webrtc_bmc_fab_gen.rs"]
mod webrtc_bmc_fab_gen;
#[path = "../../crates/linda-cli/src/winget_gen.rs"]
mod winget_gen;

use std::collections::HashMap;
use std::io::Read;

fn json_str(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn parse_kv_stdin() -> HashMap<String, String> {
    let mut raw = String::new();
    let _ = std::io::stdin().read_to_string(&mut raw);
    let mut map = HashMap::new();
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let decoded = v
                .replace("\\n", "\n")
                .replace("\\r", "\r")
                .replace("\\\\", "\\");
            map.insert(k.trim().to_owned(), decoded);
        }
    }
    map
}

fn handle_pii_audit(params: &HashMap<String, String>) -> String {
    use linda_core::architecture::redact_connection_url;
    use linda_core::pii_redaction::{
        mask_email, mask_iban, mask_payment_card, mask_phone, redact_sensitive_json_fields,
        BlindIndexHasher,
    };

    let sample_json = params
        .get("json_payload")
        .map(String::as_str)
        .unwrap_or(r#"{"user":"sergio","password":null,"token":true,"secret":["k1","k2"],"card_number":"4111111111114242"}"#);
    let email = params
        .get("email")
        .map(String::as_str)
        .unwrap_or("sergio.arquitecto@linda.dev");
    let phone = params
        .get("phone")
        .map(String::as_str)
        .unwrap_or("+34 612 345 678");
    let iban = params
        .get("iban")
        .map(String::as_str)
        .unwrap_or("ES91 2100 0418 4502 0005 1332");
    let card = params
        .get("card")
        .map(String::as_str)
        .unwrap_or("4111 1111 1111 4242");
    let db_url = params
        .get("db_url")
        .map(String::as_str)
        .unwrap_or("postgres://linda_admin:S3cr3t_2026!@db.internal:5432/petclinic");
    let domain_code = params
        .get("domain_code")
        .map(String::as_str)
        .unwrap_or("pub struct Invoice {\n    pub id: u64,\n    pub total_cents: i64,\n}\n");

    let scrubbed_json = redact_sensitive_json_fields(sample_json);
    let blind_token = BlindIndexHasher::new("v2", "linda-workbench-blind-index-key-2026")
        .map(|h| h.compute_blind_index("customers.email", email))
        .unwrap_or_else(|e| e.to_string());

    let temp_dir = tempfile::tempdir().expect("tempdir");
    let root = temp_dir.path();
    let _ = std::fs::create_dir_all(root.join("src/domain"));
    let _ = std::fs::create_dir_all(root.join("src/application"));
    let _ = std::fs::create_dir_all(root.join("src/infrastructure"));
    let _ = std::fs::create_dir_all(root.join("src/presentation"));
    let _ = std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"audit-probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    let _ = std::fs::write(root.join("src/domain/mod.rs"), domain_code);
    let _ = std::fs::write(
        root.join("src/application/mod.rs"),
        "pub fn execute() -> Result<u32, &'static str> { Ok(1) }\n",
    );
    let _ = std::fs::write(
        root.join("src/infrastructure/mod.rs"),
        "pub struct SqlAdapter;\n",
    );
    let _ = std::fs::write(
        root.join("src/presentation/mod.rs"),
        "pub struct RestController;\n",
    );

    let (audit_passed, audit_errors, audit_warnings, audit_report_json) =
        match audit::audit_project(root) {
            Ok(rep) => (
                rep.passed(true),
                rep.error_count(),
                rep.warning_count(),
                rep.render_json(),
            ),
            Err(err) => (
                false,
                1,
                0,
                format!("{{\"error\":{}}}", json_str(&err.to_string())),
            ),
        };

    format!(
        "{{\"ok\":true,\"scrubbed_json\":{},\"masked_email\":{},\"masked_phone\":{},\"masked_iban\":{},\"masked_card\":{},\"redacted_db_url\":{},\"blind_index_token\":{},\"audit_passed\":{},\"audit_errors\":{},\"audit_warnings\":{},\"audit_report\":{}}}",
        json_str(&scrubbed_json),
        json_str(&mask_email(email)),
        json_str(&mask_phone(phone)),
        json_str(&mask_iban(iban)),
        json_str(&mask_payment_card(card)),
        json_str(&redact_connection_url(db_url)),
        json_str(&blind_token),
        audit_passed,
        audit_errors,
        audit_warnings,
        audit_report_json
    )
}

fn handle_rag_ai(params: &HashMap<String, String>) -> String {
    use linda_core::agentic_rag_pipeline::{
        PromptInjectionFirewall, PromptThreatVerdict, RagContextAssembler, ScoredCandidatePassage,
        SemanticSentenceChunker, TokenCostBudgetLedger,
    };
    use linda_core::bm25_rrf_hybrid::{Bm25InvertedIndex, ReciprocalRankFusion};

    let query = params
        .get("query")
        .map(String::as_str)
        .unwrap_or("arquitectura limpia Windows 10 IOCP y sesiones distribuidas");
    let doc_corpus = params.get("corpus").map(String::as_str).unwrap_or(
        "Linda Framework aplica Clean Architecture estricta en cuatro capas SOLID sin dependencias inversas. \
         En Windows 10 optimiza E/S asíncrona con IOCP, Named Pipes seguros, SCM, ETW y temporizadores de alta resolución. \
         El almacén BoundedSessionVault protege contra fijación de sesión rotando el identificador al elevar privilegios. \
         El motor SQL soporta SQLite, PostgreSQL, MySQL, MariaDB, SQL Server MSSQL y Oracle con consultas parametrizadas.",
    );
    let tenant_id = params
        .get("tenant_id")
        .map(String::as_str)
        .unwrap_or("tenant-extremadura");
    let max_tokens = params
        .get("max_tokens")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000)
        .max(100);
    let mmr_lambda_bps = params
        .get("mmr_lambda_bps")
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(6_500)
        .min(10_000);

    let firewall = PromptInjectionFirewall::default();
    let verdict = firewall.inspect(query);
    let (safe_prompt, threat_label) = match verdict {
        PromptThreatVerdict::Clean => (true, "CLEAN".to_owned()),
        PromptThreatVerdict::Blocked { rule_id, risk_bps } => {
            (false, format!("BLOCKED:{rule_id}:risk_bps={risk_bps}"))
        }
    };

    let chunker = SemanticSentenceChunker::new(220, 32).expect("valid chunker");
    let chunks = chunker.chunk_document(doc_corpus);

    let bm25 = Bm25InvertedIndex::new(1.2, 0.75).expect("bm25");
    for (idx, chunk) in chunks.iter().enumerate() {
        let _ = bm25.upsert_document(format!("chunk-{}", idx + 1), &chunk.text);
    }
    let lexical_hits = bm25.search(query, 6);
    let lexical_ids: Vec<String> = lexical_hits.iter().map(|h| h.doc_id.clone()).collect();
    let mut dense_scored: Vec<(String, usize)> = chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let overlap = query
                .split_whitespace()
                .filter(|w| c.text.to_lowercase().contains(&w.to_lowercase()))
                .count();
            (format!("chunk-{}", i + 1), overlap)
        })
        .collect();
    dense_scored.sort_by(|a, b| b.1.cmp(&a.1));
    let dense_ids: Vec<String> = dense_scored.into_iter().map(|(id, _)| id).collect();

    let rrf = ReciprocalRankFusion::new(60).expect("rrf");
    let fused = rrf.fuse_weighted_lists(
        &[(lexical_ids.as_slice(), 1.0), (dense_ids.as_slice(), 0.8)],
        5,
    );

    let candidates: Vec<ScoredCandidatePassage> = fused
        .iter()
        .filter_map(|hit| {
            let idx = hit
                .doc_id
                .strip_prefix("chunk-")
                .and_then(|n| n.parse::<usize>().ok())?
                .checked_sub(1)?;
            let chunk = chunks.get(idx)?;
            let rel_bps = ((hit.rrf_score * 300_000.0).round() as u64).clamp(100, 10_000) as u16;
            Some(ScoredCandidatePassage {
                doc_id: hit.doc_id.clone(),
                relevance_bps: rel_bps,
                estimated_tokens: (chunk.text.len() / 4).max(4),
                text: chunk.text.clone(),
            })
        })
        .collect();

    let mmr_selected = RagContextAssembler::select_mmr_passages(&candidates, mmr_lambda_bps, 512);

    let ledger = TokenCostBudgetLedger::new(max_tokens, 5_000_000);
    let est_tokens = ((query.len() + doc_corpus.len()) as u64 / 4).max(16);
    let debit_ok = ledger
        .try_debit(tenant_id, est_tokens, est_tokens * 2)
        .is_ok();
    let snap = ledger.snapshot(tenant_id);

    let mut passages_json = String::from("[");
    for (i, p) in mmr_selected.iter().enumerate() {
        if i > 0 {
            passages_json.push(',');
        }
        passages_json.push_str(&format!(
            "{{\"id\":{},\"relevance_bps\":{},\"estimated_tokens\":{},\"text\":{}}}",
            json_str(&p.doc_id),
            p.relevance_bps,
            p.estimated_tokens,
            json_str(&p.text)
        ));
    }
    passages_json.push(']');

    format!(
        "{{\"ok\":true,\"prompt_safe\":{},\"firewall_verdict\":{},\"chunk_count\":{},\"bm25_hits\":{},\"mmr_lambda_bps\":{},\"selected_passages\":{},\"budget_debit_ok\":{},\"tokens_used\":{},\"tokens_remaining\":{}}}",
        safe_prompt,
        json_str(&threat_label),
        chunks.len(),
        lexical_hits.len(),
        mmr_lambda_bps,
        passages_json,
        debit_ok,
        snap.used_tokens,
        snap.remaining_tokens()
    )
}

fn handle_session_fsm_rebac(params: &HashMap<String, String>) -> String {
    use linda_core::cedar_rebac::{ObjectRef, RelationTuple, SubjectSpec, ZanzibarRebacEngine};
    use linda_core::distributed_session_vault::{BoundedSessionVault, SessionConcurrencyPolicy};
    use linda_core::typed_state_machine::{
        FsmRuntimeLimits, FsmTransitionRule, GuardedStateMachine,
    };

    let principal = params
        .get("principal")
        .map(String::as_str)
        .unwrap_or("dra.elena.garcia");
    let fingerprint = params
        .get("fingerprint")
        .map(String::as_str)
        .unwrap_or("fp_win10_edge_sha256_9a8b7c6d");
    let attacker_fp = "fp_hijacker_spoof_00000000";

    let vault =
        BoundedSessionVault::new(1024, 2, 1800, 43200, SessionConcurrencyPolicy::EvictOldest)
            .expect("session vault");
    let issued = vault
        .issue_session(principal, "sess_initial_001", fingerprint, 1_000)
        .expect("issue session");
    let rotated = vault
        .rotate_on_privilege_change(&issued.session_id, "sess_rotated_admin_002", 1_025)
        .expect("rotate session");
    let old_token_rejected = vault
        .validate_and_touch(&issued.session_id, fingerprint, 1_030)
        .is_err();
    let hijack_rejected = vault
        .validate_and_touch(&rotated.session_id, attacker_fp, 1_030)
        .is_err();
    let valid_touch = vault
        .validate_and_touch(&rotated.session_id, fingerprint, 1_030)
        .is_ok();

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    enum OrderState {
        Created,
        Paid,
        Shipped,
        Delivered,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    enum OrderEvent {
        CapturePayment,
        DispatchCarrier,
        ConfirmDelivery,
    }

    let limits = FsmRuntimeLimits::new(64).expect("fsm limits");
    let rules = vec![
        FsmTransitionRule::unguarded(
            OrderState::Created,
            OrderEvent::CapturePayment,
            OrderState::Paid,
        ),
        FsmTransitionRule::unguarded(
            OrderState::Paid,
            OrderEvent::DispatchCarrier,
            OrderState::Shipped,
        ),
        FsmTransitionRule::unguarded(
            OrderState::Shipped,
            OrderEvent::ConfirmDelivery,
            OrderState::Delivered,
        ),
    ];
    let fsm = GuardedStateMachine::build_verified(
        OrderState::Created,
        [
            OrderState::Created,
            OrderState::Paid,
            OrderState::Shipped,
            OrderState::Delivered,
        ],
        [OrderState::Delivered],
        rules,
        limits,
    )
    .expect("verified fsm");
    let diag = fsm.analyze_graph();
    let mut inst = fsm.new_instance();
    let mut unit_ctx = ();
    fsm.fire_event(&mut inst, 0, OrderEvent::CapturePayment, &mut unit_ctx)
        .expect("pay");
    fsm.fire_event(&mut inst, 1, OrderEvent::DispatchCarrier, &mut unit_ctx)
        .expect("ship");
    fsm.fire_event(&mut inst, 2, OrderEvent::ConfirmDelivery, &mut unit_ctx)
        .expect("deliver");

    let rebac = ZanzibarRebacEngine::new(12).expect("rebac");
    let doc = ObjectRef::new("medical_record", "visit-2026-991").expect("obj");
    let zookie = rebac.write_tuple(RelationTuple {
        object: doc.clone(),
        relation: "attending_vet".to_owned(),
        subject: SubjectSpec::Principal(principal.to_owned()),
    });
    let allowed_vet = rebac
        .check_permission(&doc, "attending_vet", principal, Some(zookie))
        .unwrap_or(false);
    let denied_guest = rebac
        .check_permission(&doc, "attending_vet", "anonymous-guest", Some(zookie))
        .unwrap_or(false);

    format!(
        "{{\"ok\":true,\"principal\":{},\"initial_session_id\":{},\"rotated_session_id\":{},\"rotation_generation\":{},\"replay_old_token_blocked\":{},\"fingerprint_hijack_blocked\":{},\"rotated_session_valid\":{},\"fsm_state\":{},\"fsm_version\":{},\"fsm_terminal\":{},\"fsm_dead_end_states\":{},\"fsm_digest_hex\":{},\"rebac_zookie\":{},\"rebac_principal_allowed\":{},\"rebac_guest_denied\":{}}}",
        json_str(principal),
        json_str(&issued.session_id),
        json_str(&rotated.session_id),
        rotated.rotation_generation,
        old_token_rejected,
        hijack_rejected,
        valid_touch,
        json_str(&format!("{:?}", inst.current_state())),
        inst.version(),
        fsm.is_terminal(inst.current_state()),
        diag.unmarked_dead_ends.len(),
        json_str(&format!("0x{:016x}", inst.last_digest_fnv1a64())),
        zookie,
        allowed_vet,
        !denied_guest
    )
}

fn handle_resilience_crypto_win10(params: &HashMap<String, String>) -> String {
    use linda_core::aead_envelope_kms::EnvelopeKmsVault;
    use linda_core::architecture::ExecutionContext;
    use linda_core::feature_flags::{FeatureFlag, FeatureFlagRegistry, RolloutRule};
    use linda_core::resilience::{
        CircuitBreaker, CircuitBreakerConfig, RateLimitDecision, TokenBucketRateLimiter,
    };
    use linda_core::shamir_secret_sharing::ShamirThresholdVault;
    use linda_core::ssi_serializable::SsiConflictManager;
    use linda_core::windows_ipc::{
        LocalIpcEndpoint, Windows10CpuSetEcoQosPlan, Windows10HighResWaitableTimerPlan,
    };
    use linda_core::wtinylfu_cache::WTinyLfuCache;
    use std::time::Duration;

    let pipe_name = params
        .get("pipe_name")
        .map(String::as_str)
        .unwrap_or("linda-petclinic-ipc");
    let secret_text = params
        .get("secret_text")
        .map(String::as_str)
        .unwrap_or("ClaveMaestra-Linda-AES256-2026");
    let rollout_bps = params
        .get("rollout_bps")
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(5_000)
        .min(10_000);

    // 1. CircuitBreaker + TokenBucket + W-TinyLFU
    let cb = CircuitBreaker::new(
        "payments-gateway",
        CircuitBreakerConfig {
            failure_threshold: 2,
            open_cooldown: Duration::from_secs(30),
            half_open_success_threshold: 1,
        },
    );
    let _: Result<(), _> = cb.call(|| Err::<(), &'static str>("timeout-1"));
    let _: Result<(), _> = cb.call(|| Err::<(), &'static str>("timeout-2"));
    let cb_snap = cb.snapshot();

    let limiter = TokenBucketRateLimiter::new(5, 50.0);
    let rl_allowed = matches!(limiter.try_acquire(3), RateLimitDecision::Allowed { .. });
    let rl_throttled = matches!(limiter.try_acquire(4), RateLimitDecision::Throttled { .. });

    let cache = WTinyLfuCache::new(64).expect("wtinylfu");
    cache.put("owner:1", "Carlos Mendoza".to_owned());
    let _ = cache.get("owner:1");
    let _ = cache.get("owner:missing");
    let cache_stats = cache.stats();

    // 2. FeatureFlag deterministic rollout
    let registry = FeatureFlagRegistry::new();
    let rule = RolloutRule::percentage_bps("ai-triage-v2", rollout_bps).expect("rule");
    registry.register(FeatureFlag::new("ai-triage-v2", rule).expect("flag"));
    let mut enabled_subjects = 0usize;
    for idx in 1..=20 {
        let ctx = ExecutionContext::new(format!("req-{idx}")).with_actor(format!("user-{idx}"));
        if registry.is_enabled("ai-triage-v2", &ctx) {
            enabled_subjects += 1;
        }
    }

    // 3. Shamir (3-of-5 GF(256)) + Envelope KMS rotation + SSI Write-Skew serialization
    let shamir = ShamirThresholdVault::new(3, 5).expect("shamir 3-of-5");
    let shares = shamir
        .split_secret(secret_text.as_bytes(), &[0x42; 32])
        .expect("split secret");
    let recovered = shamir
        .reconstruct_secret(&shares[1..4])
        .expect("reconstruct from 3 shares");
    let shamir_verified = recovered == secret_text.as_bytes();

    let kms = EnvelopeKmsVault::new(1, [0x11; 32]).expect("kms v1");
    let sealed_v1 = kms
        .seal_envelope(b"aad:linda-workbench", secret_text.as_bytes())
        .expect("seal v1");
    kms.rotate_kek(2, [0x99; 32]).expect("rotate kek v2");
    let rewrapped_v2 = kms
        .rewrap_envelope_dek(b"aad:linda-workbench", &sealed_v1)
        .expect("rewrap to v2");
    let opened_v2 = kms
        .open_envelope(b"aad:linda-workbench", &rewrapped_v2)
        .expect("open v2");
    let kms_verified = opened_v2 == secret_text.as_bytes();

    let ssi = SsiConflictManager::new(64).expect("ssi");
    let (tx1, _) = ssi.begin_tx().expect("tx1");
    let (tx2, _) = ssi.begin_tx().expect("tx2");
    ssi.record_read(tx1, "doctor:oncall:1").expect("r1");
    ssi.record_read(tx2, "doctor:oncall:2").expect("r2");
    ssi.record_write(tx1, "doctor:oncall:2").expect("w1");
    ssi.record_write(tx2, "doctor:oncall:1").expect("w2");
    let tx1_committed = ssi.commit_tx(tx1).is_ok();
    let tx2_write_skew_aborted = ssi.commit_tx(tx2).is_err();

    // 4. Windows 10 Native IPC & Kernel Plans
    let ipc_result = match LocalIpcEndpoint::new(pipe_name) {
        Ok(ep) => (true, ep.windows_named_pipe_path(), String::new()),
        Err(err) => (false, String::new(), err.to_string()),
    };
    let hires_timer =
        Windows10HighResWaitableTimerPlan::new("linda-slo-tick", 500, 100, "Pro Audio")
            .expect("win10 hires timer");
    let eco_qos = Windows10CpuSetEcoQosPlan::new(
        "linda-hybrid-cores",
        &[0x100, 0x101, 0x102, 0x103],
        &[0x104, 0x105, 0x106, 0x107],
    )
    .expect("win10 ecoqos");

    format!(
        "{{\"ok\":true,\"circuit_state\":{},\"circuit_failures\":{},\"rate_limiter_allowed_burst\":{},\"rate_limiter_throttled_excess\":{},\"wtinylfu_hits\":{},\"wtinylfu_misses\":{},\"feature_flag_rollout_bps\":{},\"feature_flag_enabled_out_of_20\":{},\"shamir_3of5_verified\":{},\"kms_rotated_kek_version\":{},\"kms_envelope_verified\":{},\"ssi_tx1_committed\":{},\"ssi_write_skew_aborted\":{},\"win10_ipc_valid\":{},\"win10_named_pipe\":{},\"win10_ipc_error\":{},\"win10_timer_due_100ns\":{},\"win10_ecoqos_foreground_cores\":{},\"win10_ecoqos_background_cores\":{}}}",
        json_str(&format!("{:?}", cb_snap.state)),
        cb_snap.consecutive_failures,
        rl_allowed,
        rl_throttled,
        cache_stats.hits,
        cache_stats.misses,
        rollout_bps,
        enabled_subjects,
        shamir_verified,
        rewrapped_v2.kek_version,
        kms_verified,
        tx1_committed,
        tx2_write_skew_aborted,
        ipc_result.0,
        json_str(&ipc_result.1),
        json_str(&ipc_result.2),
        hires_timer.relative_due_time_100ns(),
        eco_qos.foreground_cpu_set_ids().len(),
        eco_qos.background_eco_cpu_set_ids().len()
    )
}

fn handle_sql_lab(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use query_builder::{QueryBuilder, SortDirection, SqlValue};

    let engine_raw = params
        .get("engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let table = params.get("table").map(String::as_str).unwrap_or("pets");
    let filter_col = params
        .get("filter_column")
        .map(String::as_str)
        .unwrap_or("species");
    let filter_val = params
        .get("filter_value")
        .map(String::as_str)
        .unwrap_or("canine");
    let limit = params
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(25)
        .clamp(1, 500);
    let template_raw = params
        .get("template")
        .map(String::as_str)
        .unwrap_or("distributed-sessions");

    let dialect = match engine_raw.trim().to_ascii_lowercase().as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" | "sqlserver" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };

    let db_backend = match dialect {
        SqlDialect::Sqlite => project::DatabaseBackend::Sqlite,
        SqlDialect::Postgres => project::DatabaseBackend::Postgres,
        SqlDialect::MySql => project::DatabaseBackend::MySql,
        SqlDialect::MariaDb => project::DatabaseBackend::MariaDb,
        SqlDialect::Mssql => project::DatabaseBackend::Mssql,
        SqlDialect::Oracle => project::DatabaseBackend::Oracle,
    };

    let select_res = QueryBuilder::select(dialect, table)
        .columns(["id", "name", filter_col, "created_at"])
        .where_eq(filter_col, SqlValue::Text(filter_val.to_owned()))
        .order_by("id", SortDirection::Asc)
        .paginate(0, limit)
        .build();

    let upsert_res = QueryBuilder::upsert(dialect, table, "id")
        .value("id", SqlValue::Int64(42))
        .value("name", SqlValue::Text("Luna".to_owned()))
        .value(filter_col, SqlValue::Text(filter_val.to_owned()))
        .build();

    let ddl_res = migration::MigrationTemplate::parse(template_raw)
        .map(|tmpl| migration::render_migration_template(tmpl, db_backend));

    match (select_res, upsert_res, ddl_res) {
        (Ok(sel), Ok(ups), Ok(ddl)) => format!(
            "{{\"ok\":true,\"dialect\":{},\"select_sql\":{},\"select_param_count\":{},\"upsert_sql\":{},\"upsert_param_count\":{},\"template\":{},\"migration_ddl\":{}}}",
            json_str(&format!("{dialect:?}")),
            json_str(&sel.sql),
            sel.params.len(),
            json_str(&ups.sql),
            ups.params.len(),
            json_str(template_raw),
            json_str(&ddl)
        ),
        (Err(e), _, _) => format!(
            "{{\"ok\":false,\"stage\":\"select\",\"error\":{}}}",
            json_str(&e.to_string())
        ),
        (_, Err(e), _) => format!(
            "{{\"ok\":false,\"stage\":\"upsert\",\"error\":{}}}",
            json_str(&e.to_string())
        ),
        (_, _, Err(e)) => format!(
            "{{\"ok\":false,\"stage\":\"migration_template\",\"error\":{}}}",
            json_str(&e.to_string())
        ),
    }
}

fn handle_validate(params: &HashMap<String, String>) -> String {
    use rules::{EmailValue, LengthValue, RequiredValue, SlugValue, UrlValue, UuidValue};

    let username = params.get("username").cloned().unwrap_or_default();
    let email = params.get("email").cloned().unwrap_or_default();
    let website = params.get("website").cloned().unwrap_or_default();
    let slug = params.get("slug").cloned().unwrap_or_default();
    let tenant_uuid = params.get("tenant_uuid").cloned().unwrap_or_default();
    let age_raw = params
        .get("age")
        .cloned()
        .unwrap_or_else(|| "25".to_owned());

    let mut violations: Vec<ValidationViolation> = Vec::new();

    if !username.is_present() {
        violations.push(ValidationViolation {
            field: "username".to_owned(),
            code: "required".to_owned(),
            message: "El campo `username` es obligatorio".to_owned(),
        });
    }
    if let Some(len) = username.validation_length() {
        if !(3..=32).contains(&len) {
            violations.push(ValidationViolation {
                field: "username".to_owned(),
                code: "length".to_owned(),
                message: "La longitud de `username` debe estar entre 3 y 32 caracteres Unicode"
                    .to_owned(),
            });
        }
    }
    if !email.has_valid_email_shape() {
        violations.push(ValidationViolation {
            field: "email".to_owned(),
            code: "email".to_owned(),
            message: "Formato de correo electrónico inválido".to_owned(),
        });
    }
    if !website.is_empty() && !website.has_valid_url_shape() {
        violations.push(ValidationViolation {
            field: "website".to_owned(),
            code: "url".to_owned(),
            message: "Debe ser una URL HTTP/HTTPS válida con host e IPv4/IPv6/puerto válidos"
                .to_owned(),
        });
    }
    if !slug.has_valid_slug_shape() {
        violations.push(ValidationViolation {
            field: "slug".to_owned(),
            code: "slug".to_owned(),
            message: "Debe cumplir formato kebab-case ASCII (`^[a-z0-9]+(-[a-z0-9]+)*$`)"
                .to_owned(),
        });
    }
    if !tenant_uuid.has_valid_uuid_shape() {
        violations.push(ValidationViolation {
            field: "tenant_uuid".to_owned(),
            code: "uuid".to_owned(),
            message: "Debe ser un UUID canónico 8-4-4-4-12 hexadecimal".to_owned(),
        });
    }
    match age_raw.trim().parse::<i64>() {
        Ok(age) if (18..=120).contains(&age) => {}
        _ => violations.push(ValidationViolation {
            field: "age".to_owned(),
            code: "range".to_owned(),
            message: "El valor numérico de `age` debe estar en el rango 18..=120".to_owned(),
        }),
    }

    if violations.is_empty() {
        return format!(
            "{{\"ok\":true,\"status\":200,\"content_type\":\"application/json\",\"validated\":{{\"username\":{},\"email\":{},\"website\":{},\"slug\":{},\"tenant_uuid\":{}}}}}",
            json_str(&username),
            json_str(&email),
            json_str(&website),
            json_str(&slug),
            json_str(&tenant_uuid)
        );
    }

    let mut errs_json = String::from("[");
    for (i, v) in violations.iter().enumerate() {
        if i > 0 {
            errs_json.push(',');
        }
        errs_json.push_str(&format!(
            "{{\"field\":{},\"code\":{},\"message\":{}}}",
            json_str(&v.field),
            json_str(&v.code),
            json_str(&v.message)
        ));
    }
    errs_json.push(']');

    format!(
        "{{\"ok\":false,\"status\":422,\"content_type\":\"application/problem+json\",\"problem_details\":{{\"type\":\"about:blank\",\"title\":\"Unprocessable Content\",\"status\":422,\"detail\":\"La solicitud contiene errores de validación\",\"instance\":\"/api/workbench/validate\",\"domain_error_code\":\"validation.failed\",\"errors\":{errs_json}}}}}"
    )
}

fn handle_sdk_gen(params: &HashMap<String, String>) -> String {
    let target = params
        .get("target")
        .map(String::as_str)
        .unwrap_or("typescript");
    let base_url = params
        .get("base_url")
        .map(String::as_str)
        .unwrap_or("https://api.linda.internal");
    let controller_src = params.get("controller_src").map(String::as_str).unwrap_or(
        "use linda::web::{controller, get, post};\n\n\
         #[controller(\"/api/v1/appointments\")]\n\
         impl AppointmentController {\n\
             #[get(\"\")]\n\
             async fn list_appointments(&self) {}\n\n\
             #[post(\"\")]\n\
             async fn schedule_appointment(&self) {}\n\n\
             #[get(\"/{appointment_id}\")]\n\
             async fn get_appointment_by_id(&self) {}\n\
         }\n",
    );

    let temp_dir = tempfile::tempdir().expect("tempdir");
    let root = temp_dir.path();
    let _ = std::fs::create_dir_all(root.join("src/presentation"));
    let _ = std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"workbench-sdk-demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    let _ = std::fs::write(
        root.join("src/presentation/appointments_controller.rs"),
        controller_src,
    );

    let res = sdk_gen::generate_sdk(&[
        "--target".to_owned(),
        target.to_owned(),
        "--base-url".to_owned(),
        base_url.to_owned(),
        "--path".to_owned(),
        root.to_string_lossy().into_owned(),
        "--force".to_owned(),
    ]);

    if let Err(err) = res {
        return format!("{{\"ok\":false,\"error\":{}}}", json_str(&err.to_string()));
    }

    let sdk_dir = root.join("sdk");
    let mut files: Vec<(String, String)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&sdk_dir) {
        for entry in entries.flatten() {
            if let Ok(content) = std::fs::read_to_string(entry.path()) {
                let name = entry.file_name().to_string_lossy().into_owned();
                files.push((name, content));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut files_json = String::from("[");
    for (idx, (name, code)) in files.iter().enumerate() {
        if idx > 0 {
            files_json.push(',');
        }
        files_json.push_str(&format!(
            "{{\"filename\":{},\"lines\":{},\"bytes\":{},\"code\":{}}}",
            json_str(name),
            code.lines().count(),
            code.len(),
            json_str(code)
        ));
    }
    files_json.push(']');

    format!(
        "{{\"ok\":true,\"target\":{},\"file_count\":{},\"files\":{}}}",
        json_str(target),
        files.len(),
        files_json
    )
}

fn handle_modulith_gateway_bitemporal(params: &HashMap<String, String>) -> String {
    use linda_core::bitemporal_audit_ledger::{BitemporalLedger, BITEMPORAL_OPEN_END_SECS};
    use linda_core::modulith_event_publication::{
        ModuleBoundaryGraph, TransactionalEventPublicationRegistry,
    };
    use linda_core::reactive_gateway_filter::{
        CompiledApiGateway, GatewayInboundRequest, GatewayRouteSpec,
    };
    use linda_core::windows_ipc::Windows10PerCoreSocketShardingPlan;
    use std::collections::BTreeMap;

    let inject_cycle = params
        .get("inject_cycle")
        .map(|s| s.trim() == "true" || s.trim() == "1")
        .unwrap_or(false);
    let sticky_key = params
        .get("sticky_key")
        .map(String::as_str)
        .unwrap_or("tenant-extremadura-01");
    let canary_bps = params
        .get("canary_weight_bps")
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(2_500)
        .min(10_000);
    let request_path = params
        .get("request_path")
        .map(String::as_str)
        .unwrap_or("/api/v1/orders/ord-2026/confirm");
    let rss_cores = params
        .get("rss_cores")
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(8)
        .clamp(1, 256);

    // 1. Modulith bounded-context DAG + visibility verification
    let mut graph = ModuleBoundaryGraph::new();
    let _ = graph.declare_module("checkout", ["orders", "payments"]);
    let _ = graph.declare_module("orders", ["inventory"]);
    let _ = graph.declare_module("payments", ["ledger"]);
    if inject_cycle {
        let _ = graph.declare_module("inventory", ["checkout"]);
    }
    let forbidden_edge_blocked = graph
        .assert_dependency_allowed("ledger", "checkout")
        .is_err();
    let (acyclic_ok, modulith_verdict, topo_json) = match graph.verify_acyclic() {
        Ok(rep) => {
            let items: Vec<String> = rep.topological_order.iter().map(|s| json_str(s)).collect();
            (
                true,
                format!(
                    "DAG ACÍCLICO ({} módulos, {} aristas explícitas)",
                    rep.module_count, rep.allowed_edge_count
                ),
                format!("[{}]", items.join(",")),
            )
        }
        Err(err) => (false, err.to_string(), "[]".to_owned()),
    };

    // 2. Transactional Event Publication Registry
    let mut reg =
        TransactionalEventPublicationRegistry::new(512, 30).expect("publication registry");
    let pub_ok = reg
        .register_publication(
            "pub-ord-001",
            "orders",
            "billing.InvoiceProjectionListener",
            "orders.OrderConfirmed.v1",
            br#"{"orderId":"ord-2026","amountMinor":14900}"#,
            1_700_000_000,
        )
        .expect("pub 1");
    let _ = reg
        .register_publication(
            "pub-ord-002",
            "orders",
            "shipping.DispatchListener",
            "orders.OrderConfirmed.v1",
            br#"{"orderId":"ord-2026","warehouse":"CC-01"}"#,
            1_700_000_000,
        )
        .expect("pub 2");
    let _ = reg.mark_completed("pub-ord-001", 1_700_000_004);
    let stalled = reg.claim_stalled_publications(1_700_000_040);
    let (incomplete_cnt, completed_cnt) = reg.status_counts();

    // 3. Zero-Regex Compiled API Gateway + Canary Splitter
    let mut gw = CompiledApiGateway::new(32).expect("gateway");
    let _ = gw.register_route(GatewayRouteSpec {
        route_id: "orders-enterprise-v2".to_owned(),
        host_equals: None,
        allowed_methods: vec!["GET".to_owned(), "POST".to_owned()],
        path_prefix: "/api/v1/orders".to_owned(),
        required_headers: BTreeMap::new(),
        strip_prefix_segments: 2,
        rewrite_prefix: "/internal".to_owned(),
        primary_upstream: "orders-stable:8080".to_owned(),
        canary_upstream: Some("orders-canary:8080".to_owned()),
        canary_weight_bps: canary_bps,
    });
    let gw_decision = gw.evaluate(&GatewayInboundRequest {
        method: "POST",
        host: "api.linda.internal",
        path: request_path,
        sticky_routing_key: sticky_key,
        headers: &[],
    });

    let (gw_matched, selected_upstream, is_canary, bucket_bps, forwarded_path) = match gw_decision {
        Some(d) => (
            true,
            d.selected_upstream,
            d.is_canary,
            d.canary_bucket_bps,
            d.forwarded_path,
        ),
        None => (
            false,
            "NONE (blocked/unmatched)".to_owned(),
            false,
            0,
            String::new(),
        ),
    };

    // 4. Bi-Temporal 2D (`valid_time` + `tx_time`) Ledger
    let mut ledger = BitemporalLedger::<String>::new(128).expect("bitemporal ledger");
    let _ = ledger.record_fact(
        "poliza-extremadura-99",
        1_000,
        BITEMPORAL_OPEN_END_SECS,
        100,
        "tarificador-v1",
        "prima_anual=500_EUR".to_owned(),
    );
    let _ = ledger.record_fact(
        "poliza-extremadura-99",
        1_500,
        BITEMPORAL_OPEN_END_SECS,
        200,
        "auditor-cumplimiento",
        "prima_anual=425_EUR_bonificada".to_owned(),
    );
    let belief_before_amendment = ledger
        .query_as_of("poliza-extremadura-99", 1_600, 150)
        .map(|r| r.value.clone())
        .unwrap_or_default();
    let belief_after_amendment = ledger
        .query_as_of("poliza-extremadura-99", 1_600, 250)
        .map(|r| r.value.clone())
        .unwrap_or_default();
    let preserved_historical_slice = ledger
        .query_as_of("poliza-extremadura-99", 1_200, 250)
        .map(|r| r.value.clone())
        .unwrap_or_default();

    // 5. Windows 10 Winsock2 SIO_CPU_AFFINITY (0x98000015) Socket Sharding
    let win10_plan =
        Windows10PerCoreSocketShardingPlan::new("linda-gateway-listener", 8443, rss_cores, 256)
            .expect("win10 sharding plan");

    format!(
        "{{\"ok\":true,\"modulith_acyclic\":{},\"modulith_verdict\":{},\"forbidden_edge_blocked\":{},\"topological_order\":{},\"publication_digest_fnv1a64\":{},\"publications_completed\":{},\"publications_incomplete\":{},\"stalled_reclaimed\":{},\"gateway_matched\":{},\"selected_upstream\":{},\"is_canary\":{},\"canary_bucket_bps\":{},\"forwarded_path\":{},\"bitemporal_total_revisions\":{},\"as_of_valid1600_tx150\":{},\"as_of_valid1600_tx250\":{},\"as_of_valid1200_tx250\":{},\"win10_sio_cpu_affinity_ps1\":{},\"win10_winsock2_c_snippet\":{}}}",
        acyclic_ok,
        json_str(&modulith_verdict),
        forbidden_edge_blocked,
        topo_json,
        json_str(&format!("0x{:016x}", pub_ok.payload_digest_fnv1a64)),
        completed_cnt,
        incomplete_cnt,
        stalled.len(),
        gw_matched,
        json_str(&selected_upstream),
        is_canary,
        bucket_bps,
        json_str(&forwarded_path),
        ledger.total_revisions(),
        json_str(&belief_before_amendment),
        json_str(&belief_after_amendment),
        json_str(&preserved_historical_slice),
        json_str(&win10_plan.render_windows10_powershell_rss_sharding_script()),
        json_str(&win10_plan.render_winsock2_sio_cpu_affinity_c_snippet()),
    )
}

fn collect_scaffold_files(
    base: &std::path::Path,
    dir: &std::path::Path,
    out: &mut Vec<(String, String)>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_scaffold_files(base, &p, out);
        } else if let Ok(content) = std::fs::read_to_string(&p) {
            if let Ok(rel) = p.strip_prefix(base) {
                out.push((rel.to_string_lossy().replace('\\', "/"), content));
            }
        }
    }
}

fn handle_initializr_preview(params: &HashMap<String, String>) -> String {
    let raw_name = params
        .get("name")
        .map(String::as_str)
        .unwrap_or("clinica-extremadura");
    let arch = params
        .get("architecture")
        .map(String::as_str)
        .unwrap_or("clean");
    let db = params.get("db").map(String::as_str).unwrap_or("postgres");
    let with_dbeaver = params
        .get("with_dbeaver")
        .map(|s| s.trim() == "true" || s.trim() == "1")
        .unwrap_or(true);
    let with_agents = params
        .get("with_agents")
        .map(|s| s.trim() == "true" || s.trim() == "1")
        .unwrap_or(true);

    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let dest = tmp.path().join(raw_name);
    let mut args = vec![
        raw_name.to_owned(),
        "--architecture".to_owned(),
        arch.to_owned(),
        "--db".to_owned(),
        db.to_owned(),
        "--with-env".to_owned(),
        "--path".to_owned(),
        dest.to_string_lossy().into_owned(),
    ];
    if with_dbeaver {
        args.push("--dbeaver".to_owned());
    }
    if with_agents {
        args.push("--agents".to_owned());
    }

    if let Err(err) = project::create_project_command(&args) {
        return format!("{{\"ok\":false,\"error\":{}}}", json_str(&err.to_string()));
    }

    let mut files = Vec::new();
    collect_scaffold_files(&dest, &dest, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut files_json = String::from("[");
    for (idx, (rel_path, content)) in files.iter().enumerate() {
        if idx > 0 {
            files_json.push(',');
        }
        files_json.push_str(&format!(
            "{{\"path\":{},\"lines\":{},\"code\":{}}}",
            json_str(rel_path),
            content.lines().count(),
            json_str(content)
        ));
    }
    files_json.push(']');

    format!(
        "{{\"ok\":true,\"project_name\":{},\"architecture\":{},\"db\":{},\"file_count\":{},\"files\":{}}}",
        json_str(raw_name),
        json_str(arch),
        json_str(db),
        files.len(),
        files_json
    )
}

fn handle_stream_workflow_acl(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use durable_inbox_acl_sql::{
        DurableWorkflowInboxAndAclSqlCatalog, PersistedJournalStepRow,
        DEFAULT_DURABLE_JOURNAL_TABLE,
    };
    use linda_core::acl_bitmask_vault::{
        AccessControlEntry, ObjectAclEngine, ObjectIdentity, SecurityIdentity, TransitKeyRing,
        ACL_PERM_DELETE, ACL_PERM_READ, ACL_PERM_WRITE,
    };
    use linda_core::durable_workflow_timer::{
        DurableExecutionJournal, InboxDedupVerdict, StepExecutionMode,
        TransactionalInboxDeduplicator,
    };
    use linda_core::event_stream_binder::{EventStreamBinderPort, PartitionedStreamBroker};
    use linda_core::windows_ipc::Windows10NamedPipeSddlSecurityPlan;

    let partition_key = params
        .get("partition_key")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("order-extremadura-2026");
    let partitions = params
        .get("partitions")
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(8)
        .clamp(2, 64);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let pipe_leaf = params
        .get("pipe_leaf")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("linda-workflow-ipc");
    let inject_nondeterminism = params
        .get("inject_nondeterminism")
        .map(|s| s.trim() == "true" || s.trim() == "1")
        .unwrap_or(false);

    // 1. Partitioned Stream Broker + Cooperative-Sticky Rebalance + DLQ
    let mut broker = PartitionedStreamBroker::new();
    if let Err(e) = broker.create_topic("orders.events.v1", partitions, 2, 128) {
        return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string()));
    }
    let (assigned_part, assigned_offset) = match broker.publish(
        "orders.events.v1",
        partition_key,
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
        1,
        br#"{"orderId":"ord-2026","amountCents":14900}"#.to_vec(),
    ) {
        Ok(v) => v,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    if let Err(e) = broker.rebalance_cooperative_sticky(
        "orders.events.v1",
        "billing-cg",
        &["worker-a".to_owned(), "worker-b".to_owned()],
    ) {
        return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string()));
    }
    let expanded_plan = match broker.rebalance_cooperative_sticky(
        "orders.events.v1",
        "billing-cg",
        &[
            "worker-a".to_owned(),
            "worker-b".to_owned(),
            "worker-c".to_owned(),
        ],
    ) {
        Ok(p) => p,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let retained_sticky = expanded_plan.retained_partitions;

    // 2. Durable Workflow Replay + Transactional Inbox Deduplicator
    let mut inbox = match TransactionalInboxDeduplicator::new(256, 60_000) {
        Ok(i) => i,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let first_inbox = inbox
        .check_and_record("msg-2026-01", b"charge=14900", 1_000)
        .ok();
    let dup_inbox = inbox
        .check_and_record("msg-2026-01", b"charge=14900", 1_250)
        .ok();
    let inbox_dedup_blocked = matches!(
        first_inbox,
        Some(InboxDedupVerdict::AcceptFirstDelivery { .. })
    ) && matches!(
        dup_inbox,
        Some(InboxDedupVerdict::SkipDuplicateDelivery { .. })
    );

    let mut journal = match DurableExecutionJournal::new("wf-order-2026", 128) {
        Ok(j) => j,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let mut side_effect_calls = 0usize;
    let _ = journal.record_or_replay_side_effect("charge_card", 1_000, || {
        side_effect_calls += 1;
        "tx_auth_ok_991".to_owned()
    });
    let _ = journal.await_persistent_timer("cooldown_30s", 30_000, 1_500);

    journal.rewind_for_replay();
    let replay_step_name = if inject_nondeterminism {
        "mutated_illegal_step"
    } else {
        "charge_card"
    };
    let replay_result = journal.record_or_replay_side_effect(replay_step_name, 32_000, || {
        side_effect_calls += 1;
        "SHOULD_NEVER_EXECUTE".to_owned()
    });
    let (replay_deterministic, replay_output, replay_error) = match replay_result {
        Ok(StepExecutionMode::ReplayedFromJournal(out)) => (true, out, String::new()),
        Ok(StepExecutionMode::NewlyRecorded(out)) => (false, out, String::new()),
        Err(err) => (false, String::new(), err.to_string()),
    };

    // 3. Object Bitmask ACL Inheritance + Vault Transit Key Rotation & Rewrap
    let mut acl = ObjectAclEngine::new();
    let folder = match ObjectIdentity::new("folder", "dept-cardiology") {
        Ok(o) => o,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let record = match ObjectIdentity::new("clinical_record", "rec-2026-88") {
        Ok(o) => o,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let owner_sid = SecurityIdentity::Principal("admin".to_owned());
    let doctor_role = SecurityIdentity::GrantedRole("ROLE_DOCTOR".to_owned());
    let _ = acl.register_object(folder.clone(), owner_sid.clone(), None, true);
    let _ = acl.append_ace(
        &folder,
        AccessControlEntry {
            sid: doctor_role.clone(),
            mask: ACL_PERM_READ | ACL_PERM_WRITE | ACL_PERM_DELETE,
            granting: true,
            audit_on_match: true,
        },
    );
    let _ = acl.register_object(record.clone(), owner_sid, Some(folder), true);
    let _ = acl.append_ace(
        &record,
        AccessControlEntry {
            sid: doctor_role.clone(),
            mask: ACL_PERM_DELETE,
            granting: false,
            audit_on_match: true,
        },
    );

    let doctor_rw_allowed = acl
        .evaluate_permission(
            &record,
            std::slice::from_ref(&doctor_role),
            ACL_PERM_READ | ACL_PERM_WRITE,
        )
        .map(|d| d.allowed)
        .unwrap_or(false);
    let doctor_delete_denied = acl
        .evaluate_permission(&record, std::slice::from_ref(&doctor_role), ACL_PERM_DELETE)
        .map(|d| !d.allowed)
        .unwrap_or(false);

    let mut transit = match TransitKeyRing::new("clinical-pii-key", &[0x42u8; 32]) {
        Ok(t) => t,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let token_v1 = match transit.encrypt(b"NHC-ES-99887766", b"tenant:extremadura") {
        Ok(tk) => tk,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = transit.rotate_key(&[0x99u8; 32]);
    let token_v2 = match transit.rewrap_to_latest(&token_v1, b"tenant:extremadura") {
        Ok(tk) => tk,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let decrypted_ok = transit
        .decrypt(&token_v2, b"tenant:extremadura")
        .map(|pt| pt == b"NHC-ES-99887766")
        .unwrap_or(false);

    // 4. 6-Dialect Durable SQL + Windows 10 Named Pipe SDDL Security Plan
    let dialect = match sql_engine.trim().to_ascii_lowercase().as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" | "sqlserver" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let insert_sql = DurableWorkflowInboxAndAclSqlCatalog::build_insert_journal_step(
        dialect,
        DEFAULT_DURABLE_JOURNAL_TABLE,
        &PersistedJournalStepRow {
            workflow_id: "wf-order-2026".to_owned(),
            step_seq: 0,
            entry_kind: "side_effect".to_owned(),
            step_name: "charge_card".to_owned(),
            output_or_timer_json: "tx_auth_ok_991".to_owned(),
            wake_at_ms: None,
            recorded_at_ms: 1_000,
        },
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (pipe_valid, pipe_path, pipe_sddl, pipe_ps1, pipe_err) =
        match Windows10NamedPipeSddlSecurityPlan::new(pipe_leaf, "svc_linda_wf", 16, true) {
            Ok(plan) => (
                true,
                format!("\\\\.\\pipe\\{}", plan.pipe_name()),
                plan.sddl_descriptor(),
                plan.render_windows10_powershell_pipe_sddl_script(),
                String::new(),
            ),
            Err(err) => (
                false,
                String::new(),
                String::new(),
                String::new(),
                err.to_string(),
            ),
        };

    format!(
        "{{\"ok\":true,\"assigned_partition\":{},\"assigned_offset\":{},\"sticky_retained_partitions\":{},\"inbox_dedup_blocked\":{},\"side_effect_invocations\":{},\"replay_deterministic\":{},\"replay_output\":{},\"replay_error\":{},\"acl_doctor_rw_allowed\":{},\"acl_doctor_delete_denied\":{},\"transit_rewrapped_prefix\":{},\"transit_decrypted_verified\":{},\"dialect_insert_journal_sql\":{},\"win10_pipe_valid\":{},\"win10_pipe_path\":{},\"win10_pipe_mode_hex\":\"0x00000008\",\"win10_client_sqos_hex\":\"0x00110000\",\"win10_pipe_sddl\":{},\"win10_pipe_ps1\":{},\"win10_pipe_error\":{}}}",
        assigned_part,
        assigned_offset,
        retained_sticky,
        inbox_dedup_blocked,
        side_effect_calls,
        replay_deterministic,
        json_str(&replay_output),
        json_str(&replay_error),
        doctor_rw_allowed,
        doctor_delete_denied,
        json_str(token_v2.split(':').take(2).collect::<Vec<_>>().join(":").as_str()),
        decrypted_ok,
        json_str(&insert_sql),
        pipe_valid,
        json_str(&pipe_path),
        json_str(&pipe_sddl),
        json_str(&pipe_ps1),
        json_str(&pipe_err)
    )
}

fn handle_scheduler_graphql_oidc(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::distributed_scheduler_lock::{
        DagWorkflowScheduler, DistributedTaskLockPort, FencedTaskLockManager, LockAcquireOutcome,
    };
    use linda_core::graphql_federation_dataloader::{
        BatchDataLoader, PersistedQueryVault, QueryComplexityFirewall,
    };
    use linda_core::oidc_jwk_federation::{JwkKeySetCache, OidcMultiIssuerVerifier};
    use linda_core::windows_ipc::Windows10WfpCalloutLoopbackIsolationPlan;
    use scheduler_lock_oidc_sql::{
        DistributedLockAndOidcJwkSqlCatalog, DEFAULT_SHEDLOCK_FENCED_TABLE,
    };

    let task_name = params
        .get("task_name")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("billing.nightly_settlement");
    let max_depth = params
        .get("max_depth")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(6)
        .clamp(1, 32);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let loopback_port = params
        .get("loopback_port")
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&p| p > 0)
        .unwrap_or(8443);
    let inject_attack = params
        .get("inject_graphql_attack")
        .map(|s| s == "true" || s == "1")
        .unwrap_or(false);
    let default_query = if inject_attack {
        "{ __schema { types { name fields { name type { name } } } } }"
    } else {
        params
            .get("graphql_query")
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("{ orders { id total customer { name tier } } }")
    };

    // 1. ShedLock Monotonic Fencing + DAG Parallel Wave Planner
    let mut locks = match FencedTaskLockManager::new(512) {
        Ok(m) => m,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let tok_a = match locks.try_acquire(task_name, "worker-eu-1", 1_000, 500, 5_000) {
        Ok(LockAcquireOutcome::Acquired { fencing_token, .. }) => fencing_token,
        _ => 0,
    };
    let tok_b = match locks.try_acquire(task_name, "worker-eu-2", 6_001, 500, 5_000) {
        Ok(LockAcquireOutcome::Acquired { fencing_token, .. }) => fencing_token,
        _ => 0,
    };
    let stale_fencing_blocked = locks.verify_fencing_token(task_name, tok_a, 6_005).is_err();
    let active_fencing_valid = locks.verify_fencing_token(task_name, tok_b, 6_005).is_ok();

    let mut dag = DagWorkflowScheduler::new();
    let _ = dag.register_job("extract_orders", &[]);
    let _ = dag.register_job("extract_payments", &[]);
    let _ = dag.register_job("reconcile_ledger", &["extract_orders", "extract_payments"]);
    let _ = dag.register_job("publish_audit", &["reconcile_ledger"]);
    let dag_waves = dag.plan_parallel_waves().map(|w| w.len()).unwrap_or(0);

    // 2. GraphQL Complexity/Introspection Firewall + APQ + N+1 BatchDataLoader
    let firewall = match QueryComplexityFirewall::new(max_depth, 6, 500, true) {
        Ok(f) => f,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let (graphql_allowed, observed_depth, estimated_cost, graphql_error) =
        match firewall.inspect(default_query) {
            Ok(rep) => (true, rep.max_depth, rep.computed_cost, String::new()),
            Err(err) => (false, 0, 0, err.to_string()),
        };

    let apq_sample = "{ orders { id } }";
    let apq_hash = PersistedQueryVault::compute_query_hash(apq_sample);
    let mut apq = match PersistedQueryVault::new(128, false) {
        Ok(v) => v,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let resolved_apq = apq.resolve_apq(Some(&apq_hash), Some(apq_sample)).is_ok()
        && apq.resolve_apq(Some(&apq_hash), None).is_ok();

    let mut loader = match BatchDataLoader::new(64) {
        Ok(l) => l,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let loaded = loader
        .load_many(&[101u64, 202, 101, 303], |unique_ids| {
            Ok(unique_ids
                .iter()
                .map(|&id| (id, format!("Order#{id}")))
                .collect())
        })
        .unwrap_or_default();
    let dataloader_batches = loader.batch_invocations();

    // 3. Multi-Issuer OIDC Zero-Downtime JWK Rotation + RFC 8693 Token Exchange
    let jwks = match JwkKeySetCache::new(
        "https://idp.linda.internal/eu",
        "kid-2026-q3",
        b"primary-secret-key-material-2026!!",
        15,
    ) {
        Ok(j) => j,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let mut oidc = match OidcMultiIssuerVerifier::new("api://linda-enterprise", 30, 3) {
        Ok(o) => o,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    oidc.register_issuer(jwks);
    oidc.allow_actor_service("svc:graphql-gateway");

    let initial_claims = linda_core::VerifiedOidcClaims {
        issuer: "https://idp.linda.internal/eu".to_owned(),
        subject: "user:sergio".to_owned(),
        audience: "api://linda-enterprise".to_owned(),
        expires_at_secs: 600,
        not_before_secs: 90,
        nonce: Some("nonce-caceres-1".to_owned()),
        actor_chain: Vec::new(),
    };
    let legacy_tok = oidc.mint_signed_token(&initial_claims).unwrap_or_default();

    // Rotate active JWK to kid-2026-q4 while preserving a 300s grace window for kid-2026-q3
    let mut rotated_jwks = match JwkKeySetCache::new(
        "https://idp.linda.internal/eu",
        "kid-2026-q3",
        b"primary-secret-key-material-2026!!",
        15,
    ) {
        Ok(j) => j,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = rotated_jwks.rotate_kid(
        "kid-2026-q4",
        b"rotated-secret-key-material-2026!!",
        100,
        300,
    );
    oidc.register_issuer(rotated_jwks);

    let rotated_grace_verified = oidc
        .verify_token(&legacy_tok, 120, Some("nonce-caceres-1"))
        .is_ok();
    let exchanged_tok = oidc
        .exchange_delegated_token(&legacy_tok, "svc:graphql-gateway", 120, 300)
        .unwrap_or_default();
    let delegated_actor = oidc
        .verify_token(&exchanged_tok, 130, None)
        .ok()
        .and_then(|c| c.actor_chain.last().cloned())
        .unwrap_or_default();

    // 4. 6-Dialect Conditional Takeover SQL + Windows 10 WFP Loopback Isolation
    let dialect = match sql_engine.trim().to_ascii_lowercase().as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" | "sqlserver" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let takeover_sql =
        DistributedLockAndOidcJwkSqlCatalog::build_conditional_takeover_expired_lock_query(
            dialect,
            DEFAULT_SHEDLOCK_FENCED_TABLE,
            task_name,
            "worker-eu-2",
            6_001,
            11_001,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (wfp_valid, wfp_c, wfp_ps1) = match Windows10WfpCalloutLoopbackIsolationPlan::new(
        "LindaZeroTrustLoopback",
        r"C:\Program Files\Linda\linda-gateway.exe",
        loopback_port,
        12,
    ) {
        Ok(plan) => (
            true,
            plan.render_win32_wfp_ale_appid_c_snippet(),
            plan.render_windows10_powershell_wfp_isolation_script(),
        ),
        Err(_) => (false, String::new(), String::new()),
    };

    format!(
        "{{\"ok\":true,\"initial_fencing_token\":{},\"takeover_fencing_token\":{},\"stale_fencing_blocked\":{},\"active_fencing_valid\":{},\"dag_parallel_waves\":{},\"graphql_allowed\":{},\"graphql_observed_depth\":{},\"graphql_estimated_cost\":{},\"graphql_error\":{},\"apq_query_hash\":{},\"apq_registered_and_resolved\":{},\"dataloader_keys_requested\":{},\"dataloader_sql_batches\":{},\"oidc_previous_kid_grace_verified\":{},\"rfc8693_delegated_actor\":{},\"dialect_fenced_takeover_sql\":{},\"win10_wfp_valid\":{},\"win10_wfp_layer\":\"FWPM_LAYER_ALE_AUTH_CONNECT_V4\",\"win10_wfp_permit_hex\":\"0x00001002\",\"win10_wfp_block_hex\":\"0x00001001\",\"win10_wfp_c_snippet\":{},\"win10_wfp_ps1\":{}}}",
        tok_a,
        tok_b,
        stale_fencing_blocked,
        active_fencing_valid,
        dag_waves,
        graphql_allowed,
        observed_depth,
        estimated_cost,
        json_str(&graphql_error),
        json_str(&apq_hash),
        resolved_apq,
        loaded.len(),
        dataloader_batches,
        rotated_grace_verified,
        json_str(&delegated_actor),
        json_str(&takeover_sql),
        wfp_valid,
        json_str(&wfp_c),
        json_str(&wfp_ps1)
    )
}

fn handle_config_rsocket_dmn(params: &HashMap<String, String>) -> String {
    use config_bus_dmn_sql::{ConfigEpochRsocketAndDmnSqlCatalog, DEFAULT_STOMP_ACK_JOURNAL_TABLE};
    use dialect::SqlDialect;
    use linda_core::config_bus_encryption::{
        AtomicEpochConfigBus, CipherPropertyResolver, ConfigSnapshotPort,
    };
    use linda_core::dmn_hit_policy_engine::{
        DmnDecisionTable, DmnFactValue, DmnHitPolicy, DmnRule, FeelCondition,
    };
    use linda_core::rsocket_stomp_broker::{
        RsocketInteractionModel, RsocketStreamMultiplexer, StompNackOutcome, StompTopicBroker,
    };
    use linda_core::windows_ipc::Windows10DpapiCngTpmSealPlan;
    use std::collections::BTreeMap;

    let prop_key = params
        .get("property_key")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("spring.datasource.password");
    let credit_score: i64 = params
        .get("credit_score")
        .and_then(|s| s.parse().ok())
        .unwrap_or(760);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let key_container = params
        .get("key_container")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("linda-cipher-master-v1");
    let inject_overlap = params
        .get("inject_dmn_overlap")
        .map(|s| s == "true" || s == "1")
        .unwrap_or(false);

    // 1. {cipher} Key-Ring Rotation + Cut-and-Paste Guard + MVCC Epoch Bus Rollback
    let mut resolver = match CipherPropertyResolver::new(1, b"win10-tpm-master-key-material-01", 8)
    {
        Ok(r) => r,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let sealed_v1 = resolver
        .seal_property(prop_key, "InitialVaultSecret#2026")
        .unwrap_or_default();
    let cut_and_paste_blocked = resolver
        .unseal_if_encrypted("evil.substituted.key", &sealed_v1)
        .is_err();
    let _ = resolver.rotate_key_version(2, b"win10-tpm-rotated-key-material-02");
    let sealed_v2 = resolver
        .seal_property(prop_key, "RotatedVaultSecret#2026")
        .unwrap_or_default();

    let mut init_props = BTreeMap::new();
    init_props.insert("db.host".to_owned(), "pg-caceres.linda.internal".to_owned());
    init_props.insert(
        "db.url".to_owned(),
        "postgres://${db.host}:${db.port:5432}/core".to_owned(),
    );
    init_props.insert(prop_key.to_owned(), sealed_v1);

    let mut bus = match AtomicEpochConfigBus::bootstrap(16, "git:init", init_props, &resolver) {
        Ok(b) => b,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let interpolated_url = bus
        .current_snapshot()
        .resolved_properties
        .get("db.url")
        .cloned()
        .unwrap_or_default();

    let mut patch = BTreeMap::new();
    patch.insert(prop_key.to_owned(), Some(sealed_v2));
    let diff = bus
        .publish_patch("git:key-rotation-v2", &patch, &resolver)
        .ok();
    let secret_redacted_in_diff = diff
        .as_ref()
        .and_then(|d| d.redacted_preview.get(prop_key))
        .map(|v| v == "****")
        .unwrap_or(false);
    let rollback_epoch = bus
        .rollback_to_epoch(1, "sre:instant-rollback", &resolver)
        .map(|d| d.new_epoch)
        .unwrap_or(0);
    let rolled_back_secret_ok = bus
        .current_snapshot()
        .resolved_properties
        .get(prop_key)
        .map(|v| v == "InitialVaultSecret#2026")
        .unwrap_or(false);

    // 2. RSocket v1.0 REQUEST_N + LEASE + STOMP 1.2 Wildcard DLQ Broker
    let mut mux = match RsocketStreamMultiplexer::new(true, 256, true) {
        Ok(m) => m,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let even_stream_parity_blocked = mux
        .open_interaction(
            2,
            "orders.stream",
            RsocketInteractionModel::RequestStream,
            2,
            100,
        )
        .is_err();
    mux.grant_lease(100, 10_000, 4);
    let _ = mux.open_interaction(
        1,
        "orders.stream",
        RsocketInteractionModel::RequestStream,
        2,
        120,
    );
    let _ = mux.emit_payload_frame(1, false);
    let _ = mux.emit_payload_frame(1, false);
    let backpressure_zero_credit_blocked = mux.emit_payload_frame(1, false).is_err();
    let replenished_credits = mux.request_n(1, 5).unwrap_or(0);
    let _ = mux.emit_payload_frame(1, true);
    let rsocket_reclaimed_zero_leaks = mux.active_stream_count() == 0;

    let mut stomp = match StompTopicBroker::new(256, 1) {
        Ok(s) => s,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = stomp.subscribe("sub-wildcard", "worker-es-1", "/topic/orders.*.settled");
    let _ = stomp.subscribe("sub-audit", "worker-audit", "/topic/orders.>");
    let deliveries = stomp
        .send("/topic/orders.es.settled", "{\"order_id\":901}")
        .unwrap_or_default();
    let stomp_matched_subscribers = deliveries.len();
    let stomp_dlq_destination = if let Some(first) = deliveries.first() {
        match stomp.nack(&first.ack_id) {
            Ok(StompNackOutcome::RoutedToDeadLetterQueue { dlq_destination }) => dlq_destination,
            _ => String::new(),
        }
    } else {
        String::new()
    };

    // 3. OMG DMN 1.4 Decision Table (`Unique` Hit Policy + Overlap Conflict Guard)
    let mut dmn = match DmnDecisionTable::new(
        "credit-underwriting",
        DmnHitPolicy::Unique,
        vec!["score".to_owned(), "country".to_owned(), "kyc".to_owned()],
    ) {
        Ok(t) => t,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = dmn.add_rule(DmnRule {
        rule_id: "R1-PRIME-EU".to_owned(),
        conditions: vec![
            FeelCondition::IntInterval {
                lower: Some((720, true)),
                upper: None,
            },
            FeelCondition::OneOfText(vec!["ES".to_owned(), "PT".to_owned(), "FR".to_owned()]),
            FeelCondition::BoolIs(true),
        ],
        output_label: "AUTO_APPROVE".to_owned(),
        numeric_output: 120,
        output_priority: 10,
    });
    let _ = dmn.add_rule(DmnRule {
        rule_id: "R2-REVIEW".to_owned(),
        conditions: vec![
            FeelCondition::IntInterval {
                lower: None,
                upper: Some((720, false)),
            },
            FeelCondition::Any,
            FeelCondition::BoolIs(true),
        ],
        output_label: "MANUAL_UNDERWRITING".to_owned(),
        numeric_output: 350,
        output_priority: 5,
    });
    if inject_overlap {
        let _ = dmn.add_rule(DmnRule {
            rule_id: "R3-OVERLAP-VIP".to_owned(),
            conditions: vec![
                FeelCondition::IntInterval {
                    lower: Some((700, true)),
                    upper: None,
                },
                FeelCondition::ExactText("ES".to_owned()),
                FeelCondition::Any,
            ],
            output_label: "CONFLICTING_VIP_APPROVE".to_owned(),
            numeric_output: 80,
            output_priority: 20,
        });
    }

    let mut facts = BTreeMap::new();
    facts.insert("score".to_owned(), DmnFactValue::Int(credit_score));
    facts.insert("country".to_owned(), DmnFactValue::Text("ES".to_owned()));
    facts.insert("kyc".to_owned(), DmnFactValue::Bool(true));

    let (dmn_valid, dmn_label, dmn_bps, dmn_error) = match dmn.evaluate(&facts) {
        Ok(res) => (
            true,
            res.selected_label,
            res.aggregated_numeric,
            String::new(),
        ),
        Err(err) => (false, String::new(), 0, err.to_string()),
    };

    // 4. 6-Dialect Overdue STOMP Scan SQL + Win10 DPAPI/CNG TPM 2.0 Sealing
    let dialect = match sql_engine.trim().to_ascii_lowercase().as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" | "sqlserver" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let stomp_sql = ConfigEpochRsocketAndDmnSqlCatalog::build_scan_overdue_stomp_acks_query(
        dialect,
        DEFAULT_STOMP_ACK_JOURNAL_TABLE,
        1_730_005_000,
        3,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (tpm_valid, tpm_provider, tpm_c, tpm_ps1) = match Windows10DpapiCngTpmSealPlan::new(
        key_container,
        "linda-caceres-tpm2-entropy-2026",
        true,
    ) {
        Ok(plan) => (
            true,
            plan.cng_provider_name().to_owned(),
            plan.render_win32_dpapi_cng_tpm_c_snippet(),
            plan.render_windows10_powershell_dpapi_tpm_script(),
        ),
        Err(err) => (false, String::new(), String::new(), err.to_string()),
    };

    format!(
        "{{\"ok\":true,\"cipher_cut_and_paste_blocked\":{},\"interpolated_db_url\":{},\"secret_redacted_in_diff\":{},\"mvcc_rollback_epoch\":{},\"rolled_back_secret_verified\":{},\"even_stream_parity_blocked\":{},\"backpressure_zero_credit_blocked\":{},\"rsocket_replenished_credits\":{},\"rsocket_reclaimed_zero_leaks\":{},\"stomp_matched_subscribers\":{},\"stomp_dlq_destination\":{},\"dmn_valid\":{},\"dmn_selected_label\":{},\"dmn_surcharge_bps\":{},\"dmn_error\":{},\"dialect_stomp_scan_sql\":{},\"win10_tpm_valid\":{},\"win10_cng_provider\":{},\"win10_dpapi_flags_hex\":\"0x00000005\",\"win10_dpapi_tpm_c_snippet\":{},\"win10_dpapi_tpm_ps1\":{}}}",
        cut_and_paste_blocked,
        json_str(&interpolated_url),
        secret_redacted_in_diff,
        rollback_epoch,
        rolled_back_secret_ok,
        even_stream_parity_blocked,
        backpressure_zero_credit_blocked,
        replenished_credits,
        rsocket_reclaimed_zero_leaks,
        stomp_matched_subscribers,
        json_str(&stomp_dlq_destination),
        dmn_valid,
        json_str(&dmn_label),
        dmn_bps,
        json_str(&dmn_error),
        json_str(&stomp_sql),
        tpm_valid,
        json_str(&tpm_provider),
        json_str(&tpm_c),
        json_str(&tpm_ps1)
    )
}

fn handle_identity_amqp_hateoas(params: &HashMap<String, String>) -> String {
    use crate::dialect::SqlDialect;
    use crate::identity_amqp_hal_sql::{
        DirectorySamlAndAmqpSqlCatalog, DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE,
    };
    use linda_core::amqp_quorum_dedup_broker::{
        AmqpExchangeKind, AmqpQuorumBroker, QuorumNackOutcome,
    };
    use linda_core::hal_hateoas_affordances::{HalAffordanceRule, HalResourceAssembler};
    use linda_core::ldap_saml_spnego_auth::{
        compute_saml_assertion_mac_hex, LdapSafeQueryBuilder, Saml2AssertionVerifier,
        SamlAssertionClaims, SpnegoServiceTicket, SpnegoTicketValidator,
    };
    use linda_core::windows_ipc::Windows10SspiKerberosSpnegoPlan;
    use std::collections::{BTreeMap, BTreeSet};

    let sam_account = params
        .get("sam_account")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("jdoe*)(uid=*");
    let order_state = params
        .get("order_state")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("PENDING");
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let inject_xsw = params
        .get("inject_saml_xsw")
        .map(|s| s == "true" || s == "1")
        .unwrap_or(false);

    // 1. RFC 4515/4514 Injection-Proof LDAP & AD 1.2.840.113556.1.4.1941 Filter
    let ldap = match LdapSafeQueryBuilder::new("DC=corp,DC=linda,DC=internal") {
        Ok(b) => b,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let ldap_filter = ldap
        .build_ad_nested_group_filter(
            sam_account,
            "CN=Domain Admins,OU=Security,DC=corp,DC=linda,DC=internal",
        )
        .unwrap_or_default();
    let ldap_injection_neutralized =
        !ldap_filter.contains("*)(uid=*") && ldap_filter.contains("1.2.840.113556.1.4.1941");

    // 2. SAML 2.0 XSW-Safe Verifier + Anti-Replay + SPNEGO EPA Ticket Validator
    let saml_secret = b"adfs-corp-enterprise-signing-key-2026";
    let mut saml = match Saml2AssertionVerifier::new(
        "https://adfs.corp.linda.internal/adfs/services/trust",
        "spn:linda-enterprise-api",
        "https://api.linda.internal/login/saml2/sso",
        saml_secret,
        60,
        512,
    ) {
        Ok(v) => v,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let signed_id = "_saml_assert_2026_881";
    let sig_hex = compute_saml_assertion_mac_hex(
        saml_secret,
        signed_id,
        "https://adfs.corp.linda.internal/adfs/services/trust",
        "alice@corp.linda.internal",
        "spn:linda-enterprise-api",
        "https://api.linda.internal/login/saml2/sso",
        1_730_000_300,
    );
    let claims = SamlAssertionClaims {
        assertion_id: if inject_xsw {
            "_wrapped_evil_id_999".to_owned()
        } else {
            signed_id.to_owned()
        },
        issuer_entity_id: "https://adfs.corp.linda.internal/adfs/services/trust".to_owned(),
        in_response_to: Some("_req_sso_44".to_owned()),
        subject_name_id: "alice@corp.linda.internal".to_owned(),
        audience: "spn:linda-enterprise-api".to_owned(),
        recipient_acs_url: "https://api.linda.internal/login/saml2/sso".to_owned(),
        not_before_epoch_s: 1_730_000_000,
        not_on_or_after_epoch_s: 1_730_000_300,
        groups: vec!["FINANCE_APPROVERS".to_owned()],
        signed_reference_assertion_id: signed_id.to_owned(),
        unsigned_sibling_assertions: if inject_xsw { 1 } else { 0 },
        idp_signature_hex: sig_hex,
    };

    let (saml_valid, saml_principal, saml_error, saml_replay_blocked) =
        match saml.verify_assertion(&claims, Some("_req_sso_44"), 1_730_000_100) {
            Ok(p) => {
                let replay_rejected = saml
                    .verify_assertion(&claims, Some("_req_sso_44"), 1_730_000_101)
                    .is_err();
                (true, p.subject_name_id, String::new(), replay_rejected)
            }
            Err(err) => (false, String::new(), err.to_string(), false),
        };

    let cbt_hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let spnego_epa_verified = SpnegoTicketValidator::new(
        "HTTP/api.linda.internal@CORP.LINDA.INTERNAL",
        3,
        Some(cbt_hex.to_owned()),
    )
    .and_then(|mut v| {
        v.validate_ticket(
            &SpnegoServiceTicket {
                authenticator_nonce: "nonce-2026-44".to_owned(),
                client_principal: "alice@CORP.LINDA.INTERNAL".to_owned(),
                target_spn: "HTTP/api.linda.internal@CORP.LINDA.INTERNAL".to_owned(),
                kvno: 4,
                channel_binding_token_hex: cbt_hex.to_owned(),
                expires_at_epoch_s: 1_730_003_600,
            },
            1_730_000_100,
        )
    })
    .is_ok();

    // 3. AMQP Quorum Queues (`x-delivery-count` Poison DLQ) + Publisher Confirms Watermark
    let mut amqp = match AmqpQuorumBroker::new(1, 2) {
        Ok(b) => b,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    amqp.declare_exchange("payments.topic", AmqpExchangeKind::Topic);
    amqp.declare_quorum_queue("q.sepa", "q.sepa.dlq");
    amqp.declare_quorum_queue("q.sepa.dlq", "");
    let _ = amqp.bind_queue(
        "payments.topic",
        "q.sepa",
        "sepa.*.settled",
        BTreeMap::new(),
    );

    let seq1 = amqp
        .publish(
            "payments.topic",
            "sepa.es.settled",
            BTreeMap::new(),
            "{\"iban\":\"ES91\"}",
        )
        .map(|(s, _)| s)
        .unwrap_or(0);
    // Max unconfirmed = 1 -> backpressure blocks 2nd unconfirmed publish until seq1 is ACKed!
    let amqp_backpressure_blocked = amqp
        .publish(
            "payments.topic",
            "sepa.es.settled",
            BTreeMap::new(),
            "{\"iban\":\"ES92\"}",
        )
        .is_err();
    let _ = amqp.confirm_publish(seq1, false);
    let seq2 = amqp
        .publish(
            "payments.topic",
            "sepa.pt.initiated",
            BTreeMap::new(),
            "{\"iban\":\"PT50\"}",
        )
        .map(|(s, _)| s)
        .unwrap_or(0);
    let _ = amqp.confirm_publish(seq2, false);
    let confirm_watermark = amqp.highest_contiguous_confirmed();

    if let Some(m1) = amqp.poll_quorum_queue("q.sepa") {
        let _ = amqp.nack_quorum_delivery("q.sepa", m1.delivery_tag);
    }
    let poison_dlq = if let Some(m2) = amqp.poll_quorum_queue("q.sepa") {
        match amqp.nack_quorum_delivery("q.sepa", m2.delivery_tag) {
            Ok(QuorumNackOutcome::DeadLettered { dlq_name, .. }) => dlq_name,
            _ => String::new(),
        }
    } else {
        String::new()
    };

    // 4. HAL + HAL-FORMS Security-Trimmed Affordances & RFC 8288 Link Header
    let mut hal = match HalResourceAssembler::new("https://api.linda.internal") {
        Ok(h) => h,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = hal.register_affordance(HalAffordanceRule {
        rel: "approve".to_owned(),
        http_method: "POST".to_owned(),
        path_template: "/api/v1/orders/{order_id}/approve".to_owned(),
        required_permission: "orders:approve".to_owned(),
        allowed_states: vec!["PENDING".to_owned()],
        required_properties: vec!["reason".to_owned()],
    });
    let mut vars = BTreeMap::new();
    vars.insert("order_id".to_owned(), "ord-2026-44".to_owned());
    let mut scopes = BTreeSet::new();
    scopes.insert("orders:approve".to_owned());
    let (hal_affordances_count, rfc8288_link) =
        match hal.assemble("/api/v1/orders/{order_id}", &vars, order_state, &scopes) {
            Ok(res) => (res.authorized_affordances.len(), res.rfc8288_link_header),
            Err(_) => (0, String::new()),
        };

    // 5. 6-Dialect AMQP Unconfirmed Scan SQL + Windows 10 SSPI Negotiate/EPA Plan
    let dialect = match sql_engine.trim().to_ascii_lowercase().as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" | "sqlserver" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let amqp_sql = DirectorySamlAndAmqpSqlCatalog::build_scan_unconfirmed_amqp_publishes_query(
        dialect,
        DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE,
        1_730_000_000_000,
        5,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (sspi_valid, sspi_c, sspi_ps1) = match Windows10SspiKerberosSpnegoPlan::new(
        "HTTP/api.linda.internal@CORP.LINDA.INTERNAL",
        true,
        16_384,
    ) {
        Ok(plan) => (
            true,
            plan.render_win32_sspi_spnego_c_snippet(),
            plan.render_windows10_powershell_sspi_epa_script(),
        ),
        Err(err) => (false, String::new(), err.to_string()),
    };

    format!(
        "{{\"ok\":true,\"ldap_escaped_filter\":{},\"ldap_injection_neutralized\":{},\"saml_valid\":{},\"saml_principal\":{},\"saml_error\":{},\"saml_replay_blocked\":{},\"spnego_epa_verified\":{},\"amqp_dedup_blocked\":{},\"amqp_confirm_watermark\":{},\"amqp_poison_dlq\":{},\"hal_affordances_count\":{},\"rfc8288_link_header\":{},\"dialect_amqp_scan_sql\":{},\"win10_sspi_valid\":{},\"win10_sspi_flags_hex\":\"0x0000000E\",\"win10_secbuffer_cbt\":14,\"win10_sspi_c_snippet\":{},\"win10_sspi_ps1\":{}}}",
        json_str(&ldap_filter),
        ldap_injection_neutralized,
        saml_valid,
        json_str(&saml_principal),
        json_str(&saml_error),
        saml_replay_blocked,
        spnego_epa_verified,
        amqp_backpressure_blocked,
        confirm_watermark,
        json_str(&poison_dlq),
        hal_affordances_count,
        json_str(&rfc8288_link),
        json_str(&amqp_sql),
        sspi_valid,
        json_str(&sspi_c),
        json_str(&sspi_ps1)
    )
}

fn handle_soap_fix_discovery(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::windows_ipc::Windows10CetAcgMitigationPlan;
    use linda_core::{
        compute_wsse_password_digest_hex, DiscoveryRegistryPolicy, FixFrameCodec, FixSessionEngine,
        FixSessionVerdict, Iso20022CreditLeg, Iso20022SettlementValidator, LeaseRegistrationSpec,
        LocalityAwareDiscoveryRegistry, LocalityTier, MtomAttachmentPart, SoapWsSecurityPolicy,
        SoapWsSecurityVerifier, WsSecurityHeaderEnvelope,
    };
    use soap_fix_discovery_sql::{
        SoapFixAndDiscoverySqlCatalog, DEFAULT_FIX_SESSION_JOURNAL_TABLE,
    };
    use std::collections::BTreeSet;

    let iban = params
        .get("iban")
        .map(String::as_str)
        .unwrap_or("DE89370400440532013000");
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let inject_xxe = params
        .get("inject_soap_xxe")
        .map(|s| s.trim() == "true" || s.trim() == "1")
        .unwrap_or(false);

    // 1. Zero-XXE SOAP 1.2 + OASIS WS-Security 1.1 PasswordDigest + W3C MTOM/XOP
    let mut trusted = BTreeSet::new();
    let thumb = "aa11bb22cc33dd44ee55ff6677889900aa11bb22cc33dd44ee55ff6677889900";
    trusted.insert(thumb.to_owned());
    let mut wsse = match SoapWsSecurityVerifier::new(SoapWsSecurityPolicy {
        clock_skew_secs: 60,
        nonce_replay_capacity: 256,
        shared_secret: "wsse-euroclear-master-secret-v1".to_owned(),
        trusted_x509_thumbprints: trusted,
        mtom_max_attachment_bytes: 65_536,
        mtom_max_total_bytes: 131_072,
        max_xml_depth: 24,
    }) {
        Ok(v) => v,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };

    let soap_xml = if inject_xxe {
        "<!DOCTYPE env [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><soap12:Envelope><soap12:Body>&xxe;</soap12:Body></soap12:Envelope>"
    } else {
        "<soap12:Envelope><soap12:Header><wsse:Security/></soap12:Header><soap12:Body><pacs:FIToFICstmrCdtTrf><xop:Include href=\"cid:swift-pdf@linda.internal\"/></pacs:FIToFICstmrCdtTrf></soap12:Body></soap12:Envelope>"
    };
    let nonce_hex = "00112233445566778899aabbccddeeff";
    let created = 1_730_000_000_u64;
    let digest =
        compute_wsse_password_digest_hex(nonce_hex, created, "wsse-euroclear-master-secret-v1");
    let hdr = WsSecurityHeaderEnvelope {
        soap_envelope_xml: soap_xml.to_owned(),
        must_understand: true,
        username: "svc-swift-gateway".to_owned(),
        nonce_hex: nonce_hex.to_owned(),
        created_epoch_secs: created,
        expires_epoch_secs: created + 300,
        password_digest_hex: digest,
        x509_thumbprint_sha256: Some(thumb.to_owned()),
        xop_include_cids: vec!["swift-pdf@linda.internal".to_owned()],
    };
    let parts = [MtomAttachmentPart {
        content_id: "swift-pdf@linda.internal".to_owned(),
        content_type: "application/pdf".to_owned(),
        size_bytes: 4_096,
    }];

    let (soap_valid, soap_principal, soap_error, mtom_total_bytes) =
        match wsse.verify_envelope(&hdr, &parts, created + 10) {
            Ok(v) => (
                true,
                v.authenticated_principal,
                String::new(),
                v.resolved_mtom_bytes,
            ),
            Err(e) => (false, String::new(), e.to_string(), 0),
        };
    let soap_nonce_replay_blocked = if soap_valid {
        wsse.verify_envelope(&hdr, &parts, created + 15).is_err()
    } else {
        false
    };

    // 2. FIX 4.4 / FIXT 1.1 Tag-Value Framing + Gap ResendRequest(35=2) + PossDup(43=Y)
    let mut fix = match FixSessionEngine::new("LINDA_BUY", "EUROCLEAR_SELL", 30) {
        Ok(f) => f,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let out_seq_1 = fix.allocate_outbound_seq_num();
    let out_seq_2 = fix.allocate_outbound_seq_num();
    let fix_journal_depth = usize::from(out_seq_1 == 1) + usize::from(out_seq_2 == 2);

    let inbound_seq1 = FixFrameCodec::encode_soh_frame(
        "FIXT.1.1",
        &[
            (35, "8"),
            (49, "EUROCLEAR_SELL"),
            (56, "LINDA_BUY"),
            (34, "1"),
            (52, "20261030-12:00:00.100"),
            (37, "EXEC-1"),
        ],
    );
    if let Ok(p1) = FixFrameCodec::decode_and_verify(&inbound_seq1) {
        let _ = fix.on_inbound_frame(&p1);
    }
    let inbound_gap3 = FixFrameCodec::encode_soh_frame(
        "FIXT.1.1",
        &[
            (35, "8"),
            (49, "EUROCLEAR_SELL"),
            (56, "LINDA_BUY"),
            (34, "3"),
            (52, "20261030-12:00:00.300"),
            (37, "EXEC-3"),
        ],
    );
    let fix_gap_detected = matches!(
        FixFrameCodec::decode_and_verify(&inbound_gap3).and_then(|p| fix.on_inbound_frame(&p)),
        Ok(FixSessionVerdict::GapDetectedResendRequest {
            begin_seq_no: 2,
            end_seq_no: 2
        })
    );
    let inbound_poss_dup = FixFrameCodec::encode_soh_frame(
        "FIXT.1.1",
        &[
            (35, "8"),
            (49, "EUROCLEAR_SELL"),
            (56, "LINDA_BUY"),
            (34, "1"),
            (43, "Y"),
            (122, "20261030-12:00:00.100"),
            (52, "20261030-12:00:02.000"),
        ],
    );
    let fix_poss_dup_accepted = matches!(
        FixFrameCodec::decode_and_verify(&inbound_poss_dup).and_then(|p| fix.on_inbound_frame(&p)),
        Ok(FixSessionVerdict::DeduplicatedPossDup { seq_num: 1 })
    );

    // 3. ISO 20022 `pacs.008` Exact Minor-Unit Conservation + IBAN Mod-97 + LEI ISO 17442
    let iso = Iso20022SettlementValidator::new();
    let legs = [
        Iso20022CreditLeg {
            end_to_end_id: "E2E-SEPA-001".to_owned(),
            uetr: "eb6305c9-1f7f-49de-aed0-16487c27b42d".to_owned(),
            debtor_iban: iban.to_owned(),
            creditor_iban: "ES9121000418450200051332".to_owned(),
            debtor_lei: Some("529900T8BM49AURSDO55".to_owned()),
            amount_minor_units: 12_500_000,
        },
        Iso20022CreditLeg {
            end_to_end_id: "E2E-SEPA-002".to_owned(),
            uetr: "97ed4827-7b6f-4491-a06f-b548d5a7512d".to_owned(),
            debtor_iban: iban.to_owned(),
            creditor_iban: "FR7630006000011234567890189".to_owned(),
            debtor_lei: None,
            amount_minor_units: 7_500_000,
        },
    ];
    let (iso20022_valid, iso20022_net_minor_units, iso20022_error) =
        match iso.validate_pacs008_batch("MSG-EUROCLEAR-2026-45", "EUR", 20_000_000, &legs) {
            Ok(b) => (true, b.total_settled_minor_units, String::new()),
            Err(e) => (false, 0, e.to_string()),
        };

    // 4. Locality-Aware Service Discovery + Self-Preservation Panic Threshold
    // panic_threshold_bps = 6000 (60% expired triggers split-brain self-preservation!)
    let mut disc = match LocalityAwareDiscoveryRegistry::new(DiscoveryRegistryPolicy {
        lease_ttl_ms: 10_000,
        panic_threshold_bps: 6_000,
        consecutive_5xx_threshold: 2,
        base_eject_ms: 5_000,
        max_eject_ms: 60_000,
        min_healthy_per_zone: 1,
    }) {
        Ok(d) => d,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    for (iid, az) in [
        ("n1", "eu-west-1a"),
        ("n2", "eu-west-1b"),
        ("n3", "eu-west-1c"),
    ] {
        let ep = format!("https://{iid}.linda.internal:8443");
        let _ = disc.register_or_renew(
            LeaseRegistrationSpec {
                service_id: "settlement-core",
                instance_id: iid,
                endpoint: &ep,
                region: "eu-west-1",
                availability_zone: az,
                lease_epoch: 1,
            },
            1_000,
        );
    }
    let _ = disc.register_or_renew(
        LeaseRegistrationSpec {
            service_id: "settlement-core",
            instance_id: "n1",
            endpoint: "https://n1.linda.internal:8443",
            region: "eu-west-1",
            availability_zone: "eu-west-1a",
            lease_epoch: 2,
        },
        9_000,
    );
    // At t=15_000, 2 of 3 expired (6666 bps >= 6000 bps) -> Self-Preservation blocks mass eviction!
    let sweep = disc.evict_expired_with_self_preservation(15_000);
    let sel = disc.select_locality_endpoints("settlement-core", "eu-west-1", "eu-west-1a", 9_500);
    let discovery_selected_tier = if sel.tier == LocalityTier::SameZone {
        "SameAvailabilityZone"
    } else {
        "FallbackTier"
    };

    // 5. 6-Dialect FIX Resend Journal SQL + Windows 10 CET Shadow Stack + ACG + Win32k Plan
    let dialect = match sql_engine.trim().to_ascii_lowercase().as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" | "sqlserver" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let fix_sql = SoapFixAndDiscoverySqlCatalog::build_fix_resend_range_query(
        dialect,
        DEFAULT_FIX_SESSION_JOURNAL_TABLE,
        "LINDA_BUY->EUROCLEAR_SELL",
        100,
        125,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (cet_valid, cet_c, cet_ps1) =
        match Windows10CetAcgMitigationPlan::new("linda-capital-markets.exe", true, true, true) {
            Ok(plan) => (
                true,
                plan.render_win32_cet_acg_c_snippet(),
                plan.render_windows10_powershell_cet_acg_script(),
            ),
            Err(err) => (false, String::new(), err.to_string()),
        };

    format!(
        "{{\"ok\":true,\"soap_valid\":{},\"soap_principal\":{},\"soap_error\":{},\"soap_nonce_replay_blocked\":{},\"mtom_total_bytes\":{},\"fix_gap_detected\":{},\"fix_poss_dup_accepted\":{},\"fix_journal_depth\":{},\"iso20022_valid\":{},\"iso20022_net_minor_units\":{},\"iso20022_error\":{},\"discovery_selected_tier\":{},\"discovery_self_preservation_triggered\":{},\"dialect_fix_resend_sql\":{},\"win10_cet_valid\":{},\"win10_cet_policy_id\":15,\"win10_acg_policy_id\":2,\"win10_win32k_policy_id\":9,\"win10_cet_c_snippet\":{},\"win10_cet_ps1\":{}}}",
        soap_valid,
        json_str(&soap_principal),
        json_str(&soap_error),
        soap_nonce_replay_blocked,
        mtom_total_bytes,
        fix_gap_detected,
        fix_poss_dup_accepted,
        fix_journal_depth,
        iso20022_valid,
        iso20022_net_minor_units,
        json_str(&iso20022_error),
        json_str(discovery_selected_tier),
        sweep.self_preservation_engaged,
        json_str(&fix_sql),
        cet_valid,
        json_str(&cet_c),
        json_str(&cet_ps1),
    )
}

fn handle_iot_edi_pqc(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use iot_edi_pqc_sql::{IotEdiAndPqcSqlCatalog, DEFAULT_PQC_KEY_INVENTORY_TABLE};
    use linda_core::windows_ipc::Windows10CngVbsKeyIsolationPlan;
    use linda_core::{
        CoapExchangeDeduplicator, CoapExchangeOutcome, CryptoAgilityPolicyGate,
        DualPqcSignatureVerifier, FhirBundleEntrySpec, FhirInteraction, FhirR4BundleValidator,
        Hl7V2MllpCodec, HybridKemEnvelopeCombiner, Mqtt5SharedSubscriptionBroker, MqttQos,
        OpcUaMonitoredItemFilter, PqcAlgorithmSuite, SmartOnFhirScopeAuthorizer,
        X12EdifactEnvelopeValidator, FIPS203_MLKEM768_CT_BYTES, FIPS204_MLDSA65_SIG_BYTES,
    };

    let target_patient = params
        .get("target_patient_id")
        .map(String::as_str)
        .unwrap_or("pat-1001");
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let pqc_suite_raw = params
        .get("pqc_suite")
        .map(String::as_str)
        .unwrap_or("X25519MLKEM768");

    // 1. MQTT v5.0 Shared Subscriptions + Topic Alias + QoS 2 Exact-Once Dedup + CoAP Block1 + OPC UA Deadband
    let mut mqtt = match Mqtt5SharedSubscriptionBroker::new(64, 256) {
        Ok(b) => b,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = mqtt.subscribe(
        "scada-worker-1",
        "$share/line-pool/factory/line1/telemetry/temp",
    );
    let _ = mqtt.subscribe(
        "scada-worker-2",
        "$share/line-pool/factory/line1/telemetry/temp",
    );
    let d1 = mqtt
        .publish(
            "plc-01",
            "factory/line1/telemetry/temp",
            Some(7),
            MqttQos::ExactlyOnce,
            Some(901),
            "{\"celsius\":71.8}",
            1_000,
            Some(60),
            1_010,
        )
        .unwrap_or_default();
    let qos2_dup_suppressed = mqtt
        .publish(
            "plc-01",
            "",
            Some(7),
            MqttQos::ExactlyOnce,
            Some(901),
            "{\"celsius\":71.8}",
            1_000,
            Some(60),
            1_011,
        )
        .map(|v| v.is_empty())
        .unwrap_or(false);
    let _ = mqtt.complete_qos2_pubrel("plc-01", 901);
    let d2 = mqtt
        .publish(
            "plc-01",
            "",
            Some(7),
            MqttQos::ExactlyOnce,
            Some(902),
            "{\"celsius\":72.9}",
            1_020,
            Some(60),
            1_022,
        )
        .unwrap_or_default();
    let mqtt_shared_round_robin = d1.first().map(|r| r.subscriber_id.as_str())
        == Some("scada-worker-1")
        && d2.first().map(|r| r.subscriber_id.as_str()) == Some("scada-worker-2");

    let mut coap = match CoapExchangeDeduplicator::new(128, 4_096) {
        Ok(c) => c,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = coap.ingest_datagram(
        "10.1.0.5:5683",
        7001,
        &[0xA1, 0xB2],
        Some((0, true, 0)),
        &[b'X'; 16],
    );
    let coap_con_dedup_verified = matches!(
        coap.ingest_datagram(
            "10.1.0.5:5683",
            7001,
            &[0xA1, 0xB2],
            Some((0, true, 0)),
            &[b'X'; 16]
        ),
        Ok(CoapExchangeOutcome::DuplicateMidIgnored { message_id: 7001 })
    );
    let coap_assembled_bytes = match coap.ingest_datagram(
        "10.1.0.5:5683",
        7002,
        &[0xA1, 0xB2],
        Some((1, false, 0)),
        b"END!",
    ) {
        Ok(CoapExchangeOutcome::AssembledPayload { payload, .. }) => payload.len(),
        _ => 0,
    };

    let mut opcua = match OpcUaMonitoredItemFilter::new(0, 100_000_000, 200) {
        Ok(f) => f,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = opcua.evaluate_sample(1, 50_000_000);
    let opcua_jitter_suppressed = opcua.evaluate_sample(2, 51_200_000) == Ok(false);
    let opcua_spike_reported = opcua.evaluate_sample(3, 53_500_000) == Ok(true);
    let opcua_replay_blocked = opcua.evaluate_sample(3, 54_000_000).is_err();

    // 2. Healthcare SMART-on-FHIR v2 Compartment + FHIR R4 Bundle + HL7 v2 MLLP + ASC X12 850
    let smart = SmartOnFhirScopeAuthorizer::new(
        "launch/patient patient/Observation.rs",
        Some("pat-1001".to_owned()),
    );
    let (fhir_authorized, fhir_error) =
        match smart.authorize("Observation", FhirInteraction::Read, Some(target_patient)) {
            Ok(()) => (true, String::new()),
            Err(e) => (false, e.to_string()),
        };
    let bundle_entries = vec![
        FhirBundleEntrySpec {
            full_url: "urn:uuid:pat-1001".to_owned(),
            resource_type: "Patient".to_owned(),
            coding_system_uri: None,
            internal_references: Vec::new(),
            if_none_exist: None,
        },
        FhirBundleEntrySpec {
            full_url: "urn:uuid:obs-1001".to_owned(),
            resource_type: "Observation".to_owned(),
            coding_system_uri: Some("http://loinc.org".to_owned()),
            internal_references: vec!["urn:uuid:pat-1001".to_owned()],
            if_none_exist: None,
        },
    ];
    let fhir_bundle_valid =
        FhirR4BundleValidator::validate_transaction_bundle(&bundle_entries).is_ok();

    let mllp_wire = Hl7V2MllpCodec::wrap_mllp(
        "MSH|^~\\&|EPIC|HOSP|LINDA_EHR|CLINIC|20261030120000||ADT^A01|MSG4601|P|2.5.1\rPID|1||PAT1001||GARCIA^ELENA\r",
    );
    let hl7_mllp_msa_aa = Hl7V2MllpCodec::decode_and_ack(&mllp_wire)
        .map(|(_, ack)| String::from_utf8_lossy(&ack).contains("MSA|AA|MSG4601"))
        .unwrap_or(false);

    let x12_850 = "ISA*00*          *00*          *ZZ*BUYER01        *ZZ*SELLER01       *261030*1200*U*00401*000000946*0*P*:~\
                   GS*PO*BUYER01*SELLER01*20261030*1200*46*X*004010~\
                   ST*850*0001~\
                   BEG*00*SA*PO-2026-46**20261030~\
                   SE*3*0001~\
                   GE*1*46~\
                   IEA*1*000000946~";
    let x12_valid = X12EdifactEnvelopeValidator::verify_x12_interchange(x12_850).is_ok();

    // 3. NIST Post-Quantum Cryptography (FIPS 203 ML-KEM-768 + FIPS 204 ML-DSA-65)
    let gate = match CryptoAgilityPolicyGate::new(true, 90) {
        Ok(g) => g,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let (pqc_suite_accepted, pqc_error) = match PqcAlgorithmSuite::parse(pqc_suite_raw)
        .and_then(|s| gate.verify_suite_and_key_age(s, 1_735_000_000, 1_736_000_000))
    {
        Ok(_) => (true, String::new()),
        Err(e) => (false, e.to_string()),
    };
    let hybrid_kem_root_hex = HybridKemEnvelopeCombiner::combine_x25519_mlkem768(
        &[0x19u8; 32],
        &[0x46u8; 32],
        &[0x77u8; 32],
        &[0xA5u8; FIPS203_MLKEM768_CT_BYTES],
        "tls13-0x11EC-workbench",
    )
    .unwrap_or_default();
    let pepper = "cnsa2-workbench-mldsa65-pepper-2026";
    let (ed_tag, ml_tag) = DualPqcSignatureVerifier::compute_dual_domain_tags(
        "pqc-key-v1",
        pepper,
        b"fhir-bundle-commit",
    );
    let mldsa65_conjunctive_verified = DualPqcSignatureVerifier::verify_conjunctive(
        "pqc-key-v1",
        pepper,
        b"fhir-bundle-commit",
        &ed_tag,
        &ml_tag,
        FIPS204_MLDSA65_SIG_BYTES,
    )
    .is_ok();

    // 4. Multi-SQL PQC Key Inventory Query + Windows 10 VBS LsaIso.exe Key Guard (0x00020000)
    let dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);
    let pqc_sql = IotEdiAndPqcSqlCatalog::select_active_pqc_keys_query(
        dialect,
        DEFAULT_PQC_KEY_INVENTORY_TABLE,
        1_736_000_000,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (vbs_valid, vbs_c, vbs_ps1) =
        match Windows10CngVbsKeyIsolationPlan::new("linda-pqc-root-v1", "X25519MLKEM768", true) {
            Ok(plan) => (
                true,
                plan.render_win32_vbs_keyguard_c_snippet(),
                plan.render_windows10_powershell_vbs_keyguard_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"mqtt_shared_round_robin\":{},\"mqtt_qos2_dup_suppressed\":{},\"coap_con_dedup_verified\":{},\"coap_assembled_bytes\":{},\"opcua_jitter_suppressed\":{},\"opcua_spike_reported\":{},\"opcua_replay_blocked\":{},\"fhir_authorized\":{},\"fhir_error\":{},\"fhir_bundle_valid\":{},\"hl7_mllp_msa_aa\":{},\"x12_interchange_valid\":{},\"pqc_suite_accepted\":{},\"pqc_error\":{},\"hybrid_kem_root_hex\":{},\"mldsa65_conjunctive_verified\":{},\"dialect_pqc_keys_sql\":{},\"win10_vbs_valid\":{},\"win10_vbs_flag_hex\":\"0x00020000\",\"win10_vbs_c_snippet\":{},\"win10_vbs_ps1\":{}}}",
        mqtt_shared_round_robin,
        qos2_dup_suppressed,
        coap_con_dedup_verified,
        coap_assembled_bytes,
        opcua_jitter_suppressed,
        opcua_spike_reported,
        opcua_replay_blocked,
        fhir_authorized,
        json_str(&fhir_error),
        fhir_bundle_valid,
        hl7_mllp_msa_aa,
        x12_valid,
        pqc_suite_accepted,
        json_str(&pqc_error),
        json_str(&hybrid_kem_root_hex),
        mldsa65_conjunctive_verified,
        json_str(&pqc_sql),
        vbs_valid,
        json_str(&vbs_c),
        json_str(&vbs_ps1),
    )
}

fn handle_payments_attestation_grid(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::iso8583_diameter_3gpp::{
        Diameter3gppRoRfSessionEngine, DiameterRequestType, DiameterResultCode, DukptCounterGuard,
        Iso8583BitmapMessageCodec, Iso8583Mti,
    };
    use linda_core::ocpp201_iec61850_grid::{
        ChargingProfilePurpose, ChargingProfileRule, GooseRelayOutcome, GooseTripFrame,
        Iec61850GooseProtectionRelay, Ocpp201SmartChargingController,
    };
    use linda_core::tee_attestation_zkp_bbs::{
        SdJwtClaimDisclosure, SelectiveDisclosureSdJwtBbsEngine, TeeArchitecture,
        TeeAttestationQuoteVerifier, TeeQuoteEvidence,
    };
    use linda_core::windows_ipc::Windows10AppContainerLpacSandboxPlan;
    use payments_attestation_grid_sql::{
        PaymentsAttestationAndGridSqlCatalog, DEFAULT_TEE_ATTESTATION_LEDGER_TABLE,
    };
    use std::collections::BTreeMap;

    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let reported_tcb_svn: u32 = params
        .get("tcb_svn")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(21);
    let inject_dukpt_replay = params
        .get("inject_dukpt_replay")
        .map(|s| s == "true" || s == "1")
        .unwrap_or(false);

    // 1. ISO 8583 128-bit Bitmap + PCI-DSS v4.0 PAN Mask + ANSI X9.24 DUKPT + 3GPP Diameter OCS
    let codec = Iso8583BitmapMessageCodec::new(true);
    let mut fields = BTreeMap::new();
    fields.insert(2, "4532015112830366".to_owned());
    fields.insert(3, "000000".to_owned());
    fields.insert(4, "000000012500".to_owned());
    fields.insert(11, "047119".to_owned());
    fields.insert(37, "630412047119".to_owned());
    fields.insert(41, "TERM0047".to_owned());
    fields.insert(49, "978".to_owned());
    fields.insert(70, "301".to_owned());
    let (iso8583_roundtrip_ok, masked_pan) = match codec
        .pack_message(Iso8583Mti::AuthRequest0100, &fields)
        .and_then(|(wire, packed)| {
            let unpacked = codec.unpack_message(&wire)?;
            let pan = unpacked.fields.get(&2).cloned().unwrap_or_default();
            Ok((unpacked == packed && packed.bitmap_hex.len() == 32, pan))
        }) {
        Ok(pair) => pair,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };

    let mut dukpt = match DukptCounterGuard::new(100_000, 64) {
        Ok(g) => g,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = dukpt.verify_and_advance_ksn("FFFF9876543210E0002A");
    let second_ksn = if inject_dukpt_replay {
        "FFFF9876543210E0002A"
    } else {
        "FFFF9876543210E0002B"
    };
    let (dukpt_accepted, dukpt_error) = match dukpt.verify_and_advance_ksn(second_ksn) {
        Ok(_) => (true, String::new()),
        Err(e) => (false, e.to_string()),
    };

    let mut diameter = match Diameter3gppRoRfSessionEngine::new(5_000) {
        Ok(d) => d,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    diameter.provision_subscriber("214010000047119", 10_000);
    let _ = diameter.handle_ccr(
        "ocs.mnc001.mcc214.3gppnetwork.org;47",
        "214010000047119",
        DiameterRequestType::InitialRequest,
        0,
        0,
        5_000,
    );
    let diameter_fui_redirect = diameter
        .handle_ccr(
            "ocs.mnc001.mcc214.3gppnetwork.org;47",
            "214010000047119",
            DiameterRequestType::UpdateRequest,
            1,
            5_000,
            8_000,
        )
        .map(|g| {
            g.result_code == DiameterResultCode::Success2001
                && g.granted_units == 5_000
                && g.remaining_balance_units == 0
        })
        .unwrap_or(false);

    // 2. IETF RFC 9334 RATS TEE Quote Verifier + SD-JWT / BBS+ Selective Disclosure
    let measurement_hex = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let tee = match TeeAttestationQuoteVerifier::new(16, 300, vec![measurement_hex.to_owned()]) {
        Ok(v) => v,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let challenge_hex = "a3f10047bc9911223344556677889900";
    let quote = TeeQuoteEvidence {
        arch: TeeArchitecture::AmdSevSnp,
        measurement_hex: measurement_hex.to_owned(),
        report_data_nonce_hex: challenge_hex.to_owned(),
        tcb_svn: reported_tcb_svn,
        vmpl: 0,
        debug_enabled: false,
        issued_at_secs: 1_736_000_000,
    };
    let (tee_attested, eat_token_id, tee_error) =
        match tee.verify_quote(&quote, challenge_hex, 1_736_000_030) {
            Ok(receipt) => (true, receipt.eat_token_id, String::new()),
            Err(e) => (false, String::new(), e.to_string()),
        };

    let sd_engine = match SelectiveDisclosureSdJwtBbsEngine::new(2) {
        Ok(s) => s,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let all_claims = vec![
        SdJwtClaimDisclosure {
            salt_hex: "a1b2c3d4e5f60718".to_owned(),
            claim_name: "iban_country".to_owned(),
            claim_value: "ES".to_owned(),
        },
        SdJwtClaimDisclosure {
            salt_hex: "1122334455667788".to_owned(),
            claim_name: "net_worth_tier".to_owned(),
            claim_value: "PLATINUM".to_owned(),
        },
    ];
    let sd_array = sd_engine.issue_sd_commitments(&all_claims, "issuer-seed-47");
    let subset = vec![all_claims[0].clone()];
    let holder_secret = "holder-cnf-key-wave47-2026";
    let (_, kb_tag) = SelectiveDisclosureSdJwtBbsEngine::compute_key_binding_tag(
        holder_secret,
        "https://verifier.linda.internal",
        "nonce-47",
        &subset,
    );
    let sd_jwt_verified = sd_engine
        .verify_presentation(
            &sd_array,
            &subset,
            holder_secret,
            "https://verifier.linda.internal",
            "nonce-47",
            &kb_tag,
        )
        .map(|r| r.verified_claims.len() == 1 && r.hidden_commitment_count == 3)
        .unwrap_or(false);

    // 3. Smart Grid OCPP 2.0.1 / ISO 15118-20 V2G + IEC 61850 GOOSE Substation Protection Relay
    let ocmf_secret = "ocmf-fiscal-meter-secret-2026";
    let mut ocpp = match Ocpp201SmartChargingController::new(500, ocmf_secret) {
        Ok(c) => c,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    ocpp.set_charging_profile(ChargingProfileRule {
        profile_id: 1,
        purpose: ChargingProfilePurpose::ChargingStationMaxProfile,
        stack_level: 0,
        limit_deci_amps: 250,
    });
    ocpp.set_charging_profile(ChargingProfileRule {
        profile_id: 2,
        purpose: ChargingProfilePurpose::TxProfile,
        stack_level: 10,
        limit_deci_amps: 480,
    });
    let sig1 = ocpp.sign_ocmf_reading("tx-ev-47", 1, 1, 1_500);
    let ocpp_clamped_deci_amps = ocpp
        .ingest_transaction_event("tx-ev-47", 1, 1, 1_500, &sig1, false)
        .map(|r| r.effective_limit_deci_amps)
        .unwrap_or(0);
    ocpp.set_charging_profile(ChargingProfileRule {
        profile_id: 3,
        purpose: ChargingProfilePurpose::TxProfile,
        stack_level: 20,
        limit_deci_amps: -120,
    });
    let ocpp_v2g_accepted = ocpp.resolve_composite_limit_deci_amps(true) == Ok(-120)
        && ocpp.resolve_composite_limit_deci_amps(false).is_err();

    let goose_secret = "iec62351-substation-hmac-key-47";
    let mut relay = match Iec61850GooseProtectionRelay::new(goose_secret) {
        Ok(r) => r,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let gocb = "IED_BAY01/LLN0$GO$gcbTrip";
    let trip_tag = relay.sign_goose_frame(gocb, 1, 0, true, 1_736_000_000_000, 2_000);
    let goose_trip_accepted = relay.evaluate_goose_frame(
        &GooseTripFrame {
            gocb_ref: gocb.to_owned(),
            st_num: 1,
            sq_num: 0,
            breaker_trip_open: true,
            timestamp_ms: 1_736_000_000_000,
            time_allowed_to_live_ms: 2_000,
            iec62351_hmac_hex: trip_tag,
        },
        1_736_000_000_002,
    ) == Ok(GooseRelayOutcome::StateTransitionApplied {
        breaker_trip_open: true,
    });

    // 4. Multi-SQL TEE Attestation Query + Windows 10 LPAC AppContainer Sandbox (0x00020012)
    let dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);
    let tee_sql = PaymentsAttestationAndGridSqlCatalog::select_active_tee_attestations_query(
        dialect,
        DEFAULT_TEE_ATTESTATION_LEDGER_TABLE,
        1_736_000_050,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (lpac_valid, lpac_c, lpac_ps1) = match Windows10AppContainerLpacSandboxPlan::new(
        "linda-lpac-payments-grid",
        vec![
            "privateNetworkClientServer".to_owned(),
            "internetClient".to_owned(),
        ],
        true,
    ) {
        Ok(plan) => (
            true,
            plan.render_win32_lpac_sandbox_c_snippet(),
            plan.render_windows10_powershell_lpac_script(),
        ),
        Err(e) => (false, String::new(), e.to_string()),
    };

    format!(
        "{{\"ok\":true,\"iso8583_roundtrip_ok\":{},\"pci_dss_masked_pan\":{},\"dukpt_accepted\":{},\"dukpt_error\":{},\"diameter_fui_redirect\":{},\"tee_attested\":{},\"eat_token_id\":{},\"tee_error\":{},\"sd_jwt_verified\":{},\"ocpp_clamped_deci_amps\":{},\"ocpp_v2g_accepted\":{},\"goose_trip_accepted\":{},\"dialect_tee_attestations_sql\":{},\"win10_lpac_valid\":{},\"win10_lpac_policy_attr_hex\":\"0x00020012\",\"win10_lpac_c_snippet\":{},\"win10_lpac_ps1\":{}}}",
        iso8583_roundtrip_ok,
        json_str(&masked_pan),
        dukpt_accepted,
        json_str(&dukpt_error),
        diameter_fui_redirect,
        tee_attested,
        json_str(&eat_token_id),
        json_str(&tee_error),
        sd_jwt_verified,
        ocpp_clamped_deci_amps,
        ocpp_v2g_accepted,
        goose_trip_accepted,
        json_str(&tee_sql),
        lpac_valid,
        json_str(&lpac_c),
        json_str(&lpac_ps1),
    )
}

fn handle_avionics_supplychain_oran(params: &HashMap<String, String>) -> String {
    use avionics_supplychain_oran_sql::{
        AvionicsSupplyChainAndOranSqlCatalog, DEFAULT_PFCP_ORAN_SESSIONS_TABLE,
    };
    use dialect::SqlDialect;
    use linda_core::canfd_someip_ccsds_space::{
        compute_ccsds_crc16_ccitt, AutosarSecOcCanFdVerifier, CcsdsPacketType,
        CcsdsSpacePacketTelemetryEngine, SomeIpMessageType, SomeIpPacket,
        SomeIpServiceDiscoveryEngine,
    };
    use linda_core::oran_ptp_pfcp_upf::{
        Ieee1588PtpBoundaryServo, OranE2SmKpmIndicationGuard, PfcpForwardingAction,
        PfcpN4UpfSessionEngine, PfcpUpfRuleSpec, PtpServoState, ITU_G8275_MAX_PHASE_ERROR_NS,
    };
    use linda_core::sigstore_rekor_slsa_tsa::{
        rfc6962_leaf_hash, rfc6962_node_hash, InTotoSlsaProvenanceGate,
        RekorMerkleInclusionVerifier, Rfc3161QualifiedTimestampVerifier, Rfc3161TimestampToken,
        SlsaProvenanceAttestation, INTOTO_STATEMENT_V1_TYPE, SLSA_PROVENANCE_V1_PREDICATE,
    };
    use linda_core::windows_ipc::Windows10PtpHardwareTimestampingPlan;

    let ptp_t2_offset_ns: i64 = params
        .get("ptp_t2_offset_ns")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(900);
    let inject_secoc_replay = params
        .get("inject_secoc_replay")
        .map(|s| s.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let sql_dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);

    // 1. AUTOSAR SecOC CAN-FD 64-byte Frame + SOME/IP SD + CCSDS 133.0-B-2 CRC-16-CCITT
    let mut secoc_accepted = false;
    let mut secoc_error = String::new();
    if let Ok(mut secoc) = AutosarSecOcCanFdVerifier::new("autosar-secoc-ecu-master-key-wave48", 32)
    {
        let can_id = 0x18DA_F110;
        if let Ok(f1) = secoc.seal_canfd_frame(can_id, (7u64 << 32) | 100, b"ADAS_STEER_TORQUE=42")
        {
            let _ = secoc.verify_canfd_frame(can_id, true, 7, &f1);
        }
        let target_freshness = if inject_secoc_replay {
            (7u64 << 32) | 100
        } else {
            (7u64 << 32) | 101
        };
        if let Ok(f2) = secoc.seal_canfd_frame(can_id, target_freshness, b"ADAS_STEER_TORQUE=45") {
            match secoc.verify_canfd_frame(can_id, true, 7, &f2) {
                Ok(_) => secoc_accepted = true,
                Err(e) => secoc_error = e.to_string(),
            }
        }
    }

    let pkt = SomeIpPacket {
        service_id: 0x4801,
        method_id: 0x0001,
        client_id: 0x0048,
        session_id: 0x0007,
        interface_version: 1,
        message_type: SomeIpMessageType::Request,
        return_code: 0x00,
        payload: b"LIDAR_FUSION_SCAN".to_vec(),
    };
    let wire = pkt.encode();
    let someip_roundtrip_ok = SomeIpPacket::decode(&wire)
        .map(|d| d == pkt)
        .unwrap_or(false);
    let someip_sd_active = SomeIpServiceDiscoveryEngine::new(30)
        .and_then(|mut sd| {
            sd.offer_service(0x4801, 1, "10.48.0.10", 30490, 1_000)?;
            let resolved = sd.resolve_service(0x4801, 1, 1_010)?;
            Ok(resolved.udp_port == 30490)
        })
        .unwrap_or(false);

    let ccsds_crc16_hex = format!("0x{:04X}", compute_ccsds_crc16_ccitt(b"123456789"));
    let ccsds_wraparound_ok = CcsdsSpacePacketTelemetryEngine::new(vec![298])
        .and_then(|mut tm| {
            let p1 = CcsdsSpacePacketTelemetryEngine::pack_space_packet(
                CcsdsPacketType::Telemetry,
                true,
                298,
                16_383,
                b"SAT_ATT_Q1",
            )?;
            let p2 = CcsdsSpacePacketTelemetryEngine::pack_space_packet(
                CcsdsPacketType::Telemetry,
                true,
                298,
                0,
                b"SAT_ATT_Q2",
            )?;
            let r1 = tm.ingest_space_packet(&p1)?;
            let r2 = tm.ingest_space_packet(&p2)?;
            Ok(r1.missing_packets_gap == 0 && r2.missing_packets_gap == 0)
        })
        .unwrap_or(false);

    // 2. Sigstore Rekor RFC 6962 Merkle Proof + SLSA v1.0 / Fulcio + RFC 3161 eIDAS 2.0 QTSA
    let artifact_bytes = b"abc";
    let artifact_sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let leaf0 = b"rekor-slsa-entry-wave48";
    let h0 = rfc6962_leaf_hash(leaf0);
    let h1 = rfc6962_leaf_hash(b"sibling-1");
    let h23 = rfc6962_node_hash(&rfc6962_leaf_hash(b"s2"), &rfc6962_leaf_hash(b"s3"));
    let root = rfc6962_node_hash(&rfc6962_node_hash(&h0, &h1), &h23);
    let to_hex = |b: &[u8; 32]| -> String {
        let mut s = String::with_capacity(64);
        for byte in b {
            s.push_str(&format!("{byte:02x}"));
        }
        s
    };
    let mut rekor = RekorMerkleInclusionVerifier::new();
    let rekor_verified = rekor
        .verify_inclusion_proof(leaf0, 0, 4, &[to_hex(&h1), to_hex(&h23)], &to_hex(&root))
        .is_ok();

    let slsa_verified = InTotoSlsaProvenanceGate::new(
        vec!["https://slsa.dev/builder/rust-v2".to_owned()],
        "https://token.actions.githubusercontent.com",
        "https://github.com/Sergiio12/linda-framework/",
    )
    .and_then(|gate| {
        gate.verify_provenance(
            &SlsaProvenanceAttestation {
                statement_type: INTOTO_STATEMENT_V1_TYPE.to_owned(),
                predicate_type: SLSA_PROVENANCE_V1_PREDICATE.to_owned(),
                subject_name: "cargo-linda.exe".to_owned(),
                subject_sha256_hex: artifact_sha.to_owned(),
                builder_id: "https://slsa.dev/builder/rust-v2".to_owned(),
                hermetic_isolated: true,
                fulcio_oidc_issuer: "https://token.actions.githubusercontent.com".to_owned(),
                fulcio_workflow_san:
                    "https://github.com/Sergiio12/linda-framework/.github/workflows/ci.yml@refs/heads/main"
                        .to_owned(),
            },
            artifact_bytes,
        )
    })
    .is_ok();

    let qtsa_verified = Rfc3161QualifiedTimestampVerifier::new(
        vec!["0.4.0.2023.1.1".to_owned()],
        120,
        "eidas2-qtsa-hsm-signing-key-wave48",
    )
    .and_then(|mut qtsa| {
        let sig = qtsa.sign_tst_info(
            "0.4.0.2023.1.1",
            artifact_sha,
            48_001,
            1_736_100_000,
            0xCAFE_4801,
        );
        let tok = Rfc3161TimestampToken {
            policy_oid: "0.4.0.2023.1.1".to_owned(),
            message_imprint_sha256_hex: artifact_sha.to_owned(),
            serial_number: 48_001,
            gen_time_secs: 1_736_100_000,
            nonce: 0xCAFE_4801,
            qtsa_signature_hex: sig,
        };
        qtsa.verify_timestamp_token(&tok, artifact_bytes, 0xCAFE_4801, 1_736_100_020)
    })
    .is_ok();

    // 3. IEEE 1588v2 PTP PI Servo + 3GPP N4 PFCP UPF + O-RAN E2SM-KPM/RC
    let mut ptp_offset_ns: i64 = 0;
    let mut ptp_phase_locked = false;
    if let Ok(mut servo) = Ieee1588PtpBoundaryServo::new(ITU_G8275_MAX_PHASE_ERROR_NS) {
        let t1: i128 = 1_000_000_000;
        let t2: i128 = 1_000_000_000 + i128::from(ptp_t2_offset_ns);
        let t3: i128 = 1_000_002_000;
        let t4: i128 = 1_000_002_100;
        if let Ok(rep) = servo.sample_four_timestamps(t1, t2, t3, t4) {
            ptp_offset_ns = rep.offset_from_master_ns;
            ptp_phase_locked = rep.servo_state == PtpServoState::PhaseLocked;
        }
    }

    let mut upf = PfcpN4UpfSessionEngine::new();
    let pfcp_green_packets = upf
        .establish_session(
            0x4800_0001,
            vec![PfcpUpfRuleSpec {
                pdr_id: 1,
                precedence: 10,
                ue_ipv4: "100.64.0.48".to_owned(),
                qfi: 1,
                action: PfcpForwardingAction::Forward,
                gbr_kbps: 64,
                mbr_kbps: 128, // 16_000 bytes/sec budget
            }],
        )
        .and_then(|_rule_count| {
            let v1 = upf.classify_and_meter_packet(0x4800_0001, "100.64.0.48", 12_000)?;
            let v2 = upf.classify_and_meter_packet(0x4800_0001, "100.64.0.48", 8_000)?;
            Ok(usize::from(v1.mbr_conformant) + usize::from(v2.mbr_conformant))
        })
        .unwrap_or(0);

    let oran_conflict_blocked = OranE2SmKpmIndicationGuard::new(500)
        .map(|mut ric| {
            let _ =
                ric.apply_ric_slice_control("gNB-214-07-0048", "SST1-URLLC", "xapp-es", 45, 10_000);
            ric.apply_ric_slice_control("gNB-214-07-0048", "SST1-URLLC", "xapp-mlb", 15, 10_200)
                .is_err()
        })
        .unwrap_or(false);

    // 4. Multi-SQL PFCP Phase-Locked Query + Windows 10 SIO_TIMESTAMPING (0x980000EB)
    let pfcp_sql = AvionicsSupplyChainAndOranSqlCatalog::select_phase_locked_pfcp_sessions_query(
        sql_dialect,
        DEFAULT_PFCP_ORAN_SESSIONS_TABLE,
        1_500,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (win10_ptp_valid, win10_ptp_c, win10_ptp_ps1) =
        match Windows10PtpHardwareTimestampingPlan::new(
            "Ethernet0",
            vec!["10.48.0.1".to_owned(), "10.48.0.2".to_owned()],
            1000,
            true,
        ) {
            Ok(plan) => (
                true,
                plan.render_win32_ptp_timestamping_c_snippet(),
                plan.render_windows10_powershell_ptp_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"secoc_accepted\":{},\"secoc_error\":{},\"someip_roundtrip_ok\":{},\"someip_sd_active\":{},\"ccsds_crc16_hex\":{},\"ccsds_wraparound_ok\":{},\"rekor_verified\":{},\"slsa_verified\":{},\"qtsa_verified\":{},\"ptp_offset_ns\":{},\"ptp_phase_locked\":{},\"pfcp_green_packets\":{},\"oran_conflict_blocked\":{},\"dialect_pfcp_sessions_sql\":{},\"win10_ptp_valid\":{},\"win10_sio_timestamping_hex\":\"0x980000EB\",\"win10_ptp_c_snippet\":{},\"win10_ptp_ps1\":{}}}",
        secoc_accepted,
        json_str(&secoc_error),
        someip_roundtrip_ok,
        someip_sd_active,
        json_str(&ccsds_crc16_hex),
        ccsds_wraparound_ok,
        rekor_verified,
        slsa_verified,
        qtsa_verified,
        ptp_offset_ns,
        ptp_phase_locked,
        pfcp_green_packets,
        oran_conflict_blocked,
        json_str(&pfcp_sql),
        win10_ptp_valid,
        json_str(&win10_ptp_c),
        json_str(&win10_ptp_ps1),
    )
}

fn handle_robotics_hft_mpc(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::psi_pir_fhe_mpc_privacy::{
        AdditiveHomomorphicTallyEngine, InformationTheoreticXorPirEngine,
        OprfPrivateSetIntersectionEngine,
    };
    use linda_core::ros2_dds_rtps_robotics::{
        DdsAccessAction, DdsPermissionGrant, DdsQosHistoryAndDeadlineEngine, DdsQosProfile,
        DdsSecurityPermissionsGuard, RtpsDataPacket, RtpsHeaderAndSubmessageCodec, RtpsWireFrame,
    };
    use linda_core::sbe_itch_ouch_orderbook::{
        DeterministicL3OrderBook, Itch50Ouch50Gateway, LimitOrderCommand, OrderSide,
        OrderTimeInForce, Ouch50EnterOrder, SbeMessageHeaderCodec,
    };
    use linda_core::windows_ipc::Windows10MmcssPacketQosDscpPlan;
    use robotics_hft_mpc_sql::{
        RoboticsHftAndMpcPrivacySqlCatalog, DEFAULT_SBE_LOB_EXECUTIONS_TABLE,
    };

    let psi_cohort_size = params
        .get("psi_cohort_size")
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(4);
    let inject_dds_tamper = params
        .get("inject_dds_tamper")
        .map(|s| s.trim() == "true" || s.trim() == "1")
        .unwrap_or(false);
    let sql_dialect = params
        .get("sql_engine")
        .and_then(|s| SqlDialect::from_name(s))
        .unwrap_or(SqlDialect::Postgres);

    // 1. OMG DDS-RTPS v2.5 Wire + ROS 2 QoS KEEP_LAST/DEADLINE + DDS-Security v1.1
    let rtps_pkt = RtpsDataPacket {
        vendor_id: [0x01, 0x0F],
        guid_prefix: *b"LINDA_ROS249",
        reader_entity_id: 0x0000_0104,
        writer_entity_id: 0x0000_0102,
        writer_seq_num: 1,
        serialized_cdr_payload: b"LIDAR_SCAN_HZ_1000".to_vec(),
    };
    let rtps_roundtrip_ok = RtpsHeaderAndSubmessageCodec::encode_data_frame(&rtps_pkt)
        .and_then(|bytes| RtpsHeaderAndSubmessageCodec::decode_frame(&bytes))
        .map(|f| f == RtpsWireFrame::Data(rtps_pkt))
        .unwrap_or(false);

    let (dds_deadline_missed, dds_late_joiner_depth) =
        DdsQosProfile::safety_critical_control(2, 1_000)
            .and_then(DdsQosHistoryAndDeadlineEngine::new)
            .and_then(|mut qos_eng| {
                let _ = qos_eng.ingest_sample(1, 10_000, vec![0x01])?;
                let rep = qos_eng.ingest_sample(3, 11_600, vec![0x03])?;
                Ok((rep.deadline_missed, qos_eng.late_joiner_snapshot().len()))
            })
            .unwrap_or((false, 0));

    let (dds_security_authorized, dds_discovery_port, dds_security_error) =
        match DdsSecurityPermissionsGuard::new(b"linda-sros2-permissions-ca-key-32b") {
            Ok(mut guard) => {
                let _ = guard.register_grant(DdsPermissionGrant {
                    subject_cn: "CN=arm_controller_node".to_owned(),
                    domain_id: 42,
                    allowed_topic_prefix: "rt/joint_trajectory".to_owned(),
                    allow_publish: true,
                    allow_subscribe: false,
                });
                let mut token = guard.issue_permissions_token("CN=arm_controller_node", 42);
                if inject_dds_tamper {
                    token[0] ^= 0xFF;
                }
                match guard.authorize_topic_action(
                    "CN=arm_controller_node",
                    42,
                    "rt/joint_trajectory/cmd",
                    DdsAccessAction::Publish,
                    &token,
                ) {
                    Ok(port) => (true, port, String::new()),
                    Err(err) => (false, 0, err.to_string()),
                }
            }
            Err(err) => (false, 0, err.to_string()),
        };

    // 2. FIX SBE v2.0 + Nasdaq OUCH 5.0 + L3 Price-Time LOB with Self-Trade Prevention
    let sbe_roundtrip_ok =
        SbeMessageHeaderCodec::encode_frame(101, 7, 2, b"ORDER_ROOT_16B!!", b"NVDA")
            .and_then(|raw| SbeMessageHeaderCodec::decode_frame(&raw, 7))
            .map(|dec| dec.template_id == 101 && dec.trailing_var_data == b"NVDA")
            .unwrap_or(false);

    let mut ouch_gw = Itch50Ouch50Gateway::new();
    let ouch_dup_blocked = ouch_gw
        .accept_and_encode_ouch_enter_order(&Ouch50EnterOrder {
            user_ref_num: 49_001,
            side: OrderSide::Buy,
            quantity: 100,
            stock_symbol_8: *b"NVDA    ",
            price_ticks: 1_250_000,
            time_in_force_secs: 99_999,
        })
        .is_ok()
        && ouch_gw
            .accept_and_encode_ouch_enter_order(&Ouch50EnterOrder {
                user_ref_num: 49_001,
                side: OrderSide::Buy,
                quantity: 100,
                stock_symbol_8: *b"NVDA    ",
                price_ticks: 1_250_000,
                time_in_force_secs: 99_999,
            })
            .is_err();

    let (lob_filled_qty, lob_stp_cancelled_qty, lob_vwap_ticks) =
        DeterministicL3OrderBook::new("NVDA", true)
            .and_then(|mut lob| {
                lob.submit_order(LimitOrderCommand {
                    order_id: 1,
                    firm_mpid: 10,
                    side: OrderSide::Sell,
                    price_ticks: 1_000_000,
                    quantity: 40,
                    tif: OrderTimeInForce::GoodTilCancelled,
                })?;
                lob.submit_order(LimitOrderCommand {
                    order_id: 2,
                    firm_mpid: 20,
                    side: OrderSide::Sell,
                    price_ticks: 1_000_000,
                    quantity: 100,
                    tif: OrderTimeInForce::GoodTilCancelled,
                })?;
                let rep = lob.submit_order(LimitOrderCommand {
                    order_id: 3,
                    firm_mpid: 10,
                    side: OrderSide::Buy,
                    price_ticks: 1_005_000,
                    quantity: 120,
                    tif: OrderTimeInForce::GoodTilCancelled,
                })?;
                Ok((rep.filled_qty, rep.cancelled_stp_qty, rep.vwap_ticks))
            })
            .unwrap_or((0, 0, 0));

    // 3. OPRF PSI (k-anonymity >= 3) + 3-Server XOR PIR + Additive Homomorphic Tally (M_61)
    let party_a: Vec<String> = (0..8).map(|i| format!("iban:ES91_ACCT_{i:03}")).collect();
    let party_a_refs: Vec<&str> = party_a.iter().map(String::as_str).collect();
    let clamped_matches = psi_cohort_size.min(party_a.len());
    let party_b: Vec<(&str, u64)> = party_a_refs[..clamped_matches]
        .iter()
        .map(|&id| (id, 2_500u64))
        .collect();

    let (psi_k_satisfied, psi_sum, psi_error) =
        match OprfPrivateSetIntersectionEngine::new(b"linda-cross-bank-psi-oprf-key-32", 3)
            .and_then(|psi| psi.compute_psi_cardinality_and_sum(&party_a_refs, &party_b))
        {
            Ok(rep) => (true, rep.associated_value_sum, String::new()),
            Err(err) => (false, 0, err.to_string()),
        };

    let pir_db = vec![
        b"SANCTION_REC_000".to_vec(),
        b"SANCTION_REC_001".to_vec(),
        b"SANCTION_REC_002".to_vec(),
    ];
    let pir_recovered_ok = InformationTheoreticXorPirEngine::split_pir_query(
        2,
        pir_db.len(),
        3,
        b"workbench-pir-ephemeral-seed-49!",
    )
    .and_then(|qs| {
        let mut ans = Vec::with_capacity(qs.len());
        for q in &qs {
            ans.push(InformationTheoreticXorPirEngine::answer_pir_share(
                &pir_db, 16, q,
            )?);
        }
        InformationTheoreticXorPirEngine::reconstruct_pir_record(&ans, 16)
    })
    .map(|rec| rec == b"SANCTION_REC_002")
    .unwrap_or(false);

    let mpc_sum = AdditiveHomomorphicTallyEngine::new(b"linda-mpc-committee-master-key!!", 10_000)
        .and_then(|mpc| {
            let s1 = mpc.seal_contribution(49, "inst-a", 4_100)?;
            let s2 = mpc.seal_contribution(49, "inst-b", 5_900)?;
            mpc.aggregate_and_unblind_sum(49, &[s1, s2])
        })
        .unwrap_or(0);

    // 4. Multi-SQL LOB Execution Query + Windows 10 MMCSS + Packet DSCP 46
    let lob_sql = RoboticsHftAndMpcPrivacySqlCatalog::select_filled_lob_executions_query(
        sql_dialect,
        DEFAULT_SBE_LOB_EXECUTIONS_TABLE,
        "NVDA",
        1,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (win10_mmcss_valid, win10_mmcss_c, win10_mmcss_ps1) =
        match Windows10MmcssPacketQosDscpPlan::new(
            "Pro Audio",
            "linda-dds-sbe-qos",
            17_900,
            46,
            true,
        ) {
            Ok(plan) => (
                true,
                plan.render_win32_mmcss_dscp_c_snippet(),
                plan.render_windows10_powershell_mmcss_dscp_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"rtps_roundtrip_ok\":{},\"dds_deadline_missed\":{},\"dds_late_joiner_depth\":{},\"dds_security_authorized\":{},\"dds_discovery_port\":{},\"dds_security_error\":{},\"sbe_roundtrip_ok\":{},\"ouch_dup_blocked\":{},\"lob_filled_qty\":{},\"lob_stp_cancelled_qty\":{},\"lob_vwap_ticks\":{},\"psi_k_satisfied\":{},\"psi_sum\":{},\"psi_error\":{},\"pir_recovered_ok\":{},\"mpc_sum\":{},\"dialect_lob_executions_sql\":{},\"win10_mmcss_valid\":{},\"win10_dscp_value\":46,\"win10_mmcss_c_snippet\":{},\"win10_mmcss_ps1\":{}}}",
        rtps_roundtrip_ok,
        dds_deadline_missed,
        dds_late_joiner_depth,
        dds_security_authorized,
        dds_discovery_port,
        json_str(&dds_security_error),
        sbe_roundtrip_ok,
        ouch_dup_blocked,
        lob_filled_qty,
        lob_stp_cancelled_qty,
        lob_vwap_ticks,
        psi_k_satisfied,
        psi_sum,
        json_str(&psi_error),
        pir_recovered_ok,
        mpc_sum,
        json_str(&lob_sql),
        win10_mmcss_valid,
        json_str(&win10_mmcss_c),
        json_str(&win10_mmcss_ps1),
    )
}

fn handle_dicom_building_experiment(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use dicom_building_experiment_sql::{
        DicomBuildingAndExperimentSqlCatalog, DEFAULT_DICOM_PACS_INSTANCES_TABLE,
    };
    use linda_core::dicom_hl7_pacs_imaging::{
        DicomDataElement, DicomExplicitVrCodec, DicomTag, DicomWebStowWadoMultipartEngine,
        HipaaSafeHarborDeIdentifier,
    };
    use linda_core::matter_thread_bacnet_knx_building::{
        BacnetIpPriorityArrayEngine, KnxNetIpGroupTelegramCodec, MatterAclEntry,
        MatterFabricAclAndWindowGuard, MatterPrivilege, BACNET_BVLC_ORIGINAL_UNICAST_NPDU,
    };
    use linda_core::openfeature_experiment_cuped_sprt::{
        OpenFeatureContextEvaluator, SrmAndCupedExperimentAnalyzer,
    };
    use linda_core::windows_ipc::Windows10EtwKernelPmcTracePlan;

    let treatment_n: usize = params
        .get("treatment_n")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(50)
        .clamp(10, 200);
    let inject_matter_replay = params
        .get("inject_matter_replay")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let sql_dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);

    // 1. NEMA DICOM PS3.5/PS3.10 + HIPAA §164.514(b) Safe-Harbor + DICOMweb STOW-RS/WADO-RS
    let raw_elements = vec![
        DicomDataElement::from_str_padded(
            DicomTag::TRANSFER_SYNTAX_UID,
            *b"UI",
            "1.2.840.10008.1.2.1",
        ),
        DicomDataElement::from_str_padded(
            DicomTag::SOP_INSTANCE_UID,
            *b"UI",
            "1.2.826.0.1.3680043.2.1125.50.1",
        ),
        DicomDataElement::from_str_padded(DicomTag::STUDY_DATE, *b"DA", "20261031"),
        DicomDataElement::from_str_padded(DicomTag::MODALITY, *b"CS", "CT"),
        DicomDataElement::from_str_padded(
            DicomTag::INSTITUTION_NAME,
            *b"LO",
            "Hospital Universitario Caceres",
        ),
        DicomDataElement::from_str_padded(DicomTag::PATIENT_NAME, *b"PN", "GARCIA^ELENA"),
        DicomDataElement::from_str_padded(DicomTag::PATIENT_ID, *b"LO", "NHC-ES-5050"),
        DicomDataElement::from_str_padded(
            DicomTag::STUDY_INSTANCE_UID,
            *b"UI",
            "1.2.826.0.1.3680043.2.1125.50.100",
        ),
        DicomDataElement::from_str_padded(
            DicomTag::SERIES_INSTANCE_UID,
            *b"UI",
            "1.2.826.0.1.3680043.2.1125.50.200",
        ),
        DicomDataElement {
            tag: DicomTag::PIXEL_DATA,
            vr: *b"OW",
            value: vec![0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80],
        },
    ];

    let (
        dicom_part10_roundtrip_ok,
        dicom_phi_scrubbed,
        remapped_study_uid,
        dicomweb_stow_accepted,
        dicomweb_dup_blocked,
    ) = DicomExplicitVrCodec::encode_part10(&raw_elements)
        .and_then(|part10| {
            let parsed = DicomExplicitVrCodec::decode_part10(&part10)?;
            let deid = HipaaSafeHarborDeIdentifier::new(b"linda-pacs-hipaa-hmac-key-2026!!")?;
            let (clean_elems, receipt) = deid.deidentify_dataset(&parsed);
            let clean_p10 = DicomExplicitVrCodec::encode_part10(&clean_elems)?;
            let clean_map = DicomExplicitVrCodec::decode_part10(&clean_p10)?;
            let phi_gone = !clean_map.contains_key(&DicomTag::INSTITUTION_NAME)
                && clean_map
                    .get(&DicomTag::PATIENT_NAME)
                    .map(|e| e.trimmed_string() == "ANONYMOUS^HIPAA")
                    .unwrap_or(false)
                && receipt.remapped_study_uid.starts_with("2.25.");
            let mut stow = DicomWebStowWadoMultipartEngine::new();
            let framed = stow.ingest_and_frame_multipart(
                "linda-dicomweb-boundary",
                std::slice::from_ref(&clean_p10),
            )?;
            let dup_rejected = stow
                .ingest_and_frame_multipart(
                    "linda-dicomweb-boundary",
                    std::slice::from_ref(&clean_p10),
                )
                .is_err();
            Ok((
                !framed.is_empty(),
                phi_gone,
                receipt.remapped_study_uid,
                stow.stored_instance_count() == 1,
                dup_rejected,
            ))
        })
        .unwrap_or((false, false, String::new(), false, false));

    // 2. ASHRAE 135 BACnet/IP Priority 16 + CSA Matter 1.3 Fabric ACL + KNXnet/IP DPT 9.001
    let mut bacnet = BacnetIpPriorityArrayEngine::new();
    bacnet.register_point(401, 21_000);
    let _ = bacnet.command_point(401, 8, Some(19_500));
    let p1 = bacnet.command_point(401, 1, Some(0)).unwrap_or((-1, 0));
    let p8_under_p1 = bacnet
        .command_point(401, 8, Some(24_000))
        .unwrap_or((-1, 0));
    let p1_relinquished = bacnet.command_point(401, 1, None).unwrap_or((-1, 0));
    let bvlc_ok = BacnetIpPriorityArrayEngine::encode_bvlc_unicast_npdu(&[0x01, 0x04, 0x10])
        .and_then(|w| BacnetIpPriorityArrayEngine::decode_bvlc_npdu(&w))
        .map(|(code, npdu)| code == BACNET_BVLC_ORIGINAL_UNICAST_NPDU && npdu == [0x01, 0x04, 0x10])
        .unwrap_or(false);
    let bacnet_life_safety_override_ok =
        p1 == (0, 1) && p8_under_p1 == (0, 1) && p1_relinquished == (24_000, 8) && bvlc_ok;

    let mut matter = MatterFabricAclAndWindowGuard::new();
    let _ = matter.add_acl_entry(MatterAclEntry {
        fabric_id: 0xABCD_0001,
        subject_node_or_cat: 0x1001,
        allowed_cluster_id: 0x0101,
        privilege: MatterPrivilege::Operate,
    });
    let _ = matter.authorize_interaction(0xABCD_0001, 0x1001, 0x0101, MatterPrivilege::Operate, 10);
    let next_counter = if inject_matter_replay { 10 } else { 11 };
    let (matter_authorized, matter_error) = match matter.authorize_interaction(
        0xABCD_0001,
        0x1001,
        0x0101,
        MatterPrivilege::Operate,
        next_counter,
    ) {
        Ok(()) => (true, String::new()),
        Err(e) => (false, e.to_string()),
    };

    let knx_dpt9_centi =
        KnxNetIpGroupTelegramCodec::encode_tunnelling_dpt9_frame(1, 7, 0x1105, 2_150)
            .and_then(|f| KnxNetIpGroupTelegramCodec::decode_tunnelling_dpt9_frame(&f))
            .map(|(_, _, _, centi)| centi)
            .unwrap_or(0);

    // 3. CNCF OpenFeature v1.x Mutual-Exclusion Layer + SRM + Microsoft CUPED + mSPRT
    let (openfeature_overlap_blocked, assigned_variant) =
        OpenFeatureContextEvaluator::new("hospital-triage-layer-v1", "control")
            .and_then(|mut ev| {
                ev.add_attribute_override("qa_cohort", "canary_doctors", "treatment_v2");
                ev.register_mutual_exclusion_experiment(
                    "exp-ai-radiology-triage",
                    0,
                    5_000,
                    5_000,
                    "control",
                    "treatment_v2",
                )?;
                let overlap_err = ev
                    .register_mutual_exclusion_experiment(
                        "exp-overlapping-illegal",
                        4_000,
                        8_000,
                        5_000,
                        "c",
                        "t",
                    )
                    .is_err();
                let assign =
                    ev.evaluate_subject("dr-sergio-caceres", &[("qa_cohort", "canary_doctors")]);
                Ok((overlap_err, assign.variant))
            })
            .unwrap_or((false, String::new()));

    let control_xy: Vec<(f64, f64)> = (0..50)
        .map(|i| {
            let x = 10.0 + (i as f64) * 0.5;
            let noise = if i % 2 == 0 { 0.15 } else { -0.15 };
            (x, x + noise)
        })
        .collect();
    let treatment_xy: Vec<(f64, f64)> = (0..treatment_n)
        .map(|i| {
            let x = 10.0 + (i as f64) * 0.5;
            let noise = if i % 2 == 0 { 0.15 } else { -0.15 };
            (x, x + 2.60 + noise)
        })
        .collect();

    let (srm_detected, srm_milli_chi2, cuped_variance_reduction_bps, msprt_significant) =
        SrmAndCupedExperimentAnalyzer::analyze_cuped_and_msprt(&control_xy, &treatment_xy, 5_000)
            .map(|r| {
                (
                    r.srm_detected,
                    r.srm_milli_chi2,
                    r.variance_reduction_bps,
                    r.msprt_significant_at_alpha_005,
                )
            })
            .unwrap_or((true, 0, 0, false));

    // 4. Multi-SQL DICOM Study Query + Windows 10 ETW Circular RAM Ring & CPU PMC Sampling
    let study_key = if remapped_study_uid.is_empty() {
        "2.25.1000"
    } else {
        remapped_study_uid.as_str()
    };
    let dicom_sql = DicomBuildingAndExperimentSqlCatalog::select_dicom_study_instances_query(
        sql_dialect,
        DEFAULT_DICOM_PACS_INSTANCES_TABLE,
        study_key,
        "CT",
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (win10_etw_pmc_valid, win10_etw_pmc_c, win10_etw_pmc_ps1) =
        match Windows10EtwKernelPmcTracePlan::new("LindaPacsEtwRing", 256, 64, true) {
            Ok(plan) => (
                true,
                plan.render_win32_etw_pmc_ring_c_snippet(),
                plan.render_windows10_powershell_etw_pmc_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"dicom_part10_roundtrip_ok\":{},\"dicom_phi_scrubbed\":{},\"remapped_study_uid\":{},\"dicomweb_stow_accepted\":{},\"dicomweb_dup_blocked\":{},\"bacnet_life_safety_override_ok\":{},\"matter_authorized\":{},\"matter_error\":{},\"knx_dpt9_centi\":{},\"openfeature_overlap_blocked\":{},\"openfeature_assigned_variant\":{},\"srm_detected\":{},\"srm_milli_chi2\":{},\"cuped_variance_reduction_bps\":{},\"msprt_significant\":{},\"dialect_dicom_study_sql\":{},\"win10_etw_pmc_valid\":{},\"win10_etw_buffering_mode_hex\":\"0x00000400\",\"win10_etw_pmc_info_class\":24,\"win10_etw_pmc_c_snippet\":{},\"win10_etw_pmc_ps1\":{}}}",
        dicom_part10_roundtrip_ok,
        dicom_phi_scrubbed,
        json_str(&remapped_study_uid),
        dicomweb_stow_accepted,
        dicomweb_dup_blocked,
        bacnet_life_safety_override_ok,
        matter_authorized,
        json_str(&matter_error),
        knx_dpt9_centi,
        openfeature_overlap_blocked,
        json_str(&assigned_variant),
        srm_detected,
        srm_milli_chi2,
        cuped_variance_reduction_bps,
        msprt_significant,
        json_str(&dicom_sql),
        win10_etw_pmc_valid,
        json_str(&win10_etw_pmc_c),
        json_str(&win10_etw_pmc_ps1),
    )
}

fn handle_industrial_wallet_aviation(params: &HashMap<String, String>) -> String {
    use industrial_wallet_aviation_sql::{
        IndustrialWalletAndAviationSqlCatalog, DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE,
    };
    use linda_core::ethercat_profinet_tsn_industrial::{
        EtherCatLrWDatagramCodec, Ieee8021QbvTsnTasSchedule, ProfinetRtIocrWatchdog,
        TsnGateControlEntry,
    };
    use linda_core::iata_ndc_arinc_ais_maritime::{
        AisClassAPositionReport, IataOneOrderAndTypeBEngine, ItuR1371AisNmeaCodec,
        OneOrderCouponStatus,
    };
    use linda_core::w3c_did_vc_oid4vp_wallet::{
        BitstringStatusListRevocationRegistry, DidKeyAndWebResolver, Oid4VpPresentationSubmission,
        Oid4VpPresentationVerifier,
    };
    use linda_core::windows_ipc::Windows10LowLatencyNicTsnTuningPlan;
    use std::collections::BTreeMap;

    let actual_wkc: u16 = params
        .get("actual_wkc")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(6);
    let inject_oid4vp_revoked = params
        .get("inject_oid4vp_revoked")
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
    let sql_dialect = dialect::SqlDialect::from_name(
        params
            .get("sql_engine")
            .map(String::as_str)
            .unwrap_or("postgres"),
    )
    .unwrap_or(dialect::SqlDialect::Postgres);

    // 1. IEC 61158 EtherCAT LRW + PROFINET IO RT Watchdog + IEEE 802.1Qbv TSN Schedule
    let expected_wkc: u16 = 6;
    let ethercat_wkc_ok =
        EtherCatLrWDatagramCodec::encode_lrw_pdu(0x11, 0x0001_0000, b"CNC_AXIS_POS", actual_wkc)
            .and_then(|frame| {
                EtherCatLrWDatagramCodec::decode_and_verify_lrw_pdu(&frame, expected_wkc)
            })
            .is_ok();

    let mut wd = ProfinetRtIocrWatchdog::new();
    let profinet_ok = wd.register_iocr(0x8000, 1_000_000, 3).is_ok()
        && wd
            .ingest_cyclic_rt_frame(0x8000, 1_024, 0x35, 100_000)
            .is_ok()
        && !wd.is_watchdog_tripped(0x8000, 500_000);

    let (tsn_tc7_open, tsn_guard_band_blocked) = Ieee8021QbvTsnTasSchedule::compile(
        1_000_000,
        15_000,
        vec![
            TsnGateControlEntry {
                gate_states_mask: 0x80,
                interval_ns: 250_000,
            },
            TsnGateControlEntry {
                gate_states_mask: 0x7F,
                interval_ns: 735_000,
            },
            TsnGateControlEntry {
                gate_states_mask: 0x00,
                interval_ns: 15_000,
            },
        ],
    )
    .map(|sched| {
        (
            sched.can_transmit_at(7, 10_000, 12_300),
            !sched.can_transmit_at(7, 242_000, 12_300),
        )
    })
    .unwrap_or((false, false));

    // 2. W3C DID (did:key + did:web) + Bitstring Status List + OpenID4VP Holder-Binding
    let holder_did = DidKeyAndWebResolver::encode_did_key([0xED, 0x01], &[0x42u8; 32])
        .unwrap_or_else(|_| String::new());
    let did_key_ok = DidKeyAndWebResolver::resolve(&holder_did).is_ok();
    let did_web_url = DidKeyAndWebResolver::resolve("did:web:eudi.gob.es:issuers:pid")
        .ok()
        .and_then(|d| d.https_document_url)
        .unwrap_or_default();

    let mut status_list =
        BitstringStatusListRevocationRegistry::new(1_024).unwrap_or_else(|_| unreachable!());
    if inject_oid4vp_revoked {
        let _ = status_list.set_status(42, true);
    }

    let secret = *b"0123456789abcdef0123456789abcdef";
    let (oid4vp_verified, oid4vp_error) =
        match Oid4VpPresentationVerifier::new("https://rp.salud.es/oid4vp", &secret) {
            Ok(mut verifier) => {
                let nonce = "nonce-eudi-workbench-51";
                verifier.register_challenge_nonce(nonce);
                let kb_mac = verifier.compute_holder_binding_mac(
                    &holder_did,
                    "https://rp.salud.es/oid4vp",
                    nonce,
                    42,
                );
                let mut claims = BTreeMap::new();
                claims.insert("family_name".to_owned(), "Garcia".to_owned());
                claims.insert("resident_country".to_owned(), "ES".to_owned());
                let sub = Oid4VpPresentationSubmission {
                    holder_did,
                    audience_client_id: "https://rp.salud.es/oid4vp".to_owned(),
                    challenge_nonce: nonce.to_owned(),
                    status_list_index: 42,
                    disclosed_claims: claims,
                    holder_binding_mac: kb_mac,
                };
                match verifier.verify_presentation(&sub, &status_list, &["family_name"]) {
                    Ok(_) => (true, String::new()),
                    Err(e) => (false, e.to_string()),
                }
            }
            Err(e) => (false, e.to_string()),
        };

    // 3. IATA NDC / ONE Order + ARINC Type-B + ITU-R M.1371 AIS Class A NMEA 0183
    let mut iata_eng = IataOneOrderAndTypeBEngine::new();
    let ndc_flown_finality_ok = iata_eng.issue_coupon("IB-ORDER-2026-51", 1).is_ok()
        && iata_eng
            .transition_coupon("IB-ORDER-2026-51", 1, OneOrderCouponStatus::CheckedIn)
            .is_ok()
        && iata_eng
            .transition_coupon("IB-ORDER-2026-51", 1, OneOrderCouponStatus::Flown)
            .is_ok()
        && iata_eng
            .transition_coupon("IB-ORDER-2026-51", 1, OneOrderCouponStatus::Refunded)
            .is_err();
    let arinc_telegram = IataOneOrderAndTypeBEngine::format_arinc_type_b_telegram(
        "QD",
        "BCNKKIB",
        "MADOOIB",
        "BPM/IB3412/01NOV",
    )
    .unwrap_or_default();

    let ais_report = AisClassAPositionReport {
        message_type: 1,
        mmsi: 224_551_000,
        nav_status: 0,
        sog_deciknots: 145,
        longitude_micro_deg: -5_435_000,
        latitude_micro_deg: 36_140_000,
        cog_decideg: 2_715,
    };
    let ais_nmea_sentence = ItuR1371AisNmeaCodec::encode_class_a_aivdm(&ais_report);
    let ais_roundtrip_ok = ItuR1371AisNmeaCodec::decode_class_a_aivdm(&ais_nmea_sentence)
        .is_ok_and(|dec| dec == ais_report);

    // 4. Multi-SQL OID4VP Query + Windows 10 Low-Latency NIC / TSN Tuning Plan #45
    let oid4vp_sql = IndustrialWalletAndAviationSqlCatalog::select_oid4vp_audits_by_verifier_query(
        sql_dialect,
        DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE,
        "https://rp.salud.es/oid4vp",
        "VERIFIED",
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (win10_nic_tsn_valid, win10_nic_tsn_c, win10_nic_tsn_ps1) =
        match Windows10LowLatencyNicTsnTuningPlan::new("Ethernet-TSN0", 5_000, true, true) {
            Ok(plan) => (
                true,
                plan.render_win32_nic_tsn_tuning_c_snippet(),
                plan.render_windows10_powershell_nic_tsn_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"ethercat_wkc_ok\":{},\"profinet_ok\":{},\"tsn_tc7_open\":{},\"tsn_guard_band_blocked\":{},\"did_key_ok\":{},\"did_web_url\":{},\"oid4vp_verified\":{},\"oid4vp_error\":{},\"ndc_flown_finality_ok\":{},\"arinc_telegram\":{},\"ais_nmea_sentence\":{},\"ais_roundtrip_ok\":{},\"dialect_oid4vp_sql\":{},\"win10_nic_tsn_valid\":{},\"win10_sio_udp_connreset_hex\":\"0x9800000C\",\"win10_timer_resolution_100ns\":5000,\"win10_nic_tsn_c_snippet\":{},\"win10_nic_tsn_ps1\":{}}}",
        ethercat_wkc_ok,
        profinet_ok,
        tsn_tc7_open,
        tsn_guard_band_blocked,
        did_key_ok,
        json_str(&did_web_url),
        oid4vp_verified,
        json_str(&oid4vp_error),
        ndc_flown_finality_ok,
        json_str(&arinc_telegram),
        json_str(&ais_nmea_sentence),
        ais_roundtrip_ok,
        json_str(&oid4vp_sql),
        win10_nic_tsn_valid,
        json_str(&win10_nic_tsn_c),
        json_str(&win10_nic_tsn_ps1),
    )
}

fn handle_media_broadcast_jmap(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::c2pa_jumbf_media_provenance::{
        C2paClaimManifestVerifier, C2paDigitalSourceType, JumbfSuperBoxCodec, C2PA_CLAIM_V2_UUID,
    };
    use linda_core::caldav_jmap_sieve_groupware::{
        ICalFrequency, ICalRecurrenceSpec, Rfc5228SieveMailFilterVm,
        Rfc5545ICalRruleAndFreeBusyEngine, Rfc8620JmapDeltaSyncEngine, SieveAction, SieveCondition,
        SieveRule,
    };
    use linda_core::smp2110_ptp_scte35_broadcast::{
        RistMainProfileArqBuffer, Scte35SpliceInfoSectionCodec, Scte35SpliceInsertCue,
        Smpte211021VrxBufferModel, St2110SampleRowHeader,
    };
    use linda_core::windows_ipc::Windows10Direct3D11HardwareVideoDxgiPlan;
    use media_broadcast_jmap_sql::{
        MediaBroadcastAndJmapSqlCatalog, DEFAULT_JMAP_STATE_CHANGES_TABLE,
    };
    use std::collections::{BTreeMap, BTreeSet};

    let burst_packets: u32 = params
        .get("burst_packets")
        .and_then(|s| s.parse().ok())
        .unwrap_or(12);
    let inject_c2pa_tamper = params
        .get("inject_c2pa_tamper")
        .map(|s| s == "true")
        .unwrap_or(false);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let sql_dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);

    // 1. C2PA v2.1 + ISO/IEC 19566-5 JUMBF SuperBox + EU AI Act Art. 50 Disclosure
    let jumbf_ok = JumbfSuperBoxCodec::encode_superbox(
        C2PA_CLAIM_V2_UUID,
        "c2pa.claim",
        *b"cbor",
        b"\xa1dc2pa\x80",
    )
    .and_then(|raw| JumbfSuperBoxCodec::decode_superbox(&raw))
    .is_ok_and(|dec| dec.label == "c2pa.claim" && dec.type_uuid == C2PA_CLAIM_V2_UUID);

    let verifier = match C2paClaimManifestVerifier::new(
        "Linda_C2PA_Provenance_Engine/1.0",
        b"0123456789abcdef0123456789abcdef",
    ) {
        Ok(v) => v,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };

    let mut media_asset = Vec::new();
    media_asset.extend_from_slice(b"\xFF\xD8\xFF\xE0JFIF_HEADER!");
    let excl_offset = media_asset.len();
    media_asset.extend_from_slice(b"JUMBF_EMBEDDED_24_BYTES!");
    media_asset.extend_from_slice(b"AUTHENTIC_4K60_BROADCAST_PIXELS!");

    let mut assertions = BTreeMap::new();
    assertions.insert(
        "self#jumbf=/c2pa/urn:uuid:52/c2as/c2pa.actions.v2".to_owned(),
        b"{\"actions\":[{\"action\":\"c2pa.created\"}]}".to_vec(),
    );

    let eu_ai_act_blocked_undisclosed = verifier
        .sign_claim(
            "urn:uuid:52-undisclosed",
            &media_asset,
            (excl_offset, 24),
            C2paDigitalSourceType::DigitalCapture,
            Some("Undisclosed-Diffusion-XL"),
            &assertions,
        )
        .is_err();

    let signed_claim = match verifier.sign_claim(
        "urn:uuid:52-c2pa-manifest",
        &media_asset,
        (excl_offset, 24),
        C2paDigitalSourceType::TrainedAlgorithmicMedia,
        Some("Linda-Vision-XL-2026"),
        &assertions,
    ) {
        Ok(c) => c,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    media_asset[excl_offset + 1] ^= 0xAA; // inside JUMBF exclusion -> stays valid
    if inject_c2pa_tamper {
        let last = media_asset.len() - 1;
        media_asset[last] ^= 0x01; // pixel tamper outside exclusion -> rejected!
    }
    let (c2pa_verified, c2pa_error) =
        match verifier.verify_claim(&signed_claim, &media_asset, &assertions) {
            Ok(()) => (true, String::new()),
            Err(e) => (false, e.to_string()),
        };

    // 2. SMPTE ST 2110-20/21 VRX + ANSI/SCTE 35 + RIST Main Profile ARQ
    let st2110_srd_ok = St2110SampleRowHeader {
        extended_seq_high16: 0x0052,
        srd_length_bytes: 1_280,
        field_id_second: false,
        row_number: 1_079,
        srd_offset_pixels: 0,
    };
    let st2110_srd_roundtrip_ok =
        St2110SampleRowHeader::decode(&st2110_srd_ok.encode()).is_ok_and(|d| d == st2110_srd_ok);

    let mut vrx = match Smpte211021VrxBufferModel::new(16, 10_000) {
        Ok(m) => m,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let mut vrx_compliant = true;
    for pkt in 0..burst_packets.min(64) {
        if vrx.ingest_rtp_packet(u64::from(pkt) * 100).is_err() {
            vrx_compliant = false;
            break;
        }
    }

    let scte_cue = Scte35SpliceInsertCue {
        splice_event_id: 0x4000_0052,
        out_of_network: true,
        pts_time_90khz: 8_100_000,
        break_duration_90khz: 2_700_000,
        auto_return: true,
        unique_program_id: 101,
    };
    let scte_wire = Scte35SpliceInfoSectionCodec::encode_splice_insert(&scte_cue);
    let scte35_roundtrip_ok =
        Scte35SpliceInfoSectionCodec::decode_splice_insert(&scte_wire).is_ok_and(|d| d == scte_cue);
    let hls_daterange = Scte35SpliceInfoSectionCodec::render_hls_daterange_tag(&scte_cue);

    let mut rist_rx = match RistMainProfileArqBuffer::new(64) {
        Ok(r) => r,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = rist_rx.receive_rtp_packet(200, vec![1; 8]);
    let rist_nacks = rist_rx.receive_rtp_packet(203, vec![4; 8]);
    let rist_arq_gap_detected = rist_nacks == vec![201, 202];

    // 3. IETF RFC 8620 JMAP + RFC 5545 CalDAV RRULE + RFC 5228 Sieve
    let mut jmap = match Rfc8620JmapDeltaSyncEngine::new(32) {
        Ok(j) => j,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let s0 = jmap.current_state();
    let _ = jmap.record_created("M-5201");
    let _ = jmap.record_updated("M-5201");
    let _ = jmap.record_created("M-temp");
    let _ = jmap.record_destroyed("M-temp");
    let jmap_delta_collapsed_ok = jmap.changes_since(&s0).is_ok_and(|d| {
        d.created == vec!["M-5201".to_owned()] && d.updated.is_empty() && d.destroyed.is_empty()
    });

    let mut caldav = Rfc5545ICalRruleAndFreeBusyEngine::new();
    let mut exdates = BTreeSet::new();
    exdates.insert(1_700_086_400);
    let caldav_booked = caldav
        .schedule_recurring_series(
            "studio-uhd-01",
            "uid-live-feed",
            1_700_000_000,
            3_600,
            ICalRecurrenceSpec {
                freq: ICalFrequency::Daily,
                interval: 1,
                count: 3,
            },
            &exdates,
        )
        .unwrap_or(0);
    let caldav_conflict_blocked = caldav
        .schedule_recurring_series(
            "studio-uhd-01",
            "uid-overlap",
            1_700_173_000,
            1_800,
            ICalRecurrenceSpec {
                freq: ICalFrequency::Daily,
                interval: 1,
                count: 1,
            },
            &BTreeSet::new(),
        )
        .is_err();

    let sieve = Rfc5228SieveMailFilterVm::new(
        2,
        vec![SieveRule {
            condition: SieveCondition::HeaderContains {
                header: "Subject".to_owned(),
                needle: "Alerta".to_owned(),
            },
            action: SieveAction::VacationReply {
                subject: "Guardia Broadcast".to_owned(),
            },
            stop_processing: false,
        }],
    );
    let mut list_hdrs = BTreeMap::new();
    list_hdrs.insert("subject".to_owned(), "Alerta MCR".to_owned());
    list_hdrs.insert("list-id".to_owned(), "<mcr.linda.tv>".to_owned());
    let sieve_vacation_loop_suppressed = sieve
        .evaluate_message(&list_hdrs, 512)
        .is_ok_and(|acts| acts == vec![SieveAction::Keep]);

    // 4. Multi-SQL JMAP State Changes + Windows 10 Direct3D 11 Video / DXGI Plan #46
    let dialect_jmap_sql = MediaBroadcastAndJmapSqlCatalog::select_jmap_changes_since_query(
        sql_dialect,
        DEFAULT_JMAP_STATE_CHANGES_TABLE,
        "acct-madrid-01",
        "Email",
        10,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (win10_dxgi_valid, win10_dxgi_c, win10_dxgi_ps1) =
        match Windows10Direct3D11HardwareVideoDxgiPlan::new("Linda-ST2110-D3D11", 1, true, true) {
            Ok(plan) => (
                true,
                plan.render_win32_d3d11_dxgi_video_c_snippet(),
                plan.render_windows10_powershell_dxgi_hwsch_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"jumbf_ok\":{},\"eu_ai_act_blocked_undisclosed\":{},\"c2pa_verified\":{},\"c2pa_error\":{},\"st2110_srd_roundtrip_ok\":{},\"vrx_compliant\":{},\"scte35_roundtrip_ok\":{},\"hls_daterange\":{},\"rist_arq_gap_detected\":{},\"jmap_delta_collapsed_ok\":{},\"caldav_booked\":{},\"caldav_conflict_blocked\":{},\"sieve_vacation_loop_suppressed\":{},\"dialect_jmap_sql\":{},\"win10_dxgi_valid\":{},\"win10_d3d11_video_hex\":\"0x00000800\",\"win10_dxgi_waitable_hex\":\"0x00000040\",\"win10_dxgi_c_snippet\":{},\"win10_dxgi_ps1\":{}}}",
        jumbf_ok,
        eu_ai_act_blocked_undisclosed,
        c2pa_verified,
        json_str(&c2pa_error),
        st2110_srd_roundtrip_ok,
        vrx_compliant,
        scte35_roundtrip_ok,
        json_str(&hls_daterange),
        rist_arq_gap_detected,
        jmap_delta_collapsed_ok,
        caldav_booked,
        caldav_conflict_blocked,
        sieve_vacation_loop_suppressed,
        json_str(&dialect_jmap_sql),
        win10_dxgi_valid,
        json_str(&win10_dxgi_c),
        json_str(&win10_dxgi_ps1),
    )
}

fn handle_telco_spatial_zk(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::ngap_5gsa_sba_diameter_slicing::{
        CamaraQodSessionManager, CamaraQodStatus, CamaraQosProfile, Nas5gsCountSecurityEngine,
        SbaNrfSliceAdmissionEngine, SnssaiSliceId,
    };
    use linda_core::spatial_rtree_h3_geojson_isobus::{
        HilbertSpatialIndexEngine, Iso11783IsobusTelemetryCodec, OgcWkbAndRfc7946SpatialCodec,
        Wgs84Point,
    };
    use linda_core::windows_ipc::Windows10HyperVEnclaveSocketHvsockPlan;
    use linda_core::zk_pedersen_range_confidential_ledger::{
        ConfidentialNullifierRegistry, PedersenConfidentialBalanceEngine,
    };
    use std::collections::BTreeSet;
    use telco_spatial_zk_sql::{
        Telco5gSpatialAndZkLedgerSqlCatalog, DEFAULT_SPATIAL_HILBERT_GEOFENCES_TABLE,
    };

    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let sql_dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);
    let nas_count: u32 = params
        .get("nas_count")
        .and_then(|v| v.parse().ok())
        .unwrap_or(11);
    let inject_zk_replay = params
        .get("inject_zk_replay")
        .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");

    // 1. 3GPP 5G SA SBA Slicing + NAS-5GS Security/SUCI + GSMA CAMARA QoD
    let urllc_slice = match SnssaiSliceId::new(2, Some(0x010203)) {
        Ok(s) => s,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let sba_binding = format!(
        "3gpp-Sbi-Binding: bl=amf-set;snssai={}",
        urllc_slice.render_3gpp_urn()
    );
    let mut nrf = SbaNrfSliceAdmissionEngine::new();
    let _ = nrf.register_slice(urllc_slice, 2, 100_000);
    let mut scopes = BTreeSet::new();
    scopes.insert("nsmf-pdusession".to_owned());
    let _ = nrf.admit_pdu_session(urllc_slice, &scopes, 82, 25_000);

    let mut nas = match Nas5gsCountSecurityEngine::new(b"linda-5g-k-nas-int-secret-key-53") {
        Ok(g) => g,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let pdu_payload = b"\x7E\x00\x41\x79\x00\x0D";
    let mac10 = nas
        .compute_nas_mac32(10, 1, true, pdu_payload)
        .unwrap_or([0; 4]);
    let supi_blocked = nas
        .verify_uplink_nas_pdu("imsi-214070123456789", 10, 1, pdu_payload, mac10)
        .is_err();
    let suci_id = "suci-0-214-07-0001-1-0-8899aabbccdd";
    let suci_valid = nas
        .verify_uplink_nas_pdu(suci_id, 10, 1, pdu_payload, mac10)
        .is_ok();
    let mac_probe = nas
        .compute_nas_mac32(nas_count, 1, true, pdu_payload)
        .unwrap_or([0; 4]);
    let (nas_count_accepted, nas_error) =
        match nas.verify_uplink_nas_pdu(suci_id, nas_count, 1, pdu_payload, mac_probe) {
            Ok(new_cnt) => (new_cnt == nas_count, String::new()),
            Err(e) => (false, e.to_string()),
        };

    let mut camara = CamaraQodSessionManager::new();
    let _ = camara.create_session("qod-5301", CamaraQosProfile::QosE, 600);
    let camara_5qi = if camara
        .transition_session("qod-5301", CamaraQodStatus::Available)
        .is_ok()
    {
        7_u8
    } else {
        0_u8
    };

    // 2. OGC WKB + RFC 7946 GeoJSON + Order-16 Hilbert Geofencing + ISO 11783 ISOBUS
    let madrid = match Wgs84Point::new(-3.7038, 40.4168) {
        Ok(p) => p,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let wkb = OgcWkbAndRfc7946SpatialCodec::encode_point_wkb(madrid);
    let wkb_roundtrip_ok =
        OgcWkbAndRfc7946SpatialCodec::decode_point_wkb(&wkb).is_ok_and(|d| d == madrid);

    let ccw_parcel = match (
        Wgs84Point::new(-6.0, 39.0),
        Wgs84Point::new(-5.5, 39.0),
        Wgs84Point::new(-5.5, 39.8),
        Wgs84Point::new(-6.0, 39.8),
    ) {
        (Ok(p0), Ok(p1), Ok(p2), Ok(p3)) => vec![p0, p1, p2, p3, p0],
        _ => Vec::new(),
    };
    let mut cw_ring = ccw_parcel.clone();
    cw_ring.reverse();
    let rfc7946_cw_rejected =
        OgcWkbAndRfc7946SpatialCodec::encode_rfc7946_polygon_wkb(&[cw_ring]).is_err();

    let madronera = Wgs84Point::new(-5.8562, 39.4239).unwrap_or(madrid);
    let hilbert_key = HilbertSpatialIndexEngine::hilbert_key_order16(madronera);
    let geofence_hit_count = usize::from(HilbertSpatialIndexEngine::ring_contains_point(
        &ccw_parcel,
        madronera,
    ));
    let isobus_rpm_deci = Iso11783IsobusTelemetryCodec::decode_can29_id(0x0CF0_0400)
        .ok()
        .filter(|h| h.pgn == 61_444)
        .and_then(|_| {
            Iso11783IsobusTelemetryCodec::validate_vra_prescription_rate(18_000, 5_000, 50_000).ok()
        })
        .unwrap_or(0);

    // 3. Zero-Knowledge Pedersen + 16-bit Fiat-Shamir Range Proof + Nullifier / IVMS101 Ledger
    let zk_eng = PedersenConfidentialBalanceEngine::new();
    let r_out_1 = 1_234_567_u64;
    let r_out_2 = 7_654_321_u64;
    let r_fee = 100_000_u64;
    let r_in = r_out_1 + r_out_2 + r_fee;
    let c_in = zk_eng.commit(1_000, r_in);
    let c_out_1 = zk_eng.commit(640, r_out_1);
    let c_out_2 = zk_eng.commit(350, r_out_2);
    let c_fee = zk_eng.commit(10, r_fee);
    let balance_ok = zk_eng
        .verify_homomorphic_balance(&[c_in], &[c_out_1, c_out_2], c_fee)
        .is_ok();
    let proof_1 = match zk_eng.prove_range_u16(640, r_out_1, "ctx-53-1") {
        Ok(p) => p,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let proof_2 = match zk_eng.prove_range_u16(350, r_out_2, "ctx-53-2") {
        Ok(p) => p,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let range_proofs_valid = balance_ok
        && zk_eng
            .verify_range_u16(c_out_1, &proof_1, "ctx-53-1")
            .is_ok()
        && zk_eng
            .verify_range_u16(c_out_2, &proof_2, "ctx-53-2")
            .is_ok();

    let mut nullifier_reg = ConfidentialNullifierRegistry::new();
    let vk = b"auditor-ivms101-viewing-key-2026";
    let ivms_tag = ConfidentialNullifierRegistry::compute_ivms101_disclosure_tag(
        vk,
        "959800MADRIDVASPLEI1",
        "529900FRANKFURTLEI02",
        c_in,
    )
    .unwrap_or([0; 32]);
    let ivms_ok = ConfidentialNullifierRegistry::verify_ivms101_disclosure_tag(
        vk,
        "959800MADRIDVASPLEI1",
        "529900FRANKFURTLEI02",
        c_in,
        &ivms_tag,
    )
    .is_ok();
    let first_spend_ok = nullifier_reg
        .spend_note_nullifier(b"spend-secret-53", c_in)
        .is_ok()
        && ivms_ok;
    let (zk_transfer_verified, zk_error) = if inject_zk_replay {
        match nullifier_reg.spend_note_nullifier(b"spend-secret-53", c_in) {
            Ok(_) => (true, String::new()),
            Err(e) => (false, e.to_string()),
        }
    } else {
        (first_spend_ok, String::new())
    };

    // 4. Multi-SQL Hilbert Geofence Window + Windows 10 Hyper-V Socket AF_HYPERV & VBS Enclave Plan #47
    let dialect_zk_sql =
        Telco5gSpatialAndZkLedgerSqlCatalog::select_hilbert_window_geofences_query(
            sql_dialect,
            DEFAULT_SPATIAL_HILBERT_GEOFENCES_TABLE,
            1_000_000,
            2_000_000,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_hvsock_valid, win10_hvsock_c, win10_hvsock_ps1) =
        match Windows10HyperVEnclaveSocketHvsockPlan::new("Linda-5G-ZK-Enclave", 256, 2_500, true) {
            Ok(plan) => (
                true,
                plan.render_win32_hvsocket_vbs_enclave_c_snippet(),
                plan.render_windows10_powershell_hvsocket_vbs_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"sba_binding\":{},\"supi_blocked\":{},\"suci_valid\":{},\"nas_count_accepted\":{},\"nas_error\":{},\"camara_5qi\":{},\"wkb_roundtrip_ok\":{},\"rfc7946_cw_rejected\":{},\"hilbert_key\":{},\"geofence_hit_count\":{},\"isobus_rpm_deci\":{},\"range_proofs_valid\":{},\"zk_transfer_verified\":{},\"zk_error\":{},\"dialect_zk_sql\":{},\"win10_hvsock_valid\":{},\"win10_af_hyperv\":34,\"win10_vbs_enclave_hex\":\"0x00000010\",\"win10_hvsock_c_snippet\":{},\"win10_hvsock_ps1\":{}}}",
        json_str(&sba_binding),
        supi_blocked,
        suci_valid,
        nas_count_accepted,
        json_str(&nas_error),
        camara_5qi,
        wkb_roundtrip_ok,
        rfc7946_cw_rejected,
        hilbert_key,
        geofence_hit_count,
        isobus_rpm_deci,
        range_proofs_valid,
        zk_transfer_verified,
        json_str(&zk_error),
        json_str(&dialect_zk_sql),
        win10_hvsock_valid,
        json_str(&win10_hvsock_c),
        json_str(&win10_hvsock_ps1),
    )
}

fn handle_lakehouse_regtech_mls(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use lakehouse_regtech_mls_sql::{
        LakehouseRegtechAndMlsPrivacySqlCatalog, DEFAULT_ICEBERG_V2_SNAPSHOTS_TABLE,
    };
    use linda_core::arrow_ipc_parquet_iceberg_lakehouse::{
        ArrowIpcRecordBatchCodec, IcebergOperation, IcebergV2SnapshotCatalog,
        ParquetRowGroupPruner, ARROW_DEFAULT_BUFFER_ALIGNMENT,
    };
    use linda_core::mls_rfc9420_oblivious_http_privacy::{
        MlsRfc9420TreeKemGroup, Rfc9458ObliviousHttpRelayGuard,
        Rfc9576PrivacyPassRedemptionVerifier,
    };
    use linda_core::windows_ipc::Windows10NvmeProtocolCommandPassthroughPlan;
    use linda_core::xbrl_basel_emir_regtech_risk::{
        EmirActionType, EmirRefitUtiAndMifirGate, FrtbMarketAndSaCcrRiskEngine,
        XbrlCalculationLinkbaseVerifier,
    };

    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let sql_dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);
    let expected_seq: u64 = params
        .get("iceberg_expected_seq")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let inject_pp_replay = params
        .get("inject_privacy_pass_replay")
        .map(|s| s == "true")
        .unwrap_or(false);

    // 1. Apache Arrow 64B IPC + Parquet 256-bit Split-Block Bloom Filter + Iceberg v2 CAS
    let arrow_vals = vec![Some(101_i64), None, Some(-500), Some(99_999)];
    let arrow_roundtrip_ok = ArrowIpcRecordBatchCodec::new(ARROW_DEFAULT_BUFFER_ALIGNMENT)
        .and_then(|codec| codec.encode_int64_batch("settlement_cents", &arrow_vals))
        .and_then(|wire| ArrowIpcRecordBatchCodec::decode_int64_batch(&wire))
        .map(|decoded| decoded.values == arrow_vals && decoded.null_count == 1)
        .unwrap_or(false);

    let parquet_pruned_absent = ParquetRowGroupPruner::new(1_000, 50_000, 0, 16)
        .map(|mut pruner| {
            for k in [1_000_i64, 12_345, 27_777, 50_000] {
                pruner.insert_i64(k);
            }
            !pruner.can_prune_equality(12_345) && pruner.can_prune_equality(33_333)
        })
        .unwrap_or(false);

    let mut iceberg = match IcebergV2SnapshotCatalog::new("finance.emir_trades") {
        Ok(c) => c,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let expected_parent = if expected_seq == 0 {
        None
    } else {
        Some(expected_seq)
    };
    let (iceberg_cas_accepted, iceberg_live_rows, iceberg_error) = match iceberg.commit_snapshot(
        2_026_110_201,
        expected_parent,
        IcebergOperation::RowLevelDelete,
        "s3://lakehouse/emir_trades/metadata/snap-01.avro",
        10_000,
        35,
    ) {
        Ok(snap) => (
            snap.sequence_number == 1,
            snap.net_live_row_delta(),
            String::new(),
        ),
        Err(e) => (false, 0, e.to_string()),
    };

    // 2. XBRL 2.1 Exact i128 Linkbase + Basel III/IV FRTB ES(97.5%) / SA-CCR + EMIR Refit LEI/UTI
    let mut xbrl = XbrlCalculationLinkbaseVerifier::new();
    xbrl.record_fact("ifrs-full:Assets", 100_000_000);
    xbrl.record_fact("ifrs-full:CurrentAssets", 42_000_000);
    xbrl.record_fact("ifrs-full:NoncurrentAssets", 58_000_000);
    let _ = xbrl.add_calculation_arc("ifrs-full:Assets", "ifrs-full:CurrentAssets", 1);
    let _ = xbrl.add_calculation_arc("ifrs-full:Assets", "ifrs-full:NoncurrentAssets", 1);
    let xbrl_balanced = xbrl.verify_all_summations(0).is_ok();

    let mut pnls = vec![15_000_i128; 38];
    pnls.push(-160_000);
    pnls.push(-200_000);
    let (frtb_es_minor, saccr_ead_minor) = FrtbMarketAndSaCcrRiskEngine::evaluate_portfolio_risk(
        &pnls, 9_750, 500_000, 300_000, 100_000,
    )
    .map(|r| (r.expected_shortfall_minor, r.saccr_ead_minor))
    .unwrap_or((0, 0));

    let mut emir_gate = EmirRefitUtiAndMifirGate::new();
    let emir_valid = emir_gate
        .record_trade_event("959800MADRIDBANK0019IRS2026110200054", EmirActionType::Newt)
        .is_ok();

    // 3. IETF RFC 9420 MLS TreeKEM + RFC 9458 Oblivious HTTP + RFC 9576 Privacy Pass
    let mut mls = match MlsRfc9420TreeKemGroup::new("mls-regtech-room-54", 8) {
        Ok(g) => g,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = mls.add_member_leaf(0, "kp-alice-54", b"alice-init");
    let _ = mls.add_member_leaf(2, "kp-carol-54", b"carol-init");
    let (mls_epoch, dpath) = mls
        .commit_update_path(2, b"carol-pcs-ratchet-54")
        .unwrap_or((0, Vec::new()));

    let mut ohttp = Rfc9458ObliviousHttpRelayGuard::new();
    let pkt = Rfc9458ObliviousHttpRelayGuard::encode_ohttp_request(
        7,
        [0x54_u8; 32],
        b"POST /v1/emir/report HTTP/1.1\r\n\r\n",
    );
    let ohttp_ok = ohttp
        .verify_gateway_encapsulation(&[("Content-Type", "message/ohttp-req")], &pkt)
        .is_ok();

    let mut pp_vault = match Rfc9576PrivacyPassRedemptionVerifier::new(
        b"linda-privacypass-issuer-2026-54",
        0x2A,
    ) {
        Ok(v) => v,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let nonce = [0x54_u8; 32];
    let chal = *b"POST /v1/mls/keypackage|es-mad54";
    let auth = pp_vault.compute_token_authenticator(nonce, chal);
    let first_pp_ok = pp_vault.verify_and_redeem_token(nonce, chal, &auth).is_ok();
    let (privacy_pass_accepted, privacy_pass_error) = if inject_pp_replay {
        match pp_vault.verify_and_redeem_token(nonce, chal, &auth) {
            Ok(()) => (true, String::new()),
            Err(e) => (false, e.to_string()),
        }
    } else {
        (first_pp_ok, String::new())
    };

    // 4. Multi-SQL Iceberg v2 Time-Travel + Windows 10 StorNVMe Protocol Command Plan #48
    let dialect_iceberg_sql =
        LakehouseRegtechAndMlsPrivacySqlCatalog::select_iceberg_snapshots_up_to_sequence_query(
            sql_dialect,
            DEFAULT_ICEBERG_V2_SNAPSHOTS_TABLE,
            "finance.emir_trades",
            10,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_nvme_valid, win10_nvme_c, win10_nvme_ps1) =
        match Windows10NvmeProtocolCommandPassthroughPlan::new("linda-lakehouse-nvme", 1, 256, true)
        {
            Ok(plan) => (
                true,
                plan.render_win32_nvme_passthrough_c_snippet(),
                plan.render_windows10_powershell_stornvme_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"arrow_roundtrip_ok\":{},\"parquet_pruned_absent\":{},\"iceberg_cas_accepted\":{},\"iceberg_live_rows\":{},\"iceberg_error\":{},\"xbrl_balanced\":{},\"frtb_es_minor\":{},\"saccr_ead_minor\":{},\"emir_valid\":{},\"mls_direct_path\":{:?},\"mls_epoch\":{},\"ohttp_ok\":{},\"privacy_pass_accepted\":{},\"privacy_pass_error\":{},\"dialect_iceberg_sql\":{},\"win10_nvme_valid\":{},\"win10_stornvme_ioctl_hex\":\"0x002DD380\",\"win10_direct_flags_hex\":\"0xC0000000\",\"win10_nvme_c_snippet\":{},\"win10_nvme_ps1\":{}}}",
        arrow_roundtrip_ok,
        parquet_pruned_absent,
        iceberg_cas_accepted,
        iceberg_live_rows,
        json_str(&iceberg_error),
        xbrl_balanced,
        frtb_es_minor,
        saccr_ead_minor,
        emir_valid,
        dpath,
        mls_epoch,
        ohttp_ok,
        privacy_pass_accepted,
        json_str(&privacy_pass_error),
        json_str(&dialect_iceberg_sql),
        win10_nvme_valid,
        json_str(&win10_nvme_c),
        json_str(&win10_nvme_ps1),
    )
}

fn handle_netsec_cxl_dora(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::bgp4_rpki_roapfx_netflow_ipfix::{
        Bgp4BestPathAndFlapDampener, Bgp4RouteCandidate, BgpOriginKind, IpfixIpv4FlowRecord,
        IpfixRfc7011FlowCodec, RovValidity, RpkiRovPrefixTable,
    };
    use linda_core::dora_nis2_oscal_cyber_resilience::{
        CvssV40Severity, CvssV40VectorScorer, DoraAndNis2IncidentEngine,
        NistOscal112AssessmentVerifier, OscalFindingState, OscalPoamMilestone,
    };
    use linda_core::rdma_rocev2_nvmeof_cxl_tiered_mem::{
        Cxl3TieredMemoryPlanner, CxlMemoryTier, NvmeOverFabricsTcpFramer, RoceQpState,
        RoceV2QueuePairEngine, RDMA_ACCESS_LOCAL_WRITE, RDMA_ACCESS_REMOTE_WRITE,
    };
    use linda_core::windows_ipc::Windows10NetworkDirectNdkpiRdmaPlan;
    use netsec_cxl_dora_sql::{
        NetsecBgpCxlAndDoraOscalSqlCatalog, DEFAULT_DORA_NIS2_OSCAL_INCIDENTS_TABLE,
    };
    use std::net::Ipv4Addr;

    let announced_prefix_len = params
        .get("announced_prefix_len")
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(23);
    let dora_elapsed_hours = params
        .get("dora_elapsed_hours")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(2);
    let sql_dialect = params
        .get("sql_engine")
        .and_then(|s| SqlDialect::from_name(s))
        .unwrap_or(SqlDialect::Postgres);

    // 1. Carrier BGP-4 Best-Path + RPKI ROV (ROA 198.51.100.0/22 maxLength /23 AS64501) + IPFIX RFC 7011
    let mut rov = RpkiRovPrefixTable::new();
    let _ = rov.insert_vrp(Ipv4Addr::new(198, 51, 100, 0), 22, 23, 64_501);
    let rov_validity = rov
        .validate_route_origin(Ipv4Addr::new(198, 51, 102, 0), announced_prefix_len, 64_501)
        .unwrap_or(RovValidity::NotFound);
    let rpki_rov_valid = rov_validity == RovValidity::Valid;

    let bgp = match Bgp4BestPathAndFlapDampener::new(65_001, true) {
        Ok(b) => b,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let candidates = vec![Bgp4RouteCandidate {
        path_id: "transit-es-caceres-1".to_owned(),
        prefix: Ipv4Addr::new(198, 51, 102, 0),
        prefix_len: announced_prefix_len,
        weight: 0,
        local_pref: 200,
        locally_originated: false,
        as_path: vec![65_010, 64_501],
        origin: BgpOriginKind::Igp,
        med: 10,
        is_ebgp: true,
        igp_metric_to_nexthop: 5,
        peer_bgp_id: Ipv4Addr::new(10, 55, 0, 1),
    }];
    let (bgp_route_accepted, bgp_error) = match bgp.select_best_path(&candidates, &rov) {
        Ok(best) => (best.path_id == "transit-es-caceres-1", String::new()),
        Err(e) => (false, e.to_string()),
    };

    let mut ipfix_codec = IpfixRfc7011FlowCodec::new();
    let flows = vec![IpfixIpv4FlowRecord {
        src_ip: Ipv4Addr::new(10, 55, 1, 10),
        dst_ip: Ipv4Addr::new(198, 51, 102, 9),
        octet_delta_count: 256_000,
        packet_delta_count: 200,
        protocol_identifier: 17,
    }];
    let ipfix_roundtrip_ok =
        IpfixRfc7011FlowCodec::encode_ipfix_packet(1_762_041_600, 1, 55, 256, &flows)
            .and_then(|wire| ipfix_codec.decode_and_verify_ipfix(&wire))
            .map(|pkt| pkt.records == flows && pkt.template_id == 256)
            .unwrap_or(false);

    // 2. RoCEv2 Queue Pair (24-bit PSN wrap) + NVMe-oF/TCP CapsuleCmd + CXL 3.0 Tiered Memory
    let mut qp = RoceV2QueuePairEngine::new(0x0155, 0x00FF_FFFF);
    let _ = qp.transition_state(RoceQpState::Init);
    let _ = qp.transition_state(RoceQpState::ReadyToReceive);
    let _ = qp.transition_state(RoceQpState::ReadyToSend);
    qp.register_memory_region(
        0xCAFE_5501,
        0x7FFF_1000_0000,
        4_096,
        RDMA_ACCESS_LOCAL_WRITE | RDMA_ACCESS_REMOTE_WRITE,
    );
    let rocev2_psn_wrapped_ok = qp
        .validate_inbound_rdma_op(
            0x00FF_FFFF,
            0xCAFE_5501,
            0x7FFF_1000_0000,
            1_024,
            RDMA_ACCESS_REMOTE_WRITE,
        )
        .map(|next_psn| next_psn == 0x0000_0000)
        .unwrap_or(false);

    let nvmeof_wire = NvmeOverFabricsTcpFramer::encode_capsule_cmd(0x01, 55, 1, b"CXL3_TIER0_4K");
    let nvmeof_crc32c_ok = NvmeOverFabricsTcpFramer::decode_capsule_cmd(&nvmeof_wire)
        .map(|cmd| cmd.command_id == 55 && cmd.inline_data == b"CXL3_TIER0_4K")
        .unwrap_or(false);

    let mut cxl = match Cxl3TieredMemoryPlanner::new(2, 4) {
        Ok(p) => p,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = cxl.record_page_access(100);
    let _ = cxl.record_page_access(200);
    for _ in 0..5 {
        let _ = cxl.record_page_access(300);
    }
    let (cxl_promoted, cxl_demoted) = cxl.rebalance_epoch();
    let cxl_hot_in_ddr5 = cxl.page_tier(300) == Some(CxlMemoryTier::LocalDdr5Tier0);

    // 3. EU DORA (4h SLA) & NIS2 (24h SLA) + NIST OSCAL 1.1.2 ATO + FIRST CVSS v4.0
    let dora_res = match DoraAndNis2IncidentEngine::evaluate_incident(
        "INC-2026-DORA-55",
        true,
        true,
        2_500,
        1_000_000,
        1_000_000 + dora_elapsed_hours * 3_600 * 1_000,
        false,
    ) {
        Ok(r) => r,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let dora_sla_compliant = !dora_res.dora_initial_overdue && !dora_res.nis2_early_warning_overdue;

    let mut oscal = NistOscal112AssessmentVerifier::new();
    let sha = "b".repeat(64);
    let _ = oscal.record_control_finding("AC-2", OscalFindingState::Satisfied, &sha);
    let _ = oscal.record_control_finding("SC-7", OscalFindingState::NotSatisfied, &sha);
    let _ = oscal.register_poam_milestone(
        "SC-7",
        OscalPoamMilestone {
            poam_uuid: "poam-sc7-wave55".to_owned(),
            target_completion_ms: 90_000,
            compensating_control_active: true,
        },
    );
    let oscal_ato_granted = oscal.verify_authorization_to_operate(30_000).is_ok();

    let (cvss_tenth, cvss_is_critical) = CvssV40VectorScorer::score_base_vector(
        "CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:H/SI:H/SA:H",
    )
    .map(|(s, sev)| (s, sev == CvssV40Severity::Critical))
    .unwrap_or((0, false));

    // 4. Multi-SQL Overdue DORA Incidents + Windows 10 NetworkDirect v2 (NDv2) RoCEv2 Plan #49
    let dialect_dora_sql = NetsecBgpCxlAndDoraOscalSqlCatalog::select_overdue_dora_incidents_query(
        sql_dialect,
        DEFAULT_DORA_NIS2_OSCAL_INCIDENTS_TABLE,
        "PENDING_INITIAL_4H",
        1_762_110_000,
    )
    .map(|q| q.sql)
    .unwrap_or_default();

    let (win10_ndv2_valid, win10_ndv2_c, win10_ndv2_ps1) =
        match Windows10NetworkDirectNdkpiRdmaPlan::new("Mellanox-ConnectX6-Slot1", 4096, 256, true)
        {
            Ok(plan) => (
                true,
                plan.render_win32_ndv2_rdma_c_snippet(),
                plan.render_windows10_powershell_ndv2_rocev2_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"rpki_rov_valid\":{},\"bgp_route_accepted\":{},\"bgp_error\":{},\"ipfix_roundtrip_ok\":{},\"rocev2_psn_wrapped_ok\":{},\"nvmeof_crc32c_ok\":{},\"cxl_promoted\":{},\"cxl_demoted\":{},\"cxl_hot_in_ddr5\":{},\"dora_sla_compliant\":{},\"dora_initial_overdue\":{},\"oscal_ato_granted\":{},\"cvss_tenth\":{},\"cvss_is_critical\":{},\"dialect_dora_sql\":{},\"win10_ndv2_valid\":{},\"win10_ndv2_in_order_dma_hex\":\"0x00000001\",\"win10_rocev2_pfc_priority\":3,\"win10_ndv2_c_snippet\":{},\"win10_ndv2_ps1\":{}}}",
        rpki_rov_valid,
        bgp_route_accepted,
        json_str(&bgp_error),
        ipfix_roundtrip_ok,
        rocev2_psn_wrapped_ok,
        nvmeof_crc32c_ok,
        cxl_promoted,
        cxl_demoted,
        cxl_hot_in_ddr5,
        dora_sla_compliant,
        dora_res.dora_initial_overdue,
        oscal_ato_granted,
        cvss_tenth,
        cvss_is_critical,
        json_str(&dialect_dora_sql),
        win10_ndv2_valid,
        json_str(&win10_ndv2_c),
        json_str(&win10_ndv2_ps1),
    )
}

fn handle_quic_lineage_gnss(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::gnss_rtcm3_ntrip_ubx_dead_reckoning::{
        ImuOdometryDeadReckoningFuser, RaimFaultDetectionAndExclusion, Rtcm3RtkFrameCodec,
        SatellitePseudorangeResidual,
    };
    use linda_core::openlineage_data_contracts_soda_quality::{
        ColumnSensitivity, DataQualitySlaCircuitBreaker, LineageRunState, LineageTransformKind,
        OdcsColumnType, OdcsCompatibilityMode, OdcsFieldSpec, OdcsV3DataContractValidator,
        OpenLineageV2GraphTracker, WapBatchTelemetry,
    };
    use linda_core::quic_rfc9000_http3_qpack_webtransport::{
        Http3WebTransportMultiplexer, QpackEncodingDisposition, QpackRfc9204DynamicTableCodec,
        QuicV1InitialPacket, QuicV1VarIntAndHeaderCodec,
    };
    use linda_core::windows_ipc::Windows10MsQuicSchannelKernelOffloadPlan;
    use quic_lineage_gnss_sql::{
        QuicWebTransportLineageAndGnssSqlCatalog, DEFAULT_RTCM3_RAIM_GNSS_EPOCHS_TABLE,
    };

    let null_violations_bps = params
        .get("null_violations_bps")
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(15);
    let tamper_rtcm_crc = params
        .get("tamper_rtcm_crc")
        .map(|s| s.eq_ignore_ascii_case("true") || s == "1")
        .unwrap_or(false);
    let sql_dialect = params
        .get("sql_engine")
        .and_then(|s| SqlDialect::from_name(s))
        .unwrap_or(SqlDialect::Postgres);

    // 1. IETF RFC 9000 QUIC v1 + RFC 9204 QPACK HoL-Protection + RFC 9297 HTTP/3 WebTransport
    let init_pkt = QuicV1InitialPacket {
        dcid: b"linda_56".to_vec(),
        scid: b"srv_56".to_vec(),
        token: Vec::new(),
        packet_number: 1,
        crypto_payload: vec![0x06; 1_200],
    };
    let quic_initial_roundtrip_ok = QuicV1VarIntAndHeaderCodec::encode_initial_packet(&init_pkt)
        .and_then(|wire| QuicV1VarIntAndHeaderCodec::decode_initial_packet(&wire))
        .map(|dec| dec.dcid == b"linda_56" && dec.packet_number == 1)
        .unwrap_or(false);
    let quic_pto_micros =
        QuicV1VarIntAndHeaderCodec::compute_pto_duration_micros(20_000, 5_000, 25_000, 2);

    let mut qpack = match QpackRfc9204DynamicTableCodec::new(256, 1) {
        Ok(q) => q,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let d0 = qpack.encode_header_field(":authority", "api.linda.es", false);
    let d1 = qpack.encode_header_field("x-tenant", "caceres-56", false);
    let qpack_hol_protected_ok = matches!(
        d0,
        Ok(QpackEncodingDisposition::DynamicIndexed { absolute_index: 0 })
    ) && matches!(
        d1,
        Ok(QpackEncodingDisposition::LiteralFallbackHoLProtected)
    );

    let mut wt_mux = Http3WebTransportMultiplexer::new();
    let quarter_stream_id = wt_mux
        .accept_session(72, "realtime.linda.es/gnss", 256)
        .unwrap_or(0);
    let webtransport_datagram_ok = wt_mux
        .encode_datagram(72, b"RTK-FIX-EPOCH-56")
        .and_then(|wire| wt_mux.decode_datagram(&wire))
        .map(|(sid, route, payload)| {
            sid == 72 && route == "realtime.linda.es/gnss" && payload == b"RTK-FIX-EPOCH-56"
        })
        .unwrap_or(false);

    // 2. LF AI OpenLineage v2 Column-Level PII DAG + ODCS v3.0 + WAP Circuit Breaker
    let mut lineage = OpenLineageV2GraphTracker::new();
    let _ = lineage.record_run_event("run-2026-wave56", LineageRunState::Complete);
    let _ = lineage.register_column(
        "raw.orders",
        "customer_dni",
        ColumnSensitivity::PiiRestricted,
    );
    let _ = lineage.register_column(
        "mart.orders_public",
        "customer_dni_hash",
        ColumnSensitivity::Public,
    );
    let _ = lineage.add_column_lineage_edge(
        "raw.orders",
        "customer_dni",
        "spark_mask_56",
        "mart.orders_public",
        "customer_dni_hash",
        LineageTransformKind::PseudonymizedMasked,
    );
    let openlineage_zero_pii_leak = lineage.verify_zero_unmasked_pii_exposure().is_ok();

    let v1_schema = vec![OdcsFieldSpec {
        name: "order_id".to_owned(),
        col_type: OdcsColumnType::Int32,
        required_without_default: true,
    }];
    let v2_schema = vec![
        OdcsFieldSpec {
            name: "order_id".to_owned(),
            col_type: OdcsColumnType::Int64,
            required_without_default: true,
        },
        OdcsFieldSpec {
            name: "ntrip_mountpoint".to_owned(),
            col_type: OdcsColumnType::Utf8,
            required_without_default: false,
        },
    ];
    let odcs_backward_compatible = OdcsV3DataContractValidator::verify_schema_evolution(
        OdcsCompatibilityMode::Backward,
        &v1_schema,
        &v2_schema,
    )
    .is_ok();

    let wap_gate = DataQualitySlaCircuitBreaker::new(50, 0, 300);
    let wap_batch = WapBatchTelemetry {
        row_count: 25_000,
        null_violations_bps,
        duplicate_primary_keys: 0,
        zscore_drift_centi: 120,
    };
    let (wap_promoted, wap_verdict) = match wap_gate.evaluate_wap_gate(&wap_batch) {
        Ok(v) => (true, v.to_owned()),
        Err(e) => (false, e.to_string()),
    };

    // 3. RTCM 10403.3 CRC-24Q (0x1864CFB) + RAIM FDE Single-Fault Isolation + IMU/Wheel DR
    let mut rtcm_wire = match Rtcm3RtkFrameCodec::encode_frame(1077, b"GPS-MSM7-CACERES") {
        Ok(w) => w,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    if tamper_rtcm_crc && rtcm_wire.len() > 5 {
        rtcm_wire[4] ^= 0x5A;
    }
    let rtcm3_crc24q_valid = Rtcm3RtkFrameCodec::decode_and_verify_frame(&rtcm_wire)
        .map(|dec| dec.message_number == 1077 && dec.body_after_header == b"GPS-MSM7-CACERES")
        .unwrap_or(false);

    let raim = RaimFaultDetectionAndExclusion::new(150, 1_500);
    let sv_residuals = [
        SatellitePseudorangeResidual {
            sv_prn: 3,
            residual_mm: 40,
        },
        SatellitePseudorangeResidual {
            sv_prn: 7,
            residual_mm: -35,
        },
        SatellitePseudorangeResidual {
            sv_prn: 11,
            residual_mm: 25,
        },
        SatellitePseudorangeResidual {
            sv_prn: 19,
            residual_mm: -20,
        },
        SatellitePseudorangeResidual {
            sv_prn: 24,
            residual_mm: 4_800,
        },
        SatellitePseudorangeResidual {
            sv_prn: 28,
            residual_mm: 30,
        },
    ];
    let (raim_integrity_ok, raim_excluded_prn, raim_hpl_mm) =
        match raim.evaluate_epoch(&sv_residuals, 110) {
            Ok(rep) => (
                rep.excluded_faulty_prn == Some(24) && rep.horizontal_protection_level_mm <= 1_500,
                rep.excluded_faulty_prn.unwrap_or(0),
                rep.horizontal_protection_level_mm,
            ),
            Err(_) => (false, 0, 0),
        };

    let mut dr = ImuOdometryDeadReckoningFuser::new(250);
    dr.reset_on_rtk_fix(10_000, 20_000, 0, 15);
    let dr_tunnel_holdover_ok = dr
        .propagate_outage_step(2_000, 10, 10, 100)
        .map(|(e, n, u)| e == 10_000 && n == 22_000 && u <= 250)
        .unwrap_or(false);

    // 4. Multi-SQL RAIM Epochs + Windows 10 MsQuic Schannel Kernel Offload Plan #50
    let dialect_gnss_sql =
        QuicWebTransportLineageAndGnssSqlCatalog::select_degraded_raim_epochs_query(
            sql_dialect,
            DEFAULT_RTCM3_RAIM_GNSS_EPOCHS_TABLE,
            "CACERES_RTK_33",
            1_500,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_msquic_valid, win10_msquic_c, win10_msquic_ps1) =
        match Windows10MsQuicSchannelKernelOffloadPlan::new("Intel-E810-Quic0", "h3", 443, true) {
            Ok(plan) => (
                true,
                plan.render_win32_msquic_c_snippet(),
                plan.render_windows10_powershell_msquic_offload_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"quic_initial_roundtrip_ok\":{},\"quic_pto_micros\":{},\"qpack_hol_protected_ok\":{},\"quarter_stream_id\":{},\"webtransport_datagram_ok\":{},\"openlineage_zero_pii_leak\":{},\"odcs_backward_compatible\":{},\"wap_promoted\":{},\"wap_verdict\":{},\"rtcm3_crc24q_valid\":{},\"raim_integrity_ok\":{},\"raim_excluded_prn\":{},\"raim_hpl_mm\":{},\"dr_tunnel_holdover_ok\":{},\"dialect_gnss_sql\":{},\"win10_msquic_valid\":{},\"win10_msquic_api_version\":2,\"win10_msquic_c_snippet\":{},\"win10_msquic_ps1\":{}}}",
        quic_initial_roundtrip_ok,
        quic_pto_micros,
        qpack_hol_protected_ok,
        quarter_stream_id,
        webtransport_datagram_ok,
        openlineage_zero_pii_leak,
        odcs_backward_compatible,
        wap_promoted,
        json_str(&wap_verdict),
        rtcm3_crc24q_valid,
        raim_integrity_ok,
        raim_excluded_prn,
        raim_hpl_mm,
        dr_tunnel_holdover_ok,
        json_str(&dialect_gnss_sql),
        win10_msquic_valid,
        json_str(&win10_msquic_c),
        json_str(&win10_msquic_ps1),
    )
}

fn handle_webrtc_bmc_fab(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::redfish_ipmi_bmc_dcim_liquid_cooling::{
        DmtfRedfishAndSpdmHardwareGuard, Ipmi20lanPlusRmcpSessionFramer,
        LiquidCoolingCduAndPueGovernor, RedfishPowerState, RedfishResetType,
    };
    use linda_core::secs_gem_hsms_eda_semiconductor_fab::{
        GemControlState, HsmsSemiE37AndSecs2Codec, Secs2Item, SemiE30GemControlStateMachine,
        WaferMapAndSpcRunRulesEngine,
    };
    use linda_core::webrtc_ice_stun_turn_srtp_sctp::{
        IceCandidateKind, IceRfc8445ConnectivityEngine, SrtpReplayWindowAndSctpDataChannel,
        StunTurnRfc8489Codec,
    };
    use linda_core::windows_ipc::Windows10WinsockQwaveAudioVideoRtcPlan;
    use std::net::Ipv4Addr;
    use webrtc_bmc_fab_sql::{
        WebRtcRedfishBmcAndSecsGemFabSqlCatalog, DEFAULT_SECS_GEM_WAFER_SPC_LOTS_TABLE,
    };

    let spc_sample_pm: i64 = params
        .get("spc_sample_pm")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(14_120);
    let tamper_spdm_hash = params
        .get("tamper_spdm_hash")
        .map(|s| s.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let sql_dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);

    // 1. Carrier WebRTC: RFC 8489 STUN + RFC 8656 TURN + RFC 8445 ICE + RFC 3711 SRTP ROC + RFC 8832 DCEP
    let stun_tx = *b"LINDA_RTC_57";
    let stun_wire = StunTurnRfc8489Codec::encode_binding_success_ipv4(
        stun_tx,
        Ipv4Addr::new(203, 0, 113, 57),
        54_321,
    );
    let stun_fingerprint_ok = StunTurnRfc8489Codec::decode_binding_success_ipv4(&stun_wire)
        .map(|d| {
            d.fingerprint_verified
                && d.reflexive_ipv4 == Ipv4Addr::new(203, 0, 113, 57)
                && d.reflexive_port == 54_321
        })
        .unwrap_or(false);
    let turn_channel_ok = StunTurnRfc8489Codec::encode_turn_channel_data(0x4001, b"OPUS_AUDIO")
        .and_then(|w| {
            let (ch, body) = StunTurnRfc8489Codec::decode_turn_channel_data(&w)?;
            Ok(ch == 0x4001 && body == b"OPUS_AUDIO")
        })
        .unwrap_or(false);

    let host_p =
        IceRfc8445ConnectivityEngine::candidate_priority(IceCandidateKind::Host, 65_535, 1)
            .unwrap_or(0);
    let relay_p =
        IceRfc8445ConnectivityEngine::candidate_priority(IceCandidateKind::Relayed, 65_535, 1)
            .unwrap_or(0);
    let ice_ctrl = IceRfc8445ConnectivityEngine::new(true);
    let ice_ctld = IceRfc8445ConnectivityEngine::new(false);
    let ice_symmetric_pair_ok = host_p > relay_p
        && ice_ctrl.pair_priority(host_p, relay_p) == ice_ctld.pair_priority(relay_p, host_p);

    let mut srtp = SrtpReplayWindowAndSctpDataChannel::new();
    let _ = srtp.accept_srtp_sequence(65_535);
    let srtp_replay_blocked = srtp.accept_srtp_sequence(65_535).is_err();
    let srtp_roc_rollover_ok = srtp
        .accept_srtp_sequence(0)
        .map(|idx| idx == 65_536 && srtp.rollover_counter() == 1)
        .unwrap_or(false);
    let dcep_open_ok = SrtpReplayWindowAndSctpDataChannel::encode_dcep_open_message(
        0x00,
        256,
        0,
        "fab-telemetry",
        "json",
    )
    .map(|m| m.first() == Some(&0x03))
    .unwrap_or(false);

    // 2. Hyperscale Bare-Metal BMC: DMTF Redfish ETag + SPDM v1.2 + IPMI RMCP+ + CDU Liquid-Cooling PUE
    let golden_spdm = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822c";
    let presented_spdm = if tamper_spdm_hash {
        "deadbeef0000000000000000000000000000000000000000"
    } else {
        golden_spdm
    };
    let (spdm_attested_ok, redfish_etag_reset_ok) =
        match DmtfRedfishAndSpdmHardwareGuard::new("hgx-b200-blade-07") {
            Ok(mut guard) => {
                let _ = guard.enroll_golden_spdm_measurement("GPU-NVLink-Slot0", golden_spdm);
                let spdm_ok = guard
                    .verify_spdm_slot_measurement("GPU-NVLink-Slot0", presented_spdm)
                    .is_ok();
                let stale_blocked = guard
                    .execute_reset_action("W/\"stale\"", RedfishResetType::On)
                    .is_err();
                let etag = guard.current_etag();
                let reset_ok = guard.execute_reset_action(&etag, RedfishResetType::On)
                    == Ok(RedfishPowerState::On);
                (spdm_ok, stale_blocked && reset_ok)
            }
            Err(_) => (false, false),
        };

    let ipmi_rmcp_plus_ok = Ipmi20lanPlusRmcpSessionFramer::new(0x5700_0001, 17)
        .and_then(|mut ipmi| {
            let pkt = ipmi.encode_rmcp_plus_packet(1, 0x00, b"GET_DEVICE_ID");
            let (ptype, body) = ipmi.decode_and_accept_rmcp_plus(&pkt)?;
            let accepted = ptype == 0x00 && body == b"GET_DEVICE_ID";
            let replay_blocked = ipmi.decode_and_accept_rmcp_plus(&pkt).is_err();
            Ok(accepted && replay_blocked)
        })
        .unwrap_or(false);

    let cdu_gov = LiquidCoolingCduAndPueGovernor::new(30, 520);
    let (cdu_condensation_safe, cdu_pue_milli) =
        match cdu_gov.evaluate_pod_thermals(240, 380, 180, 108_000, 100_000) {
            Ok(rep) => (rep.gpu_power_cap_pct == 100, rep.pue_milli),
            Err(_) => (false, 0),
        };

    // 3. Semiconductor 300mm Fab: SEMI E37 HSMS / E5 SECS-II + E30 GEM + E142 Wafer Yield + Western Electric SPC
    let s6f11 = Secs2Item::List(vec![
        Secs2Item::U4(4_201),
        Secs2Item::U4(1_057),
        Secs2Item::Ascii("EUV-CHAMBER-A2".to_owned()),
    ]);
    let hsms_secs2_roundtrip_ok = HsmsSemiE37AndSecs2Codec::encode_hsms_data_message(
        1,
        6,
        true,
        11,
        0x0057_0001,
        Some(&s6f11),
    )
    .and_then(|w| {
        let dec = HsmsSemiE37AndSecs2Codec::decode_hsms_frame(&w)?;
        Ok(dec.stream == 6 && dec.function == 11 && dec.secs2_body == Some(s6f11))
    })
    .unwrap_or(false);

    let mut gem = SemiE30GemControlStateMachine::new();
    let offline_blocked = gem.host_select_recipe("EUV-2NM-GAA").is_err();
    gem.transition_control_state(GemControlState::OnlineRemote);
    gem.set_active_alarms(0);
    let gem_lot_started_ok = offline_blocked
        && gem.host_select_recipe("EUV-2NM-GAA").is_ok()
        && gem.host_start_wafer_lot("FOUP-LOT-2026-57").is_ok();

    let wafer_yield_bps =
        WaferMapAndSpcRunRulesEngine::compute_wafer_yield_bps(&[1, 1, 1, 1, 1, 1, 1, 1, 1, 2])
            .unwrap_or(0);
    let mut spc = WaferMapAndSpcRunRulesEngine::new(14_000, 150);
    let (spc_in_control, spc_verdict) = match spc.record_cd_measurement_pm(spc_sample_pm) {
        Ok(()) => (true, "IN_STATISTICAL_CONTROL".to_owned()),
        Err(e) => (false, e.to_string()),
    };

    // 4. Multi-SQL Wafer SPC Lots + Windows 10 WinSock2 qWAVE Audio/Video RTC Plan #51
    let dialect_wafer_spc_sql =
        WebRtcRedfishBmcAndSecsGemFabSqlCatalog::select_low_yield_wafer_lots_query(
            sql_dialect,
            DEFAULT_SECS_GEM_WAFER_SPC_LOTS_TABLE,
            "EUV-CHAMBER-A2",
            9_500,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_qwave_valid, win10_qwave_c, win10_qwave_ps1) =
        match Windows10WinsockQwaveAudioVideoRtcPlan::new("Intel-X710-Rtc0", 3478, 25_000, true) {
            Ok(plan) => (
                true,
                plan.render_win32_qwave_rtc_c_snippet(),
                plan.render_windows10_powershell_qwave_qos_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"stun_fingerprint_ok\":{},\"turn_channel_ok\":{},\"ice_symmetric_pair_ok\":{},\"srtp_replay_blocked\":{},\"srtp_roc_rollover_ok\":{},\"dcep_open_ok\":{},\"spdm_attested_ok\":{},\"redfish_etag_reset_ok\":{},\"ipmi_rmcp_plus_ok\":{},\"cdu_condensation_safe\":{},\"cdu_pue_milli\":{},\"hsms_secs2_roundtrip_ok\":{},\"gem_lot_started_ok\":{},\"wafer_yield_bps\":{},\"spc_in_control\":{},\"spc_verdict\":{},\"dialect_wafer_spc_sql\":{},\"win10_qwave_valid\":{},\"win10_qwave_dscp_ef\":46,\"win10_qwave_c_snippet\":{},\"win10_qwave_ps1\":{}}}",
        stun_fingerprint_ok,
        turn_channel_ok,
        ice_symmetric_pair_ok,
        srtp_replay_blocked,
        srtp_roc_rollover_ok,
        dcep_open_ok,
        spdm_attested_ok,
        redfish_etag_reset_ok,
        ipmi_rmcp_plus_ok,
        cdu_condensation_safe,
        cdu_pue_milli,
        hsms_secs2_roundtrip_ok,
        gem_lot_started_ok,
        wafer_yield_bps,
        spc_in_control,
        json_str(&spc_verdict),
        json_str(&dialect_wafer_spc_sql),
        win10_qwave_valid,
        json_str(&win10_qwave_c),
        json_str(&win10_qwave_ps1),
    )
}

fn handle_scada_genomics_dnssec(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::dnp3_modbus_synchrophasor_scada::{
        Dnp3SecureAuthV5OutstationGuard, IeeeC37118SynchrophasorPmuEngine,
        ModbusTcpExceptionFirewall, SynchrophasorProtectionVerdict,
    };
    use linda_core::dnssec_dane_doh_sct_transparency::{
        CtRfc6962SctDiversityPolicyEngine, DaneTlsaRfc6698AndCaaGuard, DnsWireCodecAndDnssecKeyTag,
        DANE_USAGE_DOMAIN_ISSUED_EE, DNSSEC_ALG_ECDSAP256SHA256,
    };
    use linda_core::genomics_sam_vcf_crispr_bioinformatics::{
        CrisprCas9SpacerOffTargetGuard, SamCigarAndPhredQualityEngine,
        Vcf43VariantNormalizerAndHardyWeinberg,
    };
    use linda_core::windows_ipc::Windows10DirectMlDxcoreNpuComputePlan;
    use scada_genomics_dnssec_sql::{
        ScadaDnp3GenomicsAndDnssecDaneSqlCatalog, DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE,
    };

    let pmu_rocof_mhz_s: i16 = params
        .get("pmu_rocof_mhz_s")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(-1_350);
    let tamper_dane_spki = params
        .get("tamper_dane_spki")
        .map(|s| s.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let sql_dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);

    // 1. Utility Substation SCADA & Synchrophasor Grid: Modbus TCP Firewall + DNP3 SBO/SAv5 + IEEE C37.118.2 PMU
    let modbus_fw = ModbusTcpExceptionFirewall::new(4_000, 4_099);
    let modbus_firewall_ok =
        ModbusTcpExceptionFirewall::encode_write_multiple_registers(91, 1, 4_010, &[1_500, 2_500])
            .ok()
            .and_then(|ok_w| modbus_fw.inspect_frame(&ok_w).ok())
            .is_some()
            && ModbusTcpExceptionFirewall::encode_write_multiple_registers(92, 1, 3_999, &[1])
                .ok()
                .is_some_and(|bad_w| modbus_fw.inspect_frame(&bad_w).is_err());

    let dnp3_hdr = Dnp3SecureAuthV5OutstationGuard::encode_link_header(0xC4, 102, 1, 12);
    let dnp3_crc16_ok =
        Dnp3SecureAuthV5OutstationGuard::verify_link_header(&dnp3_hdr) == Ok((102, 1));
    let mut dnp3_guard = Dnp3SecureAuthV5OutstationGuard::new(3_000);
    let unarmed_blocked = dnp3_guard.execute_crob_operate(1, 7, 1_000).is_err();
    let _ = dnp3_guard.arm_crob_select(10, 7, 1_000);
    let replay_blocked = dnp3_guard.execute_crob_operate(10, 7, 1_200).is_err();
    let dnp3_sbo_sav5_ok =
        unarmed_blocked && replay_blocked && dnp3_guard.execute_crob_operate(11, 7, 2_500).is_ok();

    let pmu_engine = IeeeC37118SynchrophasorPmuEngine::new(1_000, -500);
    let pmu_frame = IeeeC37118SynchrophasorPmuEngine::encode_data_frame(
        401,
        1_762_000_000,
        180,
        -120,
        pmu_rocof_mhz_s,
    );
    let (pmu_crc_verified, pmu_verdict) = match pmu_engine.decode_and_evaluate(&pmu_frame) {
        Ok(dec) => {
            let label = match dec.verdict {
                SynchrophasorProtectionVerdict::NominalGridSync => "NOMINAL_GRID_SYNC",
                SynchrophasorProtectionVerdict::RocofAntiIslandingTrip => {
                    "ROCOF_ANTI_ISLANDING_TRIP"
                }
                SynchrophasorProtectionVerdict::UnderFrequencyLoadShedding => {
                    "UNDER_FREQUENCY_LOAD_SHEDDING"
                }
            };
            (true, label.to_owned())
        }
        Err(e) => (false, e.to_string()),
    };

    // 2. Clinical Precision Genomics: SAM CIGAR/Phred+33 + VCF v4.3/Hardy-Weinberg + CRISPR-Cas9 Safety
    let sam_q30_ok =
        SamCigarAndPhredQualityEngine::evaluate_alignment("2S6M2D2I", "ACGTACGTAC", b"IIIIIIIIII")
            .map(|qc| qc.query_consumed_bp == 10 && qc.q30_bases_bps == 10_000)
            .unwrap_or(false);
    let vcf_left_aligned_ok =
        Vcf43VariantNormalizerAndHardyWeinberg::normalize_indel(b"GCACACAT", 5, b"ACA", b"A")
            .map(|n| n.pos_1based == 1 && n.ref_allele == "GCA" && n.alt_allele == "G")
            .unwrap_or(false);
    let hwe_equilibrium_ok =
        Vcf43VariantNormalizerAndHardyWeinberg::evaluate_hardy_weinberg_milli_chi2(25, 50, 25)
            == Ok((0, true));
    let crispr_guard = CrisprCas9SpacerOffTargetGuard::new(6_000);
    let (crispr_specificity_bps, crispr_clinical_safe) = crispr_guard
        .evaluate_guide_and_offtarget("GAGTCCGAGCAGAAGAAGAA", "TGG", "GAGTCCGAGCAGTTCCTGAA")
        .unwrap_or((0, false));

    // 3. Authoritative DNSSEC, DANE TLSA & RFC 6962 Certificate Transparency Multi-Operator Quorum
    let mut dns_pkt = b"\x05linda\x03dev\x00\x03api\xC0\x00".to_vec();
    let dns_name_ok = DnsWireCodecAndDnssecKeyTag::decode_wire_domain_name(&dns_pkt, 11)
        .map(|(n, _)| n == "api.linda.dev")
        .unwrap_or(false);
    dns_pkt[0] = 0xC0;
    dns_pkt[1] = 0x00;
    let dns_loop_blocked =
        DnsWireCodecAndDnssecKeyTag::decode_wire_domain_name(&dns_pkt, 0).is_err();
    let dnssec_key_tag = DnsWireCodecAndDnssecKeyTag::compute_rfc4034_key_tag(
        257,
        3,
        DNSSEC_ALG_ECDSAP256SHA256,
        &[0x11, 0x22, 0x33, 0x44],
    );

    let expected_spki = [0x58_u8; 32];
    let mut presented_spki = expected_spki;
    if tamper_dane_spki {
        presented_spki[31] ^= 0xFF;
    }
    let dane_tlsa_ok = DaneTlsaRfc6698AndCaaGuard::verify_dane_tlsa_spki_sha256(
        DANE_USAGE_DOMAIN_ISSUED_EE,
        1,
        1,
        &expected_spki,
        &presented_spki,
    )
    .is_ok();

    let mut ct = CtRfc6962SctDiversityPolicyEngine::new(2);
    let log_google = [0xAA_u8; 32];
    let log_cf = [0xCC_u8; 32];
    ct.register_usable_ct_log(log_google, "Google Trust Services");
    ct.register_usable_ct_log(log_cf, "Cloudflare");
    let sct_g = CtRfc6962SctDiversityPolicyEngine::encode_sct_v1(log_google, 1_700_000, &[1, 2]);
    let sct_c = CtRfc6962SctDiversityPolicyEngine::encode_sct_v1(log_cf, 1_700_020, &[5, 6]);
    let ct_operator_diversity_ok = ct.verify_embedded_scts(&[sct_g, sct_c], 2_000_000) == Ok(2);

    // 4. Multi-SQL SCADA PMU ROCOF Trips + Windows 10 DirectML + DXCore NPU/GPU Compute Plan #52
    let dialect_scada_rocof_sql =
        ScadaDnp3GenomicsAndDnssecDaneSqlCatalog::select_rocof_islanding_trips_query(
            sql_dialect,
            DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE,
            "CACERES-400KV-SUB01",
            1_000,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_directml_valid, win10_directml_cpp, win10_directml_ps1) =
        match Windows10DirectMlDxcoreNpuComputePlan::new("Qualcomm-Hexagon-MCDM0", 65_536, 32, true)
        {
            Ok(plan) => (
                true,
                plan.render_win32_directml_dxcore_cpp_snippet(),
                plan.render_windows10_powershell_directml_dxcore_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"modbus_firewall_ok\":{},\"dnp3_crc16_ok\":{},\"dnp3_sbo_sav5_ok\":{},\"pmu_crc_verified\":{},\"pmu_verdict\":{},\"sam_q30_ok\":{},\"vcf_left_aligned_ok\":{},\"hwe_equilibrium_ok\":{},\"crispr_specificity_bps\":{},\"crispr_clinical_safe\":{},\"dns_name_and_loop_guard_ok\":{},\"dnssec_key_tag\":{},\"dane_tlsa_ok\":{},\"ct_operator_diversity_ok\":{},\"dialect_scada_rocof_sql\":{},\"win10_directml_valid\":{},\"win10_directml_feature_level_hex\":\"0x00005000\",\"win10_directml_cpp_snippet\":{},\"win10_directml_ps1\":{}}}",
        modbus_firewall_ok,
        dnp3_crc16_ok,
        dnp3_sbo_sav5_ok,
        pmu_crc_verified,
        json_str(&pmu_verdict),
        sam_q30_ok,
        vcf_left_aligned_ok,
        hwe_equilibrium_ok,
        crispr_specificity_bps,
        crispr_clinical_safe,
        dns_name_ok && dns_loop_blocked,
        dnssec_key_tag,
        dane_tlsa_ok,
        ct_operator_diversity_ok,
        json_str(&dialect_scada_rocof_sql),
        win10_directml_valid,
        json_str(&win10_directml_cpp),
        json_str(&win10_directml_ps1),
    )
}

fn handle_rail_quantum_otn(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::quantum_qec_surface_code_qkd_openqasm3::{
        Bb84QkdSiftingAndQberPrivacyAmplifier, OpenQasm3TimingAndDecoherenceVerifier,
        ScheduledQuantumGate, SurfaceCodeSyndromeAndLogicalErrorGuard,
        BB84_SHOR_PRESKILL_MAX_QBER_BPS,
    };
    use linda_core::rail_ertms_etcs_cbtc_interlocking::{
        AtpBrakingVerdict, CbtcSafeBrakingAndVitalInterlockingEngine,
        EtcsEuroradioSubset037SafetyLayer, EurobaliseTelegramScramblingGuard, TurnoutPosition,
        CENELEC_SIL4_LEVEL,
    };
    use linda_core::subsea_otn_g709_dwdm_flexgrid_sync_e::{
        ItuG6941FlexGridSpectrumAndOsnrPlanner, ItuG709Otu4FrameAndBip8FecMonitor,
        OtnTrailHealthVerdict, SyncEEsmcG8264ClockSelector, ESMC_QL_DO_NOT_USE,
    };
    use linda_core::windows_ipc::Windows10FilterManagerMinifilterPortPlan;
    use rail_quantum_otn_sql::{
        RailEtcsQuantumQkdAndOpticalOtnSqlCatalog, DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE,
    };

    let eoa_distance_mm: u64 = params
        .get("eoa_distance_mm")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(5_000_000);
    let qkd_eve_errors: usize = params
        .get("qkd_eve_errors")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(2)
        .min(100);
    let sql_engine = params
        .get("sql_engine")
        .map(String::as_str)
        .unwrap_or("postgres");
    let sql_dialect = SqlDialect::from_name(sql_engine).unwrap_or(SqlDialect::Postgres);

    // 1. High-Speed Rail ERTMS/ETCS Level 2/3 & CBTC Vital Interlocking (CENELEC SIL-4)
    let mut balise_guard = EurobaliseTelegramScramblingGuard::new(None);
    let bg410 = EurobaliseTelegramScramblingGuard::encode_telegram(71, 410, 12, true, 411);
    let ghost = EurobaliseTelegramScramblingGuard::encode_telegram(71, 999, 1, true, 412);
    let eurobalise_ok = balise_guard
        .verify_and_advance(&bg410)
        .is_ok_and(|p| p.nid_c_country == 71 && p.nid_bg == 410)
        && balise_guard.verify_and_advance(&ghost).is_err();

    let mut sai = EtcsEuroradioSubset037SafetyLayer::new(*b"ADIF_EURORADIO59", 2_000);
    let mac1 = sai.compute_safety_mac64(1, 100_000, 8_500_000);
    let euroradio_ok = sai.verify_rbc_movement_authority(1, 100_000, 100_450, 8_500_000, mac1)
        == Ok(8_500_000)
        && sai
            .verify_rbc_movement_authority(1, 100_000, 100_500, 8_500_000, mac1)
            .is_err();

    let mut cbtc = match CbtcSafeBrakingAndVitalInterlockingEngine::new(1_000, 1_500, 50_000) {
        Ok(e) => e,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let (safe_braking_mm, verdict_enum) =
        cbtc.evaluate_moving_block_supervision(83_333, eoa_distance_mm);
    let cbtc_verdict = match verdict_enum {
        AtpBrakingVerdict::NormalIndicationCurve => "NORMAL_INDICATION_CURVE",
        AtpBrakingVerdict::ServiceBrakeWarning => "SERVICE_BRAKE_WARNING",
        AtpBrakingVerdict::VitalEmergencyBrakeIntervention => "VITAL_EMERGENCY_BRAKE_INTERVENTION",
    };
    let sil4_interlocking_ok = cbtc.lock_vital_route(
        "LAV-NORTH-MAIN",
        &[
            (12, TurnoutPosition::NormalPlus),
            (14, TurnoutPosition::NormalPlus),
        ],
    ) == Ok(CENELEC_SIL4_LEVEL)
        && cbtc
            .lock_vital_route("LAV-SIDING-DIVERGE", &[(12, TurnoutPosition::ReverseMinus)])
            .is_err();

    // 2. Fault-Tolerant Quantum Surface Code QEC + ETSI QKD 014 BB84 + OpenQASM 3.0 Coherence
    let surface_qec_ok = SurfaceCodeSyndromeAndLogicalErrorGuard::new(7)
        .and_then(|g| g.decode_defects_and_verify_threshold(&[(1, 2), (1, 4)], 15))
        .is_ok_and(|(w, logical_ok)| w == 2 && logical_ok);

    let qkd = Bb84QkdSiftingAndQberPrivacyAmplifier::new(BB84_SHOR_PRESKILL_MAX_QBER_BPS);
    let bases = [0_u8; 100];
    let alice_bits = [1_u8; 100];
    let mut bob_bits = [1_u8; 100];
    for b in bob_bits.iter_mut().take(qkd_eve_errors) {
        *b = 0;
    }
    let (qkd_session_ok, qkd_observed_qber_bps, qkd_distilled_bits) =
        match qkd.sift_and_distill_key(&bases, &alice_bits, &bases, &bob_bits) {
            Ok(rep) => (true, rep.observed_qber_bps, rep.distilled_secret_bits),
            Err(_) => (false, (qkd_eve_errors as u32) * 100, 0),
        };

    let qasm_verifier = OpenQasm3TimingAndDecoherenceVerifier::new(2_000, &[(0, 1), (1, 2)]);
    let openqasm3_ok = qasm_verifier.verify_schedule(&[
        ScheduledQuantumGate::SingleQubit {
            qubit: 0,
            duration_ns: 35,
        },
        ScheduledQuantumGate::TwoQubitEntangling {
            control: 0,
            target: 1,
            duration_ns: 220,
        },
    ]) == Ok(255);

    // 3. Subsea Optical ITU-T G.709 OTU4 + G.694.1 Flex-Grid DWDM + G.8264 SyncE ESMC
    let otn_mon = ItuG709Otu4FrameAndBip8FecMonitor::new(2);
    let otu_frame =
        ItuG709Otu4FrameAndBip8FecMonitor::encode_otu_section(42, 0, b"SUBSEA_ODU4_400G");
    let g709_otu4_ok = otn_mon.inspect_otu_section(&otu_frame)
        == Ok((42, 0, OtnTrailHealthVerdict::ErrorFreeCleanTrail));

    let mut dwdm = ItuG6941FlexGridSpectrumAndOsnrPlanner::new(1_850);
    let flexgrid_dwdm_ok = dwdm
        .allocate_coherent_wavelength("LISBON-MADEIRA-CH01", 0, 6, 3_200, 12, 95)
        .is_ok_and(|c| c.nominal_center_mhz == 193_100_000 && c.net_osnr_centi_db == 2_060)
        && dwdm
            .allocate_coherent_wavelength("OVERLAP-CH02", 4, 6, 3_200, 8, 90)
            .is_err();

    let esmc_pdu = SyncEEsmcG8264ClockSelector::encode_esmc_ql_pdu(0x02);
    let synce_prc_ok = SyncEEsmcG8264ClockSelector::decode_esmc_ql_pdu(&esmc_pdu) == Ok(2)
        && SyncEEsmcG8264ClockSelector::select_best_synce_reference(&[
            ("xe-0/0/0-west", ESMC_QL_DO_NOT_USE),
            ("xe-0/0/2-prc", 0x02),
        ]) == Ok(("xe-0/0/2-prc", 2));

    // 4. Multi-SQL ERTMS/CBTC EBI Query + Windows 10 FltMgr Minifilter Port Plan #53
    let dialect_rail_ebi_sql =
        RailEtcsQuantumQkdAndOpticalOtnSqlCatalog::select_cbtc_emergency_brake_interventions_query(
            sql_dialect,
            DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE,
            "LAV-MADRID-CACERES-RBC01",
            0,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_fltmgr_valid, win10_fltmgr_c, win10_fltmgr_ps1) =
        match Windows10FilterManagerMinifilterPortPlan::new("LindaVitalRailPort", 370_150, 8, 4) {
            Ok(plan) => (
                true,
                plan.render_win32_fltmgr_port_c_snippet(),
                plan.render_windows10_powershell_fltmgr_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"eurobalise_ok\":{},\"euroradio_ok\":{},\"safe_braking_mm\":{},\"cbtc_verdict\":{},\"sil4_interlocking_ok\":{},\"surface_qec_ok\":{},\"qkd_session_ok\":{},\"qkd_observed_qber_bps\":{},\"qkd_distilled_bits\":{},\"openqasm3_ok\":{},\"g709_otu4_ok\":{},\"flexgrid_dwdm_ok\":{},\"synce_prc_ok\":{},\"dialect_rail_ebi_sql\":{},\"win10_fltmgr_valid\":{},\"win10_flt_port_access_hex\":\"0x001F0001\",\"win10_fltmgr_c_snippet\":{},\"win10_fltmgr_ps1\":{}}}",
        eurobalise_ok,
        euroradio_ok,
        safe_braking_mm,
        json_str(cbtc_verdict),
        sil4_interlocking_ok,
        surface_qec_ok,
        qkd_session_ok,
        qkd_observed_qber_bps,
        qkd_distilled_bits,
        openqasm3_ok,
        g709_otu4_ok,
        flexgrid_dwdm_ok,
        synce_prc_ok,
        json_str(&dialect_rail_ebi_sql),
        win10_fltmgr_valid,
        json_str(&win10_fltmgr_c),
        json_str(&win10_fltmgr_ps1),
    )
}

fn handle_nuclear_seismic_uwb(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::eurocode8_seismic_pga_mems_shms_tsunami::{
        BridgeModalFrequencyDegradationTracker, NoaaDartBprTsunamiWaveletDetector,
        SeismicPWaveStaLtaAndPgaIntensityEngine, SeismicResponseVerdict,
        StructuralModalHealthVerdict,
    };
    use linda_core::lorawan_uwb_fira_sts_iso7816_apdu::{
        DsTwrPicosecondMeasurement, FiraIeee802154zUwbStsRangingGuard,
        Iso7816SmartcardApduSecureChannel, LorawanTs001FrameMicAndAdrEngine,
    };
    use linda_core::nuclear_epics_iec61513_reactor_dosimetry::{
        EpicsPvAccessWireGuard, Icrp103AlaraDosimetrySievertLedger,
        Iec61513TwoOutOfFourReactorTripVoter, RadiationParticleKind, ReactorProtectionVerdict,
        RpsDivisionChannelSample, EPICS_PVA_CMD_PUT,
    };
    use linda_core::windows_ipc::Windows10WinSCardPcscApduChannelPlan;
    use nuclear_seismic_uwb_sql::{
        NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog, DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE,
    };

    let rps_flux_deci_pct = params
        .get("rps_flux_deci_pct")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(1_015)
        .clamp(500, 1_500);
    let uwb_sts_fom_pct = params
        .get("uwb_sts_fom_pct")
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(92)
        .min(100);
    let dialect = match params
        .get("sql_engine")
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("sqlite") => SqlDialect::Sqlite,
        Some("mysql") => SqlDialect::MySql,
        Some("mariadb") => SqlDialect::MariaDb,
        Some("mssql") => SqlDialect::Mssql,
        Some("oracle") => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };

    // 1. Nuclear Safety: IEC 61513 2oo4 RPS Voter + EPICS v7 pvAccess ASG + ICRP 103 ALARA Dosimetry
    let rps_voter = match Iec61513TwoOutOfFourReactorTripVoter::new(1_090, 3_450) {
        Ok(v) => v,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let divs = [
        RpsDivisionChannelSample {
            neutron_flux_deci_pct_rtp: rps_flux_deci_pct,
            core_exit_temp_deci_c: 3_180,
            maintenance_bypassed: false,
        },
        RpsDivisionChannelSample {
            neutron_flux_deci_pct_rtp: rps_flux_deci_pct,
            core_exit_temp_deci_c: 3_190,
            maintenance_bypassed: false,
        },
        RpsDivisionChannelSample {
            neutron_flux_deci_pct_rtp: 1_010,
            core_exit_temp_deci_c: 3_175,
            maintenance_bypassed: false,
        },
        RpsDivisionChannelSample {
            neutron_flux_deci_pct_rtp: 1_005,
            core_exit_temp_deci_c: 3_170,
            maintenance_bypassed: false,
        },
    ];
    let (tripped_divisions, rps_eval) = match rps_voter.evaluate_four_divisions(&divs) {
        Ok(res) => res,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let rps_verdict = match rps_eval {
        ReactorProtectionVerdict::NominalCoreOperation => "NOMINAL_CORE_OPERATION",
        ReactorProtectionVerdict::SingleChannelAlertOrDegraded2oo3 => "SINGLE_CHANNEL_ALERT_2OO3",
        ReactorProtectionVerdict::ReactorScramControlRodDrop => "REACTOR_SCRAM_CONTROL_ROD_DROP",
    };

    let epics_guard = EpicsPvAccessWireGuard::new(&["MCR_CHIEF_OPERATOR", "MPS_SAFETY_PLC"]);
    let pva_wire = match EpicsPvAccessWireGuard::encode_pva_frame(
        EPICS_PVA_CMD_PUT,
        77_001,
        "LINAC:QUAD04:B_FIELD",
        850_000,
    ) {
        Ok(w) => w,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let epics_pva_ok = epics_guard
        .decode_and_authorize(&pva_wire, "MCR_CHIEF_OPERATOR")
        .is_ok()
        && epics_guard
            .decode_and_authorize(&pva_wire, "GUEST_OBSERVER")
            .is_err();

    let mut dosimetry = Icrp103AlaraDosimetrySievertLedger::new(20_000, 2_000);
    let icrp103_dosimetry_ok = dosimetry
        .record_absorbed_exposure(
            "BADGE-ES-042",
            RadiationParticleKind::GammaOrBetaPhoton,
            1_200,
        )
        .is_ok()
        && dosimetry
            .record_absorbed_exposure(
                "BADGE-ES-042",
                RadiationParticleKind::FastNeutronOrAlpha,
                200,
            )
            .is_err(); // 200 uGy * w_R=20 = 4000 uSv > 2000 uSv acute shift ceiling

    // 2. Earthquake Early Warning (Allen STA/LTA + Eurocode 8 PGA) + Bridge SHM + NOAA DART Tsunami
    let eew = match SeismicPWaveStaLtaAndPgaIntensityEngine::new(4, 16, 350, 80, 250) {
        Ok(e) => e,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let mut waveform = [(800_i32, 600_i32, 1_000_i32); 16];
    let calm_ok = eew
        .evaluate_triaxial_window(&waveform)
        .is_ok_and(|r| r.verdict == SeismicResponseVerdict::QuietBackground);
    for sample in waveform[12..].iter_mut() {
        *sample = (180_000, 150_000, 160_000); // > 250 mg SSE
    }
    let sse_ok = eew
        .evaluate_triaxial_window(&waveform)
        .is_ok_and(|r| r.verdict == SeismicResponseVerdict::SafeShutdownEarthquakeScram);
    let seismic_eew_ok = calm_ok && sse_ok;

    let bridge_shm = match BridgeModalFrequencyDegradationTracker::new(1_200, 200, 150, 300, 1_000)
    {
        Ok(b) => b,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let (shm_loss_bps, shm_verdict) = bridge_shm.evaluate_span_eigenfrequency(1_195, 220);
    let bridge_shm_ok =
        shm_verdict == StructuralModalHealthVerdict::HealthyElasticSpan && shm_loss_bps < 300;

    let mut dart = match NoaaDartBprTsunamiWaveletDetector::new(30) {
        Ok(d) => d,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let _ = dart.ingest_bpr_sample(4_000_045, 4_000_000);
    let _ = dart.ingest_bpr_sample(4_000_048, 4_000_000);
    let dart_tsunami_detected = dart.ingest_bpr_sample(4_000_052, 4_000_000);

    // 3. LoRaWAN TS001 MIC/ADR + IEEE 802.15.4z FiRa UWB STS DS-TWR + ISO/IEC 7816-4 APDU
    let mut lorawan = LorawanTs001FrameMicAndAdrEngine::new([0x5A; 16]);
    let uplink = lorawan.encode_uplink_frame(0x2601_1B42, 101, 12, b"SEISMIC_HEARTBEAT");
    let lorawan_ok = lorawan.verify_uplink_and_advance_fcnt(&uplink, 101).is_ok()
        && lorawan
            .verify_uplink_and_advance_fcnt(&uplink, 101)
            .is_err()
        && LorawanTs001FrameMicAndAdrEngine::recommend_adr_step(10, 14, 950) == (7, 14);

    let fira_uwb = FiraIeee802154zUwbStsRangingGuard::new(80, 2_000);
    let ds_twr = DsTwrPicosecondMeasurement {
        round_trip_initiator_ps: 20_008_400,
        reply_responder_ps: 20_000_000,
        round_trip_responder_ps: 20_008_400,
        reply_initiator_ps: 20_000_000,
        sts_fom_pct: uwb_sts_fom_pct,
    };
    let (uwb_secure_ok, uwb_distance_mm) = match fira_uwb.verify_sts_and_compute_distance_mm(ds_twr)
    {
        Ok((dist, within_zone)) => (within_zone, dist),
        Err(_) => (false, 0),
    };

    let mut client_apdu = Iso7816SmartcardApduSecureChannel::new([0x3C; 16]);
    let mut card_apdu = Iso7816SmartcardApduSecureChannel::new([0x3C; 16]);
    let iso7816_apdu_ok = match client_apdu.wrap_secure_capdu(0x00, 0xA4, 0x04, 0x00, b"MCR_PIV") {
        Ok(capdu) => card_apdu
            .verify_capdu_and_build_rapdu(&capdu, b"AUTH_OK")
            .is_ok_and(|(_, rapdu)| rapdu.ends_with(&[0x90, 0x00])),
        Err(_) => false,
    };

    // 4. 6-Engine SQL Catalog + Windows 10 WinSCard PC/SC T=1 Channel
    let dialect_nuclear_scram_sql =
        NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog::select_reactor_scram_events_query(
            dialect,
            DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE,
            "ALMARAZ-PWR-U1",
            10,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_winscard_valid, win10_winscard_c, win10_winscard_ps1) =
        match Windows10WinSCardPcscApduChannelPlan::new(
            "MicrosoftUsbccidSmartcard0",
            4_096,
            2_500,
            true,
        ) {
            Ok(plan) => (
                true,
                plan.render_win32_winscard_c_snippet(),
                plan.render_windows10_powershell_winscard_script(),
            ),
            Err(e) => (false, String::new(), e.to_string()),
        };

    format!(
        "{{\"ok\":true,\"tripped_divisions\":{},\"rps_verdict\":{},\"epics_pva_ok\":{},\"icrp103_dosimetry_ok\":{},\"seismic_eew_ok\":{},\"bridge_shm_ok\":{},\"dart_tsunami_detected\":{},\"lorawan_ok\":{},\"uwb_secure_ok\":{},\"uwb_distance_mm\":{},\"iso7816_apdu_ok\":{},\"dialect_nuclear_scram_sql\":{},\"win10_winscard_valid\":{},\"win10_scard_protocol_t1_hex\":\"0x00000002\",\"win10_winscard_c_snippet\":{},\"win10_winscard_ps1\":{}}}",
        tripped_divisions,
        json_str(rps_verdict),
        epics_pva_ok,
        icrp103_dosimetry_ok,
        seismic_eew_ok,
        bridge_shm_ok,
        dart_tsunami_detected,
        lorawan_ok,
        uwb_secure_ok,
        uwb_distance_mm,
        iso7816_apdu_ok,
        json_str(&dialect_nuclear_scram_sql),
        win10_winscard_valid,
        json_str(&win10_winscard_c),
        json_str(&win10_winscard_ps1),
    )
}

fn handle_aviation_medical_uds(params: &HashMap<String, String>) -> String {
    use aviation_medical_uds_sql::{
        AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog, DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE,
    };
    use dialect::SqlDialect;
    use linda_core::adsb_mode_s_tcas_rvsm_aviation_surveillance::{
        ModeS1090EsAdsbCrc24ParityAndCprGuard, RvsmFlightLevelAltimetryAndWakeTurbulenceGuard,
        TcasAdvisoryVerdict, TcasEncounterState, TcasIiResolutionAdvisoryTauEngine,
        WakeTurbulenceCategory,
    };
    use linda_core::iec60601_infusion_ventilator_cgm_medical_safety::{
        ClosedLoopInsulinAction, ClosedLoopInsulinAidIobHypoglycemiaGuard,
        Iec60601DrugLibraryDoseErrorReductionGuard, InfusionSafetyVerdict,
        LungProtectiveMechanicalVentilatorGuard, VentilatorBreathCycle,
    };
    use linda_core::uds_iso14229_doip_iso13400_xcp_automotive::{
        AsamXcp15CalibrationMemoryFirewallAndDaqGuard, DoipIso13400HeaderAndRoutingActivationCodec,
        UdsIso14229SecurityAccessAndFlashSessionEngine,
    };
    use linda_core::windows_ipc::Windows10WinUsbRawIoBulkPipePlan;

    let tcas_slant_range_m = params
        .get("tcas_slant_range_m")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(14_000)
        .clamp(500, 50_000);
    let cgm_glucose_mg_dl = params
        .get("cgm_glucose_mg_dl")
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or(125)
        .clamp(40, 400);
    let xcp_write_rom_attack = params
        .get("xcp_write_rom_attack")
        .map(|s| s.trim() == "true" || s.trim() == "1")
        .unwrap_or(false);
    let sql_engine = params
        .get("sql_engine")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "postgres".to_owned());

    // 1. 1090ES ADS-B CRC-24 + CPR Even/Odd + TCAS II v7.1 Modified-Tau + RVSM
    let mut adsb_guard = ModeS1090EsAdsbCrc24ParityAndCprGuard::new(7);
    let sq_even = ModeS1090EsAdsbCrc24ParityAndCprGuard::encode_df17_squitter(
        0x0034_60B1,
        11,
        false,
        [0x11, 0x22, 0x33, 0x44, 0x55],
    );
    let sq_odd = ModeS1090EsAdsbCrc24ParityAndCprGuard::encode_df17_squitter(
        0x0034_60B1,
        11,
        true,
        [0x11, 0x22, 0x33, 0x44, 0x66],
    );
    let _ = adsb_guard.verify_squitter_and_cpr_pair(&sq_even, 8, 1_000);
    let adsb_cpr_paired_ok = adsb_guard
        .verify_squitter_and_cpr_pair(&sq_odd, 8, 2_000)
        .map(|(_, paired)| paired)
        .unwrap_or(false);

    let (tau_mod_secs, tcas_verdict) =
        if let Ok(tcas) = TcasIiResolutionAdvisoryTauEngine::new(1_480, 48, 30, 600) {
            let (tau, adv) = tcas.evaluate_encounter(TcasEncounterState {
                slant_range_m: tcas_slant_range_m,
                closing_speed_m_per_s: 230,
                relative_altitude_ft: 320,
                intruder_disobeys_coordination: false,
            });
            let label = match adv {
                TcasAdvisoryVerdict::ClearOfConflict => "CLEAR_OF_CONFLICT",
                TcasAdvisoryVerdict::TrafficAdvisoryTa => "TRAFFIC_ADVISORY_TA",
                TcasAdvisoryVerdict::ResolutionAdvisoryClimb1500Fpm => "RA_CLIMB_1500_FPM",
                TcasAdvisoryVerdict::ResolutionAdvisoryDescend1500Fpm => "RA_DESCEND_1500_FPM",
            };
            (tau, label)
        } else {
            (0, "CONFIG_ERR")
        };

    let rvsm_guard = RvsmFlightLevelAltimetryAndWakeTurbulenceGuard::new(200);
    let rvsm_ok = rvsm_guard
        .verify_rvsm_cruising_level(350, 85, 110)
        .unwrap_or(false)
        && RvsmFlightLevelAltimetryAndWakeTurbulenceGuard::required_wake_separation_deci_nm(
            WakeTurbulenceCategory::SuperA380,
            WakeTurbulenceCategory::Medium,
        ) == 70;

    // 2. Class III Medical Safety: IEC 60601-2-24 DERS + ARDSNet Ventilator + AID IOB/PLGS
    let ders_ok = Iec60601DrugLibraryDoseErrorReductionGuard::new(300, 1_000, 300, 50)
        .and_then(|g| g.evaluate_infusion_command(180, 120, 5))
        .map(|v| v == InfusionSafetyVerdict::InfusionPermittedWithinSoftRange)
        .unwrap_or(false);

    let vent_guard = LungProtectiveMechanicalVentilatorGuard::new(20_000);
    let ardsnet_ventilator_ok = vent_guard
        .evaluate_breath_cycle(VentilatorBreathCycle {
            plateau_pressure_cm_h2o: 24,
            peep_cm_h2o: 10,
            tidal_volume_ml: 420,
            predicted_body_weight_kg: 70,
            time_since_last_spontaneous_or_mandatory_ms: 4_000,
        })
        .map(|(dp, _)| dp == 14)
        .unwrap_or(false);

    let aid_verdict = ClosedLoopInsulinAidIobHypoglycemiaGuard::new(110, 50, 5_000)
        .and_then(|aid| aid.evaluate_cgm_and_dose(cgm_glucose_mg_dl, -10, 1_200))
        .map(|(_, action)| match action {
            ClosedLoopInsulinAction::DeliverMicroBolusMilliUnits(_) => {
                "CLOSED_LOOP_ACTIVE_DELIVERY"
            }
            ClosedLoopInsulinAction::PredictiveLowGlucoseBasalSuspend => "PLGS_ZERO_BASAL_SUSPEND",
            ClosedLoopInsulinAction::UrgentLevel2HypoglycemiaAlarm => "URGENT_LEVEL2_HYPO_ALARM",
        })
        .unwrap_or("AID_ERROR");

    // 3. Automotive DoIP 13400 + UDS 0x27/0x34..0x37 Flash + ASAM XCP v1.5 RAM Firewall
    let doip_router = DoipIso13400HeaderAndRoutingActivationCodec::new(&[0x1010, 0x1020]);
    let mut uds = UdsIso14229SecurityAccessAndFlashSessionEngine::new(0xCAFE_1429);
    let doip_req = DoipIso13400HeaderAndRoutingActivationCodec::encode_diagnostic_message(
        0x0E80,
        0x1010,
        &[0x10, 0x02],
    );
    let doip_uds_flash_ok = if let Ok(frame) = doip_router.decode_and_route(&doip_req) {
        let _ = uds.process_uds_service(&frame.uds_pdu);
        if let Ok(seed_resp) = uds.process_uds_service(&[0x27, 0x01]) {
            let seed = u32::from_be_bytes([seed_resp[2], seed_resp[3], seed_resp[4], seed_resp[5]]);
            let key =
                UdsIso14229SecurityAccessAndFlashSessionEngine::compute_oem_key(seed, 0xCAFE_1429);
            let kb = key.to_be_bytes();
            uds.process_uds_service(&[0x27, 0x02, kb[0], kb[1], kb[2], kb[3]])
                .is_ok()
                && uds
                    .process_uds_service(&[0x34, 0x00, 0x00, 0x00, 0x04])
                    .is_ok()
                && uds
                    .process_uds_service(&[0x36, 0x01, 0xDE, 0xAD, 0xBE, 0xEF])
                    .is_ok()
                && uds.process_uds_service(&[0x37]).is_ok()
        } else {
            false
        }
    } else {
        false
    };

    let xcp_fw =
        AsamXcp15CalibrationMemoryFirewallAndDaqGuard::new(0x2000_0000, 0x2003_FFFF, 500_000);
    let xcp_target = if xcp_write_rom_attack {
        0x0800_1000
    } else {
        0x2000_1000
    };
    let xcp_firewall_ok = xcp_fw.verify_short_download(xcp_target, 32, true).is_ok()
        && xcp_fw.verify_daq_list_bandwidth(64, 1_000).is_ok();

    let dialect = match sql_engine.as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let dialect_tcas_ra_sql =
        AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog::select_tcas_resolution_advisories_query(
            dialect,
            DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE,
            "3460B1",
            8_000,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_winusb_valid, win10_winusb_c, win10_winusb_ps1) =
        match Windows10WinUsbRawIoBulkPipePlan::new("AdsbDoipUsb3Probe", 0x81, 65_536, true) {
            Ok(plan) => (
                true,
                plan.render_win32_winusb_c_snippet(),
                plan.render_windows10_powershell_winusb_script(),
            ),
            Err(_) => (false, String::new(), String::new()),
        };

    format!(
        "{{\"ok\":true,\"adsb_cpr_paired_ok\":{},\"tcas_tau_mod_secs\":{},\"tcas_verdict\":{},\"rvsm_ok\":{},\"ders_infusion_ok\":{},\"ardsnet_ventilator_ok\":{},\"aid_insulin_verdict\":{},\"doip_uds_flash_ok\":{},\"xcp_firewall_ok\":{},\"dialect_tcas_ra_sql\":{},\"win10_winusb_valid\":{},\"win10_winusb_raw_io_hex\":\"0x00000007\",\"win10_winusb_c_snippet\":{},\"win10_winusb_ps1\":{}}}",
        adsb_cpr_paired_ok,
        tau_mod_secs,
        json_str(tcas_verdict),
        rvsm_ok,
        ders_ok,
        ardsnet_ventilator_ok,
        json_str(aid_verdict),
        doip_uds_flash_ok,
        xcp_firewall_ok,
        json_str(&dialect_tcas_ra_sql),
        win10_winusb_valid,
        json_str(&win10_winusb_c),
        json_str(&win10_winusb_ps1),
    )
}

fn handle_security_scale_audit(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::security_pentest_and_scalability_bench::{
        EdgeHttpInspectionInput, EdgeWafVerdict, HttpEdgeWafAndRequestSmugglingGuard,
        MultiCoreScalabilityStressEngine, SecurityRedTeamAuditSuite,
    };
    use linda_core::windows_ipc::Windows10DefenderNetworkProtectionAndSynAttackPlan;
    use security_scale_audit_sql::{
        SecurityPentestWafAndScalabilityTelemetrySqlCatalog,
        DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
    };

    let simulate_smuggling = params
        .get("simulate_smuggling")
        .is_some_and(|v| v == "true" || v == "1");
    let worker_threads: usize = params
        .get("worker_threads")
        .and_then(|s| s.parse().ok())
        .unwrap_or(8)
        .clamp(1, 16);
    let noisy_flood_reqs: u64 = params
        .get("noisy_flood_reqs")
        .and_then(|s| s.parse().ok())
        .unwrap_or(400)
        .clamp(20, 5_000);
    let sql_engine = params.get("sql_engine").map_or("postgres", String::as_str);

    let waf = HttpEdgeWafAndRequestSmugglingGuard::default();
    let hdrs: Vec<(&str, &str)> = if simulate_smuggling {
        vec![("Content-Length", "16"), ("Transfer-Encoding", "chunked")]
    } else {
        vec![("X-Trace-Id", "wb-trace-01")]
    };
    let waf_verdict = waf.inspect_request(EdgeHttpInspectionInput {
        method: "POST",
        raw_target: "/v1/orders",
        headers: &hdrs,
        body_len: 16,
        payload_sample: "{\"qty\":1}",
    });
    let (waf_clean_ok, waf_rule) = match waf_verdict {
        EdgeWafVerdict::CleanAllow => (true, "ALLOW-CLEAN"),
        EdgeWafVerdict::BlockedThreat { rule_id, .. } => (false, rule_id),
    };

    let (rt_blocked, rt_total, rt_bps) = match SecurityRedTeamAuditSuite::execute_full_audit() {
        Ok(rep) => (
            rep.blocked_vectors,
            rep.total_vectors,
            rep.defense_score_bps,
        ),
        Err(_) => (0, 12, 0),
    };

    let (throughput_ops_sec, p99_us) = match MultiCoreScalabilityStressEngine::new(2_048, 1_024)
        .and_then(|eng| eng.run_concurrency_point(worker_threads, 1_500))
    {
        Ok(pt) => (pt.throughput_ops_per_sec, pt.latency_p99_us),
        Err(_) => (0, 0.0),
    };

    let (noisy_isolated_ok, noisy_429) =
        match MultiCoreScalabilityStressEngine::simulate_noisy_neighbor_flood(
            noisy_flood_reqs,
            15,
            120,
        ) {
            Ok(rep) => (rep.isolation_preserved_100pct, rep.attacker_throttled_429),
            Err(_) => (false, 0),
        };

    let dialect = match sql_engine {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let waf_sql =
        SecurityPentestWafAndScalabilityTelemetrySqlCatalog::select_blocked_waf_events_query(
            dialect,
            DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
            "RFC9112_HTTP_SMUGGLING",
            400,
        )
        .map_or_else(|_| String::new(), |q| q.sql);

    let (win10_ddos_valid, win10_c, win10_ps1) =
        match Windows10DefenderNetworkProtectionAndSynAttackPlan::new(
            "LindaWorkbenchListener",
            8088,
            16_384,
            true,
        ) {
            Ok(plan) => (
                true,
                plan.render_win32_conditional_accept_c_snippet(),
                plan.render_windows10_powershell_ddos_shield_script(),
            ),
            Err(_) => (false, String::new(), String::new()),
        };

    format!(
        "{{\"ok\":true,\"waf_clean_ok\":{waf_clean_ok},\"waf_rule\":{},\"redteam_blocked\":{rt_blocked},\
         \"redteam_total\":{rt_total},\"redteam_score_bps\":{rt_bps},\"worker_threads\":{worker_threads},\
         \"throughput_ops_per_sec\":{throughput_ops_sec},\"latency_p99_us\":{p99_us:.2},\
         \"noisy_isolated_ok\":{noisy_isolated_ok},\"noisy_throttled_429\":{noisy_429},\
         \"dialect_waf_events_sql\":{},\"win10_ddos_valid\":{win10_ddos_valid},\
         \"win10_so_conditional_accept_hex\":\"0x00003002\",\
         \"win10_c_snippet\":{},\"win10_ps1_script\":{}}}",
        json_str(waf_rule),
        json_str(&waf_sql),
        json_str(&win10_c),
        json_str(&win10_ps1),
    )
}

fn handle_space_subsea_logistics(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::dtn_bpv7_rfc9171_ccsds_aos_space_conjunction::{
        Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine,
        CcsdsAos132TransferFrameVirtualChannelGuard, ConjunctionActionVerdict,
        Rfc9171Bpv7BundlePrimaryAndHopBlockEngine,
    };
    use linda_core::gs1_epc_rfid_vda5050_amr_coldchain_logistics::{
        Gs1Sgtin96EpcGen2v2SingulationGuard, PharmaceuticalColdChainMktAndExcursionGuard,
        Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine, Vda5050OrderNode,
    };
    use linda_core::subsea_bop_iso13628_pipeline_cpm_cathodic_protection::{
        Api1130PipelineMassBalanceAndNpwLeakLocator, Iso13628SubseaBopEdsAndDeadmanShearRamEngine,
        NaceSp0169CathodicProtectionPolarizationGuard, PipelineCpmVerdict, SubseaBopSafetyAction,
        SubseaBopStackTelemetry,
    };
    use linda_core::windows_ipc::Windows10SerialRs485ToggleUartPlan;
    use space_subsea_logistics_sql::{
        SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog,
        DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE,
    };

    let cdm_collision_prob_ppb: u64 = params
        .get("cdm_collision_prob_ppb")
        .and_then(|s| s.parse().ok())
        .unwrap_or(5_000);
    let umbilical_alive = params
        .get("umbilical_alive")
        .map(|s| s != "false" && s != "0")
        .unwrap_or(true);
    let coldchain_spike_attack = params
        .get("coldchain_spike_attack")
        .map(|s| s == "true" || s == "1")
        .unwrap_or(false);
    let sql_engine = params
        .get("sql_engine")
        .cloned()
        .unwrap_or_else(|| "postgres".to_owned());

    // 1. Deep-Space DTN RFC 9171 BPv7 CRC-32C + CCSDS 132.0-B-3 AOS VCFC + CCSDS 508.0-B-1 CDM
    let bundle_wire = Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::encode_ipn_bundle(
        42,
        1,
        850_000_000_000,
        3_600_000,
        16,
        2,
        b"MARS_RELAY_TELEMETRY",
    );
    let bpv7_forwarded_ok = Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::verify_and_forward_bundle(
        &bundle_wire,
        850_000_120_000,
    )
    .map(|b| b.updated_hop_count == 3 && b.destination_ipn_node == 42)
    .unwrap_or(false);

    let mut aos = CcsdsAos132TransferFrameVirtualChannelGuard::new(165);
    let aos_f1 =
        CcsdsAos132TransferFrameVirtualChannelGuard::encode_primary_header(165, 3, 100, false);
    let aos_f2 =
        CcsdsAos132TransferFrameVirtualChannelGuard::encode_primary_header(165, 3, 101, false);
    let ccsds_aos_vcfc_ok =
        aos.ingest_aos_header(&aos_f1).is_ok() && aos.ingest_aos_header(&aos_f2) == Ok((3, 0));

    let cdm = Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine::new(2_000, 1_500);
    let (cdm_verdict, cdm_delta_v_mm_s) = match cdm.evaluate_cdm(3_600, 320, cdm_collision_prob_ppb)
    {
        Ok(ConjunctionActionVerdict::NominalGreenNoBurnRequired) => ("GREEN_NOMINAL_ORBIT", 0),
        Ok(ConjunctionActionVerdict::AmberHighInterestTaskRadarTracking) => {
            ("AMBER_TASK_RADAR_TRACKING", 0)
        }
        Ok(ConjunctionActionVerdict::ExecuteRedDebrisAvoidanceBurn {
            prograde_delta_v_mm_s,
        }) => ("RED_EXECUTE_AVOIDANCE_BURN", prograde_delta_v_mm_s),
        Err(_) => ("ERR_DELTA_V_BUDGET_EXCEEDED", 0),
    };

    // 2. Subsea Offshore API RP 1130 NPW Pipeline + ISO 13628-6 BOP Dual-SEM/Deadman + NACE SP0169
    let pipeline_npw_tight_ok =
        Api1130PipelineMassBalanceAndNpwLeakLocator::new(50_000, 1_200, 2_500)
            .and_then(|cpm| cpm.evaluate_window_and_npw(120_000, 119_400, 350, None))
            .map(|v| matches!(v, PipelineCpmVerdict::TightLineNominal { .. }))
            .unwrap_or(false);

    let bop = Iso13628SubseaBopEdsAndDeadmanShearRamEngine::new(40);
    let bop_verdict = match bop.evaluate_bop_stack(SubseaBopStackTelemetry {
        sem_a_accumulator_bar: 235,
        sem_b_accumulator_bar: 230,
        riser_flex_joint_angle_deci_deg: 15,
        umbilical_power_and_comms_alive: umbilical_alive,
    }) {
        Ok(SubseaBopSafetyAction::NormalDrillingActivePod { .. }) => "DUAL_SEM_ARMED_NOMINAL",
        Ok(SubseaBopSafetyAction::FailoverToRedundantPod { .. }) => "REDUNDANT_POD_FAILOVER",
        Ok(SubseaBopSafetyAction::TriggerEdsBlindShearAndLmrpDisconnect) => {
            "EDS_BLIND_SHEAR_DISCONNECT"
        }
        Ok(SubseaBopSafetyAction::TriggerDeadmanAutoshearWellheadSeal) => {
            "DEADMAN_AUTOSHEAR_WELLHEAD_SEAL"
        }
        Err(_) => "DUAL_SEM_HYDRAULIC_LOSS",
    };

    let nace_cathodic_ok =
        NaceSp0169CathodicProtectionPolarizationGuard::verify_ir_compensated_potential(
            -1_090, 500, 300,
        )
        .map(|off_mv| (-1_200..=-850).contains(&off_mv))
        .unwrap_or(false);

    // 3. Logistics GS1 SGTIN-96 TAM1 + VDA 5050 v2.0 AMR Base/Horizon + USP <1079.2> Cold-Chain MKT
    let tam1_key = 0xA5A5_1800_0063_CAFE;
    let mut rfid_guard = Gs1Sgtin96EpcGen2v2SingulationGuard::new(tam1_key);
    let tag_frame =
        Gs1Sgtin96EpcGen2v2SingulationGuard::encode_sgtin96_with_crc(1, 8412345, 9876, 77_001);
    let mut epc_12 = [0_u8; 12];
    epc_12.copy_from_slice(&tag_frame[..12]);
    let nonce = 0x1122_3344_5566_7788;
    let tam1_mac = Gs1Sgtin96EpcGen2v2SingulationGuard::compute_tam1_mac(&epc_12, nonce, tam1_key);
    let sgtin96_tam1_ok = rfid_guard
        .verify_singulated_tag(&tag_frame, nonce, tam1_mac)
        .is_ok();

    let mut vda = Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine::new(20);
    let order_nodes = vec![
        Vda5050OrderNode {
            node_id: "DOCK_A1".to_owned(),
            released: true,
            hard_blocking_zone: Some("AISLE_NORTH_Z1".to_owned()),
        },
        Vda5050OrderNode {
            node_id: "CHILLER_B2".to_owned(),
            released: true,
            hard_blocking_zone: None,
        },
        Vda5050OrderNode {
            node_id: "OUTBOUND_C3".to_owned(),
            released: false,
            hard_blocking_zone: None,
        },
    ];
    let vda5050_dispatch_ok = vda
        .dispatch_vda5050_order("AMR-07", 1, 72, &order_nodes)
        .map(|(base_cnt, horiz_cnt)| base_cnt == 2 && horiz_cnt == 1)
        .unwrap_or(false);

    let cold_guard = PharmaceuticalColdChainMktAndExcursionGuard::new(30, 80);
    let temp_samples: &[i32] = if coldchain_spike_attack {
        &[45, 50, 265, 52]
    } else {
        &[42, 48, 53, 55, 50, 46]
    };
    let coldchain_mkt_ok = cold_guard.evaluate_shipment_samples(temp_samples).is_ok();

    let dialect = match sql_engine.as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let dialect_dtn_conjunctions_sql =
        SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog::select_high_risk_conjunctions_query(
            dialect,
            DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE,
            "ipn:42.1",
            100_000,
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_rs485_valid, win10_rs485_c, win10_rs485_ps1) =
        match Windows10SerialRs485ToggleUartPlan::new(
            "LindaSubseaRfidRs485Bus0",
            921_600,
            16_384,
            true,
        ) {
            Ok(plan) => (
                true,
                plan.render_win32_rs485_uart_c_snippet(),
                plan.render_windows10_powershell_rs485_script(),
            ),
            Err(_) => (false, String::new(), String::new()),
        };

    format!(
        "{{\"ok\":true,\"bpv7_forwarded_ok\":{},\"ccsds_aos_vcfc_ok\":{},\"cdm_verdict\":{},\"cdm_delta_v_mm_s\":{},\"pipeline_npw_tight_ok\":{},\"bop_verdict\":{},\"nace_cathodic_ok\":{},\"sgtin96_tam1_ok\":{},\"vda5050_dispatch_ok\":{},\"coldchain_mkt_ok\":{},\"dialect_dtn_conjunctions_sql\":{},\"win10_rs485_valid\":{},\"win10_rts_control_toggle_hex\":\"0x00000003\",\"win10_ioctl_queue_size_hex\":\"0x001B0008\",\"win10_rs485_c_snippet\":{},\"win10_rs485_ps1\":{}}}",
        bpv7_forwarded_ok,
        ccsds_aos_vcfc_ok,
        json_str(cdm_verdict),
        cdm_delta_v_mm_s,
        pipeline_npw_tight_ok,
        json_str(bop_verdict),
        nace_cathodic_ok,
        sgtin96_tam1_ok,
        vda5050_dispatch_ok,
        coldchain_mkt_ok,
        json_str(&dialect_dtn_conjunctions_sql),
        win10_rs485_valid,
        json_str(&win10_rs485_c),
        json_str(&win10_rs485_ps1),
    )
}

fn handle_bft_sandbox_chaos(params: &HashMap<String, String>) -> String {
    use bft_sandbox_chaos_sql::{
        BftQuorumSandboxAuditAndChaosLedgerSqlCatalog, DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE,
    };
    use dialect::SqlDialect;
    use linda_core::bft_hotstuff_ebpf_lsm_zipf_chaos_scale::{
        ChaosNemesisFault, HotStuffPhase, HotStuffThreeChainBftEngine, LinearizableRegisterOp,
        SandboxCapabilityRequest, SandboxVerdictAction, ZeroTrustSyscallAndCapabilitySandbox,
        ZipfianHotspotCoalescerAndChaosVerifier,
    };
    use linda_core::windows_ipc::Windows10RestrictedTokenAndWdacSandboxPlan;

    let validators: usize = params
        .get("validators")
        .and_then(|s| s.parse().ok())
        .unwrap_or(7)
        .clamp(4, 64);
    let simulate_escape = params
        .get("simulate_escape")
        .map(|s| s == "true" || s == "1")
        .unwrap_or(false);
    let sql_engine = params
        .get("sql_engine")
        .cloned()
        .unwrap_or_else(|| "postgres".to_owned());

    let mut bft = match HotStuffThreeChainBftEngine::new(
        validators,
        b"linda-workbench-bft-hotstuff-key-2026",
        150,
        2_400,
    ) {
        Ok(e) => e,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let q_thr = bft.quorum_threshold();
    let mut parent = "GENESIS".to_owned();
    for view in 1_u64..=3 {
        let Ok(blk) = bft.propose_block(view, &parent, &format!("wb-tx-{view}")) else {
            return r#"{"ok":false,"error":"propose failed"}"#.to_owned();
        };
        for v in 0..q_thr {
            let _ = bft.cast_vote(v as u32, view, HotStuffPhase::Prepare, &blk.block_hash_hex);
        }
        parent = blk.block_hash_hex;
    }
    let three_chain_committed = bft.committed_blocks().len() == 1;

    let fork_a = bft
        .propose_block(4, &parent, "fork-honest")
        .map(|b| b.block_hash_hex)
        .unwrap_or_default();
    let fork_b = bft
        .propose_block(4, &parent, "fork-rogue")
        .map(|b| b.block_hash_hex)
        .unwrap_or_default();
    let _ = bft.cast_vote(0, 4, HotStuffPhase::Prepare, &fork_a);
    let equivocation_slashed = bft
        .cast_vote(0, 4, HotStuffPhase::Prepare, &fork_b)
        .is_err()
        && bft.slashed_validators().contains_key(&0);

    let sandbox = match ZeroTrustSyscallAndCapabilitySandbox::enterprise_strict(
        vec!["/app/config".to_owned()],
        vec!["/var/lib/linda".to_owned()],
        vec![8080, 8088],
        vec![443, 5432],
        64,
        5_000_000,
    ) {
        Ok(s) => s,
        Err(e) => return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string())),
    };
    let syscall_req = if simulate_escape {
        "ptrace"
    } else {
        "epoll_wait"
    };
    let sc_verdict = sandbox.evaluate(&SandboxCapabilityRequest::Syscall {
        name: syscall_req.to_owned(),
    });
    let sandbox_clean_ok = sc_verdict.action == SandboxVerdictAction::Allow;

    let (zipf_reduction_bps, jepsen_linearizable) =
        match ZipfianHotspotCoalescerAndChaosVerifier::new(1_000, 1.12, 256, 200) {
            Ok(verifier) => {
                let z_bps = verifier
                    .simulate_flash_crowd(10_000)
                    .map(|r| r.backend_load_reduction_bps)
                    .unwrap_or(0);
                let faults = [
                    ChaosNemesisFault::AsymmetricMinorityPartition,
                    ChaosNemesisFault::BoundedClockSkewMs(15),
                ];
                let hist = [
                    LinearizableRegisterOp {
                        client_id: 1,
                        invoke_ts_ns: 10,
                        complete_ts_ns: 20,
                        is_write: true,
                        version: 1,
                    },
                    LinearizableRegisterOp {
                        client_id: 2,
                        invoke_ts_ns: 25,
                        complete_ts_ns: 35,
                        is_write: false,
                        version: 1,
                    },
                ];
                let j_ok = verifier
                    .verify_jepsen_linearizability(&faults, &hist)
                    .linearizable;
                (z_bps, j_ok)
            }
            Err(_) => (0, false),
        };

    let dialect = match sql_engine.as_str() {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let dialect_sandbox_sql =
        BftQuorumSandboxAuditAndChaosLedgerSqlCatalog::select_sandbox_violations_by_action_query(
            dialect,
            DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE,
            "KillProcess",
            "LindaWasiUntrustedWorker0",
        )
        .map(|q| q.sql)
        .unwrap_or_default();

    let (win10_restricted_valid, win10_ps1) = match Windows10RestrictedTokenAndWdacSandboxPlan::new(
        "LindaWasiUntrustedWorker0",
        65_536,
        true,
        true,
    ) {
        Ok(p) => (true, p.render_windows10_powershell_wdac_amsi_script()),
        Err(_) => (false, String::new()),
    };

    format!(
        "{{\"ok\":true,\"validators\":{validators},\"quorum_threshold\":{q_thr},\"three_chain_committed\":{three_chain_committed},\"equivocation_slashed\":{equivocation_slashed},\"sandbox_clean_ok\":{sandbox_clean_ok},\"sandbox_rule\":{},\"zipf_reduction_bps\":{zipf_reduction_bps},\"jepsen_linearizable\":{jepsen_linearizable},\"dialect_sandbox_sql\":{},\"win10_restricted_valid\":{win10_restricted_valid},\"win10_restricted_flags_hex\":\"0x00000007\",\"win10_ps1\":{}}}",
        json_str(sc_verdict.matched_rule),
        json_str(&dialect_sandbox_sql),
        json_str(&win10_ps1),
    )
}

fn handle_fuzz_metamorphic_torture(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use fuzz_metamorphic_torture_sql::{
        DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog, DEFAULT_WAF_EVASION_REGRESSIONS_TABLE,
    };
    use linda_core::differential_fuzz_metamorphic_torture::UnifiedDeepTortureCampaignRunner;
    use linda_core::windows_ipc::Windows10PageHeapAppVerifierAndWerLocalDumpPlan;

    let seed: u64 = params
        .get("seed")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20_261_103);
    let fuzz_iterations: usize = params
        .get("fuzz_iterations")
        .and_then(|s| s.parse().ok())
        .unwrap_or(600)
        .clamp(64, 5_000);
    let oracle_operations: usize = params
        .get("oracle_operations")
        .and_then(|s| s.parse().ok())
        .unwrap_or(4_000)
        .clamp(128, 30_000);
    let crypto_trials: usize = params
        .get("crypto_trials")
        .and_then(|s| s.parse().ok())
        .unwrap_or(10)
        .clamp(4, 48);
    let sql_engine = params.get("sql_engine").map_or("postgres", String::as_str);

    let report = match UnifiedDeepTortureCampaignRunner::execute_campaign(
        seed,
        fuzz_iterations,
        oracle_operations,
        crypto_trials,
    ) {
        Ok(r) => r,
        Err(e) => {
            return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string()));
        }
    };

    let dialect = match sql_engine {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let dialect_fuzz_sql = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::select_evasion_regressions_by_finding_query(
        dialect,
        DEFAULT_WAF_EVASION_REGRESSIONS_TABLE,
        "AUD-12",
    )
    .map(|q| q.sql)
    .unwrap_or_default();
    let six_dialects_verified = DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog::verify_six_dialect_metamorphic_invariants()
        .unwrap_or(0);

    let (win10_pageheap_valid, win10_pageheap_ps1) =
        match Windows10PageHeapAppVerifierAndWerLocalDumpPlan::new(
            "linda-fuzz-harness.exe",
            16,
            true,
            true,
        ) {
            Ok(p) => (true, p.render_windows10_powershell_pageheap_script()),
            Err(_) => (false, String::new()),
        };

    format!(
        "{{\"ok\":true,\"seed\":{seed},\"total_assertions_checked\":{},\"throughput_checks_per_sec\":{},\"zero_divergences_and_zero_panics\":{},\"fuzz_mutations\":{},\"waf_blocked\":{},\"rag_blocked\":{},\"sandbox_denied\":{},\"panics_observed\":{},\"oracle_operations\":{},\"oracle_divergences\":{},\"masstree_ops\":{},\"art_ops\":{},\"s3_fifo_hits\":{},\"sieve_hits\":{},\"range_scans\":{},\"shamir_trials\":{},\"aead_bitflip_trials\":{},\"hotstuff_views\":{},\"safety_violations\":{},\"extended_redteam_vectors\":{},\"extended_redteam_blocked\":{},\"extended_redteam_score_bps\":{},\"six_dialects_verified\":{six_dialects_verified},\"dialect_fuzz_sql\":{},\"win10_pageheap_valid\":{win10_pageheap_valid},\"win10_pageheap_global_flag_hex\":\"0x02000000\",\"win10_wer_minidump_hex\":\"0x00001006\",\"win10_pageheap_ps1\":{}}}",
        report.total_assertions_checked,
        report.throughput_checks_per_sec,
        report.zero_divergences_and_zero_panics,
        report.fuzz.total_mutations_executed,
        report.fuzz.waf_mutations_blocked,
        report.fuzz.rag_evasions_blocked,
        report.fuzz.sandbox_escape_attempts_denied,
        report.fuzz.panics_observed,
        report.differential_oracle.operations_executed,
        report.differential_oracle.divergences_found,
        report.differential_oracle.masstree_verified_ops,
        report.differential_oracle.art_verified_ops,
        report.differential_oracle.s3_fifo_verified_hits,
        report.differential_oracle.sieve_verified_hits,
        report.differential_oracle.range_scans_verified,
        report.crypto_bft.shamir_quorum_trials,
        report.crypto_bft.aead_bitflip_trials,
        report.crypto_bft.hotstuff_bft_views_verified,
        report.crypto_bft.safety_violations,
        report.extended_redteam_vectors,
        report.extended_redteam_blocked,
        report.extended_redteam_score_bps,
        json_str(&dialect_fuzz_sql),
        json_str(&win10_pageheap_ps1),
    )
}

fn handle_resilience_chaos_torture(params: &HashMap<String, String>) -> String {
    use dialect::SqlDialect;
    use linda_core::resilience_fault_injection_torture::UnifiedChaosResilienceCampaignRunner;
    use linda_core::windows_ipc::Windows10TimeTravelDebuggingChaosReplayPlan;
    use resilience_fault_injection_sql::{
        ChaosResilienceAndXaRecoverySqlCatalog, XaRecoveryAction, DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
    };

    let seed: u64 = params
        .get("seed")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20_261_103);
    let campaigns: usize = params
        .get("campaigns")
        .and_then(|s| s.parse().ok())
        .unwrap_or(4)
        .clamp(1, 16);
    let node_count: usize = params
        .get("node_count")
        .and_then(|s| s.parse().ok())
        .unwrap_or(5)
        .clamp(3, 9);
    let operations: usize = params
        .get("operations")
        .and_then(|s| s.parse().ok())
        .unwrap_or(2_048)
        .clamp(64, 20_000);
    let fault_rate_permille: u32 = params
        .get("fault_rate_permille")
        .and_then(|s| s.parse().ok())
        .unwrap_or(200)
        .clamp(1, 900);
    let sql_engine = params.get("sql_engine").map_or("postgres", String::as_str);

    let write_quorum = (node_count / 2) + 1;
    let read_quorum = (node_count / 2) + 1;

    let report = match UnifiedChaosResilienceCampaignRunner::execute_campaign(
        seed,
        campaigns,
        node_count,
        write_quorum,
        read_quorum,
        operations,
        fault_rate_permille,
    ) {
        Ok(r) => r,
        Err(e) => {
            return format!("{{\"ok\":false,\"error\":{}}}", json_str(&e.to_string()));
        }
    };

    let dialect = match sql_engine {
        "sqlite" => SqlDialect::Sqlite,
        "mysql" => SqlDialect::MySql,
        "mariadb" => SqlDialect::MariaDb,
        "mssql" => SqlDialect::Mssql,
        "oracle" => SqlDialect::Oracle,
        _ => SqlDialect::Postgres,
    };
    let dialect_chaos_sql =
        ChaosResilienceAndXaRecoverySqlCatalog::select_fault_events_by_kind_query(
            dialect,
            DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
            "bit_flip_corruption",
        )
        .map(|q| q.sql)
        .unwrap_or_default();
    let xa_recovery_sql =
        ChaosResilienceAndXaRecoverySqlCatalog::render_inflight_xa_recovery_statement(
            dialect,
            XaRecoveryAction::CommitPrepared,
            "linda-chaos-xa-01",
        )
        .unwrap_or_default();
    let six_dialects_verified =
        ChaosResilienceAndXaRecoverySqlCatalog::verify_six_dialect_chaos_recovery_invariants()
            .unwrap_or(0);

    let (win10_ttd_valid, win10_ttd_ps1) = match Windows10TimeTravelDebuggingChaosReplayPlan::new(
        "linda-chaos-harness.exe",
        8,
        true,
        true,
    ) {
        Ok(p) => (true, p.render_windows10_powershell_ttd_script()),
        Err(_) => (false, String::new()),
    };

    format!(
        "{{\"ok\":true,\"seed\":{seed},\"campaigns\":{campaigns},\"node_count\":{node_count},\"write_quorum\":{write_quorum},\"read_quorum\":{read_quorum},\"operations\":{},\"fault_rate_permille\":{fault_rate_permille},\"writes_committed\":{},\"total_faults_applied\":{},\"bit_flips_injected\":{},\"corruptions_detected\":{},\"corruptions_self_healed\":{},\"overwritten_corruptions\":{},\"silent_corruptions\":{},\"recovery_catchups\":{},\"anti_entropy_ticks\":{},\"availability_permille\":{},\"invariant_checks_executed\":{},\"all_invariants_held\":{},\"converged_replicas\":{node_count},\"throughput_ops_per_sec\":{},\"six_dialects_verified\":{six_dialects_verified},\"dialect_chaos_sql\":{},\"xa_recovery_sql\":{},\"win10_ttd_valid\":{win10_ttd_valid},\"win10_ttd_launch_flag\":\"-tt\",\"win10_wer_dump_type\":2,\"win10_ttd_ps1\":{}}}",
        report.operations_executed,
        report.writes_committed,
        report.total_faults_applied,
        report.bit_flips_injected,
        report.corruptions_detected,
        report.corruptions_self_healed,
        report.overwritten_corruptions,
        report.silent_corruptions,
        report.recovery_catchups,
        report.per_campaign.iter().map(|c| c.anti_entropy_ticks).sum::<usize>(),
        report.availability_permille,
        report.invariant_checks_executed,
        report.all_invariants_held,
        report.throughput_ops_per_sec,
        json_str(&dialect_chaos_sql),
        json_str(&xa_recovery_sql),
        json_str(&win10_ttd_ps1),
    )
}

fn main() {
    let cmd = std::env::args().nth(1).unwrap_or_else(|| "help".to_owned());
    let params = parse_kv_stdin();
    let response = match cmd.as_str() {
        "pii-audit" => handle_pii_audit(&params),
        "rag-ai" => handle_rag_ai(&params),
        "session-fsm-rebac" => handle_session_fsm_rebac(&params),
        "resilience-crypto-win10" => handle_resilience_crypto_win10(&params),
        "sql-lab" => handle_sql_lab(&params),
        "validate" => handle_validate(&params),
        "sdk-gen" => handle_sdk_gen(&params),
        "modulith-gateway-bitemporal" => handle_modulith_gateway_bitemporal(&params),
        "initializr-preview" => handle_initializr_preview(&params),
        "stream-workflow-acl" => handle_stream_workflow_acl(&params),
        "scheduler-graphql-oidc" => handle_scheduler_graphql_oidc(&params),
        "config-rsocket-dmn" => handle_config_rsocket_dmn(&params),
        "identity-amqp-hateoas" => handle_identity_amqp_hateoas(&params),
        "soap-fix-discovery" => handle_soap_fix_discovery(&params),
        "iot-edi-pqc" => handle_iot_edi_pqc(&params),
        "payments-attestation-grid" => handle_payments_attestation_grid(&params),
        "avionics-supplychain-oran" => handle_avionics_supplychain_oran(&params),
        "robotics-hft-mpc" => handle_robotics_hft_mpc(&params),
        "dicom-building-experiment" => handle_dicom_building_experiment(&params),
        "industrial-wallet-aviation" => handle_industrial_wallet_aviation(&params),
        "media-broadcast-jmap" => handle_media_broadcast_jmap(&params),
        "telco-spatial-zk" => handle_telco_spatial_zk(&params),
        "lakehouse-regtech-mls" => handle_lakehouse_regtech_mls(&params),
        "netsec-cxl-dora" => handle_netsec_cxl_dora(&params),
        "quic-lineage-gnss" => handle_quic_lineage_gnss(&params),
        "webrtc-bmc-fab" => handle_webrtc_bmc_fab(&params),
        "scada-genomics-dnssec" => handle_scada_genomics_dnssec(&params),
        "rail-quantum-otn" => handle_rail_quantum_otn(&params),
        "nuclear-seismic-uwb" => handle_nuclear_seismic_uwb(&params),
        "aviation-medical-uds" => handle_aviation_medical_uds(&params),
        "space-subsea-logistics" => handle_space_subsea_logistics(&params),
        "security-scale-audit" => handle_security_scale_audit(&params),
        "bft-sandbox-chaos" => handle_bft_sandbox_chaos(&params),
        "fuzz-metamorphic-torture" => handle_fuzz_metamorphic_torture(&params),
        "resilience-chaos-torture" => handle_resilience_chaos_torture(&params),
        other => format!(
            "{{\"ok\":false,\"error\":{}}}",
            json_str(&format!("unknown workbench engine subcommand `{other}`"))
        ),
    };
    println!("{response}");
}
