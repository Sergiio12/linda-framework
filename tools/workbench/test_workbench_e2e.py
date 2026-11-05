#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""End-to-End Automated Test Suite for the Linda Deep Framework Web Workbench."""

from __future__ import annotations

from http.server import ThreadingHTTPServer
import json
from pathlib import Path
import threading
import unittest
from urllib.error import HTTPError
from urllib.request import Request, urlopen
import sys

WORKBENCH_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(WORKBENCH_DIR))

from server import ACTUATOR_ENDPOINTS, WorkbenchRuntime, make_handler  # noqa: E402


class WorkbenchEndToEndTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.runtime = WorkbenchRuntime()
        cls.httpd = ThreadingHTTPServer(("127.0.0.1", 0), make_handler(cls.runtime))
        cls.port = cls.httpd.server_address[1]
        cls.base = f"http://127.0.0.1:{cls.port}"
        cls.thread = threading.Thread(target=cls.httpd.serve_forever, daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.httpd.shutdown()
        cls.httpd.server_close()

    def _get(self, path: str, headers: dict[str, str] | None = None) -> tuple[int, dict[str, str], str]:
        req = Request(f"{self.base}{path}", headers=headers or {})
        with urlopen(req, timeout=15) as resp:
            hdrs = {k.lower(): v for k, v in resp.headers.items()}
            return resp.status, hdrs, resp.read().decode("utf-8")

    def _post_json(self, path: str, payload: dict) -> tuple[int, dict[str, str], dict]:
        data = json.dumps(payload).encode("utf-8")
        req = Request(
            f"{self.base}{path}",
            data=data,
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        try:
            with urlopen(req, timeout=15) as resp:
                hdrs = {k.lower(): v for k, v in resp.headers.items()}
                return resp.status, hdrs, json.loads(resp.read().decode("utf-8"))
        except HTTPError as err:
            hdrs = {k.lower(): v for k, v in err.headers.items()}
            return err.code, hdrs, json.loads(err.read().decode("utf-8"))

    def test_static_frontend_is_iframe_safe_and_uses_only_relative_urls(self) -> None:
        status, hdrs, html = self._get("/", headers={"Host": "4321-preview-sandbox.e2b.app"})
        self.assertEqual(status, 200)
        self.assertNotIn("x-frame-options", hdrs)
        self.assertIn("Linda Framework · Deep Testing Workbench", html)

        js_status, _, app_js = self._get("/app.js")
        self.assertEqual(js_status, 200)
        self.assertNotIn("localhost", app_js)
        self.assertNotIn("127.0.0.1", app_js)

    def test_all_18_actuator_endpoints_and_prometheus_exposition(self) -> None:
        self.assertEqual(len(ACTUATOR_ENDPOINTS), 18)
        for ep in ACTUATOR_ENDPOINTS:
            status, hdrs, raw = self._get(ep)
            self.assertEqual(status, 200, ep)
            if ep == "/actuator/prometheus":
                self.assertIn("linda_http_requests_total", raw)
            else:
                self.assertIn("application/json", hdrs.get("content-type", ""))
                parsed = json.loads(raw)
                self.assertIsInstance(parsed, dict)

    def test_full_30_subsystem_smoke_suite_passes_end_to_end(self) -> None:
        status, _, body = self._post_json("/api/workbench/smoke-suite", {})
        self.assertEqual(status, 200)
        self.assertTrue(body["ok"], body)
        self.assertEqual(body["passed_count"], 36)
        self.assertEqual(body["total_count"], 36)

        st_ov, _, raw_ov = self._get("/api/workbench/overview")
        ov = json.loads(raw_ov)
        self.assertEqual(st_ov, 200)
        self.assertEqual(ov["stats"]["enterprise_autoconfigs"], 66)
        self.assertEqual(ov["stats"]["polyglot_sdks"], 63)
        self.assertEqual(ov["stats"]["cli_generators"], 64)
        self.assertEqual(ov["stats"]["migration_templates"], 64)
        self.assertEqual(ov["stats"]["mcp_tools"], 136)

    def test_modulith_gateway_bitemporal_and_initializr_preview_endpoints(self) -> None:
        st_mgb, _, mgb = self._post_json(
            "/api/workbench/modulith-gateway-bitemporal",
            {"inject_cycle": "false", "canary_weight_bps": "2500"},
        )
        self.assertEqual(st_mgb, 200)
        self.assertTrue(mgb["modulith_acyclic"])
        self.assertTrue(mgb["forbidden_edge_blocked"])
        self.assertEqual(mgb["forwarded_path"], "/internal/orders/ord-2026/confirm")
        self.assertEqual(mgb["as_of_valid1600_tx150"], "prima_anual=500_EUR")
        self.assertEqual(mgb["as_of_valid1600_tx250"], "prima_anual=425_EUR_bonificada")
        self.assertIn("0x98000015", mgb["win10_winsock2_c_snippet"])

        st_cyc, _, cyc = self._post_json(
            "/api/workbench/modulith-gateway-bitemporal",
            {"inject_cycle": "true"},
        )
        self.assertEqual(st_cyc, 200)
        self.assertFalse(cyc["modulith_acyclic"])

        st_init, _, init = self._post_json(
            "/api/workbench/initializr-preview",
            {"name": "demo-clean-api", "architecture": "clean", "db": "oracle"},
        )
        self.assertEqual(st_init, 200)
        self.assertTrue(init["ok"])
        self.assertGreaterEqual(init["file_count"], 12)
        paths = [f["path"] for f in init["files"]]
        self.assertTrue(any(p.startswith("src/domain/") for p in paths))
        self.assertTrue(any(p.startswith("src/application/") for p in paths))
        self.assertTrue(any(p.startswith("src/infrastructure/") for p in paths))
        self.assertTrue(any(p.startswith("src/presentation/") for p in paths))

    def test_validation_rfc9457_autoconfig_error_sql_injection_and_polyglot_sdk(self) -> None:
        # 1. Invalid payload returns HTTP 422 + application/problem+json
        st_bad, hdrs_bad, bad = self._post_json(
            "/api/workbench/validate",
            {
                "username": "a",
                "email": "bad",
                "website": "http://example..com:70000",
                "slug": "Bad_Slug",
                "tenant_uuid": "not-a-uuid",
                "age": "10",
            },
        )
        self.assertEqual(st_bad, 422)
        self.assertIn("application/problem+json", hdrs_bad.get("content-type", ""))
        self.assertEqual(len(bad["problem_details"]["errors"]), 6)

        # 2. Autoconfig typed invalid property surfaces cleanly without panicking
        st_ac, _, ac = self._post_json(
            "/api/workbench/autoconfig",
            {"properties": "linda.quotas.soft-warn-bps = 99999\n"},
        )
        self.assertEqual(st_ac, 200)
        self.assertFalse(ac["ok"])
        self.assertIn("linda.quotas.soft-warn-bps", ac["error"])

        # 3. Polyglot SDK generation for Smalltalk + Common Lisp + Prolog + Tcl 9.0 + MATLAB R2024b + COBOL 2023 + Fortran 2023 + Rust + Zig
        for lang, expected_ext in [
            ("smalltalk", ".st"),
            ("lisp", ".lisp"),
            ("prolog", ".pro"),
            ("tcl", ".tcl"),
            ("matlab", ".m"),
            ("cobol", ".cbl"),
            ("fortran", ".f90"),
            ("zig", ".zig"),
            ("rust", ".rs"),
        ]:
            st_sdk, _, sdk = self._post_json("/api/workbench/sdk-gen", {"target": lang})
            self.assertEqual(st_sdk, 200)
            self.assertTrue(sdk["ok"])
            self.assertTrue(sdk["files"][0]["filename"].endswith(expected_ext))

        # 4. Stream Binder + Durable Replay + Object ACL/Transit + Win10 Named-Pipe SDDL
        st_swa, _, swa = self._post_json(
            "/api/workbench/stream-workflow-acl",
            {"sql_engine": "oracle", "inject_nondeterminism": "false"},
        )
        self.assertEqual(st_swa, 200)
        self.assertTrue(swa["ok"])
        self.assertTrue(swa["replay_deterministic"])
        self.assertEqual(swa["side_effect_invocations"], 1)
        self.assertTrue(swa["acl_doctor_rw_allowed"])
        self.assertTrue(swa["acl_doctor_delete_denied"])
        self.assertEqual(swa["transit_rewrapped_prefix"], "vault:v2")
        self.assertTrue(swa["transit_decrypted_verified"])
        self.assertIn(":1", swa["dialect_insert_journal_sql"])
        self.assertEqual(swa["win10_pipe_mode_hex"], "0x00000008")
        self.assertIn("S:(ML;;NW;;;HI)", swa["win10_pipe_sddl"])

        st_nd, _, swa_nd = self._post_json(
            "/api/workbench/stream-workflow-acl",
            {"inject_nondeterminism": "true"},
        )
        self.assertEqual(st_nd, 200)
        self.assertFalse(swa_nd["replay_deterministic"])
        self.assertTrue(len(swa_nd["replay_error"]) > 0)

        # 5. ShedLock Fencing + GraphQL APQ/DataLoader + OIDC RFC 8693 + Win10 WFP Loopback
        st_sgo, _, sgo = self._post_json(
            "/api/workbench/scheduler-graphql-oidc",
            {"sql_engine": "oracle", "inject_graphql_attack": "false"},
        )
        self.assertEqual(st_sgo, 200)
        self.assertTrue(sgo["ok"])
        self.assertTrue(sgo["stale_fencing_blocked"])
        self.assertTrue(sgo["active_fencing_valid"])
        self.assertEqual(sgo["dag_parallel_waves"], 3)
        self.assertTrue(sgo["graphql_allowed"])
        self.assertEqual(sgo["dataloader_sql_batches"], 1)
        self.assertTrue(sgo["oidc_previous_kid_grace_verified"])
        self.assertEqual(sgo["rfc8693_delegated_actor"], "svc:graphql-gateway")
        self.assertIn(":5", sgo["dialect_fenced_takeover_sql"])
        self.assertEqual(sgo["win10_wfp_layer"], "FWPM_LAYER_ALE_AUTH_CONNECT_V4")

        st_atk, _, sgo_atk = self._post_json(
            "/api/workbench/scheduler-graphql-oidc",
            {"inject_graphql_attack": "true"},
        )
        self.assertEqual(st_atk, 200)
        self.assertFalse(sgo_atk["graphql_allowed"])
        self.assertTrue(len(sgo_atk["graphql_error"]) > 0)

        # 6. MVCC {cipher} Config Bus + RSocket/STOMP + OMG DMN 1.4 + Win10 DPAPI/TPM 2.0
        st_crd, _, crd = self._post_json(
            "/api/workbench/config-rsocket-dmn",
            {"sql_engine": "oracle", "inject_dmn_overlap": "false"},
        )
        self.assertEqual(st_crd, 200)
        self.assertTrue(crd["ok"])
        self.assertTrue(crd["cipher_cut_and_paste_blocked"])
        self.assertTrue(crd["secret_redacted_in_diff"])
        self.assertTrue(crd["rolled_back_secret_verified"])
        self.assertTrue(crd["backpressure_zero_credit_blocked"])
        self.assertTrue(crd["rsocket_reclaimed_zero_leaks"])
        self.assertEqual(crd["stomp_matched_subscribers"], 2)
        self.assertTrue(crd["dmn_valid"])
        self.assertEqual(crd["dmn_selected_label"], "AUTO_APPROVE")
        self.assertIn(":2", crd["dialect_stomp_scan_sql"])
        self.assertEqual(crd["win10_dpapi_flags_hex"], "0x00000005")
        self.assertEqual(crd["win10_cng_provider"], "Microsoft Platform Crypto Provider")

        st_ovl, _, crd_ovl = self._post_json(
            "/api/workbench/config-rsocket-dmn",
            {"inject_dmn_overlap": "true"},
        )
        self.assertEqual(st_ovl, 200)
        self.assertFalse(crd_ovl["dmn_valid"])
        self.assertTrue(len(crd_ovl["dmn_error"]) > 0)

        # 7. LDAP RFC 4515 + SAML 2.0 XSW/SPNEGO + AMQP Quorum + HAL-FORMS + Win10 SSPI EPA
        st_iah, _, iah = self._post_json(
            "/api/workbench/identity-amqp-hateoas",
            {"sql_engine": "oracle", "inject_saml_xsw": "false", "order_state": "PENDING"},
        )
        self.assertEqual(st_iah, 200)
        self.assertTrue(iah["ok"])
        self.assertTrue(iah["ldap_injection_neutralized"])
        self.assertTrue(iah["saml_valid"])
        self.assertTrue(iah["saml_replay_blocked"])
        self.assertTrue(iah["spnego_epa_verified"])
        self.assertTrue(iah["amqp_dedup_blocked"])
        self.assertEqual(iah["amqp_confirm_watermark"], 2)
        self.assertEqual(iah["amqp_poison_dlq"], "q.sepa.dlq")
        self.assertEqual(iah["hal_affordances_count"], 1)
        self.assertIn(":3", iah["dialect_amqp_scan_sql"])
        self.assertEqual(iah["win10_sspi_flags_hex"], "0x0000000E")
        self.assertEqual(iah["win10_secbuffer_cbt"], 14)

        st_xsw, _, iah_xsw = self._post_json(
            "/api/workbench/identity-amqp-hateoas",
            {"inject_saml_xsw": "true"},
        )
        self.assertEqual(st_xsw, 200)
        self.assertFalse(iah_xsw["saml_valid"])
        self.assertTrue(len(iah_xsw["saml_error"]) > 0)

        # 8. SOAP 1.2 WS-Security/MTOM + FIX 4.4/ISO 20022 + Locality Discovery + Win10 CET/ACG
        st_sfd, _, sfd = self._post_json(
            "/api/workbench/soap-fix-discovery",
            {"sql_engine": "oracle", "inject_soap_xxe": "false"},
        )
        self.assertEqual(st_sfd, 200)
        self.assertTrue(sfd["ok"])
        self.assertTrue(sfd["soap_valid"])
        self.assertTrue(sfd["soap_nonce_replay_blocked"])
        self.assertEqual(sfd["mtom_total_bytes"], 4096)
        self.assertTrue(sfd["fix_gap_detected"])
        self.assertTrue(sfd["fix_poss_dup_accepted"])
        self.assertTrue(sfd["iso20022_valid"])
        self.assertEqual(sfd["discovery_selected_tier"], "SameAvailabilityZone")
        self.assertTrue(sfd["discovery_self_preservation_triggered"])
        self.assertIn(":3", sfd["dialect_fix_resend_sql"])
        self.assertEqual(sfd["win10_cet_policy_id"], 15)
        self.assertEqual(sfd["win10_acg_policy_id"], 2)

        st_xxe, _, sfd_xxe = self._post_json(
            "/api/workbench/soap-fix-discovery",
            {"inject_soap_xxe": "true"},
        )
        self.assertEqual(st_xxe, 200)
        self.assertFalse(sfd_xxe["soap_valid"])
        self.assertTrue(len(sfd_xxe["soap_error"]) > 0)

        # 9. Industrial IoT (MQTT5/CoAP/OPC UA) + FHIR/HL7v2/X12 EDI + NIST PQC + Win10 VBS KeyGuard
        st_iep, _, iep = self._post_json(
            "/api/workbench/iot-edi-pqc",
            {"sql_engine": "oracle", "target_patient_id": "pat-1001", "pqc_suite": "X25519MLKEM768"},
        )
        self.assertEqual(st_iep, 200)
        self.assertTrue(iep["ok"])
        self.assertTrue(iep["mqtt_shared_round_robin"])
        self.assertTrue(iep["mqtt_qos2_dup_suppressed"])
        self.assertTrue(iep["coap_con_dedup_verified"])
        self.assertEqual(iep["coap_assembled_bytes"], 20)
        self.assertTrue(iep["opcua_jitter_suppressed"])
        self.assertTrue(iep["opcua_spike_reported"])
        self.assertTrue(iep["opcua_replay_blocked"])
        self.assertTrue(iep["fhir_authorized"])
        self.assertTrue(iep["fhir_bundle_valid"])
        self.assertTrue(iep["hl7_mllp_msa_aa"])
        self.assertTrue(iep["x12_interchange_valid"])
        self.assertTrue(iep["pqc_suite_accepted"])
        self.assertTrue(iep["mldsa65_conjunctive_verified"])
        self.assertIn(":1", iep["dialect_pqc_keys_sql"])
        self.assertEqual(iep["win10_vbs_flag_hex"], "0x00020000")

        st_bola, _, iep_bola = self._post_json(
            "/api/workbench/iot-edi-pqc",
            {"target_patient_id": "pat-9999", "pqc_suite": "RSA-2048"},
        )
        self.assertEqual(st_bola, 200)
        self.assertFalse(iep_bola["fhir_authorized"])
        self.assertFalse(iep_bola["pqc_suite_accepted"])

        # 10. ISO 8583 / 3GPP Diameter OCS + RATS TEE / SD-JWT + OCPP 2.0.1 / IEC 61850 GOOSE + Win10 LPAC
        st_pag, _, pag = self._post_json(
            "/api/workbench/payments-attestation-grid",
            {"sql_engine": "oracle", "tcb_svn": "21", "inject_dukpt_replay": "false"},
        )
        self.assertEqual(st_pag, 200)
        self.assertTrue(pag["ok"])
        self.assertTrue(pag["iso8583_roundtrip_ok"])
        self.assertEqual(pag["pci_dss_masked_pan"], "453201******0366")
        self.assertTrue(pag["dukpt_accepted"])
        self.assertTrue(pag["diameter_fui_redirect"])
        self.assertTrue(pag["tee_attested"])
        self.assertTrue(pag["eat_token_id"].startswith("eat_"))
        self.assertTrue(pag["sd_jwt_verified"])
        self.assertEqual(pag["ocpp_clamped_deci_amps"], 250)
        self.assertTrue(pag["ocpp_v2g_accepted"])
        self.assertTrue(pag["goose_trip_accepted"])
        self.assertIn(":1", pag["dialect_tee_attestations_sql"])
        self.assertEqual(pag["win10_lpac_policy_attr_hex"], "0x00020012")

        st_pag_atk, _, pag_atk = self._post_json(
            "/api/workbench/payments-attestation-grid",
            {"tcb_svn": "4", "inject_dukpt_replay": "true"},
        )
        self.assertEqual(st_pag_atk, 200)
        self.assertFalse(pag_atk["dukpt_accepted"])
        self.assertFalse(pag_atk["tee_attested"])

        # 11. AUTOSAR CAN-FD / CCSDS Space + Sigstore Rekor / SLSA / QTSA + 5G O-RAN PTP / PFCP + Win10 PHC
        st_aso, _, aso = self._post_json(
            "/api/workbench/avionics-supplychain-oran",
            {"sql_engine": "oracle", "ptp_t2_offset_ns": "900", "inject_secoc_replay": "false"},
        )
        self.assertEqual(st_aso, 200)
        self.assertTrue(aso["ok"])
        self.assertTrue(aso["secoc_accepted"])
        self.assertTrue(aso["someip_roundtrip_ok"])
        self.assertTrue(aso["someip_sd_active"])
        self.assertEqual(aso["ccsds_crc16_hex"], "0x29B1")
        self.assertTrue(aso["ccsds_wraparound_ok"])
        self.assertTrue(aso["rekor_verified"])
        self.assertTrue(aso["slsa_verified"])
        self.assertTrue(aso["qtsa_verified"])
        self.assertEqual(aso["ptp_offset_ns"], 400)
        self.assertTrue(aso["ptp_phase_locked"])
        self.assertEqual(aso["pfcp_green_packets"], 1)
        self.assertTrue(aso["oran_conflict_blocked"])
        self.assertIn(":1", aso["dialect_pfcp_sessions_sql"])
        self.assertEqual(aso["win10_sio_timestamping_hex"], "0x980000EB")

        st_aso_atk, _, aso_atk = self._post_json(
            "/api/workbench/avionics-supplychain-oran",
            {"ptp_t2_offset_ns": "9500", "inject_secoc_replay": "true"},
        )
        self.assertEqual(st_aso_atk, 200)
        self.assertFalse(aso_atk["secoc_accepted"])
        self.assertFalse(aso_atk["ptp_phase_locked"])

        # 12. Knowledge Graph search + 100 MCP tools + SAP ABAP & IEEE 1800 SystemVerilog SDK generation
        st_abap, _, abap_res = self._post_json("/api/workbench/sdk-gen", {"target": "abap"})
        self.assertEqual(st_abap, 200)
        self.assertTrue(abap_res["ok"])
        self.assertIn("CLASS zcl_linda_api_client DEFINITION", abap_res["files"][0]["code"])

        st_sv, _, sv_res = self._post_json("/api/workbench/sdk-gen", {"target": "systemverilog"})
        self.assertEqual(st_sv, 200)
        self.assertTrue(sv_res["ok"])
        self.assertIn("package linda_api_client_pkg;", sv_res["files"][0]["code"])

        st_nix, _, nix_res = self._post_json("/api/workbench/sdk-gen", {"target": "nix"})
        self.assertEqual(st_nix, 200)
        self.assertTrue(nix_res["ok"])
        self.assertTrue(nix_res["files"][0]["filename"].endswith("linda-api-client.nix"))
        self.assertIn("x-linda-c2pa-manifest", nix_res["files"][0]["code"])

        # 13. C2PA/JUMBF Provenance + SMPTE ST 2110/SCTE-35/RIST + RFC 8620 JMAP/CalDAV/Sieve + Win10 D3D11/DXGI
        st_mbj, _, mbj = self._post_json(
            "/api/workbench/media-broadcast-jmap",
            {"sql_engine": "oracle", "burst_packets": "12", "inject_c2pa_tamper": "false"},
        )
        self.assertEqual(st_mbj, 200)
        self.assertTrue(mbj["ok"])
        self.assertTrue(mbj["jumbf_ok"])
        self.assertTrue(mbj["eu_ai_act_blocked_undisclosed"])
        self.assertTrue(mbj["c2pa_verified"])
        self.assertTrue(mbj["st2110_srd_roundtrip_ok"])
        self.assertTrue(mbj["vrx_compliant"])
        self.assertTrue(mbj["scte35_roundtrip_ok"])
        self.assertTrue(mbj["rist_arq_gap_detected"])
        self.assertTrue(mbj["jmap_delta_collapsed_ok"])
        self.assertEqual(mbj["caldav_booked"], 2)
        self.assertTrue(mbj["caldav_conflict_blocked"])
        self.assertTrue(mbj["sieve_vacation_loop_suppressed"])
        self.assertIn(":1", mbj["dialect_jmap_sql"])
        self.assertEqual(mbj["win10_d3d11_video_hex"], "0x00000800")
        self.assertEqual(mbj["win10_dxgi_waitable_hex"], "0x00000040")

        st_mbj_atk, _, mbj_atk = self._post_json(
            "/api/workbench/media-broadcast-jmap",
            {"burst_packets": "24", "inject_c2pa_tamper": "true"},
        )
        self.assertEqual(st_mbj_atk, 200)
        self.assertFalse(mbj_atk["c2pa_verified"])
        self.assertFalse(mbj_atk["vrx_compliant"])

        st_g, _, raw_g = self._get("/api/workbench/graph-search?q=C2paClaimManifestVerifier")
        g = json.loads(raw_g)
        self.assertEqual(st_g, 200)
        self.assertGreater(g["count"], 0)

        # 14. Lean 4 SDK + 3GPP 5G SA SBA/NAS-5GS/CAMARA + OGC WKB/Hilbert/ISOBUS + ZK Pedersen/RangeProof16/IVMS101 + Win10 AF_HYPERV/VBS
        st_lean, _, lean_res = self._post_json("/api/workbench/sdk-gen", {"target": "lean"})
        self.assertEqual(st_lean, 200)
        self.assertTrue(lean_res["ok"])
        self.assertTrue(lean_res["files"][0]["filename"].endswith("LindaApiClient.lean"))
        self.assertIn("validLen : header.length = 55", lean_res["files"][0]["code"])

        st_tsz, _, tsz = self._post_json(
            "/api/workbench/telco-spatial-zk",
            {"sql_engine": "mssql", "nas_count": "11", "inject_zk_replay": "false"},
        )
        self.assertEqual(st_tsz, 200)
        self.assertTrue(tsz["ok"])
        self.assertTrue(tsz["supi_blocked"])
        self.assertTrue(tsz["suci_valid"])
        self.assertTrue(tsz["nas_count_accepted"])
        self.assertEqual(tsz["camara_5qi"], 7)
        self.assertTrue(tsz["wkb_roundtrip_ok"])
        self.assertTrue(tsz["rfc7946_cw_rejected"])
        self.assertEqual(tsz["geofence_hit_count"], 1)
        self.assertEqual(tsz["isobus_rpm_deci"], 18000)
        self.assertTrue(tsz["range_proofs_valid"])
        self.assertTrue(tsz["zk_transfer_verified"])
        self.assertIn("@P1", tsz["dialect_zk_sql"])
        self.assertEqual(tsz["win10_af_hyperv"], 34)
        self.assertEqual(tsz["win10_vbs_enclave_hex"], "0x00000010")

        st_tsz_atk, _, tsz_atk = self._post_json(
            "/api/workbench/telco-spatial-zk",
            {"nas_count": "10", "inject_zk_replay": "true"},
        )
        self.assertEqual(st_tsz_atk, 200)
        self.assertFalse(tsz_atk["nas_count_accepted"])
        self.assertFalse(tsz_atk["zk_transfer_verified"])

        st_g53, _, raw_g53 = self._get("/api/workbench/graph-search?q=PedersenConfidentialBalanceEngine")
        g53 = json.loads(raw_g53)
        self.assertEqual(st_g53, 200)
        self.assertGreater(g53["count"], 0)

        # 15. Idris 2 QTT SDK + Arrow/Parquet/Iceberg v2 + XBRL/FRTB/EMIR + MLS RFC 9420/OHTTP/PrivacyPass + Win10 StorNVMe
        st_idr, _, idr_res = self._post_json("/api/workbench/sdk-gen", {"target": "idris"})
        self.assertEqual(st_idr, 200)
        self.assertTrue(idr_res["ok"])
        self.assertTrue(idr_res["files"][0]["filename"].endswith("LindaApiClient.idr"))
        self.assertIn("(1 _ : LinearHttpSession)", idr_res["files"][0]["code"])

        st_lrm, _, lrm = self._post_json(
            "/api/workbench/lakehouse-regtech-mls",
            {"sql_engine": "oracle", "iceberg_expected_seq": "0", "inject_privacy_pass_replay": "false"},
        )
        self.assertEqual(st_lrm, 200)
        self.assertTrue(lrm["ok"])
        self.assertTrue(lrm["arrow_roundtrip_ok"])
        self.assertTrue(lrm["parquet_pruned_absent"])
        self.assertTrue(lrm["iceberg_cas_accepted"])
        self.assertEqual(lrm["iceberg_live_rows"], 9965)
        self.assertTrue(lrm["xbrl_balanced"])
        self.assertEqual(lrm["frtb_es_minor"], 200000)
        self.assertEqual(lrm["saccr_ead_minor"], 420000)
        self.assertTrue(lrm["emir_valid"])
        self.assertEqual(lrm["mls_direct_path"], [5, 3, 7])
        self.assertEqual(lrm["mls_epoch"], 3)
        self.assertTrue(lrm["ohttp_ok"])
        self.assertTrue(lrm["privacy_pass_accepted"])
        self.assertIn(":1", lrm["dialect_iceberg_sql"])
        self.assertEqual(lrm["win10_stornvme_ioctl_hex"], "0x002DD380")
        self.assertEqual(lrm["win10_direct_flags_hex"], "0xC0000000")

        st_lrm_atk, _, lrm_atk = self._post_json(
            "/api/workbench/lakehouse-regtech-mls",
            {"iceberg_expected_seq": "99", "inject_privacy_pass_replay": "true"},
        )
        self.assertEqual(st_lrm_atk, 200)
        self.assertFalse(lrm_atk["iceberg_cas_accepted"])
        self.assertFalse(lrm_atk["privacy_pass_accepted"])

        st_g54, _, raw_g54 = self._get("/api/workbench/graph-search?q=IcebergV2SnapshotCatalog")
        g54 = json.loads(raw_g54)
        self.assertEqual(st_g54, 200)
        self.assertGreater(g54["count"], 0)

        # 16. Agda 2.6.4+ SDK + BGP-4/RPKI ROV/IPFIX + RoCEv2/NVMe-oF/CXL 3.0 + EU DORA/NIS2/OSCAL/CVSS v4.0 + Win10 NDv2 RDMA
        st_agda, _, agda_res = self._post_json("/api/workbench/sdk-gen", {"target": "agda"})
        self.assertEqual(st_agda, 200)
        self.assertTrue(agda_res["ok"])
        self.assertTrue(agda_res["files"][0]["filename"].endswith("LindaApiClient.agda"))
        self.assertIn("{-# OPTIONS --without-K #-}", agda_res["files"][0]["code"])

        st_ncd, _, ncd = self._post_json(
            "/api/workbench/netsec-cxl-dora",
            {"sql_engine": "oracle", "announced_prefix_len": "23", "dora_elapsed_hours": "2"},
        )
        self.assertEqual(st_ncd, 200)
        self.assertTrue(ncd["ok"])
        self.assertTrue(ncd["rpki_rov_valid"])
        self.assertTrue(ncd["bgp_route_accepted"])
        self.assertTrue(ncd["ipfix_roundtrip_ok"])
        self.assertTrue(ncd["rocev2_psn_wrapped_ok"])
        self.assertTrue(ncd["nvmeof_crc32c_ok"])
        self.assertEqual(ncd["cxl_promoted"], 1)
        self.assertEqual(ncd["cxl_demoted"], 1)
        self.assertTrue(ncd["cxl_hot_in_ddr5"])
        self.assertTrue(ncd["dora_sla_compliant"])
        self.assertTrue(ncd["oscal_ato_granted"])
        self.assertEqual(ncd["cvss_tenth"], 100)
        self.assertTrue(ncd["cvss_is_critical"])
        self.assertIn(":1", ncd["dialect_dora_sql"])
        self.assertEqual(ncd["win10_ndv2_in_order_dma_hex"], "0x00000001")
        self.assertEqual(ncd["win10_rocev2_pfc_priority"], 3)

        st_ncd_atk, _, ncd_atk = self._post_json(
            "/api/workbench/netsec-cxl-dora",
            {"announced_prefix_len": "24", "dora_elapsed_hours": "6"},
        )
        self.assertEqual(st_ncd_atk, 200)
        self.assertFalse(ncd_atk["rpki_rov_valid"])
        self.assertFalse(ncd_atk["bgp_route_accepted"])
        self.assertTrue(ncd_atk["dora_initial_overdue"])

        st_g55, _, raw_g55 = self._get("/api/workbench/graph-search?q=RpkiRovPrefixTable")
        g55 = json.loads(raw_g55)
        self.assertEqual(st_g55, 200)
        self.assertGreater(g55["count"], 0)

        # 17. Rocq Prover 9.0 SDK + QUIC v1/HTTP3/QPACK/WebTransport + OpenLineage v2/ODCS/WAP + RTCM 3.3/RAIM/DR + Win10 MsQuic
        st_rocq, _, rocq_res = self._post_json("/api/workbench/sdk-gen", {"target": "rocq"})
        self.assertEqual(st_rocq, 200)
        self.assertTrue(rocq_res["ok"])
        self.assertTrue(rocq_res["files"][0]["filename"].endswith("LindaApiRocqClient.v"))
        self.assertIn("tp_valid_len_55 : String.length tp_header = 55%nat", rocq_res["files"][0]["code"])

        st_qlg, _, qlg = self._post_json(
            "/api/workbench/quic-lineage-gnss",
            {"sql_engine": "oracle", "null_violations_bps": "15", "tamper_rtcm_crc": "false"},
        )
        self.assertEqual(st_qlg, 200)
        self.assertTrue(qlg["ok"])
        self.assertTrue(qlg["quic_initial_roundtrip_ok"])
        self.assertEqual(qlg["quic_pto_micros"], 260000)
        self.assertTrue(qlg["qpack_hol_protected_ok"])
        self.assertEqual(qlg["quarter_stream_id"], 18)
        self.assertTrue(qlg["webtransport_datagram_ok"])
        self.assertTrue(qlg["openlineage_zero_pii_leak"])
        self.assertTrue(qlg["odcs_backward_compatible"])
        self.assertTrue(qlg["wap_promoted"])
        self.assertTrue(qlg["rtcm3_crc24q_valid"])
        self.assertTrue(qlg["raim_integrity_ok"])
        self.assertEqual(qlg["raim_excluded_prn"], 24)
        self.assertTrue(qlg["dr_tunnel_holdover_ok"])
        self.assertIn(":1", qlg["dialect_gnss_sql"])
        self.assertTrue(qlg["win10_msquic_valid"])
        self.assertEqual(qlg["win10_msquic_api_version"], 2)

        st_qlg_atk, _, qlg_atk = self._post_json(
            "/api/workbench/quic-lineage-gnss",
            {"null_violations_bps": "180", "tamper_rtcm_crc": "true"},
        )
        self.assertEqual(st_qlg_atk, 200)
        self.assertFalse(qlg_atk["wap_promoted"])
        self.assertFalse(qlg_atk["rtcm3_crc24q_valid"])

        st_g56, _, raw_g56 = self._get("/api/workbench/graph-search?q=QuicV1VarIntAndHeaderCodec")
        g56 = json.loads(raw_g56)
        self.assertEqual(st_g56, 200)
        self.assertGreater(g56["count"], 0)

        # 18. Project Everest F* SDK + Carrier WebRTC ICE/STUN/SRTP + Redfish/SPDM/CDU + SEMI HSMS/GEM/SPC + Win10 qWAVE
        st_fst, _, fst_res = self._post_json("/api/workbench/sdk-gen", {"target": "fstar"})
        self.assertEqual(st_fst, 200)
        self.assertTrue(fst_res["ok"])
        self.assertTrue(fst_res["files"][0]["filename"].endswith("LindaApiClient.fst"))
        self.assertIn("strlen s = 55", fst_res["files"][0]["code"])

        st_wbf, _, wbf = self._post_json(
            "/api/workbench/webrtc-bmc-fab",
            {"sql_engine": "oracle", "spc_sample_pm": "14120", "tamper_spdm_hash": "false"},
        )
        self.assertEqual(st_wbf, 200)
        self.assertTrue(wbf["ok"])
        self.assertTrue(wbf["stun_fingerprint_ok"])
        self.assertTrue(wbf["turn_channel_ok"])
        self.assertTrue(wbf["ice_symmetric_pair_ok"])
        self.assertTrue(wbf["srtp_replay_blocked"])
        self.assertTrue(wbf["srtp_roc_rollover_ok"])
        self.assertTrue(wbf["dcep_open_ok"])
        self.assertTrue(wbf["spdm_attested_ok"])
        self.assertTrue(wbf["redfish_etag_reset_ok"])
        self.assertTrue(wbf["ipmi_rmcp_plus_ok"])
        self.assertTrue(wbf["cdu_condensation_safe"])
        self.assertEqual(wbf["cdu_pue_milli"], 1080)
        self.assertTrue(wbf["hsms_secs2_roundtrip_ok"])
        self.assertTrue(wbf["gem_lot_started_ok"])
        self.assertEqual(wbf["wafer_yield_bps"], 9000)
        self.assertTrue(wbf["spc_in_control"])
        self.assertIn(":1", wbf["dialect_wafer_spc_sql"])
        self.assertTrue(wbf["win10_qwave_valid"])
        self.assertEqual(wbf["win10_qwave_dscp_ef"], 46)

        st_wbf_atk, _, wbf_atk = self._post_json(
            "/api/workbench/webrtc-bmc-fab",
            {"spc_sample_pm": "14900", "tamper_spdm_hash": "true"},
        )
        self.assertEqual(st_wbf_atk, 200)
        self.assertFalse(wbf_atk["spc_in_control"])
        self.assertFalse(wbf_atk["spdm_attested_ok"])

        st_g57, _, raw_g57 = self._get("/api/workbench/graph-search?q=StunTurnRfc8489Codec")
        g57 = json.loads(raw_g57)
        self.assertEqual(st_g57, 200)
        self.assertGreater(g57["count"], 0)

        # 19. AWS Dafny 4.9+ SDK + Substation SCADA DNP3/Modbus/PMU + Genomics SAM/VCF/CRISPR + DNSSEC/DANE/CT + Win10 DirectML
        st_dfy, _, dfy_res = self._post_json("/api/workbench/sdk-gen", {"target": "dafny"})
        self.assertEqual(st_dfy, 200)
        self.assertTrue(dfy_res["ok"])
        self.assertTrue(dfy_res["files"][0]["filename"].endswith("LindaApiClient.dfy"))
        self.assertIn("|tp| == 55", dfy_res["files"][0]["code"])

        st_sgd, _, sgd = self._post_json(
            "/api/workbench/scada-genomics-dnssec",
            {"sql_engine": "oracle", "pmu_rocof_mhz_s": "-40", "tamper_dane_spki": "false"},
        )
        self.assertEqual(st_sgd, 200)
        self.assertTrue(sgd["ok"])
        self.assertTrue(sgd["modbus_firewall_ok"])
        self.assertTrue(sgd["dnp3_crc16_ok"])
        self.assertTrue(sgd["dnp3_sbo_sav5_ok"])
        self.assertTrue(sgd["pmu_crc_verified"])
        self.assertEqual(sgd["pmu_verdict"], "NOMINAL_GRID_SYNC")
        self.assertTrue(sgd["sam_q30_ok"])
        self.assertTrue(sgd["vcf_left_aligned_ok"])
        self.assertTrue(sgd["hwe_equilibrium_ok"])
        self.assertEqual(sgd["crispr_specificity_bps"], 10000)
        self.assertTrue(sgd["crispr_clinical_safe"])
        self.assertTrue(sgd["dns_name_and_loop_guard_ok"])
        self.assertTrue(sgd["dane_tlsa_ok"])
        self.assertTrue(sgd["ct_operator_diversity_ok"])
        self.assertIn(":1", sgd["dialect_scada_rocof_sql"])
        self.assertTrue(sgd["win10_directml_valid"])
        self.assertEqual(sgd["win10_directml_feature_level_hex"], "0x00005000")

        st_sgd_atk, _, sgd_atk = self._post_json(
            "/api/workbench/scada-genomics-dnssec",
            {"pmu_rocof_mhz_s": "-1450", "tamper_dane_spki": "true"},
        )
        self.assertEqual(st_sgd_atk, 200)
        self.assertEqual(sgd_atk["pmu_verdict"], "ROCOF_ANTI_ISLANDING_TRIP")
        self.assertFalse(sgd_atk["dane_tlsa_ok"])

        st_g58, _, raw_g58 = self._get("/api/workbench/graph-search?q=Dnp3SecureAuthV5OutstationGuard")
        g58 = json.loads(raw_g58)
        self.assertEqual(st_g58, 200)
        self.assertGreater(g58["count"], 0)

        # 20. Lamport TLA+ SDK + ERTMS/ETCS & CBTC SIL-4 + Quantum QEC/QKD/OpenQASM 3 + Optical OTN/DWDM/SyncE + Win10 FltMgr
        st_tla, _, tla_res = self._post_json("/api/workbench/sdk-gen", {"target": "tlaplus"})
        self.assertEqual(st_tla, 200)
        self.assertTrue(tla_res["ok"])
        self.assertTrue(tla_res["files"][0]["filename"].endswith("LindaApiClient.tla"))
        self.assertIn("W3cTraceparentExactLen == 55", tla_res["files"][0]["code"])

        st_rqo, _, rqo = self._post_json(
            "/api/workbench/rail-quantum-otn",
            {"sql_engine": "oracle", "eoa_distance_mm": "5000000", "qkd_eve_errors": "2"},
        )
        self.assertEqual(st_rqo, 200)
        self.assertTrue(rqo["ok"])
        self.assertTrue(rqo["eurobalise_ok"])
        self.assertTrue(rqo["euroradio_ok"])
        self.assertEqual(rqo["cbtc_verdict"], "NORMAL_INDICATION_CURVE")
        self.assertTrue(rqo["sil4_interlocking_ok"])
        self.assertTrue(rqo["surface_qec_ok"])
        self.assertTrue(rqo["qkd_session_ok"])
        self.assertTrue(rqo["openqasm3_ok"])
        self.assertTrue(rqo["g709_otu4_ok"])
        self.assertTrue(rqo["flexgrid_dwdm_ok"])
        self.assertTrue(rqo["synce_prc_ok"])
        self.assertIn(":1", rqo["dialect_rail_ebi_sql"])
        self.assertTrue(rqo["win10_fltmgr_valid"])
        self.assertEqual(rqo["win10_flt_port_access_hex"], "0x001F0001")

        st_rqo_atk, _, rqo_atk = self._post_json(
            "/api/workbench/rail-quantum-otn",
            {"eoa_distance_mm": "3200000", "qkd_eve_errors": "25"},
        )
        self.assertEqual(st_rqo_atk, 200)
        self.assertEqual(rqo_atk["cbtc_verdict"], "VITAL_EMERGENCY_BRAKE_INTERVENTION")
        self.assertFalse(rqo_atk["qkd_session_ok"])

        st_g59, _, raw_g59 = self._get(
            "/api/workbench/graph-search?q=CbtcSafeBrakingAndVitalInterlockingEngine"
        )
        g59 = json.loads(raw_g59)
        self.assertEqual(st_g59, 200)
        self.assertGreater(g59["count"], 0)

        # 21. Isabelle/HOL 2025 SDK + Nuclear IEC 61513/EPICS/ICRP 103 + Seismic EEW/SHM/DART + LoRaWAN/FiRa UWB/ISO 7816-4 + Win10 WinSCard
        st_thy, _, thy_res = self._post_json("/api/workbench/sdk-gen", {"target": "isabelle"})
        self.assertEqual(st_thy, 200)
        self.assertTrue(thy_res["ok"])
        self.assertTrue(thy_res["files"][0]["filename"].endswith("LindaApiClient.thy"))
        self.assertIn("rfc9457_problem_floor_soundness", thy_res["files"][0]["code"])

        st_nsu, _, nsu = self._post_json(
            "/api/workbench/nuclear-seismic-uwb",
            {"sql_engine": "oracle", "rps_flux_deci_pct": "1015", "uwb_sts_fom_pct": "92"},
        )
        self.assertEqual(st_nsu, 200)
        self.assertTrue(nsu["ok"])
        self.assertEqual(nsu["rps_verdict"], "NOMINAL_CORE_OPERATION")
        self.assertTrue(nsu["epics_pva_ok"])
        self.assertTrue(nsu["icrp103_dosimetry_ok"])
        self.assertTrue(nsu["seismic_eew_ok"])
        self.assertTrue(nsu["bridge_shm_ok"])
        self.assertTrue(nsu["dart_tsunami_detected"])
        self.assertTrue(nsu["lorawan_ok"])
        self.assertTrue(nsu["uwb_secure_ok"])
        self.assertTrue(nsu["iso7816_apdu_ok"])
        self.assertIn(":1", nsu["dialect_nuclear_scram_sql"])
        self.assertTrue(nsu["win10_winscard_valid"])
        self.assertEqual(nsu["win10_scard_protocol_t1_hex"], "0x00000002")

        st_nsu_atk, _, nsu_atk = self._post_json(
            "/api/workbench/nuclear-seismic-uwb",
            {"rps_flux_deci_pct": "1120", "uwb_sts_fom_pct": "45"},
        )
        self.assertEqual(st_nsu_atk, 200)
        self.assertEqual(nsu_atk["rps_verdict"], "REACTOR_SCRAM_CONTROL_ROD_DROP")
        self.assertFalse(nsu_atk["uwb_secure_ok"])

        st_g60, _, raw_g60 = self._get(
            "/api/workbench/graph-search?q=Iec61513TwoOutOfFourReactorTripVoter"
        )
        g60 = json.loads(raw_g60)
        self.assertEqual(st_g60, 200)
        self.assertGreater(g60["count"], 0)

        # 22. Alloy 6.1 Kodkod SDK + Aviation ADS-B/TCAS/RVSM + Medical IEC 60601/ARDSNet/AID + Automotive DoIP/UDS/XCP + Win10 WinUSB
        st_als, _, als_res = self._post_json("/api/workbench/sdk-gen", {"target": "alloy"})
        self.assertEqual(st_als, 200)
        self.assertTrue(als_res["ok"])
        self.assertTrue(als_res["files"][0]["filename"].endswith("LindaApiClient.als"))
        self.assertIn("NoUnclassifiedErrorStatus", als_res["files"][0]["code"])

        st_amu, _, amu = self._post_json(
            "/api/workbench/aviation-medical-uds",
            {
                "sql_engine": "oracle",
                "tcas_slant_range_m": "14000",
                "cgm_glucose_mg_dl": "125",
                "xcp_write_rom_attack": "false",
            },
        )
        self.assertEqual(st_amu, 200)
        self.assertTrue(amu["ok"])
        self.assertTrue(amu["adsb_cpr_paired_ok"])
        self.assertEqual(amu["tcas_verdict"], "CLEAR_OF_CONFLICT")
        self.assertTrue(amu["rvsm_ok"])
        self.assertTrue(amu["ders_infusion_ok"])
        self.assertTrue(amu["ardsnet_ventilator_ok"])
        self.assertEqual(amu["aid_insulin_verdict"], "CLOSED_LOOP_ACTIVE_DELIVERY")
        self.assertTrue(amu["doip_uds_flash_ok"])
        self.assertTrue(amu["xcp_firewall_ok"])
        self.assertIn(":1", amu["dialect_tcas_ra_sql"])
        self.assertTrue(amu["win10_winusb_valid"])
        self.assertEqual(amu["win10_winusb_raw_io_hex"], "0x00000007")

        st_amu_atk, _, amu_atk = self._post_json(
            "/api/workbench/aviation-medical-uds",
            {
                "tcas_slant_range_m": "4200",
                "cgm_glucose_mg_dl": "88",
                "xcp_write_rom_attack": "true",
            },
        )
        self.assertEqual(st_amu_atk, 200)
        self.assertEqual(amu_atk["tcas_verdict"], "RA_CLIMB_1500_FPM")
        self.assertEqual(amu_atk["aid_insulin_verdict"], "PLGS_ZERO_BASAL_SUSPEND")
        self.assertFalse(amu_atk["xcp_firewall_ok"])

        st_g61, _, raw_g61 = self._get(
            "/api/workbench/graph-search?q=ModeS1090EsAdsbCrc24ParityAndCprGuard"
        )
        g61 = json.loads(raw_g61)
        self.assertEqual(st_g61, 200)
        self.assertGreater(g61["count"], 0)

        # 23. SPIN 6.5 Promela SDK + Space DTN BPv7/CCSDS CDM + Subsea BOP/NPW/NACE + GS1/VDA5050/ColdChain + Win10 RS-485
        st_pml, _, pml_res = self._post_json("/api/workbench/sdk-gen", {"target": "promela"})
        self.assertEqual(st_pml, 200)
        self.assertTrue(pml_res["ok"])
        self.assertTrue(pml_res["files"][0]["filename"].endswith("linda_api_client.pml"))
        self.assertIn("no_unclassified_http_error", pml_res["files"][0]["code"])

        st_ssl, _, ssl = self._post_json(
            "/api/workbench/space-subsea-logistics",
            {
                "sql_engine": "oracle",
                "cdm_collision_prob_ppb": "5000",
                "umbilical_alive": "true",
                "coldchain_spike_attack": "false",
            },
        )
        self.assertEqual(st_ssl, 200)
        self.assertTrue(ssl["ok"])
        self.assertTrue(ssl["bpv7_forwarded_ok"])
        self.assertTrue(ssl["ccsds_aos_vcfc_ok"])
        self.assertEqual(ssl["cdm_verdict"], "GREEN_NOMINAL_ORBIT")
        self.assertTrue(ssl["pipeline_npw_tight_ok"])
        self.assertEqual(ssl["bop_verdict"], "DUAL_SEM_ARMED_NOMINAL")
        self.assertTrue(ssl["nace_cathodic_ok"])
        self.assertTrue(ssl["sgtin96_tam1_ok"])
        self.assertTrue(ssl["vda5050_dispatch_ok"])
        self.assertTrue(ssl["coldchain_mkt_ok"])
        self.assertIn(":1", ssl["dialect_dtn_conjunctions_sql"])
        self.assertTrue(ssl["win10_rs485_valid"])
        self.assertEqual(ssl["win10_ioctl_queue_size_hex"], "0x001B0008")

        st_ssl_atk, _, ssl_atk = self._post_json(
            "/api/workbench/space-subsea-logistics",
            {
                "cdm_collision_prob_ppb": "240000",
                "umbilical_alive": "false",
                "coldchain_spike_attack": "true",
            },
        )
        self.assertEqual(st_ssl_atk, 200)
        self.assertEqual(ssl_atk["cdm_verdict"], "RED_EXECUTE_AVOIDANCE_BURN")
        self.assertGreater(ssl_atk["cdm_delta_v_mm_s"], 0)
        self.assertEqual(ssl_atk["bop_verdict"], "DEADMAN_AUTOSHEAR_WELLHEAD_SEAL")
        self.assertFalse(ssl_atk["coldchain_mkt_ok"])

        st_g62, _, raw_g62 = self._get(
            "/api/workbench/graph-search?q=Rfc9171Bpv7BundlePrimaryAndHopBlockEngine"
        )
        g62 = json.loads(raw_g62)
        self.assertEqual(st_g62, 200)
        self.assertGreater(g62["count"], 0)

        st_ssa, _, ssa = self._post_json(
            "/api/workbench/security-scale-audit",
            {"sql_engine": "oracle", "simulate_smuggling": "false", "worker_threads": "8"},
        )
        self.assertEqual(st_ssa, 200)
        self.assertTrue(ssa["ok"])
        self.assertTrue(ssa["waf_clean_ok"])
        self.assertEqual(ssa["redteam_score_bps"], 10000)
        self.assertTrue(ssa["noisy_isolated_ok"])
        self.assertIn(":1", ssa["dialect_waf_events_sql"])
        self.assertTrue(ssa["win10_ddos_valid"])

        st_ssa_atk, _, ssa_atk = self._post_json(
            "/api/workbench/security-scale-audit",
            {"simulate_smuggling": "true", "worker_threads": "4"},
        )
        self.assertEqual(st_ssa_atk, 200)
        self.assertFalse(ssa_atk["waf_clean_ok"])

        # 25. Tamarin Prover .spthy SDK + Chained HotStuff BFT + Seccomp/Landlock/WASI Sandbox + Zipf/Jepsen + Win10 Restricted Token
        st_tam, _, tam_res = self._post_json("/api/workbench/sdk-gen", {"target": "tamarin"})
        self.assertEqual(st_tam, 200)
        self.assertTrue(tam_res["ok"])
        self.assertTrue(tam_res["files"][0]["filename"].endswith("linda_api_client.spthy"))
        self.assertIn("lemma injective_traceparent_request_authentication", tam_res["files"][0]["code"])

        st_bsc, _, bsc = self._post_json(
            "/api/workbench/bft-sandbox-chaos",
            {"sql_engine": "oracle", "simulate_escape": "false", "validators": "7"},
        )
        self.assertEqual(st_bsc, 200)
        self.assertTrue(bsc["ok"])
        self.assertTrue(bsc["three_chain_committed"])
        self.assertTrue(bsc["equivocation_slashed"])
        self.assertTrue(bsc["sandbox_clean_ok"])
        self.assertGreater(bsc["zipf_reduction_bps"], 5000)
        self.assertTrue(bsc["jepsen_linearizable"])
        self.assertIn(":1", bsc["dialect_sandbox_sql"])
        self.assertTrue(bsc["win10_restricted_valid"])

        st_bsc_atk, _, bsc_atk = self._post_json(
            "/api/workbench/bft-sandbox-chaos",
            {"simulate_escape": "true", "validators": "7"},
        )
        self.assertEqual(st_bsc_atk, 200)
        self.assertFalse(bsc_atk["sandbox_clean_ok"])

        # 26. Z3 SMT-LIB2 .smt2 SDK + SplitMix64 Differential Fuzzing + BTreeMap Oracle + Metamorphic + Win10 PageHeap
        st_z3, _, z3_res = self._post_json("/api/workbench/sdk-gen", {"target": "z3"})
        self.assertEqual(st_z3, 200)
        self.assertTrue(z3_res["ok"])
        self.assertTrue(z3_res["files"][0]["filename"].endswith("linda_api_client.smt2"))
        self.assertIn("(set-logic QF_LIA)", z3_res["files"][0]["code"])
        self.assertIn("rfc9112_no_cl_te_conflict", z3_res["files"][0]["code"])

        st_fmt, _, fmt = self._post_json(
            "/api/workbench/fuzz-metamorphic-torture",
            {
                "seed": "20261103",
                "fuzz_iterations": "300",
                "oracle_operations": "2000",
                "crypto_trials": "6",
                "sql_engine": "oracle",
            },
        )
        self.assertEqual(st_fmt, 200)
        self.assertTrue(fmt["ok"])
        self.assertTrue(fmt["zero_divergences_and_zero_panics"])
        self.assertEqual(fmt["panics_observed"], 0)
        self.assertEqual(fmt["oracle_divergences"], 0)
        self.assertEqual(fmt["waf_blocked"] * 4, fmt["fuzz_mutations"])
        self.assertEqual(fmt["safety_violations"], 0)
        self.assertEqual(fmt["extended_redteam_vectors"], 18)
        self.assertEqual(fmt["extended_redteam_score_bps"], 10000)
        self.assertEqual(fmt["six_dialects_verified"], 6)
        self.assertIn(":1", fmt["dialect_fuzz_sql"])
        self.assertTrue(fmt["win10_pageheap_valid"])

        # 27. NuSMV .smv Model-Checker SDK + Deterministic Chaos Fault-Injection + Quorum KV Cluster + XA 2PC + Win10 TTD
        st_nusmv, _, nusmv_res = self._post_json("/api/workbench/sdk-gen", {"target": "nusmv"})
        self.assertEqual(st_nusmv, 200)
        self.assertTrue(nusmv_res["ok"])
        self.assertTrue(nusmv_res["files"][0]["filename"].endswith("linda_api_client.smv"))
        self.assertIn("MODULE main", nusmv_res["files"][0]["code"])
        self.assertIn("CTLSPEC AG (committed -> AG committed)", nusmv_res["files"][0]["code"])
        self.assertIn("CTLSPEC AG (quorum_acks < write_quorum -> !committed)", nusmv_res["files"][0]["code"])

        st_cxr, _, cxr = self._post_json(
            "/api/workbench/resilience-chaos-torture",
            {
                "seed": "20261103",
                "campaigns": "2",
                "node_count": "5",
                "operations": "1200",
                "fault_rate_permille": "250",
                "sql_engine": "postgres",
            },
        )
        self.assertEqual(st_cxr, 200)
        self.assertTrue(cxr["ok"])
        self.assertTrue(cxr["all_invariants_held"])
        self.assertEqual(cxr["silent_corruptions"], 0)
        self.assertEqual(cxr["converged_replicas"], 5)
        self.assertEqual(cxr["write_quorum"] + cxr["read_quorum"], 6)
        self.assertGreater(cxr["write_quorum"] + cxr["read_quorum"], cxr["node_count"])
        self.assertGreater(cxr["total_faults_applied"], 0)
        self.assertGreater(cxr["recovery_catchups"], 0)
        self.assertEqual(
            cxr["corruptions_detected"] + cxr["overwritten_corruptions"],
            cxr["bit_flips_injected"],
        )
        self.assertEqual(cxr["corruptions_self_healed"], cxr["corruptions_detected"])
        self.assertEqual(cxr["six_dialects_verified"], 6)
        self.assertIn("COMMIT PREPARED", cxr["xa_recovery_sql"])
        self.assertIn("$1", cxr["dialect_chaos_sql"])
        self.assertTrue(cxr["win10_ttd_valid"])
        self.assertIn("-tt", cxr["win10_ttd_launch_flag"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
