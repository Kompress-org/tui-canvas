//! Temporal display masks and diagnostics backed by Jiff.
//!
//! Jiff fields use the normal Canvas text editor. Input is stored exactly as
//! typed; temporal parsing only contributes validation diagnostics.

use jiff::{Zoned, civil};
use thiserror::Error;

#[cfg(feature = "validation")]
use crate::DisplayMask;
use crate::{FieldSemantic, FieldSemanticDiagnostic, FieldSemanticInputCapacity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JiffFieldType {
    Date,
    Time { precision: u8 },
    RawDateTime { precision: u8 },
    UserDateTime { precision: u8 },
    Instant { precision: u8 },
}

impl JiffFieldType {
    pub const MAX_PRECISION: u8 = 6;

    pub fn from_logical_type(value: &str) -> Option<Self> {
        Self::parse_logical_type(value, false)
    }

    pub fn from_logical_type_with_authenticated_user_timezone(value: &str) -> Option<Self> {
        Self::parse_logical_type(value, true)
    }

    fn parse_logical_type(value: &str, allow_instant: bool) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase();
        let (kind, precision) = parse_kind_and_precision(&normalized)?;
        match kind {
            "date" if precision.is_none() => Some(Self::Date),
            "time" => Some(Self::Time {
                precision: precision.unwrap_or(0),
            }),
            "raw_datetime" => Some(Self::RawDateTime {
                precision: precision.unwrap_or(0),
            }),
            "user_datetime" => Some(Self::UserDateTime {
                precision: precision.unwrap_or(0),
            }),
            "instant" if allow_instant => Some(Self::Instant {
                precision: precision.unwrap_or(0),
            }),
            "duration" | "period" => None,
            _ => None,
        }
    }

    pub fn is_automatic_logical_type(value: &str) -> bool {
        Self::from_logical_type(value).is_some()
    }

    pub fn is_automatic_logical_type_with_authenticated_user_timezone(value: &str) -> bool {
        Self::from_logical_type_with_authenticated_user_timezone(value).is_some()
    }

    pub fn precision(self) -> u8 {
        match self {
            Self::Date => 0,
            Self::Time { precision }
            | Self::RawDateTime { precision }
            | Self::UserDateTime { precision }
            | Self::Instant { precision } => precision,
        }
    }

    pub fn requires_authenticated_user_timezone(self) -> bool {
        matches!(self, Self::Instant { .. })
    }

    #[cfg(feature = "validation")]
    fn mask(self) -> DisplayMask {
        DisplayMask::new(self.pattern(), '#').with_template('_')
    }

    pub(crate) fn display_width(self) -> u16 {
        self.pattern().chars().count().min(usize::from(u16::MAX)) as u16
    }

    pub(crate) fn display_value(self, value: &str) -> String {
        if contains_temporal_separator(value) {
            return value.to_string();
        }

        let mut raw = value.chars();
        let mut output = String::new();
        for pattern_char in self.pattern().chars() {
            if pattern_char == '#' {
                output.push(raw.next().unwrap_or('_'));
            } else {
                output.push(pattern_char);
            }
        }
        output.extend(raw);
        output
    }

    pub(crate) fn display_position(self, value: &str, raw_position: usize) -> usize {
        if contains_temporal_separator(value) {
            raw_position
        } else {
            let mut inputs_seen = 0;
            for (display_position, pattern_char) in self.pattern().chars().enumerate() {
                if pattern_char == '#' {
                    if inputs_seen == raw_position {
                        return display_position;
                    }
                    inputs_seen += 1;
                }
            }
            self.pattern().chars().count() + raw_position.saturating_sub(inputs_seen)
        }
    }

    pub(crate) fn validate(self, value: &str) -> Result<(), JiffInputError> {
        if value.is_empty() {
            return Ok(());
        }

        if self.parse(value).is_ok() {
            return Ok(());
        }

        if !contains_temporal_separator(value) && value.chars().count() < self.input_width() {
            return Err(JiffInputError::Incomplete {
                expected: self.expected(),
            });
        }

        let candidate = if contains_temporal_separator(value) {
            value.to_string()
        } else {
            self.display_value(value)
        };
        self.parse(&candidate)
            .map_err(|error| JiffInputError::Invalid(error.to_string()))
    }

    fn parse(self, value: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        match self {
            Self::Date => {
                value.parse::<civil::Date>()?;
            }
            Self::Time { .. } => {
                value.parse::<civil::Time>()?;
            }
            Self::RawDateTime { .. } => {
                parse_civil_datetime(value)?;
            }
            Self::UserDateTime { .. } | Self::Instant { .. } => {
                if value.parse::<Zoned>().is_err() {
                    parse_civil_datetime(value)?;
                }
            }
        }
        Ok(())
    }

    fn pattern(self) -> String {
        let fraction = match self.precision() {
            0 => String::new(),
            precision => format!(".{}", "#".repeat(usize::from(precision))),
        };
        match self {
            Self::Date => "####-##-##".to_string(),
            Self::Time { .. } => format!("##:##:##{fraction}"),
            Self::RawDateTime { .. }
            | Self::UserDateTime { .. }
            | Self::Instant { .. } => format!("####-##-## ##:##:##{fraction}"),
        }
    }

    fn input_width(self) -> usize {
        match self {
            Self::Date => 8,
            Self::Time { precision } => 6 + usize::from(precision),
            Self::RawDateTime { precision }
            | Self::UserDateTime { precision }
            | Self::Instant { precision } => 14 + usize::from(precision),
        }
    }

    fn expected(self) -> &'static str {
        match self {
            Self::Date => "YYYY-MM-DD",
            Self::Time { .. } => "HH:MM:SS with the configured fractional precision",
            Self::RawDateTime { .. } | Self::UserDateTime { .. } | Self::Instant { .. } => {
                "YYYY-MM-DD HH:MM:SS with the configured fractional precision"
            }
        }
    }
}

impl FieldSemantic for JiffFieldType {
    fn display_value(&self, raw: &str) -> String {
        (*self).display_value(raw)
    }

    fn display_position(&self, raw: &str, raw_position: usize) -> usize {
        (*self).display_position(raw, raw_position)
    }

    fn preferred_width(&self) -> Option<u16> {
        Some(self.display_width())
    }

    fn input_capacity(&self, value: &str) -> Option<FieldSemanticInputCapacity> {
        let maximum = match self {
            Self::Date | Self::Time { .. } | Self::RawDateTime { .. } => {
                if contains_temporal_separator(value) {
                    usize::from(self.display_width())
                } else {
                    self.input_width()
                }
            }
            Self::UserDateTime { .. } | Self::Instant { .. } => return None,
        };
        Some(FieldSemanticInputCapacity::new(
            value.chars().count(),
            maximum,
        ))
    }

    fn diagnostics(&self, raw: &str) -> Vec<FieldSemanticDiagnostic> {
        if raw.is_empty() {
            return Vec::new();
        }

        let mut diagnostics = Vec::new();
        let has_separators = contains_temporal_separator(raw);
        if raw.chars().any(|character| {
            !character.is_ascii_digit()
                && !matches!(character, '-' | ':' | '.' | ' ' | 'T')
        }) {
            let message = if has_separators {
                "Only numbers and temporal separators are allowed"
            } else {
                "Only numbers are allowed"
            };
            diagnostics.push(FieldSemanticDiagnostic::error(message));
        }

        let maximum = if has_separators {
            usize::from(self.display_width())
        } else {
            self.input_width()
        };
        let actual = raw.chars().count();
        if actual > maximum {
            diagnostics.push(FieldSemanticDiagnostic::error(format!(
                "Too many characters: expected at most {maximum}, got {actual}"
            )));
        }

        if let Err(error) = self.validate(raw) {
            diagnostics.push(FieldSemanticDiagnostic::error(error.to_string()));
        }
        diagnostics
    }

    #[cfg(feature = "validation")]
    fn display_mask(&self) -> Option<DisplayMask> {
        Some(self.mask())
    }
}

fn contains_temporal_separator(value: &str) -> bool {
    value
        .chars()
        .any(|character| matches!(character, '-' | ':' | '.' | ' ' | 'T'))
}

fn parse_kind_and_precision(value: &str) -> Option<(&str, Option<u8>)> {
    let Some((kind, suffix)) = value.split_once('(') else {
        return Some((value, None));
    };
    let precision = suffix.strip_suffix(')')?.parse::<u8>().ok()?;
    if precision > JiffFieldType::MAX_PRECISION {
        return None;
    }
    Some((kind, Some(precision)))
}

fn parse_civil_datetime(
    value: &str,
) -> Result<civil::DateTime, Box<dyn std::error::Error + Send + Sync>> {
    Ok(value.replacen(' ', "T", 1).parse::<civil::DateTime>()?)
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum JiffInputError {
    #[error("temporal value is incomplete; expected {expected}")]
    Incomplete { expected: &'static str },
    #[error("invalid temporal value: {0}")]
    Invalid(String),
}

#[cfg(test)]
mod tests {
    use super::{JiffFieldType, JiffInputError};
    use crate::FieldSemantic;

    #[test]
    fn logical_types_are_mapped() {
        assert_eq!(
            JiffFieldType::from_logical_type("date"),
            Some(JiffFieldType::Date)
        );
        assert_eq!(
            JiffFieldType::from_logical_type("time(3)"),
            Some(JiffFieldType::Time { precision: 3 })
        );
        assert_eq!(JiffFieldType::from_logical_type("instant"), None);
        assert_eq!(
            JiffFieldType::from_logical_type_with_authenticated_user_timezone("instant"),
            Some(JiffFieldType::Instant { precision: 0 })
        );
    }

    #[test]
    fn display_mask_does_not_discard_arbitrary_input() {
        let field_type = JiffFieldType::Date;
        assert_eq!(field_type.display_value(""), "____-__-__");
        assert_eq!(field_type.display_value("abcdefgh"), "abcd-ef-gh");
        assert_eq!(field_type.display_value("abcdefghijk"), "abcd-ef-ghijk");
        assert_eq!(field_type.display_value("2026-02-31"), "2026-02-31");
    }

    #[test]
    fn validation_accepts_valid_raw_or_formatted_values() {
        let field_type = JiffFieldType::Date;
        assert!(field_type.validate("20260228").is_ok());
        assert!(field_type.validate("2026-02-28").is_ok());
        assert!(matches!(
            field_type.validate("202602"),
            Err(JiffInputError::Incomplete { .. })
        ));
        assert!(matches!(
            field_type.validate("20260231"),
            Err(JiffInputError::Invalid(_))
        ));
        assert!(matches!(
            field_type.validate("anything"),
            Err(JiffInputError::Invalid(_))
        ));
    }

    #[test]
    fn fixed_temporal_types_enforce_compact_and_formatted_capacities() {
        let date = JiffFieldType::Date;
        assert_eq!(date.preferred_width(), Some(10));
        assert!(!date.input_capacity("20260228").unwrap().is_exceeded());
        assert!(date.input_capacity("202602281").unwrap().is_exceeded());
        assert!(!date.input_capacity("2026-02-28").unwrap().is_exceeded());
        assert!(date.input_capacity("2026-02-281").unwrap().is_exceeded());

        let time = JiffFieldType::Time { precision: 3 };
        assert_eq!(time.preferred_width(), Some(12));
        assert!(!time.input_capacity("123456789").unwrap().is_exceeded());
        assert!(time.input_capacity("1234567890").unwrap().is_exceeded());
        assert!(!time.input_capacity("12:34:56.123").unwrap().is_exceeded());
        assert!(time.input_capacity("12:34:56.1234").unwrap().is_exceeded());

        let raw_datetime = JiffFieldType::RawDateTime { precision: 0 };
        assert!(!raw_datetime
            .input_capacity("2026-07-20 12:34:56")
            .unwrap()
            .is_exceeded());
        assert!(raw_datetime
            .input_capacity("2026-07-20 12:34:560")
            .unwrap()
            .is_exceeded());
    }

    #[test]
    fn zoned_temporal_types_have_no_library_level_capacity() {
        let zoned = "2026-07-20T14:30:00+02:00[Europe/Bratislava]";

        assert!(JiffFieldType::UserDateTime { precision: 0 }
            .input_capacity(zoned)
            .is_none());
        assert!(JiffFieldType::Instant { precision: 0 }
            .input_capacity(zoned)
            .is_none());
    }
}
