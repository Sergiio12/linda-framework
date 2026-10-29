//! Enterprise Identity Provisioning SCIM 2.0 (RFC 7643 / RFC 7644) Core Directory & Filter Parser
//! (`linda_core::scim_provisioning`).
//!
//! Enables automated B2B workforce provisioning and de-provisioning from **Microsoft Entra ID
//! (Azure AD)**, **Okta**, **Ping Identity**, and **Keycloak**:
//! - Canonical SCIM 2.0 User resource (`urn:ietf:params:scim:schemas:core:2.0:User`)
//! - Safe SCIM 2.0 attribute filter parser (`eq`, `co`, `sw`, `ew`, `pr`)
//! - RFC 7644 `ListResponse` JSON serializer (`1`-based `startIndex`, `itemsPerPage`, `totalResults`)
//! - Soft deactivation (`active = false`) revoking SSO access immediately upon HR offboarding.

use crate::architecture::DomainError;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// RFC 7643 Core User schema URN.
pub const SCIM_CORE_USER_SCHEMA: &str = "urn:ietf:params:scim:schemas:core:2.0:User";
/// RFC 7644 `ListResponse` message schema URN.
pub const SCIM_LIST_RESPONSE_SCHEMA: &str = "urn:ietf:params:scim:api:messages:2.0:ListResponse";

/// SCIM 2.0 User resource representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScimUserResource {
    pub id: String,
    pub tenant_id: String,
    pub external_id: Option<String>,
    pub user_name: String,
    pub display_name: String,
    pub primary_email: String,
    pub active: bool,
    pub groups: Vec<String>,
    pub version: u64,
}

impl ScimUserResource {
    /// Renders RFC 7643 `application/scim+json` representation with weak `ETag` metadata.
    #[must_use]
    pub fn to_scim_json(&self) -> String {
        let groups_json: Vec<String> = self
            .groups
            .iter()
            .map(|g| format!("{{\"value\":\"{}\"}}", json_escape(g)))
            .collect();
        let ext_field = self
            .external_id
            .as_ref()
            .map(|e| format!("\"externalId\":\"{}\",", json_escape(e)))
            .unwrap_or_default();

        format!(
            "{{\"schemas\":[\"{schema}\"],\"id\":\"{id}\",{ext}\"userName\":\"{uname}\",\
             \"displayName\":\"{dname}\",\"active\":{active},\
             \"emails\":[{{\"value\":\"{email}\",\"primary\":true}}],\
             \"groups\":[{groups}],\
             \"meta\":{{\"resourceType\":\"User\",\"version\":\"W/\\\"v{ver}\\\"\"}}}}",
            schema = SCIM_CORE_USER_SCHEMA,
            id = json_escape(&self.id),
            ext = ext_field,
            uname = json_escape(&self.user_name),
            dname = json_escape(&self.display_name),
            active = self.active,
            email = json_escape(&self.primary_email),
            groups = groups_json.join(","),
            ver = self.version,
        )
    }
}

/// Supported RFC 7644 §3.4.2.2 SCIM attribute comparison operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScimFilterOp {
    Eq,
    Co,
    Sw,
    Ew,
    Pr,
}

/// Parsed single-clause SCIM 2.0 filter expression (`userName eq "ada@linda.dev"` or `externalId pr`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScimFilterExpr {
    pub attribute: String,
    pub op: ScimFilterOp,
    pub value: Option<String>,
}

impl ScimFilterExpr {
    /// Parses a safe SCIM 2.0 filter clause (`<attr> pr` or `<attr> <eq|co|sw|ew> "<val>"|true|false`).
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let trimmed = raw.trim();
        let Some((attr_raw, rest_raw)) = trimmed.split_once(' ') else {
            return Err(DomainError::validation(
                "scim.invalid_filter",
                format!("Malformed SCIM filter `{trimmed}`"),
            ));
        };
        let attr = attr_raw.trim();
        if attr.is_empty()
            || attr.len() > 64
            || !attr
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
        {
            return Err(DomainError::validation(
                "scim.invalid_attribute",
                format!("Unsupported SCIM filter attribute `{attr}`"),
            ));
        }

        let rest = rest_raw.trim();
        if rest.eq_ignore_ascii_case("pr") {
            return Ok(Self {
                attribute: attr.to_owned(),
                op: ScimFilterOp::Pr,
                value: None,
            });
        }

        let Some((op_raw, val_part)) = rest.split_once(' ') else {
            return Err(DomainError::validation(
                "scim.invalid_filter",
                format!("Missing filter operand in `{trimmed}`"),
            ));
        };
        let op = match op_raw.trim().to_ascii_lowercase().as_str() {
            "eq" => ScimFilterOp::Eq,
            "co" => ScimFilterOp::Co,
            "sw" => ScimFilterOp::Sw,
            "ew" => ScimFilterOp::Ew,
            other => {
                return Err(DomainError::validation(
                    "scim.unsupported_operator",
                    format!("Unsupported SCIM operator `{other}`"),
                ));
            }
        };

        let val_trim = val_part.trim();
        let unquoted = if val_trim.starts_with('"')
            && val_trim.ends_with('"')
            && val_trim.len() >= 2
        {
            &val_trim[1..val_trim.len() - 1]
        } else if val_trim.eq_ignore_ascii_case("true") || val_trim.eq_ignore_ascii_case("false") {
            val_trim
        } else {
            return Err(DomainError::validation(
                "scim.unquoted_literal",
                "SCIM string filter value must be enclosed in double quotes",
            ));
        };

        Ok(Self {
            attribute: attr.to_owned(),
            op,
            value: Some(unquoted.to_owned()),
        })
    }

    /// Evaluates this filter against `user` (case-insensitive per RFC 7644 §3.4.2.2).
    #[must_use]
    pub fn matches(&self, user: &ScimUserResource) -> bool {
        if self.attribute.eq_ignore_ascii_case("active") {
            return match (&self.op, self.value.as_deref()) {
                (ScimFilterOp::Pr, _) => true,
                (ScimFilterOp::Eq, Some(v)) => {
                    (v.eq_ignore_ascii_case("true") && user.active)
                        || (v.eq_ignore_ascii_case("false") && !user.active)
                }
                _ => false,
            };
        }

        let candidate: Option<&str> = match self.attribute.to_ascii_lowercase().as_str() {
            "username" => Some(&user.user_name),
            "displayname" => Some(&user.display_name),
            "externalid" => user.external_id.as_deref(),
            "emails.value" | "email" => Some(&user.primary_email),
            _ => None,
        };

        let Some(field) = candidate else {
            return false;
        };
        if self.op == ScimFilterOp::Pr {
            return !field.is_empty();
        }
        let needle = self.value.as_deref().unwrap_or("").to_ascii_lowercase();
        let hay = field.to_ascii_lowercase();
        match self.op {
            ScimFilterOp::Eq => hay == needle,
            ScimFilterOp::Co => hay.contains(&needle),
            ScimFilterOp::Sw => hay.starts_with(&needle),
            ScimFilterOp::Ew => hay.ends_with(&needle),
            ScimFilterOp::Pr => !hay.is_empty(),
        }
    }
}

/// Clean Architecture port for SCIM 2.0 user lifecycle provisioning.
pub trait ScimProvisioningPort: Send + Sync {
    /// Creates or updates a SCIM user within `tenant_id` (enforcing unique `userName`).
    #[allow(clippy::too_many_arguments)]
    fn provision_user(
        &self,
        tenant_id: &str,
        id: &str,
        external_id: Option<String>,
        user_name: &str,
        display_name: &str,
        primary_email: &str,
        groups: Vec<String>,
    ) -> Result<ScimUserResource, DomainError>;

    /// Marks a user `active = false` (`PATCHOp` / SSO offboarding) incrementing `version`.
    fn set_user_active(
        &self,
        tenant_id: &str,
        id: &str,
        active: bool,
    ) -> Result<ScimUserResource, DomainError>;

    /// Queries SCIM users with optional `filter` and 1-based RFC 7644 pagination (`start_index`, `count`).
    fn list_users_scim_json(
        &self,
        tenant_id: &str,
        filter: Option<&ScimFilterExpr>,
        start_index: usize,
        count: usize,
    ) -> String;
}

type ScimKey = (String, String);

/// Thread-safe in-memory SCIM 2.0 directory adapter.
#[derive(Debug, Default)]
pub struct InMemoryScimDirectory {
    users: RwLock<BTreeMap<ScimKey, ScimUserResource>>,
}

impl ScimProvisioningPort for InMemoryScimDirectory {
    fn provision_user(
        &self,
        tenant_id: &str,
        id: &str,
        external_id: Option<String>,
        user_name: &str,
        display_name: &str,
        primary_email: &str,
        groups: Vec<String>,
    ) -> Result<ScimUserResource, DomainError> {
        let t = tenant_id.trim();
        let uid = id.trim();
        let uname = user_name.trim();
        if t.is_empty() || uid.is_empty() || uname.is_empty() {
            return Err(DomainError::validation(
                "scim.missing_fields",
                "SCIM user requires non-empty `tenant_id`, `id`, and `userName`",
            ));
        }

        let mut guard = self
            .users
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        // Enforce RFC 7643 unique `userName` within tenant:
        let conflict = guard
            .values()
            .any(|u| u.tenant_id == t && u.id != uid && u.user_name.eq_ignore_ascii_case(uname));
        if conflict {
            return Err(DomainError::conflict(
                "scim.uniqueness",
                format!("SCIM `userName` `{uname}` already exists in tenant `{t}`"),
            ));
        }

        let next_ver = guard
            .get(&(t.to_owned(), uid.to_owned()))
            .map_or(1, |prev| prev.version + 1);
        let res = ScimUserResource {
            id: uid.to_owned(),
            tenant_id: t.to_owned(),
            external_id,
            user_name: uname.to_owned(),
            display_name: display_name.trim().to_owned(),
            primary_email: primary_email.trim().to_owned(),
            active: true,
            groups,
            version: next_ver,
        };
        guard.insert((t.to_owned(), uid.to_owned()), res.clone());
        Ok(res)
    }

    fn set_user_active(
        &self,
        tenant_id: &str,
        id: &str,
        active: bool,
    ) -> Result<ScimUserResource, DomainError> {
        let mut guard = self
            .users
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let user = guard
            .get_mut(&(tenant_id.trim().to_owned(), id.trim().to_owned()))
            .ok_or_else(|| {
                DomainError::not_found("scim.user_not_found", format!("SCIM user `{id}` not found"))
            })?;
        user.active = active;
        user.version += 1;
        Ok(user.clone())
    }

    fn list_users_scim_json(
        &self,
        tenant_id: &str,
        filter: Option<&ScimFilterExpr>,
        start_index: usize,
        count: usize,
    ) -> String {
        let guard = self
            .users
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let matched: Vec<&ScimUserResource> = guard
            .values()
            .filter(|u| u.tenant_id == tenant_id.trim())
            .filter(|u| filter.is_none_or(|f| f.matches(u)))
            .collect();

        let total = matched.len();
        let one_based = start_index.max(1);
        let offset = one_based - 1;
        let page: Vec<String> = matched
            .into_iter()
            .skip(offset)
            .take(count.clamp(1, 200))
            .map(ScimUserResource::to_scim_json)
            .collect();

        format!(
            "{{\"schemas\":[\"{schema}\"],\"totalResults\":{total},\
             \"startIndex\":{one_based},\"itemsPerPage\":{ipp},\"Resources\":[{res}]}}",
            schema = SCIM_LIST_RESPONSE_SCHEMA,
            ipp = page.len(),
            res = page.join(","),
        )
    }
}

fn json_escape(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provisions_deactivates_and_filters_scim2_users_with_rfc7644_list_response() {
        let dir = InMemoryScimDirectory::default();
        let ada = dir
            .provision_user(
                "acme",
                "scim-u1",
                Some("entra-oid-001".to_owned()),
                "ada@acme.es",
                "Ada Lovelace",
                "ada@acme.es",
                vec!["engineering".to_owned()],
            )
            .unwrap();
        assert_eq!(ada.version, 1);

        // Duplicate userName in same tenant -> 409 uniqueness conflict:
        assert!(dir
            .provision_user(
                "acme",
                "scim-u2",
                None,
                "ADA@acme.es",
                "Duplicate",
                "ada@acme.es",
                vec![]
            )
            .is_err());

        dir.provision_user(
            "acme",
            "scim-u2",
            None,
            "grace@acme.es",
            "Grace Hopper",
            "grace@acme.es",
            vec!["platform".to_owned()],
        )
        .unwrap();

        let deactivated = dir.set_user_active("acme", "scim-u2", false).unwrap();
        assert!(!deactivated.active);
        assert_eq!(deactivated.version, 2);

        let f_active = ScimFilterExpr::parse("active eq true").unwrap();
        let json = dir.list_users_scim_json("acme", Some(&f_active), 1, 50);
        assert!(json.contains("\"totalResults\":1"), "{json}");
        assert!(json.contains("ada@acme.es"));
        assert!(!json.contains("grace@acme.es"));
    }

    #[test]
    fn parses_scim_eq_sw_co_ew_pr_operators_and_rejects_unquoted_strings() {
        let dir = InMemoryScimDirectory::default();
        let u = dir
            .provision_user(
                "acme",
                "u1",
                Some("ext-99".to_owned()),
                "sergio@caceres.es",
                "Sergio",
                "sergio@caceres.es",
                vec![],
            )
            .unwrap();

        assert!(ScimFilterExpr::parse("userName sw \"sergio@\"")
            .unwrap()
            .matches(&u));
        assert!(ScimFilterExpr::parse("emails.value ew \"caceres.es\"")
            .unwrap()
            .matches(&u));
        assert!(ScimFilterExpr::parse("displayName co \"erg\"")
            .unwrap()
            .matches(&u));
        assert!(ScimFilterExpr::parse("externalId pr").unwrap().matches(&u));
        assert!(ScimFilterExpr::parse("userName eq unquoted").is_err());
    }
}
