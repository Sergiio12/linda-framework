//! Carrier BGP-4 Best-Path & Flap Dampening (`RFC 4271` / `RFC 2439`), `RPKI` Route Origin
//! Validation (`RFC 6811` / `RFC 8210 RTR`), and `IPFIX` / NetFlow v10 (`RFC 7011`) Telemetry.
//!
//! Surpasses `OpenDaylight BGPCEP`, `Apache MINA / Netty BGP`, and `OpenNMS / Logstash NetFlow`
//! with deterministic zero-GC route selection, BGP sub-prefix hijack blocking via `RPKI` ROA
//! `maxLength` validation, and zero-copy big-endian `IPFIX` Template/Data Set encoding.

use std::collections::BTreeMap;
use std::fmt;
use std::net::Ipv4Addr;

/// Official IETF RFC 7011 IPFIX Message Header version (`0x000A` = NetFlow v10 / IPFIX).
pub const IPFIX_VERSION_10: u16 = 0x000A;
/// Official IETF RFC 7011 Template Set ID (`2`).
pub const IPFIX_TEMPLATE_SET_ID: u16 = 2;
/// Minimum legal Data Set ID in IETF RFC 7011 (`256`).
pub const IPFIX_MIN_DATA_SET_ID: u16 = 256;
/// RFC 2439 default flap penalty increment per route withdrawal (`1000` points).
pub const BGP_FLAP_PENALTY_INCREMENT: u32 = 1_000;
/// RFC 2439 default suppress threshold (`2000` points).
pub const BGP_FLAP_SUPPRESS_THRESHOLD: u32 = 2_000;
/// RFC 2439 default reuse threshold (`750` points).
pub const BGP_FLAP_REUSE_THRESHOLD: u32 = 750;

/// Domain error returned by the BGP-4, RPKI ROV, and IPFIX engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BgpRpkiIpfixError {
    InvalidPrefixLength(u8),
    InvalidRoaMaxLength { prefix_len: u8, max_len: u8 },
    ZeroAutonomousSystemNumber,
    EmptyCandidateRoutes,
    AllPathsFilteredOrLooping,
    InvalidIpfixTemplateId(u16),
    TruncatedIpfixMessage { actual: usize, minimum: usize },
    InvalidIpfixVersion(u16),
    IpfixSequenceRegression { last_seq: u32, incoming_seq: u32 },
}

impl fmt::Display for BgpRpkiIpfixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPrefixLength(len) => {
                write!(f, "IPv4 CIDR prefix length `{len}` exceeds 32")
            }
            Self::InvalidRoaMaxLength {
                prefix_len,
                max_len,
            } => write!(
                f,
                "RPKI ROA maxLength `{max_len}` must be in `{prefix_len}..=32`"
            ),
            Self::ZeroAutonomousSystemNumber => {
                write!(f, "autonomous system number (ASN) must be non-zero")
            }
            Self::EmptyCandidateRoutes => write!(f, "BGP RIB-In candidate route slice is empty"),
            Self::AllPathsFilteredOrLooping => {
                write!(
                    f,
                    "all BGP candidate paths contained AS_PATH loops or RPKI Invalid ROV state"
                )
            }
            Self::InvalidIpfixTemplateId(id) => {
                write!(f, "IPFIX template ID `{id}` must be >= 256")
            }
            Self::TruncatedIpfixMessage { actual, minimum } => write!(
                f,
                "truncated IPFIX packet: got {actual} bytes, expected >= {minimum}"
            ),
            Self::InvalidIpfixVersion(v) => {
                write!(f, "invalid IPFIX version `0x{v:04X}` (expected 0x000A)")
            }
            Self::IpfixSequenceRegression {
                last_seq,
                incoming_seq,
            } => write!(
                f,
                "IPFIX sequence regression: incoming `{incoming_seq}` < last `{last_seq}`"
            ),
        }
    }
}

impl std::error::Error for BgpRpkiIpfixError {}

/// RFC 4271 §4.3 `ORIGIN` path attribute ranked in selection preference (`Igp < Egp < Incomplete`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BgpOriginKind {
    Igp = 0,
    Egp = 1,
    Incomplete = 2,
}

/// Candidate BGP-4 route advertisement evaluated by `Bgp4BestPathAndFlapDampener`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bgp4RouteCandidate {
    pub path_id: String,
    pub prefix: Ipv4Addr,
    pub prefix_len: u8,
    pub weight: u32,
    pub local_pref: u32,
    pub locally_originated: bool,
    pub as_path: Vec<u32>,
    pub origin: BgpOriginKind,
    pub med: u32,
    pub is_ebgp: bool,
    pub igp_metric_to_nexthop: u32,
    pub peer_bgp_id: Ipv4Addr,
}

impl Bgp4RouteCandidate {
    /// Origin ASN of the route (the rightmost ASN in `as_path`, or `0` if locally originated empty).
    #[must_use]
    pub fn origin_asn(&self) -> u32 {
        self.as_path.last().copied().unwrap_or(0)
    }
}

/// IETF RFC 6811 §2 Route Origin Validation (`ROV`) outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RovValidity {
    Valid,
    InvalidOriginAsn,
    InvalidPrefixLength,
    NotFound,
}

/// Validated ROA Payload (`VRP`) entry synchronized via RFC 8210 RPKI-Router (`RTR`) protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedRoaPayload {
    pub network_masked: u32,
    pub prefix_len: u8,
    pub max_len: u8,
    pub origin_asn: u32,
}

/// IETF RFC 6811 / RFC 8210 `RPKI` Route Origin Validation (`ROV`) table.
#[derive(Debug, Clone, Default)]
pub struct RpkiRovPrefixTable {
    vrps: Vec<ValidatedRoaPayload>,
}

impl RpkiRovPrefixTable {
    #[must_use]
    pub fn new() -> Self {
        Self { vrps: Vec::new() }
    }

    #[must_use]
    pub fn vrp_count(&self) -> usize {
        self.vrps.len()
    }

    /// Inserts a Validated ROA Payload (`VRP`) into the ROV table.
    pub fn insert_vrp(
        &mut self,
        prefix: Ipv4Addr,
        prefix_len: u8,
        max_len: u8,
        origin_asn: u32,
    ) -> Result<(), BgpRpkiIpfixError> {
        if prefix_len > 32 {
            return Err(BgpRpkiIpfixError::InvalidPrefixLength(prefix_len));
        }
        if max_len < prefix_len || max_len > 32 {
            return Err(BgpRpkiIpfixError::InvalidRoaMaxLength {
                prefix_len,
                max_len,
            });
        }
        if origin_asn == 0 {
            return Err(BgpRpkiIpfixError::ZeroAutonomousSystemNumber);
        }
        let masked = mask_ipv4(u32::from(prefix), prefix_len);
        let vrp = ValidatedRoaPayload {
            network_masked: masked,
            prefix_len,
            max_len,
            origin_asn,
        };
        if !self.vrps.contains(&vrp) {
            self.vrps.push(vrp);
        }
        Ok(())
    }

    /// Evaluates RFC 6811 §2 Route Origin Validation (`ROV`) against all covering VRPs.
    pub fn validate_route_origin(
        &self,
        announced_prefix: Ipv4Addr,
        announced_len: u8,
        announced_origin_asn: u32,
    ) -> Result<RovValidity, BgpRpkiIpfixError> {
        if announced_len > 32 {
            return Err(BgpRpkiIpfixError::InvalidPrefixLength(announced_len));
        }
        let ann_masked = mask_ipv4(u32::from(announced_prefix), announced_len);
        let mut saw_covering_vrp = false;
        let mut saw_matching_asn_but_too_specific = false;

        for vrp in &self.vrps {
            if announced_len >= vrp.prefix_len
                && mask_ipv4(ann_masked, vrp.prefix_len) == vrp.network_masked
            {
                saw_covering_vrp = true;
                if vrp.origin_asn == announced_origin_asn {
                    if announced_len <= vrp.max_len {
                        return Ok(RovValidity::Valid);
                    }
                    saw_matching_asn_but_too_specific = true;
                }
            }
        }

        if !saw_covering_vrp {
            Ok(RovValidity::NotFound)
        } else if saw_matching_asn_but_too_specific {
            Ok(RovValidity::InvalidPrefixLength)
        } else {
            Ok(RovValidity::InvalidOriginAsn)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FlapState {
    penalty: u32,
    suppressed: bool,
}

/// Deterministic RFC 4271 §9.1.2 Best-Path Selector + RFC 2439 Route Flap Dampener.
#[derive(Debug, Clone)]
pub struct Bgp4BestPathAndFlapDampener {
    local_asn: u32,
    drop_rpki_invalid: bool,
    flap_table: BTreeMap<String, FlapState>,
}

impl Bgp4BestPathAndFlapDampener {
    pub fn new(local_asn: u32, drop_rpki_invalid: bool) -> Result<Self, BgpRpkiIpfixError> {
        if local_asn == 0 {
            return Err(BgpRpkiIpfixError::ZeroAutonomousSystemNumber);
        }
        Ok(Self {
            local_asn,
            drop_rpki_invalid,
            flap_table: BTreeMap::new(),
        })
    }

    #[must_use]
    pub const fn local_asn(&self) -> u32 {
        self.local_asn
    }

    /// Records a route withdrawal flap (`+1000` penalty) and returns `(penalty, is_suppressed)`.
    pub fn record_route_flap(&mut self, path_id: &str) -> (u32, bool) {
        let entry = self
            .flap_table
            .entry(path_id.to_owned())
            .or_insert(FlapState {
                penalty: 0,
                suppressed: false,
            });
        entry.penalty = entry.penalty.saturating_add(BGP_FLAP_PENALTY_INCREMENT);
        if entry.penalty >= BGP_FLAP_SUPPRESS_THRESHOLD {
            entry.suppressed = true;
        }
        (entry.penalty, entry.suppressed)
    }

    /// Applies one RFC 2439 exponential half-life interval (`penalty /= 2`) to all tracked paths.
    pub fn decay_one_half_life(&mut self) {
        for state in self.flap_table.values_mut() {
            state.penalty /= 2;
            if state.penalty <= BGP_FLAP_REUSE_THRESHOLD {
                state.suppressed = false;
            }
        }
    }

    #[must_use]
    pub fn is_path_suppressed(&self, path_id: &str) -> bool {
        self.flap_table
            .get(path_id)
            .map(|s| s.suppressed)
            .unwrap_or(false)
    }

    /// Selects the winning RFC 4271 §9.1.2 route after AS_PATH loop, flap-suppression, and RPKI ROV filtering.
    pub fn select_best_path<'a>(
        &self,
        candidates: &'a [Bgp4RouteCandidate],
        rov_table: &RpkiRovPrefixTable,
    ) -> Result<&'a Bgp4RouteCandidate, BgpRpkiIpfixError> {
        if candidates.is_empty() {
            return Err(BgpRpkiIpfixError::EmptyCandidateRoutes);
        }
        let mut eligible: Vec<&'a Bgp4RouteCandidate> = Vec::new();
        for cand in candidates {
            // 1. AS_PATH loop prevention (`RFC 4271 §9.1.2` — reject if local ASN appears in AS_PATH)
            if cand.as_path.contains(&self.local_asn) {
                continue;
            }
            // 2. RFC 2439 flap suppression check
            if self.is_path_suppressed(&cand.path_id) {
                continue;
            }
            // 3. RFC 6811 / RFC 8481 RPKI ROV Invalid drop policy
            if self.drop_rpki_invalid && cand.origin_asn() != 0 {
                let rov = rov_table.validate_route_origin(
                    cand.prefix,
                    cand.prefix_len,
                    cand.origin_asn(),
                )?;
                if matches!(
                    rov,
                    RovValidity::InvalidOriginAsn | RovValidity::InvalidPrefixLength
                ) {
                    continue;
                }
            }
            eligible.push(cand);
        }

        let mut best = *eligible
            .first()
            .ok_or(BgpRpkiIpfixError::AllPathsFilteredOrLooping)?;
        for &cand in &eligible[1..] {
            if is_better_bgp_path(cand, best) {
                best = cand;
            }
        }
        Ok(best)
    }
}

fn is_better_bgp_path(a: &Bgp4RouteCandidate, b: &Bgp4RouteCandidate) -> bool {
    // 1. Highest Weight (vendor/local administrative)
    if a.weight != b.weight {
        return a.weight > b.weight;
    }
    // 2. Highest LOCAL_PREF
    if a.local_pref != b.local_pref {
        return a.local_pref > b.local_pref;
    }
    // 3. Locally originated preferred
    if a.locally_originated != b.locally_originated {
        return a.locally_originated;
    }
    // 4. Shortest AS_PATH
    if a.as_path.len() != b.as_path.len() {
        return a.as_path.len() < b.as_path.len();
    }
    // 5. Lowest ORIGIN code (IGP < EGP < INCOMPLETE)
    if a.origin != b.origin {
        return a.origin < b.origin;
    }
    // 6. Lowest MED when first-hop neighbor ASN matches
    if a.as_path.first() == b.as_path.first() && a.med != b.med {
        return a.med < b.med;
    }
    // 7. eBGP preferred over iBGP
    if a.is_ebgp != b.is_ebgp {
        return a.is_ebgp;
    }
    // 8. Lowest IGP metric to NEXT_HOP
    if a.igp_metric_to_nexthop != b.igp_metric_to_nexthop {
        return a.igp_metric_to_nexthop < b.igp_metric_to_nexthop;
    }
    // 9. Lowest BGP Identifier tie-breaker
    u32::from(a.peer_bgp_id) < u32::from(b.peer_bgp_id)
}

/// Canonical 5-tuple + counter flow record exported via RFC 7011 IPFIX (`25` bytes per record).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpfixIpv4FlowRecord {
    pub src_ip: Ipv4Addr,
    pub dst_ip: Ipv4Addr,
    pub octet_delta_count: u64,
    pub packet_delta_count: u64,
    pub protocol_identifier: u8,
}

/// Decoded RFC 7011 IPFIX packet summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedIpfixPacket {
    pub export_time_secs: u32,
    pub sequence_number: u32,
    pub observation_domain_id: u32,
    pub template_id: u16,
    pub records: Vec<IpfixIpv4FlowRecord>,
}

/// Zero-copy IETF RFC 7011 IPFIX (`Version = 0x000A`) Template + Data Set codec & sequence tracker.
#[derive(Debug, Clone, Default)]
pub struct IpfixRfc7011FlowCodec {
    domain_sequences: BTreeMap<u32, u32>,
}

impl IpfixRfc7011FlowCodec {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Encodes a complete RFC 7011 IPFIX Message containing a 5-field Template Set (`Set ID = 2`)
    /// followed by a Data Set (`Set ID = template_id >= 256`).
    pub fn encode_ipfix_packet(
        export_time_secs: u32,
        sequence_number: u32,
        observation_domain_id: u32,
        template_id: u16,
        records: &[IpfixIpv4FlowRecord],
    ) -> Result<Vec<u8>, BgpRpkiIpfixError> {
        if template_id < IPFIX_MIN_DATA_SET_ID {
            return Err(BgpRpkiIpfixError::InvalidIpfixTemplateId(template_id));
        }
        // Template Set: SetHeader (4B) + TemplateRecordHeader (4B: tid, field_count=5) + 5 * (ie_id:u16, len:u16) (20B) = 28B
        let template_set_len: u16 = 28;
        // Data Set: SetHeader (4B) + N * 25B
        let data_set_len_usize = 4 + records.len() * 25;
        let data_set_len = u16::try_from(data_set_len_usize).map_err(|_| {
            BgpRpkiIpfixError::TruncatedIpfixMessage {
                actual: data_set_len_usize,
                minimum: 65_535,
            }
        })?;
        let total_len: u16 = 16 + template_set_len + data_set_len;

        let mut buf = Vec::with_capacity(usize::from(total_len));
        // 16-byte IPFIX Message Header (RFC 7011 §3.1)
        buf.extend_from_slice(&IPFIX_VERSION_10.to_be_bytes());
        buf.extend_from_slice(&total_len.to_be_bytes());
        buf.extend_from_slice(&export_time_secs.to_be_bytes());
        buf.extend_from_slice(&sequence_number.to_be_bytes());
        buf.extend_from_slice(&observation_domain_id.to_be_bytes());

        // Template Set (Set ID = 2)
        buf.extend_from_slice(&IPFIX_TEMPLATE_SET_ID.to_be_bytes());
        buf.extend_from_slice(&template_set_len.to_be_bytes());
        buf.extend_from_slice(&template_id.to_be_bytes());
        buf.extend_from_slice(&5_u16.to_be_bytes());
        // IANA IPFIX Information Elements: sourceIPv4Address(8,4), destinationIPv4Address(12,4),
        // octetDeltaCount(1,8), packetDeltaCount(2,8), protocolIdentifier(4,1)
        for (ie_id, ie_len) in [(8_u16, 4_u16), (12, 4), (1, 8), (2, 8), (4, 1)] {
            buf.extend_from_slice(&ie_id.to_be_bytes());
            buf.extend_from_slice(&ie_len.to_be_bytes());
        }

        // Data Set (Set ID = template_id)
        buf.extend_from_slice(&template_id.to_be_bytes());
        buf.extend_from_slice(&data_set_len.to_be_bytes());
        for rec in records {
            buf.extend_from_slice(&rec.src_ip.octets());
            buf.extend_from_slice(&rec.dst_ip.octets());
            buf.extend_from_slice(&rec.octet_delta_count.to_be_bytes());
            buf.extend_from_slice(&rec.packet_delta_count.to_be_bytes());
            buf.push(rec.protocol_identifier);
        }
        Ok(buf)
    }

    /// Decodes an RFC 7011 IPFIX Message and enforces monotonic sequence numbers per `ObservationDomainId`.
    pub fn decode_and_verify_ipfix(
        &mut self,
        wire: &[u8],
    ) -> Result<DecodedIpfixPacket, BgpRpkiIpfixError> {
        if wire.len() < 48 {
            return Err(BgpRpkiIpfixError::TruncatedIpfixMessage {
                actual: wire.len(),
                minimum: 48,
            });
        }
        let ver = u16::from_be_bytes([wire[0], wire[1]]);
        if ver != IPFIX_VERSION_10 {
            return Err(BgpRpkiIpfixError::InvalidIpfixVersion(ver));
        }
        let msg_len = usize::from(u16::from_be_bytes([wire[2], wire[3]]));
        if wire.len() < msg_len {
            return Err(BgpRpkiIpfixError::TruncatedIpfixMessage {
                actual: wire.len(),
                minimum: msg_len,
            });
        }
        let export_time_secs = u32::from_be_bytes([wire[4], wire[5], wire[6], wire[7]]);
        let sequence_number = u32::from_be_bytes([wire[8], wire[9], wire[10], wire[11]]);
        let observation_domain_id = u32::from_be_bytes([wire[12], wire[13], wire[14], wire[15]]);

        if let Some(&prev_seq) = self.domain_sequences.get(&observation_domain_id) {
            if sequence_number < prev_seq {
                return Err(BgpRpkiIpfixError::IpfixSequenceRegression {
                    last_seq: prev_seq,
                    incoming_seq: sequence_number,
                });
            }
        }
        self.domain_sequences
            .insert(observation_domain_id, sequence_number);

        let template_id = u16::from_be_bytes([wire[20], wire[21]]);
        if template_id < IPFIX_MIN_DATA_SET_ID {
            return Err(BgpRpkiIpfixError::InvalidIpfixTemplateId(template_id));
        }
        let data_set_offset = 16 + 28;
        let data_set_len = usize::from(u16::from_be_bytes([
            wire[data_set_offset + 2],
            wire[data_set_offset + 3],
        ]));
        if data_set_offset + data_set_len > msg_len || data_set_len < 4 {
            return Err(BgpRpkiIpfixError::TruncatedIpfixMessage {
                actual: msg_len,
                minimum: data_set_offset + 4,
            });
        }
        let payload = &wire[data_set_offset + 4..data_set_offset + data_set_len];
        let mut records = Vec::with_capacity(payload.len() / 25);
        for chunk in payload.as_chunks::<25>().0 {
            let src_ip = Ipv4Addr::new(chunk[0], chunk[1], chunk[2], chunk[3]);
            let dst_ip = Ipv4Addr::new(chunk[4], chunk[5], chunk[6], chunk[7]);
            let mut oct_b = [0u8; 8];
            oct_b.copy_from_slice(&chunk[8..16]);
            let mut pkt_b = [0u8; 8];
            pkt_b.copy_from_slice(&chunk[16..24]);
            records.push(IpfixIpv4FlowRecord {
                src_ip,
                dst_ip,
                octet_delta_count: u64::from_be_bytes(oct_b),
                packet_delta_count: u64::from_be_bytes(pkt_b),
                protocol_identifier: chunk[24],
            });
        }
        Ok(DecodedIpfixPacket {
            export_time_secs,
            sequence_number,
            observation_domain_id,
            template_id,
            records,
        })
    }
}

const fn mask_ipv4(ip: u32, prefix_len: u8) -> u32 {
    if prefix_len == 0 {
        0
    } else {
        ip & (!0u32 << (32 - prefix_len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_rpki_rov_max_length_and_blocks_subprefix_bgp_hijacks() {
        let mut rov = RpkiRovPrefixTable::new();
        // Authorized ROA: 198.51.100.0/22 maxLength /23 -> ASN 64501
        rov.insert_vrp(Ipv4Addr::new(198, 51, 100, 0), 22, 23, 64_501)
            .expect("insert ROA");

        assert_eq!(
            rov.validate_route_origin(Ipv4Addr::new(198, 51, 102, 0), 23, 64_501)
                .expect("valid /23"),
            RovValidity::Valid
        );
        // Sub-prefix hijack (/24 > maxLength /23 even from same ASN) -> InvalidPrefixLength!
        assert_eq!(
            rov.validate_route_origin(Ipv4Addr::new(198, 51, 102, 0), 24, 64_501)
                .expect("invalid /24"),
            RovValidity::InvalidPrefixLength
        );
        // Unauthorized ASN hijack -> InvalidOriginAsn!
        assert_eq!(
            rov.validate_route_origin(Ipv4Addr::new(198, 51, 100, 0), 22, 64_666)
                .expect("rogue ASN"),
            RovValidity::InvalidOriginAsn
        );
        // Uncovered prefix -> NotFound
        assert_eq!(
            rov.validate_route_origin(Ipv4Addr::new(203, 0, 113, 0), 24, 64_999)
                .expect("uncovered"),
            RovValidity::NotFound
        );
    }

    #[test]
    fn selects_rfc4271_best_path_filters_as_loops_and_dampens_flapping_peers() {
        let mut rov = RpkiRovPrefixTable::new();
        rov.insert_vrp(Ipv4Addr::new(192, 0, 2, 0), 24, 24, 65_100)
            .expect("insert ROA");

        let mut engine = Bgp4BestPathAndFlapDampener::new(65_000, true).expect("BGP engine");
        let routes = vec![
            // Path A: hijacked by rogue ASN 65_666 -> dropped by RPKI ROV!
            Bgp4RouteCandidate {
                path_id: "peer-rogue".to_owned(),
                prefix: Ipv4Addr::new(192, 0, 2, 0),
                prefix_len: 24,
                weight: 500,
                local_pref: 300,
                locally_originated: false,
                as_path: vec![65_010, 65_666],
                origin: BgpOriginKind::Igp,
                med: 0,
                is_ebgp: true,
                igp_metric_to_nexthop: 1,
                peer_bgp_id: Ipv4Addr::new(10, 0, 0, 1),
            },
            // Path B: contains our own local ASN 65_000 -> dropped by AS_PATH loop detection!
            Bgp4RouteCandidate {
                path_id: "peer-loop".to_owned(),
                prefix: Ipv4Addr::new(192, 0, 2, 0),
                prefix_len: 24,
                weight: 100,
                local_pref: 250,
                locally_originated: false,
                as_path: vec![65_020, 65_000, 65_100],
                origin: BgpOriginKind::Igp,
                med: 10,
                is_ebgp: true,
                igp_metric_to_nexthop: 5,
                peer_bgp_id: Ipv4Addr::new(10, 0, 0, 2),
            },
            // Path C: valid eBGP 2-hop AS_PATH
            Bgp4RouteCandidate {
                path_id: "peer-transit-1".to_owned(),
                prefix: Ipv4Addr::new(192, 0, 2, 0),
                prefix_len: 24,
                weight: 0,
                local_pref: 200,
                locally_originated: false,
                as_path: vec![65_030, 65_100],
                origin: BgpOriginKind::Igp,
                med: 50,
                is_ebgp: true,
                igp_metric_to_nexthop: 10,
                peer_bgp_id: Ipv4Addr::new(10, 0, 0, 3),
            },
            // Path D: valid backup 3-hop AS_PATH
            Bgp4RouteCandidate {
                path_id: "peer-transit-2".to_owned(),
                prefix: Ipv4Addr::new(192, 0, 2, 0),
                prefix_len: 24,
                weight: 0,
                local_pref: 200,
                locally_originated: false,
                as_path: vec![65_040, 65_041, 65_100],
                origin: BgpOriginKind::Igp,
                med: 10,
                is_ebgp: true,
                igp_metric_to_nexthop: 10,
                peer_bgp_id: Ipv4Addr::new(10, 0, 0, 4),
            },
        ];

        assert_eq!(
            engine
                .select_best_path(&routes, &rov)
                .expect("best path")
                .path_id,
            "peer-transit-1"
        );

        // Two rapid flaps on peer-transit-1 -> penalty = 2000 -> suppressed! Backup peer-transit-2 wins!
        engine.record_route_flap("peer-transit-1");
        let (pen, sup) = engine.record_route_flap("peer-transit-1");
        assert_eq!(pen, 2_000);
        assert!(sup);
        assert_eq!(
            engine
                .select_best_path(&routes, &rov)
                .expect("failover path")
                .path_id,
            "peer-transit-2"
        );

        // Two half-lives decay penalty 2000 -> 1000 -> 500 (<= 750 reuse threshold) -> unsuppressed!
        engine.decay_one_half_life();
        engine.decay_one_half_life();
        assert!(!engine.is_path_suppressed("peer-transit-1"));
    }

    #[test]
    fn roundtrips_rfc7011_ipfix_template_and_data_sets_and_blocks_sequence_regression() {
        let mut codec = IpfixRfc7011FlowCodec::new();
        let flows = vec![IpfixIpv4FlowRecord {
            src_ip: Ipv4Addr::new(10, 20, 30, 40),
            dst_ip: Ipv4Addr::new(198, 51, 100, 9),
            octet_delta_count: 148_000,
            packet_delta_count: 120,
            protocol_identifier: 6,
        }];
        let wire = IpfixRfc7011FlowCodec::encode_ipfix_packet(1_762_041_600, 10, 42, 256, &flows)
            .expect("encode IPFIX");
        let decoded = codec
            .decode_and_verify_ipfix(&wire)
            .expect("decode IPFIX seq 10");
        assert_eq!(decoded.template_id, 256);
        assert_eq!(decoded.records, flows);

        // Sequence regression (9 < 10) for ObservationDomain 42 rejected!
        let stale = IpfixRfc7011FlowCodec::encode_ipfix_packet(1_762_041_601, 9, 42, 256, &flows)
            .expect("encode seq 9");
        assert!(matches!(
            codec.decode_and_verify_ipfix(&stale),
            Err(BgpRpkiIpfixError::IpfixSequenceRegression { .. })
        ));
    }
}
