// src/phone_number/mod.rs
//! Phone-number presentation and diagnostics backed by `phonenumber`.
//!
//! Phone fields use the normal Canvas text editor. Valid values are projected
//! into the configured display mode. An IDD-prefixed value is canonicalized to
//! E.164 only when `phonenumber` recognizes and validates it.

use phonenumber::{Mode, PhoneNumber, Type, country};
use thiserror::Error;

use crate::{
    FieldSemantic, FieldSemanticDiagnostic, FieldSemanticInputCapacity, FieldVisibility,
    FieldVisibilityContext,
};

pub use phonenumber::country::Id as PhoneNumberCountry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhoneNumberDisplayMode {
    E164,
    #[default]
    International,
    National,
    Rfc3966,
}

impl From<PhoneNumberDisplayMode> for Mode {
    fn from(value: PhoneNumberDisplayMode) -> Self {
        match value {
            PhoneNumberDisplayMode::E164 => Self::E164,
            PhoneNumberDisplayMode::International => Self::International,
            PhoneNumberDisplayMode::National => Self::National,
            PhoneNumberDisplayMode::Rfc3966 => Self::Rfc3966,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PhoneNumberField {
    default_country: Option<country::Id>,
    display_mode: PhoneNumberDisplayMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhoneNumberFieldGroup {
    number: PhoneNumberField,
    extension: PhoneNumberExtensionField,
}

impl PhoneNumberFieldGroup {
    /// Group a phone-number semantic with its separate extension semantic.
    pub const fn new(number: PhoneNumberField) -> Self {
        Self {
            number,
            extension: PhoneNumberExtensionField,
        }
    }

    pub const fn number(&self) -> &PhoneNumberField {
        &self.number
    }

    pub const fn extension(&self) -> &PhoneNumberExtensionField {
        &self.extension
    }

    /// Visibility rule for a separate extension field in a Canvas provider.
    ///
    /// The empty extension is offered after a number has been entered and
    /// while either member of the group has focus. A populated extension
    /// remains visible when focus leaves the group.
    pub fn extension_visibility(
        &self,
        number: &str,
        extension: &str,
        context: FieldVisibilityContext,
        number_field: usize,
        extension_field: usize,
    ) -> FieldVisibility {
        FieldVisibility::when(
            !extension.trim().is_empty()
                || (!number.trim().is_empty()
                    && context.is_any_active(&[number_field, extension_field])),
        )
    }

    pub fn validate_extension(
        &self,
        number: &str,
        extension: &str,
    ) -> Result<(), PhoneNumberExtensionError> {
        if !extension.trim().is_empty() && number.trim().is_empty() {
            return Err(PhoneNumberExtensionError::MissingPhoneNumber);
        }
        self.extension.validate(extension)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PhoneNumberExtensionField;

impl PhoneNumberExtensionField {
    pub const MAX_DIGITS: usize = 20;

    pub fn validate(self, value: &str) -> Result<(), PhoneNumberExtensionError> {
        let extension = value.trim();
        if extension.chars().count() > Self::MAX_DIGITS {
            return Err(PhoneNumberExtensionError::TooLong {
                maximum: Self::MAX_DIGITS,
            });
        }
        if !extension.chars().all(|character| character.is_ascii_digit()) {
            return Err(PhoneNumberExtensionError::DigitsOnly);
        }
        Ok(())
    }
}

impl FieldSemantic for PhoneNumberExtensionField {
    fn preferred_width(&self) -> Option<u16> {
        Some(Self::MAX_DIGITS as u16)
    }

    fn input_capacity(&self, value: &str) -> Option<FieldSemanticInputCapacity> {
        Some(FieldSemanticInputCapacity::new(
            value.trim().chars().count(),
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

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PhoneNumberExtensionError {
    #[error("phone extension requires a phone number")]
    MissingPhoneNumber,
    #[error("phone extension must contain digits only")]
    DigitsOnly,
    #[error("phone extension cannot exceed {maximum} digits")]
    TooLong { maximum: usize },
}

impl PhoneNumberField {
    pub const fn international() -> Self {
        Self {
            default_country: None,
            display_mode: PhoneNumberDisplayMode::International,
        }
    }

    pub const fn with_default_country(default_country: country::Id) -> Self {
        Self {
            default_country: Some(default_country),
            display_mode: PhoneNumberDisplayMode::International,
        }
    }

    pub fn from_logical_type(
        value: &str,
        default_country: Option<country::Id>,
    ) -> Option<Self> {
        value.trim().eq_ignore_ascii_case("phone").then_some(Self {
            default_country,
            display_mode: PhoneNumberDisplayMode::International,
        })
    }

    pub const fn display_mode(mut self, display_mode: PhoneNumberDisplayMode) -> Self {
        self.display_mode = display_mode;
        self
    }

    pub const fn default_country(self) -> Option<country::Id> {
        self.default_country
    }

    pub const fn configured_display_mode(self) -> PhoneNumberDisplayMode {
        self.display_mode
    }

    pub fn validate(self, value: &str) -> Result<(), PhoneNumberInputError> {
        if value.trim().is_empty() {
            return Ok(());
        }

        let number = self.parse(value).map_err(|error| {
            if value.chars().filter(char::is_ascii_digit).count() < 3 {
                PhoneNumberInputError::Incomplete
            } else {
                PhoneNumberInputError::Invalid(error.to_string())
            }
        })?;

        if phonenumber::is_valid(&number) {
            Ok(())
        } else {
            Err(invalid_number_error(&number))
        }
    }

    fn parse(self, value: &str) -> Result<PhoneNumber, phonenumber::ParseError> {
        phonenumber::parse(self.default_country, value)
    }

    fn formatted_value(self, raw: &str) -> Option<String> {
        let number = self.parse(raw).ok()?;
        if number.code().source() == country::Source::Number {
            return None;
        }
        phonenumber::is_valid(&number).then(|| {
            phonenumber::format(&number)
                .mode(self.display_mode.into())
                .to_string()
        })
    }
}

impl FieldSemantic for PhoneNumberField {
    fn normalize_value(&self, raw: &str, raw_position: usize) -> Option<(String, usize)> {
        let number = self.parse(raw).ok()?;
        if number.code().source() == country::Source::Number || !phonenumber::is_valid(&number) {
            return None;
        }

        let normalized = phonenumber::format(&number)
            .mode(self.display_mode.into())
            .to_string();
        if normalized == raw {
            return None;
        }
        let normalized_position = map_dialable_position(raw, &normalized, raw_position);
        Some((normalized, normalized_position))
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

        map_dialable_position(raw, &display, raw_position)
    }

    fn preferred_width(&self) -> Option<u16> {
        Some(28)
    }

    fn diagnostics(&self, raw: &str) -> Vec<FieldSemanticDiagnostic> {
        self.validate(raw)
            .err()
            .map(|error| vec![FieldSemanticDiagnostic::error(error.to_string())])
            .unwrap_or_default()
    }
}

fn invalid_number_error(number: &PhoneNumber) -> PhoneNumberInputError {
    let country = number
        .country()
        .id()
        .map(|id| id.as_ref().to_string())
        .unwrap_or_else(|| format!("+{}", number.country().code()));
    let national_length = number.national().to_string().len() as u16;

    if let Some(metadata) = number.metadata(&phonenumber::metadata::DATABASE) {
        let lengths = metadata
            .descriptors()
            .get(Type::Unknown)
            .map(|descriptor| descriptor.possible_length())
            .unwrap_or_default();
        if let Some(minimum) = lengths.first().filter(|minimum| national_length < **minimum) {
            return PhoneNumberInputError::TooShort {
                country,
                minimum: *minimum,
            };
        }
        if let Some(maximum) = lengths.last().filter(|maximum| national_length > **maximum) {
            return PhoneNumberInputError::TooLong {
                country,
                maximum: *maximum,
            };
        }
        if !lengths.is_empty() && !lengths.contains(&national_length) {
            return PhoneNumberInputError::InvalidLength { country };
        }
    }

    PhoneNumberInputError::NotValid { country }
}

fn map_dialable_position(raw: &str, display: &str, raw_position: usize) -> usize {
    let raw_dialable = raw
        .chars()
        .enumerate()
        .filter_map(|(position, character)| dialable_value(character).map(|value| (position, value)))
        .collect::<Vec<_>>();
    let display_dialable = display
        .chars()
        .enumerate()
        .filter_map(|(position, character)| dialable_value(character).map(|value| (position, value)))
        .collect::<Vec<_>>();
    let mut mappings = vec![None; raw_dialable.len()];
    let mut display_end = display_dialable.len();

    for raw_index in (0..raw_dialable.len()).rev() {
        let value = raw_dialable[raw_index].1;
        if let Some(display_index) = (0..display_end)
            .rev()
            .find(|display_index| display_dialable[*display_index].1 == value)
        {
            mappings[raw_index] = Some(display_dialable[display_index].0);
            display_end = display_index;
        }
    }

    if let Some(display_position) = raw_dialable
        .iter()
        .zip(&mappings)
        .find_map(|(&(raw_character_position, _), &display_position)| {
            (raw_character_position >= raw_position)
                .then_some(display_position)
                .flatten()
        })
    {
        return display_position;
    }

    mappings
        .iter()
        .rev()
        .flatten()
        .next()
        .map(|position| position + 1)
        .unwrap_or(raw_position)
        .min(display.chars().count())
}

fn dialable_value(character: char) -> Option<char> {
    match character.to_ascii_uppercase() {
        character @ ('0'..='9' | '+') => Some(character),
        'A'..='C' => Some('2'),
        'D'..='F' => Some('3'),
        'G'..='I' => Some('4'),
        'J'..='L' => Some('5'),
        'M'..='O' => Some('6'),
        'P'..='S' => Some('7'),
        'T'..='V' => Some('8'),
        'W'..='Z' => Some('9'),
        _ => None,
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PhoneNumberInputError {
    #[error("phone number is incomplete")]
    Incomplete,
    #[error("invalid phone number: {0}")]
    Invalid(String),
    #[error("phone number is too short for {country} (minimum {minimum} digits)")]
    TooShort { country: String, minimum: u16 },
    #[error("phone number is too long for {country} (maximum {maximum} digits)")]
    TooLong { country: String, maximum: u16 },
    #[error("phone number has an invalid length for {country}")]
    InvalidLength { country: String },
    #[error("phone number is not valid for {country}")]
    NotValid { country: String },
}

#[cfg(test)]
mod tests {
    use super::{
        PhoneNumberCountry, PhoneNumberDisplayMode, PhoneNumberExtensionError, PhoneNumberField,
        PhoneNumberFieldGroup, PhoneNumberInputError,
    };
    use crate::{
        DataProvider, FieldSemantic, FieldVisibility, FieldVisibilityContext,
        canvas::modes::AppMode, editor::EditorCore,
    };

    struct PhoneProvider {
        value: String,
        semantic: PhoneNumberField,
    }

    impl DataProvider for PhoneProvider {
        fn field_count(&self) -> usize {
            1
        }

        fn field_name(&self, _index: usize) -> &str {
            "phone"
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
    fn logical_phone_type_is_mapped() {
        let field = PhoneNumberField::from_logical_type(" PHONE ", Some(PhoneNumberCountry::SK))
            .expect("phone should be recognized");
        assert_eq!(field.default_country(), Some(PhoneNumberCountry::SK));
        assert_eq!(PhoneNumberField::from_logical_type("text", None), None);
    }

    #[test]
    fn international_and_national_input_are_validated() {
        assert!(PhoneNumberField::international().validate("+421 905 123 456").is_ok());
        assert!(
            PhoneNumberField::with_default_country(PhoneNumberCountry::SK)
                .validate("0905 123 456")
                .is_ok()
        );
        assert!(matches!(
            PhoneNumberField::international().validate("+42"),
            Err(PhoneNumberInputError::Incomplete)
        ));
        assert!(PhoneNumberField::international().validate("0905 123 456").is_err());
    }

    #[test]
    fn valid_values_use_the_configured_display_mode() {
        let international = PhoneNumberField::with_default_country(PhoneNumberCountry::SK);
        assert_eq!(international.display_value("0905123456"), "+421 905 123 456");

        let national = international.display_mode(PhoneNumberDisplayMode::National);
        assert_eq!(national.display_value("+421905123456"), "0905 123 456");

        let e164 = international.display_mode(PhoneNumberDisplayMode::E164);
        assert_eq!(e164.display_value("0905 123 456"), "+421905123456");
    }

    #[test]
    fn invalid_values_are_not_rewritten() {
        let field = PhoneNumberField::with_default_country(PhoneNumberCountry::SK);
        assert_eq!(field.display_value("0905"), "0905");
        assert_eq!(field.display_value("not a phone"), "not a phone");
    }

    #[test]
    fn cursor_mapping_tracks_digits_when_prefixes_change() {
        let international = PhoneNumberField::with_default_country(PhoneNumberCountry::SK);
        assert_eq!(international.display_position("0905123456", 0), 5);
        assert_eq!(international.display_position("0905123456", 1), 5);
        assert_eq!(international.display_position("0905123456", 4), 9);
        assert_eq!(international.display_position("0905123456", 10), 16);

        let national = international.display_mode(PhoneNumberDisplayMode::National);
        assert_eq!(national.display_position("+421905123456", 0), 1);
        assert_eq!(national.display_position("+421905123456", 4), 1);
        assert_eq!(national.display_position("+421905123456", 7), 5);
    }

    #[test]
    fn international_dialing_prefix_is_replaced_in_the_real_value() {
        let field = PhoneNumberField::with_default_country(PhoneNumberCountry::SK);
        assert_eq!(
            field.normalize_value("00420 601 123 456", 17),
            Some(("+420 601 123 456".to_string(), 16))
        );
        assert_eq!(field.normalize_value("00420", 5), None);
        assert_eq!(field.normalize_value("+420 601 123 456", 16), None);
        assert_eq!(
            field.normalize_value("0905 123 456", 4),
            Some(("+421 905 123 456".to_string(), 9))
        );
    }

    #[test]
    fn normalized_phone_is_edited_as_its_real_string() {
        let mut editor = EditorCore::new(PhoneProvider {
            value: String::new(),
            semantic: PhoneNumberField::with_default_country(PhoneNumberCountry::SK),
        });
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor.insert_text("00421 905 123 456").unwrap();

        assert_eq!(editor.current_text(), "+421 905 123 456");
        assert_eq!(editor.current_display_text(), "+421 905 123 456");
        assert_eq!(editor.cursor_position(), 16);

        for _ in 0..16 {
            editor.move_left().unwrap();
        }
        assert_eq!(editor.cursor_position(), 0);
        assert_eq!(editor.current_text().chars().next(), Some('+'));

        editor.delete_forward().unwrap();
        assert_eq!(editor.current_text(), "421 905 123 456");
        assert_eq!(editor.current_display_text(), "421 905 123 456");
    }

    #[test]
    fn country_code_without_plus_does_not_render_a_synthetic_plus() {
        let field = PhoneNumberField::with_default_country(PhoneNumberCountry::SK);
        assert_eq!(
            field.display_value("421 905 123 456"),
            "421 905 123 456"
        );
        assert_eq!(field.display_position("421 905 123 456", 0), 0);
    }

    #[test]
    fn extension_appears_only_when_the_group_contains_input() {
        let group = PhoneNumberFieldGroup::new(PhoneNumberField::with_default_country(
            PhoneNumberCountry::SK,
        ));

        assert_eq!(
            group.extension_visibility(
                "",
                "",
                FieldVisibilityContext::new(Some(3)),
                3,
                4,
            ),
            FieldVisibility::Hidden
        );
        assert_eq!(
            group.extension_visibility(
                "0905",
                "",
                FieldVisibilityContext::new(Some(3)),
                3,
                4,
            ),
            FieldVisibility::Visible
        );
        assert_eq!(
            group.extension_visibility(
                "0905",
                "",
                FieldVisibilityContext::new(Some(5)),
                3,
                4,
            ),
            FieldVisibility::Hidden
        );
        assert_eq!(
            group.extension_visibility(
                "",
                "204",
                FieldVisibilityContext::new(Some(5)),
                3,
                4,
            ),
            FieldVisibility::Visible
        );
    }

    #[test]
    fn extension_capacity_is_20_characters() {
        let field = super::PhoneNumberExtensionField;
        let full = "1".repeat(super::PhoneNumberExtensionField::MAX_DIGITS);

        assert!(!field.input_capacity(&full).unwrap().is_exceeded());
        assert!(field.input_capacity(&format!("{full}1")).unwrap().is_exceeded());
        assert_eq!(field.preferred_width(), Some(20));
    }

    #[test]
    fn extension_is_validated_without_losing_leading_zeros() {
        let group = PhoneNumberFieldGroup::new(PhoneNumberField::international());
        assert!(group.validate_extension("+421911111111", "00204").is_ok());
        assert_eq!(
            group.validate_extension("", "204"),
            Err(PhoneNumberExtensionError::MissingPhoneNumber)
        );
        assert_eq!(
            group.validate_extension("+421911111111", "20A"),
            Err(PhoneNumberExtensionError::DigitsOnly)
        );
    }
}
