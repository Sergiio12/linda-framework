//! C2PA v2.1 Content Credentials, ISO/IEC 19566-5 `JUMBF` Superboxes & EU AI Act Art. 50 Media Provenance.
//!
//! Surpasses Adobe `c2pa-java` JNI wrappers, `BouncyCastle` CMS provenance stacks, and IPTC metadata
//! toolkits with pure-`std`, zero-reflection, zero-panic cryptographic provenance primitives:
//! - [`JumbfSuperBoxCodec`]: Encodes and parses **ISO/IEC 19566-5 JUMBF (`jumb` / `jumd`)** hierarchical
//!   boxes carrying C2PA Manifest Store (`c2pa`), Claim (`c2ma`), Assertion Store (`c2as`), and Claim
//!   Signature (`c2cs`) 16-byte UUIDs with strict length-bounds verification.
//! - [`C2paHardBindingExclusionHasher`]: Computes **C2PA `c2pa.hash.data` byte-range exclusion SHA-256**
//!   digests so an embedded JUMBF manifest box at `[manifest_offset..manifest_offset + manifest_len)`
//!   never invalidates the host JPEG/MP4/PNG/WAV asset digest, while detecting single-bit pixel tampering.
//! - [`C2paClaimManifestVerifier`]: Enforces **EU AI Act Art. 50 / IPTC Digital Source Type** disclosure
//!   (`trainedAlgorithmicMedia`, `compositeWithTrainedAlgorithmicMedia`, `digitalCapture`), verifies
//!   hashed assertion URIs (`self#jumbf=/c2pa/...`), and validates constant-time COSE-style claim signatures.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use crate::webhook::{hmac_sha256, sha256};

/// ISO BMFF / JUMBF 4CC for a JUMBF Superbox (`"jumb"`).
pub const JUMBF_SUPERBOX_FOURCC: [u8; 4] = *b"jumb";

/// ISO BMFF / JUMBF 4CC for a JUMBF Description Box (`"jumd"`).
pub const JUMBF_DESC_FOURCC: [u8; 4] = *b"jumd";

/// C2PA v2.1 JUMBF UUID for a Manifest Store (`"c2pa" || 0x0011_0010_8000_00AA00389B71`).
pub const C2PA_MANIFEST_STORE_UUID: [u8; 16] = [
    0x63, 0x32, 0x70, 0x61, 0x00, 0x11, 0x00, 0x10, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// C2PA v2.1 JUMBF UUID for a Claim v2 box (`"c2ma" || 0x0011_0010_8000_00AA00389B71`).
pub const C2PA_CLAIM_V2_UUID: [u8; 16] = [
    0x63, 0x32, 0x6D, 0x61, 0x00, 0x11, 0x00, 0x10, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// Maximum JUMBF payload size accepted in memory (`16 MiB`).
pub const MAX_JUMBF_BOX_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

/// IPTC / C2PA v2.1 `digitalSourceType` classification (mandatory for EU AI Act Art. 50 synthetic media).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum C2paDigitalSourceType {
    /// Camera / microphone sensor hardware capture (`http://cv.iptc.org/newscodes/digitalsourcetype/digitalCapture`).
    DigitalCapture,
    /// Pure generative AI output (`http://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia`).
    TrainedAlgorithmicMedia,
    /// Human capture edited with generative AI (`compositeWithTrainedAlgorithmicMedia`).
    CompositeWithTrainedAlgorithmicMedia,
}

impl C2paDigitalSourceType {
    #[must_use]
    pub const fn iptc_uri(self) -> &'static str {
        match self {
            Self::DigitalCapture => "http://cv.iptc.org/newscodes/digitalsourcetype/digitalCapture",
            Self::TrainedAlgorithmicMedia => {
                "http://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia"
            }
            Self::CompositeWithTrainedAlgorithmicMedia => {
                "http://cv.iptc.org/newscodes/digitalsourcetype/compositeWithTrainedAlgorithmicMedia"
            }
        }
    }

    #[must_use]
    pub const fn is_synthetic_ai(self) -> bool {
        matches!(
            self,
            Self::TrainedAlgorithmicMedia | Self::CompositeWithTrainedAlgorithmicMedia
        )
    }
}

/// Errors produced by C2PA / JUMBF provenance codecs and verifiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum C2paProvenanceError {
    EmptyLabelOrGenerator,
    PayloadTooLarge {
        actual: usize,
        max: usize,
    },
    TruncatedJumbfBox {
        actual_len: usize,
    },
    InvalidJumbfBoxFourCc([u8; 4]),
    UnterminatedJumbfLabel,
    InvalidExclusionRange {
        offset: usize,
        length: usize,
        asset_len: usize,
    },
    HardBindingDigestMismatch,
    AssertionDigestMismatch {
        jumbf_uri: String,
    },
    MissingAssertionReference {
        jumbf_uri: String,
    },
    InvalidSigningSecretLength(usize),
    ClaimSignatureInvalid,
    UndeclaredSyntheticAiSource,
}

impl fmt::Display for C2paProvenanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyLabelOrGenerator => {
                write!(f, "C2PA JUMBF label or claim_generator must not be empty")
            }
            Self::PayloadTooLarge { actual, max } => {
                write!(f, "JUMBF payload length {actual} exceeds limit {max}")
            }
            Self::TruncatedJumbfBox { actual_len } => {
                write!(
                    f,
                    "truncated ISO/IEC 19566-5 JUMBF box ({actual_len} bytes)"
                )
            }
            Self::InvalidJumbfBoxFourCc(cc) => {
                write!(f, "unexpected JUMBF 4CC {cc:02X?}")
            }
            Self::UnterminatedJumbfLabel => {
                write!(f, "JUMBF description box label missing NUL terminator")
            }
            Self::InvalidExclusionRange {
                offset,
                length,
                asset_len,
            } => write!(
                f,
                "invalid c2pa.hash.data exclusion [{offset}..{}) for asset of {asset_len} bytes",
                offset.saturating_add(*length)
            ),
            Self::HardBindingDigestMismatch => {
                write!(
                    f,
                    "C2PA c2pa.hash.data hard-binding SHA-256 mismatch (asset tampered)"
                )
            }
            Self::AssertionDigestMismatch { jumbf_uri } => {
                write!(f, "C2PA assertion hash mismatch for `{jumbf_uri}`")
            }
            Self::MissingAssertionReference { jumbf_uri } => {
                write!(
                    f,
                    "C2PA claim missing required assertion reference `{jumbf_uri}`"
                )
            }
            Self::InvalidSigningSecretLength(len) => {
                write!(
                    f,
                    "C2PA COSE signing key must be at least 16 bytes (got {len})"
                )
            }
            Self::ClaimSignatureInvalid => {
                write!(f, "C2PA c2cs COSE claim signature verification failed")
            }
            Self::UndeclaredSyntheticAiSource => {
                write!(
                    f,
                    "EU AI Act Art. 50 violation: AI model metadata present without IPTC AI digitalSourceType"
                )
            }
        }
    }
}

impl Error for C2paProvenanceError {}

/// Parsed ISO/IEC 19566-5 JUMBF Superbox (`jumb` -> `jumd` + content box).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedJumbfSuperBox {
    pub type_uuid: [u8; 16],
    pub toggles: u8,
    pub label: String,
    pub content_fourcc: [u8; 4],
    pub content_payload: Vec<u8>,
}

/// Deterministic ISO/IEC 19566-5 JUMBF Superbox encoder and parser.
#[derive(Debug, Default, Clone, Copy)]
pub struct JumbfSuperBoxCodec;

impl JumbfSuperBoxCodec {
    /// Encodes a JUMBF Superbox (`jumb`) containing a requestable `jumd` description box (`toggles = 0x03`)
    /// followed by a typed content box (`content_fourcc`, e.g., `*b"cbor"` or `*b"json"`).
    pub fn encode_superbox(
        type_uuid: [u8; 16],
        label: &str,
        content_fourcc: [u8; 4],
        content_payload: &[u8],
    ) -> Result<Vec<u8>, C2paProvenanceError> {
        let clean_label = label.trim();
        if clean_label.is_empty() || clean_label.as_bytes().contains(&0) {
            return Err(C2paProvenanceError::EmptyLabelOrGenerator);
        }
        if content_payload.len() > MAX_JUMBF_BOX_PAYLOAD_BYTES {
            return Err(C2paProvenanceError::PayloadTooLarge {
                actual: content_payload.len(),
                max: MAX_JUMBF_BOX_PAYLOAD_BYTES,
            });
        }

        // jumd box: 4B len + 4B "jumd" + 16B UUID + 1B toggles (0x03 = requestable + label present) + label + NUL
        let jumd_len = 8 + 16 + 1 + clean_label.len() + 1;
        // content box: 4B len + 4B fourcc + payload
        let content_box_len = 8 + content_payload.len();
        let superbox_len = 8 + jumd_len + content_box_len;

        let mut out = Vec::with_capacity(superbox_len);
        out.extend_from_slice(&(superbox_len as u32).to_be_bytes());
        out.extend_from_slice(&JUMBF_SUPERBOX_FOURCC);

        out.extend_from_slice(&(jumd_len as u32).to_be_bytes());
        out.extend_from_slice(&JUMBF_DESC_FOURCC);
        out.extend_from_slice(&type_uuid);
        out.push(0x03);
        out.extend_from_slice(clean_label.as_bytes());
        out.push(0x00);

        out.extend_from_slice(&(content_box_len as u32).to_be_bytes());
        out.extend_from_slice(&content_fourcc);
        out.extend_from_slice(content_payload);
        Ok(out)
    }

    /// Parses and validates a binary ISO/IEC 19566-5 JUMBF Superbox without copying untrusted bounds blindly.
    pub fn decode_superbox(raw: &[u8]) -> Result<DecodedJumbfSuperBox, C2paProvenanceError> {
        if raw.len() < 42 {
            return Err(C2paProvenanceError::TruncatedJumbfBox {
                actual_len: raw.len(),
            });
        }
        let total_len = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
        if total_len != raw.len() || total_len < 42 {
            return Err(C2paProvenanceError::TruncatedJumbfBox {
                actual_len: raw.len(),
            });
        }
        let super_cc = [raw[4], raw[5], raw[6], raw[7]];
        if super_cc != JUMBF_SUPERBOX_FOURCC {
            return Err(C2paProvenanceError::InvalidJumbfBoxFourCc(super_cc));
        }

        let jumd_len = u32::from_be_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
        let jumd_end = 8usize.saturating_add(jumd_len);
        if jumd_len < 26 || jumd_end + 8 > total_len {
            return Err(C2paProvenanceError::TruncatedJumbfBox {
                actual_len: raw.len(),
            });
        }
        let jumd_cc = [raw[12], raw[13], raw[14], raw[15]];
        if jumd_cc != JUMBF_DESC_FOURCC {
            return Err(C2paProvenanceError::InvalidJumbfBoxFourCc(jumd_cc));
        }
        let mut type_uuid = [0u8; 16];
        type_uuid.copy_from_slice(&raw[16..32]);
        let toggles = raw[32];

        let label_slice = &raw[33..jumd_end];
        let nul_pos = label_slice
            .iter()
            .position(|&b| b == 0)
            .ok_or(C2paProvenanceError::UnterminatedJumbfLabel)?;
        let label = std::str::from_utf8(&label_slice[..nul_pos])
            .map_err(|_| C2paProvenanceError::UnterminatedJumbfLabel)?
            .to_owned();
        if label.is_empty() {
            return Err(C2paProvenanceError::EmptyLabelOrGenerator);
        }

        let content_len = u32::from_be_bytes([
            raw[jumd_end],
            raw[jumd_end + 1],
            raw[jumd_end + 2],
            raw[jumd_end + 3],
        ]) as usize;
        if content_len < 8 || jumd_end.saturating_add(content_len) != total_len {
            return Err(C2paProvenanceError::TruncatedJumbfBox {
                actual_len: raw.len(),
            });
        }
        let content_fourcc = [
            raw[jumd_end + 4],
            raw[jumd_end + 5],
            raw[jumd_end + 6],
            raw[jumd_end + 7],
        ];
        let content_payload = raw[jumd_end + 8..total_len].to_vec();

        Ok(DecodedJumbfSuperBox {
            type_uuid,
            toggles,
            label,
            content_fourcc,
            content_payload,
        })
    }
}

/// C2PA `c2pa.hash.data` byte-range exclusion SHA-256 calculator.
#[derive(Debug, Default, Clone, Copy)]
pub struct C2paHardBindingExclusionHasher;

impl C2paHardBindingExclusionHasher {
    /// Computes SHA-256 over `asset_bytes[..exclusion_offset]` concatenated with
    /// `asset_bytes[exclusion_offset + exclusion_len..]`, binding the exact non-manifest media bytes.
    pub fn compute_exclusion_sha256(
        asset_bytes: &[u8],
        exclusion_offset: usize,
        exclusion_len: usize,
    ) -> Result<[u8; 32], C2paProvenanceError> {
        let excl_end = exclusion_offset.checked_add(exclusion_len).ok_or(
            C2paProvenanceError::InvalidExclusionRange {
                offset: exclusion_offset,
                length: exclusion_len,
                asset_len: asset_bytes.len(),
            },
        )?;
        if excl_end > asset_bytes.len() {
            return Err(C2paProvenanceError::InvalidExclusionRange {
                offset: exclusion_offset,
                length: exclusion_len,
                asset_len: asset_bytes.len(),
            });
        }
        let hashed_len = asset_bytes.len() - exclusion_len;
        let mut joined = Vec::with_capacity(hashed_len);
        joined.extend_from_slice(&asset_bytes[..exclusion_offset]);
        joined.extend_from_slice(&asset_bytes[excl_end..]);
        Ok(sha256(&joined))
    }
}

/// C2PA v2.1 Signed Claim envelope referencing hashed assertions and hard-binding digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct C2paSignedClaim {
    pub manifest_urn: String,
    pub claim_generator: String,
    pub digital_source_type: C2paDigitalSourceType,
    pub ai_model_name: Option<String>,
    pub exclusion_offset: usize,
    pub exclusion_len: usize,
    pub hard_binding_sha256: [u8; 32],
    /// Map of `self#jumbf=/c2pa/<manifest>/c2as/<assertion>` -> SHA-256 digest.
    pub assertion_hashes: BTreeMap<String, [u8; 32]>,
    pub cose_signature_tag: [u8; 32],
}

/// Deterministic C2PA v2.1 Claim signer & verifier enforcing EU AI Act Art. 50 provenance rules.
#[derive(Debug, Clone)]
pub struct C2paClaimManifestVerifier {
    claim_generator: String,
    signing_secret: Vec<u8>,
}

impl C2paClaimManifestVerifier {
    pub fn new(claim_generator: &str, signing_secret: &[u8]) -> Result<Self, C2paProvenanceError> {
        let gen_clean = claim_generator.trim();
        if gen_clean.is_empty() {
            return Err(C2paProvenanceError::EmptyLabelOrGenerator);
        }
        if signing_secret.len() < 16 {
            return Err(C2paProvenanceError::InvalidSigningSecretLength(
                signing_secret.len(),
            ));
        }
        Ok(Self {
            claim_generator: gen_clean.to_owned(),
            signing_secret: signing_secret.to_vec(),
        })
    }

    #[must_use]
    pub fn claim_generator(&self) -> &str {
        &self.claim_generator
    }

    /// Signs a C2PA Claim v2 after verifying EU AI Act Art. 50 disclosure consistency.
    pub fn sign_claim(
        &self,
        manifest_urn: &str,
        asset_bytes: &[u8],
        exclusion_range: (usize, usize),
        digital_source_type: C2paDigitalSourceType,
        ai_model_name: Option<&str>,
        assertions: &BTreeMap<String, Vec<u8>>,
    ) -> Result<C2paSignedClaim, C2paProvenanceError> {
        let (exclusion_offset, exclusion_len) = exclusion_range;
        let urn = manifest_urn.trim();
        if urn.is_empty() {
            return Err(C2paProvenanceError::EmptyLabelOrGenerator);
        }
        if ai_model_name.is_some_and(|m| !m.trim().is_empty())
            && !digital_source_type.is_synthetic_ai()
        {
            return Err(C2paProvenanceError::UndeclaredSyntheticAiSource);
        }
        let hard_binding_sha256 = C2paHardBindingExclusionHasher::compute_exclusion_sha256(
            asset_bytes,
            exclusion_offset,
            exclusion_len,
        )?;
        let mut assertion_hashes = BTreeMap::new();
        for (uri, payload) in assertions {
            assertion_hashes.insert(uri.clone(), sha256(payload));
        }
        let model_clean = ai_model_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let sig = self.compute_claim_mac(
            urn,
            &self.claim_generator,
            digital_source_type,
            model_clean.as_deref(),
            &hard_binding_sha256,
            &assertion_hashes,
        );
        Ok(C2paSignedClaim {
            manifest_urn: urn.to_owned(),
            claim_generator: self.claim_generator.clone(),
            digital_source_type,
            ai_model_name: model_clean,
            exclusion_offset,
            exclusion_len,
            hard_binding_sha256,
            assertion_hashes,
            cose_signature_tag: sig,
        })
    }

    /// Verifies COSE signature in constant time, EU AI Act Art. 50 rules, `c2pa.hash.data` byte-range
    /// exclusion SHA-256, and every assertion payload digest in `c2as`.
    pub fn verify_claim(
        &self,
        claim: &C2paSignedClaim,
        asset_bytes: &[u8],
        assertions: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), C2paProvenanceError> {
        if claim.ai_model_name.is_some() && !claim.digital_source_type.is_synthetic_ai() {
            return Err(C2paProvenanceError::UndeclaredSyntheticAiSource);
        }
        let expected_sig = self.compute_claim_mac(
            &claim.manifest_urn,
            &claim.claim_generator,
            claim.digital_source_type,
            claim.ai_model_name.as_deref(),
            &claim.hard_binding_sha256,
            &claim.assertion_hashes,
        );
        if !constant_time_eq_32(&expected_sig, &claim.cose_signature_tag) {
            return Err(C2paProvenanceError::ClaimSignatureInvalid);
        }
        let actual_asset_hash = C2paHardBindingExclusionHasher::compute_exclusion_sha256(
            asset_bytes,
            claim.exclusion_offset,
            claim.exclusion_len,
        )?;
        if !constant_time_eq_32(&actual_asset_hash, &claim.hard_binding_sha256) {
            return Err(C2paProvenanceError::HardBindingDigestMismatch);
        }
        for (uri, expected_hash) in &claim.assertion_hashes {
            let raw = assertions.get(uri).ok_or_else(|| {
                C2paProvenanceError::MissingAssertionReference {
                    jumbf_uri: uri.clone(),
                }
            })?;
            let actual_hash = sha256(raw);
            if !constant_time_eq_32(&actual_hash, expected_hash) {
                return Err(C2paProvenanceError::AssertionDigestMismatch {
                    jumbf_uri: uri.clone(),
                });
            }
        }
        Ok(())
    }

    fn compute_claim_mac(
        &self,
        manifest_urn: &str,
        claim_generator: &str,
        source_type: C2paDigitalSourceType,
        ai_model_name: Option<&str>,
        hard_binding_sha256: &[u8; 32],
        assertion_hashes: &BTreeMap<String, [u8; 32]>,
    ) -> [u8; 32] {
        let mut canonical = Vec::with_capacity(256);
        canonical.extend_from_slice(b"C2PA-CLAIM-V2.1|");
        canonical.extend_from_slice(manifest_urn.as_bytes());
        canonical.push(b'|');
        canonical.extend_from_slice(claim_generator.as_bytes());
        canonical.push(b'|');
        canonical.extend_from_slice(source_type.iptc_uri().as_bytes());
        canonical.push(b'|');
        canonical.extend_from_slice(ai_model_name.unwrap_or("").as_bytes());
        canonical.push(b'|');
        canonical.extend_from_slice(hard_binding_sha256);
        for (uri, digest) in assertion_hashes {
            canonical.push(b'|');
            canonical.extend_from_slice(uri.as_bytes());
            canonical.push(b'=');
            canonical.extend_from_slice(digest);
        }
        hmac_sha256(&self.signing_secret, &canonical)
    }
}

fn constant_time_eq_32(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for idx in 0..32 {
        diff |= a[idx] ^ b[idx];
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_iso19566_jumbf_superbox_and_rejects_truncation() {
        let cbor_claim = b"\xA2dc2pad2.1dalg_fES256K";
        let encoded = JumbfSuperBoxCodec::encode_superbox(
            C2PA_CLAIM_V2_UUID,
            "c2pa.claim",
            *b"cbor",
            cbor_claim,
        )
        .expect("encode JUMBF superbox");
        let decoded = JumbfSuperBoxCodec::decode_superbox(&encoded).expect("decode JUMBF");
        assert_eq!(decoded.type_uuid, C2PA_CLAIM_V2_UUID);
        assert_eq!(decoded.toggles, 0x03);
        assert_eq!(decoded.label, "c2pa.claim");
        assert_eq!(decoded.content_fourcc, *b"cbor");
        assert_eq!(decoded.content_payload, cbor_claim);

        assert!(JumbfSuperBoxCodec::decode_superbox(&encoded[..encoded.len() - 1]).is_err());
    }

    #[test]
    fn verifies_c2pa_hard_binding_with_embedded_jumbf_exclusion_and_catches_pixel_tamper() {
        let verifier = C2paClaimManifestVerifier::new(
            "Linda_C2PA_Engine/1.0",
            b"0123456789abcdef0123456789abcdef",
        )
        .expect("valid verifier");

        // Simulated JPEG/MP4 file: [header 16B] + [embedded JUMBF manifest 24B] + [pixel stream 32B]
        let mut media_file = Vec::new();
        media_file.extend_from_slice(b"\xFF\xD8\xFF\xE0JFIF_HEADER!");
        let manifest_offset = media_file.len();
        media_file.extend_from_slice(b"JUMBF_PLACEHOLDER_24BYTE");
        let manifest_len = 24;
        media_file.extend_from_slice(b"AUTHENTIC_SENSOR_PIXELS_PAYLOAD!");

        let mut assertions = BTreeMap::new();
        assertions.insert(
            "self#jumbf=/c2pa/urn:uuid:52/c2as/c2pa.actions.v2".to_owned(),
            b"{\"actions\":[{\"action\":\"c2pa.created\"}]}".to_vec(),
        );

        let claim = verifier
            .sign_claim(
                "urn:uuid:52-c2pa-manifest",
                &media_file,
                (manifest_offset, manifest_len),
                C2paDigitalSourceType::TrainedAlgorithmicMedia,
                Some("Linda-Vision-XL-2026"),
                &assertions,
            )
            .expect("sign C2PA claim");

        // Mutating bytes INSIDE the excluded JUMBF box range must keep hard-binding valid!
        media_file[manifest_offset + 2] ^= 0xFF;
        verifier
            .verify_claim(&claim, &media_file, &assertions)
            .expect("manifest byte update inside exclusion range remains valid");

        // Flipping 1 bit in the pixel payload OUTSIDE the exclusion range must fail!
        let last_idx = media_file.len() - 1;
        media_file[last_idx] ^= 0x01;
        assert_eq!(
            verifier.verify_claim(&claim, &media_file, &assertions),
            Err(C2paProvenanceError::HardBindingDigestMismatch)
        );
    }

    #[test]
    fn enforces_eu_ai_act_article_50_synthetic_media_source_disclosure() {
        let verifier = C2paClaimManifestVerifier::new(
            "Linda_C2PA_Engine/1.0",
            b"0123456789abcdef0123456789abcdef",
        )
        .expect("valid verifier");
        let assertions = BTreeMap::new();
        let err = verifier.sign_claim(
            "urn:uuid:bad-ai-claim",
            b"RAW_IMAGE_BYTES_12345678",
            (4, 4),
            C2paDigitalSourceType::DigitalCapture,
            Some("Undisclosed-Diffusion-v4"),
            &assertions,
        );
        assert_eq!(err, Err(C2paProvenanceError::UndeclaredSyntheticAiSource));
    }
}
