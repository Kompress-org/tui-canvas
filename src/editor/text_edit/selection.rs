// src/editor/text_edit/selection.rs
//! Selection reshaping: `%`, `_`, `gs`, `Alt-:`.

use super::{RowModel, TextView};
use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;

impl<D: DataProvider> EditorCore<D> {
    /// `%`: select the whole buffer in a text area, or the whole current field
    /// in a form (so `%d`/`%y` act on the active field only).
    pub(crate) fn select_all(&mut self, model: RowModel) {
        let Some(rows) = self.scope_rows(model) else {
            return;
        };
        let (first, last) = (*rows.start(), *rows.end());
        let len = self.row_len(last);
        self.move_cursor_to((last, len.saturating_sub(1)));
        self.ui_state.selection = SelectionState::Characterwise { anchor: (first, 0) };
    }

    /// `_`: shrink the selection to exclude leading and trailing whitespace
    /// (line breaks and blank lines included), keeping its direction. A
    /// linewise selection becomes the characterwise span of its content. An
    /// all-whitespace selection is left unchanged.
    pub(crate) fn trim_selection(&mut self) {
        if self.data_provider.field_count() == 0 {
            return;
        }
        let cursor = self.cursor_pair();
        let forward = match self.selection_state() {
            SelectionState::Characterwise { anchor } => cursor >= *anchor,
            SelectionState::Linewise { anchor_field } => cursor.0 >= *anchor_field,
            SelectionState::None => true,
        };
        let (start, end) = self.selection_endpoints();
        let (from, to) = {
            let view = TextView::from_rows(self, start.0..=end.0);
            let text = view.slice();
            let len = text.len_chars();
            if len == 0 {
                return;
            }
            let mut from = view.index(start);
            let mut to = view.index(end).min(len - 1);
            for ch in text.chars_at(from) {
                if from > to || !ch.is_whitespace() {
                    break;
                }
                from += 1;
            }
            let mut back = text.chars_at(to + 1);
            while to > from && back.prev().is_some_and(char::is_whitespace) {
                to -= 1;
            }
            if from > to || text.char(from).is_whitespace() {
                return;
            }
            (view.position(from), view.position(to))
        };
        let (anchor, head) = if forward { (from, to) } else { (to, from) };
        self.move_cursor_to(head);
        self.ui_state.selection = SelectionState::Characterwise { anchor };
    }

    /// `gs`: go to the first non-whitespace char of the line, replacing the
    /// selection (normal) or extending it (select mode).
    pub(crate) fn goto_first_nonwhitespace_helix(&mut self) {
        let field = self.current_field();
        let target = self
            .row_chars(field)
            .iter()
            .position(|c| !c.is_whitespace())
            .unwrap_or(0);
        self.move_cursor_to((field, target));
        if self.ui_state.current_mode != AppMode::Sel {
            self.ui_state.selection = SelectionState::Characterwise {
                anchor: (field, target),
            };
        }
    }

    /// `Alt-:`: make the selection face forward (anchor before head).
    pub(crate) fn ensure_selection_forward_helix(&mut self) {
        let cursor = self.cursor_pair();
        match self.selection_state().clone() {
            SelectionState::Characterwise { anchor } if cursor < anchor => {
                self.move_cursor_to(anchor);
                self.ui_state.selection = SelectionState::Characterwise { anchor: cursor };
            }
            SelectionState::Linewise { anchor_field } if cursor.0 < anchor_field => {
                self.move_cursor_to((anchor_field, cursor.1));
                self.ui_state.selection = SelectionState::Linewise {
                    anchor_field: cursor.0,
                };
            }
            _ => {}
        }
    }
}
