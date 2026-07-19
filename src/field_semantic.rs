//! Optional field-level presentation and diagnostic behavior.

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

    /// Return an error message for the raw value, or `None` when it is valid.
    fn diagnostic(&self, _raw: &str) -> Option<String> {
        None
    }

    /// Optional mask metadata used for projected cursor and selection cells.
    #[cfg(feature = "validation")]
    fn display_mask(&self) -> Option<crate::DisplayMask> {
        None
    }
}
