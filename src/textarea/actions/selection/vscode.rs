// src/textarea/actions/selection/vscode.rs
//! Modeless, VSCode-style selection.
//!
//! Unlike the modal paradigms, VSCode selection lives *inside* edit mode: the
//! caret keeps inserting, and a `Characterwise` selection anchor is tracked
//! alongside it. The renderer already highlights from `selection_state()`
//! (independent of `AppMode`), so simply maintaining the anchor here is enough
//! to draw the selection. Ranges are half-open `[start, end)` to match VSCode
//! (and ordinary text-editor) semantics, in contrast to the inclusive vim/helix
//! selections.

#[cfg(feature = "keybindings")]
use crate::{
    canvas::state::SelectionState,
    editor::features::history::EditKind,
    textarea::{TextAreaDataProvider, TextAreaState},
};

#[cfg(feature = "keybindings")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub(crate) fn vscode_selection_active(&self) -> bool {
        !matches!(self.selection_state(), SelectionState::None)
    }

    /// Anchor a selection at the caret if one isn't active yet, then run a caret
    /// movement so the selection grows to the caret's new position.
    pub(crate) fn vscode_extend<F: FnOnce(&mut Self)>(&mut self, mv: F) {
        if !self.vscode_selection_active() {
            let anchor = (self.current_field(), self.cursor_position());
            self.core.ui_state.selection = SelectionState::Characterwise { anchor };
        }
        mv(self);
    }

    pub(crate) fn vscode_clear_selection(&mut self) {
        self.core.ui_state.selection = SelectionState::None;
    }

    /// Select the entire buffer (`Ctrl+A`).
    pub(crate) fn vscode_select_all(&mut self) {
        self.core.ui_state.selection = SelectionState::Characterwise { anchor: (0, 0) };
        let _ = self.move_last_line();
        self.move_line_end();
    }

    /// Ordered, half-open endpoints of the active selection, or `None` when
    /// there is no (non-empty) selection.
    fn vscode_region_endpoints(&self) -> Option<((usize, usize), (usize, usize))> {
        let SelectionState::Characterwise { anchor } = *self.selection_state() else {
            return None;
        };
        let cursor = (self.current_field(), self.cursor_position());
        if anchor == cursor {
            return None;
        }
        Some((anchor.min(cursor), anchor.max(cursor)))
    }

    /// Copy the active selection into the yank register (and OS clipboard).
    /// Returns `false` when there is no non-empty selection.
    pub(crate) fn vscode_copy_selection(&mut self) -> bool {
        let Some((start, end)) = self.vscode_region_endpoints() else {
            return false;
        };
        let provider = self.core.data_provider();
        if end.0 >= provider.field_count() {
            return false;
        }

        let yanked: Vec<String> = if start.0 == end.0 {
            vec![
                provider
                    .field_value(start.0)
                    .chars()
                    .skip(start.1)
                    .take(end.1.saturating_sub(start.1))
                    .collect(),
            ]
        } else {
            let mut yanked = Vec::new();
            yanked.push(provider.field_value(start.0).chars().skip(start.1).collect());
            for row in start.0 + 1..end.0 {
                yanked.push(provider.field_value(row).to_string());
            }
            yanked.push(provider.field_value(end.0).chars().take(end.1).collect());
            yanked
        };

        self.core
            .behavior_state
            .yank_mut()
            .set_text_register(yanked);
        true
    }

    /// Delete the active selection (without yanking) and clear it. Returns
    /// `true` when something was deleted.
    pub(crate) fn vscode_delete_selection(&mut self, kind: EditKind) -> bool {
        let Some((start, end)) = self.vscode_region_endpoints() else {
            self.vscode_clear_selection();
            return false;
        };
        if end.0 >= self.core.data_provider().field_count() {
            self.vscode_clear_selection();
            return false;
        }

        self.core.record_checkpoint(kind);

        let provider = self.core.data_provider_mut();
        let first: String = provider.field_value(start.0).chars().take(start.1).collect();
        let last: String = provider.field_value(end.0).chars().skip(end.1).collect();
        if start.0 == end.0 {
            // The common case (typing over a selection on one row) rewrites
            // just that row instead of rebuilding the buffer.
            provider.set_field_value(start.0, format!("{first}{last}"));
        } else {
            // Each row join re-indexes every later row, so removing many rows
            // one join at a time would be quadratic: rebuild once instead.
            let mut content = provider.capture_content();
            content.splice(start.0..=end.0, [format!("{first}{last}")]);
            provider.restore_content(&content);
        }
        let _ = self.transition_to_field(start.0);
        self.core.history_last_kind = self.core.history_enabled.then_some(kind);
        self.set_cursor_position(start.1);
        self.vscode_clear_selection();
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
        true
    }
}
