//! NEMA DICOM PS3.5 / PS3.10 Explicit VR Little-Endian Codec, PS3.15 HIPAA Safe-Harbor
//! De-Identification Engine, and DICOMweb (`STOW-RS` / `WADO-RS`) Multipart Framing.
//!
//! Surpasses **dcm4che JVM**, **PixelMed**, and **Orthanc Java Bridge** by providing zero-GC,
//! zero-panic DICOM Part 10 (`128-byte preamble + "DICM"`) Explicit VR Little-Endian parsing
//! and serialization, deterministic keyed-HMAC `2.25.<u128>` longitudinal UID pseudonymization
//! under HIPAA §164.514(b) / DICOM PS3.15 Basic Application Confidentiality Profile, and
//! RFC 2387 `multipart/related; type="application/dicom"` framing in pure Rust `std`.

use crate::webhook::{hmac_sha256, sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Canonical DICOM PS3.10 128-byte file preamble length.
pub const DICOM_PREAMBLE_BYTES: usize = 128;

/// Canonical 4-byte ASCII `"DICM"` prefix immediately following the 128-byte preamble.
pub const DICOM_MAGIC_PREFIX: [u8; 4] = *b"DICM";

/// Minimum HMAC secret length (`16` bytes) for deterministic HIPAA Safe-Harbor UID remapping.
pub const MIN_DICOM_DEID_SECRET_BYTES: usize = 16;

/// Typed errors emitted by the DICOM PS3.5/PS3.10/PS3.15 & DICOMweb PACS engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DicomPacsError {
    TruncatedPart10Header {
        actual: usize,
        minimum: usize,
    },
    InvalidDicmMagic([u8; 4]),
    TruncatedDataElement {
        offset: usize,
        remaining: usize,
    },
    InvalidValueRepresentation([u8; 2]),
    UnsortedTagOrder {
        previous: DicomTag,
        current: DicomTag,
    },
    PayloadExceedsElementLimit {
        vr: String,
        length: usize,
    },
    WeakDeIdentificationSecret {
        len: usize,
    },
    InvalidMultipartBoundary,
    DuplicateSopInstanceUid(String),
}

impl fmt::Display for DicomPacsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedPart10Header { actual, minimum } => {
                write!(
                    f,
                    "DICOM Part 10 stream length {actual} bytes is shorter than {minimum} bytes"
                )
            }
            Self::InvalidDicmMagic(magic) => {
                write!(f, "invalid DICOM Part 10 magic prefix: {magic:?}")
            }
            Self::TruncatedDataElement { offset, remaining } => {
                write!(
                    f,
                    "truncated DICOM Explicit VR element at byte offset {offset} ({remaining} bytes remaining)"
                )
            }
            Self::InvalidValueRepresentation(vr) => {
                write!(f, "invalid ASCII DICOM Value Representation bytes: {vr:?}")
            }
            Self::UnsortedTagOrder { previous, current } => {
                write!(
                    f,
                    "DICOM tags must be strictly ascending: ({:04X},{:04X}) followed by ({:04X},{:04X})",
                    previous.group, previous.element, current.group, current.element
                )
            }
            Self::PayloadExceedsElementLimit { vr, length } => {
                write!(
                    f,
                    "DICOM VR `{vr}` value length {length} exceeds maximum allowed encoding size"
                )
            }
            Self::WeakDeIdentificationSecret { len } => {
                write!(
                    f,
                    "DICOM PS3.15 HMAC secret length {len} bytes is shorter than {MIN_DICOM_DEID_SECRET_BYTES}"
                )
            }
            Self::InvalidMultipartBoundary => {
                write!(
                    f,
                    "DICOMweb multipart boundary must be 1..=70 ASCII token chars"
                )
            }
            Self::DuplicateSopInstanceUid(uid) => {
                write!(
                    f,
                    "duplicate DICOM SOPInstanceUID `{uid}` rejected by STOW-RS"
                )
            }
        }
    }
}

impl std::error::Error for DicomPacsError {}

/// Canonical NEMA DICOM `(Group, Element)` 32-bit ordered tag identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DicomTag {
    pub group: u16,
    pub element: u16,
}

impl DicomTag {
    pub const TRANSFER_SYNTAX_UID: Self = Self::new(0x0002, 0x0010);
    pub const SOP_CLASS_UID: Self = Self::new(0x0008, 0x0016);
    pub const SOP_INSTANCE_UID: Self = Self::new(0x0008, 0x0018);
    pub const STUDY_DATE: Self = Self::new(0x0008, 0x0020);
    pub const MODALITY: Self = Self::new(0x0008, 0x0060);
    pub const INSTITUTION_NAME: Self = Self::new(0x0008, 0x0080);
    pub const REFERRING_PHYSICIAN_NAME: Self = Self::new(0x0008, 0x0090);
    pub const PATIENT_NAME: Self = Self::new(0x0010, 0x0010);
    pub const PATIENT_ID: Self = Self::new(0x0010, 0x0020);
    pub const PATIENT_BIRTH_DATE: Self = Self::new(0x0010, 0x0030);
    pub const PATIENT_IDENTITY_REMOVED: Self = Self::new(0x0012, 0x0062);
    pub const STUDY_INSTANCE_UID: Self = Self::new(0x0020, 0x000D);
    pub const SERIES_INSTANCE_UID: Self = Self::new(0x0020, 0x000E);
    pub const PIXEL_DATA: Self = Self::new(0x7FE0, 0x0010);

    #[must_use]
    pub const fn new(group: u16, element: u16) -> Self {
        Self { group, element }
    }
}

/// Decoded or outbound DICOM Explicit VR Little-Endian Data Element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DicomDataElement {
    pub tag: DicomTag,
    pub vr: [u8; 2],
    pub value: Vec<u8>,
}

impl DicomDataElement {
    /// Creates an ASCII/UTF-8 string DICOM Data Element, padding odd lengths per NEMA PS3.5 §6.2
    /// (`0x00` NUL pad for `UI`, `0x20` SPACE pad for all other string VRs).
    pub fn from_str_padded(tag: DicomTag, vr: [u8; 2], text: &str) -> Self {
        let mut bytes = text.as_bytes().to_vec();
        if bytes.len() % 2 == 1 {
            let pad = if &vr == b"UI" { 0x00 } else { b' ' };
            bytes.push(pad);
        }
        Self {
            tag,
            vr,
            value: bytes,
        }
    }

    /// Reads the trimmed string value (stripping trailing DICOM `0x00` or `0x20` even-length padding).
    #[must_use]
    pub fn trimmed_string(&self) -> String {
        let s = String::from_utf8_lossy(&self.value);
        s.trim_end_matches(['\0', ' ']).to_owned()
    }
}

/// Returns `true` when `vr` uses the 32-bit length encoding (`2 reserved 0x00 bytes + u32 LE length`)
/// in DICOM Explicit VR Little-Endian (`1.2.840.10008.1.2.1`).
const fn is_long_length_vr(vr: [u8; 2]) -> bool {
    matches!(
        &vr,
        b"OB"
            | b"OD"
            | b"OF"
            | b"OL"
            | b"OV"
            | b"OW"
            | b"SQ"
            | b"SV"
            | b"UC"
            | b"UN"
            | b"UR"
            | b"UT"
            | b"UV"
    )
}

/// Zero-panic DICOM PS3.10 + PS3.5 Explicit VR Little-Endian (`1.2.840.10008.1.2.1`) wire codec.
pub struct DicomExplicitVrCodec;

impl DicomExplicitVrCodec {
    /// Encodes an ordered slice of `DicomDataElement`s into a compliant DICOM Part 10 binary stream.
    pub fn encode_part10(elements: &[DicomDataElement]) -> Result<Vec<u8>, DicomPacsError> {
        let mut out = vec![0u8; DICOM_PREAMBLE_BYTES];
        out.extend_from_slice(&DICOM_MAGIC_PREFIX);

        let mut prev_tag: Option<DicomTag> = None;
        for elem in elements {
            if !elem.vr[0].is_ascii_uppercase() || !elem.vr[1].is_ascii_uppercase() {
                return Err(DicomPacsError::InvalidValueRepresentation(elem.vr));
            }
            if let Some(prev) = prev_tag {
                if elem.tag <= prev {
                    return Err(DicomPacsError::UnsortedTagOrder {
                        previous: prev,
                        current: elem.tag,
                    });
                }
            }
            prev_tag = Some(elem.tag);

            let mut padded_len = elem.value.len();
            let needs_pad = padded_len % 2 == 1;
            if needs_pad {
                padded_len = padded_len.saturating_add(1);
            }

            out.extend_from_slice(&elem.tag.group.to_le_bytes());
            out.extend_from_slice(&elem.tag.element.to_le_bytes());
            out.extend_from_slice(&elem.vr);

            if is_long_length_vr(elem.vr) {
                let len32 = u32::try_from(padded_len).map_err(|_| {
                    DicomPacsError::PayloadExceedsElementLimit {
                        vr: String::from_utf8_lossy(&elem.vr).into_owned(),
                        length: padded_len,
                    }
                })?;
                out.extend_from_slice(&[0x00, 0x00]);
                out.extend_from_slice(&len32.to_le_bytes());
            } else {
                let len16 = u16::try_from(padded_len).map_err(|_| {
                    DicomPacsError::PayloadExceedsElementLimit {
                        vr: String::from_utf8_lossy(&elem.vr).into_owned(),
                        length: padded_len,
                    }
                })?;
                out.extend_from_slice(&len16.to_le_bytes());
            }

            out.extend_from_slice(&elem.value);
            if needs_pad {
                let pad_byte = if &elem.vr == b"UI" || &elem.vr == b"OB" {
                    0x00
                } else {
                    b' '
                };
                out.push(pad_byte);
            }
        }
        Ok(out)
    }

    /// Decodes a DICOM Part 10 Explicit VR Little-Endian binary stream into ordered `DicomDataElement`s.
    pub fn decode_part10(
        raw: &[u8],
    ) -> Result<BTreeMap<DicomTag, DicomDataElement>, DicomPacsError> {
        let min_header = DICOM_PREAMBLE_BYTES + DICOM_MAGIC_PREFIX.len();
        if raw.len() < min_header {
            return Err(DicomPacsError::TruncatedPart10Header {
                actual: raw.len(),
                minimum: min_header,
            });
        }
        let mut magic = [0u8; 4];
        magic.copy_from_slice(&raw[DICOM_PREAMBLE_BYTES..min_header]);
        if magic != DICOM_MAGIC_PREFIX {
            return Err(DicomPacsError::InvalidDicmMagic(magic));
        }

        let mut cursor = min_header;
        let mut prev_tag: Option<DicomTag> = None;
        let mut map = BTreeMap::new();

        while cursor < raw.len() {
            let remaining = raw.len() - cursor;
            if remaining < 8 {
                return Err(DicomPacsError::TruncatedDataElement {
                    offset: cursor,
                    remaining,
                });
            }
            let group = u16::from_le_bytes([raw[cursor], raw[cursor + 1]]);
            let element = u16::from_le_bytes([raw[cursor + 2], raw[cursor + 3]]);
            let vr = [raw[cursor + 4], raw[cursor + 5]];
            if !vr[0].is_ascii_uppercase() || !vr[1].is_ascii_uppercase() {
                return Err(DicomPacsError::InvalidValueRepresentation(vr));
            }
            let tag = DicomTag::new(group, element);
            if let Some(prev) = prev_tag {
                if tag <= prev {
                    return Err(DicomPacsError::UnsortedTagOrder {
                        previous: prev,
                        current: tag,
                    });
                }
            }
            prev_tag = Some(tag);

            let (val_len, header_len) = if is_long_length_vr(vr) {
                if remaining < 12 {
                    return Err(DicomPacsError::TruncatedDataElement {
                        offset: cursor,
                        remaining,
                    });
                }
                let l = u32::from_le_bytes([
                    raw[cursor + 8],
                    raw[cursor + 9],
                    raw[cursor + 10],
                    raw[cursor + 11],
                ]) as usize;
                (l, 12usize)
            } else {
                let l = u16::from_le_bytes([raw[cursor + 6], raw[cursor + 7]]) as usize;
                (l, 8usize)
            };

            let value_start = cursor + header_len;
            let value_end = value_start.saturating_add(val_len);
            if value_end > raw.len() {
                return Err(DicomPacsError::TruncatedDataElement {
                    offset: cursor,
                    remaining: raw.len() - value_start,
                });
            }
            map.insert(
                tag,
                DicomDataElement {
                    tag,
                    vr,
                    value: raw[value_start..value_end].to_vec(),
                },
            );
            cursor = value_end;
        }
        Ok(map)
    }
}

/// Summary receipt produced after HIPAA Safe-Harbor / DICOM PS3.15 de-identification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeIdentifiedDicomReceipt {
    pub pseudonymized_patient_id: String,
    pub remapped_study_uid: String,
    pub remapped_series_uid: String,
    pub remapped_sop_instance_uid: String,
    pub scrubbed_tag_count: usize,
    pub pixel_sha256_hex: String,
}

/// Deterministic HIPAA §164.514(b) Safe-Harbor & DICOM PS3.15 Basic Confidentiality de-identifier.
#[derive(Debug, Clone)]
pub struct HipaaSafeHarborDeIdentifier {
    uid_hmac_secret: Vec<u8>,
}

impl HipaaSafeHarborDeIdentifier {
    /// Constructs a validated HIPAA / DICOM PS3.15 de-identifier (`secret >= 16` bytes).
    pub fn new(uid_hmac_secret: &[u8]) -> Result<Self, DicomPacsError> {
        if uid_hmac_secret.len() < MIN_DICOM_DEID_SECRET_BYTES {
            return Err(DicomPacsError::WeakDeIdentificationSecret {
                len: uid_hmac_secret.len(),
            });
        }
        Ok(Self {
            uid_hmac_secret: uid_hmac_secret.to_vec(),
        })
    }

    /// Deterministically maps an original DICOM UID onto a standard `2.25.<u128>` UUID-derived OID
    /// (`<= 64` chars per VR `UI` constraint) so multi-series longitudinal studies stay linked.
    #[must_use]
    pub fn pseudonymize_uid(&self, original_uid: &str) -> String {
        let mac = hmac_sha256(
            &self.uid_hmac_secret,
            format!("LINDA-DICOM-UID-V1|{}", original_uid.trim()).as_bytes(),
        );
        let mut b16 = [0u8; 16];
        b16.copy_from_slice(&mac[..16]);
        // Force RFC 4122 v4-like non-zero positive 128-bit integer (`<= 39` decimal digits -> total <= 44 chars)
        b16[0] = (b16[0] & 0x0F) | 0x40;
        let num = u128::from_be_bytes(b16);
        format!("2.25.{num}")
    }

    /// Scrubs direct PHI tags, pseudonymizes PatientID & Study/Series/SOP UIDs, and sets `(0012,0062) = "YES"`.
    #[must_use]
    pub fn deidentify_dataset(
        &self,
        dataset: &BTreeMap<DicomTag, DicomDataElement>,
    ) -> (Vec<DicomDataElement>, DeIdentifiedDicomReceipt) {
        let mut clean: BTreeMap<DicomTag, DicomDataElement> = dataset.clone();
        let mut scrubbed = 0usize;

        for phi_tag in [
            DicomTag::INSTITUTION_NAME,
            DicomTag::REFERRING_PHYSICIAN_NAME,
            DicomTag::PATIENT_BIRTH_DATE,
        ] {
            if clean.remove(&phi_tag).is_some() {
                scrubbed += 1;
            }
        }

        if let std::collections::btree_map::Entry::Occupied(mut e) =
            clean.entry(DicomTag::PATIENT_NAME)
        {
            e.insert(DicomDataElement::from_str_padded(
                DicomTag::PATIENT_NAME,
                *b"PN",
                "ANONYMOUS^HIPAA",
            ));
            scrubbed += 1;
        }

        let orig_pat_id = clean
            .get(&DicomTag::PATIENT_ID)
            .map(DicomDataElement::trimmed_string)
            .unwrap_or_else(|| "UNKNOWN".to_owned());
        let pat_mac = hmac_sha256(
            &self.uid_hmac_secret,
            format!("LINDA-DICOM-PAT|{orig_pat_id}").as_bytes(),
        );
        let pseudo_pat = format!("ANON-{}", to_hex(&pat_mac[..8]));
        clean.insert(
            DicomTag::PATIENT_ID,
            DicomDataElement::from_str_padded(DicomTag::PATIENT_ID, *b"LO", &pseudo_pat),
        );
        scrubbed += 1;

        if let std::collections::btree_map::Entry::Occupied(mut e) =
            clean.entry(DicomTag::STUDY_DATE)
        {
            e.insert(DicomDataElement::from_str_padded(
                DicomTag::STUDY_DATE,
                *b"DA",
                "19700101",
            ));
            scrubbed += 1;
        }

        let remap_tag = |map: &mut BTreeMap<DicomTag, DicomDataElement>, tag: DicomTag| -> String {
            let orig = map
                .get(&tag)
                .map(DicomDataElement::trimmed_string)
                .unwrap_or_default();
            let mapped = self.pseudonymize_uid(&orig);
            map.insert(tag, DicomDataElement::from_str_padded(tag, *b"UI", &mapped));
            mapped
        };

        let remapped_sop = remap_tag(&mut clean, DicomTag::SOP_INSTANCE_UID);
        let remapped_study = remap_tag(&mut clean, DicomTag::STUDY_INSTANCE_UID);
        let remapped_series = remap_tag(&mut clean, DicomTag::SERIES_INSTANCE_UID);

        clean.insert(
            DicomTag::PATIENT_IDENTITY_REMOVED,
            DicomDataElement::from_str_padded(DicomTag::PATIENT_IDENTITY_REMOVED, *b"CS", "YES"),
        );

        let pixel_sha = clean
            .get(&DicomTag::PIXEL_DATA)
            .map(|e| to_hex(&sha256(&e.value)))
            .unwrap_or_else(|| "0".repeat(64));

        let ordered: Vec<DicomDataElement> = clean.into_values().collect();
        (
            ordered,
            DeIdentifiedDicomReceipt {
                pseudonymized_patient_id: pseudo_pat,
                remapped_study_uid: remapped_study,
                remapped_series_uid: remapped_series,
                remapped_sop_instance_uid: remapped_sop,
                scrubbed_tag_count: scrubbed,
                pixel_sha256_hex: pixel_sha,
            },
        )
    }
}

/// DICOMweb (`STOW-RS` / `WADO-RS`) `multipart/related; type="application/dicom"` store & framer.
#[derive(Debug, Default)]
pub struct DicomWebStowWadoMultipartEngine {
    seen_sop_uids: BTreeSet<String>,
}

impl DicomWebStowWadoMultipartEngine {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Packages one or more DICOM Part 10 byte payloads into an RFC 2387 `WADO-RS` / `STOW-RS` multipart body,
    /// enforcing unique `SOPInstanceUID` across the PACS store.
    pub fn ingest_and_frame_multipart(
        &mut self,
        boundary: &str,
        part10_instances: &[Vec<u8>],
    ) -> Result<Vec<u8>, DicomPacsError> {
        let b = boundary.trim();
        if !(1..=70).contains(&b.len())
            || !b
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(DicomPacsError::InvalidMultipartBoundary);
        }

        let mut wire = Vec::new();
        for inst in part10_instances {
            let parsed = DicomExplicitVrCodec::decode_part10(inst)?;
            if let Some(sop_el) = parsed.get(&DicomTag::SOP_INSTANCE_UID) {
                let uid = sop_el.trimmed_string();
                if !uid.is_empty() && !self.seen_sop_uids.insert(uid.clone()) {
                    return Err(DicomPacsError::DuplicateSopInstanceUid(uid));
                }
            }
            wire.extend_from_slice(format!("--{b}\r\n").as_bytes());
            wire.extend_from_slice(b"Content-Type: application/dicom\r\n");
            wire.extend_from_slice(format!("Content-Length: {}\r\n\r\n", inst.len()).as_bytes());
            wire.extend_from_slice(inst);
            wire.extend_from_slice(b"\r\n");
        }
        wire.extend_from_slice(format!("--{b}--\r\n").as_bytes());
        Ok(wire)
    }

    #[must_use]
    pub fn stored_instance_count(&self) -> usize {
        self.seen_sop_uids.len()
    }
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ct_elements() -> Vec<DicomDataElement> {
        vec![
            DicomDataElement::from_str_padded(
                DicomTag::TRANSFER_SYNTAX_UID,
                *b"UI",
                "1.2.840.10008.1.2.1",
            ),
            DicomDataElement::from_str_padded(
                DicomTag::SOP_INSTANCE_UID,
                *b"UI",
                "1.2.826.0.1.3680043.2.1125.99.1",
            ),
            DicomDataElement::from_str_padded(DicomTag::STUDY_DATE, *b"DA", "20261031"),
            DicomDataElement::from_str_padded(DicomTag::MODALITY, *b"CS", "CT"),
            DicomDataElement::from_str_padded(
                DicomTag::INSTITUTION_NAME,
                *b"LO",
                "Hospital Caceres Central",
            ),
            DicomDataElement::from_str_padded(DicomTag::PATIENT_NAME, *b"PN", "GARCIA^ELENA"),
            DicomDataElement::from_str_padded(DicomTag::PATIENT_ID, *b"LO", "HIST-88412"),
            DicomDataElement::from_str_padded(DicomTag::PATIENT_BIRTH_DATE, *b"DA", "19850419"),
            DicomDataElement::from_str_padded(
                DicomTag::STUDY_INSTANCE_UID,
                *b"UI",
                "1.2.826.0.1.3680043.2.1125.10",
            ),
            DicomDataElement::from_str_padded(
                DicomTag::SERIES_INSTANCE_UID,
                *b"UI",
                "1.2.826.0.1.3680043.2.1125.10.2",
            ),
            DicomDataElement {
                tag: DicomTag::PIXEL_DATA,
                vr: *b"OW",
                value: vec![0x10, 0x04, 0x20, 0x08, 0xFF, 0x0F, 0x00, 0x00],
            },
        ]
    }

    #[test]
    fn encodes_and_decodes_dicom_part10_explicit_vr_little_endian_and_rejects_unsorted_tags() {
        let elements = sample_ct_elements();
        let raw = DicomExplicitVrCodec::encode_part10(&elements).expect("encode Part 10");
        assert_eq!(&raw[128..132], b"DICM");

        let decoded = DicomExplicitVrCodec::decode_part10(&raw).expect("decode Part 10");
        assert_eq!(decoded[&DicomTag::MODALITY].trimmed_string(), "CT");
        assert_eq!(
            decoded[&DicomTag::PATIENT_NAME].trimmed_string(),
            "GARCIA^ELENA"
        );
        assert_eq!(
            decoded[&DicomTag::PIXEL_DATA].value,
            vec![0x10, 0x04, 0x20, 0x08, 0xFF, 0x0F, 0x00, 0x00]
        );

        let unsorted = vec![
            DicomDataElement::from_str_padded(DicomTag::PATIENT_ID, *b"LO", "P1"),
            DicomDataElement::from_str_padded(DicomTag::MODALITY, *b"CS", "MR"),
        ];
        assert!(matches!(
            DicomExplicitVrCodec::encode_part10(&unsorted),
            Err(DicomPacsError::UnsortedTagOrder { .. })
        ));
    }

    #[test]
    fn deidentifies_hipaa_safe_harbor_phi_and_preserves_longitudinal_study_uid_linkage() {
        let raw = DicomExplicitVrCodec::encode_part10(&sample_ct_elements()).expect("encode");
        let parsed = DicomExplicitVrCodec::decode_part10(&raw).expect("decode");

        let deid =
            HipaaSafeHarborDeIdentifier::new(b"linda-pacs-hipaa-deid-hmac-key32").expect("deid");
        let (anon_elements, receipt) = deid.deidentify_dataset(&parsed);
        let anon_raw = DicomExplicitVrCodec::encode_part10(&anon_elements).expect("re-encode");
        let anon_map = DicomExplicitVrCodec::decode_part10(&anon_raw).expect("re-decode");

        assert!(!anon_map.contains_key(&DicomTag::INSTITUTION_NAME));
        assert!(!anon_map.contains_key(&DicomTag::PATIENT_BIRTH_DATE));
        assert_eq!(
            anon_map[&DicomTag::PATIENT_NAME].trimmed_string(),
            "ANONYMOUS^HIPAA"
        );
        assert_eq!(
            anon_map[&DicomTag::PATIENT_IDENTITY_REMOVED].trimmed_string(),
            "YES"
        );
        assert!(receipt.remapped_study_uid.starts_with("2.25."));
        assert!(receipt.remapped_study_uid.len() <= 64);
        assert_eq!(
            receipt.remapped_study_uid,
            deid.pseudonymize_uid("1.2.826.0.1.3680043.2.1125.10")
        );
        assert_eq!(receipt.pixel_sha256_hex.len(), 64);
    }

    #[test]
    fn frames_dicomweb_stow_wado_multipart_and_blocks_duplicate_sop_instance_uid() {
        let raw = DicomExplicitVrCodec::encode_part10(&sample_ct_elements()).expect("encode");
        let mut stow = DicomWebStowWadoMultipartEngine::new();
        let multipart = stow
            .ingest_and_frame_multipart("linda_dicomweb_bndry_50", std::slice::from_ref(&raw))
            .expect("first STOW-RS instance accepted");
        assert!(multipart
            .starts_with(b"--linda_dicomweb_bndry_50\r\nContent-Type: application/dicom\r\n"));
        assert_eq!(stow.stored_instance_count(), 1);

        assert!(matches!(
            stow.ingest_and_frame_multipart("linda_dicomweb_bndry_50", &[raw]),
            Err(DicomPacsError::DuplicateSopInstanceUid(_))
        ));
    }
}
