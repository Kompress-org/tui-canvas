// src/data_provider.rs
//! Simplified user interface - only business data, no UI state

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FieldVisibility {
    #[default]
    Visible,
    Hidden,
}

impl FieldVisibility {
    /// Return `Visible` when `condition` is true, otherwise `Hidden`.
    pub const fn when(condition: bool) -> Self {
        if condition {
            Self::Visible
        } else {
            Self::Hidden
        }
    }

    pub const fn is_visible(self) -> bool {
        matches!(self, Self::Visible)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldVisibilityContext {
    active_field: Option<usize>,
}

impl FieldVisibilityContext {
    pub const fn new(active_field: Option<usize>) -> Self {
        Self { active_field }
    }

    pub const fn active_field(self) -> Option<usize> {
        self.active_field
    }

    pub fn is_active(self, field_index: usize) -> bool {
        self.active_field == Some(field_index)
    }

    pub fn is_any_active(self, field_indices: &[usize]) -> bool {
        self.active_field
            .is_some_and(|active| field_indices.contains(&active))
    }
}

/// Defines when suggestions should be shown for a field
#[cfg(feature = "suggestions")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionTrigger {
    /// No suggestions for this field
    None,
    /// Show suggestions when field starts (becomes non-empty)
    WhenFieldStarts,
    /// Show suggestions when field starts with this special character
    SpecialChar(char),
}

#[cfg(feature = "suggestions")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionQuery {
    pub query: String,
    pub replace_range: Option<(usize, usize)>,
}

#[cfg(feature = "suggestions")]
impl SuggestionQuery {
    pub fn whole_field(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            replace_range: None,
        }
    }

    pub fn with_replace_range(query: impl Into<String>, replace_range: (usize, usize)) -> Self {
        Self {
            query: query.into(),
            replace_range: Some(replace_range),
        }
    }
}

/// User implements this - only business data, no UI state
pub trait DataProvider {
    /// How many fields in the form
    fn field_count(&self) -> usize;

    /// Get field label/name
    fn field_name(&self, index: usize) -> &str;

    /// Get field value
    fn field_value(&self, index: usize) -> &str;

    /// Set field value (library calls this when text changes)
    fn set_field_value(&mut self, index: usize, value: String);

    /// Decide whether a logical field is currently part of the visible form.
    ///
    /// Field indexes remain stable regardless of visibility. Canvas skips
    /// hidden fields during rendering and navigation while preserving their
    /// values in history and provider storage.
    ///
    /// Value-driven fields can inspect other provider values through `self`.
    /// Focus-driven fields can use `context.is_active(index)` or
    /// `context.is_any_active(&[first, second])`. For example:
    ///
    /// ```ignore
    /// match field_index {
    ///     ROUNDING => FieldVisibility::when(self.column_type == "money"),
    ///     EXTENSION => FieldVisibility::when(
    ///         !self.extension.is_empty()
    ///             || (!self.phone.is_empty()
    ///                 && context.is_any_active(&[PHONE, EXTENSION])),
    ///     ),
    ///     _ => FieldVisibility::Visible,
    /// }
    /// ```
    fn field_visibility(
        &self,
        _field_index: usize,
        _context: FieldVisibilityContext,
    ) -> FieldVisibility {
        FieldVisibility::Visible
    }

    /// Optional maximum visual width for a single field.
    fn max_input_width(&self, _field_index: usize) -> Option<u16> {
        None
    }

    /// Capture the full editable content as a flat list of field values, for
    /// undo/redo history. The default collects every field value in order.
    ///
    /// Providers whose field/line count varies (e.g. a rope-backed textarea)
    /// can rely on this default for capture but must override
    /// [`DataProvider::restore_content`] so the structure can be rebuilt.
    fn capture_content(&self) -> Vec<String> {
        (0..self.field_count())
            .map(|i| self.field_value(i).to_string())
            .collect()
    }

    /// Restore content previously produced by [`DataProvider::capture_content`].
    ///
    /// The default writes each value back by index and assumes a stable
    /// `field_count`. Providers whose field/line count can change must override
    /// this to rebuild their structure (add/remove fields or lines as needed).
    fn restore_content(&mut self, fields: &[String]) {
        let count = self.field_count();
        for (i, value) in fields.iter().enumerate() {
            if i < count {
                self.set_field_value(i, value.clone());
            }
        }
    }

    /// Optional direct access to an underlying `ropey::Rope` when the provider
    /// stores its lines in a rope (e.g. `TextAreaProvider`).
    ///
    /// Editing commands borrow the rope instead of copying field values, so a
    /// provider may only return `Some` while the rope is an exact image of its
    /// fields: line `i` (without its `\n` terminator) equals `field_value(i)`,
    /// `field_count()` equals `rope.len_lines()`, and `\n` is the only line
    /// break in the text (no `\r`, `\r\n`, or Unicode line separators, which
    /// `ropey` would also count as line breaks).
    fn rope(&self) -> Option<&ropey::Rope> {
        None
    }

    /// Check if field supports suggestions (optional)
    fn supports_suggestions(&self, _field_index: usize) -> bool {
        false
    }

    /// When should suggestions be triggered for a field? (optional)
    /// Only used when suggestions feature is enabled
    #[cfg(feature = "suggestions")]
    fn suggestion_trigger(&self, _field_index: usize) -> SuggestionTrigger {
        SuggestionTrigger::None
    }

    #[cfg(feature = "suggestions")]
    fn suggestion_completion(
        &self,
        _field_index: usize,
        typed: &str,
        suggestion: &SuggestionItem,
    ) -> Option<String> {
        suggestion
            .value_to_store
            .strip_prefix(typed)
            .filter(|rest| !rest.is_empty())
            .map(str::to_string)
    }

    /// Build the active suggestion query for the current field/cursor.
    ///
    /// Default behavior uses the whole current field value and replaces the
    /// whole field on accept. More advanced editors can return a token-local
    /// query and replace range.
    #[cfg(feature = "suggestions")]
    fn suggestion_query(&self, field_index: usize, _cursor_char: usize) -> Option<SuggestionQuery> {
        Some(SuggestionQuery::whole_field(self.field_value(field_index)))
    }

    /// Fetch suggestions synchronously (for auto-trigger feature)
    /// Returns empty vec by default. Override to enable auto-trigger.
    #[cfg(feature = "suggestions")]
    fn fetch_suggestions_sync(&self, _field_index: usize, _query: &str) -> Vec<SuggestionItem> {
        Vec::new()
    }

    /// Apply the selected suggestion to the underlying field content and
    /// return the desired cursor character position after insertion.
    #[cfg(feature = "suggestions")]
    fn accept_suggestion(
        &mut self,
        field_index: usize,
        _cursor_char: usize,
        suggestion: &SuggestionItem,
        _query: &SuggestionQuery,
    ) -> usize {
        let value = suggestion.value_to_store.clone();
        let cursor = value.chars().count();
        self.set_field_value(field_index, value);
        cursor
    }

    /// Get display value (for password masking, etc.) - optional
    fn display_value(&self, _index: usize) -> Option<&str> {
        None // Default: use actual value
    }

    /// Optional presentation and diagnostic semantics for this field.
    fn field_semantic(
        &self,
        _field_index: usize,
    ) -> Option<&dyn crate::field_semantic::FieldSemantic> {
        None
    }

    /// Get validation configuration for a field (optional)
    /// Only available when the 'validation' feature is enabled
    #[cfg(feature = "validation")]
    fn validation_config(
        &self,
        _field_index: usize,
    ) -> Option<crate::validation::ValidationConfig> {
        None
    }

    /// Check if field is computed (display-only, skip in navigation)
    /// Default: not computed
    #[cfg(feature = "computed")]
    fn is_computed_field(&self, _field_index: usize) -> bool {
        false
    }

    /// Get computed field value if this is a computed field.
    /// Returns None for regular fields. Default: not computed.
    #[cfg(feature = "computed")]
    fn computed_field_value(&self, _field_index: usize) -> Option<String> {
        None
    }
}

#[cfg(feature = "suggestions")]
#[derive(Debug, Clone)]
pub struct SuggestionItem {
    pub display_text: String,
    pub value_to_store: String,
}

#[cfg(feature = "suggestions")]
impl SuggestionItem {
    pub fn new(display: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            display_text: display.into(),
            value_to_store: value.into(),
        }
    }
}
