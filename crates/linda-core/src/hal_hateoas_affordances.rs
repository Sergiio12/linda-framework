//! Zero-Reflection RFC 6570 URI Templates, RFC 8288 Web Linking & Security-Trimmed `HAL-FORMS`.
//!
//! Surpasses **Spring HATEOAS** and **Spring Data REST** in pure `std` Rust (`0` panics):
//! - **RFC 6570 URI Template Expander** (`UriTemplateRfc6570`) supporting simple `{var}`,
//!   path-segment `{/var}`, query `{?a,b}`, and query-continuation `{&c}` expressions with
//!   strict **RFC 3986** unreserved percent-encoding.
//! - **Security- & State-Trimmed `HAL-FORMS` Assembler** (`HalResourceAssembler`) emitting
//!   `_links` and `_templates` affordances only when BOTH the entity lifecycle state AND the
//!   caller's granted permissions authorize the transition — eliminating broken links and
//!   unauthorized action discovery without runtime reflection.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Domain errors for RFC 6570 URI Templates and `HAL-FORMS` Hypermedia Assembly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HypermediaError {
    /// Invalid base URI or malformed RFC 6570 template expression.
    InvalidUriTemplate(&'static str),
    /// Required path variable missing during expansion.
    MissingRequiredVariable(String),
}

impl fmt::Display for HypermediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUriTemplate(msg) => write!(f, "invalid RFC 6570 URI template: {msg}"),
            Self::MissingRequiredVariable(var) => {
                write!(f, "missing required URI template variable `{var}`")
            }
        }
    }
}

impl std::error::Error for HypermediaError {}

/// Percent-encodes an arbitrary UTF-8 string using RFC 3986 unreserved characters.
#[must_use]
pub fn percent_encode_rfc3986(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    for b in value.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~');
        if unreserved {
            out.push(char::from(b));
        } else {
            let hi = char::from_digit(u32::from(b >> 4), 16)
                .unwrap_or('0')
                .to_ascii_uppercase();
            let lo = char::from_digit(u32::from(b & 0x0F), 16)
                .unwrap_or('0')
                .to_ascii_uppercase();
            out.push('%');
            out.push(hi);
            out.push(lo);
        }
    }
    out
}

/// Deterministic **RFC 6570** URI Template expander (`{var}`, `{/var}`, `{?a,b}`, `{&c}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UriTemplateRfc6570 {
    template: String,
}

impl UriTemplateRfc6570 {
    /// Validates balanced `{...}` braces and constructs a reusable URI template.
    pub fn new(template: &str) -> Result<Self, HypermediaError> {
        let trimmed = template.trim();
        if trimmed.is_empty() {
            return Err(HypermediaError::InvalidUriTemplate(
                "URI template must not be empty",
            ));
        }
        let mut depth = 0i32;
        for b in trimmed.bytes() {
            match b {
                b'{' => {
                    depth += 1;
                    if depth > 1 {
                        return Err(HypermediaError::InvalidUriTemplate(
                            "nested braces are not valid RFC 6570 expressions",
                        ));
                    }
                }
                b'}' => {
                    depth -= 1;
                    if depth < 0 {
                        return Err(HypermediaError::InvalidUriTemplate(
                            "unmatched closing brace in URI template",
                        ));
                    }
                }
                _ => {}
            }
        }
        if depth != 0 {
            return Err(HypermediaError::InvalidUriTemplate(
                "unclosed `{` expression in URI template",
            ));
        }
        Ok(Self {
            template: trimmed.to_owned(),
        })
    }

    /// Expands the URI template using `vars` (`None` / missing query variables are omitted per RFC 6570).
    pub fn expand(&self, vars: &BTreeMap<String, String>) -> Result<String, HypermediaError> {
        let mut out = String::with_capacity(self.template.len() + 32);
        let bytes = self.template.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                let mut end = i + 1;
                while end < bytes.len() && bytes[end] != b'}' {
                    end += 1;
                }
                let expr = &self.template[i + 1..end];
                if expr.is_empty() {
                    return Err(HypermediaError::InvalidUriTemplate(
                        "empty `{}` expression in URI template",
                    ));
                }
                let (op, names_part) = match expr.as_bytes()[0] {
                    b'/' => ('/', &expr[1..]),
                    b'?' => ('?', &expr[1..]),
                    b'&' => ('&', &expr[1..]),
                    _ => ('\0', expr),
                };
                match op {
                    '\0' => {
                        for (idx, var_name) in names_part.split(',').enumerate() {
                            let val = vars.get(var_name.trim()).ok_or_else(|| {
                                HypermediaError::MissingRequiredVariable(var_name.trim().to_owned())
                            })?;
                            if idx > 0 {
                                out.push(',');
                            }
                            out.push_str(&percent_encode_rfc3986(val));
                        }
                    }
                    '/' => {
                        for var_name in names_part.split(',') {
                            if let Some(val) = vars.get(var_name.trim()) {
                                out.push('/');
                                out.push_str(&percent_encode_rfc3986(val));
                            }
                        }
                    }
                    '?' | '&' => {
                        let mut emitted = 0usize;
                        for var_name in names_part.split(',') {
                            let key = var_name.trim();
                            if let Some(val) = vars.get(key) {
                                if emitted == 0 && op == '?' {
                                    out.push('?');
                                } else {
                                    out.push('&');
                                }
                                out.push_str(&percent_encode_rfc3986(key));
                                out.push('=');
                                out.push_str(&percent_encode_rfc3986(val));
                                emitted += 1;
                            }
                        }
                    }
                    _ => {}
                }
                i = end + 1;
            } else {
                out.push(char::from(bytes[i]));
                i += 1;
            }
        }
        Ok(out)
    }
}

/// Hypermedia link entry (`_links.<rel>` + RFC 8288 `Link` header).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalLink {
    /// Link relation (`self`, `approve`, `cancel`, `collection`, ...).
    pub rel: String,
    /// Target URI or RFC 6570 template.
    pub href: String,
    /// True if `href` still carries RFC 6570 `{?page,size}` template placeholders.
    pub templated: bool,
}

/// Declarative `HAL-FORMS` state transition affordance rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalAffordanceRule {
    /// Affordance / link relation name (e.g. `"approve"`).
    pub rel: String,
    /// HTTP method (`POST`, `PUT`, `PATCH`, `DELETE`).
    pub http_method: String,
    /// Relative RFC 6570 path template (e.g. `"/api/v1/loans/{id}/approve"`).
    pub path_template: String,
    /// Allowed source entity states (e.g. `["PENDING_UNDERWRITING"]`).
    pub allowed_states: Vec<String>,
    /// Required caller permission (e.g. `"loans:approve"`).
    pub required_permission: String,
    /// Required JSON form property names in `_templates.<rel>.properties`.
    pub required_properties: Vec<String>,
}

/// Assembled `HAL-FORMS` envelope + RFC 8288 `Link` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledHalResource {
    /// Emitted hypermedia links (`_links`).
    pub links: Vec<HalLink>,
    /// Authorized `HAL-FORMS` action templates (`_templates`).
    pub authorized_affordances: Vec<String>,
    /// Serialized `application/prs.hal-forms+json` document.
    pub hal_forms_json: String,
    /// Serialized **RFC 8288** HTTP `Link` response header.
    pub rfc8288_link_header: String,
}

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Zero-reflection `HAL-FORMS` Hypermedia & Affordance Assembler.
#[derive(Debug, Clone)]
pub struct HalResourceAssembler {
    base_uri: String,
    rules: Vec<HalAffordanceRule>,
}

impl HalResourceAssembler {
    /// Creates an assembler rooted at `base_uri` (e.g. `"https://api.linda.internal"`).
    pub fn new(base_uri: &str) -> Result<Self, HypermediaError> {
        let trimmed = base_uri.trim().trim_end_matches('/');
        if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
            return Err(HypermediaError::InvalidUriTemplate(
                "base_uri must start with http:// or https://",
            ));
        }
        Ok(Self {
            base_uri: trimmed.to_owned(),
            rules: Vec::new(),
        })
    }

    /// Registers a security- & state-trimmed `HAL-FORMS` transition affordance.
    pub fn register_affordance(&mut self, rule: HalAffordanceRule) -> Result<(), HypermediaError> {
        let _ = UriTemplateRfc6570::new(&rule.path_template)?;
        self.rules.push(rule);
        Ok(())
    }

    /// Assembles `_links`, `_templates`, and RFC 8288 `Link` header for a resource instance.
    pub fn assemble(
        &self,
        self_path_template: &str,
        vars: &BTreeMap<String, String>,
        entity_state: &str,
        caller_permissions: &BTreeSet<String>,
    ) -> Result<AssembledHalResource, HypermediaError> {
        let self_href = format!(
            "{}{}",
            self.base_uri,
            UriTemplateRfc6570::new(self_path_template)?.expand(vars)?
        );
        let mut links = vec![HalLink {
            rel: "self".to_owned(),
            href: self_href,
            templated: false,
        }];
        let mut authorized_affordances = Vec::new();
        let mut templates_json_parts = Vec::new();

        for rule in &self.rules {
            let state_ok = rule.allowed_states.iter().any(|s| s == entity_state);
            let perm_ok = caller_permissions.contains(&rule.required_permission);
            if !state_ok || !perm_ok {
                continue;
            }
            let target_href = format!(
                "{}{}",
                self.base_uri,
                UriTemplateRfc6570::new(&rule.path_template)?.expand(vars)?
            );
            links.push(HalLink {
                rel: rule.rel.clone(),
                href: target_href.clone(),
                templated: false,
            });
            authorized_affordances.push(rule.rel.clone());

            let props_json: Vec<String> = rule
                .required_properties
                .iter()
                .map(|p| format!("{{\"name\":\"{}\",\"required\":true}}", escape_json_str(p)))
                .collect();
            templates_json_parts.push(format!(
                "\"{}\":{{\"method\":\"{}\",\"target\":\"{}\",\"contentType\":\"application/json\",\"properties\":[{}]}}",
                escape_json_str(&rule.rel),
                escape_json_str(&rule.http_method),
                escape_json_str(&target_href),
                props_json.join(",")
            ));
        }

        let links_json_parts: Vec<String> = links
            .iter()
            .map(|l| {
                format!(
                    "\"{}\":{{\"href\":\"{}\",\"templated\":{}}}",
                    escape_json_str(&l.rel),
                    escape_json_str(&l.href),
                    l.templated
                )
            })
            .collect();
        let rfc8288_parts: Vec<String> = links
            .iter()
            .map(|l| format!("<{}>; rel=\"{}\"", l.href, escape_json_str(&l.rel)))
            .collect();

        let hal_forms_json = format!(
            "{{\"state\":\"{}\",\"_links\":{{{}}},\"_templates\":{{{}}}}}",
            escape_json_str(entity_state),
            links_json_parts.join(","),
            templates_json_parts.join(",")
        );

        Ok(AssembledHalResource {
            links,
            authorized_affordances,
            hal_forms_json,
            rfc8288_link_header: rfc8288_parts.join(", "),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_rfc6570_path_and_query_templates_with_rfc3986_percent_encoding() {
        let tmpl = UriTemplateRfc6570::new("/api/v1/tenants{/tenant}/loans/{id}{?filter,limit}")
            .expect("valid template");
        let mut vars = BTreeMap::new();
        vars.insert("tenant".to_owned(), "es extremadura".to_owned());
        vars.insert("id".to_owned(), "LN/2026#9".to_owned());
        vars.insert("filter".to_owned(), "status=ACTIVE".to_owned());
        let expanded = tmpl.expand(&vars).expect("expanded");
        assert_eq!(
            expanded,
            "/api/v1/tenants/es%20extremadura/loans/LN%2F2026%239?filter=status%3DACTIVE"
        );
    }

    #[test]
    fn trims_hal_forms_affordances_by_entity_state_and_caller_permissions() {
        let mut assembler =
            HalResourceAssembler::new("https://api.linda.internal").expect("assembler");
        assembler
            .register_affordance(HalAffordanceRule {
                rel: "approve".to_owned(),
                http_method: "POST".to_owned(),
                path_template: "/api/v1/loans/{id}/approve".to_owned(),
                allowed_states: vec!["PENDING_UNDERWRITING".to_owned()],
                required_permission: "loans:approve".to_owned(),
                required_properties: vec!["approverNote".to_owned()],
            })
            .expect("approve rule");
        assembler
            .register_affordance(HalAffordanceRule {
                rel: "disburse".to_owned(),
                http_method: "POST".to_owned(),
                path_template: "/api/v1/loans/{id}/disburse".to_owned(),
                allowed_states: vec!["APPROVED".to_owned()],
                required_permission: "loans:disburse".to_owned(),
                required_properties: vec!["iban".to_owned()],
            })
            .expect("disburse rule");

        let mut vars = BTreeMap::new();
        vars.insert("id".to_owned(), "loan-77".to_owned());

        // Underwriter on PENDING_UNDERWRITING sees `approve`, NOT `disburse`
        let mut underwriter_perms = BTreeSet::new();
        underwriter_perms.insert("loans:approve".to_owned());
        underwriter_perms.insert("loans:disburse".to_owned());
        let res = assembler
            .assemble(
                "/api/v1/loans/{id}",
                &vars,
                "PENDING_UNDERWRITING",
                &underwriter_perms,
            )
            .expect("assembled");
        assert_eq!(res.authorized_affordances, vec!["approve".to_owned()]);
        assert!(res.hal_forms_json.contains("\"_templates\":{\"approve\""));
        assert!(res.rfc8288_link_header.contains("rel=\"approve\""));

        // Auditor without `loans:approve` sees ONLY `self`
        let auditor_perms = BTreeSet::new();
        let res_auditor = assembler
            .assemble(
                "/api/v1/loans/{id}",
                &vars,
                "PENDING_UNDERWRITING",
                &auditor_perms,
            )
            .expect("assembled for auditor");
        assert!(res_auditor.authorized_affordances.is_empty());
        assert_eq!(res_auditor.links.len(), 1);
    }
}
