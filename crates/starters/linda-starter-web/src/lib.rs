//! Axum-based web starter with a small typed route builder and OpenAPI output.

mod application;
mod middleware_ext;
mod problem;
mod sse;
pub mod telemetry;

pub use application::{OpenApiOperation, RouteDescription, WebApplication};
pub use axum::routing::{delete, get, patch, post, put};
pub use axum::serve;
pub use axum::{body, extract, http, response, Json, Router};
pub use http::StatusCode;
pub use middleware_ext::{
    attachment_download_response, authenticate_bearer_jwt, cloudevent_structured_response,
    commit_ssi_serializable_tx, consume_differential_privacy_budget, decide_tapir_consensus_quorum,
    enforce_abac_policy, enforce_adaptive_load_shedding, enforce_cuckoo_token_not_revoked,
    enforce_htb_bandwidth_class, enforce_oauth_scopes, enforce_privacy_purpose,
    enforce_request_deadline_budget, enforce_tenant_quota, enforce_zanzibar_rebac_permission,
    enqueue_fair_tenant_work, estimate_theta_set_intersection, evaluate_ai_prompt_admission,
    evaluate_route_predicate_guard, evaluate_stream_admission_window, evaluate_tail_hedge_budget,
    execution_context_middleware, extract_idempotency_key, fuse_hybrid_bm25_and_dense_hits,
    guard_negative_lookup_bloom, guard_surf_range_scan, ingest_swim_gossip_header, json_with_etag,
    lookup_or_populate_s3fifo_cache, lookup_or_populate_sieve_cache, lookup_or_store_wtinylfu_l1,
    observe_bbr_delivery_sample, plan_phased_startup_waves, post_balanced_journal_entry,
    propagate_hlc_header, recommend_pid_autoscaler_replicas, record_ddsketch_latency_us,
    record_heavy_hitter_tenant, record_tdigest_tail_latency_us, require_if_match,
    require_raft_leader_for_write, resolve_art_longest_prefix_route, resolve_craq_apportioned_read,
    route_geo_federated_request, route_maglev_o1_flow, scan_masstree_prefix_range,
    scim_json_response, seal_tenant_payload_envelope, select_p2c_upstream_backend,
    select_thompson_bandit_route, sequence_calvin_deterministic_tx,
    sequence_corfu_shared_log_append, slo_json_response, upsert_faster_hybrid_log_record,
    validate_rfc6902_patch_request, verify_dpop_proof_claims, verify_mtls_spiffe_headers,
    verify_presigned_blob_request, verify_replica_merkle_root_header,
    verify_rfc9421_request_signature, verify_totp_header, verify_webauthn_assertion_request,
    verify_webhook_headers, verify_websocket_upgrade_headers, ExecutionContextPolicy,
    ValidatedIdempotencyKey, CLOUDEVENTS_JSON_CONTENT_TYPE, CONTENT_DIGEST_HEADER, DPOP_HEADER,
    IDEMPOTENCY_KEY_HEADER, SIGNATURE_HEADER, SIGNATURE_INPUT_HEADER, X_AI_TOKEN_REMAINING_HEADER,
    X_AOP_ADVICE_HOPS_HEADER, X_ART_ROUTE_MATCH_HEADER, X_AUTOSCALER_RECOMMENDED_REPLICAS_HEADER,
    X_BACKPRESSURE_CREDITS_HEADER, X_BANDIT_ARM_HEADER, X_BBR_PACING_US_HEADER,
    X_BWTREE_CONSOLIDATIONS_HEADER, X_CALVIN_EPOCH_HEADER, X_CONFIG_EPOCH_HEADER,
    X_CORFU_LOG_OFFSET_HEADER, X_CRAQ_REPLICA_ROLE_HEADER, X_DDSKETCH_P99_US_HEADER,
    X_DEADLINE_BUDGET_HEADER, X_DP_EPSILON_REMAINING_HEADER, X_EIP_CORRELATION_ID_HEADER,
    X_EPAXOS_INSTANCE_HEADER, X_FASTER_EPOCH_HEADER, X_FORWARDED_CLIENT_CERT_HEADER,
    X_FSM_STATE_VERSION_HEADER, X_HEDGED_REQUEST_HEADER, X_HYBRID_RRF_K_HEADER,
    X_KMS_KEK_VERSION_HEADER, X_LINDA_HLC_HEADER, X_LINDA_TOTP_HEADER, X_LOAD_PRIORITY_HEADER,
    X_MAGLEV_BACKEND_HEADER, X_MASSTREE_SCAN_HITS_HEADER, X_MERKLE_ROOT_HEADER,
    X_OAUTH_SCOPE_HEADER, X_PREDICATE_GUARD_HEADER, X_QUOTA_REMAINING_HEADER,
    X_QUOTA_STATUS_HEADER, X_RAFT_LEADER_HEADER, X_REQUEST_ID_HEADER, X_RESIDENCY_ZONE_HEADER,
    X_REVOCATION_FINGERPRINT_HEADER, X_S3FIFO_TIER_HEADER, X_SERVED_REGION_HEADER,
    X_SESSION_ROTATED_HEADER, X_SNAPSHOT_EPOCH_HEADER, X_SSI_SNAPSHOT_TS_HEADER,
    X_SWIM_GOSSIP_HEADER, X_TAPIR_QUORUM_PATH_HEADER, X_TDIGEST_P999_US_HEADER, X_TENANT_ID_HEADER,
    X_TRAFFIC_CLASS_HEADER, X_UPSTREAM_BACKEND_HEADER, X_ZOOKIE_TOKEN_HEADER,
};
pub use problem::ApiError;
pub use sse::sse_batch_response;
pub use telemetry::{trace_requests, with_otlp_traces_route};

/// Axum's complete HTTP response type.
pub type HttpResponse = axum::response::Response;
