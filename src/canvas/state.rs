// src/canvas/state.rs
//! Library-owned UI state - user never directly modifies this
//!
//! This module exposes the EditorState type (and related selection and
//! suggestions types) which represent the internal UI state maintained by the
//! canvas library. These types are intended for read-only access by callers
//! and are mutated only through the library's APIs.

use crate::canvas::modes::AppMode;

/// Library-owned UI state - user never directly modifies this
#[derive(Debug, Clone)]
/// Internal editor UI state managed by the canvas library.
///
/// The fields are `pub(crate)` because they should only be modified by the
/// library's internal action handlers. Consumers can use the provided getter
/// methods to observe the state.
pub struct EditorState {
    // Navigation state
    pub(crate) current_field: usize,
    pub(crate) cursor_pos: usize,
    pub(crate) ideal_cursor_column: usize,

    // Mode state
    pub(crate) current_mode: AppMode,

    // Suggestions dropdown state (only available with suggestions feature)
    #[cfg(feature = "suggestions")]
    pub(crate) suggestions: SuggestionsUIState,

    // Selection state (for vim visual mode)
    pub(crate) selection: SelectionState,

    /// Every cursor/selection. The primary entry is mirrored by
    /// `current_field`/`cursor_pos`/`ideal_cursor_column`/`selection`, which
    /// stay authoritative for it (all single-cursor code writes them); the
    /// stored primary slot is refreshed from them whenever the set is read.
    pub(crate) selection_set: SelectionSet,

    /// Whether selections are half-open (the modeless VSCode/Emacs
    /// paradigms) rather than inclusive of their head char (Helix/Vim).
    /// Decides which ranges count as overlapping.
    pub(crate) selection_half_open: bool,

    /// Vim visual-block (`Ctrl-v`) anchor corner, when block mode is active.
    pub(crate) block_anchor: Option<(usize, usize)>,
    /// Visual-block `$`: every row's block extends to its line end.
    pub(crate) block_to_eol: bool,
    pub(crate) block_append_column: Option<usize>,

    // Validation state (only available with validation feature)
    #[cfg(feature = "validation")]
    pub(crate) validation: crate::validation::ValidationState,

    #[cfg(feature = "validation-diagnostics")]
    pub(crate) diagnostics: crate::diagnostics::DiagnosticState,

    /// Computed fields state (only when computed feature is enabled)
    #[cfg(feature = "computed")]
    pub(crate) computed: Option<crate::computed::ComputedState>,

    /// Kept outside `computed`, which is rebuilt on every provider registration.
    #[cfg(feature = "computed")]
    pub(crate) computed_navigation: crate::computed::ComputedFieldNavigation,

    /// Per-field input widths for fields that render with field-wrap (`None`
    /// for fields that don't wrap). Written by the render pass each frame (a
    /// `RefCell` because rendering only holds `&EditorCore`) and read by
    /// vertical navigation, so j/k walk a wrapped field's visual rows before
    /// leaving it and land on the nearest visual row when entering one.
    #[cfg(feature = "field-wrap")]
    pub(crate) field_wrap_widths: std::cell::RefCell<Vec<Option<u16>>>,
}

#[cfg(feature = "suggestions")]
#[derive(Debug, Clone)]
/// Query and completion context for suggestions; `ChoiceSurface` owns lifecycle.
pub struct SuggestionsUIState {
    pub(crate) active_field: Option<usize>,
    pub(crate) active_query: Option<String>,
    pub(crate) replace_range: Option<(usize, usize)>,
    pub(crate) completion_text: Option<String>,
}

pub use crate::canvas::selection::{Position, SelectionRange, SelectionSet, SelectionState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasStatus {
    pub cursor_count: usize,
    pub line: usize,
    pub selection_length: usize,
}

impl EditorState {
    /// Create a new EditorState with default initial values.
    pub fn new() -> Self {
        Self {
            current_field: 0,
            cursor_pos: 0,
            ideal_cursor_column: 0,
            // NORMALMODE: always start in insert mode
            #[cfg(feature = "textmode-normal")]
            current_mode: AppMode::Ins,
            // Default (vim): start in normal navigation mode
            #[cfg(not(feature = "textmode-normal"))]
            current_mode: AppMode::Nor,

            #[cfg(feature = "suggestions")]
            suggestions: SuggestionsUIState {
                active_field: None,
                active_query: None,
                replace_range: None,
                completion_text: None,
            },
            selection: SelectionState::None,
            selection_set: SelectionSet::single(SelectionRange::cursor(Position::new(0, 0))),
            selection_half_open: false,
            block_anchor: None,
            block_to_eol: false,
            block_append_column: None,
            #[cfg(feature = "validation")]
            validation: crate::validation::ValidationState::new(),
            #[cfg(feature = "validation-diagnostics")]
            diagnostics: crate::diagnostics::DiagnosticState::default(),
            #[cfg(feature = "computed")]
            computed: None,
            #[cfg(feature = "computed")]
            computed_navigation: crate::computed::ComputedFieldNavigation::default(),
            #[cfg(feature = "field-wrap")]
            field_wrap_widths: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// Get current field index (for user's business logic)
    pub fn current_field(&self) -> usize {
        self.current_field
    }

    /// Check if field is computed
    #[cfg(feature = "computed")]
    pub fn is_computed_field(&self, field_index: usize) -> bool {
        self.computed
            .as_ref()
            .map(|state| state.is_computed_field(field_index))
            .unwrap_or(false)
    }

    /// Get current cursor position (for user's business logic)
    pub fn cursor_position(&self) -> usize {
        self.cursor_pos
    }

    /// Get ideal cursor column (for vim-like behavior)
    pub fn ideal_cursor_column(&self) -> usize {
        self.ideal_cursor_column
    }

    /// Get current mode (for user's business logic)
    pub fn mode(&self) -> AppMode {
        self.current_mode
    }

    /// Get selection state (for user's business logic)
    pub fn selection_state(&self) -> &SelectionState {
        &self.selection
    }

    /// The primary selection, built from the single-cursor fields.
    pub fn primary_selection(&self) -> SelectionRange {
        SelectionRange::from_legacy(
            (self.current_field, self.cursor_pos),
            self.ideal_cursor_column,
            &self.selection,
        )
    }

    /// Every cursor/selection, sorted in document order with overlaps merged.
    /// The primary entry always reflects [`Self::current_field`] /
    /// [`Self::cursor_position`] / [`Self::selection_state`].
    ///
    /// Ranges are not clamped to the text here; [`crate::EditorCore::selections`]
    /// also clamps them to the current content.
    pub fn selections(&self) -> SelectionSet {
        let mut set = self.selection_set.clone();
        let primary = set.primary;
        set.ranges[primary] = self.primary_selection();
        set.normalize(!self.selection_half_open);
        set
    }

    /// How many cursors are active (always at least one).
    pub fn cursor_count(&self) -> usize {
        if self.selection_set.ranges.len() <= 1 {
            1
        } else {
            self.selections().len()
        }
    }

    /// Whether more than one cursor is active.
    pub fn has_multiple_cursors(&self) -> bool {
        self.cursor_count() > 1
    }

    /// Whether Vim visual-block (`Ctrl-v`) mode is active.
    pub fn is_block_selection(&self) -> bool {
        self.block_anchor.is_some()
    }

    /// Load `range` into the single-cursor fields, without touching the
    /// stored set.
    pub(crate) fn load_range(&mut self, range: SelectionRange) {
        self.current_field = range.head.row;
        self.cursor_pos = range.head.col;
        self.ideal_cursor_column = range.ideal_col;
        self.selection = range.legacy_selection();
    }

    /// Store `set` (assumed normalized) and load its primary into the
    /// single-cursor fields.
    pub(crate) fn install_selections(&mut self, set: SelectionSet) {
        self.load_range(*set.primary());
        self.selection_set = set;
    }

    /// Drop every secondary cursor, keeping the primary as it is.
    pub(crate) fn collapse_to_primary(&mut self) {
        self.selection_set = SelectionSet::single(self.primary_selection());
    }

    /// Get validation state (for user's business logic)
    /// Only available when the 'validation' feature is enabled
    #[cfg(feature = "validation")]
    pub fn validation_state(&self) -> &crate::validation::ValidationState {
        &self.validation
    }

    // Internal mutations: only library modifies these

    /// Move internal pointer to another field index.
    ///
    /// This method is intended for internal library use to change the current
    /// field and reset the cursor to a safe value.
    pub(crate) fn move_to_field(&mut self, field_index: usize, field_count: usize) {
        if field_index < field_count {
            self.current_field = field_index;
            // Reset cursor to safe position - will be clamped by movement logic
            self.set_cursor(0, 0, true);
        }
    }

    /// Set the cursor position with appropriate clamping depending on mode.
    ///
    /// If `for_edit_mode` is true the cursor may be positioned at the end of
    /// the text (allowing insertion); otherwise it will be kept within the
    /// bounds of the existing text for read-only/highlight modes.
    pub(crate) fn set_cursor(&mut self, position: usize, max_position: usize, for_edit_mode: bool) {
        if for_edit_mode {
            // Edit mode: can go past end for insertion
            self.cursor_pos = position.min(max_position);
        } else {
            // ReadOnly/Highlight: stay within text bounds
            self.cursor_pos = position.min(max_position.saturating_sub(1));
        }
        self.ideal_cursor_column = self.cursor_pos;
    }

    /// Set the field and query context for a suggestions request.
    #[cfg(feature = "suggestions")]
    pub(crate) fn set_suggestion_context(&mut self, field_index: usize) {
        self.suggestions.active_field = Some(field_index);
        self.suggestions.active_query = None;
        self.suggestions.replace_range = None;
        self.suggestions.completion_text = None;
    }

    /// Clear the context associated with the suggestions lifecycle.
    #[cfg(feature = "suggestions")]
    pub(crate) fn clear_suggestion_context(&mut self) {
        self.suggestions.active_field = None;
        self.suggestions.active_query = None;
        self.suggestions.replace_range = None;
        self.suggestions.completion_text = None;
    }
}

impl Default for EditorState {
    fn default() -> Self {
        Self::new()
    }
}
