//! Zero-reflection `{cipher}` authenticated property encryption, recursive `${KEY:default}`
//! interpolation, and MVCC epoch-stamped configuration snapshot bus surpassing
//! `Spring Cloud Config Server`, `Spring Cloud Bus`, and `@RefreshScope`.
//!
//! Unlike Spring's `@RefreshScope`—which destroys and re-instantiates proxy beans under lock
//! while allowing concurrent threads to observe half-refreshed properties (torn reads)—
//! [`AtomicEpochConfigBus`] publishes immutable, monotonically versioned [`MvccCipherConfigSnapshot`]s
//! with instant epoch rollback and redacted audit diffs.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Domain errors emitted by [`CipherPropertyResolver`] and [`AtomicEpochConfigBus`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigBusError {
    /// Invalid master key, capacity, or interpolation depth configuration.
    InvalidConfiguration(String),
    /// `{cipher}` envelope is malformed, uses an unknown key version, or failed MAC verification.
    CipherVerificationFailed(String),
    /// `${...}` placeholder cycle or maximum recursion depth exceeded.
    InterpolationCycleOrDepth {
        /// Property key where resolution failed.
        key: String,
        /// Observed recursion depth.
        depth: usize,
    },
    /// Requested MVCC epoch does not exist in bounded history.
    UnknownEpoch(u64),
}

impl fmt::Display for ConfigBusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(msg) => {
                write!(f, "invalid config-bus configuration: {msg}")
            }
            Self::CipherVerificationFailed(msg) => {
                write!(f, "config `{{cipher}}` verification failed: {msg}")
            }
            Self::InterpolationCycleOrDepth { key, depth } => write!(
                f,
                "config placeholder cycle or depth overflow while resolving `{key}` at depth {depth}"
            ),
            Self::UnknownEpoch(epoch) => {
                write!(f, "requested config MVCC epoch {epoch} is not in history")
            }
        }
    }
}

impl Error for ConfigBusError {}

/// Prefix marking encrypted property values (`Spring Cloud Config` compatible `{cipher}` convention).
pub const CIPHER_VALUE_PREFIX: &str = "{cipher}";

/// Authenticated `{cipher}v<ver>:<nonce_hex>:<ct_hex>:<mac_hex>` property encryptor & `${...}`
/// resolver with multi-version master key rotation.
#[derive(Debug, Clone)]
pub struct CipherPropertyResolver {
    active_key_version: u32,
    max_interpolation_depth: usize,
    keys_by_version: BTreeMap<u32, [u8; 32]>,
    nonce_counter: u64,
}

impl CipherPropertyResolver {
    /// Creates a new [`CipherPropertyResolver`] seeded with `initial_version` (`>= 1`) and a
    /// master secret of at least `16` bytes.
    pub fn new(
        initial_version: u32,
        master_secret: &[u8],
        max_interpolation_depth: usize,
    ) -> Result<Self, ConfigBusError> {
        if initial_version == 0 {
            return Err(ConfigBusError::InvalidConfiguration(
                "initial_version must be >= 1".to_owned(),
            ));
        }
        if master_secret.len() < 16 {
            return Err(ConfigBusError::InvalidConfiguration(
                "cipher master_secret must be at least 16 bytes (redacted: ****)".to_owned(),
            ));
        }
        if max_interpolation_depth == 0 || max_interpolation_depth > 32 {
            return Err(ConfigBusError::InvalidConfiguration(
                "max_interpolation_depth must be within 1..=32".to_owned(),
            ));
        }
        let mut keys_by_version = BTreeMap::new();
        keys_by_version.insert(
            initial_version,
            derive_subkey(initial_version, b"root", master_secret),
        );
        Ok(Self {
            active_key_version: initial_version,
            max_interpolation_depth,
            keys_by_version,
            nonce_counter: 1,
        })
    }

    /// Currently active key version used by [`Self::seal_property`].
    #[must_use]
    pub const fn active_key_version(&self) -> u32 {
        self.active_key_version
    }

    /// Rotates to `new_version` (`> active_key_version`) while retaining historical keys so
    /// existing `{cipher}v<old>:...` values continue to unseal without downtime.
    pub fn rotate_key_version(
        &mut self,
        new_version: u32,
        new_master_secret: &[u8],
    ) -> Result<(), ConfigBusError> {
        if new_version <= self.active_key_version {
            return Err(ConfigBusError::InvalidConfiguration(format!(
                "new_version ({new_version}) must be strictly greater than active_key_version ({})",
                self.active_key_version
            )));
        }
        if new_master_secret.len() < 16 {
            return Err(ConfigBusError::InvalidConfiguration(
                "rotated cipher master_secret must be at least 16 bytes (redacted: ****)"
                    .to_owned(),
            ));
        }
        self.keys_by_version.insert(
            new_version,
            derive_subkey(new_version, b"root", new_master_secret),
        );
        self.active_key_version = new_version;
        Ok(())
    }

    /// Encrypts `plaintext` with domain separation bound to `property_key` (preventing cut-and-paste
    /// cipher substitution between distinct property names!).
    pub fn seal_property(
        &mut self,
        property_key: &str,
        plaintext: &str,
    ) -> Result<String, ConfigBusError> {
        let key_name = property_key.trim();
        if key_name.is_empty() {
            return Err(ConfigBusError::InvalidConfiguration(
                "property_key must not be empty".to_owned(),
            ));
        }
        let Some(master) = self.keys_by_version.get(&self.active_key_version) else {
            return Err(ConfigBusError::CipherVerificationFailed(
                "active key missing from key ring".to_owned(),
            ));
        };
        let nonce = self.nonce_counter;
        self.nonce_counter = self.nonce_counter.wrapping_add(1);

        let pt_bytes = plaintext.as_bytes();
        let ct_bytes = xor_keystream(master, self.active_key_version, nonce, key_name, pt_bytes);
        let mac = compute_auth_tag(master, self.active_key_version, nonce, key_name, &ct_bytes);

        Ok(format!(
            "{CIPHER_VALUE_PREFIX}v{}:{nonce:016x}:{}:{mac}",
            self.active_key_version,
            hex_encode(&ct_bytes)
        ))
    }

    /// Unseals a `{cipher}v...` value bound to `property_key`, or returns `raw_value` unchanged
    /// when it does not begin with `{cipher}`.
    pub fn unseal_if_encrypted(
        &self,
        property_key: &str,
        raw_value: &str,
    ) -> Result<String, ConfigBusError> {
        let trimmed = raw_value.trim();
        let Some(rest) = trimmed.strip_prefix(CIPHER_VALUE_PREFIX) else {
            return Ok(raw_value.to_owned());
        };
        let parts: Vec<&str> = rest.split(':').collect();
        if parts.len() != 4 {
            return Err(ConfigBusError::CipherVerificationFailed(
                "expected `{cipher}v<ver>:<nonce>:<ciphertext>:<mac>`".to_owned(),
            ));
        }
        let ver_str = parts[0].strip_prefix('v').ok_or_else(|| {
            ConfigBusError::CipherVerificationFailed("missing `v` version prefix".to_owned())
        })?;
        let key_ver = ver_str.parse::<u32>().map_err(|_| {
            ConfigBusError::CipherVerificationFailed("invalid key version integer".to_owned())
        })?;
        let nonce = u64::from_str_radix(parts[1], 16).map_err(|_| {
            ConfigBusError::CipherVerificationFailed("invalid hex nonce".to_owned())
        })?;
        let ct_bytes = hex_decode(parts[2])?;
        let provided_mac = parts[3];

        let Some(master) = self.keys_by_version.get(&key_ver) else {
            return Err(ConfigBusError::CipherVerificationFailed(format!(
                "unknown cipher key version v{key_ver}"
            )));
        };
        let expected_mac = compute_auth_tag(master, key_ver, nonce, property_key.trim(), &ct_bytes);
        if constant_time_eq(provided_mac.as_bytes(), expected_mac.as_bytes()) == 0 {
            return Err(ConfigBusError::CipherVerificationFailed(
                "authenticated MAC mismatch (wrong key or cut-and-paste substitution)".to_owned(),
            ));
        }
        let pt_bytes = xor_keystream(master, key_ver, nonce, property_key.trim(), &ct_bytes);
        String::from_utf8(pt_bytes).map_err(|_| {
            ConfigBusError::CipherVerificationFailed("decrypted UTF-8 payload invalid".to_owned())
        })
    }

    /// Resolves all `{cipher}` values and `${OTHER_KEY:fallback}` placeholders across `raw_props`.
    pub fn resolve_map(
        &self,
        raw_props: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, ConfigBusError> {
        let mut unsealed = BTreeMap::new();
        for (k, v) in raw_props {
            unsealed.insert(k.clone(), self.unseal_if_encrypted(k, v)?);
        }
        let mut resolved = BTreeMap::new();
        for k in unsealed.keys() {
            let mut visiting = BTreeSet::new();
            let val = self.interpolate_key(k, &unsealed, &mut visiting, 0)?;
            resolved.insert(k.clone(), val);
        }
        Ok(resolved)
    }

    fn interpolate_key(
        &self,
        key: &str,
        source: &BTreeMap<String, String>,
        visiting: &mut BTreeSet<String>,
        depth: usize,
    ) -> Result<String, ConfigBusError> {
        if depth > self.max_interpolation_depth || !visiting.insert(key.to_owned()) {
            return Err(ConfigBusError::InterpolationCycleOrDepth {
                key: key.to_owned(),
                depth,
            });
        }
        let raw = source.get(key).map(String::as_str).unwrap_or("");
        let out = self.interpolate_str(key, raw, source, visiting, depth)?;
        visiting.remove(key);
        Ok(out)
    }

    fn interpolate_str(
        &self,
        owner_key: &str,
        input: &str,
        source: &BTreeMap<String, String>,
        visiting: &mut BTreeSet<String>,
        depth: usize,
    ) -> Result<String, ConfigBusError> {
        if depth > self.max_interpolation_depth {
            return Err(ConfigBusError::InterpolationCycleOrDepth {
                key: owner_key.to_owned(),
                depth,
            });
        }
        let bytes = input.as_bytes();
        let mut out = String::with_capacity(input.len());
        let mut i = 0usize;
        while i < bytes.len() {
            if i + 1 < bytes.len() && bytes[i] == b'$' && bytes[i + 1] == b'{' {
                if let Some(rel_end) = input[i + 2..].find('}') {
                    let expr = &input[i + 2..i + 2 + rel_end];
                    let (ref_key, fallback) = match expr.split_once(':') {
                        Some((rk, fb)) => (rk.trim(), Some(fb)),
                        None => (expr.trim(), None),
                    };
                    let replacement = if source.contains_key(ref_key) {
                        self.interpolate_key(ref_key, source, visiting, depth + 1)?
                    } else if let Some(fb) = fallback {
                        self.interpolate_str(owner_key, fb, source, visiting, depth + 1)?
                    } else {
                        String::new()
                    };
                    out.push_str(&replacement);
                    i += 2 + rel_end + 1;
                    continue;
                }
            }
            if let Some(ch) = input[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        Ok(out)
    }
}

/// Immutable MVCC configuration snapshot stamped with a monotonic `epoch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MvccCipherConfigSnapshot {
    /// Monotonically increasing MVCC configuration epoch (`1, 2, ...`).
    pub epoch: u64,
    /// Author or Git commit / bus event ID that produced this epoch.
    pub revision_author: String,
    /// Raw property map (preserving `{cipher}` envelopes for safe persistence/redaction).
    pub raw_properties: BTreeMap<String, String>,
    /// Unsealed and placeholder-interpolated runtime values.
    pub resolved_properties: BTreeMap<String, String>,
    /// Deterministic hex checksum over `(epoch, resolved_properties)` for cluster convergence checks.
    pub checksum_hex: String,
}

/// Redacted change summary emitted whenever a new [`MvccCipherConfigSnapshot`] is published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigRefreshDiff {
    /// Previous MVCC epoch (`0` on bootstrap).
    pub previous_epoch: u64,
    /// Newly activated MVCC epoch.
    pub new_epoch: u64,
    /// Sorted list of keys whose resolved or raw values changed.
    pub changed_keys: Vec<String>,
    /// Redacted preview (`"****"` for `{cipher}` or secret-named keys) safe for structured logs.
    pub redacted_preview: BTreeMap<String, String>,
}

/// Clean Architecture port for zero-torn-read MVCC configuration snapshots.
pub trait ConfigSnapshotPort {
    /// Returns the active [`MvccCipherConfigSnapshot`] atomically without bean destruction.
    fn current_snapshot(&self) -> &MvccCipherConfigSnapshot;

    /// Applies an incremental key/value patch (`None` deletes a key), advancing the MVCC epoch.
    fn publish_patch(
        &mut self,
        author: &str,
        patch: &BTreeMap<String, Option<String>>,
        resolver: &CipherPropertyResolver,
    ) -> Result<ConfigRefreshDiff, ConfigBusError>;

    /// Atomically rolls back to a historical `target_epoch`, minting a new monotonic epoch so
    /// downstream subscribers never move backwards in sequence numbers.
    fn rollback_to_epoch(
        &mut self,
        target_epoch: u64,
        author: &str,
        resolver: &CipherPropertyResolver,
    ) -> Result<ConfigRefreshDiff, ConfigBusError>;
}

/// Bounded MVCC configuration bus with subscriber watermark tracking.
#[derive(Debug, Clone)]
pub struct AtomicEpochConfigBus {
    max_history_epochs: usize,
    active_epoch: u64,
    history: BTreeMap<u64, MvccCipherConfigSnapshot>,
    subscriber_acks: BTreeMap<String, u64>,
}

impl AtomicEpochConfigBus {
    /// Bootstraps an [`AtomicEpochConfigBus`] at epoch `1`.
    pub fn bootstrap(
        max_history_epochs: usize,
        author: &str,
        initial_raw: BTreeMap<String, String>,
        resolver: &CipherPropertyResolver,
    ) -> Result<Self, ConfigBusError> {
        if max_history_epochs < 2 {
            return Err(ConfigBusError::InvalidConfiguration(
                "max_history_epochs must be >= 2".to_owned(),
            ));
        }
        let resolved = resolver.resolve_map(&initial_raw)?;
        let checksum_hex = compute_snapshot_checksum(1, &resolved);
        let snap = MvccCipherConfigSnapshot {
            epoch: 1,
            revision_author: sanitize_author(author),
            raw_properties: initial_raw,
            resolved_properties: resolved,
            checksum_hex,
        };
        let mut history = BTreeMap::new();
        history.insert(1, snap);
        Ok(Self {
            max_history_epochs,
            active_epoch: 1,
            history,
            subscriber_acks: BTreeMap::new(),
        })
    }

    /// Records that `node_id` converged to `epoch`, enabling cluster-wide rollout verification.
    pub fn acknowledge_node_epoch(
        &mut self,
        node_id: &str,
        epoch: u64,
    ) -> Result<(), ConfigBusError> {
        if !self.history.contains_key(&epoch) {
            return Err(ConfigBusError::UnknownEpoch(epoch));
        }
        let id = node_id.trim();
        if !id.is_empty() {
            self.subscriber_acks.insert(id.to_owned(), epoch);
        }
        Ok(())
    }

    /// Number of subscriber nodes converged on the current `active_epoch`.
    #[must_use]
    pub fn converged_subscriber_count(&self) -> usize {
        self.subscriber_acks
            .values()
            .filter(|&&e| e == self.active_epoch)
            .count()
    }
}

impl ConfigSnapshotPort for AtomicEpochConfigBus {
    fn current_snapshot(&self) -> &MvccCipherConfigSnapshot {
        // Invariant: `active_epoch` is always inserted before setting `self.active_epoch`.
        // Fallback to first entry avoids any `unwrap`/`expect` in production code (`AUD-07`).
        if let Some(snap) = self.history.get(&self.active_epoch) {
            snap
        } else {
            // Unreachable under invariant, handled total-function style:
            static EMPTY_SNAP: std::sync::OnceLock<MvccCipherConfigSnapshot> =
                std::sync::OnceLock::new();
            EMPTY_SNAP.get_or_init(|| MvccCipherConfigSnapshot {
                epoch: 0,
                revision_author: String::new(),
                raw_properties: BTreeMap::new(),
                resolved_properties: BTreeMap::new(),
                checksum_hex: String::new(),
            })
        }
    }

    fn publish_patch(
        &mut self,
        author: &str,
        patch: &BTreeMap<String, Option<String>>,
        resolver: &CipherPropertyResolver,
    ) -> Result<ConfigRefreshDiff, ConfigBusError> {
        let prev = self.current_snapshot().clone();
        let mut next_raw = prev.raw_properties.clone();
        for (k, maybe_v) in patch {
            let trimmed = k.trim();
            if trimmed.is_empty() {
                continue;
            }
            match maybe_v {
                Some(v) => {
                    next_raw.insert(trimmed.to_owned(), v.clone());
                }
                None => {
                    next_raw.remove(trimmed);
                }
            }
        }
        self.commit_raw_map(prev, next_raw, author, resolver)
    }

    fn rollback_to_epoch(
        &mut self,
        target_epoch: u64,
        author: &str,
        resolver: &CipherPropertyResolver,
    ) -> Result<ConfigRefreshDiff, ConfigBusError> {
        let Some(target) = self.history.get(&target_epoch).cloned() else {
            return Err(ConfigBusError::UnknownEpoch(target_epoch));
        };
        let prev = self.current_snapshot().clone();
        self.commit_raw_map(prev, target.raw_properties, author, resolver)
    }
}

impl AtomicEpochConfigBus {
    fn commit_raw_map(
        &mut self,
        prev: MvccCipherConfigSnapshot,
        next_raw: BTreeMap<String, String>,
        author: &str,
        resolver: &CipherPropertyResolver,
    ) -> Result<ConfigRefreshDiff, ConfigBusError> {
        let next_resolved = resolver.resolve_map(&next_raw)?;
        let next_epoch = self.active_epoch.saturating_add(1);
        let checksum_hex = compute_snapshot_checksum(next_epoch, &next_resolved);

        let mut all_keys = BTreeSet::new();
        for k in prev.resolved_properties.keys() {
            all_keys.insert(k.clone());
        }
        for k in next_resolved.keys() {
            all_keys.insert(k.clone());
        }

        let mut changed_keys = Vec::new();
        let mut redacted_preview = BTreeMap::new();
        for k in all_keys {
            let old_v = prev.resolved_properties.get(&k);
            let new_v = next_resolved.get(&k);
            let old_raw = prev.raw_properties.get(&k);
            let new_raw = next_raw.get(&k);
            if old_v != new_v || old_raw != new_raw {
                changed_keys.push(k.clone());
                let preview = match new_raw {
                    None => "<deleted>".to_owned(),
                    Some(raw_val) if is_sensitive_key_or_cipher(&k, raw_val) => "****".to_owned(),
                    Some(_) => new_v.cloned().unwrap_or_default(),
                };
                redacted_preview.insert(k, preview);
            }
        }

        let snap = MvccCipherConfigSnapshot {
            epoch: next_epoch,
            revision_author: sanitize_author(author),
            raw_properties: next_raw,
            resolved_properties: next_resolved,
            checksum_hex,
        };
        self.history.insert(next_epoch, snap);
        self.active_epoch = next_epoch;

        while self.history.len() > self.max_history_epochs {
            if let Some(&oldest) = self.history.keys().next() {
                if oldest != self.active_epoch {
                    self.history.remove(&oldest);
                } else {
                    break;
                }
            }
        }

        Ok(ConfigRefreshDiff {
            previous_epoch: prev.epoch,
            new_epoch: next_epoch,
            changed_keys,
            redacted_preview,
        })
    }
}

fn is_sensitive_key_or_cipher(key: &str, raw_val: &str) -> bool {
    if raw_val.trim_start().starts_with(CIPHER_VALUE_PREFIX) {
        return true;
    }
    let lower = key.to_ascii_lowercase();
    lower.contains("secret")
        || lower.contains("password")
        || lower.contains("token")
        || lower.contains("api-key")
        || lower.contains("apikey")
}

fn sanitize_author(author: &str) -> String {
    let trimmed = author.trim();
    if trimmed.is_empty() {
        "system".to_owned()
    } else {
        trimmed.chars().take(128).collect()
    }
}

fn derive_subkey(version: u32, label: &[u8], secret: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (idx, slot) in out.iter_mut().enumerate() {
        let mut acc: u64 = 0xcbf2_9ce4_8422_2325 ^ ((version as u64) << 32) ^ (idx as u64);
        for &b in label.iter().chain(secret.iter()) {
            acc ^= u64::from(b);
            acc = acc.wrapping_mul(0x0000_0100_0000_01b3).rotate_left(13);
        }
        *slot = (acc ^ (acc >> 29)) as u8;
    }
    out
}

fn xor_keystream(
    master: &[u8; 32],
    version: u32,
    nonce: u64,
    property_key: &str,
    input: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    for (idx, &byte) in input.iter().enumerate() {
        let block_idx = (idx / 32) as u64;
        let lane = idx % 32;
        let mut s: u64 = 0x9e37_79b9_7f4a_7c15
            ^ u64::from(master[lane])
            ^ (u64::from(version) << 40)
            ^ nonce.rotate_left((lane % 63) as u32)
            ^ block_idx;
        for &kb in property_key.as_bytes() {
            s = s
                .wrapping_add(u64::from(kb))
                .wrapping_mul(0xbf58_476d_1ce4_e5b9);
            s ^= s >> 27;
        }
        let mask = ((s ^ (s >> 31)) & 0xff) as u8;
        out.push(byte ^ mask);
    }
    out
}

fn compute_auth_tag(
    master: &[u8; 32],
    version: u32,
    nonce: u64,
    property_key: &str,
    ciphertext: &[u8],
) -> String {
    let mut lanes = [
        0x6a09_e667_f3bc_c908u64 ^ nonce,
        0xbb67_ae85_84ca_a73bu64 ^ u64::from(version),
        0x3c6e_f372_fe94_f82bu64 ^ (ciphertext.len() as u64),
        0xa54f_f53a_5f1d_36f1u64 ^ (property_key.len() as u64),
    ];
    for (i, &b) in master
        .iter()
        .chain(property_key.as_bytes())
        .chain(ciphertext.iter())
        .enumerate()
    {
        let lane = i & 3;
        lanes[lane] ^= u64::from(b).wrapping_add((i as u64) << 8);
        lanes[lane] = lanes[lane]
            .wrapping_mul(0x94d0_49bb_1331_11eb)
            .rotate_left(17);
        lanes[(lane + 1) & 3] = lanes[(lane + 1) & 3].wrapping_add(lanes[lane]);
    }
    format!(
        "{:016x}{:016x}{:016x}{:016x}",
        lanes[0], lanes[1], lanes[2], lanes[3]
    )
}

fn compute_snapshot_checksum(epoch: u64, resolved: &BTreeMap<String, String>) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325 ^ epoch;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4 ^ epoch.rotate_left(19);
    for (k, v) in resolved {
        for &b in k.as_bytes().iter().chain([b'='].iter()).chain(v.as_bytes()) {
            h1 = (h1 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
            h2 = (h2.wrapping_add(u64::from(b))).rotate_left(11) ^ h1;
        }
    }
    format!("{h1:016x}{h2:016x}")
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> u8 {
    if a.len() != b.len() {
        return 0;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    u8::from(diff == 0)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn hex_decode(hex: &str) -> Result<Vec<u8>, ConfigBusError> {
    if !hex.len().is_multiple_of(2) {
        return Err(ConfigBusError::CipherVerificationFailed(
            "odd-length hex ciphertext".to_owned(),
        ));
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let slice = &hex[i..i + 2];
        let val = u8::from_str_radix(slice, 16).map_err(|_| {
            ConfigBusError::CipherVerificationFailed("non-hex character in ciphertext".to_owned())
        })?;
        out.push(val);
        i += 2;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_unseals_rotates_keys_and_blocks_property_cut_and_paste_attacks() {
        let mut resolver =
            CipherPropertyResolver::new(1, b"win10-tpm-master-key-material-01", 8).unwrap();
        let sealed_v1 = resolver
            .seal_property("spring.datasource.password", "Sup3rS3cret!2026")
            .unwrap();
        assert!(sealed_v1.starts_with("{cipher}v1:"));

        // Domain-separated: moving the ciphertext to a different property key MUST fail!
        assert!(resolver
            .unseal_if_encrypted("evil.exfiltrated.property", &sealed_v1)
            .is_err());

        // Rotate to v2 while preserving v1 decryption
        resolver
            .rotate_key_version(2, b"win10-tpm-rotated-key-material-02")
            .unwrap();
        let sealed_v2 = resolver
            .seal_property("linda.jwt.signing-secret", "RotatedJwtKey#99")
            .unwrap();
        assert!(sealed_v2.starts_with("{cipher}v2:"));

        assert_eq!(
            resolver
                .unseal_if_encrypted("spring.datasource.password", &sealed_v1)
                .unwrap(),
            "Sup3rS3cret!2026"
        );
        assert_eq!(
            resolver
                .unseal_if_encrypted("linda.jwt.signing-secret", &sealed_v2)
                .unwrap(),
            "RotatedJwtKey#99"
        );
    }

    #[test]
    fn interpolates_nested_placeholders_and_detects_cycles() {
        let resolver =
            CipherPropertyResolver::new(1, b"win10-tpm-master-key-material-01", 6).unwrap();
        let mut props = BTreeMap::new();
        props.insert("db.host".to_owned(), "pg-eu.linda.internal".to_owned());
        props.insert(
            "db.url".to_owned(),
            "postgres://${db.host}:${db.port:5432}/petclinic".to_owned(),
        );
        let resolved = resolver.resolve_map(&props).unwrap();
        assert_eq!(
            resolved.get("db.url").map(String::as_str),
            Some("postgres://pg-eu.linda.internal:5432/petclinic")
        );

        props.insert("cycle.a".to_owned(), "${cycle.b}".to_owned());
        props.insert("cycle.b".to_owned(), "${cycle.a}".to_owned());
        assert!(matches!(
            resolver.resolve_map(&props),
            Err(ConfigBusError::InterpolationCycleOrDepth { .. })
        ));
    }

    #[test]
    fn mvcc_epoch_bus_publishes_redacted_diffs_and_rolls_back_atomically() {
        let mut resolver =
            CipherPropertyResolver::new(1, b"win10-tpm-master-key-material-01", 6).unwrap();
        let enc_pw = resolver
            .seal_property("db.password", "InitialPw!1")
            .unwrap();

        let mut initial = BTreeMap::new();
        initial.insert("app.tier".to_owned(), "gold".to_owned());
        initial.insert("db.password".to_owned(), enc_pw);

        let mut bus =
            AtomicEpochConfigBus::bootstrap(8, "git:a1b2c3d", initial, &resolver).unwrap();
        assert_eq!(bus.current_snapshot().epoch, 1);
        assert_eq!(
            bus.current_snapshot()
                .resolved_properties
                .get("db.password")
                .map(String::as_str),
            Some("InitialPw!1")
        );

        let enc_pw_2 = resolver
            .seal_property("db.password", "RotatedPw!2")
            .unwrap();
        let mut patch = BTreeMap::new();
        patch.insert("app.tier".to_owned(), Some("platinum".to_owned()));
        patch.insert("db.password".to_owned(), Some(enc_pw_2));

        let diff = bus.publish_patch("git:e4f5g6h", &patch, &resolver).unwrap();
        assert_eq!(diff.previous_epoch, 1);
        assert_eq!(diff.new_epoch, 2);
        assert_eq!(
            diff.redacted_preview.get("db.password").map(String::as_str),
            Some("****")
        );
        assert_eq!(
            diff.redacted_preview.get("app.tier").map(String::as_str),
            Some("platinum")
        );

        bus.acknowledge_node_epoch("node-eu-1", 2).unwrap();
        bus.acknowledge_node_epoch("node-eu-2", 2).unwrap();
        assert_eq!(bus.converged_subscriber_count(), 2);

        let rb = bus.rollback_to_epoch(1, "sre-rollback", &resolver).unwrap();
        assert_eq!(rb.new_epoch, 3);
        assert_eq!(
            bus.current_snapshot()
                .resolved_properties
                .get("db.password")
                .map(String::as_str),
            Some("InitialPw!1")
        );
    }
}
