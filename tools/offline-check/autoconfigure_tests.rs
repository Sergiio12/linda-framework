//! Runs the real `linda-autoconfigure` crate against the shims in
//! `autoconfigure_shims.rs` and `cache_shims.rs`, so its tests can run where
//! crates.io is unreachable.
//!
//! The shim modules are the crate root here: `extern crate self as linda_core`
//! makes `linda_core::ApplicationContext` (how `linda-autoconfigure` names the
//! core) resolve to this file, and the re-exports below are the items that path
//! needs. The real `cache` module is compiled in, not stubbed, because the cache
//! auto-configuration binds `CacheProperties` and registers a `CacheManager`. The
//! real `logging` module is compiled in for the same reason: the logging
//! auto-configuration applies levels and attaches a `FileSink` to `LogRegistry`.
//! The real `metrics` module is compiled in too, because the metrics
//! auto-configuration reads `management.metrics.*` through it and registers the
//! registry it builds.

extern crate self as linda_core;

#[path = "cache_shims.rs"]
mod environment_shims;

#[path = "autoconfigure_shims.rs"]
mod context_shims;

pub use context_shims::{
    describe_active_profiles, describe_profiles, observe_active_profiles, ApplicationContext,
    ConditionEntry, ConditionsReport, ContextError, JobDescription, JobScheduler, JobState,
    JobTiming, ScheduleError,
};

// The logging module is not stubbed: the real source compiles here, so the
// auto-configuration applies levels and attaches a log file to the same registry
// the macros and the actuator use.
#[path = "../../crates/linda-core/src/logging.rs"]
pub mod logging;

pub use environment_shims::{
    parse_boolean, parse_duration, ConfigurationProperties, ConfigurationPropertiesError,
    Environment, EnvironmentBuilder,
};
pub use logging::{
    parse_size, FileSink, FileSinkOptions, LogLevel, LogRecord, LogRegistry, LogSink, LoggingError,
    StdoutSink, TeeSink,
};

#[path = "../../crates/linda-core/src/cache.rs"]
pub mod cache;

pub use cache::{
    Cache, CacheDescription, CacheError, CacheManager, CacheOptions, CacheProperties,
    CacheStatistics, ErasedCache,
};

#[path = "../../crates/linda-core/src/metrics.rs"]
pub mod metrics;

pub mod architecture {
    use std::time::{SystemTime, UNIX_EPOCH};

    pub trait Clock: Send + Sync {
        fn now_millis(&self) -> u64;
    }

    pub struct SystemClock;

    impl Clock for SystemClock {
        fn now_millis(&self) -> u64 {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64)
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ExecutionContext {
        correlation_id: String,
        actor: Option<String>,
        roles: Vec<String>,
        tenant: Option<String>,
    }

    impl ExecutionContext {
        pub fn new(correlation_id: impl Into<String>) -> Self {
            Self {
                correlation_id: correlation_id.into(),
                actor: None,
                roles: Vec::new(),
                tenant: None,
            }
        }

        pub fn with_actor(mut self, actor: impl Into<String>) -> Self {
            self.actor = Some(actor.into());
            self
        }

        pub fn with_roles<I, S>(mut self, roles: I) -> Self
        where
            I: IntoIterator<Item = S>,
            S: Into<String>,
        {
            self.roles = roles.into_iter().map(Into::into).collect();
            self
        }

        pub fn with_tenant(mut self, tenant: impl Into<String>) -> Self {
            self.tenant = Some(tenant.into());
            self
        }

        pub fn correlation_id(&self) -> &str {
            &self.correlation_id
        }

        pub fn actor(&self) -> Option<&str> {
            self.actor.as_deref()
        }

        pub fn roles(&self) -> &[String] {
            &self.roles
        }

        pub fn tenant(&self) -> Option<&str> {
            self.tenant.as_deref()
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DomainError {
        pub code: &'static str,
        pub message: String,
    }

    impl DomainError {
        pub const fn code(&self) -> &'static str {
            self.code
        }

        pub fn validation(code: &'static str, message: impl Into<String>) -> Self {
            Self {
                code,
                message: message.into(),
            }
        }

        pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
            Self {
                code,
                message: message.into(),
            }
        }

        pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
            Self {
                code,
                message: message.into(),
            }
        }

        pub fn forbidden(message: impl Into<String>) -> Self {
            Self {
                code: "forbidden",
                message: message.into(),
            }
        }

        pub fn unauthorized(message: impl Into<String>) -> Self {
            Self {
                code: "unauthorized",
                message: message.into(),
            }
        }

        pub fn rate_limited(message: impl Into<String>) -> Self {
            Self {
                code: "rate_limited",
                message: message.into(),
            }
        }

        pub fn infrastructure(code: &'static str, message: impl Into<String>) -> Self {
            Self {
                code,
                message: message.into(),
            }
        }
    }

    impl std::fmt::Display for DomainError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "[{}] {}", self.code, self.message)
        }
    }

    impl std::error::Error for DomainError {}

    pub fn redact_connection_url(raw: &str) -> String {
        let trimmed = raw.trim();
        if let Some((scheme, remainder)) = trimmed.split_once("://") {
            let authority_end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
            let authority = &remainder[..authority_end];
            let tail = &remainder[authority_end..];
            if let Some(at_pos) = authority.rfind('@') {
                let userinfo = &authority[..at_pos];
                let host = &authority[at_pos + 1..];
                if let Some((user, _)) = userinfo.split_once(':') {
                    return format!("{scheme}://{user}:****@{host}{tail}");
                }
            }
        }
        trimmed.to_owned()
    }
}

#[path = "../../crates/linda-core/src/audit_chain.rs"]
pub mod audit_chain;

#[path = "../../crates/linda-core/src/blob_storage.rs"]
pub mod blob_storage;

#[path = "../../crates/linda-core/src/double_entry_ledger.rs"]
pub mod double_entry_ledger;

#[path = "../../crates/linda-core/src/feature_flags.rs"]
pub mod feature_flags;

#[path = "../../crates/linda-core/src/gdpr_privacy.rs"]
pub mod gdpr_privacy;

#[path = "../../crates/linda-core/src/hardware.rs"]
pub mod hardware;

#[path = "../../crates/linda-core/src/hl7_fhir_edifact_x12.rs"]
pub mod hl7_fhir_edifact_x12;

#[path = "../../crates/linda-core/src/http_cache.rs"]
pub mod http_cache;

#[path = "../../crates/linda-core/src/mqtt5_coap_opcua_iot.rs"]
pub mod mqtt5_coap_opcua_iot;

#[path = "../../crates/linda-core/src/pqc_hybrid_kem_crypto_agility.rs"]
pub mod pqc_hybrid_kem_crypto_agility;

#[path = "../../crates/linda-core/src/job_queue.rs"]
pub mod job_queue;

#[path = "../../crates/linda-core/src/mtls_spiffe.rs"]
pub mod mtls_spiffe;

#[path = "../../crates/linda-core/src/abac_policy.rs"]
pub mod abac_policy;

#[path = "../../crates/linda-core/src/columnar_bitpack.rs"]
pub mod columnar_bitpack;

#[path = "../../crates/linda-core/src/ddsketch_quantile.rs"]
pub mod ddsketch_quantile;

#[path = "../../crates/linda-core/src/token_dpop.rs"]
pub mod token_dpop;

#[path = "../../crates/linda-core/src/bbr_pacing.rs"]
pub mod bbr_pacing;

#[path = "../../crates/linda-core/src/aop_interceptor_chain.rs"]
pub mod aop_interceptor_chain;

#[path = "../../crates/linda-core/src/chunk_batch_engine.rs"]
pub mod chunk_batch_engine;

#[path = "../../crates/linda-core/src/predicate_dsl.rs"]
pub mod predicate_dsl;

#[path = "../../crates/linda-core/src/cedar_rebac.rs"]
pub mod cedar_rebac;

#[path = "../../crates/linda-core/src/hnsw_ann.rs"]
pub mod hnsw_ann;

#[path = "../../crates/linda-core/src/bm25_rrf_hybrid.rs"]
pub mod bm25_rrf_hybrid;

#[path = "../../crates/linda-core/src/bwtree_mapping_table.rs"]
pub mod bwtree_mapping_table;

#[path = "../../crates/linda-core/src/faster_hybrid_log.rs"]
pub mod faster_hybrid_log;

#[path = "../../crates/linda-core/src/theta_kll_sketch.rs"]
pub mod theta_kll_sketch;

#[path = "../../crates/linda-core/src/reed_solomon_ec.rs"]
pub mod reed_solomon_ec;

#[path = "../../crates/linda-core/src/ssi_serializable.rs"]
pub mod ssi_serializable;

#[path = "../../crates/linda-core/src/bandit_thompson_router.rs"]
pub mod bandit_thompson_router;

#[path = "../../crates/linda-core/src/tapir_inconsistent_replication.rs"]
pub mod tapir_inconsistent_replication;

#[path = "../../crates/linda-core/src/xor_ribbon_filter.rs"]
pub mod xor_ribbon_filter;

#[path = "../../crates/linda-core/src/aead_envelope_kms.rs"]
pub mod aead_envelope_kms;

#[path = "../../crates/linda-core/src/ewma_pid_autoscaler.rs"]
pub mod ewma_pid_autoscaler;

#[path = "../../crates/linda-core/src/iblt_set_reconciliation.rs"]
pub mod iblt_set_reconciliation;

#[path = "../../crates/linda-core/src/adaptive_radix_tree.rs"]
pub mod adaptive_radix_tree;

#[path = "../../crates/linda-core/src/cuckoo_filter.rs"]
pub mod cuckoo_filter;

#[path = "../../crates/linda-core/src/shamir_secret_sharing.rs"]
pub mod shamir_secret_sharing;

#[path = "../../crates/linda-core/src/epaxos_leaderless.rs"]
pub mod epaxos_leaderless;

#[path = "../../crates/linda-core/src/sieve_eviction_cache.rs"]
pub mod sieve_eviction_cache;

#[path = "../../crates/linda-core/src/tdigest_streaming.rs"]
pub mod tdigest_streaming;

#[path = "../../crates/linda-core/src/chandy_lamport_cut.rs"]
pub mod chandy_lamport_cut;

#[path = "../../crates/linda-core/src/maglev_consistent_table.rs"]
pub mod maglev_consistent_table;

#[path = "../../crates/linda-core/src/surf_succinct_filter.rs"]
pub mod surf_succinct_filter;

#[path = "../../crates/linda-core/src/security_policy.rs"]
pub mod security_policy;

#[path = "../../crates/linda-core/src/slo_budget.rs"]
pub mod slo_budget;

#[path = "../../crates/linda-core/src/telemetry.rs"]
pub mod telemetry;

#[path = "../../crates/linda-core/src/tenant_quota.rs"]
pub mod tenant_quota;

#[path = "../../crates/linda-core/src/webauthn_passkey.rs"]
pub mod webauthn_passkey;

#[path = "../../crates/linda-core/src/adaptive_concurrency.rs"]
pub mod adaptive_concurrency;

#[path = "../../crates/linda-core/src/consistent_sharding.rs"]
pub mod consistent_sharding;

#[path = "../../crates/linda-core/src/hlc_snowflake.rs"]
pub mod hlc_snowflake;

#[path = "../../crates/linda-core/src/bloom_hyperloglog.rs"]
pub mod bloom_hyperloglog;

#[path = "../../crates/linda-core/src/write_batcher.rs"]
pub mod write_batcher;

#[path = "../../crates/linda-core/src/swim_gossip.rs"]
pub mod swim_gossip;

#[path = "../../crates/linda-core/src/timing_wheel.rs"]
pub mod timing_wheel;

#[path = "../../crates/linda-core/src/wtinylfu_cache.rs"]
pub mod wtinylfu_cache;

#[path = "../../crates/linda-core/src/disruptor_ring.rs"]
pub mod disruptor_ring;

#[path = "../../crates/linda-core/src/hedged_request.rs"]
pub mod hedged_request;

#[path = "../../crates/linda-core/src/raft_quorum.rs"]
pub mod raft_quorum;

#[path = "../../crates/linda-core/src/fair_scheduler.rs"]
pub mod fair_scheduler;

#[path = "../../crates/linda-core/src/geo_federation.rs"]
pub mod geo_federation;

#[path = "../../crates/linda-core/src/slab_pool.rs"]
pub mod slab_pool;

#[path = "../../crates/linda-core/src/wal_group_commit.rs"]
pub mod wal_group_commit;

#[path = "../../crates/linda-core/src/p2c_balancer.rs"]
pub mod p2c_balancer;

#[path = "../../crates/linda-core/src/htb_shaper.rs"]
pub mod htb_shaper;

#[path = "../../crates/linda-core/src/lsm_memtable.rs"]
pub mod lsm_memtable;

#[path = "../../crates/linda-core/src/merkle_antientropy.rs"]
pub mod merkle_antientropy;

#[path = "../../crates/linda-core/src/deadline_budget.rs"]
pub mod deadline_budget;

#[path = "../../crates/linda-core/src/calvin_deterministic_tx.rs"]
pub mod calvin_deterministic_tx;

#[path = "../../crates/linda-core/src/differential_privacy.rs"]
pub mod differential_privacy;

#[path = "../../crates/linda-core/src/rabin_cdc_dedup.rs"]
pub mod rabin_cdc_dedup;

#[path = "../../crates/linda-core/src/cr_chain_replication.rs"]
pub mod cr_chain_replication;

#[path = "../../crates/linda-core/src/corfu_shared_log.rs"]
pub mod corfu_shared_log;

#[path = "../../crates/linda-core/src/masstree_trie_btree.rs"]
pub mod masstree_trie_btree;

#[path = "../../crates/linda-core/src/cuckoo_hash_table.rs"]
pub mod cuckoo_hash_table;

#[path = "../../crates/linda-core/src/monkey_lsm_tuning.rs"]
pub mod monkey_lsm_tuning;

#[path = "../../crates/linda-core/src/s3_fifo_cache.rs"]
pub mod s3_fifo_cache;

#[path = "../../crates/linda-core/src/credit_backpressure_stream.rs"]
pub mod credit_backpressure_stream;

#[path = "../../crates/linda-core/src/eip_message_router.rs"]
pub mod eip_message_router;

#[path = "../../crates/linda-core/src/typed_state_machine.rs"]
pub mod typed_state_machine;

#[path = "../../crates/linda-core/src/agentic_rag_pipeline.rs"]
pub mod agentic_rag_pipeline;

#[path = "../../crates/linda-core/src/distributed_session_vault.rs"]
pub mod distributed_session_vault;

#[path = "../../crates/linda-core/src/versioned_config_epoch.rs"]
pub mod versioned_config_epoch;

#[path = "../../crates/linda-core/src/bitemporal_audit_ledger.rs"]
pub mod bitemporal_audit_ledger;

#[path = "../../crates/linda-core/src/modulith_event_publication.rs"]
pub mod modulith_event_publication;

#[path = "../../crates/linda-core/src/reactive_gateway_filter.rs"]
pub mod reactive_gateway_filter;

#[path = "../../crates/linda-core/src/acl_bitmask_vault.rs"]
pub mod acl_bitmask_vault;

#[path = "../../crates/linda-core/src/durable_workflow_timer.rs"]
pub mod durable_workflow_timer;

#[path = "../../crates/linda-core/src/event_stream_binder.rs"]
pub mod event_stream_binder;

#[path = "../../crates/linda-core/src/distributed_scheduler_lock.rs"]
pub mod distributed_scheduler_lock;

#[path = "../../crates/linda-core/src/graphql_federation_dataloader.rs"]
pub mod graphql_federation_dataloader;

#[path = "../../crates/linda-core/src/oidc_jwk_federation.rs"]
pub mod oidc_jwk_federation;

#[path = "../../crates/linda-core/src/config_bus_encryption.rs"]
pub mod config_bus_encryption;

#[path = "../../crates/linda-core/src/rsocket_stomp_broker.rs"]
pub mod rsocket_stomp_broker;

#[path = "../../crates/linda-core/src/dmn_hit_policy_engine.rs"]
pub mod dmn_hit_policy_engine;

#[path = "../../crates/linda-core/src/ldap_saml_spnego_auth.rs"]
pub mod ldap_saml_spnego_auth;

#[path = "../../crates/linda-core/src/amqp_quorum_dedup_broker.rs"]
pub mod amqp_quorum_dedup_broker;

#[path = "../../crates/linda-core/src/hal_hateoas_affordances.rs"]
pub mod hal_hateoas_affordances;

#[path = "../../crates/linda-core/src/ws_security_soap_mtom.rs"]
pub mod ws_security_soap_mtom;

#[path = "../../crates/linda-core/src/iso20022_fix_gateway.rs"]
pub mod iso20022_fix_gateway;

#[path = "../../crates/linda-core/src/service_discovery_lease_ring.rs"]
pub mod service_discovery_lease_ring;

#[path = "../../crates/linda-core/src/webhook.rs"]
pub mod webhook;

#[path = "../../crates/linda-core/src/iso8583_diameter_3gpp.rs"]
pub mod iso8583_diameter_3gpp;

#[path = "../../crates/linda-core/src/tee_attestation_zkp_bbs.rs"]
pub mod tee_attestation_zkp_bbs;

#[path = "../../crates/linda-core/src/ocpp201_iec61850_grid.rs"]
pub mod ocpp201_iec61850_grid;

#[path = "../../crates/linda-core/src/canfd_someip_ccsds_space.rs"]
pub mod canfd_someip_ccsds_space;

#[path = "../../crates/linda-core/src/sigstore_rekor_slsa_tsa.rs"]
pub mod sigstore_rekor_slsa_tsa;

#[path = "../../crates/linda-core/src/oran_ptp_pfcp_upf.rs"]
pub mod oran_ptp_pfcp_upf;

#[path = "../../crates/linda-core/src/ros2_dds_rtps_robotics.rs"]
pub mod ros2_dds_rtps_robotics;

#[path = "../../crates/linda-core/src/sbe_itch_ouch_orderbook.rs"]
pub mod sbe_itch_ouch_orderbook;

#[path = "../../crates/linda-core/src/psi_pir_fhe_mpc_privacy.rs"]
pub mod psi_pir_fhe_mpc_privacy;

#[path = "../../crates/linda-core/src/dicom_hl7_pacs_imaging.rs"]
pub mod dicom_hl7_pacs_imaging;

#[path = "../../crates/linda-core/src/matter_thread_bacnet_knx_building.rs"]
pub mod matter_thread_bacnet_knx_building;

#[path = "../../crates/linda-core/src/openfeature_experiment_cuped_sprt.rs"]
pub mod openfeature_experiment_cuped_sprt;

#[path = "../../crates/linda-core/src/ethercat_profinet_tsn_industrial.rs"]
pub mod ethercat_profinet_tsn_industrial;

#[path = "../../crates/linda-core/src/w3c_did_vc_oid4vp_wallet.rs"]
pub mod w3c_did_vc_oid4vp_wallet;

#[path = "../../crates/linda-core/src/iata_ndc_arinc_ais_maritime.rs"]
pub mod iata_ndc_arinc_ais_maritime;

#[path = "../../crates/linda-core/src/c2pa_jumbf_media_provenance.rs"]
pub mod c2pa_jumbf_media_provenance;

#[path = "../../crates/linda-core/src/smp2110_ptp_scte35_broadcast.rs"]
pub mod smp2110_ptp_scte35_broadcast;

#[path = "../../crates/linda-core/src/caldav_jmap_sieve_groupware.rs"]
pub mod caldav_jmap_sieve_groupware;

#[path = "../../crates/linda-core/src/ngap_5gsa_sba_diameter_slicing.rs"]
pub mod ngap_5gsa_sba_diameter_slicing;

#[path = "../../crates/linda-core/src/spatial_rtree_h3_geojson_isobus.rs"]
pub mod spatial_rtree_h3_geojson_isobus;

#[path = "../../crates/linda-core/src/zk_pedersen_range_confidential_ledger.rs"]
pub mod zk_pedersen_range_confidential_ledger;

#[path = "../../crates/linda-core/src/arrow_ipc_parquet_iceberg_lakehouse.rs"]
pub mod arrow_ipc_parquet_iceberg_lakehouse;

#[path = "../../crates/linda-core/src/mls_rfc9420_oblivious_http_privacy.rs"]
pub mod mls_rfc9420_oblivious_http_privacy;

#[path = "../../crates/linda-core/src/xbrl_basel_emir_regtech_risk.rs"]
pub mod xbrl_basel_emir_regtech_risk;

#[path = "../../crates/linda-core/src/bgp4_rpki_roapfx_netflow_ipfix.rs"]
pub mod bgp4_rpki_roapfx_netflow_ipfix;

#[path = "../../crates/linda-core/src/rdma_rocev2_nvmeof_cxl_tiered_mem.rs"]
pub mod rdma_rocev2_nvmeof_cxl_tiered_mem;

#[path = "../../crates/linda-core/src/dora_nis2_oscal_cyber_resilience.rs"]
pub mod dora_nis2_oscal_cyber_resilience;

pub use abac_policy::{
    AbacPolicyEngine, AbacRule, AttributeCondition, Ipv4Cidr, PolicyDecision, PolicyEffect,
    PolicyEnginePort, PolicyEnvironment, ResourceDescriptor, ResourceSensitivity,
};
pub use acl_bitmask_vault::{
    AccessControlEntry, AclDecision, AclVaultError, ObjectAclEngine, ObjectIdentity,
    SecurityIdentity, TransitKeyRing, ACL_PERM_ADMINISTRATION, ACL_PERM_APPROVE, ACL_PERM_CREATE,
    ACL_PERM_DELETE, ACL_PERM_READ, ACL_PERM_WRITE, MAX_ACL_INHERITANCE_DEPTH,
};
pub use adaptive_concurrency::{
    AdaptiveConcurrencyLimiter, AdaptiveConcurrencyPolicy, AdaptiveConcurrencySnapshot,
    AdaptivePermit, LoadShedderPort, RequestPriority,
};
pub use adaptive_radix_tree::{AdaptiveRadixTree, ArtNodeStats, ConcurrentArtIndex};
pub use aead_envelope_kms::{ChaCha20Poly1305Cipher, EnvelopeKmsVault, SealedEnvelopeBlob};
pub use agentic_rag_pipeline::{
    PromptInjectionFirewall, PromptThreatVerdict, RagContextAssembler, RagPipelineError,
    ScoredCandidatePassage, SemanticSentenceChunk, SemanticSentenceChunker, TenantAiBudgetSnapshot,
    TokenCostBudgetLedger, APPROX_CHARS_PER_TOKEN, DEFAULT_MAX_PROMPT_CHARS, RAG_BPS_SCALE,
};
pub use amqp_quorum_dedup_broker::{
    AmqpBrokerError, AmqpExchangeKind, AmqpQuorumBroker, QuorumMessageEnvelope, QuorumNackOutcome,
};
pub use aop_interceptor_chain::{
    AroundInterceptor, InterceptorTraceEntry, LifecycleComponentSpec, NextCursor,
    PhasedParallelStartupPlanner, StartupWave, TypedAroundChain,
};
pub use arrow_ipc_parquet_iceberg_lakehouse::{
    ArrowInt64ColumnBatch, ArrowIpcRecordBatchCodec, IcebergOperation, IcebergV2Snapshot,
    IcebergV2SnapshotCatalog, LakehouseEngineError, ParquetRowGroupPruner,
    ARROW_DEFAULT_BUFFER_ALIGNMENT, ARROW_IPC_CONTINUATION_MARKER, ARROW_IPC_FILE_MAGIC,
    PARQUET_SBBF_WORDS_PER_BLOCK,
};
pub use audit_chain::{
    compute_audit_entry_hash, verify_audit_chain, AuditChainViolation, AuditLogPort,
    AuditRecordDraft, ChainedAuditEntry, InMemoryAuditLedger, GENESIS_AUDIT_HASH,
};
pub use bandit_thompson_router::{ArmPosteriorStats, ThompsonBetaRouter};
pub use bbr_pacing::{BbrPacingController, BbrPhase, BbrSnapshot};
pub use bgp4_rpki_roapfx_netflow_ipfix::{
    Bgp4BestPathAndFlapDampener, Bgp4RouteCandidate, BgpOriginKind, BgpRpkiIpfixError,
    DecodedIpfixPacket, IpfixIpv4FlowRecord, IpfixRfc7011FlowCodec, RovValidity,
    RpkiRovPrefixTable, ValidatedRoaPayload, BGP_FLAP_PENALTY_INCREMENT, IPFIX_VERSION_10,
};
pub use bitemporal_audit_ledger::{
    BitemporalError, BitemporalLedger, BitemporalRevision, BITEMPORAL_OPEN_END_SECS,
    DEFAULT_MAX_BITEMPORAL_REVISIONS,
};
pub use blob_storage::{
    BlobMetadata, BlobObjectKey, BlobPutRequest, BlobStoragePort, InMemoryBlobStore,
    PresignedBlobSigner, SignedBlobUrlParams, StoredBlob, DEFAULT_MAX_BLOB_OBJECT_BYTES,
    MAX_BLOB_KEY_BYTES, MIN_BLOB_SIGNING_SECRET_BYTES,
};
pub use bloom_hyperloglog::{
    CountMinSketch, FlightClaim, HyperLogLog, ProbabilisticFilterPort, ScalableBloomFilter,
    SingleFlightGroup,
};
pub use bm25_rrf_hybrid::{Bm25Hit, Bm25InvertedIndex, HybridFusionHit, ReciprocalRankFusion};
pub use bwtree_mapping_table::{BwPageSnapshot, BwTreeMappingEngine, LogicalPageId};
pub use c2pa_jumbf_media_provenance::{
    C2paClaimManifestVerifier, C2paDigitalSourceType, C2paHardBindingExclusionHasher,
    C2paProvenanceError, C2paSignedClaim, DecodedJumbfSuperBox, JumbfSuperBoxCodec,
    C2PA_CLAIM_V2_UUID, C2PA_MANIFEST_STORE_UUID, JUMBF_DESC_FOURCC, JUMBF_SUPERBOX_FOURCC,
};
pub use caldav_jmap_sieve_groupware::{
    GroupwareProtocolError, ICalFrequency, JmapChangesResponse, Rfc5228SieveMailFilterVm,
    Rfc5545ICalRruleAndFreeBusyEngine, Rfc8620JmapDeltaSyncEngine, SieveAction, SieveCondition,
    SieveRule,
};
pub use calvin_deterministic_tx::{CalvinSequencer, DeterministicTxRequest, EpochBatchPlan};
pub use canfd_someip_ccsds_space::{
    compute_ccsds_crc16_ccitt, AutosarSecOcCanFdVerifier, AvionicsAutomotiveError, CcsdsPacketType,
    CcsdsSpacePacketTelemetryEngine, CcsdsTelemetryReceipt, SomeIpMessageType, SomeIpPacket,
    SomeIpServiceDiscoveryEngine, SomeIpServiceOffer, VerifiedCanFdSecOcFrame,
    CAN_EXTENDED_ID_MASK, CAN_FD_MAX_PAYLOAD_BYTES, CCSDS_IDLE_PACKET_APID, CCSDS_MAX_APID,
    CCSDS_PRIMARY_HEADER_BYTES, CCSDS_SEQ_MODULO, SOMEIP_HEADER_BYTES, SOMEIP_PROTOCOL_VERSION,
};
pub use cedar_rebac::{ObjectRef, RelationTuple, SubjectSpec, UsersetRewrite, ZanzibarRebacEngine};
pub use chandy_lamport_cut::{
    GlobalSnapshotReceipt, InFlightChannelRecord, SnapshotCutCoordinator,
};
pub use chunk_batch_engine::{
    BatchExecutionCheckpoint, BatchItemProcessor, BatchItemReader, BatchItemWriter,
    BatchStepStatus, ChunkBatchEngine, FaultTolerantChunkPolicy, QuarantinedBatchItem,
    StepExecutionSummary,
};
pub use columnar_bitpack::{
    ContainerBitmap, ForDeltaCodec, PackedColumnStripe, ZoneMapSummary, BITMAP_ARRAY_MAX_LEN,
};
pub use config_bus_encryption::{
    AtomicEpochConfigBus, CipherPropertyResolver, ConfigBusError, ConfigRefreshDiff,
    ConfigSnapshotPort, MvccCipherConfigSnapshot, CIPHER_VALUE_PREFIX,
};
pub use consistent_sharding::{
    hash64_deterministic, jump_consistent_hash, ConsistentHashRing, ShardNode, ShardRoutePlan,
    ShardRouterPort, DEFAULT_BOUNDED_LOAD_BPS, DEFAULT_VNODES_PER_WEIGHT, SHARD_LOAD_BPS_SCALE,
};
pub use corfu_shared_log::{CorfuSharedLogEngine, LogSlotStatus, ReplicaProjectionTarget};
pub use cr_chain_replication::{ApportionedReadDecision, ChainReplicationTopology, ChainRole};
pub use credit_backpressure_stream::{
    BackpressureOverflowStrategy, CreditFlowController, CreditStreamError, OfferOutcome,
    StreamSubscriberSnapshot, WatermarkSignal, MAX_CREDIT_STREAM_BUFFER_CAPACITY,
};
pub use cuckoo_filter::{CuckooFilter, CUCKOO_BUCKET_WAYS};
pub use cuckoo_hash_table::{BucketizedCuckooMap, ConcurrentCuckooTable, CUCKOO_TABLE_WAYS};
pub use ddsketch_quantile::{DdSketchQuantile, DdSketchSummary};
pub use deadline_budget::{
    ChildBudgetSlice, DeadlineBudget, DeadlinePropagationPort, DEADLINE_BUDGET_HEADER,
};
pub use dicom_hl7_pacs_imaging::{
    DeIdentifiedDicomReceipt, DicomDataElement, DicomExplicitVrCodec, DicomPacsError, DicomTag,
    DicomWebStowWadoMultipartEngine, HipaaSafeHarborDeIdentifier, DICOM_MAGIC_PREFIX,
    DICOM_PREAMBLE_BYTES, MIN_DICOM_DEID_SECRET_BYTES,
};
pub use differential_privacy::{DpQueryReceipt, PrivacyBudgetAccountant};
pub use disruptor_ring::{
    BoundedMpmcRing, RingChannelPort, RingMetricsSnapshot, RingOverflowStrategy,
};
pub use distributed_scheduler_lock::{
    DagWorkflowScheduler, DistributedTaskLockPort, FencedTaskLockManager, LockAcquireOutcome,
    SchedulerLockError, MAX_DAG_JOB_NODES, MAX_TRACKED_TASK_LOCKS,
};
pub use distributed_session_vault::{
    BoundedSessionVault, SessionConcurrencyPolicy, SessionRecord, SessionVaultError,
};
pub use dmn_hit_policy_engine::{
    DmnDecisionError, DmnDecisionTable, DmnEvaluationResult, DmnFactValue, DmnHitPolicy, DmnRule,
    FeelCondition,
};
pub use dora_nis2_oscal_cyber_resilience::{
    CvssV40Severity, CvssV40VectorScorer, DoraAndNis2IncidentEngine, DoraIncidentSeverity,
    DoraNis2SlaAssessment, DoraOscalCvssError, NistOscal112AssessmentVerifier, OscalFindingState,
    OscalPoamMilestone, DORA_INITIAL_NOTIFICATION_SLA_MS, NIS2_EARLY_WARNING_SLA_MS,
};
pub use double_entry_ledger::{
    AccountSide, CommittedJournalEntry, CurrencyCode, InMemoryDoubleEntryLedger, JournalEntryDraft,
    LedgerPort, LedgerPosting,
};
pub use durable_workflow_timer::{
    DurableExecutionJournal, DurableWorkflowError, InboxDedupVerdict, JournalEntry,
    StepExecutionMode, TimerBarrierStatus, TransactionalInboxDeduplicator, DEFAULT_INBOX_CAPACITY,
    DEFAULT_MAX_JOURNAL_STEPS,
};
pub use eip_message_router::{
    AggregationStepOutcome, BoundedCorrelationAggregator, CompletedCorrelationBatch,
    ContentBasedRouteRule, CorrelationEvictionReason, EipContentRouter, EipRouterError,
    EvictedCorrelationGroup, HeaderMatchCriterion, IntegrationEnvelope, RoutedChannelDecision,
    MAX_EIP_GROUP_FRAGMENTS, MAX_EIP_INFLIGHT_GROUPS,
};
pub use epaxos_leaderless::{
    CommandInstanceId, EpaxosCommandVertex, EpaxosPhaseOutcome, EpaxosPreAcceptReply,
    EpaxosReplicaEngine,
};
pub use ethercat_profinet_tsn_industrial::{
    DecodedEtherCatLrWDatagram, EtherCatLrWDatagramCodec, Ieee8021QbvTsnTasSchedule,
    IndustrialTsnError, ProfinetRtIocrWatchdog, TsnGateControlEntry, ETHERCAT_CMD_LRW,
    ETHERCAT_ETHERTYPE, MAX_ETHERCAT_DATAGRAM_PAYLOAD, PROFINET_DATA_STATUS_DATA_VALID,
    PROFINET_DATA_STATUS_PROVIDER_RUN, PROFINET_DATA_STATUS_STATE_PRIMARY,
    PROFINET_DATA_STATUS_STATION_OK, PROFINET_RT_ETHERTYPE, TSN_GATE_MASK_TC7_ISOCHRONOUS,
};
pub use event_stream_binder::{
    CooperativeRebalancePlan, DeadLetterEnvelope, EventStreamBinderPort, PartitionedStreamBroker,
    SchemaCompatibilityGate, SchemaFieldSpec, SchemaWireKind, StreamBinderError,
    StreamCompatibilityMode, StreamRecord, DEFAULT_MAX_DELIVERY_ATTEMPTS,
    DEFAULT_MAX_DLQ_RETENTION, DEFAULT_STREAM_PARTITIONS, MAX_STREAM_PARTITIONS,
};
pub use ewma_pid_autoscaler::{AutoscalerDecision, PidAutoscalerConfig, PredictivePidAutoscaler};
pub use fair_scheduler::{
    DeficitRoundRobinScheduler, FairDispatchTicket, FairQueuePort, FairSchedulerSnapshot,
};
pub use faster_hybrid_log::{
    EpochProtectionTable, FasterHybridLogEngine, FasterReadStatus, FasterUpsertPath,
    HybridLogRegion,
};
pub use feature_flags::{
    rollout_bucket_bps, EvaluationReason, FeatureEvaluation, FeatureFlag, FeatureFlagError,
    FeatureFlagMetricsSnapshot, FeatureFlagRegistry, RolloutRule, FEATURE_FLAGS_PREFIX,
    MAX_ROLLOUT_BPS,
};
pub use gdpr_privacy::{
    ConsentGrant, ErasureRequest, ErasureState, InMemoryPrivacyRegistry, LegalBasis,
    PrivacyGovernancePort, ProcessingPurpose, DEFAULT_PRIVACY_RETENTION_DAYS,
};
pub use geo_federation::{
    GeoFederationPort, GeoFederationRouter, GeoRoutePlan, RegionEndpoint, RegionHealthState,
};
pub use graphql_federation_dataloader::{
    BatchDataLoader, GraphqlGatewayError, PersistedQueryVault, QueryComplexityFirewall,
    QueryInspectionReport,
};
pub use hal_hateoas_affordances::{
    percent_encode_rfc3986, AssembledHalResource, HalAffordanceRule, HalLink, HalResourceAssembler,
    HypermediaError, UriTemplateRfc6570,
};
pub use hardware::{
    CachePadded, HardwareProfile, RuntimeTuningPlan, WorkloadKind, CACHE_LINE_BYTES,
};
pub use hedged_request::{TailHedgeDecision, TailLatencyHedgePort, TailLatencyHedger};
pub use hl7_fhir_edifact_x12::{
    FhirBundleEntrySpec, FhirInteraction, FhirR4BundleValidator, HealthcareEdiError,
    Hl7V2MllpCodec, ParsedHl7V2Message, SmartOnFhirScopeAuthorizer, VerifiedEdiEnvelope,
    X12EdifactEnvelopeValidator, MLLP_CARRIAGE_RETURN, MLLP_END_BLOCK, MLLP_START_BLOCK,
};
pub use hlc_snowflake::{
    encode_u64_crockford_sortable, DistributedClockAndIdPort, HlcTimestamp, HybridLogicalClock,
    SnowflakeGenerator, DEFAULT_MAX_HLC_DRIFT_MS, LINDA_EPOCH_UNIX_MS, MAX_SNOWFLAKE_NODE_ID,
    MAX_SNOWFLAKE_SEQUENCE,
};
pub use hnsw_ann::{HnswIndex, HnswSearchHit, Sq8QuantizedVector};
pub use htb_shaper::{
    HierarchicalShaperPort, HierarchicalTokenBucket, HtbAdmissionVerdict, HtbClassSpec,
};
pub use iata_ndc_arinc_ais_maritime::{
    AisClassAPositionReport, AviationMaritimeError, IataOneOrderAndTypeBEngine,
    ItuR1371AisNmeaCodec, OneOrderCouponStatus,
};
pub use iblt_set_reconciliation::{IbltCell, IbltSketch, SetReconciliationDiff, IBLT_HASH_COUNT};
pub use iso20022_fix_gateway::{
    FinancialGatewayError, FixFrameCodec, FixSessionEngine, FixSessionVerdict, Iso20022CreditLeg,
    Iso20022SettlementValidator, ParsedFixFrame, VerifiedIso20022Batch,
};
pub use iso8583_diameter_3gpp::{
    Diameter3gppRoRfSessionEngine, DiameterCreditSlice, DiameterRequestType, DiameterResultCode,
    DukptCounterGuard, Iso8583BitmapMessageCodec, Iso8583Message, Iso8583Mti, PanPciSummary,
    PaymentsTelecomError, DIAMETER_VENDOR_ID_3GPP, DUKPT_MAX_COUNTER,
};
pub use job_queue::{
    InMemoryJobQueue, JobPriority, JobQueuePort, JobRetryPolicy, JobRunState, JobSpec,
    QueueMetricsSnapshot, QueuedJob,
};
pub use ldap_saml_spnego_auth::{
    compute_saml_assertion_mac_hex, escape_rfc4514_dn_value, escape_rfc4515_filter_value,
    EnterpriseIdentityError, LdapSafeQueryBuilder, Saml2AssertionVerifier, SamlAssertionClaims,
    SamlVerifiedPrincipal, SpnegoServiceTicket, SpnegoTicketValidator,
    AD_MATCHING_RULE_IN_CHAIN_OID, MAX_ALLOWED_CLOCK_SKEW_SECS,
};
pub use lsm_memtable::{
    LsmStoragePort, MvccEntry, MvccMemTable, SsTableBlockMeta, SsTableSparseIndex,
};
pub use maglev_consistent_table::{
    ConcurrentMaglevRouter, MaglevLookupTable, DEFAULT_MAGLEV_PRIME_M,
};
pub use masstree_trie_btree::{ConcurrentMasstreeIndex, MasstreeIndex, MasstreeKeyValue};
pub use matter_thread_bacnet_knx_building::{
    BacnetCommandablePoint, BacnetIpPriorityArrayEngine, BuildingAutomationError,
    KnxNetIpGroupTelegramCodec, MatterAclEntry, MatterFabricAclAndWindowGuard, MatterPrivilege,
    BACNET_BVLC_ORIGINAL_UNICAST_NPDU, BACNET_BVLC_TYPE_ANNEX_J, KNXNET_HEADER_PREFIX,
    KNXNET_SERVICE_TUNNELLING_REQUEST,
};
pub use merkle_antientropy::{
    AntiEntropyPort, MerkleAntiEntropyTree, MerkleInclusionProof, ProofSiblingStep,
};
pub use metrics::{
    parse_metric_tags, MetricAvailableTag, MetricBucket, MetricError, MetricKind,
    MetricMeasurement, MetricSettings, MetricSnapshot, MetricTagError, MetricsRegistry,
    COMMON_TAGS_PREFIX, DEFAULT_MAX_URI_TAGS, MAX_URI_TAGS_PROPERTY, METRICS_PREFIX, TAG_PARAMETER,
};
pub use mls_rfc9420_oblivious_http_privacy::{
    DecodedOhttpEncapsulatedRequest, MlsOhttpPrivacyError, MlsRfc9420TreeKemGroup,
    Rfc9458ObliviousHttpRelayGuard, Rfc9576PrivacyPassRedemptionVerifier,
    MLS_CIPHERSUITE_X25519_CHACHA20_SHA256, OHTTP_HPKE_KEM_X25519_SHA256,
    PRIVACY_PASS_TOKEN_TYPE_BLIND_RSA,
};
pub use modulith_event_publication::{
    fnv1a64_digest, EventPublicationEntry, ModuleBoundaryGraph, ModulithError,
    ModulithVerificationReport, PublicationStatus, TransactionalEventPublicationRegistry,
    DEFAULT_MAX_EVENT_PUBLICATIONS, DEFAULT_PUBLICATION_STALL_TIMEOUT_SECS, MAX_MODULITH_MODULES,
};
pub use monkey_lsm_tuning::{LevelBloomAllocation, LsmMergePolicy, MonkeyLsmBudgetPlanner};
pub use mqtt5_coap_opcua_iot::{
    mqtt_topic_matches, CoapExchangeDeduplicator, CoapExchangeOutcome, IndustrialIotError,
    Mqtt5RoutedDelivery, Mqtt5SharedSubscriptionBroker, MqttQos, OpcUaMonitoredItemFilter,
    Qos2ExchangeState, MAX_COAP_TOKEN_BYTES, MAX_MQTT5_TOPIC_ALIAS, OPCUA_DEADBAND_BPS_SCALE,
};
pub use mtls_spiffe::{MtlsTrustVerifier, SpiffeId, VerifiedMtlsPeer};
pub use ngap_5gsa_sba_diameter_slicing::{
    CamaraQodSessionManager, CamaraQodStatus, CamaraQosProfile, Nas5gsCountSecurityEngine,
    SbaNrfSliceAdmissionEngine, SnssaiSliceId, Telco5gSaSliceError, MAX_3GPP_SLICE_DIFFERENTIATOR,
    MAX_NAS_5GS_COUNT_24BIT,
};
pub use ocpp201_iec61850_grid::{
    ChargingProfilePurpose, ChargingProfileRule, GooseRelayOutcome, GooseTripFrame,
    Iec61850GooseProtectionRelay, Ocpp201SmartChargingController, OcppTransactionSnapshot,
    SmartGridError,
};
pub use oidc_jwk_federation::{
    JwkKeySetCache, OidcFederationError, OidcMultiIssuerVerifier, VerifiedOidcClaims,
};
pub use openfeature_experiment_cuped_sprt::{
    CupedAndSrmReport, ExperimentationError, OpenFeatureAssignment, OpenFeatureContextEvaluator,
    SrmAndCupedExperimentAnalyzer, DEFAULT_SRM_CRITICAL_MILLI_CHI2, EXPERIMENT_LAYER_SLOTS_BPS,
};
pub use oran_ptp_pfcp_upf::{
    Ieee1588PtpBoundaryServo, OranE2SmKpmIndicationGuard, OranSliceControlDecision,
    OranTelecomSdnError, PfcpForwardingAction, PfcpN4UpfSessionEngine, PfcpPacketVerdict,
    PfcpUpfRuleSpec, PtpClockDataset, PtpServoState, PtpSyncSampleReport,
    ITU_G8275_MAX_PHASE_ERROR_NS, MAX_5G_QFI,
};
pub use p2c_balancer::{BackendNodeLoad, LoadBalancerPort, P2cPeakEwmaBalancer, SelectedBackend};
pub use pqc_hybrid_kem_crypto_agility::{
    CryptoAgilityPolicyGate, DualPqcSignatureVerifier, HybridKemEnvelopeCombiner,
    PqcAlgorithmSuite, PqcCryptoError, FIPS203_MLKEM768_CT_BYTES, FIPS203_MLKEM768_EK_BYTES,
    FIPS204_MLDSA65_PK_BYTES, FIPS204_MLDSA65_SIG_BYTES, HYBRID_SHARED_SECRET_COMPONENT_BYTES,
    TLS13_NAMED_GROUP_X25519_MLKEM768,
};
pub use predicate_dsl::{
    ComparisonOp, PredicateDslLimits, PredicateEvalContext, PredicateValue, SafePredicateAst,
};
pub use psi_pir_fhe_mpc_privacy::{
    AdditiveHomomorphicTallyEngine, InformationTheoreticXorPirEngine,
    MaskedHomomorphicContribution, MpcPrivacyError, OprfPrivateSetIntersectionEngine,
    PsiIntersectionReport, MERSENNE_61_MODULUS, MIN_MPC_SECRET_BYTES,
    MIN_PSI_K_ANONYMITY_THRESHOLD,
};
pub use rabin_cdc_dedup::{
    ChunkDescriptor, ContentAddressedChunkStore, DeduplicationRecipe, FastCdcChunker,
};
pub use raft_quorum::{LogEntryTermIndex, RaftNodeEngine, RaftQuorumPort, RaftRole, VoteDecision};
pub use rdma_rocev2_nvmeof_cxl_tiered_mem::{
    Cxl3TieredMemoryPlanner, CxlMemoryTier, DecodedNvmeofCapsuleCmd, NvmeOverFabricsTcpFramer,
    RdmaNvmeofCxlError, RoceQpState, RoceV2QueuePairEngine, NVMEOF_PDU_TYPE_CAPSULE_CMD,
    ROCEV2_PSN_MASK, ROCEV2_UDP_PORT,
};
pub use reactive_gateway_filter::{
    ApiGatewayError, CompiledApiGateway, GatewayDispatchDecision, GatewayInboundRequest,
    GatewayRouteSpec, DEFAULT_MAX_GATEWAY_ROUTES, GATEWAY_CANARY_BPS_SCALE,
    X_LINDA_CANARY_LANE_HEADER, X_LINDA_GATEWAY_ROUTE_HEADER,
};
pub use reed_solomon_ec::ReedSolomonCodec;
pub use ros2_dds_rtps_robotics::{
    DdsAccessAction, DdsDurabilityKind, DdsPermissionGrant, DdsQosHistoryAndDeadlineEngine,
    DdsQosProfile, DdsReliabilityKind, DdsRtpsRoboticsError, DdsSampleIngestVerdict,
    DdsSecurityPermissionsGuard, RtpsDataPacket, RtpsHeaderAndSubmessageCodec, RtpsHeartbeatPacket,
    RtpsWireFrame, MAX_DDS_DOMAIN_ID, MIN_DDS_SECURITY_SECRET_BYTES, RTPS_HEADER_BYTES,
    RTPS_MAGIC_BYTES, RTPS_PROTOCOL_MAJOR, RTPS_PROTOCOL_MINOR, RTPS_SUBMSG_DATA,
    RTPS_SUBMSG_HEARTBEAT,
};
pub use rsocket_stomp_broker::{
    RsocketInteractionModel, RsocketStompError, RsocketStreamMultiplexer, StompDelivery,
    StompNackOutcome, StompTopicBroker,
};
pub use s3_fifo_cache::{S3FifoCache, ShardedS3FifoCache};
pub use sbe_itch_ouch_orderbook::{
    DeterministicL3OrderBook, Itch50AddOrder, Itch50Ouch50Gateway, LimitOrderCommand,
    LobExecutionReport, OrderSide, OrderTimeInForce, Ouch50EnterOrder, SbeDecodedFrame,
    SbeMessageHeaderCodec, SbeOrderBookError, ITCH50_ADD_ORDER_BYTES, ITCH_PRICE_TICKS_PER_UNIT,
    OUCH50_ENTER_ORDER_BYTES, SBE_MESSAGE_HEADER_BYTES,
};
pub use service_discovery_lease_ring::{
    DiscoveryRegistryError, DiscoveryRegistryPolicy, LeaseRegistrationSpec,
    LocalityAwareDiscoveryRegistry, LocalityRouteSelection, LocalityTier, ServiceInstanceLease,
    SweepEvictionReport,
};
pub use shamir_secret_sharing::{SecretShare, ShamirThresholdVault};
pub use sieve_eviction_cache::{ShardedSieveCache, SieveCache};
pub use sigstore_rekor_slsa_tsa::{
    encode_hex_lower, rfc6962_leaf_hash, rfc6962_node_hash, InTotoSlsaProvenanceGate,
    RekorMerkleInclusionVerifier, Rfc3161QualifiedTimestampVerifier, Rfc3161TimestampToken,
    SlsaProvenanceAttestation, SupplyChainTrustError, INTOTO_STATEMENT_V1_TYPE,
    RFC6962_LEAF_PREFIX, RFC6962_NODE_PREFIX, SLSA_PROVENANCE_V1_PREDICATE,
};
pub use slab_pool::{ObjectPoolPort, SlabHandle, SlabObjectPool, SlabPoolStats};
pub use slo_budget::{
    SloAlertState, SloSnapshot, SloSpec, SloTracker, FAST_BURN_RATE_CRITICAL, MAX_SLO_BPS,
    SLOW_BURN_RATE_WARNING,
};
pub use smp2110_ptp_scte35_broadcast::{
    mpeg2_crc32, BroadcastTransportError, RistMainProfileArqBuffer, Scte35SpliceInfoSectionCodec,
    Scte35SpliceInsertCue, Smpte211021VrxBufferModel, St2110SampleRowHeader, SCTE35_TABLE_ID,
};
pub use spatial_rtree_h3_geojson_isobus::{
    HilbertSpatialIndexEngine, Iso11783IsobusTelemetryCodec, IsobusCanHeader,
    OgcWkbAndRfc7946SpatialCodec, SpatialIsobusError, Wgs84Point, WGS84_MEAN_EARTH_RADIUS_M,
};
pub use ssi_serializable::{SsiConflictManager, SsiTxState};
pub use surf_succinct_filter::SuccinctRangeFilter;
pub use swim_gossip::{
    ClusterMemberRecord, ClusterMembershipPort, MemberLifecycleState, PhiAccrualDetector,
    SwimGossipEngine,
};
pub use tapir_inconsistent_replication::{
    PrepareVote, TapirCoordinatorEngine, TapirQuorumOutcome, TapirReplicaNode, TapirTimestamp,
    TapirTransaction,
};
pub use tdigest_streaming::{CentroidCluster, ConcurrentTDigest, TDigestSketch, TDigestSummary};
pub use tee_attestation_zkp_bbs::{
    AttestationZkpError, RatsEntityAttestationToken, SdJwtClaimDisclosure,
    SdJwtPresentationReceipt, SelectiveDisclosureSdJwtBbsEngine, TeeArchitecture,
    TeeAttestationQuoteVerifier, TeeQuoteEvidence,
};
pub use telemetry::{
    ActiveSpan, SpanAttributeValue, SpanContext, SpanData, SpanId, SpanKind, SpanStatus,
    TraceFlags, TraceId, TraceParseError, Tracer, TRACEPARENT_HEADER, TRACESTATE_HEADER,
};
pub use tenant_quota::{
    InMemoryTenantQuotaEngine, QuotaDecision, QuotaGovernancePort, QuotaLimitSpec, QuotaMetric,
    QuotaStatus, TenantTierPlan, DEFAULT_SOFT_WARN_BPS, QUOTA_BPS_SCALE,
};
pub use theta_kll_sketch::{KllQuantileSketch, ThetaSketch};
pub use timing_wheel::{HashedTimingWheel, TimerSchedulerPort, TimerTaskId};
pub use token_dpop::{DpopProofClaims, DpopRequestExpectation, DpopValidationPolicy, DpopVerifier};
pub use typed_state_machine::{
    FsmAuditStep, FsmEngineError, FsmGraphDiagnostics, FsmInstanceSnapshot, FsmRuntimeLimits,
    FsmTransitionRule, GuardedStateMachine, TransitionEffect, TransitionGuard,
};
pub use versioned_config_epoch::{
    CanaryConfigVerdict, ConfigDiffKind, ConfigEpochSnapshot, ConfigLedgerError,
    ConfigPropertyDelta, VersionedConfigLedger,
};
pub use w3c_did_vc_oid4vp_wallet::{
    BitstringStatusListRevocationRegistry, DidKeyAndWebResolver, DidWalletError,
    Oid4VpPresentationSubmission, Oid4VpPresentationVerifier, ResolvedDidDescriptor,
    MULTICODEC_ED25519_PUB, MULTICODEC_P256_PUB,
};
pub use wal_group_commit::{
    crc32c_castagnoli, CommittedWalBatch, WalDurabilityPort, WalFrameHeader, WalGroupCommitBuffer,
    WAL_FRAME_HEADER_BYTES, WAL_FRAME_MAGIC,
};
pub use webauthn_passkey::{
    AuthenticatorDataSummary, AuthenticatorFlags, ClientDataCeremony, InMemoryPasskeyRegistry,
    PasskeyCeremonyPort, PasskeyCredentialRecord, WebAuthnRpPolicy,
    DEFAULT_WEBAUTHN_CHALLENGE_TTL_SECS, MIN_AUTHENTICATOR_DATA_BYTES,
};
pub use webhook::{
    hmac_sha256, sha256, SignedWebhookHeaders, WebhookError, WebhookKeyMatch, WebhookSigner,
    WebhookVerifier, DEFAULT_WEBHOOK_TOLERANCE_SECS, MIN_WEBHOOK_SECRET_BYTES, WEBHOOK_ID_HEADER,
    WEBHOOK_SIGNATURE_HEADER, WEBHOOK_TIMESTAMP_HEADER,
};
pub use write_batcher::{
    BatchSinkPort, BatcherConfig, BatcherMetricsSnapshot, FlushReason, ReadyBatch, WriteBatcher,
};
pub use ws_security_soap_mtom::{
    compute_wsse_password_digest_hex, scan_xml_zero_xxe_and_depth, MtomAttachmentPart,
    SoapWsSecurityError, SoapWsSecurityPolicy, SoapWsSecurityVerifier, VerifiedSoapEnvelope,
    WsSecurityHeaderEnvelope,
};
pub use wtinylfu_cache::{TieredCachePort, WTinyLfuCache, WTinyLfuStats};
pub use xbrl_basel_emir_regtech_risk::{
    EmirActionType, EmirRefitUtiAndMifirGate, FrtbAndSaCcrRiskSummary,
    FrtbMarketAndSaCcrRiskEngine, RegtechRiskError, XbrlCalculationArc,
    XbrlCalculationLinkbaseVerifier, BASEL_SACCR_ALPHA_BPS, ISO17442_LEI_LEN, MAX_EMIR_UTI_CHARS,
};
pub use xor_ribbon_filter::{XorFilter16, XorFilter8, MAX_XOR_PEELING_ATTEMPTS};
pub use zk_pedersen_range_confidential_ledger::{
    BitDecompositionRangeProof, BitOrSigmaProof, ConfidentialNullifierRegistry,
    PedersenConfidentialBalanceEngine, ZkConfidentialError, PEDERSEN_EXPONENT_ORDER,
    PEDERSEN_GEN_G, PEDERSEN_PRIME_M61,
};

#[path = "../../crates/linda-core/src/quic_rfc9000_http3_qpack_webtransport.rs"]
pub mod quic_rfc9000_http3_qpack_webtransport;
pub use quic_rfc9000_http3_qpack_webtransport::*;

#[path = "../../crates/linda-core/src/openlineage_data_contracts_soda_quality.rs"]
pub mod openlineage_data_contracts_soda_quality;
pub use openlineage_data_contracts_soda_quality::*;

#[path = "../../crates/linda-core/src/gnss_rtcm3_ntrip_ubx_dead_reckoning.rs"]
pub mod gnss_rtcm3_ntrip_ubx_dead_reckoning;
pub use gnss_rtcm3_ntrip_ubx_dead_reckoning::*;

#[path = "../../crates/linda-core/src/webrtc_ice_stun_turn_srtp_sctp.rs"]
pub mod webrtc_ice_stun_turn_srtp_sctp;
pub use webrtc_ice_stun_turn_srtp_sctp::*;

#[path = "../../crates/linda-core/src/redfish_ipmi_bmc_dcim_liquid_cooling.rs"]
pub mod redfish_ipmi_bmc_dcim_liquid_cooling;
pub use redfish_ipmi_bmc_dcim_liquid_cooling::*;

#[path = "../../crates/linda-core/src/secs_gem_hsms_eda_semiconductor_fab.rs"]
pub mod secs_gem_hsms_eda_semiconductor_fab;
pub use secs_gem_hsms_eda_semiconductor_fab::*;

#[path = "../../crates/linda-core/src/dnp3_modbus_synchrophasor_scada.rs"]
pub mod dnp3_modbus_synchrophasor_scada;
pub use dnp3_modbus_synchrophasor_scada::*;

#[path = "../../crates/linda-core/src/genomics_sam_vcf_crispr_bioinformatics.rs"]
pub mod genomics_sam_vcf_crispr_bioinformatics;
pub use genomics_sam_vcf_crispr_bioinformatics::*;

#[path = "../../crates/linda-core/src/dnssec_dane_doh_sct_transparency.rs"]
pub mod dnssec_dane_doh_sct_transparency;
pub use dnssec_dane_doh_sct_transparency::*;

#[path = "../../crates/linda-core/src/rail_ertms_etcs_cbtc_interlocking.rs"]
pub mod rail_ertms_etcs_cbtc_interlocking;
pub use rail_ertms_etcs_cbtc_interlocking::*;

#[path = "../../crates/linda-core/src/quantum_qec_surface_code_qkd_openqasm3.rs"]
pub mod quantum_qec_surface_code_qkd_openqasm3;
pub use quantum_qec_surface_code_qkd_openqasm3::*;

#[path = "../../crates/linda-core/src/subsea_otn_g709_dwdm_flexgrid_sync_e.rs"]
pub mod subsea_otn_g709_dwdm_flexgrid_sync_e;
pub use subsea_otn_g709_dwdm_flexgrid_sync_e::*;

#[path = "../../crates/linda-core/src/nuclear_epics_iec61513_reactor_dosimetry.rs"]
pub mod nuclear_epics_iec61513_reactor_dosimetry;
pub use nuclear_epics_iec61513_reactor_dosimetry::*;

#[path = "../../crates/linda-core/src/eurocode8_seismic_pga_mems_shms_tsunami.rs"]
pub mod eurocode8_seismic_pga_mems_shms_tsunami;
pub use eurocode8_seismic_pga_mems_shms_tsunami::*;

#[path = "../../crates/linda-core/src/lorawan_uwb_fira_sts_iso7816_apdu.rs"]
pub mod lorawan_uwb_fira_sts_iso7816_apdu;
pub use lorawan_uwb_fira_sts_iso7816_apdu::*;

#[path = "../../crates/linda-core/src/adsb_mode_s_tcas_rvsm_aviation_surveillance.rs"]
pub mod adsb_mode_s_tcas_rvsm_aviation_surveillance;
pub use adsb_mode_s_tcas_rvsm_aviation_surveillance::*;

#[path = "../../crates/linda-core/src/iec60601_infusion_ventilator_cgm_medical_safety.rs"]
pub mod iec60601_infusion_ventilator_cgm_medical_safety;
pub use iec60601_infusion_ventilator_cgm_medical_safety::*;

#[path = "../../crates/linda-core/src/uds_iso14229_doip_iso13400_xcp_automotive.rs"]
pub mod uds_iso14229_doip_iso13400_xcp_automotive;
pub use uds_iso14229_doip_iso13400_xcp_automotive::*;

#[path = "../../crates/linda-core/src/dtn_bpv7_rfc9171_ccsds_aos_space_conjunction.rs"]
pub mod dtn_bpv7_rfc9171_ccsds_aos_space_conjunction;
pub use dtn_bpv7_rfc9171_ccsds_aos_space_conjunction::*;

#[path = "../../crates/linda-core/src/subsea_bop_iso13628_pipeline_cpm_cathodic_protection.rs"]
pub mod subsea_bop_iso13628_pipeline_cpm_cathodic_protection;
pub use subsea_bop_iso13628_pipeline_cpm_cathodic_protection::*;

#[path = "../../crates/linda-core/src/gs1_epc_rfid_vda5050_amr_coldchain_logistics.rs"]
pub mod gs1_epc_rfid_vda5050_amr_coldchain_logistics;
pub use gs1_epc_rfid_vda5050_amr_coldchain_logistics::*;

#[path = "../../crates/linda-core/src/security_pentest_and_scalability_bench.rs"]
pub mod security_pentest_and_scalability_bench;
pub use security_pentest_and_scalability_bench::*;

#[path = "../../crates/linda-core/src/bft_hotstuff_ebpf_lsm_zipf_chaos_scale.rs"]
pub mod bft_hotstuff_ebpf_lsm_zipf_chaos_scale;
pub use bft_hotstuff_ebpf_lsm_zipf_chaos_scale::*;

#[path = "../../crates/linda-core/src/differential_fuzz_metamorphic_torture.rs"]
pub mod differential_fuzz_metamorphic_torture;
pub use differential_fuzz_metamorphic_torture::*;

#[path = "../../crates/linda-core/src/resilience_fault_injection_torture.rs"]
pub mod resilience_fault_injection_torture;
pub use resilience_fault_injection_torture::*;

/// Quotes `value` as a JSON string, with the rule `property_sources` applies: the
/// metrics documents are built with it, so the module above needs it here. Control
/// characters other than the named ones are escaped as `\uXXXX` and the four named
/// ones use their short forms, exactly like the real function does.
pub fn json_string_literal(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for character in value.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            character if (character as u32) < 0x20 => {
                quoted.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

#[path = "../../crates/linda-autoconfigure/src/lib.rs"]
pub mod autoconfigure;
