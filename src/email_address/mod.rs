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
        if value.trim().is_empty() || is_valid_email_address(value) {
            Ok(())
        } else {
            Err(EmailAddressInputError::Invalid)
        }
    }
}

/// Whether `value` is one bare email address in which every character can be
/// seen. `email_address` takes every non-ASCII character, so without this an
/// address could hide one and look exactly like another. The Kompress server
/// has the same check in `src/column_types/email_address.rs`.
fn is_valid_email_address(value: &str) -> bool {
    !value.chars().any(is_blank_or_invisible) && EmailAddress::is_valid(value)
}

/// Characters that take part in an address without being seen in it: blanks,
/// control and bidi characters, and everything Unicode lets a font leave out.
fn is_blank_or_invisible(character: char) -> bool {
    character.is_whitespace()
        || character.is_control()
        || matches!(
            character,
            '\u{AD}'
                | '\u{34F}'
                | '\u{61C}'
                | '\u{115F}'..='\u{1160}'
                | '\u{17B4}'..='\u{17B5}'
                | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FEFF}'
                | '\u{FFA0}'
                | '\u{FFF0}'..='\u{FFFB}'
                | '\u{1BCA0}'..='\u{1BCA3}'
                | '\u{1D173}'..='\u{1D17A}'
                | '\u{E0000}'..='\u{E0FFF}'
        )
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

    fn is_valid(value: &str) -> bool {
        EmailAddressField::new().validate(value).is_ok()
    }

    #[test]
    fn rejects_blank_and_invisible_characters_anywhere() {
        for character in [
            ' ', '\t', '\n', '\0', '\u{7F}', '\u{85}', '\u{A0}', '\u{AD}', '\u{34F}', '\u{61C}',
            '\u{200B}', '\u{200C}', '\u{200D}', '\u{200E}', '\u{200F}', '\u{2028}', '\u{202A}',
            '\u{202E}', '\u{2060}', '\u{2066}', '\u{2069}', '\u{2800}', '\u{3000}', '\u{3164}',
            '\u{FE0F}', '\u{FEFF}', '\u{E0041}',
        ] {
            for address in [
                format!("{character}admin@firma.sk"),
                format!("ad{character}min@firma.sk"),
                format!("admin@fir{character}ma.sk"),
                format!("admin@firma.sk{character}"),
            ] {
                assert!(!is_valid(&address), "{address:?}");
            }
        }
    }

    #[test]
    fn rejects_an_address_that_is_not_bare() {
        assert!(!is_valid("Admin <admin@firma.sk>"));
        assert!(!is_valid("\"first last\"@firma.sk"));
    }

    #[test]
    fn accepts_visible_international_characters() {
        for address in [
            "čšěř@example.com",
            "c\u{30C}islo@firma.sk",
            "info@účtovníctvo.sk",
            "用户@例子.公司",
            "😀@firma.sk",
            "\"first.last\"@firma.sk",
        ] {
            assert!(is_valid(address), "{address:?}");
        }
    }

    #[test]
    fn checks_host_names_and_ip_addresses() {
        for address in ["user@localhost", "user@[127.0.0.1]", "user@[IPv6:::1]"] {
            assert!(is_valid(address), "{address:?}");
        }
        for address in ["user@my_host.sk", "user@[127.0.0.256]", "user@[firma.sk]"] {
            assert!(!is_valid(address), "{address:?}");
        }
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
