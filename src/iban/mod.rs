// src/iban/mod.rs
//! IBAN presentation and diagnostics backed by `iban_validate`.
//!
//! IBAN fields use the normal Canvas text editor. Valid input is normalized to
//! uppercase electronic form while its presentation can use electronic or
//! grouped paper formatting.

use iban::{Iban, IbanLike, ParseBaseIbanError, ParseIbanError};
use thiserror::Error;

use crate::{FieldSemantic, FieldSemanticDiagnostic, FieldSemanticInputCapacity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IbanDisplayMode {
    Electronic,
    #[default]
    Paper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IbanField {
    display_mode: IbanDisplayMode,
}

impl IbanField {
    pub const MAX_ELECTRONIC_LENGTH: usize = 34;
    pub const MAX_PAPER_LENGTH: usize =
        Self::MAX_ELECTRONIC_LENGTH + (Self::MAX_ELECTRONIC_LENGTH - 1) / 4;
    pub const MIN_ELECTRONIC_LENGTH: usize = 15;

    pub const fn new() -> Self {
        Self {
            display_mode: IbanDisplayMode::Paper,
        }
    }

    pub fn from_logical_type(value: &str) -> Option<Self> {
        value.trim().eq_ignore_ascii_case("iban").then_some(Self::new())
    }

    pub const fn display_mode(mut self, display_mode: IbanDisplayMode) -> Self {
        self.display_mode = display_mode;
        self
    }

    pub const fn configured_display_mode(self) -> IbanDisplayMode {
        self.display_mode
    }

    pub fn validate(self, value: &str) -> Result<(), IbanInputError> {
        if value.trim().is_empty() {
            return Ok(());
        }

        if !value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character.is_whitespace())
        {
            return Err(IbanInputError::InvalidCharacters);
        }

        let compact = compact_value(value);
        if compact.len() < Self::MIN_ELECTRONIC_LENGTH {
            return Err(IbanInputError::Incomplete);
        }
        if compact.len() > Self::MAX_ELECTRONIC_LENGTH {
            return Err(IbanInputError::TooLong {
                maximum: Self::MAX_ELECTRONIC_LENGTH,
            });
        }

        compact
            .parse::<Iban>()
            .map(|_| ())
            .map_err(map_parse_error)
    }

    fn parse(self, value: &str) -> Result<Iban, ParseIbanError> {
        compact_value(value).parse::<Iban>()
    }

    fn formatted_value(self, raw: &str) -> Option<String> {
        let iban = self.parse(raw).ok()?;
        Some(match self.display_mode {
            IbanDisplayMode::Electronic => iban.electronic_str().to_string(),
            IbanDisplayMode::Paper => iban.to_string(),
        })
    }
}

impl FieldSemantic for IbanField {
    fn normalize_value(&self, raw: &str, raw_position: usize) -> Option<(String, usize)> {
        let iban = self.parse(raw).ok()?;
        let normalized = iban.electronic_str().to_string();
        if normalized == raw {
            return None;
        }

        Some((
            normalized.clone(),
            map_alphanumeric_position(raw, &normalized, raw_position),
        ))
    }

    fn display_value(&self, raw: &str) -> String {
        self.formatted_value(raw).unwrap_or_else(|| raw.to_string())
    }

    fn display_position(&self, raw: &str, raw_position: usize) -> usize {
        let Some(display) = self.formatted_value(raw) else {
            return raw_position;
        };
        if display == raw {
            return raw_position;
        }

        map_alphanumeric_position(raw, &display, raw_position)
    }

    fn preferred_width(&self) -> Option<u16> {
        Some(match self.display_mode {
            IbanDisplayMode::Electronic => Self::MAX_ELECTRONIC_LENGTH as u16,
            IbanDisplayMode::Paper => Self::MAX_PAPER_LENGTH as u16,
        })
    }

    fn input_capacity(&self, value: &str) -> Option<FieldSemanticInputCapacity> {
        Some(FieldSemanticInputCapacity::new(
            value
                .chars()
                .filter(|character| !character.is_whitespace())
                .count(),
            Self::MAX_ELECTRONIC_LENGTH,
        ))
    }

    fn diagnostics(&self, raw: &str) -> Vec<FieldSemanticDiagnostic> {
        self.validate(raw)
            .err()
            .map(|error| vec![FieldSemanticDiagnostic::error(error.to_string())])
            .unwrap_or_default()
    }
}

fn compact_value(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_whitespace())
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

fn map_parse_error(error: ParseIbanError) -> IbanInputError {
    match error {
        ParseIbanError::InvalidBaseIban {
            source: ParseBaseIbanError::InvalidChecksum,
        } => IbanInputError::InvalidChecksum,
        ParseIbanError::InvalidBaseIban {
            source: ParseBaseIbanError::InvalidFormat,
        } => IbanInputError::InvalidFormat,
        ParseIbanError::InvalidBban(iban) => IbanInputError::InvalidBban {
            country: iban.country_code().to_string(),
        },
        ParseIbanError::UnknownCountry(iban) => IbanInputError::UnknownCountry {
            country: iban.country_code().to_string(),
        },
    }
}

fn map_alphanumeric_position(raw: &str, display: &str, raw_position: usize) -> usize {
    let before_cursor = raw
        .chars()
        .take(raw_position)
        .filter(|character| character.is_ascii_alphanumeric())
        .count();

    display
        .chars()
        .enumerate()
        .filter(|(_, character)| character.is_ascii_alphanumeric())
        .nth(before_cursor)
        .map(|(position, _)| position)
        .unwrap_or_else(|| display.chars().count())
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum IbanInputError {
    #[error("IBAN is incomplete")]
    Incomplete,
    #[error("IBAN must contain ASCII letters, digits, and whitespace only")]
    InvalidCharacters,
    #[error("IBAN cannot exceed {maximum} characters excluding whitespace")]
    TooLong { maximum: usize },
    #[error("IBAN has an invalid format")]
    InvalidFormat,
    #[error("IBAN has an invalid checksum")]
    InvalidChecksum,
    #[error("IBAN has an invalid BBAN for {country}")]
    InvalidBban { country: String },
    #[error("IBAN country code {country} is not recognized")]
    UnknownCountry { country: String },
}

#[cfg(test)]
mod tests {
    use super::{IbanDisplayMode, IbanField, IbanInputError};
    use crate::{DataProvider, FieldSemantic, canvas::modes::AppMode, editor::EditorCore};

    struct IbanProvider {
        value: String,
        semantic: IbanField,
    }

    impl DataProvider for IbanProvider {
        fn field_count(&self) -> usize {
            1
        }

        fn field_name(&self, _index: usize) -> &str {
            "iban"
        }

        fn field_value(&self, _index: usize) -> &str {
            &self.value
        }

        fn set_field_value(&mut self, _index: usize, value: String) {
            self.value = value;
        }

        fn field_semantic(&self, _index: usize) -> Option<&dyn FieldSemantic> {
            Some(&self.semantic)
        }
    }

    #[test]
    fn logical_iban_type_is_mapped() {
        assert_eq!(IbanField::from_logical_type(" IBAN "), Some(IbanField::new()));
        assert_eq!(IbanField::from_logical_type("text"), None);
    }

    #[test]
    fn validates_server_compatible_input() {
        let field = IbanField::new();
        assert!(field.validate("SK31 1200 0000 1987 4263 7541").is_ok());
        assert!(field.validate(" sk31\t1200 0000198742637541 ").is_ok());
        assert_eq!(field.validate("SK31"), Err(IbanInputError::Incomplete));
        assert_eq!(
            field.validate("SK0012000000198742637541"),
            Err(IbanInputError::InvalidChecksum)
        );
        assert_eq!(
            field.validate("SK31-1200-0000-1987-4263-7541"),
            Err(IbanInputError::InvalidCharacters)
        );
    }

    #[test]
    fn valid_values_are_normalized_and_projected() {
        let paper = IbanField::new();
        let electronic = paper.display_mode(IbanDisplayMode::Electronic);
        let raw = "sk31 1200 0000 1987 4263 7541";

        assert_eq!(
            paper.normalize_value(raw, raw.chars().count()),
            Some(("SK3112000000198742637541".to_string(), 24))
        );
        assert_eq!(
            paper.display_value("SK3112000000198742637541"),
            "SK31 1200 0000 1987 4263 7541"
        );
        assert_eq!(
            electronic.display_value("SK31 1200 0000 1987 4263 7541"),
            "SK3112000000198742637541"
        );
        assert_eq!(
            paper.display_position("SK3112000000198742637541", 4),
            5
        );
        assert_eq!(paper.preferred_width(), Some(IbanField::MAX_PAPER_LENGTH as u16));
        assert_eq!(
            electronic.preferred_width(),
            Some(IbanField::MAX_ELECTRONIC_LENGTH as u16)
        );
    }

    #[test]
    fn editor_normalizes_a_valid_iban_without_rejecting_invalid_input() {
        let mut editor = EditorCore::new(IbanProvider {
            value: String::new(),
            semantic: IbanField::new(),
        });
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor
            .insert_text("sk31 1200 0000 1987 4263 7541")
            .unwrap();

        assert_eq!(
            editor.current_text(),
            "SK3112000000198742637541"
        );
        assert_eq!(
            editor.current_display_text(),
            "SK31 1200 0000 1987 4263 7541"
        );
        assert_eq!(editor.cursor_position(), 24);
    }

    #[cfg(feature = "validation")]
    #[test]
    fn editor_rejects_more_than_34_non_whitespace_characters() {
        let mut editor = EditorCore::new(IbanProvider {
            value: "A".repeat(IbanField::MAX_ELECTRONIC_LENGTH),
            semantic: IbanField::new(),
        });
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor.insert_text(" B").unwrap();

        assert_eq!(
            editor.current_text(),
            format!(
                " B{}X",
                "A".repeat(IbanField::MAX_ELECTRONIC_LENGTH - 2)
            )
        );
    }
}
