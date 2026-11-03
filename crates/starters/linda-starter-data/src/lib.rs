//! Agnostic high-performance database connectivity layer, repository contracts,
//! multi-dialect query builder, CRLF-safe migration engine, DBeaver workspace
//! exporter, and native adapters for SQLite, PostgreSQL, MySQL, MariaDB,
//! Microsoft SQL Server (MSSQL), and Oracle Database.

pub mod ai_rag_session_sql;
pub mod analytics_window_sql;
mod any_database;
pub mod audit_sql;
pub mod aviation_medical_uds_sql;
pub mod avionics_supplychain_oran_sql;
pub mod bandit_experiment_sql;
pub mod batch_checkpoint_sql;
pub mod bft_sandbox_chaos_sql;
pub mod blob_sql;
pub mod cdc_replication_sql;
pub mod columnar_compression_sql;
pub mod config_bus_dmn_sql;
pub mod corfu_log_sql;
pub mod craq_replica_sql;
pub mod cursor;
pub mod dbeaver;
pub mod dedup_chunk_sql;
pub mod dialect;
pub mod dicom_building_experiment_sql;
pub mod durable_inbox_acl_sql;
pub mod epaxos_journal_sql;
pub mod erasure_shard_sql;
pub mod event_store;
pub mod faster_checkpoint_sql;
pub mod fts_catalog;
pub mod fuzz_metamorphic_torture_sql;
pub mod geo_spatial_sql;
pub mod graph_cte;
pub mod identity_amqp_hal_sql;
pub mod industrial_wallet_aviation_sql;
pub mod iot_edi_pqc_sql;
pub mod job_queue_sql;
pub mod json_doc_sql;
pub mod kms_envelope_sql;
pub mod lakehouse_regtech_mls_sql;
pub mod lease_sql;
pub mod ledger_sql;
pub mod materialized_view_sql;
pub mod media_broadcast_jmap_sql;
pub mod mfa_sql;
pub mod migration_engine;
pub mod modulith_bitemporal_sql;
pub mod netsec_cxl_dora_sql;
pub mod nuclear_seismic_uwb_sql;
pub mod online_migration_sql;
pub mod outbox;
pub mod partition_retention_sql;
pub mod passkey_sql;
pub mod payments_attestation_grid_sql;
pub mod pool_config;
pub mod privacy_sql;
pub mod query_builder;
pub mod quic_lineage_gnss_sql;
pub mod quota_sql;
pub mod rail_quantum_otn_sql;
pub mod rebac_zanzibar_sql;
pub mod relational;
mod repository;
pub mod resilience_fault_injection_sql;
pub mod robotics_hft_mpc_sql;
pub mod scada_genomics_dnssec_sql;
pub mod scheduler_lock_oidc_sql;
pub mod schema_introspect;
pub mod sharding_routing_sql;
pub mod snapshot_cut_sql;
pub mod soap_fix_discovery_sql;
pub mod soft_delete;
mod sqlx_relational;
pub mod state_machine_saga_sql;
pub mod stream_offset_sql;
pub mod telco_spatial_zk_sql;
pub mod temporal_history;
pub mod tenant_isolation;
pub mod threshold_quorum_sql;
pub mod timeseries_rollup_sql;
pub mod vector_similarity_sql;
pub mod webrtc_bmc_fab_sql;
pub mod xa_two_phase_sql;

pub use ai_rag_session_sql::{
    AiSessionAndConfigSqlCatalog, PersistedSessionRow, DEFAULT_DISTRIBUTED_SESSIONS_TABLE,
};
pub use analytics_window_sql::{WindowAnalyticsSqlCatalog, MAX_ANALYTICS_WINDOW_PRECEDING};
pub use any_database::{AnyDatabase, AnyDatabaseError};
pub use audit_sql::{AuditChainSqlCatalog, DEFAULT_AUDIT_CHAIN_TABLE};
pub use aviation_medical_uds_sql::{
    AviationAdsbMedicalIec60601AndUdsDoipSqlCatalog, PersistedAdsbTcasRvsmRow,
    PersistedMedicalIec60601AidRow, PersistedUdsDoipXcpRow,
    DEFAULT_ADSB_TCAS_RVSM_SURVEILLANCE_TABLE, DEFAULT_MEDICAL_IEC60601_AID_SAFETY_TABLE,
    DEFAULT_UDS_DOIP_XCP_SESSIONS_TABLE,
};
pub mod security_scale_audit_sql;
pub mod space_subsea_logistics_sql;
pub use avionics_supplychain_oran_sql::{
    AvionicsSupplyChainAndOranSqlCatalog, PersistedCanFdCcsdsRow, PersistedPfcpOranSessionRow,
    PersistedSlsaRekorRow, DEFAULT_CANFD_CCSDS_TELEMETRY_TABLE, DEFAULT_PFCP_ORAN_SESSIONS_TABLE,
    DEFAULT_SLSA_REKOR_PROVENANCE_TABLE,
};
pub use bandit_experiment_sql::{
    BanditArmPosteriorRecord, BanditArmSqlCatalog, DEFAULT_BANDIT_ARMS_TABLE,
};
pub use batch_checkpoint_sql::{
    BatchCheckpointSqlCatalog, BatchStepCheckpointRecord, DEFAULT_BATCH_STEP_EXECUTIONS_TABLE,
};
pub use bft_sandbox_chaos_sql::{
    BftQuorumSandboxAuditAndChaosLedgerSqlCatalog, BftSandboxChaosSqlError,
    PersistedBftHotStuffQuorumRow, PersistedSandboxViolationRow, PersistedZipfChaosCampaignRow,
    DEFAULT_BFT_HOTSTUFF_QUORUM_CERTS_TABLE, DEFAULT_SANDBOX_SYSCALL_VIOLATIONS_TABLE,
    DEFAULT_ZIPF_CHAOS_JEPSEN_CAMPAIGNS_TABLE,
};
pub use blob_sql::{BlobMetadataSqlCatalog, DEFAULT_BLOB_OBJECTS_TABLE};
pub use cdc_replication_sql::{CdcReplicationSqlCatalog, DEFAULT_CDC_WATERMARKS_TABLE};
pub use columnar_compression_sql::{
    ColdTierPartitionRecord, ColumnarTierSqlCatalog, DEFAULT_COLUMNAR_TIERS_TABLE,
};
pub use config_bus_dmn_sql::{
    ConfigEpochRsocketAndDmnSqlCatalog, PersistedConfigEpochRow, PersistedDmnAuditRow,
    DEFAULT_CONFIG_EPOCHS_TABLE, DEFAULT_DMN_DECISION_AUDIT_TABLE, DEFAULT_STOMP_ACK_JOURNAL_TABLE,
};
pub use corfu_log_sql::{
    SharedLogEntryRecord, SharedLogSequencerSqlCatalog, DEFAULT_CORFU_SHARED_LOG_TABLE,
};
pub use craq_replica_sql::{
    CraqChainSqlCatalog, CraqVersionSlotRecord, DEFAULT_CRAQ_VERSIONS_TABLE,
};
pub use cursor::{
    build_keyset_select, CursorError, KeysetPage, KeysetPageRequest, SeekCursor, SeekValue, Spec,
    Specification, MAX_KEYSET_LIMIT,
};
pub use dbeaver::{
    render_data_sources_json, render_dbeaver_project_xml, write_dbeaver_workspace,
    DbeaverDataSource, DbeaverError,
};
pub use dedup_chunk_sql::{
    DedupChunkManifestRecord, DedupChunkSqlCatalog, DEFAULT_DEDUP_CHUNKS_TABLE,
};
pub use dialect::{DialectError, SqlDialect};
pub use dicom_building_experiment_sql::{
    DicomBuildingAndExperimentSqlCatalog, PersistedBacnetMatterCommandRow,
    PersistedCupedExperimentExposureRow, PersistedDicomPacsInstanceRow,
    DEFAULT_BACNET_MATTER_COMMANDS_TABLE, DEFAULT_CUPED_EXPERIMENT_EXPOSURES_TABLE,
    DEFAULT_DICOM_PACS_INSTANCES_TABLE,
};
pub use durable_inbox_acl_sql::{
    DurableWorkflowInboxAndAclSqlCatalog, PersistedJournalStepRow, DEFAULT_DURABLE_JOURNAL_TABLE,
    DEFAULT_INBOX_DEDUP_TABLE, DEFAULT_OBJECT_ACL_TABLE,
};
pub use epaxos_journal_sql::{
    EpaxosCommandSlotRecord, EpaxosInstanceSqlCatalog, DEFAULT_EPAXOS_INSTANCES_TABLE,
};
pub use erasure_shard_sql::{
    ErasureShardSqlCatalog, ErasureStripeManifestRecord, DEFAULT_ERASURE_SHARDS_TABLE,
};
pub use event_store::{EventStoreSqlCatalog, DEFAULT_EVENT_STREAM_TABLE, DEFAULT_SNAPSHOT_TABLE};
pub use faster_checkpoint_sql::{
    FasterCheckpointSqlCatalog, FasterCheckpointTokenRecord, DEFAULT_FASTER_CHECKPOINTS_TABLE,
};
pub use fts_catalog::FullTextSearchCatalog;
pub use fuzz_metamorphic_torture_sql::{
    DifferentialFuzzMetamorphicAndEvasionAuditSqlCatalog, FuzzMetamorphicSqlError,
    PersistedDifferentialOracleRow, PersistedFuzzCampaignRunRow, PersistedWafEvasionRegressionRow,
    DEFAULT_DIFFERENTIAL_ORACLE_CHECKS_TABLE, DEFAULT_FUZZ_CAMPAIGN_RUNS_TABLE,
    DEFAULT_WAF_EVASION_REGRESSIONS_TABLE,
};
pub use geo_spatial_sql::{
    GeoBoundingBox, GeoPoint, GeoSpatialSqlCatalog, EARTH_MEAN_RADIUS_METERS,
};
pub use graph_cte::{
    HierarchyGraphSqlCatalog, DEFAULT_HIERARCHY_NODES_TABLE, MAX_RECURSIVE_CTE_DEPTH,
};
pub use identity_amqp_hal_sql::{
    DirectorySamlAndAmqpSqlCatalog, PersistedAmqpConfirmRow, PersistedSamlReplayRow,
    DEFAULT_AMQP_PUBLISHER_CONFIRMS_TABLE, DEFAULT_LDAP_GROUP_CACHE_TABLE,
    DEFAULT_SAML_ASSERTION_REPLAY_TABLE,
};
pub use industrial_wallet_aviation_sql::{
    IndustrialWalletAndAviationSqlCatalog, PersistedEtherCatTsnCycleRow,
    PersistedNdcAisTelemetryRow, PersistedOid4VpAuditRow, DEFAULT_ETHERCAT_TSN_CYCLES_TABLE,
    DEFAULT_NDC_AIS_TELEMETRY_EVENTS_TABLE, DEFAULT_OID4VP_CREDENTIAL_AUDITS_TABLE,
};
pub use iot_edi_pqc_sql::{
    IotEdiAndPqcSqlCatalog, PersistedEdiInterchangeRow, PersistedMqtt5InboxRow, PersistedPqcKeyRow,
    DEFAULT_EDI_INTERCHANGE_LEDGER_TABLE, DEFAULT_MQTT5_SESSION_INBOX_TABLE,
    DEFAULT_PQC_KEY_INVENTORY_TABLE,
};
pub use job_queue_sql::{JobQueueSqlCatalog, DEFAULT_JOB_QUEUE_TABLE};
pub use json_doc_sql::{JsonDocumentSqlCatalog, MAX_JSON_PATH_SEGMENTS};
pub use kms_envelope_sql::{
    EnvelopeKeyVaultSqlCatalog, WrappedDekMetadataRecord, DEFAULT_KMS_ENVELOPES_TABLE,
};
pub use lakehouse_regtech_mls_sql::{
    LakehouseRegtechAndMlsPrivacySqlCatalog, PersistedEmirXbrlReportRow,
    PersistedIcebergSnapshotRow, PersistedMlsGroupEpochRow,
    DEFAULT_EMIR_XBRL_REGULATORY_REPORTS_TABLE, DEFAULT_ICEBERG_V2_SNAPSHOTS_TABLE,
    DEFAULT_MLS_TREEKEM_GROUP_EPOCHS_TABLE,
};
pub use lease_sql::{DistributedLeaseSqlCatalog, DEFAULT_DISTRIBUTED_LEASES_TABLE};
pub use ledger_sql::{DoubleEntryLedgerSqlCatalog, DEFAULT_LEDGER_POSTINGS_TABLE};
pub use materialized_view_sql::{
    MaterializedViewSqlCatalog, ProjectionWatermarkRecord, RefreshConcurrencyMode,
    DEFAULT_PROJECTION_WATERMARKS_TABLE,
};
pub use media_broadcast_jmap_sql::{
    MediaBroadcastAndJmapSqlCatalog, PersistedC2paManifestRow, PersistedJmapChangeRow,
    PersistedScte35SpliceRow, DEFAULT_C2PA_MANIFEST_LEDGERS_TABLE,
    DEFAULT_JMAP_STATE_CHANGES_TABLE, DEFAULT_SCTE35_SPLICE_SCHEDULES_TABLE,
};
pub use mfa_sql::{MfaEnrollmentSqlCatalog, DEFAULT_MFA_CREDENTIALS_TABLE};
pub use migration_engine::{
    fnv1a_64, normalize_line_endings, split_sql_statements, AppliedMigration, ChecksumMismatch,
    MigrationEngineError, MigrationPlan, MigrationScript, MigrationStatusReport,
    DEFAULT_MIGRATION_TABLE,
};
pub use modulith_bitemporal_sql::{
    ModulithAndBitemporalSqlCatalog, PersistedEventPublicationRow,
    DEFAULT_BITEMPORAL_REVISIONS_TABLE, DEFAULT_EVENT_PUBLICATIONS_TABLE,
};
pub use netsec_cxl_dora_sql::{
    NetsecBgpCxlAndDoraOscalSqlCatalog, PersistedCxlNvmeofAllocationRow,
    PersistedDoraOscalIncidentRow, PersistedRpkiVrpRow, DEFAULT_CXL_NVMEOF_TIER_ALLOCATIONS_TABLE,
    DEFAULT_DORA_NIS2_OSCAL_INCIDENTS_TABLE, DEFAULT_RPKI_ROV_VRP_ENTRIES_TABLE,
};
pub use nuclear_seismic_uwb_sql::{
    NuclearEpicsSeismicShmsAndLorawanUwbSqlCatalog, PersistedLorawanUwbApduRow,
    PersistedNuclearRpsDosimetryRow, PersistedSeismicShmsDartRow,
    DEFAULT_LORAWAN_UWB_APDU_SESSIONS_TABLE, DEFAULT_NUCLEAR_RPS_EPICS_DOSIMETRY_TABLE,
    DEFAULT_SEISMIC_SHMS_DART_EVENTS_TABLE,
};
pub use online_migration_sql::{
    BackfillProgressRecord, OnlineMigrationSqlCatalog, DEFAULT_BACKFILL_PROGRESS_TABLE,
};
pub use outbox::{
    IdempotencyOutcome, InMemoryIdempotencyStore, InMemoryOutboxStore, OutboxMessage,
    OutboxSqlCatalog, OutboxStatus,
};
pub use partition_retention_sql::{
    PartitionBoundsSpec, RangePartitionRetentionSqlCatalog, DEFAULT_PARTITION_LEDGER_TABLE,
};
pub use passkey_sql::{PasskeySqlCatalog, DEFAULT_PASSKEY_CREDENTIALS_TABLE};
pub use payments_attestation_grid_sql::{
    PaymentsAttestationAndGridSqlCatalog, PersistedIso8583StanRow, PersistedOcppTransactionRow,
    PersistedTeeAttestationRow, DEFAULT_ISO8583_STAN_LEDGER_TABLE,
    DEFAULT_OCPP_CHARGING_TRANSACTIONS_TABLE, DEFAULT_TEE_ATTESTATION_LEDGER_TABLE,
};
pub use pool_config::{DatabasePoolConfig, PoolLeaseGuard, PoolMetricsSnapshot, PoolTelemetry};
pub use privacy_sql::{PrivacyConsentSqlCatalog, DEFAULT_PRIVACY_CONSENTS_TABLE};
pub use query_builder::{
    BuiltQuery, DeleteBuilder, InsertBuilder, QueryBuildError, QueryBuilder, SelectBuilder,
    SortDirection, SqlValue, UpdateBuilder, UpsertBuilder,
};
pub use quic_lineage_gnss_sql::{
    PersistedOpenLineageWapRow, PersistedQuicWebTransportRow, PersistedRtcm3RaimEpochRow,
    QuicWebTransportLineageAndGnssSqlCatalog, DEFAULT_OPENLINEAGE_WAP_CONTRACTS_TABLE,
    DEFAULT_QUIC_WEBTRANSPORT_SESSIONS_TABLE, DEFAULT_RTCM3_RAIM_GNSS_EPOCHS_TABLE,
};
pub use quota_sql::{TenantQuotaSqlCatalog, DEFAULT_TENANT_QUOTAS_TABLE};
pub use rail_quantum_otn_sql::{
    PersistedOpticalOtnDwdmRow, PersistedQuantumQkdQecRow, PersistedRailEtcsCbtcRow,
    RailEtcsQuantumQkdAndOpticalOtnSqlCatalog, DEFAULT_OPTICAL_OTN_DWDM_CHANNELS_TABLE,
    DEFAULT_QUANTUM_QKD_QEC_SESSIONS_TABLE, DEFAULT_RAIL_ETCS_CBTC_MA_EVENTS_TABLE,
};
pub use rebac_zanzibar_sql::{
    SqlRelationTupleDraft, ZanzibarRebacSqlCatalog, DEFAULT_REBAC_TUPLES_TABLE,
    MAX_REBAC_SQL_CTE_DEPTH,
};
pub use resilience_fault_injection_sql::{
    CHAOS_FAULT_KIND_LABELS, ChaosResilienceAndXaRecoverySqlCatalog, ChaosResilienceSqlError,
    PersistedChaosCampaignRunRow, PersistedChaosFaultEventRow, PersistedXaInflightRecoveryRow,
    XaRecoveryAction, DEFAULT_CHAOS_CAMPAIGN_RUNS_TABLE, DEFAULT_CHAOS_FAULT_EVENTS_TABLE,
    DEFAULT_XA_INFLIGHT_RECOVERY_TABLE,
};
pub use relational::{
    RecordingWireDriver, RelationalColumn, RelationalDecodeError, RelationalPlanner,
    RelationalRecordContract, RelationalRow, SqlColumnKind, SyncSqlWireDriver,
};
pub use repository::{
    Entity, InMemoryRepository, Page, PageRequest, PageRequestError, Repository, RepositoryError,
    RepositoryHandle,
};
pub use robotics_hft_mpc_sql::{
    PersistedDdsRtpsQosRow, PersistedMpcPsiCohortRow, PersistedSbeLobExecutionRow,
    RoboticsHftAndMpcPrivacySqlCatalog, DEFAULT_DDS_RTPS_QOS_EVENTS_TABLE,
    DEFAULT_MPC_PSI_COHORT_AUDITS_TABLE, DEFAULT_SBE_LOB_EXECUTIONS_TABLE,
};
pub use scada_genomics_dnssec_sql::{
    PersistedDnssecDaneCtRow, PersistedGenomicsVcfCrisprRow, PersistedScadaDnp3PmuRow,
    ScadaDnp3GenomicsAndDnssecDaneSqlCatalog, DEFAULT_DNSSEC_DANE_CT_AUDITS_TABLE,
    DEFAULT_GENOMICS_VCF_CRISPR_CALLS_TABLE, DEFAULT_SCADA_DNP3_PMU_EVENTS_TABLE,
};
pub use scheduler_lock_oidc_sql::{
    DistributedLockAndOidcJwkSqlCatalog, PersistedFencedLockRow, DEFAULT_GRAPHQL_APQ_TABLE,
    DEFAULT_OIDC_JWK_CACHE_TABLE, DEFAULT_SHEDLOCK_FENCED_TABLE,
};
pub use schema_introspect::SchemaIntrospectionCatalog;
pub use security_scale_audit_sql::{
    PersistedNoisyNeighborAuditRow, PersistedScalabilityBenchmarkRow,
    PersistedSecurityWafPentestRow, SecurityPentestWafAndScalabilityTelemetrySqlCatalog,
    SecurityScaleSqlError, DEFAULT_NOISY_NEIGHBOR_QUOTA_AUDITS_TABLE,
    DEFAULT_SCALABILITY_LOAD_BENCHMARKS_TABLE, DEFAULT_SECURITY_WAF_PENTEST_EVENTS_TABLE,
};
pub use sharding_routing_sql::{
    ReadWriteReplicaPolicy, ReplicaTarget, ShardRoutingSqlCatalog, DEFAULT_SHARD_MAP_TABLE,
    MAX_HASH_PARTITIONS,
};
pub use snapshot_cut_sql::{
    DistributedSnapshotSqlCatalog, GlobalSnapshotCutRecord, DEFAULT_DISTRIBUTED_SNAPSHOTS_TABLE,
};
pub use soap_fix_discovery_sql::{
    PersistedFixJournalRow, PersistedWsseNonceRow, SoapFixAndDiscoverySqlCatalog,
    DEFAULT_FIX_SESSION_JOURNAL_TABLE, DEFAULT_SERVICE_DISCOVERY_LEASES_TABLE,
    DEFAULT_WSSE_NONCE_REPLAY_TABLE,
};
pub use soft_delete::{SoftDeleteCatalog, DEFAULT_DELETED_AT_COLUMN};
pub use space_subsea_logistics_sql::{
    PersistedDtnBpv7ConjunctionRow, PersistedGs1Vda5050ColdChainRow, PersistedSubseaBopPipelineRow,
    SpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainSqlCatalog,
    DEFAULT_DTN_BPV7_CCSDS_CONJUNCTIONS_TABLE, DEFAULT_GS1_EPC_VDA5050_COLDCHAIN_TABLE,
    DEFAULT_SUBSEA_BOP_PIPELINE_CATHODIC_TABLE,
};
#[cfg(any(feature = "mysql", feature = "mariadb"))]
pub use sqlx_relational::MySqlRelationalRepository;
#[cfg(feature = "postgres")]
pub use sqlx_relational::PostgresRelationalRepository;
pub use sqlx_relational::{AsyncSqlWireDriver, WireRelationalRepository};
pub use state_machine_saga_sql::{
    StateMachineInstanceRecord, StateMachineInstanceSqlCatalog,
    DEFAULT_STATE_MACHINE_INSTANCES_TABLE,
};
pub use stream_offset_sql::{
    StreamConsumerOffsetSqlCatalog, StreamPartitionCheckpoint, DEFAULT_STREAM_OFFSETS_TABLE,
};
pub use telco_spatial_zk_sql::{
    Persisted5gSliceSessionRow, PersistedSpatialGeofenceRow, PersistedZkNullifierRow,
    Telco5gSpatialAndZkLedgerSqlCatalog, DEFAULT_5G_SNSSAI_SLICE_SESSIONS_TABLE,
    DEFAULT_SPATIAL_HILBERT_GEOFENCES_TABLE, DEFAULT_ZK_CONFIDENTIAL_NULLIFIERS_TABLE,
};
pub use temporal_history::{TemporalHistoryCatalog, DEFAULT_ENTITY_HISTORY_TABLE};
pub use tenant_isolation::{
    TenantIsolationCatalog, TenantIsolationError, ValidatedTenantId, DEFAULT_TENANT_COLUMN,
};
pub use threshold_quorum_sql::{
    CustodianKeyShareRecord, ThresholdCustodianSqlCatalog, DEFAULT_THRESHOLD_SHARES_TABLE,
};
pub use timeseries_rollup_sql::{
    TimeSeriesPointDraft, TimeSeriesRollupSqlCatalog, DEFAULT_TIMESERIES_POINTS_TABLE,
    DEFAULT_TIMESERIES_ROLLUP_TABLE, MAX_BULK_INSERT_POINTS,
};
pub use vector_similarity_sql::{
    EmbeddingVector, VectorSimilaritySqlCatalog, MAX_EMBEDDING_DIMENSIONS,
};
pub use webrtc_bmc_fab_sql::{
    PersistedRedfishSpdmCduRow, PersistedSecsGemWaferSpcRow, PersistedWebRtcIceTurnRow,
    WebRtcRedfishBmcAndSecsGemFabSqlCatalog, DEFAULT_REDFISH_SPDM_CDU_TELEMETRY_TABLE,
    DEFAULT_SECS_GEM_WAFER_SPC_LOTS_TABLE, DEFAULT_WEBRTC_ICE_TURN_SESSIONS_TABLE,
};
pub use xa_two_phase_sql::{
    XaBranchState, XaGlobalTransactionRecord, XaTwoPhaseSqlCatalog, DEFAULT_XA_COORDINATOR_TABLE,
};

#[cfg(any(
    feature = "sqlite",
    feature = "postgres",
    feature = "mysql",
    feature = "mariadb"
))]
mod sqlx_error;

#[cfg(any(
    feature = "sqlite",
    feature = "postgres",
    feature = "mysql",
    feature = "mariadb"
))]
pub use sqlx_error::SqlxError;

#[cfg(any(feature = "postgres", feature = "mysql", feature = "mariadb"))]
mod sqlx_json_repository;

#[cfg(any(feature = "postgres", feature = "mysql", feature = "mariadb"))]
pub use sqlx_json_repository::SqlxJsonRepositoryError;

#[cfg(any(
    feature = "sqlite",
    feature = "postgres",
    feature = "mysql",
    feature = "mariadb"
))]
pub use sqlx;

#[cfg(feature = "sqlite")]
mod sqlx_support;

#[cfg(feature = "sqlite")]
pub use sqlx_support::SqliteDatabase;

#[cfg(feature = "sqlite")]
pub use sqlx::sqlite::SqliteRow;

#[cfg(feature = "sqlite")]
pub use sqlx::Row as SqliteRowExt;

#[cfg(feature = "sqlite")]
mod sqlite_repository;

#[cfg(feature = "sqlite")]
pub use sqlite_repository::{SqliteJsonRepository, SqliteRepositoryError};

#[cfg(feature = "sqlite")]
mod sqlite_relational;

#[cfg(feature = "sqlite")]
pub use sqlite_relational::{SqliteRecord, SqliteRepository, SqliteValue};

#[cfg(feature = "postgres")]
mod postgres_support;

#[cfg(feature = "postgres")]
pub use postgres_support::PostgresDatabase;

#[cfg(feature = "postgres")]
mod postgres_json_repository;

#[cfg(feature = "postgres")]
pub use postgres_json_repository::PostgresJsonRepository;

#[cfg(feature = "postgres")]
pub use sqlx::postgres::PgRow as PostgresRow;

#[cfg(feature = "mysql")]
mod mysql_support;

#[cfg(feature = "mysql")]
pub use mysql_support::MySqlDatabase;

#[cfg(feature = "mysql")]
mod mysql_json_repository;

#[cfg(feature = "mysql")]
pub use mysql_json_repository::MySqlJsonRepository;

#[cfg(any(feature = "mysql", feature = "mariadb"))]
pub use sqlx::mysql::MySqlRow;

#[cfg(feature = "mariadb")]
mod mariadb_support;

#[cfg(feature = "mariadb")]
pub use mariadb_support::{normalize_mariadb_wire_url, MariaDbDatabase, MariaDbJsonRepository};

#[cfg(feature = "mssql")]
mod mssql_support;

#[cfg(feature = "mssql")]
pub use mssql_support::{
    build_tds_prelogin_packet, probe_tds_endpoint, verify_tds_prelogin_response, MssqlBackend,
    MssqlConnectionConfig, MssqlDatabase, MssqlDriverError, MssqlJsonRepository, MssqlTransaction,
};

#[cfg(feature = "oracle")]
mod oracle_support;

#[cfg(feature = "oracle")]
pub use oracle_support::{
    build_tns_connect_packet, probe_tns_listener, verify_tns_listener_packet, OracleBackend,
    OracleConnectionConfig, OracleDatabase, OracleDriverError, OracleJsonRepository,
    OracleTransaction,
};
