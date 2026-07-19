//! Optional field-level presentation and diagnostic behavior.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldSemanticDiagnosticSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSemanticDiagnostic {
    pub severity: FieldSemanticDiagnosticSeverity,
    pub message: String,
}

impl FieldSemanticDiagnostic {
    pub fn warning(message: impl Into<String>) -> Self {
        Self {
            severity: FieldSemanticDiagnosticSeverity::Warning,
            message: message.into(),
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self {
            severity: FieldSemanticDiagnosticSeverity::Error,
            message: message.into(),
        }
    }
}

/// Presentation and validation semantics layered over unrestricted text input.
///
/// Implementations never receive editing events and cannot reject mutations or
/// navigation. The data provider remains the source of truth for every value.
pub trait FieldSemantic {
    /// Render the raw provider value.
    fn display_value(&self, raw: &str) -> String {
        raw.to_string()
    }

    /// Map a raw character position to its rendered character position.
    fn display_position(&self, _raw: &str, raw_position: usize) -> usize {
        raw_position
    }

    /// Preferred viewport width for the rendered field.
    ///
    /// This only sizes presentation. Input beyond this width remains stored and
    /// scrolls normally.
    fn preferred_width(&self) -> Option<u16> {
        None
    }

    /// Return every independent diagnostic for the raw value.
    fn diagnostics(&self, _raw: &str) -> Vec<FieldSemanticDiagnostic> {
        Vec::new()
    }

    /// Optional mask metadata used for projected cursor and selection cells.
    #[cfg(feature = "validation")]
    fn display_mask(&self) -> Option<crate::DisplayMask> {
        None
    }
}
