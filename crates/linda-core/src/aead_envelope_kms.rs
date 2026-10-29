//! Pure-`std` IETF RFC 8439 `ChaCha20-Poly1305` AEAD & Envelope KMS Key-Rotation Vault.
//!
//! Provides constant-time authenticated encryption with associated data (`256`-bit key,
//! `96`-bit nonce, `128`-bit Poly1305 authenticator) and an enterprise **Envelope Encryption
//! KMS Vault** (`EnvelopeKmsVault`) where a versioned Key-Encryption-Key (`KEK`) wraps
//! per-payload ephemeral Data-Encryption-Keys (`DEK`), enabling `O(1)` KEK rotation
//! (`rewrap_envelope_dek`) without re-encrypting large ciphertext blobs.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::RwLock;

#[inline]
fn quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = (state[d] ^ state[a]).rotate_left(16);

    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_left(12);

    state[a] = state[a].wrapping_add(state[b]);
    state[d] = (state[d] ^ state[a]).rotate_left(8);

    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_left(7);
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut init = [0_u32; 16];
    init[0] = 0x6170_7865;
    init[1] = 0x3320_646e;
    init[2] = 0x7962_2d32;
    init[3] = 0x6b20_6574;

    for i in 0..8 {
        let mut w = [0_u8; 4];
        w.copy_from_slice(&key[i * 4..(i + 1) * 4]);
        init[4 + i] = u32::from_le_bytes(w);
    }
    init[12] = counter;
    for i in 0..3 {
        let mut w = [0_u8; 4];
        w.copy_from_slice(&nonce[i * 4..(i + 1) * 4]);
        init[13 + i] = u32::from_le_bytes(w);
    }

    let mut work = init;
    for _ in 0..10 {
        // Column rounds
        quarter_round(&mut work, 0, 4, 8, 12);
        quarter_round(&mut work, 1, 5, 9, 13);
        quarter_round(&mut work, 2, 6, 10, 14);
        quarter_round(&mut work, 3, 7, 11, 15);
        // Diagonal rounds
        quarter_round(&mut work, 0, 5, 10, 15);
        quarter_round(&mut work, 1, 6, 11, 12);
        quarter_round(&mut work, 2, 7, 8, 13);
        quarter_round(&mut work, 3, 4, 9, 14);
    }

    let mut out = [0_u8; 64];
    for i in 0..16 {
        let word = work[i].wrapping_add(init[i]).to_le_bytes();
        out[i * 4..(i + 1) * 4].copy_from_slice(&word);
    }
    out
}

fn chacha20_xor_stream(
    key: &[u8; 32],
    start_counter: u32,
    nonce: &[u8; 12],
    input: &[u8],
) -> Vec<u8> {
    let mut out = vec![0_u8; input.len()];
    for (blk_idx, (in_chunk, out_chunk)) in input.chunks(64).zip(out.chunks_mut(64)).enumerate() {
        let keystream = chacha20_block(key, start_counter.wrapping_add(blk_idx as u32), nonce);
        for (dst, (&src, &ks)) in out_chunk
            .iter_mut()
            .zip(in_chunk.iter().zip(keystream.iter()))
        {
            *dst = src ^ ks;
        }
    }
    out
}

/// Constant-time 26-bit limb `poly1305-donna` MAC over 16-byte aligned RFC 8439 §2.8 AEAD framing.
fn poly1305_aead_mac(otk: &[u8; 32], aad: &[u8], ciphertext: &[u8]) -> [u8; 16] {
    const MASK26: u64 = 0x03ff_ffff;

    let mut r_bytes = [0_u8; 16];
    r_bytes.copy_from_slice(&otk[0..16]);
    r_bytes[3] &= 15;
    r_bytes[7] &= 15;
    r_bytes[11] &= 15;
    r_bytes[15] &= 15;
    r_bytes[4] &= 252;
    r_bytes[8] &= 252;
    r_bytes[12] &= 252;

    let r_u128 = u128::from_le_bytes(r_bytes);
    let r0 = (r_u128 & u128::from(MASK26)) as u64;
    let r1 = ((r_u128 >> 26) & u128::from(MASK26)) as u64;
    let r2 = ((r_u128 >> 52) & u128::from(MASK26)) as u64;
    let r3 = ((r_u128 >> 78) & u128::from(MASK26)) as u64;
    let r4 = ((r_u128 >> 104) & u128::from(MASK26)) as u64;

    let s1 = r1 * 5;
    let s2 = r2 * 5;
    let s3 = r3 * 5;
    let s4 = r4 * 5;

    let mut h0 = 0_u64;
    let mut h1 = 0_u64;
    let mut h2 = 0_u64;
    let mut h3 = 0_u64;
    let mut h4 = 0_u64;

    let mut absorb_block = |blk: &[u8; 16]| {
        let n = u128::from_le_bytes(*blk);
        h0 += (n & u128::from(MASK26)) as u64;
        h1 += ((n >> 26) & u128::from(MASK26)) as u64;
        h2 += ((n >> 52) & u128::from(MASK26)) as u64;
        h3 += ((n >> 78) & u128::from(MASK26)) as u64;
        h4 += (((n >> 104) & u128::from(MASK26)) as u64) | (1_u64 << 24);

        let d0 = u128::from(h0) * u128::from(r0)
            + u128::from(h1) * u128::from(s4)
            + u128::from(h2) * u128::from(s3)
            + u128::from(h3) * u128::from(s2)
            + u128::from(h4) * u128::from(s1);
        let mut d1 = u128::from(h0) * u128::from(r1)
            + u128::from(h1) * u128::from(r0)
            + u128::from(h2) * u128::from(s4)
            + u128::from(h3) * u128::from(s3)
            + u128::from(h4) * u128::from(s2);
        let mut d2 = u128::from(h0) * u128::from(r2)
            + u128::from(h1) * u128::from(r1)
            + u128::from(h2) * u128::from(r0)
            + u128::from(h3) * u128::from(s4)
            + u128::from(h4) * u128::from(s3);
        let mut d3 = u128::from(h0) * u128::from(r3)
            + u128::from(h1) * u128::from(r2)
            + u128::from(h2) * u128::from(r1)
            + u128::from(h3) * u128::from(r0)
            + u128::from(h4) * u128::from(s4);
        let mut d4 = u128::from(h0) * u128::from(r4)
            + u128::from(h1) * u128::from(r3)
            + u128::from(h2) * u128::from(r2)
            + u128::from(h3) * u128::from(r1)
            + u128::from(h4) * u128::from(r0);

        let mut c = d0 >> 26;
        h0 = (d0 as u64) & MASK26;
        d1 += c;
        c = d1 >> 26;
        h1 = (d1 as u64) & MASK26;
        d2 += c;
        c = d2 >> 26;
        h2 = (d2 as u64) & MASK26;
        d3 += c;
        c = d3 >> 26;
        h3 = (d3 as u64) & MASK26;
        d4 += c;
        c = d4 >> 26;
        h4 = (d4 as u64) & MASK26;
        h0 += (c as u64) * 5;
        h1 += h0 >> 26;
        h0 &= MASK26;
    };

    for slice in [aad, ciphertext] {
        let mut iter = slice.chunks_exact(16);
        for full in &mut iter {
            let mut blk = [0_u8; 16];
            blk.copy_from_slice(full);
            absorb_block(&blk);
        }
        let rem = iter.remainder();
        if !rem.is_empty() {
            let mut padded = [0_u8; 16];
            padded[..rem.len()].copy_from_slice(rem);
            absorb_block(&padded);
        }
    }

    let mut lengths_blk = [0_u8; 16];
    lengths_blk[0..8].copy_from_slice(&(aad.len() as u64).to_le_bytes());
    lengths_blk[8..16].copy_from_slice(&(ciphertext.len() as u64).to_le_bytes());
    absorb_block(&lengths_blk);

    // Final full reduction modulo 2^130 - 5
    let mut c = h1 >> 26;
    h1 &= MASK26;
    h2 += c;
    c = h2 >> 26;
    h2 &= MASK26;
    h3 += c;
    c = h3 >> 26;
    h3 &= MASK26;
    h4 += c;
    c = h4 >> 26;
    h4 &= MASK26;
    h0 += c * 5;
    c = h0 >> 26;
    h0 &= MASK26;
    h1 += c;

    let mut g0 = h0.wrapping_add(5);
    c = g0 >> 26;
    g0 &= MASK26;
    let mut g1 = h1.wrapping_add(c);
    c = g1 >> 26;
    g1 &= MASK26;
    let mut g2 = h2.wrapping_add(c);
    c = g2 >> 26;
    g2 &= MASK26;
    let mut g3 = h3.wrapping_add(c);
    c = g3 >> 26;
    g3 &= MASK26;
    let g4 = h4.wrapping_add(c).wrapping_sub(1_u64 << 26);

    let sel_mask = (g4 >> 63).wrapping_sub(1);
    h0 = (h0 & !sel_mask) | (g0 & sel_mask);
    h1 = (h1 & !sel_mask) | (g1 & sel_mask);
    h2 = (h2 & !sel_mask) | (g2 & sel_mask);
    h3 = (h3 & !sel_mask) | (g3 & sel_mask);
    h4 = (h4 & !sel_mask) | (g4 & sel_mask);

    let acc_u128 = u128::from(h0)
        | (u128::from(h1) << 26)
        | (u128::from(h2) << 52)
        | (u128::from(h3) << 78)
        | (u128::from(h4) << 104);

    let mut s_bytes = [0_u8; 16];
    s_bytes.copy_from_slice(&otk[16..32]);
    let pad_s = u128::from_le_bytes(s_bytes);
    acc_u128.wrapping_add(pad_s).to_le_bytes()
}

#[inline]
fn constant_time_tag_eq(a: &[u8; 16], b: &[u8; 16]) -> bool {
    let mut diff = 0_u8;
    for i in 0..16 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// RFC 8439 `ChaCha20-Poly1305` stateless AEAD primitive (`32`-byte key, `12`-byte nonce, `16`-byte tag).
pub struct ChaCha20Poly1305Cipher;

impl ChaCha20Poly1305Cipher {
    /// Encrypts `plaintext` and authenticates `aad`, returning `(ciphertext, 16-byte poly1305_tag)`.
    pub fn seal(
        key: &[u8; 32],
        nonce: &[u8; 12],
        aad: &[u8],
        plaintext: &[u8],
    ) -> (Vec<u8>, [u8; 16]) {
        let block0 = chacha20_block(key, 0, nonce);
        let mut otk = [0_u8; 32];
        otk.copy_from_slice(&block0[0..32]);
        let ciphertext = chacha20_xor_stream(key, 1, nonce, plaintext);
        let tag = poly1305_aead_mac(&otk, aad, &ciphertext);
        (ciphertext, tag)
    }

    /// Verifies `tag` in constant time and decrypts `ciphertext`, rejecting forged or tampered inputs.
    pub fn open(
        key: &[u8; 32],
        nonce: &[u8; 12],
        aad: &[u8],
        ciphertext: &[u8],
        tag: &[u8; 16],
    ) -> Result<Vec<u8>, DomainError> {
        let block0 = chacha20_block(key, 0, nonce);
        let mut otk = [0_u8; 32];
        otk.copy_from_slice(&block0[0..32]);
        let expected_tag = poly1305_aead_mac(&otk, aad, ciphertext);
        if !constant_time_tag_eq(&expected_tag, tag) {
            return Err(DomainError::unauthorized(
                "ChaCha20-Poly1305 AEAD authentication tag mismatch",
            ));
        }
        Ok(chacha20_xor_stream(key, 1, nonce, ciphertext))
    }
}

/// Envelope-encrypted payload bundling a KEK-wrapped `DEK` and DEK-sealed ciphertext.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedEnvelopeBlob {
    pub kek_version: u32,
    pub dek_wrap_nonce: [u8; 12],
    pub wrapped_dek: Vec<u8>,
    pub wrapped_dek_tag: [u8; 16],
    pub payload_nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
    pub payload_tag: [u8; 16],
}

#[derive(Debug)]
struct VaultState {
    active_version: u32,
    keks: BTreeMap<u32, [u8; 32]>,
    nonce_counter: u64,
}

impl VaultState {
    fn next_nonce(&mut self, domain_byte: u8) -> [u8; 12] {
        self.nonce_counter = self.nonce_counter.wrapping_add(1);
        let mut nonce = [0_u8; 12];
        nonce[0] = domain_byte;
        nonce[1..4].copy_from_slice(&self.active_version.to_le_bytes()[0..3]);
        nonce[4..12].copy_from_slice(&self.nonce_counter.to_le_bytes());
        nonce
    }

    fn derive_ephemeral_dek(&mut self, active_kek: &[u8; 32], tenant_aad: &[u8]) -> [u8; 32] {
        let seed_nonce = self.next_nonce(0xD1);
        let stream = chacha20_block(
            active_kek,
            (tenant_aad.len() as u32) ^ 0xA5A5_5A5A,
            &seed_nonce,
        );
        let mut dek = [0_u8; 32];
        dek.copy_from_slice(&stream[0..32]);
        for (i, &b) in tenant_aad.iter().enumerate() {
            dek[i % 32] ^= b;
        }
        dek
    }
}

/// Thread-safe Envelope KMS Vault supporting zero-downtime `KEK` rotation and tenant AAD binding.
#[derive(Debug)]
pub struct EnvelopeKmsVault {
    inner: RwLock<VaultState>,
}

impl EnvelopeKmsVault {
    pub fn new(initial_version: u32, master_kek: [u8; 32]) -> Result<Self, DomainError> {
        if initial_version == 0 || master_kek == [0_u8; 32] {
            return Err(DomainError::validation(
                "invalid_master_kek",
                "EnvelopeKmsVault requires `initial_version >= 1` and non-zero 256-bit master KEK",
            ));
        }
        let mut keks = BTreeMap::new();
        keks.insert(initial_version, master_kek);
        Ok(Self {
            inner: RwLock::new(VaultState {
                active_version: initial_version,
                keks,
                nonce_counter: 0,
            }),
        })
    }

    pub fn active_kek_version(&self) -> u32 {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.active_version
    }

    /// Registers a newer `kek_version` and promotes it as active for all subsequent seals/rewraps.
    pub fn rotate_kek(&self, new_version: u32, new_kek: [u8; 32]) -> Result<(), DomainError> {
        if new_kek == [0_u8; 32] {
            return Err(DomainError::validation(
                "weak_rotated_kek",
                "Rotated 256-bit KEK must not be all-zero",
            ));
        }
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if new_version <= guard.active_version {
            return Err(DomainError::conflict(
                "non_monotonic_kek_version",
                "Rotated `kek_version` must strictly exceed `active_kek_version`",
            ));
        }
        guard.keks.insert(new_version, new_kek);
        guard.active_version = new_version;
        Ok(())
    }

    /// Seals `plaintext` under a fresh per-message `DEK` wrapped by the active `KEK`, bound to `tenant_aad`.
    pub fn seal_envelope(
        &self,
        tenant_aad: &[u8],
        plaintext: &[u8],
    ) -> Result<SealedEnvelopeBlob, DomainError> {
        if tenant_aad.is_empty() {
            return Err(DomainError::validation(
                "empty_tenant_aad",
                "Envelope encryption requires non-empty `tenant_aad` context",
            ));
        }
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ver = guard.active_version;
        let kek = *guard
            .keks
            .get(&ver)
            .ok_or_else(|| DomainError::not_found("kek_version", ver.to_string()))?;

        let dek = guard.derive_ephemeral_dek(&kek, tenant_aad);
        let dek_wrap_nonce = guard.next_nonce(0xE1);
        let payload_nonce = guard.next_nonce(0xF2);
        drop(guard);

        let (wrapped_dek, wrapped_dek_tag) =
            ChaCha20Poly1305Cipher::seal(&kek, &dek_wrap_nonce, tenant_aad, &dek);
        let (ciphertext, payload_tag) =
            ChaCha20Poly1305Cipher::seal(&dek, &payload_nonce, tenant_aad, plaintext);

        Ok(SealedEnvelopeBlob {
            kek_version: ver,
            dek_wrap_nonce,
            wrapped_dek,
            wrapped_dek_tag,
            payload_nonce,
            ciphertext,
            payload_tag,
        })
    }

    /// Unwraps the `DEK` using `blob.kek_version` and decrypts `blob.ciphertext` verifying `tenant_aad`.
    pub fn open_envelope(
        &self,
        tenant_aad: &[u8],
        blob: &SealedEnvelopeBlob,
    ) -> Result<Vec<u8>, DomainError> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let kek = *guard
            .keks
            .get(&blob.kek_version)
            .ok_or_else(|| DomainError::not_found("kek_version", blob.kek_version.to_string()))?;
        drop(guard);

        let dek_vec = ChaCha20Poly1305Cipher::open(
            &kek,
            &blob.dek_wrap_nonce,
            tenant_aad,
            &blob.wrapped_dek,
            &blob.wrapped_dek_tag,
        )?;
        let dek: [u8; 32] = dek_vec
            .try_into()
            .map_err(|_| DomainError::unauthorized("Invalid unwrapped DEK byte length"))?;

        ChaCha20Poly1305Cipher::open(
            &dek,
            &blob.payload_nonce,
            tenant_aad,
            &blob.ciphertext,
            &blob.payload_tag,
        )
    }

    /// Re-wraps `blob.wrapped_dek` under `active_kek_version` in `O(1)` without touching `blob.ciphertext`!
    pub fn rewrap_envelope_dek(
        &self,
        tenant_aad: &[u8],
        blob: &SealedEnvelopeBlob,
    ) -> Result<SealedEnvelopeBlob, DomainError> {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let old_kek = *guard
            .keks
            .get(&blob.kek_version)
            .ok_or_else(|| DomainError::not_found("kek_version", blob.kek_version.to_string()))?;
        let new_ver = guard.active_version;
        let new_kek = *guard
            .keks
            .get(&new_ver)
            .ok_or_else(|| DomainError::not_found("kek_version", new_ver.to_string()))?;
        let new_wrap_nonce = guard.next_nonce(0xE9);
        drop(guard);

        let dek_vec = ChaCha20Poly1305Cipher::open(
            &old_kek,
            &blob.dek_wrap_nonce,
            tenant_aad,
            &blob.wrapped_dek,
            &blob.wrapped_dek_tag,
        )?;
        let (wrapped_dek, wrapped_dek_tag) =
            ChaCha20Poly1305Cipher::seal(&new_kek, &new_wrap_nonce, tenant_aad, &dek_vec);

        Ok(SealedEnvelopeBlob {
            kek_version: new_ver,
            dek_wrap_nonce: new_wrap_nonce,
            wrapped_dek,
            wrapped_dek_tag,
            payload_nonce: blob.payload_nonce,
            ciphertext: blob.ciphertext.clone(),
            payload_tag: blob.payload_tag,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_ietf_rfc8439_section_2_8_2_chacha20_poly1305_test_vector_and_rejects_forgery() {
        let key: [u8; 32] = [
            0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d,
            0x8e, 0x8f, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0x9b,
            0x9c, 0x9d, 0x9e, 0x9f,
        ];
        let nonce: [u8; 12] = [
            0x07, 0x00, 0x00, 0x00, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47,
        ];
        let aad: [u8; 12] = [
            0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
        ];
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";

        let (ct, tag) = ChaCha20Poly1305Cipher::seal(&key, &nonce, &aad, pt);
        assert_eq!(
            &ct[..16],
            &[
                0xd3, 0x1a, 0x8d, 0x34, 0x64, 0x8e, 0x60, 0xdb, 0x7b, 0x86, 0xaf, 0xbc, 0x53, 0xef,
                0x7e, 0xc2
            ]
        );
        assert_eq!(
            tag,
            [
                0x1a, 0xe1, 0x0b, 0x59, 0x4f, 0x09, 0xe2, 0x6a, 0x7e, 0x90, 0x2e, 0xcb, 0xd0, 0x60,
                0x06, 0x91
            ]
        );

        let opened = ChaCha20Poly1305Cipher::open(&key, &nonce, &aad, &ct, &tag).expect("open ok");
        assert_eq!(opened, pt);

        // Tampered AAD or tampered tag must fail authentication
        assert!(ChaCha20Poly1305Cipher::open(&key, &nonce, b"wrong-aad", &ct, &tag).is_err());
        let mut forged_tag = tag;
        forged_tag[15] ^= 0x01;
        assert!(ChaCha20Poly1305Cipher::open(&key, &nonce, &aad, &ct, &forged_tag).is_err());
    }

    #[test]
    fn envelope_kms_rotates_kek_rewraps_dek_without_payload_reencryption_and_binds_tenant_aad() {
        let vault = EnvelopeKmsVault::new(1, [0x11_u8; 32]).expect("vault v1");
        let secret_doc = b"iban=ES9121000418450200051332;holder=AcmeCorp";
        let sealed_v1 = vault
            .seal_envelope(b"tenant:acme", secret_doc)
            .expect("seal v1");
        assert_eq!(sealed_v1.kek_version, 1);

        // Cross-tenant confused-deputy attempt must fail!
        assert!(vault.open_envelope(b"tenant:mallory", &sealed_v1).is_err());

        // Rotate KEK to v2 and rewrap DEK without modifying payload ciphertext!
        vault
            .rotate_kek(2, [0x22_u8; 32])
            .expect("rotate to kek v2");
        assert_eq!(vault.active_kek_version(), 2);

        let sealed_v2 = vault
            .rewrap_envelope_dek(b"tenant:acme", &sealed_v1)
            .expect("O(1) DEK rewrap");
        assert_eq!(sealed_v2.kek_version, 2);
        assert_eq!(sealed_v2.ciphertext, sealed_v1.ciphertext);
        assert_ne!(sealed_v2.wrapped_dek, sealed_v1.wrapped_dek);

        let plaintext = vault
            .open_envelope(b"tenant:acme", &sealed_v2)
            .expect("open rewrapped v2");
        assert_eq!(plaintext, secret_doc);

        // Reject all-zero weak KEK or non-monotonic KEK version
        assert!(EnvelopeKmsVault::new(1, [0_u8; 32]).is_err());
        assert!(vault.rotate_kek(2, [0x33_u8; 32]).is_err());
    }
}
