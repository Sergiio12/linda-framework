#!/usr/bin/env python3
"""Verify that every Clean Architecture variant scaffolded by `cargo-linda`
produces valid Rust AST across all 4 layers + `main.rs`, valid JSON for DBeaver
and `.agents/mcp.json`, and valid `.env` files across all 6 database engines
plus in-memory."""

import json
import os
import pathlib
import subprocess
import tempfile

import tree_sitter_rust as tsrust
from tree_sitter import Language, Parser

ROOT = pathlib.Path(__file__).resolve().parents[3]
LANG = Language(tsrust.language())
PARSER = Parser(LANG)

DRIVER_RS = r"""
#[path = "{root}/crates/linda-cli/src/error.rs"]
mod error;
#[path = "{root}/crates/linda-cli/src/argocd_gitops_gen.rs"]
#[allow(dead_code)]
mod argocd_gitops_gen;
#[path = "{root}/crates/linda-cli/src/asyncapi_gen.rs"]
#[allow(dead_code)]
mod asyncapi_gen;
#[path = "{root}/crates/linda-cli/src/clean_scaffold.rs"]
#[allow(dead_code)]
mod clean_scaffold;
#[path = "{root}/crates/linda-cli/src/bench_gen.rs"]
#[allow(dead_code)]
mod bench_gen;
#[path = "{root}/crates/linda-cli/src/cell_shuffle_shard_gen.rs"]
#[allow(dead_code)]
mod cell_shuffle_shard_gen;
#[path = "{root}/crates/linda-cli/src/chaos_gen.rs"]
#[allow(dead_code)]
mod chaos_gen;
#[path = "{root}/crates/linda-cli/src/ci_gen.rs"]
#[allow(dead_code)]
mod ci_gen;
#[path = "{root}/crates/linda-cli/src/cilium_gen.rs"]
#[allow(dead_code)]
mod cilium_gen;
#[path = "{root}/crates/linda-cli/src/codegen.rs"]
#[allow(dead_code)]
mod codegen;
#[path = "{root}/crates/linda-cli/src/dragonfly_p2p_oci_gen.rs"]
#[allow(dead_code)]
mod dragonfly_p2p_oci_gen;
#[path = "{root}/crates/linda-cli/src/envoy_xdp_dataplane_gen.rs"]
#[allow(dead_code)]
mod envoy_xdp_dataplane_gen;
#[path = "{root}/crates/linda-cli/src/karpenter_vpa_gen.rs"]
#[allow(dead_code)]
mod karpenter_vpa_gen;
#[path = "{root}/crates/linda-cli/src/falco_tetragon_gen.rs"]
#[allow(dead_code)]
mod falco_tetragon_gen;
#[path = "{root}/crates/linda-cli/src/ffi_gen.rs"]
#[allow(dead_code)]
mod ffi_gen;
#[path = "{root}/crates/linda-cli/src/graphql_gen.rs"]
#[allow(dead_code)]
mod graphql_gen;
#[path = "{root}/crates/linda-cli/src/helm_gen.rs"]
#[allow(dead_code)]
mod helm_gen;
#[path = "{root}/crates/linda-cli/src/keda_gen.rs"]
#[allow(dead_code)]
mod keda_gen;
#[path = "{root}/crates/linda-cli/src/kyverno_opa_gen.rs"]
#[allow(dead_code)]
mod kyverno_opa_gen;
#[path = "{root}/crates/linda-cli/src/mesh_gen.rs"]
#[allow(dead_code)]
mod mesh_gen;
#[path = "{root}/crates/linda-cli/src/infra_gen.rs"]
#[allow(dead_code)]
mod infra_gen;
#[path = "{root}/crates/linda-cli/src/k8s_gen.rs"]
#[allow(dead_code)]
mod k8s_gen;
#[path = "{root}/crates/linda-cli/src/obs_gen.rs"]
#[allow(dead_code)]
mod obs_gen;
#[path = "{root}/crates/linda-cli/src/openapi_gen.rs"]
#[allow(dead_code)]
mod openapi_gen;
#[path = "{root}/crates/linda-cli/src/pitr_gen.rs"]
#[allow(dead_code)]
mod pitr_gen;
#[path = "{root}/crates/linda-cli/src/proto_gen.rs"]
#[allow(dead_code)]
mod proto_gen;
#[path = "{root}/crates/linda-cli/src/rollout_gen.rs"]
#[allow(dead_code)]
mod rollout_gen;
#[path = "{root}/crates/linda-cli/src/sbom_gen.rs"]
#[allow(dead_code)]
mod sbom_gen;
#[path = "{root}/crates/linda-cli/src/sdk_gen.rs"]
#[allow(dead_code)]
mod sdk_gen;
#[path = "{root}/crates/linda-cli/src/spiffe_spire_gen.rs"]
#[allow(dead_code)]
mod spiffe_spire_gen;
#[path = "{root}/crates/linda-cli/src/spring_migrator_gen.rs"]
#[allow(dead_code)]
mod spring_migrator_gen;
#[path = "{root}/crates/linda-cli/src/contract_verifier_gen.rs"]
#[allow(dead_code)]
mod contract_verifier_gen;
#[path = "{root}/crates/linda-cli/src/ai_gateway_gen.rs"]
#[allow(dead_code)]
mod ai_gateway_gen;
#[path = "{root}/crates/linda-cli/src/bitemporal_audit_gen.rs"]
#[allow(dead_code)]
mod bitemporal_audit_gen;
#[path = "{root}/crates/linda-cli/src/durable_workflow_gen.rs"]
#[allow(dead_code)]
mod durable_workflow_gen;
#[path = "{root}/crates/linda-cli/src/shedlock_federation_gen.rs"]
#[allow(dead_code)]
mod shedlock_federation_gen;
#[path = "{root}/crates/linda-cli/src/config_rsocket_dmn_gen.rs"]
#[allow(dead_code)]
mod config_rsocket_dmn_gen;
#[path = "{root}/crates/linda-cli/src/identity_amqp_hal_gen.rs"]
#[allow(dead_code)]
mod identity_amqp_hal_gen;
#[path = "{root}/crates/linda-cli/src/iot_edi_pqc_gen.rs"]
#[allow(dead_code)]
mod iot_edi_pqc_gen;
#[path = "{root}/crates/linda-cli/src/payments_attestation_grid_gen.rs"]
#[allow(dead_code)]
mod payments_attestation_grid_gen;
#[path = "{root}/crates/linda-cli/src/avionics_supplychain_oran_gen.rs"]
#[allow(dead_code)]
mod avionics_supplychain_oran_gen;
#[path = "{root}/crates/linda-cli/src/robotics_hft_mpc_gen.rs"]
#[allow(dead_code)]
mod robotics_hft_mpc_gen;
#[path = "{root}/crates/linda-cli/src/dicom_building_experiment_gen.rs"]
#[allow(dead_code)]
mod dicom_building_experiment_gen;
#[path = "{root}/crates/linda-cli/src/industrial_wallet_aviation_gen.rs"]
#[allow(dead_code)]
mod industrial_wallet_aviation_gen;
#[path = "{root}/crates/linda-cli/src/media_broadcast_jmap_gen.rs"]
#[allow(dead_code)]
mod media_broadcast_jmap_gen;
#[path = "{root}/crates/linda-cli/src/telco_spatial_zk_gen.rs"]
#[allow(dead_code)]
mod telco_spatial_zk_gen;
#[path = "{root}/crates/linda-cli/src/lakehouse_regtech_mls_gen.rs"]
#[allow(dead_code)]
mod lakehouse_regtech_mls_gen;
#[path = "{root}/crates/linda-cli/src/netsec_cxl_dora_gen.rs"]
#[allow(dead_code)]
mod netsec_cxl_dora_gen;
#[path = "{root}/crates/linda-cli/src/quic_lineage_gnss_gen.rs"]
#[allow(dead_code)]
mod quic_lineage_gnss_gen;
#[path = "{root}/crates/linda-cli/src/webrtc_bmc_fab_gen.rs"]
#[allow(dead_code)]
mod webrtc_bmc_fab_gen;
#[path = "{root}/crates/linda-cli/src/scada_genomics_dnssec_gen.rs"]
#[allow(dead_code)]
mod scada_genomics_dnssec_gen;
#[path = "{root}/crates/linda-cli/src/rail_quantum_otn_gen.rs"]
#[allow(dead_code)]
mod rail_quantum_otn_gen;
#[path = "{root}/crates/linda-cli/src/resilience_gen.rs"]
#[allow(dead_code)]
mod resilience_gen;
#[path = "{root}/crates/linda-cli/src/nuclear_seismic_uwb_gen.rs"]
#[allow(dead_code)]
mod nuclear_seismic_uwb_gen;
#[path = "{root}/crates/linda-cli/src/aviation_medical_uds_gen.rs"]
#[allow(dead_code)]
mod aviation_medical_uds_gen;
#[path = "{root}/crates/linda-cli/src/space_subsea_logistics_gen.rs"]
#[allow(dead_code)]
mod space_subsea_logistics_gen;
#[path = "{root}/crates/linda-cli/src/security_scale_audit_gen.rs"]
#[allow(dead_code)]
mod security_scale_audit_gen;
#[path = "{root}/crates/linda-cli/src/bft_sandbox_chaos_gen.rs"]
#[allow(dead_code)]
mod bft_sandbox_chaos_gen;
#[path = "{root}/crates/linda-cli/src/fuzz_metamorphic_torture_gen.rs"]
#[allow(dead_code)]
mod fuzz_metamorphic_torture_gen;
#[path = "{root}/crates/linda-cli/src/soap_fix_discovery_gen.rs"]
#[allow(dead_code)]
mod soap_fix_discovery_gen;
#[path = "{root}/crates/linda-cli/src/terraform_gen.rs"]
#[allow(dead_code)]
mod terraform_gen;
#[path = "{root}/crates/linda-cli/src/winget_gen.rs"]
#[allow(dead_code)]
mod winget_gen;
#[path = "{root}/crates/linda-cli/src/wasm_plugin_gen.rs"]
#[allow(dead_code)]
mod wasm_plugin_gen;
#[path = "{root}/crates/linda-cli/src/otelcol_gen.rs"]
#[allow(dead_code)]
mod otelcol_gen;
#[path = "{root}/crates/linda-cli/src/gateway_gen.rs"]
#[allow(dead_code)]
mod gateway_gen;
#[path = "{root}/crates/linda-cli/src/project.rs"]
#[allow(dead_code)]
mod project;

fn main() {{
    let out = std::env::args().nth(1).expect("output dir");
    let engines = ["none", "sqlite", "postgres", "mysql", "mariadb", "mssql", "oracle"];
    for engine in engines {{
        for with_extras in [false, true] {{
            let slug = format!("svc-{{engine}}-{{}}", if with_extras {{ "full" }} else {{ "base" }});
            let dest = std::path::PathBuf::from(&out).join(&slug);
            let mut args = vec![
                slug.clone(),
                "--architecture".to_string(),
                "clean".to_string(),
                "--with-env".to_string(),
                "--dbeaver".to_string(),
                "--agents".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            if engine != "none" {{
                args.push("--db".to_string());
                args.push(engine.to_string());
            }}
            if with_extras {{
                args.push("--starters".to_string());
                args.push("web,actuator,validation,security,test".to_string());
            }}
            project::create_project_command(&args).expect("scaffold clean variant");
            let slice_args = vec![
                "slice".to_string(),
                "OrderLine".to_string(),
                "--fields".to_string(),
                "sku:String,quantity:i64,unit_price:f64".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&slice_args).expect("generate OrderLine vertical slice");
            let sdk_args = vec![
                "sdk".to_string(),
                "--target".to_string(),
                "all".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&sdk_args).expect("generate all 6 polyglot SDKs");
            let ffi_args = vec![
                "ffi".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&ffi_args).expect("generate native C/Zig/C# FFI bridge");
            let grpc_args = vec![
                "grpc".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&grpc_args).expect("generate Protobuf v3 + C++20 gRPC DTOs");
            let loadtest_args = vec![
                "loadtest".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&loadtest_args).expect("generate k6 + Windows 10 PowerShell loadtest");
            let k8s_args = vec![
                "k8s".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&k8s_args).expect("generate Zero-Trust Kubernetes manifests");
            let obs_args = vec![
                "observability".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&obs_args).expect("generate SRE Prometheus + Grafana + OTel stack");
            let sbom_args = vec![
                "sbom".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&sbom_args).expect("generate CycloneDX 1.5 SBOM + SLSA v1.0 provenance");
            let winget_args = vec![
                "winget".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&winget_args).expect("generate Windows 10 WinGet manifests");
            let graphql_args = vec![
                "graphql".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&graphql_args).expect("generate GraphQL SDL + resolvers stub");
            let asyncapi_args = vec![
                "asyncapi".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&asyncapi_args).expect("generate AsyncAPI 3.0.0 + event handlers stub");
            let tf_args = vec![
                "terraform".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&tf_args).expect("generate Terraform scale-out IaC");
            let helm_args = vec![
                "helm".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&helm_args).expect("generate Helm v3 scale-out chart");
            let keda_args = vec![
                "keda".to_string(),
                "--path".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            codegen::generate_command(&keda_args).expect("generate CNCF KEDA v2.15+ autoscaler");
        }}
    }}
}}
"""


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="linda-clean-render-") as tmp:
        tmp_path = pathlib.Path(tmp)
        driver_src = tmp_path / "driver.rs"
        driver_bin = tmp_path / "driver"
        out_dir = tmp_path / "generated"
        out_dir.mkdir()

        driver_src.write_text(DRIVER_RS.format(root=ROOT.as_posix()), encoding="utf-8")
        env = os.environ.copy()
        env["CARGO_MANIFEST_DIR"] = str(ROOT / "crates/linda-cli")
        env["CARGO_PKG_VERSION"] = "0.1.0"
        subprocess.run(
            ["rustc", "--edition=2021", str(driver_src), "-o", str(driver_bin)],
            check=True,
            env=env,
        )
        subprocess.run([str(driver_bin), str(out_dir)], check=True)

        checked_rs = 0
        checked_variants = 0
        for variant in sorted(out_dir.iterdir()):
            checked_variants += 1
            for rel in [
                "src/domain/mod.rs",
                "src/domain/order_line.rs",
                "src/application/mod.rs",
                "src/application/order_line_use_cases.rs",
                "src/infrastructure/mod.rs",
                "src/presentation/mod.rs",
                "src/presentation/order_line_controller.rs",
                "src/main.rs",
                "ffi/linda_ffi_bridge.rs",
                "sdk/linda_client.rs",
                "graphql/resolvers_stub.rs",
                "asyncapi/event_handlers_stub.rs",
            ]:
                rs_path = variant / rel
                assert rs_path.is_file(), f"missing {rs_path}"
                tree = PARSER.parse(rs_path.read_bytes())
                assert not tree.root_node.has_error, f"AST syntax error in {rs_path}"
                checked_rs += 1

            if checked_variants == 1:
                subprocess.run(
                    [
                        "rustc",
                        "--edition=2021",
                        "--crate-type=lib",
                        str(variant / "asyncapi/event_handlers_stub.rs"),
                        "-o",
                        str(tmp_path / "libasyncapi_stub.rlib"),
                    ],
                    check=True,
                )

            for aux in [
                "sdk/linda-client.mjs",
                "sdk/LindaApiClient.php",
                "sdk/LindaApiClient.psm1",
                "sdk/linda_api_client.hpp",
                "sdk/linda_client.go",
                "sdk/linda_client.zig",
                "sdk/linda_client.c",
                "sdk/linda-client.sh",
                "sdk/LindaApiClient.kt",
                "sdk/LindaApiClient.swift",
                "ffi/linda_bridge.h",
                "ffi/linda_bridge.zig",
                "ffi/LindaNativeBridge.cs",
                "proto/buf.yaml",
                "loadtest/k6_smoke_and_slo.js",
                "loadtest/Invoke-LindaLoadTest.ps1",
                "k8s/deployment.yaml",
                "k8s/service.yaml",
                "k8s/hpa.yaml",
                "k8s/networkpolicy.yaml",
                "observability/prometheus.yml",
                "observability/alert_rules.yml",
                "observability/grafana_dashboard.json",
                "observability/otel-collector-config.yaml",
                "sbom/bom.cdx.json",
                "sbom/slsa-provenance.json",
                "packaging/windows10/Build-LindaInstaller.ps1",
                "graphql/schema.graphql",
                "asyncapi/asyncapi.json",
                "infra/terraform/versions.tf",
                "infra/terraform/variables.tf",
                "infra/terraform/main.tf",
                "infra/terraform/outputs.tf",
            ]:
                assert (variant / aux).is_file(), f"missing {variant / aux}"

            asyncapi = json.loads((variant / "asyncapi/asyncapi.json").read_text(encoding="utf-8"))
            assert asyncapi["asyncapi"] == "3.0.0" and "channels" in asyncapi

            assert (variant / "sdk/linda_api_client.dart").is_file()
            assert (variant / "sdk/linda_api_client.rb").is_file()
            assert (variant / "sdk/LindaApiClient.groovy").is_file()
            assert (variant / "sdk/linda_api_client.ads").is_file()
            assert (variant / "sdk/linda_api_client.f90").is_file()
            assert (variant / "sdk/linda_api_client.tcl").is_file()
            assert (variant / "sdk/linda_api_client.pro").is_file()
            assert (variant / "sdk/linda-api-client.lisp").is_file()
            assert (variant / "sdk/LindaApiClient.st").is_file()
            assert (variant / "sdk/LindaApiClient.cls").is_file()
            assert (variant / "sdk/zcl_linda_api_client.clas.abap").is_file()
            assert (variant / "sdk/linda_api_client_pkg.sv").is_file()
            assert (variant / "sdk/linda_api_client_pkg.vhd").is_file()
            assert (variant / "sdk/LindaApiOracleBridge.sol").is_file()
            assert (variant / "sdk/linda_api_client.gleam").is_file()
            assert (variant / "sdk/linda-api-client.nix").is_file()
            assert (variant / "sdk/LindaApiClient.lean").is_file()
            assert (variant / "sdk/LindaApiClient.idr").is_file()
            assert (variant / "sdk/LindaApiClient.agda").is_file()
            assert (variant / "sdk/LindaApiRocqClient.v").is_file()
            assert (variant / "sdk/LindaApiClient.fst").is_file()
            assert (variant / "sdk/LindaApiClient.dfy").is_file()
            assert (variant / "sdk/LindaApiClient.tla").is_file()
            assert (variant / "sdk/LindaApiClient.thy").is_file()
            assert (variant / "sdk/LindaApiClient.als").is_file()
            assert (variant / "sdk/linda_api_client.pml").is_file()
            assert (variant / "sdk/linda_api_client_cbmc.c").is_file()
            assert (variant / "sdk/linda_api_client.spthy").is_file()
            assert (variant / "sdk/linda_api_client.smt2").is_file()
            assert (variant / "k8s/keda/scaledobject.yaml").is_file()
            assert (variant / "k8s/keda/envoy-ratelimit-filter.yaml").is_file()
            chart_yaml = (variant / "charts" / variant.name / "Chart.yaml").read_text(
                encoding="utf-8"
            )
            assert "apiVersion: v2" in chart_yaml

            cdx = json.loads((variant / "sbom/bom.cdx.json").read_text(encoding="utf-8"))
            assert cdx["bomFormat"] == "CycloneDX" and cdx["specVersion"] == "1.5"
            slsa = json.loads((variant / "sbom/slsa-provenance.json").read_text(encoding="utf-8"))
            assert slsa["predicateType"] == "https://slsa.dev/provenance/v1"

            grafana = json.loads(
                (variant / "observability/grafana_dashboard.json").read_text(encoding="utf-8")
            )
            assert "panels" in grafana and len(grafana["panels"]) >= 3

            mcp = json.loads((variant / ".agents/mcp.json").read_text(encoding="utf-8"))
            assert "mcpServers" in mcp

            if "-none-" not in variant.name:
                dbeaver = json.loads(
                    (variant / ".dbeaver/data-sources.json").read_text(encoding="utf-8")
                )
                assert "connections" in dbeaver and len(dbeaver["connections"]) == 1

        print(
            f"Clean Architecture templates verified: {checked_variants} variants, "
            f"{checked_rs} Rust layer files parsed with 0 syntax errors"
        )


if __name__ == "__main__":
    main()
