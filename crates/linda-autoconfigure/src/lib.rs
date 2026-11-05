//! Runtime conditional configuration helpers.
//!
//! Every [`configure_if`] evaluation is recorded on the context, so
//! `ApplicationContext::conditions()` and `/actuator/conditions` can explain why a
//! piece of configuration was applied or skipped.
//!
//! ```
//! use linda_autoconfigure::{configure_if_named, PropertyCondition};
//! # use linda_core::{ApplicationContext, ContextError, EnvironmentBuilder};
//! # fn configure(context: &ApplicationContext) -> Result<(), ContextError> {
//! configure_if_named(
//!     "cache",
//!     &PropertyCondition::equals("cache.enabled", "true"),
//!     context,
//!     |context| {
//!         context.register(String::from("cache"))?;
//!         Ok(())
//!     },
//! )?;
//!
//! let report = context.conditions();
//! assert_eq!(report.entries()[0].name, "cache");
//! # Ok(())
//! # }
//! # let context = ApplicationContext::new(EnvironmentBuilder::new().build());
//! # configure(&context).expect("configuration");
//! ```

use linda_core::{
    parse_boolean, parse_size, AbacPolicyEngine, AbacRule, AdaptiveConcurrencyLimiter,
    AdaptiveConcurrencyPolicy, AdditiveHomomorphicTallyEngine, AmqpQuorumBroker,
    Api1130PipelineMassBalanceAndNpwLeakLocator, ApplicationContext, ArrowIpcRecordBatchCodec,
    AsamXcp15CalibrationMemoryFirewallAndDaqGuard, AtomicEpochConfigBus, AttributeCondition,
    AutosarSecOcCanFdVerifier, BackpressureOverflowStrategy, BacnetIpPriorityArrayEngine,
    BatcherConfig, Bb84QkdSiftingAndQberPrivacyAmplifier, BbrPacingController,
    Bgp4BestPathAndFlapDampener, BitemporalLedger, BitstringStatusListRevocationRegistry,
    Bm25InvertedIndex, BoundedCorrelationAggregator, BoundedMpmcRing, BoundedSessionVault,
    BridgeModalFrequencyDegradationTracker, BwTreeMappingEngine, C2paClaimManifestVerifier,
    CacheManager, CacheProperties, CalvinSequencer, CamaraQodSessionManager,
    CbtcSafeBrakingAndVitalInterlockingEngine, Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine,
    CcsdsAos132TransferFrameVirtualChannelGuard, CcsdsSpacePacketTelemetryEngine,
    ChainReplicationTopology, ChunkBatchEngine, CipherPropertyResolver,
    ClosedLoopInsulinAidIobHypoglycemiaGuard, CoapExchangeDeduplicator, CompiledApiGateway,
    ConcurrentArtIndex, ConcurrentCuckooTable, ConcurrentMaglevRouter, ConcurrentMasstreeIndex,
    ConcurrentTDigest, ConditionEntry, ConfidentialNullifierRegistry, ConfigurationPropertiesError,
    ConsistentHashRing, ContainerBitmap, CorfuSharedLogEngine, CountMinSketch,
    CreditFlowController, CrisprCas9SpacerOffTargetGuard, CryptoAgilityPolicyGate,
    CtRfc6962SctDiversityPolicyEngine, CuckooFilter, CurrencyCode, CvssV40VectorScorer,
    Cxl3TieredMemoryPlanner, DaneTlsaRfc6698AndCaaGuard, DataQualitySlaCircuitBreaker,
    DdSketchQuantile, DdsQosHistoryAndDeadlineEngine, DdsQosProfile, DdsSecurityPermissionsGuard,
    DeadlineBudget, DeficitRoundRobinScheduler, DeterministicL3OrderBook,
    Diameter3gppRoRfSessionEngine, DicomExplicitVrCodec, DicomWebStowWadoMultipartEngine,
    DidKeyAndWebResolver, DiscoveryRegistryPolicy, DmnDecisionTable, DmnHitPolicy,
    DmtfRedfishAndSpdmHardwareGuard, Dnp3SecureAuthV5OutstationGuard, DnsWireCodecAndDnssecKeyTag,
    DoipIso13400HeaderAndRoutingActivationCodec, DoraAndNis2IncidentEngine, DpopValidationPolicy,
    DpopVerifier, DukptCounterGuard, DurableExecutionJournal, EmirRefitUtiAndMifirGate,
    EnvelopeKmsVault, Environment, EpaxosReplicaEngine, EpicsPvAccessWireGuard,
    EtcsEuroradioSubset037SafetyLayer, EtherCatLrWDatagramCodec, EurobaliseTelegramScramblingGuard,
    FastCdcChunker, FasterHybridLogEngine, FaultTolerantChunkPolicy, FeatureFlagError,
    FeatureFlagRegistry, FencedTaskLockManager, FileSinkOptions, FiraIeee802154zUwbStsRangingGuard,
    FixSessionEngine, FrtbMarketAndSaCcrRiskEngine, FsmRuntimeLimits, GeoFederationRouter,
    Gs1Sgtin96EpcGen2v2SingulationGuard, HalResourceAssembler, HardwareProfile, HashedTimingWheel,
    HierarchicalShaperPort, HierarchicalTokenBucket, HilbertSpatialIndexEngine,
    HipaaSafeHarborDeIdentifier, HnswIndex, HotStuffThreeChainBftEngine, HsmsSemiE37AndSecs2Codec,
    HtbClassSpec, Http3WebTransportMultiplexer, HttpEdgeWafAndRequestSmugglingGuard,
    HybridLogicalClock, IataOneOrderAndTypeBEngine, IbltSketch, IceRfc8445ConnectivityEngine,
    IcebergV2SnapshotCatalog, Icrp103AlaraDosimetrySievertLedger,
    Iec60601DrugLibraryDoseErrorReductionGuard, Iec61513TwoOutOfFourReactorTripVoter,
    Iec61850GooseProtectionRelay, Ieee1588PtpBoundaryServo, Ieee8021QbvTsnTasSchedule,
    IeeeC37118SynchrophasorPmuEngine, ImuOdometryDeadReckoningFuser, InMemoryAuditLedger,
    InMemoryBlobStore, InMemoryDoubleEntryLedger, InMemoryJobQueue, InMemoryPasskeyRegistry,
    InMemoryPrivacyRegistry, InMemoryTenantQuotaEngine, InTotoSlsaProvenanceGate,
    IpfixRfc7011FlowCodec, Ipmi20lanPlusRmcpSessionFramer, Ipv4Cidr, Iso11783IsobusTelemetryCodec,
    Iso13628SubseaBopEdsAndDeadmanShearRamEngine, Iso20022SettlementValidator,
    Iso7816SmartcardApduSecureChannel, Iso8583BitmapMessageCodec, Itch50Ouch50Gateway,
    ItuG6941FlexGridSpectrumAndOsnrPlanner, ItuG709Otu4FrameAndBip8FecMonitor,
    ItuR1371AisNmeaCodec, JobTiming, JumbfSuperBoxCodec, JwkKeySetCache, KllQuantileSketch,
    KnxNetIpGroupTelegramCodec, LdapSafeQueryBuilder, LiquidCoolingCduAndPueGovernor,
    LocalityAwareDiscoveryRegistry, LogRegistry, LoggingError, LorawanTs001FrameMicAndAdrEngine,
    LsmMergePolicy, LungProtectiveMechanicalVentilatorGuard, MatterFabricAclAndWindowGuard,
    MerkleAntiEntropyTree, MetricSettings, MetricsRegistry, MlsRfc9420TreeKemGroup,
    ModbusTcpExceptionFirewall, ModeS1090EsAdsbCrc24ParityAndCprGuard, ModuleBoundaryGraph,
    MonkeyLsmBudgetPlanner, Mqtt5SharedSubscriptionBroker, MtlsTrustVerifier, MvccMemTable,
    NaceSp0169CathodicProtectionPolarizationGuard, Nas5gsCountSecurityEngine,
    NistOscal112AssessmentVerifier, NoaaDartBprTsunamiWaveletDetector, NvmeOverFabricsTcpFramer,
    ObjectAclEngine, Ocpp201SmartChargingController, OdcsV3DataContractValidator,
    OgcWkbAndRfc7946SpatialCodec, Oid4VpPresentationVerifier, OidcMultiIssuerVerifier,
    OpcUaMonitoredItemFilter, OpenFeatureContextEvaluator, OpenLineageV2GraphTracker,
    OpenQasm3TimingAndDecoherenceVerifier, OprfPrivateSetIntersectionEngine,
    OranE2SmKpmIndicationGuard, P2cPeakEwmaBalancer, ParquetRowGroupPruner,
    PartitionedStreamBroker, PedersenConfidentialBalanceEngine, PersistedQueryVault,
    PfcpN4UpfSessionEngine, PharmaceuticalColdChainMktAndExcursionGuard,
    PhasedParallelStartupPlanner, PidAutoscalerConfig, PolicyEffect, PredicateDslLimits,
    PredictivePidAutoscaler, PresignedBlobSigner, PrivacyBudgetAccountant, ProfinetRtIocrWatchdog,
    PromptInjectionFirewall, QpackRfc9204DynamicTableCodec, QueryComplexityFirewall,
    QuicV1VarIntAndHeaderCodec, QuotaLimitSpec, QuotaMetric, RaftNodeEngine,
    RaimFaultDetectionAndExclusion, ReciprocalRankFusion, ReedSolomonCodec,
    RekorMerkleInclusionVerifier, Rfc3161QualifiedTimestampVerifier, Rfc5228SieveMailFilterVm,
    Rfc5545ICalRruleAndFreeBusyEngine, Rfc8620JmapDeltaSyncEngine,
    Rfc9171Bpv7BundlePrimaryAndHopBlockEngine, Rfc9458ObliviousHttpRelayGuard,
    Rfc9576PrivacyPassRedemptionVerifier, RingOverflowStrategy, RistMainProfileArqBuffer,
    RoceV2QueuePairEngine, RpkiRovPrefixTable, RsocketStreamMultiplexer, Rtcm3RtkFrameCodec,
    RuntimeTuningPlan, RvsmFlightLevelAltimetryAndWakeTurbulenceGuard,
    SamCigarAndPhredQualityEngine, Saml2AssertionVerifier, SbaNrfSliceAdmissionEngine,
    ScalableBloomFilter, SchemaCompatibilityGate, Scte35SpliceInfoSectionCodec,
    SeismicPWaveStaLtaAndPgaIntensityEngine, SelectiveDisclosureSdJwtBbsEngine,
    SemanticSentenceChunker, SemiE30GemControlStateMachine, SessionConcurrencyPolicy,
    ShamirThresholdVault, ShardNode, ShardedS3FifoCache, ShardedSieveCache, SingleFlightGroup,
    SlabObjectPool, SloSpec, SloTracker, SmartOnFhirScopeAuthorizer, Smpte211021VrxBufferModel,
    SnapshotCutCoordinator, SnowflakeGenerator, SnssaiSliceId, SoapWsSecurityPolicy,
    SoapWsSecurityVerifier, SomeIpServiceDiscoveryEngine, SpnegoTicketValidator,
    SrmAndCupedExperimentAnalyzer, SrtpReplayWindowAndSctpDataChannel, SsiConflictManager,
    StompTopicBroker, StunTurnRfc8489Codec, SuccinctRangeFilter,
    SurfaceCodeSyndromeAndLogicalErrorGuard, SwimGossipEngine, SyncEEsmcG8264ClockSelector,
    TailLatencyHedger, TapirCoordinatorEngine, TcasIiResolutionAdvisoryTauEngine,
    TeeAttestationQuoteVerifier, TenantTierPlan, ThetaSketch, ThompsonBetaRouter,
    TokenCostBudgetLedger, Tracer, TransactionalEventPublicationRegistry,
    TransactionalInboxDeduplicator, TransitKeyRing, TsnGateControlEntry,
    UdsIso14229SecurityAccessAndFlashSessionEngine, Vcf43VariantNormalizerAndHardyWeinberg,
    Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine, VersionedConfigLedger, WTinyLfuCache,
    WaferMapAndSpcRunRulesEngine, WalGroupCommitBuffer, WebAuthnRpPolicy, WebhookError,
    WebhookVerifier, WorkloadKind, WriteBatcher, XbrlCalculationLinkbaseVerifier, XorFilter8,
    ZanzibarRebacEngine, ARROW_DEFAULT_BUFFER_ALIGNMENT, DEFAULT_BOUNDED_LOAD_BPS,
    DEFAULT_INBOX_CAPACITY, DEFAULT_MAGLEV_PRIME_M, DEFAULT_MAX_BITEMPORAL_REVISIONS,
    DEFAULT_MAX_BLOB_OBJECT_BYTES, DEFAULT_MAX_DELIVERY_ATTEMPTS, DEFAULT_MAX_DLQ_RETENTION,
    DEFAULT_MAX_EVENT_PUBLICATIONS, DEFAULT_MAX_GATEWAY_ROUTES, DEFAULT_MAX_HLC_DRIFT_MS,
    DEFAULT_MAX_JOURNAL_STEPS, DEFAULT_PRIVACY_RETENTION_DAYS,
    DEFAULT_PUBLICATION_STALL_TIMEOUT_SECS, DEFAULT_SOFT_WARN_BPS, DEFAULT_SRM_CRITICAL_MILLI_CHI2,
    DEFAULT_STREAM_PARTITIONS, DEFAULT_VNODES_PER_WEIGHT, DEFAULT_WEBAUTHN_CHALLENGE_TTL_SECS,
    DUKPT_MAX_COUNTER, ITU_G8275_MAX_PHASE_ERROR_NS, MAX_TRACKED_TASK_LOCKS,
    MIN_WEBHOOK_SECRET_BYTES, QUOTA_BPS_SCALE, TSN_GATE_MASK_TC7_ISOCHRONOUS,
};
use std::any::type_name;
use std::marker::PhantomData;
use std::path::PathBuf;
use std::sync::Arc;

/// A condition evaluated against the active application context.
pub trait Condition {
    /// Returns whether the associated configuration should be applied.
    fn matches(&self, context: &ApplicationContext) -> bool;

    /// Human-readable requirement, e.g. ``property `x` equals `true` ``.
    ///
    /// `/actuator/conditions` reports it next to the outcome; the default names
    /// the condition type, so custom conditions stay usable without overriding it.
    fn description(&self) -> String
    where
        Self: Sized,
    {
        condition_type_name::<Self>()
    }

    /// Observed state that decided [`Condition::matches`], when the condition can
    /// explain itself.
    fn observation(&self, context: &ApplicationContext) -> Option<String>
    where
        Self: Sized,
    {
        let _ = context;
        None
    }
}

/// Short, stable label for a condition type, used when it does not describe itself.
fn condition_type_name<C>() -> String {
    let full = type_name::<C>();
    let short = full.rsplit("::").next().unwrap_or(full);
    // Generic conditions read better without their bracketed parameters.
    short.split('<').next().unwrap_or(short).to_owned()
}

/// Renders profile requirements and observations exactly like the context does,
/// so a `ProfileCondition` entry reads like a profile-gated bean entry.
fn profile_requirement(profiles: &[String]) -> String {
    let expressions = profiles.iter().map(String::as_str).collect::<Vec<_>>();
    linda_core::describe_profiles(&expressions)
}

/// Matches a property against an exact value.
#[derive(Debug, Clone)]
pub struct PropertyCondition {
    name: String,
    expected: Option<String>,
    match_if_missing: bool,
}

impl PropertyCondition {
    /// Creates a property condition that matches one exact string value.
    pub fn equals(name: impl Into<String>, expected: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            expected: Some(expected.into()),
            match_if_missing: false,
        }
    }

    /// Creates a condition that matches when the property is present.
    pub fn present(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            expected: None,
            match_if_missing: false,
        }
    }

    /// Configures the condition's result when the property is absent.
    pub fn match_if_missing(mut self, match_if_missing: bool) -> Self {
        self.match_if_missing = match_if_missing;
        self
    }

    /// Evaluates this condition directly against an environment.
    pub fn matches_environment(&self, environment: &Environment) -> bool {
        match environment.get(&self.name) {
            Some(value) => match self.expected.as_ref() {
                Some(expected) => value == expected.as_str(),
                None => true,
            },
            None => self.match_if_missing,
        }
    }
}

impl Condition for PropertyCondition {
    fn matches(&self, context: &ApplicationContext) -> bool {
        self.matches_environment(&context.environment())
    }

    fn description(&self) -> String {
        match self.expected.as_ref() {
            Some(expected) => format!("property `{}` equals `{expected}`", self.name),
            None => format!("property `{}` is set", self.name),
        }
    }

    fn observation(&self, context: &ApplicationContext) -> Option<String> {
        let observed = match context.environment().get(&self.name) {
            Some(value) => format!("property `{}` is `{value}`", self.name),
            None if self.match_if_missing => {
                format!("property `{}` is not set, which matches", self.name)
            }
            None => format!("property `{}` is not set", self.name),
        };
        Some(observed)
    }
}

/// Matches when a secret property is present and non-empty while strictly redacting
/// its value (`[REDACTED]`) from `/actuator/conditions` observations.
#[derive(Debug, Clone)]
pub struct SecretPresentCondition {
    name: String,
}

impl SecretPresentCondition {
    /// Creates a redacted presence condition for `name` (e.g. `linda.webhook.secret`).
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// Property key inspected by this condition.
    pub fn property_name(&self) -> &str {
        &self.name
    }
}

impl Condition for SecretPresentCondition {
    fn matches(&self, context: &ApplicationContext) -> bool {
        context
            .environment()
            .get(&self.name)
            .is_some_and(|val| !val.trim().is_empty())
    }

    fn description(&self) -> String {
        format!("secret property `{}` is configured", self.name)
    }

    fn observation(&self, context: &ApplicationContext) -> Option<String> {
        let observed = match context.environment().get(&self.name) {
            Some(v) if !v.trim().is_empty() => {
                format!("secret property `{}` is set ([REDACTED])", self.name)
            }
            _ => format!("secret property `{}` is not set", self.name),
        };
        Some(observed)
    }
}

/// Matches when the active profiles satisfy the configured expressions.
///
/// `any` mirrors Spring's `@Profile({"a", "b"})` (OR), `all` requires every
/// expression, and `not` is shorthand for a single negated profile. Expressions
/// follow [`Environment::has_profile`]: `"dev"`, `"!prod"`, or `"default"`.
#[derive(Debug, Clone)]
pub struct ProfileCondition {
    profiles: Vec<String>,
    match_all: bool,
}

impl ProfileCondition {
    /// Matches when **any** expression matches.
    pub fn any(profiles: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            profiles: profiles.into_iter().map(Into::into).collect(),
            match_all: false,
        }
    }

    /// Matches when **every** expression matches.
    pub fn all(profiles: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            profiles: profiles.into_iter().map(Into::into).collect(),
            match_all: true,
        }
    }

    /// Matches when `profile` is not active.
    pub fn not(profile: impl Into<String>) -> Self {
        Self::any([format!("!{}", profile.into())])
    }

    /// The configured expressions, in declaration order.
    pub fn profiles(&self) -> &[String] {
        &self.profiles
    }

    /// Whether every expression must hold instead of any of them.
    pub fn requires_all(&self) -> bool {
        self.match_all
    }

    /// Evaluates this condition directly against an environment.
    pub fn matches_environment(&self, environment: &Environment) -> bool {
        let expressions = self.profiles.iter().map(String::as_str).collect::<Vec<_>>();
        if self.match_all {
            environment.matches_all_profiles(&expressions)
        } else {
            environment.matches_any_profile(&expressions)
        }
    }
}

impl Condition for ProfileCondition {
    fn matches(&self, context: &ApplicationContext) -> bool {
        self.matches_environment(&context.environment())
    }

    fn description(&self) -> String {
        // `all` spells out the conjunction; `any` is the shape the context uses
        // for profile-gated registrations, so both agree by default.
        let requirement = profile_requirement(&self.profiles);
        if self.match_all {
            requirement.replace("profile any(", "profile all(")
        } else {
            requirement
        }
    }

    fn observation(&self, context: &ApplicationContext) -> Option<String> {
        Some(linda_core::observe_active_profiles(&context.environment()))
    }
}

/// Matches when a component of type `T` is not yet registered.
#[derive(Debug, Clone, Copy, Default)]
pub struct MissingComponentCondition<T>(PhantomData<fn() -> T>);

impl<T> MissingComponentCondition<T> {
    /// Creates a missing-component condition.
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> Condition for MissingComponentCondition<T>
where
    T: Send + Sync + 'static,
{
    fn matches(&self, context: &ApplicationContext) -> bool {
        !context.contains::<T>()
    }

    fn description(&self) -> String {
        format!("missing component `{}`", type_name::<T>())
    }

    fn observation(&self, context: &ApplicationContext) -> Option<String> {
        Some(if context.contains::<T>() {
            format!("component `{}` is already registered", type_name::<T>())
        } else {
            format!("component `{}` is not registered", type_name::<T>())
        })
    }
}

/// Object-safe view of a condition, used to report heterogeneous condition lists.
///
/// Every [`Condition`] implements it through a blanket implementation, so an
/// auto-configuration can return its requirements as `Box<dyn DescribedCondition>`
/// and the framework can still describe and explain them.
pub trait DescribedCondition: Send + Sync {
    /// Returns whether the requirement holds.
    ///
    /// Named differently from [`Condition::matches`] on purpose: a concrete
    /// condition implements both traits, so sharing the name would make
    /// `condition.matches(&context)` ambiguous at every call site while both
    /// traits are in scope.
    fn evaluate(&self, context: &ApplicationContext) -> bool;

    /// Human-readable requirement, same text as [`Condition::description`].
    fn describe(&self) -> String;

    /// Observed state that decided [`DescribedCondition::evaluate`], when the
    /// condition explains itself.
    fn observe(&self, context: &ApplicationContext) -> Option<String>;
}

impl<C> DescribedCondition for C
where
    C: Condition + Send + Sync,
{
    fn evaluate(&self, context: &ApplicationContext) -> bool {
        Condition::matches(self, context)
    }

    fn describe(&self) -> String {
        Condition::description(self)
    }

    fn observe(&self, context: &ApplicationContext) -> Option<String> {
        Condition::observation(self, context)
    }
}

/// A named auto-configuration that can register defaults into a context.
///
/// Conditions are declared separately from `configure`, so the framework can
/// evaluate them, explain them, and only then run the configuration:
///
/// ```
/// use linda_autoconfigure::{apply, AutoConfiguration, ProfileCondition};
/// use linda_core::{ApplicationContext, ContextError, EnvironmentBuilder};
///
/// struct AuditTrail;
///
/// impl AutoConfiguration for AuditTrail {
///     fn name(&self) -> &'static str {
///         "petclinic.audit-trail"
///     }
///
///     fn conditions(&self) -> Vec<Box<dyn linda_autoconfigure::DescribedCondition>> {
///         vec![Box::new(ProfileCondition::any(["dev"]))]
///     }
///
///     fn configure(&self, context: &ApplicationContext) -> Result<(), ContextError> {
///         context.register(String::from("audit trail"))?;
///         Ok(())
///     }
/// }
///
/// let context = ApplicationContext::new(EnvironmentBuilder::new().profile("dev").build());
/// assert!(apply(&AuditTrail, &context)?);
/// assert!(context.contains::<String>());
/// # Ok::<(), ContextError>(())
/// ```
pub trait AutoConfiguration: Send + Sync {
    /// Stable name used in diagnostics and in `/actuator/conditions`.
    fn name(&self) -> &'static str;

    /// Requirements that must all hold for this configuration to apply.
    ///
    /// Returning an empty list makes the configuration unconditional.
    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        Vec::new()
    }

    /// Applies configuration when its conditions are satisfied.
    ///
    /// Called by [`apply`] after the conditions matched, so implementations
    /// usually register beans and nothing else.
    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError>;
}

/// Evaluates an auto-configuration and runs it when every condition holds.
///
/// Each condition is recorded on the context under the configuration's name, so
/// `/actuator/conditions` shows exactly which requirement skipped it. Returns
/// whether the configuration ran; a configuration with no conditions always runs
/// and is recorded as a positive match. The record is written before `configure`
/// runs, so a failing configuration still leaves a trace.
pub fn apply(
    configuration: &dyn AutoConfiguration,
    context: &ApplicationContext,
) -> Result<bool, linda_core::ContextError> {
    let name = configuration.name();
    let conditions = configuration.conditions();
    let mut matched = true;
    for condition in &conditions {
        let holds = condition.evaluate(context);
        let message = condition
            .observe(context)
            .unwrap_or_else(|| condition.describe());
        context
            .conditions()
            .record(name, condition.describe(), holds, message);
        matched &= holds;
    }
    if conditions.is_empty() {
        record_unconditional(name, context);
    }
    if matched {
        configuration.configure(context)?;
    }
    Ok(matched)
}

/// Evaluates a condition and invokes a registration closure only when matched.
///
/// The outcome is recorded on the context as a [`ConditionEntry`] named after the
/// condition type, so `/actuator/conditions` lists it without extra wiring. Use
/// [`configure_if_named`] when the entry should carry the configuration's name.
pub fn configure_if<C, F>(
    condition: &C,
    context: &ApplicationContext,
    configure: F,
) -> Result<bool, linda_core::ContextError>
where
    C: Condition,
    F: FnOnce(&ApplicationContext) -> Result<(), linda_core::ContextError>,
{
    configure_if_named(condition_type_name::<C>(), condition, context, configure)
}

/// [`configure_if`] with an explicit name for the report entry.
///
/// The name is what `/actuator/conditions` groups the evaluation under — an
/// auto-configuration name, a bean name, or any stable label:
///
/// ```no_run
/// # use linda_autoconfigure::{configure_if_named, ProfileCondition};
/// # use linda_core::{ApplicationContext, ContextError};
/// # fn configure(context: &ApplicationContext) -> Result<(), ContextError> {
/// configure_if_named(
///     "petclinic.audit-trail",
///     &ProfileCondition::any(["dev"]),
///     context,
///     |context| {
///         context.register(String::from("audit trail"))?;
///         Ok(())
///     },
/// )?;
/// # Ok(())
/// # }
/// ```
pub fn configure_if_named<C, F>(
    name: impl Into<String>,
    condition: &C,
    context: &ApplicationContext,
    configure: F,
) -> Result<bool, linda_core::ContextError>
where
    C: Condition,
    F: FnOnce(&ApplicationContext) -> Result<(), linda_core::ContextError>,
{
    let matched = Condition::matches(condition, context);
    let message = condition
        .observation(context)
        .unwrap_or_else(|| condition.description());
    context
        .conditions()
        .record(name.into(), condition.description(), matched, message);
    if matched {
        configure(context)?;
    }
    Ok(matched)
}

/// Reports a configuration that has no condition, so it always applies.
///
/// `configure_if` covers conditional configuration; this is the escape hatch for
/// parts of a configuration that are unconditional, and it keeps
/// `/actuator/conditions` honest about what was applied. The entry has no
/// requirement and always counts as a positive match.
pub fn record_unconditional(
    name: impl Into<String>,
    context: &ApplicationContext,
) -> ConditionEntry {
    context.conditions().record_entry(ConditionEntry::new(
        name,
        "",
        true,
        "no condition; always applied",
    ))
}

/// Registers the caches an application gets when it declares none.
///
/// Linda's counterpart of Spring Boot's `CacheAutoConfiguration`. It applies only
/// when no [`CacheManager`] is in the context, so an application that wires its own
/// manager keeps it; otherwise it binds the `[cache]` table (which puts the prefix
/// in `/actuator/configprops`) and registers a manager built from it under
/// [`CacheAutoConfiguration::MANAGER_BEAN_NAME`].
///
/// A `sweep-interval` schedules [`CacheAutoConfiguration::SWEEP_JOB_NAME`], a job
/// that calls [`CacheManager::purge_expired`] so keys nobody looks up stop holding
/// memory; the job is listed by `/actuator/jobs` and counted like any other. An
/// application that scheduled a job with that name keeps its own cadence.
///
/// ```no_run
/// # use linda_autoconfigure::{apply, CacheAutoConfiguration};
/// # use linda_core::{ApplicationContext, CacheManager, EnvironmentBuilder};
/// # fn configure(context: &ApplicationContext) -> Result<(), Box<dyn std::error::Error>> {
/// apply(&CacheAutoConfiguration, context)?;
/// let caches = context.get::<CacheManager>()?;
/// # let _ = caches;
/// # Ok(())
/// # }
/// # let context = ApplicationContext::new(EnvironmentBuilder::new().build());
/// # configure(&context).expect("configuration");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct CacheAutoConfiguration;

impl CacheAutoConfiguration {
    /// Name the manager is registered under when the configuration applies.
    pub const MANAGER_BEAN_NAME: &'static str = "cache_manager";
    /// Name of the scheduled job that drops expired entries.
    pub const SWEEP_JOB_NAME: &'static str = "linda.cache-sweep";
}

impl AutoConfiguration for CacheAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.cache"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(MissingComponentCondition::<CacheManager>::new())]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        // Properties an application bound itself are reused instead of registered
        // twice, so a caller that wants its own table keys can bind them first.
        let properties = if context.contains::<CacheProperties>() {
            context.get::<CacheProperties>()?
        } else {
            context.register_configuration_properties::<CacheProperties>()?
        };
        let manager = Arc::new(CacheManager::from_properties(&properties));
        context.register_named_arc(Self::MANAGER_BEAN_NAME, Arc::clone(&manager), Vec::new())?;
        if let Some(interval) = properties.sweep_interval() {
            let name = Self::SWEEP_JOB_NAME;
            let taken = context
                .scheduler()
                .descriptions()
                .iter()
                .any(|job| job.name == name);
            if !taken {
                context
                    .scheduler()
                    .schedule(name, JobTiming::FixedRate(interval), move || {
                        let manager = Arc::clone(&manager);
                        async move {
                            manager.purge_expired();
                            Ok(())
                        }
                    })?;
            }
        }
        Ok(())
    }
}

/// Applies `logging.level.*` and `logging.file.*`, and registers the registry the
/// macros write through.
///
/// Linda's counterpart of Spring Boot's logging auto-configuration. It applies only
/// when no [`LogRegistry`] is in the context, so an application that installs its
/// own registry — one with a sink, say — keeps it; otherwise the global registry is
/// configured from the environment (which is what `/actuator/loggers` reads and
/// writes at runtime) and registered as a bean, so one registry serves the macros,
/// the actuator, and anything that injects it.
///
/// The properties it reads:
///
/// | Property | Meaning |
/// | --- | --- |
/// | `logging.level` or `logging.level.root` | Default level for every target |
/// | `logging.level.<target>` | Level of one target, dots and `::` included |
/// | `logging.file.name` | File every accepted record is also written to |
/// | `logging.file.path` | Directory for `linda.log`, when no name is given |
/// | `logging.file.max-size` | Size that rotates the file (`10MB`, `512kb`, bytes) |
/// | `logging.file.max-files` | How many `.1`, `.2`… backups to keep |
/// | `logging.file.append` | Continue an existing file (default) or start it over |
///
/// The console keeps printing: the file is added *next to* the current sink, which
/// is what makes `tail -f` and the terminal agree. Attaching happens once per
/// registry, so applying the configuration again never doubles the file.
///
/// An unknown level or an unusable file option fails the startup with the key, like
/// every other binding, and the failure is explained in `/actuator/conditions`.
///
/// ```no_run
/// # use linda_autoconfigure::{apply, LoggingAutoConfiguration};
/// # use linda_core::{ApplicationContext, EnvironmentBuilder, LogRegistry};
/// # fn configure(context: &ApplicationContext) -> Result<(), Box<dyn std::error::Error>> {
/// apply(&LoggingAutoConfiguration, context)?;
/// let registry = context.get::<LogRegistry>()?;
/// # let _ = registry;
/// # Ok(())
/// # }
/// # let context = ApplicationContext::new(EnvironmentBuilder::new().build());
/// # configure(&context).expect("configuration");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct LoggingAutoConfiguration;

impl AutoConfiguration for LoggingAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.logging"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(MissingComponentCondition::<LogRegistry>::new())]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        // The global registry is the one the macros write through, so the
        // properties are applied to it and that same instance is registered as a
        // bean: levels seen by `log_info!` and by `/actuator/loggers` cannot drift.
        let registry = LogRegistry::global();
        let environment = context.environment();
        registry.apply_environment(&environment)?;
        if let Some((path, options)) = file_sink_options(&environment)? {
            if registry.log_file().is_none() {
                registry.install_file_sink(path, options)?;
            }
        }
        context.register_arc(registry)?;
        Ok(())
    }
}

/// Reads `logging.file.*` into the path and the options of a [`FileSink`].
///
/// `logging.file.name` names the file directly; `logging.file.path` names a
/// directory and the file inside is `linda.log`, so the common
/// `logging.file.path = "logs"` needs no second property. No file property at all
/// means no file sink, which is the default.
fn file_sink_options(
    environment: &Environment,
) -> Result<Option<(PathBuf, FileSinkOptions)>, LoggingError> {
    let path = match environment.get("logging.file.name") {
        Some(name) => PathBuf::from(name),
        None => match environment.get("logging.file.path") {
            Some(directory) => PathBuf::from(directory).join("linda.log"),
            None => return Ok(None),
        },
    };
    let mut options = FileSinkOptions::default();
    if let Some(value) = environment.get("logging.file.max-size") {
        options.max_size =
            Some(
                parse_size(value).ok_or_else(|| LoggingError::InvalidFileOption {
                    key: "logging.file.max-size".to_owned(),
                    value: value.to_owned(),
                })?,
            );
    }
    if let Some(value) = environment.get("logging.file.max-files") {
        options.max_files = value.parse().map_err(|_| LoggingError::InvalidFileOption {
            key: "logging.file.max-files".to_owned(),
            value: value.to_owned(),
        })?;
    }
    if let Some(value) = environment.get_bool("logging.file.append") {
        options.append = value;
    } else if let Some(value) = environment.get("logging.file.append") {
        return Err(LoggingError::InvalidFileOption {
            key: "logging.file.append".to_owned(),
            value: value.to_owned(),
        });
    }
    Ok(Some((path, options)))
}

/// Applies `management.metrics.*` and registers the registry the application
/// records into.
///
/// Linda's counterpart of Spring Boot's metrics auto-configuration — the one that
/// puts a `MeterRegistry` in the context. It applies only when no
/// [`MetricsRegistry`] is already registered, so an application that installs its
/// own keeps it; otherwise a registry carrying the configured common tags is
/// registered as a bean, and the actuator adopts that bean when it is built, so the
/// numbers the application records and the numbers `/actuator/metrics` serves are
/// the same series.
///
/// The properties it reads:
///
/// | Property | Meaning |
/// | --- | --- |
/// | `management.metrics.tags.<key>` | Tag added to every measurement of the registry |
///
/// A key that cannot name a tag fails the startup with the property that carried it,
/// like every other binding, and the failure is explained in `/actuator/conditions`.
///
/// ```no_run
/// # use linda_autoconfigure::{apply, MetricsAutoConfiguration};
/// # use linda_core::{ApplicationContext, EnvironmentBuilder, MetricsRegistry};
/// # fn configure(context: &ApplicationContext) -> Result<(), Box<dyn std::error::Error>> {
/// apply(&MetricsAutoConfiguration, context)?;
/// let metrics = context.get::<MetricsRegistry>()?;
/// metrics.increment("petclinic_pets_saved_total")?;
/// # let _ = metrics;
/// # Ok(())
/// # }
/// # let context = ApplicationContext::new(
/// #     EnvironmentBuilder::new()
/// #         .property("management.metrics.tags.instance", "petclinic-1")
/// #         .build(),
/// # );
/// # configure(&context).expect("configuration");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct MetricsAutoConfiguration;

impl AutoConfiguration for MetricsAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.metrics"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(MissingComponentCondition::<MetricsRegistry>::new())]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let settings = MetricSettings::from_environment(&context.environment())?;
        // A registry is a handle: cloning it shares the series, so the bean, the
        // actuator's own handle, and anything that resolves the bean write into the
        // same table while each one applies the settings it was given.
        let registry = MetricsRegistry::new().with_common_tags(settings.common_tags().to_vec())?;
        context.register_arc(Arc::new(registry))?;
        Ok(())
    }
}

/// The auto-configurations a Linda application gets by default.
///
/// The set grows as the framework grows; today it is [`CacheAutoConfiguration`],
/// [`LoggingAutoConfiguration`], and [`MetricsAutoConfiguration`], in the order an
/// application should apply them. Every one of them respects what the application
/// registered itself, so applying the standard set never overwrites explicit
/// wiring.
///
/// ```no_run
/// # use linda_autoconfigure::{apply_all, standard};
/// # use linda_core::{ApplicationContext, EnvironmentBuilder};
/// # fn configure(context: &ApplicationContext) -> Result<(), Box<dyn std::error::Error>> {
/// let applied = apply_all(&standard(), context)?;
/// assert_eq!(applied, vec![true, true, true]);
/// # Ok(())
/// # }
/// # let context = ApplicationContext::new(EnvironmentBuilder::new().build());
/// # configure(&context).expect("configuration");
/// ```
pub fn standard() -> Vec<Box<dyn AutoConfiguration>> {
    vec![
        Box::new(CacheAutoConfiguration),
        Box::new(LoggingAutoConfiguration),
        Box::new(MetricsAutoConfiguration),
    ]
}

/// Auto-configures [`Tracer`] from `management.tracing.*` and `application.name`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TelemetryAutoConfiguration;

impl AutoConfiguration for TelemetryAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.telemetry"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("management.tracing.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<Tracer>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if let Some(raw_enabled) = env.get("management.tracing.enabled") {
            let _ = parse_boolean("management.tracing.enabled", raw_enabled)
                .map_err(linda_core::ContextError::ConfigurationProperties)?;
        }
        let service_name = env
            .get("application.name")
            .or_else(|| env.get("spring.application.name"))
            .unwrap_or("linda-service");
        let service_version = env.get("application.version").unwrap_or("0.1.0");
        let max_spans = match env.get("management.tracing.max-spans") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "management.tracing.max-spans".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize",
                    },
                )
            })?,
            None => 512,
        };
        context.register_arc(Arc::new(Tracer::new(
            service_name,
            service_version,
            max_spans,
        )))?;
        Ok(())
    }
}

/// Auto-configures [`HardwareProfile`] and [`RuntimeTuningPlan`] from `runtime.workload`.
#[derive(Debug, Clone, Copy, Default)]
pub struct HardwareAutoConfiguration;

impl AutoConfiguration for HardwareAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.hardware"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(
            MissingComponentCondition::<RuntimeTuningPlan>::new(),
        )]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let workload = match env.get("runtime.workload") {
            None => WorkloadKind::MixedWebSql,
            Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
                "cpu" | "compute" => WorkloadKind::CpuBound,
                "mixed" | "mixed_web_sql" | "web" => WorkloadKind::MixedWebSql,
                "io" | "async_io" => WorkloadKind::IoBound,
                "edge" | "embedded" | "embedded_edge" => WorkloadKind::EmbeddedEdge,
                _ => {
                    return Err(linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "runtime.workload".to_owned(),
                            value: raw.to_owned(),
                            expected: "cpu | mixed | io | edge",
                        },
                    ));
                }
            },
        };
        let profile = HardwareProfile::detect();
        let plan = profile.recommend_tuning(workload);
        if !context.contains::<HardwareProfile>() {
            context.register_arc(Arc::new(profile))?;
        }
        context.register_arc(Arc::new(plan))?;
        Ok(())
    }
}

/// Auto-configures [`FeatureFlagRegistry`] from `linda.features.<key>.*` properties.
#[derive(Debug, Clone, Copy, Default)]
pub struct FeatureFlagAutoConfiguration;

impl AutoConfiguration for FeatureFlagAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.feature-flags"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(
            MissingComponentCondition::<FeatureFlagRegistry>::new(),
        )]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let registry = FeatureFlagRegistry::from_environment(&env).map_err(|err| {
            let prop_err = match err {
                FeatureFlagError::InvalidKey(k) => ConfigurationPropertiesError::InvalidValue {
                    key: format!("linda.features.{k}"),
                    value: k,
                    expected: "ASCII flag identifier",
                },
                FeatureFlagError::InvalidRolloutBps { key, value } => {
                    ConfigurationPropertiesError::InvalidValue {
                        key,
                        value,
                        expected: "0..=10000",
                    }
                }
                FeatureFlagError::InvalidBoolean { key, value } => {
                    ConfigurationPropertiesError::InvalidValue {
                        key,
                        value,
                        expected: "boolean",
                    }
                }
                FeatureFlagError::InvalidTimestamp { key, value } => {
                    ConfigurationPropertiesError::InvalidValue {
                        key,
                        value,
                        expected: "u64 milliseconds",
                    }
                }
            };
            linda_core::ContextError::ConfigurationProperties(prop_err)
        })?;
        context.register_arc(Arc::new(registry))?;
        Ok(())
    }
}

/// Auto-configures [`InMemoryJobQueue`] when `linda.jobs.enabled` is `true` (or omitted)
/// and no job-queue bean has been registered yet.
#[derive(Debug, Clone, Copy, Default)]
pub struct JobQueueAutoConfiguration;

impl AutoConfiguration for JobQueueAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.job-queue"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.jobs.enabled", "true").match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<InMemoryJobQueue>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        context.register_arc(Arc::new(InMemoryJobQueue::new()))?;
        Ok(())
    }
}

/// Auto-configures [`InMemoryAuditLedger`] when `linda.audit.enabled` is `true`
/// (or omitted) and no audit-ledger bean has been registered yet.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuditChainAutoConfiguration;

impl AutoConfiguration for AuditChainAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.audit-chain"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.audit.enabled", "true").match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<InMemoryAuditLedger>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        context.register_arc(Arc::new(InMemoryAuditLedger::new()))?;
        Ok(())
    }
}

/// Auto-configures [`InMemoryBlobStore`] (and optional [`PresignedBlobSigner`] when
/// `linda.storage.signing-secret` is set) while redacting signing secrets in `/actuator/conditions`.
#[derive(Debug, Clone, Copy, Default)]
pub struct BlobStorageAutoConfiguration;

impl AutoConfiguration for BlobStorageAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.blob-storage"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.storage.enabled", "true").match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<InMemoryBlobStore>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let max_bytes = match env.get("linda.storage.max-object-bytes") {
            None => DEFAULT_MAX_BLOB_OBJECT_BYTES,
            Some(raw) => {
                let parsed = parse_size(raw).ok_or_else(|| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.storage.max-object-bytes".to_owned(),
                            value: raw.to_owned(),
                            expected: "positive byte size (e.g. 16MiB or 1048576)",
                        },
                    )
                })?;
                usize::try_from(parsed).unwrap_or(usize::MAX)
            }
        };
        context.register_arc(Arc::new(InMemoryBlobStore::new(max_bytes)))?;

        configure_if_named(
            "linda.blob-storage.signer",
            &SecretPresentCondition::new("linda.storage.signing-secret"),
            context,
            |ctx| {
                if ctx.contains::<PresignedBlobSigner>() {
                    return Ok(());
                }
                let raw = env.get("linda.storage.signing-secret").unwrap_or_default();
                let mut signer = PresignedBlobSigner::new(raw.as_bytes()).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.storage.signing-secret".to_owned(),
                            value: "[REDACTED]".to_owned(),
                            expected: "at least 16 secret bytes",
                        },
                    )
                })?;
                if let Some(prev) = env.get("linda.storage.previous-signing-secret") {
                    if !prev.trim().is_empty() {
                        signer = signer.with_retiring_secret(prev.as_bytes()).map_err(|_| {
                            linda_core::ContextError::ConfigurationProperties(
                                ConfigurationPropertiesError::InvalidValue {
                                    key: "linda.storage.previous-signing-secret".to_owned(),
                                    value: "[REDACTED]".to_owned(),
                                    expected: "at least 16 secret bytes",
                                },
                            )
                        })?;
                    }
                }
                ctx.register_arc(Arc::new(signer))?;
                Ok(())
            },
        )?;
        Ok(())
    }
}

/// Auto-configures [`SloTracker`] from `linda.slo.*` properties (`enabled`, `target-bps`,
/// `apdex-satisfied-ms`, `min-sample-requests`, and `budget-window-requests`).
#[derive(Debug, Clone, Copy, Default)]
pub struct SloAutoConfiguration;

impl AutoConfiguration for SloAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.slo"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(PropertyCondition::equals("linda.slo.enabled", "true").match_if_missing(true)),
            Box::new(MissingComponentCondition::<SloTracker>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let target_bps = match env.get("linda.slo.target-bps") {
            None => 9_990,
            Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.slo.target-bps".to_owned(),
                        value: raw.to_owned(),
                        expected: "1..=9999 basis points (e.g. 9990 for 99.90%)",
                    },
                )
            })?,
        };
        let apdex_ms = match env.get("linda.slo.apdex-satisfied-ms") {
            None => 200,
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.slo.apdex-satisfied-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "positive milliseconds >= 1",
                    },
                )
            })?,
        };
        let spec = SloSpec::new(target_bps, apdex_ms, 20).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.slo.target-bps".to_owned(),
                    value: target_bps.to_string(),
                    expected: "1..=9999 basis points and apdex-satisfied-ms >= 1",
                },
            )
        })?;
        context.register_arc(Arc::new(SloTracker::new(spec)))?;
        Ok(())
    }
}

/// Auto-configures [`WebhookVerifier`] from `linda.webhook.*` properties (`secret`,
/// optional `previous-secret`, and optional `max-skew-seconds`) while keeping secret
/// values strictly redacted in `/actuator/conditions`.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebhookAutoConfiguration;

impl AutoConfiguration for WebhookAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.webhook"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(SecretPresentCondition::new("linda.webhook.secret")),
            Box::new(MissingComponentCondition::<WebhookVerifier>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let raw_secret = env.get("linda.webhook.secret").unwrap_or_default();
        let map_secret_err = |key: &str, err: WebhookError| {
            let expected = match err {
                WebhookError::SecretTooShort { .. } => "at least 16 secret bytes",
                _ => "valid webhook secret",
            };
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: key.to_owned(),
                    value: "[REDACTED]".to_owned(),
                    expected,
                },
            )
        };

        let _ = MIN_WEBHOOK_SECRET_BYTES;
        let mut verifier = WebhookVerifier::new(raw_secret.as_bytes())
            .map_err(|e| map_secret_err("linda.webhook.secret", e))?;

        if let Some(prev) = env.get("linda.webhook.previous-secret") {
            if !prev.trim().is_empty() {
                verifier = verifier
                    .with_retiring_secret(prev.as_bytes())
                    .map_err(|e| map_secret_err("linda.webhook.previous-secret", e))?;
            }
        }
        if let Some(raw_skew) = env.get("linda.webhook.max-skew-seconds") {
            let skew: u64 = raw_skew.trim().parse().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.webhook.max-skew-seconds".to_owned(),
                        value: raw_skew.to_owned(),
                        expected: "u64 seconds",
                    },
                )
            })?;
            verifier = verifier.with_tolerance_secs(skew);
        }

        context.register_arc(Arc::new(verifier))?;
        Ok(())
    }
}

/// Auto-configuration registering a Zero-Trust [`AbacPolicyEngine`] (`linda.security.abac`).
///
/// Properties:
/// - `linda.security.abac.enabled`: boolean (`true` by default)
/// - `linda.security.abac.require-tenant-match`: boolean (`true` by default)
/// - `linda.security.abac.corporate-cidr`: optional IPv4 CIDR (e.g. `10.0.0.0/8`); when set,
///   registers an explicit `Deny` rule blocking requests outside the CIDR!
pub struct AbacAutoConfiguration;

impl AutoConfiguration for AbacAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.security.abac"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(MissingComponentCondition::<AbacPolicyEngine>::new()),
            Box::new(
                PropertyCondition::equals("linda.security.abac.enabled", "true")
                    .match_if_missing(true),
            ),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let require_tenant = match env.get("linda.security.abac.require-tenant-match") {
            Some(raw) => parse_boolean("linda.security.abac.require-tenant-match", raw)
                .map_err(linda_core::ContextError::ConfigurationProperties)?,
            None => true,
        };

        let mut engine = AbacPolicyEngine::new(require_tenant);
        if let Some(raw_cidr) = env.get("linda.security.abac.corporate-cidr") {
            let trimmed = raw_cidr.trim();
            if !trimmed.is_empty() {
                let cidr = Ipv4Cidr::parse(trimmed).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.security.abac.corporate-cidr".to_owned(),
                            value: raw_cidr.to_owned(),
                            expected: "IPv4 CIDR block such as `10.0.0.0/8`",
                        },
                    )
                })?;
                engine = engine.with_rule(
                    AbacRule::new(
                        "autoconfig.corporate_cidr_guard",
                        PolicyEffect::Deny,
                        "*",
                        "*",
                        "Client IPv4 is outside configured corporate CIDR perimeter",
                    )
                    .when(AttributeCondition::ClientOutsideIpv4Cidr(cidr)),
                );
            }
        }

        context.register_arc(Arc::new(engine))?;
        Ok(())
    }
}

/// Auto-configures [`InMemoryTenantQuotaEngine`] from `linda.quotas.*` properties:
/// - `linda.quotas.enabled` (`bool`, default `true`)
/// - `linda.quotas.default-tier` (`String`, default `"standard"`)
/// - `linda.quotas.api-requests-limit` (`u64`, default `10_000`)
/// - `linda.quotas.storage-bytes-limit` (`size`, default `"1GB"`)
/// - `linda.quotas.soft-warn-bps` (`u16` in `1..=10_000`, default `8_000`)
/// - `linda.quotas.window-seconds` (`u64`, default `3_600`)
#[derive(Debug, Clone, Copy, Default)]
pub struct TenantQuotaAutoConfiguration;

impl AutoConfiguration for TenantQuotaAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.quotas"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.quotas.enabled", "true").match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<InMemoryTenantQuotaEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if let Some(raw_enabled) = env.get("linda.quotas.enabled") {
            let _ = parse_boolean("linda.quotas.enabled", raw_enabled)
                .map_err(linda_core::ContextError::ConfigurationProperties)?;
        }

        let tier_name = env.get("linda.quotas.default-tier").unwrap_or("standard");
        let tier_plan = TenantTierPlan::new(tier_name).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.quotas.default-tier".to_owned(),
                    value: tier_name.to_owned(),
                    expected: "non-empty tier name (1..=64 chars)",
                },
            )
        })?;

        let api_limit = match env.get("linda.quotas.api-requests-limit") {
            Some(raw) => raw
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|&v| v > 0)
                .ok_or_else(|| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.quotas.api-requests-limit".to_owned(),
                            value: raw.to_owned(),
                            expected: "positive u64",
                        },
                    )
                })?,
            None => 10_000,
        };

        let storage_limit = match env.get("linda.quotas.storage-bytes-limit") {
            Some(raw) => parse_size(raw).filter(|&v| v > 0).ok_or_else(|| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.quotas.storage-bytes-limit".to_owned(),
                        value: raw.to_owned(),
                        expected: "positive byte size (e.g. `512MB`, `10GB`)",
                    },
                )
            })?,
            None => 1_073_741_824,
        };

        let soft_warn_bps = match env.get("linda.quotas.soft-warn-bps") {
            Some(raw) => raw
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|&v| (1..=QUOTA_BPS_SCALE).contains(&v))
                .ok_or_else(|| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.quotas.soft-warn-bps".to_owned(),
                            value: raw.to_owned(),
                            expected: "u16 in 1..=10000",
                        },
                    )
                })?,
            None => DEFAULT_SOFT_WARN_BPS,
        };

        let window_secs = match env.get("linda.quotas.window-seconds") {
            Some(raw) => raw
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|&v| v > 0)
                .ok_or_else(|| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.quotas.window-seconds".to_owned(),
                            value: raw.to_owned(),
                            expected: "positive u64 seconds",
                        },
                    )
                })?,
            None => 3_600,
        };

        let api_spec =
            QuotaLimitSpec::new(api_limit, soft_warn_bps, window_secs).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.quotas.api-requests-limit".to_owned(),
                        value: api_limit.to_string(),
                        expected: "valid positive quota limit spec",
                    },
                )
            })?;
        let storage_spec =
            QuotaLimitSpec::new(storage_limit, soft_warn_bps, window_secs).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.quotas.storage-bytes-limit".to_owned(),
                        value: storage_limit.to_string(),
                        expected: "valid positive quota limit spec",
                    },
                )
            })?;
        let plan = tier_plan
            .with_limit(QuotaMetric::ApiRequests, api_spec)
            .with_limit(QuotaMetric::StorageBytes, storage_spec);

        context.register_arc(Arc::new(InMemoryTenantQuotaEngine::new(plan)))?;
        Ok(())
    }
}

/// Auto-configures [`InMemoryPrivacyRegistry`] from `linda.privacy.*` properties:
/// - `linda.privacy.enabled` (`bool`, default `true`)
/// - `linda.privacy.default-retention-days` (`u32` in `1..=36_500`, default `365`)
/// - `linda.privacy.strict-consent` (`bool`, default `true`)
#[derive(Debug, Clone, Copy, Default)]
pub struct PrivacyGovernanceAutoConfiguration;

impl AutoConfiguration for PrivacyGovernanceAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.privacy"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.privacy.enabled", "true").match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<InMemoryPrivacyRegistry>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if let Some(raw_enabled) = env.get("linda.privacy.enabled") {
            let _ = parse_boolean("linda.privacy.enabled", raw_enabled)
                .map_err(linda_core::ContextError::ConfigurationProperties)?;
        }

        let retention_days = match env.get("linda.privacy.default-retention-days") {
            Some(raw) => raw
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|&d| (1..=36_500).contains(&d))
                .ok_or_else(|| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.privacy.default-retention-days".to_owned(),
                            value: raw.to_owned(),
                            expected: "u32 in 1..=36500 days",
                        },
                    )
                })?,
            None => DEFAULT_PRIVACY_RETENTION_DAYS,
        };

        let strict_consent = match env.get("linda.privacy.strict-consent") {
            Some(raw) => parse_boolean("linda.privacy.strict-consent", raw)
                .map_err(linda_core::ContextError::ConfigurationProperties)?,
            None => true,
        };

        context.register_arc(Arc::new(InMemoryPrivacyRegistry::new(
            retention_days,
            strict_consent,
        )))?;
        Ok(())
    }
}

/// Auto-configures [`MtlsTrustVerifier`] from `linda.security.mtls.*` properties:
/// - `linda.security.mtls.enabled` (`bool`, default `true` when `trust-domain` is set)
/// - `linda.security.mtls.trust-domain` (required SPIFFE trust domain, e.g. `"prod.linda.internal"`)
/// - `linda.security.mtls.allowed-workloads` (optional comma-separated prefixes, e.g. `"/ns/payments/,/ns/orders/"`)
/// - `linda.security.mtls.require-cert-bound-jwt` (`bool`, default `false`)
#[derive(Debug, Clone, Copy, Default)]
pub struct MtlsTrustAutoConfiguration;

impl AutoConfiguration for MtlsTrustAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.security.mtls"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.security.mtls.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(PropertyCondition::present(
                "linda.security.mtls.trust-domain",
            )),
            Box::new(MissingComponentCondition::<MtlsTrustVerifier>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if let Some(raw_enabled) = env.get("linda.security.mtls.enabled") {
            let _ = parse_boolean("linda.security.mtls.enabled", raw_enabled)
                .map_err(linda_core::ContextError::ConfigurationProperties)?;
        }
        let trust_domain = env
            .get("linda.security.mtls.trust-domain")
            .unwrap_or_default()
            .trim()
            .to_owned();

        let prefixes: Vec<String> = env
            .get("linda.security.mtls.allowed-workloads")
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        let require_cert_bound = match env.get("linda.security.mtls.require-cert-bound-jwt") {
            Some(raw) => parse_boolean("linda.security.mtls.require-cert-bound-jwt", raw)
                .map_err(linda_core::ContextError::ConfigurationProperties)?,
            None => false,
        };

        let verifier = MtlsTrustVerifier::new(&trust_domain, prefixes, require_cert_bound)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.security.mtls.trust-domain".to_owned(),
                        value: trust_domain,
                        expected:
                            "lowercase SPIFFE trust domain [a-z0-9._-]+ and `/` workload prefixes",
                    },
                )
            })?;

        context.register_arc(Arc::new(verifier))?;
        Ok(())
    }
}

/// Auto-configures [`InMemoryDoubleEntryLedger`] from `linda.ledger.*` properties:
/// - `linda.ledger.enabled` (`bool`, default `true`)
/// - `linda.ledger.default-currency` (`3`-letter ISO 4217 code, default `"EUR"`)
/// - `linda.ledger.strict-idempotency` (`bool`, default `true`)
#[derive(Debug, Clone, Copy, Default)]
pub struct FinancialLedgerAutoConfiguration;

impl AutoConfiguration for FinancialLedgerAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.ledger"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.ledger.enabled", "true").match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<InMemoryDoubleEntryLedger>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if let Some(raw_enabled) = env.get("linda.ledger.enabled") {
            let _ = parse_boolean("linda.ledger.enabled", raw_enabled)
                .map_err(linda_core::ContextError::ConfigurationProperties)?;
        }

        let currency = match env.get("linda.ledger.default-currency") {
            Some(raw) => CurrencyCode::parse(raw).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.ledger.default-currency".to_owned(),
                        value: raw.to_owned(),
                        expected: "3-letter ISO 4217 currency code (e.g. EUR, USD, JPY)",
                    },
                )
            })?,
            None => CurrencyCode::parse("EUR").map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.ledger.default-currency".to_owned(),
                        value: "EUR".to_owned(),
                        expected: "3-letter ISO 4217 currency code",
                    },
                )
            })?,
        };

        let strict_idem = match env.get("linda.ledger.strict-idempotency") {
            Some(raw) => parse_boolean("linda.ledger.strict-idempotency", raw)
                .map_err(linda_core::ContextError::ConfigurationProperties)?,
            None => true,
        };

        context.register_arc(Arc::new(InMemoryDoubleEntryLedger::new(
            currency,
            strict_idem,
        )))?;
        Ok(())
    }
}

/// Auto-configures [`InMemoryPasskeyRegistry`] (W3C WebAuthn / FIDO2 Passkeys) from `linda.security.webauthn.*`:
/// - `linda.security.webauthn.enabled` (`bool`, default `true`)
/// - `linda.security.webauthn.rp-id` (lowercase DNS domain, default `"localhost"`)
/// - `linda.security.webauthn.origin` (`https://...` or `http://localhost...`, default `"http://localhost:8080"`)
/// - `linda.security.webauthn.require-user-verification` (`bool`, default `true`)
/// - `linda.security.webauthn.challenge-ttl-secs` (`u64` in `30..=900`, default `300`)
#[derive(Debug, Clone, Copy, Default)]
pub struct WebAuthnAutoConfiguration;

impl AutoConfiguration for WebAuthnAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.security.webauthn"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.security.webauthn.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<InMemoryPasskeyRegistry>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if let Some(raw_enabled) = env.get("linda.security.webauthn.enabled") {
            let _ = parse_boolean("linda.security.webauthn.enabled", raw_enabled)
                .map_err(linda_core::ContextError::ConfigurationProperties)?;
        }

        let rp_id = env
            .get("linda.security.webauthn.rp-id")
            .unwrap_or("localhost")
            .to_owned();
        let origin = env
            .get("linda.security.webauthn.origin")
            .unwrap_or("http://localhost:8080")
            .to_owned();
        let require_uv = match env.get("linda.security.webauthn.require-user-verification") {
            Some(raw) => parse_boolean("linda.security.webauthn.require-user-verification", raw)
                .map_err(linda_core::ContextError::ConfigurationProperties)?,
            None => true,
        };
        let ttl_secs = match env.get("linda.security.webauthn.challenge-ttl-secs") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.security.webauthn.challenge-ttl-secs".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 in 30..=900",
                    },
                )
            })?,
            None => DEFAULT_WEBAUTHN_CHALLENGE_TTL_SECS,
        };

        let policy = WebAuthnRpPolicy::new(&rp_id, &origin, require_uv, ttl_secs).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.security.webauthn".to_owned(),
                    value: format!("rp_id={rp_id}, origin={origin}, ttl={ttl_secs}"),
                    expected: "lowercase rp-id, https:// (or http://localhost) origin, and ttl in 30..=900",
                },
            )
        })?;

        context.register_arc(Arc::new(InMemoryPasskeyRegistry::new(policy)))?;
        Ok(())
    }
}

/// Auto-configures horizontal scalability beans ([`ConsistentHashRing`], [`HybridLogicalClock`],
/// [`SnowflakeGenerator`], and [`AdaptiveConcurrencyLimiter`]) from `linda.cluster.sharding.*`:
/// - `linda.cluster.sharding.enabled` (`bool`, default `true`)
/// - `linda.cluster.sharding.node-id` (`u16` in `0..=1023`, default `0`)
/// - `linda.cluster.sharding.virtual-nodes-per-shard` (`u16`, default `64`)
/// - `linda.cluster.sharding.replication-factor` (`usize`, default `1`)
/// - `linda.cluster.sharding.max-load-factor-bps` (`u32 >= 10000`, default `12500`)
/// - `linda.cluster.sharding.max-clock-drift-ms` (`u64 >= 1`, default `60000`)
/// - `linda.cluster.sharding.shards` (`node@zone=url,...`, default `local-0@zone-default=http://127.0.0.1:8080`)
#[derive(Debug, Clone, Copy, Default)]
pub struct ClusterShardingAutoConfiguration;

impl AutoConfiguration for ClusterShardingAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.cluster.sharding"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.cluster.sharding.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<ConsistentHashRing>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if let Some(raw_enabled) = env.get("linda.cluster.sharding.enabled") {
            let _ = parse_boolean("linda.cluster.sharding.enabled", raw_enabled)
                .map_err(linda_core::ContextError::ConfigurationProperties)?;
        }

        let node_id = match env.get("linda.cluster.sharding.node-id") {
            Some(raw) => raw.trim().parse::<u16>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding.node-id".to_owned(),
                        value: raw.to_owned(),
                        expected: "u16 in 0..=1023",
                    },
                )
            })?,
            None => 0,
        };
        let snowflake = SnowflakeGenerator::new(node_id).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.cluster.sharding.node-id".to_owned(),
                    value: node_id.to_string(),
                    expected: "Snowflake worker node-id in 0..=1023",
                },
            )
        })?;

        let vnodes = match env.get("linda.cluster.sharding.virtual-nodes-per-shard") {
            Some(raw) => raw.trim().parse::<u16>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding.virtual-nodes-per-shard".to_owned(),
                        value: raw.to_owned(),
                        expected: "positive u16",
                    },
                )
            })?,
            None => DEFAULT_VNODES_PER_WEIGHT,
        };
        let replication_factor = match env.get("linda.cluster.sharding.replication-factor") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding.replication-factor".to_owned(),
                        value: raw.to_owned(),
                        expected: "positive usize",
                    },
                )
            })?,
            None => 1,
        };
        let max_load_bps = match env.get("linda.cluster.sharding.max-load-factor-bps") {
            Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding.max-load-factor-bps".to_owned(),
                        value: raw.to_owned(),
                        expected: "u32 >= 10000",
                    },
                )
            })?,
            None => DEFAULT_BOUNDED_LOAD_BPS,
        };
        let max_drift_ms = match env.get("linda.cluster.sharding.max-clock-drift-ms") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding.max-clock-drift-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 >= 1",
                    },
                )
            })?,
            None => DEFAULT_MAX_HLC_DRIFT_MS,
        };

        let ring =
            ConsistentHashRing::new(vnodes, replication_factor, max_load_bps).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding".to_owned(),
                        value: format!(
                            "vnodes={vnodes}, rf={replication_factor}, bps={max_load_bps}"
                        ),
                        expected:
                            "vnodes >= 1, replication-factor >= 1, max-load-factor-bps >= 10000",
                    },
                )
            })?;

        let raw_shards = env
            .get("linda.cluster.sharding.shards")
            .unwrap_or("local-0@zone-default=http://127.0.0.1:8080");
        for entry in raw_shards
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (left, endpoint) = entry.split_once('=').ok_or_else(|| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding.shards".to_owned(),
                        value: entry.to_owned(),
                        expected: "node_id@zone=endpoint",
                    },
                )
            })?;
            let (id, zone) = left.split_once('@').unwrap_or((left, "zone-default"));
            let shard_node = ShardNode::new(id, zone, endpoint, 1).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding.shards".to_owned(),
                        value: entry.to_owned(),
                        expected: "non-empty node_id@zone=endpoint",
                    },
                )
            })?;
            ring.upsert_node(shard_node);
        }

        let hlc = HybridLogicalClock::new(node_id, max_drift_ms).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.cluster.sharding.max-clock-drift-ms".to_owned(),
                    value: max_drift_ms.to_string(),
                    expected: "u64 >= 1",
                },
            )
        })?;

        let limiter = AdaptiveConcurrencyLimiter::new(AdaptiveConcurrencyPolicy::default())
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.sharding".to_owned(),
                        value: "adaptive_concurrency".to_owned(),
                        expected: "valid AdaptiveConcurrencyPolicy",
                    },
                )
            })?;

        context.register_arc(Arc::new(ring))?;
        if !context.contains::<HybridLogicalClock>() {
            context.register_arc(Arc::new(hlc))?;
        }
        if !context.contains::<SnowflakeGenerator>() {
            context.register_arc(Arc::new(snowflake))?;
        }
        if !context.contains::<AdaptiveConcurrencyLimiter>() {
            context.register(limiter)?;
        }
        Ok(())
    }
}

/// Auto-configures sub-linear probabilistic negative-lookup & hot-key filters,
/// stampede-proof [`SingleFlightGroup`], and bounded micro-batching [`WriteBatcher`]
/// (`linda.scale.probabilistic`).
#[derive(Debug, Default, Clone, Copy)]
pub struct ProbabilisticScaleAutoConfiguration;

impl AutoConfiguration for ProbabilisticScaleAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.probabilistic"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.probabilistic.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<ScalableBloomFilter>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let expected_items: usize = match env.get("linda.scale.probabilistic.bloom-expected-items")
        {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.probabilistic.bloom-expected-items".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 1",
                    },
                )
            })?,
            None => 100_000,
        };
        let fp_bps: u16 = match env.get("linda.scale.probabilistic.bloom-fp-bps") {
            Some(raw) => raw.trim().parse::<u16>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.probabilistic.bloom-fp-bps".to_owned(),
                        value: raw.to_owned(),
                        expected: "u16 in 1..=2500",
                    },
                )
            })?,
            None => 100,
        };
        let cms_width: usize = match env.get("linda.scale.probabilistic.cms-width") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.probabilistic.cms-width".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 16",
                    },
                )
            })?,
            None => 1_024,
        };
        let batch_max_items: usize = match env.get("linda.scale.probabilistic.batch-max-items") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.probabilistic.batch-max-items".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 1",
                    },
                )
            })?,
            None => 256,
        };
        let batch_max_bytes: usize = match env.get("linda.scale.probabilistic.batch-max-bytes") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.probabilistic.batch-max-bytes".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 1",
                    },
                )
            })?,
            None => 262_144,
        };
        let batch_linger_ms: u64 = match env.get("linda.scale.probabilistic.batch-linger-ms") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.probabilistic.batch-linger-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64",
                    },
                )
            })?,
            None => 10,
        };
        let batch_max_queued: usize = match env.get("linda.scale.probabilistic.batch-max-queued") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.probabilistic.batch-max-queued".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= batch-max-items",
                    },
                )
            })?,
            None => 8_192.max(batch_max_items),
        };

        let bloom = ScalableBloomFilter::new(expected_items, fp_bps).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.probabilistic.bloom-fp-bps".to_owned(),
                    value: format!("items={expected_items}, fp_bps={fp_bps}"),
                    expected: "bloom-expected-items >= 1 and bloom-fp-bps in 1..=2500",
                },
            )
        })?;
        let cms = CountMinSketch::new(cms_width).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.probabilistic.cms-width".to_owned(),
                    value: cms_width.to_string(),
                    expected: "usize >= 16",
                },
            )
        })?;
        let batcher = WriteBatcher::<Vec<u8>>::new(BatcherConfig {
            max_batch_items: batch_max_items,
            max_batch_bytes: batch_max_bytes,
            max_linger_ms: batch_linger_ms,
            max_queued_items: batch_max_queued,
        })
        .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.probabilistic.batch-max-items".to_owned(),
                    value: format!(
                        "items={batch_max_items}, bytes={batch_max_bytes}, queued={batch_max_queued}"
                    ),
                    expected: "valid BatcherConfig (queued >= batch-max-items >= 1)",
                },
            )
        })?;

        context.register_arc(Arc::new(bloom))?;
        if !context.contains::<CountMinSketch>() {
            context.register_arc(Arc::new(cms))?;
        }
        if !context.contains::<SingleFlightGroup>() {
            context.register_arc(Arc::new(SingleFlightGroup::new()))?;
        }
        if !context.contains::<WriteBatcher<Vec<u8>>>() {
            context.register_arc(Arc::new(batcher))?;
        }
        Ok(())
    }
}

/// Registers planet-scale SWIM Gossip Cluster Membership (`SwimGossipEngine`),
/// Varghese-Lauck $O(1)$ `HashedTimingWheel<String>`, and Einziger-Friedman-Manes
/// `WTinyLfuCache<Vec<u8>>` L1 scan-resistant cache (`linda.cluster.gossip`).
#[derive(Debug, Default, Clone, Copy)]
pub struct ClusterGossipAutoConfiguration;

impl AutoConfiguration for ClusterGossipAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.cluster.gossip"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.cluster.gossip.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<SwimGossipEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let node_id = env
            .get("linda.cluster.gossip.node-id")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("linda-node-0")
            .to_owned();
        let endpoint = env
            .get("linda.cluster.gossip.endpoint")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("127.0.0.1:7946")
            .to_owned();
        let zone = env
            .get("linda.cluster.gossip.zone")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("local-zone-a")
            .to_owned();
        let suspect_phi: f64 = match env.get("linda.cluster.gossip.suspect-phi") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.gossip.suspect-phi".to_owned(),
                        value: raw.to_owned(),
                        expected: "finite f64 > 0.0",
                    },
                )
            })?,
            None => 3.5,
        };
        let dead_phi: f64 = match env.get("linda.cluster.gossip.dead-phi") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.gossip.dead-phi".to_owned(),
                        value: raw.to_owned(),
                        expected: "finite f64 > suspect-phi",
                    },
                )
            })?,
            None => 8.0,
        };
        let wheel_tick_ms: u64 = match env.get("linda.cluster.gossip.wheel-tick-ms") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.gossip.wheel-tick-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 >= 1",
                    },
                )
            })?,
            None => 10,
        };
        let wheel_slots: usize = match env.get("linda.cluster.gossip.wheel-slots") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.gossip.wheel-slots".to_owned(),
                        value: raw.to_owned(),
                        expected: "power-of-two usize in 16..=4096",
                    },
                )
            })?,
            None => 512,
        };
        let wtinylfu_cap: usize = match env.get("linda.cluster.gossip.wtinylfu-capacity") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.gossip.wtinylfu-capacity".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 4",
                    },
                )
            })?,
            None => 2_048,
        };

        let swim = SwimGossipEngine::new(node_id, endpoint, zone, suspect_phi, dead_phi, 0)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.gossip.dead-phi".to_owned(),
                        value: format!("suspect={suspect_phi}, dead={dead_phi}"),
                        expected: "0.0 < suspect-phi < dead-phi",
                    },
                )
            })?;
        let wheel =
            HashedTimingWheel::<String>::new(wheel_tick_ms, wheel_slots, 0).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.gossip.wheel-slots".to_owned(),
                        value: format!("tick_ms={wheel_tick_ms}, slots={wheel_slots}"),
                        expected: "tick-ms >= 1 and power-of-two wheel-slots in 16..=4096",
                    },
                )
            })?;
        let cache = WTinyLfuCache::<Vec<u8>>::new(wtinylfu_cap).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.cluster.gossip.wtinylfu-capacity".to_owned(),
                    value: wtinylfu_cap.to_string(),
                    expected: "usize >= 4",
                },
            )
        })?;

        context.register_arc(Arc::new(swim))?;
        if !context.contains::<HashedTimingWheel<String>>() {
            context.register_arc(Arc::new(wheel))?;
        }
        if !context.contains::<WTinyLfuCache<Vec<u8>>>() {
            context.register_arc(Arc::new(cache))?;
        }
        Ok(())
    }
}

/// Registers Ongaro-Ousterhout Raft Quorum (`RaftNodeEngine`), Dean & Barroso
/// Tail-Latency Hedger (`TailLatencyHedger`), and LMAX Disruptor-style MPMC Ring Buffer
/// (`BoundedMpmcRing<Vec<u8>>`) (`linda.cluster.consensus`).
#[derive(Debug, Default, Clone, Copy)]
pub struct ConsensusAndTailScaleAutoConfiguration;

impl AutoConfiguration for ConsensusAndTailScaleAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.cluster.consensus"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.cluster.consensus.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<RaftNodeEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let node_id = env
            .get("linda.cluster.consensus.node-id")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("raft-node-1")
            .to_owned();
        let peers: Vec<String> = env
            .get("linda.cluster.consensus.peers")
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let hedge_max_bps: u16 = match env.get("linda.cluster.consensus.hedge-max-ratio-bps") {
            Some(raw) => raw.trim().parse::<u16>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.consensus.hedge-max-ratio-bps".to_owned(),
                        value: raw.to_owned(),
                        expected: "u16 in 100..=2500",
                    },
                )
            })?,
            None => 1_000,
        };
        let hedge_min_ms: u64 = match env.get("linda.cluster.consensus.hedge-min-delay-ms") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.consensus.hedge-min-delay-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 >= 1",
                    },
                )
            })?,
            None => 5,
        };
        let hedge_max_ms: u64 = match env.get("linda.cluster.consensus.hedge-max-delay-ms") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.consensus.hedge-max-delay-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 >= hedge-min-delay-ms",
                    },
                )
            })?,
            None => 500.max(hedge_min_ms),
        };
        let ring_cap: usize = match env.get("linda.cluster.consensus.ring-capacity") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.consensus.ring-capacity".to_owned(),
                        value: raw.to_owned(),
                        expected: "power-of-two usize in 8..=65536",
                    },
                )
            })?,
            None => 1_024,
        };

        let raft = RaftNodeEngine::new(node_id.clone(), peers).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.cluster.consensus.node-id".to_owned(),
                    value: node_id,
                    expected: "non-empty Raft node-id and valid peers list",
                },
            )
        })?;
        let hedger =
            TailLatencyHedger::new(hedge_max_bps, hedge_min_ms, hedge_max_ms).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.consensus.hedge-max-ratio-bps".to_owned(),
                        value: format!(
                            "bps={hedge_max_bps}, min={hedge_min_ms}, max={hedge_max_ms}"
                        ),
                        expected: "hedge-max-ratio-bps in 100..=2500 and 1 <= min <= max",
                    },
                )
            })?;
        let ring =
            BoundedMpmcRing::<Vec<u8>>::new(ring_cap, RingOverflowStrategy::RejectBackpressure)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.cluster.consensus.ring-capacity".to_owned(),
                            value: ring_cap.to_string(),
                            expected: "power-of-two usize in 8..=65536",
                        },
                    )
                })?;

        context.register_arc(Arc::new(raft))?;
        if !context.contains::<TailLatencyHedger>() {
            context.register_arc(Arc::new(hedger))?;
        }
        if !context.contains::<BoundedMpmcRing<Vec<u8>>>() {
            context.register_arc(Arc::new(ring))?;
        }
        Ok(())
    }
}

/// Registers Multi-Region Geo-Federation (`GeoFederationRouter`), Deficit Round-Robin
/// Noisy-Neighbor Fair Scheduler (`DeficitRoundRobinScheduler<Vec<u8>>`), and
/// ABA Generation-Indexed Slab Object Pool (`SlabObjectPool<Vec<u8>>`) (`linda.cluster.federation`).
#[derive(Debug, Default, Clone, Copy)]
pub struct MultiRegionAndFairnessAutoConfiguration;

impl AutoConfiguration for MultiRegionAndFairnessAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.cluster.federation"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.cluster.federation.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<GeoFederationRouter>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let local_region = env
            .get("linda.cluster.federation.local-region")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("eu-west-primary")
            .to_owned();
        let residency_zone = env
            .get("linda.cluster.federation.residency-zone")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("EU")
            .to_owned();
        let local_url = env
            .get("linda.cluster.federation.local-url")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("http://127.0.0.1:8080")
            .to_owned();
        let default_quantum: u32 = match env.get("linda.cluster.federation.default-quantum") {
            Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.federation.default-quantum".to_owned(),
                        value: raw.to_owned(),
                        expected: "u32 in 1..=10000",
                    },
                )
            })?,
            None => 100,
        };
        let max_depth: usize = match env.get("linda.cluster.federation.max-per-tenant-depth") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.federation.max-per-tenant-depth".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 1..=65536",
                    },
                )
            })?,
            None => 256,
        };
        let slab_cap: usize = match env.get("linda.cluster.federation.slab-capacity") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.federation.slab-capacity".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 1..=65536",
                    },
                )
            })?,
            None => 1_024,
        };

        let router = GeoFederationRouter::new(local_region.clone(), residency_zone, local_url)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.federation.local-region".to_owned(),
                        value: local_region,
                        expected: "valid ASCII region-id, residency-zone, and http(s):// local-url",
                    },
                )
            })?;
        let drr = DeficitRoundRobinScheduler::<Vec<u8>>::new(default_quantum, max_depth).map_err(
            |_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.cluster.federation.default-quantum".to_owned(),
                        value: format!("quantum={default_quantum}, depth={max_depth}"),
                        expected:
                            "default-quantum in 1..=10000 and max-per-tenant-depth in 1..=65536",
                    },
                )
            },
        )?;
        let slab = SlabObjectPool::<Vec<u8>>::new(slab_cap).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.cluster.federation.slab-capacity".to_owned(),
                    value: slab_cap.to_string(),
                    expected: "usize in 1..=65536",
                },
            )
        })?;

        context.register_arc(Arc::new(router))?;
        if !context.contains::<DeficitRoundRobinScheduler<Vec<u8>>>() {
            context.register_arc(Arc::new(drr))?;
        }
        if !context.contains::<SlabObjectPool<Vec<u8>>>() {
            context.register_arc(Arc::new(slab))?;
        }
        Ok(())
    }
}

/// Auto-configures [`WalGroupCommitBuffer`], [`P2cPeakEwmaBalancer`], and
/// [`HierarchicalTokenBucket`] (`linda.scale.io.*`).
pub struct WalAndTrafficShapingAutoConfiguration;

impl AutoConfiguration for WalAndTrafficShapingAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.io"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.io.enabled", "true").match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<WalGroupCommitBuffer>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let wal_max_batch_bytes: usize = match env.get("linda.scale.io.wal-max-batch-bytes") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.io.wal-max-batch-bytes".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 64",
                    },
                )
            })?,
            None => 65_536,
        };
        let wal_max_entries: usize = match env.get("linda.scale.io.wal-max-entries") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.io.wal-max-entries".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 1",
                    },
                )
            })?,
            None => 128,
        };
        let p2c_alpha_bps: u16 = match env.get("linda.scale.io.p2c-decay-alpha-bps") {
            Some(raw) => raw.trim().parse::<u16>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.io.p2c-decay-alpha-bps".to_owned(),
                        value: raw.to_owned(),
                        expected: "u16 in 1..=10000",
                    },
                )
            })?,
            None => 2_500,
        };
        let htb_root_ceil_tps: u64 = match env.get("linda.scale.io.htb-root-ceil-tps") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.io.htb-root-ceil-tps".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 >= 10",
                    },
                )
            })?,
            None => 10_000,
        };
        let htb_root_burst: u64 = match env.get("linda.scale.io.htb-root-burst") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.io.htb-root-burst".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 >= 1",
                    },
                )
            })?,
            None => 1_000,
        };

        let wal =
            WalGroupCommitBuffer::new(wal_max_batch_bytes, wal_max_entries).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.io.wal-max-batch-bytes".to_owned(),
                        value: format!("bytes={wal_max_batch_bytes}, entries={wal_max_entries}"),
                        expected: "wal-max-batch-bytes >= 64 and wal-max-entries >= 1",
                    },
                )
            })?;
        let p2c = P2cPeakEwmaBalancer::new(p2c_alpha_bps).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.io.p2c-decay-alpha-bps".to_owned(),
                    value: p2c_alpha_bps.to_string(),
                    expected: "u16 in 1..=10000",
                },
            )
        })?;
        let htb =
            HierarchicalTokenBucket::new(htb_root_ceil_tps, htb_root_burst).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.io.htb-root-ceil-tps".to_owned(),
                        value: format!("ceil={htb_root_ceil_tps}, burst={htb_root_burst}"),
                        expected: "htb-root-ceil-tps >= 1 and htb-root-burst >= 1",
                    },
                )
            })?;
        let default_cir = (htb_root_ceil_tps / 4).max(1);
        let default_burst = (htb_root_burst / 4).max(1);
        for (name, ceil_div) in [("realtime", 1u64), ("interactive", 2u64), ("bulk", 4u64)] {
            let ceil_tps = (htb_root_ceil_tps / ceil_div).max(default_cir);
            let _ = htb.register_class(HtbClassSpec {
                class_name: name.to_owned(),
                cir_tokens_per_sec: default_cir,
                ceil_tokens_per_sec: ceil_tps,
                burst_tokens: default_burst,
            });
        }

        context.register_arc(Arc::new(wal))?;
        if !context.contains::<P2cPeakEwmaBalancer>() {
            context.register_arc(Arc::new(p2c))?;
        }
        if !context.contains::<HierarchicalTokenBucket>() {
            context.register_arc(Arc::new(htb))?;
        }
        Ok(())
    }
}

/// Auto-configures [`MvccMemTable`], [`MerkleAntiEntropyTree`], and default
/// [`DeadlineBudget`] policy (`linda.scale.storage.*`).
pub struct StorageEngineAndAntiEntropyAutoConfiguration;

impl AutoConfiguration for StorageEngineAndAntiEntropyAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.storage"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.storage.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<MvccMemTable>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let memtable_max_bytes: usize = match env.get("linda.scale.storage.memtable-max-bytes") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.storage.memtable-max-bytes".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 256",
                    },
                )
            })?,
            None => 524_288,
        };
        let merkle_buckets: usize = match env.get("linda.scale.storage.merkle-buckets") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.storage.merkle-buckets".to_owned(),
                        value: raw.to_owned(),
                        expected: "power-of-two usize in 2..=65536",
                    },
                )
            })?,
            None => 64,
        };
        let default_deadline_ms: u64 = match env.get("linda.scale.storage.default-deadline-ms") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.storage.default-deadline-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 > reserve-overhead-ms",
                    },
                )
            })?,
            None => 3_000,
        };
        let reserve_overhead_ms: u64 = match env.get("linda.scale.storage.reserve-overhead-ms") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.storage.reserve-overhead-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 >= 0",
                    },
                )
            })?,
            None => 25,
        };

        let mem = MvccMemTable::new(memtable_max_bytes).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.storage.memtable-max-bytes".to_owned(),
                    value: memtable_max_bytes.to_string(),
                    expected: "usize >= 256",
                },
            )
        })?;
        let merkle = MerkleAntiEntropyTree::new(merkle_buckets).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.storage.merkle-buckets".to_owned(),
                    value: merkle_buckets.to_string(),
                    expected: "power-of-two usize in 2..=65536",
                },
            )
        })?;
        let deadline_template = DeadlineBudget::from_timeout(
            0,
            default_deadline_ms,
            reserve_overhead_ms,
        )
        .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.storage.default-deadline-ms".to_owned(),
                    value: format!("deadline={default_deadline_ms}, reserve={reserve_overhead_ms}"),
                    expected: "default-deadline-ms > reserve-overhead-ms",
                },
            )
        })?;

        context.register_arc(Arc::new(mem))?;
        if !context.contains::<MerkleAntiEntropyTree>() {
            context.register_arc(Arc::new(merkle))?;
        }
        if !context.contains::<DeadlineBudget>() {
            context.register(deadline_template)?;
        }
        Ok(())
    }
}

/// Auto-configuration for DDSketch relative-error latency quantiles, columnar bit-packing bitmap
/// index, and RFC 9449 OAuth 2.0 `DPoP` sender-constrained token verification (`linda.scale.analytics.*`).
pub struct ColumnarTelemetryAndDpopAutoConfiguration;

impl AutoConfiguration for ColumnarTelemetryAndDpopAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.analytics"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.analytics.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<DdSketchQuantile>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if let Some(raw_enabled) = env.get("linda.scale.analytics.enabled") {
            let _ = parse_boolean("linda.scale.analytics.enabled", raw_enabled)
                .map_err(linda_core::ContextError::ConfigurationProperties)?;
        }

        let alpha_bps: u16 = match env.get("linda.scale.analytics.ddsketch-alpha-bps") {
            Some(raw) => raw.trim().parse::<u16>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.analytics.ddsketch-alpha-bps".to_owned(),
                        value: raw.to_owned(),
                        expected: "u16 in 10..=2500",
                    },
                )
            })?,
            None => 100,
        };
        let max_bins: usize = match env.get("linda.scale.analytics.ddsketch-max-bins") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.analytics.ddsketch-max-bins".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 64..=16384",
                    },
                )
            })?,
            None => 1_024,
        };
        let max_clock_skew_secs: u64 =
            match env.get("linda.scale.analytics.dpop-max-clock-skew-secs") {
                Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.analytics.dpop-max-clock-skew-secs".to_owned(),
                            value: raw.to_owned(),
                            expected: "u64 in 1..=900",
                        },
                    )
                })?,
                None => 60,
            };
        let replay_cache_capacity: usize =
            match env.get("linda.scale.analytics.dpop-replay-cache-capacity") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.analytics.dpop-replay-cache-capacity".to_owned(),
                            value: raw.to_owned(),
                            expected: "usize in 64..=1000000",
                        },
                    )
                })?,
                None => 16_384,
            };

        let sketch = DdSketchQuantile::new(alpha_bps, max_bins).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.analytics.ddsketch-alpha-bps".to_owned(),
                    value: format!("alpha_bps={alpha_bps}, max_bins={max_bins}"),
                    expected: "alpha_bps in 10..=2500 and max_bins in 64..=16384",
                },
            )
        })?;
        let dpop = DpopVerifier::new(DpopValidationPolicy {
            max_clock_skew_secs,
            replay_cache_capacity,
        })
        .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.analytics.dpop-max-clock-skew-secs".to_owned(),
                    value: format!("skew={max_clock_skew_secs}, capacity={replay_cache_capacity}"),
                    expected: "skew in 1..=900 and replay_cache_capacity in 64..=1000000",
                },
            )
        })?;

        context.register_arc(Arc::new(sketch))?;
        if !context.contains::<DpopVerifier>() {
            context.register_arc(Arc::new(dpop))?;
        }
        if !context.contains::<ContainerBitmap>() {
            context.register(ContainerBitmap::new())?;
        }
        Ok(())
    }
}

/// Auto-configuration for HNSW approximate nearest-neighbor vector search, BBR bottleneck-bandwidth
/// pacing, and Google Zanzibar-inspired ReBAC authorization (`linda.scale.intelligence.*`).
pub struct VectorAnnBbrAndRebacAutoConfiguration;

impl AutoConfiguration for VectorAnnBbrAndRebacAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.intelligence"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.intelligence.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<HnswIndex>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let hnsw_dims: usize = match env.get("linda.scale.intelligence.hnsw-dimensions") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.intelligence.hnsw-dimensions".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 2..=4096",
                    },
                )
            })?,
            None => 256,
        };
        let hnsw_m: usize = match env.get("linda.scale.intelligence.hnsw-m-links") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.intelligence.hnsw-m-links".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 4..=64",
                    },
                )
            })?,
            None => 16,
        };
        let hnsw_ef: usize = match env.get("linda.scale.intelligence.hnsw-ef-search") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.intelligence.hnsw-ef-search".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= hnsw-m-links",
                    },
                )
            })?,
            None => 64.max(hnsw_m),
        };
        let bbr_rtt_us: u64 = match env.get("linda.scale.intelligence.bbr-initial-rtt-us") {
            Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.intelligence.bbr-initial-rtt-us".to_owned(),
                        value: raw.to_owned(),
                        expected: "u64 >= 50",
                    },
                )
            })?,
            None => 10_000,
        };
        let rebac_depth: usize = match env.get("linda.scale.intelligence.rebac-max-depth") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.intelligence.rebac-max-depth".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 1..=64",
                    },
                )
            })?,
            None => 16,
        };

        let hnsw_ef_construction = (hnsw_ef * 2).clamp(4, 512);
        let hnsw =
            HnswIndex::new(hnsw_dims, hnsw_m, hnsw_ef_construction, hnsw_ef).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.intelligence.hnsw-dimensions".to_owned(),
                        value: format!("dims={hnsw_dims}, m={hnsw_m}, ef={hnsw_ef}"),
                        expected: "hnsw-dimensions in 2..=4096 and hnsw-m-links in 2..=64",
                    },
                )
            })?;
        let bbr = BbrPacingController::new(bbr_rtt_us, 10_000, 1_460).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.intelligence.bbr-initial-rtt-us".to_owned(),
                    value: bbr_rtt_us.to_string(),
                    expected: "u64 in 50..=30_000_000",
                },
            )
        })?;
        let rebac = ZanzibarRebacEngine::new(rebac_depth).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.intelligence.rebac-max-depth".to_owned(),
                    value: rebac_depth.to_string(),
                    expected: "usize in 1..=64",
                },
            )
        })?;

        context.register(hnsw)?;
        if !context.contains::<BbrPacingController>() {
            context.register(bbr)?;
        }
        if !context.contains::<ZanzibarRebacEngine>() {
            context.register(rebac)?;
        }
        Ok(())
    }
}

/// Auto-configuration for Okapi BM25 + Reciprocal Rank Fusion (`RRF`) hybrid retrieval,
/// Serializable Snapshot Isolation (`SSI`) write-skew conflict detection, and $\text{GF}(2^8)$
/// Reed-Solomon `(k + m)` erasure coding (`linda.scale.durability.*`).
pub struct HybridSearchSsiAndErasureAutoConfiguration;

impl AutoConfiguration for HybridSearchSsiAndErasureAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.durability"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.durability.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<Bm25InvertedIndex>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let bm25_k1: f64 = match env.get("linda.scale.durability.bm25-k1") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.durability.bm25-k1".to_owned(),
                        value: raw.to_owned(),
                        expected: "f64 in 0.1..=10.0",
                    },
                )
            })?,
            None => 1.2,
        };
        let bm25_b: f64 = match env.get("linda.scale.durability.bm25-b") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.durability.bm25-b".to_owned(),
                        value: raw.to_owned(),
                        expected: "f64 in 0.0..=1.0",
                    },
                )
            })?,
            None => 0.75,
        };
        let rrf_k: u32 = match env.get("linda.scale.durability.rrf-smoothing-k") {
            Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.durability.rrf-smoothing-k".to_owned(),
                        value: raw.to_owned(),
                        expected: "u32 in 1..=10000",
                    },
                )
            })?,
            None => 60,
        };
        let ssi_max_tx: usize = match env.get("linda.scale.durability.ssi-max-active-tx") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.durability.ssi-max-active-tx".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 4..=262144",
                    },
                )
            })?,
            None => 4_096,
        };
        let ec_k: usize = match env.get("linda.scale.durability.ec-data-shards") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.durability.ec-data-shards".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 2..=64",
                    },
                )
            })?,
            None => 6,
        };
        let ec_m: usize = match env.get("linda.scale.durability.ec-parity-shards") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.durability.ec-parity-shards".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 1..=32",
                    },
                )
            })?,
            None => 3,
        };

        let bm25 = Bm25InvertedIndex::new(bm25_k1, bm25_b).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.durability.bm25-k1".to_owned(),
                    value: format!("k1={bm25_k1}, b={bm25_b}"),
                    expected: "bm25-k1 in 0.1..=10.0 and bm25-b in 0.0..=1.0",
                },
            )
        })?;
        let rrf = ReciprocalRankFusion::new(rrf_k).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.durability.rrf-smoothing-k".to_owned(),
                    value: rrf_k.to_string(),
                    expected: "u32 in 1..=10000",
                },
            )
        })?;
        let ssi = SsiConflictManager::new(ssi_max_tx).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.durability.ssi-max-active-tx".to_owned(),
                    value: ssi_max_tx.to_string(),
                    expected: "usize in 4..=262144",
                },
            )
        })?;
        let ec = ReedSolomonCodec::new(ec_k, ec_m).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.durability.ec-data-shards".to_owned(),
                    value: format!("k={ec_k}, m={ec_m}"),
                    expected: "ec-data-shards in 2..=64, ec-parity-shards in 1..=32, k+m <= 96",
                },
            )
        })?;

        context.register(bm25)?;
        if !context.contains::<ReciprocalRankFusion>() {
            context.register(rrf)?;
        }
        if !context.contains::<SsiConflictManager>() {
            context.register(ssi)?;
        }
        if !context.contains::<ReedSolomonCodec>() {
            context.register(ec)?;
        }
        Ok(())
    }
}

/// Auto-configuration for FastCDC content-defined deduplication, Thomson-Abadi `Calvin`
/// deterministic epoch sequencing, and $(\epsilon, \delta)$-Differential Privacy budget accounting
/// (`linda.scale.deterministic.*`).
pub struct CdcDedupCalvinAndDpAutoConfiguration;

impl AutoConfiguration for CdcDedupCalvinAndDpAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.deterministic"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.deterministic.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<FastCdcChunker>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let cdc_min: usize = match env.get("linda.scale.deterministic.cdc-min-bytes") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.deterministic.cdc-min-bytes".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize >= 64",
                    },
                )
            })?,
            None => 1_024,
        };
        let cdc_avg: usize = match env.get("linda.scale.deterministic.cdc-avg-bytes") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.deterministic.cdc-avg-bytes".to_owned(),
                        value: raw.to_owned(),
                        expected: "power-of-two usize in 128..=1048576",
                    },
                )
            })?,
            None => 8_192,
        };
        let cdc_max: usize = match env.get("linda.scale.deterministic.cdc-max-bytes") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.deterministic.cdc-max-bytes".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize <= 16777216",
                    },
                )
            })?,
            None => 65_536,
        };
        let calvin_max: usize = match env.get("linda.scale.deterministic.calvin-max-epoch-tx") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.deterministic.calvin-max-epoch-tx".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 1..=262144",
                    },
                )
            })?,
            None => 4_096,
        };
        let dp_eps: f64 = match env.get("linda.scale.deterministic.dp-max-epsilon") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.deterministic.dp-max-epsilon".to_owned(),
                        value: raw.to_owned(),
                        expected: "f64 in (0.0, 100.0]",
                    },
                )
            })?,
            None => 5.0,
        };
        let dp_delta: f64 = match env.get("linda.scale.deterministic.dp-max-delta") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.deterministic.dp-max-delta".to_owned(),
                        value: raw.to_owned(),
                        expected: "f64 in [0.0, 0.1)",
                    },
                )
            })?,
            None => 1e-5,
        };

        let chunker = FastCdcChunker::new(cdc_min, cdc_avg, cdc_max).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.deterministic.cdc-avg-bytes".to_owned(),
                    value: format!("min={cdc_min}, avg={cdc_avg}, max={cdc_max}"),
                    expected: "64 <= min < avg (power-of-two in 128..=1048576) < max <= 16777216",
                },
            )
        })?;
        let calvin = CalvinSequencer::new(calvin_max).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.deterministic.calvin-max-epoch-tx".to_owned(),
                    value: calvin_max.to_string(),
                    expected: "usize in 1..=262144",
                },
            )
        })?;
        let dp = PrivacyBudgetAccountant::new(dp_eps, dp_delta).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.deterministic.dp-max-epsilon".to_owned(),
                    value: format!("eps={dp_eps}, delta={dp_delta}"),
                    expected: "dp-max-epsilon in (0.0, 100.0] and dp-max-delta in [0.0, 0.1)",
                },
            )
        })?;

        context.register(chunker)?;
        if !context.contains::<CalvinSequencer>() {
            context.register(calvin)?;
        }
        if !context.contains::<PrivacyBudgetAccountant>() {
            context.register(dp)?;
        }
        Ok(())
    }
}

/// Auto-configuration for Zhang et al. (SOSP 2015) `TAPIR` 1-RTT inconsistent replication,
/// Multi-Armed Bandit Thompson Sampling / UCB1 adaptive routing, and Graf-Lemire `XorFilter8`
/// (`linda.scale.tapir.*`).
pub struct TapirBanditAndXorFilterAutoConfiguration;

impl AutoConfiguration for TapirBanditAndXorFilterAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.tapir"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.tapir.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<TapirCoordinatorEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let fault_f: usize = match env.get("linda.scale.tapir.fault-tolerance-f") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.tapir.fault-tolerance-f".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 1..=64",
                    },
                )
            })?,
            None => 1,
        };
        let decay_bps: u16 = match env.get("linda.scale.tapir.bandit-decay-bps") {
            Some(raw) => raw.trim().parse::<u16>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.tapir.bandit-decay-bps".to_owned(),
                        value: raw.to_owned(),
                        expected: "u16 in 5000..=10000",
                    },
                )
            })?,
            None => 9_950,
        };
        if !(5_000..=10_000).contains(&decay_bps) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.tapir.bandit-decay-bps".to_owned(),
                    value: decay_bps.to_string(),
                    expected: "u16 in 5000..=10000",
                },
            ));
        }
        let sla_ms: f64 = match env.get("linda.scale.tapir.latency-sla-ms") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.tapir.latency-sla-ms".to_owned(),
                        value: raw.to_owned(),
                        expected: "positive f64",
                    },
                )
            })?,
            None => 100.0,
        };
        let arms: Vec<String> = match env.get("linda.scale.tapir.bandit-arms") {
            Some(raw) => raw
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
            None => vec!["primary".to_owned(), "canary".to_owned()],
        };
        let seed_keys: Vec<String> = match env.get("linda.scale.tapir.xor-seed-keys") {
            Some(raw) => raw
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
            None => Vec::new(),
        };

        let tapir = TapirCoordinatorEngine::new(fault_f).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.tapir.fault-tolerance-f".to_owned(),
                    value: fault_f.to_string(),
                    expected: "usize in 1..=64",
                },
            )
        })?;
        let bandit = ThompsonBetaRouter::new(
            &arms,
            f64::from(decay_bps) / 10_000.0,
            std::f64::consts::SQRT_2,
            sla_ms,
            0x517C_C1B7_2722_0A95,
        )
        .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.tapir.bandit-arms".to_owned(),
                    value: format!("arms={}, sla_ms={sla_ms}", arms.len()),
                    expected: "non-empty arms and positive latency-sla-ms",
                },
            )
        })?;
        let xor_filter = XorFilter8::build(&seed_keys).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.tapir.xor-seed-keys".to_owned(),
                    value: format!("{} keys", seed_keys.len()),
                    expected: "peelable 3-hypergraph key set",
                },
            )
        })?;

        context.register(tapir)?;
        if !context.contains::<ThompsonBetaRouter>() {
            context.register(bandit)?;
        }
        if !context.contains::<XorFilter8>() {
            context.register(xor_filter)?;
        }
        Ok(())
    }
}

/// Auto-configuration for Goodrich-Mitzenmacher `IBLT` symmetric-difference set reconciliation,
/// control-theoretic Anti-Windup PID + Little's Law predictive autoscaling, and optional
/// RFC 8439 ChaCha20-Poly1305 Envelope KMS Vault (`linda.scale.autonomic.*`).
pub struct IbltEnvelopeKmsAndPidAutoConfiguration;

impl AutoConfiguration for IbltEnvelopeKmsAndPidAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.autonomic"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.autonomic.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<PredictivePidAutoscaler>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let iblt_cells: usize = match env.get("linda.scale.autonomic.iblt-cells") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.autonomic.iblt-cells".to_owned(),
                        value: raw.to_owned(),
                        expected: "usize in 9..=1048576",
                    },
                )
            })?,
            None => 120,
        };
        let min_replicas: u32 = match env.get("linda.scale.autonomic.min-replicas") {
            Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.autonomic.min-replicas".to_owned(),
                        value: raw.to_owned(),
                        expected: "u32 >= 1",
                    },
                )
            })?,
            None => 1,
        };
        let max_replicas: u32 = match env.get("linda.scale.autonomic.max-replicas") {
            Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.autonomic.max-replicas".to_owned(),
                        value: raw.to_owned(),
                        expected: "u32 <= 65535",
                    },
                )
            })?,
            None => 64,
        };
        let target_util: f64 = match env.get("linda.scale.autonomic.target-utilization") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.autonomic.target-utilization".to_owned(),
                        value: raw.to_owned(),
                        expected: "f64 in [0.10, 0.95]",
                    },
                )
            })?,
            None => 0.70,
        };
        let per_replica_concurrency: f64 =
            match env.get("linda.scale.autonomic.per-replica-concurrency") {
                Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.autonomic.per-replica-concurrency".to_owned(),
                            value: raw.to_owned(),
                            expected: "positive f64",
                        },
                    )
                })?,
                None => 64.0,
            };
        let cooldown_ticks: u32 = match env.get("linda.scale.autonomic.cooldown-ticks") {
            Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.autonomic.cooldown-ticks".to_owned(),
                        value: raw.to_owned(),
                        expected: "u32",
                    },
                )
            })?,
            None => 5,
        };

        let iblt = IbltSketch::new(iblt_cells).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.autonomic.iblt-cells".to_owned(),
                    value: iblt_cells.to_string(),
                    expected: "usize in 9..=1048576",
                },
            )
        })?;

        let pid_cfg = PidAutoscalerConfig {
            target_utilization: target_util,
            per_replica_concurrency,
            min_replicas,
            max_replicas,
            scale_down_cooldown_ticks: cooldown_ticks,
            ..PidAutoscalerConfig::default()
        };
        let pid = PredictivePidAutoscaler::new(pid_cfg).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.autonomic.min-replicas".to_owned(),
                    value: format!("min={min_replicas}, max={max_replicas}, util={target_util}"),
                    expected: "1 <= min-replicas <= max-replicas <= 65535 and util in [0.10, 0.95]",
                },
            )
        })?;

        if let Some(raw_hex) = env.get("linda.scale.autonomic.master-kek-hex") {
            let trimmed = raw_hex.trim();
            if !trimmed.is_empty() {
                let kek = parse_hex_32(trimmed).ok_or_else(|| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.autonomic.master-kek-hex".to_owned(),
                            value: "<redacted>".to_owned(),
                            expected: "64-character hex-encoded 256-bit ChaCha20-Poly1305 KEK",
                        },
                    )
                })?;
                let vault = EnvelopeKmsVault::new(1, kek).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.autonomic.master-kek-hex".to_owned(),
                            value: "<redacted>".to_owned(),
                            expected: "non-zero 256-bit ChaCha20-Poly1305 KEK",
                        },
                    )
                })?;
                if !context.contains::<EnvelopeKmsVault>() {
                    context.register(vault)?;
                }
            }
        }

        context.register(pid)?;
        if !context.contains::<IbltSketch>() {
            context.register(iblt)?;
        }
        Ok(())
    }
}

fn parse_hex_32(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = [0_u8; 32];
    for (idx, dst) in out.iter_mut().enumerate() {
        let hi = decode_hex_nibble(bytes[idx * 2])?;
        let lo = decode_hex_nibble(bytes[idx * 2 + 1])?;
        *dst = (hi << 4) | lo;
    }
    Some(out)
}

const fn decode_hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Auto-configuration for Leis-Kemper-Neumann Adaptive Radix Tree (`ConcurrentArtIndex`),
/// CoNEXT 2014 Deletable `CuckooFilter`, and Shamir `(t, n)` Threshold Vault (`linda.scale.radix.*`).
pub struct ArtCuckooAndThresholdQuorumAutoConfiguration;

impl AutoConfiguration for ArtCuckooAndThresholdQuorumAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.radix"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.radix.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<ConcurrentArtIndex>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let cuckoo_capacity = match env.get("linda.scale.radix.cuckoo-capacity") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.radix.cuckoo-capacity".into(),
                        value: raw.into(),
                        expected: "usize >= 16",
                    },
                )
            })?,
            None => 4096,
        };
        let cuckoo = CuckooFilter::new(cuckoo_capacity).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.radix.cuckoo-capacity".into(),
                    value: cuckoo_capacity.to_string(),
                    expected: "valid cuckoo filter capacity (>= 16)",
                },
            )
        })?;

        let threshold_t = match env.get("linda.scale.radix.shamir-threshold-t") {
            Some(raw) => raw.trim().parse::<u8>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.radix.shamir-threshold-t".into(),
                        value: raw.into(),
                        expected: "u8 in 2..=total_shares_n",
                    },
                )
            })?,
            None => 2,
        };
        let total_shares_n = match env.get("linda.scale.radix.shamir-shares-n") {
            Some(raw) => raw.trim().parse::<u8>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.radix.shamir-shares-n".into(),
                        value: raw.into(),
                        expected: "u8 in threshold_t..=255",
                    },
                )
            })?,
            None => 3,
        };
        let shamir = ShamirThresholdVault::new(threshold_t, total_shares_n).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.radix.shamir-threshold-t".into(),
                    value: format!("{threshold_t}/{total_shares_n}"),
                    expected: "2 <= shamir-threshold-t <= shamir-shares-n <= 255",
                },
            )
        })?;

        let art = ConcurrentArtIndex::new();
        if let Some(raw_routes) = env.get("linda.scale.radix.seed-routes") {
            for entry in raw_routes
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let (prefix, target) = entry.split_once('=').ok_or_else(|| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.radix.seed-routes".into(),
                            value: entry.into(),
                            expected: "comma-separated prefix=target entries",
                        },
                    )
                })?;
                let prefix = prefix.trim();
                let target = target.trim();
                if prefix.is_empty() || target.is_empty() {
                    return Err(linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.radix.seed-routes".into(),
                            value: entry.into(),
                            expected: "non-empty prefix and target",
                        },
                    ));
                }
                art.put(prefix.as_bytes(), target.as_bytes().to_vec())
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                            ConfigurationPropertiesError::InvalidValue {
                                key: "linda.scale.radix.seed-routes".into(),
                                value: entry.into(),
                                expected: "ART prefix length in 1..=2048 bytes",
                            },
                        )
                    })?;
            }
        }

        context.register(art)?;
        if !context.contains::<CuckooFilter>() {
            context.register(cuckoo)?;
        }
        if !context.contains::<ShamirThresholdVault>() {
            context.register(shamir)?;
        }
        Ok(())
    }
}

/// Auto-configuration for Moraru-Andersen-Kaminsky SOSP 2013 `EpaxosReplicaEngine`,
/// Dunning & Ertl `ConcurrentTDigest` ($P_{99.9}$), and NSDI 2024 `ShardedSieveCache` (`linda.scale.egalitarian.*`).
pub struct EpaxosTDigestAndSieveCacheAutoConfiguration;

impl AutoConfiguration for EpaxosTDigestAndSieveCacheAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.egalitarian"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.egalitarian.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<EpaxosReplicaEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let replica_id = match env.get("linda.scale.egalitarian.replica-id") {
            Some(raw) => raw.trim().parse::<u16>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.egalitarian.replica-id".into(),
                        value: raw.into(),
                        expected: "u16 in 0..<cluster-size",
                    },
                )
            })?,
            None => 0,
        };
        let cluster_size = match env.get("linda.scale.egalitarian.cluster-size") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.egalitarian.cluster-size".into(),
                        value: raw.into(),
                        expected: "odd usize in {3, 5, ..., 31}",
                    },
                )
            })?,
            None => 5,
        };
        let epaxos = EpaxosReplicaEngine::new(replica_id, cluster_size).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.egalitarian.cluster-size".into(),
                    value: format!("replica={replica_id}/cluster={cluster_size}"),
                    expected: "odd cluster-size in 3..=31 and replica-id < cluster-size",
                },
            )
        })?;

        let compression = match env.get("linda.scale.egalitarian.tdigest-compression") {
            Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.egalitarian.tdigest-compression".into(),
                        value: raw.into(),
                        expected: "finite f64 in 20.0..=1000.0",
                    },
                )
            })?,
            None => 100.0,
        };
        let tdigest = ConcurrentTDigest::new(compression).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.egalitarian.tdigest-compression".into(),
                    value: compression.to_string(),
                    expected: "finite f64 in 20.0..=1000.0",
                },
            )
        })?;

        let sieve_capacity = match env.get("linda.scale.egalitarian.sieve-capacity") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.egalitarian.sieve-capacity".into(),
                        value: raw.into(),
                        expected: "usize >= 16",
                    },
                )
            })?,
            None => 4_096,
        };
        let sieve = ShardedSieveCache::new(sieve_capacity).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.egalitarian.sieve-capacity".into(),
                    value: sieve_capacity.to_string(),
                    expected: "usize >= 16",
                },
            )
        })?;

        context.register(epaxos)?;
        if !context.contains::<ConcurrentTDigest>() {
            context.register(tdigest)?;
        }
        if !context.contains::<ShardedSieveCache>() {
            context.register(sieve)?;
        }
        Ok(())
    }
}

/// Auto-configuration for Google NSDI 2016 `ConcurrentMaglevRouter` ($O(1)$ permutation table),
/// Zhang SIGMOD 2018 `SuccinctRangeFilter` (`SuRF`), and Chandy-Lamport `SnapshotCutCoordinator`
/// (`linda.scale.dataplane.*`).
pub struct MaglevSurfAndSnapshotCutAutoConfiguration;

impl AutoConfiguration for MaglevSurfAndSnapshotCutAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.dataplane"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.dataplane.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<ConcurrentMaglevRouter>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let maglev_table_size = match env.get("linda.scale.dataplane.maglev-table-size") {
            Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.dataplane.maglev-table-size".into(),
                        value: raw.into(),
                        expected: "prime integer in 17..=1048583",
                    },
                )
            })?,
            None => DEFAULT_MAGLEV_PRIME_M,
        };
        let backends_csv = env
            .get("linda.scale.dataplane.maglev-backends")
            .unwrap_or("127.0.0.1:8080,127.0.0.1:8081");
        let backends: Vec<String> = backends_csv
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let maglev = ConcurrentMaglevRouter::new(maglev_table_size, &backends).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.dataplane.maglev-table-size".into(),
                    value: maglev_table_size.to_string(),
                    expected: "prime integer M in 17..=1048583 with 1..<M non-empty backends",
                },
            )
        })?;
        context.register(maglev)?;

        if !context.contains::<SuccinctRangeFilter>() {
            let suffix_bits = match env.get("linda.scale.dataplane.surf-suffix-bits") {
                Some(raw) => raw.trim().parse::<u8>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.dataplane.surf-suffix-bits".into(),
                            value: raw.into(),
                            expected: "integer in 0..=16",
                        },
                    )
                })?,
                None => 8_u8,
            };
            let seed_csv = env
                .get("linda.scale.dataplane.surf-seed-keys")
                .unwrap_or("shard:0000,shard:9999");
            let seed_keys: Vec<String> = seed_csv
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            let surf = SuccinctRangeFilter::build(&seed_keys, suffix_bits).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.dataplane.surf-suffix-bits".into(),
                        value: suffix_bits.to_string(),
                        expected: "suffix_bits in 0..=16 with non-empty seed keys",
                    },
                )
            })?;
            context.register(surf)?;
        }

        if !context.contains::<SnapshotCutCoordinator>() {
            let ch_csv = env
                .get("linda.scale.dataplane.snapshot-channels")
                .unwrap_or("ch-ingress-0,ch-ingress-1");
            let channels: Vec<String> = ch_csv
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            let coord = SnapshotCutCoordinator::new(&channels).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.dataplane.snapshot-channels".into(),
                        value: ch_csv.into(),
                        expected: "1..=1024 comma-separated upstream channel identifiers",
                    },
                )
            })?;
            context.register(coord)?;
        }
        Ok(())
    }
}

/// Auto-configures van Renesse & Terrace `CRAQ` [`ChainReplicationTopology`],
/// Dayan SIGMOD 2017 `Monkey` [`MonkeyLsmBudgetPlanner`], and Yang SOSP 2023 `S3-FIFO`
/// [`ShardedS3FifoCache`] (`linda.scale.storage_tier.*`).
pub struct CraqMonkeyAndS3FifoAutoConfiguration;

impl AutoConfiguration for CraqMonkeyAndS3FifoAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.storage-tier"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.storage_tier.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<ChainReplicationTopology>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        let nodes_csv = env
            .get("linda.scale.storage_tier.craq-nodes")
            .unwrap_or("craq-head,craq-mid,craq-tail");
        let nodes: Vec<String> = nodes_csv
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let craq = ChainReplicationTopology::new(&nodes).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.scale.storage_tier.craq-nodes".into(),
                    value: nodes_csv.into(),
                    expected: "1..=64 unique comma-separated CRAQ replica identifiers",
                },
            )
        })?;
        context.register(craq)?;

        if !context.contains::<MonkeyLsmBudgetPlanner>() {
            let size_ratio = match env.get("linda.scale.storage_tier.lsm-size-ratio") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.storage_tier.lsm-size-ratio".into(),
                            value: raw.into(),
                            expected: "usize in 2..=64",
                        },
                    )
                })?,
                None => 10_usize,
            };
            let levels = match env.get("linda.scale.storage_tier.lsm-levels") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.storage_tier.lsm-levels".into(),
                            value: raw.into(),
                            expected: "usize in 1..=16",
                        },
                    )
                })?,
                None => 4_usize,
            };
            let bpe = match env.get("linda.scale.storage_tier.lsm-memory-bits-per-entry") {
                Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.storage_tier.lsm-memory-bits-per-entry".into(),
                            value: raw.into(),
                            expected: "finite f64 in 1.0..=32.0",
                        },
                    )
                })?,
                None => 8.0_f64,
            };
            let policy = match env.get("linda.scale.storage_tier.lsm-merge-policy") {
                Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
                    "leveled" => LsmMergePolicy::Leveled,
                    "tiered" => LsmMergePolicy::Tiered,
                    _ => {
                        return Err(linda_core::ContextError::ConfigurationProperties(
                            ConfigurationPropertiesError::InvalidValue {
                                key: "linda.scale.storage_tier.lsm-merge-policy".into(),
                                value: raw.into(),
                                expected: "`leveled` or `tiered`",
                            },
                        ));
                    }
                },
                None => LsmMergePolicy::Leveled,
            };
            let monkey =
                MonkeyLsmBudgetPlanner::plan(size_ratio, levels, bpe, policy).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.storage_tier.lsm-memory-bits-per-entry".into(),
                            value: format!("T={size_ratio},L={levels},M={bpe}"),
                            expected: "T in 2..=64, L in 1..=16, M in 1.0..=32.0",
                        },
                    )
                })?;
            context.register(monkey)?;
        }

        if !context.contains::<ShardedS3FifoCache>() {
            let cap = match env.get("linda.scale.storage_tier.s3fifo-capacity") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.storage_tier.s3fifo-capacity".into(),
                            value: raw.into(),
                            expected: "usize >= 160",
                        },
                    )
                })?,
                None => 1024_usize,
            };
            let s3fifo = ShardedS3FifoCache::new(cap).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.storage_tier.s3fifo-capacity".into(),
                        value: cap.to_string(),
                        expected: "usize >= 160 (16 shards x 10 minimum)",
                    },
                )
            })?;
            context.register(s3fifo)?;
        }
        Ok(())
    }
}

/// Auto-configuration (#35) registering NSDI 2012 [`CorfuSharedLogEngine`],
/// EuroSys 2012 [`ConcurrentMasstreeIndex`], and EuroSys 2014 [`ConcurrentCuckooTable`]
/// under `linda.scale.shared_log.*`.
pub struct CorfuMasstreeAndCuckooTableAutoConfiguration;

impl AutoConfiguration for CorfuMasstreeAndCuckooTableAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.shared_log"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(
            PropertyCondition::equals("linda.scale.shared_log.enabled", "true")
                .match_if_missing(true),
        )]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        if !context.contains::<CorfuSharedLogEngine>() {
            let stripes = match env.get("linda.scale.shared_log.corfu-stripes") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.shared_log.corfu-stripes".into(),
                            value: raw.into(),
                            expected: "usize in 1..=4096",
                        },
                    )
                })?,
                None => 4_usize,
            };
            let replicas = match env.get("linda.scale.shared_log.corfu-replicas") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.shared_log.corfu-replicas".into(),
                            value: raw.into(),
                            expected: "usize in 1..=15",
                        },
                    )
                })?,
                None => 3_usize,
            };
            let flash_units = match env.get("linda.scale.shared_log.corfu-flash-units") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.shared_log.corfu-flash-units".into(),
                            value: raw.into(),
                            expected: "usize >= corfu-stripes * corfu-replicas",
                        },
                    )
                })?,
                None => stripes.saturating_mul(replicas),
            };
            let corfu = CorfuSharedLogEngine::new(stripes, replicas, flash_units).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.shared_log.corfu-flash-units".into(),
                        value: format!("stripes={stripes},replicas={replicas},units={flash_units}"),
                        expected: "stripes in 1..=4096, replicas in 1..=15, units >= stripes * replicas",
                    },
                )
            })?;
            context.register(corfu)?;
        }

        if !context.contains::<ConcurrentMasstreeIndex>() {
            let masstree = ConcurrentMasstreeIndex::new();
            if let Some(raw_seeds) = env.get("linda.scale.shared_log.masstree-seed-prefixes") {
                for seed in raw_seeds
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    masstree
                        .put(seed.as_bytes(), b"seed".to_vec())
                        .map_err(|_| {
                            linda_core::ContextError::ConfigurationProperties(
                                ConfigurationPropertiesError::InvalidValue {
                                    key: "linda.scale.shared_log.masstree-seed-prefixes".into(),
                                    value: raw_seeds.into(),
                                    expected: "comma-separated keys in 1..=4096 bytes",
                                },
                            )
                        })?;
                }
            }
            context.register(masstree)?;
        }

        if !context.contains::<ConcurrentCuckooTable>() {
            let buckets = match env.get("linda.scale.shared_log.cuckoo-buckets-per-shard") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.shared_log.cuckoo-buckets-per-shard".into(),
                            value: raw.into(),
                            expected: "power-of-two usize in 4..=1048576",
                        },
                    )
                })?,
                None => 64_usize,
            };
            let cuckoo = ConcurrentCuckooTable::new(buckets).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.shared_log.cuckoo-buckets-per-shard".into(),
                        value: buckets.to_string(),
                        expected: "power-of-two usize in 4..=1048576",
                    },
                )
            })?;
            context.register(cuckoo)?;
        }
        Ok(())
    }
}

/// Auto-configures SIGMOD 2018 [`FasterHybridLogEngine`], ICDE 2013 [`BwTreeMappingEngine`],
/// DataSketches [`ThetaSketch`], and FOCS 2016 [`KllQuantileSketch`] (`linda.scale.hybrid_log.*`).
pub struct FasterBwTreeAndThetaKllAutoConfiguration;

impl AutoConfiguration for FasterBwTreeAndThetaKllAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.scale.hybrid_log"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.scale.hybrid_log.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<FasterHybridLogEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if !context.contains::<FasterHybridLogEngine>() {
            let mutable_bytes = match env.get("linda.scale.hybrid_log.faster-mutable-bytes") {
                Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.hybrid_log.faster-mutable-bytes".into(),
                            value: raw.into(),
                            expected: "u64 in 32..=68719476736",
                        },
                    )
                })?,
                None => 16_777_216_u64,
            };
            let readonly_bytes = match env.get("linda.scale.hybrid_log.faster-readonly-bytes") {
                Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.hybrid_log.faster-readonly-bytes".into(),
                            value: raw.into(),
                            expected: "u64 in 32..=68719476736",
                        },
                    )
                })?,
                None => 33_554_432_u64,
            };
            let faster =
                FasterHybridLogEngine::new(mutable_bytes, readonly_bytes).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.hybrid_log.faster-mutable-bytes".into(),
                            value: format!("mutable={mutable_bytes},readonly={readonly_bytes}"),
                            expected: "mutable and readonly region bytes in 32..=68719476736",
                        },
                    )
                })?;
            context.register(faster)?;
        }

        if !context.contains::<BwTreeMappingEngine>() {
            let threshold = match env.get("linda.scale.hybrid_log.bwtree-consolidation-threshold") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.hybrid_log.bwtree-consolidation-threshold".into(),
                            value: raw.into(),
                            expected: "usize in 2..=256",
                        },
                    )
                })?,
                None => 8_usize,
            };
            let bw = BwTreeMappingEngine::new(threshold).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.hybrid_log.bwtree-consolidation-threshold".into(),
                        value: threshold.to_string(),
                        expected: "usize in 2..=256",
                    },
                )
            })?;
            context.register(bw)?;
        }

        if !context.contains::<std::sync::Mutex<ThetaSketch>>() {
            let nominal_k = match env.get("linda.scale.hybrid_log.theta-nominal-entries") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.hybrid_log.theta-nominal-entries".into(),
                            value: raw.into(),
                            expected: "power-of-two usize in 32..=1048576",
                        },
                    )
                })?,
                None => 4_096_usize,
            };
            let theta = ThetaSketch::new(nominal_k).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.hybrid_log.theta-nominal-entries".into(),
                        value: nominal_k.to_string(),
                        expected: "power-of-two usize in 32..=1048576",
                    },
                )
            })?;
            context.register(std::sync::Mutex::new(theta))?;
        }

        if !context.contains::<std::sync::Mutex<KllQuantileSketch>>() {
            let kll_k = match env.get("linda.scale.hybrid_log.kll-k") {
                Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.scale.hybrid_log.kll-k".into(),
                            value: raw.into(),
                            expected: "usize in 16..=65536",
                        },
                    )
                })?,
                None => 200_usize,
            };
            let kll = KllQuantileSketch::new(kll_k).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.scale.hybrid_log.kll-k".into(),
                        value: kll_k.to_string(),
                        expected: "usize in 16..=65536",
                    },
                )
            })?;
            context.register(std::sync::Mutex::new(kll))?;
        }
        Ok(())
    }
}

fn parse_runtime_usize_prop(
    env: &Environment,
    key: &'static str,
    default_value: usize,
    expected: &'static str,
) -> Result<usize, linda_core::ContextError> {
    match env.get(key) {
        Some(raw) => raw.trim().parse::<usize>().map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: key.into(),
                    value: raw.into(),
                    expected,
                },
            )
        }),
        None => Ok(default_value),
    }
}

fn parse_runtime_u32_prop(
    env: &Environment,
    key: &'static str,
    default_value: u32,
    expected: &'static str,
) -> Result<u32, linda_core::ContextError> {
    match env.get(key) {
        Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: key.into(),
                    value: raw.into(),
                    expected,
                },
            )
        }),
        None => Ok(default_value),
    }
}

/// Auto-configuration for zero-reflection Around AOP, chunk-oriented batch processing,
/// phased parallel IoC startup waves, and safe non-RCE predicate DSL limits (`linda.enterprise.runtime.*`).
#[derive(Debug, Default, Clone, Copy)]
pub struct BatchAopAndPredicateAutoConfiguration;

impl AutoConfiguration for BatchAopAndPredicateAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.runtime"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.runtime.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<ChunkBatchEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if !context.contains::<ChunkBatchEngine>() {
            let chunk_size = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.runtime.batch-chunk-size",
                256,
                "usize in 1..=65536",
            )?;
            let max_retries = parse_runtime_u32_prop(
                &env,
                "linda.enterprise.runtime.batch-max-item-retries",
                2,
                "u32 in 0..=32",
            )?;
            let max_skips = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.runtime.batch-max-skips",
                16,
                "usize >= 0",
            )?;
            let policy = FaultTolerantChunkPolicy::new(chunk_size, max_retries, max_skips)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.runtime.batch-chunk-size".into(),
                            value: format!(
                                "chunk_size={chunk_size},max_retries={max_retries},max_skips={max_skips}"
                            ),
                            expected: "chunk_size in 1..=65536 and max_retries <= 32",
                        },
                    )
                })?;
            context.register(ChunkBatchEngine::new(policy))?;
        }

        if !context.contains::<PredicateDslLimits>() {
            let max_tokens = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.runtime.predicate-max-tokens",
                256,
                "usize in 4..=4096",
            )?;
            let max_nodes = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.runtime.predicate-max-ast-nodes",
                64,
                "usize in 1..=1024",
            )?;
            let limits = PredicateDslLimits::new(max_tokens, max_nodes).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.runtime.predicate-max-ast-nodes".into(),
                        value: format!("max_tokens={max_tokens},max_nodes={max_nodes}"),
                        expected: "max_tokens in 4..=4096 and max_ast_nodes in 1..=1024",
                    },
                )
            })?;
            context.register(limits)?;
        }

        if !context.contains::<std::sync::Mutex<PhasedParallelStartupPlanner>>() {
            context.register(std::sync::Mutex::new(PhasedParallelStartupPlanner::new()))?;
        }
        Ok(())
    }
}

/// Auto-configuration for zero-reflection Guarded Finite State Machines (`FsmRuntimeLimits`),
/// bounded Enterprise Integration Pattern correlation aggregators (`BoundedCorrelationAggregator`),
/// and credit-based reactive backpressure buffers (`CreditFlowController`) (`linda.enterprise.integration.*`).
#[derive(Debug, Default, Clone, Copy)]
pub struct StateMachineEipAndBackpressureAutoConfiguration;

impl AutoConfiguration for StateMachineEipAndBackpressureAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.integration"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.integration.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<FsmRuntimeLimits>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if !context.contains::<FsmRuntimeLimits>() {
            let max_history = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.integration.fsm-max-history-entries",
                FsmRuntimeLimits::DEFAULT_MAX_HISTORY_ENTRIES,
                "usize in 1..=65536",
            )?;
            let limits = FsmRuntimeLimits::new(max_history).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.integration.fsm-max-history-entries".into(),
                        value: max_history.to_string(),
                        expected: "usize in 1..=65536",
                    },
                )
            })?;
            context.register(limits)?;
        }

        if !context.contains::<std::sync::Mutex<BoundedCorrelationAggregator>>() {
            let max_groups = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.integration.eip-max-inflight-groups",
                4_096,
                "usize in 1..=1048576",
            )?;
            let max_group_size = parse_runtime_u32_prop(
                &env,
                "linda.enterprise.integration.eip-max-group-size",
                256,
                "u32 in 1..=10000",
            )?;
            let aggregator = BoundedCorrelationAggregator::new(max_groups, max_group_size)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.integration.eip-max-inflight-groups".into(),
                            value: format!(
                                "inflight_groups={max_groups},group_size={max_group_size}"
                            ),
                            expected: "inflight_groups in 1..=1048576 and group_size in 1..=10000",
                        },
                    )
                })?;
            context.register(std::sync::Mutex::new(aggregator))?;
        }

        if !context.contains::<std::sync::Mutex<CreditFlowController<Vec<u8>>>>() {
            let capacity = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.integration.stream-buffer-capacity",
                1_024,
                "usize in 2..=1048576",
            )?;
            let default_low = (capacity / 4).max(1);
            let default_high = ((capacity * 3) / 4).max(default_low + 1).min(capacity);
            let low_watermark = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.integration.stream-low-watermark",
                default_low,
                "usize in 1..high-watermark",
            )?;
            let high_watermark = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.integration.stream-high-watermark",
                default_high,
                "usize in (low-watermark + 1)..=stream-buffer-capacity",
            )?;
            let controller = CreditFlowController::<Vec<u8>>::new(
                capacity,
                low_watermark,
                high_watermark,
                BackpressureOverflowStrategy::RejectFast,
            )
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.integration.stream-high-watermark".into(),
                        value: format!(
                            "capacity={capacity},low={low_watermark},high={high_watermark}"
                        ),
                        expected: "0 < low_watermark < high_watermark <= capacity (2..=1048576)",
                    },
                )
            })?;
            context.register(std::sync::Mutex::new(controller))?;
        }
        Ok(())
    }
}

fn parse_runtime_u64_prop(
    env: &Environment,
    key: &'static str,
    default_value: u64,
    expected: &'static str,
) -> Result<u64, linda_core::ContextError> {
    match env.get(key) {
        Some(raw) => raw.trim().parse::<u64>().map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: key.into(),
                    value: raw.into(),
                    expected,
                },
            )
        }),
        None => Ok(default_value),
    }
}

/// Auto-configuration for Agentic RAG & Guardrail pipelines (`SemanticSentenceChunker`,
/// `PromptInjectionFirewall`, `TokenCostBudgetLedger`), MVCC Epoch-Versioned Configuration
/// (`VersionedConfigLedger`), and Bounded Distributed Sessions (`BoundedSessionVault`)
/// (`linda.enterprise.ai_session.*`).
#[derive(Debug, Default, Clone, Copy)]
pub struct AiRagConfigEpochAndSessionAutoConfiguration;

impl AutoConfiguration for AiRagConfigEpochAndSessionAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.ai_session"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.ai_session.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<SemanticSentenceChunker>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();
        if !context.contains::<SemanticSentenceChunker>() {
            let max_chars = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.ai_session.rag-chunk-max-chars",
                1_024,
                "usize >= 16",
            )?;
            let overlap_chars = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.ai_session.rag-chunk-overlap-chars",
                128,
                "usize < rag-chunk-max-chars",
            )?;
            let chunker = SemanticSentenceChunker::new(max_chars, overlap_chars).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.ai_session.rag-chunk-overlap-chars".into(),
                        value: format!("max={max_chars},overlap={overlap_chars}"),
                        expected: "max_chars >= 16 and overlap_chars < max_chars",
                    },
                )
            })?;
            context.register(chunker)?;
        }

        if !context.contains::<PromptInjectionFirewall>() {
            context.register(PromptInjectionFirewall::default_strict())?;
        }

        if !context.contains::<TokenCostBudgetLedger>() {
            let max_tokens = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.ai_session.tenant-max-tokens",
                1_000_000,
                "u64 >= 1",
            )?;
            let max_micro_usd = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.ai_session.tenant-max-micro-usd",
                10_000_000,
                "u64 >= 1",
            )?;
            context.register(TokenCostBudgetLedger::new(max_tokens, max_micro_usd))?;
        }

        if !context.contains::<VersionedConfigLedger>() {
            let max_epochs = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.ai_session.config-max-epochs",
                32,
                "usize >= 2",
            )?;
            let ledger = VersionedConfigLedger::new(max_epochs).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.ai_session.config-max-epochs".into(),
                        value: max_epochs.to_string(),
                        expected: "usize >= 2",
                    },
                )
            })?;
            context.register(ledger)?;
        }

        if !context.contains::<BoundedSessionVault>() {
            let max_total = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.ai_session.session-max-total",
                16_384,
                "usize >= 1",
            )?;
            let max_per_principal = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.ai_session.session-max-per-principal",
                5,
                "usize in 1..=session-max-total",
            )?;
            let idle_ttl = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.ai_session.session-idle-ttl-secs",
                1_800,
                "u64 in 1..=session-abs-ttl-secs",
            )?;
            let abs_ttl = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.ai_session.session-abs-ttl-secs",
                43_200,
                "u64 >= session-idle-ttl-secs",
            )?;
            let vault = BoundedSessionVault::new(
                max_total,
                max_per_principal,
                idle_ttl,
                abs_ttl,
                SessionConcurrencyPolicy::EvictOldest,
            )
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.ai_session.session-idle-ttl-secs".into(),
                        value: format!(
                            "total={max_total},per_principal={max_per_principal},idle={idle_ttl},abs={abs_ttl}"
                        ),
                        expected: "0 < per_principal <= total and 0 < idle_ttl <= abs_ttl",
                    },
                )
            })?;
            context.register(vault)?;
        }
        Ok(())
    }
}

/// Auto-configures Spring-Modulith-grade [`ModuleBoundaryGraph`] + [`TransactionalEventPublicationRegistry`],
/// zero-regex [`CompiledApiGateway`], and 2D [`BitemporalLedger<String>`] (`linda.enterprise.modulith_gateway.*`).
pub struct EnterpriseModulithGatewayAutoConfiguration;

impl AutoConfiguration for EnterpriseModulithGatewayAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.modulith_gateway"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.modulith_gateway.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<
                TransactionalEventPublicationRegistry,
            >::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        if !context.contains::<ModuleBoundaryGraph>() {
            context.register(ModuleBoundaryGraph::new())?;
        }

        if !context.contains::<TransactionalEventPublicationRegistry>() {
            let max_pubs = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.modulith_gateway.max-publications",
                DEFAULT_MAX_EVENT_PUBLICATIONS,
                "usize >= 1",
            )?;
            let stall_secs = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.modulith_gateway.stall-timeout-secs",
                DEFAULT_PUBLICATION_STALL_TIMEOUT_SECS,
                "u64 >= 1",
            )?;
            let registry = TransactionalEventPublicationRegistry::new(max_pubs, stall_secs)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.modulith_gateway.max-publications".into(),
                            value: format!("max={max_pubs},stall={stall_secs}"),
                            expected: "max-publications >= 1 and stall-timeout-secs >= 1",
                        },
                    )
                })?;
            context.register(registry)?;
        }

        if !context.contains::<CompiledApiGateway>() {
            let max_routes = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.modulith_gateway.max-routes",
                DEFAULT_MAX_GATEWAY_ROUTES,
                "usize >= 1",
            )?;
            let gateway = CompiledApiGateway::new(max_routes).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.modulith_gateway.max-routes".into(),
                        value: max_routes.to_string(),
                        expected: "usize >= 1",
                    },
                )
            })?;
            context.register(gateway)?;
        }

        if !context.contains::<BitemporalLedger<String>>() {
            let max_revisions = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.modulith_gateway.max-bitemporal-revisions",
                DEFAULT_MAX_BITEMPORAL_REVISIONS,
                "usize >= 4",
            )?;
            if max_revisions < 4 {
                return Err(linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.modulith_gateway.max-bitemporal-revisions".into(),
                        value: max_revisions.to_string(),
                        expected: "usize >= 4",
                    },
                ));
            }
            let ledger = BitemporalLedger::<String>::new(max_revisions).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.modulith_gateway.max-bitemporal-revisions".into(),
                        value: max_revisions.to_string(),
                        expected: "usize >= 4",
                    },
                )
            })?;
            context.register(ledger)?;
        }
        Ok(())
    }
}

/// Auto-configures [`PartitionedStreamBroker`] + [`SchemaCompatibilityGate`],
/// [`ObjectAclEngine`] (+ optional [`TransitKeyRing`] when secret is present), and
/// [`DurableExecutionJournal`] + [`TransactionalInboxDeduplicator`] (`linda.enterprise.stream_workflow_acl.*`).
pub struct EnterpriseStreamWorkflowAndAclAutoConfiguration;

impl AutoConfiguration for EnterpriseStreamWorkflowAndAclAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.stream_workflow_acl"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.stream_workflow_acl.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<PartitionedStreamBroker>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        if !context.contains::<PartitionedStreamBroker>() {
            let partitions = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.stream_workflow_acl.default-partitions",
                usize::from(DEFAULT_STREAM_PARTITIONS),
                "u16 in 1..=1024",
            )?;
            let max_attempts = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.stream_workflow_acl.max-delivery-attempts",
                usize::from(DEFAULT_MAX_DELIVERY_ATTEMPTS),
                "u8 in 1..=255",
            )?;
            let max_dlq = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.stream_workflow_acl.max-dlq-retention",
                DEFAULT_MAX_DLQ_RETENTION,
                "usize >= 1",
            )?;
            let Ok(parts_u16) = u16::try_from(partitions) else {
                return Err(linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.stream_workflow_acl.default-partitions".into(),
                        value: partitions.to_string(),
                        expected: "u16 in 1..=1024",
                    },
                ));
            };
            let Ok(attempts_u8) = u8::try_from(max_attempts) else {
                return Err(linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.stream_workflow_acl.max-delivery-attempts".into(),
                        value: max_attempts.to_string(),
                        expected: "u8 in 1..=255",
                    },
                ));
            };
            let mut broker = PartitionedStreamBroker::new();
            broker
                .create_topic("linda.domain.events", parts_u16, attempts_u8, max_dlq)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.stream_workflow_acl.default-partitions".into(),
                            value: format!(
                                "partitions={partitions},attempts={max_attempts},dlq={max_dlq}"
                            ),
                            expected:
                                "default-partitions in 1..=1024, max-delivery-attempts >= 1, max-dlq-retention >= 1",
                        },
                    )
                })?;
            context.register(broker)?;
        }

        if !context.contains::<SchemaCompatibilityGate>() {
            context.register(SchemaCompatibilityGate::new())?;
        }

        if !context.contains::<ObjectAclEngine>() {
            context.register(ObjectAclEngine::new())?;
        }

        if !context.contains::<TransitKeyRing>() {
            if let Some(secret) = env.get("linda.enterprise.stream_workflow_acl.transit-secret") {
                if !secret.trim().is_empty() {
                    let ring = TransitKeyRing::new("linda-default-transit", secret.as_bytes())
                        .map_err(|_| {
                            linda_core::ContextError::ConfigurationProperties(
                                ConfigurationPropertiesError::InvalidValue {
                                    key: "linda.enterprise.stream_workflow_acl.transit-secret"
                                        .into(),
                                    value: "****".into(),
                                    expected: "secret string of at least 16 UTF-8 bytes",
                                },
                            )
                        })?;
                    context.register(ring)?;
                }
            }
        }

        if !context.contains::<DurableExecutionJournal>() {
            let max_steps = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.stream_workflow_acl.max-journal-steps",
                DEFAULT_MAX_JOURNAL_STEPS,
                "usize >= 1",
            )?;
            let journal = DurableExecutionJournal::new("linda-bootstrap-journal", max_steps)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.stream_workflow_acl.max-journal-steps".into(),
                            value: max_steps.to_string(),
                            expected: "usize >= 1",
                        },
                    )
                })?;
            context.register(journal)?;
        }

        if !context.contains::<TransactionalInboxDeduplicator>() {
            let inbox_cap = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.stream_workflow_acl.inbox-capacity",
                DEFAULT_INBOX_CAPACITY,
                "usize >= 1",
            )?;
            let inbox_ttl_ms = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.stream_workflow_acl.inbox-ttl-ms",
                86_400_000,
                "u64 >= 1",
            )?;
            let inbox =
                TransactionalInboxDeduplicator::new(inbox_cap, inbox_ttl_ms).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.stream_workflow_acl.inbox-capacity".into(),
                            value: format!("cap={inbox_cap},ttl={inbox_ttl_ms}"),
                            expected: "inbox-capacity >= 1 and inbox-ttl-ms >= 1",
                        },
                    )
                })?;
            context.register(inbox)?;
        }

        Ok(())
    }
}

/// Auto-configures [`FencedTaskLockManager`] (distributed ShedLock/Quartz cron fencing),
/// [`QueryComplexityFirewall`] + [`PersistedQueryVault`] (GraphQL APQ & DoS firewall), and
/// [`OidcMultiIssuerVerifier`] (OIDC JWK rotation & RFC 8693 Token Exchange) from
/// `linda.enterprise.scheduler_graphql_oidc.*`.
pub struct EnterpriseSchedulerGraphqlAndOidcAutoConfiguration;

impl AutoConfiguration for EnterpriseSchedulerGraphqlAndOidcAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.scheduler_graphql_oidc"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals(
                    "linda.enterprise.scheduler_graphql_oidc.enabled",
                    "true",
                )
                .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<FencedTaskLockManager>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let max_locks = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.scheduler_graphql_oidc.max-task-locks",
            4_096,
            "1..=16384",
        )?;
        let lock_mgr = FencedTaskLockManager::new(max_locks).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.scheduler_graphql_oidc.max-task-locks".into(),
                    value: max_locks.to_string(),
                    expected: "integer in 1..=16384",
                },
            )
        })?;
        context.register(lock_mgr)?;

        if !context.contains::<QueryComplexityFirewall>() {
            let max_depth = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.scheduler_graphql_oidc.graphql-max-depth",
                10,
                "usize >= 1",
            )?;
            let max_aliases = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.scheduler_graphql_oidc.graphql-max-aliases",
                8,
                "usize >= 0",
            )?;
            let max_cost = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.scheduler_graphql_oidc.graphql-max-cost",
                1_000,
                "u64 >= 1",
            )?;
            let block_introspection = match env
                .get("linda.enterprise.scheduler_graphql_oidc.graphql-block-introspection")
            {
                Some(raw) => parse_boolean(
                    "linda.enterprise.scheduler_graphql_oidc.graphql-block-introspection",
                    raw,
                )
                .map_err(linda_core::ContextError::ConfigurationProperties)?,
                None => true,
            };
            let fw =
                QueryComplexityFirewall::new(max_depth, max_aliases, max_cost, block_introspection)
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                            ConfigurationPropertiesError::InvalidValue {
                                key: "linda.enterprise.scheduler_graphql_oidc.graphql-max-depth"
                                    .into(),
                                value: format!("depth={max_depth},cost={max_cost}"),
                                expected: "graphql-max-depth >= 1 and graphql-max-cost >= 1",
                            },
                        )
                    })?;
            context.register(fw)?;
        }

        if !context.contains::<PersistedQueryVault>() {
            let apq_cap = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.scheduler_graphql_oidc.apq-max-entries",
                2_048,
                "usize >= 1",
            )?;
            let apq = PersistedQueryVault::new(apq_cap, false).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.scheduler_graphql_oidc.apq-max-entries".into(),
                        value: apq_cap.to_string(),
                        expected: "usize >= 1",
                    },
                )
            })?;
            context.register(apq)?;
        }

        if !context.contains::<OidcMultiIssuerVerifier>() {
            let audience = env
                .get("linda.enterprise.scheduler_graphql_oidc.oidc-audience")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("api://linda-enterprise");
            let max_delegation = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.scheduler_graphql_oidc.oidc-max-delegation-depth",
                3,
                "usize >= 1",
            )?;
            let mut verifier =
                OidcMultiIssuerVerifier::new(audience, 30, max_delegation).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key:
                                "linda.enterprise.scheduler_graphql_oidc.oidc-max-delegation-depth"
                                    .into(),
                            value: max_delegation.to_string(),
                            expected: "non-empty audience and max-delegation-depth >= 1",
                        },
                    )
                })?;
            if let Some(secret) = env.get("linda.enterprise.scheduler_graphql_oidc.oidc-jwk-secret")
            {
                let trimmed = secret.trim();
                if !trimmed.is_empty() {
                    let issuer = env
                        .get("linda.enterprise.scheduler_graphql_oidc.oidc-issuer")
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("https://idp.linda.internal");
                    let kid = env
                        .get("linda.enterprise.scheduler_graphql_oidc.oidc-initial-kid")
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("kid-primary-v1");
                    let jwks =
                        JwkKeySetCache::new(issuer, kid, trimmed.as_bytes(), 15).map_err(|_| {
                            linda_core::ContextError::ConfigurationProperties(
                                ConfigurationPropertiesError::InvalidValue {
                                    key: "linda.enterprise.scheduler_graphql_oidc.oidc-jwk-secret"
                                        .into(),
                                    value: "****".into(),
                                    expected: "http(s):// issuer and oidc-jwk-secret >= 16 bytes",
                                },
                            )
                        })?;
                    verifier.register_issuer(jwks);
                }
            }
            let _ = MAX_TRACKED_TASK_LOCKS;
            context.register(verifier)?;
        }

        Ok(())
    }
}

/// Auto-configuration (#43) registering [`CipherPropertyResolver`], [`AtomicEpochConfigBus`],
/// [`RsocketStreamMultiplexer`], [`StompTopicBroker`], and [`DmnDecisionTable`] under
/// `linda.enterprise.config_rsocket_dmn.*` (surpassing `Spring Cloud Config` + `@RefreshScope`,
/// `Spring RSocket`, `Spring Messaging STOMP`, and `Camunda DMN` / `Drools`).
#[derive(Debug, Default)]
pub struct EnterpriseConfigBusRsocketAndDmnAutoConfiguration;

impl AutoConfiguration for EnterpriseConfigBusRsocketAndDmnAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.config_rsocket_dmn"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.config_rsocket_dmn.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<AtomicEpochConfigBus>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let key_ver_u64 = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.config_rsocket_dmn.cipher-key-version",
            1,
            "u32 >= 1",
        )?;
        let key_ver = u32::try_from(key_ver_u64).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.config_rsocket_dmn.cipher-key-version".into(),
                    value: key_ver_u64.to_string(),
                    expected: "u32 >= 1",
                },
            )
        })?;
        let max_interp = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.config_rsocket_dmn.max-interpolation-depth",
            8,
            "1..=32",
        )?;
        let secret_raw = env
            .get("linda.enterprise.config_rsocket_dmn.cipher-master-secret")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("linda-default-dev-cipher-master-key");
        let resolver =
            CipherPropertyResolver::new(key_ver, secret_raw.as_bytes(), max_interp).map_err(
                |_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.config_rsocket_dmn.cipher-master-secret".into(),
                            value: "****".into(),
                            expected:
                                "cipher-key-version >= 1, max-interpolation-depth in 1..=32, and cipher-master-secret >= 16 bytes",
                        },
                    )
                },
            )?;

        let max_epochs = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.config_rsocket_dmn.max-history-epochs",
            32,
            "usize >= 2",
        )?;
        let bus = AtomicEpochConfigBus::bootstrap(
            max_epochs,
            "autoconfigure-bootstrap",
            std::collections::BTreeMap::new(),
            &resolver,
        )
        .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.config_rsocket_dmn.max-history-epochs".into(),
                    value: max_epochs.to_string(),
                    expected: "usize >= 2",
                },
            )
        })?;
        if !context.contains::<CipherPropertyResolver>() {
            context.register(resolver)?;
        }
        context.register(bus)?;

        if !context.contains::<RsocketStreamMultiplexer>() {
            let max_streams = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.config_rsocket_dmn.rsocket-max-active-streams",
                1_024,
                "usize >= 1",
            )?;
            let enforce_lease =
                match env.get("linda.enterprise.config_rsocket_dmn.rsocket-enforce-lease") {
                    Some(raw) => parse_boolean(
                        "linda.enterprise.config_rsocket_dmn.rsocket-enforce-lease",
                        raw,
                    )
                    .map_err(linda_core::ContextError::ConfigurationProperties)?,
                    None => false,
                };
            let mux =
                RsocketStreamMultiplexer::new(true, max_streams, enforce_lease).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.config_rsocket_dmn.rsocket-max-active-streams"
                                .into(),
                            value: max_streams.to_string(),
                            expected: "usize >= 1",
                        },
                    )
                })?;
            context.register(mux)?;
        }

        if !context.contains::<StompTopicBroker>() {
            let max_acks = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.config_rsocket_dmn.stomp-max-pending-acks",
                4_096,
                "usize >= 1",
            )?;
            let max_redeliv = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.config_rsocket_dmn.stomp-max-redeliveries",
                3,
                "u32 >= 1",
            )?;
            let max_redeliv_u32 = u32::try_from(max_redeliv).unwrap_or(3);
            let stomp = StompTopicBroker::new(max_acks, max_redeliv_u32).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.config_rsocket_dmn.stomp-max-pending-acks".into(),
                        value: max_acks.to_string(),
                        expected: "stomp-max-pending-acks >= 1 and stomp-max-redeliveries >= 1",
                    },
                )
            })?;
            context.register(stomp)?;
        }

        if !context.contains::<DmnDecisionTable>() {
            let decision_id = env
                .get("linda.enterprise.config_rsocket_dmn.dmn-default-decision-id")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("enterprise-default-policy");
            let dmn = DmnDecisionTable::new(
                decision_id,
                DmnHitPolicy::Unique,
                vec!["tier".to_owned(), "amount".to_owned()],
            )
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.config_rsocket_dmn.dmn-default-decision-id".into(),
                        value: decision_id.to_owned(),
                        expected: "non-empty decision identifier",
                    },
                )
            })?;
            context.register(dmn)?;
        }

        Ok(())
    }
}

/// Auto-configuration registering injection-proof LDAP (`LdapSafeQueryBuilder`), XSW-safe SAML 2.0
/// (`Saml2AssertionVerifier`), Kerberos/SPNEGO (`SpnegoTicketValidator`), AMQP Quorum Queues &
/// Publisher Confirms (`AmqpQuorumBroker`), and `HAL-FORMS` Hypermedia (`HalResourceAssembler`).
pub struct EnterpriseIdentityAmqpAndHateoasAutoConfiguration;

impl AutoConfiguration for EnterpriseIdentityAmqpAndHateoasAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.identity_amqp_hateoas"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.identity_amqp_hateoas.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<Saml2AssertionVerifier>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        if !context.contains::<LdapSafeQueryBuilder>() {
            let base_dn = env
                .get("linda.enterprise.identity_amqp_hateoas.ldap-base-dn")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("DC=corp,DC=linda,DC=internal");
            let ldap = LdapSafeQueryBuilder::new(base_dn).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.identity_amqp_hateoas.ldap-base-dn".into(),
                        value: base_dn.to_owned(),
                        expected: "valid RFC 4514 Distinguished Name (e.g. DC=corp,DC=internal)",
                    },
                )
            })?;
            context.register(ldap)?;
        }

        let saml_issuer = env
            .get("linda.enterprise.identity_amqp_hateoas.saml-trusted-issuer")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("https://adfs.corp.linda.internal/adfs/services/trust");
        let saml_audience = env
            .get("linda.enterprise.identity_amqp_hateoas.saml-expected-audience")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("spn:linda-enterprise-api");
        let saml_acs = env
            .get("linda.enterprise.identity_amqp_hateoas.saml-acs-url")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("https://api.linda.internal/login/saml2/sso");
        let saml_skew = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.identity_amqp_hateoas.saml-clock-skew-secs",
            60,
            "0..=300",
        )?;
        let saml_replay_cap = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.identity_amqp_hateoas.saml-replay-cache-capacity",
            16_384,
            "usize >= 16",
        )?;
        let idp_secret = env
            .get("linda.enterprise.identity_amqp_hateoas.saml-idp-signing-secret")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("linda-default-dev-saml2-signing-secret");
        let saml = Saml2AssertionVerifier::new(
            saml_issuer,
            saml_audience,
            saml_acs,
            idp_secret.as_bytes(),
            saml_skew,
            saml_replay_cap,
        )
        .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.identity_amqp_hateoas.saml-idp-signing-secret".into(),
                    value: "****".into(),
                    expected:
                        "saml-idp-signing-secret >= 16 bytes, saml-clock-skew-secs <= 300, and saml-replay-cache-capacity >= 16",
                },
            )
        })?;
        context.register(saml)?;

        if !context.contains::<SpnegoTicketValidator>() {
            let spn = env
                .get("linda.enterprise.identity_amqp_hateoas.spnego-service-principal")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("HTTP/api.linda.internal@CORP.LINDA.INTERNAL");
            let min_kvno_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.identity_amqp_hateoas.spnego-min-kvno",
                1,
                "u32 >= 1",
            )?;
            let min_kvno = u32::try_from(min_kvno_u64).unwrap_or(1);
            let cbt = env
                .get("linda.enterprise.identity_amqp_hateoas.spnego-epa-cbt-hex")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let spnego = SpnegoTicketValidator::new(spn, min_kvno, cbt).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.identity_amqp_hateoas.spnego-service-principal"
                            .into(),
                        value: spn.to_owned(),
                        expected: "canonical SPN `HTTP/<fqdn>@<REALM>` and spnego-min-kvno >= 1",
                    },
                )
            })?;
            context.register(spnego)?;
        }

        if !context.contains::<AmqpQuorumBroker>() {
            let max_unconfirmed = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.identity_amqp_hateoas.amqp-max-unconfirmed",
                4_096,
                "1..=262144",
            )?;
            let poison_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.identity_amqp_hateoas.amqp-poison-delivery-limit",
                5,
                "1..=64",
            )?;
            let poison = u32::try_from(poison_u64).unwrap_or(65);
            let amqp = AmqpQuorumBroker::new(max_unconfirmed, poison).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.identity_amqp_hateoas.amqp-max-unconfirmed".into(),
                        value: max_unconfirmed.to_string(),
                        expected: "amqp-max-unconfirmed in 1..=262144 and amqp-poison-delivery-limit in 1..=64",
                    },
                )
            })?;
            context.register(amqp)?;
        }

        if !context.contains::<HalResourceAssembler>() {
            let base_uri = env
                .get("linda.enterprise.identity_amqp_hateoas.hal-base-uri")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("https://api.linda.internal");
            let hal = HalResourceAssembler::new(base_uri).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.identity_amqp_hateoas.hal-base-uri".into(),
                        value: base_uri.to_owned(),
                        expected: "http:// or https:// base URI",
                    },
                )
            })?;
            context.register(hal)?;
        }

        Ok(())
    }
}

/// Auto-configures [`SoapWsSecurityVerifier`] (OASIS WS-Security 1.1 + Zero-XXE + W3C MTOM),
/// [`FixSessionEngine`] (`FIX 4.4 / FIXT 1.1` session state machine),
/// [`Iso20022SettlementValidator`] (`pacs.008` + `ISO 13616 IBAN` + `ISO 17442 LEI` `MOD-97-10`),
/// and [`LocalityAwareDiscoveryRegistry`] (zone-aware discovery + split-brain self-preservation)
/// from `linda.enterprise.soap_fix_discovery.*`.
pub struct EnterpriseSoapFixAndDiscoveryAutoConfiguration;

impl AutoConfiguration for EnterpriseSoapFixAndDiscoveryAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.soap_fix_discovery"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.soap_fix_discovery.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<SoapWsSecurityVerifier>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let skew_secs = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.soap_fix_discovery.wsse-clock-skew-secs",
            60,
            "0..=900",
        )?;
        let nonce_cap = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.soap_fix_discovery.wsse-nonce-replay-capacity",
            8_192,
            "1..=1000000",
        )?;
        let mtom_part_max = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.soap_fix_discovery.mtom-max-attachment-bytes",
            10_485_760,
            ">= 1024",
        )?;
        let mtom_total_max = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.soap_fix_discovery.mtom-max-total-bytes",
            52_428_800,
            ">= mtom-max-attachment-bytes",
        )?;
        let xml_depth = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.soap_fix_discovery.wsse-max-xml-depth",
            32,
            "4..=256",
        )?;
        let wsse_secret = env
            .get("linda.enterprise.soap_fix_discovery.wsse-shared-secret")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("linda-default-wsse-capital-markets-secret");
        let mut trusted_thumbprints = std::collections::BTreeSet::new();
        if let Some(csv) = env.get("linda.enterprise.soap_fix_discovery.wsse-x509-thumbprints") {
            for item in csv.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                trusted_thumbprints.insert(item.to_ascii_lowercase());
            }
        }
        let wsse_policy = SoapWsSecurityPolicy {
            clock_skew_secs: skew_secs,
            nonce_replay_capacity: nonce_cap,
            shared_secret: wsse_secret.to_owned(),
            trusted_x509_thumbprints: trusted_thumbprints,
            mtom_max_attachment_bytes: mtom_part_max,
            mtom_max_total_bytes: mtom_total_max,
            max_xml_depth: xml_depth,
        };
        let wsse_verifier = SoapWsSecurityVerifier::new(wsse_policy).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.soap_fix_discovery.wsse-shared-secret".into(),
                    value: "****".to_owned(),
                    expected: "wsse-shared-secret >= 16 bytes, clock-skew <= 900s, and valid MTOM/XML limits",
                },
            )
        })?;
        context.register(wsse_verifier)?;

        if !context.contains::<FixSessionEngine>() {
            let sender = env
                .get("linda.enterprise.soap_fix_discovery.fix-sender-comp-id")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("LINDA_GATEWAY");
            let target = env
                .get("linda.enterprise.soap_fix_discovery.fix-target-comp-id")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("EUROCLEAR_CORE");
            let hb_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.soap_fix_discovery.fix-heartbeat-interval-secs",
                30,
                "1..=300",
            )?;
            let hb = u32::try_from(hb_u64).unwrap_or(301);
            let fix = FixSessionEngine::new(sender, target, hb).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.soap_fix_discovery.fix-heartbeat-interval-secs"
                            .into(),
                        value: hb_u64.to_string(),
                        expected: "fix-heartbeat-interval-secs in 1..=300 and non-empty CompIDs",
                    },
                )
            })?;
            context.register(fix)?;
        }

        if !context.contains::<Iso20022SettlementValidator>() {
            context.register(Iso20022SettlementValidator::new())?;
        }

        if !context.contains::<LocalityAwareDiscoveryRegistry>() {
            let lease_ttl_ms = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.soap_fix_discovery.discovery-lease-ttl-ms",
                15_000,
                "500..=300000",
            )?;
            let panic_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.soap_fix_discovery.discovery-panic-threshold-bps",
                8_500,
                "1000..=10000",
            )?;
            let panic_bps = u16::try_from(panic_u64).unwrap_or(0);
            let disc_policy = DiscoveryRegistryPolicy {
                lease_ttl_ms,
                panic_threshold_bps: panic_bps,
                consecutive_5xx_threshold: 3,
                base_eject_ms: 10_000,
                max_eject_ms: 120_000,
                min_healthy_per_zone: 1,
            };
            let registry = LocalityAwareDiscoveryRegistry::new(disc_policy).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.soap_fix_discovery.discovery-panic-threshold-bps"
                            .into(),
                        value: panic_u64.to_string(),
                        expected: "discovery-lease-ttl-ms in 500..=300000 and panic-threshold-bps in 1000..=10000",
                    },
                )
            })?;
            context.register(registry)?;
        }

        Ok(())
    }
}

/// Auto-configures [`Mqtt5SharedSubscriptionBroker`] (`MQTT v5.0` Shared Subscriptions, Topic Aliases & `QoS 2`),
/// [`CoapExchangeDeduplicator`] (`RFC 7252 / RFC 7959 CoAP Block1`),
/// [`OpcUaMonitoredItemFilter`] (`IEC 62541 OPC UA` Deadband & Sequence Guard),
/// [`SmartOnFhirScopeAuthorizer`] (`HL7 FHIR R4` + `SMART-on-FHIR v2` Compartment Guard),
/// and [`CryptoAgilityPolicyGate`] (`NIST FIPS 203 ML-KEM-768` + `FIPS 204 ML-DSA-65` Hybrid PQC)
/// from `linda.enterprise.iot_edi_pqc.*`.
pub struct EnterpriseIotEdiAndPqcAutoConfiguration;

impl AutoConfiguration for EnterpriseIotEdiAndPqcAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.iot_edi_pqc"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.iot_edi_pqc.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<Mqtt5SharedSubscriptionBroker>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let pqc_pepper = env
            .get("linda.enterprise.iot_edi_pqc.pqc-signing-pepper-secret")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("linda-default-pqc-mldsa65-signing-pepper");
        if pqc_pepper.len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.iot_edi_pqc.pqc-signing-pepper-secret".into(),
                    value: "****".to_owned(),
                    expected:
                        "pqc-signing-pepper-secret >= 16 bytes for conjunctive Ed25519+ML-DSA-65",
                },
            ));
        }

        let alias_max_u64 = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.iot_edi_pqc.mqtt5-topic-alias-maximum",
            64,
            "1..=65535",
        )?;
        let alias_max = u16::try_from(alias_max_u64).unwrap_or(0);
        let inflight_qos2 = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.iot_edi_pqc.mqtt5-max-inflight-qos2",
            1_024,
            "1..=65535",
        )?;
        let mqtt_broker =
            Mqtt5SharedSubscriptionBroker::new(alias_max, inflight_qos2).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.iot_edi_pqc.mqtt5-topic-alias-maximum".into(),
                        value: alias_max_u64.to_string(),
                        expected:
                            "mqtt5-topic-alias-maximum in 1..=65535 and inflight-qos2 in 1..=65535",
                    },
                )
            })?;
        context.register(mqtt_broker)?;

        if !context.contains::<CoapExchangeDeduplicator>() {
            let dedup_cap = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.iot_edi_pqc.coap-dedup-capacity",
                4_096,
                ">= 1",
            )?;
            let max_block_bytes = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.iot_edi_pqc.coap-max-reassembly-bytes",
                65_536,
                ">= 16",
            )?;
            let coap = CoapExchangeDeduplicator::new(dedup_cap, max_block_bytes).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.iot_edi_pqc.coap-max-reassembly-bytes".into(),
                        value: max_block_bytes.to_string(),
                        expected: "coap-dedup-capacity >= 1 and coap-max-reassembly-bytes >= 16",
                    },
                )
            })?;
            context.register(coap)?;
        }

        if !context.contains::<OpcUaMonitoredItemFilter>() {
            let deadband_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.iot_edi_pqc.opcua-percent-deadband-bps",
                100,
                "0..=10000",
            )?;
            let deadband_bps = u16::try_from(deadband_u64).unwrap_or(10_001);
            let opcua =
                OpcUaMonitoredItemFilter::new(0, 100_000_000, deadband_bps).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.iot_edi_pqc.opcua-percent-deadband-bps".into(),
                            value: deadband_u64.to_string(),
                            expected: "opcua-percent-deadband-bps in 0..=10000",
                        },
                    )
                })?;
            context.register(opcua)?;
        }

        if !context.contains::<SmartOnFhirScopeAuthorizer>() {
            let default_scopes = env
                .get("linda.enterprise.iot_edi_pqc.fhir-default-scopes")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("system/Patient.rs system/Observation.rs");
            context.register(SmartOnFhirScopeAuthorizer::new(default_scopes, None))?;
        }

        if !context.contains::<CryptoAgilityPolicyGate>() {
            let require_pqc = match env.get("linda.enterprise.iot_edi_pqc.require-pqc-hybrid") {
                Some(raw) => parse_boolean("linda.enterprise.iot_edi_pqc.require-pqc-hybrid", raw)
                    .map_err(linda_core::ContextError::ConfigurationProperties)?,
                None => true,
            };
            let rot_days_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.iot_edi_pqc.pqc-max-key-rotation-days",
                90,
                "1..=365",
            )?;
            let rot_days = u32::try_from(rot_days_u64).unwrap_or(0);
            let gate = CryptoAgilityPolicyGate::new(require_pqc, rot_days).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.iot_edi_pqc.pqc-max-key-rotation-days".into(),
                        value: rot_days_u64.to_string(),
                        expected: "pqc-max-key-rotation-days in 1..=365",
                    },
                )
            })?;
            context.register(gate)?;
        }

        Ok(())
    }
}

/// Spring-grade auto-configuration for ISO 8583 Card Payments + 3GPP Diameter OCS,
/// IETF RFC 9334 RATS TEE Remote Attestation + SD-JWT Selective Disclosure, and
/// OCPP 2.0.1 EV Smart Charging + IEC 61850-8-1 Substation GOOSE Protection.
pub struct EnterprisePaymentsAttestationAndGridAutoConfiguration;

impl AutoConfiguration for EnterprisePaymentsAttestationAndGridAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.payments_attestation_grid"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals(
                    "linda.enterprise.payments_attestation_grid.enabled",
                    "true",
                )
                .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<Iso8583BitmapMessageCodec>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let goose_secret = env
            .get("linda.enterprise.payments_attestation_grid.goose-iec62351-hmac-secret")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("linda-default-iec62351-substation-hmac-key");
        if goose_secret.len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.payments_attestation_grid.goose-iec62351-hmac-secret"
                        .into(),
                    value: "****".to_owned(),
                    expected:
                        "goose-iec62351-hmac-secret >= 16 bytes for IEC 62351-6 GOOSE authentication",
                },
            ));
        }

        let ocmf_secret = env
            .get("linda.enterprise.payments_attestation_grid.ocmf-signing-secret")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("linda-default-ocmf-fiscal-meter-secret");
        if ocmf_secret.len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.payments_attestation_grid.ocmf-signing-secret".into(),
                    value: "****".to_owned(),
                    expected: "ocmf-signing-secret >= 16 bytes for OCMF fiscal meter verification",
                },
            ));
        }

        let forbid_track2 =
            match env.get("linda.enterprise.payments_attestation_grid.iso8583-forbid-raw-track2") {
                Some(raw) => parse_boolean(
                    "linda.enterprise.payments_attestation_grid.iso8583-forbid-raw-track2",
                    raw,
                )
                .map_err(linda_core::ContextError::ConfigurationProperties)?,
                None => true,
            };
        context.register(Iso8583BitmapMessageCodec::new(forbid_track2))?;

        if !context.contains::<DukptCounterGuard>() {
            let dukpt_max_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.payments_attestation_grid.dukpt-max-counter",
                u64::from(DUKPT_MAX_COUNTER),
                "1..=2097151",
            )?;
            let dukpt_max = u32::try_from(dukpt_max_u64).unwrap_or(0);
            let dukpt = DukptCounterGuard::new(dukpt_max, 4_096).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.payments_attestation_grid.dukpt-max-counter".into(),
                        value: dukpt_max_u64.to_string(),
                        expected: "dukpt-max-counter in 1..=2097151",
                    },
                )
            })?;
            context.register(dukpt)?;
        }

        if !context.contains::<Diameter3gppRoRfSessionEngine>() {
            let slice_units = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.payments_attestation_grid.diameter-max-quota-slice-units",
                10_000,
                ">= 1",
            )?;
            let diameter = Diameter3gppRoRfSessionEngine::new(slice_units).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.payments_attestation_grid.diameter-max-quota-slice-units"
                            .into(),
                        value: slice_units.to_string(),
                        expected: "diameter-max-quota-slice-units >= 1",
                    },
                )
            })?;
            context.register(diameter)?;
        }

        if !context.contains::<TeeAttestationQuoteVerifier>() {
            let min_svn_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.payments_attestation_grid.rats-min-tcb-svn",
                16,
                ">= 1",
            )?;
            let min_svn = u32::try_from(min_svn_u64).unwrap_or(0);
            let quote_age = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.payments_attestation_grid.rats-max-quote-age-secs",
                300,
                ">= 1",
            )?;
            let meas_csv = env
                .get("linda.enterprise.payments_attestation_grid.rats-trusted-measurements")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08");
            let meas_list: Vec<String> = meas_csv
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            let verifier = TeeAttestationQuoteVerifier::new(min_svn, quote_age, meas_list)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.payments_attestation_grid.rats-min-tcb-svn"
                                .into(),
                            value: min_svn_u64.to_string(),
                            expected:
                                "rats-min-tcb-svn >= 1, quote-age >= 1, and >=32-hex measurement",
                        },
                    )
                })?;
            context.register(verifier)?;
        }

        if !context.contains::<SelectiveDisclosureSdJwtBbsEngine>() {
            let decoys = parse_runtime_usize_prop(
                &env,
                "linda.enterprise.payments_attestation_grid.sd-jwt-decoy-count",
                4,
                "0..=64",
            )?;
            let sd_jwt = SelectiveDisclosureSdJwtBbsEngine::new(decoys).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.payments_attestation_grid.sd-jwt-decoy-count".into(),
                        value: decoys.to_string(),
                        expected: "sd-jwt-decoy-count in 0..=64",
                    },
                )
            })?;
            context.register(sd_jwt)?;
        }

        if !context.contains::<Ocpp201SmartChargingController>() {
            let feeder_u64 = parse_runtime_u64_prop(
                &env,
                "linda.enterprise.payments_attestation_grid.ocpp-feeder-max-deci-amps",
                320,
                "1..=100000",
            )?;
            let feeder_da = i32::try_from(feeder_u64).unwrap_or(0);
            let ocpp =
                Ocpp201SmartChargingController::new(feeder_da, ocmf_secret).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.payments_attestation_grid.ocpp-feeder-max-deci-amps"
                                .into(),
                            value: feeder_u64.to_string(),
                            expected: "ocpp-feeder-max-deci-amps in 1..=100000",
                        },
                    )
                })?;
            context.register(ocpp)?;
        }

        if !context.contains::<Iec61850GooseProtectionRelay>() {
            let relay = Iec61850GooseProtectionRelay::new(goose_secret).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key:
                            "linda.enterprise.payments_attestation_grid.goose-iec62351-hmac-secret"
                                .into(),
                        value: "****".to_owned(),
                        expected: "goose-iec62351-hmac-secret >= 16 bytes",
                    },
                )
            })?;
            context.register(relay)?;
        }

        Ok(())
    }
}

/// Auto-configures Automotive/Space Avionics (`AutosarSecOcCanFdVerifier`, `SomeIpServiceDiscoveryEngine`,
/// and `CcsdsSpacePacketTelemetryEngine`), Supply-Chain Transparency & eIDAS 2.0 Timestamping
/// (`RekorMerkleInclusionVerifier`, `InTotoSlsaProvenanceGate`, and `Rfc3161QualifiedTimestampVerifier`),
/// and 5G Open RAN / Carrier SDN (`Ieee1588PtpBoundaryServo`, `PfcpN4UpfSessionEngine`, and
/// `OranE2SmKpmIndicationGuard`) from `linda.enterprise.avionics_supplychain_oran.*`.
pub struct EnterpriseAvionicsSupplyChainAndOranAutoConfiguration;

impl AutoConfiguration for EnterpriseAvionicsSupplyChainAndOranAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.avionics_supplychain_oran"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals(
                    "linda.enterprise.avionics_supplychain_oran.enabled",
                    "true",
                )
                .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<AutosarSecOcCanFdVerifier>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let secoc_mac_bits: u8 =
            match env.get("linda.enterprise.avionics_supplychain_oran.secoc-truncated-mac-bits") {
                Some(raw) => raw.trim().parse().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.avionics_supplychain_oran.secoc-truncated-mac-bits"
                            .into(),
                        value: raw.to_owned(),
                        expected: "byte-aligned integer in 24..=64",
                    },
                )
                })?,
                None => 32,
            };
        let secoc_key = env
            .get("linda.enterprise.avionics_supplychain_oran.secoc-ecu-secret")
            .unwrap_or("linda-default-autosar-secoc-ecu-key-2026");
        if secoc_key.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.avionics_supplychain_oran.secoc-ecu-secret".into(),
                    value: "****".to_owned(),
                    expected: "secoc-ecu-secret >= 16 bytes",
                },
            ));
        }

        let someip_ttl_secs: u32 =
            match env.get("linda.enterprise.avionics_supplychain_oran.someip-offer-ttl-secs") {
                Some(raw) => raw.trim().parse().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.avionics_supplychain_oran.someip-offer-ttl-secs"
                                .into(),
                            value: raw.to_owned(),
                            expected: "integer in 1..=86400",
                        },
                    )
                })?,
                None => 30,
            };

        let ccsds_apids_raw = env
            .get("linda.enterprise.avionics_supplychain_oran.ccsds-allowed-apids")
            .unwrap_or("298,512");
        let mut ccsds_apids = Vec::new();
        for part in ccsds_apids_raw.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let apid: u16 = trimmed.parse().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.avionics_supplychain_oran.ccsds-allowed-apids"
                            .into(),
                        value: ccsds_apids_raw.to_owned(),
                        expected: "comma-separated 11-bit APIDs in 0..=2046",
                    },
                )
            })?;
            ccsds_apids.push(apid);
        }

        let slsa_builders: Vec<String> = env
            .get("linda.enterprise.avionics_supplychain_oran.slsa-trusted-builders")
            .unwrap_or("https://github.com/slsa-framework/slsa-github-generator/.github/workflows/builder_rust_slsa3.yml@refs/tags/v2.1.0")
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        let fulcio_issuer = env
            .get("linda.enterprise.avionics_supplychain_oran.fulcio-oidc-issuer")
            .unwrap_or("https://token.actions.githubusercontent.com");
        let fulcio_workflow_prefix = env
            .get("linda.enterprise.avionics_supplychain_oran.fulcio-workflow-prefix")
            .unwrap_or("https://github.com/Sergiio12/linda-framework/");

        let qtsa_oids: Vec<String> = env
            .get("linda.enterprise.avionics_supplychain_oran.qtsa-allowed-policy-oids")
            .unwrap_or("0.4.0.2023.1.1")
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        let qtsa_max_skew_secs: u64 = match env
            .get("linda.enterprise.avionics_supplychain_oran.qtsa-max-skew-secs")
        {
            Some(raw) => raw.trim().parse().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.avionics_supplychain_oran.qtsa-max-skew-secs".into(),
                        value: raw.to_owned(),
                        expected: "unsigned integer seconds",
                    },
                )
            })?,
            None => 120,
        };
        let qtsa_secret = env
            .get("linda.enterprise.avionics_supplychain_oran.qtsa-signing-secret")
            .unwrap_or("linda-default-eidas2-qtsa-signing-secret-2026");
        if qtsa_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.avionics_supplychain_oran.qtsa-signing-secret".into(),
                    value: "****".to_owned(),
                    expected: "qtsa-signing-secret >= 16 bytes",
                },
            ));
        }

        let ptp_phase_budget_ns: i64 = match env
            .get("linda.enterprise.avionics_supplychain_oran.ptp-max-phase-error-ns")
        {
            Some(raw) => raw.trim().parse().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.avionics_supplychain_oran.ptp-max-phase-error-ns"
                            .into(),
                        value: raw.to_owned(),
                        expected: "integer nanoseconds in 50..=1_000_000",
                    },
                )
            })?,
            None => ITU_G8275_MAX_PHASE_ERROR_NS,
        };
        let oran_conflict_window_ms: u64 = match env
            .get("linda.enterprise.avionics_supplychain_oran.oran-ric-conflict-window-ms")
        {
            Some(raw) => raw.trim().parse().map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key:
                            "linda.enterprise.avionics_supplychain_oran.oran-ric-conflict-window-ms"
                                .into(),
                        value: raw.to_owned(),
                        expected: "integer milliseconds in 10..=600_000",
                    },
                )
            })?,
            None => 500,
        };

        if !context.contains::<AutosarSecOcCanFdVerifier>() {
            let secoc =
                AutosarSecOcCanFdVerifier::new(secoc_key, secoc_mac_bits).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.avionics_supplychain_oran.secoc-truncated-mac-bits"
                                .into(),
                            value: secoc_mac_bits.to_string(),
                            expected: "byte-aligned integer in 24..=64",
                        },
                    )
                })?;
            context.register(secoc)?;
        }
        if !context.contains::<SomeIpServiceDiscoveryEngine>() {
            let someip = SomeIpServiceDiscoveryEngine::new(someip_ttl_secs).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.avionics_supplychain_oran.someip-offer-ttl-secs"
                            .into(),
                        value: someip_ttl_secs.to_string(),
                        expected: "integer in 1..=86400",
                    },
                )
            })?;
            context.register(someip)?;
        }
        if !context.contains::<CcsdsSpacePacketTelemetryEngine>() {
            let ccsds = CcsdsSpacePacketTelemetryEngine::new(ccsds_apids).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.avionics_supplychain_oran.ccsds-allowed-apids"
                            .into(),
                        value: ccsds_apids_raw.to_owned(),
                        expected: "non-empty APIDs in 0..=2046",
                    },
                )
            })?;
            context.register(ccsds)?;
        }
        if !context.contains::<RekorMerkleInclusionVerifier>() {
            context.register(RekorMerkleInclusionVerifier::new())?;
        }
        if !context.contains::<InTotoSlsaProvenanceGate>() {
            let slsa =
                InTotoSlsaProvenanceGate::new(slsa_builders, fulcio_issuer, fulcio_workflow_prefix)
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.avionics_supplychain_oran.slsa-trusted-builders"
                            .into(),
                        value: "invalid".to_owned(),
                        expected: "non-empty SLSA L3 builder URI list",
                    },
                )
                    })?;
            context.register(slsa)?;
        }
        if !context.contains::<Rfc3161QualifiedTimestampVerifier>() {
            let qtsa =
                Rfc3161QualifiedTimestampVerifier::new(qtsa_oids, qtsa_max_skew_secs, qtsa_secret)
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                            ConfigurationPropertiesError::InvalidValue {
                                key:
                                    "linda.enterprise.avionics_supplychain_oran.qtsa-signing-secret"
                                        .into(),
                                value: "****".to_owned(),
                                expected: "valid QTSA policy OIDs and secret >= 16 bytes",
                            },
                        )
                    })?;
            context.register(qtsa)?;
        }
        if !context.contains::<Ieee1588PtpBoundaryServo>() {
            let ptp = Ieee1588PtpBoundaryServo::new(ptp_phase_budget_ns).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.avionics_supplychain_oran.ptp-max-phase-error-ns"
                            .into(),
                        value: ptp_phase_budget_ns.to_string(),
                        expected: "integer nanoseconds in 50..=1_000_000",
                    },
                )
            })?;
            context.register(ptp)?;
        }
        if !context.contains::<PfcpN4UpfSessionEngine>() {
            context.register(PfcpN4UpfSessionEngine::new())?;
        }
        if !context.contains::<OranE2SmKpmIndicationGuard>() {
            let ric = OranE2SmKpmIndicationGuard::new(oran_conflict_window_ms).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key:
                            "linda.enterprise.avionics_supplychain_oran.oran-ric-conflict-window-ms"
                                .into(),
                        value: oran_conflict_window_ms.to_string(),
                        expected: "integer milliseconds in 10..=600_000",
                    },
                )
            })?;
            context.register(ric)?;
        }

        Ok(())
    }
}

/// Auto-configuration for OMG DDS-RTPS v2.5 / ROS 2 Robotics (`DdsQosHistoryAndDeadlineEngine`,
/// `DdsSecurityPermissionsGuard`), FIX SBE v2.0 / NASDAQ ITCH-OUCH 5.0 & Deterministic L3 Order Book
/// (`Itch50Ouch50Gateway`, `DeterministicL3OrderBook`), and OPRF Private Set Intersection +
/// Additive Homomorphic MPC (`OprfPrivateSetIntersectionEngine`, `AdditiveHomomorphicTallyEngine`)
/// under `linda.enterprise.robotics_hft_mpc.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseRoboticsHftAndMpcPrivacyAutoConfiguration;

impl AutoConfiguration for EnterpriseRoboticsHftAndMpcPrivacyAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.robotics_hft_mpc"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.robotics_hft_mpc.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<DeterministicL3OrderBook>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let keep_last_depth = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.robotics_hft_mpc.dds-keep-last-depth",
            16,
            "usize in 1..=4096",
        )?;
        let deadline_us = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.robotics_hft_mpc.dds-deadline-us",
            1_000,
            "u64 > 0",
        )?;
        let dds_secret = env
            .get("linda.enterprise.robotics_hft_mpc.dds-permissions-secret")
            .unwrap_or("linda-default-sros2-dds-permissions-ca-secret");
        if dds_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.robotics_hft_mpc.dds-permissions-secret".into(),
                    value: "****".to_owned(),
                    expected: "dds-permissions-secret >= 16 bytes",
                },
            ));
        }

        let lob_symbol = env
            .get("linda.enterprise.robotics_hft_mpc.lob-primary-symbol")
            .unwrap_or("LINDA.EQ");
        let lob_stp = match env.get("linda.enterprise.robotics_hft_mpc.lob-stp-enabled") {
            Some(raw) => parse_boolean("linda.enterprise.robotics_hft_mpc.lob-stp-enabled", raw)
                .map_err(linda_core::ContextError::ConfigurationProperties)?,
            None => true,
        };

        let psi_min_k = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.robotics_hft_mpc.psi-min-cohort-k",
            5,
            "usize >= 2",
        )?;
        let psi_secret = env
            .get("linda.enterprise.robotics_hft_mpc.psi-oprf-secret")
            .unwrap_or("linda-default-mpc-psi-oprf-secret-key-2026");
        if psi_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.robotics_hft_mpc.psi-oprf-secret".into(),
                    value: "****".to_owned(),
                    expected: "psi-oprf-secret >= 16 bytes",
                },
            ));
        }
        let mpc_max_contrib = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.robotics_hft_mpc.homomorphic-max-contribution",
            1_000_000,
            "u64 >= 1",
        )?;

        if !context.contains::<DdsQosHistoryAndDeadlineEngine>() {
            let qos = DdsQosProfile::safety_critical_control(keep_last_depth, deadline_us)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.robotics_hft_mpc.dds-keep-last-depth".into(),
                            value: keep_last_depth.to_string(),
                            expected: "dds-keep-last-depth in 1..=4096 and dds-deadline-us > 0",
                        },
                    )
                })?;
            let dds_engine = DdsQosHistoryAndDeadlineEngine::new(qos).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.robotics_hft_mpc.dds-deadline-us".into(),
                        value: deadline_us.to_string(),
                        expected: "dds-deadline-us > 0",
                    },
                )
            })?;
            context.register(dds_engine)?;
        }
        if !context.contains::<DdsSecurityPermissionsGuard>() {
            let guard =
                DdsSecurityPermissionsGuard::new(dds_secret.trim().as_bytes()).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.robotics_hft_mpc.dds-permissions-secret".into(),
                            value: "****".to_owned(),
                            expected: "dds-permissions-secret >= 16 bytes",
                        },
                    )
                })?;
            context.register(guard)?;
        }
        if !context.contains::<Itch50Ouch50Gateway>() {
            context.register(Itch50Ouch50Gateway::new())?;
        }
        if !context.contains::<DeterministicL3OrderBook>() {
            let lob = DeterministicL3OrderBook::new(lob_symbol, lob_stp).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.robotics_hft_mpc.lob-primary-symbol".into(),
                        value: lob_symbol.to_owned(),
                        expected: "non-empty ticker symbol",
                    },
                )
            })?;
            context.register(lob)?;
        }
        if !context.contains::<OprfPrivateSetIntersectionEngine>() {
            let psi =
                OprfPrivateSetIntersectionEngine::new(psi_secret.trim().as_bytes(), psi_min_k)
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                            ConfigurationPropertiesError::InvalidValue {
                                key: "linda.enterprise.robotics_hft_mpc.psi-min-cohort-k".into(),
                                value: psi_min_k.to_string(),
                                expected: "psi-min-cohort-k >= 2",
                            },
                        )
                    })?;
            context.register(psi)?;
        }
        if !context.contains::<AdditiveHomomorphicTallyEngine>() {
            let tally =
                AdditiveHomomorphicTallyEngine::new(psi_secret.trim().as_bytes(), mpc_max_contrib)
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                            ConfigurationPropertiesError::InvalidValue {
                                key:
                                    "linda.enterprise.robotics_hft_mpc.homomorphic-max-contribution"
                                        .into(),
                                value: mpc_max_contrib.to_string(),
                                expected: "homomorphic-max-contribution >= 1",
                            },
                        )
                    })?;
            context.register(tally)?;
        }

        Ok(())
    }
}

/// Auto-configures NEMA DICOM PS3.5/PS3.10/PS3.15 PACS Medical Imaging (`DicomExplicitVrCodec`,
/// `HipaaSafeHarborDeIdentifier`, `DicomWebStowWadoMultipartEngine`), ASHRAE 135 `BACnet/IP` +
/// CSA `Matter 1.3` + `KNXnet/IP` Building Automation (`BacnetIpPriorityArrayEngine`,
/// `MatterFabricAclAndWindowGuard`, `KnxNetIpGroupTelegramCodec`), and CNCF `OpenFeature v1.x` +
/// `CUPED` + `mSPRT` Causal Experimentation (`OpenFeatureContextEvaluator`,
/// `SrmAndCupedExperimentAnalyzer`) under `linda.enterprise.dicom_building_experiment.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseDicomBuildingAndExperimentAutoConfiguration;

impl AutoConfiguration for EnterpriseDicomBuildingAndExperimentAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.dicom_building_experiment"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals(
                    "linda.enterprise.dicom_building_experiment.enabled",
                    "true",
                )
                .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<HipaaSafeHarborDeIdentifier>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let dicom_secret = env
            .get("linda.enterprise.dicom_building_experiment.dicom-uid-hmac-secret")
            .unwrap_or("linda-default-dicom-hipaa-uid-hmac-key-2026");
        if dicom_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.dicom_building_experiment.dicom-uid-hmac-secret".into(),
                    value: "****".to_owned(),
                    expected: "dicom-uid-hmac-secret >= 16 bytes",
                },
            ));
        }

        let dicom_date_offset_days: i32 =
            match env.get("linda.enterprise.dicom_building_experiment.dicom-date-shift-days") {
                Some(raw) => raw.trim().parse::<i32>().map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.dicom_building_experiment.dicom-date-shift-days"
                                .into(),
                            value: raw.to_owned(),
                            expected: "i32 in -3650..=3650",
                        },
                    )
                })?,
                None => -120,
            };

        let dicomweb_boundary = env
            .get("linda.enterprise.dicom_building_experiment.dicomweb-boundary")
            .unwrap_or("linda_dicomweb_stow_2026");

        let matter_fabric_id = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.dicom_building_experiment.matter-fabric-id",
            0x4C49_4E44_4135_3001,
            "u64 > 0",
        )?;
        let matter_secret = env
            .get("linda.enterprise.dicom_building_experiment.matter-noc-signing-secret")
            .unwrap_or("linda-default-matter-fabric-noc-ca-secret-2026");
        if matter_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.dicom_building_experiment.matter-noc-signing-secret"
                        .into(),
                    value: "****".to_owned(),
                    expected: "matter-noc-signing-secret >= 16 bytes",
                },
            ));
        }

        let openfeature_layer = env
            .get("linda.enterprise.dicom_building_experiment.openfeature-layer-id")
            .unwrap_or("linda-core-checkout-layer");
        let srm_critical_milli_chi2 = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.dicom_building_experiment.srm-critical-milli-chi2",
            DEFAULT_SRM_CRITICAL_MILLI_CHI2,
            "u64 > 0",
        )?;
        let msprt_tau_bps = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.dicom_building_experiment.msprt-tau-sq-bps",
            400,
            "u64 in 1..=10000",
        )?;

        if !(-3_650..=3_650).contains(&dicom_date_offset_days) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.dicom_building_experiment.dicom-date-shift-days".into(),
                    value: dicom_date_offset_days.to_string(),
                    expected: "dicom-date-shift-days in -3650..=3650",
                },
            ));
        }

        let b_trimmed = dicomweb_boundary.trim();
        if !(8..=64).contains(&b_trimmed.len())
            || !b_trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.dicom_building_experiment.dicomweb-boundary".into(),
                    value: dicomweb_boundary.to_owned(),
                    expected: "ASCII alphanumeric/hyphen/underscore boundary (8..=64 chars)",
                },
            ));
        }

        if srm_critical_milli_chi2 == 0 || !(1..=10_000).contains(&msprt_tau_bps) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.dicom_building_experiment.msprt-tau-sq-bps".into(),
                    value: msprt_tau_bps.to_string(),
                    expected: "srm-critical-milli-chi2 > 0 and msprt-tau-sq-bps in 1..=10000",
                },
            ));
        }

        if !context.contains::<DicomExplicitVrCodec>() {
            context.register(DicomExplicitVrCodec)?;
        }
        if !context.contains::<HipaaSafeHarborDeIdentifier>() {
            let deid =
                HipaaSafeHarborDeIdentifier::new(dicom_secret.trim().as_bytes()).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.dicom_building_experiment.dicom-uid-hmac-secret"
                                .into(),
                            value: "****".to_owned(),
                            expected: "dicom-uid-hmac-secret >= 16 bytes",
                        },
                    )
                })?;
            context.register(deid)?;
        }
        if !context.contains::<DicomWebStowWadoMultipartEngine>() {
            context.register(DicomWebStowWadoMultipartEngine::new())?;
        }
        if !context.contains::<BacnetIpPriorityArrayEngine>() {
            context.register(BacnetIpPriorityArrayEngine::new())?;
        }
        if !context.contains::<MatterFabricAclAndWindowGuard>() {
            let matter = MatterFabricAclAndWindowGuard::new();
            let _ = matter_fabric_id;
            context.register(matter)?;
        }
        if !context.contains::<KnxNetIpGroupTelegramCodec>() {
            context.register(KnxNetIpGroupTelegramCodec)?;
        }
        if !context.contains::<OpenFeatureContextEvaluator>() {
            let evaluator = OpenFeatureContextEvaluator::new(openfeature_layer, "control")
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.dicom_building_experiment.openfeature-layer-id"
                                .into(),
                            value: openfeature_layer.to_owned(),
                            expected: "non-empty OpenFeature layer ID",
                        },
                    )
                })?;
            context.register(evaluator)?;
        }
        if !context.contains::<SrmAndCupedExperimentAnalyzer>() {
            context.register(SrmAndCupedExperimentAnalyzer)?;
        }

        Ok(())
    }
}

/// Auto-configuration for Industrial Fieldbus & IEEE 802.1Qbv TSN (`EtherCatLrWDatagramCodec`,
/// `ProfinetRtIocrWatchdog`, `Ieee8021QbvTsnTasSchedule`), W3C DID Core & OpenID4VP EUDI Wallet
/// (`DidKeyAndWebResolver`, `BitstringStatusListRevocationRegistry`, `Oid4VpPresentationVerifier`),
/// and Aviation / Maritime Telemetry (`IataOneOrderAndTypeBEngine`, `ItuR1371AisNmeaCodec`) under
/// `linda.enterprise.industrial_wallet_aviation.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseIndustrialWalletAndAviationAutoConfiguration;

impl AutoConfiguration for EnterpriseIndustrialWalletAndAviationAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.industrial_wallet_aviation"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals(
                    "linda.enterprise.industrial_wallet_aviation.enabled",
                    "true",
                )
                .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<Ieee8021QbvTsnTasSchedule>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let tsn_cycle_ns = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.industrial_wallet_aviation.tsn-cycle-time-ns",
            1_000_000,
            "u64 in 100_000..=1_000_000_000",
        )?;
        let tsn_guard_band_ns = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.industrial_wallet_aviation.tsn-guard-band-ns",
            15_000,
            "u64 >= 1_000",
        )?;
        let profinet_watchdog_factor_u32 = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.industrial_wallet_aviation.profinet-watchdog-factor",
            3,
            "u16 in 3..=1920",
        )?;
        let profinet_watchdog_factor =
            u16::try_from(profinet_watchdog_factor_u32).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.industrial_wallet_aviation.profinet-watchdog-factor"
                            .into(),
                        value: profinet_watchdog_factor_u32.to_string(),
                        expected: "u16 in 3..=1920",
                    },
                )
            })?;
        let oid4vp_client_id = env
            .get("linda.enterprise.industrial_wallet_aviation.oid4vp-verifier-client-id")
            .unwrap_or("https://verifier.linda.internal/oid4vp");
        let oid4vp_secret = env
            .get("linda.enterprise.industrial_wallet_aviation.oid4vp-signing-secret")
            .unwrap_or("linda-default-eudi-oid4vp-holder-binding-key-2026");
        if oid4vp_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.industrial_wallet_aviation.oid4vp-signing-secret".into(),
                    value: "****".to_owned(),
                    expected: "oid4vp-signing-secret >= 16 bytes",
                },
            ));
        }
        let status_list_bits = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.industrial_wallet_aviation.status-list-capacity-bits",
            4_096,
            "byte-aligned usize in 64..=1_048_576",
        )?;

        if !(100_000..=1_000_000_000).contains(&tsn_cycle_ns)
            || tsn_guard_band_ns < 1_000
            || tsn_guard_band_ns * 2 >= tsn_cycle_ns
        {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.industrial_wallet_aviation.tsn-cycle-time-ns".into(),
                    value: tsn_cycle_ns.to_string(),
                    expected:
                        "tsn-cycle-time-ns in 100_000..=1_000_000_000 with guard-band < cycle/2",
                },
            ));
        }

        if !(3..=1_920).contains(&profinet_watchdog_factor) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.industrial_wallet_aviation.profinet-watchdog-factor"
                        .into(),
                    value: profinet_watchdog_factor.to_string(),
                    expected: "profinet-watchdog-factor in 3..=1920",
                },
            ));
        }

        if !context.contains::<EtherCatLrWDatagramCodec>() {
            context.register(EtherCatLrWDatagramCodec)?;
        }
        if !context.contains::<ProfinetRtIocrWatchdog>() {
            let mut wd = ProfinetRtIocrWatchdog::new();
            let _ = wd.register_iocr(0x8000, tsn_cycle_ns, profinet_watchdog_factor);
            context.register(wd)?;
        }
        if !context.contains::<Ieee8021QbvTsnTasSchedule>() {
            let tc7_ns = tsn_cycle_ns / 5;
            let be_ns = tsn_cycle_ns - tc7_ns - tsn_guard_band_ns;
            let tas = Ieee8021QbvTsnTasSchedule::compile(
                tsn_cycle_ns,
                tsn_guard_band_ns,
                vec![
                    TsnGateControlEntry {
                        gate_states_mask: TSN_GATE_MASK_TC7_ISOCHRONOUS,
                        interval_ns: tc7_ns,
                    },
                    TsnGateControlEntry {
                        gate_states_mask: 0x7F,
                        interval_ns: be_ns,
                    },
                    TsnGateControlEntry {
                        gate_states_mask: 0x00,
                        interval_ns: tsn_guard_band_ns,
                    },
                ],
            )
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.industrial_wallet_aviation.tsn-guard-band-ns".into(),
                        value: tsn_guard_band_ns.to_string(),
                        expected: "valid IEEE 802.1Qbv guard band schedule",
                    },
                )
            })?;
            context.register(tas)?;
        }
        if !context.contains::<DidKeyAndWebResolver>() {
            context.register(DidKeyAndWebResolver)?;
        }
        if !context.contains::<BitstringStatusListRevocationRegistry>() {
            let reg = BitstringStatusListRevocationRegistry::new(status_list_bits).map_err(
                |_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.industrial_wallet_aviation.status-list-capacity-bits"
                                .into(),
                            value: status_list_bits.to_string(),
                            expected: "byte-aligned usize in 64..=1_048_576",
                        },
                    )
                },
            )?;
            context.register(reg)?;
        }
        if !context.contains::<Oid4VpPresentationVerifier>() {
            let verifier =
                Oid4VpPresentationVerifier::new(oid4vp_client_id, oid4vp_secret.trim().as_bytes())
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key:
                            "linda.enterprise.industrial_wallet_aviation.oid4vp-verifier-client-id"
                                .into(),
                        value: oid4vp_client_id.to_owned(),
                        expected: "non-empty OID4VP verifier client_id",
                    },
                )
                    })?;
            context.register(verifier)?;
        }
        if !context.contains::<IataOneOrderAndTypeBEngine>() {
            context.register(IataOneOrderAndTypeBEngine::new())?;
        }
        if !context.contains::<ItuR1371AisNmeaCodec>() {
            context.register(ItuR1371AisNmeaCodec)?;
        }

        Ok(())
    }
}

/// Auto-configuration for C2PA v2.1 Content Credentials (`JumbfSuperBoxCodec`,
/// `C2paClaimManifestVerifier`), SMPTE ST 2110-20/21 & ANSI/SCTE 35 Broadcast
/// (`Smpte211021VrxBufferModel`, `Scte35SpliceInfoSectionCodec`, `RistMainProfileArqBuffer`),
/// and IETF RFC 8620 JMAP / CalDAV / Sieve Groupware (`Rfc8620JmapDeltaSyncEngine`,
/// `Rfc5545ICalRruleAndFreeBusyEngine`, `Rfc5228SieveMailFilterVm`) under
/// `linda.enterprise.media_broadcast_jmap.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseMediaProvenanceBroadcastAndJmapAutoConfiguration;

impl AutoConfiguration for EnterpriseMediaProvenanceBroadcastAndJmapAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.media_broadcast_jmap"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.media_broadcast_jmap.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<C2paClaimManifestVerifier>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let claim_generator = env
            .get("linda.enterprise.media_broadcast_jmap.c2pa-claim-generator")
            .unwrap_or("Linda_C2PA_Provenance_Engine/1.0");
        let c2pa_secret = env
            .get("linda.enterprise.media_broadcast_jmap.c2pa-signing-secret")
            .unwrap_or("linda-default-c2pa-cose-claim-signing-secret-2026");
        if c2pa_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.media_broadcast_jmap.c2pa-signing-secret".into(),
                    value: "****".to_owned(),
                    expected: "c2pa-signing-secret >= 16 bytes",
                },
            ));
        }

        let vrx_full_packets = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.media_broadcast_jmap.st2110-vrx-full-packets",
            16,
            "u32 in 1..=65536",
        )?;
        let vrx_drain_ns = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.media_broadcast_jmap.st2110-drain-interval-ns",
            12_500,
            "u64 >= 100",
        )?;
        let rist_window = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.media_broadcast_jmap.rist-arq-window-packets",
            1_024,
            "usize in 8..=65536",
        )?;
        let jmap_history = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.media_broadcast_jmap.jmap-max-changes-history",
            4_096,
            "usize >= 4",
        )?;
        let sieve_max_redirects = parse_runtime_usize_prop(
            &env,
            "linda.enterprise.media_broadcast_jmap.sieve-max-redirects",
            4,
            "usize in 1..=32",
        )?;

        if !(1..=65_536).contains(&vrx_full_packets) || vrx_drain_ns < 100 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.media_broadcast_jmap.st2110-vrx-full-packets".into(),
                    value: vrx_full_packets.to_string(),
                    expected: "st2110-vrx-full-packets in 1..=65536 and drain-interval-ns >= 100",
                },
            ));
        }
        if !(1..=32).contains(&sieve_max_redirects) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.media_broadcast_jmap.sieve-max-redirects".into(),
                    value: sieve_max_redirects.to_string(),
                    expected: "sieve-max-redirects in 1..=32",
                },
            ));
        }

        if !context.contains::<JumbfSuperBoxCodec>() {
            context.register(JumbfSuperBoxCodec)?;
        }
        if !context.contains::<C2paClaimManifestVerifier>() {
            let verifier =
                C2paClaimManifestVerifier::new(claim_generator, c2pa_secret.trim().as_bytes())
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                            ConfigurationPropertiesError::InvalidValue {
                                key: "linda.enterprise.media_broadcast_jmap.c2pa-claim-generator"
                                    .into(),
                                value: claim_generator.to_owned(),
                                expected: "non-empty C2PA claim_generator",
                            },
                        )
                    })?;
            context.register(verifier)?;
        }
        if !context.contains::<Smpte211021VrxBufferModel>() {
            let vrx =
                Smpte211021VrxBufferModel::new(vrx_full_packets, vrx_drain_ns).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.media_broadcast_jmap.st2110-vrx-full-packets"
                                .into(),
                            value: vrx_full_packets.to_string(),
                            expected: "valid SMPTE ST 2110-21 VRX model",
                        },
                    )
                })?;
            context.register(vrx)?;
        }
        if !context.contains::<Scte35SpliceInfoSectionCodec>() {
            context.register(Scte35SpliceInfoSectionCodec)?;
        }
        if !context.contains::<RistMainProfileArqBuffer>() {
            let rist = RistMainProfileArqBuffer::new(rist_window).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.media_broadcast_jmap.rist-arq-window-packets".into(),
                        value: rist_window.to_string(),
                        expected: "rist-arq-window-packets in 8..=65536",
                    },
                )
            })?;
            context.register(rist)?;
        }
        if !context.contains::<Rfc8620JmapDeltaSyncEngine>() {
            let jmap = Rfc8620JmapDeltaSyncEngine::new(jmap_history).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.media_broadcast_jmap.jmap-max-changes-history"
                            .into(),
                        value: jmap_history.to_string(),
                        expected: "jmap-max-changes-history >= 4",
                    },
                )
            })?;
            context.register(jmap)?;
        }
        if !context.contains::<Rfc5545ICalRruleAndFreeBusyEngine>() {
            context.register(Rfc5545ICalRruleAndFreeBusyEngine::new())?;
        }
        if !context.contains::<Rfc5228SieveMailFilterVm>() {
            context.register(Rfc5228SieveMailFilterVm::new(
                sieve_max_redirects,
                Vec::new(),
            ))?;
        }

        Ok(())
    }
}

/// Auto-configuration for 3GPP 5G SA SBA Network Slicing & NAS-5GS Security
/// (`SbaNrfSliceAdmissionEngine`, `Nas5gsCountSecurityEngine`, `CamaraQodSessionManager`),
/// OGC WKB / RFC 7946 GeoJSON / Hilbert Spatial Index & ISO 11783 ISOBUS
/// (`OgcWkbAndRfc7946SpatialCodec`, `HilbertSpatialIndexEngine`, `Iso11783IsobusTelemetryCodec`),
/// and Zero-Knowledge Pedersen Commitments / Confidential Nullifier Ledger
/// (`PedersenConfidentialBalanceEngine`, `ConfidentialNullifierRegistry`) under
/// `linda.enterprise.telco_spatial_zk.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseTelco5gSpatialAndZkLedgerAutoConfiguration;

impl AutoConfiguration for EnterpriseTelco5gSpatialAndZkLedgerAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.telco_spatial_zk"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.telco_spatial_zk.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<PedersenConfidentialBalanceEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let nas_secret = env
            .get("linda.enterprise.telco_spatial_zk.nas-5gs-integrity-secret")
            .unwrap_or("linda-default-5g-ia2-nas-integrity-secret-2026");
        if nas_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.telco_spatial_zk.nas-5gs-integrity-secret".into(),
                    value: "****".to_owned(),
                    expected: "nas-5gs-integrity-secret >= 16 bytes",
                },
            ));
        }

        let urllc_max_sessions = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.telco_spatial_zk.urllc-slice-max-sessions",
            1_024,
            "u32 in 1..=1048576",
        )?;
        let urllc_max_gbr_kbps = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.telco_spatial_zk.urllc-slice-max-gbr-kbps",
            10_000_000,
            "u64 >= 1000",
        )?;

        if !(1..=1_048_576).contains(&urllc_max_sessions) || urllc_max_gbr_kbps < 1_000 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.telco_spatial_zk.urllc-slice-max-sessions".into(),
                    value: urllc_max_sessions.to_string(),
                    expected: "urllc-slice-max-sessions in 1..=1048576 and max-gbr-kbps >= 1000",
                },
            ));
        }

        if !context.contains::<SbaNrfSliceAdmissionEngine>() {
            let mut nrf = SbaNrfSliceAdmissionEngine::new();
            let urllc = SnssaiSliceId::new(2, Some(0x010203)).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.telco_spatial_zk.urllc-slice-max-sessions".into(),
                        value: urllc_max_sessions.to_string(),
                        expected: "valid 3GPP URLLC S-NSSAI",
                    },
                )
            })?;
            nrf.register_slice(urllc, urllc_max_sessions, urllc_max_gbr_kbps)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.telco_spatial_zk.urllc-slice-max-sessions"
                                .into(),
                            value: urllc_max_sessions.to_string(),
                            expected: "positive URLLC slice quotas",
                        },
                    )
                })?;
            context.register(nrf)?;
        }
        if !context.contains::<Nas5gsCountSecurityEngine>() {
            let nas =
                Nas5gsCountSecurityEngine::new(nas_secret.trim().as_bytes()).map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.telco_spatial_zk.nas-5gs-integrity-secret"
                                .into(),
                            value: "****".to_owned(),
                            expected: "nas-5gs-integrity-secret >= 16 bytes",
                        },
                    )
                })?;
            context.register(nas)?;
        }
        if !context.contains::<CamaraQodSessionManager>() {
            context.register(CamaraQodSessionManager::new())?;
        }
        if !context.contains::<OgcWkbAndRfc7946SpatialCodec>() {
            context.register(OgcWkbAndRfc7946SpatialCodec)?;
        }
        if !context.contains::<HilbertSpatialIndexEngine>() {
            context.register(HilbertSpatialIndexEngine)?;
        }
        if !context.contains::<Iso11783IsobusTelemetryCodec>() {
            context.register(Iso11783IsobusTelemetryCodec)?;
        }
        if !context.contains::<PedersenConfidentialBalanceEngine>() {
            context.register(PedersenConfidentialBalanceEngine::new())?;
        }
        if !context.contains::<ConfidentialNullifierRegistry>() {
            context.register(ConfidentialNullifierRegistry::new())?;
        }

        Ok(())
    }
}

/// Auto-configuration for Apache Arrow IPC (`ARROW1`), Parquet Split-Block Bloom Filter &
/// Apache Iceberg v2 Snapshot Catalog (`ArrowIpcRecordBatchCodec`, `ParquetRowGroupPruner`,
/// `IcebergV2SnapshotCatalog`), XBRL 2.1 Linkbase Auditor / Basel III/IV `FRTB` & `SA-CCR` /
/// EMIR Refit `UTI` (`XbrlCalculationLinkbaseVerifier`, `FrtbMarketAndSaCcrRiskEngine`,
/// `EmirRefitUtiAndMifirGate`), and IETF RFC 9420 `MLS` `TreeKEM` / RFC 9458 `OHTTP` /
/// RFC 9576 `Privacy Pass` (`MlsRfc9420TreeKemGroup`, `Rfc9458ObliviousHttpRelayGuard`,
/// `Rfc9576PrivacyPassRedemptionVerifier`) under `linda.enterprise.lakehouse_regtech_mls.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseLakehouseRegtechAndMlsPrivacyAutoConfiguration;

impl AutoConfiguration for EnterpriseLakehouseRegtechAndMlsPrivacyAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.lakehouse_regtech_mls"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.lakehouse_regtech_mls.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<IcebergV2SnapshotCatalog>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let pp_secret = env
            .get("linda.enterprise.lakehouse_regtech_mls.privacy-pass-issuer-secret")
            .unwrap_or("linda-default-rfc9576-privacy-pass-issuer-2026");
        if pp_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.lakehouse_regtech_mls.privacy-pass-issuer-secret".into(),
                    value: "****".to_owned(),
                    expected: "privacy-pass-issuer-secret >= 16 bytes",
                },
            ));
        }

        let arrow_align = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.lakehouse_regtech_mls.arrow-batch-alignment-bytes",
            ARROW_DEFAULT_BUFFER_ALIGNMENT as u32,
            "power-of-two u32 in 8..=4096",
        )? as usize;
        let sbbf_blocks = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.lakehouse_regtech_mls.parquet-bloom-blocks",
            32,
            "power-of-two u32 in 1..=4096",
        )? as usize;
        let mls_leaves = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.lakehouse_regtech_mls.mls-max-group-leaves",
            256,
            "power-of-two u32 in 2..=4096",
        )? as usize;
        let reporting_lei = env
            .get("linda.enterprise.lakehouse_regtech_mls.emir-reporting-lei")
            .unwrap_or("959800LINDAESREG0019");
        EmirRefitUtiAndMifirGate::validate_iso17442_lei(reporting_lei.trim()).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.lakehouse_regtech_mls.emir-reporting-lei".into(),
                    value: reporting_lei.to_owned(),
                    expected: "20-char ISO 17442 alphanumeric LEI ending in 2 check digits",
                },
            )
        })?;

        if !context.contains::<ArrowIpcRecordBatchCodec>() {
            let codec = ArrowIpcRecordBatchCodec::new(arrow_align).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.lakehouse_regtech_mls.arrow-batch-alignment-bytes"
                            .into(),
                        value: arrow_align.to_string(),
                        expected: "power-of-two alignment in 8..=4096",
                    },
                )
            })?;
            context.register(codec)?;
        }
        if !context.contains::<ParquetRowGroupPruner>() {
            let pruner = ParquetRowGroupPruner::new(0, i64::MAX, 0, sbbf_blocks).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.lakehouse_regtech_mls.parquet-bloom-blocks".into(),
                        value: sbbf_blocks.to_string(),
                        expected: "power-of-two SBBF block count in 1..=4096",
                    },
                )
            })?;
            context.register(pruner)?;
        }
        if !context.contains::<IcebergV2SnapshotCatalog>() {
            let catalog =
                IcebergV2SnapshotCatalog::new("linda_lakehouse.default_v2").map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.lakehouse_regtech_mls.enabled".into(),
                            value: "true".to_owned(),
                            expected: "non-empty Iceberg v2 catalog identifier",
                        },
                    )
                })?;
            context.register(catalog)?;
        }
        if !context.contains::<XbrlCalculationLinkbaseVerifier>() {
            context.register(XbrlCalculationLinkbaseVerifier::new())?;
        }
        if !context.contains::<FrtbMarketAndSaCcrRiskEngine>() {
            context.register(FrtbMarketAndSaCcrRiskEngine)?;
        }
        if !context.contains::<EmirRefitUtiAndMifirGate>() {
            context.register(EmirRefitUtiAndMifirGate::new())?;
        }
        if !context.contains::<MlsRfc9420TreeKemGroup>() {
            let mls = MlsRfc9420TreeKemGroup::new("linda-default-mls-group", mls_leaves).map_err(
                |_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.lakehouse_regtech_mls.mls-max-group-leaves"
                                .into(),
                            value: mls_leaves.to_string(),
                            expected: "power-of-two MLS group leaf capacity in 2..=4096",
                        },
                    )
                },
            )?;
            context.register(mls)?;
        }
        if !context.contains::<Rfc9458ObliviousHttpRelayGuard>() {
            context.register(Rfc9458ObliviousHttpRelayGuard::new())?;
        }
        if !context.contains::<Rfc9576PrivacyPassRedemptionVerifier>() {
            let verifier =
                Rfc9576PrivacyPassRedemptionVerifier::new(pp_secret.trim().as_bytes(), 0x54)
                    .map_err(|_| {
                        linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.lakehouse_regtech_mls.privacy-pass-issuer-secret"
                            .into(),
                        value: "****".to_owned(),
                        expected: "privacy-pass-issuer-secret >= 16 bytes",
                    },
                )
                    })?;
            context.register(verifier)?;
        }

        Ok(())
    }
}

/// Auto-configuration for Carrier BGP-4 Best-Path / `RPKI` ROV (`RFC 6811`) / `IPFIX` (`RFC 7011`)
/// (`Bgp4BestPathAndFlapDampener`, `RpkiRovPrefixTable`, `IpfixRfc7011FlowCodec`), Datacenter
/// `RoCEv2` RDMA / `NVMe-oF/TCP` / `CXL 3.0` Tiered Memory (`RoceV2QueuePairEngine`,
/// `NvmeOverFabricsTcpFramer`, `Cxl3TieredMemoryPlanner`), and EU `DORA` & `NIS2` / NIST
/// `OSCAL 1.1.2` / `CVSS v4.0` (`DoraAndNis2IncidentEngine`, `NistOscal112AssessmentVerifier`,
/// `CvssV40VectorScorer`) under `linda.enterprise.netsec_cxl_dora.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseBgpRpkiCxlRdmaAndDoraOscalAutoConfiguration;

impl AutoConfiguration for EnterpriseBgpRpkiCxlRdmaAndDoraOscalAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.netsec_cxl_dora"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.netsec_cxl_dora.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<RpkiRovPrefixTable>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let oscal_secret = env
            .get("linda.enterprise.netsec_cxl_dora.oscal-signing-secret")
            .unwrap_or("linda-default-nist-oscal-112-signing-secret-2026");
        if oscal_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.netsec_cxl_dora.oscal-signing-secret".into(),
                    value: "****".to_owned(),
                    expected: "oscal-signing-secret >= 16 bytes",
                },
            ));
        }

        let local_asn = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.netsec_cxl_dora.local-bgp-asn",
            65_001,
            "valid 32-bit ASN in 1..=4294967294",
        )?;
        let ddr5_pages = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.netsec_cxl_dora.cxl-ddr5-tier0-max-pages",
            4_096,
            "positive Tier-0 page budget in 1..=1048576",
        )? as usize;
        let dora_client_threshold = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.netsec_cxl_dora.dora-affected-clients-threshold",
            1_000,
            "positive affected client threshold >= 1",
        )?;
        if dora_client_threshold == 0 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.netsec_cxl_dora.dora-affected-clients-threshold".into(),
                    value: "0".to_owned(),
                    expected: "positive DORA materiality threshold >= 1",
                },
            ));
        }

        if !context.contains::<Bgp4BestPathAndFlapDampener>() {
            let bgp = Bgp4BestPathAndFlapDampener::new(local_asn, true).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.netsec_cxl_dora.local-bgp-asn".into(),
                        value: local_asn.to_string(),
                        expected: "valid 32-bit ASN in 1..=4294967294",
                    },
                )
            })?;
            context.register(bgp)?;
        }
        if !context.contains::<RpkiRovPrefixTable>() {
            context.register(RpkiRovPrefixTable::new())?;
        }
        if !context.contains::<IpfixRfc7011FlowCodec>() {
            context.register(IpfixRfc7011FlowCodec::new())?;
        }
        if !context.contains::<RoceV2QueuePairEngine>() {
            context.register(RoceV2QueuePairEngine::new(0x0000_1001, 100))?;
        }
        if !context.contains::<NvmeOverFabricsTcpFramer>() {
            context.register(NvmeOverFabricsTcpFramer)?;
        }
        if !context.contains::<Cxl3TieredMemoryPlanner>() {
            let cxl = Cxl3TieredMemoryPlanner::new(ddr5_pages, 4).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.netsec_cxl_dora.cxl-ddr5-tier0-max-pages".into(),
                        value: ddr5_pages.to_string(),
                        expected: "positive Tier-0 page budget >= 1",
                    },
                )
            })?;
            context.register(cxl)?;
        }
        if !context.contains::<DoraAndNis2IncidentEngine>() {
            context.register(DoraAndNis2IncidentEngine)?;
        }
        if !context.contains::<NistOscal112AssessmentVerifier>() {
            context.register(NistOscal112AssessmentVerifier::new())?;
        }
        if !context.contains::<CvssV40VectorScorer>() {
            context.register(CvssV40VectorScorer)?;
        }

        Ok(())
    }
}

/// Auto-configuration for IETF RFC 9000 `QUIC v1` / RFC 9204 `QPACK` / `HTTP/3 WebTransport`
/// (`QuicV1VarIntAndHeaderCodec`, `QpackRfc9204DynamicTableCodec`, `Http3WebTransportMultiplexer`),
/// LF AI & Data `OpenLineage v2` Column PII Taint DAG / `ODCS v3.0` / `WAP` Circuit-Breaker
/// (`OpenLineageV2GraphTracker`, `OdcsV3DataContractValidator`, `DataQualitySlaCircuitBreaker`),
/// and `RTCM 10403.3` `CRC-24Q` RTK GNSS / `RAIM FDE` / IMU Dead-Reckoning
/// (`Rtcm3RtkFrameCodec`, `RaimFaultDetectionAndExclusion`, `ImuOdometryDeadReckoningFuser`)
/// under `linda.enterprise.quic_lineage_gnss.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseQuicHttp3OpenLineageAndRtcmGnssAutoConfiguration;

impl AutoConfiguration for EnterpriseQuicHttp3OpenLineageAndRtcmGnssAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.quic_lineage_gnss"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.quic_lineage_gnss.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<Http3WebTransportMultiplexer>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let ntrip_secret = env
            .get("linda.enterprise.quic_lineage_gnss.ntrip-caster-secret")
            .unwrap_or("linda-default-ntrip2-rtk-caster-secret-2026");
        if ntrip_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.quic_lineage_gnss.ntrip-caster-secret".into(),
                    value: "****".to_owned(),
                    expected: "ntrip-caster-secret >= 16 bytes",
                },
            ));
        }

        let qpack_capacity = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.quic_lineage_gnss.qpack-dynamic-table-bytes",
            4_096,
            "QPACK dynamic table capacity in 64..=1048576",
        )? as usize;
        let qpack_blocked = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.quic_lineage_gnss.qpack-max-blocked-streams",
            16,
            "QPACK max blocked streams in 1..=4096",
        )? as usize;
        if !(1..=4_096).contains(&qpack_blocked) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.quic_lineage_gnss.qpack-max-blocked-streams".into(),
                    value: qpack_blocked.to_string(),
                    expected: "QPACK max blocked streams in 1..=4096",
                },
            ));
        }
        let wap_max_null_bps = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.quic_lineage_gnss.wap-max-null-bps",
            50,
            "WAP max null rate in 0..=10000 bps",
        )?;
        if wap_max_null_bps > 10_000 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.quic_lineage_gnss.wap-max-null-bps".into(),
                    value: wap_max_null_bps.to_string(),
                    expected: "WAP max null rate in 0..=10000 bps",
                },
            ));
        }
        let gnss_hal_mm = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.quic_lineage_gnss.gnss-hal-mm",
            1_500,
            "GNSS Horizontal Alert Limit in 50..=50000 mm",
        )?;
        if !(50..=50_000).contains(&gnss_hal_mm) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.quic_lineage_gnss.gnss-hal-mm".into(),
                    value: gnss_hal_mm.to_string(),
                    expected: "GNSS Horizontal Alert Limit in 50..=50000 mm",
                },
            ));
        }

        if !context.contains::<QuicV1VarIntAndHeaderCodec>() {
            context.register(QuicV1VarIntAndHeaderCodec)?;
        }
        if !context.contains::<QpackRfc9204DynamicTableCodec>() {
            let qpack = QpackRfc9204DynamicTableCodec::new(qpack_capacity, qpack_blocked).map_err(
                |_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.quic_lineage_gnss.qpack-dynamic-table-bytes"
                                .into(),
                            value: qpack_capacity.to_string(),
                            expected: "QPACK dynamic table capacity >= 64 bytes",
                        },
                    )
                },
            )?;
            context.register(qpack)?;
        }
        if !context.contains::<Http3WebTransportMultiplexer>() {
            context.register(Http3WebTransportMultiplexer::new())?;
        }
        if !context.contains::<OpenLineageV2GraphTracker>() {
            context.register(OpenLineageV2GraphTracker::new())?;
        }
        if !context.contains::<OdcsV3DataContractValidator>() {
            context.register(OdcsV3DataContractValidator)?;
        }
        if !context.contains::<DataQualitySlaCircuitBreaker>() {
            context.register(DataQualitySlaCircuitBreaker::new(
                wap_max_null_bps as u16,
                0,
                300,
            ))?;
        }
        if !context.contains::<Rtcm3RtkFrameCodec>() {
            context.register(Rtcm3RtkFrameCodec)?;
        }
        if !context.contains::<RaimFaultDetectionAndExclusion>() {
            context.register(RaimFaultDetectionAndExclusion::new(350, gnss_hal_mm))?;
        }
        if !context.contains::<ImuOdometryDeadReckoningFuser>() {
            context.register(ImuOdometryDeadReckoningFuser::new(500))?;
        }

        Ok(())
    }
}

/// Auto-configuration (#57) for Carrier WebRTC Media & Data-Channel Transport
/// (`StunTurnRfc8489Codec`, `IceRfc8445ConnectivityEngine`, `SrtpReplayWindowAndSctpDataChannel`),
/// Bare-Metal BMC / DMTF Redfish & SPDM v1.2 / Liquid-Cooling AI Pod `CDU` `PUE` Governance
/// (`DmtfRedfishAndSpdmHardwareGuard`, `Ipmi20lanPlusRmcpSessionFramer`,
/// `LiquidCoolingCduAndPueGovernor`), and 300mm Semiconductor Fab Automation
/// (`HsmsSemiE37AndSecs2Codec`, `SemiE30GemControlStateMachine`, `WaferMapAndSpcRunRulesEngine`)
/// under `linda.enterprise.webrtc_bmc_fab.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseWebRtcRedfishBmcAndSecsGemFabAutoConfiguration;

impl AutoConfiguration for EnterpriseWebRtcRedfishBmcAndSecsGemFabAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.webrtc_bmc_fab"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.webrtc_bmc_fab.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<StunTurnRfc8489Codec>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let turn_secret = env
            .get("linda.enterprise.webrtc_bmc_fab.turn-shared-secret")
            .unwrap_or("linda-default-coturn-hmac-sha1-shared-secret-2026");
        if turn_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.webrtc_bmc_fab.turn-shared-secret".into(),
                    value: "****".to_owned(),
                    expected: "turn-shared-secret >= 16 bytes",
                },
            ));
        }

        let bmc_system_id = env
            .get("linda.enterprise.webrtc_bmc_fab.bmc-system-id")
            .unwrap_or("linda-hgx-b200-pod-01");
        let ipmi_suite = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.webrtc_bmc_fab.ipmi-cipher-suite",
            17,
            "IPMI v2.0 RMCP+ Cipher Suite 17",
        )?;
        if ipmi_suite != 17 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.webrtc_bmc_fab.ipmi-cipher-suite".into(),
                    value: ipmi_suite.to_string(),
                    expected: "IPMI v2.0 RMCP+ Cipher Suite 17 (SHA-256 + AES-CBC-128)",
                },
            ));
        }

        let cdu_dew_margin_dc = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.webrtc_bmc_fab.cdu-dew-point-margin-decideg-c",
            20,
            "CDU dew-point safety margin in 10..=150 decidegrees C",
        )?;
        if !(10..=150).contains(&cdu_dew_margin_dc) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.webrtc_bmc_fab.cdu-dew-point-margin-decideg-c".into(),
                    value: cdu_dew_margin_dc.to_string(),
                    expected: "CDU dew-point safety margin in 10..=150 decidegrees C",
                },
            ));
        }

        let spc_target_cd_pm = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.webrtc_bmc_fab.spc-target-cd-pm",
            14_000,
            "EUV lithography target critical dimension in 1000..=1000000 pm",
        )?;
        if !(1_000..=1_000_000).contains(&spc_target_cd_pm) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.webrtc_bmc_fab.spc-target-cd-pm".into(),
                    value: spc_target_cd_pm.to_string(),
                    expected: "EUV lithography target critical dimension in 1000..=1000000 pm",
                },
            ));
        }

        if !context.contains::<StunTurnRfc8489Codec>() {
            context.register(StunTurnRfc8489Codec::new())?;
        }
        if !context.contains::<IceRfc8445ConnectivityEngine>() {
            context.register(IceRfc8445ConnectivityEngine::new(true))?;
        }
        if !context.contains::<SrtpReplayWindowAndSctpDataChannel>() {
            context.register(SrtpReplayWindowAndSctpDataChannel::new())?;
        }
        if !context.contains::<DmtfRedfishAndSpdmHardwareGuard>() {
            let redfish = DmtfRedfishAndSpdmHardwareGuard::new(bmc_system_id).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.webrtc_bmc_fab.bmc-system-id".into(),
                        value: bmc_system_id.to_owned(),
                        expected: "non-empty Redfish ComputerSystem identifier",
                    },
                )
            })?;
            context.register(redfish)?;
        }
        if !context.contains::<Ipmi20lanPlusRmcpSessionFramer>() {
            let ipmi = Ipmi20lanPlusRmcpSessionFramer::new(0x5700_0001, ipmi_suite as u8).map_err(
                |_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.webrtc_bmc_fab.ipmi-cipher-suite".into(),
                            value: ipmi_suite.to_string(),
                            expected: "Cipher Suite 17",
                        },
                    )
                },
            )?;
            context.register(ipmi)?;
        }
        if !context.contains::<LiquidCoolingCduAndPueGovernor>() {
            context.register(LiquidCoolingCduAndPueGovernor::new(
                cdu_dew_margin_dc as i32,
                520,
            ))?;
        }
        if !context.contains::<HsmsSemiE37AndSecs2Codec>() {
            context.register(HsmsSemiE37AndSecs2Codec::new())?;
        }
        if !context.contains::<SemiE30GemControlStateMachine>() {
            context.register(SemiE30GemControlStateMachine::new())?;
        }
        if !context.contains::<WaferMapAndSpcRunRulesEngine>() {
            context.register(WaferMapAndSpcRunRulesEngine::new(
                spc_target_cd_pm as i64,
                100,
            ))?;
        }

        Ok(())
    }
}

/// Auto-configures Utility Substation SCADA & Synchrophasor Grid
/// (`ModbusTcpExceptionFirewall`, `Dnp3SecureAuthV5OutstationGuard`,
/// `IeeeC37118SynchrophasorPmuEngine`), Clinical Precision Genomics & CRISPR Safety
/// (`SamCigarAndPhredQualityEngine`, `Vcf43VariantNormalizerAndHardyWeinberg`,
/// `CrisprCas9SpacerOffTargetGuard`), and Authoritative DNSSEC / DANE / CT Governance
/// (`DnsWireCodecAndDnssecKeyTag`, `DaneTlsaRfc6698AndCaaGuard`,
/// `CtRfc6962SctDiversityPolicyEngine`) under `linda.enterprise.scada_genomics_dnssec.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseScadaDnp3GenomicsAndDnssecDaneAutoConfiguration;

impl AutoConfiguration for EnterpriseScadaDnp3GenomicsAndDnssecDaneAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.scada_genomics_dnssec"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.scada_genomics_dnssec.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<ModbusTcpExceptionFirewall>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let dnp3_secret = env
            .get("linda.enterprise.scada_genomics_dnssec.dnp3-sav5-update-key-secret")
            .unwrap_or("linda-default-dnp3-sav5-aes256-update-key-2026");
        if dnp3_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.scada_genomics_dnssec.dnp3-sav5-update-key-secret"
                        .into(),
                    value: "****".to_owned(),
                    expected: "dnp3-sav5-update-key-secret >= 16 bytes",
                },
            ));
        }

        let tsig_secret = env
            .get("linda.enterprise.scada_genomics_dnssec.dnssec-tsig-hmac-secret")
            .unwrap_or("linda-default-dnssec-rfc8945-tsig-hmac-sha256-2026");
        if tsig_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.scada_genomics_dnssec.dnssec-tsig-hmac-secret".into(),
                    value: "****".to_owned(),
                    expected: "dnssec-tsig-hmac-secret >= 16 bytes",
                },
            ));
        }

        let modbus_min_reg = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.scada_genomics_dnssec.modbus-writable-min-reg",
            4_000,
            "Modbus writable holding-register start in 0..=65535",
        )?;
        let modbus_max_reg = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.scada_genomics_dnssec.modbus-writable-max-reg",
            4_099,
            "Modbus writable holding-register end in 0..=65535",
        )?;
        if modbus_max_reg > 65_535 || modbus_min_reg > modbus_max_reg {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.scada_genomics_dnssec.modbus-writable-max-reg".into(),
                    value: modbus_max_reg.to_string(),
                    expected: "modbus-writable-min-reg <= modbus-writable-max-reg <= 65535",
                },
            ));
        }

        let dnp3_sbo_timeout_ms = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.scada_genomics_dnssec.dnp3-sbo-timeout-ms",
            3_000,
            "DNP3 CROB Select-Before-Operate window in 250..=30000 ms",
        )?;
        if !(250..=30_000).contains(&dnp3_sbo_timeout_ms) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.scada_genomics_dnssec.dnp3-sbo-timeout-ms".into(),
                    value: dnp3_sbo_timeout_ms.to_string(),
                    expected: "DNP3 CROB SBO timeout in 250..=30000 ms",
                },
            ));
        }

        let pmu_max_rocof_mhz_s = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.scada_genomics_dnssec.pmu-max-rocof-mhz-per-sec",
            1_000,
            "IEEE C37.118.2 ROCOF anti-islanding threshold in 100..=10000 mHz/s",
        )?;
        if !(100..=10_000).contains(&pmu_max_rocof_mhz_s) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.scada_genomics_dnssec.pmu-max-rocof-mhz-per-sec".into(),
                    value: pmu_max_rocof_mhz_s.to_string(),
                    expected: "ROCOF threshold in 100..=10000 mHz/s",
                },
            ));
        }

        let crispr_min_spec_bps = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.scada_genomics_dnssec.crispr-min-specificity-bps",
            6_000,
            "SpCas9 seed off-target specificity minimum in 1000..=10000 bps",
        )?;
        if !(1_000..=10_000).contains(&crispr_min_spec_bps) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.scada_genomics_dnssec.crispr-min-specificity-bps".into(),
                    value: crispr_min_spec_bps.to_string(),
                    expected: "CRISPR specificity minimum in 1000..=10000 bps",
                },
            ));
        }

        let ct_min_operators = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.scada_genomics_dnssec.ct-required-distinct-operators",
            2,
            "RFC 6962 Certificate Transparency distinct operator quorum in 2..=8",
        )?;
        if !(2..=8).contains(&ct_min_operators) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.scada_genomics_dnssec.ct-required-distinct-operators"
                        .into(),
                    value: ct_min_operators.to_string(),
                    expected: "CT distinct operator quorum in 2..=8",
                },
            ));
        }

        let caa_issuer = env
            .get("linda.enterprise.scada_genomics_dnssec.caa-primary-issuer")
            .unwrap_or("letsencrypt.org");

        if !context.contains::<ModbusTcpExceptionFirewall>() {
            context.register(ModbusTcpExceptionFirewall::new(
                modbus_min_reg as u16,
                modbus_max_reg as u16,
            ))?;
        }
        if !context.contains::<Dnp3SecureAuthV5OutstationGuard>() {
            context.register(Dnp3SecureAuthV5OutstationGuard::new(dnp3_sbo_timeout_ms))?;
        }
        if !context.contains::<IeeeC37118SynchrophasorPmuEngine>() {
            context.register(IeeeC37118SynchrophasorPmuEngine::new(
                pmu_max_rocof_mhz_s as i16,
                -500,
            ))?;
        }
        if !context.contains::<SamCigarAndPhredQualityEngine>() {
            context.register(SamCigarAndPhredQualityEngine::new())?;
        }
        if !context.contains::<Vcf43VariantNormalizerAndHardyWeinberg>() {
            context.register(Vcf43VariantNormalizerAndHardyWeinberg::new())?;
        }
        if !context.contains::<CrisprCas9SpacerOffTargetGuard>() {
            context.register(CrisprCas9SpacerOffTargetGuard::new(
                crispr_min_spec_bps as u16,
            ))?;
        }
        if !context.contains::<DnsWireCodecAndDnssecKeyTag>() {
            context.register(DnsWireCodecAndDnssecKeyTag::new())?;
        }
        if !context.contains::<DaneTlsaRfc6698AndCaaGuard>() {
            context.register(DaneTlsaRfc6698AndCaaGuard::new(&[caa_issuer]))?;
        }
        if !context.contains::<CtRfc6962SctDiversityPolicyEngine>() {
            context.register(CtRfc6962SctDiversityPolicyEngine::new(
                ct_min_operators as usize,
            ))?;
        }

        Ok(())
    }
}

/// Auto-configures High-Speed Rail ERTMS/ETCS Level 2/3 & CBTC Vital Interlocking
/// (`EurobaliseTelegramScramblingGuard`, `EtcsEuroradioSubset037SafetyLayer`,
/// `CbtcSafeBrakingAndVitalInterlockingEngine`), Fault-Tolerant Quantum QEC, QKD & OpenQASM 3.0
/// (`SurfaceCodeSyndromeAndLogicalErrorGuard`, `Bb84QkdSiftingAndQberPrivacyAmplifier`,
/// `OpenQasm3TimingAndDecoherenceVerifier`), and Subsea Optical OTN / Flex-Grid DWDM / SyncE
/// (`ItuG709Otu4FrameAndBip8FecMonitor`, `ItuG6941FlexGridSpectrumAndOsnrPlanner`,
/// `SyncEEsmcG8264ClockSelector`) under `linda.enterprise.rail_quantum_otn.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseRailEtcsQuantumQkdAndOpticalOtnAutoConfiguration;

impl AutoConfiguration for EnterpriseRailEtcsQuantumQkdAndOpticalOtnAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.rail_quantum_otn"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.rail_quantum_otn.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<
                CbtcSafeBrakingAndVitalInterlockingEngine,
            >::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let euroradio_secret = env
            .get("linda.enterprise.rail_quantum_otn.euroradio-kmc-mac-secret")
            .unwrap_or("linda-default-subset037-euroradio-kmc-key-2026");
        if euroradio_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.rail_quantum_otn.euroradio-kmc-mac-secret".into(),
                    value: "****".to_owned(),
                    expected: "euroradio-kmc-mac-secret >= 16 bytes",
                },
            ));
        }

        let qkd_kme_secret = env
            .get("linda.enterprise.rail_quantum_otn.qkd-etsi014-kme-secret")
            .unwrap_or("linda-default-etsi-qkd014-kme-auth-secret-2026");
        if qkd_kme_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.rail_quantum_otn.qkd-etsi014-kme-secret".into(),
                    value: "****".to_owned(),
                    expected: "qkd-etsi014-kme-secret >= 16 bytes",
                },
            ));
        }

        let eb_decel_mm_s2 = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.rail_quantum_otn.cbtc-eb-decel-mm-s2",
            1_000,
            "CBTC emergency braking deceleration in 200..=5000 mm/s^2",
        )?;
        let cbtc_engine =
            CbtcSafeBrakingAndVitalInterlockingEngine::new(eb_decel_mm_s2, 1_500, 50_000).map_err(
                |_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.rail_quantum_otn.cbtc-eb-decel-mm-s2".into(),
                            value: eb_decel_mm_s2.to_string(),
                            expected: "CBTC emergency braking deceleration in 200..=5000 mm/s^2",
                        },
                    )
                },
            )?;

        let surface_d = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.rail_quantum_otn.surface-code-distance",
            7,
            "odd surface-code distance d in 3..=63",
        )?;
        let qec_guard = u8::try_from(surface_d)
            .ok()
            .filter(|&d| d <= 63)
            .and_then(|d| SurfaceCodeSyndromeAndLogicalErrorGuard::new(d).ok())
            .ok_or_else(|| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.rail_quantum_otn.surface-code-distance".into(),
                        value: surface_d.to_string(),
                        expected: "odd surface-code distance d in 3..=63",
                    },
                )
            })?;

        let qkd_max_qber_bps = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.rail_quantum_otn.qkd-max-qber-bps",
            1_100,
            "BB84 QBER ceiling in 50..=1100 bps",
        )?;
        if !(50..=1_100).contains(&qkd_max_qber_bps) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.rail_quantum_otn.qkd-max-qber-bps".into(),
                    value: qkd_max_qber_bps.to_string(),
                    expected: "BB84 QBER ceiling in 50..=1100 bps",
                },
            ));
        }

        let t2_budget_ns = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.rail_quantum_otn.openqasm3-t2-budget-ns",
            150_000,
            "OpenQASM 3.0 coherence budget in 500..=100000000 ns",
        )?;
        if !(500..=100_000_000).contains(&t2_budget_ns) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.rail_quantum_otn.openqasm3-t2-budget-ns".into(),
                    value: t2_budget_ns.to_string(),
                    expected: "OpenQASM 3.0 coherence budget in 500..=100000000 ns",
                },
            ));
        }

        let min_osnr_cdb = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.rail_quantum_otn.dwdm-min-osnr-centi-db",
            1_850,
            "ITU-T G.694.1 coherent OSNR floor in 800..=4000 centi-dB",
        )?;
        if !(800..=4_000).contains(&min_osnr_cdb) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.rail_quantum_otn.dwdm-min-osnr-centi-db".into(),
                    value: min_osnr_cdb.to_string(),
                    expected: "ITU-T G.694.1 coherent OSNR floor in 800..=4000 centi-dB",
                },
            ));
        }

        let mut kmc_key = [0u8; 16];
        for (dst, &src) in kmc_key
            .iter_mut()
            .zip(euroradio_secret.trim().as_bytes().iter())
        {
            *dst = src;
        }

        if !context.contains::<EurobaliseTelegramScramblingGuard>() {
            context.register(EurobaliseTelegramScramblingGuard::new(None))?;
        }
        if !context.contains::<EtcsEuroradioSubset037SafetyLayer>() {
            context.register(EtcsEuroradioSubset037SafetyLayer::new(kmc_key, 2_000))?;
        }
        context.register(cbtc_engine)?;
        if !context.contains::<SurfaceCodeSyndromeAndLogicalErrorGuard>() {
            context.register(qec_guard)?;
        }
        if !context.contains::<Bb84QkdSiftingAndQberPrivacyAmplifier>() {
            context.register(Bb84QkdSiftingAndQberPrivacyAmplifier::new(qkd_max_qber_bps))?;
        }
        if !context.contains::<OpenQasm3TimingAndDecoherenceVerifier>() {
            context.register(OpenQasm3TimingAndDecoherenceVerifier::new(
                t2_budget_ns,
                &[(0, 1), (1, 2), (2, 3)],
            ))?;
        }
        if !context.contains::<ItuG709Otu4FrameAndBip8FecMonitor>() {
            context.register(ItuG709Otu4FrameAndBip8FecMonitor::new(2))?;
        }
        if !context.contains::<ItuG6941FlexGridSpectrumAndOsnrPlanner>() {
            context.register(ItuG6941FlexGridSpectrumAndOsnrPlanner::new(
                min_osnr_cdb as i32,
            ))?;
        }
        if !context.contains::<SyncEEsmcG8264ClockSelector>() {
            context.register(SyncEEsmcG8264ClockSelector)?;
        }

        Ok(())
    }
}

/// Auto-configures Nuclear Instrumentation & Accelerator Control (`Iec61513TwoOutOfFourReactorTripVoter`,
/// `EpicsPvAccessWireGuard`, `Icrp103AlaraDosimetrySievertLedger`), Seismic EEW / Bridge SHM / DART Tsunami
/// (`SeismicPWaveStaLtaAndPgaIntensityEngine`, `BridgeModalFrequencyDegradationTracker`,
/// `NoaaDartBprTsunamiWaveletDetector`), and LPWAN / Secure UWB / Smartcard APDU
/// (`LorawanTs001FrameMicAndAdrEngine`, `FiraIeee802154zUwbStsRangingGuard`,
/// `Iso7816SmartcardApduSecureChannel`) under `linda.enterprise.nuclear_seismic_uwb.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration;

impl AutoConfiguration for EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.nuclear_seismic_uwb"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.nuclear_seismic_uwb.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<
                Iec61513TwoOutOfFourReactorTripVoter,
            >::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let lorawan_secret = env
            .get("linda.enterprise.nuclear_seismic_uwb.lorawan-nwkskey-secret")
            .unwrap_or("linda-default-lorawan-ts001-nwkskey-2026");
        if lorawan_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.nuclear_seismic_uwb.lorawan-nwkskey-secret".into(),
                    value: "****".to_owned(),
                    expected: "lorawan-nwkskey-secret >= 16 bytes",
                },
            ));
        }

        let apdu_sm_secret = env
            .get("linda.enterprise.nuclear_seismic_uwb.apdu-sm-mac-secret")
            .unwrap_or("linda-default-iso7816-apdu-sm-mac-key-2026");
        if apdu_sm_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.nuclear_seismic_uwb.apdu-sm-mac-secret".into(),
                    value: "****".to_owned(),
                    expected: "apdu-sm-mac-secret >= 16 bytes",
                },
            ));
        }

        let max_flux_deci_pct = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.nuclear_seismic_uwb.rps-max-flux-deci-pct",
            1_090,
            "IEC 61513 reactor trip flux setpoint in 1..=1500 (0.1%..=150.0% RTP)",
        )?;
        let rps_voter = Iec61513TwoOutOfFourReactorTripVoter::new(max_flux_deci_pct, 3_450)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.nuclear_seismic_uwb.rps-max-flux-deci-pct".into(),
                        value: max_flux_deci_pct.to_string(),
                        expected:
                            "IEC 61513 reactor trip flux setpoint in 1..=1500 (0.1%..=150.0% RTP)",
                    },
                )
            })?;

        let annual_dose_usv = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.nuclear_seismic_uwb.icrp103-annual-limit-usv",
            20_000,
            "ICRP 103 annual occupational dose limit in 100..=50000 uSv",
        )?;
        if !(100..=50_000).contains(&annual_dose_usv) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.nuclear_seismic_uwb.icrp103-annual-limit-usv".into(),
                    value: annual_dose_usv.to_string(),
                    expected: "ICRP 103 annual occupational dose limit in 100..=50000 uSv",
                },
            ));
        }

        let sse_pga_mg = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.nuclear_seismic_uwb.sse-pga-milli-g",
            250,
            "Eurocode 8 Safe Shutdown Earthquake PGA in 90..=2000 milli-g",
        )?;
        let eew_engine = SeismicPWaveStaLtaAndPgaIntensityEngine::new(4, 16, 350, 80, sse_pga_mg)
            .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.nuclear_seismic_uwb.sse-pga-milli-g".into(),
                    value: sse_pga_mg.to_string(),
                    expected: "Eurocode 8 Safe Shutdown Earthquake PGA > 80 milli-g",
                },
            )
        })?;

        let shm_tracker = BridgeModalFrequencyDegradationTracker::new(1_200, 200, 150, 300, 1_000)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.nuclear_seismic_uwb.shm-baseline".into(),
                        value: "invalid".to_owned(),
                        expected: "valid SHM baseline",
                    },
                )
            })?;

        let dart_threshold_mm = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.nuclear_seismic_uwb.dart-tsunami-threshold-mm",
            30,
            "NOAA DART BPR tsunami threshold in 5..=5000 mm",
        )?;
        if !(5..=5_000).contains(&dart_threshold_mm) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.nuclear_seismic_uwb.dart-tsunami-threshold-mm".into(),
                    value: dart_threshold_mm.to_string(),
                    expected: "NOAA DART BPR tsunami threshold in 5..=5000 mm",
                },
            ));
        }
        let dart_detector =
            NoaaDartBprTsunamiWaveletDetector::new(dart_threshold_mm).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.nuclear_seismic_uwb.dart-tsunami-threshold-mm"
                            .into(),
                        value: dart_threshold_mm.to_string(),
                        expected: "NOAA DART BPR tsunami threshold >= 5 mm",
                    },
                )
            })?;

        let uwb_min_sts_fom = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.nuclear_seismic_uwb.uwb-min-sts-fom-pct",
            80,
            "FiRa UWB STS correlation FoM floor in 50..=100%",
        )?;
        if !(50..=100).contains(&uwb_min_sts_fom) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.nuclear_seismic_uwb.uwb-min-sts-fom-pct".into(),
                    value: uwb_min_sts_fom.to_string(),
                    expected: "FiRa UWB STS correlation FoM floor in 50..=100%",
                },
            ));
        }

        let mut nwk_key = [0_u8; 16];
        for (dst, &src) in nwk_key
            .iter_mut()
            .zip(lorawan_secret.trim().as_bytes().iter())
        {
            *dst = src;
        }
        let mut apdu_key = [0_u8; 16];
        for (dst, &src) in apdu_key
            .iter_mut()
            .zip(apdu_sm_secret.trim().as_bytes().iter())
        {
            *dst = src;
        }

        context.register(rps_voter)?;
        if !context.contains::<EpicsPvAccessWireGuard>() {
            context.register(EpicsPvAccessWireGuard::new(&[
                "MCR_CHIEF_OPERATOR",
                "MPS_SAFETY_PLC",
            ]))?;
        }
        if !context.contains::<Icrp103AlaraDosimetrySievertLedger>() {
            context.register(Icrp103AlaraDosimetrySievertLedger::new(
                annual_dose_usv,
                2_000,
            ))?;
        }
        if !context.contains::<SeismicPWaveStaLtaAndPgaIntensityEngine>() {
            context.register(eew_engine)?;
        }
        if !context.contains::<BridgeModalFrequencyDegradationTracker>() {
            context.register(shm_tracker)?;
        }
        if !context.contains::<NoaaDartBprTsunamiWaveletDetector>() {
            context.register(dart_detector)?;
        }
        if !context.contains::<LorawanTs001FrameMicAndAdrEngine>() {
            context.register(LorawanTs001FrameMicAndAdrEngine::new(nwk_key))?;
        }
        if !context.contains::<FiraIeee802154zUwbStsRangingGuard>() {
            context.register(FiraIeee802154zUwbStsRangingGuard::new(
                uwb_min_sts_fom as u8,
                2_000,
            ))?;
        }
        if !context.contains::<Iso7816SmartcardApduSecureChannel>() {
            context.register(Iso7816SmartcardApduSecureChannel::new(apdu_key))?;
        }

        Ok(())
    }
}

/// Auto-configuration #61 registering Aviation Surveillance & Collision Avoidance
/// (`ModeS1090EsAdsbCrc24ParityAndCprGuard`, `TcasIiResolutionAdvisoryTauEngine`,
/// `RvsmFlightLevelAltimetryAndWakeTurbulenceGuard`), Class III Medical Device Safety
/// (`Iec60601DrugLibraryDoseErrorReductionGuard`, `LungProtectiveMechanicalVentilatorGuard`,
/// `ClosedLoopInsulinAidIobHypoglycemiaGuard`), and Automotive Diagnostics & Calibration
/// (`DoipIso13400HeaderAndRoutingActivationCodec`,
/// `UdsIso14229SecurityAccessAndFlashSessionEngine`,
/// `AsamXcp15CalibrationMemoryFirewallAndDaqGuard`) under `linda.enterprise.aviation_medical_uds.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration;

impl AutoConfiguration for EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.aviation_medical_uds"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.aviation_medical_uds.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<
                ModeS1090EsAdsbCrc24ParityAndCprGuard,
            >::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let uds_secret = env
            .get("linda.enterprise.aviation_medical_uds.uds-security-secret")
            .unwrap_or("linda-default-uds-iso14229-seedkey-2026");
        if uds_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.aviation_medical_uds.uds-security-secret".into(),
                    value: "****".to_owned(),
                    expected: "uds-security-secret >= 16 bytes",
                },
            ));
        }

        let adsb_min_nic = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.aviation_medical_uds.adsb-min-nic",
            7,
            "DO-260B 1090ES ADS-B minimum NIC in 1..=11",
        )?;
        if !(1..=11).contains(&adsb_min_nic) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.aviation_medical_uds.adsb-min-nic".into(),
                    value: adsb_min_nic.to_string(),
                    expected: "DO-260B 1090ES ADS-B minimum NIC in 1..=11",
                },
            ));
        }

        let tcas_ra_tau = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.aviation_medical_uds.tcas-ra-tau-secs",
            30,
            "DO-185B TCAS II v7.1 RA modified-tau threshold in 10..=45 s",
        )?;
        let tcas_engine = TcasIiResolutionAdvisoryTauEngine::new(1_480, 48, tcas_ra_tau, 600)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.aviation_medical_uds.tcas-ra-tau-secs".into(),
                        value: tcas_ra_tau.to_string(),
                        expected: "DO-185B TCAS II v7.1 RA modified-tau threshold in 1..=47 s",
                    },
                )
            })?;

        let rvsm_max_ase = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.aviation_medical_uds.rvsm-max-ase-ft",
            200,
            "ICAO Doc 9574 RVSM max Altimetry System Error in 50..=245 ft",
        )?;
        if !(50..=245).contains(&rvsm_max_ase) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.aviation_medical_uds.rvsm-max-ase-ft".into(),
                    value: rvsm_max_ase.to_string(),
                    expected: "ICAO Doc 9574 RVSM max Altimetry System Error in 50..=245 ft",
                },
            ));
        }

        let ders_hard_max = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.aviation_medical_uds.ders-hard-max-ng-kg-min",
            1_000,
            "IEC 60601-2-24 DERS hard max dose > 300 ng/kg/min",
        )?;
        let ders_guard =
            Iec60601DrugLibraryDoseErrorReductionGuard::new(300, ders_hard_max, 300, 50).map_err(
                |_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.aviation_medical_uds.ders-hard-max-ng-kg-min"
                                .into(),
                            value: ders_hard_max.to_string(),
                            expected: "IEC 60601-2-24 DERS hard max dose > 300 ng/kg/min",
                        },
                    )
                },
            )?;

        let aid_target_mg_dl = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.aviation_medical_uds.aid-target-glucose-mg-dl",
            110,
            "FDA iCGM/ACE AID target glucose in 80..=160 mg/dL",
        )?;
        let aid_guard =
            ClosedLoopInsulinAidIobHypoglycemiaGuard::new(aid_target_mg_dl as i32, 50, 5_000)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.aviation_medical_uds.aid-target-glucose-mg-dl"
                                .into(),
                            value: aid_target_mg_dl.to_string(),
                            expected: "FDA iCGM/ACE AID target glucose in 80..=160 mg/dL",
                        },
                    )
                })?;

        let xcp_max_daq = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.aviation_medical_uds.xcp-max-daq-bytes-per-s",
            500_000,
            "ASAM XCP v1.5 DAQ bandwidth ceiling in 1000..=100000000 B/s",
        )?;
        if !(1_000..=100_000_000).contains(&xcp_max_daq) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.aviation_medical_uds.xcp-max-daq-bytes-per-s".into(),
                    value: xcp_max_daq.to_string(),
                    expected: "ASAM XCP v1.5 DAQ bandwidth ceiling in 1000..=100000000 B/s",
                },
            ));
        }

        let mut secret_mask = 0x811C_9DC5_u32;
        for &b in uds_secret.trim().as_bytes() {
            secret_mask ^= u32::from(b);
            secret_mask = secret_mask.wrapping_mul(0x0100_0193);
        }

        context.register(ModeS1090EsAdsbCrc24ParityAndCprGuard::new(
            adsb_min_nic as u8,
        ))?;
        if !context.contains::<TcasIiResolutionAdvisoryTauEngine>() {
            context.register(tcas_engine)?;
        }
        if !context.contains::<RvsmFlightLevelAltimetryAndWakeTurbulenceGuard>() {
            context.register(RvsmFlightLevelAltimetryAndWakeTurbulenceGuard::new(
                rvsm_max_ase,
            ))?;
        }
        if !context.contains::<Iec60601DrugLibraryDoseErrorReductionGuard>() {
            context.register(ders_guard)?;
        }
        if !context.contains::<LungProtectiveMechanicalVentilatorGuard>() {
            context.register(LungProtectiveMechanicalVentilatorGuard::new(20_000))?;
        }
        if !context.contains::<ClosedLoopInsulinAidIobHypoglycemiaGuard>() {
            context.register(aid_guard)?;
        }
        if !context.contains::<DoipIso13400HeaderAndRoutingActivationCodec>() {
            context.register(DoipIso13400HeaderAndRoutingActivationCodec::new(&[
                0x1010, 0x1020, 0x18DA,
            ]))?;
        }
        if !context.contains::<UdsIso14229SecurityAccessAndFlashSessionEngine>() {
            context.register(UdsIso14229SecurityAccessAndFlashSessionEngine::new(
                secret_mask,
            ))?;
        }
        if !context.contains::<AsamXcp15CalibrationMemoryFirewallAndDaqGuard>() {
            context.register(AsamXcp15CalibrationMemoryFirewallAndDaqGuard::new(
                0x2000_0000,
                0x2003_FFFF,
                xcp_max_daq,
            ))?;
        }

        Ok(())
    }
}

/// Auto-configuration #62 registering Deep-Space DTN & Conjunction Avoidance
/// (`Rfc9171Bpv7BundlePrimaryAndHopBlockEngine`, `CcsdsAos132TransferFrameVirtualChannelGuard`,
/// `Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine`), Subsea Offshore & Pipeline Safety
/// (`Api1130PipelineMassBalanceAndNpwLeakLocator`, `Iso13628SubseaBopEdsAndDeadmanShearRamEngine`,
/// `NaceSp0169CathodicProtectionPolarizationGuard`), and Logistics & Cold-Chain Automation
/// (`Gs1Sgtin96EpcGen2v2SingulationGuard`, `Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine`,
/// `PharmaceuticalColdChainMktAndExcursionGuard`) under `linda.enterprise.space_subsea_logistics.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration;

impl AutoConfiguration
    for EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration
{
    fn name(&self) -> &'static str {
        "linda.enterprise.space_subsea_logistics"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals(
                    "linda.enterprise.space_subsea_logistics.enabled",
                    "true",
                )
                .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<
                Rfc9171Bpv7BundlePrimaryAndHopBlockEngine,
            >::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        let env = context.environment();

        let tam1_secret = env
            .get("linda.enterprise.space_subsea_logistics.rfid-tam1-secret")
            .unwrap_or("linda-default-gs1-epc-gen2v2-tam1-2026");
        if tam1_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.space_subsea_logistics.rfid-tam1-secret".into(),
                    value: "****".to_owned(),
                    expected: "rfid-tam1-secret >= 16 bytes",
                },
            ));
        }

        let aos_scid = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.space_subsea_logistics.aos-scid",
            165,
            "CCSDS 132.0-B-3 8-bit Spacecraft ID in 0..=255",
        )?;
        if aos_scid > 255 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.space_subsea_logistics.aos-scid".into(),
                    value: aos_scid.to_string(),
                    expected: "CCSDS 132.0-B-3 8-bit Spacecraft ID in 0..=255",
                },
            ));
        }

        let cdm_clearance_m = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.space_subsea_logistics.cdm-target-clearance-m",
            2_000,
            "CCSDS 508.0-B-1 CDM miss-distance clearance in 100..=50_000 m",
        )?;
        if !(100..=50_000).contains(&cdm_clearance_m) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.space_subsea_logistics.cdm-target-clearance-m".into(),
                    value: cdm_clearance_m.to_string(),
                    expected: "CCSDS 508.0-B-1 CDM miss-distance clearance in 100..=50_000 m",
                },
            ));
        }

        let pipeline_len_m = parse_runtime_u64_prop(
            &env,
            "linda.enterprise.space_subsea_logistics.pipeline-length-m",
            50_000,
            "API RP 1130 pipeline length >= 100 m",
        )?;
        let npw_locator =
            Api1130PipelineMassBalanceAndNpwLeakLocator::new(pipeline_len_m, 1_200, 2_500)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.space_subsea_logistics.pipeline-length-m".into(),
                            value: pipeline_len_m.to_string(),
                            expected: "API RP 1130 pipeline length >= 100 m",
                        },
                    )
                })?;

        let bop_max_angle = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.space_subsea_logistics.bop-max-riser-angle-deci-deg",
            40,
            "ISO 13628-6 BOP EDS riser flex-joint angle in 10..=120 deci-deg",
        )?;
        if !(10..=120).contains(&bop_max_angle) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.space_subsea_logistics.bop-max-riser-angle-deci-deg"
                        .into(),
                    value: bop_max_angle.to_string(),
                    expected: "ISO 13628-6 BOP EDS riser flex-joint angle in 10..=120 deci-deg",
                },
            ));
        }

        let amr_min_soc = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.space_subsea_logistics.vda5050-min-soc-pct",
            20,
            "VDA 5050 v2.0 AMR minimum battery SoC in 5..=90 %",
        )?;
        if !(5..=90).contains(&amr_min_soc) {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.space_subsea_logistics.vda5050-min-soc-pct".into(),
                    value: amr_min_soc.to_string(),
                    expected: "VDA 5050 v2.0 AMR minimum battery SoC in 5..=90 %",
                },
            ));
        }

        let mut tam1_key = 0xCBF2_9CE4_8422_2325_u64;
        for &b in tam1_secret.as_bytes() {
            tam1_key ^= u64::from(b);
            tam1_key = tam1_key.wrapping_mul(0x0000_0100_0000_01B3);
        }

        context.register(Rfc9171Bpv7BundlePrimaryAndHopBlockEngine)?;
        if !context.contains::<CcsdsAos132TransferFrameVirtualChannelGuard>() {
            context.register(CcsdsAos132TransferFrameVirtualChannelGuard::new(
                aos_scid as u8,
            ))?;
        }
        if !context.contains::<Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine>() {
            context.register(Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine::new(
                cdm_clearance_m,
                1_500,
            ))?;
        }
        if !context.contains::<Api1130PipelineMassBalanceAndNpwLeakLocator>() {
            context.register(npw_locator)?;
        }
        if !context.contains::<Iso13628SubseaBopEdsAndDeadmanShearRamEngine>() {
            context.register(Iso13628SubseaBopEdsAndDeadmanShearRamEngine::new(
                bop_max_angle as u16,
            ))?;
        }
        if !context.contains::<NaceSp0169CathodicProtectionPolarizationGuard>() {
            context.register(NaceSp0169CathodicProtectionPolarizationGuard)?;
        }
        if !context.contains::<Gs1Sgtin96EpcGen2v2SingulationGuard>() {
            context.register(Gs1Sgtin96EpcGen2v2SingulationGuard::new(tam1_key))?;
        }
        if !context.contains::<Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine>() {
            context.register(Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine::new(
                amr_min_soc as u8,
            ))?;
        }
        if !context.contains::<PharmaceuticalColdChainMktAndExcursionGuard>() {
            context.register(PharmaceuticalColdChainMktAndExcursionGuard::new(60, 83))?;
        }

        Ok(())
    }
}

/// Auto-configuration (#63) registering `HttpEdgeWafAndRequestSmugglingGuard`,
/// `SecurityRedTeamAuditSuite`, and `MultiCoreScalabilityStressEngine` under
/// `linda.enterprise.security_scale_audit.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseSecurityPentestWafAndScalabilityBenchAutoConfiguration;

impl AutoConfiguration for EnterpriseSecurityPentestWafAndScalabilityBenchAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.security_scale_audit"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.security_scale_audit.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<
                HttpEdgeWafAndRequestSmugglingGuard,
            >::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        use linda_core::{MultiCoreScalabilityStressEngine, SecurityRedTeamAuditSuite};

        let env = context.environment();
        let signing_secret = env
            .get("linda.enterprise.security_scale_audit.audit-signing-secret")
            .unwrap_or("linda-default-redteam-audit-signing-secret-2026");
        if signing_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.security_scale_audit.audit-signing-secret".into(),
                    value: "****".to_owned(),
                    expected: "audit-signing-secret >= 16 bytes",
                },
            ));
        }

        let max_body_bytes = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.security_scale_audit.waf-max-body-bytes",
            262_144,
            "Edge WAF max HTTP body bytes in 512..=16_777_216",
        )? as usize;
        let max_headers = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.security_scale_audit.waf-max-headers",
            64,
            "Edge WAF max HTTP headers >= 1",
        )? as usize;
        let cache_cap = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.security_scale_audit.bench-cache-capacity",
            4_096,
            "Scalability benchmark cache capacity >= 64",
        )? as usize;

        let waf = HttpEdgeWafAndRequestSmugglingGuard::new(max_body_bytes, max_headers, 4_096)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.security_scale_audit.waf-max-body-bytes".into(),
                        value: max_body_bytes.to_string(),
                        expected: "waf-max-body-bytes >= 512 and waf-max-headers >= 1",
                    },
                )
            })?;
        let scale_engine =
            MultiCoreScalabilityStressEngine::new(cache_cap, 2_048).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.security_scale_audit.bench-cache-capacity".into(),
                        value: cache_cap.to_string(),
                        expected: "bench-cache-capacity >= 64",
                    },
                )
            })?;

        context.register(waf)?;
        if !context.contains::<SecurityRedTeamAuditSuite>() {
            context.register(SecurityRedTeamAuditSuite)?;
        }
        if !context.contains::<MultiCoreScalabilityStressEngine>() {
            context.register(scale_engine)?;
        }
        Ok(())
    }
}

/// Auto-configuration (#64) for Linear Chained `HotStuff` BFT Consensus (`3f + 1`),
/// Zero-Trust `Seccomp-BPF` / `Landlock ABI v4` / `WASI Preview 2` Sandbox, and
/// Skewed `Zipf(s)` Hotspot Coalescer + `Jepsen` Linearizability Chaos Verifier under
/// `linda.enterprise.bft_sandbox_chaos.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration;

impl AutoConfiguration for EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.bft_sandbox_chaos"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals("linda.enterprise.bft_sandbox_chaos.enabled", "true")
                    .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<HotStuffThreeChainBftEngine>::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        use linda_core::{
            ZeroTrustSyscallAndCapabilitySandbox, ZipfianHotspotCoalescerAndChaosVerifier,
        };

        let env = context.environment();
        let bft_secret = env
            .get("linda.enterprise.bft_sandbox_chaos.bft-domain-secret")
            .unwrap_or("linda-default-hotstuff-bft-domain-secret-2026");
        if bft_secret.trim().len() < 16 {
            return Err(linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.bft_sandbox_chaos.bft-domain-secret".into(),
                    value: "****".to_owned(),
                    expected: "bft-domain-secret >= 16 bytes",
                },
            ));
        }

        let validator_count = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.bft_sandbox_chaos.validator-count",
            7,
            "HotStuff BFT validator count in 4..=512",
        )? as usize;
        let wasi_max_mem_mib = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.bft_sandbox_chaos.wasi-max-memory-mib",
            64,
            "WASI linear memory cap in 1..=4096 MiB",
        )?;
        let keyspace_cardinality = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.bft_sandbox_chaos.zipf-keyspace",
            2_048,
            "Zipf keyspace cardinality in 16..=100_000",
        )? as usize;

        let bft_engine =
            HotStuffThreeChainBftEngine::new(validator_count, bft_secret.as_bytes(), 150, 4_800)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.bft_sandbox_chaos.validator-count".into(),
                            value: validator_count.to_string(),
                            expected: "validator-count in 4..=512",
                        },
                    )
                })?;

        let sandbox = ZeroTrustSyscallAndCapabilitySandbox::enterprise_strict(
            vec!["/app/config".to_owned(), "/etc/ssl/certs".to_owned()],
            vec!["/var/lib/linda".to_owned(), "/tmp/linda-work".to_owned()],
            vec![8080, 8088, 4321],
            vec![443, 5432, 3306, 6379],
            wasi_max_mem_mib,
            10_000_000,
        )
        .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.bft_sandbox_chaos.wasi-max-memory-mib".into(),
                    value: wasi_max_mem_mib.to_string(),
                    expected: "wasi-max-memory-mib in 1..=4096",
                },
            )
        })?;

        let zipf_chaos =
            ZipfianHotspotCoalescerAndChaosVerifier::new(keyspace_cardinality, 1.08, 128, 250)
                .map_err(|_| {
                    linda_core::ContextError::ConfigurationProperties(
                        ConfigurationPropertiesError::InvalidValue {
                            key: "linda.enterprise.bft_sandbox_chaos.zipf-keyspace".into(),
                            value: keyspace_cardinality.to_string(),
                            expected: "zipf-keyspace in 16..=100_000",
                        },
                    )
                })?;

        context.register(bft_engine)?;
        if !context.contains::<ZeroTrustSyscallAndCapabilitySandbox>() {
            context.register(sandbox)?;
        }
        if !context.contains::<ZipfianHotspotCoalescerAndChaosVerifier>() {
            context.register(zipf_chaos)?;
        }
        Ok(())
    }
}

/// Auto-configuration (#65) for Continuous Property-Based Differential Fuzzing (`SplitMix64`),
/// `BTreeMap` Storage/Cache State-Machine Oracle, and Metamorphic `Shamir`/`ChaCha20-Poly1305`/`HotStuff`
/// Verification under `linda.enterprise.fuzz_metamorphic_torture.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseDifferentialFuzzMetamorphicAndPageHeapAutoConfiguration;

impl AutoConfiguration for EnterpriseDifferentialFuzzMetamorphicAndPageHeapAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.fuzz_metamorphic_torture"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals(
                    "linda.enterprise.fuzz_metamorphic_torture.enabled",
                    "true",
                )
                .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<
                linda_core::DeterministicSplitMix64Fuzzer,
            >::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        use linda_core::{
            DeterministicSplitMix64Fuzzer, DifferentialStorageAndCacheOracle,
            MetamorphicCryptoAndBftPropertySuite,
        };

        let env = context.environment();
        let seed = u64::from(parse_runtime_u32_prop(
            &env,
            "linda.enterprise.fuzz_metamorphic_torture.seed",
            20_261_103,
            "32-bit deterministic PRNG seed",
        )?);
        let fuzz_iterations = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.fuzz_metamorphic_torture.fuzz-iterations",
            256,
            "SplitMix64 fuzz iterations in 16..=200_000",
        )? as usize;
        let oracle_operations = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.fuzz_metamorphic_torture.oracle-operations",
            2_048,
            "Differential BTreeMap oracle operations in 32..=250_000",
        )? as usize;
        let crypto_trials = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.fuzz_metamorphic_torture.crypto-trials",
            16,
            "Metamorphic Shamir/Poly1305/HotStuff trials in 4..=10_000",
        )? as usize;

        let fuzzer = DeterministicSplitMix64Fuzzer::new(seed, fuzz_iterations).map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.fuzz_metamorphic_torture.fuzz-iterations".into(),
                    value: fuzz_iterations.to_string(),
                    expected: "fuzz-iterations in 16..=200_000",
                },
            )
        })?;
        let oracle = DifferentialStorageAndCacheOracle::new(seed, oracle_operations, 256, 64)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.fuzz_metamorphic_torture.oracle-operations".into(),
                        value: oracle_operations.to_string(),
                        expected: "oracle-operations in 32..=250_000",
                    },
                )
            })?;
        let metamorphic =
            MetamorphicCryptoAndBftPropertySuite::new(seed, crypto_trials).map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.fuzz_metamorphic_torture.crypto-trials".into(),
                        value: crypto_trials.to_string(),
                        expected: "crypto-trials in 4..=10_000",
                    },
                )
            })?;

        context.register(fuzzer)?;
        if !context.contains::<DifferentialStorageAndCacheOracle>() {
            context.register(oracle)?;
        }
        if !context.contains::<MetamorphicCryptoAndBftPropertySuite>() {
            context.register(metamorphic)?;
        }
        Ok(())
    }
}

/// Auto-configuration (#66) for Deterministic Chaos Fault-Injection Torture
/// (`SplitMix64` schedules, quorum-replicated `KV` cluster, `FNV-1a` self-healing) and
/// `XA` `2PC` in-flight recovery planning under `linda.enterprise.resilience_chaos_torture.*`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnterpriseChaosResilienceFaultInjectionAutoConfiguration;

impl AutoConfiguration for EnterpriseChaosResilienceFaultInjectionAutoConfiguration {
    fn name(&self) -> &'static str {
        "linda.enterprise.resilience_chaos_torture"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![
            Box::new(
                PropertyCondition::equals(
                    "linda.enterprise.resilience_chaos_torture.enabled",
                    "true",
                )
                .match_if_missing(true),
            ),
            Box::new(MissingComponentCondition::<
                linda_core::ReplicatedKvChaosCluster,
            >::new()),
        ]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), linda_core::ContextError> {
        use linda_core::{ChaosResilienceCampaignRunner, ReplicatedKvChaosCluster};

        let env = context.environment();
        let seed = u64::from(parse_runtime_u32_prop(
            &env,
            "linda.enterprise.resilience_chaos_torture.seed",
            20_261_103,
            "32-bit deterministic chaos PRNG seed",
        )?);
        let node_count = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.resilience_chaos_torture.node-count",
            5,
            "chaos cluster node count in 3..=9",
        )? as usize;
        let write_quorum = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.resilience_chaos_torture.write-quorum",
            3,
            "write quorum W in 2..=node_count with W + R > N",
        )? as usize;
        let read_quorum = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.resilience_chaos_torture.read-quorum",
            3,
            "read quorum R in 1..=node_count with W + R > N",
        )? as usize;
        let operations = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.resilience_chaos_torture.operations",
            2_048,
            "chaos campaign client operations in 64..=100_000",
        )? as usize;
        let fault_rate_permille = parse_runtime_u32_prop(
            &env,
            "linda.enterprise.resilience_chaos_torture.fault-rate-permille",
            200,
            "fault injection rate in 1..=900 per mille",
        )?;

        let cluster = ReplicatedKvChaosCluster::new(node_count, write_quorum, read_quorum)
            .map_err(|_| {
                linda_core::ContextError::ConfigurationProperties(
                    ConfigurationPropertiesError::InvalidValue {
                        key: "linda.enterprise.resilience_chaos_torture.write-quorum".into(),
                        value: write_quorum.to_string(),
                        expected: "quorum configuration with W + R > node_count",
                    },
                )
            })?;
        let campaign = ChaosResilienceCampaignRunner::new(
            seed,
            node_count,
            write_quorum,
            read_quorum,
            operations,
            fault_rate_permille,
        )
        .map_err(|_| {
            linda_core::ContextError::ConfigurationProperties(
                ConfigurationPropertiesError::InvalidValue {
                    key: "linda.enterprise.resilience_chaos_torture.operations".into(),
                    value: operations.to_string(),
                    expected: "operations in 64..=100_000 with fault rate <= 900 permille",
                },
            )
        })?;

        context.register(cluster)?;
        if !context.contains::<ChaosResilienceCampaignRunner>() {
            context.register(campaign)?;
        }
        Ok(())
    }
}

/// Full enterprise auto-configuration set: [`standard()`] plus [`TelemetryAutoConfiguration`],
/// [`HardwareAutoConfiguration`], [`FeatureFlagAutoConfiguration`],
/// [`JobQueueAutoConfiguration`], [`AuditChainAutoConfiguration`],
/// [`BlobStorageAutoConfiguration`], [`SloAutoConfiguration`],
/// [`AbacAutoConfiguration`], [`TenantQuotaAutoConfiguration`],
/// [`PrivacyGovernanceAutoConfiguration`], [`FinancialLedgerAutoConfiguration`],
/// [`WebAuthnAutoConfiguration`], [`ClusterShardingAutoConfiguration`],
/// [`ProbabilisticScaleAutoConfiguration`], [`ClusterGossipAutoConfiguration`],
/// [`ConsensusAndTailScaleAutoConfiguration`], [`MultiRegionAndFairnessAutoConfiguration`],
/// [`WalAndTrafficShapingAutoConfiguration`], [`StorageEngineAndAntiEntropyAutoConfiguration`],
/// [`ColumnarTelemetryAndDpopAutoConfiguration`], [`VectorAnnBbrAndRebacAutoConfiguration`],
/// [`HybridSearchSsiAndErasureAutoConfiguration`], [`CdcDedupCalvinAndDpAutoConfiguration`],
/// [`TapirBanditAndXorFilterAutoConfiguration`], [`IbltEnvelopeKmsAndPidAutoConfiguration`],
/// [`ArtCuckooAndThresholdQuorumAutoConfiguration`], [`EpaxosTDigestAndSieveCacheAutoConfiguration`],
/// [`MaglevSurfAndSnapshotCutAutoConfiguration`], [`CraqMonkeyAndS3FifoAutoConfiguration`],
/// [`CorfuMasstreeAndCuckooTableAutoConfiguration`], [`FasterBwTreeAndThetaKllAutoConfiguration`],
/// [`BatchAopAndPredicateAutoConfiguration`], [`StateMachineEipAndBackpressureAutoConfiguration`],
/// [`AiRagConfigEpochAndSessionAutoConfiguration`], [`MtlsTrustAutoConfiguration`], and [`WebhookAutoConfiguration`],
/// plus the wave auto-configurations up to [`EnterpriseChaosResilienceFaultInjectionAutoConfiguration`].
pub fn enterprise() -> Vec<Box<dyn AutoConfiguration>> {
    let mut all = standard();
    all.push(Box::new(TelemetryAutoConfiguration));
    all.push(Box::new(HardwareAutoConfiguration));
    all.push(Box::new(FeatureFlagAutoConfiguration));
    all.push(Box::new(JobQueueAutoConfiguration));
    all.push(Box::new(AuditChainAutoConfiguration));
    all.push(Box::new(BlobStorageAutoConfiguration));
    all.push(Box::new(SloAutoConfiguration));
    all.push(Box::new(AbacAutoConfiguration));
    all.push(Box::new(TenantQuotaAutoConfiguration));
    all.push(Box::new(PrivacyGovernanceAutoConfiguration));
    all.push(Box::new(FinancialLedgerAutoConfiguration));
    all.push(Box::new(WebAuthnAutoConfiguration));
    all.push(Box::new(ClusterShardingAutoConfiguration));
    all.push(Box::new(ProbabilisticScaleAutoConfiguration));
    all.push(Box::new(ClusterGossipAutoConfiguration));
    all.push(Box::new(ConsensusAndTailScaleAutoConfiguration));
    all.push(Box::new(MultiRegionAndFairnessAutoConfiguration));
    all.push(Box::new(WalAndTrafficShapingAutoConfiguration));
    all.push(Box::new(StorageEngineAndAntiEntropyAutoConfiguration));
    all.push(Box::new(ColumnarTelemetryAndDpopAutoConfiguration));
    all.push(Box::new(VectorAnnBbrAndRebacAutoConfiguration));
    all.push(Box::new(HybridSearchSsiAndErasureAutoConfiguration));
    all.push(Box::new(CdcDedupCalvinAndDpAutoConfiguration));
    all.push(Box::new(TapirBanditAndXorFilterAutoConfiguration));
    all.push(Box::new(IbltEnvelopeKmsAndPidAutoConfiguration));
    all.push(Box::new(ArtCuckooAndThresholdQuorumAutoConfiguration));
    all.push(Box::new(EpaxosTDigestAndSieveCacheAutoConfiguration));
    all.push(Box::new(MaglevSurfAndSnapshotCutAutoConfiguration));
    all.push(Box::new(CraqMonkeyAndS3FifoAutoConfiguration));
    all.push(Box::new(CorfuMasstreeAndCuckooTableAutoConfiguration));
    all.push(Box::new(FasterBwTreeAndThetaKllAutoConfiguration));
    all.push(Box::new(BatchAopAndPredicateAutoConfiguration));
    all.push(Box::new(StateMachineEipAndBackpressureAutoConfiguration));
    all.push(Box::new(AiRagConfigEpochAndSessionAutoConfiguration));
    all.push(Box::new(EnterpriseModulithGatewayAutoConfiguration));
    all.push(Box::new(EnterpriseStreamWorkflowAndAclAutoConfiguration));
    all.push(Box::new(EnterpriseSchedulerGraphqlAndOidcAutoConfiguration));
    all.push(Box::new(EnterpriseConfigBusRsocketAndDmnAutoConfiguration));
    all.push(Box::new(EnterpriseIdentityAmqpAndHateoasAutoConfiguration));
    all.push(Box::new(EnterpriseSoapFixAndDiscoveryAutoConfiguration));
    all.push(Box::new(EnterpriseIotEdiAndPqcAutoConfiguration));
    all.push(Box::new(
        EnterprisePaymentsAttestationAndGridAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseAvionicsSupplyChainAndOranAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseRoboticsHftAndMpcPrivacyAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseDicomBuildingAndExperimentAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseIndustrialWalletAndAviationAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseMediaProvenanceBroadcastAndJmapAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseTelco5gSpatialAndZkLedgerAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseLakehouseRegtechAndMlsPrivacyAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseBgpRpkiCxlRdmaAndDoraOscalAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseQuicHttp3OpenLineageAndRtcmGnssAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseWebRtcRedfishBmcAndSecsGemFabAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseScadaDnp3GenomicsAndDnssecDaneAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseRailEtcsQuantumQkdAndOpticalOtnAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseSecurityPentestWafAndScalabilityBenchAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseDifferentialFuzzMetamorphicAndPageHeapAutoConfiguration,
    ));
    all.push(Box::new(
        EnterpriseChaosResilienceFaultInjectionAutoConfiguration,
    ));
    all.push(Box::new(MtlsTrustAutoConfiguration));
    all.push(Box::new(WebhookAutoConfiguration));
    all
}

/// Applies every configuration in order, stopping at the first failure.
///
/// Returns whether each one applied, in the same order. A failure leaves the
/// report written and the earlier configurations applied: the context is left
/// exactly as it was when the error was raised, which is how a startup failure
/// stays diagnosable.
pub fn apply_all(
    configurations: &[Box<dyn AutoConfiguration>],
    context: &ApplicationContext,
) -> Result<Vec<bool>, linda_core::ContextError> {
    let mut applied = Vec::with_capacity(configurations.len());
    for configuration in configurations {
        applied.push(apply(configuration.as_ref(), context)?);
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use linda_core::{CacheOptions, EnvironmentBuilder, LogLevel};

    /// `LogRegistry::global` is process-wide, so the tests that configure it take
    /// turns instead of racing each other: this is test-only state, which is why
    /// the production path never needs it.
    static GLOBAL_LOGGING: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn global_logging() -> std::sync::MutexGuard<'static, ()> {
        GLOBAL_LOGGING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn property_condition_matches_and_honors_missing_behavior() {
        let environment = EnvironmentBuilder::new()
            .property("feature.cache", "true")
            .build();
        let context = ApplicationContext::new(environment);
        assert!(PropertyCondition::equals("feature.cache", "true").matches(&context));
        assert!(!PropertyCondition::equals("feature.cache", "false").matches(&context));
        assert!(PropertyCondition::present("feature.cache").matches(&context));
        assert!(PropertyCondition::equals("absent", "x")
            .match_if_missing(true)
            .matches(&context));
    }

    #[test]
    fn profile_condition_supports_or_and_and_semantics() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .profile("dev")
                .profile("local")
                .build(),
        );

        assert!(ProfileCondition::any(["dev", "prod"]).matches(&context));
        assert!(!ProfileCondition::any(["prod", "staging"]).matches(&context));
        assert!(ProfileCondition::all(["dev", "!prod"]).matches(&context));
        assert!(!ProfileCondition::all(["dev", "prod"]).matches(&context));
        assert!(ProfileCondition::not("prod").matches(&context));
        assert!(!ProfileCondition::not("dev").matches(&context));
        assert!(ProfileCondition::any(["dev"]).profiles() == ["dev".to_owned()]);
        assert!(ProfileCondition::all(["dev"]).requires_all());
        assert!(!ProfileCondition::any(["dev"]).requires_all());
    }

    #[test]
    fn profile_condition_gates_configuration() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().profile("dev").build());

        let applied = configure_if(&ProfileCondition::any(["dev"]), &context, |context| {
            context.register(String::from("dev bean"))?;
            Ok(())
        })
        .expect("dev configuration");
        assert!(applied);
        assert!(context.contains::<String>());

        let skipped = configure_if(&ProfileCondition::not("dev"), &context, |context| {
            context.register(1_u8)?;
            Ok(())
        })
        .expect("production configuration");
        assert!(!skipped);
        assert!(!context.contains::<u8>());
    }

    #[test]
    fn conditions_describe_themselves_and_their_observation() {
        let environment = EnvironmentBuilder::new()
            .property("cache.enabled", "false")
            .build();
        let context = ApplicationContext::new(environment);

        let property = PropertyCondition::equals("cache.enabled", "true");
        assert_eq!(
            property.description(),
            "property `cache.enabled` equals `true`"
        );
        assert_eq!(
            property.observation(&context).as_deref(),
            Some("property `cache.enabled` is `false`")
        );

        let present = PropertyCondition::present("cache.enabled");
        assert_eq!(present.description(), "property `cache.enabled` is set");
        let missing = PropertyCondition::present("cache.absent").match_if_missing(true);
        assert_eq!(
            missing.observation(&context).as_deref(),
            Some("property `cache.absent` is not set, which matches")
        );

        let environment = EnvironmentBuilder::new()
            .profile("dev")
            .profile("local")
            .build();
        let context = ApplicationContext::new(environment);
        let profile = ProfileCondition::all(["dev", "!prod"]);
        assert_eq!(profile.description(), "profile all([\"dev\", \"!prod\"])");
        // The `any` form is byte-for-byte the one profile-gated beans report.
        assert_eq!(
            ProfileCondition::any(["dev", "!prod"]).description(),
            linda_core::describe_profiles(&["dev", "!prod"])
        );
        assert_eq!(
            profile.observation(&context).as_deref(),
            Some("active profiles are [dev, local]")
        );
        assert_eq!(
            ProfileCondition::any(["dev"])
                .observation(&ApplicationContext::default())
                .as_deref(),
            Some("active profiles are no active profile")
        );

        let context = ApplicationContext::default();
        let missing_component = MissingComponentCondition::<u8>::new();
        assert!(missing_component
            .description()
            .starts_with("missing component `u8`"));
        assert!(missing_component
            .observation(&context)
            .expect("observation")
            .contains("is not registered"));
        context.register(1_u8).expect("register bean");
        assert!(missing_component
            .observation(&context)
            .expect("observation")
            .contains("is already registered"));
    }

    #[test]
    fn configure_if_records_every_evaluation_on_the_context() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().profile("dev").build());

        let applied = configure_if(&ProfileCondition::any(["dev"]), &context, |context| {
            context.register(String::from("dev bean"))?;
            Ok(())
        })
        .expect("dev configuration");
        assert!(applied);

        let skipped = configure_if(&ProfileCondition::not("dev"), &context, |context| {
            context.register(1_u8)?;
            Ok(())
        })
        .expect("production configuration");
        assert!(!skipped);

        let report = context.conditions();
        assert_eq!(report.len(), 2);
        let positive = report.positive_matches();
        let negative = report.negative_matches();
        assert_eq!(positive.len(), 1);
        assert_eq!(negative.len(), 1);
        // Without a name the entry is labelled with the condition type.
        assert_eq!(positive[0].name, "ProfileCondition");
        assert_eq!(positive[0].condition, "profile any([\"dev\"])");
        assert_eq!(positive[0].message, "active profiles are [dev]");
        assert_eq!(negative[0].condition, "profile any([\"!dev\"])");
    }

    #[test]
    fn configure_if_named_labels_entries_and_records_failures() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().build());

        let applied = configure_if_named(
            "petclinic.cache",
            &PropertyCondition::equals("cache.enabled", "true"),
            &context,
            |context| {
                context.register(String::from("cache"))?;
                Ok(())
            },
        )
        .expect("cache configuration");
        assert!(!applied);
        assert!(!context.contains::<String>());

        let entry = context.conditions().entries()[0].clone();
        assert_eq!(entry.name, "petclinic.cache");
        assert!(!entry.matched);
        assert_eq!(entry.condition, "property `cache.enabled` equals `true`");
        assert_eq!(entry.message, "property `cache.enabled` is not set");
        assert_eq!(entry.report(), entry.message);

        // The evaluation is recorded even when the configuration itself fails.
        let error = configure_if_named(
            "petclinic.broken",
            &PropertyCondition::equals("cache.enabled", "true").match_if_missing(true),
            &context,
            |_| Err(linda_core::ContextError::ContextFrozen),
        )
        .expect_err("the closure fails");
        assert!(matches!(error, linda_core::ContextError::ContextFrozen));
        assert_eq!(context.conditions().len(), 2);
        assert!(context.conditions().entries()[1].matched);
    }

    #[test]
    fn records_unconditional_configurations() {
        let context = ApplicationContext::default();
        let entry = record_unconditional("linda.web", &context);

        assert!(entry.matched);
        assert_eq!(entry.name, "linda.web");
        assert_eq!(entry.condition, "");
        assert_eq!(entry.report(), "no condition; always applied");
        assert_eq!(context.conditions().positive_matches().len(), 1);
    }

    #[test]
    fn apply_runs_configurations_whose_conditions_all_hold() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .profile("dev")
                .property("cache.enabled", "true")
                .build(),
        );

        // Two conditions, one of which does not hold: nothing is configured.
        struct Queue;
        impl AutoConfiguration for Queue {
            fn name(&self) -> &'static str {
                "linda.queue"
            }

            fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
                vec![
                    Box::new(ProfileCondition::any(["dev"])),
                    Box::new(PropertyCondition::present("queue.url")),
                ]
            }

            fn configure(
                &self,
                context: &ApplicationContext,
            ) -> Result<(), linda_core::ContextError> {
                context.register(1_u8)?;
                Ok(())
            }
        }

        assert!(!apply(&Queue, &context).expect("queue configuration"));
        assert!(!context.contains::<u8>());
        let entries = context.conditions().entries();
        assert_eq!(entries.len(), 2);
        assert!(entries[0].matched);
        assert!(!entries[1].matched);
        assert_eq!(entries[0].name, "linda.queue");
        assert_eq!(entries[0].message, "active profiles are [dev]");
        assert_eq!(entries[1].message, "property `queue.url` is not set");

        // Every condition holds: the configuration runs and both match.
        struct Cache;
        impl AutoConfiguration for Cache {
            fn name(&self) -> &'static str {
                "linda.cache"
            }

            fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
                vec![
                    Box::new(PropertyCondition::equals("cache.enabled", "true")),
                    Box::new(MissingComponentCondition::<String>::new()),
                ]
            }

            fn configure(
                &self,
                context: &ApplicationContext,
            ) -> Result<(), linda_core::ContextError> {
                context.register(String::from("cache"))?;
                Ok(())
            }
        }

        assert!(apply(&Cache, &context).expect("cache configuration"));
        assert!(context.contains::<String>());
        let entries = context.conditions().entries();
        assert_eq!(entries.len(), 4);
        assert!(entries[2].matched && entries[3].matched);
        assert_eq!(
            entries[2].condition,
            "property `cache.enabled` equals `true`"
        );
        assert!(entries[3]
            .condition
            .starts_with("missing component `alloc::string::String`"));

        // An unconditional configuration always applies and is recorded as such.
        struct Web;
        impl AutoConfiguration for Web {
            fn name(&self) -> &'static str {
                "linda.web"
            }

            fn configure(
                &self,
                context: &ApplicationContext,
            ) -> Result<(), linda_core::ContextError> {
                context.register(2_u8)?;
                Ok(())
            }
        }

        assert!(apply(&Web, &context).expect("web configuration"));
        let entry = context
            .conditions()
            .entries()
            .last()
            .cloned()
            .expect("entry");
        assert_eq!(entry.name, "linda.web");
        assert_eq!(entry.report(), "no condition; always applied");
    }

    #[test]
    fn logging_auto_configuration_registers_the_global_registry() {
        let _global = global_logging();
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("logging.level", "debug")
                .property("logging.level.petclinic_rust::pets", "off")
                .build(),
        );

        assert!(apply(&LoggingAutoConfiguration, &context).expect("logging configuration"));

        // One registry: the bean is the global one the macros write through, and
        // it carries the levels from the environment.
        let registry = context.get::<LogRegistry>().expect("registry");
        assert!(Arc::ptr_eq(&registry, &LogRegistry::global()));
        assert_eq!(registry.default_level(), LogLevel::Debug);
        assert_eq!(
            registry.configured_level("petclinic_rust::pets"),
            Some(LogLevel::Off)
        );
        // Hierarchy still applies on top of what the properties configured.
        assert_eq!(
            registry.level_for("petclinic_rust::pets::repo"),
            LogLevel::Off
        );
        let entry = context
            .conditions()
            .entries()
            .into_iter()
            .find(|entry| entry.name == "linda.logging")
            .expect("condition entry");
        assert!(entry.matched);

        // The global registry outlives the test: put it back where it was.
        registry.reset_level("ROOT");
        registry.reset_level("petclinic_rust::pets");
    }

    /// A directory that disappears when the test ends.
    fn temporary_directory(label: &str) -> PathBuf {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "linda-autoconfigure-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("temporary directory");
        directory
    }

    #[test]
    fn logging_files_are_read_from_the_environment() {
        // No file property at all is the quiet default: no sink is attached.
        let context = ApplicationContext::default();
        assert_eq!(
            file_sink_options(&context.environment()).expect("no options"),
            None
        );

        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("logging.file.name", "logs/app.log")
                .property("logging.file.max-size", "10MB")
                .property("logging.file.max-files", "3")
                .property("logging.file.append", "false")
                .build(),
        );
        let (path, options) = file_sink_options(&context.environment())
            .expect("options")
            .expect("a file name asks for a sink");
        assert_eq!(path, PathBuf::from("logs/app.log"));
        assert_eq!(options.max_size, Some(10 * 1024 * 1024));
        assert_eq!(options.max_files, 3);
        assert!(!options.append);

        // A directory is enough: the file inside has a fixed name.
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("logging.file.path", "logs")
                .build(),
        );
        let (path, options) = file_sink_options(&context.environment())
            .expect("options")
            .expect("a directory asks for a sink");
        assert_eq!(path, PathBuf::from("logs").join("linda.log"));
        assert_eq!(options.max_size, None, "no limit is the default");
        assert_eq!(options.max_files, 0);
        assert!(options.append);
    }

    #[test]
    fn unusable_file_options_fail_with_their_key() {
        for (key, value, expected) in [
            (
                "logging.file.max-size",
                "10 floppies",
                "logging.file.max-size",
            ),
            ("logging.file.max-files", "many", "logging.file.max-files"),
            ("logging.file.append", "sometimes", "logging.file.append"),
        ] {
            let context = ApplicationContext::new(
                EnvironmentBuilder::new()
                    .property("logging.file.name", "app.log")
                    .property(key, value)
                    .build(),
            );
            let error = file_sink_options(&context.environment())
                .expect_err(&format!("`{key}` must be rejected"));
            assert!(
                matches!(&error, LoggingError::InvalidFileOption { key: rejected, .. } if rejected == expected),
                "{key}: {error}"
            );
        }
    }

    #[test]
    fn the_logging_configuration_writes_the_file_next_to_the_console() {
        let _global = global_logging();
        let directory = temporary_directory("file-sink");
        let path = directory.join("app.log");
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("logging.level.root", "info")
                .property("logging.file.name", path.to_string_lossy().to_string())
                .property("logging.file.max-size", "1MB")
                .build(),
        );

        assert!(apply(&LoggingAutoConfiguration, &context).expect("logging configuration"));

        let registry = context.get::<LogRegistry>().expect("registry");
        assert_eq!(registry.log_file().as_deref(), Some(path.as_path()));
        assert_eq!(registry.default_level(), LogLevel::Info);
        registry.log(LogLevel::Info, "petclinic_rust", "saved to the file");
        // Filtered before any sink, so the file stays in step with the console.
        registry.log(LogLevel::Debug, "petclinic_rust", "filtered out");

        assert_eq!(
            std::fs::read_to_string(&path).expect("read the log file"),
            "INFO petclinic_rust saved to the file\n"
        );

        // The context now holds a registry, so the same configuration is skipped:
        // that is what the condition is for.
        assert!(!apply(&LoggingAutoConfiguration, &context).expect("apply again"));

        // A second context applies it again — a fresh startup in the same process —
        // and the file already attached to the global registry is not attached a
        // second time, so one record stays one line.
        let second = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("logging.file.name", path.to_string_lossy().to_string())
                .build(),
        );
        assert!(apply(&LoggingAutoConfiguration, &second).expect("apply to a new context"));
        registry.log(LogLevel::Info, "petclinic_rust", "once per record");
        assert_eq!(
            std::fs::read_to_string(&path)
                .expect("read the log file")
                .lines()
                .count(),
            2,
            "two records, not three: the file is attached once"
        );

        // The global registry outlives the test: put it back where it was.
        registry.reset_level("ROOT");
        std::fs::remove_dir_all(&directory).expect("clean the directory");
    }

    #[test]
    fn a_registry_the_application_registered_wins() {
        let context = ApplicationContext::default();
        let own = Arc::new(LogRegistry::new());
        own.set_default_level(LogLevel::Warn);
        context
            .register_named_arc("my_log_registry", Arc::clone(&own), Vec::new())
            .expect("register registry");

        assert!(!apply(&LoggingAutoConfiguration, &context).expect("logging configuration"));

        let registry = context.get::<LogRegistry>().expect("registry");
        assert!(Arc::ptr_eq(&registry, &own));
        // Nothing touched the global registry on the application's behalf.
        let entry = context
            .conditions()
            .entries()
            .into_iter()
            .find(|entry| entry.name == "linda.logging")
            .expect("condition entry");
        assert!(!entry.matched);
    }

    #[test]
    fn an_unknown_level_fails_the_logging_configuration_with_its_key() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("logging.level.petclinic_rust", "verbose")
                .build(),
        );

        let error = apply(&LoggingAutoConfiguration, &context).expect_err("unknown level");

        match error {
            linda_core::ContextError::Logging(error) => {
                assert!(
                    error.to_string().contains("logging.level.petclinic_rust"),
                    "{error}"
                );
            }
            other => panic!("expected a logging failure, got {other}"),
        }
        // The condition was recorded before the failure, as always.
        assert!(context
            .conditions()
            .entries()
            .iter()
            .any(|entry| entry.name == "linda.logging"));
        assert!(!context.contains::<LogRegistry>());
    }

    #[test]
    fn the_standard_set_applies_in_order_and_respects_what_is_registered() {
        let _global = global_logging();
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.default-ttl", "30s")
                .property("logging.level", "warn")
                .build(),
        );

        let applied = apply_all(&standard(), &context).expect("standard set");

        assert_eq!(applied, vec![true, true, true]);
        assert!(context.contains::<CacheManager>());
        assert!(context.contains::<LogRegistry>());
        assert!(context.contains::<CacheProperties>());
        assert!(context.contains::<MetricsRegistry>());
        // Order is the declaration order, and it is visible in the report.
        let names = context
            .conditions()
            .entries()
            .into_iter()
            .map(|entry| entry.name)
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["linda.cache", "linda.logging", "linda.metrics"]);

        LogRegistry::global().reset_level("ROOT");
    }

    #[test]
    fn applying_the_standard_set_twice_changes_nothing() {
        let _global = global_logging();
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.default-ttl", "30s")
                .build(),
        );

        assert_eq!(
            apply_all(&standard(), &context).expect("first"),
            vec![true, true, true]
        );
        // Every configuration registers what it configures on its first run, so the
        // second run is a no-op instead of a duplicate-bean error.
        assert_eq!(
            apply_all(&standard(), &context).expect("second"),
            vec![false, false, false]
        );
        assert_eq!(context.scheduler().descriptions().len(), 0);

        LogRegistry::global().reset_level("ROOT");
    }

    #[test]
    fn metrics_configuration_registers_the_registry_with_the_configured_tags() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("management.metrics.tags.instance", "petclinic-1")
                .property("management.metrics.tags.region", "eu-south")
                .build(),
        );

        assert!(apply(&MetricsAutoConfiguration, &context).expect("metrics configuration"));
        let metrics = context.get::<MetricsRegistry>().expect("registry bean");
        assert_eq!(
            metrics.common_tags(),
            &[
                ("instance".to_owned(), "petclinic-1".to_owned()),
                ("region".to_owned(), "eu-south".to_owned()),
            ]
        );
        // What the application records through the bean is what the endpoints read,
        // because a registry is a handle to one shared table.
        metrics
            .increment("petclinic_pets_saved_total")
            .expect("counter");
        let snapshot = context
            .get::<MetricsRegistry>()
            .expect("registry")
            .metric("petclinic_pets_saved_total")
            .expect("the series the bean recorded");

        assert_eq!(snapshot.measurements[0].value, 1.0);
        assert_eq!(snapshot.available_tags[0].tag, "instance");
    }

    #[test]
    fn metrics_configuration_respects_a_registry_the_application_registered() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().build());
        let own = MetricsRegistry::new();
        own.increment("petclinic_pets_saved_total")
            .expect("counter");
        context.register(own).expect("register the registry");

        assert!(!apply(&MetricsAutoConfiguration, &context).expect("registration"));
        // The application's registry is the one that stays: its series are intact.
        assert_eq!(
            context
                .get::<MetricsRegistry>()
                .expect("registry")
                .metric("petclinic_pets_saved_total")
                .expect("series")
                .measurements[0]
                .value,
            1.0
        );
    }

    #[test]
    fn metrics_configuration_reports_a_malformed_tag_key() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("management.metrics.tags.with dash", "value")
                .build(),
        );

        let error = apply(&MetricsAutoConfiguration, &context).expect_err("invalid tag key");

        assert!(matches!(
            error,
            linda_core::ContextError::Metrics(linda_core::MetricError::InvalidTagKey(key))
                if key == "with dash"
        ));
        assert!(!context.contains::<MetricsRegistry>());
    }

    #[test]
    fn described_conditions_expose_the_condition_trait() {
        let context = ApplicationContext::new(EnvironmentBuilder::new().profile("prod").build());
        let condition: Box<dyn DescribedCondition> = Box::new(ProfileCondition::any(["dev"]));

        assert!(!condition.evaluate(&context));
        assert_eq!(condition.describe(), "profile any([\"dev\"])");
        assert_eq!(
            condition.observe(&context).as_deref(),
            Some("active profiles are [prod]")
        );
    }

    #[test]
    fn missing_component_condition_tracks_context_registration() {
        let context = ApplicationContext::default();
        assert!(MissingComponentCondition::<u8>::new().matches(&context));
        context.register(1_u8).expect("register bean");
        assert!(!MissingComponentCondition::<u8>::new().matches(&context));
    }

    #[test]
    fn cache_auto_configuration_registers_the_manager_and_its_sweep() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.default-ttl", "30s")
                .property("cache.max-entries", "4")
                .property("cache.sweep-interval", "1m")
                .build(),
        );

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        // The table reached the manager, which any bean can now inject by type.
        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(
            manager.default_options().ttl(),
            Some(std::time::Duration::from_secs(30))
        );
        assert_eq!(manager.default_options().max_entries(), Some(4));
        // The prefix is bound, so `/actuator/configprops` can show it.
        assert_eq!(
            context.get::<CacheProperties>().expect("properties").ttl(),
            Some(std::time::Duration::from_secs(30))
        );
        // The sweep runs on the interval the table asked for.
        let jobs = context.scheduler().descriptions();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].name, CacheAutoConfiguration::SWEEP_JOB_NAME);
        assert_eq!(
            jobs[0].timing,
            JobTiming::FixedRate(std::time::Duration::from_secs(60))
        );
        // And the decision is explained in `/actuator/conditions`.
        let entry = context
            .conditions()
            .entries()
            .into_iter()
            .find(|entry| entry.name == "linda.cache")
            .expect("condition entry");
        assert!(entry.matched);
        assert!(entry.report().contains("is not registered"), "{entry:?}");
    }

    #[test]
    fn an_application_manager_wins_over_the_default_one() {
        let context = ApplicationContext::default();
        let own = Arc::new(
            CacheManager::new().with_default_options(CacheOptions::new().with_max_entries(9)),
        );
        context
            .register_named_arc("my_cache_manager", Arc::clone(&own), Vec::new())
            .expect("register manager");

        assert!(!apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        // Nothing was replaced: the manager is the application's, and no job exists.
        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(manager.default_options().max_entries(), Some(9));
        assert!(context.scheduler().descriptions().is_empty());
        assert!(!context.contains::<CacheProperties>());
        let entry = context
            .conditions()
            .entries()
            .into_iter()
            .find(|entry| entry.name == "linda.cache")
            .expect("condition entry");
        assert!(!entry.matched);
        assert!(entry.report().contains("already registered"), "{entry:?}");
    }

    #[test]
    fn cache_auto_configuration_carries_the_name_overrides() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.default-ttl", "30s")
                .property("cache.names.pets.ttl", "5s")
                .build(),
        );

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(
            manager.cache::<u32>("pets").expect("cache").options().ttl(),
            Some(std::time::Duration::from_secs(5))
        );
        assert_eq!(
            manager
                .cache::<u32>("owners")
                .expect("cache")
                .options()
                .ttl(),
            Some(std::time::Duration::from_secs(30))
        );
    }

    #[test]
    fn cache_auto_configuration_without_a_table_still_serves_caches() {
        let context = ApplicationContext::default();

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        // No limits and no timer: the table said nothing, so nothing is assumed.
        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(manager.default_options().ttl(), None);
        assert!(context.scheduler().descriptions().is_empty());
        manager.cache::<u32>("pets").expect("cache");
        assert_eq!(
            context.get::<CacheManager>().expect("manager").names(),
            vec!["pets"]
        );
    }

    #[test]
    fn an_application_job_keeps_its_own_sweep_cadence() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.sweep-interval", "5s")
                .build(),
        );
        context
            .scheduler()
            .schedule(
                CacheAutoConfiguration::SWEEP_JOB_NAME,
                JobTiming::FixedRate(std::time::Duration::from_secs(1)),
                || async { Ok(()) },
            )
            .expect("schedule sweep");

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        // One job, the application's: the default does not fight it.
        let jobs = context.scheduler().descriptions();
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            jobs[0].timing,
            JobTiming::FixedRate(std::time::Duration::from_secs(1))
        );
    }

    #[test]
    fn bound_properties_are_reused_instead_of_registered_twice() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.default-ttl", "45s")
                .build(),
        );
        // A caller may bind the prefix itself to read the table before this runs.
        context
            .register_configuration_properties::<CacheProperties>()
            .expect("bind properties");

        assert!(apply(&CacheAutoConfiguration, &context).expect("cache configuration"));

        assert_eq!(
            context.get::<CacheProperties>().expect("properties").ttl(),
            Some(std::time::Duration::from_secs(45))
        );
        let manager = context.get::<CacheManager>().expect("manager");
        assert_eq!(
            manager.default_options().ttl(),
            Some(std::time::Duration::from_secs(45))
        );
    }

    #[test]
    fn a_malformed_cache_table_fails_the_configuration_with_the_key() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("cache.max-entries", "many")
                .build(),
        );

        let error = apply(&CacheAutoConfiguration, &context).expect_err("malformed table");

        match error {
            linda_core::ContextError::ConfigurationProperties(error) => {
                assert!(error.to_string().contains("cache.max-entries"), "{error}");
            }
            other => panic!("expected a binding failure, got {other}"),
        }
        // The condition was still recorded, so the failure is explained too.
        assert!(context
            .conditions()
            .entries()
            .iter()
            .any(|entry| entry.name == "linda.cache"));
        assert!(!context.contains::<CacheManager>());
    }

    #[test]
    fn telemetry_and_hardware_auto_configurations_register_beans_and_validate_properties() {
        let _guard = global_logging();
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("application.name", "orders-api")
                .property("management.tracing.max-spans", "128")
                .property("runtime.workload", "io")
                .build(),
        );

        let applied = apply_all(&enterprise(), &context).expect("enterprise set");
        assert_eq!(
            applied,
            vec![
                true, true, true, true, true, true, true, true, true, true, true, true, true, true,
                true, true, true, true, true, true, true, true, true, true, true, true, true, true,
                true, true, true, true, true, true, true, true, true, true, true, true, true, true,
                true, true, true, true, true, true, true, true, true, true, true, true, true, true,
                true, true, true, true, true, true, true, true, false, false
            ]
        );
        let tracer = context.get::<Tracer>().expect("tracer bean");
        assert_eq!(tracer.service_name(), "orders-api");
        let plan = context.get::<RuntimeTuningPlan>().expect("tuning plan");
        assert!(plan.tokio_worker_threads >= 1);
        assert!(context.contains::<HardwareProfile>());
        assert!(context.contains::<FeatureFlagRegistry>());
        assert!(context.contains::<InMemoryJobQueue>());
        assert!(context.contains::<InMemoryAuditLedger>());
        assert!(context.contains::<InMemoryBlobStore>());
        assert!(context.contains::<SloTracker>());
        assert!(context.contains::<AbacPolicyEngine>());
        assert!(context.contains::<InMemoryTenantQuotaEngine>());
        assert!(context.contains::<InMemoryPrivacyRegistry>());
        assert!(context.contains::<InMemoryDoubleEntryLedger>());
        assert!(context.contains::<InMemoryPasskeyRegistry>());
        assert!(!context.contains::<MtlsTrustVerifier>());
        assert!(!context.contains::<PresignedBlobSigner>());
        assert!(!context.contains::<WebhookVerifier>());
    }

    #[test]
    fn abac_auto_configuration_binds_cidr_perimeter_and_rejects_malformed_cidr() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.security.abac.corporate-cidr", "10.10.0.0/16")
                .build(),
        );
        assert!(apply(&AbacAutoConfiguration, &ctx).expect("valid abac"));
        let abac = ctx.get::<AbacPolicyEngine>().expect("abac bean");
        assert!(abac.requires_tenant_match());
        assert_eq!(abac.rule_count(), 1);

        let bad = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.security.abac.corporate-cidr", "999.0.0.1/8")
                .build(),
        );
        assert!(apply(&AbacAutoConfiguration, &bad).is_err());
    }

    #[test]
    fn slo_auto_configuration_binds_custom_bps_and_rejects_out_of_range_target() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.slo.target-bps", "9950")
                .property("linda.slo.apdex-satisfied-ms", "150")
                .build(),
        );
        assert!(apply(&SloAutoConfiguration, &ctx).expect("valid slo config"));
        let slo = ctx.get::<SloTracker>().expect("slo bean");
        assert_eq!(slo.spec().target_availability_bps, 9_950);
        assert_eq!(slo.spec().apdex_satisfied_millis, 150);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.slo.target-bps", "10000")
                .build(),
        );
        assert!(apply(&SloAutoConfiguration, &bad_ctx).is_err());
    }

    #[test]
    fn blob_storage_auto_configuration_parses_size_registers_signer_and_redacts_secret() {
        let secret = "blob_presign_super_sensitive_secret_key_0001";
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.storage.max-object-bytes", "8MiB")
                .property("linda.storage.signing-secret", secret)
                .build(),
        );
        assert!(apply(&BlobStorageAutoConfiguration, &ctx).expect("valid blob storage"));
        let store = ctx.get::<InMemoryBlobStore>().expect("blob store bean");
        assert_eq!(store.max_object_bytes(), 8 * 1024 * 1024);
        assert!(ctx.contains::<PresignedBlobSigner>());
        for entry in ctx.conditions().entries() {
            assert!(
                !entry.message.contains(secret),
                "leaked blob signing secret: {}",
                entry.message
            );
        }
    }

    #[test]
    fn audit_chain_auto_configuration_respects_enabled_toggle_and_existing_bean() {
        let disabled_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.audit.enabled", "false")
                .build(),
        );
        assert!(!apply(&AuditChainAutoConfiguration, &disabled_ctx).expect("disabled audit"));
        assert!(!disabled_ctx.contains::<InMemoryAuditLedger>());

        let enabled_ctx = ApplicationContext::new(EnvironmentBuilder::new().build());
        assert!(apply(&AuditChainAutoConfiguration, &enabled_ctx).expect("default audit"));
        assert!(enabled_ctx.contains::<InMemoryAuditLedger>());
        assert!(!apply(&AuditChainAutoConfiguration, &enabled_ctx).expect("already registered"));
    }

    #[test]
    fn webhook_auto_configuration_registers_verifier_and_redacts_secret_in_conditions() {
        let raw_secret = "whsec_super_sensitive_256bit_secret_do_not_leak";
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.webhook.secret", raw_secret)
                .property(
                    "linda.webhook.previous-secret",
                    "whsec_previous_rotation_secret_0001",
                )
                .property("linda.webhook.max-skew-seconds", "180")
                .build(),
        );
        assert!(apply(&WebhookAutoConfiguration, &context).expect("valid webhook config"));
        assert!(context.contains::<WebhookVerifier>());

        // Ensure `/actuator/conditions` NEVER leaks the raw secret value!
        for entry in context.conditions().entries() {
            assert!(
                !entry.message.contains(raw_secret),
                "leaked secret in condition message: {}",
                entry.message
            );
        }
        assert!(context
            .conditions()
            .entries()
            .iter()
            .any(|e| e.name == "linda.webhook" && e.message.contains("[REDACTED]")));

        // Too-short secret fails with redacted error value
        let short_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.webhook.secret", "short-secret")
                .build(),
        );
        let err = apply(&WebhookAutoConfiguration, &short_ctx).expect_err("short secret");
        assert!(
            err.to_string().contains("linda.webhook.secret")
                && !err.to_string().contains("short-secret"),
            "{err}"
        );
    }

    #[test]
    fn feature_flag_auto_configuration_hydrates_flags_and_rejects_invalid_bps() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.features.fast-search.rollout-bps", "5000")
                .build(),
        );
        assert!(apply(&FeatureFlagAutoConfiguration, &context).expect("valid feature flags"));
        let flags = context.get::<FeatureFlagRegistry>().expect("registry bean");
        assert_eq!(flags.len(), 1);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.features.fast-search.rollout-bps", "99999")
                .build(),
        );
        let err = apply(&FeatureFlagAutoConfiguration, &bad_ctx).expect_err("out of range bps");
        assert!(
            err.to_string()
                .contains("linda.features.fast-search.rollout-bps"),
            "{err}"
        );
    }

    #[test]
    fn hardware_auto_configuration_rejects_unknown_workload_with_key_name() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("runtime.workload", "quantum-gpu")
                .build(),
        );
        let err = apply(&HardwareAutoConfiguration, &context).expect_err("invalid workload");
        assert!(err.to_string().contains("runtime.workload"), "{err}");
    }

    #[test]
    fn tenant_quota_auto_configuration_binds_limits_sizes_and_rejects_bad_bps() {
        use linda_core::QuotaGovernancePort;

        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.quotas.default-tier", "business")
                .property("linda.quotas.api-requests-limit", "500")
                .property("linda.quotas.storage-bytes-limit", "2GB")
                .property("linda.quotas.soft-warn-bps", "7500")
                .build(),
        );
        assert!(apply(&TenantQuotaAutoConfiguration, &context).expect("valid quota config"));
        let engine = context
            .get::<InMemoryTenantQuotaEngine>()
            .expect("quota engine registered");
        assert_eq!(engine.default_tier_name(), "business");
        let decision = engine
            .check_and_consume("acme", &QuotaMetric::ApiRequests, 400, 60)
            .expect("consume quota");
        assert_eq!(decision.hard_limit, 500);
        assert_eq!(decision.utilization_bps, 8_000);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.quotas.soft-warn-bps", "25000")
                .build(),
        );
        let err = apply(&TenantQuotaAutoConfiguration, &bad_ctx).expect_err("invalid bps");
        assert!(
            err.to_string().contains("linda.quotas.soft-warn-bps"),
            "{err}"
        );
    }

    #[test]
    fn privacy_governance_auto_configuration_binds_retention_and_rejects_zero_days() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.privacy.default-retention-days", "730")
                .property("linda.privacy.strict-consent", "true")
                .build(),
        );
        assert!(apply(&PrivacyGovernanceAutoConfiguration, &context).expect("valid privacy cfg"));
        let reg = context
            .get::<InMemoryPrivacyRegistry>()
            .expect("privacy registry registered");
        assert_eq!(reg.default_retention_days(), 730);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.privacy.default-retention-days", "0")
                .build(),
        );
        let err =
            apply(&PrivacyGovernanceAutoConfiguration, &bad_ctx).expect_err("zero retention days");
        assert!(
            err.to_string()
                .contains("linda.privacy.default-retention-days"),
            "{err}"
        );
    }

    #[test]
    fn mtls_trust_auto_configuration_binds_spiffe_domain_and_rejects_uppercase_domain() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.security.mtls.trust-domain", "prod.linda.internal")
                .property(
                    "linda.security.mtls.allowed-workloads",
                    "/ns/payments/,/ns/orders/",
                )
                .property("linda.security.mtls.require-cert-bound-jwt", "true")
                .build(),
        );
        assert!(apply(&MtlsTrustAutoConfiguration, &context).expect("valid mtls cfg"));
        let mtls = context
            .get::<MtlsTrustVerifier>()
            .expect("mtls verifier registered");
        assert_eq!(mtls.trust_domain(), "prod.linda.internal");
        assert!(mtls.requires_cert_bound_jwt());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.security.mtls.trust-domain", "UPPERCASE.Invalid")
                .build(),
        );
        let err = apply(&MtlsTrustAutoConfiguration, &bad_ctx).expect_err("uppercase domain");
        assert!(
            err.to_string().contains("linda.security.mtls.trust-domain"),
            "{err}"
        );
    }

    #[test]
    fn financial_ledger_auto_configuration_binds_iso4217_currency_and_rejects_bad_code() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.ledger.default-currency", "jpy")
                .property("linda.ledger.strict-idempotency", "true")
                .build(),
        );
        assert!(apply(&FinancialLedgerAutoConfiguration, &context).expect("valid ledger cfg"));
        let ledger = context
            .get::<InMemoryDoubleEntryLedger>()
            .expect("ledger bean");
        assert_eq!(ledger.default_currency().as_str(), "JPY");

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.ledger.default-currency", "EURO")
                .build(),
        );
        let err = apply(&FinancialLedgerAutoConfiguration, &bad_ctx).expect_err("4-letter code");
        assert!(
            err.to_string().contains("linda.ledger.default-currency"),
            "{err}"
        );
    }

    #[test]
    fn webauthn_auto_configuration_binds_rp_id_and_rejects_insecure_non_localhost_http_origin() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.security.webauthn.rp-id", "login.acme.io")
                .property("linda.security.webauthn.origin", "https://login.acme.io")
                .property("linda.security.webauthn.challenge-ttl-secs", "180")
                .build(),
        );
        assert!(apply(&WebAuthnAutoConfiguration, &context).expect("valid webauthn cfg"));
        let reg = context
            .get::<InMemoryPasskeyRegistry>()
            .expect("passkey registry bean");
        assert_eq!(reg.policy().rp_id(), "login.acme.io");
        assert_eq!(reg.policy().challenge_ttl_secs(), 180);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.security.webauthn.rp-id", "login.acme.io")
                .property("linda.security.webauthn.origin", "http://login.acme.io")
                .build(),
        );
        let err = apply(&WebAuthnAutoConfiguration, &bad_ctx).expect_err("http remote origin");
        assert!(err.to_string().contains("linda.security.webauthn"), "{err}");
    }

    #[test]
    fn cluster_sharding_auto_configuration_registers_ring_hlc_snowflake_and_rejects_bad_node_id() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.cluster.sharding.node-id", "12")
                .property("linda.cluster.sharding.replication-factor", "2")
                .property(
                    "linda.cluster.sharding.shards",
                    "s0@az1=http://10.0.1.5:8080,s1@az2=http://10.0.2.5:8080",
                )
                .build(),
        );
        assert!(apply(&ClusterShardingAutoConfiguration, &context).expect("valid sharding cfg"));
        let ring = context.get::<ConsistentHashRing>().expect("ring bean");
        let plan = ring.resolve_key("tenant-x:order-1").expect("route");
        assert_eq!(plan.replicas.len(), 1);
        assert!(context.contains::<HybridLogicalClock>());
        assert!(context.contains::<SnowflakeGenerator>());
        assert!(context.contains::<AdaptiveConcurrencyLimiter>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.cluster.sharding.node-id", "4096")
                .build(),
        );
        let err =
            apply(&ClusterShardingAutoConfiguration, &bad_ctx).expect_err("node_id > 1023 invalid");
        assert!(
            err.to_string().contains("linda.cluster.sharding.node-id"),
            "{err}"
        );
    }

    #[test]
    fn probabilistic_scale_auto_configuration_registers_bloom_cms_singleflight_and_batcher() {
        let _ = BatcherConfig::default();
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.probabilistic.bloom-expected-items", "50000")
                .property("linda.scale.probabilistic.bloom-fp-bps", "50")
                .property("linda.scale.probabilistic.cms-width", "512")
                .property("linda.scale.probabilistic.batch-max-items", "128")
                .build(),
        );
        assert!(apply(&ProbabilisticScaleAutoConfiguration, &context).expect("valid scale cfg"));
        let bloom = context.get::<ScalableBloomFilter>().expect("bloom bean");
        assert!(bloom.bit_capacity() >= 50_000);
        assert!(context.contains::<CountMinSketch>());
        assert!(context.contains::<SingleFlightGroup>());
        assert!(context.contains::<WriteBatcher<Vec<u8>>>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.probabilistic.bloom-fp-bps", "9999")
                .build(),
        );
        let err = apply(&ProbabilisticScaleAutoConfiguration, &bad_ctx)
            .expect_err("fp-bps > 2500 must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.probabilistic.bloom-fp-bps"),
            "{err}"
        );
    }

    #[test]
    fn cluster_gossip_auto_configuration_registers_swim_wheel_wtinylfu_and_rejects_bad_wheel_slots()
    {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.cluster.gossip.node-id", "node-mad-1")
                .property("linda.cluster.gossip.endpoint", "10.20.0.5:7946")
                .property("linda.cluster.gossip.zone", "eu-south-2a")
                .property("linda.cluster.gossip.wheel-slots", "256")
                .property("linda.cluster.gossip.wtinylfu-capacity", "512")
                .build(),
        );
        assert!(apply(&ClusterGossipAutoConfiguration, &context).expect("valid gossip cfg"));
        let swim = context.get::<SwimGossipEngine>().expect("swim bean");
        assert_eq!(
            linda_core::ClusterMembershipPort::local_node_id(&*swim),
            "node-mad-1"
        );
        assert!(context.contains::<HashedTimingWheel<String>>());
        assert!(context.contains::<WTinyLfuCache<Vec<u8>>>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.cluster.gossip.wheel-slots", "100")
                .build(),
        );
        let err = apply(&ClusterGossipAutoConfiguration, &bad_ctx)
            .expect_err("non-power-of-two wheel-slots must fail");
        assert!(
            err.to_string().contains("linda.cluster.gossip.wheel-slots"),
            "{err}"
        );
    }

    #[test]
    fn consensus_and_tail_scale_auto_configuration_registers_raft_hedger_ring_and_rejects_bad_hedge_bps(
    ) {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.cluster.consensus.node-id", "raft-eu-1")
                .property("linda.cluster.consensus.peers", "raft-eu-2,raft-eu-3")
                .property("linda.cluster.consensus.hedge-max-ratio-bps", "800")
                .property("linda.cluster.consensus.ring-capacity", "1024")
                .build(),
        );
        assert!(apply(&ConsensusAndTailScaleAutoConfiguration, &context).expect("valid raft cfg"));
        let raft = context.get::<RaftNodeEngine>().expect("raft bean");
        assert_eq!(raft.local_id(), "raft-eu-1");
        assert_eq!(linda_core::RaftQuorumPort::quorum_size(&*raft), 2);
        assert!(context.contains::<TailLatencyHedger>());
        assert!(context.contains::<BoundedMpmcRing<Vec<u8>>>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.cluster.consensus.hedge-max-ratio-bps", "9999")
                .build(),
        );
        let err = apply(&ConsensusAndTailScaleAutoConfiguration, &bad_ctx)
            .expect_err("hedge-max-ratio-bps > 2500 must fail");
        assert!(
            err.to_string()
                .contains("linda.cluster.consensus.hedge-max-ratio-bps"),
            "{err}"
        );
    }

    #[test]
    fn multi_region_and_fairness_auto_configuration_registers_router_drr_slab_and_rejects_zero_quantum(
    ) {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.cluster.federation.local-region", "eu-south-madrid")
                .property("linda.cluster.federation.residency-zone", "EU")
                .property(
                    "linda.cluster.federation.local-url",
                    "https://mad.api.linda.internal",
                )
                .property("linda.cluster.federation.default-quantum", "200")
                .property("linda.cluster.federation.slab-capacity", "512")
                .build(),
        );
        assert!(apply(&MultiRegionAndFairnessAutoConfiguration, &context)
            .expect("valid federation cfg"));
        let router = context
            .get::<GeoFederationRouter>()
            .expect("geo router bean");
        assert_eq!(router.local_region(), "eu-south-madrid");
        assert!(context.contains::<DeficitRoundRobinScheduler<Vec<u8>>>());
        assert!(context.contains::<SlabObjectPool<Vec<u8>>>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.cluster.federation.default-quantum", "0")
                .build(),
        );
        let err = apply(&MultiRegionAndFairnessAutoConfiguration, &bad_ctx)
            .expect_err("default-quantum=0 must fail");
        assert!(
            err.to_string()
                .contains("linda.cluster.federation.default-quantum"),
            "{err}"
        );
    }

    #[test]
    fn wal_and_traffic_shaping_auto_configuration_registers_wal_p2c_htb_and_validates_alpha() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.io.wal-max-batch-bytes", "131072")
                .property("linda.scale.io.wal-max-entries", "256")
                .property("linda.scale.io.p2c-decay-alpha-bps", "2000")
                .property("linda.scale.io.htb-root-ceil-tps", "50000")
                .build(),
        );
        assert!(apply(&WalAndTrafficShapingAutoConfiguration, &context).expect("valid wal/p2c/htb"));
        let wal = context.get::<WalGroupCommitBuffer>().expect("wal bean");
        assert_eq!(wal.max_batch_bytes(), 131_072);
        assert!(context.contains::<P2cPeakEwmaBalancer>());
        assert!(context.contains::<HierarchicalTokenBucket>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.io.p2c-decay-alpha-bps", "0")
                .build(),
        );
        let err = apply(&WalAndTrafficShapingAutoConfiguration, &bad_ctx)
            .expect_err("p2c-decay-alpha-bps=0 must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.io.p2c-decay-alpha-bps"),
            "{err}"
        );
    }

    #[test]
    fn storage_engine_and_antientropy_auto_configuration_registers_lsm_merkle_and_validates_buckets(
    ) {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.storage.memtable-max-bytes", "262144")
                .property("linda.scale.storage.merkle-buckets", "32")
                .property("linda.scale.storage.default-deadline-ms", "2000")
                .build(),
        );
        assert!(
            apply(&StorageEngineAndAntiEntropyAutoConfiguration, &context)
                .expect("valid lsm/merkle")
        );
        let mem = context.get::<MvccMemTable>().expect("memtable bean");
        assert_eq!(mem.max_bytes(), 262_144);
        assert!(context.contains::<MerkleAntiEntropyTree>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.storage.merkle-buckets", "12")
                .build(),
        );
        let err = apply(&StorageEngineAndAntiEntropyAutoConfiguration, &bad_ctx)
            .expect_err("non-power-of-two merkle-buckets must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.storage.merkle-buckets"),
            "{err}"
        );
    }

    #[test]
    fn columnar_telemetry_and_dpop_auto_configuration_registers_ddsketch_dpop_and_validates_alpha()
    {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.analytics.ddsketch-alpha-bps", "150")
                .property("linda.scale.analytics.ddsketch-max-bins", "512")
                .property("linda.scale.analytics.dpop-max-clock-skew-secs", "45")
                .build(),
        );
        assert!(apply(&ColumnarTelemetryAndDpopAutoConfiguration, &context)
            .expect("valid analytics/dpop autoconfig"));
        let sketch = context.get::<DdSketchQuantile>().expect("ddsketch bean");
        assert_eq!(sketch.alpha_bps(), 150);
        assert_eq!(sketch.max_bins(), 512);
        let dpop = context.get::<DpopVerifier>().expect("dpop bean");
        assert_eq!(dpop.policy().max_clock_skew_secs, 45);
        assert!(context.contains::<ContainerBitmap>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.analytics.ddsketch-alpha-bps", "9999")
                .build(),
        );
        let err = apply(&ColumnarTelemetryAndDpopAutoConfiguration, &bad_ctx)
            .expect_err("ddsketch-alpha-bps=9999 must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.analytics.ddsketch-alpha-bps"),
            "{err}"
        );
    }

    #[test]
    fn vector_ann_bbr_and_rebac_auto_configuration_registers_hnsw_bbr_rebac_and_validates_dims() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.intelligence.hnsw-dimensions", "384")
                .property("linda.scale.intelligence.hnsw-m-links", "12")
                .property("linda.scale.intelligence.bbr-initial-rtt-us", "5000")
                .property("linda.scale.intelligence.rebac-max-depth", "24")
                .build(),
        );
        assert!(apply(&VectorAnnBbrAndRebacAutoConfiguration, &context)
            .expect("valid intelligence autoconfig"));
        let hnsw = context.get::<HnswIndex>().expect("hnsw bean");
        assert_eq!(hnsw.dimensions(), 384);
        assert_eq!(hnsw.m_links(), 12);
        let bbr = context.get::<BbrPacingController>().expect("bbr bean");
        assert_eq!(bbr.initial_rtt_us(), 5_000);
        let rebac = context.get::<ZanzibarRebacEngine>().expect("rebac bean");
        assert_eq!(rebac.max_depth(), 24);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.intelligence.hnsw-dimensions", "1")
                .build(),
        );
        let err = apply(&VectorAnnBbrAndRebacAutoConfiguration, &bad_ctx)
            .expect_err("hnsw-dimensions=1 must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.intelligence.hnsw-dimensions"),
            "{err}"
        );
    }

    #[test]
    fn hybrid_search_ssi_and_erasure_auto_configuration_registers_bm25_rrf_ssi_ec_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.durability.bm25-k1", "1.5")
                .property("linda.scale.durability.rrf-smoothing-k", "50")
                .property("linda.scale.durability.ssi-max-active-tx", "2048")
                .property("linda.scale.durability.ec-data-shards", "8")
                .property("linda.scale.durability.ec-parity-shards", "4")
                .build(),
        );
        assert!(apply(&HybridSearchSsiAndErasureAutoConfiguration, &context)
            .expect("valid durability autoconfig"));
        let bm25 = context.get::<Bm25InvertedIndex>().expect("bm25 bean");
        assert!((bm25.k1() - 1.5).abs() < 1e-6);
        let rrf = context.get::<ReciprocalRankFusion>().expect("rrf bean");
        assert_eq!(rrf.smoothing_k(), 50);
        let ssi = context.get::<SsiConflictManager>().expect("ssi bean");
        assert_eq!(ssi.max_active_tx(), 2048);
        let ec = context
            .get::<ReedSolomonCodec>()
            .expect("reed solomon bean");
        assert_eq!(ec.data_shards(), 8);
        assert_eq!(ec.parity_shards(), 4);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.durability.ec-data-shards", "1")
                .build(),
        );
        let err = apply(&HybridSearchSsiAndErasureAutoConfiguration, &bad_ctx)
            .expect_err("ec-data-shards=1 must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.durability.ec-data-shards"),
            "{err}"
        );
    }

    #[test]
    fn cdc_dedup_calvin_and_dp_auto_configuration_registers_beans_and_validates_properties() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.deterministic.cdc-min-bytes", "256")
                .property("linda.scale.deterministic.cdc-avg-bytes", "1024")
                .property("linda.scale.deterministic.cdc-max-bytes", "4096")
                .property("linda.scale.deterministic.calvin-max-epoch-tx", "2048")
                .property("linda.scale.deterministic.dp-max-epsilon", "2.5")
                .property("linda.scale.deterministic.dp-max-delta", "0.0001")
                .build(),
        );
        assert!(apply(&CdcDedupCalvinAndDpAutoConfiguration, &context)
            .expect("valid deterministic autoconfig"));
        let cdc = context.get::<FastCdcChunker>().expect("fastcdc bean");
        assert_eq!(cdc.avg_chunk_bytes(), 1024);
        let calvin = context.get::<CalvinSequencer>().expect("calvin bean");
        assert_eq!(calvin.max_epoch_tx(), 2048);
        let dp = context
            .get::<PrivacyBudgetAccountant>()
            .expect("dp accountant bean");
        assert!((dp.max_epsilon() - 2.5).abs() < 1e-9);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.deterministic.cdc-avg-bytes", "999")
                .build(),
        );
        let err = apply(&CdcDedupCalvinAndDpAutoConfiguration, &bad_ctx)
            .expect_err("non-power-of-two cdc-avg-bytes must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.deterministic.cdc-avg-bytes"),
            "{err}"
        );
    }

    #[test]
    fn tapir_bandit_and_xor_filter_auto_configuration_registers_beans_and_validates_properties() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.tapir.fault-tolerance-f", "2")
                .property("linda.scale.tapir.bandit-arms", "primary-v1,canary-v2")
                .property("linda.scale.tapir.bandit-decay-bps", "9900")
                .property("linda.scale.tapir.latency-sla-ms", "120")
                .property("linda.scale.tapir.xor-seed-keys", "admin:root,system:probe")
                .build(),
        );
        assert!(apply(&TapirBanditAndXorFilterAutoConfiguration, &context)
            .expect("valid tapir/bandit/xor autoconfig"));
        let tapir = context
            .get::<TapirCoordinatorEngine>()
            .expect("tapir coordinator bean");
        assert_eq!(tapir.fast_superquorum_size(), 4);
        let bandit = context
            .get::<ThompsonBetaRouter>()
            .expect("thompson bandit bean");
        assert_eq!(bandit.snapshot().len(), 2);
        let xor_filter = context.get::<XorFilter8>().expect("xor filter bean");
        assert_eq!(xor_filter.key_count(), 2);
        assert!(xor_filter.may_contain(b"admin:root"));

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.tapir.fault-tolerance-f", "0")
                .build(),
        );
        let err = apply(&TapirBanditAndXorFilterAutoConfiguration, &bad_ctx)
            .expect_err("fault-tolerance-f=0 must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.tapir.fault-tolerance-f"),
            "{err}"
        );
    }

    #[test]
    fn iblt_envelope_kms_and_pid_auto_configuration_registers_beans_and_validates_properties() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.autonomic.iblt-cells", "120")
                .property("linda.scale.autonomic.min-replicas", "3")
                .property("linda.scale.autonomic.max-replicas", "24")
                .property("linda.scale.autonomic.target-utilization", "0.75")
                .property(
                    "linda.scale.autonomic.master-kek-hex",
                    "1111111111111111111111111111111111111111111111111111111111111111",
                )
                .build(),
        );
        assert!(apply(&IbltEnvelopeKmsAndPidAutoConfiguration, &context)
            .expect("valid autonomic autoconfig"));
        let pid = context
            .get::<PredictivePidAutoscaler>()
            .expect("pid autoscaler bean");
        assert_eq!(pid.config().min_replicas, 3);
        assert_eq!(pid.config().max_replicas, 24);
        let iblt = context.get::<IbltSketch>().expect("iblt sketch bean");
        assert_eq!(iblt.cell_count(), 120);
        let kms = context.get::<EnvelopeKmsVault>().expect("kms vault bean");
        assert_eq!(kms.active_kek_version(), 1);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.autonomic.master-kek-hex", "deadbeef-bad")
                .build(),
        );
        let err = apply(&IbltEnvelopeKmsAndPidAutoConfiguration, &bad_ctx)
            .expect_err("invalid hex KEK must fail with redacted value");
        assert!(
            err.to_string()
                .contains("linda.scale.autonomic.master-kek-hex")
                && !err.to_string().contains("deadbeef-bad"),
            "{err}"
        );
    }

    #[test]
    fn art_cuckoo_and_threshold_quorum_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.radix.cuckoo-capacity", "2048")
                .property("linda.scale.radix.shamir-threshold-t", "3")
                .property("linda.scale.radix.shamir-shares-n", "5")
                .property(
                    "linda.scale.radix.seed-routes",
                    "/api/v1/orders=orders-svc,/api/v1/payments=pay-svc",
                )
                .build(),
        );
        assert!(
            apply(&ArtCuckooAndThresholdQuorumAutoConfiguration, &context)
                .expect("valid art/cuckoo/shamir autoconfig")
        );
        let art = context
            .get::<ConcurrentArtIndex>()
            .expect("concurrent art bean");
        assert_eq!(art.len(), 2);
        let cuckoo = context.get::<CuckooFilter>().expect("cuckoo filter bean");
        assert_eq!(cuckoo.bucket_count(), 512);
        let shamir = context
            .get::<ShamirThresholdVault>()
            .expect("shamir threshold vault bean");
        assert_eq!(shamir.threshold_t(), 3);
        assert_eq!(shamir.total_shares_n(), 5);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.radix.shamir-threshold-t", "5")
                .property("linda.scale.radix.shamir-shares-n", "3")
                .build(),
        );
        let err = apply(&ArtCuckooAndThresholdQuorumAutoConfiguration, &bad_ctx)
            .expect_err("threshold > total_shares must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.radix.shamir-threshold-t"),
            "{err}"
        );
    }

    #[test]
    fn epaxos_tdigest_and_sieve_cache_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.egalitarian.replica-id", "2")
                .property("linda.scale.egalitarian.cluster-size", "5")
                .property("linda.scale.egalitarian.tdigest-compression", "150.0")
                .property("linda.scale.egalitarian.sieve-capacity", "1024")
                .build(),
        );
        assert!(
            apply(&EpaxosTDigestAndSieveCacheAutoConfiguration, &context)
                .expect("valid epaxos/tdigest/sieve autoconfig")
        );
        let epaxos = context
            .get::<EpaxosReplicaEngine>()
            .expect("epaxos replica engine bean");
        assert_eq!(epaxos.replica_id(), 2);
        assert_eq!(epaxos.cluster_size(), 5);
        assert_eq!(epaxos.fast_quorum_size(), 4);
        let tdigest = context
            .get::<ConcurrentTDigest>()
            .expect("concurrent tdigest bean");
        assert!((tdigest.compression() - 150.0).abs() < 1e-9);
        let sieve = context
            .get::<ShardedSieveCache>()
            .expect("sharded sieve cache bean");
        assert_eq!(sieve.total_capacity(), 1024);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.egalitarian.cluster-size", "4")
                .build(),
        );
        let err = apply(&EpaxosTDigestAndSieveCacheAutoConfiguration, &bad_ctx)
            .expect_err("even cluster size must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.egalitarian.cluster-size"),
            "{err}"
        );
    }

    #[test]
    fn maglev_surf_and_snapshot_cut_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.dataplane.maglev-table-size", "257")
                .property(
                    "linda.scale.dataplane.maglev-backends",
                    "10.0.0.1:8080,10.0.0.2:8080,10.0.0.3:8080",
                )
                .property("linda.scale.dataplane.surf-suffix-bits", "8")
                .property(
                    "linda.scale.dataplane.surf-seed-keys",
                    "partition:0001,partition:0500",
                )
                .property("linda.scale.dataplane.snapshot-channels", "ch-in-0,ch-in-1")
                .build(),
        );
        assert!(apply(&MaglevSurfAndSnapshotCutAutoConfiguration, &context)
            .expect("valid maglev/surf/snapshot autoconfig"));
        let maglev = context
            .get::<ConcurrentMaglevRouter>()
            .expect("maglev router bean");
        assert_eq!(maglev.table_size(), 257);
        assert_eq!(maglev.active_backend_count(), 3);
        let surf = context
            .get::<SuccinctRangeFilter>()
            .expect("surf range filter bean");
        assert_eq!(surf.key_count(), 2);
        assert_eq!(surf.suffix_bits(), 8);
        let cut = context
            .get::<SnapshotCutCoordinator>()
            .expect("chandy-lamport snapshot coordinator bean");
        assert_eq!(cut.channel_count(), 2);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.dataplane.maglev-table-size", "256")
                .build(),
        );
        let err = apply(&MaglevSurfAndSnapshotCutAutoConfiguration, &bad_ctx)
            .expect_err("composite maglev table size must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.dataplane.maglev-table-size"),
            "{err}"
        );
    }

    #[test]
    fn craq_monkey_and_s3fifo_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.storage_tier.craq-nodes", "n-head,n-mid,n-tail")
                .property("linda.scale.storage_tier.lsm-size-ratio", "10")
                .property("linda.scale.storage_tier.lsm-levels", "5")
                .property("linda.scale.storage_tier.lsm-memory-bits-per-entry", "8.0")
                .property("linda.scale.storage_tier.lsm-merge-policy", "leveled")
                .property("linda.scale.storage_tier.s3fifo-capacity", "512")
                .build(),
        );
        assert!(apply(&CraqMonkeyAndS3FifoAutoConfiguration, &context)
            .expect("valid craq/monkey/s3fifo autoconfig"));
        let craq = context
            .get::<ChainReplicationTopology>()
            .expect("craq chain bean");
        assert_eq!(craq.chain_len(), 3);
        assert_eq!(craq.head_node(), "n-head");
        assert_eq!(craq.tail_node(), "n-tail");
        let monkey = context
            .get::<MonkeyLsmBudgetPlanner>()
            .expect("monkey lsm planner bean");
        assert_eq!(monkey.size_ratio(), 10);
        assert_eq!(monkey.levels(), 5);
        assert_eq!(monkey.policy(), LsmMergePolicy::Leveled);
        let s3fifo = context
            .get::<ShardedS3FifoCache>()
            .expect("sharded s3fifo cache bean");
        assert_eq!(s3fifo.total_capacity(), 512);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.storage_tier.s3fifo-capacity", "32")
                .build(),
        );
        let err = apply(&CraqMonkeyAndS3FifoAutoConfiguration, &bad_ctx)
            .expect_err("too-small s3fifo capacity must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.storage_tier.s3fifo-capacity"),
            "{err}"
        );
    }

    #[test]
    fn corfu_masstree_and_cuckoo_table_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.shared_log.corfu-stripes", "4")
                .property("linda.scale.shared_log.corfu-replicas", "3")
                .property("linda.scale.shared_log.corfu-flash-units", "16")
                .property(
                    "linda.scale.shared_log.masstree-seed-prefixes",
                    "tenant:eu-west-1:orders,tenant:us-east-1:orders",
                )
                .property("linda.scale.shared_log.cuckoo-buckets-per-shard", "32")
                .build(),
        );
        assert!(
            apply(&CorfuMasstreeAndCuckooTableAutoConfiguration, &context)
                .expect("valid corfu/masstree/cuckoo autoconfig")
        );
        let corfu = context
            .get::<CorfuSharedLogEngine>()
            .expect("corfu shared log bean");
        assert_eq!(corfu.stripe_width(), 4);
        assert_eq!(corfu.replication_factor(), 3);
        assert_eq!(corfu.flash_unit_count(), 16);
        let masstree = context
            .get::<ConcurrentMasstreeIndex>()
            .expect("masstree index bean");
        assert_eq!(masstree.len(), 2);
        let cuckoo = context
            .get::<ConcurrentCuckooTable>()
            .expect("concurrent cuckoo table bean");
        assert_eq!(cuckoo.buckets_per_shard(), 32);
        assert_eq!(cuckoo.total_slot_capacity(), 2_048);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.shared_log.cuckoo-buckets-per-shard", "24")
                .build(),
        );
        let err = apply(&CorfuMasstreeAndCuckooTableAutoConfiguration, &bad_ctx)
            .expect_err("non-power-of-two cuckoo buckets must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.shared_log.cuckoo-buckets-per-shard"),
            "{err}"
        );
    }

    #[test]
    fn faster_bwtree_and_theta_kll_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.hybrid_log.faster-mutable-bytes", "65536")
                .property("linda.scale.hybrid_log.faster-readonly-bytes", "131072")
                .property("linda.scale.hybrid_log.bwtree-consolidation-threshold", "8")
                .property("linda.scale.hybrid_log.theta-nominal-entries", "512")
                .property("linda.scale.hybrid_log.kll-k", "128")
                .build(),
        );
        assert!(apply(&FasterBwTreeAndThetaKllAutoConfiguration, &context)
            .expect("valid faster/bwtree/theta/kll autoconfig"));
        let faster = context
            .get::<FasterHybridLogEngine>()
            .expect("faster hybrid log bean");
        assert_eq!(faster.mutable_region_bytes(), 65_536);
        assert_eq!(faster.readonly_region_bytes(), 131_072);
        let bw = context
            .get::<BwTreeMappingEngine>()
            .expect("bwtree mapping engine bean");
        assert_eq!(bw.consolidation_threshold(), 8);
        let theta = context
            .get::<std::sync::Mutex<ThetaSketch>>()
            .expect("theta sketch bean");
        let theta_k = theta.lock().unwrap().nominal_entries_k();
        assert_eq!(theta_k, 512);
        let kll = context
            .get::<std::sync::Mutex<KllQuantileSketch>>()
            .expect("kll sketch bean");
        let kll_k = kll.lock().unwrap().k();
        assert_eq!(kll_k, 128);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.scale.hybrid_log.theta-nominal-entries", "300")
                .build(),
        );
        let err = apply(&FasterBwTreeAndThetaKllAutoConfiguration, &bad_ctx)
            .expect_err("non-power-of-two theta nominal entries must fail");
        assert!(
            err.to_string()
                .contains("linda.scale.hybrid_log.theta-nominal-entries"),
            "{err}"
        );
    }

    #[test]
    fn batch_aop_and_predicate_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.runtime.batch-chunk-size", "512")
                .property("linda.enterprise.runtime.batch-max-item-retries", "4")
                .property("linda.enterprise.runtime.batch-max-skips", "25")
                .property("linda.enterprise.runtime.predicate-max-tokens", "512")
                .property("linda.enterprise.runtime.predicate-max-ast-nodes", "96")
                .build(),
        );
        assert!(apply(&BatchAopAndPredicateAutoConfiguration, &context)
            .expect("valid batch/aop/predicate autoconfig"));
        let batch = context
            .get::<ChunkBatchEngine>()
            .expect("chunk batch engine bean");
        assert_eq!(batch.policy().chunk_size(), 512);
        assert_eq!(batch.policy().max_item_retries(), 4);
        assert_eq!(batch.policy().max_skips(), 25);
        let dsl_limits = context
            .get::<PredicateDslLimits>()
            .expect("predicate DSL limits bean");
        assert_eq!(dsl_limits.max_tokens(), 512);
        assert_eq!(dsl_limits.max_ast_nodes(), 96);
        assert!(context.contains::<std::sync::Mutex<PhasedParallelStartupPlanner>>());

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.runtime.batch-chunk-size", "0")
                .build(),
        );
        let err = apply(&BatchAopAndPredicateAutoConfiguration, &bad_ctx)
            .expect_err("zero chunk size must fail");
        assert!(
            err.to_string()
                .contains("linda.enterprise.runtime.batch-chunk-size"),
            "{err}"
        );
    }

    #[test]
    fn state_machine_eip_and_backpressure_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.integration.eip-max-inflight-groups",
                    "2048",
                )
                .property("linda.enterprise.integration.eip-max-group-size", "128")
                .property("linda.enterprise.integration.stream-buffer-capacity", "512")
                .property("linda.enterprise.integration.stream-low-watermark", "128")
                .property("linda.enterprise.integration.stream-high-watermark", "384")
                .property(
                    "linda.enterprise.integration.fsm-max-history-entries",
                    "256",
                )
                .build(),
        );
        assert!(
            apply(&StateMachineEipAndBackpressureAutoConfiguration, &context)
                .expect("valid FSM/EIP/Backpressure autoconfig")
        );
        let fsm_limits = context
            .get::<FsmRuntimeLimits>()
            .expect("FSM runtime limits bean");
        assert_eq!(fsm_limits.max_history_entries(), 256);

        let eip_agg = context
            .get::<std::sync::Mutex<BoundedCorrelationAggregator>>()
            .expect("EIP bounded correlation aggregator bean");
        assert_eq!(eip_agg.lock().unwrap().max_inflight_groups(), 2048);

        let stream_ctrl = context
            .get::<std::sync::Mutex<CreditFlowController<Vec<u8>>>>()
            .expect("CreditFlowController bean");
        assert_eq!(stream_ctrl.lock().unwrap().capacity(), 512);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.integration.stream-buffer-capacity", "100")
                .property("linda.enterprise.integration.stream-low-watermark", "80")
                .property("linda.enterprise.integration.stream-high-watermark", "50")
                .build(),
        );
        let err = apply(&StateMachineEipAndBackpressureAutoConfiguration, &bad_ctx)
            .expect_err("inverted watermarks must fail");
        assert!(
            err.to_string()
                .contains("linda.enterprise.integration.stream-high-watermark"),
            "{err}"
        );
    }

    #[test]
    fn ai_rag_config_epoch_and_session_auto_configuration_registers_beans_and_validates() {
        let context = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.ai_session.rag-chunk-max-chars", "512")
                .property("linda.enterprise.ai_session.rag-chunk-overlap-chars", "64")
                .property("linda.enterprise.ai_session.tenant-max-tokens", "250000")
                .property(
                    "linda.enterprise.ai_session.tenant-max-micro-usd",
                    "5000000",
                )
                .property("linda.enterprise.ai_session.config-max-epochs", "16")
                .property("linda.enterprise.ai_session.session-max-total", "8192")
                .property("linda.enterprise.ai_session.session-max-per-principal", "4")
                .property("linda.enterprise.ai_session.session-idle-ttl-secs", "900")
                .property("linda.enterprise.ai_session.session-abs-ttl-secs", "28800")
                .build(),
        );
        assert!(
            apply(&AiRagConfigEpochAndSessionAutoConfiguration, &context)
                .expect("valid AI/RAG + ConfigEpoch + Session autoconfig")
        );
        let chunker = context
            .get::<SemanticSentenceChunker>()
            .expect("RAG chunker bean");
        assert_eq!(chunker.max_chars(), 512);
        assert_eq!(chunker.overlap_chars(), 64);
        assert!(context.contains::<PromptInjectionFirewall>());
        let ledger = context
            .get::<TokenCostBudgetLedger>()
            .expect("AI token budget ledger bean");
        assert_eq!(ledger.default_max_tokens(), 250_000);
        let cfg_epochs = context
            .get::<VersionedConfigLedger>()
            .expect("VersionedConfigLedger bean");
        assert_eq!(cfg_epochs.max_retained_epochs(), 16);
        let vault = context
            .get::<BoundedSessionVault>()
            .expect("BoundedSessionVault bean");
        assert_eq!(vault.max_per_principal(), 4);

        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.ai_session.session-idle-ttl-secs", "7200")
                .property("linda.enterprise.ai_session.session-abs-ttl-secs", "1800")
                .build(),
        );
        let err = apply(&AiRagConfigEpochAndSessionAutoConfiguration, &bad_ctx)
            .expect_err("idle_ttl > abs_ttl must fail");
        assert!(
            err.to_string()
                .contains("linda.enterprise.ai_session.session-idle-ttl-secs"),
            "{err}"
        );
    }

    #[test]
    fn modulith_gateway_auto_configuration_registers_graph_publications_gateway_and_bitemporal() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.modulith_gateway.max-publications", "2048")
                .property("linda.enterprise.modulith_gateway.stall-timeout-secs", "15")
                .property("linda.enterprise.modulith_gateway.max-routes", "128")
                .property(
                    "linda.enterprise.modulith_gateway.max-bitemporal-revisions",
                    "512",
                )
                .build(),
        );
        let applied = apply(&EnterpriseModulithGatewayAutoConfiguration, &ctx)
            .expect("apply modulith gateway autoconfig");
        assert!(applied);
        assert!(ctx.contains::<ModuleBoundaryGraph>());
        assert!(ctx.contains::<TransactionalEventPublicationRegistry>());
        assert!(ctx.contains::<CompiledApiGateway>());
        assert!(ctx.contains::<BitemporalLedger<String>>());
    }

    #[test]
    fn modulith_gateway_auto_configuration_rejects_zero_or_too_small_capacities() {
        let bad_ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.modulith_gateway.max-routes", "0")
                .build(),
        );
        let err = apply(&EnterpriseModulithGatewayAutoConfiguration, &bad_ctx)
            .expect_err("zero max-routes must fail");
        assert!(
            err.to_string()
                .contains("linda.enterprise.modulith_gateway.max-routes"),
            "{err}"
        );
    }

    #[test]
    fn stream_workflow_and_acl_auto_configuration_registers_broker_acl_transit_journal_and_inbox() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.stream_workflow_acl.default-partitions",
                    "12",
                )
                .property(
                    "linda.enterprise.stream_workflow_acl.max-delivery-attempts",
                    "4",
                )
                .property(
                    "linda.enterprise.stream_workflow_acl.transit-secret",
                    "0123456789abcdef-transit-key!",
                )
                .property(
                    "linda.enterprise.stream_workflow_acl.max-journal-steps",
                    "256",
                )
                .property(
                    "linda.enterprise.stream_workflow_acl.inbox-capacity",
                    "2048",
                )
                .build(),
        );
        let applied = apply(&EnterpriseStreamWorkflowAndAclAutoConfiguration, &ctx)
            .expect("apply stream+workflow+acl autoconfig");
        assert!(applied);
        assert!(ctx.contains::<PartitionedStreamBroker>());
        assert!(ctx.contains::<SchemaCompatibilityGate>());
        assert!(ctx.contains::<ObjectAclEngine>());
        assert!(ctx.contains::<TransitKeyRing>());
        assert!(ctx.contains::<DurableExecutionJournal>());
        assert!(ctx.contains::<TransactionalInboxDeduplicator>());
    }

    #[test]
    fn stream_workflow_and_acl_auto_configuration_rejects_invalid_partitions_and_short_secret() {
        let bad_parts = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.stream_workflow_acl.default-partitions",
                    "0",
                )
                .build(),
        );
        let err = apply(&EnterpriseStreamWorkflowAndAclAutoConfiguration, &bad_parts)
            .expect_err("zero partitions must fail");
        assert!(
            err.to_string()
                .contains("linda.enterprise.stream_workflow_acl.default-partitions"),
            "{err}"
        );

        let short_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.stream_workflow_acl.transit-secret",
                    "too-short",
                )
                .build(),
        );
        let err2 = apply(
            &EnterpriseStreamWorkflowAndAclAutoConfiguration,
            &short_secret,
        )
        .expect_err("short transit secret must fail");
        assert!(
            err2.to_string()
                .contains("linda.enterprise.stream_workflow_acl.transit-secret"),
            "{err2}"
        );
        assert!(!err2.to_string().contains("too-short"));
    }

    #[test]
    fn scheduler_graphql_and_oidc_auto_configuration_registers_all_beans_and_masks_short_jwk_secret(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.scheduler_graphql_oidc.max-task-locks",
                    "1024",
                )
                .property(
                    "linda.enterprise.scheduler_graphql_oidc.graphql-max-depth",
                    "8",
                )
                .property(
                    "linda.enterprise.scheduler_graphql_oidc.oidc-issuer",
                    "https://idp.linda.internal/eu",
                )
                .property(
                    "linda.enterprise.scheduler_graphql_oidc.oidc-jwk-secret",
                    "0123456789abcdef0123456789abcdef",
                )
                .build(),
        );
        let applied = apply(&EnterpriseSchedulerGraphqlAndOidcAutoConfiguration, &ctx)
            .expect("apply scheduler+graphql+oidc");
        assert!(applied);
        assert!(ctx.contains::<FencedTaskLockManager>());
        assert!(ctx.contains::<QueryComplexityFirewall>());
        assert!(ctx.contains::<PersistedQueryVault>());
        assert!(ctx.contains::<OidcMultiIssuerVerifier>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.scheduler_graphql_oidc.oidc-jwk-secret",
                    "tiny-secret",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseSchedulerGraphqlAndOidcAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short oidc-jwk-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.scheduler_graphql_oidc.oidc-jwk-secret"));
        assert!(!err.to_string().contains("tiny-secret"));
    }

    #[test]
    fn config_bus_rsocket_and_dmn_auto_configuration_registers_all_beans_and_masks_short_secret() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.config_rsocket_dmn.cipher-key-version",
                    "2",
                )
                .property(
                    "linda.enterprise.config_rsocket_dmn.cipher-master-secret",
                    "win10-tpm-enterprise-master-secret-32b",
                )
                .property(
                    "linda.enterprise.config_rsocket_dmn.rsocket-max-active-streams",
                    "512",
                )
                .property(
                    "linda.enterprise.config_rsocket_dmn.rsocket-enforce-lease",
                    "true",
                )
                .build(),
        );
        let applied = apply(&EnterpriseConfigBusRsocketAndDmnAutoConfiguration, &ctx)
            .expect("apply config+rsocket+dmn");
        assert!(applied);
        assert!(ctx.contains::<CipherPropertyResolver>());
        assert!(ctx.contains::<AtomicEpochConfigBus>());
        assert!(ctx.contains::<RsocketStreamMultiplexer>());
        assert!(ctx.contains::<StompTopicBroker>());
        assert!(ctx.contains::<DmnDecisionTable>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.config_rsocket_dmn.cipher-master-secret",
                    "raw-leak-99",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseConfigBusRsocketAndDmnAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short cipher-master-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.config_rsocket_dmn.cipher-master-secret"));
        assert!(!err.to_string().contains("raw-leak-99"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn identity_amqp_and_hateoas_auto_configuration_registers_beans_and_masks_saml_secret() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.identity_amqp_hateoas.ldap-base-dn",
                    "DC=extremadura,DC=linda,DC=internal",
                )
                .property(
                    "linda.enterprise.identity_amqp_hateoas.saml-idp-signing-secret",
                    "win10-adfs-enterprise-signing-key-32b",
                )
                .property(
                    "linda.enterprise.identity_amqp_hateoas.amqp-max-unconfirmed",
                    "2048",
                )
                .property(
                    "linda.enterprise.identity_amqp_hateoas.amqp-poison-delivery-limit",
                    "3",
                )
                .build(),
        );
        let applied = apply(&EnterpriseIdentityAmqpAndHateoasAutoConfiguration, &ctx)
            .expect("apply identity+amqp+hateoas");
        assert!(applied);
        assert!(ctx.contains::<LdapSafeQueryBuilder>());
        assert!(ctx.contains::<Saml2AssertionVerifier>());
        assert!(ctx.contains::<SpnegoTicketValidator>());
        assert!(ctx.contains::<AmqpQuorumBroker>());
        assert!(ctx.contains::<HalResourceAssembler>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.identity_amqp_hateoas.saml-idp-signing-secret",
                    "short-leak-77",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseIdentityAmqpAndHateoasAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short saml-idp-signing-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.identity_amqp_hateoas.saml-idp-signing-secret"));
        assert!(!err.to_string().contains("short-leak-77"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn soap_fix_and_discovery_auto_configuration_registers_beans_and_masks_wsse_secret() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.soap_fix_discovery.wsse-shared-secret",
                    "swift-sepa-wsse-signing-secret-2026",
                )
                .property(
                    "linda.enterprise.soap_fix_discovery.fix-sender-comp-id",
                    "LINDA_ES_BUY",
                )
                .property(
                    "linda.enterprise.soap_fix_discovery.fix-heartbeat-interval-secs",
                    "15",
                )
                .property(
                    "linda.enterprise.soap_fix_discovery.discovery-panic-threshold-bps",
                    "8000",
                )
                .build(),
        );
        let applied = apply(&EnterpriseSoapFixAndDiscoveryAutoConfiguration, &ctx)
            .expect("apply soap+fix+discovery");
        assert!(applied);
        assert!(ctx.contains::<SoapWsSecurityVerifier>());
        assert!(ctx.contains::<FixSessionEngine>());
        assert!(ctx.contains::<Iso20022SettlementValidator>());
        assert!(ctx.contains::<LocalityAwareDiscoveryRegistry>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.soap_fix_discovery.wsse-shared-secret",
                    "leak-wsse-12",
                )
                .build(),
        );
        let err = apply(&EnterpriseSoapFixAndDiscoveryAutoConfiguration, &bad_secret)
            .expect_err("short wsse-shared-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.soap_fix_discovery.wsse-shared-secret"));
        assert!(!err.to_string().contains("leak-wsse-12"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn iot_edi_and_pqc_auto_configuration_registers_beans_and_masks_pqc_pepper() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.iot_edi_pqc.pqc-signing-pepper-secret",
                    "cnsa2-fips204-mldsa65-pepper-2026",
                )
                .property(
                    "linda.enterprise.iot_edi_pqc.mqtt5-topic-alias-maximum",
                    "128",
                )
                .property(
                    "linda.enterprise.iot_edi_pqc.opcua-percent-deadband-bps",
                    "150",
                )
                .property(
                    "linda.enterprise.iot_edi_pqc.pqc-max-key-rotation-days",
                    "60",
                )
                .build(),
        );
        let applied =
            apply(&EnterpriseIotEdiAndPqcAutoConfiguration, &ctx).expect("apply iot+edi+pqc");
        assert!(applied);
        assert!(ctx.contains::<Mqtt5SharedSubscriptionBroker>());
        assert!(ctx.contains::<CoapExchangeDeduplicator>());
        assert!(ctx.contains::<OpcUaMonitoredItemFilter>());
        assert!(ctx.contains::<SmartOnFhirScopeAuthorizer>());
        assert!(ctx.contains::<CryptoAgilityPolicyGate>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.iot_edi_pqc.pqc-signing-pepper-secret",
                    "leak-pqc-99",
                )
                .build(),
        );
        let err = apply(&EnterpriseIotEdiAndPqcAutoConfiguration, &bad_secret)
            .expect_err("short pqc-signing-pepper-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.iot_edi_pqc.pqc-signing-pepper-secret"));
        assert!(!err.to_string().contains("leak-pqc-99"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn payments_attestation_and_grid_auto_configuration_registers_beans_and_masks_secrets() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.payments_attestation_grid.goose-iec62351-hmac-secret",
                    "iec62351-substation-hmac-key-2026",
                )
                .property(
                    "linda.enterprise.payments_attestation_grid.ocmf-signing-secret",
                    "ocmf-fiscal-ev-meter-signing-key-2026",
                )
                .property(
                    "linda.enterprise.payments_attestation_grid.dukpt-max-counter",
                    "500000",
                )
                .property(
                    "linda.enterprise.payments_attestation_grid.ocpp-feeder-max-deci-amps",
                    "400",
                )
                .build(),
        );
        let applied = apply(&EnterprisePaymentsAttestationAndGridAutoConfiguration, &ctx)
            .expect("apply payments+attestation+grid");
        assert!(applied);
        assert!(ctx.contains::<Iso8583BitmapMessageCodec>());
        assert!(ctx.contains::<DukptCounterGuard>());
        assert!(ctx.contains::<Diameter3gppRoRfSessionEngine>());
        assert!(ctx.contains::<TeeAttestationQuoteVerifier>());
        assert!(ctx.contains::<SelectiveDisclosureSdJwtBbsEngine>());
        assert!(ctx.contains::<Ocpp201SmartChargingController>());
        assert!(ctx.contains::<Iec61850GooseProtectionRelay>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.payments_attestation_grid.goose-iec62351-hmac-secret",
                    "leak-goose-9",
                )
                .build(),
        );
        let err = apply(
            &EnterprisePaymentsAttestationAndGridAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short goose-iec62351-hmac-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.payments_attestation_grid.goose-iec62351-hmac-secret"));
        assert!(!err.to_string().contains("leak-goose-9"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_avionics_supplychain_and_oran_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.avionics_supplychain_oran.secoc-truncated-mac-bits",
                    "48",
                )
                .property(
                    "linda.enterprise.avionics_supplychain_oran.ptp-max-phase-error-ns",
                    "1200",
                )
                .build(),
        );
        let applied = apply(&EnterpriseAvionicsSupplyChainAndOranAutoConfiguration, &ctx)
            .expect("apply avionics+supplychain+oran");
        assert!(applied);
        assert!(ctx.contains::<AutosarSecOcCanFdVerifier>());
        assert!(ctx.contains::<SomeIpServiceDiscoveryEngine>());
        assert!(ctx.contains::<CcsdsSpacePacketTelemetryEngine>());
        assert!(ctx.contains::<RekorMerkleInclusionVerifier>());
        assert!(ctx.contains::<InTotoSlsaProvenanceGate>());
        assert!(ctx.contains::<Rfc3161QualifiedTimestampVerifier>());
        assert!(ctx.contains::<Ieee1588PtpBoundaryServo>());
        assert!(ctx.contains::<PfcpN4UpfSessionEngine>());
        assert!(ctx.contains::<OranE2SmKpmIndicationGuard>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.avionics_supplychain_oran.qtsa-signing-secret",
                    "leak-qtsa-48",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseAvionicsSupplyChainAndOranAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short qtsa-signing-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.avionics_supplychain_oran.qtsa-signing-secret"));
        assert!(!err.to_string().contains("leak-qtsa-48"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_robotics_hft_and_mpc_privacy_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.robotics_hft_mpc.dds-keep-last-depth",
                    "32",
                )
                .property("linda.enterprise.robotics_hft_mpc.psi-min-cohort-k", "10")
                .build(),
        );
        let applied = apply(&EnterpriseRoboticsHftAndMpcPrivacyAutoConfiguration, &ctx)
            .expect("apply robotics+hft+mpc");
        assert!(applied);
        assert!(ctx.contains::<DdsQosHistoryAndDeadlineEngine>());
        assert!(ctx.contains::<DdsSecurityPermissionsGuard>());
        assert!(ctx.contains::<Itch50Ouch50Gateway>());
        assert!(ctx.contains::<DeterministicL3OrderBook>());
        assert!(ctx.contains::<OprfPrivateSetIntersectionEngine>());
        assert!(ctx.contains::<AdditiveHomomorphicTallyEngine>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.robotics_hft_mpc.psi-oprf-secret",
                    "leak-psi-49",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseRoboticsHftAndMpcPrivacyAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short psi-oprf-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.robotics_hft_mpc.psi-oprf-secret"));
        assert!(!err.to_string().contains("leak-psi-49"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_dicom_building_and_experiment_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.dicom_building_experiment.dicom-date-shift-days",
                    "-180",
                )
                .property(
                    "linda.enterprise.dicom_building_experiment.msprt-tau-sq-bps",
                    "500",
                )
                .build(),
        );
        let applied = apply(&EnterpriseDicomBuildingAndExperimentAutoConfiguration, &ctx)
            .expect("apply dicom+building+experiment");
        assert!(applied);
        assert!(ctx.contains::<DicomExplicitVrCodec>());
        assert!(ctx.contains::<HipaaSafeHarborDeIdentifier>());
        assert!(ctx.contains::<DicomWebStowWadoMultipartEngine>());
        assert!(ctx.contains::<BacnetIpPriorityArrayEngine>());
        assert!(ctx.contains::<MatterFabricAclAndWindowGuard>());
        assert!(ctx.contains::<KnxNetIpGroupTelegramCodec>());
        assert!(ctx.contains::<OpenFeatureContextEvaluator>());
        assert!(ctx.contains::<SrmAndCupedExperimentAnalyzer>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.dicom_building_experiment.dicom-uid-hmac-secret",
                    "leak-dicom-50",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseDicomBuildingAndExperimentAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short dicom-uid-hmac-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.dicom_building_experiment.dicom-uid-hmac-secret"));
        assert!(!err.to_string().contains("leak-dicom-50"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_industrial_wallet_and_aviation_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.industrial_wallet_aviation.tsn-cycle-time-ns",
                    "500000",
                )
                .property(
                    "linda.enterprise.industrial_wallet_aviation.status-list-capacity-bits",
                    "8192",
                )
                .build(),
        );
        let applied = apply(
            &EnterpriseIndustrialWalletAndAviationAutoConfiguration,
            &ctx,
        )
        .expect("apply industrial+wallet+aviation");
        assert!(applied);
        assert!(ctx.contains::<EtherCatLrWDatagramCodec>());
        assert!(ctx.contains::<ProfinetRtIocrWatchdog>());
        assert!(ctx.contains::<Ieee8021QbvTsnTasSchedule>());
        assert!(ctx.contains::<DidKeyAndWebResolver>());
        assert!(ctx.contains::<BitstringStatusListRevocationRegistry>());
        assert!(ctx.contains::<Oid4VpPresentationVerifier>());
        assert!(ctx.contains::<IataOneOrderAndTypeBEngine>());
        assert!(ctx.contains::<ItuR1371AisNmeaCodec>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.industrial_wallet_aviation.oid4vp-signing-secret",
                    "leak-oid4vp-51",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseIndustrialWalletAndAviationAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short oid4vp-signing-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.industrial_wallet_aviation.oid4vp-signing-secret"));
        assert!(!err.to_string().contains("leak-oid4vp-51"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_media_provenance_broadcast_and_jmap_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.media_broadcast_jmap.st2110-vrx-full-packets",
                    "32",
                )
                .property(
                    "linda.enterprise.media_broadcast_jmap.jmap-max-changes-history",
                    "2048",
                )
                .build(),
        );
        let applied = apply(
            &EnterpriseMediaProvenanceBroadcastAndJmapAutoConfiguration,
            &ctx,
        )
        .expect("apply media+broadcast+jmap");
        assert!(applied);
        assert!(ctx.contains::<JumbfSuperBoxCodec>());
        assert!(ctx.contains::<C2paClaimManifestVerifier>());
        assert!(ctx.contains::<Smpte211021VrxBufferModel>());
        assert!(ctx.contains::<Scte35SpliceInfoSectionCodec>());
        assert!(ctx.contains::<RistMainProfileArqBuffer>());
        assert!(ctx.contains::<Rfc8620JmapDeltaSyncEngine>());
        assert!(ctx.contains::<Rfc5545ICalRruleAndFreeBusyEngine>());
        assert!(ctx.contains::<Rfc5228SieveMailFilterVm>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.media_broadcast_jmap.c2pa-signing-secret",
                    "leak-c2pa-52",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseMediaProvenanceBroadcastAndJmapAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short c2pa-signing-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.media_broadcast_jmap.c2pa-signing-secret"));
        assert!(!err.to_string().contains("leak-c2pa-52"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_telco_5g_spatial_and_zk_ledger_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.telco_spatial_zk.urllc-slice-max-sessions",
                    "2048",
                )
                .property(
                    "linda.enterprise.telco_spatial_zk.urllc-slice-max-gbr-kbps",
                    "25000000",
                )
                .build(),
        );
        let applied = apply(&EnterpriseTelco5gSpatialAndZkLedgerAutoConfiguration, &ctx)
            .expect("apply telco+spatial+zk");
        assert!(applied);
        assert!(ctx.contains::<SbaNrfSliceAdmissionEngine>());
        assert!(ctx.contains::<Nas5gsCountSecurityEngine>());
        assert!(ctx.contains::<CamaraQodSessionManager>());
        assert!(ctx.contains::<OgcWkbAndRfc7946SpatialCodec>());
        assert!(ctx.contains::<HilbertSpatialIndexEngine>());
        assert!(ctx.contains::<Iso11783IsobusTelemetryCodec>());
        assert!(ctx.contains::<PedersenConfidentialBalanceEngine>());
        assert!(ctx.contains::<ConfidentialNullifierRegistry>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.telco_spatial_zk.nas-5gs-integrity-secret",
                    "leak-5g-53",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseTelco5gSpatialAndZkLedgerAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short nas-5gs-integrity-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.telco_spatial_zk.nas-5gs-integrity-secret"));
        assert!(!err.to_string().contains("leak-5g-53"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_lakehouse_regtech_and_mls_privacy_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.lakehouse_regtech_mls.arrow-batch-alignment-bytes",
                    "64",
                )
                .property(
                    "linda.enterprise.lakehouse_regtech_mls.parquet-bloom-blocks",
                    "64",
                )
                .property(
                    "linda.enterprise.lakehouse_regtech_mls.mls-max-group-leaves",
                    "512",
                )
                .build(),
        );
        let applied = apply(
            &EnterpriseLakehouseRegtechAndMlsPrivacyAutoConfiguration,
            &ctx,
        )
        .expect("apply lakehouse+regtech+mls");
        assert!(applied);
        assert!(ctx.contains::<ArrowIpcRecordBatchCodec>());
        assert!(ctx.contains::<ParquetRowGroupPruner>());
        assert!(ctx.contains::<IcebergV2SnapshotCatalog>());
        assert!(ctx.contains::<XbrlCalculationLinkbaseVerifier>());
        assert!(ctx.contains::<FrtbMarketAndSaCcrRiskEngine>());
        assert!(ctx.contains::<EmirRefitUtiAndMifirGate>());
        assert!(ctx.contains::<MlsRfc9420TreeKemGroup>());
        assert!(ctx.contains::<Rfc9458ObliviousHttpRelayGuard>());
        assert!(ctx.contains::<Rfc9576PrivacyPassRedemptionVerifier>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.lakehouse_regtech_mls.privacy-pass-issuer-secret",
                    "leak-pp-54",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseLakehouseRegtechAndMlsPrivacyAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short privacy-pass-issuer-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.lakehouse_regtech_mls.privacy-pass-issuer-secret"));
        assert!(!err.to_string().contains("leak-pp-54"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_bgp_rpki_cxl_rdma_and_dora_oscal_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.netsec_cxl_dora.local-bgp-asn", "65100")
                .property(
                    "linda.enterprise.netsec_cxl_dora.cxl-ddr5-tier0-max-pages",
                    "8192",
                )
                .property(
                    "linda.enterprise.netsec_cxl_dora.dora-affected-clients-threshold",
                    "500",
                )
                .build(),
        );
        let applied = apply(&EnterpriseBgpRpkiCxlRdmaAndDoraOscalAutoConfiguration, &ctx)
            .expect("apply netsec+cxl+dora");
        assert!(applied);
        assert!(ctx.contains::<Bgp4BestPathAndFlapDampener>());
        assert!(ctx.contains::<RpkiRovPrefixTable>());
        assert!(ctx.contains::<IpfixRfc7011FlowCodec>());
        assert!(ctx.contains::<RoceV2QueuePairEngine>());
        assert!(ctx.contains::<NvmeOverFabricsTcpFramer>());
        assert!(ctx.contains::<Cxl3TieredMemoryPlanner>());
        assert!(ctx.contains::<DoraAndNis2IncidentEngine>());
        assert!(ctx.contains::<NistOscal112AssessmentVerifier>());
        assert!(ctx.contains::<CvssV40VectorScorer>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.netsec_cxl_dora.oscal-signing-secret",
                    "leak-oscal-55",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseBgpRpkiCxlRdmaAndDoraOscalAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short oscal-signing-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.netsec_cxl_dora.oscal-signing-secret"));
        assert!(!err.to_string().contains("leak-oscal-55"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_quic_http3_openlineage_and_rtcm_gnss_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.quic_lineage_gnss.qpack-dynamic-table-bytes",
                    "8192",
                )
                .property(
                    "linda.enterprise.quic_lineage_gnss.qpack-max-blocked-streams",
                    "32",
                )
                .property("linda.enterprise.quic_lineage_gnss.wap-max-null-bps", "25")
                .property("linda.enterprise.quic_lineage_gnss.gnss-hal-mm", "1200")
                .build(),
        );
        let applied = apply(
            &EnterpriseQuicHttp3OpenLineageAndRtcmGnssAutoConfiguration,
            &ctx,
        )
        .expect("apply quic+lineage+gnss");
        assert!(applied);
        assert!(ctx.contains::<QuicV1VarIntAndHeaderCodec>());
        assert!(ctx.contains::<QpackRfc9204DynamicTableCodec>());
        assert!(ctx.contains::<Http3WebTransportMultiplexer>());
        assert!(ctx.contains::<OpenLineageV2GraphTracker>());
        assert!(ctx.contains::<OdcsV3DataContractValidator>());
        assert!(ctx.contains::<DataQualitySlaCircuitBreaker>());
        assert!(ctx.contains::<Rtcm3RtkFrameCodec>());
        assert!(ctx.contains::<RaimFaultDetectionAndExclusion>());
        assert!(ctx.contains::<ImuOdometryDeadReckoningFuser>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.quic_lineage_gnss.ntrip-caster-secret",
                    "leak-ntrip-56",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseQuicHttp3OpenLineageAndRtcmGnssAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short ntrip-caster-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.quic_lineage_gnss.ntrip-caster-secret"));
        assert!(!err.to_string().contains("leak-ntrip-56"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_webrtc_redfish_bmc_and_secs_gem_fab_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.webrtc_bmc_fab.bmc-system-id",
                    "hgx-b200-blade-57",
                )
                .property("linda.enterprise.webrtc_bmc_fab.ipmi-cipher-suite", "17")
                .property(
                    "linda.enterprise.webrtc_bmc_fab.cdu-dew-point-margin-decideg-c",
                    "25",
                )
                .property("linda.enterprise.webrtc_bmc_fab.spc-target-cd-pm", "13500")
                .build(),
        );
        let applied = apply(
            &EnterpriseWebRtcRedfishBmcAndSecsGemFabAutoConfiguration,
            &ctx,
        )
        .expect("apply webrtc+bmc+fab");
        assert!(applied);
        assert!(ctx.contains::<StunTurnRfc8489Codec>());
        assert!(ctx.contains::<IceRfc8445ConnectivityEngine>());
        assert!(ctx.contains::<SrtpReplayWindowAndSctpDataChannel>());
        assert!(ctx.contains::<DmtfRedfishAndSpdmHardwareGuard>());
        assert!(ctx.contains::<Ipmi20lanPlusRmcpSessionFramer>());
        assert!(ctx.contains::<LiquidCoolingCduAndPueGovernor>());
        assert!(ctx.contains::<HsmsSemiE37AndSecs2Codec>());
        assert!(ctx.contains::<SemiE30GemControlStateMachine>());
        assert!(ctx.contains::<WaferMapAndSpcRunRulesEngine>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.webrtc_bmc_fab.turn-shared-secret",
                    "leak-turn-57",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseWebRtcRedfishBmcAndSecsGemFabAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short turn-shared-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.webrtc_bmc_fab.turn-shared-secret"));
        assert!(!err.to_string().contains("leak-turn-57"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_scada_dnp3_genomics_and_dnssec_dane_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.scada_genomics_dnssec.modbus-writable-min-reg",
                    "4100",
                )
                .property(
                    "linda.enterprise.scada_genomics_dnssec.modbus-writable-max-reg",
                    "4199",
                )
                .property(
                    "linda.enterprise.scada_genomics_dnssec.dnp3-sbo-timeout-ms",
                    "2500",
                )
                .property(
                    "linda.enterprise.scada_genomics_dnssec.pmu-max-rocof-mhz-per-sec",
                    "1200",
                )
                .property(
                    "linda.enterprise.scada_genomics_dnssec.crispr-min-specificity-bps",
                    "7200",
                )
                .property(
                    "linda.enterprise.scada_genomics_dnssec.ct-required-distinct-operators",
                    "2",
                )
                .build(),
        );
        let applied = apply(
            &EnterpriseScadaDnp3GenomicsAndDnssecDaneAutoConfiguration,
            &ctx,
        )
        .expect("apply scada+genomics+dnssec");
        assert!(applied);
        assert!(ctx.contains::<ModbusTcpExceptionFirewall>());
        assert!(ctx.contains::<Dnp3SecureAuthV5OutstationGuard>());
        assert!(ctx.contains::<IeeeC37118SynchrophasorPmuEngine>());
        assert!(ctx.contains::<SamCigarAndPhredQualityEngine>());
        assert!(ctx.contains::<Vcf43VariantNormalizerAndHardyWeinberg>());
        assert!(ctx.contains::<CrisprCas9SpacerOffTargetGuard>());
        assert!(ctx.contains::<DnsWireCodecAndDnssecKeyTag>());
        assert!(ctx.contains::<DaneTlsaRfc6698AndCaaGuard>());
        assert!(ctx.contains::<CtRfc6962SctDiversityPolicyEngine>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.scada_genomics_dnssec.dnp3-sav5-update-key-secret",
                    "leak-sav5-58",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseScadaDnp3GenomicsAndDnssecDaneAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short dnp3-sav5-update-key-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.scada_genomics_dnssec.dnp3-sav5-update-key-secret"));
        assert!(!err.to_string().contains("leak-sav5-58"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_rail_quantum_and_optical_otn_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.rail_quantum_otn.cbtc-eb-decel-mm-s2",
                    "1150",
                )
                .property(
                    "linda.enterprise.rail_quantum_otn.surface-code-distance",
                    "9",
                )
                .property("linda.enterprise.rail_quantum_otn.qkd-max-qber-bps", "950")
                .property(
                    "linda.enterprise.rail_quantum_otn.dwdm-min-osnr-centi-db",
                    "1900",
                )
                .build(),
        );
        let applied = apply(
            &EnterpriseRailEtcsQuantumQkdAndOpticalOtnAutoConfiguration,
            &ctx,
        )
        .expect("apply rail+quantum+otn");
        assert!(applied);
        assert!(ctx.contains::<EurobaliseTelegramScramblingGuard>());
        assert!(ctx.contains::<EtcsEuroradioSubset037SafetyLayer>());
        assert!(ctx.contains::<CbtcSafeBrakingAndVitalInterlockingEngine>());
        assert!(ctx.contains::<SurfaceCodeSyndromeAndLogicalErrorGuard>());
        assert!(ctx.contains::<Bb84QkdSiftingAndQberPrivacyAmplifier>());
        assert!(ctx.contains::<OpenQasm3TimingAndDecoherenceVerifier>());
        assert!(ctx.contains::<ItuG709Otu4FrameAndBip8FecMonitor>());
        assert!(ctx.contains::<ItuG6941FlexGridSpectrumAndOsnrPlanner>());
        assert!(ctx.contains::<SyncEEsmcG8264ClockSelector>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.rail_quantum_otn.euroradio-kmc-mac-secret",
                    "leak-kmc-59",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseRailEtcsQuantumQkdAndOpticalOtnAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short euroradio-kmc-mac-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.rail_quantum_otn.euroradio-kmc-mac-secret"));
        assert!(!err.to_string().contains("leak-kmc-59"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_nuclear_seismic_and_lorawan_uwb_auto_configuration_registers_beans_and_masks_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.nuclear_seismic_uwb.rps-max-flux-deci-pct",
                    "1085",
                )
                .property(
                    "linda.enterprise.nuclear_seismic_uwb.sse-pga-milli-g",
                    "300",
                )
                .property(
                    "linda.enterprise.nuclear_seismic_uwb.dart-tsunami-threshold-mm",
                    "35",
                )
                .property(
                    "linda.enterprise.nuclear_seismic_uwb.uwb-min-sts-fom-pct",
                    "85",
                )
                .build(),
        );
        let applied = apply(
            &EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration,
            &ctx,
        )
        .expect("apply nuclear+seismic+uwb");
        assert!(applied);
        assert!(ctx.contains::<Iec61513TwoOutOfFourReactorTripVoter>());
        assert!(ctx.contains::<EpicsPvAccessWireGuard>());
        assert!(ctx.contains::<Icrp103AlaraDosimetrySievertLedger>());
        assert!(ctx.contains::<SeismicPWaveStaLtaAndPgaIntensityEngine>());
        assert!(ctx.contains::<BridgeModalFrequencyDegradationTracker>());
        assert!(ctx.contains::<NoaaDartBprTsunamiWaveletDetector>());
        assert!(ctx.contains::<LorawanTs001FrameMicAndAdrEngine>());
        assert!(ctx.contains::<FiraIeee802154zUwbStsRangingGuard>());
        assert!(ctx.contains::<Iso7816SmartcardApduSecureChannel>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.nuclear_seismic_uwb.lorawan-nwkskey-secret",
                    "leak-nwk-60",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short lorawan-nwkskey-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.nuclear_seismic_uwb.lorawan-nwkskey-secret"));
        assert!(!err.to_string().contains("leak-nwk-60"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_nuclear_seismic_and_lorawan_uwb_respects_disabled_flag_and_existing_voter() {
        let disabled = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.nuclear_seismic_uwb.enabled", "false")
                .build(),
        );
        assert!(!apply(
            &EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration,
            &disabled,
        )
        .expect("disabled toggle"));

        let custom = ApplicationContext::new(EnvironmentBuilder::new().build());
        custom
            .register(
                Iec61513TwoOutOfFourReactorTripVoter::new(1_050, 3_400).expect("custom voter"),
            )
            .expect("register custom");
        assert!(!apply(
            &EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration,
            &custom,
        )
        .expect("skip when already registered"));
    }

    #[test]
    fn enterprise_nuclear_seismic_and_lorawan_uwb_rejects_out_of_range_flux_and_apdu_secret() {
        let bad_flux = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.nuclear_seismic_uwb.rps-max-flux-deci-pct",
                    "9999",
                )
                .build(),
        );
        assert!(apply(
            &EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration,
            &bad_flux,
        )
        .is_err());

        let bad_apdu = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.nuclear_seismic_uwb.apdu-sm-mac-secret",
                    "short-sm-60",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration,
            &bad_apdu,
        )
        .expect_err("short apdu-sm-mac-secret");
        assert!(!err.to_string().contains("short-sm-60"));
        assert!(err.to_string().contains("****"));
    }

    #[test]
    fn enterprise_aviation_adsb_medical_iec60601_and_uds_doip_registers_components_and_redacts_secrets(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.aviation_medical_uds.adsb-min-nic", "8")
                .property(
                    "linda.enterprise.aviation_medical_uds.tcas-ra-tau-secs",
                    "25",
                )
                .property(
                    "linda.enterprise.aviation_medical_uds.rvsm-max-ase-ft",
                    "180",
                )
                .property(
                    "linda.enterprise.aviation_medical_uds.ders-hard-max-ng-kg-min",
                    "1200",
                )
                .property(
                    "linda.enterprise.aviation_medical_uds.aid-target-glucose-mg-dl",
                    "105",
                )
                .property(
                    "linda.enterprise.aviation_medical_uds.xcp-max-daq-bytes-per-s",
                    "750000",
                )
                .build(),
        );
        let applied = apply(
            &EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration,
            &ctx,
        )
        .expect("apply aviation+medical+uds");
        assert!(applied);
        assert!(ctx.contains::<ModeS1090EsAdsbCrc24ParityAndCprGuard>());
        assert!(ctx.contains::<TcasIiResolutionAdvisoryTauEngine>());
        assert!(ctx.contains::<RvsmFlightLevelAltimetryAndWakeTurbulenceGuard>());
        assert!(ctx.contains::<Iec60601DrugLibraryDoseErrorReductionGuard>());
        assert!(ctx.contains::<LungProtectiveMechanicalVentilatorGuard>());
        assert!(ctx.contains::<ClosedLoopInsulinAidIobHypoglycemiaGuard>());
        assert!(ctx.contains::<DoipIso13400HeaderAndRoutingActivationCodec>());
        assert!(ctx.contains::<UdsIso14229SecurityAccessAndFlashSessionEngine>());
        assert!(ctx.contains::<AsamXcp15CalibrationMemoryFirewallAndDaqGuard>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.aviation_medical_uds.uds-security-secret",
                    "leak-uds-61",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short uds-security-secret must fail");
        assert!(err
            .to_string()
            .contains("linda.enterprise.aviation_medical_uds.uds-security-secret"));
        assert!(!err.to_string().contains("leak-uds-61"));
        assert!(err.to_string().contains("****"));

        let disabled = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.aviation_medical_uds.enabled", "false")
                .build(),
        );
        assert!(!apply(
            &EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration,
            &disabled,
        )
        .expect("disabled toggle"));

        let custom = ApplicationContext::new(EnvironmentBuilder::new().build());
        custom
            .register(ModeS1090EsAdsbCrc24ParityAndCprGuard::new(9))
            .expect("register custom");
        assert!(!apply(
            &EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration,
            &custom,
        )
        .expect("skip when already registered"));
    }

    #[test]
    fn enterprise_aviation_medical_and_uds_rejects_out_of_range_nic_and_glucose_target() {
        let bad_nic = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.aviation_medical_uds.adsb-min-nic", "99")
                .build(),
        );
        assert!(apply(
            &EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration,
            &bad_nic,
        )
        .is_err());

        let bad_glucose = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.aviation_medical_uds.aid-target-glucose-mg-dl",
                    "45",
                )
                .build(),
        );
        assert!(apply(
            &EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration,
            &bad_glucose,
        )
        .is_err());
    }

    #[test]
    fn enterprise_space_dtn_subsea_bop_and_vda5050_coldchain_registers_all_9_beans_and_masks_secret(
    ) {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.space_subsea_logistics.aos-scid", "165")
                .property(
                    "linda.enterprise.space_subsea_logistics.cdm-target-clearance-m",
                    "2500",
                )
                .property(
                    "linda.enterprise.space_subsea_logistics.pipeline-length-m",
                    "60000",
                )
                .property(
                    "linda.enterprise.space_subsea_logistics.rfid-tam1-secret",
                    "gs1-gen2v2-tam1-enterprise-secret-2026",
                )
                .build(),
        );
        let applied = apply(
            &EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration,
            &ctx,
        )
        .expect("apply space+subsea+logistics");
        assert!(applied);
        assert!(ctx.contains::<Rfc9171Bpv7BundlePrimaryAndHopBlockEngine>());
        assert!(ctx.contains::<CcsdsAos132TransferFrameVirtualChannelGuard>());
        assert!(ctx.contains::<Ccsds508CdmSpaceDebrisConjunctionAvoidanceEngine>());
        assert!(ctx.contains::<Api1130PipelineMassBalanceAndNpwLeakLocator>());
        assert!(ctx.contains::<Iso13628SubseaBopEdsAndDeadmanShearRamEngine>());
        assert!(ctx.contains::<NaceSp0169CathodicProtectionPolarizationGuard>());
        assert!(ctx.contains::<Gs1Sgtin96EpcGen2v2SingulationGuard>());
        assert!(ctx.contains::<Vda5050AmrHorizonBaseNodeAndCollisionZoneEngine>());
        assert!(ctx.contains::<PharmaceuticalColdChainMktAndExcursionGuard>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.space_subsea_logistics.rfid-tam1-secret",
                    "short-tam1",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short rfid-tam1-secret must fail");
        assert!(err.to_string().contains("****"));
        assert!(!err.to_string().contains("short-tam1"));

        let disabled = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.space_subsea_logistics.enabled", "false")
                .build(),
        );
        assert!(!apply(
            &EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration,
            &disabled,
        )
        .expect("disabled toggle"));

        let custom = ApplicationContext::new(EnvironmentBuilder::new().build());
        custom
            .register(Rfc9171Bpv7BundlePrimaryAndHopBlockEngine)
            .expect("register custom");
        assert!(!apply(
            &EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration,
            &custom,
        )
        .expect("skip when already registered"));
    }

    #[test]
    fn enterprise_space_dtn_subsea_bop_and_vda5050_rejects_invalid_scid_and_pipeline_length() {
        let bad_scid = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.space_subsea_logistics.aos-scid", "999")
                .build(),
        );
        assert!(apply(
            &EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration,
            &bad_scid,
        )
        .is_err());

        let bad_pipe = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.space_subsea_logistics.pipeline-length-m",
                    "10",
                )
                .build(),
        );
        assert!(apply(
            &EnterpriseSpaceDtnBpv7SubseaBopPipelineAndVda5050ColdChainAutoConfiguration,
            &bad_pipe,
        )
        .is_err());
    }

    #[test]
    fn enterprise_security_pentest_waf_and_scalability_registers_beans_and_masks_short_secret() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.security_scale_audit.audit-signing-secret",
                    "redteam-enterprise-signing-key-2026",
                )
                .build(),
        );
        assert!(apply(
            &EnterpriseSecurityPentestWafAndScalabilityBenchAutoConfiguration,
            &ctx,
        )
        .expect("apply security+scalability"));
        assert!(ctx.contains::<linda_core::HttpEdgeWafAndRequestSmugglingGuard>());
        assert!(ctx.contains::<linda_core::SecurityRedTeamAuditSuite>());
        assert!(ctx.contains::<linda_core::MultiCoreScalabilityStressEngine>());

        let bad_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.security_scale_audit.audit-signing-secret",
                    "too-short",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseSecurityPentestWafAndScalabilityBenchAutoConfiguration,
            &bad_secret,
        )
        .expect_err("short secret must fail");
        assert!(err.to_string().contains("****"));
        assert!(!err.to_string().contains("too-short"));
    }

    #[test]
    fn enterprise_security_pentest_waf_and_scalability_respects_disabled_toggle_and_bounds() {
        let disabled = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.security_scale_audit.enabled", "false")
                .build(),
        );
        assert!(!apply(
            &EnterpriseSecurityPentestWafAndScalabilityBenchAutoConfiguration,
            &disabled,
        )
        .expect("disabled toggle"));

        let bad_waf = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.security_scale_audit.waf-max-body-bytes",
                    "64",
                )
                .build(),
        );
        assert!(apply(
            &EnterpriseSecurityPentestWafAndScalabilityBenchAutoConfiguration,
            &bad_waf,
        )
        .is_err());
    }

    #[test]
    fn enterprise_bft_hotstuff_sandbox_and_zipf_chaos_registers_all_three_engines() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.bft_sandbox_chaos.bft-domain-secret",
                    "hotstuff-production-quorum-secret-2026",
                )
                .property("linda.enterprise.bft_sandbox_chaos.validator-count", "10")
                .property(
                    "linda.enterprise.bft_sandbox_chaos.wasi-max-memory-mib",
                    "128",
                )
                .property("linda.enterprise.bft_sandbox_chaos.zipf-keyspace", "4096")
                .build(),
        );
        assert!(apply(
            &EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
            &ctx,
        )
        .expect("apply bft+sandbox+chaos"));
        let bft = ctx
            .get::<linda_core::HotStuffThreeChainBftEngine>()
            .expect("bft bean");
        assert_eq!(bft.validator_count(), 10);
        assert_eq!(bft.max_byzantine_faults(), 3);
        assert_eq!(bft.quorum_threshold(), 7);
        assert!(ctx.contains::<linda_core::ZeroTrustSyscallAndCapabilitySandbox>());
        assert!(ctx.contains::<linda_core::ZipfianHotspotCoalescerAndChaosVerifier>());
    }

    #[test]
    fn enterprise_bft_hotstuff_sandbox_masks_short_secret_and_rejects_under_quorum_validators() {
        let short_secret = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.bft_sandbox_chaos.bft-domain-secret",
                    "weak-key",
                )
                .build(),
        );
        let err = apply(
            &EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
            &short_secret,
        )
        .expect_err("short secret must fail");
        assert!(err.to_string().contains("****"));
        assert!(!err.to_string().contains("weak-key"));

        let too_few_validators = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.bft_sandbox_chaos.validator-count", "3")
                .build(),
        );
        assert!(apply(
            &EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
            &too_few_validators,
        )
        .is_err());
    }

    #[test]
    fn enterprise_bft_hotstuff_sandbox_respects_disabled_flag_and_rejects_bad_wasi_or_zipf_bounds()
    {
        let disabled = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.bft_sandbox_chaos.enabled", "false")
                .build(),
        );
        assert!(!apply(
            &EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
            &disabled,
        )
        .expect("disabled toggle"));

        let bad_wasi = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.bft_sandbox_chaos.wasi-max-memory-mib",
                    "0",
                )
                .build(),
        );
        assert!(apply(
            &EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
            &bad_wasi,
        )
        .is_err());

        let bad_zipf = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.bft_sandbox_chaos.zipf-keyspace", "4")
                .build(),
        );
        assert!(apply(
            &EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
            &bad_zipf,
        )
        .is_err());
    }

    #[test]
    fn enterprise_bft_hotstuff_sandbox_is_idempotent_when_bft_bean_already_registered() {
        let ctx = ApplicationContext::default();
        assert!(apply(
            &EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
            &ctx,
        )
        .expect("first apply"));
        assert!(!apply(
            &EnterpriseBftHotStuffSandboxAndZipfChaosAutoConfiguration,
            &ctx,
        )
        .expect("second apply is skipped via MissingComponentCondition"));
    }

    #[test]
    fn enterprise_differential_fuzz_metamorphic_registers_fuzzer_oracle_and_crypto_suite() {
        let ctx = ApplicationContext::default();
        assert!(apply(
            &EnterpriseDifferentialFuzzMetamorphicAndPageHeapAutoConfiguration,
            &ctx,
        )
        .expect("fuzz/oracle autoconfig"));
        let fuzzer = ctx
            .get::<linda_core::DeterministicSplitMix64Fuzzer>()
            .expect("fuzzer bean");
        let rep = fuzzer.execute_campaign().expect("fuzz campaign");
        assert_eq!(rep.panics_observed, 0);
        assert!(ctx.contains::<linda_core::DifferentialStorageAndCacheOracle>());
        assert!(ctx.contains::<linda_core::MetamorphicCryptoAndBftPropertySuite>());
    }

    #[test]
    fn enterprise_differential_fuzz_metamorphic_respects_disabled_toggle() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.fuzz_metamorphic_torture.enabled", "false")
                .build(),
        );
        assert!(!apply(
            &EnterpriseDifferentialFuzzMetamorphicAndPageHeapAutoConfiguration,
            &ctx,
        )
        .expect("disabled cleanly"));
        assert!(!ctx.contains::<linda_core::DeterministicSplitMix64Fuzzer>());
    }

    #[test]
    fn enterprise_chaos_resilience_registers_cluster_and_campaign_runner() {
        let ctx = ApplicationContext::default();
        assert!(apply(
            &EnterpriseChaosResilienceFaultInjectionAutoConfiguration,
            &ctx,
        )
        .expect("chaos resilience autoconfig"));
        assert!(ctx.contains::<linda_core::ReplicatedKvChaosCluster>());
        assert!(ctx.contains::<linda_core::ChaosResilienceCampaignRunner>());

        let runner = ctx
            .get::<linda_core::ChaosResilienceCampaignRunner>()
            .expect("campaign runner bean");
        let report = runner.execute_campaign().expect("chaos campaign");
        assert_eq!(report.safety_violations, 0);
        assert_eq!(report.silent_corruptions, 0);
        assert_eq!(report.converged_replicas, report.node_count);
        assert!(report.all_invariants_held());
    }

    #[test]
    fn enterprise_chaos_resilience_respects_disabled_toggle() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property("linda.enterprise.resilience_chaos_torture.enabled", "false")
                .build(),
        );
        assert!(!apply(
            &EnterpriseChaosResilienceFaultInjectionAutoConfiguration,
            &ctx,
        )
        .expect("disabled cleanly"));
        assert!(!ctx.contains::<linda_core::ReplicatedKvChaosCluster>());
    }

    #[test]
    fn enterprise_chaos_resilience_rejects_invalid_quorum_topology() {
        let ctx = ApplicationContext::new(
            EnvironmentBuilder::new()
                .property(
                    "linda.enterprise.resilience_chaos_torture.write-quorum",
                    "1",
                )
                .build(),
        );
        assert!(apply(
            &EnterpriseChaosResilienceFaultInjectionAutoConfiguration,
            &ctx,
        )
        .is_err());
    }

    #[test]
    fn enterprise_set_grows_to_sixty_six_with_chaos_resilience() {
        let all = enterprise();
        assert_eq!(all.len(), 66);
        assert!(all
            .iter()
            .any(|cfg| cfg.name() == "linda.enterprise.resilience_chaos_torture"));
    }

    #[test]
    fn enterprise_differential_fuzz_metamorphic_rejects_out_of_range_budgets() {
        for (key, bad_val) in [
            (
                "linda.enterprise.fuzz_metamorphic_torture.fuzz-iterations",
                "2",
            ),
            (
                "linda.enterprise.fuzz_metamorphic_torture.oracle-operations",
                "8",
            ),
            (
                "linda.enterprise.fuzz_metamorphic_torture.crypto-trials",
                "1",
            ),
        ] {
            let ctx =
                ApplicationContext::new(EnvironmentBuilder::new().property(key, bad_val).build());
            assert!(apply(
                &EnterpriseDifferentialFuzzMetamorphicAndPageHeapAutoConfiguration,
                &ctx,
            )
            .is_err());
        }
    }

    #[test]
    fn enterprise_differential_fuzz_metamorphic_is_idempotent_on_duplicate_apply() {
        let ctx = ApplicationContext::default();
        assert!(apply(
            &EnterpriseDifferentialFuzzMetamorphicAndPageHeapAutoConfiguration,
            &ctx,
        )
        .expect("first apply"));
        assert!(!apply(
            &EnterpriseDifferentialFuzzMetamorphicAndPageHeapAutoConfiguration,
            &ctx,
        )
        .expect("second apply skipped"));
    }
}
