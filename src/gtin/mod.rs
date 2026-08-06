// src/gtin/mod.rs
//! GTIN diagnostics backed by `gtin_validate`.
//!
//! GTIN fields use the normal Canvas text editor. Values are preserved exactly
//! as entered and validated against their declared GTIN length and check digit.
//! Blank values are accepted to match the server contract.

use std::fmt;

use thiserror::Error;

use crate::{FieldSemantic, FieldSemanticDiagnostic, FieldSemanticInputCapacity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GtinFormat {
    Gtin8,
    Gtin12,
    Gtin13,
    Gtin14,
}

impl GtinFormat {
    pub const fn digits(self) -> usize {
        match self {
            Self::Gtin8 => 8,
            Self::Gtin12 => 12,
            Self::Gtin13 => 13,
            Self::Gtin14 => 14,
        }
    }

    pub const fn logical_type(self) -> &'static str {
        match self {
            Self::Gtin8 => "gtin_8",
            Self::Gtin12 => "gtin_12",
            Self::Gtin13 => "gtin_13",
            Self::Gtin14 => "gtin_14",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Gtin8 => "GTIN-8",
            Self::Gtin12 => "GTIN-12",
            Self::Gtin13 => "GTIN-13",
            Self::Gtin14 => "GTIN-14",
        }
    }

    fn check(self, value: &str) -> bool {
        match self {
            Self::Gtin8 => gtin_validate::gtin8::check(value),
            Self::Gtin12 => gtin_validate::gtin12::check(value),
            Self::Gtin13 => gtin_validate::gtin13::check(value),
            Self::Gtin14 => gtin_validate::gtin14::check(value),
        }
    }
}

impl fmt::Display for GtinFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GtinField {
    format: GtinFormat,
}

impl GtinField {
    pub const fn new(format: GtinFormat) -> Self {
        Self { format }
    }

    pub fn from_logical_type(value: &str) -> Option<Self> {
        let format = match value.trim().to_ascii_lowercase().as_str() {
            "gtin_8" => GtinFormat::Gtin8,
            "gtin_12" => GtinFormat::Gtin12,
            "gtin_13" => GtinFormat::Gtin13,
            "gtin_14" => GtinFormat::Gtin14,
            _ => return None,
        };
        Some(Self::new(format))
    }

    pub const fn format(self) -> GtinFormat {
        self.format
    }

    pub fn validate(self, value: &str) -> Result<(), GtinInputError> {
        if value.trim().is_empty() {
            return Ok(());
        }
        if !value.chars().all(|character| character.is_ascii_digit()) {
            return Err(GtinInputError::DigitsOnly {
                format: self.format,
            });
        }

        let actual = value.len();
        let expected = self.format.digits();
        if actual != expected {
            return Err(GtinInputError::InvalidLength {
                format: self.format,
                expected,
                actual,
            });
        }

        if !self.format.check(value) {
            return Err(GtinInputError::InvalidChecksum {
                format: self.format,
            });
        }

        Ok(())
    }
}

impl FieldSemantic for GtinField {
    fn preferred_width(&self) -> Option<u16> {
        Some(self.format.digits() as u16)
    }

    fn input_capacity(&self, value: &str) -> Option<FieldSemanticInputCapacity> {
        Some(FieldSemanticInputCapacity::new(
            value.chars().count(),
            self.format.digits(),
        ))
    }

    fn diagnostics(&self, raw: &str) -> Vec<FieldSemanticDiagnostic> {
        self.validate(raw)
            .err()
            .map(|error| vec![FieldSemanticDiagnostic::error(error.to_string())])
            .unwrap_or_default()
    }
}

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum GtinInputError {
    #[error("{format} must contain ASCII digits only")]
    DigitsOnly { format: GtinFormat },
    #[error("{format} must contain exactly {expected} digits, found {actual}")]
    InvalidLength {
        format: GtinFormat,
        expected: usize,
        actual: usize,
    },
    #[error("{format} has an invalid check digit")]
    InvalidChecksum { format: GtinFormat },
}

#[cfg(test)]
mod tests {
    use super::{GtinField, GtinFormat, GtinInputError};
    use crate::FieldSemantic;

    #[test]
    fn logical_gtin_types_are_mapped() {
        for (logical_type, format) in [
            ("gtin_8", GtinFormat::Gtin8),
            ("gtin_12", GtinFormat::Gtin12),
            ("gtin_13", GtinFormat::Gtin13),
            ("gtin_14", GtinFormat::Gtin14),
        ] {
            assert_eq!(
                GtinField::from_logical_type(&logical_type.to_ascii_uppercase()),
                Some(GtinField::new(format))
            );
        }
        assert_eq!(GtinField::from_logical_type("gtin"), None);
        assert_eq!(GtinField::from_logical_type("text"), None);
    }

    #[test]
    fn validation_matches_the_server_contract() {
        for (format, value) in [
            (GtinFormat::Gtin8, "14567810"),
            (GtinFormat::Gtin12, "897854613315"),
            (GtinFormat::Gtin13, "1498279802125"),
            (GtinFormat::Gtin14, "14567815983469"),
        ] {
            let field = GtinField::new(format);
            assert!(field.validate("").is_ok());
            assert!(field.validate("  ").is_ok());
            assert!(field.validate(value).is_ok());
        }
    }

    #[test]
    fn invalid_values_report_the_specific_problem() {
        let field = GtinField::new(GtinFormat::Gtin13);

        assert_eq!(
            field.validate("149827980212A"),
            Err(GtinInputError::DigitsOnly {
                format: GtinFormat::Gtin13,
            })
        );
        assert_eq!(
            field.validate("14567810"),
            Err(GtinInputError::InvalidLength {
                format: GtinFormat::Gtin13,
                expected: 13,
                actual: 8,
            })
        );
        assert_eq!(
            field.validate("1498279802124"),
            Err(GtinInputError::InvalidChecksum {
                format: GtinFormat::Gtin13,
            })
        );
    }

    #[test]
    fn values_are_preserved_and_invalid_values_produce_diagnostics() {
        let field = GtinField::new(GtinFormat::Gtin14);

        assert_eq!(field.display_value("14567815983469"), "14567815983469");
        assert!(field.diagnostics("14567815983469").is_empty());
        assert_eq!(field.diagnostics("14567815983468").len(), 1);
        assert!(field.diagnostics(" ").is_empty());
    }

    #[test]
    fn input_capacity_matches_the_declared_format() {
        let field = GtinField::new(GtinFormat::Gtin8);

        assert!(!field.input_capacity("14567810").unwrap().is_exceeded());
        assert!(field.input_capacity("145678101").unwrap().is_exceeded());
        assert_eq!(field.preferred_width(), Some(8));
    }
}
