//! Clean Architecture `ExecutionContext` propagation middleware and RFC 9457
//! Standard Webhooks (`HMAC-SHA256`) verification helper for Axum routers.

use crate::problem::ApiError;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use linda_core::{
    compute_websocket_accept, matches_if_none_match, satisfies_if_match, sha256,
    validate_websocket_origin, AdaptiveConcurrencyLimiter, AdaptivePermit, AntiEntropyPort,
    ApportionedReadDecision, AutoscalerDecision, BbrPacingController, BbrSnapshot, BlobObjectKey,
    Bm25InvertedIndex, CacheControlPolicy, CalvinSequencer, ChainReplicationTopology,
    ClientDataCeremony, Clock, CloudEventEnvelope, ClusterMemberRecord, CommittedJournalEntry,
    ConcurrentArtIndex, ConcurrentMaglevRouter, ConcurrentMasstreeIndex, ConcurrentTDigest,
    CorfuSharedLogEngine, CountMinSketch, CreditFlowController, CuckooFilter, DdSketchQuantile,
    DdSketchSummary, DeadlineBudget, DeterministicTxRequest, DomainError, DpQueryReceipt,
    DpopProofClaims, DpopRequestExpectation, DpopVerifier, EntityTag, EnvelopeKmsVault,
    ExecutionContext, FairQueuePort, FasterHybridLogEngine, FasterUpsertPath, GeoFederationPort,
    GeoRoutePlan, HierarchicalShaperPort, HlcTimestamp, Hs256JwtCodec, HtbAdmissionVerdict,
    HttpMessageSigner, HybridFusionHit, HybridLogicalClock, JournalEntryDraft, JsonPatchDocument,
    LedgerPort, LegalBasis, LifecycleComponentSpec, LoadBalancerPort, MasstreeKeyValue,
    MemberLifecycleState, MfaReplayGuard, MtlsTrustVerifier, OAuthScopeSet, ObjectRef,
    PasskeyCeremonyPort, PasskeyCredentialRecord, PhasedParallelStartupPlanner, PolicyDecision,
    PolicyEnginePort, PolicyEnvironment, PredicateDslLimits, PredicateEvalContext,
    PredictivePidAutoscaler, PrepareVote, PresignedBlobSigner, PrivacyBudgetAccountant,
    PrivacyGovernancePort, ProcessingPurpose, PromptInjectionFirewall, QuotaDecision,
    QuotaGovernancePort, QuotaMetric, RaftQuorumPort, RaftRole, RagPipelineError,
    ReciprocalRankFusion, ReplicaProjectionTarget, RequestPriority, ResourceDescriptor,
    SafePredicateAst, ScalableBloomFilter, ScimUserResource, SealedEnvelopeBlob, SelectedBackend,
    ShardedS3FifoCache, ShardedSieveCache, SloTracker, SsiConflictManager, StartupWave,
    StreamSubscriberSnapshot, SuccinctRangeFilter, SwimGossipEngine, SystemClock, TDigestSummary,
    TailHedgeDecision, TailLatencyHedgePort, TapirCoordinatorEngine, TapirQuorumOutcome,
    TenantAiBudgetSnapshot, ThetaSketch, ThompsonBetaRouter, TieredCachePort,
    TokenCostBudgetLedger, TotpAuthenticator, VerifiedMtlsPeer, WatermarkSignal, WebhookKeyMatch,
    WebhookVerifier, ZanzibarRebacEngine, APPLICATION_JSON_PATCH_CONTENT_TYPE,
    DEADLINE_BUDGET_HEADER, SCIM_JSON_CONTENT_TYPE, WEBHOOK_ID_HEADER, WEBHOOK_SIGNATURE_HEADER,
    WEBHOOK_TIMESTAMP_HEADER, WEBSOCKET_VERSION,
};
use std::sync::atomic::{AtomicU64, Ordering};

static REQUEST_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// Header carrying caller-supplied or server-generated request correlation ID.
pub const X_REQUEST_ID_HEADER: &str = "x-request-id";

/// Header carrying optional multi-tenant identifier (`<= 64` ASCII slug chars).
pub const X_TENANT_ID_HEADER: &str = "x-tenant-id";

/// Standard IETF HTTP header carrying client deduplication keys for mutating requests.
pub const IDEMPOTENCY_KEY_HEADER: &str = "idempotency-key";

/// HTTP header carrying step-up RFC 6238 TOTP code for privileged operations.
pub const X_LINDA_TOTP_HEADER: &str = "x-linda-totp";

/// HTTP header carrying space-delimited OAuth 2.0 / 2.1 granted scopes from an upstream gateway.
pub const X_OAUTH_SCOPE_HEADER: &str = "x-oauth-scopes";

/// Response header exposing remaining tenant quota units in the active window.
pub const X_QUOTA_REMAINING_HEADER: &str = "x-quota-remaining";

/// Inter-node SWIM gossip piggyback header (`node_id;endpoint;zone;incarnation;ALIVE|SUSPECT`).
pub const X_SWIM_GOSSIP_HEADER: &str = "x-linda-swim-gossip";

/// Request/response header marking speculative Dean & Barroso hedged replica attempts.
pub const X_HEDGED_REQUEST_HEADER: &str = "x-linda-hedged-attempt";

/// Response header advertising the authoritative Raft leader node ID on follower rejections.
pub const X_RAFT_LEADER_HEADER: &str = "x-linda-raft-leader";

/// Request header pinning sovereign data-residency zone (`EU`, `US`, `APAC`) for multi-region routing.
pub const X_RESIDENCY_ZONE_HEADER: &str = "x-linda-residency-zone";

/// Response header advertising which federated region served the HTTP request.
pub const X_SERVED_REGION_HEADER: &str = "x-linda-served-region";

/// Request header selecting Hierarchical Token Bucket (`HTB`) QoS class (`realtime`, `interactive`, `bulk`).
pub const X_TRAFFIC_CLASS_HEADER: &str = "x-linda-traffic-class";

/// Response header advertising the upstream node chosen by `P2cPeakEwmaBalancer`.
pub const X_UPSTREAM_BACKEND_HEADER: &str = "x-linda-upstream-backend";

/// Request/response header propagating Google Zanzibar `zookie:<u64>` causal consistency tokens.
pub const X_ZOOKIE_TOKEN_HEADER: &str = "x-linda-zookie";

/// Response header exposing the live BBR pacing interval (`us`) calculated from `BtlBw` & `RTprop`.
pub const X_BBR_PACING_US_HEADER: &str = "x-linda-bbr-pacing-us";

/// Request/response header advertising the MVCC Serializable Snapshot Isolation (`SSI`) commit timestamp.
pub const X_SSI_SNAPSHOT_TS_HEADER: &str = "x-linda-ssi-snapshot";

/// Response header advertising the Google `Maglev` $O(1)$ permutation-selected backend endpoint.
pub const X_MAGLEV_BACKEND_HEADER: &str = "x-linda-maglev-backend";

/// Request/response header carrying Chandy-Lamport consistent distributed snapshot cut epoch.
pub const X_SNAPSHOT_EPOCH_HEADER: &str = "x-linda-snapshot-epoch";

/// Response header exposing the active SIGMOD 2018 `FASTER` HybridLog epoch.
pub const X_FASTER_EPOCH_HEADER: &str = "x-linda-faster-epoch";

/// Response header exposing cumulative ICDE 2013 `Bw-Tree` delta-chain consolidations.
pub const X_BWTREE_CONSOLIDATIONS_HEADER: &str = "x-linda-bwtree-consolidations";

/// Response header advertising the `CRAQ` replica role (`head`, `middle`, `tail`, `single`) serving the read.
pub const X_CRAQ_REPLICA_ROLE_HEADER: &str = "x-linda-craq-role";

/// Response header reporting `S3-FIFO` cache tier status (`hit` vs `miss-small`).
pub const X_S3FIFO_TIER_HEADER: &str = "x-linda-s3fifo-tier";

/// Response header exposing the `CORFU` global shared log offset assigned to a replicated mutation.
pub const X_CORFU_LOG_OFFSET_HEADER: &str = "x-linda-corfu-log-offset";

/// Response telemetry header exposing hit count from a EuroSys 2012 `Masstree` lexicographic range scan.
pub const X_MASSTREE_SCAN_HITS_HEADER: &str = "x-linda-masstree-scan-hits";

/// Optional request header overriding the Reciprocal Rank Fusion (`RRF`) smoothing constant `k`.
pub const X_HYBRID_RRF_K_HEADER: &str = "x-linda-rrf-k";

/// Request/response header advertising the Multi-Armed Bandit (`MAB`) arm selected for this call.
pub const X_BANDIT_ARM_HEADER: &str = "x-linda-bandit-arm";

/// Response header advertising whether `TAPIR` committed on `1rtt-fast` or `2rtt-slow` quorum.
pub const X_TAPIR_QUORUM_PATH_HEADER: &str = "x-linda-tapir-quorum";

/// Response header exposing the active Envelope KMS KEK version sealing tenant payloads.
pub const X_KMS_KEK_VERSION_HEADER: &str = "x-linda-kek-version";

/// Response telemetry header exposing the PID + Little's Law recommended replica count.
pub const X_AUTOSCALER_RECOMMENDED_REPLICAS_HEADER: &str = "x-linda-target-replicas";

/// Request header carrying a token `jti` / session fingerprint checked against [`CuckooFilter`].
pub const X_REVOCATION_FINGERPRINT_HEADER: &str = "x-linda-revocation-jti";

/// Response header exposing the longest prefix matched in [`ConcurrentArtIndex`].
pub const X_ART_ROUTE_MATCH_HEADER: &str = "x-linda-art-prefix";

/// Request/response header advertising the leaderless `EPaxos` command-instance slot (`r<id>:i<seq>`).
pub const X_EPAXOS_INSTANCE_HEADER: &str = "x-linda-epaxos-slot";

/// Response telemetry header exposing the Dunning & Ertl `t-Digest` exact $P_{99.9}$ tail latency (`us`).
pub const X_TDIGEST_P999_US_HEADER: &str = "x-linda-tdigest-p999-us";

/// Request/response header advertising the Thomson-Abadi `Calvin` deterministic epoch slot.
pub const X_CALVIN_EPOCH_HEADER: &str = "x-linda-calvin-epoch";

/// Response header exposing the remaining $\epsilon$ Differential Privacy budget for the tenant.
pub const X_DP_EPSILON_REMAINING_HEADER: &str = "x-linda-dp-epsilon-remaining";

/// Request/response header carrying remaining distributed deadline budget in milliseconds.
pub const X_DEADLINE_BUDGET_HEADER: &str = DEADLINE_BUDGET_HEADER;

/// Inter-replica anti-entropy header carrying the 64-char SHA-256 Merkle root hex digest.
pub const X_MERKLE_ROOT_HEADER: &str = "x-linda-merkle-root";

/// RFC 9449 HTTP header carrying the sender-constrained OAuth 2.0 `DPoP` proof token.
pub const DPOP_HEADER: &str = "dpop";

/// Response telemetry header exposing the service's current DDSketch P99 latency in microseconds.
pub const X_DDSKETCH_P99_US_HEADER: &str = "x-linda-p99-us";

/// Response header exposing the tenant quota governance state (`ALLOWED` / `SOFT_WARNING`).
pub const X_QUOTA_STATUS_HEADER: &str = "x-quota-status";

/// HTTP header specifying request criticality (`critical`, `high`, `normal`, `background`) for adaptive load shedding.
pub const X_LOAD_PRIORITY_HEADER: &str = "x-linda-priority";

/// HTTP header carrying causal Hybrid Logical Clock (`HLC-...`) tokens across distributed replicas.
pub const X_LINDA_HLC_HEADER: &str = "x-linda-hlc";

/// RFC 9530 HTTP payload integrity digest header (`sha-256=:<base64>:`).
pub const CONTENT_DIGEST_HEADER: &str = "content-digest";

/// RFC 9421 HTTP Message Signature metadata header (`sig1=("@method" ...);created=...`).
pub const SIGNATURE_INPUT_HEADER: &str = "signature-input";

/// RFC 9421 HTTP Message Signature byte-sequence header (`sig1=:<base64>:`).
pub const SIGNATURE_HEADER: &str = "signature";

/// Envoy / Reverse-Proxy mTLS client certificate identity header (`Hash=...;URI=spiffe://...`).
pub const X_FORWARDED_CLIENT_CERT_HEADER: &str = "x-forwarded-client-cert";

/// CNCF CloudEvents v1.0.2 Structured-mode media type (`application/cloudevents+json`).
pub const CLOUDEVENTS_JSON_CONTENT_TYPE: &str = "application/cloudevents+json";

/// Validated `Idempotency-Key` paired with the SHA-256 hex digest of the raw HTTP body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedIdempotencyKey {
    pub key: String,
    pub request_sha256_hex: String,
}

/// Policy configuring how [`execution_context_middleware`] builds [`ExecutionContext`]s.
#[derive(Debug, Clone)]
pub struct ExecutionContextPolicy {
    /// Default request execution deadline relative to arrival time (`None` = unbounded).
    pub default_timeout_millis: Option<u64>,
    /// Whether to honor the incoming `x-tenant-id` header (`true` by default).
    pub accept_tenant_header: bool,
}

impl Default for ExecutionContextPolicy {
    fn default() -> Self {
        Self {
            default_timeout_millis: Some(30_000),
            accept_tenant_header: true,
        }
    }
}

impl ExecutionContextPolicy {
    /// Creates a policy with an explicit per-request timeout in milliseconds.
    pub const fn with_timeout_millis(timeout_millis: u64) -> Self {
        Self {
            default_timeout_millis: Some(timeout_millis),
            accept_tenant_header: true,
        }
    }
}

/// Axum middleware constructing a Clean Architecture [`ExecutionContext`] per request,
/// inserting it into `request.extensions_mut()`, and echoing `x-request-id` on the response.
pub async fn execution_context_middleware(
    State(policy): State<ExecutionContextPolicy>,
    mut request: Request,
    next: Next,
) -> Response {
    let now = SystemClock.now_millis();
    let correlation_id = extract_safe_header(request.headers(), X_REQUEST_ID_HEADER, 128)
        .unwrap_or_else(|| {
            let seq = REQUEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            format!("req-{now:x}-{seq:x}")
        });

    let mut ctx = ExecutionContext::new(correlation_id.clone()).with_started_at(now);
    if policy.accept_tenant_header {
        if let Some(tenant) = extract_safe_header(request.headers(), X_TENANT_ID_HEADER, 64) {
            ctx = ctx.with_tenant(tenant);
        }
    }
    if let Some(timeout_ms) = policy.default_timeout_millis {
        ctx = ctx.with_deadline(now.saturating_add(timeout_ms));
    }

    request.extensions_mut().insert(ctx);
    let mut response = next.run(request).await;
    if let Ok(val) = HeaderValue::from_str(&correlation_id) {
        response.headers_mut().insert(X_REQUEST_ID_HEADER, val);
    }
    response
}

/// Verifies Standard Webhooks headers (`webhook-id`, `webhook-timestamp`, `webhook-signature`)
/// on an Axum handler's [`HeaderMap`] and raw payload bytes, returning an RFC 9457 [`ApiError`]
/// (`401 Unauthorized`) on missing headers, replay expiration, or HMAC-SHA256 mismatch.
pub fn verify_webhook_headers(
    verifier: &WebhookVerifier,
    headers: &HeaderMap,
    raw_body: &[u8],
) -> Result<WebhookKeyMatch, ApiError> {
    let id = header_str(headers, WEBHOOK_ID_HEADER)?;
    let ts = header_str(headers, WEBHOOK_TIMESTAMP_HEADER)?;
    let sig = header_str(headers, WEBHOOK_SIGNATURE_HEADER)?;
    let now_secs = SystemClock.now_millis() / 1_000;

    verifier
        .verify(id, ts, sig, raw_body, now_secs)
        .map_err(|err| ApiError::new(DomainError::unauthorized(err.to_string())))
}

/// Extracts and validates an optional `Idempotency-Key` header (`1..=128` printable ASCII
/// characters) and pairs it with the FIPS 180-4 SHA-256 hex fingerprint of `raw_body`.
///
/// Malformed or oversized `Idempotency-Key` values are rejected with an RFC 9457
/// `400 Bad Request` [`ApiError`].
pub fn extract_idempotency_key(
    headers: &HeaderMap,
    raw_body: &[u8],
) -> Result<Option<ValidatedIdempotencyKey>, ApiError> {
    let Some(raw_val) = headers.get(IDEMPOTENCY_KEY_HEADER) else {
        return Ok(None);
    };
    let raw_str = raw_val.to_str().map_err(|_| {
        ApiError::new(DomainError::validation(
            "http.invalid_idempotency_key",
            "`Idempotency-Key` header must contain valid ASCII characters",
        ))
    })?;
    let trimmed = raw_str.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed.bytes().all(|b| (0x21..=0x7e).contains(&b))
    {
        return Err(ApiError::new(DomainError::validation(
            "http.invalid_idempotency_key",
            "`Idempotency-Key` must be 1..=128 printable non-whitespace ASCII characters",
        )));
    }
    let digest = sha256(raw_body);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(Some(ValidatedIdempotencyKey {
        key: trimmed.to_owned(),
        request_sha256_hex: hex,
    }))
}

/// Authenticates an `Authorization: Bearer <jwt>` header via [`Hs256JwtCodec`],
/// hydrating a Clean Architecture [`ExecutionContext`] or returning an RFC 9457
/// `401 Unauthorized` [`ApiError`].
pub fn authenticate_bearer_jwt(
    codec: &Hs256JwtCodec,
    headers: &HeaderMap,
    correlation_id: impl Into<String>,
) -> Result<ExecutionContext, ApiError> {
    let auth_raw = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| {
            ApiError::new(DomainError::unauthorized(
                "Missing `Authorization: Bearer <token>` header",
            ))
        })?;
    let token = auth_raw
        .trim()
        .strip_prefix("Bearer ")
        .or_else(|| auth_raw.trim().strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ApiError::new(DomainError::unauthorized(
                "Malformed `Authorization` scheme (expected `Bearer <token>`)",
            ))
        })?;

    let now_secs = SystemClock.now_millis() / 1_000;
    let claims = codec
        .verify(token, now_secs)
        .map_err(|err| ApiError::new(DomainError::unauthorized(err.to_string())))?;
    Ok(claims.into_execution_context(correlation_id))
}

/// Builds a conditional JSON HTTP response carrying RFC 9110 `ETag` and `Cache-Control`,
/// automatically short-circuiting with `304 Not Modified` when `If-None-Match` matches.
pub fn json_with_etag(
    request_headers: &HeaderMap,
    json_payload: Vec<u8>,
    cache_control: &CacheControlPolicy,
) -> Response {
    let etag = EntityTag::from_payload_sha256(&json_payload);
    let not_modified = request_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|inm| matches_if_none_match(inm, &etag));

    let status = if not_modified {
        StatusCode::NOT_MODIFIED
    } else {
        StatusCode::OK
    };
    let body = if not_modified {
        Body::empty()
    } else {
        Body::from(json_payload)
    };

    let mut response = Response::builder().status(status);
    if let Ok(etag_val) = HeaderValue::from_str(&etag.to_header_value()) {
        response = response.header(header::ETAG, etag_val);
    }
    if let Ok(cc_val) = HeaderValue::from_str(cache_control.as_str()) {
        response = response.header(header::CACHE_CONTROL, cc_val);
    }
    if !not_modified {
        response = response.header(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }
    response
        .body(body)
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

/// Enforces RFC 9110 `If-Match` optimistic concurrency against `current`, returning
/// an RFC 9457 conflict/concurrency [`ApiError`] if missing or stale.
pub fn require_if_match(headers: &HeaderMap, current: &EntityTag) -> Result<(), ApiError> {
    let Some(raw) = headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()) else {
        return Err(ApiError::new(DomainError::concurrency(
            "http.precondition_required",
            "Missing required `If-Match` optimistic concurrency header",
        )));
    };
    if !satisfies_if_match(raw, current) {
        return Err(ApiError::new(DomainError::concurrency(
            "http.precondition_failed",
            format!(
                "`If-Match` precondition failed against current resource version {}",
                current.to_header_value()
            ),
        )));
    }
    Ok(())
}

/// Builds a hardened RFC 6266 file download `Response` with sanitized ASCII `Content-Disposition`,
/// `X-Content-Type-Options: nosniff`, strong `ETag`, and `X-Content-SHA256` integrity digest.
pub fn attachment_download_response(
    filename: &str,
    content_type: &str,
    bytes: Vec<u8>,
) -> Response {
    let safe_name: String = filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(128)
        .collect();
    let final_name = if safe_name.is_empty() || safe_name.trim_matches('.').is_empty() {
        "download.bin".to_owned()
    } else {
        safe_name
    };
    let ct = if content_type.trim().is_empty() {
        "application/octet-stream"
    } else {
        content_type.trim()
    };
    let etag = EntityTag::from_payload_sha256(&bytes);
    let digest = sha256(&bytes);
    let mut sha_hex = String::with_capacity(64);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &b in &digest {
        sha_hex.push(HEX[(b >> 4) as usize] as char);
        sha_hex.push(HEX[(b & 0x0f) as usize] as char);
    }

    let mut resp = Response::new(Body::from(bytes));
    *resp.status_mut() = StatusCode::OK;
    if let Ok(v) = HeaderValue::from_str(ct) {
        resp.headers_mut().insert(header::CONTENT_TYPE, v);
    }
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{final_name}\"")) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    if let Ok(v) = HeaderValue::from_str(&etag.to_header_value()) {
        resp.headers_mut().insert(header::ETAG, v);
    }
    if let Ok(v) = HeaderValue::from_str(&sha_hex) {
        resp.headers_mut().insert("x-content-sha256", v);
    }
    resp
}

/// Validates a presigned blob download/upload request (`method`, NTFS-safe `raw_object_key`,
/// `expires_at_secs`, and `signature_hex`), mapping failures to RFC 9457 [`ApiError`].
pub fn verify_presigned_blob_request(
    signer: &PresignedBlobSigner,
    http_method: &str,
    raw_object_key: &str,
    expires_at_secs: u64,
    signature_hex: &str,
    now_secs: u64,
) -> Result<BlobObjectKey, ApiError> {
    let key = BlobObjectKey::parse(raw_object_key).map_err(ApiError::new)?;
    signer
        .verify_signed_query(http_method, &key, expires_at_secs, signature_hex, now_secs)
        .map_err(ApiError::new)?;
    Ok(key)
}

/// Validates RFC 6455 HTTP/1.1 WebSocket upgrade headers (`Upgrade`, `Sec-WebSocket-Version: 13`,
/// `Sec-WebSocket-Key`) plus CSWSH `Origin` allowlist, returning the `Sec-WebSocket-Accept` value.
pub fn verify_websocket_upgrade_headers(
    headers: &HeaderMap,
    allowed_origins: &[&str],
) -> Result<String, ApiError> {
    let upgrade = headers
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !upgrade.trim().eq_ignore_ascii_case("websocket") {
        return Err(ApiError::new(DomainError::validation(
            "ws.missing_upgrade_header",
            "Missing or invalid `Upgrade: websocket` header",
        )));
    }
    let version = headers
        .get("sec-websocket-version")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if version.trim() != WEBSOCKET_VERSION {
        return Err(ApiError::new(DomainError::validation(
            "ws.unsupported_version",
            "Required `Sec-WebSocket-Version: 13` per RFC 6455",
        )));
    }
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    validate_websocket_origin(origin, allowed_origins).map_err(ApiError::new)?;

    let ws_key = headers
        .get("sec-websocket-key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    compute_websocket_accept(ws_key).map_err(ApiError::new)
}

/// Renders the live [`SloTracker`] snapshot (`availability_bps`, `burn_rate`, `apdex_score`,
/// `alert_state`) as an uncached JSON `Response` carrying `x-slo-alert-state`.
pub fn slo_json_response(tracker: &SloTracker) -> Response {
    let snap = tracker.snapshot();
    let mut resp = Response::new(Body::from(snap.render_json()));
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, max-age=0"),
    );
    if let Ok(v) = HeaderValue::from_str(snap.alert_state.as_str()) {
        resp.headers_mut().insert("x-slo-alert-state", v);
    }
    resp
}

/// Verifies an RFC 6238 step-up TOTP header (`x-linda-totp`) against `authenticator`
/// and optional `replay_guard`, returning the verified `time_step` or an RFC 9457 `ApiError`.
pub fn verify_totp_header(
    headers: &HeaderMap,
    subject_id: &str,
    authenticator: &TotpAuthenticator,
    replay_guard: Option<&dyn MfaReplayGuard>,
) -> Result<u64, ApiError> {
    let code = headers
        .get(X_LINDA_TOTP_HEADER)
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            ApiError::new(DomainError::unauthorized(
                "Missing required `x-linda-totp` step-up MFA header",
            ))
        })?;
    let now_secs = SystemClock.now_millis() / 1_000;
    match replay_guard {
        Some(guard) => authenticator
            .verify_once(subject_id, code, now_secs, guard)
            .map_err(ApiError::new),
        None => authenticator
            .verify_at(code, now_secs)
            .map_err(ApiError::new),
    }
}

/// Evaluates `engine` on `(ctx, resource, action, env)` and converts any `Deny` into
/// a structured `403 Forbidden` RFC 9457 `ApiError`.
pub fn enforce_abac_policy(
    engine: &dyn PolicyEnginePort,
    ctx: &ExecutionContext,
    resource: &ResourceDescriptor,
    action: &str,
    env: &PolicyEnvironment,
) -> Result<PolicyDecision, ApiError> {
    engine
        .evaluate(ctx, resource, action, env)
        .into_result()
        .map_err(ApiError::new)
}

/// Validates RFC 6749 §3.3 space-delimited `raw_scopes` (or [`X_OAUTH_SCOPE_HEADER`])
/// and enforces that every scope in `required_scopes` is granted (`403 Forbidden` otherwise).
pub fn enforce_oauth_scopes(
    raw_scopes: &str,
    required_scopes: &[&str],
) -> Result<OAuthScopeSet, ApiError> {
    let parsed = OAuthScopeSet::parse(raw_scopes).map_err(ApiError::new)?;
    parsed.require_all(required_scopes).map_err(ApiError::new)?;
    Ok(parsed)
}

/// Consumes `delta` units of `metric` for the tenant in `ctx` (converting `HardExceeded`
/// into an RFC 9457 `429 Too Many Requests` `ApiError`).
pub fn enforce_tenant_quota(
    engine: &dyn QuotaGovernancePort,
    ctx: &ExecutionContext,
    metric: &QuotaMetric,
    delta: u64,
) -> Result<QuotaDecision, ApiError> {
    let tenant_id = ctx.tenant().ok_or_else(|| {
        ApiError::new(DomainError::unauthorized(
            "Missing authenticated `tenant` context required for quota governance",
        ))
    })?;
    let now_secs = SystemClock.now_millis() / 1_000;
    engine
        .check_and_consume(tenant_id, metric, delta, now_secs)
        .and_then(QuotaDecision::into_result)
        .map_err(ApiError::new)
}

/// Verifies an incoming RFC 9421 HTTP Message Signature + RFC 9530 `Content-Digest`
/// on `(method, path, headers, body)` and returns the authenticated `keyid`.
pub fn verify_rfc9421_request_signature(
    signer: &HttpMessageSigner,
    method: &str,
    path: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<String, ApiError> {
    let content_digest = header_str(headers, CONTENT_DIGEST_HEADER)?;
    let signature_input = header_str(headers, SIGNATURE_INPUT_HEADER)?;
    let signature = header_str(headers, SIGNATURE_HEADER)?;

    let mut lower = std::collections::BTreeMap::new();
    for (name, val) in headers {
        if let Ok(s) = val.to_str() {
            lower.insert(name.as_str().to_ascii_lowercase(), s.trim().to_owned());
        }
    }
    let now_secs = SystemClock.now_millis() / 1_000;
    signer
        .verify_request(
            method,
            path,
            &lower,
            content_digest,
            signature_input,
            signature,
            body,
            now_secs,
        )
        .map_err(ApiError::new)
}

/// Enforces that the authenticated `(tenant, actor)` in `ctx` holds an active GDPR
/// [`LegalBasis`] for `raw_purpose` (blocking revoked/expired consent and Art. 17 erased subjects).
pub fn enforce_privacy_purpose(
    registry: &dyn PrivacyGovernancePort,
    ctx: &ExecutionContext,
    raw_purpose: &str,
) -> Result<LegalBasis, ApiError> {
    let tenant_id = ctx.tenant().ok_or_else(|| {
        ApiError::new(DomainError::unauthorized(
            "Missing authenticated `tenant` context required for GDPR governance",
        ))
    })?;
    let subject_id = ctx.actor().ok_or_else(|| {
        ApiError::new(DomainError::unauthorized(
            "Missing authenticated `actor` context required for GDPR governance",
        ))
    })?;
    let purpose = ProcessingPurpose::parse(raw_purpose).map_err(ApiError::new)?;
    let now_secs = SystemClock.now_millis() / 1_000;
    registry
        .require_lawful_basis(tenant_id, subject_id, &purpose, now_secs)
        .map_err(ApiError::new)
}

/// Verifies mutual-TLS peer identity from `x-forwarded-client-cert` (`XFCC`) against
/// `verifier` (`spiffe://<trust-domain>/...`) and optional RFC 8705 `expected_x5t_s256`.
pub fn verify_mtls_spiffe_headers(
    verifier: &MtlsTrustVerifier,
    headers: &HeaderMap,
    expected_x5t_s256: Option<&str>,
) -> Result<VerifiedMtlsPeer, ApiError> {
    let xfcc = header_str(headers, X_FORWARDED_CLIENT_CERT_HEADER)?;
    verifier
        .verify_xfcc_header(xfcc, expected_x5t_s256)
        .map_err(ApiError::new)
}

/// Renders a [`CloudEventEnvelope`] as an Axum HTTP response using CNCF CloudEvents v1.0.2
/// Structured Content Mode (`application/cloudevents+json`) alongside Binary-mode `ce-*` headers.
pub fn cloudevent_structured_response(status: StatusCode, event: &CloudEventEnvelope) -> Response {
    let body = event.to_structured_json();
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, CLOUDEVENTS_JSON_CONTENT_TYPE);
    for (k, v) in event.to_binary_http_headers() {
        if k != "content-type" {
            if let Ok(hv) = HeaderValue::from_str(&v) {
                builder = builder.header(k.as_str(), hv);
            }
        }
    }
    builder
        .body(Body::from(body))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

/// Renders an RFC 7643 / RFC 7644 [`ScimUserResource`] as an Axum HTTP response with
/// `Content-Type: application/scim+json` and weak entity tag `ETag: W/"v<version>"`.
pub fn scim_json_response(status: StatusCode, user: &ScimUserResource) -> Response {
    let body = user.to_scim_json();
    let etag = user.etag();
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, SCIM_JSON_CONTENT_TYPE);
    if let Ok(hv) = HeaderValue::from_str(&etag) {
        builder = builder.header(header::ETAG, hv);
    }
    builder
        .body(Body::from(body))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

/// Executes a balanced Pacioli double-entry [`JournalEntryDraft`] against `ledger`
/// using the current [`ExecutionContext`] Clock timestamp, mapping imbalanced/currency/idempotency
/// violations to RFC 9457 [`ApiError`].
pub fn post_balanced_journal_entry(
    ledger: &dyn LedgerPort,
    _ctx: &ExecutionContext,
    draft: JournalEntryDraft,
    now_millis: u64,
) -> Result<CommittedJournalEntry, ApiError> {
    ledger.post_entry(draft, now_millis).map_err(ApiError::new)
}

/// Validates `Content-Type: application/json-patch+json` and protected-pointer immutability
/// before applying an atomic RFC 6902 [`JsonPatchDocument`].
pub fn validate_rfc6902_patch_request(
    headers: &HeaderMap,
    patch: &JsonPatchDocument,
    protected_prefixes: &[&str],
) -> Result<(), ApiError> {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let media_type = ct.split(';').next().unwrap_or("").trim();
    if !media_type.eq_ignore_ascii_case(APPLICATION_JSON_PATCH_CONTENT_TYPE) {
        return Err(ApiError::new(DomainError::validation(
            "http.unsupported_patch_media_type",
            format!("Expected Content-Type `{APPLICATION_JSON_PATCH_CONTENT_TYPE}`"),
        )));
    }
    patch
        .ensure_protected_paths_untouched(protected_prefixes)
        .map_err(ApiError::new)
}

/// Verifies a W3C WebAuthn / FIDO2 Passkey `Get` assertion against `registry` and
/// returns the updated [`PasskeyCredentialRecord`] (advancing `signCount`).
#[allow(clippy::too_many_arguments)]
pub fn verify_webauthn_assertion_request(
    registry: &dyn PasskeyCeremonyPort,
    tenant_id: &str,
    subject_id: &str,
    credential_id: &str,
    challenge_b64url: &str,
    origin: &str,
    auth_data: &[u8],
    now_secs: u64,
) -> Result<PasskeyCredentialRecord, ApiError> {
    registry
        .verify_assertion(
            tenant_id,
            subject_id,
            credential_id,
            ClientDataCeremony::Get,
            challenge_b64url,
            origin,
            auth_data,
            now_secs,
        )
        .map_err(ApiError::new)
}

/// Evaluates [`AdaptiveConcurrencyLimiter`] admission using `x-linda-priority`, returning an RAII
/// [`AdaptivePermit`] or an RFC 9457 `429 Too Many Requests` / overload [`ApiError`].
pub fn enforce_adaptive_load_shedding(
    limiter: &AdaptiveConcurrencyLimiter,
    headers: &HeaderMap,
) -> Result<AdaptivePermit, ApiError> {
    let raw_prio = headers
        .get(X_LOAD_PRIORITY_HEADER)
        .and_then(|v| v.to_str().ok());
    let priority = RequestPriority::from_header(raw_prio);
    limiter.try_acquire(priority).map_err(ApiError::new)
}

/// Propagates or advances causal [`HybridLogicalClock`] state from `x-linda-hlc`, rejecting
/// remote clocks that exceed the configured cluster drift ceiling.
pub fn propagate_hlc_header(
    hlc: &HybridLogicalClock,
    headers: &HeaderMap,
    physical_unix_ms: u64,
) -> Result<HlcTimestamp, ApiError> {
    if let Some(raw_val) = headers.get(X_LINDA_HLC_HEADER) {
        let raw_str = raw_val.to_str().map_err(|_| {
            ApiError::new(DomainError::validation(
                "hlc.non_ascii_header",
                "Header `x-linda-hlc` must be valid ASCII",
            ))
        })?;
        let remote = HlcTimestamp::parse_wire(raw_str).map_err(ApiError::new)?;
        hlc.observe_remote(physical_unix_ms, remote)
            .map_err(ApiError::new)
    } else {
        hlc.now_at(physical_unix_ms).map_err(ApiError::new)
    }
}

/// Shields downstream caches and SQL databases against cache-penetration attacks by rejecting
/// keys guaranteed absent from `filter` (`0%` false negatives) with an immediate RFC 9457 `404`.
pub fn guard_negative_lookup_bloom(
    filter: &ScalableBloomFilter,
    resource_key: &str,
) -> Result<(), ApiError> {
    if !filter.might_contain(resource_key) {
        return Err(ApiError::new(DomainError::not_found(
            "bloom.definitely_absent",
            format!("Resource `{resource_key}` is not present in probabilistic index"),
        )));
    }
    Ok(())
}

/// Updates the `CountMinSketch` frequency estimator for the authenticated `tenant` in `ctx`,
/// returning `(estimated_hits, is_heavy_hitter)` so handlers can route celebrity tenants to
/// dedicated L1 caches or isolated shards.
pub fn record_heavy_hitter_tenant(
    sketch: &CountMinSketch,
    ctx: &ExecutionContext,
    hot_threshold: u64,
) -> Result<(u64, bool), ApiError> {
    let tenant_id = ctx.tenant().ok_or_else(|| {
        ApiError::new(DomainError::unauthorized(
            "Missing authenticated `tenant` context required for heavy-hitter telemetry",
        ))
    })?;
    let est = sketch.add_and_estimate(tenant_id, 1);
    Ok((est, est >= hot_threshold.max(1)))
}

/// Parses an inter-node `x-linda-swim-gossip` piggyback header
/// (`node_id;endpoint;zone;incarnation;ALIVE|SUSPECT|DEAD|LEFT`) and feeds it into [`SwimGossipEngine`].
pub fn ingest_swim_gossip_header(
    headers: &HeaderMap,
    engine: &SwimGossipEngine,
    now_ms: u64,
) -> Result<Option<ClusterMemberRecord>, ApiError> {
    let Some(raw_val) = headers.get(X_SWIM_GOSSIP_HEADER) else {
        return Ok(None);
    };
    let raw = raw_val.to_str().map_err(|_| {
        ApiError::new(DomainError::validation(
            "swim.invalid_header_encoding",
            "Malformed non-ASCII `x-linda-swim-gossip` header",
        ))
    })?;
    let parts: Vec<&str> = raw.split(';').map(str::trim).collect();
    if parts.len() != 5 {
        return Err(ApiError::new(DomainError::validation(
            "swim.invalid_header_arity",
            "Expected `node_id;endpoint;zone;incarnation;STATE` in `x-linda-swim-gossip`",
        )));
    }
    let incarnation = parts[3].parse::<u64>().map_err(|_| {
        ApiError::new(DomainError::validation(
            "swim.invalid_incarnation",
            "SWIM incarnation must be an unsigned 64-bit integer",
        ))
    })?;
    let state = match parts[4].to_ascii_uppercase().as_str() {
        "ALIVE" => MemberLifecycleState::Alive,
        "SUSPECT" => MemberLifecycleState::Suspect,
        "LEFT" => MemberLifecycleState::Left,
        "DEAD" | "CONFIRM_DEAD" => MemberLifecycleState::ConfirmDead,
        _ => {
            return Err(ApiError::new(DomainError::validation(
                "swim.invalid_state",
                "SWIM state must be ALIVE, SUSPECT, LEFT, or DEAD",
            )));
        }
    };
    let rec = engine
        .apply_rumour(parts[0], parts[1], parts[2], incarnation, state, now_ms)
        .map_err(ApiError::new)?;
    Ok(Some(rec))
}

/// Scan-resistant L1 cache read-through helper backed by any [`TieredCachePort`] (`WTinyLfuCache`),
/// returning `(value, cache_hit)`.
pub fn lookup_or_store_wtinylfu_l1<V, F>(
    cache: &dyn TieredCachePort<V>,
    cache_key: &str,
    loader: F,
) -> Result<(V, bool), ApiError>
where
    V: Clone,
    F: FnOnce() -> Result<V, DomainError>,
{
    if let Some(hit) = cache.get(cache_key) {
        return Ok((hit, true));
    }
    let fresh = loader().map_err(ApiError::new)?;
    cache.put(cache_key.to_owned(), fresh.clone());
    Ok((fresh, false))
}

/// Evaluates [`TailLatencyHedgePort`] (`TailLatencyHedger`) for incoming read traffic,
/// suppressing recursive hedging if `x-linda-hedged-attempt` is already set.
pub fn evaluate_tail_hedge_budget(
    headers: &HeaderMap,
    hedger: &dyn TailLatencyHedgePort,
) -> TailHedgeDecision {
    if headers.contains_key(X_HEDGED_REQUEST_HEADER) {
        return TailHedgeDecision {
            hedge_delay_ms: u64::MAX,
            p95_ms: 0,
            p99_ms: 0,
            budget_permitted: false,
        };
    }
    hedger.plan_hedge_attempt()
}

/// Ensures strong-consistency control-plane mutations only execute on an elected Raft `Leader`,
/// returning `current_term` on success or an RFC 9457 `409 Conflict` ProblemDetails carrying
/// the known leader hint.
pub fn require_raft_leader_for_write(quorum: &dyn RaftQuorumPort) -> Result<u64, ApiError> {
    if quorum.role() == RaftRole::Leader {
        return Ok(quorum.current_term());
    }
    let hint = quorum
        .known_leader()
        .unwrap_or_else(|| "election-in-progress".to_owned());
    Err(ApiError::new(DomainError::conflict(
        "raft.follower_redirect",
        format!("Node is not the active Raft leader (leader hint: {hint})"),
    )))
}

/// Evaluates [`GeoFederationPort`] (`GeoFederationRouter`) honoring any sovereign
/// `x-linda-residency-zone` pin header (`EU`, `US`, etc.).
pub fn route_geo_federated_request(
    headers: &HeaderMap,
    router: &dyn GeoFederationPort,
) -> Result<GeoRoutePlan, ApiError> {
    let zone = extract_safe_header(headers, X_RESIDENCY_ZONE_HEADER, 16);
    router.plan_route(zone.as_deref()).map_err(ApiError::new)
}

/// Enqueues a tenant workload into [`FairQueuePort`] (`DeficitRoundRobinScheduler`),
/// isolating noisy-neighbor bursts into RFC 9457 `429 Too Many Requests` without impacting peers.
pub fn enqueue_fair_tenant_work<T>(
    scheduler: &dyn FairQueuePort<T>,
    tenant_id: &str,
    payload: T,
    cost_units: u32,
) -> Result<(), ApiError> {
    scheduler
        .enqueue(tenant_id, payload, cost_units)
        .map_err(ApiError::new)
}

/// Evaluates [`HierarchicalShaperPort`] (`HierarchicalTokenBucket`) using `x-linda-traffic-class`
/// (defaulting to `"interactive"`), returning `429 Too Many Requests` when CIR/EIR ceilings saturate.
pub fn enforce_htb_bandwidth_class(
    headers: &HeaderMap,
    shaper: &dyn HierarchicalShaperPort,
    tokens: u64,
    now_ms: u64,
) -> Result<HtbAdmissionVerdict, ApiError> {
    let class_name = extract_safe_header(headers, X_TRAFFIC_CLASS_HEADER, 32)
        .unwrap_or_else(|| "interactive".to_owned());
    let verdict = shaper
        .try_consume(&class_name, tokens, now_ms)
        .map_err(ApiError::new)?;
    match verdict {
        HtbAdmissionVerdict::Throttled { retry_after_ms } => {
            Err(ApiError::new(DomainError::rate_limited(format!(
                "HTB class `{class_name}` exceeded CIR/EIR ceiling; retry after {retry_after_ms}ms"
            ))))
        }
        admitted => Ok(admitted),
    }
}

/// Picks the lowest-latency healthy upstream replica using [`LoadBalancerPort`] (`P2cPeakEwmaBalancer`).
pub fn select_p2c_upstream_backend(
    balancer: &dyn LoadBalancerPort,
) -> Result<SelectedBackend, ApiError> {
    balancer.pick_backend().map_err(ApiError::new)
}

/// Parses `x-linda-deadline-ms` (or applies `default_timeout_ms`) into a [`DeadlineBudget`],
/// rejecting malformed or insufficient budgets before hitting downstream pools.
pub fn enforce_request_deadline_budget(
    headers: &HeaderMap,
    now_ms: u64,
    default_timeout_ms: u64,
    reserve_overhead_ms: u64,
) -> Result<DeadlineBudget, ApiError> {
    match headers.get(X_DEADLINE_BUDGET_HEADER) {
        Some(raw) => {
            let s = raw.to_str().map_err(|_| {
                ApiError::new(DomainError::validation(
                    "deadline.invalid_ascii",
                    "x-linda-deadline-ms must be valid ASCII",
                ))
            })?;
            DeadlineBudget::from_wire_header(s, now_ms, default_timeout_ms, reserve_overhead_ms)
                .map_err(ApiError::new)
        }
        None => DeadlineBudget::from_timeout(now_ms, default_timeout_ms, reserve_overhead_ms)
            .map_err(ApiError::new),
    }
}

/// Compares a peer replica's `x-linda-merkle-root` header against local [`AntiEntropyPort`] root,
/// returning `true` if synchronized or `false` if anti-entropy bucket repair is needed.
pub fn verify_replica_merkle_root_header(
    headers: &HeaderMap,
    tree: &dyn AntiEntropyPort,
) -> Result<bool, ApiError> {
    let peer_hex = header_str(headers, X_MERKLE_ROOT_HEADER)?;
    Ok(peer_hex.eq_ignore_ascii_case(&tree.root_hash_hex()))
}

/// Verifies an RFC 9449 `DPoP` sender-constrained proof against [`DpopVerifier`], converting
/// method/URI/clock-skew/hash mismatches or `jti` replays into RFC 9457 [`ApiError`] responses.
pub fn verify_dpop_proof_claims(
    verifier: &DpopVerifier,
    proof: &DpopProofClaims,
    expectation: DpopRequestExpectation<'_>,
) -> Result<(), ApiError> {
    verifier
        .verify_expectation(proof, expectation)
        .map_err(ApiError::new)
}

/// Records an observed HTTP request latency (`latency_us`) into [`DdSketchQuantile`] and returns
/// the live [`DdSketchSummary`] snapshot (`p50`, `p95`, `p99`).
pub fn record_ddsketch_latency_us(
    sketch: &DdSketchQuantile,
    latency_us: f64,
) -> Result<Option<DdSketchSummary>, ApiError> {
    sketch.record(latency_us).map_err(ApiError::new)?;
    Ok(sketch.summary())
}

/// Evaluates [`ZanzibarRebacEngine`] honoring optional `x-linda-zookie` New-Enemy causal tokens,
/// returning `403 Forbidden` when the principal lacks `relation` on `object` or `409 Conflict`
/// when the local replica lags behind `min_zookie`.
pub fn enforce_zanzibar_rebac_permission(
    headers: &HeaderMap,
    engine: &ZanzibarRebacEngine,
    object: &ObjectRef,
    relation: &str,
    principal_id: &str,
) -> Result<(), ApiError> {
    let min_zookie = match headers.get(X_ZOOKIE_TOKEN_HEADER) {
        Some(raw) => {
            let s = raw.to_str().map_err(|_| {
                ApiError::new(DomainError::validation(
                    "rebac.invalid_zookie_header",
                    "Header `x-linda-zookie` contains invalid ASCII",
                ))
            })?;
            let digits = s.trim().strip_prefix("zookie:").unwrap_or_else(|| s.trim());
            let seq = digits.parse::<u64>().map_err(|_| {
                ApiError::new(DomainError::validation(
                    "rebac.invalid_zookie_token",
                    "Header `x-linda-zookie` must match `zookie:<u64>` or `<u64>`",
                ))
            })?;
            Some(seq)
        }
        None => None,
    };
    let granted = engine
        .check_permission(object, relation, principal_id, min_zookie)
        .map_err(ApiError::new)?;
    if !granted {
        return Err(ApiError::new(DomainError::forbidden(format!(
            "Principal `{principal_id}` lacks `{relation}` on `{}:{}`",
            object.namespace, object.object_id
        ))));
    }
    Ok(())
}

/// Feeds an HTTP/gRPC delivery sample into [`BbrPacingController`] and returns the updated
/// [`BbrSnapshot`] (`BtlBw`, `RTprop`, `BDP`, `cwnd`, and `pacing_interval_us`).
pub fn observe_bbr_delivery_sample(
    controller: &BbrPacingController,
    delivered_bytes: u64,
    interval_us: u64,
    rtt_us: u64,
    inflight_bytes: u64,
    now_ms: u64,
) -> Result<BbrSnapshot, ApiError> {
    controller
        .on_ack_sample(delivered_bytes, interval_us, rtt_us, inflight_bytes, now_ms)
        .map_err(ApiError::new)
}

/// Validates and commits an MVCC Serializable Snapshot Isolation (`SSI`) transaction `tx_id`,
/// returning `409 Conflict` (`ssi_serialization_failure` / SQLSTATE `40001` retryable error)
/// when a write-skew `rw`-antidependency pivot is detected.
pub fn commit_ssi_serializable_tx(
    manager: &SsiConflictManager,
    tx_id: u64,
) -> Result<u64, ApiError> {
    manager.commit_tx(tx_id).map_err(ApiError::new)
}

/// Executes sparse Okapi [`Bm25InvertedIndex`] lexical search and fuses it with `dense_doc_ids`
/// using Cormack-Clarke-Buettcher [`ReciprocalRankFusion`] (`x-linda-rrf-k` optional override).
pub fn fuse_hybrid_bm25_and_dense_hits(
    headers: &HeaderMap,
    bm25: &Bm25InvertedIndex,
    default_rrf: &ReciprocalRankFusion,
    query: &str,
    dense_doc_ids: &[String],
    top_k: usize,
) -> Result<Vec<HybridFusionHit>, ApiError> {
    let rrf = match headers.get(X_HYBRID_RRF_K_HEADER) {
        Some(raw) => {
            let parsed_k = raw
                .to_str()
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .ok_or_else(|| {
                    ApiError::new(DomainError::validation(
                        "hybrid.invalid_rrf_k",
                        "Header `x-linda-rrf-k` must be an integer in 1..=10000",
                    ))
                })?;
            ReciprocalRankFusion::new(parsed_k).map_err(ApiError::new)?
        }
        None => *default_rrf,
    };
    let lexical_ids: Vec<String> = bm25
        .search(query, top_k.saturating_mul(2).max(16))
        .into_iter()
        .map(|h| h.doc_id)
        .collect();
    Ok(rrf.fuse_weighted_lists(&[(&lexical_ids, 1.0), (dense_doc_ids, 1.0)], top_k))
}

/// Enqueues a deterministic read/write set declaration into [`CalvinSequencer`] so multi-partition
/// transactions execute in lock-free parallel waves without distributed `2PC` deadlocks.
pub fn sequence_calvin_deterministic_tx(
    sequencer: &CalvinSequencer,
    tx: DeterministicTxRequest,
) -> Result<usize, ApiError> {
    sequencer.enqueue_tx(tx).map_err(ApiError::new)
}

/// Charges `epsilon` from a tenant's [`PrivacyBudgetAccountant`] (`429 Too Many Requests` when
/// exhausted) and returns a Laplace-perturbed [`DpQueryReceipt`].
pub fn consume_differential_privacy_budget(
    accountant: &PrivacyBudgetAccountant,
    tenant_id: &str,
    true_value: f64,
    l1_sensitivity: f64,
    epsilon: f64,
    nonce_seed: u64,
) -> Result<DpQueryReceipt, ApiError> {
    accountant
        .apply_laplace_mechanism(tenant_id, true_value, l1_sensitivity, epsilon, nonce_seed)
        .map_err(ApiError::new)
}

/// Selects a candidate route or canary arm via [`ThompsonBetaRouter`] (honoring an optional
/// safe `x-linda-bandit-arm` sticky override header when present).
pub fn select_thompson_bandit_route(headers: &HeaderMap, router: &ThompsonBetaRouter) -> String {
    if let Some(pinned) = extract_safe_header(headers, X_BANDIT_ARM_HEADER, 64) {
        if router.snapshot().iter().any(|s| s.arm_id == pinned) {
            return pinned;
        }
    }
    router.sample_thompson_arm()
}

/// Evaluates `TAPIR` replica votes via [`TapirCoordinatorEngine`], returning `"1rtt-fast"` or
/// `"2rtt-slow"` on commit and `409 Conflict` (`ApiError`) when OCC quorum aborts.
pub fn decide_tapir_consensus_quorum(
    coordinator: &TapirCoordinatorEngine,
    votes: &[PrepareVote],
) -> Result<&'static str, ApiError> {
    match coordinator.evaluate_prepare_quorum(votes) {
        TapirQuorumOutcome::FastPathCommit => Ok("1rtt-fast"),
        TapirQuorumOutcome::SlowPathCommit => Ok("2rtt-slow"),
        TapirQuorumOutcome::RetryWithTimestamp { suggested_ts } => {
            Err(ApiError::new(DomainError::conflict(
                "tapir_retry_timestamp",
                format!(
                    "TAPIR quorum requested retry at logical timestamp ({}, {})",
                    suggested_ts.time, suggested_ts.client_id
                ),
            )))
        }
        TapirQuorumOutcome::InsufficientResponses | TapirQuorumOutcome::Abort => {
            Err(ApiError::new(DomainError::conflict(
                "tapir_quorum_aborted",
                "TAPIR inconsistent-replication OCC quorum aborted conflicting transaction",
            )))
        }
    }
}

/// Seals `plaintext` under [`EnvelopeKmsVault`] with tenant-bound AEAD AAD (`X-Tenant-Id`),
/// returning the [`SealedEnvelopeBlob`] encrypted under an ephemeral ChaCha20-Poly1305 DEK.
pub fn seal_tenant_payload_envelope(
    headers: &HeaderMap,
    vault: &EnvelopeKmsVault,
    resource_id: &str,
    plaintext: &[u8],
) -> Result<SealedEnvelopeBlob, ApiError> {
    let tenant =
        extract_safe_header(headers, X_TENANT_ID_HEADER, 64).unwrap_or_else(|| "default".into());
    let aad = format!("tenant={tenant};resource={resource_id}");
    vault
        .seal_envelope(aad.as_bytes(), plaintext)
        .map_err(ApiError::new)
}

/// Feeds live request telemetry into [`PredictivePidAutoscaler`] (EWMA + Anti-Windup PID +
/// Little's Law `L = lambda * W`) and returns the bounded [`AutoscalerDecision`].
pub fn recommend_pid_autoscaler_replicas(
    autoscaler: &PredictivePidAutoscaler,
    arrival_rate_rps: f64,
    p95_service_latency_ms: f64,
    observed_utilization: f64,
) -> AutoscalerDecision {
    autoscaler.evaluate_tick(
        arrival_rate_rps,
        (p95_service_latency_ms / 1_000.0).max(0.000_1),
        observed_utilization,
    )
}

/// Checks `X-Linda-Revocation-Jti` against a deletable CoNEXT 2014 [`CuckooFilter`], rejecting
/// revoked JWT `jti` / session fingerprints in `O(1)` 2-bucket cache-line lookups (`401`).
pub fn enforce_cuckoo_token_not_revoked(
    headers: &HeaderMap,
    revocation_filter: &CuckooFilter,
) -> Result<(), ApiError> {
    if let Some(jti) = extract_safe_header(headers, X_REVOCATION_FINGERPRINT_HEADER, 128) {
        if revocation_filter.contains(jti.as_bytes()) {
            return Err(ApiError::new(DomainError::unauthorized(
                "Bearer token jti or session fingerprint has been revoked in CuckooFilter",
            )));
        }
    }
    Ok(())
}

/// Resolves `request_path` via longest-prefix match in [`ConcurrentArtIndex`], returning `(matched_prefix, target)`
/// or `404 Not Found` (`ApiError`) when no dynamic gateway prefix matches.
pub fn resolve_art_longest_prefix_route(
    art_index: &ConcurrentArtIndex,
    request_path: &str,
) -> Result<(String, String), ApiError> {
    let (prefix_bytes, target_bytes) = art_index
        .longest_prefix_match(request_path.as_bytes())
        .ok_or_else(|| {
            ApiError::new(DomainError::not_found("art_route", request_path.to_owned()))
        })?;
    let prefix = String::from_utf8_lossy(&prefix_bytes).into_owned();
    let target = String::from_utf8_lossy(&target_bytes).into_owned();
    Ok((prefix, target))
}

/// Looks up `cache_key` in the NSDI 2024 [`ShardedSieveCache`] using lock-free `AtomicBool` reads,
/// populating and caching the value via `loader` on cache misses without LRU promotion write contention.
pub fn lookup_or_populate_sieve_cache<F>(
    sieve_cache: &ShardedSieveCache,
    cache_key: &str,
    loader: F,
) -> Result<(Vec<u8>, bool), ApiError>
where
    F: FnOnce() -> Result<Vec<u8>, ApiError>,
{
    if let Some(hit) = sieve_cache.get(cache_key) {
        return Ok((hit, true));
    }
    let fresh = loader()?;
    sieve_cache.put(cache_key, fresh.clone());
    Ok((fresh, false))
}

/// Records an HTTP request latency sample (`us`) into a [`ConcurrentTDigest`] and returns
/// the updated exact-tail [`TDigestSummary`] (`P50`, `P95`, `P99`, `P99.9`).
pub fn record_tdigest_tail_latency_us(
    tdigest: &ConcurrentTDigest,
    latency_us: u64,
) -> Result<TDigestSummary, ApiError> {
    tdigest.record(latency_us as f64).map_err(ApiError::new)?;
    tdigest.summary().ok_or_else(|| {
        ApiError::new(DomainError::validation(
            "tdigest",
            "t-Digest summary unavailable on empty sketch",
        ))
    })
}

/// Routes `flow_key` in $O(1)$ via Google NSDI 2016 [`ConcurrentMaglevRouter`], rejecting empty flow keys.
pub fn route_maglev_o1_flow(
    maglev: &ConcurrentMaglevRouter,
    flow_key: &str,
) -> Result<String, ApiError> {
    let trimmed = flow_key.trim();
    if trimmed.is_empty() {
        return Err(ApiError::new(DomainError::validation(
            "maglev.flow_key",
            "Maglev flow routing key must be non-empty",
        )));
    }
    Ok(maglev.lookup(trimmed.as_bytes()))
}

/// Evaluates Zhang SIGMOD 2018 [`SuccinctRangeFilter`] (`SuRF`) before touching cold SSTables/DB partitions,
/// guaranteeing **zero false negatives** on closed byte-lexicographic range scans `[lower_key, upper_key]`.
pub fn guard_surf_range_scan(
    surf: &SuccinctRangeFilter,
    lower_key: &str,
    upper_key: &str,
) -> Result<bool, ApiError> {
    surf.may_contain_range(lower_key.as_bytes(), upper_key.as_bytes())
        .map_err(ApiError::new)
}

/// Executes a linearizable `CRAQ` Apportioned Query on [`ChainReplicationTopology`], serving
/// `Clean` keys locally in 0 network hops and returning `QueryTailVersion` when `Dirty` writes are in flight.
pub fn resolve_craq_apportioned_read(
    craq: &ChainReplicationTopology,
    object_key: &str,
) -> Result<ApportionedReadDecision, ApiError> {
    craq.apportioned_read(object_key).map_err(ApiError::new)
}

///Read-through helper over SOSP 2023 [`ShardedS3FifoCache`]: returns `(payload, true)` on lock-free
/// atomic hit or populates `Small`/`Main` FIFO via `loader` and returns `(payload, false)`.
pub fn lookup_or_populate_s3fifo_cache<F>(
    s3fifo: &ShardedS3FifoCache,
    cache_key: &str,
    loader: F,
) -> Result<(Vec<u8>, bool), ApiError>
where
    F: FnOnce() -> Result<Vec<u8>, ApiError>,
{
    if let Some(hit) = s3fifo.get(cache_key) {
        return Ok((hit, true));
    }
    let fresh = loader()?;
    s3fifo.put(cache_key, fresh.clone());
    Ok((fresh, false))
}

/// Claims a global $O(1)$ `CORFU` log offset token, seals `payload` write-once, and returns
/// `(log_offset, ReplicaProjectionTarget)` for striped flash durability.
pub fn sequence_corfu_shared_log_append(
    corfu: &CorfuSharedLogEngine,
    payload: &[u8],
) -> Result<(u64, ReplicaProjectionTarget), ApiError> {
    let offset = corfu.claim_append_tokens(1).map_err(ApiError::new)?;
    corfu
        .write_at_offset(offset, payload.to_vec())
        .map_err(ApiError::new)?;
    Ok((offset, corfu.project_offset(offset)))
}

/// Executes an ordered byte-lexicographic range scan over EuroSys 2012 [`ConcurrentMasstreeIndex`].
pub fn scan_masstree_prefix_range(
    masstree: &ConcurrentMasstreeIndex,
    lower_key: &str,
    upper_key: &str,
    limit: usize,
) -> Result<Vec<MasstreeKeyValue>, ApiError> {
    masstree
        .scan_range(lower_key.as_bytes(), upper_key.as_bytes(), limit)
        .map_err(ApiError::new)
}

/// Upserts a record into the SIGMOD 2018 [`FasterHybridLogEngine`] (`InPlaceMutable` vs `AppendedTail`)
/// and returns `(FasterUpsertPath, current_epoch)`.
pub fn upsert_faster_hybrid_log_record(
    faster: &FasterHybridLogEngine,
    key: &str,
    value: Vec<u8>,
) -> Result<(FasterUpsertPath, u64), ApiError> {
    let path = faster.upsert(key, value).map_err(ApiError::new)?;
    Ok((path, faster.current_epoch()))
}

/// Estimates sub-linear set intersection $|A \cap B|$ across two DataSketches [`ThetaSketch`] summaries.
pub fn estimate_theta_set_intersection(left: &ThetaSketch, right: &ThetaSketch) -> f64 {
    left.estimate_intersection(right)
}

/// Response telemetry header reporting executed zero-reflection Around AOP advice hops.
pub const X_AOP_ADVICE_HOPS_HEADER: &str = "x-linda-aop-advice-hops";

/// Response telemetry header reporting safe non-RCE predicate DSL evaluation verdict.
pub const X_PREDICATE_GUARD_HEADER: &str = "x-linda-predicate-guard";

/// Compiles and evaluates a safe, RCE-impossible [`SafePredicateAst`] route/bean guard
/// (surpassing Spring `SpEL` `@ConditionalOnExpression` without reflection).
pub fn evaluate_route_predicate_guard(
    expression: &str,
    limits: PredicateDslLimits,
    context: &PredicateEvalContext,
) -> Result<bool, ApiError> {
    let ast = SafePredicateAst::compile_with_limits(expression, limits).map_err(ApiError::new)?;
    Ok(ast.evaluate(context))
}

/// Computes deterministic parallel topological startup waves for registered lifecycle components.
pub fn plan_phased_startup_waves(
    specs: Vec<LifecycleComponentSpec>,
) -> Result<Vec<StartupWave>, ApiError> {
    let mut planner = PhasedParallelStartupPlanner::new();
    for spec in specs {
        planner.register(spec).map_err(ApiError::new)?;
    }
    planner.plan_startup_waves().map_err(ApiError::new)
}

/// Response telemetry header advertising available Reactive Streams downstream demand credits.
pub const X_BACKPRESSURE_CREDITS_HEADER: &str = "x-linda-backpressure-credits";

/// Request/response header carrying Enterprise Integration Pattern correlation group IDs.
pub const X_EIP_CORRELATION_ID_HEADER: &str = "x-linda-eip-correlation-id";

/// Response telemetry header carrying optimistic CAS `state_version` of a Guarded State Machine.
pub const X_FSM_STATE_VERSION_HEADER: &str = "x-linda-fsm-state-version";

/// Evaluates whether a credit-governed reactive stream controller is open for producer admission,
/// returning `429 Too Many Requests` (`ProblemDetails`) when hysteresis backpressure is paused.
pub fn evaluate_stream_admission_window<T>(
    controller: &CreditFlowController<T>,
) -> Result<StreamSubscriberSnapshot, ApiError> {
    let snap = controller.snapshot();
    if snap.watermark_signal == WatermarkSignal::PausedBackpressure {
        return Err(ApiError::new(DomainError::rate_limited(format!(
            "Reactive credit stream paused at buffered={}/{} (credits={})",
            snap.buffered_items, snap.capacity, snap.downstream_credits
        ))));
    }
    Ok(snap)
}

/// Response telemetry header advertising remaining AI token quota for the authenticated tenant.
pub const X_AI_TOKEN_REMAINING_HEADER: &str = "x-linda-ai-tokens-remaining";

/// Response telemetry header advertising the active MVCC configuration epoch (`VersionedConfigLedger`).
pub const X_CONFIG_EPOCH_HEADER: &str = "x-linda-config-epoch";

/// Response header indicating post-authentication session-fixation ID rotation (`BoundedSessionVault`).
pub const X_SESSION_ROTATED_HEADER: &str = "x-linda-session-rotated";

/// Enforces `PromptInjectionFirewall` and atomically debits `TokenCostBudgetLedger` before
/// dispatching an AI/RAG model request, mapping prompt threats to `403 Forbidden` and quota
/// exhaustion to `429 Too Many Requests` (`RFC 9457 ProblemDetails`).
pub fn evaluate_ai_prompt_admission(
    firewall: &PromptInjectionFirewall,
    ledger: &TokenCostBudgetLedger,
    tenant_id: &str,
    prompt: &str,
    estimated_tokens: u64,
    estimated_micro_usd: u64,
) -> Result<TenantAiBudgetSnapshot, ApiError> {
    firewall.enforce(prompt).map_err(|err| match err {
        RagPipelineError::PromptBlocked { rule_id, risk_bps } => {
            ApiError::new(DomainError::forbidden(format!(
                "Prompt blocked by guardrail `{rule_id}` (risk={risk_bps} bps)"
            )))
        }
        other => ApiError::new(DomainError::validation(
            "ai.guardrail_error",
            other.to_string(),
        )),
    })?;
    ledger
        .try_debit(tenant_id, estimated_tokens, estimated_micro_usd)
        .map_err(|err| match err {
            RagPipelineError::TokenBudgetExceeded { .. }
            | RagPipelineError::CostBudgetExceeded { .. } => {
                ApiError::new(DomainError::rate_limited(err.to_string()))
            }
            other => ApiError::new(DomainError::validation(
                "ai.invalid_tenant_budget",
                other.to_string(),
            )),
        })
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Result<&'a str, ApiError> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            ApiError::new(DomainError::unauthorized(format!(
                "Missing or invalid required `{name}` webhook header"
            )))
        })
}

fn extract_safe_header(headers: &HeaderMap, name: &str, max_len: usize) -> Option<String> {
    let raw = headers.get(name)?.to_str().ok()?.trim();
    if raw.is_empty()
        || raw.len() > max_len
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return None;
    }
    Some(raw.to_owned())
}
