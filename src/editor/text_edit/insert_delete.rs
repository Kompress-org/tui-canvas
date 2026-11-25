// src/editor/text_edit/insert_delete.rs
//! Insert-mode deletes: `Ctrl-w`/`Alt-Backspace`, `Ctrl-u`, `Alt-d`/`Alt-Delete`.
//! At a row edge a text area joins with the neighbouring row; a form stops at
//! the field boundary.

use super::RowModel;
use crate::DataProvider;
use crate::canvas::actions::movement::word::{find_next_word_start, find_prev_word_start};
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;
use crate::editor::features::history::EditKind;

impl<D: DataProvider> EditorCore<D> {
    /// Remove chars `[from, to)` of the current row and leave the cursor at
    /// `from`.
    fn delete_row_span(&mut self, from: usize, to: usize) -> bool {
        if from >= to {
            return false;
        }
        let field = self.current_field();
        let kept: String = self
            .data_provider
            .field_value(field)
            .chars()
            .enumerate()
            .filter(|(i, _)| *i < from || *i >= to)
            .map(|(_, c)| c)
            .collect();
        self.record_checkpoint(EditKind::Delete);
        self.replace_field_value(field, kept);
        self.move_cursor_to((field, from));
        true
    }

    /// Join row `upper` with the row below it, leaving the cursor at the seam.
    /// Only valid for a [`RowModel::Dynamic`] buffer.
    pub(crate) fn join_rows_dynamic(&mut self, upper: usize) -> bool {
        if upper + 1 >= self.data_provider.field_count() {
            return false;
        }
        let seam = self.row_len(upper);
        let joined = format!(
            "{}{}",
            self.data_provider.field_value(upper),
            self.data_provider.field_value(upper + 1)
        );
        self.record_checkpoint(EditKind::Delete);
        self.splice_rows_dynamic(upper, 2, vec![joined]);
        self.move_cursor_to((upper, seam));
        self.ui_state.selection = SelectionState::None;
        true
    }

    /// At column 0 of a text area, join with the previous row.
    fn join_with_previous_row(&mut self, model: RowModel) -> bool {
        let field = self.current_field();
        model == RowModel::Dynamic && field > 0 && self.join_rows_dynamic(field - 1)
    }

    /// `Ctrl-w` / `Alt-Backspace`: delete the word before the cursor.
    pub(crate) fn delete_word_backward(&mut self, model: RowModel) -> bool {
        let cursor = self
            .cursor_position()
            .min(self.current_text().chars().count());
        if cursor == 0 {
            return self.join_with_previous_row(model);
        }
        let start = find_prev_word_start(self.current_text(), cursor).min(cursor);
        self.delete_row_span(start, cursor)
    }

    /// `Ctrl-u`: delete from the line start to the cursor.
    pub(crate) fn delete_to_line_start(&mut self, model: RowModel) -> bool {
        let cursor = self
            .cursor_position()
            .min(self.current_text().chars().count());
        if cursor == 0 {
            return self.join_with_previous_row(model);
        }
        self.delete_row_span(0, cursor)
    }

    /// `Alt-d` / `Alt-Delete`: delete the word after the cursor.
    pub(crate) fn delete_word_forward(&mut self, model: RowModel) -> bool {
        let len = self.current_text().chars().count();
        let cursor = self.cursor_position();
        if cursor >= len {
            let field = self.current_field();
            return model == RowModel::Dynamic && self.join_rows_dynamic(field);
        }
        let end = find_next_word_start(self.current_text(), cursor)
            .max(cursor + 1)
            .min(len);
        self.delete_row_span(cursor, end)
    }
}
