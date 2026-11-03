//! Incremental Clean Architecture vertical-slice generator (`cargo linda generate`).
//!
//! Generates pure Domain entities, Application Use Cases, Presentation REST
//! controllers, and dialect-aware SQL migrations without overwriting user files.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FieldSpec {
    pub name: String,
    pub rust_type: String,
}

pub(super) fn generate_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    match arguments.first().map(String::as_str) {
        Some("slice" | "entity") => generate_vertical_slice(&arguments[1..]),
        Some("sdk" | "client") => super::sdk_gen::generate_sdk(&arguments[1..]),
        Some("infra" | "compose") => super::infra_gen::generate_infra(&arguments[1..]),
        Some("openapi" | "oas") => super::openapi_gen::generate_openapi(&arguments[1..]),
        Some("dbeaver") => super::openapi_gen::generate_dbeaver(&arguments[1..]),
        Some("ci" | "pipeline") => super::ci_gen::generate_ci(&arguments[1..]),
        Some("ffi" | "abi") => super::ffi_gen::generate_ffi(&arguments[1..]),
        Some("grpc" | "proto" | "protobuf") => super::proto_gen::generate_grpc(&arguments[1..]),
        Some("loadtest" | "bench" | "k6") => super::bench_gen::generate_loadtest(&arguments[1..]),
        Some("k8s" | "kubernetes" | "openshift") => {
            super::k8s_gen::generate_k8s(&arguments[1..])
        }
        Some("observability" | "monitoring" | "grafana") => {
            super::obs_gen::generate_observability(&arguments[1..])
        }
        Some("sbom" | "cyclonedx" | "provenance") => {
            super::sbom_gen::generate_sbom(&arguments[1..])
        }
        Some("winget" | "msix" | "installer") => {
            super::winget_gen::generate_winget(&arguments[1..])
        }
        Some("graphql" | "gql" | "async-graphql") => {
            super::graphql_gen::generate_graphql(&arguments[1..])
        }
        Some("asyncapi" | "event-catalog" | "eda") => {
            super::asyncapi_gen::generate_asyncapi(&arguments[1..])
        }
        Some("terraform" | "tf" | "opentofu" | "iac") => {
            super::terraform_gen::generate_terraform(&arguments[1..])
        }
        Some("helm" | "chart" | "helm-chart") => super::helm_gen::generate_helm(&arguments[1..]),
        Some("keda" | "autoscaler" | "scaledobject") => {
            super::keda_gen::generate_keda(&arguments[1..])
        }
        Some("rollout" | "canary" | "argo-rollouts") => {
            super::rollout_gen::generate_rollout(&arguments[1..])
        }
        Some("mesh" | "istio" | "service-mesh") => {
            super::mesh_gen::generate_mesh(&arguments[1..])
        }
        Some("cilium" | "ebpf" | "tetragon") => {
            super::cilium_gen::generate_cilium(&arguments[1..])
        }
        Some("backup" | "pitr" | "litestream" | "wal-g") => {
            super::pitr_gen::generate_pitr(&arguments[1..])
        }
        Some("chaos" | "chaos-mesh" | "litmus" | "gameday") => {
            super::chaos_gen::generate_chaos(&arguments[1..])
        }
        Some("wasm-plugin" | "wasm" | "wasi" | "envoy-wasm") => {
            super::wasm_plugin_gen::generate_wasm_plugin(&arguments[1..])
        }
        Some("otel-collector" | "otelcol" | "telemetry-pipeline" | "otel-gateway") => {
            super::otelcol_gen::generate_otel_collector(&arguments[1..])
        }
        Some("gateway" | "api-gateway" | "kong" | "envoy-gateway") => {
            super::gateway_gen::generate_gateway(&arguments[1..])
        }
        Some("gitops" | "argocd" | "flux" | "fluxcd") => {
            super::argocd_gitops_gen::generate_gitops(&arguments[1..])
        }
        Some("runtime-sec" | "falco" | "seccomp" | "asr-guard") => {
            super::falco_tetragon_gen::generate_runtime_sec(&arguments[1..])
        }
        Some("policy-as-code" | "kyverno" | "opa" | "gatekeeper") => {
            super::kyverno_opa_gen::generate_policy_as_code(&arguments[1..])
        }
        Some("zero-trust-id" | "spiffe" | "spire" | "svid") => {
            super::spiffe_spire_gen::generate_spiffe_spire(&arguments[1..])
        }
        Some("dataplane" | "envoy-xds" | "xdp" | "maglev-lb") => {
            super::envoy_xdp_dataplane_gen::generate_dataplane(&arguments[1..])
        }
        Some("node-autoscaler" | "karpenter" | "vpa" | "spot-consolidation") => {
            super::karpenter_vpa_gen::generate_node_autoscaler(&arguments[1..])
        }
        Some("oci-distribution" | "dragonfly" | "nydus" | "stargz") => {
            super::dragonfly_p2p_oci_gen::generate_oci_distribution(&arguments[1..])
        }
        Some("cell-architecture" | "cell-router" | "shuffle-sharding" | "blast-radius") => {
            super::cell_shuffle_shard_gen::generate_cell_architecture(&arguments[1..])
        }
        Some("spring-migrator" | "spring-to-linda" | "modulith") => {
            super::spring_migrator_gen::generate_spring_migrator(&arguments[1..])
        }
        Some("contract-tests" | "cdc-contracts" | "pact-verifier") => {
            super::contract_verifier_gen::generate_contract_tests(&arguments[1..])
        }
        Some("ai-gateway" | "spring-ai" | "rag-gateway") => {
            super::ai_gateway_gen::generate_ai_gateway(&arguments[1..])
        }
        Some("bitemporal-audit" | "bitemporal" | "envers-migrator" | "temporal-ledger") => {
            super::bitemporal_audit_gen::generate_bitemporal_audit(&arguments[1..])
        }
        Some("durable-workflow" | "stream-acl-workflow" | "temporal-workflow" | "restate") => {
            super::durable_workflow_gen::generate_durable_workflow(&arguments[1..])
        }
        Some("shedlock-federation" | "fenced-scheduler" | "oidc-graphql-wfp") => {
            super::shedlock_federation_gen::generate_shedlock_federation(&arguments[1..])
        }
        Some("config-rsocket-dmn" | "cipher-config-bus" | "dmn-rsocket-stomp") => {
            super::config_rsocket_dmn_gen::generate_config_rsocket_dmn(&arguments[1..])
        }
        Some("identity-amqp-hal" | "ldap-saml-spnego" | "amqp-quorum-hateoas") => {
            super::identity_amqp_hal_gen::generate_identity_amqp_hal(&arguments[1..])
        }
        Some("soap-fix-discovery" | "ws-security-mtom" | "fix-iso20022") => {
            super::soap_fix_discovery_gen::generate_soap_fix_discovery(&arguments[1..])
        }
        Some("iot-edi-pqc" | "mqtt5-coap-opcua" | "fhir-x12-pqc") => {
            super::iot_edi_pqc_gen::generate_iot_edi_pqc(&arguments[1..])
        }
        Some("payments-attestation-grid" | "iso8583-diameter-3gpp" | "tee-zkp-ocpp-grid") => {
            super::payments_attestation_grid_gen::generate_payments_attestation_grid(&arguments[1..])
        }
        Some(
            "avionics-supplychain-oran"
            | "canfd-someip-ccsds"
            | "sigstore-slsa-oran-ptp",
        ) => super::avionics_supplychain_oran_gen::generate_avionics_supplychain_oran(
            &arguments[1..],
        ),
        Some("robotics-hft-mpc" | "ros2-dds-rtps" | "sbe-itch-ouch-lob" | "psi-pir-mpc") => {
            super::robotics_hft_mpc_gen::generate_robotics_hft_mpc(&arguments[1..])
        }
        Some(
            "dicom-building-experiment"
            | "dicom-pacs-hipaa"
            | "bacnet-matter-knx"
            | "openfeature-cuped-sprt",
        ) => super::dicom_building_experiment_gen::generate_dicom_building_experiment(
            &arguments[1..],
        ),
        Some(
            "industrial-wallet-aviation"
            | "ethercat-profinet-tsn"
            | "did-vc-oid4vp-wallet"
            | "iata-ndc-ais-maritime",
        ) => super::industrial_wallet_aviation_gen::generate_industrial_wallet_aviation(
            &arguments[1..],
        ),
        Some(
            "media-broadcast-jmap"
            | "c2pa-jumbf-provenance"
            | "smpte2110-scte35-rist"
            | "jmap-caldav-sieve",
        ) => super::media_broadcast_jmap_gen::generate_media_broadcast_jmap(&arguments[1..]),
        Some(
            "telco-spatial-zk"
            | "5gsa-sba-camara-slicing"
            | "wkb-hilbert-isobus"
            | "zk-pedersen-confidential",
        ) => super::telco_spatial_zk_gen::generate_telco_spatial_zk(&arguments[1..]),
        Some(
            "lakehouse-regtech-mls"
            | "arrow-parquet-iceberg"
            | "xbrl-frtb-emir"
            | "mls-ohttp-privacypass",
        ) => super::lakehouse_regtech_mls_gen::generate_lakehouse_regtech_mls(&arguments[1..]),
        Some(
            "netsec-cxl-dora"
            | "bgp-rpki-ipfix"
            | "rocev2-nvmeof-cxl3"
            | "dora-nis2-oscal-cvss4",
        ) => super::netsec_cxl_dora_gen::generate_netsec_cxl_dora(&arguments[1..]),
        Some(
            "quic-lineage-gnss"
            | "quic-http3-webtransport"
            | "openlineage-odcs-wap"
            | "rtcm3-raim-gnss",
        ) => super::quic_lineage_gnss_gen::generate_quic_lineage_gnss(&arguments[1..]),
        Some(
            "webrtc-bmc-fab"
            | "webrtc-ice-turn-srtp"
            | "redfish-spdm-cdu"
            | "secs-gem-hsms-fab",
        ) => super::webrtc_bmc_fab_gen::generate_webrtc_bmc_fab(&arguments[1..]),
        Some(
            "scada-genomics-dnssec"
            | "dnp3-modbus-c37118-pmu"
            | "genomics-vcf-crispr"
            | "dnssec-dane-ct",
        ) => super::scada_genomics_dnssec_gen::generate_scada_genomics_dnssec(&arguments[1..]),
        Some(
            "rail-quantum-otn"
            | "rail-etcs-cbtc"
            | "quantum-qkd-qec"
            | "optical-otn-dwdm",
        ) => super::rail_quantum_otn_gen::generate_rail_quantum_otn(&arguments[1..]),
        Some(
            "nuclear-seismic-uwb"
            | "nuclear-epics-rps"
            | "seismic-shms-tsunami"
            | "lorawan-uwb-apdu",
        ) => super::nuclear_seismic_uwb_gen::generate_nuclear_seismic_uwb(&arguments[1..]),
        Some(
            "aviation-medical-uds"
            | "adsb-tcas-rvsm"
            | "medical-iec60601-aid"
            | "uds-doip-xcp",
        ) => super::aviation_medical_uds_gen::generate_aviation_medical_uds(&arguments[1..]),
        Some(
            "space-subsea-logistics"
            | "dtn-bpv7-conjunction"
            | "subsea-bop-pipeline"
            | "gs1-vda5050-coldchain",
        ) => super::space_subsea_logistics_gen::generate_space_subsea_logistics(&arguments[1..]),
        Some(
            "security-scale-audit"
            | "pentest-waf-redteam"
            | "multicore-scalability-bench"
            | "noisy-neighbor-ddos",
        ) => super::security_scale_audit_gen::generate_security_scale_audit(&arguments[1..]),
        Some(
            "bft-sandbox-chaos"
            | "hotstuff-bft"
            | "seccomp-landlock-wasi"
            | "zipf-jepsen-chaos",
        ) => super::bft_sandbox_chaos_gen::generate_bft_sandbox_chaos(&arguments[1..]),
        Some(
            "fuzz-torture"
            | "differential-fuzz"
            | "metamorphic-oracle"
            | "win10-pageheap",
        ) => super::fuzz_metamorphic_torture_gen::generate_fuzz_torture(&arguments[1..]),
        Some(
            "resilience-torture"
            | "chaos-torture"
            | "xa-recovery"
            | "win10-ttd-replay",
        ) => super::resilience_gen::generate_resilience_torture(&arguments[1..]),
        Some("--help" | "-h") | None => {
            println!(
                "Usage:\n\
                 \x20 cargo linda generate slice <PascalName> [--fields field:Type,...] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate sdk [--target typescript|javascript|csharp|fsharp|python|java|kotlin|scala|groovy|ada|fortran|cobol|matlab|tcl|swift|dart|ruby|elixir|erlang|clojure|racket|nim|crystal|dlang|vlang|haskell|ocaml|lua|r|julia|perl|powershell|php|cpp|go|zig|rust|c|shell|all] [--base-url <url>] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate infra [--db sqlite|postgres|mysql|mariadb|mssql|oracle] [--port 8080] [--no-otel] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate openapi [--server <url>] [--out <file>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate dbeaver [--db sqlite|postgres|mysql|mariadb|mssql|oracle] [--db-url <url>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate ci [--provider github|azure-devops|gitlab|all] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate ffi [--name <lib_name>] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate grpc [--package <pkg.v1>] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate loadtest [--url <base_url>] [--vus 20] [--duration 30s] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate k8s [--name <app>] [--namespace default] [--image <img:tag>] [--port 8080] [--replicas 2] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate observability [--name <app>] [--port 8080] [--slo-bps 9990] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate sbom [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate winget [--publisher <PascalName>] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate graphql [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate asyncapi [--service <slug>] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate terraform [--provider aws|azure|gcp] [--min-replicas 2] [--max-replicas 16] [--shards 4] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate helm [--name <app>] [--namespace default] [--min-replicas 3] [--max-replicas 32] [--port 8080] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate keda [--name <app>] [--namespace default] [--min-replicas 2] [--max-replicas 64] [--lag-threshold 500] [--topic <stream>] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate rollout [--name <app>] [--namespace default] [--replicas 4] [--port 8080] [--max-p99-ms 150] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate mesh [--name <app>] [--namespace default] [--primary-region eu-west-1] [--failover-region eu-central-1] [--port 8080] [--per-try-timeout-ms 500] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate cilium [--name <app>] [--namespace default] [--port 8080] [--egress-fqdn *.internal] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate backup [--name <app>] [--bucket s3://bucket/prefix] [--retention-days 14] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate chaos [--name <app>] [--namespace default] [--latency-ms 80] [--port 8080] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate wasm-plugin [--name <plugin>] [--max-fuel 250000] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate otel-collector [--name <app>] [--slow-ms 200] [--sample-pct 5] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate gateway [--name <app>] [--hostname api.example.com] [--rate-limit-rps 1000] [--canary-weight 10] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate gitops [--name <app>] [--repo-url https://github.com/org/repo.git] [--branch main] [--sync-interval 2m] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate runtime-sec [--name <app>] [--port 8080] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate policy-as-code [--name <app>] [--registry ghcr.io/org] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate zero-trust-id [--name <app>] [--trust-domain linda.internal] [--namespace default] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate dataplane [--name <app>] [--port 8080] [--maglev-table-size 65537] [--rss-queues 8] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate node-autoscaler [--name <app>] [--namespace default] [--max-cpu-cores 64] [--max-memory-gi 256] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate oci-distribution [--name <app>] [--namespace default] [--seed-replicas 3] [--cache-size-gi 32] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate cell-architecture [--name <app>] [--namespace default] [--cells 8] [--shuffle-k 2] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate spring-migrator [--name <app>] [--bounded-contexts orders,billing,inventory] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate contract-tests [--name <app>] [--consumers web-spa,partner-gateway] [--max-p99-ms 50] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate ai-gateway [--name <app>] [--max-tokens 1000000] [--mmr-lambda-bps 6500] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate bitemporal-audit [--name <app>] [--max-revisions 32768] [--rss-shards 8] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate durable-workflow [--name <app>] [--partitions 12] [--max-steps 2048] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate shedlock-federation [--name <app>] [--max-depth 10] [--port 8080] [--out <dir>] [--path <dir>] [--force]\n\
                 \x20 cargo linda generate config-rsocket-dmn [--name <app>] [--max-epochs 32] [--max-streams 1024] [--out <dir>] [--path <dir>] [--force]"
            );
            Ok(())
        }
        Some(other) => Err(input_error(format!(
            "unknown `generate` target `{other}` (expected `slice`, `sdk`, `infra`, `openapi`, `dbeaver`, `ci`, `ffi`, `grpc`, `loadtest`, `k8s`, `observability`, `sbom`, `winget`, `graphql`, `asyncapi`, `terraform`, `helm`, `keda`, `rollout`, `mesh`, `cilium`, `backup`, `chaos`, `wasm-plugin`, `otel-collector`, `gateway`, `gitops`, `runtime-sec`, `policy-as-code`, `zero-trust-id`, `dataplane`, `node-autoscaler`, `oci-distribution`, `cell-architecture`, `spring-migrator`, `contract-tests`, `ai-gateway`, `bitemporal-audit`, `durable-workflow`, `shedlock-federation`, or `config-rsocket-dmn`)"
        ))),
    }
}

pub(super) fn generate_vertical_slice(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let Some(entity_name) = arguments.first() else {
        return Err(input_error(
            "`generate slice` requires a PascalCase entity name, e.g. `Invoice`",
        ));
    };
    validate_pascal_identifier(entity_name)?;

    let mut root = PathBuf::from(".");
    let mut fields = vec![FieldSpec {
        name: "name".to_owned(),
        rust_type: "String".to_owned(),
    }];
    let mut force = false;

    let mut idx = 1;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--fields" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--fields` requires `name:Type,...`"))?;
                fields = parse_fields(raw)?;
            }
            "--path" => {
                idx += 1;
                let dir = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(dir);
            }
            "--force" => force = true,
            other => return Err(input_error(format!("unexpected option `{other}`"))),
        }
        idx += 1;
    }

    for layer in ["domain", "application", "presentation"] {
        if !root.join("src").join(layer).is_dir() {
            return Err(input_error(format!(
                "missing `src/{layer}/` in `{}` (initialize a Clean Architecture project first with `cargo linda new <name> --architecture clean`)",
                root.display()
            )));
        }
    }

    let snake = to_snake_case(entity_name);
    let plural = pluralize(&snake);

    let domain_file = root.join(format!("src/domain/{snake}.rs"));
    let app_file = root.join(format!("src/application/{snake}_use_cases.rs"));
    let pres_file = root.join(format!("src/presentation/{snake}_controller.rs"));

    if !force {
        for p in [&domain_file, &app_file, &pres_file] {
            if p.exists() {
                return Err(input_error(format!(
                    "`{}` already exists (pass `--force` to overwrite)",
                    p.display()
                )));
            }
        }
    }

    fs::write(&domain_file, render_slice_domain(entity_name, &fields))?;
    append_mod_declaration(&root.join("src/domain/mod.rs"), &snake)?;

    fs::write(
        &app_file,
        render_slice_application(entity_name, &snake, &fields),
    )?;
    append_mod_declaration(
        &root.join("src/application/mod.rs"),
        &format!("{snake}_use_cases"),
    )?;

    let uses_validation = fs::read_to_string(root.join("Cargo.toml"))
        .unwrap_or_default()
        .contains("\"validation\"");
    fs::write(
        &pres_file,
        render_slice_presentation(entity_name, &snake, &plural, &fields, uses_validation),
    )?;
    append_mod_declaration(
        &root.join("src/presentation/mod.rs"),
        &format!("{snake}_controller"),
    )?;

    if let Some(engine) = detect_configured_engine(&root) {
        let mig_dir = root.join("migrations");
        fs::create_dir_all(&mig_dir)?;
        let next_ver = next_sequential_migration_version(&mig_dir);
        let mig_path = mig_dir.join(format!("{next_ver}_create_{plural}.sql"));
        fs::write(&mig_path, render_slice_migration(engine, &plural, &fields))?;
    }

    println!(
        "Generated Clean Architecture slice `{entity_name}` (`{snake}`) in {}",
        root.display()
    );
    Ok(())
}

fn validate_pascal_identifier(name: &str) -> Result<(), Box<dyn Error>> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(input_error("entity name must not be empty"));
    };
    if !first.is_ascii_uppercase() || !chars.all(|c| c.is_ascii_alphanumeric()) {
        return Err(input_error(
            "entity name must be ASCII PascalCase (e.g. `Invoice`, `CustomerOrder`)",
        ));
    }
    Ok(())
}

fn parse_fields(raw: &str) -> Result<Vec<FieldSpec>, Box<dyn Error>> {
    const ALLOWED_TYPES: &[&str] = &["String", "i64", "i32", "u64", "u32", "f64", "bool"];
    let mut out = Vec::new();
    for token in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let Some((fname, ftype)) = token.split_once(':') else {
            return Err(input_error(format!(
                "invalid field `{token}` (expected `name:Type`)"
            )));
        };
        let fname = fname.trim();
        let ftype = ftype.trim();
        if fname == "id" {
            continue;
        }
        let mut ch = fname.chars();
        if !ch.next().is_some_and(|c| c.is_ascii_lowercase())
            || !ch.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(input_error(format!(
                "field name `{fname}` must be snake_case ASCII"
            )));
        }
        if !ALLOWED_TYPES.contains(&ftype) {
            return Err(input_error(format!(
                "unsupported field type `{ftype}` (supported: {})",
                ALLOWED_TYPES.join(", ")
            )));
        }
        out.push(FieldSpec {
            name: fname.to_owned(),
            rust_type: ftype.to_owned(),
        });
    }
    if out.is_empty() {
        return Err(input_error("at least one non-`id` field is required"));
    }
    Ok(out)
}

fn to_snake_case(pascal: &str) -> String {
    let mut out = String::with_capacity(pascal.len() + 4);
    for (idx, ch) in pascal.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn pluralize(snake: &str) -> String {
    if snake.ends_with('s') || snake.ends_with('x') {
        format!("{snake}es")
    } else if let Some(stem) = snake.strip_suffix('y') {
        format!("{stem}ies")
    } else {
        format!("{snake}s")
    }
}

fn append_mod_declaration(mod_rs: &Path, submodule: &str) -> std::io::Result<()> {
    let existing = fs::read_to_string(mod_rs).unwrap_or_default();
    let decl = format!("pub mod {submodule};");
    if existing.lines().any(|l| l.trim() == decl) {
        return Ok(());
    }
    let mut updated = existing;
    if !updated.ends_with('\n') && !updated.is_empty() {
        updated.push('\n');
    }
    updated.push_str(&decl);
    updated.push('\n');
    fs::write(mod_rs, updated)
}

fn detect_configured_engine(root: &Path) -> Option<&'static str> {
    let app_toml = fs::read_to_string(root.join("application.toml")).ok()?;
    for line in app_toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("url") {
            let l = rest.to_ascii_lowercase();
            if l.contains("sqlite") {
                return Some("sqlite");
            } else if l.contains("postgres") {
                return Some("postgres");
            } else if l.contains("mariadb") {
                return Some("mariadb");
            } else if l.contains("mysql") {
                return Some("mysql");
            } else if l.contains("mssql") || l.contains("sqlserver") || l.contains("server=") {
                return Some("mssql");
            } else if l.contains("oracle") {
                return Some("oracle");
            }
        }
    }
    None
}

fn next_sequential_migration_version(mig_dir: &Path) -> u128 {
    let mut max_ver = 0u128;
    if let Ok(entries) = fs::read_dir(mig_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if let Some((v, _)) = name.split_once('_') {
                    if let Ok(parsed) = v.parse::<u128>() {
                        max_ver = max_ver.max(parsed);
                    }
                }
            }
        }
    }
    max_ver.saturating_add(1)
}

fn render_slice_domain(entity: &str, fields: &[FieldSpec]) -> String {
    let snake = to_snake_case(entity);
    let mut struct_fields = String::from("    pub id: i64,\n");
    let mut ctor_args = String::from("id: i64");
    let mut checks = String::new();
    let mut init_fields = String::from("            id,\n");

    for f in fields {
        let eq_safe_ty = if f.rust_type == "f64" {
            "f64"
        } else {
            &f.rust_type
        };
        struct_fields.push_str(&format!("    pub {}: {},\n", f.name, eq_safe_ty));
        ctor_args.push_str(&format!(", {}: {}", f.name, f.rust_type));
        init_fields.push_str(&format!("            {},\n", f.name));
        if f.rust_type == "String" {
            checks.push_str(&format!(
                "        if {0}.trim().is_empty() {{\n\
                 \x20           issues.push(FieldIssue::new(\"{0}\", \"required\", \"{0} must not be blank\"));\n\
                 \x20       }}\n",
                f.name
            ));
        } else if matches!(f.rust_type.as_str(), "i64" | "i32") {
            checks.push_str(&format!(
                "        if {0} < 0 {{\n\
                 \x20           issues.push(FieldIssue::new(\"{0}\", \"non_negative\", \"{0} must not be negative\"));\n\
                 \x20       }}\n",
                f.name
            ));
        }
    }

    let derives = if fields.iter().any(|f| f.rust_type == "f64") {
        "Debug, Clone, PartialEq, Serialize, Deserialize, linda::Repository"
    } else {
        "Debug, Clone, PartialEq, Eq, Serialize, Deserialize, linda::Repository"
    };

    format!(
        r#"//! Dominio vertical `{entity}` generado por `cargo linda generate slice`.

use linda::core::{{DomainError, FieldIssue}};
use linda::data::RepositoryHandle;
use serde::{{Deserialize, Serialize}};

pub type {entity}Repository = RepositoryHandle<{entity}, i64>;

#[derive({derives})]
pub struct {entity} {{
{struct_fields}}}

impl {entity} {{
    pub fn try_new({ctor_args}) -> Result<Self, DomainError> {{
        let mut issues = Vec::new();
        if id <= 0 {{
            issues.push(FieldIssue::new("id", "positive", "id must be positive"));
        }}
{checks}        if !issues.is_empty() {{
            return Err(DomainError::validation_with_fields(
                "{snake}.invalid",
                "Invalid {entity} domain invariants",
                issues,
            ));
        }}
        Ok(Self {{
{init_fields}        }})
    }}
}}

#[derive(Debug, Clone)]
pub struct {entity}Created {{
    pub entity: {entity},
}}
"#
    )
}

fn render_slice_application(entity: &str, snake: &str, fields: &[FieldSpec]) -> String {
    let upper_seq = format!("{}_SEQ", snake.to_ascii_uppercase());
    let mut cmd_fields = String::new();
    let mut pass_args = String::from("id");
    for f in fields {
        cmd_fields.push_str(&format!("    pub {}: {},\n", f.name, f.rust_type));
        pass_args.push_str(&format!(", cmd.{}", f.name));
    }

    format!(
        r#"//! Casos de uso para `{entity}` (Capa de Aplicación).

use crate::domain::{snake}::{{{entity}, {entity}Created, {entity}Repository}};
use linda::component;
use linda::core::{{DomainError, EventBus, SequenceGenerator}};
use linda::data::Repository;
use std::sync::Arc;

static {upper_seq}: SequenceGenerator = SequenceGenerator::starting_at(1);

#[derive(Debug, Clone)]
pub struct Create{entity}Command {{
{cmd_fields}}}

#[component]
pub struct {entity}UseCases {{
    #[inject]
    repository: Arc<{entity}Repository>,
    #[inject]
    events: Arc<EventBus>,
}}

impl {entity}UseCases {{
    pub async fn list(&self) -> Result<Vec<{entity}>, DomainError> {{
        Ok(self.repository.find_all().await?)
    }}

    pub async fn get(&self, id: i64) -> Result<{entity}, DomainError> {{
        self.repository
            .find_by_id(&id)
            .await?
            .ok_or_else(|| DomainError::not_found("{snake}.not_found", format!("{entity} `{{id}}` not found")))
    }}

    pub async fn create(&self, cmd: Create{entity}Command) -> Result<{entity}, DomainError> {{
        let id = {upper_seq}.next_id()?;
        let item = {entity}::try_new({pass_args})?;
        let saved = self.repository.save(item).await?;
        self.events.publish({entity}Created {{ entity: saved.clone() }});
        Ok(saved)
    }}
}}
"#
    )
}

fn render_slice_presentation(
    entity: &str,
    snake: &str,
    plural: &str,
    fields: &[FieldSpec],
    uses_validation: bool,
) -> String {
    let mut dto_fields = String::new();
    let mut map_fields = String::new();
    for f in fields {
        if uses_validation && f.rust_type == "String" {
            dto_fields.push_str("    #[validate(required, length(min = 1, max = 200))]\n");
        }
        dto_fields.push_str(&format!("    pub {}: {},\n", f.name, f.rust_type));
        map_fields.push_str(&format!("                {0}: body.{0},\n", f.name));
    }

    let (val_import, derive_attr, extractor) = if uses_validation {
        (
            "use linda::validation::ValidatedJson;\n",
            "#[derive(Debug, Deserialize, Serialize, linda::Validate)]",
            format!("ValidatedJson(body): ValidatedJson<Create{entity}Request>"),
        )
    } else {
        (
            "",
            "#[derive(Debug, Deserialize, Serialize)]",
            format!("Json(body): Json<Create{entity}Request>"),
        )
    };

    format!(
        r#"//! Controlador HTTP REST para `{entity}` (`/api/v1/{plural}`).

use crate::application::{snake}_use_cases::{{Create{entity}Command, {entity}UseCases}};
use crate::domain::{snake}::{entity};
{val_import}use linda::web::extract::Path;
use linda::web::{{ApiError, Json, StatusCode}};
use linda::{{component, rest_controller}};
use serde::{{Deserialize, Serialize}};
use std::sync::Arc;

{derive_attr}
pub struct Create{entity}Request {{
{dto_fields}}}

#[component]
pub struct {entity}Controller {{
    #[inject]
    use_cases: Arc<{entity}UseCases>,
}}

#[rest_controller("/api/v1/{plural}")]
impl {entity}Controller {{
    #[get("")]
    async fn list(&self) -> Result<Json<Vec<{entity}>>, ApiError> {{
        Ok(Json(self.use_cases.list().await?))
    }}

    #[get("/:id")]
    async fn get(&self, Path(id): Path<i64>) -> Result<Json<{entity}>, ApiError> {{
        Ok(Json(self.use_cases.get(id).await?))
    }}

    #[post("")]
    async fn create(
        &self,
        {extractor},
    ) -> Result<(StatusCode, Json<{entity}>), ApiError> {{
        let created = self
            .use_cases
            .create(Create{entity}Command {{
{map_fields}            }})
            .await?;
        Ok((StatusCode::CREATED, Json(created)))
    }}
}}
"#
    )
}

fn render_slice_migration(engine: &str, plural: &str, fields: &[FieldSpec]) -> String {
    match engine {
        "sqlite" => {
            let mut cols = vec!["id INTEGER PRIMARY KEY".to_owned()];
            for f in fields {
                let sql_ty = match f.rust_type.as_str() {
                    "String" => "TEXT NOT NULL",
                    "f64" => "REAL NOT NULL",
                    _ => "INTEGER NOT NULL",
                };
                cols.push(format!("{} {sql_ty}", f.name));
            }
            format!("CREATE TABLE IF NOT EXISTS {plural} ({});\n", cols.join(", "))
        }
        "postgres" => format!(
            "CREATE TABLE IF NOT EXISTS \"{plural}\" (\"id\" TEXT PRIMARY KEY, \"payload\" JSONB NOT NULL);\n"
        ),
        "mysql" => format!(
            "CREATE TABLE IF NOT EXISTS `{plural}` (`id` VARBINARY(512) NOT NULL PRIMARY KEY, `payload` LONGTEXT NOT NULL) ENGINE=InnoDB;\n"
        ),
        "mariadb" => format!(
            "CREATE TABLE IF NOT EXISTS `{plural}` (`id` VARBINARY(512) NOT NULL PRIMARY KEY, `payload` LONGTEXT NOT NULL CHECK (JSON_VALID(`payload`))) ENGINE=InnoDB;\n"
        ),
        "mssql" => format!(
            "IF OBJECT_ID(N'[{plural}]', N'U') IS NULL CREATE TABLE [{plural}] ([id] NVARCHAR(512) NOT NULL PRIMARY KEY, [payload] NVARCHAR(MAX) NOT NULL CHECK (ISJSON([payload]) = 1));\nGO\n"
        ),
        "oracle" => format!(
            "BEGIN EXECUTE IMMEDIATE 'CREATE TABLE \"{plural}\" (\"id\" VARCHAR2(512 CHAR) PRIMARY KEY, \"payload\" CLOB NOT NULL CHECK (\"payload\" IS JSON))'; EXCEPTION WHEN OTHERS THEN IF SQLCODE != -955 THEN RAISE; END IF; END;\n/\n"
        ),
        _ => String::new(),
    }
}
