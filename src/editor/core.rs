// src/editor/core.rs
#[cfg(feature = "cursor-style")]
use crate::cursor::CursorManager;

use crate::DataProvider;
#[cfg(feature = "suggestions")]
use crate::SuggestionItem;
use crate::canvas::modes::AppMode;
use crate::canvas::state::{CanvasStatus, EditorState, SelectionState};
#[cfg(feature = "keybindings")]
use crate::editor::behavior::{EditorBehaviorState, KeybindingParadigm};
#[cfg(feature = "keybindings")]
use crate::keybindings::BuiltinCanvasKeybindingPreset;
#[cfg(feature = "keybindings")]
use crate::keybindings::{
    CanvasKeyAction, CanvasKeyBindings, KeySequenceTracker, KeyStroke, SequenceTimeout,
};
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
    #[derivative(Default(value = "KeySequenceTracker::new(400)"))]
    pub(crate) seq_tracker: KeySequenceTracker,

    #[cfg(feature = "keybindings")]
    pub(crate) behavior_state: EditorBehaviorState,

    pub(crate) undo_stack: Vec<crate::editor::features::history::EditSnapshot>,
    pub(crate) redo_stack: Vec<crate::editor::features::history::EditSnapshot>,
    #[derivative(Default(value = "crate::editor::features::history::DEFAULT_HISTORY_LIMIT"))]
    pub(crate) history_limit: usize,
    pub(crate) history_last_kind: Option<crate::editor::features::history::EditKind>,
    #[derivative(Default(value = "true"))]
    pub(crate) history_enabled: bool,
}

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn replace_field_value(&mut self, field_index: usize, value: String) {
        let end = value.chars().count();
        let (value, _) = self.normalize_semantic_value(field_index, value, end);
        self.data_provider.set_field_value(field_index, value);
        #[cfg(feature = "validation-diagnostics")]
        self.ui_state.diagnostics.field_changed(field_index);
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

    /// Whether a multi-key command is mid-flight in the shared editor state: a
    /// partially-matched key sequence (e.g. `g` of `gg`), a pending count
    /// (`2…`), or an operator awaiting its motion (vim `d`/`c`/`y`). A host can
    /// use this to keep routing subsequent keys to the editor instead of letting
    /// an outer keymap claim them. (Literal-char captures like `f`/`r` live on
    /// the concrete widget state and are folded in there.)
    #[cfg(feature = "keybindings")]
    pub(crate) fn is_sequence_pending(&self) -> bool {
        !self.seq_tracker.sequence().is_empty()
            || self.behavior_state.vim().has_count()
            || self.behavior_state.vim().has_pending_operator()
    }

    /// The partially-matched key sequence, empty when none is in flight.
    ///
    /// This is the prefix half of [`is_sequence_pending`](Self::is_sequence_pending):
    /// a host pairs it with [`CanvasKeyBindings::sequence_hints`] to describe what
    /// the editor is waiting for. A pending count or operator is *not* a key
    /// sequence and leaves this empty — those have no menu of continuations.
    #[cfg(feature = "keybindings")]
    pub(crate) fn pending_sequence(&self) -> &[KeyStroke] {
        self.seq_tracker.sequence()
    }

    /// The keys that may follow the in-flight sequence, each with the action it
    /// leads to — the editor's answer to "what am I waiting for?".
    ///
    /// Empty when no key sequence is in flight, so a host can call this
    /// unconditionally. A pending count or operator is deliberately not
    /// enumerable: it accepts digits or any motion, not a fixed menu.
    #[cfg(feature = "keybindings")]
    pub(crate) fn sequence_hints(&self) -> Vec<(KeyStroke, CanvasKeyAction)> {
        let prefix = self.seq_tracker.sequence();
        if prefix.is_empty() {
            return Vec::new();
        }
        let Some(keybindings) = self.keybindings.as_ref() else {
            return Vec::new();
        };
        keybindings.sequence_hints(self.ui_state.mode(), prefix)
    }

    /// Drop the in-flight sequence, count, and pending operator without running
    /// anything. A host calls this when another input layer resolved the keys
    /// this editor was still accumulating, so the abandoned prefix cannot leak
    /// into the next keystroke. Literal-char captures live on the concrete widget
    /// state and are cleared there.
    #[cfg(feature = "keybindings")]
    pub(crate) fn abandon_sequence(&mut self) {
        self.seq_tracker.reset();
        self.behavior_state.vim_mut().reset_count();
        self.behavior_state.vim_mut().clear_pending_operator();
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
            seq_tracker: KeySequenceTracker::new(400),
            #[cfg(feature = "keybindings")]
            behavior_state: EditorBehaviorState::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            history_limit: crate::editor::features::history::DEFAULT_HISTORY_LIMIT,
            history_last_kind: None,
            history_enabled: true,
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
            self.behavior_state.set_paradigm(paradigm);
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

    /// Set the timeout for multi-key sequences (in milliseconds)
    #[cfg(feature = "keybindings")]
    pub fn set_key_sequence_timeout_ms(&mut self, timeout_ms: u64) {
        self.seq_tracker = KeySequenceTracker::new(timeout_ms);
    }

    /// Set the expiration policy for unfinished multi-key sequences.
    #[cfg(feature = "keybindings")]
    pub fn set_key_sequence_timeout(&mut self, timeout: SequenceTimeout) {
        self.seq_tracker = KeySequenceTracker::new(timeout);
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
            // TODO: Report the actual count when multiple cursors are supported.
            cursor_count: 1,
            line: self.current_field().saturating_add(1),
            selection_length,
        }
    }
    pub fn mode(&self) -> AppMode {
        self.ui_state.mode()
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
