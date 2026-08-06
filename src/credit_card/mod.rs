// src/credit_card/mod.rs
//! Credit-card presentation and diagnostics backed by `card_validate`.
//!
//! Credit-card fields use the normal Canvas text editor. Values are stored as
//! digits exactly as entered, while valid values can be presented in grouped
//! form. Blank values are accepted to match the server contract.

use card_validate::{Validate, ValidateError};
use thiserror::Error;

use crate::{FieldSemantic, FieldSemanticDiagnostic, FieldSemanticInputCapacity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CreditCardDisplayMode {
    Digits,
    #[default]
    Grouped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CreditCardField {
    display_mode: CreditCardDisplayMode,
}

impl CreditCardField {
    pub const MAX_DIGITS: usize = 19;
    pub const MAX_GROUPED_LENGTH: usize = Self::MAX_DIGITS + 4;

    pub const fn new() -> Self {
        Self {
            display_mode: CreditCardDisplayMode::Grouped,
        }
    }

    pub fn from_logical_type(value: &str) -> Option<Self> {
        value
            .trim()
            .eq_ignore_ascii_case("credit_card")
            .then_some(Self::new())
    }

    pub const fn display_mode(mut self, display_mode: CreditCardDisplayMode) -> Self {
        self.display_mode = display_mode;
        self
    }

    pub const fn configured_display_mode(self) -> CreditCardDisplayMode {
        self.display_mode
    }

    pub fn validate(self, value: &str) -> Result<(), CreditCardInputError> {
        if value.trim().is_empty() {
            return Ok(());
        }

        Validate::from(value)
            .map(|_| ())
            .map_err(map_validation_error)
    }

    fn formatted_value(self, raw: &str) -> Option<String> {
        if self.display_mode == CreditCardDisplayMode::Digits {
            return None;
        }

        let validated = Validate::from(raw).ok()?;
        let groups: &[usize] = match validated.card_type {
            card_validate::Type::Amex => &[4, 6, 5],
            card_validate::Type::DinersClub => &[4, 6, 4],
            _ => &[4, 4, 4, 4, 3],
        };

        Some(group_digits(raw, groups))
    }
}

impl FieldSemantic for CreditCardField {
    fn display_value(&self, raw: &str) -> String {
        self.formatted_value(raw).unwrap_or_else(|| raw.to_string())
    }

    fn display_position(&self, raw: &str, raw_position: usize) -> usize {
        let Some(display) = self.formatted_value(raw) else {
            return raw_position;
        };
        map_digit_position(raw, &display, raw_position)
    }

    fn preferred_width(&self) -> Option<u16> {
        Some(match self.display_mode {
            CreditCardDisplayMode::Digits => Self::MAX_DIGITS as u16,
            CreditCardDisplayMode::Grouped => Self::MAX_GROUPED_LENGTH as u16,
        })
    }

    fn input_capacity(&self, value: &str) -> Option<FieldSemanticInputCapacity> {
        Some(FieldSemanticInputCapacity::new(
            value.chars().count(),
            Self::MAX_DIGITS,
        ))
    }

    fn diagnostics(&self, raw: &str) -> Vec<FieldSemanticDiagnostic> {
        self.validate(raw)
            .err()
            .map(|error| vec![FieldSemanticDiagnostic::error(error.to_string())])
            .unwrap_or_default()
    }
}

fn map_validation_error(error: ValidateError) -> CreditCardInputError {
    match error {
        ValidateError::InvalidFormat => CreditCardInputError::InvalidFormat,
        ValidateError::InvalidLength => CreditCardInputError::InvalidLength,
        ValidateError::InvalidLuhn => CreditCardInputError::InvalidChecksum,
        ValidateError::UnknownType => CreditCardInputError::UnknownType,
        _ => CreditCardInputError::Invalid,
    }
}

fn group_digits(value: &str, groups: &[usize]) -> String {
    let mut output = String::with_capacity(value.len() + groups.len().saturating_sub(1));
    let mut digits = value.chars();

    for group_size in groups {
        let group: String = digits.by_ref().take(*group_size).collect();
        if group.is_empty() {
            break;
        }
        if !output.is_empty() {
            output.push(' ');
        }
        output.push_str(&group);
    }

    output
}

fn map_digit_position(raw: &str, display: &str, raw_position: usize) -> usize {
    let digits_before_cursor = raw
        .chars()
        .take(raw_position)
        .filter(char::is_ascii_digit)
        .count();

    display
        .chars()
        .enumerate()
        .filter(|(_, character)| character.is_ascii_digit())
        .nth(digits_before_cursor)
        .map(|(position, _)| position)
        .unwrap_or_else(|| display.chars().count())
}

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum CreditCardInputError {
    #[error("credit card number must contain ASCII digits only")]
    InvalidFormat,
    #[error("credit card number has an invalid length")]
    InvalidLength,
    #[error("credit card number has an invalid checksum")]
    InvalidChecksum,
    #[error("credit card type is not recognized")]
    UnknownType,
    #[error("invalid credit card number")]
    Invalid,
}

#[cfg(test)]
mod tests {
    use super::{CreditCardDisplayMode, CreditCardField, CreditCardInputError};
    use crate::FieldSemantic;

    #[test]
    fn logical_credit_card_type_is_mapped() {
        assert_eq!(
            CreditCardField::from_logical_type(" CREDIT_CARD "),
            Some(CreditCardField::new())
        );
        assert_eq!(CreditCardField::from_logical_type("credit"), None);
        assert_eq!(CreditCardField::from_logical_type("text"), None);
    }

    #[test]
    fn validation_matches_the_server_contract() {
        let field = CreditCardField::new();

        assert!(field.validate("").is_ok());
        assert!(field.validate("  ").is_ok());
        assert!(field.validate("4539571147647251").is_ok());
        assert_eq!(
            field.validate("4539 5711 4764 7251"),
            Err(CreditCardInputError::InvalidFormat)
        );
        assert_eq!(
            field.validate("4539571147647252"),
            Err(CreditCardInputError::InvalidChecksum)
        );
        assert_eq!(
            field.validate("1111111111111111"),
            Err(CreditCardInputError::UnknownType)
        );
    }

    #[test]
    fn valid_values_are_projected_without_rewriting_raw_digits() {
        let grouped = CreditCardField::new();
        let digits = grouped.display_mode(CreditCardDisplayMode::Digits);

        assert_eq!(
            grouped.display_value("4539571147647251"),
            "4539 5711 4764 7251"
        );
        assert_eq!(
            grouped.display_value("343380440754432"),
            "3433 804407 54432"
        );
        assert_eq!(digits.display_value("4539571147647251"), "4539571147647251");
        assert_eq!(grouped.display_position("4539571147647251", 4), 5);
        assert!(grouped.normalize_value("4539571147647251", 16).is_none());
        assert_eq!(grouped.preferred_width(), Some(23));
        assert_eq!(digits.preferred_width(), Some(19));
    }

    #[test]
    fn invalid_values_produce_diagnostics_without_display_formatting() {
        let field = CreditCardField::new();

        assert_eq!(field.display_value("4539571147647252"), "4539571147647252");
        assert_eq!(field.diagnostics("4539571147647252").len(), 1);
        assert!(field.diagnostics("4539571147647251").is_empty());
        assert!(field.diagnostics(" ").is_empty());
    }

    #[test]
    fn input_capacity_is_19_characters() {
        let field = CreditCardField::new();
        let full = "1".repeat(CreditCardField::MAX_DIGITS);

        assert!(!field.input_capacity(&full).unwrap().is_exceeded());
        assert!(
            field
                .input_capacity(&format!("{full}1"))
                .unwrap()
                .is_exceeded()
        );
    }
}
