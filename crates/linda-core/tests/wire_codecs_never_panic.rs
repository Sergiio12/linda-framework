//! The binary wire codecs that read bytes from a socket answer with a value or
//! an error, never with a panic.
//!
//! Where the text parsers (`parsers_never_panic.rs`) guard the configuration
//! surface, this file guards the network surface: every protocol decoder in
//! `linda-core` -- SOME/IP, RESP, WebSocket, QUIC, RTPS, HSMS, ST 2110, SCTE-35,
//! DICOM, JUMBF, Arrow IPC, WKB, RTCM3, AIS, HL7, FIX, DNS, IPFIX, BACnet,
//! KNX, EtherCAT, DOIP, NVMe-oF, EPICS, synchrophasor SCADA, ESMC, WebAuthn,
//! STUN/TURN and the WAL frame header -- runs against a deterministic byte
//! corpus that mixes well-formed prefixes with truncated, oversized and
//! bit-flipped frames. A panic in any of them is a crashed connection handler
//! instead of a framed protocol error, and the shapes that trigger one -- a
//! length field past the buffer end, a slice mid-codepoint, an arithmetic
//! overflow on a counter -- are exactly the ones hand-written cases miss.
//!
//! Each family also carries a metamorphic witness: values that the encoder
//! produces must decode back to themselves (round-trip), and single-bit
//! corruptions of a valid frame must stay `Ok`/`Err`, never a panic. The
//! corpus is a seeded SplitMix64 stream, so a failure reproduces from the
//! printed input alone.

use std::panic::{catch_unwind, AssertUnwindSafe};

use linda_core::arrow_ipc_parquet_iceberg_lakehouse::ArrowIpcRecordBatchCodec;
use linda_core::bgp4_rpki_roapfx_netflow_ipfix::IpfixRfc7011FlowCodec;
use linda_core::c2pa_jumbf_media_provenance::JumbfSuperBoxCodec;
use linda_core::canfd_someip_ccsds_space::{SomeIpMessageType, SomeIpPacket};
use linda_core::columnar_bitpack::ForDeltaCodec;
use linda_core::dicom_hl7_pacs_imaging::DicomExplicitVrCodec;
use linda_core::distributed::RespFrame;
use linda_core::dnp3_modbus_synchrophasor_scada::IeeeC37118SynchrophasorPmuEngine;
use linda_core::dnssec_dane_doh_sct_transparency::DnsWireCodecAndDnssecKeyTag;
use linda_core::ethercat_profinet_tsn_industrial::EtherCatLrWDatagramCodec;
use linda_core::gnss_rtcm3_ntrip_ubx_dead_reckoning::Rtcm3RtkFrameCodec;
use linda_core::hl7_fhir_edifact_x12::Hl7V2MllpCodec;
use linda_core::hlc_snowflake::HlcTimestamp;
use linda_core::iata_ndc_arinc_ais_maritime::ItuR1371AisNmeaCodec;
use linda_core::iso20022_fix_gateway::FixFrameCodec;
use linda_core::matter_thread_bacnet_knx_building::{
    BacnetIpPriorityArrayEngine, KnxNetIpGroupTelegramCodec,
};
use linda_core::nuclear_epics_iec61513_reactor_dosimetry::EpicsPvAccessWireGuard;
use linda_core::quic_rfc9000_http3_qpack_webtransport::{
    Http3WebTransportMultiplexer, QuicV1VarIntAndHeaderCodec,
};
use linda_core::rdma_rocev2_nvmeof_cxl_tiered_mem::NvmeOverFabricsTcpFramer;
use linda_core::ros2_dds_rtps_robotics::RtpsHeaderAndSubmessageCodec;
use linda_core::sbe_itch_ouch_orderbook::{
    Itch50AddOrder, Itch50Ouch50Gateway, OrderSide, SbeMessageHeaderCodec,
};
use linda_core::secs_gem_hsms_eda_semiconductor_fab::HsmsSemiE37AndSecs2Codec;
use linda_core::smp2110_ptp_scte35_broadcast::{
    Scte35SpliceInfoSectionCodec, St2110SampleRowHeader,
};
use linda_core::spatial_rtree_h3_geojson_isobus::{
    Iso11783IsobusTelemetryCodec, OgcWkbAndRfc7946SpatialCodec, Wgs84Point,
};
use linda_core::subsea_otn_g709_dwdm_flexgrid_sync_e::SyncEEsmcG8264ClockSelector;
use linda_core::uds_iso14229_doip_iso13400_xcp_automotive::DoipIso13400HeaderAndRoutingActivationCodec;
use linda_core::wal_group_commit::{WalFrameHeader, WAL_FRAME_HEADER_BYTES};
use linda_core::webauthn_passkey::AuthenticatorDataSummary;
use linda_core::webrtc_ice_stun_turn_srtp_sctp::StunTurnRfc8489Codec;
use linda_core::websocket_frame::{WsFrame, WsOpcode};

/// Deterministic, dependency-free SplitMix64 corpus generator.
struct Corpus(u64);

impl Corpus {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut z = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.0 = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        (self.next_u64() % upper_exclusive.max(1) as u64) as usize
    }

    /// `len` pseudorandom bytes; every length 0..=96 appears over the corpus.
    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len.div_ceil(8))
            .flat_map(|_| self.next_u64().to_le_bytes())
            .take(len)
            .collect()
    }

    /// A `len`-character string drawn from `alphabet`.
    fn string(&mut self, alphabet: &[u8], len: usize) -> String {
        (0..len)
            .map(|_| alphabet[self.next_usize(alphabet.len())] as char)
            .collect()
    }

    /// `bytes` with a corpus-drawn length below `max`. One method, because a
    /// nested `corpus.bytes(corpus.next_usize(n))` borrows the corpus for the
    /// argument while the receiver borrow is already live.
    fn bytes_upto(&mut self, max: usize) -> Vec<u8> {
        let len = self.next_usize(max);
        self.bytes(len)
    }

    /// `string` with a corpus-drawn length below `max`.
    fn string_upto(&mut self, alphabet: &[u8], max: usize) -> String {
        let len = self.next_usize(max);
        self.string(alphabet, len)
    }
}

/// Runs `decode` over `cases` corpus buffers and fails with the offending
/// input when any call panics instead of answering `Ok` or `Err`.
fn survives_bytes(name: &str, cases: usize, seed: u64, mut decode: impl FnMut(&[u8])) {
    let mut corpus = Corpus::new(seed);
    for case in 0..cases {
        let len = (corpus.next_u64() % 97) as usize;
        let input = corpus.bytes(len);
        let label = format!("{name}[case {case}]");
        if catch_unwind(AssertUnwindSafe(|| decode(&input))).is_err() {
            panic!("{label} panicked on input {input:?}");
        }
    }
}

/// Runs `decode` over `cases` corpus strings and fails with the offending
/// input when any call panics.
fn survives_str(
    name: &str,
    cases: usize,
    seed: u64,
    alphabet: &[u8],
    mut decode: impl FnMut(&str),
) {
    let mut corpus = Corpus::new(seed);
    for case in 0..cases {
        let len = (corpus.next_u64() % 97) as usize;
        let input = corpus.string(alphabet, len);
        let label = format!("{name}[case {case}]");
        if catch_unwind(AssertUnwindSafe(|| decode(&input))).is_err() {
            panic!("{label} panicked on input {input:?}");
        }
    }
}

/// Flips one corpus-chosen bit of `frame` so corrupted-but-well-formed
/// prefixes also reach the decoders.
fn flip_one_bit(corpus: &mut Corpus, frame: &[u8]) -> Vec<u8> {
    let mut corrupted = frame.to_vec();
    if let Some(byte) = corrupted.first_mut() {
        *byte ^= 1u8 << corpus.next_usize(8);
    }
    corrupted
}

/// Runs `mutate` over `cases` corpus frames built from `build`, requiring that
/// every mutated (and every pristine) frame decodes without a panic.
fn survives_mutations(
    name: &str,
    cases: usize,
    seed: u64,
    mut build: impl FnMut(&mut Corpus) -> Vec<u8>,
    mut decode: impl FnMut(&[u8]),
) {
    let mut corpus = Corpus::new(seed);
    for case in 0..cases {
        let frame = build(&mut corpus);
        for input in [frame.clone(), flip_one_bit(&mut corpus, &frame)] {
            let label = format!("{name}[case {case}]");
            if catch_unwind(AssertUnwindSafe(|| decode(&input))).is_err() {
                panic!("{label} panicked on input {input:?}");
            }
        }
    }
}

const CASES: usize = 256;

#[test]
fn transport_and_rpc_wire_codecs_never_panic() {
    survives_bytes("websocket-decode", CASES, 0x5753_4631, |buf| {
        let _ = WsFrame::decode(
            buf,
            buf.first().is_some_and(|b| b.is_multiple_of(2)),
            1 << 20,
        );
    });
    survives_bytes("resp-decode", CASES, 0x5245_5350, |buf| {
        let _ = RespFrame::decode(buf);
    });
    survives_bytes("someip-decode", CASES, 0x534F_4D45, |buf| {
        let _ = SomeIpPacket::decode(buf);
    });
    survives_bytes("nvmeof-capsule-decode", CASES, 0x4E56_4D45, |buf| {
        let _ = NvmeOverFabricsTcpFramer::decode_capsule_cmd(buf);
    });
    survives_bytes("rtps-frame-decode", CASES, 0x5254_5053, |buf| {
        let _ = RtpsHeaderAndSubmessageCodec::decode_frame(buf);
    });
    survives_bytes("hsms-frame-decode", CASES, 0x4853_4D53, |buf| {
        let _ = HsmsSemiE37AndSecs2Codec::decode_hsms_frame(buf);
    });
    survives_bytes("doip-route-decode", CASES, 0x444F_4950, |buf| {
        let codec = DoipIso13400HeaderAndRoutingActivationCodec::new(&[0x0E80, 0x2000]);
        let _ = codec.decode_and_route(buf);
    });
    survives_bytes("h3-datagram-decode", CASES, 0x4833_4454, |buf| {
        let mut mux = Http3WebTransportMultiplexer::new();
        let _ = mux.decode_datagram(buf);
    });
}

#[test]
fn quic_wire_codecs_never_panic() {
    survives_bytes("quic-varint-decode", CASES, 0x5155_4943, |buf| {
        let _ = QuicV1VarIntAndHeaderCodec::decode_varint(buf);
    });
    survives_bytes("quic-initial-decode", CASES, 0x5149_4E49, |buf| {
        let _ = QuicV1VarIntAndHeaderCodec::decode_initial_packet(buf);
    });
}

#[test]
fn industrial_and_market_wire_codecs_never_panic() {
    survives_bytes("ethercat-lrw-decode", CASES, 0x4554_4341, |buf| {
        let _ = EtherCatLrWDatagramCodec::decode_and_verify_lrw_pdu(buf, 0x1234);
    });
    survives_bytes("esmc-ql-decode", CASES, 0x4553_4D43, |buf| {
        let _ = SyncEEsmcG8264ClockSelector::decode_esmc_ql_pdu(buf);
    });
    survives_bytes("st2110-srd-decode", CASES, 0x5354_3231, |buf| {
        let _ = St2110SampleRowHeader::decode(buf);
    });
    survives_bytes("scte35-splice-decode", CASES, 0x5343_5435, |buf| {
        let _ = Scte35SpliceInfoSectionCodec::decode_splice_insert(buf);
    });
    survives_bytes("sbe-header-decode", CASES, 0x5342_4531, |buf| {
        let _ = SbeMessageHeaderCodec::decode_frame(buf, 0x0064);
    });
    survives_bytes("itch-add-order-decode", CASES, 0x4954_4348, |buf| {
        let _ = Itch50Ouch50Gateway::decode_itch_add_order(buf);
    });
    survives_bytes("bacnet-bvlc-decode", CASES, 0x4241_434E, |buf| {
        let _ = BacnetIpPriorityArrayEngine::decode_bvlc_npdu(buf);
    });
    survives_bytes("knx-dpt9-decode", CASES, 0x4B4E_5831, |buf| {
        let _ = KnxNetIpGroupTelegramCodec::decode_tunnelling_dpt9_frame(buf);
    });
}

#[test]
fn positioning_and_safety_wire_codecs_never_panic() {
    survives_bytes("rtcm3-frame-decode", CASES, 0x5254_434D, |buf| {
        let _ = Rtcm3RtkFrameCodec::decode_and_verify_frame(buf);
    });
    survives_bytes("synchrophasor-decode", CASES, 0x4337_3131, |buf| {
        let engine = IeeeC37118SynchrophasorPmuEngine::new(500, 250);
        let _ = engine.decode_and_evaluate(buf);
    });
    survives_bytes("epics-pva-decode", CASES, 0x4550_4943, |buf| {
        let guard = EpicsPvAccessWireGuard::new(&["operator", "physicist"]);
        let _ = guard.decode_and_authorize(buf, "operator");
    });
    survives_bytes("quantum-defects-decode", CASES, 0x5155_4243, |buf| {
        let defects: Vec<(u8, u8)> = buf.iter().map(|b| (b >> 4, b & 0x0F)).collect();
        let guard = linda_core::quantum_qec_surface_code_qkd_openqasm3::SurfaceCodeSyndromeAndLogicalErrorGuard::new(3)
            .expect("distance 3 is a valid odd code distance");
        let _ = guard.decode_defects_and_verify_threshold(&defects, 90);
    });
    survives_bytes("wkb-point-decode", CASES, 0x574B_4231, |buf| {
        let _ = OgcWkbAndRfc7946SpatialCodec::decode_point_wkb(buf);
    });
    survives_bytes("can29-id-decode", CASES, 0x4341_4E32, |buf| {
        for id in [
            0u32,
            u32::MAX,
            u32::from_le_bytes([buf.first().copied().unwrap_or(0), 0, 0, 0]),
        ] {
            let _ = Iso11783IsobusTelemetryCodec::decode_can29_id(id);
        }
    });
}

#[test]
fn document_and_media_wire_codecs_never_panic() {
    survives_bytes("dicom-part10-decode", CASES, 0x4449_434F, |buf| {
        let _ = DicomExplicitVrCodec::decode_part10(buf);
    });
    survives_bytes("jumbf-superbox-decode", CASES, 0x4A55_4D42, |buf| {
        let _ = JumbfSuperBoxCodec::decode_superbox(buf);
    });
    survives_bytes("arrow-int64-decode", CASES, 0x4152_5257, |buf| {
        let _ = ArrowIpcRecordBatchCodec::decode_int64_batch(buf);
    });
    survives_bytes("hl7-mllp-decode", CASES, 0x484C_3721, |buf| {
        let _ = Hl7V2MllpCodec::decode_and_ack(buf);
    });
    survives_bytes("webauthn-authenticator-decode", CASES, 0x5741_5554, |buf| {
        let _ = AuthenticatorDataSummary::parse_bytes(buf);
    });
    survives_bytes("ipfix-flow-decode", CASES, 0x4950_4649, |buf| {
        let mut codec = IpfixRfc7011FlowCodec::new();
        let _ = codec.decode_and_verify_ipfix(buf);
    });
    survives_bytes("stun-binding-decode", CASES, 0x5354_554E, |buf| {
        let _ = StunTurnRfc8489Codec::decode_binding_success_ipv4(buf);
    });
    survives_bytes("stun-channel-decode", CASES, 0x5445_524E, |buf| {
        let _ = StunTurnRfc8489Codec::decode_turn_channel_data(buf);
    });
    survives_bytes("dns-wire-name-decode", CASES, 0x444E_5331, |buf| {
        let offset = (buf.len() / 7).min(buf.len());
        let _ = DnsWireCodecAndDnssecKeyTag::decode_wire_domain_name(buf, offset);
    });
}

#[test]
fn text_wire_codecs_never_panic() {
    const NMEA: &[u8] = b"!AIVDM,1234567890AbBcCdD*-\r\n$GP";
    survives_str("ais-aivdm-decode", CASES, 0x4149_5331, NMEA, |text| {
        let _ = ItuR1371AisNmeaCodec::decode_class_a_aivdm(text);
    });
    const FIX: &[u8] = b"8=FIX.4.4|35=49=56=10=0123456789\x01";
    survives_str("fix-frame-decode", CASES, 0x4649_5831, FIX, |text| {
        let _ = FixFrameCodec::decode_and_verify(text);
    });
    const HLC: &[u8] = b"HLC-0123456789abcdef-";
    survives_str("hlc-wire-decode", CASES, 0x484C_4331, HLC, |text| {
        let _ = HlcTimestamp::parse_wire(text);
    });
}

#[test]
fn someip_packets_round_trip_through_their_encoder() {
    let mut corpus = Corpus::new(0x534F_4D32);
    for _ in 0..CASES {
        let message_type = match corpus.next_usize(5) {
            0 => SomeIpMessageType::Request,
            1 => SomeIpMessageType::RequestNoReturn,
            2 => SomeIpMessageType::Notification,
            3 => SomeIpMessageType::Response,
            _ => SomeIpMessageType::Error,
        };
        let packet = SomeIpPacket {
            service_id: corpus.next_u32() as u16,
            method_id: corpus.next_u32() as u16,
            client_id: corpus.next_u32() as u16,
            session_id: corpus.next_u32() as u16,
            interface_version: corpus.next_u32() as u8,
            message_type,
            return_code: corpus.next_u32() as u8,
            payload: corpus.bytes_upto(64),
        };
        let wire = packet.encode();
        let decoded = SomeIpPacket::decode(&wire).expect("freshly encoded packet decodes");
        assert_eq!(decoded, packet);
    }
}

#[test]
fn resp_frames_round_trip_through_their_encoder() {
    let mut corpus = Corpus::new(0x5245_5350);
    for _ in 0..CASES {
        let frame = match corpus.next_usize(4) {
            0 => RespFrame::SimpleString(corpus.string_upto(b"OK+-: ", 24)),
            1 => RespFrame::Error(corpus.string_upto(b"ERR -", 24)),
            2 => RespFrame::Integer(corpus.next_u64() as i64),
            _ => RespFrame::BulkString(corpus.bytes_upto(64)),
        };
        let wire = frame.encode();
        let (decoded, used) = RespFrame::decode(&wire).expect("freshly encoded frame decodes");
        assert_eq!(
            used,
            wire.len(),
            "RESP decoder must consume the whole frame"
        );
        assert_eq!(decoded, frame);
    }
}

#[test]
fn wal_frame_headers_round_trip_through_their_encoder() {
    let mut corpus = Corpus::new(0x5741_4C31);
    for _ in 0..CASES {
        let header = WalFrameHeader {
            lsn: corpus.next_u64(),
            crc32c: corpus.next_u32(),
            payload_len: corpus.next_u32(),
        };
        let wire = header.encode();
        assert_eq!(wire.len(), WAL_FRAME_HEADER_BYTES);
        let decoded = WalFrameHeader::decode(&wire).expect("freshly encoded header decodes");
        assert_eq!(decoded, header);
    }
}

#[test]
fn itch_add_orders_round_trip_through_their_encoder() {
    let mut corpus = Corpus::new(0x4954_4332);
    for _ in 0..CASES {
        let order = Itch50AddOrder {
            stock_locate: corpus.next_u32() as u16,
            tracking_number: corpus.next_u32() as u16,
            timestamp_ns_48: corpus.next_u64() & ((1u64 << 48) - 1),
            order_ref_num: corpus.next_u64(),
            side: if corpus.next_usize(2) == 0 {
                OrderSide::Buy
            } else {
                OrderSide::Sell
            },
            shares: corpus.next_u32(),
            stock_symbol_8: corpus.bytes(8).try_into().expect("eight bytes"),
            price_ticks: corpus.next_u32(),
        };
        let wire = Itch50Ouch50Gateway::encode_itch_add_order(&order);
        let decoded = Itch50Ouch50Gateway::decode_itch_add_order(&wire)
            .expect("freshly encoded order decodes");
        assert_eq!(decoded, order);
    }
}

#[test]
fn quic_varints_round_trip_across_all_four_size_classes() {
    let mut corpus = Corpus::new(0x5156_4152);
    for _ in 0..CASES {
        let value = match corpus.next_usize(4) {
            0 => corpus.next_u64() & 63,
            1 => corpus.next_u64() & 16_383 | 64,
            2 => corpus.next_u64() & ((1u64 << 30) - 1) | (1u64 << 14),
            // RFC 9000 varints top out at 2^62 - 1, so the 8-byte class
            // masks the corpus below the wire format's ceiling.
            _ => corpus.next_u64() & ((1u64 << 62) - 1) | (1u64 << 30),
        };
        let wire = QuicV1VarIntAndHeaderCodec::encode_varint(value)
            .expect("every 62-bit value has a QUIC varint encoding");
        let (decoded, used) = QuicV1VarIntAndHeaderCodec::decode_varint(&wire)
            .expect("freshly encoded varint decodes");
        assert_eq!(
            used,
            wire.len(),
            "varint decoder must consume the whole encoding"
        );
        assert_eq!(decoded, value);
        assert!(
            QuicV1VarIntAndHeaderCodec::encode_varint((1u64 << 62) | (value & 63)).is_err(),
            "values at or above 2^62 are outside the RFC 9000 varint range"
        );
    }
}

#[test]
fn websocket_frames_round_trip_masked_and_unmasked() {
    let mut corpus = Corpus::new(0x5753_4632);
    for case in 0..CASES {
        let opcode = match corpus.next_usize(6) {
            0 => WsOpcode::Continuation,
            1 => WsOpcode::Text,
            2 => WsOpcode::Binary,
            3 => WsOpcode::Close,
            4 => WsOpcode::Ping,
            _ => WsOpcode::Pong,
        };
        // RFC 6455: control frames (Close/Ping/Pong) must be final and short,
        // data frames (Continuation/Text/Binary) may fragment and run long.
        let is_control = matches!(opcode, WsOpcode::Close | WsOpcode::Ping | WsOpcode::Pong);
        let frame = WsFrame {
            fin: if is_control {
                true
            } else {
                corpus.next_usize(2) == 0
            },
            opcode,
            // RFC 6455: text payloads must be valid UTF-8, so the corpus spells
            // them from printable ASCII; every other opcode takes raw bytes.
            payload: if matches!(opcode, WsOpcode::Text) {
                corpus
                    .string_upto(b"hello websocket 0123456789!?", 96)
                    .into_bytes()
            } else {
                corpus.bytes_upto(if is_control { 125 } else { 96 })
            },
        };
        let mask_key = (case.is_multiple_of(2)).then(|| {
            let mut key = [0u8; 4];
            key.copy_from_slice(&corpus.next_u32().to_be_bytes());
            key
        });
        let wire = frame.encode(mask_key).expect("well-formed frame encodes");
        let (decoded, used) = WsFrame::decode(&wire, mask_key.is_some(), 1 << 20)
            .expect("freshly encoded frame decodes");
        assert_eq!(
            used,
            wire.len(),
            "WebSocket decoder must consume the whole frame"
        );
        assert_eq!(decoded, frame);
        if is_control {
            let invalid = WsFrame {
                fin: false,
                opcode,
                payload: frame.payload.clone(),
            };
            assert!(
                invalid.encode(None).is_err(),
                "fragmented control frames must be rejected at the encoder"
            );
        }
    }
}

#[test]
fn wkb_points_round_trip_through_the_encoder() {
    let mut corpus = Corpus::new(0x574B_4232);
    for _ in 0..CASES {
        let lon = (corpus.next_u64() % 3_600) as f64 / 10.0 - 180.0;
        let lat = (corpus.next_u64() % 1_800) as f64 / 10.0 - 90.0;
        let point = Wgs84Point::new(lon, lat).expect("lon/lat inside the WGS84 bounds");
        let wire = OgcWkbAndRfc7946SpatialCodec::encode_point_wkb(point);
        let decoded = OgcWkbAndRfc7946SpatialCodec::decode_point_wkb(&wire)
            .expect("freshly encoded WKB decodes");
        assert_eq!(decoded, point);
    }
}

#[test]
fn isobus_can29_headers_canonicalize_to_a_stable_round_trip() {
    let mut corpus = Corpus::new(0x4341_4E33);
    for _ in 0..CASES {
        let id = corpus.next_u32() & 0x1FFF_FFFF;
        if let Ok(header) = Iso11783IsobusTelemetryCodec::decode_can29_id(id) {
            let re_encoded = Iso11783IsobusTelemetryCodec::encode_can29_id(header)
                .expect("a decoded header always re-encodes");
            let re_decoded = Iso11783IsobusTelemetryCodec::decode_can29_id(re_encoded)
                .expect("the canonical encoding always decodes");
            assert_eq!(
                re_decoded, header,
                "decode(encode(decode(id))) must be a fixed point"
            );
        }
    }
}

#[test]
fn for_delta_bitpack_stripes_round_trip_through_the_codec() {
    let mut corpus = Corpus::new(0x4644_4C31);
    for _ in 0..CASES {
        let values: Vec<i64> = (0..corpus.next_usize(64).max(1))
            .map(|_| corpus.next_u64() as i64 / 7 - corpus.next_u32() as i64)
            .collect();
        let stripe = ForDeltaCodec::encode(&values).expect("non-empty i64 columns encode");
        let decoded = ForDeltaCodec::decode(&stripe).expect("freshly encoded stripe decodes");
        assert_eq!(decoded, values);
    }
}

#[test]
fn hlc_wire_tokens_round_trip_through_the_parser() {
    let mut corpus = Corpus::new(0x484C_4332);
    for _ in 0..CASES {
        let stamp = HlcTimestamp {
            // The fixed-width token carries 48 bits of wall clock; epoch
            // milliseconds in that range reach the year ~8.9 million.
            wall_ms: corpus.next_u64() & ((1u64 << 48) - 1),
            logical: corpus.next_u32() as u16,
            node_id: corpus.next_u32() as u16,
        };
        let wire = stamp.to_wire_string();
        let decoded = HlcTimestamp::parse_wire(&wire).expect("freshly minted wire token parses");
        assert_eq!(decoded, stamp);
    }
}

#[test]
fn corrupted_valid_frames_never_panic_and_stay_total() {
    // Every codec that can produce a valid frame must also survive a single
    // flipped bit in it: the metamorphic witness that "accepts or rejects,
    // never crashes" holds on the boundary between the two, not just on noise.
    survives_mutations(
        "ws-frame-mutation",
        128,
        0x5753_4633,
        |corpus| {
            WsFrame {
                fin: corpus.next_usize(2) == 0,
                opcode: WsOpcode::Binary,
                payload: corpus.bytes_upto(96),
            }
            .encode(None)
            .expect("well-formed frame encodes")
        },
        |buf| {
            let _ = WsFrame::decode(buf, false, 1 << 20);
        },
    );

    survives_mutations(
        "resp-mutation",
        128,
        0x5245_5352,
        |corpus| RespFrame::BulkString(corpus.bytes_upto(96)).encode(),
        |buf| {
            let _ = RespFrame::decode(buf);
        },
    );

    survives_mutations(
        "someip-mutation",
        128,
        0x534F_4D33,
        |corpus| {
            SomeIpPacket {
                service_id: corpus.next_u32() as u16,
                method_id: corpus.next_u32() as u16,
                client_id: corpus.next_u32() as u16,
                session_id: corpus.next_u32() as u16,
                interface_version: 1,
                message_type: SomeIpMessageType::Notification,
                return_code: 0,
                payload: corpus.bytes_upto(64),
            }
            .encode()
        },
        |buf| {
            let _ = SomeIpPacket::decode(buf);
        },
    );

    survives_mutations(
        "wkb-mutation",
        128,
        0x574B_4233,
        |corpus| {
            let lon = (corpus.next_u64() % 3_600) as f64 / 10.0 - 180.0;
            let lat = (corpus.next_u64() % 1_800) as f64 / 10.0 - 90.0;
            OgcWkbAndRfc7946SpatialCodec::encode_point_wkb(
                Wgs84Point::new(lon, lat).expect("lon/lat inside the WGS84 bounds"),
            )
            .to_vec()
        },
        |buf| {
            let _ = OgcWkbAndRfc7946SpatialCodec::decode_point_wkb(buf);
        },
    );

    survives_mutations(
        "wal-mutation",
        128,
        0x5741_4C32,
        |corpus| {
            WalFrameHeader {
                lsn: corpus.next_u64(),
                crc32c: corpus.next_u32(),
                payload_len: corpus.next_u32(),
            }
            .encode()
            .to_vec()
        },
        |buf| {
            let raw: [u8; WAL_FRAME_HEADER_BYTES] =
                buf.try_into().expect("mutation preserves frame length");
            let _ = WalFrameHeader::decode(&raw);
        },
    );
}
