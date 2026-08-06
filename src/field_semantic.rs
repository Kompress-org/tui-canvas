// src/field_semantic.rs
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSemanticInputCapacity {
    actual: usize,
    maximum: usize,
}

impl FieldSemanticInputCapacity {
    pub const fn new(actual: usize, maximum: usize) -> Self {
        Self { actual, maximum }
    }

    pub const fn actual(self) -> usize {
        self.actual
    }

    pub const fn maximum(self) -> usize {
        self.maximum
    }

    pub const fn is_exceeded(self) -> bool {
        self.actual > self.maximum
    }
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

/// Presentation and validation semantics layered over text input.
///
/// Implementations cannot reject navigation. They may reject insertions that
/// exceed an intrinsic input capacity, but the data provider remains the source
/// of truth for every existing value.
pub trait FieldSemantic {
    /// Canonicalize the provider value after an edit.
    ///
    /// The returned position is the raw cursor position in the canonical
    /// value. Most semantics should leave values untouched; this hook is for
    /// unambiguous rewrites such as an international phone prefix from `00`
    /// to `+`.
    fn normalize_value(&self, _raw: &str, _raw_position: usize) -> Option<(String, usize)> {
        None
    }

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

    /// Measure a value against the field's intrinsic capacity.
    ///
    /// This is intended only for hard domain limits such as an IBAN's 34
    /// non-whitespace characters. Other invalid or incomplete values should
    /// remain editable and be reported through [`Self::diagnostics`].
    fn input_capacity(&self, _value: &str) -> Option<FieldSemanticInputCapacity> {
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
