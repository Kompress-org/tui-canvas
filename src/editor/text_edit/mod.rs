// src/editor/text_edit/mod.rs
//! Pure text-editing commands shared by every editor surface (text area, text
//! form, text input) in both Helix and Vim: literal-character captures (`f`,
//! `t`, `r`, `ms`, …), find and repeat, replace, case changes, number
//! increment, trim, surround, bracket matching, and insert-mode word/line
//! deletes.
//!
//! The only structural difference between surfaces is the [`RowModel`]: a text
//! area's buffer is `Dynamic` (searches and pairs cross lines, edits may split
//! or join rows) while forms and inputs are `Fixed` (everything stays inside
//! the current field). Each command takes the row model as a parameter instead
//! of being reimplemented per surface.

#![cfg(feature = "keybindings")]

mod dispatch;
mod find;
mod insert_delete;
mod objects;
mod operator;
pub(crate) mod pending;
mod register;
mod selection;
mod surround;
mod transform;
mod view;

use std::ops::RangeInclusive;

use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::editor::EditorCore;
pub(crate) use crate::editor::rows::RowModel;
pub(crate) use register::register_insert_text;
pub(crate) use view::TextView;

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn cursor_pair(&self) -> (usize, usize) {
        (self.current_field(), self.cursor_position())
    }

    pub(crate) fn row_chars(&self, row: usize) -> Vec<char> {
        self.data_provider.field_value(row).chars().collect()
    }

    pub(crate) fn row_len(&self, row: usize) -> usize {
        self.data_provider.field_value(row).chars().count()
    }

    /// The rows a search or pair match may span under `model`: the whole
    /// buffer for a text area, only the current field for a form.
    pub(crate) fn scope_rows(&self, model: RowModel) -> Option<RangeInclusive<usize>> {
        let count = self.data_provider.field_count();
        if count == 0 {
            return None;
        }
        Some(match model {
            RowModel::Dynamic => 0..=count - 1,
            RowModel::Fixed => {
                let field = self.current_field().min(count - 1);
                field..=field
            }
        })
    }

    /// Move the cursor to `pos` without touching the selection. Insert mode may
    /// sit past the last char; other modes clamp onto it.
    pub(crate) fn move_cursor_to(&mut self, pos: (usize, usize)) {
        if pos.0 != self.current_field() {
            let _ = self.transition_to_field(pos.0);
        }
        let len = self.current_text().chars().count();
        let edit = self.ui_state.current_mode == AppMode::Ins;
        self.ui_state.set_cursor(pos.1, len, edit);
    }

    /// Write `rows` back starting at `first_row`, touching only changed rows.
    /// The row count must be unchanged.
    pub(crate) fn write_rows(&mut self, first_row: usize, rows: Vec<String>) {
        for (offset, row) in rows.into_iter().enumerate() {
            let field = first_row + offset;
            if self.data_provider.field_value(field) != row {
                self.replace_field_value(field, row);
            }
        }
    }

    /// Replace `old_count` rows at `first_row` with `rows`, growing or
    /// shrinking the buffer. Only valid for a [`RowModel::Dynamic`] buffer.
    pub(crate) fn splice_rows_dynamic(
        &mut self,
        first_row: usize,
        old_count: usize,
        rows: Vec<String>,
    ) {
        let mut content = self.data_provider.capture_content();
        let end = (first_row + old_count).min(content.len());
        content.splice(first_row..end, rows);
        if content.is_empty() {
            content.push(String::new());
        }
        self.data_provider.restore_content(&content);
    }
}
