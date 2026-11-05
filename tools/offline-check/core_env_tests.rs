//! Runs the real configuration modules of `linda-core` without cargo.
//!
//! `property_sources.rs`, `duration.rs`, `configuration.rs`, `dotenv.rs`,
//! `environment.rs`, `dependency.rs`, `event.rs`, `exchange.rs`, `health.rs`,
//! `logging.rs`, `metrics.rs` and `refresh.rs`
//! are compiled as they are; the crate root only re-exports the names they expect
//! from it (`crate::parse_boolean`, `crate::parse_duration`, `crate::Environment`,
//! the property-source constants, and the `log_*!` macros that `logging.rs`
//! defines). That is what makes this binary different from the other harnesses:
//! nothing about configuration, logging, or the event bus is re-implemented here,
//! so its tests fail when the real modules fail.
//!
//! The only stand-ins are the crates those modules link: `thiserror` (the
//! hand-written derive in `shim_thiserror.rs`), `parking_lot` and `tempfile`.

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
#[path = "../../crates/linda-core/src/configuration.rs"]
mod configuration;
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
#[path = "../../crates/linda-core/src/structured_log.rs"]
pub mod structured_log;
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
// The reload engine reads the same files `Environment` does, so its tests run
// against the real thing: it needs nothing but `std` and the crate root.
#[path = "../../crates/linda-core/src/cron.rs"]
mod cron;
#[path = "../../crates/linda-core/src/dependency.rs"]
mod dependency;
#[path = "../../crates/linda-core/src/dotenv.rs"]
mod dotenv;
#[path = "../../crates/linda-core/src/duration.rs"]
mod duration;
#[path = "../../crates/linda-core/src/endpoints.rs"]
mod endpoints;
#[path = "../../crates/linda-core/src/environment.rs"]
mod environment;
#[path = "../../crates/linda-core/src/event.rs"]
mod event;
#[path = "../../crates/linda-core/src/exchange.rs"]
mod exchange;
#[path = "../../crates/linda-core/src/health.rs"]
mod health;
#[path = "../../crates/linda-core/src/logging.rs"]
mod logging;
#[path = "../../crates/linda-core/src/mappings.rs"]
mod mappings;
#[path = "../../crates/linda-core/src/metrics.rs"]
mod metrics;
#[path = "../../crates/linda-core/src/property_sources.rs"]
mod property_sources;
#[path = "../../crates/linda-core/src/refresh.rs"]
mod refresh;
#[path = "../../crates/linda-core/src/startup.rs"]
mod startup;

pub use configuration::{parse_boolean, ConfigurationProperties, ConfigurationPropertiesError};
pub use cron::{CronError, CronExpression, SEARCH_HORIZON_DAYS};
pub use dependency::{DependencyError, DependencyGraph};
pub use dotenv::DotEnvError;
pub use duration::{format_duration, parse_duration};
pub use endpoints::{
    normalize_base_path, EndpointError, EndpointExposure, EndpointInfo, EndpointRoute,
    EndpointSettings, ACTUATOR_ENDPOINTS, BASE_PATH_PROPERTY, DEFAULT_BASE_PATH,
    EXPOSURE_EXCLUDE_PROPERTY, EXPOSURE_INCLUDE_PROPERTY,
};
pub use environment::{Environment, EnvironmentBuilder, EnvironmentError};
pub use event::*;
pub use exchange::{
    duration_iso8601, duration_micros, format_timestamp, format_timestamp_of, is_sensitive_header,
    masked_header_value, millis_of_system_time, now_millis, ExchangeRecorder, HttpExchange,
};
pub use health::{
    HealthGroup, HealthGroupError, HealthGroups, HealthSettings, GROUP_PREFIX, HEALTH_PREFIX,
    LIVENESS_GROUP, READINESS_GROUP, SHOW_COMPONENTS_PROPERTY, SHOW_DETAILS_PROPERTY,
};
// The `log_*!` macros live in `logging.rs` behind `#[macro_export]`, which places
// them at the root of whatever crate compiles them: this one.
pub use logging::*;
pub use mappings::{split_methods, MappingEntry, MappingOrigin, Mappings, RouteMapping};
pub use metrics::{
    parse_metric_tags, MetricAvailableTag, MetricBucket, MetricError, MetricKind,
    MetricMeasurement, MetricSnapshot, MetricTagError, MetricsRegistry, TAG_PARAMETER,
};
pub use property_sources::*;
pub use refresh::ConfigurationSources;
pub use startup::{StartupRecorder, StartupStep, DEFAULT_STARTUP_CAPACITY};

#[cfg(test)]
mod harness {
    use super::*;

    #[test]
    fn the_real_modules_carry_their_own_tests() {
        // Every module above was compiled from `crates/linda-core/src`, so the
        // tests that ran next to this one are the crate's own.
        assert_eq!(property_sources::ENVIRONMENT_SOURCE, "linda.environment");
        assert_eq!(property_sources::DOTENV_SOURCE, ".env");
        assert!(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/crates/linda-core/src/environment.rs"
        ))
        .is_file());
    }

    #[test]
    fn wave60_nuclear_epics_seismic_shms_uwb_lorawan_and_win10_winscard_integrate_cleanly() {
        let voter =
            nuclear_epics_iec61513_reactor_dosimetry::Iec61513TwoOutOfFourReactorTripVoter::new(
                1_090, 3_450,
            )
            .expect("valid RPS voter");
        let divs = [nuclear_epics_iec61513_reactor_dosimetry::RpsDivisionChannelSample {
            neutron_flux_deci_pct_rtp: 995,
            core_exit_temp_deci_c: 3_150,
            maintenance_bypassed: false,
        }; 4];
        assert_eq!(
            voter.evaluate_four_divisions(&divs),
            Ok((
                0,
                nuclear_epics_iec61513_reactor_dosimetry::ReactorProtectionVerdict::NominalCoreOperation
            ))
        );

        let eew =
            eurocode8_seismic_pga_mems_shms_tsunami::SeismicPWaveStaLtaAndPgaIntensityEngine::new(
                4, 16, 350, 80, 250,
            )
            .expect("valid EEW");
        assert_eq!(
            eew.evaluate_triaxial_window(&[(500, 500, 500); 16])
                .expect("window")
                .verdict,
            eurocode8_seismic_pga_mems_shms_tsunami::SeismicResponseVerdict::QuietBackground
        );

        let uwb =
            lorawan_uwb_fira_sts_iso7816_apdu::FiraIeee802154zUwbStsRangingGuard::new(80, 2_000);
        let (d_mm, ok_zone) = uwb
            .verify_sts_and_compute_distance_mm(
                lorawan_uwb_fira_sts_iso7816_apdu::DsTwrPicosecondMeasurement {
                    round_trip_initiator_ps: 410_000,
                    reply_responder_ps: 400_000,
                    round_trip_responder_ps: 410_000,
                    reply_initiator_ps: 400_000,
                    sts_fom_pct: 92,
                },
            )
            .expect("STS ToF");
        assert_eq!(d_mm, 1_498);
        assert!(ok_zone);

        let scard = windows_ipc::Windows10WinSCardPcscApduChannelPlan::new(
            "Microsoft-IFD-TPM20-VSC-0",
            4_096,
            2_500,
            true,
        )
        .expect("WinSCard plan");
        assert!(scard
            .render_windows10_powershell_winscard_script()
            .is_ascii());
    }

    #[test]
    fn aviation_adsb_tcas_medical_iec60601_aid_uds_doip_xcp_and_win10_winusb_collaborate() {
        let mut adsb =
            adsb_mode_s_tcas_rvsm_aviation_surveillance::ModeS1090EsAdsbCrc24ParityAndCprGuard::new(
                7,
            );
        let sq = adsb_mode_s_tcas_rvsm_aviation_surveillance::ModeS1090EsAdsbCrc24ParityAndCprGuard::encode_df17_squitter(
            0x0034_60B1,
            11,
            false,
            [1, 2, 3, 4, 5],
        );
        assert!(adsb.verify_squitter_and_cpr_pair(&sq, 8, 1_000).is_ok());

        let ders =
            iec60601_infusion_ventilator_cgm_medical_safety::Iec60601DrugLibraryDoseErrorReductionGuard::new(
                300, 1_000, 300, 50,
            )
            .expect("DERS");
        assert!(ders.evaluate_infusion_command(250, 100, 0).is_ok());

        let doip =
            uds_iso14229_doip_iso13400_xcp_automotive::DoipIso13400HeaderAndRoutingActivationCodec::new(
                &[0x1010],
            );
        let msg = uds_iso14229_doip_iso13400_xcp_automotive::DoipIso13400HeaderAndRoutingActivationCodec::encode_diagnostic_message(
            0x0E80,
            0x1010,
            &[0x10, 0x01],
        );
        assert!(doip.decode_and_route(&msg).is_ok());

        let winusb =
            windows_ipc::Windows10WinUsbRawIoBulkPipePlan::new("Adsb1090Usb0", 0x81, 65_536, true)
                .expect("WinUSB plan");
        assert!(winusb
            .render_windows10_powershell_winusb_script()
            .is_ascii());
    }

    #[test]
    fn space_dtn_bpv7_subsea_bop_pipeline_gs1_vda5050_coldchain_and_win10_rs485_collaborate() {
        let bundle =
            dtn_bpv7_rfc9171_ccsds_aos_space_conjunction::Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::encode_ipn_bundle(
                9_001,
                9_002,
                100_000,
                30_000,
                8,
                0,
                b"SUBSEA-SAT-LINK",
            );
        assert!(
            dtn_bpv7_rfc9171_ccsds_aos_space_conjunction::Rfc9171Bpv7BundlePrimaryAndHopBlockEngine::verify_and_forward_bundle(
                &bundle, 105_000
            )
            .is_ok()
        );

        let bop =
            subsea_bop_iso13628_pipeline_cpm_cathodic_protection::Iso13628SubseaBopEdsAndDeadmanShearRamEngine::new(
                40,
            );
        assert!(bop
            .evaluate_bop_stack(
                subsea_bop_iso13628_pipeline_cpm_cathodic_protection::SubseaBopStackTelemetry {
                    sem_a_accumulator_bar: 300,
                    sem_b_accumulator_bar: 300,
                    riser_flex_joint_angle_deci_deg: 10,
                    umbilical_power_and_comms_alive: true,
                }
            )
            .is_ok());

        let cold =
            gs1_epc_rfid_vda5050_amr_coldchain_logistics::PharmaceuticalColdChainMktAndExcursionGuard::new(
                30, 80,
            );
        assert!(cold.evaluate_shipment_samples(&[45, 50, 52]).is_ok());

        let rs485 = windows_ipc::Windows10SerialRs485ToggleUartPlan::new(
            "SubseaSemRs485Port0",
            921_600,
            16_384,
            true,
        )
        .expect("RS-485 plan");
        assert!(rs485.render_windows10_powershell_rs485_script().is_ascii());
    }

    #[test]
    fn differential_fuzz_metamorphic_torture_and_win10_pageheap_collaborate() {
        let campaign =
            differential_fuzz_metamorphic_torture::UnifiedDeepTortureCampaignRunner::execute_campaign(
                20_261_103, 64, 1_000, 8,
            )
            .expect("deep torture campaign");
        assert!(campaign.zero_divergences_and_zero_panics);
        assert_eq!(campaign.extended_redteam_vectors, 18);
        assert_eq!(campaign.extended_redteam_score_bps, 10_000);

        let pageheap = windows_ipc::Windows10PageHeapAppVerifierAndWerLocalDumpPlan::new(
            "linda-deep-fuzzer.exe",
            12,
            true,
            true,
        )
        .expect("Win10 PageHeap plan");
        assert!(pageheap
            .render_windows10_powershell_pageheap_script()
            .is_ascii());
    }
}
