# Autoconfiguración y condiciones

Linda aplica configuración condicional en **runtime**: cada condición se evalúa
contra el entorno y los beans ya registrados, y el resultado queda anotado en el
contexto para que `/actuator/conditions` explique qué se aplicó y qué se omitió.

## Condiciones disponibles

| Condición | Requisito |
| --- | --- |
| `PropertyCondition::equals(name, value)` | La propiedad existe y vale exactamente `value`. |
| `PropertyCondition::present(name)` | La propiedad existe (con cualquier valor). |
| `PropertyCondition::equals(..).match_if_missing(true)` | La ausencia cuenta como coincidencia. |
| `ProfileCondition::any([..])` | Alguna expresión de perfil coincide (OR, como `@Profile`). |
| `ProfileCondition::all([..])` | Todas coinciden (AND). |
| `ProfileCondition::not("prod")` | El perfil no está activo. |
| `MissingComponentCondition::<T>::new()` | No hay ningún bean de tipo `T` todavía. |

Todas tienen `matches(&context)` y se pueden usar directamente:

```rust
use linda::autoconfigure::{Condition, PropertyCondition};

let condition = PropertyCondition::equals("feature.cache", "true");
assert!(condition.matches(&context));
```

Guardada como `Box<dyn DescribedCondition>` —la vista object-safe que usan las `AutoConfiguration`— la misma condición responde a `evaluate`, `describe` y `observe`. El espejo no reutiliza los nombres de `Condition` a propósito: un tipo concreto implementa los dos traits, así que `condition.matches(&context)` con ambos en alcance sería ambiguo.

Las condiciones también **se explican**: `description()` devuelve el requisito
(``property `cache.enabled` equals `true` ``) y `observation(&context)` el estado
observado (``property `cache.enabled` is `false` ``), que es lo que alimenta el
informe. Una condición propia hereda descripciones genéricas (el nombre del tipo)
si no las sobrescribe, así que sigue siendo utilizable sin trabajo extra.

## Aplicar configuración condicional

`configure_if` evalúa, registra el resultado y solo entonces ejecuta el closure:

```rust
use linda::autoconfigure::{configure_if, ProfileCondition};

let applied = configure_if(&ProfileCondition::any(["dev"]), &context, |context| {
    context.register(String::from("dev bean"))?;
    Ok(())
})?;
assert!(applied);
```

La entrada del informe se etiqueta con el tipo de la condición
(`ProfileCondition`). Cuando quieras un nombre propio —el de la
auto-configuración, un bean, o cualquier etiqueta estable— usa
`configure_if_named(nombre, ..)`.

## Auto-configuraciones

Una `AutoConfiguration` agrupa nombre, condiciones y registro, y
`linda::autoconfigure::apply` la ejecuta:

```rust
use linda::autoconfigure::{apply, AutoConfiguration, DescribedCondition, ProfileCondition};
use linda::core::{ApplicationContext, ContextError};

struct AuditTrail;

impl AutoConfiguration for AuditTrail {
    fn name(&self) -> &'static str {
        "petclinic.audit-trail"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(ProfileCondition::any(["dev"]))]
    }

    fn configure(&self, context: &ApplicationContext) -> Result<(), ContextError> {
        context.register(String::from("audit trail"))?;
        Ok(())
    }
}

let applied = apply(&AuditTrail, &context)?;   // true en `dev`, false en `prod`
```

`apply` exige que **todas** las condiciones se cumplan, registra una entrada por
condición bajo `name()`, y llama a `configure` solo cuando coinciden. Una
auto-configuración sin condiciones siempre se aplica y se anota como
«no condition; always applied», así que el informe nunca miente por omisión. Si
`configure` falla, la traza queda escrita igualmente.

## Auto-configuraciones incluidas

`linda-autoconfigure` trae las que un proyecto necesita casi siempre; aplicarlas es una línea y cada una se explica sola en el informe.

| Auto-configuración | Se aplica cuando | Qué registra |
| --- | --- | --- |
| `CacheAutoConfiguration` | No hay ningún `CacheManager` en el contexto. | Enlaza `CacheProperties` (la tabla `[cache]`), registra el gestor bajo `cache_manager` y, si `cache.sweep-interval` está puesto, programa `linda.cache-sweep` llamando a `CacheManager::purge_expired`. |
| `LoggingAutoConfiguration` | No hay ningún `LogRegistry` en el contexto. | Aplica `logging.level.*` al registro global —el mismo que usan las macros y `/actuator/loggers`— y registra esa instancia como bean, así que quien la inyecte ve exactamente los mismos niveles. |
| `MetricsAutoConfiguration` | No hay ningún `MetricsRegistry` en el contexto. | Lee `management.metrics.tags.*` y registra un `MetricsRegistry` con esas etiquetas comunes, para que la aplicación mida por su cuenta (`context.get::<MetricsRegistry>()?.increment("petclinic_pets_saved_total")?`) y el actuator sirva esas mismas series: al construirse adopta el bean del contexto. |

```rust
use linda::autoconfigure::{apply, CacheAutoConfiguration, LoggingAutoConfiguration, MetricsAutoConfiguration};

apply(&CacheAutoConfiguration, &context)?;
apply(&LoggingAutoConfiguration, &context)?;
apply(&MetricsAutoConfiguration, &context)?;
let caches = context.get::<linda::core::CacheManager>()?;     // cache_manager
let loggers = context.get::<linda::core::LogRegistry>()?;     // el registro global
let metrics = context.get::<linda::core::MetricsRegistry>()?; // el que sirve /actuator/metrics
```

### El conjunto estándar

`standard()` devuelve las tres en orden, y `apply_all` las aplica devolviendo qué se aplicó:

```rust
use linda::autoconfigure::{apply_all, standard};

let applied = apply_all(&standard(), &context)?;   // vec![true, true, true] con un contexto limpio
```

`apply_all` se detiene en el primer fallo, dejando el informe escrito y lo anterior aplicado; aplicar el conjunto dos veces devuelve `vec![false, false, false]`, porque la segunda vez ya existen los beans y la condición «falta el componente» no se cumple. Los tres nombres aparecen en el informe en ese orden —`linda.cache`, `linda.logging`, `linda.metrics`—, así que `/actuator/conditions` dice qué se aplicó y qué se saltó. Esa es la propiedad que hace seguro tenerlo en el arranque: nada se sobrescribe.

Tres decisiones la hacen predecible: la condición es «falta el componente», así que **un gestor propio gana** y nada se sobrescribe; un trabajo ya programado con el nombre `linda.cache-sweep` conserva su cadencia; y las overrides `[cache.names.<nombre>]` viajan con el gestor, de modo que la tabla y lo que el gestor crea no pueden divergir. Si el enlace de la tabla falla —`cache.default-ttl = "luego"`—, `apply` devuelve el error con la clave, y la entrada del informe ya está escrita. `CacheAutoConfiguration::MANAGER_BEAN_NAME` y `SWEEP_JOB_NAME` son las constantes con los dos nombres, para no repetirlos como literales.

## El informe

`ApplicationContext::conditions()` devuelve un `ConditionsReport` compartido por
todos los clones del contexto:

| Método | Devuelve |
| --- | --- |
| `entries()` | Todas las evaluaciones, en orden de configuración. |
| `positive_matches()` / `negative_matches()` | Solo las que coincidieron / no coincidieron. |
| `len()` / `is_empty()` | Número de evaluaciones. |
| `record(name, condition, matched, message)` | Añade una evaluación a mano. |
| `clear()` | Vacía el informe (tests y recargas). |

Cada `ConditionEntry` tiene `name` (qué se evaluó), `condition` (el requisito),
`matched` y `message` (lo observado); `report()` prefiere el mensaje y cae en el
requisito cuando no hay ninguno. `describe_profiles` y `describe_active_profiles`
producen esos textos y son públicas, para que el código de aplicación los reutilice.

Las dos vías de registro condicional alimentan el mismo informe: además de
`configure_if`, `configure_if_named` y `apply`, los helpers
`register_if_profile`, `register_named_if_profile` y
`register_named_arc_if_profile` anotan cada intento (nombre del bean o tipo,
requisito `profile any([...])` y perfiles activos), también cuando el bean se
omite. Registres como registres, `/actuator/conditions` cuenta la misma historia,
y las descripciones coinciden literalmente porque ambos caminos usan
`linda_core::describe_profiles`.

## Reportar sin condición

`record_unconditional(nombre, &context)` anota una configuración que siempre se
aplica; es el equivalente a las clases sin condiciones de Spring y mantiene el
informe completo.

## Endpoint

`/actuator/conditions` publica el informe con la forma de Spring Boot:

```json
{
  "contexts": {
    "application": {
      "positiveMatches": {
        "petclinic.audit-trail": [
          { "condition": "profile any([\"dev\"])", "message": "active profiles are [dev]" },
          { "condition": "missing component `petclinic_rust::AuditTrail`",
            "message": "component `petclinic_rust::AuditTrail` is not registered" }
        ]
      },
      "negativeMatches": {
        "demo.cache": [
          { "condition": "property `cache.enabled` equals `true`",
            "message": "property `cache.enabled` is not set" }
        ],
        "demo_dataset": [
          { "condition": "profile any([\"dev\", \"!prod\"])",
            "message": "active profiles are [prod]" }
        ]
      },
      "unconditionalClasses": []
    }
  }
}
```

`unconditionalClasses` queda siempre vacío: en Linda toda evaluación registrada
pasó por una condición, y las configuraciones sin condiciones aparecen como
coincidencia positiva sin requisito. Sin contexto adjunto, el endpoint responde
las tres colecciones vacías. Ver [Operación](operacion.md) para el resto de
endpoints.

## Compile time

`#[conditional_on_property(...)]` y `#[conditional_on_missing_component(...)]`
(reexportadas por la fachada) deciden en tiempo de compilación y por eso **no**
aparecen en el informe: consultan variables del proceso de compilación
(`LINDA_` + nombre normalizado, `LINDA_COMPONENT_<NOMBRE>`,
`LINDA_COMPONENTS`). Elige runtime cuando la decisión deba cambiar sin recompilar;
elige compile time cuando quieras eliminar código por completo.

## Límites

- El conjunto `linda_autoconfigure::standard()` aplica `CacheAutoConfiguration`, `LoggingAutoConfiguration` y `MetricsAutoConfiguration`, mientras que `linda_autoconfigure::enterprise()` añade además **`TelemetryAutoConfiguration`** (`Tracer` W3C/OTLP vía `management.tracing.*`), **`HardwareAutoConfiguration`** (`HardwareProfile` y `RuntimeTuningPlan` vía `runtime.workload`), **`FeatureFlagAutoConfiguration`** (`FeatureFlagRegistry` vía `linda.features.*`), **`WebhookAutoConfiguration`** (`WebhookVerifier` vía `linda.webhook.*`), **`JobQueueAutoConfiguration`** (`InMemoryJobQueue` vía `linda.jobs.*`), **`AuditChainAutoConfiguration`** (`InMemoryAuditLedger` vía `linda.audit.*`), **`BlobStorageAutoConfiguration`** (`InMemoryBlobStore` + `PresignedBlobSigner` vía `linda.storage.*`), **`SloAutoConfiguration`** (`SloTracker` vía `linda.slo.{enabled,target-bps,apdex-satisfied-ms}`), **`AbacAutoConfiguration`** (`AbacPolicyEngine` vía `linda.security.abac.{enabled,require-tenant-match,corporate-cidr}`), **`TenantQuotaAutoConfiguration`** (`InMemoryTenantQuotaEngine` vía `linda.quotas.{enabled,default-tier,api-requests-limit,storage-bytes-limit,soft-warn-bps}`), **`PrivacyGovernanceAutoConfiguration`** (`InMemoryPrivacyRegistry` vía `linda.privacy.{enabled,default-retention-days,strict-consent}`), **`FinancialLedgerAutoConfiguration`** (`InMemoryDoubleEntryLedger` ISO 4217 Pacioli vía `linda.ledger.{enabled,default-currency,strict-idempotency}`), **`WebAuthnAutoConfiguration`** (`InMemoryPasskeyRegistry` FIDO2/Passkeys vía `linda.security.webauthn.{enabled,rp-id,origin,require-user-verification,challenge-ttl-secs}`), **`ClusterShardingAutoConfiguration`** (`ConsistentHashRing` con carga acotada $(1 + \epsilon)$, `HybridLogicalClock`, `SnowflakeGenerator` y `AdaptiveConcurrencyLimiter` vía `linda.cluster.sharding.{enabled,node-id,virtual-nodes-per-shard,replication-factor,max-load-factor-bps,max-clock-drift-ms,shards}`), **`ProbabilisticScaleAutoConfiguration`** (`ScalableBloomFilter`, `CountMinSketch`, `SingleFlightGroup` y `WriteBatcher<Vec<u8>>` vía `linda.scale.probabilistic.{enabled,bloom-expected-items,bloom-fp-bps,cms-width,batch-max-items,batch-max-bytes,batch-linger-ms,batch-max-queued}`), **`ClusterGossipAutoConfiguration`** (`SwimGossipEngine` con detector $\Phi$-Accrual, `HashedTimingWheel<String>` $O(1)$ y caché L1 resistente a escaneos `WTinyLfuCache<Vec<u8>>` vía `linda.cluster.gossip.{enabled,node-id,endpoint,zone,suspect-phi,dead-phi,wheel-tick-ms,wheel-slots,wtinylfu-capacity}`), **`ConsensusAndTailScaleAutoConfiguration`** (`RaftNodeEngine` con Pre-Vote §9.6 y `ReadIndex`, `TailLatencyHedger` P95/P99 Dean & Barroso y anillo MPMC `BoundedMpmcRing<Vec<u8>>` vía `linda.cluster.consensus.{enabled,node-id,peers,hedge-max-ratio-bps,hedge-min-delay-ms,hedge-max-delay-ms,ring-capacity}`), **`MultiRegionAndFairnessAutoConfiguration`** (`GeoFederationRouter` con residencia soberana de datos y latencia EWMA, `DeficitRoundRobinScheduler<Vec<u8>>` WFQ/DRR contra *noisy-neighbors* y `SlabObjectPool<Vec<u8>>` con generación anti-ABA vía `linda.cluster.federation.{enabled,local-region,residency-zone,local-url,default-quantum,max-per-tenant-depth,slab-capacity}`), **`WalAndTrafficShapingAutoConfiguration`** (`WalGroupCommitBuffer` con CRC32C Castagnoli, `P2cPeakEwmaBalancer` Power-of-Two-Choices + Peak-EWMA y `HierarchicalTokenBucket` HTB CIR/EIR vía `linda.scale.io.{enabled,wal-max-batch-bytes,wal-max-entries,p2c-decay-alpha-bps,htb-root-ceil-tps,htb-root-burst}`), **`StorageEngineAndAntiEntropyAutoConfiguration`** (`MvccMemTable` LSM-Tree MVCC con punteros de cerca SSTable, `ReplicaMerkleEngine` SHA-256 RFC 6962 de separación de dominios para anti-entropía entre réplicas y `DeadlineBudgetPolicy` de propagación de presupuestos de fecha límite vía `linda.scale.storage.{enabled,memtable-max-bytes,merkle-buckets,default-deadline-ms,reserve-overhead-ms}`), **`ColumnarTelemetryAndDpopAutoConfiguration`** (`DdSketchQuantile` de cuantiles distribuidos fusionables con error relativo acotado, `ContainerBitmap` columnar híbrido estilo Roaring y `DpopVerifier` OAuth 2.0 RFC 9449 vía `linda.scale.analytics.{enabled,ddsketch-alpha-bps,ddsketch-max-bins,dpop-max-clock-skew-secs,dpop-replay-cache-capacity}`), **`VectorAnnBbrAndRebacAutoConfiguration`** (`HnswIndex` de búsqueda vectorial multicapa HNSW + cuantización escalar SQ8, `BbrPacingController` de congestión/pacing BBR y `ZanzibarRebacEngine` de autorización ReBAC con tokens Zookie vía `linda.scale.intelligence.{enabled,hnsw-dimensions,hnsw-m-links,hnsw-ef-search,bbr-initial-rtt-us,rebac-max-depth}`), **`HybridSearchSsiAndErasureAutoConfiguration`** (`Bm25InvertedIndex` + `ReciprocalRankFusion` de búsqueda híbrida léxica/densa, `SsiConflictManager` MVCC Serializable Snapshot Isolation contra *write-skew* y `ReedSolomonCodec` sistemático $(k + m)$ en $\text{GF}(2^8)$ vía `linda.scale.durability.{enabled,bm25-k1,bm25-b,rrf-smoothing-k,ssi-max-active-tx,ec-data-shards,ec-parity-shards}`), **`CdcDedupCalvinAndDpAutoConfiguration`** (`FastCdcChunker` de deduplicación FastCDC Gear-Hash, `CalvinSequencer` de épocas deterministas sin interbloqueos y `PrivacyBudgetAccountant` de privacidad diferencial $(\epsilon, \delta)$ vía `linda.scale.deterministic.{enabled,cdc-min-bytes,cdc-avg-bytes,cdc-max-bytes,calvin-max-epoch-tx,dp-max-epsilon,dp-max-delta}`), **`TapirBanditAndXorFilterAutoConfiguration`** (`TapirCoordinatorEngine` SOSP 2015 de replicación inconsistente en 1-RTT, `ThompsonBetaRouter` Multi-Armed Bandit con olvido exponencial y `XorFilter8` Graf-Lemire ~`9.84 bits/key` vía `linda.scale.tapir.{enabled,fault-tolerance-f,bandit-arms,bandit-decay-bps,latency-sla-ms,xor-seed-keys}`), **`IbltEnvelopeKmsAndPidAutoConfiguration`** (`IbltSketch` Goodrich-Mitzenmacher de reconciliación $O(d)$, `PredictivePidAutoscaler` Anti-Windup PID + Ley de Little y `EnvelopeKmsVault` ChaCha20-Poly1305 opcional con redacción estricta de secretos vía `linda.scale.autonomic.{enabled,iblt-cells,min-replicas,max-replicas,target-utilization,per-replica-concurrency,cooldown-ticks,master-kek-hex}`), **`ArtCuckooAndThresholdQuorumAutoConfiguration`** (`ConcurrentArtIndex` Leis-Kemper-Neumann de prefijos más largos `Node4/16/48/256`, `CuckooFilter` CoNEXT 2014 con borrado $O(1)$ y `ShamirThresholdVault` $(t, n)$ en $\text{GF}(2^8)$ vía `linda.scale.radix.{enabled,cuckoo-capacity,shamir-threshold-t,shamir-shares-n,seed-routes}`), **`EpaxosTDigestAndSieveCacheAutoConfiguration`** (`EpaxosReplicaEngine` SOSP 2013 de consenso igualitario sin líder en 1-RTT + Tarjan SCC, `ConcurrentTDigest` Dunning & Ertl de cuantiles exactos $P_{99.9}$ y `ShardedSieveCache` NSDI 2024 de 16 fragmentos con lecturas `AtomicBool` sin bloqueo vía `linda.scale.egalitarian.{enabled,replica-id,cluster-size,tdigest-compression,sieve-capacity}`), **`MaglevSurfAndSnapshotCutAutoConfiguration`** (`ConcurrentMaglevRouter` Google NSDI 2016 de tabla de permutación prima $O(1)$, `SuccinctRangeFilter` `SuRF` SIGMOD 2018 con cero falsos negativos en rangos y `SnapshotCutCoordinator` Chandy-Lamport TOCS 1985 de cortes consistentes distribuidos vía `linda.scale.dataplane.{enabled,maglev-table-size,maglev-backends,surf-suffix-bits,surf-seed-keys,snapshot-channels}`), **`CraqMonkeyAndS3FifoAutoConfiguration`** (`ChainReplicationTopology` van Renesse & Terrace `CRAQ` de consultas proporcionadas linealizables en 0 saltos, `MonkeyLsmBudgetPlanner` Dayan SIGMOD 2017 de co-ajuste exponencial de memoria Bloom LSM y `ShardedS3FifoCache` Yang SOSP 2023 de 16 fragmentos `Small`/`Main`/`Ghost` vía `linda.scale.storage_tier.{enabled,craq-nodes,lsm-size-ratio,lsm-levels,lsm-memory-bits-per-entry,lsm-merge-policy,s3fifo-capacity}`), **`CorfuMasstreeAndCuckooTableAutoConfiguration`** (`CorfuSharedLogEngine` Balakrishnan NSDI 2012 de log compartido sobre flash distribuido con relleno atómico de huecos, `ConcurrentMasstreeIndex` Mao EuroSys 2012 trie de árboles $B^+$ con rebanadas `u64` de 8 bytes y `ConcurrentCuckooTable` EuroSys 2014 de 16 fragmentos y 4 vías $O(1)$ vía `linda.scale.shared_log.{enabled,corfu-stripes,corfu-replicas,corfu-flash-units,masstree-seed-prefixes,cuckoo-buckets-per-shard}`), **`FasterBwTreeAndThetaKllAutoConfiguration`** (`FasterHybridLogEngine` Microsoft Research SIGMOD 2018 de log híbrido de 3 niveles protegido por épocas, `BwTreeMappingEngine` ICDE 2013 de cadenas de deltas sin cerrojos, `ThetaSketch` DataSketches de álgebra de conjuntos y `KllQuantileSketch` FOCS 2016 de cuantiles óptimos en *streaming* vía `linda.scale.hybrid_log.{enabled,faster-mutable-bytes,faster-readonly-bytes,bwtree-consolidation-threshold,theta-nominal-entries,kll-k}`), **`BatchAopAndPredicateAutoConfiguration`** (`ChunkBatchEngine` de procesamiento por lotes orientado a chunks con cuarentena y reintentos superando a Spring Batch, `PhasedParallelStartupPlanner` de olas paralelas Kahn por fases superando a `SmartLifecycle` y `PredicateDslLimits` del compilador AST sin reflexión ni riesgo RCE `SafePredicateAst` superando a `SpEL` vía `linda.enterprise.runtime.{enabled,batch-chunk-size,batch-max-item-retries,batch-max-skips,predicate-max-tokens,predicate-max-ast-nodes}`), **`StateMachineEipAndBackpressureAutoConfiguration`** (`FsmRuntimeLimits` para máquinas de estados finitos con guardas tipadas `GuardedStateMachine` superando a `Spring StateMachine`, `BoundedCorrelationAggregator` de agregación y resecuenciación EIP en memoria acotada superando a `Spring Integration` y `CreditFlowController` de contrapresión reactiva por créditos con histéresis superando a `Spring WebFlux` / `Project Reactor` vía `linda.enterprise.integration.{enabled,fsm-max-history-entries,eip-max-inflight-groups,eip-max-group-size,stream-buffer-capacity,stream-low-watermark,stream-high-watermark}`), **`AiRagConfigEpochAndSessionAutoConfiguration`** (`SemanticSentenceChunker`, `PromptInjectionFirewall` y `TokenCostBudgetLedger` para pipelines RAG agénticos superando a `Spring AI`, `VersionedConfigLedger` de épocas MVCC con reversión canaria automática superando a `Spring Cloud Config Server` y `BoundedSessionVault` de sesiones distribuidas con rotación anti-fijación superando a `Spring Session` vía `linda.enterprise.ai_session.{enabled,rag-chunk-max-chars,rag-chunk-overlap-chars,tenant-max-tokens,tenant-max-micro-usd,config-max-epochs,session-max-total,session-max-per-principal,session-idle-ttl-secs,session-abs-ttl-secs}`), **`EnterpriseModulithGatewayAutoConfiguration`** (`BoundedContextGraph` + `EventPublicationRegistry` de arquitectura modular verificada y registro transaccional de publicaciones de eventos superando a `Spring Modulith`, `ReactiveGatewayRouter` de pasarela reactiva de rutas, predicados tipados, pesos canarios y filtros de petición/respuesta superando a `Spring Cloud Gateway` y `BitemporalAuditLedger` de auditoría bitemporal de revisiones `valid_time` × `tx_time` superando a `Hibernate Envers` vía `linda.enterprise.modulith_gateway.{enabled,modulith-max-publications,modulith-retry-backoff-ms,modulith-max-attempts,gateway-default-timeout-ms,bitemporal-max-revisions-per-entity}`), **`EnterpriseStreamWorkflowAndAclAutoConfiguration`** (`PartitionedStreamBroker` + `SchemaCompatibilityGate` de flujos particionados Cooperative-Sticky y DLQ superando a `Spring Cloud Stream`, `DurableExecutionJournal` + `TransactionalInboxDeduplicator` de ejecución durable con replay determinista superando a Temporal/Restate, `ObjectAclEngine` de máscaras de bits ACL jerárquicas superando a `Spring Security ACL` y `TransitKeyRing` opcional con enmascaramiento `"****"` de `transit-secret` superando a `Spring Vault Transit` vía `linda.enterprise.stream_workflow_acl.{enabled,default-partitions,max-delivery-attempts,max-journal-steps,inbox-ttl-ms,inbox-capacity,transit-key-name,transit-secret}`), **`EnterpriseSchedulerGraphqlAndOidcAutoConfiguration`** (`FencedTaskLockManager` de cerrojos distribuidos con tokens monotónicos de esgrima superando a `ShedLock` y `Quartz Clustered`, `QueryComplexityFirewall` + `PersistedQueryVault` de cortafuegos anti-DoS GraphQL y APQ superando a `Spring for GraphQL` / `Netflix DGS` y `OidcMultiIssuerVerifier` de federación OIDC multi-emisor con rotación `kid` + RFC 8693 Token Exchange y redacción `"****"` de `oidc-jwk-secret` superando a `Spring Security OAuth2 Resource Server` vía `linda.enterprise.scheduler_graphql_oidc.{enabled,max-task-locks,graphql-max-depth,graphql-max-aliases,graphql-max-cost,graphql-block-introspection,apq-max-entries,oidc-audience,oidc-max-delegation-depth,oidc-issuer,oidc-initial-kid,oidc-jwk-secret}`), **`EnterpriseConfigBusRsocketAndDmnAutoConfiguration`** (`AtomicEpochConfigBus` + `CipherPropertyResolver` de bus MVCC de épocas de configuración con cifrado `{cipher}` vinculado a clave y redacción `"****"` de `cipher-master-secret` superando a `Spring Cloud Config Server` / `Spring Cloud Bus`, `RsocketStreamMultiplexer` + `StompTopicBroker` de multiplexación reactiva `REQUEST_N`/`LEASE` y comodines `*`/`>`/`#` con DLQ superando a `Spring RSocket` y `Spring WebSocket STOMP` y `DmnDecisionTable` de tablas de decisión deterministas `OMG DMN 1.4` FEEL superando a `Drools` / `Camunda DMN` vía `linda.enterprise.config_rsocket_dmn.{enabled,max-retained-epochs,cipher-key-version,cipher-master-secret,rsocket-max-active-streams,rsocket-enforce-lease,stomp-max-inflight-acks,stomp-max-delivery-attempts,dmn-table-id,dmn-hit-policy}`), **`EnterpriseIdentityAmqpAndHateoasAutoConfiguration`** (`LdapSafeQueryBuilder` RFC 4515/4514 + Active Directory `1.2.840.113556.1.4.1941` superando a `Spring LDAP`, `Saml2AssertionVerifier` resistente a `XML Signature Wrapping` con redacción `"****"` de `saml-idp-signing-secret` + `SpnegoTicketValidator` Kerberos/EPA superando a `Spring Security SAML2` y `Spring Security Kerberos`, `AmqpQuorumBroker` de colas Quorum con `x-delivery-count` DLQ y Publisher Confirms superando a `Spring AMQP` y `HalResourceAssembler` de hipermédia `HAL-FORMS` + RFC 8288 `Link` superando a `Spring HATEOAS` vía `linda.enterprise.identity_amqp_hateoas.{enabled,ldap-base-dn,saml-trusted-issuer,saml-expected-audience,saml-acs-url,saml-clock-skew-secs,saml-replay-cache-capacity,saml-idp-signing-secret,spnego-service-principal,spnego-min-kvno,spnego-epa-cbt-hex,amqp-max-unconfirmed,amqp-poison-delivery-limit,hal-base-uri}`), **`EnterpriseSoapFixAndDiscoveryAutoConfiguration`** (`SoapWsSecurityVerifier` Zero-XXE OASIS WS-Security 1.1 `PasswordDigest` + W3C MTOM/XOP acotado con redacción `"****"` de `wsse-shared-secret` superando a `Spring-WS + Apache WSS4J`, `FixSessionEngine` + `Iso20022SettlementValidator` `FIX 4.4 / FIXT 1.1` + `ISO 20022 pacs.008` `IBAN` Mod-97 y `LEI` ISO 17442 superando a `QuickFIX/J` y `Prowide ISO 20022` y `LocalityAwareDiscoveryRegistry` de enrutamiento consciente de zona con umbral de autoprotección anti-partición superando a `Spring Cloud Netflix Eureka` / `Spring Cloud Consul` vía `linda.enterprise.soap_fix_discovery.{enabled,wsse-clock-skew-secs,wsse-nonce-capacity,wsse-mtom-max-part-bytes,wsse-mtom-max-total-bytes,wsse-max-xml-depth,wsse-shared-secret,fix-sender-comp-id,fix-target-comp-id,fix-heartbeat-secs,discovery-lease-ttl-ms,discovery-panic-threshold-bps,discovery-consecutive-5xx-threshold}`), **`EnterpriseIotEdiAndPqcAutoConfiguration`** (`Mqtt5SharedSubscriptionBroker` + `CoapExchangeDeduplicator` + `OpcUaMonitoredItemFilter` de mensajería industrial `MQTT v5.0` `$share`, `CoAP` RFC 7252/7959 `Block1` y `OPC UA` IEC 62541 Deadband superando a `Spring Integration MQTT` / `Eclipse Californium` / `Eclipse Milo`, `SmartOnFhirScopeAuthorizer` de aislamiento anti-BOLA `HL7 FHIR R4` + `HL7 v2 MLLP` + `ASC X12` / `UN/EDIFACT` superando a `HAPI FHIR` / `Apache Camel EDI` y `CryptoAgilityPolicyGate` + `DualPqcSignatureVerifier` de criptografía post-cuántica híbrida `NIST FIPS 203 ML-KEM-768` / `FIPS 204 ML-DSA-65` con redacción `"****"` de `pqc-signing-pepper` superando a `BouncyCastle PQC` vía `linda.enterprise.iot_edi_pqc.{enabled,mqtt-max-topic-aliases,mqtt-max-inflight-qos2,coap-max-inflight-exchanges,coap-max-assembled-bytes,opcua-deadband-bps,fhir-smart-scopes,fhir-patient-compartment,pqc-require-hybrid,pqc-max-key-age-days,pqc-default-suite,pqc-signing-pepper}`), **`EnterprisePaymentsAttestationAndGridAutoConfiguration`** (`Iso8583BitmapMessageCodec` + `DukptCounterGuard` + `Diameter3gppRoRfSessionEngine` de adquirencia financiera `ISO 8583` de 128 bits con enmascaramiento PAN PCI-DSS v4.0, contadores monotónicos `ANSI X9.24-3 DUKPT` y tarificación telecom `3GPP TS 32.299 Diameter Ro/Rf OCS` superando a `jPOS` y `Mobicents jDiameter`, `TeeAttestationQuoteVerifier` + `SelectiveDisclosureSdJwtBbsEngine` de atestación confidencial `IETF RFC 9334 RATS` (`AMD SEV-SNP` / `Intel TDX`) y divulgación selectiva `SD-JWT / BBS+` superando a `Spring Confidential Computing` / `Keycloak OID4VC` y `Ocpp201SmartChargingController` + `Iec61850GooseProtectionRelay` de carga inteligente `OCPP 2.0.1 / ISO 15118-20 V2G` y protección eléctrica `IEC 61850 GOOSE` con redacción `"****"` de `ocmf-meter-secret` e `iec62351-goose-secret` superando a `SteVe OCPP` vía `linda.enterprise.payments_attestation_grid.{enabled,iso8583-mask-pan,dukpt-max-counter,dukpt-max-iksns,diameter-max-slice-units,tee-min-tcb-svn,tee-max-quote-age-secs,tee-trusted-measurements,sd-jwt-decoy-count,ocpp-feeder-max-deci-amps,ocmf-meter-secret,iec62351-goose-secret}`), **`EnterpriseAvionicsSupplyChainAndOranAutoConfiguration`** (`AutosarSecOcCanFdVerifier`, `SomeIpServiceDiscoveryEngine` y `CcsdsSpacePacketTelemetryEngine` para telemetría automotriz/aeroespacial superando a `AUTOSAR` y `NASA cFS / Yamcs`, `RekorMerkleInclusionVerifier`, `InTotoSlsaProvenanceGate` y `Rfc3161QualifiedTimestampVerifier` con enmascaramiento de secretos `secoc-ecu-secret` y `qtsa-signing-secret` superando a `Sigstore Java`, y `Ieee1588PtpBoundaryServo`, `PfcpN4UpfSessionEngine` y `OranE2SmKpmIndicationGuard` superando a `ONOS / O-RAN SC` vía `linda.enterprise.avionics_supplychain_oran.{enabled,secoc-truncated-mac-bits,secoc-ecu-secret,someip-offer-ttl-secs,ccsds-allowed-apids,slsa-trusted-builders,fulcio-oidc-issuer,fulcio-workflow-prefix,qtsa-allowed-policy-oids,qtsa-max-skew-secs,qtsa-signing-secret,ptp-max-phase-error-ns,oran-ric-conflict-window-ms}`), **`EnterpriseRoboticsHftAndMpcPrivacyAutoConfiguration`** (`DdsRtpsDomainRouter` y `DdsSecurityGovernanceGate` para robótica autónoma `OMG DDS-RTPS v2.5` y `ROS 2 Jazzy/Kilted` con enmascaramiento `"****"` de `dds-permissions-secret` superando a `Fast-DDS / CycloneDDS Java`, `SbeWireCodec`, `Itch50Ouch50Parser` y `PriceTimeLimitOrderBook` para microestructura HFT de ultra-baja latencia sin pausas GC superando a `Aeron / Agrona / Chronicle` y `OprfPsiCohortGuard` con enmascaramiento `"****"` de `psi-oprf-secret`, `MultiServerXorPirEngine` y `AdditiveBeaverMpcEngine` para analítica confidencial `RFC 9497 OPRF PSI` / `PIR` / `Beaver MPC` vía `linda.enterprise.robotics_hft_mpc.{enabled,dds-domain-id,dds-allowed-topic-prefixes,dds-permissions-secret,sbe-schema-id,sbe-min-version,lob-symbol,lob-stp-enabled,psi-min-k-anonymity,psi-oprf-secret,pir-row-count,pir-payload-bytes,mpc-modulus-q}`), **`EnterpriseDicomBuildingAndExperimentAutoConfiguration`** (`DicomExplicitVrCodec`, `HipaaSafeHarborDeIdentifier` con enmascaramiento `"****"` de `dicom-uid-hmac-secret` y `DicomWebStowWadoMultipartEngine` para radiología PACS `NEMA DICOM PS3.5/PS3.10/PS3.15` superando a `PixelMed / dcm4che`, `BacnetIpPriorityArrayEngine`, `MatterFabricAclAndWindowGuard` con enmascaramiento `"****"` de `matter-noc-signing-secret` y `KnxNetIpGroupTelegramCodec` para automatización de edificios `ASHRAE 135 BACnet/IP` + `CSA Matter 1.3` + `KNXnet/IP` superando a `BACnet4J`, y `OpenFeatureContextEvaluator` + `SrmAndCupedExperimentAnalyzer` para experimentación causal `CNCF OpenFeature` + `CUPED` + `mSPRT` vía `linda.enterprise.dicom_building_experiment.{enabled,dicom-uid-hmac-secret,dicom-date-shift-days,dicomweb-boundary,matter-fabric-id,matter-noc-signing-secret,openfeature-layer-id,srm-critical-milli-chi2,msprt-tau-sq-bps}`), **`EnterpriseIndustrialWalletAndAviationAutoConfiguration`** (`EtherCatLrWDatagramCodec`, `ProfinetRtIocrWatchdog` e `Ieee8021QbvTsnTasSchedule` para buses de campo industriales deterministas `IEC 61158 EtherCAT` + `PROFINET IO RT` + `IEEE 802.1Qbv TSN` superando a `Eclipse Milo / Apache PLC4X`, `DidKeyAndWebResolver`, `BitstringStatusListRevocationRegistry` y `Oid4VpPresentationVerifier` con enmascaramiento `"****"` de `oid4vp-signing-secret` para carteras soberanas `eIDAS 2.0 EUDI Wallet` (`W3C DID Core` + `Bitstring Status List` + `OpenID4VP`) superando a `Walt.id / Keycloak OID4VCI`, e `IataOneOrderAndTypeBEngine` + `ItuR1371AisNmeaCodec` para aviación `IATA NDC / ONE Order` y telemetría marítima `ITU-R M.1371 AIS` vía `linda.enterprise.industrial_wallet_aviation.{enabled,tsn-cycle-ns,tsn-guard-band-ns,profinet-watchdog-factor,oid4vp-verifier-client-id,oid4vp-signing-secret,iata-airline-code}`), **`EnterpriseMediaProvenanceBroadcastAndJmapAutoConfiguration`** (`JumbfSuperBoxCodec` + `C2paClaimManifestVerifier` con enmascaramiento `"****"` de `c2pa-signing-secret` para procedencia multimedia autenticada `C2PA v2.1` + `ISO/IEC 19566-5 JUMBF` + divulgación `EU AI Act Art. 50` superando a `Adobe c2pa-java`, `Smpte211021VrxBufferModel`, `Scte35SpliceInfoSectionCodec` y `RistMainProfileArqBuffer` para producción IP de ultra-baja latencia `SMPTE ST 2110-20/21` + inserción publicitaria `ANSI/SCTE 35` + `RIST` superando a `AWS Elemental / GStreamer Java`, y `Rfc8620JmapDeltaSyncEngine` + `Rfc5545ICalRruleAndFreeBusyEngine` + `Rfc5228SieveMailFilterVm` para groupware empresarial `IETF RFC 8620 JMAP` + `RFC 5545 CalDAV` + `RFC 5228 Sieve` superando a `Apache James JMAP` vía `linda.enterprise.media_broadcast_jmap.{enabled,c2pa-claim-generator,c2pa-signing-secret,st2110-vrx-full-packets,st2110-drain-interval-ns,rist-arq-window-packets,jmap-max-changes-history,sieve-max-redirects}`), **`EnterpriseTelco5gSpatialAndZkLedgerAutoConfiguration`** (`Sba5gSliceAdmissionEngine` + `Nas5gsSecurityAndSuciGuard` con enmascaramiento `"****"` de `nas-5gs-integrity-secret` + `CamaraQodSessionGovernor` para núcleo 5G SA `3GPP TS 23.501 / TS 29.500 SBA` (`S-NSSAI`) + `TS 24.501 NAS-5GS` (`COUNT` + privacidad `SUCI`) + `GSMA CAMARA QoD` superando a `Open5GS / Free5GC / Mobicents`, `WkbAndGeoJsonSpatialCodec`, `HilbertSpatialGeofenceIndex` e `Iso11783IsobusAgriculturalEngine` para geometría binaria `OGC WKB`, `RFC 7946 GeoJSON` con regla de la mano derecha, geocercas espaciales por curva de Hilbert de orden 16 y telemetría agrícola `ISO 11783 ISOBUS` superando a `GeoTools / JTS / Hibernate Spatial`, y `PedersenCommitmentEngine` + `FiatShamirRangeProof16Engine` + `ConfidentialNullifierAndTravelRuleLedger` para compromisos homomórficos de Pedersen, pruebas de rango de conocimiento cero `OR`-Sigma de 16 bits, prevención de doble gasto por nulificadores y cumplimiento `FATF IVMS101` superando a `Hyperledger Besu / Corda / BouncyCastle ZKP` vía `linda.enterprise.telco_spatial_zk.{enabled,sba-plmn-id,nas-5gs-max-count-drift,nas-5gs-integrity-secret,camara-max-qod-gbr-kbps,spatial-enforce-rfc7946-rhr,zk-travel-rule-threshold-cents}`), **`EnterpriseLakehouseRegtechAndMlsPrivacyAutoConfiguration`** (`ArrowIpcStreamFramer` + `IcebergV2SnapshotEngine` para tramas IPC `ARROW1` alineadas a 64 bytes, filtros Bloom por bloques de 256 bits de Parquet y instantáneas transaccionales `Apache Iceberg v2` Merge-on-Read superando a `Apache Arrow/Iceberg Java`, `XbrlCalculationLinkbaseVerifier` + `FrtbSaccrRiskEngine` + `EmirRefitRegulatoryValidator` para taxonomías `XBRL 2.1` exactas `i128`, riesgo regulatorio `Basilea III/IV FRTB` `97.5% Expected Shortfall` + `SA-CCR` `1.4x EAD` y validación `EMIR Refit LEI/UTI` superando a `Arelle / OpenGamma Strata`, y `MlsTreeKemGroupEngine` + `ObliviousHttpAndPrivacyPassGate` para mensajería grupal encriptada `IETF RFC 9420 MLS TreeKEM`, retransmisión `RFC 9458 Oblivious HTTP` y tokens anónimos `RFC 9576 Privacy Pass` superando a `BouncyCastle / Netty HTTP` vía `linda.enterprise.lakehouse_regtech_mls.{enabled,arrow-alignment-bytes,iceberg-table-ident,xbrl-tolerance-minor,emir-reporting-lei,mls-leaf-capacity,ohttp-key-id,ohttp-relay-shared-secret}`), **`EnterpriseBgpRpkiCxlRdmaAndDoraOscalAutoConfiguration`** (`Bgp4BestPathAndFlapDampener` + `RpkiRovPrefixTable` + `IpfixRfc7011FlowCodec` para selección de mejor ruta `BGP-4 RFC 4271`, validación criptográfica de origen de ruta `RPKI ROV RFC 6811` y telemetría de flujos `IPFIX RFC 7011` superando a `OpenDaylight BGPCEP`, `RoceV2QueuePairEngine` + `NvmeOverFabricsTcpFramer` + `Cxl3TieredMemoryPlanner` para pares de colas `RoCEv2 UDP/4791`, cápsulas `NVMe-oF/TCP TP8000` con `CRC-32C` y memoria escalonada `CXL 3.0` `DDR5 Tier-0 / Fabric Tier-1` superando a `DiSNI / SPDK Java`, y `DoraAndNis2IncidentEngine` + `NistOscal112AssessmentVerifier` + `CvssV40VectorScorer` para plazos regulatorios `UE DORA (4h/72h/30d)` & `NIS2 (24h/72h/30d)`, verificación `NIST OSCAL 1.1.2` y puntuación `FIRST CVSS v4.0` vía `linda.enterprise.netsec_cxl_dora.{enabled,local-bgp-asn,cxl-ddr5-tier0-max-pages,dora-affected-clients-threshold,oscal-signing-secret}`), **`EnterpriseQuicHttp3OpenLineageAndRtcmGnssAutoConfiguration`** (`QuicFlowControlWindowTuner` + `QpackDynamicTableCodec` + `Http3WebTransportSessionEngine` para control de flujo `QUIC RFC 9000` BDP, compresión de cabeceras `QPACK RFC 9204` y sesiones `HTTP/3 WebTransport RFC 9297` sin bloqueo HOL superando a `Netty Incubator QUIC`, `OpenLineageRunEventBuilder` + `OdcsV3DataContractGate` + `WriteAuditPublishCircuitBreaker` para linaje de datos `LF AI OpenLineage v2`, contratos `ODCS v3.0` y promoción `Write-Audit-Publish (WAP)` superando a `Marquez / Soda Core`, y `Rtcm3TransportFramer` + `NtripV2CasterRouter` con enmascaramiento `"****"` de `ntrip-caster-secret` + `GnssRaimAndDeadReckoningEngine` para tramas diferenciales `RTCM 10403.3` `CRC-24Q`, enrutamiento `NTRIP v2` y exclusión de fallos satelitales `RAIM` + navegación a estima `DR` vía `linda.enterprise.quic_lineage_gnss.{enabled,quic-max-udp-payload,qpack-max-table-capacity,wap-max-null-rate-bps,ntrip-caster-secret}`), **`EnterpriseWebRtcRedfishBmcAndSecsGemFabAutoConfiguration`** (`StunTurnIceSessionEngine` con enmascaramiento `"****"` de `turn-lt-cred-secret` + `SrtpReplayAndRocGuard` + `WebRtcDcepDataChannelFramer` para travesía NAT `IETF RFC 8445 ICE` / `RFC 5389 STUN` / `RFC 8656 TURN`, antirrepetición `RFC 3711 SRTP` y canales de datos `RFC 8832 DCEP` superando a `Kurento / Jitsi Videobridge`, `RedfishBmcTelemetryVerifier` + `Spdm13DeviceAttestationGate` + `IpmiRmcpPlusAndCduCoolingPlanner` con enmascaramiento `"****"` de `ipmi-rmcp-sik-secret` para telemetría bare-metal `DMTF Redfish`, atestación criptográfica `SPDM v1.3` y refrigeración líquida `CDU PUE` superando a `OpenBMC Java / IPMI4J`, y `HsmsSecsIiMessageFramer` + `Gem300EquipmentStateMachine` + `WesternElectricWaferSpcEngine` para automatización de salas blancas de obleas de 300mm `SEMI E37 HSMS / E5 SECS-II / E30 GEM` y control estadístico `SPC` vía `linda.enterprise.webrtc_bmc_fab.{enabled,ice-controlling,turn-lt-cred-secret,spdm-min-version-major,spdm-min-version-minor,ipmi-rmcp-sik-secret,cdu-max-outlet-milli-c,spc-target-cd-pm,spc-sigma-cd-pm}`), **`EnterpriseScadaDnp3GenomicsAndDnssecDaneAutoConfiguration`** (`Dnp3DataLinkAndSboSav5Engine` con enmascaramiento `"****"` de `dnp3-sav5-update-key-secret` + `ModbusTcpFirewallAndCoilGuard` + `C37118SynchrophasorPmuGuard` para subestaciones eléctricas `IEEE 1815 DNP3` (`0x0564` + `Select-Before-Operate` + `SAv5`), cortafuegos `Modbus TCP` y relés sincrofasoriales `IEEE C37.118.2 PMU ROCOF` superando a `Automatak OpenDNP3 Java / Jamod / OpenPDC`, `SamCigarAndPhredAlignmentScorer` + `VcfVariantAndHardyWeinbergEngine` + `CrisprCas9OffTargetSafetyGate` para genómica clínica `SAM CIGAR / Phred+33`, filtrado poblacional `VCF v4.3 / Hardy-Weinberg` y seguridad `CRISPR-Cas9` superando a `Broad HTSJDK / GATK`, y `Rfc1035DnsWireAndDnssecChainVerifier` + `Rfc6698DaneTlsaAndDohRfc8484Gate` + `Rfc6962CertificateTransparencyLogVerifier` para resolución autoritativa `DNSSEC RFC 4034`, anclaje `DANE TLSA RFC 6698`, `DoH RFC 8484` y quórum `Certificate Transparency RFC 6962` vía `linda.enterprise.scada_genomics_dnssec.{enabled,dnp3-sbo-timeout-ms,dnp3-sav5-update-key-secret,modbus-allow-write-coils,pmu-nominal-freq-mhz,pmu-max-abs-rocof-mhz-per-sec,genomics-min-mapq,genomics-hwe-max-milli-chi2,dnssec-trust-anchor-key-tag,ct-min-scts,ct-min-distinct-operators}`), **`EnterpriseRailEtcsQuantumQkdAndOpticalOtnAutoConfiguration`** (`EurobaliseTelegramScramblingGuard` + `EtcsEuroradioSubset037SafetyLayer` con enmascaramiento `"****"` de `euroradio-kmc-mac-secret` + `CbtcSafeBrakingAndVitalInterlockingEngine` para señalización ferroviaria de alta velocidad `UNISIG SUBSET-026/036/037 ERTMS/ETCS Nivel 2/3` y enclavamientos vitales `IEEE 1474.1 CBTC` `CENELEC EN 50128 SIL-4`, `SurfaceCodeSyndromeAndLogicalErrorGuard` + `Bb84QkdSiftingAndQberPrivacyAmplifier` con enmascaramiento `"****"` de `qkd-etsi014-kme-secret` + `OpenQasm3TimingAndDecoherenceVerifier` para corrección cuántica de errores `Surface Code`, distribución cuántica de claves `ETSI GS QKD 014 BB84` y presupuestos de coherencia `OpenQASM 3.0`, e `ItuG709Otu4FrameAndBip8FecMonitor` + `ItuG6941FlexGridSpectrumAndOsnrPlanner` + `SyncEEsmcG8264ClockSelector` para transporte óptico submarino `ITU-T G.709 OTU4`, espectro flexible `G.694.1 DWDM` y sincronización `G.8264 SyncE` vía `linda.enterprise.rail_quantum_otn.{enabled,euroradio-kmc-mac-secret,qkd-etsi014-kme-secret,cbtc-eb-decel-mm-s2,surface-code-distance,qkd-max-qber-bps,openqasm3-t2-budget-ns,dwdm-min-osnr-centi-db}`), **`EnterpriseNuclearEpicsSeismicShmsAndLorawanUwbAutoConfiguration`** (`Iec61513TwoOutOfFourReactorTripVoter`, `EpicsPvAccessWireGuard`, `Icrp103AlaraDosimetrySievertLedger`, `SeismicPWaveStaLtaAndPgaIntensityEngine`, `BridgeModalFrequencyDegradationTracker`, `NoaaDartBprTsunamiWaveletDetector`, `LorawanTs001FrameMicAndAdrEngine`, `FiraIeee802154zUwbStsRangingGuard` e `Iso7816SmartcardApduSecureChannel` vía `linda.enterprise.nuclear_seismic_uwb.{enabled,rps-max-flux-deci-pct,rps-max-core-exit-temp-deci-c,icrp103-annual-limit-usv,obe-pga-milli-g,sse-pga-milli-g,dart-tsunami-threshold-mm,uwb-min-sts-fom-pct,uwb-max-unlock-distance-mm}`), **`EnterpriseAviationAdsbMedicalIec60601AndUdsDoipAutoConfiguration`** (`ModeS1090EsAdsbCrc24ParityAndCprGuard`, `TcasIiResolutionAdvisoryTauEngine`, `RvsmFlightLevelAltimetryAndWakeTurbulenceGuard`, `Iec60601DrugLibraryDoseErrorReductionGuard`, `LungProtectiveMechanicalVentilatorGuard`, `ClosedLoopInsulinAidIobHypoglycemiaGuard`, `DoipIso13400HeaderAndRoutingActivationCodec`, `UdsIso14229SecurityAccessAndFlashSessionEngine` con enmascaramiento `"****"` de `uds-security-secret` y `AsamXcp15CalibrationMemoryFirewallAndDaqGuard` vía `linda.enterprise.aviation_medical_uds.{enabled,uds-security-secret,adsb-min-nic,tcas-ra-tau-secs,rvsm-max-ase-ft,ders-hard-max-ng-kg-min,aid-target-glucose-mg-dl,xcp-max-daq-bytes-per-s}`) y **`MtlsTrustAutoConfiguration`** (`MtlsTrustVerifier` vía `linda.security.mtls.{enabled,trust-domain,allowed-workloads,require-cert-bound-jwt}`).
- El informe se llena solo: nada lo poda, y vive mientras viva el contexto.
- No hay jerarquía de condiciones (`@ConditionalOnXxx` compuestas) ni orden
  garantizado entre auto-configuraciones más allá del orden en que las apliques.
- Las condiciones de perfil y de propiedad leen la **foto** del entorno del
  arranque; cambiar una propiedad después no reevalúa nada.
- `/actuator/conditions` puede revelar rutas y nombres de beans internos:
  protégelo como el resto del actuator.
