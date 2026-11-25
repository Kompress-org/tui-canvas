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

#[derive(Debug, Clone)]
/// SelectionState represents the current selection/visual mode state used by
/// the canvas (for example, Vim-like visual modes).
pub enum SelectionState {
    /// No selection is active.
    None,
    /// Characterwise selection: (field_index, char_position)
    Characterwise { anchor: (usize, usize) },
    /// Linewise selection anchored at a field (field index).
    Linewise { anchor_field: usize },
}

/// A `(row, col)` text position: `row` is a field index in a form or a line
/// index in a text area, `col` a char index inside it.
///
/// Rows, not flat offsets, address positions so that editing one form field
/// never shifts the coordinates of cursors in another field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Position {
    pub row: usize,
    pub col: usize,
}

impl Position {
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }

    pub(crate) const fn pair(self) -> (usize, usize) {
        (self.row, self.col)
    }
}

impl From<(usize, usize)> for Position {
    fn from((row, col): (usize, usize)) -> Self {
        Self { row, col }
    }
}

impl From<Position> for (usize, usize) {
    fn from(pos: Position) -> Self {
        (pos.row, pos.col)
    }
}

/// One cursor and its selection.
///
/// `head` is where the cursor sits; `anchor` is the fixed end of the
/// selection. An inactive range is a bare cursor (`anchor == head`). Whether
/// the head char is included is decided by the paradigm, exactly like the
/// single-cursor [`SelectionState`]: Helix and Vim include it, the modeless
/// VSCode-style paradigms treat the range as half-open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRange {
    pub anchor: Position,
    pub head: Position,
    /// The column vertical motions try to return to.
    pub ideal_col: usize,
    /// Whether the selection covers whole rows (`anchor.col` is unused).
    pub linewise: bool,
    /// Whether the range carries a selection at all.
    pub active: bool,
}

impl SelectionRange {
    /// A bare cursor at `pos`.
    pub const fn cursor(pos: Position) -> Self {
        Self {
            anchor: pos,
            head: pos,
            ideal_col: pos.col,
            linewise: false,
            active: false,
        }
    }

    /// A characterwise selection from `anchor` to `head`.
    pub const fn new(anchor: Position, head: Position) -> Self {
        Self {
            anchor,
            head,
            ideal_col: head.col,
            linewise: false,
            active: true,
        }
    }

    /// A linewise selection spanning `anchor_row..=head.row`.
    pub const fn linewise(anchor_row: usize, head: Position) -> Self {
        Self {
            anchor: Position::new(anchor_row, 0),
            head,
            ideal_col: head.col,
            linewise: true,
            active: true,
        }
    }

    /// The earlier end in document order (a linewise range starts at the
    /// beginning of its first row).
    pub fn start(&self) -> Position {
        if self.linewise {
            Position::new(self.anchor.row.min(self.head.row), 0)
        } else if self.active {
            self.anchor.min(self.head)
        } else {
            self.head
        }
    }

    /// The later end in document order (a linewise range ends past the last
    /// char of its last row).
    pub fn end(&self) -> Position {
        if self.linewise {
            Position::new(self.anchor.row.max(self.head.row), usize::MAX)
        } else if self.active {
            self.anchor.max(self.head)
        } else {
            self.head
        }
    }

    /// Whether the selection runs forward (the head is not before the anchor).
    pub fn is_forward(&self) -> bool {
        self.head >= self.anchor
    }

    /// Whether the range covers no more than its head position.
    pub fn is_collapsed(&self) -> bool {
        !self.linewise && (!self.active || self.anchor == self.head)
    }

    /// Collapse the range onto its head, keeping whether it is active.
    pub fn collapsed(&self) -> Self {
        Self {
            anchor: self.head,
            linewise: false,
            ..*self
        }
    }

    pub(crate) fn overlaps(&self, other: &Self, inclusive: bool) -> bool {
        let (a0, a1) = (self.start(), self.end());
        let (b0, b1) = (other.start(), other.end());
        if (a0, a1) == (b0, b1) {
            return true;
        }
        if inclusive {
            a0 <= b1 && b0 <= a1
        } else {
            a0 < b1 && b0 < a1
        }
    }

    /// Union of two overlapping ranges, keeping `self`'s direction.
    pub(crate) fn merge(&self, other: &Self) -> Self {
        let linewise = self.linewise || other.linewise;
        let start = self.start().min(other.start());
        let end = self.end().max(other.end());
        if linewise {
            let (anchor_row, head_row) = if self.is_forward() {
                (start.row, end.row)
            } else {
                (end.row, start.row)
            };
            let head_col = if self.head.row == head_row {
                self.head.col
            } else {
                other.head.col
            };
            return Self {
                ideal_col: self.ideal_col,
                ..Self::linewise(anchor_row, Position::new(head_row, head_col))
            };
        }
        let active = self.active || other.active || start != end;
        let (anchor, head) = if self.is_forward() {
            (start, end)
        } else {
            (end, start)
        };
        Self {
            anchor,
            head,
            ideal_col: if head == self.head {
                self.ideal_col
            } else {
                head.col
            },
            linewise: false,
            active,
        }
    }

    pub(crate) fn from_legacy(
        cursor: (usize, usize),
        ideal_col: usize,
        selection: &SelectionState,
    ) -> Self {
        let head = Position::from(cursor);
        let mut range = match selection {
            SelectionState::None => Self::cursor(head),
            SelectionState::Characterwise { anchor } => Self::new(Position::from(*anchor), head),
            SelectionState::Linewise { anchor_field } => Self::linewise(*anchor_field, head),
        };
        range.ideal_col = ideal_col;
        range
    }

    pub(crate) fn legacy_selection(&self) -> SelectionState {
        if self.linewise {
            SelectionState::Linewise {
                anchor_field: self.anchor.row,
            }
        } else if self.active {
            SelectionState::Characterwise {
                anchor: self.anchor.pair(),
            }
        } else {
            SelectionState::None
        }
    }
}

/// Every cursor/selection of an editor.
///
/// Invariants: never empty, sorted in document order by `(start, end)`, and
/// free of overlaps (overlapping ranges coalesce, keeping the primary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSet {
    pub(crate) ranges: Vec<SelectionRange>,
    pub(crate) primary: usize,
}

#[allow(clippy::len_without_is_empty)]
impl SelectionSet {
    /// A set holding only `range`.
    pub fn single(range: SelectionRange) -> Self {
        Self {
            ranges: vec![range],
            primary: 0,
        }
    }

    /// Build a normalized set from `ranges`, with `ranges[primary]` primary.
    /// `None` when `ranges` is empty.
    pub fn from_ranges(ranges: Vec<SelectionRange>, primary: usize) -> Option<Self> {
        if ranges.is_empty() {
            return None;
        }
        let primary = primary.min(ranges.len() - 1);
        let mut set = Self { ranges, primary };
        set.normalize(true);
        Some(set)
    }

    pub fn ranges(&self) -> &[SelectionRange] {
        &self.ranges
    }

    pub fn iter(&self) -> impl Iterator<Item = &SelectionRange> {
        self.ranges.iter()
    }

    /// Number of ranges (always at least one).
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn primary_index(&self) -> usize {
        self.primary
    }

    pub fn primary(&self) -> &SelectionRange {
        &self.ranges[self.primary]
    }

    /// Every range except the primary, in document order.
    pub fn secondary(&self) -> impl Iterator<Item = &SelectionRange> {
        let primary = self.primary;
        self.ranges
            .iter()
            .enumerate()
            .filter(move |(index, _)| *index != primary)
            .map(|(_, range)| range)
    }

    /// Sort into document order and coalesce overlapping ranges, keeping track
    /// of which range is primary. `inclusive` treats each range's end as part
    /// of it (Helix/Vim); otherwise ranges are half-open (VSCode).
    pub(crate) fn normalize(&mut self, inclusive: bool) {
        if self.ranges.is_empty() {
            return;
        }
        let primary = self.primary.min(self.ranges.len() - 1);
        let mut tagged: Vec<(SelectionRange, bool)> = self
            .ranges
            .drain(..)
            .enumerate()
            .map(|(index, range)| (range, index == primary))
            .collect();
        tagged.sort_by_key(|(range, _)| (range.start(), range.end()));
        let mut merged: Vec<(SelectionRange, bool)> = Vec::with_capacity(tagged.len());
        for (range, is_primary) in tagged {
            if let Some((last, last_primary)) = merged.last_mut()
                && last.overlaps(&range, inclusive)
            {
                *last = if is_primary && !*last_primary {
                    range.merge(last)
                } else {
                    last.merge(&range)
                };
                *last_primary |= is_primary;
                continue;
            }
            merged.push((range, is_primary));
        }
        self.primary = merged.iter().position(|(_, p)| *p).unwrap_or(0);
        self.ranges = merged.into_iter().map(|(range, _)| range).collect();
    }
}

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
