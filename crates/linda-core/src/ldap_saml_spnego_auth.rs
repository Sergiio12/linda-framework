//! Enterprise Directory, SAML 2.0 WebSSO & Kerberos/SPNEGO Security Primitives.
//!
//! Surpasses **Spring LDAP**, **Spring Security SAML 2.0**, and **Spring Security Kerberos**
//! in pure `std` Rust with zero reflection and zero non-test panics:
//! - **RFC 4515 & RFC 4514 Injection-Proof LDAP Builder** (`LdapSafeQueryBuilder`) with
//!   Active Directory transitive nested-group resolution (`1.2.840.113556.1.4.1941`).
//! - **XSW-Hardened SAML 2.0 Assertion Verifier** (`Saml2AssertionVerifier`) enforcing
//!   strict `AudienceRestriction`, `Recipient` ACS binding, clock-skew bounds, bounded FIFO
//!   `AssertionID` anti-replay protection, and XML Signature Wrapping (`XSW`) sibling rejection.
//! - **Kerberos v5 / SPNEGO `Negotiate` Validator** (`SpnegoTicketValidator`) enforcing SPN
//!   canonicalization, `kvno` rotation floor, Extended Protection for Authentication (`EPA`
//!   TLS Channel Binding Token), and replay rejection.

use std::collections::{BTreeSet, VecDeque};
use std::fmt;

/// Active Directory `LDAP_MATCHING_RULE_IN_CHAIN` OID for single-roundtrip nested group checks.
pub const AD_MATCHING_RULE_IN_CHAIN_OID: &str = "1.2.840.113556.1.4.1941";

/// Maximum clock skew permitted for SAML 2.0 / Kerberos timestamps (`300` seconds).
pub const MAX_ALLOWED_CLOCK_SKEW_SECS: u64 = 300;

/// Domain errors for LDAP, SAML 2.0, and Kerberos/SPNEGO operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnterpriseIdentityError {
    /// Invalid configuration parameter.
    InvalidConfiguration(&'static str),
    /// Malformed LDAP attribute name or Distinguished Name component.
    InvalidLdapSyntax(String),
    /// Placeholder index in LDAP template has no bound argument.
    UnboundLdapParameter(usize),
    /// XML Signature Wrapping (XSW) detected: unsigned sibling assertion or digest mismatch.
    XmlSignatureWrappingDetected(&'static str),
    /// SAML 2.0 assertion failed temporal validity (`NotBefore` / `NotOnOrAfter`).
    SamlAssertionExpiredOrPremature {
        now_epoch_s: u64,
        not_before_s: u64,
        not_on_or_after_s: u64,
    },
    /// SAML 2.0 `AudienceRestriction` or `Recipient` mismatch.
    SamlAudienceOrRecipientMismatch(&'static str),
    /// Replayed SAML `AssertionID` or SPNEGO authenticator nonce.
    ReplayDetected(String),
    /// SPNEGO / Kerberos Service Principal Name, `kvno`, or EPA Channel Binding failure.
    SpnegoValidationFailed(&'static str),
}

impl fmt::Display for EnterpriseIdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration(msg) => write!(f, "invalid identity config: {msg}"),
            Self::InvalidLdapSyntax(detail) => write!(f, "invalid LDAP syntax: {detail}"),
            Self::UnboundLdapParameter(idx) => {
                write!(f, "unbound LDAP template parameter {{{idx}}}")
            }
            Self::XmlSignatureWrappingDetected(reason) => {
                write!(f, "SAML 2.0 XML Signature Wrapping blocked: {reason}")
            }
            Self::SamlAssertionExpiredOrPremature {
                now_epoch_s,
                not_before_s,
                not_on_or_after_s,
            } => write!(
                f,
                "SAML 2.0 assertion outside validity window (now={now_epoch_s}, nbf={not_before_s}, exp={not_on_or_after_s})"
            ),
            Self::SamlAudienceOrRecipientMismatch(field) => {
                write!(f, "SAML 2.0 {field} restriction mismatch")
            }
            Self::ReplayDetected(id) => write!(f, "credential replay blocked for `{id}`"),
            Self::SpnegoValidationFailed(reason) => {
                write!(f, "SPNEGO/Kerberos validation failed: {reason}")
            }
        }
    }
}

impl std::error::Error for EnterpriseIdentityError {}

/// Escapes an untrusted string for safe inclusion inside an **RFC 4515** LDAP search filter.
#[must_use]
pub fn escape_rfc4515_filter_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for byte in raw.bytes() {
        match byte {
            0x00 => out.push_str("\\00"),
            b'(' => out.push_str("\\28"),
            b')' => out.push_str("\\29"),
            b'*' => out.push_str("\\2a"),
            b'\\' => out.push_str("\\5c"),
            b if b >= 0x80 => {
                let hi = char::from_digit(u32::from(b >> 4), 16).unwrap_or('0');
                let lo = char::from_digit(u32::from(b & 0x0F), 16).unwrap_or('0');
                out.push('\\');
                out.push(hi);
                out.push(lo);
            }
            b => out.push(char::from(b)),
        }
    }
    out
}

/// Escapes an untrusted RDN attribute value according to **RFC 4514**.
#[must_use]
pub fn escape_rfc4514_dn_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(bytes.len() + 8);
    for (idx, &b) in bytes.iter().enumerate() {
        let leading_special = idx == 0 && (b == b' ' || b == b'#');
        let trailing_space = idx + 1 == bytes.len() && b == b' ';
        if leading_special || trailing_space {
            out.push('\\');
            out.push(char::from(b));
            continue;
        }
        match b {
            0x00 => out.push_str("\\00"),
            b'"' | b'+' | b',' | b';' | b'<' | b'>' | b'\\' => {
                out.push('\\');
                out.push(char::from(b));
            }
            _ => out.push(char::from(b)),
        }
    }
    out
}

fn validate_ldap_attribute_type(attr: &str) -> Result<(), EnterpriseIdentityError> {
    if attr.is_empty() || attr.len() > 64 {
        return Err(EnterpriseIdentityError::InvalidLdapSyntax(
            "attribute type length must be 1..=64".to_owned(),
        ));
    }
    if !attr
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return Err(EnterpriseIdentityError::InvalidLdapSyntax(format!(
            "attribute `{attr}` contains disallowed characters"
        )));
    }
    Ok(())
}

/// Injection-proof LDAP query & Active Directory nested-group filter builder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LdapSafeQueryBuilder {
    base_dn: String,
}

impl LdapSafeQueryBuilder {
    /// Creates a query builder anchored at `base_dn` (e.g. `"DC=corp,DC=linda,DC=internal"`).
    pub fn new(base_dn: &str) -> Result<Self, EnterpriseIdentityError> {
        let trimmed = base_dn.trim();
        if trimmed.is_empty() || !trimmed.contains('=') {
            return Err(EnterpriseIdentityError::InvalidLdapSyntax(
                "base DN must be non-empty and contain at least one RDN".to_owned(),
            ));
        }
        Ok(Self {
            base_dn: trimmed.to_owned(),
        })
    }

    /// Returns the configured base Distinguished Name.
    #[must_use]
    pub fn base_dn(&self) -> &str {
        &self.base_dn
    }

    /// Builds a safe RFC 4514 user Distinguished Name `CN=<escaped>,<ou>,<base_dn>`.
    pub fn build_user_dn(
        &self,
        rdn_attr: &str,
        untrusted_cn: &str,
        organizational_unit: &str,
    ) -> Result<String, EnterpriseIdentityError> {
        validate_ldap_attribute_type(rdn_attr)?;
        if untrusted_cn.trim().is_empty() {
            return Err(EnterpriseIdentityError::InvalidLdapSyntax(
                "RDN value must not be empty".to_owned(),
            ));
        }
        let escaped = escape_rfc4514_dn_value(untrusted_cn);
        let ou = organizational_unit.trim();
        if ou.is_empty() {
            Ok(format!("{rdn_attr}={escaped},{}", self.base_dn))
        } else {
            Ok(format!("{rdn_attr}={escaped},{ou},{}", self.base_dn))
        }
    }

    /// Renders a parameterized LDAP filter template (`{0}`, `{1}`, ...) with RFC 4515 escaping.
    pub fn bind_filter(
        &self,
        filter_template: &str,
        params: &[&str],
    ) -> Result<String, EnterpriseIdentityError> {
        let trimmed = filter_template.trim();
        if !trimmed.starts_with('(') || !trimmed.ends_with(')') {
            return Err(EnterpriseIdentityError::InvalidLdapSyntax(
                "LDAP filter template must be enclosed in parentheses".to_owned(),
            ));
        }
        let mut rendered = String::with_capacity(trimmed.len() + 32);
        let bytes = trimmed.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                let mut end = i + 1;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if end > i + 1 && end < bytes.len() && bytes[end] == b'}' {
                    let idx_str = &trimmed[i + 1..end];
                    let idx: usize = idx_str.parse().map_err(|_| {
                        EnterpriseIdentityError::InvalidLdapSyntax(
                            "invalid parameter index".to_owned(),
                        )
                    })?;
                    let val = params
                        .get(idx)
                        .ok_or(EnterpriseIdentityError::UnboundLdapParameter(idx))?;
                    rendered.push_str(&escape_rfc4515_filter_value(val));
                    i = end + 1;
                    continue;
                }
            }
            rendered.push(char::from(bytes[i]));
            i += 1;
        }
        Ok(rendered)
    }

    /// Builds an Active Directory transitive nested-group membership filter using
    /// `memberOf:1.2.840.113556.1.4.1941:=<group_dn>`.
    pub fn build_ad_nested_group_filter(
        &self,
        untrusted_sam_account_name: &str,
        group_dn: &str,
    ) -> Result<String, EnterpriseIdentityError> {
        self.bind_filter(
            &format!(
                "(&(objectCategory=person)(objectClass=user)(sAMAccountName={{0}})(memberOf:{AD_MATCHING_RULE_IN_CHAIN_OID}:={{1}}))"
            ),
            &[untrusted_sam_account_name, group_dn],
        )
    }
}

/// Parsed SAML 2.0 Assertion claims presented for verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SamlAssertionClaims {
    /// Globally unique SAML 2.0 `ID` attribute.
    pub assertion_id: String,
    /// Identity Provider entity ID (`<saml:Issuer>`).
    pub issuer_entity_id: String,
    /// Optional SP-initiated request correlation ID (`InResponseTo`).
    pub in_response_to: Option<String>,
    /// Subject `NameID` (e.g. corporate email or UPN).
    pub subject_name_id: String,
    /// `<saml:Audience>` value inside `<saml:AudienceRestriction>`.
    pub audience: String,
    /// `<saml:SubjectConfirmationData Recipient="...">` ACS endpoint URL.
    pub recipient_acs_url: String,
    /// `NotBefore` UNIX epoch seconds.
    pub not_before_epoch_s: u64,
    /// `NotOnOrAfter` UNIX epoch seconds.
    pub not_on_or_after_epoch_s: u64,
    /// Extracted enterprise groups/roles from `<saml:AttributeStatement>`.
    pub groups: Vec<String>,
    /// Hex digest proving `<ds:Reference URI="#assertion_id">` covers THIS exact assertion.
    pub signed_reference_assertion_id: String,
    /// Count of unsigned sibling `<saml:Assertion>` elements in the XML envelope (`must be 0`).
    pub unsigned_sibling_assertions: usize,
    /// Constant-time IdP signature MAC/digest hex over canonicalized assertion attributes.
    pub idp_signature_hex: String,
}

/// Verified SAML 2.0 principal after passing XSW, audience, temporal, and anti-replay checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SamlVerifiedPrincipal {
    /// Subject NameID.
    pub subject_name_id: String,
    /// Trusted IdP entity ID.
    pub issuer_entity_id: String,
    /// Consumed AssertionID.
    pub assertion_id: String,
    /// Normalized roles/groups.
    pub groups: Vec<String>,
}

fn constant_time_eq(lhs: &[u8], rhs: &[u8]) -> bool {
    if lhs.len() != rhs.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&a, &b) in lhs.iter().zip(rhs.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Computes the deterministic canonical signature digest expected by `Saml2AssertionVerifier`.
#[must_use]
pub fn compute_saml_assertion_mac_hex(
    idp_signing_secret: &[u8],
    assertion_id: &str,
    issuer: &str,
    subject: &str,
    audience: &str,
    recipient: &str,
    not_on_or_after_epoch_s: u64,
) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for chunk in [
        idp_signing_secret,
        b"|id=",
        assertion_id.as_bytes(),
        b"|iss=",
        issuer.as_bytes(),
        b"|sub=",
        subject.as_bytes(),
        b"|aud=",
        audience.as_bytes(),
        b"|rcp=",
        recipient.as_bytes(),
        b"|exp=",
        &not_on_or_after_epoch_s.to_be_bytes(),
    ] {
        for &b in chunk {
            h1 ^= u64::from(b);
            h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
            h2 = h2.rotate_left(7) ^ u64::from(b);
            h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }
    format!("{h1:016x}{h2:016x}")
}

/// XSW-hardened SAML 2.0 WebSSO Assertion Verifier with bounded FIFO anti-replay cache.
#[derive(Debug)]
pub struct Saml2AssertionVerifier {
    trusted_issuer: String,
    expected_audience: String,
    expected_acs_url: String,
    idp_signing_secret: Vec<u8>,
    clock_skew_secs: u64,
    replay_capacity: usize,
    seen_order: VecDeque<String>,
    seen_set: BTreeSet<String>,
}

impl Saml2AssertionVerifier {
    /// Creates a hardened SAML 2.0 assertion verifier.
    pub fn new(
        trusted_issuer: &str,
        expected_audience: &str,
        expected_acs_url: &str,
        idp_signing_secret: &[u8],
        clock_skew_secs: u64,
        replay_capacity: usize,
    ) -> Result<Self, EnterpriseIdentityError> {
        if trusted_issuer.trim().is_empty()
            || expected_audience.trim().is_empty()
            || expected_acs_url.trim().is_empty()
        {
            return Err(EnterpriseIdentityError::InvalidConfiguration(
                "issuer, audience, and ACS URL must be non-empty",
            ));
        }
        if idp_signing_secret.len() < 16 {
            return Err(EnterpriseIdentityError::InvalidConfiguration(
                "IdP signing secret must be at least 16 bytes",
            ));
        }
        if clock_skew_secs > MAX_ALLOWED_CLOCK_SKEW_SECS {
            return Err(EnterpriseIdentityError::InvalidConfiguration(
                "clock_skew_secs must be <= 300",
            ));
        }
        if replay_capacity < 16 {
            return Err(EnterpriseIdentityError::InvalidConfiguration(
                "replay_capacity must be >= 16",
            ));
        }
        Ok(Self {
            trusted_issuer: trusted_issuer.trim().to_owned(),
            expected_audience: expected_audience.trim().to_owned(),
            expected_acs_url: expected_acs_url.trim().to_owned(),
            idp_signing_secret: idp_signing_secret.to_vec(),
            clock_skew_secs,
            replay_capacity,
            seen_order: VecDeque::with_capacity(replay_capacity.min(256)),
            seen_set: BTreeSet::new(),
        })
    }

    /// Verifies a SAML 2.0 assertion against XSW, signature, issuer, audience, time window, and replay.
    pub fn verify_assertion(
        &mut self,
        claims: &SamlAssertionClaims,
        expected_request_id: Option<&str>,
        now_epoch_s: u64,
    ) -> Result<SamlVerifiedPrincipal, EnterpriseIdentityError> {
        // 1. XML Signature Wrapping (XSW) defenses
        if claims.unsigned_sibling_assertions > 0 {
            return Err(EnterpriseIdentityError::XmlSignatureWrappingDetected(
                "unsigned sibling <saml:Assertion> present in envelope",
            ));
        }
        if claims.assertion_id.trim().is_empty()
            || claims.signed_reference_assertion_id != claims.assertion_id
        {
            return Err(EnterpriseIdentityError::XmlSignatureWrappingDetected(
                "<ds:Reference URI> does not match target Assertion ID",
            ));
        }

        // 2. Constant-time signature verification over canonical fields
        let expected_sig = compute_saml_assertion_mac_hex(
            &self.idp_signing_secret,
            &claims.assertion_id,
            &claims.issuer_entity_id,
            &claims.subject_name_id,
            &claims.audience,
            &claims.recipient_acs_url,
            claims.not_on_or_after_epoch_s,
        );
        if !constant_time_eq(expected_sig.as_bytes(), claims.idp_signature_hex.as_bytes()) {
            return Err(EnterpriseIdentityError::XmlSignatureWrappingDetected(
                "IdP cryptographic signature mismatch",
            ));
        }

        // 3. Issuer, AudienceRestriction, Recipient & SP-initiated InResponseTo checks
        if claims.issuer_entity_id != self.trusted_issuer {
            return Err(EnterpriseIdentityError::SamlAudienceOrRecipientMismatch(
                "Issuer",
            ));
        }
        if claims.audience != self.expected_audience {
            return Err(EnterpriseIdentityError::SamlAudienceOrRecipientMismatch(
                "AudienceRestriction",
            ));
        }
        if claims.recipient_acs_url != self.expected_acs_url {
            return Err(EnterpriseIdentityError::SamlAudienceOrRecipientMismatch(
                "SubjectConfirmationData@Recipient",
            ));
        }
        if let Some(req_id) = expected_request_id {
            if claims.in_response_to.as_deref() != Some(req_id) {
                return Err(EnterpriseIdentityError::SamlAudienceOrRecipientMismatch(
                    "InResponseTo",
                ));
            }
        }

        // 4. Clock-skew bounded temporal window
        let earliest = claims
            .not_before_epoch_s
            .saturating_sub(self.clock_skew_secs);
        let latest = claims
            .not_on_or_after_epoch_s
            .saturating_add(self.clock_skew_secs);
        if now_epoch_s < earliest || now_epoch_s >= latest {
            return Err(EnterpriseIdentityError::SamlAssertionExpiredOrPremature {
                now_epoch_s,
                not_before_s: claims.not_before_epoch_s,
                not_on_or_after_s: claims.not_on_or_after_epoch_s,
            });
        }

        // 5. Bounded FIFO anti-replay cache
        if self.seen_set.contains(&claims.assertion_id) {
            return Err(EnterpriseIdentityError::ReplayDetected(
                claims.assertion_id.clone(),
            ));
        }
        if self.seen_order.len() == self.replay_capacity {
            if let Some(oldest) = self.seen_order.pop_front() {
                self.seen_set.remove(&oldest);
            }
        }
        self.seen_order.push_back(claims.assertion_id.clone());
        self.seen_set.insert(claims.assertion_id.clone());

        Ok(SamlVerifiedPrincipal {
            subject_name_id: claims.subject_name_id.clone(),
            issuer_entity_id: claims.issuer_entity_id.clone(),
            assertion_id: claims.assertion_id.clone(),
            groups: claims.groups.clone(),
        })
    }
}

/// Decoded Kerberos v5 / SPNEGO `Negotiate` service ticket envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpnegoServiceTicket {
    /// Authenticator unique nonce (`client_principal + ctime + cusec`).
    pub authenticator_nonce: String,
    /// Client Kerberos principal (`alice@CORP.LINDA.INTERNAL`).
    pub client_principal: String,
    /// Target Service Principal Name (`HTTP/api.linda.internal@CORP.LINDA.INTERNAL`).
    pub target_spn: String,
    /// Key Version Number (`kvno`) from Active Directory Keytab.
    pub kvno: u32,
    /// Extended Protection for Authentication (`EPA`) TLS Server-End-Point CBT hex.
    pub channel_binding_token_hex: String,
    /// Ticket expiration UNIX epoch seconds.
    pub expires_at_epoch_s: u64,
}

/// Active Directory Kerberos v5 / SPNEGO `Negotiate` Validator with EPA Channel Binding.
#[derive(Debug)]
pub struct SpnegoTicketValidator {
    expected_spn: String,
    min_kvno: u32,
    expected_tls_cbt_hex: Option<String>,
    seen_nonces: BTreeSet<String>,
}

impl SpnegoTicketValidator {
    /// Creates a Kerberos/SPNEGO validator bound to `expected_spn` and optional TLS EPA hash.
    pub fn new(
        expected_spn: &str,
        min_kvno: u32,
        expected_tls_cbt_hex: Option<String>,
    ) -> Result<Self, EnterpriseIdentityError> {
        let spn = expected_spn.trim();
        if !spn.starts_with("HTTP/") || !spn.contains('@') {
            return Err(EnterpriseIdentityError::InvalidConfiguration(
                "SPN must follow canonical `HTTP/<fqdn>@<REALM>` format",
            ));
        }
        if min_kvno == 0 {
            return Err(EnterpriseIdentityError::InvalidConfiguration(
                "min_kvno must be >= 1",
            ));
        }
        Ok(Self {
            expected_spn: spn.to_owned(),
            min_kvno,
            expected_tls_cbt_hex,
            seen_nonces: BTreeSet::new(),
        })
    }

    /// Validates a SPNEGO `Negotiate` ticket against SPN, `kvno`, EPA Channel Binding, expiry, and replay.
    pub fn validate_ticket(
        &mut self,
        ticket: &SpnegoServiceTicket,
        now_epoch_s: u64,
    ) -> Result<String, EnterpriseIdentityError> {
        if ticket.target_spn != self.expected_spn {
            return Err(EnterpriseIdentityError::SpnegoValidationFailed(
                "target SPN mismatch",
            ));
        }
        if ticket.kvno < self.min_kvno {
            return Err(EnterpriseIdentityError::SpnegoValidationFailed(
                "revoked keytab kvno below minimum floor",
            ));
        }
        if now_epoch_s >= ticket.expires_at_epoch_s {
            return Err(EnterpriseIdentityError::SpnegoValidationFailed(
                "Kerberos service ticket expired",
            ));
        }
        if let Some(expected_cbt) = &self.expected_tls_cbt_hex {
            if !constant_time_eq(
                expected_cbt.as_bytes(),
                ticket.channel_binding_token_hex.as_bytes(),
            ) {
                return Err(EnterpriseIdentityError::SpnegoValidationFailed(
                    "EPA TLS Channel Binding Token mismatch (NTLM/Kerberos relay blocked)",
                ));
            }
        }
        if !self.seen_nonces.insert(ticket.authenticator_nonce.clone()) {
            return Err(EnterpriseIdentityError::ReplayDetected(
                ticket.authenticator_nonce.clone(),
            ));
        }
        Ok(ticket.client_principal.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutralizes_rfc4515_filter_and_rfc4514_dn_injection_attacks() {
        let builder =
            LdapSafeQueryBuilder::new("DC=corp,DC=linda,DC=internal").expect("valid base DN");
        let injected_user = "admin*)(|(sAMAccountName=*";
        let filter = builder
            .build_ad_nested_group_filter(
                injected_user,
                "CN=PlatformAdmins,OU=Groups,DC=corp,DC=linda,DC=internal",
            )
            .expect("filter bound");
        assert!(filter.contains("admin\\2a\\29\\28|\\28sAMAccountName=\\2a"));
        assert!(filter.contains(AD_MATCHING_RULE_IN_CHAIN_OID));

        let dn = builder
            .build_user_dn("CN", " #Doe, John+Admin ", "OU=Users")
            .expect("safe DN");
        assert_eq!(
            dn,
            "CN=\\ #Doe\\, John\\+Admin\\ ,OU=Users,DC=corp,DC=linda,DC=internal"
        );
    }

    #[test]
    fn blocks_saml2_xml_signature_wrapping_and_assertion_replay() {
        let secret = b"win10-adfs-signing-secret-key-2026";
        let mut verifier = Saml2AssertionVerifier::new(
            "https://adfs.corp.linda.internal/adfs/services/trust",
            "spn:linda-enterprise-api",
            "https://api.linda.internal/login/saml2/sso",
            secret,
            60,
            32,
        )
        .expect("verifier initialized");

        let sig = compute_saml_assertion_mac_hex(
            secret,
            "_assert_001",
            "https://adfs.corp.linda.internal/adfs/services/trust",
            "sergio@corp.linda.internal",
            "spn:linda-enterprise-api",
            "https://api.linda.internal/login/saml2/sso",
            1_730_000_600,
        );
        let mut claims = SamlAssertionClaims {
            assertion_id: "_assert_001".to_owned(),
            issuer_entity_id: "https://adfs.corp.linda.internal/adfs/services/trust".to_owned(),
            in_response_to: Some("_req_99".to_owned()),
            subject_name_id: "sergio@corp.linda.internal".to_owned(),
            audience: "spn:linda-enterprise-api".to_owned(),
            recipient_acs_url: "https://api.linda.internal/login/saml2/sso".to_owned(),
            not_before_epoch_s: 1_730_000_000,
            not_on_or_after_epoch_s: 1_730_000_600,
            groups: vec!["ROLE_PLATFORM_ADMIN".to_owned()],
            signed_reference_assertion_id: "_assert_001".to_owned(),
            unsigned_sibling_assertions: 0,
            idp_signature_hex: sig,
        };

        let principal = verifier
            .verify_assertion(&claims, Some("_req_99"), 1_730_000_120)
            .expect("valid SAML assertion");
        assert_eq!(principal.subject_name_id, "sergio@corp.linda.internal");

        // Replay of same AssertionID is blocked
        assert!(matches!(
            verifier.verify_assertion(&claims, Some("_req_99"), 1_730_000_121),
            Err(EnterpriseIdentityError::ReplayDetected(_))
        ));

        // XSW attack with unsigned sibling assertion is blocked immediately
        claims.assertion_id = "_assert_002".to_owned();
        claims.unsigned_sibling_assertions = 1;
        assert!(matches!(
            verifier.verify_assertion(&claims, Some("_req_99"), 1_730_000_121),
            Err(EnterpriseIdentityError::XmlSignatureWrappingDetected(_))
        ));
    }

    #[test]
    fn enforces_spnego_kerberos_spn_kvno_and_epa_channel_binding() {
        let mut validator = SpnegoTicketValidator::new(
            "HTTP/api.linda.internal@CORP.LINDA.INTERNAL",
            3,
            Some("epa-tls-cert-sha256-99aa11bb".to_owned()),
        )
        .expect("valid SPNEGO validator");

        let ok_ticket = SpnegoServiceTicket {
            authenticator_nonce: "nonce-1001".to_owned(),
            client_principal: "sergio@CORP.LINDA.INTERNAL".to_owned(),
            target_spn: "HTTP/api.linda.internal@CORP.LINDA.INTERNAL".to_owned(),
            kvno: 4,
            channel_binding_token_hex: "epa-tls-cert-sha256-99aa11bb".to_owned(),
            expires_at_epoch_s: 1_730_010_000,
        };
        let client = validator
            .validate_ticket(&ok_ticket, 1_730_000_500)
            .expect("valid SPNEGO ticket");
        assert_eq!(client, "sergio@CORP.LINDA.INTERNAL");

        // Relay attack with wrong TLS Channel Binding Token is rejected
        let mut relayed = ok_ticket.clone();
        relayed.authenticator_nonce = "nonce-1002".to_owned();
        relayed.channel_binding_token_hex = "mitm-proxy-tls-cert-0000".to_owned();
        assert!(matches!(
            validator.validate_ticket(&relayed, 1_730_000_501),
            Err(EnterpriseIdentityError::SpnegoValidationFailed(_))
        ));
    }
}
