//! Linda's feature-gated facade crate.

pub use linda_autoconfigure as autoconfigure;
pub use linda_autoconfigure_macros::{conditional_on_missing_component, conditional_on_property};
pub use linda_core as core;
pub use linda_core::*;
pub use linda_core::{log_debug, log_error, log_info, log_trace, log_warn};
pub use linda_macros::{
    bean, component, configuration, configuration_properties, delete, event_listener, get,
    linda_application, linda_data_test, linda_web_test, patch, post, pre_authorize, profile, put,
    rest_controller, scheduled, transactional, RelationalRecord, Repository, Validate,
};
pub use tokio;

#[cfg(feature = "web")]
pub use linda_starter_web as web;
#[cfg(feature = "web")]
pub use linda_starter_web::{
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
    sequence_corfu_shared_log_append, slo_json_response, sse_batch_response, trace_requests,
    upsert_faster_hybrid_log_record, validate_rfc6902_patch_request, verify_dpop_proof_claims,
    verify_mtls_spiffe_headers, verify_presigned_blob_request, verify_replica_merkle_root_header,
    verify_rfc9421_request_signature, verify_totp_header, verify_webauthn_assertion_request,
    verify_webhook_headers, verify_websocket_upgrade_headers, with_otlp_traces_route, ApiError,
    ExecutionContextPolicy, HttpResponse, OpenApiOperation, RouteDescription,
    ValidatedIdempotencyKey, WebApplication, CLOUDEVENTS_JSON_CONTENT_TYPE, CONTENT_DIGEST_HEADER,
    DPOP_HEADER, IDEMPOTENCY_KEY_HEADER, SIGNATURE_HEADER, SIGNATURE_INPUT_HEADER,
    X_AI_TOKEN_REMAINING_HEADER, X_AOP_ADVICE_HOPS_HEADER, X_ART_ROUTE_MATCH_HEADER,
    X_AUTOSCALER_RECOMMENDED_REPLICAS_HEADER, X_BACKPRESSURE_CREDITS_HEADER, X_BANDIT_ARM_HEADER,
    X_BBR_PACING_US_HEADER, X_BWTREE_CONSOLIDATIONS_HEADER, X_CALVIN_EPOCH_HEADER,
    X_CONFIG_EPOCH_HEADER, X_CORFU_LOG_OFFSET_HEADER, X_CRAQ_REPLICA_ROLE_HEADER,
    X_DDSKETCH_P99_US_HEADER, X_DEADLINE_BUDGET_HEADER, X_DP_EPSILON_REMAINING_HEADER,
    X_EIP_CORRELATION_ID_HEADER, X_EPAXOS_INSTANCE_HEADER, X_FASTER_EPOCH_HEADER,
    X_FORWARDED_CLIENT_CERT_HEADER, X_FSM_STATE_VERSION_HEADER, X_HEDGED_REQUEST_HEADER,
    X_HYBRID_RRF_K_HEADER, X_KMS_KEK_VERSION_HEADER, X_LINDA_HLC_HEADER, X_LINDA_TOTP_HEADER,
    X_LOAD_PRIORITY_HEADER, X_MAGLEV_BACKEND_HEADER, X_MASSTREE_SCAN_HITS_HEADER,
    X_MERKLE_ROOT_HEADER, X_OAUTH_SCOPE_HEADER, X_PREDICATE_GUARD_HEADER, X_QUOTA_REMAINING_HEADER,
    X_QUOTA_STATUS_HEADER, X_RAFT_LEADER_HEADER, X_REQUEST_ID_HEADER, X_RESIDENCY_ZONE_HEADER,
    X_REVOCATION_FINGERPRINT_HEADER, X_S3FIFO_TIER_HEADER, X_SERVED_REGION_HEADER,
    X_SESSION_ROTATED_HEADER, X_SNAPSHOT_EPOCH_HEADER, X_SSI_SNAPSHOT_TS_HEADER,
    X_SWIM_GOSSIP_HEADER, X_TAPIR_QUORUM_PATH_HEADER, X_TDIGEST_P999_US_HEADER, X_TENANT_ID_HEADER,
    X_TRAFFIC_CLASS_HEADER, X_UPSTREAM_BACKEND_HEADER, X_ZOOKIE_TOKEN_HEADER,
};

#[cfg(feature = "data")]
pub use linda_starter_data as data;
#[cfg(feature = "data")]
pub use linda_starter_data::{
    build_keyset_select, AiSessionAndConfigSqlCatalog, AuditChainSqlCatalog,
    AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog, AvionicsSupplyChainAndOranSqlCatalog,
    BackfillProgressRecord, BanditArmPosteriorRecord, BanditArmSqlCatalog,
    BatchCheckpointSqlCatalog, BatchStepCheckpointRecord,
    BftQuorumSandboxAuditAndChaosLedgerSqlCatalog, BftSandboxChaosSqlError, BlobMetadataSqlCatalog,
    CdcReplicationSqlCatalog, ColdTierPartitionRecord, ColumnarTierSqlCatalog,
    ConfigEpochRsocketAndDmnSqlCatalog, CraqChainSqlCatalog, CraqVersionSlotRecord, CursorError,
    CustodianKeyShareRecord, DedupChunkManifestRecord, DedupChunkSqlCatalog,
    DicomBuildingAndExperimentSqlCatalog, DirectorySamlAndAmqpSqlCatalog,
    DistributedLeaseSqlCatalog, DistributedLockAndOidcJwkSqlCatalog, DistributedSnapshotSqlCatalog,
    DoubleEntryLedgerSqlCatalog, DurableWorkflowInboxAndAclSqlCatalog, EmbeddingVector,
    EnvelopeKeyVaultSqlCatalog, EpaxosCommandSlotRecord, EpaxosInstanceSqlCatalog,
    ErasureShardSqlCatalog, ErasureStripeManifestRecord, EventStoreSqlCatalog,
    FasterCheckpointSqlCatalog, FasterCheckpointTokenRecord, FullTextSearchCatalog, GeoBoundingBox,
    GeoPoint, GeoSpatialSqlCatalog, GlobalSnapshotCutRecord, HierarchyGraphSqlCatalog,
    IndustrialWalletAndAviationSqlCatalog, IotEdiAndPqcSqlCatalog, JobQueueSqlCatalog,
    JsonDocumentSqlCatalog, KeysetPage, KeysetPageRequest, LakehouseRegtechAndMlsPrivacySqlCatalog,
    MaterializedViewSqlCatalog, MediaBroadcastAndJmapSqlCatalog, MfaEnrollmentSqlCatalog,
    ModulithAndBitemporalSqlCatalog, NetsecBgpCxlAndDoraOscalSqlCatalog,
    NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog, OnlineMigrationSqlCatalog, PartitionBoundsSpec,
    PasskeySqlCatalog, PaymentsAttestationAndGridSqlCatalog, Persisted5gSliceSessionRow,
    PersistedAdsbTcasRvsmRow, PersistedAmqpConfirmRow, PersistedBacnetMatterCommandRow,
    PersistedBftHotStuffQuorumRow, PersistedC2paManifestRow, PersistedCanFdCcsdsRow,
    PersistedConfigEpochRow, PersistedCupedExperimentExposureRow, PersistedCxlNvmeofAllocationRow,
    PersistedDdsRtpsQosRow, PersistedDicomPacsInstanceRow, PersistedDmnAuditRow,
    PersistedDnssecDaneCtRow, PersistedDoraOscalIncidentRow, PersistedDtnBpv7ConjunctionRow,
    PersistedEdiInterchangeRow, PersistedEmirXbrlReportRow, PersistedEtherCatTsnCycleRow,
    PersistedEventPublicationRow, PersistedFencedLockRow, PersistedFixJournalRow,
    PersistedGenomicsVcfCrisprRow, PersistedGs1Vda5050ColdChainRow, PersistedIcebergSnapshotRow,
    PersistedIso8583StanRow, PersistedJmapChangeRow, PersistedJournalStepRow,
    PersistedLorawanUwbApduRow, PersistedMedicalIec60601AidRow, PersistedMlsGroupEpochRow,
    PersistedMpcPsiCohortRow, PersistedMqtt5InboxRow, PersistedNdcAisTelemetryRow,
    PersistedNuclearRpsDosimetryRow, PersistedOcppTransactionRow, PersistedOid4VpAuditRow,
    PersistedOpenLineageWapRow, PersistedOpticalOtnDwdmRow, PersistedPfcpOranSessionRow,
    PersistedPqcKeyRow, PersistedQuantumQkdQecRow, PersistedQuicWebTransportRow,
    PersistedRailEtcsCbtcRow, PersistedRedfishSpdmCduRow, PersistedRpkiVrpRow,
    PersistedRtcm3RaimEpochRow, PersistedSamlReplayRow, PersistedSandboxViolationRow,
    PersistedSbeLobExecutionRow, PersistedScadaDnp3PmuRow, PersistedScte35SpliceRow,
    PersistedSecsGemWaferSpcRow, PersistedSeismicShmsDartRow, PersistedSessionRow,
    PersistedSlsaRekorRow, PersistedSpatialGeofenceRow, PersistedSubseaBopPipelineRow,
    PersistedTeeAttestationRow, PersistedUdsDoipXcpRow, PersistedWebRtcIceTurnRow,
    PersistedWsseNonceRow, PersistedZipfChaosCampaignRow, PersistedZkNullifierRow,
    PrivacyConsentSqlCatalog, ProjectionWatermarkRecord, QueryBuilder,
    QuicWebTransportLineageAndGnssSqlCatalog, RailEtcsQuantumQkdAndOpticalOtnSqlCatalog,
    RangePartitionRetentionSqlCatalog, ReadWriteReplicaPolicy, RefreshConcurrencyMode,
    ReplicaTarget, RoboticsHftAndMpcPrivacySqlCatalog, ScadaDnp3GenomicsAndDnssecDaneSqlCatalog,
    SchemaIntrospectionCatalog, SecurityPentestWafAndScalabilityTelemetrySqlCatalog, SeekCursor,
    SeekValue, ShardRoutingSqlCatalog, SharedLogEntryRecord, SharedLogSequencerSqlCatalog,
    SoapFixAndDiscoverySqlCatalog, SoftDeleteCatalog, SortDirection,
    SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog, Spec, Specification, SqlDialect,
    SqlRelationTupleDraft, SqlValue, StateMachineInstanceRecord, StateMachineInstanceSqlCatalog,
    StreamConsumerOffsetSqlCatalog, StreamPartitionCheckpoint, Telco5gSpatialAndZkLedgerSqlCatalog,
    TemporalHistoryCatalog, TenantIsolationCatalog, TenantIsolationError, TenantQuotaSqlCatalog,
    ThresholdCustodianSqlCatalog, TimeSeriesPointDraft, TimeSeriesRollupSqlCatalog,
    ValidatedTenantId, VectorSimilaritySqlCatalog, WebRtcRedfishBmcAndSecsGemFabSqlCatalog,
    WindowAnalyticsSqlCatalog, WrappedDekMetadataRecord, XaBranchState, XaGlobalTransactionRecord,
    XaTwoPhaseSqlCatalog, ZanzibarRebacSqlCatalog, DEFAULT_5G_SNSSAI_SLICE_SESSIONS_TABLE,
    DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE, DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE,
    DEFAULT_AUDIT_CHAIN_TABLE, DEFAULT_BACKFILL_PROGRESS_TABLE,
    DEFAULT_BACNET_MATTER_COMMANDS_TABLE, DEFAULT_BANDIT_ARMS_TABLE,
    DEFAULT_BATCH_STEP_EXECUTIONS_TABLE, DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE,
    DEFAULT_BITEMPORAL_REVISIONS_TABLE, DEFAULT_BLOB_OBJECTS_TABLE,
    DEFAULT_C2PA_MANIFEST_LEDGERS_TABLE, DEFAULT_CANFD_CCSDS_TELEMETRY_TABLE,
    DEFAULT_CDC_WATERMARKS_TABLE, DEFAULT_COLUMNAR_TIERS_TABLE, DEFAULT_CONFIG_EPOCHS_TABLE,
    DEFAULT_CORFU_SHARED_LOG_TABLE, DEFAULT_CRAQ_VERSIONS_TABLE,
    DEFAULT_CUPED_EXPERIMENT_EXPOSURES_TABLE, DEFAULT_CXL_NVMEOF_TIER_ALLOCATIONS_TABLE,
    DEFAULT_DDS_RTPS_QOS_EVENTS_TABLE, DEFAULT_DEDUP_CHUNKS_TABLE, DEFAULT_DELETED_AT_COLUMN,
    DEFAULT_DICOM_PACS_INSTANCES_TABLE, DEFAULT_DISTRIBUTED_LEASES_TABLE,
    DEFAULT_DISTRIBUTED_SESSIONS_TABLE, DEFAULT_DISTRIBUTED_SNAPSHOTS_TABLE,
    DEFAULT_DMN_DECISION_AUDIT_TABLE, DEFAULT_DNSSEC_DANE_CT_AUDITS_TABLE,
    DEFAULT_DORA_NIS2_OSCAL_INCIDENTS_TABLE, DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE,
    DEFAULT_DURABLE_JOURNAL_TABLE, DEFAULT_EDI_INTERCHANGE_LEDGER_TABLE,
    DEFAULT_EMIR_XBRL_REGULATORY_REPORTS_TABLE, DEFAULT_ENTITY_HISTORY_TABLE,
    DEFAULT_EPAXOS_INSTANCES_TABLE, DEFAULT_ERASURE_SHARDS_TABLE,
    DEFAULT_ETHERCAT_TSN_CYCLES_TABLE, DEFAULT_EVENT_PUBLICATIONS_TABLE,
    DEFAULT_EVENT_STREAM_TABLE, DEFAULT_FASTER_CHECKPOINTS_TABLE,
    DEFAULT_FIX_SESSION_JOURNAL_TABLE, DEFAULT_GENOMICS_VCF_CRISPR_CALLS_TABLE,
    DEFAULT_GRAPHQL_APQ_TABLE, DEFAULT_GS1_EPC_VDA5050_COLDCHAIN_TABLE,
    DEFAULT_HIERARCHY_NODES_TABLE, DEFAULT_ICEBERG_V2_SNAPSHOTS_TABLE, DEFAULT_INBOX_DEDUP_TABLE,
    DEFAULT_ISO8583_STAN_LEDGER_TABLE, DEFAULT_JMAP_STATE_CHANGES_TABLE, DEFAULT_JOB_QUEUE_TABLE,
    DEFAULT_KMS_ENVELOPES_TABLE, DEFAULT_LDAP_GROUP_CACHE_TABLE, DEFAULT_LEDGER_POSTINGS_TABLE,
    DEFAULT_LORAWAN_UWB_APDU_SESSIONS_TABLE, DEFAULT_MEDICAL_IEC60601_AID_SAFETY_TABLE,
    DEFAULT_MFA_CREDENTIALS_TABLE, DEFAULT_MLS_TREEKEM_GROUP_EPOCHS_TABLE,
    DEFAULT_MPC_PSI_COHORT_AUDITS_TABLE, DEFAULT_MQTT5_SESSION_INBOX_TABLE,
    DEFAULT_NDC_AIS_TELEMETRY_EVENTS_TABLE, DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE,
    DEFAULT_OBJECT_ACL_TABLE, DEFAULT_OCPP_CHARGING_TRANSACTIONS_TABLE,
    DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE, DEFAULT_OIDC_JWK_CACHE_TABLE,
    DEFAULT_OPENLINEAGE_WAP_CONTRACTS_TABLE, DEFAULT_OPTICAL_OTN_DWDM_CHANNELS_TABLE,
    DEFAULT_PARTITION_LEDGER_TABLE, DEFAULT_PASSKEY_CREDENTIALS_TABLE,
    DEFAULT_PFCP_ORAN_SESSIONS_TABLE, DEFAULT_PQC_KEY_INVENTORY_TABLE,
    DEFAULT_PRIVACY_CONSENTS_TABLE, DEFAULT_PROJECTION_WATERMARKS_TABLE,
    DEFAULT_QUANTUM_QKD_QEC_SESSIONS_TABLE, DEFAULT_QUIC_WEBTRANSPORT_SESSIONS_TABLE,
    DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE, DEFAULT_REBAC_TUPLES_TABLE,
    DEFAULT_REDFISH_SPDM_CDU_TELEMETRY_TABLE, DEFAULT_RPKI_ROV_VRP_ENTRIES_TABLE,
    DEFAULT_RTCM3_RAIM_GNSS_EPOCHS_TABLE, DEFAULT_SAML_ASSERTION_REPLAY_TABLE,
    DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE, DEFAULT_SBE_LOB_EXECUTIONS_TABLE,
    DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE, DEFAULT_SCTE35_SPLICE_SCHEDULES_TABLE,
    DEFAULT_SECS_GEM_WAFER_SPC_LOTS_TABLE, DEFAULT_SEISMIC_SHMS_DART_EVENTS_TABLE,
    DEFAULT_SERVICE_DISCOVERY_LEASES_TABLE, DEFAULT_SHARD_MAP_TABLE, DEFAULT_SHEDLOCK_FENCED_TABLE,
    DEFAULT_SLSA_REKOR_PROVENANCE_TABLE, DEFAULT_SNAPSHOT_TABLE,
    DEFAULT_SPATIAL_HILBERT_GEOFENCES_TABLE, DEFAULT_STATE_MACHINE_INSTANCES_TABLE,
    DEFAULT_STOMP_ACK_JOURNAL_TABLE, DEFAULT_STREAM_OFFSETS_TABLE,
    DEFAULT_SUBSEA_BOP_PIPELINE_CATHODIC_TABLE, DEFAULT_TEE_ATTESTATION_LEDGER_TABLE,
    DEFAULT_TENANT_COLUMN, DEFAULT_TENANT_QUOTAS_TABLE, DEFAULT_THRESHOLD_SHARES_TABLE,
    DEFAULT_TIMESERIES_POINTS_TABLE, DEFAULT_TIMESERIES_ROLLUP_TABLE,
    DEFAULT_UDS_DOIP_XCP_SESSIONS_TABLE, DEFAULT_WEBRTC_ICE_TURN_SESSIONS_TABLE,
    DEFAULT_WSSE_NONCE_REPLAY_TABLE, DEFAULT_XA_COORDINATOR_TABLE,
    DEFAULT_ZIPF_CHAOS_JEPSEN_CAMPAIGNS_TABLE, DEFAULT_ZK_CONFIDENTIAL_NULLIFIERS_TABLE,
    EARTH_MEAN_RADIUS_METERS, MAX_ANALYTICS_WINDOW_PRECEDING, MAX_BULK_INSERT_POINTS,
    MAX_EMBEDDING_DIMENSIONS, MAX_HASH_PARTITIONS, MAX_JSON_PATH_SEGMENTS, MAX_REBAC_SQL_CTE_DEPTH,
    MAX_RECURSIVE_CTE_DEPTH,
};

#[cfg(feature = "security")]
pub use linda_starter_security as security;
#[cfg(feature = "security")]
pub use linda_starter_security::{
    api_key_auth, http_rate_limit, jwt_auth, jwt_problem_auth, jwt_rbac_auth,
    jwt_rbac_problem_auth, security_headers, with_security_headers, Claims, CorsPolicy,
    HttpRateLimitPolicy, JwtRbacPolicy, OAuth2Error, OAuth2Flow, OAuth2Tokens, PasswordService,
    PendingAuthorization, Rbac, TokenService,
};

#[cfg(feature = "actuator")]
pub use linda_starter_actuator as actuator;
#[cfg(feature = "actuator-mariadb")]
pub use linda_starter_actuator::MariaDbHealthCheck;
#[cfg(feature = "actuator-mssql")]
pub use linda_starter_actuator::MssqlHealthCheck;
#[cfg(feature = "actuator-mysql")]
pub use linda_starter_actuator::MySqlHealthCheck;
#[cfg(feature = "actuator-oracle")]
pub use linda_starter_actuator::OracleHealthCheck;
#[cfg(feature = "actuator-postgres")]
pub use linda_starter_actuator::PostgresHealthCheck;
#[cfg(feature = "actuator-sqlx")]
pub use linda_starter_actuator::SqliteHealthCheck;
#[cfg(feature = "actuator")]
pub use linda_starter_actuator::{
    group_report, Actuator, ComponentHealth, HealthReport, HealthStatus,
};

#[cfg(feature = "test")]
pub use linda_starter_test as test;

#[cfg(feature = "validation")]
pub use linda_starter_validation as validation;
#[cfg(feature = "validation")]
pub use linda_starter_validation::{
    ProblemDetails, SlugValue, UrlValue, UuidValue, ValidatedJson, ValidationErrors,
    ValidationViolation,
};
