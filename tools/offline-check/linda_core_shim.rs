//! Stand-in for `linda_core`, just enough to compile and test the `config`
//! module of `linda-cli` where crates.io is unreachable.
//!
//! This is not the library. It mirrors the shape of the handful of items
//! `config.rs` uses — an [`Environment`] with property history and sources, its
//! builder, and the masking and JSON helpers — over a small TOML reader of its
//! own, so the CLI's argument parsing, file editing and diffing can be exercised
//! end to end offline. The real crate remains the source of truth, and the real
//! workspace test suite is what a normal checkout runs.

#[path = "../../crates/linda-core/src/abac_policy.rs"]
pub mod abac_policy;
#[path = "../../crates/linda-core/src/acl_bitmask_vault.rs"]
pub mod acl_bitmask_vault;
#[path = "../../crates/linda-core/src/adaptive_concurrency.rs"]
pub mod adaptive_concurrency;
#[path = "../../crates/linda-core/src/adaptive_radix_tree.rs"]
pub mod adaptive_radix_tree;
#[path = "../../crates/linda-core/src/adsb_mode_s_tcas_rvsm_aviation_surveillance.rs"]
pub mod adsb_mode_s_tcas_rvsm_aviation_surveillance;
#[path = "../../crates/linda-core/src/aead_envelope_kms.rs"]
pub mod aead_envelope_kms;
#[path = "../../crates/linda-core/src/agentic_rag_pipeline.rs"]
pub mod agentic_rag_pipeline;
#[path = "../../crates/linda-core/src/amqp_quorum_dedup_broker.rs"]
pub mod amqp_quorum_dedup_broker;
#[path = "../../crates/linda-core/src/aop_interceptor_chain.rs"]
pub mod aop_interceptor_chain;
#[path = "../../crates/linda-core/src/architecture.rs"]
pub mod architecture;
#[path = "../../crates/linda-core/src/arrow_ipc_parquet_iceberg_lakehouse.rs"]
pub mod arrow_ipc_parquet_iceberg_lakehouse;
#[path = "../../crates/linda-core/src/audit_chain.rs"]
pub mod audit_chain;
#[path = "../../crates/linda-core/src/bandit_thompson_router.rs"]
pub mod bandit_thompson_router;
#[path = "../../crates/linda-core/src/bbr_pacing.rs"]
pub mod bbr_pacing;
#[path = "../../crates/linda-core/src/bft_hotstuff_ebpf_lsm_zipf_chaos_scale.rs"]
pub mod bft_hotstuff_ebpf_lsm_zipf_chaos_scale;
#[path = "../../crates/linda-core/src/bgp4_rpki_roapfx_netflow_ipfix.rs"]
pub mod bgp4_rpki_roapfx_netflow_ipfix;
#[path = "../../crates/linda-core/src/bitemporal_audit_ledger.rs"]
pub mod bitemporal_audit_ledger;
#[path = "../../crates/linda-core/src/blob_storage.rs"]
pub mod blob_storage;
#[path = "../../crates/linda-core/src/bloom_hyperloglog.rs"]
pub mod bloom_hyperloglog;
#[path = "../../crates/linda-core/src/bm25_rrf_hybrid.rs"]
pub mod bm25_rrf_hybrid;
#[path = "../../crates/linda-core/src/bwtree_mapping_table.rs"]
pub mod bwtree_mapping_table;
#[path = "../../crates/linda-core/src/c2pa_jumbf_media_provenance.rs"]
pub mod c2pa_jumbf_media_provenance;
#[path = "../../crates/linda-core/src/caldav_jmap_sieve_groupware.rs"]
pub mod caldav_jmap_sieve_groupware;
#[path = "../../crates/linda-core/src/calvin_deterministic_tx.rs"]
pub mod calvin_deterministic_tx;
#[path = "../../crates/linda-core/src/canfd_someip_ccsds_space.rs"]
pub mod canfd_someip_ccsds_space;
#[path = "../../crates/linda-core/src/cedar_rebac.rs"]
pub mod cedar_rebac;
#[path = "../../crates/linda-core/src/chandy_lamport_cut.rs"]
pub mod chandy_lamport_cut;
#[path = "../../crates/linda-core/src/chunk_batch_engine.rs"]
pub mod chunk_batch_engine;
#[path = "../../crates/linda-core/src/cloud_events.rs"]
pub mod cloud_events;
#[path = "../../crates/linda-core/src/columnar_bitpack.rs"]
pub mod columnar_bitpack;
#[path = "../../crates/linda-core/src/config_bus_encryption.rs"]
pub mod config_bus_encryption;
#[path = "../../crates/linda-core/src/consistent_sharding.rs"]
pub mod consistent_sharding;
#[path = "../../crates/linda-core/src/corfu_shared_log.rs"]
pub mod corfu_shared_log;
#[path = "../../crates/linda-core/src/cqrs.rs"]
pub mod cqrs;
#[path = "../../crates/linda-core/src/cr_chain_replication.rs"]
pub mod cr_chain_replication;
#[path = "../../crates/linda-core/src/crdt_state.rs"]
pub mod crdt_state;
#[path = "../../crates/linda-core/src/credit_backpressure_stream.rs"]
pub mod credit_backpressure_stream;
#[path = "../../crates/linda-core/src/cuckoo_filter.rs"]
pub mod cuckoo_filter;
#[path = "../../crates/linda-core/src/cuckoo_hash_table.rs"]
pub mod cuckoo_hash_table;
#[path = "../../crates/linda-core/src/ddsketch_quantile.rs"]
pub mod ddsketch_quantile;
#[path = "../../crates/linda-core/src/deadline_budget.rs"]
pub mod deadline_budget;
#[path = "../../crates/linda-core/src/dicom_hl7_pacs_imaging.rs"]
pub mod dicom_hl7_pacs_imaging;
#[path = "../../crates/linda-core/src/differential_fuzz_metamorphic_torture.rs"]
pub mod differential_fuzz_metamorphic_torture;
#[path = "../../crates/linda-core/src/differential_privacy.rs"]
pub mod differential_privacy;
#[path = "../../crates/linda-core/src/disruptor_ring.rs"]
pub mod disruptor_ring;
#[path = "../../crates/linda-core/src/distributed.rs"]
pub mod distributed;
#[path = "../../crates/linda-core/src/distributed_scheduler_lock.rs"]
pub mod distributed_scheduler_lock;
#[path = "../../crates/linda-core/src/distributed_session_vault.rs"]
pub mod distributed_session_vault;
#[path = "../../crates/linda-core/src/dmn_hit_policy_engine.rs"]
pub mod dmn_hit_policy_engine;
#[path = "../../crates/linda-core/src/dnp3_modbus_synchrophasor_scada.rs"]
pub mod dnp3_modbus_synchrophasor_scada;
#[path = "../../crates/linda-core/src/dnssec_dane_doh_sct_transparency.rs"]
pub mod dnssec_dane_doh_sct_transparency;
#[path = "../../crates/linda-core/src/dora_nis2_oscal_cyber_resilience.rs"]
pub mod dora_nis2_oscal_cyber_resilience;
#[path = "../../crates/linda-core/src/double_entry_ledger.rs"]
pub mod double_entry_ledger;
#[path = "../../crates/linda-core/src/dtn_bpv7_rfc9171_ccsds_aos_space_conjunction.rs"]
pub mod dtn_bpv7_rfc9171_ccsds_aos_space_conjunction;
#[path = "../../crates/linda-core/src/durable_workflow_timer.rs"]
pub mod durable_workflow_timer;
#[path = "../../crates/linda-core/src/eip_message_router.rs"]
pub mod eip_message_router;
#[path = "../../crates/linda-core/src/epaxos_leaderless.rs"]
pub mod epaxos_leaderless;
#[path = "../../crates/linda-core/src/ethercat_profinet_tsn_industrial.rs"]
pub mod ethercat_profinet_tsn_industrial;
#[path = "../../crates/linda-core/src/eurocode8_seismic_pga_mems_shms_tsunami.rs"]
pub mod eurocode8_seismic_pga_mems_shms_tsunami;
#[path = "../../crates/linda-core/src/event_sourcing.rs"]
pub mod event_sourcing;
#[path = "../../crates/linda-core/src/event_stream_binder.rs"]
pub mod event_stream_binder;
#[path = "../../crates/linda-core/src/ewma_pid_autoscaler.rs"]
pub mod ewma_pid_autoscaler;
#[path = "../../crates/linda-core/src/fair_scheduler.rs"]
pub mod fair_scheduler;
#[path = "../../crates/linda-core/src/faster_hybrid_log.rs"]
pub mod faster_hybrid_log;
#[path = "../../crates/linda-core/src/feature_flags.rs"]
pub mod feature_flags;
#[path = "../../crates/linda-core/src/gdpr_privacy.rs"]
pub mod gdpr_privacy;
#[path = "../../crates/linda-core/src/genomics_sam_vcf_crispr_bioinformatics.rs"]
pub mod genomics_sam_vcf_crispr_bioinformatics;
#[path = "../../crates/linda-core/src/geo_federation.rs"]
pub mod geo_federation;
#[path = "../../crates/linda-core/src/gnss_rtcm3_ntrip_ubx_dead_reckoning.rs"]
pub mod gnss_rtcm3_ntrip_ubx_dead_reckoning;
#[path = "../../crates/linda-core/src/graphql_federation_dataloader.rs"]
pub mod graphql_federation_dataloader;
#[path = "../../crates/linda-core/src/gs1_epc_rfid_vda5050_amr_coldchain_logistics.rs"]
pub mod gs1_epc_rfid_vda5050_amr_coldchain_logistics;
#[path = "../../crates/linda-core/src/hal_hateoas_affordances.rs"]
pub mod hal_hateoas_affordances;
#[path = "../../crates/linda-core/src/hardware.rs"]
pub mod hardware;
#[path = "../../crates/linda-core/src/hedged_request.rs"]
pub mod hedged_request;
#[path = "../../crates/linda-core/src/hl7_fhir_edifact_x12.rs"]
pub mod hl7_fhir_edifact_x12;
#[path = "../../crates/linda-core/src/hlc_snowflake.rs"]
pub mod hlc_snowflake;
#[path = "../../crates/linda-core/src/hnsw_ann.rs"]
pub mod hnsw_ann;
#[path = "../../crates/linda-core/src/htb_shaper.rs"]
pub mod htb_shaper;
#[path = "../../crates/linda-core/src/http_cache.rs"]
pub mod http_cache;
#[path = "../../crates/linda-core/src/http_signature.rs"]
pub mod http_signature;
#[path = "../../crates/linda-core/src/iata_ndc_arinc_ais_maritime.rs"]
pub mod iata_ndc_arinc_ais_maritime;
#[path = "../../crates/linda-core/src/iblt_set_reconciliation.rs"]
pub mod iblt_set_reconciliation;
#[path = "../../crates/linda-core/src/iec60601_infusion_ventilator_cgm_medical_safety.rs"]
pub mod iec60601_infusion_ventilator_cgm_medical_safety;
#[path = "../../crates/linda-core/src/iso20022_fix_gateway.rs"]
pub mod iso20022_fix_gateway;
#[path = "../../crates/linda-core/src/iso8583_diameter_3gpp.rs"]
pub mod iso8583_diameter_3gpp;
#[path = "../../crates/linda-core/src/job_queue.rs"]
pub mod job_queue;
#[path = "../../crates/linda-core/src/jwt_compact.rs"]
pub mod jwt_compact;
#[path = "../../crates/linda-core/src/ldap_saml_spnego_auth.rs"]
pub mod ldap_saml_spnego_auth;
#[path = "../../crates/linda-core/src/lorawan_uwb_fira_sts_iso7816_apdu.rs"]
pub mod lorawan_uwb_fira_sts_iso7816_apdu;
#[path = "../../crates/linda-core/src/lsm_memtable.rs"]
pub mod lsm_memtable;
#[path = "../../crates/linda-core/src/maglev_consistent_table.rs"]
pub mod maglev_consistent_table;
#[path = "../../crates/linda-core/src/masstree_trie_btree.rs"]
pub mod masstree_trie_btree;
#[path = "../../crates/linda-core/src/matter_thread_bacnet_knx_building.rs"]
pub mod matter_thread_bacnet_knx_building;
#[path = "../../crates/linda-core/src/merkle_antientropy.rs"]
pub mod merkle_antientropy;
#[path = "../../crates/linda-core/src/mls_rfc9420_oblivious_http_privacy.rs"]
pub mod mls_rfc9420_oblivious_http_privacy;
#[path = "../../crates/linda-core/src/modulith_event_publication.rs"]
pub mod modulith_event_publication;
#[path = "../../crates/linda-core/src/monkey_lsm_tuning.rs"]
pub mod monkey_lsm_tuning;
#[path = "../../crates/linda-core/src/mqtt5_coap_opcua_iot.rs"]
pub mod mqtt5_coap_opcua_iot;
#[path = "../../crates/linda-core/src/mtls_spiffe.rs"]
pub mod mtls_spiffe;
#[path = "../../crates/linda-core/src/ngap_5gsa_sba_diameter_slicing.rs"]
pub mod ngap_5gsa_sba_diameter_slicing;
#[path = "../../crates/linda-core/src/nuclear_epics_iec61513_reactor_dosimetry.rs"]
pub mod nuclear_epics_iec61513_reactor_dosimetry;
#[path = "../../crates/linda-core/src/oauth_pkce.rs"]
pub mod oauth_pkce;
#[path = "../../crates/linda-core/src/ocpp201_iec61850_grid.rs"]
pub mod ocpp201_iec61850_grid;
#[path = "../../crates/linda-core/src/oidc_jwk_federation.rs"]
pub mod oidc_jwk_federation;
#[path = "../../crates/linda-core/src/openapi.rs"]
pub mod openapi;
#[path = "../../crates/linda-core/src/openfeature_experiment_cuped_sprt.rs"]
pub mod openfeature_experiment_cuped_sprt;
#[path = "../../crates/linda-core/src/openlineage_data_contracts_soda_quality.rs"]
pub mod openlineage_data_contracts_soda_quality;
#[path = "../../crates/linda-core/src/oran_ptp_pfcp_upf.rs"]
pub mod oran_ptp_pfcp_upf;
#[path = "../../crates/linda-core/src/p2c_balancer.rs"]
pub mod p2c_balancer;
#[path = "../../crates/linda-core/src/pii_redaction.rs"]
pub mod pii_redaction;
#[path = "../../crates/linda-core/src/pqc_hybrid_kem_crypto_agility.rs"]
pub mod pqc_hybrid_kem_crypto_agility;
#[path = "../../crates/linda-core/src/predicate_dsl.rs"]
pub mod predicate_dsl;
#[path = "../../crates/linda-core/src/psi_pir_fhe_mpc_privacy.rs"]
pub mod psi_pir_fhe_mpc_privacy;
#[path = "../../crates/linda-core/src/quantum_qec_surface_code_qkd_openqasm3.rs"]
pub mod quantum_qec_surface_code_qkd_openqasm3;
#[path = "../../crates/linda-core/src/quic_rfc9000_http3_qpack_webtransport.rs"]
pub mod quic_rfc9000_http3_qpack_webtransport;
#[path = "../../crates/linda-core/src/rabin_cdc_dedup.rs"]
pub mod rabin_cdc_dedup;
#[path = "../../crates/linda-core/src/raft_quorum.rs"]
pub mod raft_quorum;
#[path = "../../crates/linda-core/src/rail_ertms_etcs_cbtc_interlocking.rs"]
pub mod rail_ertms_etcs_cbtc_interlocking;
#[path = "../../crates/linda-core/src/rdma_rocev2_nvmeof_cxl_tiered_mem.rs"]
pub mod rdma_rocev2_nvmeof_cxl_tiered_mem;
#[path = "../../crates/linda-core/src/reactive_gateway_filter.rs"]
pub mod reactive_gateway_filter;
#[path = "../../crates/linda-core/src/redfish_ipmi_bmc_dcim_liquid_cooling.rs"]
pub mod redfish_ipmi_bmc_dcim_liquid_cooling;
#[path = "../../crates/linda-core/src/reed_solomon_ec.rs"]
pub mod reed_solomon_ec;
#[path = "../../crates/linda-core/src/resilience.rs"]
pub mod resilience;
#[path = "../../crates/linda-core/src/resilience_fault_injection_torture.rs"]
pub mod resilience_fault_injection_torture;
#[path = "../../crates/linda-core/src/rfc6902_json_patch.rs"]
pub mod rfc6902_json_patch;
#[path = "../../crates/linda-core/src/ros2_dds_rtps_robotics.rs"]
pub mod ros2_dds_rtps_robotics;
#[path = "../../crates/linda-core/src/rsocket_stomp_broker.rs"]
pub mod rsocket_stomp_broker;
#[path = "../../crates/linda-core/src/s3_fifo_cache.rs"]
pub mod s3_fifo_cache;
#[path = "../../crates/linda-core/src/saga.rs"]
pub mod saga;
#[path = "../../crates/linda-core/src/sbe_itch_ouch_orderbook.rs"]
pub mod sbe_itch_ouch_orderbook;
#[path = "../../crates/linda-core/src/scim_provisioning.rs"]
pub mod scim_provisioning;
#[path = "../../crates/linda-core/src/secs_gem_hsms_eda_semiconductor_fab.rs"]
pub mod secs_gem_hsms_eda_semiconductor_fab;
#[path = "../../crates/linda-core/src/security_pentest_and_scalability_bench.rs"]
pub mod security_pentest_and_scalability_bench;
#[path = "../../crates/linda-core/src/security_policy.rs"]
pub mod security_policy;
#[path = "../../crates/linda-core/src/service_discovery_lease_ring.rs"]
pub mod service_discovery_lease_ring;
#[path = "../../crates/linda-core/src/shamir_secret_sharing.rs"]
pub mod shamir_secret_sharing;
#[path = "../../crates/linda-core/src/sieve_eviction_cache.rs"]
pub mod sieve_eviction_cache;
#[path = "../../crates/linda-core/src/sigstore_rekor_slsa_tsa.rs"]
pub mod sigstore_rekor_slsa_tsa;
#[path = "../../crates/linda-core/src/slab_pool.rs"]
pub mod slab_pool;
#[path = "../../crates/linda-core/src/slo_budget.rs"]
pub mod slo_budget;
#[path = "../../crates/linda-core/src/smp2110_ptp_scte35_broadcast.rs"]
pub mod smp2110_ptp_scte35_broadcast;
#[path = "../../crates/linda-core/src/spatial_rtree_h3_geojson_isobus.rs"]
pub mod spatial_rtree_h3_geojson_isobus;
#[path = "../../crates/linda-core/src/ssi_serializable.rs"]
pub mod ssi_serializable;
#[path = "../../crates/linda-core/src/subsea_bop_iso13628_pipeline_cpm_cathodic_protection.rs"]
pub mod subsea_bop_iso13628_pipeline_cpm_cathodic_protection;
#[path = "../../crates/linda-core/src/subsea_otn_g709_dwdm_flexgrid_sync_e.rs"]
pub mod subsea_otn_g709_dwdm_flexgrid_sync_e;
#[path = "../../crates/linda-core/src/surf_succinct_filter.rs"]
pub mod surf_succinct_filter;
#[path = "../../crates/linda-core/src/swim_gossip.rs"]
pub mod swim_gossip;
#[path = "../../crates/linda-core/src/tapir_inconsistent_replication.rs"]
pub mod tapir_inconsistent_replication;
#[path = "../../crates/linda-core/src/tdigest_streaming.rs"]
pub mod tdigest_streaming;
#[path = "../../crates/linda-core/src/tee_attestation_zkp_bbs.rs"]
pub mod tee_attestation_zkp_bbs;
#[path = "../../crates/linda-core/src/telemetry.rs"]
pub mod telemetry;
#[path = "../../crates/linda-core/src/tenant_quota.rs"]
pub mod tenant_quota;
#[path = "../../crates/linda-core/src/theta_kll_sketch.rs"]
pub mod theta_kll_sketch;
#[path = "../../crates/linda-core/src/timing_wheel.rs"]
pub mod timing_wheel;
#[path = "../../crates/linda-core/src/token_dpop.rs"]
pub mod token_dpop;
#[path = "../../crates/linda-core/src/totp_mfa.rs"]
pub mod totp_mfa;
#[path = "../../crates/linda-core/src/typed_state_machine.rs"]
pub mod typed_state_machine;
#[path = "../../crates/linda-core/src/uds_iso14229_doip_iso13400_xcp_automotive.rs"]
pub mod uds_iso14229_doip_iso13400_xcp_automotive;
#[path = "../../crates/linda-core/src/versioned_config_epoch.rs"]
pub mod versioned_config_epoch;
#[path = "../../crates/linda-core/src/w3c_did_vc_oid4vp_wallet.rs"]
pub mod w3c_did_vc_oid4vp_wallet;
#[path = "../../crates/linda-core/src/wal_group_commit.rs"]
pub mod wal_group_commit;
#[path = "../../crates/linda-core/src/webauthn_passkey.rs"]
pub mod webauthn_passkey;
#[path = "../../crates/linda-core/src/webhook.rs"]
pub mod webhook;
#[path = "../../crates/linda-core/src/webrtc_ice_stun_turn_srtp_sctp.rs"]
pub mod webrtc_ice_stun_turn_srtp_sctp;
#[path = "../../crates/linda-core/src/websocket_frame.rs"]
pub mod websocket_frame;
#[path = "../../crates/linda-core/src/windows_ipc.rs"]
pub mod windows_ipc;
#[path = "../../crates/linda-core/src/write_batcher.rs"]
pub mod write_batcher;
#[path = "../../crates/linda-core/src/ws_security_soap_mtom.rs"]
pub mod ws_security_soap_mtom;
#[path = "../../crates/linda-core/src/wtinylfu_cache.rs"]
pub mod wtinylfu_cache;
#[path = "../../crates/linda-core/src/xbrl_basel_emir_regtech_risk.rs"]
pub mod xbrl_basel_emir_regtech_risk;
#[path = "../../crates/linda-core/src/xor_ribbon_filter.rs"]
pub mod xor_ribbon_filter;
#[path = "../../crates/linda-core/src/zk_pedersen_range_confidential_ledger.rs"]
pub mod zk_pedersen_range_confidential_ledger;
pub use acl_bitmask_vault::{
    AccessControlEntry, AclDecision, AclVaultError, ObjectAclEngine, ObjectIdentity,
    SecurityIdentity, TransitKeyRing, ACL_PERM_ADMINISTRATION, ACL_PERM_APPROVE, ACL_PERM_CREATE,
    ACL_PERM_DELETE, ACL_PERM_READ, ACL_PERM_WRITE, MAX_ACL_INHERITANCE_DEPTH,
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
pub use architecture::redact_connection_url;
pub use bandit_thompson_router::{ArmPosteriorStats, ThompsonBetaRouter};
pub use bbr_pacing::{BbrPacingController, BbrPhase, BbrSnapshot};
pub use bitemporal_audit_ledger::{
    BitemporalError, BitemporalLedger, BitemporalRevision, BITEMPORAL_OPEN_END_SECS,
    DEFAULT_MAX_BITEMPORAL_REVISIONS,
};
pub use bm25_rrf_hybrid::{Bm25Hit, Bm25InvertedIndex, HybridFusionHit, ReciprocalRankFusion};
pub use bwtree_mapping_table::{BwPageSnapshot, BwTreeMappingEngine, LogicalPageId};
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
pub use config_bus_encryption::{
    AtomicEpochConfigBus, CipherPropertyResolver, ConfigBusError, ConfigRefreshDiff,
    ConfigSnapshotPort, MvccCipherConfigSnapshot, CIPHER_VALUE_PREFIX,
};
pub use corfu_shared_log::{CorfuSharedLogEngine, LogSlotStatus, ReplicaProjectionTarget};
pub use cr_chain_replication::{ApportionedReadDecision, ChainReplicationTopology, ChainRole};
pub use credit_backpressure_stream::{
    BackpressureOverflowStrategy, CreditFlowController, CreditStreamError, OfferOutcome,
    StreamSubscriberSnapshot, WatermarkSignal, MAX_CREDIT_STREAM_BUFFER_CAPACITY,
};
pub use cuckoo_filter::{CuckooFilter, CUCKOO_BUCKET_WAYS};
pub use cuckoo_hash_table::{BucketizedCuckooMap, ConcurrentCuckooTable, CUCKOO_TABLE_WAYS};
pub use dicom_hl7_pacs_imaging::{
    DeIdentifiedDicomReceipt, DicomDataElement, DicomExplicitVrCodec, DicomPacsError, DicomTag,
    DicomWebStowWadoMultipartEngine, HipaaSafeHarborDeIdentifier, DICOM_MAGIC_PREFIX,
    DICOM_PREAMBLE_BYTES, MIN_DICOM_DEID_SECRET_BYTES,
};
pub use differential_privacy::{DpQueryReceipt, PrivacyBudgetAccountant};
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
pub use dnp3_modbus_synchrophasor_scada::{
    compute_c37118_crc16_ccitt, compute_dnp3_crc16, DecodedPmuSynchrophasor,
    Dnp3SecureAuthV5OutstationGuard, IeeeC37118SynchrophasorPmuEngine, ModbusTcpExceptionFirewall,
    ScadaSynchrophasorError, SynchrophasorProtectionVerdict, VerifiedModbusCommand,
    DNP3_START_BYTES, IEEE_C37_118_DATA_SYNC, MODBUS_FC_READ_HOLDING_REGISTERS,
    MODBUS_FC_WRITE_MULTIPLE_REGISTERS, MODBUS_TCP_PROTOCOL_ID,
};
pub use dnssec_dane_doh_sct_transparency::{
    CtRfc6962SctDiversityPolicyEngine, DaneTlsaRfc6698AndCaaGuard, DecodedSctV1,
    DnsWireCodecAndDnssecKeyTag, DnssecDaneCtError, DANE_USAGE_DOMAIN_ISSUED_EE,
    DNSSEC_ALG_ECDSAP256SHA256, DNSSEC_ALG_ED25519, MAX_DNS_COMPRESSION_JUMPS,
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
pub use eurocode8_seismic_pga_mems_shms_tsunami::{
    integer_sqrt_u128, BridgeModalFrequencyDegradationTracker, NoaaDartBprTsunamiWaveletDetector,
    SeismicEewEvaluation, SeismicPWaveStaLtaAndPgaIntensityEngine, SeismicResponseVerdict,
    SeismicShmsTsunamiError, StructuralModalHealthVerdict, DART_TSUNAMI_CONFIRMATION_SAMPLES,
    ONE_G_IN_MICRO_G,
};
pub use event_stream_binder::{
    CooperativeRebalancePlan, DeadLetterEnvelope, EventStreamBinderPort, PartitionedStreamBroker,
    SchemaCompatibilityGate, SchemaFieldSpec, SchemaWireKind, StreamBinderError,
    StreamCompatibilityMode, StreamRecord, DEFAULT_MAX_DELIVERY_ATTEMPTS,
    DEFAULT_MAX_DLQ_RETENTION, DEFAULT_STREAM_PARTITIONS, MAX_STREAM_PARTITIONS,
};
pub use ewma_pid_autoscaler::{AutoscalerDecision, PidAutoscalerConfig, PredictivePidAutoscaler};
pub use faster_hybrid_log::{
    EpochProtectionTable, FasterHybridLogEngine, FasterReadStatus, FasterUpsertPath,
    HybridLogRegion,
};
pub use genomics_sam_vcf_crispr_bioinformatics::{
    CrisprCas9SpacerOffTargetGuard, GenomicsBioinformaticsError, NormalizedVcfVariant,
    SamAlignmentQcSummary, SamCigarAndPhredQualityEngine, Vcf43VariantNormalizerAndHardyWeinberg,
    HWE_P001_CRITICAL_MILLI_CHI2,
};
pub use graphql_federation_dataloader::{
    BatchDataLoader, GraphqlGatewayError, PersistedQueryVault, QueryComplexityFirewall,
    QueryInspectionReport,
};
pub use hal_hateoas_affordances::{
    percent_encode_rfc3986, AssembledHalResource, HalAffordanceRule, HalLink, HalResourceAssembler,
    HypermediaError, UriTemplateRfc6570,
};
pub use hardware::{CachePadded, HardwareProfile, RuntimeTuningPlan, WorkloadKind};
pub use hl7_fhir_edifact_x12::{
    FhirBundleEntrySpec, FhirInteraction, FhirR4BundleValidator, HealthcareEdiError,
    Hl7V2MllpCodec, ParsedHl7V2Message, SmartOnFhirScopeAuthorizer, VerifiedEdiEnvelope,
    X12EdifactEnvelopeValidator, MLLP_CARRIAGE_RETURN, MLLP_END_BLOCK, MLLP_START_BLOCK,
};
pub use hnsw_ann::{HnswIndex, HnswSearchHit, Sq8QuantizedVector};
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
pub use ldap_saml_spnego_auth::{
    compute_saml_assertion_mac_hex, escape_rfc4514_dn_value, escape_rfc4515_filter_value,
    EnterpriseIdentityError, LdapSafeQueryBuilder, Saml2AssertionVerifier, SamlAssertionClaims,
    SamlVerifiedPrincipal, SpnegoServiceTicket, SpnegoTicketValidator,
    AD_MATCHING_RULE_IN_CHAIN_OID, MAX_ALLOWED_CLOCK_SKEW_SECS,
};
pub use lorawan_uwb_fira_sts_iso7816_apdu::{
    compute_keyed_tag32, DsTwrPicosecondMeasurement, FiraIeee802154zUwbStsRangingGuard,
    Iso7816SmartcardApduSecureChannel, LorawanTs001FrameMicAndAdrEngine, LpwanUwbApduError,
    ISO7816_SW_SUCCESS, LORAWAN_MHDR_CONFIRMED_DATA_UP, SPEED_OF_LIGHT_NM_PER_PS,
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
pub use nuclear_epics_iec61513_reactor_dosimetry::{
    DecodedEpicsPvaRequest, EpicsPvAccessWireGuard, Icrp103AlaraDosimetrySievertLedger,
    Iec61513TwoOutOfFourReactorTripVoter, NuclearControlError, RadiationParticleKind,
    ReactorProtectionVerdict, RpsDivisionChannelSample, EPICS_PVA_CMD_GET, EPICS_PVA_CMD_PUT,
    EPICS_PVA_MAGIC, EPICS_PVA_VERSION_V2, ICRP103_ANNUAL_OCCUPATIONAL_LIMIT_USV,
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
pub use quantum_qec_surface_code_qkd_openqasm3::{
    Bb84QkdSiftingAndQberPrivacyAmplifier, Bb84SiftedSessionReport,
    OpenQasm3TimingAndDecoherenceVerifier, QuantumSubsystemError, ScheduledQuantumGate,
    SurfaceCodeSyndromeAndLogicalErrorGuard, BB84_SHOR_PRESKILL_MAX_QBER_BPS,
    SURFACE_CODE_THRESHOLD_BPS,
};
pub use rabin_cdc_dedup::{
    ChunkDescriptor, ContentAddressedChunkStore, DeduplicationRecipe, FastCdcChunker,
};
pub use rail_ertms_etcs_cbtc_interlocking::{
    compute_balise_crc16, AtpBrakingVerdict, CbtcSafeBrakingAndVitalInterlockingEngine,
    EtcsEuroradioSubset037SafetyLayer, EurobaliseTelegramScramblingGuard, RailSignalingError,
    TurnoutPosition, VerifiedEurobaliseTelegram, CENELEC_SIL4_LEVEL, ETCS_NID_PACKET_L23_MA,
    EUROBALISE_TELEGRAM_MAGIC,
};
pub use reactive_gateway_filter::{
    ApiGatewayError, CompiledApiGateway, GatewayDispatchDecision, GatewayInboundRequest,
    GatewayRouteSpec, DEFAULT_MAX_GATEWAY_ROUTES, GATEWAY_CANARY_BPS_SCALE,
    X_LINDA_CANARY_LANE_HEADER, X_LINDA_GATEWAY_ROUTE_HEADER,
};
pub use redfish_ipmi_bmc_dcim_liquid_cooling::{
    BmcDcimGovernanceError, CduPueAssessment, DmtfRedfishAndSpdmHardwareGuard,
    Ipmi20lanPlusRmcpSessionFramer, LiquidCoolingCduAndPueGovernor, RedfishPowerState,
    RedfishResetType,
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
pub use secs_gem_hsms_eda_semiconductor_fab::{
    DecodedHsmsFrame, GemControlState, HsmsSemiE37AndSecs2Codec, Secs2Item, SecsGemFabError,
    SemiE30GemControlStateMachine, WaferMapAndSpcRunRulesEngine, HSMS_STYPE_DATA_MESSAGE,
    HSMS_STYPE_LINKTEST_REQ, HSMS_STYPE_LINKTEST_RSP, HSMS_STYPE_SELECT_REQ, HSMS_STYPE_SELECT_RSP,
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
pub use ssi_serializable::{SsiConflictManager, SsiTxState};
pub use subsea_otn_g709_dwdm_flexgrid_sync_e::{
    compute_g709_bip8, AllocatedFlexGridChannel, ItuG6941FlexGridSpectrumAndOsnrPlanner,
    ItuG709Otu4FrameAndBip8FecMonitor, OpticalTransportError, OtnTrailHealthVerdict,
    SyncEEsmcG8264ClockSelector, ESMC_QL_DO_NOT_USE, ESMC_SLOW_PROTOCOLS_ETHERTYPE,
    ITU_G6941_ANCHOR_FREQ_MHZ, ITU_G709_FAS_48BIT,
};
pub use surf_succinct_filter::SuccinctRangeFilter;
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
pub use theta_kll_sketch::{KllQuantileSketch, ThetaSketch};
pub use typed_state_machine::{
    FsmAuditStep, FsmEngineError, FsmGraphDiagnostics, FsmInstanceSnapshot, FsmRuntimeLimits,
    FsmTransitionRule, GuardedStateMachine, TransitionEffect, TransitionGuard,
};
pub use versioned_config_epoch::{
    CanaryConfigVerdict, ConfigDiffKind, ConfigEpochSnapshot, ConfigLedgerError,
    ConfigPropertyDelta, VersionedConfigLedger,
};
pub use webrtc_ice_stun_turn_srtp_sctp::{
    DecodedStunBindingSuccess, IceCandidateKind, IceRfc8445ConnectivityEngine,
    SrtpReplayWindowAndSctpDataChannel, StunTurnRfc8489Codec, WebRtcTransportError,
    STUN_ATTR_FINGERPRINT, STUN_ATTR_XOR_MAPPED_ADDRESS, STUN_BINDING_REQUEST_TYPE,
    STUN_BINDING_SUCCESS_TYPE, STUN_FINGERPRINT_XOR_MASK, STUN_RFC8489_MAGIC_COOKIE,
};
pub use windows_ipc::{
    Windows10AlpcFastIpcPortPlan, Windows10AppContainerLpacSandboxPlan,
    Windows10CetAcgMitigationPlan, Windows10CngVbsKeyIsolationPlan, Windows10CpuSetEcoQosPlan,
    Windows10DirectMlDxcoreNpuComputePlan, Windows10DpapiCngTpmSealPlan,
    Windows10EtwKernelPmcTracePlan, Windows10FibersUmsCooperativePlan,
    Windows10FilterManagerMinifilterPortPlan, Windows10HighResWaitableTimerPlan,
    Windows10LargePagesWorkingSetPlan, Windows10MmcssPacketQosDscpPlan,
    Windows10NamedPipeSddlSecurityPlan, Windows10PerCoreSocketShardingPlan,
    Windows10ProcessorGroupIdealCpuPlan, Windows10PtpHardwareTimestampingPlan,
    Windows10RegisteredIoPlan, Windows10Smb3DirectRdmaStoragePlan, Windows10SspiKerberosSpnegoPlan,
    Windows10ThreadPoolIoCompletionPlan, Windows10TransmitFileZeroCopyPlan,
    Windows10VirtualAlloc2PlaceholderRingPlan, Windows10VirtualMemoryPrefetchPlan,
    Windows10WaitOnAddressFutexPlan, Windows10WfpCalloutLoopbackIsolationPlan,
    Windows10WinSCardPcscApduChannelPlan, Windows10WinsockQwaveAudioVideoRtcPlan,
    Windows10WinsockUdpUsoUroPlan, MAX_WIN10_RSS_SOCKET_SHARDS, WIN32_AVRT_PRIORITY_CRITICAL,
    WIN32_CRYPTPROTECT_MACHINE_SILENT_FLAGS, WIN32_D3D12_COMMAND_LIST_TYPE_COMPUTE,
    WIN32_DML_FEATURE_LEVEL_5_0, WIN32_DSCP_EXPEDITED_FORWARDING, WIN32_EVENT_TRACE_BUFFERING_MODE,
    WIN32_FLTMGR_ACTIVITY_ALTITUDE_MIN, WIN32_FLT_PORT_ALL_ACCESS, WIN32_FWP_ACTION_BLOCK,
    WIN32_FWP_ACTION_PERMIT, WIN32_NCRYPT_USE_VIRTUAL_ISOLATION_FLAG,
    WIN32_PIPE_REJECT_REMOTE_CLIENTS, WIN32_PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT,
    WIN32_PROCESS_DYNAMIC_CODE_POLICY, WIN32_PROCESS_SYSTEM_CALL_DISABLE_POLICY,
    WIN32_PROCESS_USER_SHADOW_STACK_POLICY,
    WIN32_PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
    WIN32_PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, WIN32_SCARD_PROTOCOL_T1,
    WIN32_SCARD_SCOPE_SYSTEM, WIN32_SCARD_SHARE_EXCLUSIVE, WIN32_SECBUFFER_CHANNEL_BINDINGS,
    WIN32_SECURITY_SQOS_IDENTIFICATION, WIN32_SIO_CPU_AFFINITY, WIN32_SIO_TIMESTAMPING,
    WIN32_SSPI_ASC_MUTUAL_REPLAY_FLAGS, WIN32_THREAD_POWER_THROTTLING_CURRENT_VERSION,
    WIN32_THREAD_POWER_THROTTLING_EXECUTION_SPEED, WIN32_TIMESTAMPING_FLAG_RX_TX,
    WIN32_TRACE_PMC_COUNTER_LIST_INFO, WIN32_TRANSMITFILE_MAX_BYTES, WIN32_VBS_RUNNING_STATUS,
};
pub use ws_security_soap_mtom::{
    compute_wsse_password_digest_hex, scan_xml_zero_xxe_and_depth, MtomAttachmentPart,
    SoapWsSecurityError, SoapWsSecurityPolicy, SoapWsSecurityVerifier, VerifiedSoapEnvelope,
    WsSecurityHeaderEnvelope,
};
pub use xor_ribbon_filter::{XorFilter16, XorFilter8, MAX_XOR_PEELING_ATTEMPTS};

/// Minimal `EventBus` stand-in so `architecture.rs` compiles in the zero-dep CLI shim.
#[derive(Clone, Default)]
pub struct EventBus;

impl EventBus {
    pub fn publish<E: 'static>(&self, _event: E) -> usize {
        0
    }
}
// The QR encoder lives in `qr.rs`, needs nothing but `std`, and is the same code
// the CLI, `/actuator/qr` and the dashboard draw with — so the shim links the
// real module instead of faking a second encoder. `crates/linda-cli/src/qr.rs`
// and the CLI's tests reach it through `linda_core::qr`.
#[path = "../../crates/linda-core/src/qr.rs"]
pub mod qr;
// The real `.env` reader: it has no dependencies, so the CLI's tests exercise the
// same parsing the application gets.
#[path = "../../crates/linda-core/src/dotenv.rs"]
pub mod dotenv;

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Mirrors the real error type closely enough for `?` conversions.
#[derive(Debug)]
pub enum EnvironmentError {
    InvalidProfile {
        profile: String,
    },
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Toml {
        path: PathBuf,
        source: String,
    },
    /// A `.env` file that could not be read; the inner error is the real one, so
    /// its message and line number travel unchanged.
    DotEnv {
        path: PathBuf,
        source: dotenv::DotEnvError,
    },
}

impl fmt::Display for EnvironmentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EnvironmentError::InvalidProfile { profile } => {
                write!(formatter, "invalid profile name `{profile}`")
            }
            EnvironmentError::Io { path, source } => {
                write!(
                    formatter,
                    "failed to read configuration file `{path:?}`: {source}"
                )
            }
            EnvironmentError::Toml { path, source } => {
                write!(
                    formatter,
                    "invalid TOML in configuration file `{path:?}`: {source}"
                )
            }
            EnvironmentError::DotEnv { path, source } => {
                write!(formatter, "invalid `.env` file `{path:?}`: {source}")
            }
        }
    }
}

impl std::error::Error for EnvironmentError {}

/// One value inside a source.
#[derive(Clone, Default)]
pub struct PropertyValue {
    pub value: String,
}

/// One layer of the environment, as `/actuator/env` reports it.
#[derive(Clone, Default)]
pub struct PropertySource {
    pub name: String,
    pub properties: BTreeMap<String, PropertyValue>,
}

/// Every layer with the values it provides, highest precedence first.
#[derive(Clone, Default)]
pub struct PropertySources {
    sources: Vec<PropertySource>,
}

impl PropertySources {
    /// Layers in order of precedence, highest first.
    pub fn sources(&self) -> &[PropertySource] {
        &self.sources
    }

    /// Whether any layer provides a value at all.
    pub fn is_empty(&self) -> bool {
        self.sources
            .iter()
            .all(|source| source.properties.is_empty())
    }

    /// Winning value of `key`, whichever layer provides it.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.sources
            .iter()
            .find_map(|source| source.properties.get(key).map(|value| value.value.as_str()))
    }

    /// The payload `/actuator/env` serves, credentials masked.
    pub fn to_json(&self, profiles: &[String]) -> String {
        let profile_list = profiles
            .iter()
            .map(|profile| json_string_literal(profile))
            .collect::<Vec<_>>()
            .join(",");
        let mut sources = Vec::new();
        for source in &self.sources {
            let mut properties = Vec::new();
            for (key, value) in &source.properties {
                properties.push(format!(
                    "{}:{{\"value\":{},\"origin\":{}}}",
                    json_string_literal(key),
                    json_string_literal(&masked_value(key, &value.value)),
                    json_string_literal(&source.name)
                ));
            }
            sources.push(format!(
                "{{\"name\":{},\"properties\":{{{}}}}}",
                json_string_literal(&source.name),
                properties.join(",")
            ));
        }
        format!(
            "{{\"activeProfiles\":[{profile_list}],\"propertySources\":[{}]}}",
            sources.join(",")
        )
    }
}

/// The effective configuration: the winning values plus where they came from.
#[derive(Clone, Default)]
pub struct Environment {
    /// Layers in application order, lowest precedence first.
    layers: Vec<(String, BTreeMap<String, String>)>,
    profiles: Vec<String>,
    values: BTreeMap<String, String>,
    history: BTreeMap<String, Vec<(String, String)>>,
}

impl Environment {
    /// An environment with no values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads `application.toml`, its profile files, and `LINDA_*` variables.
    pub fn from_directory(
        directory: impl AsRef<Path>,
        profiles: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self, EnvironmentError> {
        Self::from_directory_with_variables(
            directory.as_ref(),
            profiles,
            std::env::vars().collect(),
        )
    }

    /// [`Environment::from_directory`] with an explicit variable list.
    pub fn from_directory_with_variables(
        directory: &Path,
        profiles: impl IntoIterator<Item = impl Into<String>>,
        variables: Vec<(String, String)>,
    ) -> Result<Self, EnvironmentError> {
        let mut builder = EnvironmentBuilder::new();
        for profile in profiles {
            builder = builder.profile(profile);
        }
        if let Some((_, list)) = variables.iter().find(|(name, _)| name == "LINDA_PROFILE") {
            for profile in list
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                builder = builder.profile(profile);
            }
        }
        // `.env` first, because its `LINDA_PROFILE` selects profile files too; a
        // real variable still wins over it, exactly like the real loader.
        let dotenv_path = directory.join(".env");
        let dotenv =
            dotenv::read_if_exists(&dotenv_path).map_err(|source| EnvironmentError::DotEnv {
                path: dotenv_path.clone(),
                source,
            })?;
        if !variables.iter().any(|(name, _)| name == "LINDA_PROFILE") {
            if let Some(list) = dotenv.get("LINDA_PROFILE") {
                for profile in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                    builder = builder.profile(profile);
                }
            }
        }
        builder = builder.load_if_exists(directory.join("application.toml"))?;
        for profile in builder.profiles.clone() {
            validate_profile(&profile)?;
            builder =
                builder.load_if_exists(directory.join(format!("application-{profile}.toml")))?;
        }
        let mut environment = builder.build();
        let mut from_dotenv = BTreeMap::new();
        for (name, value) in &dotenv {
            if name == "LINDA_PROFILE" || variables.iter().any(|(other, _)| other == name) {
                continue;
            }
            if let Some(key) = name.strip_prefix("LINDA_") {
                from_dotenv.insert(property_from_variable(key), value.clone());
            }
        }
        if !from_dotenv.is_empty() {
            environment
                .layers
                .push((DOTENV_SOURCE.to_owned(), from_dotenv));
            environment.recompute();
        }
        let mut from_variables = BTreeMap::new();
        for (name, value) in variables {
            let Some(key) = name.strip_prefix("LINDA_") else {
                continue;
            };
            if key == "PROFILE" {
                continue;
            }
            from_variables.insert(property_from_variable(key), value);
        }
        if !from_variables.is_empty() {
            environment
                .layers
                .push(("linda.environment".to_owned(), from_variables));
            environment.recompute();
        }
        Ok(environment)
    }

    /// Winning value of `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Source that provided the winning value.
    pub fn origin(&self, key: &str) -> Option<&str> {
        self.history
            .get(key)
            .and_then(|entries| entries.last())
            .map(|(source, _)| source.as_str())
    }

    /// Every value `key` had, lowest precedence first.
    pub fn value_history(&self, key: &str) -> &[(String, String)] {
        self.history.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Winning values, ordered by name.
    pub fn properties(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    /// Active profiles, in the order they were selected.
    pub fn active_profiles(&self) -> &[String] {
        &self.profiles
    }

    /// Layers with their values, highest precedence first.
    pub fn property_sources(&self) -> PropertySources {
        let mut sources = Vec::new();
        for (name, properties) in self.layers.iter().rev() {
            if properties.is_empty() {
                continue;
            }
            sources.push(PropertySource {
                name: name.clone(),
                properties: properties
                    .iter()
                    .map(|(key, value)| {
                        (
                            key.clone(),
                            PropertyValue {
                                value: value.clone(),
                            },
                        )
                    })
                    .collect(),
            });
        }
        PropertySources { sources }
    }

    /// The `LINDA_*` variable that sets `property`, mirroring the real rule.
    pub fn variable_name_for(property: &str) -> Option<String> {
        let first = property.chars().next()?;
        let representable = first.is_ascii_lowercase()
            && property.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '.'
                    || character == '-'
            });
        if !representable || property == "profile" {
            return None;
        }
        Some(format!(
            "LINDA_{}",
            property.replace('.', "__").to_ascii_uppercase()
        ))
    }

    /// The effective configuration as `.env` lines that reproduce it.
    pub fn to_dotenv(&self, include_secrets: bool) -> DotenvExport {
        let mut content = String::new();
        let mut skipped = Vec::new();
        let mut masked = Vec::new();
        for (key, value) in &self.values {
            let Some(name) = Self::variable_name_for(key) else {
                skipped.push(key.clone());
                continue;
            };
            let value = if is_sensitive(key) && !include_secrets {
                masked.push(key.clone());
                "****"
            } else {
                value.as_str()
            };
            content.push_str(&name);
            content.push('=');
            content.push_str(&dotenv::quote(value));
            content.push('\n');
        }
        DotenvExport {
            content,
            skipped,
            masked,
        }
    }

    /// Rebuilds the winning values and the history from the layers.
    fn recompute(&mut self) {
        self.values.clear();
        self.history.clear();
        for (name, properties) in &self.layers {
            for (key, value) in properties {
                self.values.insert(key.clone(), value.clone());
                self.history
                    .entry(key.clone())
                    .or_default()
                    .push((name.clone(), value.clone()));
            }
        }
    }
}

/// Builds an [`Environment`] layer by layer.
#[derive(Clone, Default)]
pub struct EnvironmentBuilder {
    layers: Vec<(String, BTreeMap<String, String>)>,
    profiles: Vec<String>,
}

impl EnvironmentBuilder {
    /// A builder with no layers and no profiles.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a file from its contents.
    pub fn load_str(
        mut self,
        path: impl Into<String>,
        contents: &str,
    ) -> Result<Self, EnvironmentError> {
        let name = path.into();
        let values = parse_toml(contents).map_err(|source| EnvironmentError::Toml {
            path: PathBuf::from(&name),
            source,
        })?;
        self.layers.push((name, values));
        Ok(self)
    }

    /// Adds a file when it exists.
    pub fn load_if_exists(self, path: impl AsRef<Path>) -> Result<Self, EnvironmentError> {
        let path = path.as_ref();
        match fs::read_to_string(path) {
            Ok(contents) => self.load_str(path.to_string_lossy().into_owned(), &contents),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(self),
            Err(source) => Err(EnvironmentError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Adds one value from code, on the `linda.programmatic` layer.
    pub fn property(mut self, key: impl Into<String>, value: impl ToString) -> Self {
        if let Some((name, properties)) = self
            .layers
            .iter_mut()
            .find(|(name, _)| name == "linda.programmatic")
        {
            let _ = name;
            properties.insert(key.into(), value.to_string());
        } else {
            let mut properties = BTreeMap::new();
            properties.insert(key.into(), value.to_string());
            self.layers
                .push(("linda.programmatic".to_owned(), properties));
        }
        self
    }

    /// Selects a profile, in increasing precedence.
    pub fn profile(mut self, profile: impl Into<String>) -> Self {
        self.profiles.push(profile.into());
        self
    }

    /// Freezes the layers into an [`Environment`].
    pub fn build(self) -> Environment {
        let mut environment = Environment {
            layers: self.layers,
            profiles: self.profiles,
            values: BTreeMap::new(),
            history: BTreeMap::new(),
        };
        environment.recompute();
        environment
    }
}

/// Rejects a profile name TOML could not name a file after.
fn validate_profile(profile: &str) -> Result<(), EnvironmentError> {
    let valid = !profile.is_empty()
        && profile
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character));
    if valid {
        Ok(())
    } else {
        Err(EnvironmentError::InvalidProfile {
            profile: profile.to_owned(),
        })
    }
}

/// What an exported `.env` could not express, mirroring the real report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DotenvExport {
    pub content: String,
    pub skipped: Vec<String>,
    pub masked: Vec<String>,
}

impl DotenvExport {
    /// Whether the document reproduces the environment exactly.
    pub fn is_lossless(&self) -> bool {
        self.skipped.is_empty() && self.masked.is_empty()
    }

    /// Number of exported properties.
    pub fn exported(&self) -> usize {
        self.content.lines().count()
    }
}

/// Source reported for properties that came from a `.env` file.
pub const DOTENV_SOURCE: &str = ".env";

/// Maps a `LINDA_` name to the property it sets, like the real loader does.
fn property_from_variable(name: &str) -> String {
    name.to_ascii_lowercase()
        .replace("__", ".")
        .replace('_', ".")
}

/// Masks a value when its key looks like a credential.
pub fn masked_value(key: &str, value: &str) -> String {
    if is_sensitive(key) {
        "****".to_owned()
    } else {
        value.to_owned()
    }
}

/// Whether a key looks like it carries a credential.
pub fn is_sensitive(key: &str) -> bool {
    const MARKERS: [&str; 7] = [
        "password",
        "secret",
        "token",
        "credential",
        "api-key",
        "api_key",
        "private-key",
    ];
    let key = key.to_lowercase();
    MARKERS.iter().any(|marker| key.contains(marker))
}

/// Quotes `value` as a JSON string.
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
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// Reads the TOML subset the tests use: tables, dotted keys, strings, numbers,
/// booleans and arrays, flattened the way the real core flattens them.
fn parse_toml(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    let mut table: Option<String> = None;
    for (index, raw) in text.lines().enumerate() {
        let line = strip_comment(raw).trim().to_owned();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            let name = line.trim_matches(|character| character == '[' || character == ']');
            let name = name.trim();
            if name.is_empty() {
                return Err(format!("line {}: empty table name", index + 1));
            }
            table = Some(name.to_owned());
            continue;
        }
        let Some(equals) = line.find('=') else {
            return Err(format!("line {}: missing `=`", index + 1));
        };
        let key = parse_key(line[..equals].trim(), index + 1)?;
        let value = parse_value(line[equals + 1..].trim(), index + 1)?;
        let flat = match &table {
            Some(table) => format!("{table}.{key}"),
            None => key,
        };
        values.insert(flat, value);
    }
    Ok(values)
}

/// Drops a trailing comment, respecting quoted text.
fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    for (index, character) in line.char_indices() {
        match quote {
            Some(opening) if character == opening => quote = None,
            Some(_) => {}
            None => match character {
                '"' | '\'' => quote = Some(character),
                '#' => return &line[..index],
                _ => {}
            },
        }
    }
    line
}

/// Reads a TOML key.
///
/// A quoted key — `"cache.names.pets.sync"` — is one key whose name holds dots, as
/// the real parser reads it; a bare key keeps its dots, which the real loader then
/// splits when it flattens nested tables, giving the same flat name.
fn parse_key(raw: &str, line: usize) -> Result<String, String> {
    if let Some(rest) = raw.strip_prefix('"') {
        let Some(end) = rest.rfind('"') else {
            return Err(format!("line {line}: unterminated quoted key"));
        };
        return Ok(rest[..end].replace("\\\"", "\"").replace("\\\\", "\\"));
    }
    Ok(raw.to_owned())
}

/// Reads one TOML value, keeping the text the way the real core does.
fn parse_value(value: &str, line: usize) -> Result<String, String> {
    if let Some(rest) = value.strip_prefix('"') {
        let Some(end) = rest.rfind('"') else {
            return Err(format!("line {line}: unterminated string"));
        };
        return Ok(rest[..end]
            .replace("\\\"", "\"")
            .replace("\\n", "\n")
            .replace("\\t", "\t")
            .replace("\\\\", "\\"));
    }
    if let Some(rest) = value.strip_prefix('\'') {
        let Some(end) = rest.rfind('\'') else {
            return Err(format!("line {line}: unterminated string"));
        };
        return Ok(rest[..end].to_owned());
    }
    if value.starts_with('[') {
        return Ok(value.to_owned());
    }
    if value.is_empty() {
        return Err(format!("line {line}: missing value"));
    }
    Ok(value.to_owned())
}
