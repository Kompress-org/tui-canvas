use super::{RowModel, TextView};
use crate::DataProvider;
use crate::canvas::state::SelectionState;
use crate::editor::{EditorCore, behavior::YankRegister, features::history::EditKind};

pub(crate) fn register_insert_text(register: &YankRegister, model: RowModel) -> String {
    match (model, register) {
        (RowModel::Fixed, YankRegister::Lines(rows) | YankRegister::Text(rows)) => {
            rows.concat().replace(['\r', '\n'], "")
        }
        (RowModel::Dynamic, YankRegister::Text(rows)) => rows.join("\n"),
        (RowModel::Dynamic, YankRegister::Lines(rows)) => format!("{}\n", rows.join("\n")),
    }
}

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn yank_register_insert_text(&self, model: RowModel) -> Option<String> {
        let register = self.behavior_state.yank().register()?;
        Some(register_insert_text(register, model))
    }

    pub(crate) fn insert_yank_register(&mut self, model: RowModel) -> bool {
        let Some(text) = self.yank_register_insert_text(model) else {
            return false;
        };
        self.insert_register_text(&text, model)
    }

    pub(crate) fn insert_register_text(&mut self, text: &str, model: RowModel) -> bool {
        if self.mode() != crate::canvas::modes::AppMode::Ins || self.current_field_is_computed() {
            return false;
        }
        if text.is_empty() {
            return false;
        }
        if model == RowModel::Fixed {
            let cursor = self.cursor_position();
            let _ = self.insert_text(text);
            return self.cursor_position() != cursor;
        }
        let (row, col) = self.cursor_pair();
        let (_, end) = self.insert_text_dynamic(row, col, text);
        self.move_cursor_to(end);
        true
    }

    pub(crate) fn replace_with_yanked(&mut self, model: RowModel) -> bool {
        let Some(register) = self.behavior_state.yank().register().cloned() else {
            return false;
        };
        let (lo, hi) = self.selection_endpoints();
        if hi.0 >= self.data_provider().field_count() {
            return false;
        }
        if let YankRegister::Lines(rows) = register {
            if rows.is_empty() {
                return false;
            }
            self.record_checkpoint(EditKind::Other);
            let last = match model {
                RowModel::Dynamic => {
                    let last = lo.0 + rows.len() - 1;
                    self.splice_rows_dynamic(lo.0, hi.0 - lo.0 + 1, rows);
                    last
                }
                RowModel::Fixed => {
                    let mut replacement = rows.into_iter();
                    let mut last = lo.0;
                    for row in lo.0..=hi.0 {
                        if self.field_is_editable(row) {
                            let value = replacement.next();
                            if value.is_some() {
                                last = row;
                            }
                            self.replace_field_value(row, value.unwrap_or_default());
                        }
                    }
                    last
                }
            };
            self.move_cursor_to((last, 0));
            self.ui_state.selection = SelectionState::Linewise { anchor_field: lo.0 };
            return true;
        }
        let YankRegister::Text(rows) = register else {
            unreachable!()
        };
        let inserted = match model {
            RowModel::Dynamic => rows.join("\n"),
            RowModel::Fixed => rows.concat().replace(['\r', '\n'], ""),
        };
        self.record_checkpoint(EditKind::Other);
        let length = inserted.chars().count();
        let last = match model {
            RowModel::Dynamic => {
                let includes_break = hi.1 == self.row_len(hi.0)
                    && hi.0 + 1 < self.data_provider().field_count()
                    && matches!(self.selection_state(), SelectionState::Characterwise { .. });
                let last_row = hi.0 + usize::from(includes_break);
                // Rebuild only the rows the selection covers.
                let (start, text) = {
                    let view = TextView::from_rows(self, lo.0..=last_row);
                    let slice = view.slice();
                    let start = view.index(lo);
                    let end = (view.index(hi) + 1).min(slice.len_chars());
                    let mut text = slice.slice(..start).to_string();
                    text.push_str(&inserted);
                    text.extend(slice.slice(end..).chars());
                    (start, text)
                };
                let result = TextView::from_text(&text, lo.0);
                let last = result.position(start + length.saturating_sub(1));
                self.splice_rows_dynamic(
                    lo.0,
                    last_row - lo.0 + 1,
                    text.split('\n').map(String::from).collect(),
                );
                last
            }
            RowModel::Fixed => {
                for row in lo.0..=hi.0 {
                    if !self.field_is_editable(row) {
                        continue;
                    }
                    let chars = self.row_chars(row);
                    let mut value = String::new();
                    if row == lo.0 {
                        value.extend(chars.iter().take(lo.1));
                        value.push_str(&inserted);
                    }
                    if row == hi.0 {
                        value.extend(chars.iter().skip(hi.1 + 1));
                    }
                    self.replace_field_value(row, value);
                }
                (lo.0, lo.1 + length.saturating_sub(1))
            }
        };
        self.select_object_span(lo, last);
        true
    }
}
