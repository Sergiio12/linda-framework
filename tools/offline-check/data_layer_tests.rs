//! Compiles and runs the real multi-engine database connectivity modules of
//! `linda-starter-data` (`dialect`, `query_builder`, `pool_config`,
//! `migration_engine`, `dbeaver`) directly under `rustc` without crates.io.

extern crate self as linda_core;

#[path = "cache_shims.rs"]
mod environment_shims;

#[path = "../../crates/linda-core/src/architecture.rs"]
pub mod architecture;
#[path = "../../crates/linda-core/src/event.rs"]
pub mod event;
#[path = "../../crates/linda-core/src/hardware.rs"]
pub mod hardware;
#[path = "../../crates/linda-core/src/resilience.rs"]
pub mod resilience;

pub use architecture::redact_connection_url;
pub use environment_shims::{
    parse_boolean, parse_duration, ConfigurationProperties, ConfigurationPropertiesError,
    Environment, EnvironmentBuilder,
};
pub use event::*;
pub use hardware::{
    CachePadded, HardwareProfile, RuntimeTuningPlan, WorkloadKind, CACHE_LINE_BYTES,
};

#[path = "../../crates/starters/linda-starter-data/src/ai_rag_session_sql.rs"]
pub mod ai_rag_session_sql;
#[path = "../../crates/starters/linda-starter-data/src/analytics_window_sql.rs"]
pub mod analytics_window_sql;
#[path = "../../crates/starters/linda-starter-data/src/audit_sql.rs"]
pub mod audit_sql;
#[path = "../../crates/starters/linda-starter-data/src/avionics_supplychain_oran_sql.rs"]
pub mod avionics_supplychain_oran_sql;
#[path = "../../crates/starters/linda-starter-data/src/bandit_experiment_sql.rs"]
pub mod bandit_experiment_sql;
#[path = "../../crates/starters/linda-starter-data/src/batch_checkpoint_sql.rs"]
pub mod batch_checkpoint_sql;
#[path = "../../crates/starters/linda-starter-data/src/blob_sql.rs"]
pub mod blob_sql;
#[path = "../../crates/starters/linda-starter-data/src/cdc_replication_sql.rs"]
pub mod cdc_replication_sql;
#[path = "../../crates/starters/linda-starter-data/src/columnar_compression_sql.rs"]
pub mod columnar_compression_sql;
#[path = "../../crates/starters/linda-starter-data/src/config_bus_dmn_sql.rs"]
pub mod config_bus_dmn_sql;
#[path = "../../crates/starters/linda-starter-data/src/corfu_log_sql.rs"]
pub mod corfu_log_sql;
#[path = "../../crates/starters/linda-starter-data/src/craq_replica_sql.rs"]
pub mod craq_replica_sql;
#[path = "../../crates/starters/linda-starter-data/src/cursor.rs"]
pub mod cursor;
#[path = "../../crates/starters/linda-starter-data/src/dbeaver.rs"]
pub mod dbeaver;
#[path = "../../crates/starters/linda-starter-data/src/dedup_chunk_sql.rs"]
pub mod dedup_chunk_sql;
#[path = "../../crates/starters/linda-starter-data/src/dialect.rs"]
pub mod dialect;
#[path = "../../crates/starters/linda-starter-data/src/dicom_building_experiment_sql.rs"]
pub mod dicom_building_experiment_sql;
#[path = "../../crates/starters/linda-starter-data/src/durable_inbox_acl_sql.rs"]
pub mod durable_inbox_acl_sql;
#[path = "../../crates/starters/linda-starter-data/src/epaxos_journal_sql.rs"]
pub mod epaxos_journal_sql;
#[path = "../../crates/starters/linda-starter-data/src/erasure_shard_sql.rs"]
pub mod erasure_shard_sql;
#[path = "../../crates/starters/linda-starter-data/src/event_store.rs"]
pub mod event_store;
#[path = "../../crates/starters/linda-starter-data/src/faster_checkpoint_sql.rs"]
pub mod faster_checkpoint_sql;
#[path = "../../crates/starters/linda-starter-data/src/fts_catalog.rs"]
pub mod fts_catalog;
#[path = "../../crates/starters/linda-starter-data/src/geo_spatial_sql.rs"]
pub mod geo_spatial_sql;
#[path = "../../crates/starters/linda-starter-data/src/graph_cte.rs"]
pub mod graph_cte;
#[path = "../../crates/starters/linda-starter-data/src/identity_amqp_hal_sql.rs"]
pub mod identity_amqp_hal_sql;
#[path = "../../crates/starters/linda-starter-data/src/industrial_wallet_aviation_sql.rs"]
pub mod industrial_wallet_aviation_sql;
#[path = "../../crates/starters/linda-starter-data/src/iot_edi_pqc_sql.rs"]
pub mod iot_edi_pqc_sql;
#[path = "../../crates/starters/linda-starter-data/src/job_queue_sql.rs"]
pub mod job_queue_sql;
#[path = "../../crates/starters/linda-starter-data/src/json_doc_sql.rs"]
pub mod json_doc_sql;
#[path = "../../crates/starters/linda-starter-data/src/kms_envelope_sql.rs"]
pub mod kms_envelope_sql;
#[path = "../../crates/starters/linda-starter-data/src/lease_sql.rs"]
pub mod lease_sql;
#[path = "../../crates/starters/linda-starter-data/src/ledger_sql.rs"]
pub mod ledger_sql;
#[path = "../../crates/starters/linda-starter-data/src/materialized_view_sql.rs"]
pub mod materialized_view_sql;
#[path = "../../crates/starters/linda-starter-data/src/media_broadcast_jmap_sql.rs"]
pub mod media_broadcast_jmap_sql;
#[path = "../../crates/starters/linda-starter-data/src/mfa_sql.rs"]
pub mod mfa_sql;
#[path = "../../crates/starters/linda-starter-data/src/migration_engine.rs"]
pub mod migration_engine;
#[path = "../../crates/starters/linda-starter-data/src/modulith_bitemporal_sql.rs"]
pub mod modulith_bitemporal_sql;
#[path = "../../crates/starters/linda-starter-data/src/online_migration_sql.rs"]
pub mod online_migration_sql;
#[path = "../../crates/starters/linda-starter-data/src/outbox.rs"]
pub mod outbox;
#[path = "../../crates/starters/linda-starter-data/src/partition_retention_sql.rs"]
pub mod partition_retention_sql;
#[path = "../../crates/starters/linda-starter-data/src/passkey_sql.rs"]
pub mod passkey_sql;
#[path = "../../crates/starters/linda-starter-data/src/payments_attestation_grid_sql.rs"]
pub mod payments_attestation_grid_sql;
#[path = "../../crates/starters/linda-starter-data/src/pool_config.rs"]
pub mod pool_config;
#[path = "../../crates/starters/linda-starter-data/src/privacy_sql.rs"]
pub mod privacy_sql;
#[path = "../../crates/starters/linda-starter-data/src/query_builder.rs"]
pub mod query_builder;
#[path = "../../crates/starters/linda-starter-data/src/quota_sql.rs"]
pub mod quota_sql;
#[path = "../../crates/starters/linda-starter-data/src/rebac_zanzibar_sql.rs"]
pub mod rebac_zanzibar_sql;
#[path = "../../crates/starters/linda-starter-data/src/relational.rs"]
pub mod relational;
#[path = "../../crates/starters/linda-starter-data/src/robotics_hft_mpc_sql.rs"]
pub mod robotics_hft_mpc_sql;
#[path = "../../crates/starters/linda-starter-data/src/scheduler_lock_oidc_sql.rs"]
pub mod scheduler_lock_oidc_sql;
#[path = "../../crates/starters/linda-starter-data/src/schema_introspect.rs"]
pub mod schema_introspect;
#[path = "../../crates/starters/linda-starter-data/src/sharding_routing_sql.rs"]
pub mod sharding_routing_sql;
#[path = "../../crates/starters/linda-starter-data/src/snapshot_cut_sql.rs"]
pub mod snapshot_cut_sql;
#[path = "../../crates/starters/linda-starter-data/src/soap_fix_discovery_sql.rs"]
pub mod soap_fix_discovery_sql;
#[path = "../../crates/starters/linda-starter-data/src/soft_delete.rs"]
pub mod soft_delete;
#[path = "../../crates/starters/linda-starter-data/src/state_machine_saga_sql.rs"]
pub mod state_machine_saga_sql;
#[path = "../../crates/starters/linda-starter-data/src/stream_offset_sql.rs"]
pub mod stream_offset_sql;
#[path = "../../crates/starters/linda-starter-data/src/telco_spatial_zk_sql.rs"]
pub mod telco_spatial_zk_sql;
#[path = "../../crates/starters/linda-starter-data/src/temporal_history.rs"]
pub mod temporal_history;
#[path = "../../crates/starters/linda-starter-data/src/tenant_isolation.rs"]
pub mod tenant_isolation;
#[path = "../../crates/starters/linda-starter-data/src/threshold_quorum_sql.rs"]
pub mod threshold_quorum_sql;
#[path = "../../crates/starters/linda-starter-data/src/timeseries_rollup_sql.rs"]
pub mod timeseries_rollup_sql;
#[path = "../../crates/starters/linda-starter-data/src/vector_similarity_sql.rs"]
pub mod vector_similarity_sql;
#[path = "../../crates/starters/linda-starter-data/src/xa_two_phase_sql.rs"]
pub mod xa_two_phase_sql;
