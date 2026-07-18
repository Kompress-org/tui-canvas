//! Structured temporal inputs backed by Jiff.
//!
//! These inputs are independent of validation masks. The provider stores only
//! complete canonical values; placeholders and incomplete digit slots live in
//! a Canvas-owned edit session.

use jiff::{Zoned, civil};
use thiserror::Error;

/// Automatic temporal editor selected from a logical field type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JiffFieldType {
    Date,
    Time { precision: u8 },
    RawDateTime { precision: u8 },
    /// Local civil date-time input using the same structured editor as an
    /// instant, without imposing an instant/timezone persistence contract.
    UserDateTime { precision: u8 },
    /// Local civil date-time input representing an absolute instant.
    ///
    /// Canvas does not know the user's timezone and deliberately emits no
    /// offset. Hosts should only use this field type when a trusted backend
    /// resolves the value with the authenticated user's IANA timezone and
    /// persists the resulting absolute timestamp.
    Instant { precision: u8 },
}

impl JiffFieldType {
    pub const MAX_PRECISION: u8 = 6;

    /// Parse a supported logical temporal type without enabling instants.
    ///
    /// Instant deliberately requires the explicit authenticated-user timezone
    /// constructor. Duration and period return None because their structured
    /// component editors are not implemented yet.
    pub fn from_logical_type(value: &str) -> Option<Self> {
        Self::parse_logical_type(value, false)
    }

    /// Parse a logical temporal type for a host whose trusted backend resolves
    /// local instant input with the authenticated user's IANA timezone.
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
            "duration" | "period" => {
                // TODO: Add structured Jiff duration and calendar-period editors.
                None
            }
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

    /// Whether this editor's local civil value must be resolved using a
    /// trusted authenticated-user timezone before it represents an instant.
    pub fn requires_authenticated_user_timezone(self) -> bool {
        matches!(self, Self::Instant { .. })
    }

    fn slot_count(self) -> usize {
        match self {
            Self::Date => 8,
            Self::Time { precision } => 6 + usize::from(precision),
            Self::RawDateTime { precision }
            | Self::UserDateTime { precision }
            | Self::Instant { precision } => {
                14 + usize::from(precision)
            }
        }
    }

    fn empty_session(self, original_value: String) -> JiffEditSession {
        JiffEditSession {
            field_type: self,
            slots: vec![None; self.slot_count()],
            cursor_slot: 0,
            committed_value: original_value,
            last_error: None,
        }
    }

    pub(crate) fn begin_edit(self, value: &str) -> Result<JiffEditSession, JiffInputError> {
        if value.is_empty() {
            return Ok(self.empty_session(String::new()));
        }

        let mut session = self.empty_session(value.to_string());
        match self {
            Self::Date => {
                let date = value
                    .parse::<civil::Date>()
                    .map_err(|error| JiffInputError::InvalidStoredValue(error.to_string()))?;
                session.set_date(0, date);
            }
            Self::Time { precision } => {
                let time = value
                    .parse::<civil::Time>()
                    .map_err(|error| JiffInputError::InvalidStoredValue(error.to_string()))?;
                session.set_time(0, time, precision);
            }
            Self::RawDateTime { precision } => {
                let datetime = parse_civil_datetime(value)?;
                session.set_datetime(datetime, precision);
            }
            Self::UserDateTime { precision } | Self::Instant { precision } => {
                let datetime = match value.parse::<Zoned>() {
                    Ok(zoned) => zoned.datetime(),
                    Err(_) => parse_civil_datetime(value)?,
                };
                session.set_datetime(datetime, precision);
            }
        }
        Ok(session)
    }

    pub(crate) fn display_value(self, value: &str) -> String {
        if value.is_empty() {
            return String::new();
        }
        self.begin_edit(value)
            .map(|session| session.render())
            .unwrap_or_else(|_| value.to_string())
    }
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

fn parse_civil_datetime(value: &str) -> Result<civil::DateTime, JiffInputError> {
    let normalized = value.replacen(' ', "T", 1);
    normalized
        .parse::<civil::DateTime>()
        .map_err(|error| JiffInputError::InvalidStoredValue(error.to_string()))
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum JiffInputError {
    #[error("temporal value is incomplete; expected {expected}")]
    Incomplete { expected: &'static str },
    #[error("invalid temporal value: {0}")]
    Invalid(String),
    #[error("cannot edit stored temporal value: {0}")]
    InvalidStoredValue(String),
}

#[derive(Debug, Clone)]
pub(crate) struct JiffEditSession {
    field_type: JiffFieldType,
    slots: Vec<Option<u8>>,
    cursor_slot: usize,
    committed_value: String,
    last_error: Option<String>,
}

impl JiffEditSession {
    pub(crate) fn cursor_slot(&self) -> usize {
        self.cursor_slot
    }

    pub(crate) fn set_cursor_slot(&mut self, cursor: usize) {
        self.cursor_slot = cursor.min(self.slots.len());
    }

    pub(crate) fn move_left(&mut self) {
        self.cursor_slot = self.cursor_slot.saturating_sub(1);
    }

    pub(crate) fn move_right(&mut self) {
        self.cursor_slot = (self.cursor_slot + 1).min(self.slots.len());
    }

    pub(crate) fn move_start(&mut self) {
        self.cursor_slot = 0;
    }

    pub(crate) fn move_end(&mut self) {
        self.cursor_slot = self.slots.len();
    }

    pub(crate) fn insert(&mut self, character: char) -> bool {
        let Some(digit) = character.to_digit(10) else {
            return false;
        };
        if self.cursor_slot >= self.slots.len() {
            return false;
        }
        self.slots[self.cursor_slot] = Some(digit as u8);
        self.cursor_slot += 1;
        self.last_error = None;
        true
    }

    pub(crate) fn delete_backward(&mut self) -> bool {
        if self.cursor_slot == 0 {
            return false;
        }
        self.cursor_slot -= 1;
        self.slots[self.cursor_slot] = None;
        self.last_error = None;
        true
    }

    pub(crate) fn delete_forward(&mut self) -> bool {
        if self.cursor_slot >= self.slots.len() {
            return false;
        }
        self.slots[self.cursor_slot] = None;
        self.last_error = None;
        true
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    pub(crate) fn is_complete(&self) -> bool {
        self.slots.iter().all(Option::is_some)
    }

    pub(crate) fn committed_value(&self) -> &str {
        &self.committed_value
    }

    pub(crate) fn set_committed_value(&mut self, value: String) {
        self.committed_value = value;
        self.last_error = None;
    }

    pub(crate) fn set_last_error(&mut self, error: String) {
        self.last_error = Some(error);
    }

    pub(crate) fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub(crate) fn render(&self) -> String {
        let mut output = String::new();
        for display_position in 0..self.display_len() {
            if let Some(slot) = self.slot_at_display_position(display_position) {
                output.push(
                    self.slots[slot]
                        .map(|digit| char::from(b'0' + digit))
                        .unwrap_or('_'),
                );
            } else {
                output.push(self.literal_at(display_position));
            }
        }
        output
    }

    pub(crate) fn display_cursor_position(&self) -> usize {
        if self.cursor_slot >= self.slots.len() {
            return self.display_len();
        }
        self.display_position_for_slot(self.cursor_slot)
    }

    pub(crate) fn canonical_value(&self) -> Result<String, JiffInputError> {
        if self.is_empty() {
            return Ok(String::new());
        }
        if !self.is_complete() {
            return Err(JiffInputError::Incomplete {
                expected: self.expected_format(),
            });
        }

        let value = match self.field_type {
            JiffFieldType::Date => {
                let date = self.date_at(0)?;
                format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
            }
            JiffFieldType::Time { precision } => {
                let time = self.time_at(0, precision)?;
                format_time(time, precision)
            }
            JiffFieldType::RawDateTime { precision }
            | JiffFieldType::UserDateTime { precision }
            | JiffFieldType::Instant { precision } => {
                let date = self.date_at(0)?;
                let time = self.time_at(8, precision)?;
                let datetime = civil::DateTime::from_parts(date, time);
                format!(
                    "{:04}-{:02}-{:02} {}",
                    datetime.year(),
                    datetime.month(),
                    datetime.day(),
                    format_time(datetime.time(), precision)
                )
            }
        };
        Ok(value)
    }

    fn expected_format(&self) -> &'static str {
        match self.field_type {
            JiffFieldType::Date => "YYYY-MM-DD",
            JiffFieldType::Time { precision: 0 } => "HH:MM:SS",
            JiffFieldType::Time { .. } => "HH:MM:SS.fraction",
            JiffFieldType::RawDateTime { precision: 0 }
            | JiffFieldType::UserDateTime { precision: 0 }
            | JiffFieldType::Instant { precision: 0 } => "YYYY-MM-DD HH:MM:SS",
            JiffFieldType::RawDateTime { .. }
            | JiffFieldType::UserDateTime { .. }
            | JiffFieldType::Instant { .. } => {
                "YYYY-MM-DD HH:MM:SS.fraction"
            }
        }
    }

    fn set_date(&mut self, offset: usize, date: civil::Date) {
        set_digits(&mut self.slots[offset..offset + 4], date.year() as u32, 4);
        set_digits(&mut self.slots[offset + 4..offset + 6], date.month() as u32, 2);
        set_digits(&mut self.slots[offset + 6..offset + 8], date.day() as u32, 2);
    }

    fn set_time(&mut self, offset: usize, time: civil::Time, precision: u8) {
        set_digits(&mut self.slots[offset..offset + 2], time.hour() as u32, 2);
        set_digits(
            &mut self.slots[offset + 2..offset + 4],
            time.minute() as u32,
            2,
        );
        set_digits(
            &mut self.slots[offset + 4..offset + 6],
            time.second() as u32,
            2,
        );
        if precision > 0 {
            let divisor = 10_u32.pow(u32::from(9 - precision));
            let fraction = time.subsec_nanosecond() as u32 / divisor;
            set_digits(
                &mut self.slots[offset + 6..offset + 6 + usize::from(precision)],
                fraction,
                usize::from(precision),
            );
        }
    }

    fn set_datetime(&mut self, datetime: civil::DateTime, precision: u8) {
        self.set_date(0, datetime.date());
        self.set_time(8, datetime.time(), precision);
    }

    fn date_at(&self, offset: usize) -> Result<civil::Date, JiffInputError> {
        let year = read_digits(&self.slots[offset..offset + 4]) as i16;
        let month = read_digits(&self.slots[offset + 4..offset + 6]) as i8;
        let day = read_digits(&self.slots[offset + 6..offset + 8]) as i8;
        civil::Date::new(year, month, day)
            .map_err(|error| JiffInputError::Invalid(error.to_string()))
    }

    fn time_at(&self, offset: usize, precision: u8) -> Result<civil::Time, JiffInputError> {
        let hour = read_digits(&self.slots[offset..offset + 2]) as i8;
        let minute = read_digits(&self.slots[offset + 2..offset + 4]) as i8;
        let second = read_digits(&self.slots[offset + 4..offset + 6]) as i8;
        let fraction = if precision == 0 {
            0
        } else {
            let digits = read_digits(
                &self.slots[offset + 6..offset + 6 + usize::from(precision)],
            );
            digits * 10_u32.pow(u32::from(9 - precision))
        };
        civil::Time::new(hour, minute, second, fraction as i32)
            .map_err(|error| JiffInputError::Invalid(error.to_string()))
    }

    fn display_len(&self) -> usize {
        match self.field_type {
            JiffFieldType::Date => 10,
            JiffFieldType::Time { precision: 0 } => 8,
            JiffFieldType::Time { precision } => 9 + usize::from(precision),
            JiffFieldType::RawDateTime { precision: 0 }
            | JiffFieldType::UserDateTime { precision: 0 }
            | JiffFieldType::Instant { precision: 0 } => 19,
            JiffFieldType::RawDateTime { precision }
            | JiffFieldType::UserDateTime { precision }
            | JiffFieldType::Instant { precision } => 20 + usize::from(precision),
        }
    }

    fn display_position_for_slot(&self, slot: usize) -> usize {
        match self.field_type {
            JiffFieldType::Date => date_display_position(slot),
            JiffFieldType::Time { precision } => time_display_position(slot, precision),
            JiffFieldType::RawDateTime { precision }
            | JiffFieldType::UserDateTime { precision }
            | JiffFieldType::Instant { precision } => {
                if slot < 8 {
                    date_display_position(slot)
                } else {
                    11 + time_display_position(slot - 8, precision)
                }
            }
        }
    }

    fn slot_at_display_position(&self, display: usize) -> Option<usize> {
        (0..self.slots.len()).find(|slot| self.display_position_for_slot(*slot) == display)
    }

    fn literal_at(&self, display: usize) -> char {
        match self.field_type {
            JiffFieldType::Date => match display {
                4 | 7 => '-',
                _ => ' ',
            },
            JiffFieldType::Time { .. } => match display {
                2 | 5 => ':',
                8 => '.',
                _ => ' ',
            },
            JiffFieldType::RawDateTime { .. }
            | JiffFieldType::UserDateTime { .. }
            | JiffFieldType::Instant { .. } => {
                match display {
                    4 | 7 => '-',
                    10 => ' ',
                    13 | 16 => ':',
                    19 => '.',
                    _ => ' ',
                }
            }
        }
    }
}

fn date_display_position(slot: usize) -> usize {
    match slot {
        0..=3 => slot,
        4..=5 => slot + 1,
        _ => slot + 2,
    }
}

fn time_display_position(slot: usize, _precision: u8) -> usize {
    match slot {
        0..=1 => slot,
        2..=3 => slot + 1,
        4..=5 => slot + 2,
        _ => slot + 3,
    }
}

fn set_digits(slots: &mut [Option<u8>], value: u32, width: usize) {
    for (index, slot) in slots.iter_mut().enumerate() {
        let divisor = 10_u32.pow((width - index - 1) as u32);
        *slot = Some(((value / divisor) % 10) as u8);
    }
}

fn read_digits(slots: &[Option<u8>]) -> u32 {
    slots.iter().fold(0, |value, digit| {
        value * 10 + u32::from(digit.unwrap_or(0))
    })
}

fn format_time(time: civil::Time, precision: u8) -> String {
    let base = format!("{:02}:{:02}:{:02}", time.hour(), time.minute(), time.second());
    if precision == 0 {
        return base;
    }
    let divisor = 10_u32.pow(u32::from(9 - precision));
    let fraction = time.subsec_nanosecond() as u32 / divisor;
    format!("{}.{:0width$}", base, fraction, width = usize::from(precision))
}

#[cfg(test)]
mod tests {
    use super::{JiffFieldType, JiffInputError};

    fn type_for(value: &str) -> JiffFieldType {
        JiffFieldType::from_logical_type_with_authenticated_user_timezone(value).unwrap()
    }

    #[test]
    fn parses_supported_logical_types_and_leaves_interval_types_for_todo() {
        assert_eq!(type_for("date"), JiffFieldType::Date);
        assert_eq!(type_for("time(3)"), JiffFieldType::Time { precision: 3 });
        assert_eq!(
            type_for("raw_datetime(6)"),
            JiffFieldType::RawDateTime { precision: 6 }
        );
        assert_eq!(
            type_for("user_datetime(3)"),
            JiffFieldType::UserDateTime { precision: 3 }
        );
        assert_eq!(
            type_for("instant"),
            JiffFieldType::Instant { precision: 0 }
        );
        assert!(!type_for("user_datetime").requires_authenticated_user_timezone());
        assert!(type_for("instant").requires_authenticated_user_timezone());
        assert!(JiffFieldType::from_logical_type("instant").is_none());
        assert!(
            JiffFieldType::from_logical_type_with_authenticated_user_timezone("instant").is_some()
        );
        assert!(JiffFieldType::from_logical_type("duration(3)").is_none());
        assert!(JiffFieldType::from_logical_type("period").is_none());
    }

    #[test]
    fn date_session_renders_slots_and_validates_calendar_date() {
        let field_type = type_for("date");
        let mut session = field_type.begin_edit("").unwrap();
        assert_eq!(session.render(), "____-__-__");
        for character in "20260229".chars() {
            assert!(session.insert(character));
        }
        assert!(matches!(
            session.canonical_value(),
            Err(JiffInputError::Invalid(_))
        ));
        session.delete_backward();
        session.insert('8');
        assert_eq!(session.canonical_value().unwrap(), "2026-02-28");
    }

    #[test]
    fn time_precision_controls_template_and_canonical_fraction() {
        let mut session = type_for("time(3)").begin_edit("").unwrap();
        assert_eq!(session.render(), "__:__:__.___");
        for character in "154512123".chars() {
            session.insert(character);
        }
        assert_eq!(session.canonical_value().unwrap(), "15:45:12.123");
    }

    #[test]
    fn datetime_user_datetime_and_instant_render_server_values_as_local_slots() {
        let raw = type_for("raw_datetime(3)")
            .begin_edit("2026-07-18T15:45:12.123")
            .unwrap();
        assert_eq!(raw.render(), "2026-07-18 15:45:12.123");

        let user_datetime = type_for("user_datetime")
            .begin_edit("2026-07-18T15:45:12+02:00[Europe/Bratislava]")
            .unwrap();
        assert_eq!(user_datetime.render(), "2026-07-18 15:45:12");
        assert_eq!(
            user_datetime.canonical_value().unwrap(),
            "2026-07-18 15:45:12"
        );

        let instant = type_for("instant")
            .begin_edit("2026-07-18T15:45:12+02:00[Europe/Bratislava]")
            .unwrap();
        assert_eq!(instant.render(), "2026-07-18 15:45:12");
        assert_eq!(instant.canonical_value().unwrap(), "2026-07-18 15:45:12");
    }

    #[test]
    fn deletion_leaves_a_slot_without_putting_placeholder_in_canonical_value() {
        let mut session = type_for("date").begin_edit("2026-07-18").unwrap();
        session.set_cursor_slot(7);
        session.delete_backward();
        assert_eq!(session.render(), "2026-07-_8");
        assert!(matches!(
            session.canonical_value(),
            Err(JiffInputError::Incomplete { .. })
        ));
        assert_eq!(session.committed_value(), "2026-07-18");
    }
}
