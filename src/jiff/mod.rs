// src/jiff/mod.rs
//! Temporal presentation, canonicalization, and diagnostics backed by Jiff.
//!
//! Jiff fields use the normal Canvas text editor. The provider may retain the
//! user's compact presentation value while it is being edited. Callers can use
//! [`JiffField::canonical_value`] at an external boundary and
//! [`JiffField::presentation_value`] when loading canonical values.

use jiff::{ZonedDateTime, civil};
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum JiffDateOrder {
    #[default]
    YearMonthDay,
    DayMonthYear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JiffField {
    field_type: JiffFieldType,
    date_order: JiffDateOrder,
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

    pub const fn with_date_order(self, date_order: JiffDateOrder) -> JiffField {
        JiffField {
            field_type: self,
            date_order,
        }
    }

    pub fn validate(self, value: &str) -> Result<(), JiffInputError> {
        self.with_date_order(JiffDateOrder::YearMonthDay)
            .validate(value)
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
}

impl JiffField {
    pub const fn new(field_type: JiffFieldType) -> Self {
        Self {
            field_type,
            date_order: JiffDateOrder::YearMonthDay,
        }
    }

    pub const fn field_type(self) -> JiffFieldType {
        self.field_type
    }

    pub const fn date_order(self) -> JiffDateOrder {
        self.date_order
    }

    #[cfg(feature = "validation")]
    fn mask(self) -> DisplayMask {
        DisplayMask::new(self.pattern(), '#').with_template('_')
    }

    fn display_width(self) -> u16 {
        self.pattern().chars().count().min(usize::from(u16::MAX)) as u16
    }

    fn display_value(self, value: &str) -> String {
        let presentation = self
            .presentation_value(value)
            .unwrap_or_else(|_| value.to_string());
        if contains_temporal_separator(&presentation) {
            return presentation;
        }

        let mut raw = presentation.chars();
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

    fn display_position(self, value: &str, raw_position: usize) -> usize {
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

    fn validate(self, value: &str) -> Result<(), JiffInputError> {
        if value.is_empty() {
            return Ok(());
        }

        if !contains_temporal_separator(value)
            && value.chars().count() < self.field_type.input_width()
        {
            return Err(JiffInputError::Incomplete {
                expected: self.expected(),
            });
        }

        self.canonical_value(value).map(|_| ())
    }

    pub fn canonical_value(self, value: &str) -> Result<String, JiffInputError> {
        if value.is_empty() {
            return Ok(String::new());
        }

        if self.date_order == JiffDateOrder::DayMonthYear && looks_like_day_month_year(value) {
            return self
                .parse_presentation(value)
                .map_err(|error| JiffInputError::Invalid(error.to_string()));
        }

        if let Ok(canonical) = self.parse_canonical(value) {
            return Ok(canonical);
        }

        if !contains_temporal_separator(value) {
            let actual = value.chars().count();
            let expected = self.field_type.input_width();
            if actual < expected {
                return Err(JiffInputError::Incomplete {
                    expected: self.expected(),
                });
            }
            if actual > expected || !value.chars().all(|character| character.is_ascii_digit()) {
                return Err(JiffInputError::Invalid(format!(
                    "expected exactly {expected} ASCII digits"
                )));
            }
        }

        let candidate = if contains_temporal_separator(value) {
            value.to_string()
        } else {
            apply_pattern(self.pattern(), value)
        };
        self.parse_presentation(&candidate)
            .map_err(|error| JiffInputError::Invalid(error.to_string()))
    }

    pub fn presentation_value(self, value: &str) -> Result<String, JiffInputError> {
        if value.is_empty() {
            return Ok(String::new());
        }
        if !contains_temporal_separator(value)
            && value.chars().count() <= self.field_type.input_width()
        {
            return Ok(value.to_string());
        }

        let result = match self.field_type {
            JiffFieldType::Date => {
                let date = value.parse::<civil::Date>().map_err(invalid)?;
                date.strftime(self.compact_date_format()).to_string()
            }
            JiffFieldType::Time { precision } => {
                let time = value.parse::<civil::Time>().map_err(invalid)?;
                compact_time(time, precision)
            }
            JiffFieldType::RawDateTime { precision } => {
                let datetime = parse_civil_datetime(value).map_err(invalid)?;
                self.compact_datetime(datetime, precision)
            }
            JiffFieldType::UserDateTime { precision } | JiffFieldType::Instant { precision } => {
                let datetime = match value.parse::<ZonedDateTime>() {
                    Ok(zoned) => zoned.datetime(),
                    Err(_) => parse_civil_datetime(value).map_err(invalid)?,
                };
                self.compact_datetime(datetime, precision)
            }
        };
        Ok(result)
    }

    fn parse_canonical(
        self,
        value: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        match self.field_type {
            JiffFieldType::Date => Ok(value.parse::<civil::Date>()?.to_string()),
            JiffFieldType::Time { .. } => Ok(value.parse::<civil::Time>()?.to_string()),
            JiffFieldType::RawDateTime { .. } => Ok(parse_civil_datetime(value)?.to_string()),
            JiffFieldType::UserDateTime { .. } | JiffFieldType::Instant { .. } => {
                if let Ok(zoned) = value.parse::<ZonedDateTime>() {
                    Ok(zoned.to_string())
                } else {
                    Ok(parse_civil_datetime(value)?.to_string())
                }
            }
        }
    }

    fn parse_presentation(
        self,
        value: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        match self.field_type {
            JiffFieldType::Date => {
                Ok(civil::Date::strptime(self.date_format(), value)?.to_string())
            }
            JiffFieldType::Time { .. } => {
                Ok(civil::Time::strptime("%H:%M:%S%.f", value)?.to_string())
            }
            JiffFieldType::RawDateTime { .. }
            | JiffFieldType::UserDateTime { .. }
            | JiffFieldType::Instant { .. } => Ok(civil::DateTime::strptime(
                format!("{} %H:%M:%S%.f", self.date_format()),
                value,
            )?
            .to_string()),
        }
    }

    fn pattern(self) -> String {
        let fraction = match self.precision() {
            0 => String::new(),
            precision => format!(".{}", "#".repeat(usize::from(precision))),
        };
        let date = match self.date_order {
            JiffDateOrder::YearMonthDay => "####-##-##",
            JiffDateOrder::DayMonthYear => "##-##-####",
        };
        match self.field_type {
            JiffFieldType::Date => date.to_string(),
            JiffFieldType::Time { .. } => format!("##:##:##{fraction}"),
            JiffFieldType::RawDateTime { .. }
            | JiffFieldType::UserDateTime { .. }
            | JiffFieldType::Instant { .. } => format!("{date} ##:##:##{fraction}"),
        }
    }

    fn precision(self) -> u8 {
        self.field_type.precision()
    }

    fn date_format(self) -> &'static str {
        match self.date_order {
            JiffDateOrder::YearMonthDay => "%Y-%m-%d",
            JiffDateOrder::DayMonthYear => "%d-%m-%Y",
        }
    }

    fn compact_date_format(self) -> &'static str {
        match self.date_order {
            JiffDateOrder::YearMonthDay => "%Y%m%d",
            JiffDateOrder::DayMonthYear => "%d%m%Y",
        }
    }

    fn compact_datetime(self, datetime: civil::DateTime, precision: u8) -> String {
        format!(
            "{}{}",
            datetime.date().strftime(self.compact_date_format()),
            compact_time(datetime.time(), precision)
        )
    }

    fn expected(self) -> &'static str {
        match (self.field_type, self.date_order) {
            (JiffFieldType::Date, JiffDateOrder::YearMonthDay) => "YYYY-MM-DD",
            (JiffFieldType::Date, JiffDateOrder::DayMonthYear) => "DD-MM-YYYY",
            (JiffFieldType::Time { .. }, _) => "HH:MM:SS with the configured fractional precision",
            (
                JiffFieldType::RawDateTime { .. }
                | JiffFieldType::UserDateTime { .. }
                | JiffFieldType::Instant { .. },
                JiffDateOrder::YearMonthDay,
            ) => "YYYY-MM-DD HH:MM:SS with the configured fractional precision",
            (
                JiffFieldType::RawDateTime { .. }
                | JiffFieldType::UserDateTime { .. }
                | JiffFieldType::Instant { .. },
                JiffDateOrder::DayMonthYear,
            ) => "DD-MM-YYYY HH:MM:SS with the configured fractional precision",
        }
    }
}

fn apply_pattern(pattern: String, value: &str) -> String {
    let mut raw = value.chars();
    let mut output = String::new();
    for pattern_char in pattern.chars() {
        if pattern_char == '#' {
            if let Some(character) = raw.next() {
                output.push(character);
            }
        } else {
            output.push(pattern_char);
        }
    }
    output.extend(raw);
    output
}

fn looks_like_day_month_year(value: &str) -> bool {
    let date = value.split_once([' ', 'T']).map_or(value, |(date, _)| date);
    let mut components = date.split('-');
    let Some(day) = components.next() else {
        return false;
    };
    let Some(month) = components.next() else {
        return false;
    };
    let Some(year) = components.next() else {
        return false;
    };
    components.next().is_none()
        && (1..=2).contains(&day.len())
        && (1..=2).contains(&month.len())
        && year.len() == 4
}

fn compact_time(time: civil::Time, precision: u8) -> String {
    let mut result = time.strftime("%H%M%S").to_string();
    if precision > 0 {
        let fraction = format!("{:09}", time.subsec_nanosecond());
        result.push_str(&fraction[..usize::from(precision)]);
    }
    result
}

fn invalid(error: impl std::fmt::Display) -> JiffInputError {
    JiffInputError::Invalid(error.to_string())
}

impl FieldSemantic for JiffFieldType {
    fn display_value(&self, raw: &str) -> String {
        FieldSemantic::display_value(&self.with_date_order(JiffDateOrder::YearMonthDay), raw)
    }

    fn display_position(&self, raw: &str, raw_position: usize) -> usize {
        FieldSemantic::display_position(
            &self.with_date_order(JiffDateOrder::YearMonthDay),
            raw,
            raw_position,
        )
    }

    fn preferred_width(&self) -> Option<u16> {
        FieldSemantic::preferred_width(&self.with_date_order(JiffDateOrder::YearMonthDay))
    }

    fn input_capacity(&self, value: &str) -> Option<FieldSemanticInputCapacity> {
        FieldSemantic::input_capacity(&self.with_date_order(JiffDateOrder::YearMonthDay), value)
    }

    fn diagnostics(&self, raw: &str) -> Vec<FieldSemanticDiagnostic> {
        FieldSemantic::diagnostics(&self.with_date_order(JiffDateOrder::YearMonthDay), raw)
    }

    #[cfg(feature = "validation")]
    fn display_mask(&self) -> Option<DisplayMask> {
        FieldSemantic::display_mask(&self.with_date_order(JiffDateOrder::YearMonthDay))
    }
}

impl FieldSemantic for JiffField {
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
        let maximum = match self.field_type {
            JiffFieldType::Date
            | JiffFieldType::Time { .. }
            | JiffFieldType::RawDateTime { .. } => {
                if contains_temporal_separator(value) {
                    usize::from(self.display_width())
                } else {
                    self.field_type.input_width()
                }
            }
            JiffFieldType::UserDateTime { .. } | JiffFieldType::Instant { .. } => return None,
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
            !character.is_ascii_digit() && !matches!(character, '-' | ':' | '.' | ' ' | 'T')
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
            self.field_type.input_width()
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
    use super::{JiffDateOrder, JiffFieldType, JiffInputError};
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
        assert!(
            !raw_datetime
                .input_capacity("2026-07-20 12:34:56")
                .unwrap()
                .is_exceeded()
        );
        assert!(
            raw_datetime
                .input_capacity("2026-07-20 12:34:560")
                .unwrap()
                .is_exceeded()
        );
    }

    #[test]
    fn zoned_temporal_types_have_no_library_level_capacity() {
        let zoned = "2026-07-20T14:30:00+02:00[Europe/Bratislava]";

        assert!(
            JiffFieldType::UserDateTime { precision: 0 }
                .input_capacity(zoned)
                .is_none()
        );
        assert!(
            JiffFieldType::Instant { precision: 0 }
                .input_capacity(zoned)
                .is_none()
        );
    }

    #[test]
    fn zoned_values_keep_their_offset_and_zone_and_show_local_time() {
        let zoned = "2026-07-20T14:30:00+02:00[Europe/Bratislava]";

        for field in [
            JiffFieldType::UserDateTime { precision: 0 },
            JiffFieldType::Instant { precision: 0 },
        ] {
            let field = field.with_date_order(JiffDateOrder::YearMonthDay);
            assert_eq!(field.canonical_value(zoned).unwrap(), zoned);
            assert_eq!(field.presentation_value(zoned).unwrap(), "20260720143000");
        }
    }

    #[test]
    fn day_month_year_dates_round_trip_through_canonical_jiff() {
        let field = JiffFieldType::Date.with_date_order(JiffDateOrder::DayMonthYear);

        assert_eq!(field.display_value("11012026"), "11-01-2026");
        assert_eq!(field.canonical_value("11012026").unwrap(), "2026-01-11");
        assert_eq!(field.canonical_value("11-01-2026").unwrap(), "2026-01-11");
        assert_eq!(field.presentation_value("2026-01-11").unwrap(), "11012026");
        assert_eq!(field.display_value("2026-01-11"), "11-01-2026");
    }

    #[test]
    fn compact_day_month_year_requires_all_eight_digits() {
        let field = JiffFieldType::Date.with_date_order(JiffDateOrder::DayMonthYear);

        assert!(matches!(
            field.canonical_value("1112026"),
            Err(JiffInputError::Incomplete { .. })
        ));
        assert!(field.canonical_value("31022026").is_err());
    }

    #[test]
    fn day_month_year_datetimes_round_trip_with_precision() {
        let field = JiffFieldType::RawDateTime { precision: 3 }
            .with_date_order(JiffDateOrder::DayMonthYear);

        assert_eq!(
            field.canonical_value("11012026123456123").unwrap(),
            "2026-01-11T12:34:56.123"
        );
        assert_eq!(
            field.presentation_value("2026-01-11T12:34:56.123").unwrap(),
            "11012026123456123"
        );
        assert_eq!(
            field.display_value("11012026123456123"),
            "11-01-2026 12:34:56.123"
        );
    }
}
