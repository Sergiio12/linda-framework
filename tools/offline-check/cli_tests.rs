//! Runs the real test suite of `linda-cli` offline.
//!
//! Every module the tests touch is the real one — `project.rs` generates
//! projects, `config.rs` edits configuration, `migration.rs` writes migrations,
//! `qr.rs` and `dev.rs` do their own work — and the three things the crate would
//! otherwise pull from crates.io are shims linked under their own names:
//!
//! - `linda_core` (the stand-in used by `config_tests`, which now also carries
//!   the **real** QR encoder, because `qr.rs` needs nothing but `std`);
//! - `tempfile`, for the temporary directories the tests scaffold into;
//! - `toml`, a reader with the nested model the tests ask for.
//!
//! Run with `run.sh`, which builds all three and then executes this binary. What
//! it cannot do is check the workspace crates the CLI *drives*: `cargo` remains
//! the source of truth, and the point of this binary is that the CLI's own
//! generators, editors and flags are exercised where no toolchain can be
//! downloaded.

#[path = "../../crates/linda-cli/src/error.rs"]
mod error;

#[path = "../../crates/linda-cli/src/argocd_gitops_gen.rs"]
mod argocd_gitops_gen;

#[path = "../../crates/linda-cli/src/asyncapi_gen.rs"]
mod asyncapi_gen;

#[path = "../../crates/linda-cli/src/audit.rs"]
mod audit;

#[path = "../../crates/linda-cli/src/bench_gen.rs"]
mod bench_gen;

#[path = "../../crates/linda-cli/src/cell_shuffle_shard_gen.rs"]
mod cell_shuffle_shard_gen;

#[path = "../../crates/linda-cli/src/spring_migrator_gen.rs"]
mod spring_migrator_gen;

#[path = "../../crates/linda-cli/src/contract_verifier_gen.rs"]
mod contract_verifier_gen;

#[path = "../../crates/linda-cli/src/ai_gateway_gen.rs"]
mod ai_gateway_gen;

#[path = "../../crates/linda-cli/src/bitemporal_audit_gen.rs"]
mod bitemporal_audit_gen;

#[path = "../../crates/linda-cli/src/durable_workflow_gen.rs"]
mod durable_workflow_gen;

#[path = "../../crates/linda-cli/src/aviation_medical_uds_gen.rs"]
mod aviation_medical_uds_gen;
#[path = "../../crates/linda-cli/src/avionics_supplychain_oran_gen.rs"]
mod avionics_supplychain_oran_gen;
#[path = "../../crates/linda-cli/src/bft_sandbox_chaos_gen.rs"]
mod bft_sandbox_chaos_gen;
#[path = "../../crates/linda-cli/src/config_rsocket_dmn_gen.rs"]
mod config_rsocket_dmn_gen;
#[path = "../../crates/linda-cli/src/dicom_building_experiment_gen.rs"]
mod dicom_building_experiment_gen;
#[path = "../../crates/linda-cli/src/fuzz_metamorphic_torture_gen.rs"]
mod fuzz_metamorphic_torture_gen;
#[path = "../../crates/linda-cli/src/identity_amqp_hal_gen.rs"]
mod identity_amqp_hal_gen;
#[path = "../../crates/linda-cli/src/industrial_wallet_aviation_gen.rs"]
mod industrial_wallet_aviation_gen;
#[path = "../../crates/linda-cli/src/iot_edi_pqc_gen.rs"]
mod iot_edi_pqc_gen;
#[path = "../../crates/linda-cli/src/lakehouse_regtech_mls_gen.rs"]
mod lakehouse_regtech_mls_gen;
#[path = "../../crates/linda-cli/src/media_broadcast_jmap_gen.rs"]
mod media_broadcast_jmap_gen;
#[path = "../../crates/linda-cli/src/netsec_cxl_dora_gen.rs"]
mod netsec_cxl_dora_gen;
#[path = "../../crates/linda-cli/src/nuclear_seismic_uwb_gen.rs"]
mod nuclear_seismic_uwb_gen;
#[path = "../../crates/linda-cli/src/payments_attestation_grid_gen.rs"]
mod payments_attestation_grid_gen;
#[path = "../../crates/linda-cli/src/quic_lineage_gnss_gen.rs"]
mod quic_lineage_gnss_gen;
#[path = "../../crates/linda-cli/src/rail_quantum_otn_gen.rs"]
mod rail_quantum_otn_gen;
#[path = "../../crates/linda-cli/src/resilience_gen.rs"]
mod resilience_gen;
#[path = "../../crates/linda-cli/src/robotics_hft_mpc_gen.rs"]
mod robotics_hft_mpc_gen;
#[path = "../../crates/linda-cli/src/scada_genomics_dnssec_gen.rs"]
mod scada_genomics_dnssec_gen;
#[path = "../../crates/linda-cli/src/security_scale_audit_gen.rs"]
mod security_scale_audit_gen;
#[path = "../../crates/linda-cli/src/shedlock_federation_gen.rs"]
mod shedlock_federation_gen;
#[path = "../../crates/linda-cli/src/soap_fix_discovery_gen.rs"]
mod soap_fix_discovery_gen;
#[path = "../../crates/linda-cli/src/space_subsea_logistics_gen.rs"]
mod space_subsea_logistics_gen;
#[path = "../../crates/linda-cli/src/telco_spatial_zk_gen.rs"]
mod telco_spatial_zk_gen;
#[path = "../../crates/linda-cli/src/webrtc_bmc_fab_gen.rs"]
mod webrtc_bmc_fab_gen;

#[path = "../../crates/linda-cli/src/chaos_gen.rs"]
mod chaos_gen;

#[path = "../../crates/linda-cli/src/wasm_plugin_gen.rs"]
mod wasm_plugin_gen;

#[path = "../../crates/linda-cli/src/otelcol_gen.rs"]
mod otelcol_gen;

#[path = "../../crates/linda-cli/src/gateway_gen.rs"]
mod gateway_gen;

#[path = "../../crates/linda-cli/src/ci_gen.rs"]
mod ci_gen;

#[path = "../../crates/linda-cli/src/cilium_gen.rs"]
mod cilium_gen;

#[path = "../../crates/linda-cli/src/clean_scaffold.rs"]
mod clean_scaffold;

#[path = "../../crates/linda-cli/src/codegen.rs"]
mod codegen;

#[path = "../../crates/linda-cli/src/dragonfly_p2p_oci_gen.rs"]
mod dragonfly_p2p_oci_gen;

#[path = "../../crates/linda-cli/src/envoy_xdp_dataplane_gen.rs"]
mod envoy_xdp_dataplane_gen;

#[path = "../../crates/linda-cli/src/karpenter_vpa_gen.rs"]
mod karpenter_vpa_gen;

#[path = "../../crates/linda-cli/src/falco_tetragon_gen.rs"]
mod falco_tetragon_gen;

#[path = "../../crates/linda-cli/src/ffi_gen.rs"]
mod ffi_gen;

#[path = "../../crates/linda-cli/src/graphql_gen.rs"]
mod graphql_gen;

#[path = "../../crates/linda-cli/src/helm_gen.rs"]
mod helm_gen;

#[path = "../../crates/linda-cli/src/infra_gen.rs"]
mod infra_gen;

#[path = "../../crates/linda-cli/src/k8s_gen.rs"]
mod k8s_gen;

#[path = "../../crates/linda-cli/src/keda_gen.rs"]
mod keda_gen;

#[path = "../../crates/linda-cli/src/kyverno_opa_gen.rs"]
mod kyverno_opa_gen;

#[path = "../../crates/linda-cli/src/mesh_gen.rs"]
mod mesh_gen;

#[path = "../../crates/linda-cli/src/obs_gen.rs"]
mod obs_gen;

#[path = "../../crates/linda-cli/src/openapi_gen.rs"]
mod openapi_gen;

#[path = "../../crates/linda-cli/src/pitr_gen.rs"]
mod pitr_gen;

#[path = "../../crates/linda-cli/src/proto_gen.rs"]
mod proto_gen;

#[path = "../../crates/linda-cli/src/rollout_gen.rs"]
mod rollout_gen;

#[path = "../../crates/linda-cli/src/sbom_gen.rs"]
mod sbom_gen;

#[path = "../../crates/linda-cli/src/sdk_gen.rs"]
mod sdk_gen;

#[path = "../../crates/linda-cli/src/spiffe_spire_gen.rs"]
mod spiffe_spire_gen;

#[path = "../../crates/linda-cli/src/terraform_gen.rs"]
mod terraform_gen;

#[path = "../../crates/linda-cli/src/winget_gen.rs"]
mod winget_gen;

#[path = "../../crates/linda-cli/src/doctor.rs"]
mod doctor;

#[path = "../../crates/linda-cli/src/project.rs"]
mod project;

#[path = "../../crates/linda-cli/src/config.rs"]
mod config;

#[path = "../../crates/linda-cli/src/migration.rs"]
mod migration;

#[path = "../../crates/linda-cli/src/qr.rs"]
mod qr;

#[path = "../../crates/linda-cli/src/dev.rs"]
mod dev;

/// Last, so its `use super::…` resolves against the modules above exactly as it
/// does in the CLI's own crate root.
#[path = "../../crates/linda-cli/src/tests.rs"]
mod tests;

#[cfg(test)]
mod harness {
    //! Checks for the parts of the harness itself that the CLI's tests would
    //! otherwise take on faith.

    use linda_core::qr::{
        default_inverted_for_terminal, encode_with_options, terminal_panel, ErrorCorrection,
        QrOptions, QrRequest,
    };

    #[test]
    fn the_core_shim_carries_the_real_qr_encoder() {
        // Encoded by hand, the way the CLI's `--qr` does, so the harness proves
        // the real encoder is linked rather than something that merely compiles.
        let options = QrOptions {
            error_correction: ErrorCorrection::Low,
            ..QrOptions::default()
        };
        let code = encode_with_options("http://localhost:4200", options).expect("encodable");
        assert_eq!(code.size, 4 * code.version as usize + 17);
        assert!(code.dark_modules() > 0);
        assert!(code.to_svg(4, false).starts_with("<svg"));
        assert!(code.to_png(4, false).starts_with(&[0x89, b'P', b'N', b'G']));
        let panel = terminal_panel(
            "http://localhost:4200",
            options,
            default_inverted_for_terminal(),
            true,
        )
        .expect("panel");
        assert!(panel.contains("http://localhost:4200"), "{panel}");
        // The flags the CLI parses reach this type unchanged.
        let request = QrRequest {
            enabled: true,
            ascii: true,
            ..QrRequest::default()
        };
        assert!(request.enabled && request.ascii);
    }
}
