// src/email_address/mod.rs
//! Email-address diagnostics backed by `email_address`.
//!
//! Email-address fields use the normal Canvas text editor. Values are kept
//! exactly as entered and validated with the same rules used by the server.

use email_address::EmailAddress;
use thiserror::Error;

use crate::{FieldSemantic, FieldSemanticDiagnostic};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EmailAddressField;

impl EmailAddressField {
    pub const fn new() -> Self {
        Self
    }

    pub fn from_logical_type(value: &str) -> Option<Self> {
        value
            .trim()
            .eq_ignore_ascii_case("email_address")
            .then_some(Self)
    }

    pub fn validate(self, value: &str) -> Result<(), EmailAddressInputError> {
        if value.trim().is_empty() || EmailAddress::is_valid(value) {
            Ok(())
        } else {
            Err(EmailAddressInputError::Invalid)
        }
    }
}

impl FieldSemantic for EmailAddressField {
    fn preferred_width(&self) -> Option<u16> {
        Some(48)
    }

    fn diagnostics(&self, raw: &str) -> Vec<FieldSemanticDiagnostic> {
        self.validate(raw)
            .err()
            .map(|error| vec![FieldSemanticDiagnostic::error(error.to_string())])
            .unwrap_or_default()
    }
}

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum EmailAddressInputError {
    #[error("invalid email address")]
    Invalid,
}

#[cfg(test)]
mod tests {
    use super::{EmailAddressField, EmailAddressInputError};
    use crate::FieldSemantic;

    #[test]
    fn logical_email_address_type_is_mapped() {
        assert_eq!(
            EmailAddressField::from_logical_type(" EMAIL_ADDRESS "),
            Some(EmailAddressField::new())
        );
        assert_eq!(EmailAddressField::from_logical_type("email"), None);
        assert_eq!(EmailAddressField::from_logical_type("text"), None);
    }

    #[test]
    fn validation_matches_the_server_contract() {
        let field = EmailAddressField::new();

        assert!(field.validate("").is_ok());
        assert!(field.validate("  ").is_ok());
        assert!(field.validate("user.name+tag@example.com").is_ok());
        assert!(field.validate("čšěř@example.com").is_ok());
        assert_eq!(
            field.validate("not-an-email-address"),
            Err(EmailAddressInputError::Invalid)
        );
        assert_eq!(
            field.validate(" user@example.com "),
            Err(EmailAddressInputError::Invalid)
        );
    }

    #[test]
    fn invalid_values_produce_diagnostics_without_being_rewritten() {
        let field = EmailAddressField::new();

        assert_eq!(field.display_value("User@Example.COM"), "User@Example.COM");
        assert_eq!(field.diagnostics("not-an-email").len(), 1);
        assert!(field.diagnostics("user@example.com").is_empty());
        assert!(field.diagnostics(" ").is_empty());
    }
}
