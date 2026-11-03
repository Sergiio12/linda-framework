mod ai_gateway_gen;
mod argocd_gitops_gen;
mod asyncapi_gen;
mod audit;
mod aviation_medical_uds_gen;
mod avionics_supplychain_oran_gen;
mod bench_gen;
mod bft_sandbox_chaos_gen;
mod bitemporal_audit_gen;
mod cell_shuffle_shard_gen;
mod chaos_gen;
mod ci_gen;
mod cilium_gen;
mod clean_scaffold;
mod codegen;
mod config;
mod config_rsocket_dmn_gen;
mod contract_verifier_gen;
mod dev;
mod dicom_building_experiment_gen;
mod doctor;
mod dragonfly_p2p_oci_gen;
mod durable_workflow_gen;
mod envoy_xdp_dataplane_gen;
mod error;
mod falco_tetragon_gen;
mod ffi_gen;
mod fuzz_metamorphic_torture_gen;
mod gateway_gen;
mod graphql_gen;
mod helm_gen;
mod identity_amqp_hal_gen;
mod industrial_wallet_aviation_gen;
mod infra_gen;
mod iot_edi_pqc_gen;
mod k8s_gen;
mod karpenter_vpa_gen;
mod keda_gen;
mod kyverno_opa_gen;
mod lakehouse_regtech_mls_gen;
mod media_broadcast_jmap_gen;
mod mesh_gen;
mod migration;
mod netsec_cxl_dora_gen;
mod nuclear_seismic_uwb_gen;
mod obs_gen;
mod openapi_gen;
mod otelcol_gen;
mod payments_attestation_grid_gen;
mod pitr_gen;
mod project;
mod proto_gen;
mod qr;
mod quic_lineage_gnss_gen;
mod rail_quantum_otn_gen;
mod resilience_gen;
mod robotics_hft_mpc_gen;
mod rollout_gen;
mod sbom_gen;
mod scada_genomics_dnssec_gen;
mod sdk_gen;
mod security_scale_audit_gen;
mod shedlock_federation_gen;
mod soap_fix_discovery_gen;
mod space_subsea_logistics_gen;
mod spiffe_spire_gen;
mod spring_migrator_gen;
mod telco_spatial_zk_gen;
mod terraform_gen;
mod ui;
mod wasm_plugin_gen;
mod webrtc_bmc_fab_gen;
mod winget_gen;

#[cfg(test)]
mod tests;

use std::error::Error;
use std::process::ExitCode;

const USAGE: &str = "cargo-linda — Linda project tools\n\n\
USAGE:\n\
  cargo linda new <name> [--architecture clean|minimal] [--db <engine>] [--db-url <url>] [--source auto|git|crates-io|path] [--git-branch <br>|--git-tag <tag>] [--starters lista] [--port <port>] [--with-env] [--dbeaver] [--agents] [--path <dir>]\n\
  cargo linda init [--name <name>] [--architecture clean|minimal] [--db <engine>] [--db-url <url>] [--source auto|git|crates-io|path] [--git-branch <br>|--git-tag <tag>] [--starters lista] [--port <port>] [--with-env] [--dbeaver] [--agents] [--path <dir>]\n\
  cargo linda generate slice <PascalName> [--fields name:Type,...] [--path <dir>] [--force]\n\
  cargo linda generate sdk [--target typescript|javascript|csharp|fsharp|python|java|kotlin|scala|groovy|ada|fortran|cobol|matlab|tcl|swift|dart|ruby|elixir|erlang|clojure|racket|nim|crystal|dlang|vlang|haskell|ocaml|lua|r|julia|perl|powershell|php|cpp|go|zig|rust|c|shell|all] [--base-url <url>] [--out <dir>] [--path <dir>]\n\
  cargo linda generate infra [--db <engine>] [--port 8080] [--no-otel] [--path <dir>]\n\
  cargo linda generate openapi [--server <url>] [--out <file>] [--path <dir>] [--force]\n\
  cargo linda generate dbeaver [--db <engine>] [--db-url <url>] [--path <dir>] [--force]\n\
  cargo linda generate ci [--provider github|azure-devops|gitlab|all] [--path <dir>] [--force]\n\
  cargo linda generate ffi [--name <lib_name>] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate grpc [--package <pkg.v1>] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate loadtest [--url <base_url>] [--vus 20] [--duration 30s] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate k8s [--name <app>] [--namespace default] [--image <img:tag>] [--port 8080] [--replicas 2] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate observability [--name <app>] [--port 8080] [--slo-bps 9990] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate sbom [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate winget [--publisher <PascalName>] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate graphql [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate asyncapi [--service <slug>] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate terraform [--provider aws|azure|gcp] [--min-replicas 2] [--max-replicas 16] [--shards 4] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate helm [--name <app>] [--namespace default] [--min-replicas 3] [--max-replicas 32] [--port 8080] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate keda [--name <app>] [--namespace default] [--min-replicas 2] [--max-replicas 64] [--lag-threshold 500] [--topic <stream>] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate rollout [--name <app>] [--namespace default] [--replicas 4] [--port 8080] [--max-p99-ms 150] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate mesh [--name <app>] [--namespace default] [--primary-region eu-west-1] [--failover-region eu-central-1] [--port 8080] [--per-try-timeout-ms 500] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate cilium [--name <app>] [--namespace default] [--port 8080] [--egress-fqdn *.internal] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate backup [--name <app>] [--bucket s3://bucket/prefix] [--retention-days 14] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate chaos [--name <app>] [--namespace default] [--latency-ms 80] [--port 8080] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate wasm-plugin [--name <plugin>] [--max-fuel 250000] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate otel-collector [--name <app>] [--slow-ms 200] [--sample-pct 5] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate gateway [--name <app>] [--hostname api.example.com] [--rate-limit-rps 1000] [--canary-weight 10] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate gitops [--name <app>] [--repo-url https://github.com/org/repo.git] [--branch main] [--sync-interval 2m] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate runtime-sec [--name <app>] [--port 8080] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate policy-as-code [--name <app>] [--registry ghcr.io/org] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate zero-trust-id [--name <app>] [--trust-domain linda.internal] [--namespace default] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate dataplane [--name <app>] [--port 8080] [--maglev-table-size 65537] [--rss-queues 8] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate node-autoscaler [--name <app>] [--namespace default] [--max-cpu-cores 64] [--max-memory-gi 256] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate oci-distribution [--name <app>] [--namespace default] [--seed-replicas 3] [--cache-size-gi 32] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate cell-architecture [--name <app>] [--namespace default] [--cells 8] [--shuffle-k 2] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate spring-migrator [--name <app>] [--bounded-contexts orders,billing,inventory] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate contract-tests [--name <app>] [--consumers web-spa,partner-gateway] [--max-p99-ms 50] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate ai-gateway [--name <app>] [--max-tokens 1000000] [--mmr-lambda-bps 6500] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate bitemporal-audit [--name <app>] [--max-revisions 32768] [--rss-shards 8] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate durable-workflow [--name <app>] [--partitions 12] [--max-steps 2048] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate shedlock-federation [--name <app>] [--max-depth 10] [--port 8080] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate config-rsocket-dmn [--name <app>] [--max-epochs 32] [--max-streams 1024] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate identity-amqp-hal [--name <app>] [--poison-limit 5] [--max-unconfirmed 4096] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate soap-fix-discovery [--name <app>] [--heartbeat-secs 30] [--panic-bps 8500] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate iot-edi-pqc [--name <app>] [--topic-alias-max 64] [--rotation-days 90] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate robotics-hft-mpc [--name <app>] [--dds-deadline-us 1000] [--psi-min-k 5] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate dicom-building-experiment [--name <app>] [--dicom-shift-days -120] [--msprt-tau-bps 400] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate industrial-wallet-aviation [--name <app>] [--tsn-cycle-ns 1000000] [--expected-wkc 6] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate webrtc-bmc-fab [--name <app>] [--pacing-kbps 25000] [--spc-cd-pm 14000] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate scada-genomics-dnssec [--name <app>] [--rocof-mhz-s 1000] [--dml-heap-views 65536] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate rail-quantum-otn [--name <app>] [--surface-distance 7] [--fltmgr-altitude 371200] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate nuclear-seismic-uwb [--name <app>] [--rps-max-flux 1090] [--apdu-buffer 4096] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate aviation-medical-uds [--name <app>] [--tcas-ra-tau 30] [--winusb-transfer 65536] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate space-subsea-logistics [--name <app>] [--cdm-clearance 2000] [--rs485-fifo 16384] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda generate security-scale-audit [--name <app>] [--waf-max-body 262144] [--bench-workers 8] [--out <dir>] [--path <dir>] [--force]\n\
  cargo linda audit [--path <dir>] [--json] [--strict]\n\
  cargo linda doctor [--path <dir>] [--json]\n\
  Starters: web,data,data-sqlx,data-postgres,data-mysql,data-mariadb,data-mssql,data-oracle,security,\n\
             actuator,actuator-sqlx,actuator-postgres,actuator-mysql,actuator-mariadb,actuator-mssql,actuator-oracle,validation,test\n\
  cargo linda ui [--host 127.0.0.1] [--port 8787] [--qr]\n\
  cargo linda run [--no-watch] [--qr] [-- <cargo run arguments>]\n\
  QR flags: --qr, --qr-ascii, --qr-invert, --ec L|M|Q|H\n\
  cargo linda config <show|get|set|unset|diff> [options]\n\
             Sources, one value, an edit, or what differs from another project\n\
  cargo linda migrate add <name> [--template blank|outbox|idempotency|audit|audit-chain|event-store|job-queue|blob-store|soft-delete-history|mfa-totp|tenant-quotas|gdpr-privacy|distributed-leases|financial-ledger|webauthn-passkeys|shard-topology|timeseries-rollup|stream-offsets|xa-2pc|online-backfill|projection-watermarks|partition-lifecycle|columnar-tiers|rebac-tuples|erasure-shards|dedup-chunks|bandit-arms|kms-envelopes|threshold-shares|epaxos-instances|distributed-snapshots|craq-versions|corfu-shared-log|faster-checkpoints|batch-checkpoints|state-machine|distributed-sessions|event-publications|durable-inbox-acl|scheduler-locks-jwk] [--db <engine>] [--path <dir>]\n\
  cargo linda migrate status [--path <dir>]\n\
  cargo linda migrate verify [--path <dir>]\n\
  cargo linda migrate run\n\
  cargo linda --version\n";

#[tokio::main]
async fn main() -> ExitCode {
    match run_cli(std::env::args().skip(1).collect()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cargo-linda: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run_cli(mut arguments: Vec<String>) -> Result<(), Box<dyn Error>> {
    // Cargo plugin invocation normally strips the subcommand, while direct
    // `cargo-linda linda ...` invocation may pass it through.
    if arguments
        .first()
        .is_some_and(|argument| argument == "linda")
    {
        arguments.remove(0);
    }
    match arguments.first().map(String::as_str) {
        Some("new") => project::create_project_command(&arguments[1..]),
        Some("init") => clean_scaffold::init_project_command(&arguments[1..]),
        Some("generate" | "gen") => codegen::generate_command(&arguments[1..]),
        Some("audit") => audit::audit_command(&arguments[1..]),
        Some("doctor") => doctor::doctor_command(&arguments[1..]),
        Some("ui") => ui::run_command(&arguments[1..]).await,
        Some("run") => dev::run_command(&arguments[1..]),
        Some("config") => config::run_command(&arguments[1..]),
        Some("migrate") => migration::migrate_command(&arguments[1..]),
        Some("--version") | Some("-V") | Some("version") => {
            println!("cargo-linda {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("help") | Some("--help") | Some("-h") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some(command) => Err(error::input_error(format!(
            "unknown command `{command}`\n\n{USAGE}"
        ))),
    }
}
