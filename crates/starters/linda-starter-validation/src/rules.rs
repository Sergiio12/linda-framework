/// Contract implemented by values usable with the `required` constraint.
pub trait RequiredValue {
    /// Returns whether the value is present and non-empty.
    fn is_present(&self) -> bool;
}

impl RequiredValue for str {
    fn is_present(&self) -> bool {
        !self.trim().is_empty()
    }
}

impl RequiredValue for String {
    fn is_present(&self) -> bool {
        !self.trim().is_empty()
    }
}

impl RequiredValue for &str {
    fn is_present(&self) -> bool {
        !self.trim().is_empty()
    }
}

impl<T> RequiredValue for Option<T> {
    fn is_present(&self) -> bool {
        self.is_some()
    }
}

impl<T> RequiredValue for Vec<T> {
    fn is_present(&self) -> bool {
        !self.is_empty()
    }
}

impl<T> RequiredValue for [T] {
    fn is_present(&self) -> bool {
        !self.is_empty()
    }
}

impl<T> RequiredValue for &[T] {
    fn is_present(&self) -> bool {
        !self.is_empty()
    }
}

/// Length in Unicode scalar values for strings, item count for sequences.
pub trait LengthValue {
    /// Returns a length when a value is present; `None` skips optional values.
    fn validation_length(&self) -> Option<usize>;
}

impl LengthValue for str {
    fn validation_length(&self) -> Option<usize> {
        Some(self.chars().count())
    }
}

impl LengthValue for String {
    fn validation_length(&self) -> Option<usize> {
        Some(self.chars().count())
    }
}

impl LengthValue for &str {
    fn validation_length(&self) -> Option<usize> {
        Some(self.chars().count())
    }
}

impl<T> LengthValue for Vec<T> {
    fn validation_length(&self) -> Option<usize> {
        Some(self.len())
    }
}

impl<T> LengthValue for [T] {
    fn validation_length(&self) -> Option<usize> {
        Some(self.len())
    }
}

impl<T> LengthValue for &[T] {
    fn validation_length(&self) -> Option<usize> {
        Some(self.len())
    }
}

impl<T> LengthValue for Option<T>
where
    T: LengthValue,
{
    fn validation_length(&self) -> Option<usize> {
        self.as_ref().and_then(|value| value.validation_length())
    }
}

/// Contract implemented by values usable with the `email` constraint.
pub trait EmailValue {
    /// Performs a basic structural check, not full RFC validation or delivery verification.
    fn has_valid_email_shape(&self) -> bool;
}

impl EmailValue for str {
    fn has_valid_email_shape(&self) -> bool {
        email_has_basic_shape(self)
    }
}

impl EmailValue for String {
    fn has_valid_email_shape(&self) -> bool {
        email_has_basic_shape(self)
    }
}

impl EmailValue for &str {
    fn has_valid_email_shape(&self) -> bool {
        email_has_basic_shape(self)
    }
}

impl<T> EmailValue for Option<T>
where
    T: EmailValue,
{
    fn has_valid_email_shape(&self) -> bool {
        self.as_ref()
            .is_none_or(|value| value.has_valid_email_shape())
    }
}

fn email_has_basic_shape(value: &str) -> bool {
    if value.is_empty() || value.trim() != value || value.chars().any(char::is_whitespace) {
        return false;
    }
    let mut sections = value.split('@');
    let Some(local) = sections.next() else {
        return false;
    };
    let Some(domain) = sections.next() else {
        return false;
    };
    if sections.next().is_some() || local.is_empty() || domain.is_empty() {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return false;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
        return false;
    }
    domain
        .split('.')
        .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'))
}

/// Contract implemented by values usable with the `uuid` constraint (canonical 8-4-4-4-12 hex).
pub trait UuidValue {
    /// Returns whether the value is absent or matches canonical `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.
    fn has_valid_uuid_shape(&self) -> bool;
}

impl UuidValue for str {
    fn has_valid_uuid_shape(&self) -> bool {
        uuid_has_canonical_shape(self)
    }
}

impl UuidValue for String {
    fn has_valid_uuid_shape(&self) -> bool {
        uuid_has_canonical_shape(self)
    }
}

impl UuidValue for &str {
    fn has_valid_uuid_shape(&self) -> bool {
        uuid_has_canonical_shape(self)
    }
}

impl<T: UuidValue> UuidValue for Option<T> {
    fn has_valid_uuid_shape(&self) -> bool {
        self.as_ref().is_none_or(UuidValue::has_valid_uuid_shape)
    }
}

fn uuid_has_canonical_shape(value: &str) -> bool {
    if value.len() != 36 {
        return false;
    }
    for (idx, b) in value.bytes().enumerate() {
        if matches!(idx, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Contract implemented by values usable with the `url` constraint (`http://` or `https://`).
pub trait UrlValue {
    /// Returns whether the value is absent or starts with `http://` / `https://` followed by a valid host.
    fn has_valid_url_shape(&self) -> bool;
}

impl UrlValue for str {
    fn has_valid_url_shape(&self) -> bool {
        url_has_http_shape(self)
    }
}

impl UrlValue for String {
    fn has_valid_url_shape(&self) -> bool {
        url_has_http_shape(self)
    }
}

impl UrlValue for &str {
    fn has_valid_url_shape(&self) -> bool {
        url_has_http_shape(self)
    }
}

impl<T: UrlValue> UrlValue for Option<T> {
    fn has_valid_url_shape(&self) -> bool {
        self.as_ref().is_none_or(UrlValue::has_valid_url_shape)
    }
}

fn url_has_http_shape(value: &str) -> bool {
    if value.is_empty()
        || value.trim() != value
        || value.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let Some(rest) = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let (host, port_opt) = if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6_host, remainder)) = after_open.split_once(']') else {
            return false;
        };
        if ipv6_host.is_empty()
            || !ipv6_host.contains(':')
            || !ipv6_host
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return false;
        }
        let port = if remainder.is_empty() {
            None
        } else if let Some(p) = remainder.strip_prefix(':') {
            Some(p)
        } else {
            return false;
        };
        return port.is_none_or(is_valid_http_port);
    } else if let Some((h, p)) = authority.split_once(':') {
        (h, Some(p))
    } else {
        (authority, None)
    };

    if host.is_empty()
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
        || !host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return false;
    }
    port_opt.is_none_or(is_valid_http_port)
}

fn is_valid_http_port(raw: &str) -> bool {
    !raw.is_empty()
        && raw.bytes().all(|b| b.is_ascii_digit())
        && raw.parse::<u16>().ok().is_some_and(|port| port > 0)
}

/// Contract implemented by values usable with the `slug` constraint (`^[a-z0-9]+(-[a-z0-9]+)*$`).
pub trait SlugValue {
    /// Returns whether the value is absent or is a lowercase ASCII kebab-case slug.
    fn has_valid_slug_shape(&self) -> bool;
}

impl SlugValue for str {
    fn has_valid_slug_shape(&self) -> bool {
        slug_has_kebab_shape(self)
    }
}

impl SlugValue for String {
    fn has_valid_slug_shape(&self) -> bool {
        slug_has_kebab_shape(self)
    }
}

impl SlugValue for &str {
    fn has_valid_slug_shape(&self) -> bool {
        slug_has_kebab_shape(self)
    }
}

impl<T: SlugValue> SlugValue for Option<T> {
    fn has_valid_slug_shape(&self) -> bool {
        self.as_ref().is_none_or(SlugValue::has_valid_slug_shape)
    }
}

fn slug_has_kebab_shape(value: &str) -> bool {
    !value.is_empty()
        && value.split('-').all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Trait implemented by types deriving field-level constraints.
pub trait Validate {
    /// Collects every supported constraint violation in field declaration order.
    fn validate(&self) -> crate::ValidationErrors;

    /// Returns whether this value satisfies all derived constraints.
    fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }
}
