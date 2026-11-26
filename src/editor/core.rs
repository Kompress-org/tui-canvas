// src/editor/core.rs
#[cfg(feature = "cursor-style")]
use crate::cursor::CursorManager;

use crate::DataProvider;
#[cfg(feature = "suggestions")]
use crate::SuggestionItem;
use crate::canvas::modes::AppMode;
use crate::canvas::state::{CanvasStatus, EditorState, SelectionSet, SelectionState};
#[cfg(feature = "keybindings")]
use crate::editor::behavior::{EditorBehaviorState, KeybindingParadigm};
#[cfg(feature = "keybindings")]
use crate::editor::sequence::EditorSequence;
#[cfg(feature = "keybindings")]
use crate::keybindings::BuiltinCanvasKeybindingPreset;
#[cfg(feature = "keybindings")]
use crate::keybindings::CanvasKeyBindings;
#[cfg(feature = "suggestions")]
use crate::{ChoiceLifecycle, ChoiceSurface, Rows};
use derivative::Derivative;

#[derive(Derivative)]
#[derivative(Debug, Default)]
pub struct EditorCore<D: DataProvider> {
    pub(crate) ui_state: EditorState,
    pub(crate) data_provider: D,
    #[cfg(feature = "suggestions")]
    pub(crate) suggestions: ChoiceSurface<SuggestionItem>,

    #[cfg(feature = "validation")]
    #[derivative(Debug = "ignore")]
    #[derivative(Default(value = "None"))]
    pub(crate) external_validation_callback: Option<
        Box<dyn FnMut(usize, &str) -> crate::validation::ExternalValidationState + Send + Sync>,
    >,
    #[cfg(feature = "keybindings")]
    #[derivative(Default(value = "None"))]
    pub(crate) keybindings: Option<CanvasKeyBindings>,

    #[cfg(feature = "keybindings")]
    pub(crate) sequence: EditorSequence,

    #[cfg(feature = "keybindings")]
    pub(crate) behavior_state: EditorBehaviorState,

    pub(crate) undo_stack: Vec<crate::editor::features::history::EditSnapshot>,
    pub(crate) redo_stack: Vec<crate::editor::features::history::EditSnapshot>,
    #[derivative(Default(value = "crate::editor::features::history::DEFAULT_HISTORY_LIMIT"))]
    pub(crate) history_limit: usize,
    pub(crate) history_last_kind: Option<crate::editor::features::history::EditKind>,
    #[derivative(Default(value = "true"))]
    pub(crate) history_enabled: bool,
    #[cfg(feature = "keybindings")]
    pub(crate) history_batch: Option<crate::editor::features::history::HistoryBatch>,
    /// The exact replacements one cursor's run made, recorded only while a
    /// multi-cursor batch runs it (`None` otherwise).
    #[cfg(feature = "keybindings")]
    pub(crate) edit_log: Option<Vec<EditReplacement>>,
}

/// One atomic edit: the half-open span `from..to` became text ending at
/// `end`. Edits that touch two places at once (a surround pair) record each
/// place, so other cursors between them are mapped exactly rather than
/// through a diff that sees one change spanning both.
#[cfg(feature = "keybindings")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EditReplacement {
    pub(crate) from: crate::canvas::state::Position,
    pub(crate) to: crate::canvas::state::Position,
    pub(crate) end: crate::canvas::state::Position,
}

impl<D: DataProvider> EditorCore<D> {
    /// Every editor write goes through here, so a computed field is never
    /// changed by an edit, whatever range or operator produced it.
    pub(crate) fn replace_field_value(&mut self, field_index: usize, value: String) {
        #[cfg(feature = "computed")]
        if self.ui_state.is_computed_field(field_index) {
            return;
        }
        let end = value.chars().count();
        let (value, _) = self.normalize_semantic_value(field_index, value, end);
        self.data_provider.set_field_value(field_index, value);
        #[cfg(feature = "validation-diagnostics")]
        self.ui_state.diagnostics.field_changed(field_index);
    }

    /// Note one atomic edit for the running multi-cursor batch, if any.
    #[cfg(feature = "keybindings")]
    pub(crate) fn log_edit(
        &mut self,
        from: crate::canvas::state::Position,
        to: crate::canvas::state::Position,
        end: crate::canvas::state::Position,
    ) {
        if let Some(log) = &mut self.edit_log {
            log.push(EditReplacement { from, to, end });
        }
    }

    pub(crate) fn char_to_byte_index(s: &str, char_idx: usize) -> usize {
        s.char_indices()
            .nth(char_idx)
            .map(|(byte_idx, _)| byte_idx)
            .unwrap_or_else(|| s.len())
    }

    #[allow(dead_code)]
    pub(crate) fn byte_to_char_index(s: &str, byte_idx: usize) -> usize {
        s[..byte_idx].chars().count()
    }

    pub fn new(data_provider: D) -> Self {
        let mut editor = Self {
            ui_state: EditorState::new(),
            data_provider,
            #[cfg(feature = "suggestions")]
            suggestions: ChoiceSurface::default(),
            #[cfg(feature = "validation")]
            external_validation_callback: None,
            #[cfg(feature = "keybindings")]
            keybindings: None,
            #[cfg(feature = "keybindings")]
            sequence: EditorSequence::default(),
            #[cfg(feature = "keybindings")]
            behavior_state: EditorBehaviorState::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            history_limit: crate::editor::features::history::DEFAULT_HISTORY_LIMIT,
            history_last_kind: None,
            history_enabled: true,
            #[cfg(feature = "keybindings")]
            history_batch: None,
            #[cfg(feature = "keybindings")]
            edit_log: None,
        };
        let field_count = editor.data_provider.field_count();
        editor.clamp_current_field_to_count(field_count);

        #[cfg(feature = "validation")]
        {
            editor.initialize_validation();

            #[cfg(feature = "cursor-style")]
            {
                let _ = CursorManager::update_for_mode(editor.ui_state.current_mode);
            }
            editor
        }
        #[cfg(not(feature = "validation"))]
        {
            #[cfg(feature = "cursor-style")]
            {
                let _ = CursorManager::update_for_mode(editor.ui_state.current_mode);
            }
            editor
        }
    }

    /// Set the keybindings for this editor instance.
    #[cfg(feature = "keybindings")]
    pub fn set_keybindings(&mut self, keybindings: CanvasKeyBindings) {
        if let Some(paradigm) = keybindings.paradigm {
            if paradigm != self.keybinding_paradigm() {
                self.abandon_sequence();
                self.behavior_state.repeat = Default::default();
                self.behavior_state.set_paradigm(paradigm);
                self.clear_secondary_cursors();
                self.ui_state.selection_half_open = matches!(
                    paradigm,
                    KeybindingParadigm::Vscode | KeybindingParadigm::Emacs
                );
            }
            self.apply_after_mode_change_for_paradigm();
        }
        self.keybindings = Some(keybindings);
    }

    /// Install a built-in keybinding preset and its editing paradigm.
    #[cfg(feature = "keybindings")]
    pub fn set_keybinding_preset(&mut self, preset: BuiltinCanvasKeybindingPreset) {
        self.set_keybindings(CanvasKeyBindings::from_builtin_preset(preset));
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn keybinding_paradigm(&self) -> KeybindingParadigm {
        self.behavior_state.paradigm()
    }

    /// Check if this editor has keybindings configured.
    #[cfg(feature = "keybindings")]
    pub fn has_keybindings(&self) -> bool {
        self.keybindings.is_some()
    }

    pub fn current_text(&self) -> &str {
        let field_index = self.ui_state.current_field;
        if field_index < self.data_provider.field_count() {
            self.data_provider.field_value(field_index)
        } else {
            ""
        }
    }

    pub(crate) fn clamp_current_field_to_count(&mut self, field_count: usize) -> Option<usize> {
        if field_count == 0 {
            self.ui_state.current_field = 0;
            self.set_cursor_raw(0);
            return None;
        }

        let bounded = self.ui_state.current_field.min(field_count - 1);
        let field_index = if self.field_is_navigable(bounded) {
            bounded
        } else {
            self.nearest_navigable_field(bounded, bounded)
                .or_else(|| self.first_navigable_field())?
        };
        if field_index != self.ui_state.current_field {
            self.ui_state.current_field = field_index;
            let len = self.current_text().chars().count();
            let cursor = self.cursor_position().min(len);
            self.set_cursor_raw(cursor);
        }

        Some(field_index)
    }

    pub(crate) fn set_cursor_raw(&mut self, pos: usize) {
        self.ui_state.set_cursor(pos, pos, true);
        #[cfg(feature = "keybindings")]
        if self.keybinding_paradigm() == KeybindingParadigm::Helix
            && self.ui_state.current_mode == AppMode::Nor
        {
            self.collapse_selection_to_cursor();
        }
    }

    pub(crate) fn set_cursor_for_mode(&mut self, pos: usize, max_len: usize) {
        self.ui_state
            .set_cursor(pos, max_len, self.ui_state.current_mode == AppMode::Ins);
        #[cfg(feature = "keybindings")]
        if self.keybinding_paradigm() == KeybindingParadigm::Helix
            && self.ui_state.current_mode == AppMode::Nor
        {
            self.collapse_selection_to_cursor();
        }
    }

    pub fn current_field(&self) -> usize {
        self.ui_state.current_field()
    }
    pub fn cursor_position(&self) -> usize {
        self.ui_state.cursor_position()
    }
    pub fn status(&self) -> CanvasStatus {
        let cursor = (self.current_field(), self.cursor_position());
        let current_line_length = self.data_provider.field_value(cursor.0).chars().count();
        let selection_length = match &self.ui_state.selection {
            SelectionState::Characterwise { anchor } => {
                if anchor.0 == cursor.0 {
                    anchor.1.abs_diff(cursor.1).saturating_add(1)
                } else if anchor.0 < cursor.0 {
                    cursor.1.saturating_add(1)
                } else {
                    current_line_length.saturating_sub(cursor.1)
                }
            }
            SelectionState::Linewise { .. } => current_line_length,
            SelectionState::None => 1,
        }
        .max(1);
        CanvasStatus {
            cursor_count: self.cursor_count(),
            line: self.current_field().saturating_add(1),
            selection_length,
        }
    }
    pub fn mode(&self) -> AppMode {
        self.ui_state.mode()
    }

    /// Every cursor/selection in document order, overlaps merged and
    /// secondary ranges clamped to the current text. The primary entry is
    /// the single cursor reported by [`Self::current_field`] /
    /// [`Self::cursor_position`].
    pub fn selections(&self) -> SelectionSet {
        let mut set = self.ui_state.selections();
        if set.len() > 1 {
            let field_count = self.data_provider.field_count();
            let primary = set.primary;
            for (index, range) in set.ranges.iter_mut().enumerate() {
                if index != primary {
                    *range = self.clamp_range(*range, field_count);
                }
            }
            set.normalize(!self.ui_state.selection_half_open);
        }
        set
    }

    /// How many cursors are active (always at least one).
    pub fn cursor_count(&self) -> usize {
        if self.ui_state.selection_set.ranges.len() <= 1 {
            1
        } else {
            self.selections().len()
        }
    }

    /// Whether more than one cursor is active.
    pub fn has_multiple_cursors(&self) -> bool {
        self.cursor_count() > 1
    }

    /// Whether a Vim visual-block selection is active.
    pub fn is_block_selection(&self) -> bool {
        self.ui_state.is_block_selection()
    }

    /// Drop every secondary cursor, keeping the primary cursor and its
    /// selection.
    pub fn clear_secondary_cursors(&mut self) {
        self.ui_state.collapse_to_primary();
        self.ui_state.block_anchor = None;
        self.ui_state.block_to_eol = false;
        self.ui_state.block_append_column = None;
    }

    /// Clamp a range's rows to the provider and its columns to its rows.
    pub(crate) fn clamp_range(
        &self,
        mut range: crate::canvas::state::SelectionRange,
        field_count: usize,
    ) -> crate::canvas::state::SelectionRange {
        let last_row = field_count.saturating_sub(1);
        let clamp = |pos: crate::canvas::state::Position| {
            let row = pos.row.min(last_row);
            let len = if row < field_count {
                self.data_provider.field_value(row).chars().count()
            } else {
                0
            };
            crate::canvas::state::Position::new(row, pos.col.min(len))
        };
        range.anchor = clamp(range.anchor);
        range.head = clamp(range.head);
        if !range.active {
            range.anchor = range.head;
        }
        range
    }
    #[cfg(feature = "suggestions")]
    pub fn is_suggestions_open(&self) -> bool {
        self.suggestions.lifecycle() != ChoiceLifecycle::Inactive
    }
    #[cfg(feature = "suggestions")]
    pub fn is_suggestions_loading(&self) -> bool {
        self.suggestions.is_loading()
    }
    pub fn ui_state(&self) -> &EditorState {
        &self.ui_state
    }
    pub fn data_provider(&self) -> &D {
        &self.data_provider
    }
    pub fn data_provider_mut(&mut self) -> &mut D {
        &mut self.data_provider
    }
    #[cfg(feature = "suggestions")]
    pub fn suggestions(&self) -> &[SuggestionItem] {
        self.suggestions.rows().entries()
    }
    #[cfg(feature = "suggestions")]
    pub fn suggestion_rows(&self) -> &Rows<SuggestionItem> {
        self.suggestions.rows()
    }

    #[cfg(feature = "validation")]
    pub fn validation_state(&self) -> &crate::validation::ValidationState {
        self.ui_state.validation_state()
    }

    #[cfg(feature = "cursor-style")]
    pub fn cleanup_cursor(&self) -> std::io::Result<()> {
        CursorManager::reset()
    }
    #[cfg(not(feature = "cursor-style"))]
    pub fn cleanup_cursor(&self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<D: DataProvider> Drop for EditorCore<D> {
    fn drop(&mut self) {
        let _ = self.cleanup_cursor();
    }
}

#[cfg(test)]
mod tests {
    use super::EditorCore;
    use crate::{DataProvider, canvas::state::SelectionState};

    struct Provider {
        fields: Vec<String>,
    }

    impl DataProvider for Provider {
        fn field_count(&self) -> usize {
            self.fields.len()
        }

        fn field_name(&self, _index: usize) -> &str {
            ""
        }

        fn field_value(&self, index: usize) -> &str {
            &self.fields[index]
        }

        fn set_field_value(&mut self, index: usize, value: String) {
            self.fields[index] = value;
        }
    }

    #[test]
    fn status_counts_only_current_row_when_selection_crosses_form_rows() {
        let mut editor = EditorCore::new(Provider {
            fields: vec!["abcd".to_string(), "efgh".to_string()],
        });
        editor.ui_state.move_to_field(1, 2);
        editor.ui_state.set_cursor(2, 4, true);
        editor.ui_state.selection = SelectionState::Characterwise { anchor: (0, 1) };

        assert_eq!(editor.status().selection_length, 3);
    }
}
