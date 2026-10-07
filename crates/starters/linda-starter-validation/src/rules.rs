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

impl<T> LengthValue for Option<T>
where
    T: LengthValue,
{
    fn validation_length(&self) -> Option<usize> {
        self.as_ref()
            .and_then(|value| value.validation_length())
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
            .map_or(true, |value| value.has_valid_email_shape())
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
    domain.split('.').all(|label| {
        !label.is_empty() && !label.starts_with('-') && !label.ends_with('-')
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
