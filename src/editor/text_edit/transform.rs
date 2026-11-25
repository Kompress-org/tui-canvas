// src/editor/text_edit/transform.rs
//! In-place character transforms: `r`, `~`/`` ` ``/`` Alt-` ``, and
//! `Ctrl-a`/`Ctrl-x`.

use super::{RowModel, TextView};
use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;
use crate::editor::behavior::{CaseChange, KeybindingParadigm};
use crate::editor::features::history::EditKind;

impl<D: DataProvider> EditorCore<D> {
    /// Apply `map` to every char the selection covers. Line breaks inside the
    /// selection are kept (as in Helix). A `map` that produces `\n` splits rows,
    /// which only a [`RowModel::Dynamic`] buffer allows; a fixed form refuses.
    /// Returns whether the text changed.
    pub(crate) fn map_selection_chars(
        &mut self,
        model: RowModel,
        map: impl Fn(char) -> char,
    ) -> bool {
        if self.data_provider.field_count() == 0 {
            return false;
        }
        let (start, end) = self.selection_endpoints();
        let cursor = self.cursor_pair();
        let anchor = match self.selection_state() {
            SelectionState::Characterwise { anchor } => *anchor,
            _ => cursor,
        };
        // Map only the selected rows, then (if a mapped `\n` split rows) work
        // out where the cursor and anchor land in the new row layout: char
        // offsets are unchanged by a char-for-char map.
        let (text, old_rows, splits, cursor_idx, anchor_idx) = {
            let view = TextView::from_rows(self, start.0..=end.0);
            let len = view.len_chars();
            if len == 0 {
                return false;
            }
            let from = view.index(start);
            let to = view.index(end).min(len - 1);

            let mut text = String::with_capacity(len);
            let mut changed = false;
            let mut splits = false;
            for (i, c) in view.slice().chars().enumerate() {
                let mapped = if (from..=to).contains(&i) && c != '\n' {
                    map(c)
                } else {
                    c
                };
                changed |= mapped != c;
                splits |= mapped != c && mapped == '\n';
                text.push(mapped);
            }
            if !changed || (splits && model == RowModel::Fixed) {
                return false;
            }
            (
                text,
                view.row_count(),
                splits,
                view.index(cursor),
                view.index(anchor),
            )
        };

        self.record_checkpoint(EditKind::Other);
        let rows: Vec<String> = text.split('\n').map(String::from).collect();
        if !splits {
            self.write_rows(start.0, rows);
            return true;
        }

        // Rows were split: remap the cursor and anchor offsets through the new
        // row layout.
        let new_view = TextView::from_strs(rows.iter().map(String::as_str), start.0);
        let last_row = start.0 + new_view.row_count() - 1;
        let (cursor_new, anchor_new) = (
            new_view.clamp(new_view.position(cursor_idx)),
            new_view.clamp(new_view.position(anchor_idx)),
        );
        self.splice_rows_dynamic(start.0, old_rows, rows);
        let (new_cursor, selection) = match self.selection_state().clone() {
            SelectionState::Characterwise { .. } => (
                cursor_new,
                SelectionState::Characterwise { anchor: anchor_new },
            ),
            SelectionState::Linewise { anchor_field } => {
                let row = |field: usize| if field <= start.0 { start.0 } else { last_row };
                (
                    (row(cursor.0), 0),
                    SelectionState::Linewise {
                        anchor_field: row(anchor_field),
                    },
                )
            }
            SelectionState::None => (cursor_new, SelectionState::None),
        };
        self.move_cursor_to(new_cursor);
        self.ui_state.selection = selection;
        true
    }

    /// Helix `~`/`` ` ``/`` Alt-` ``: change the case of the selection in place.
    pub(crate) fn switch_case_selection(&mut self, case: CaseChange, model: RowModel) -> bool {
        self.map_selection_chars(model, |c| case.apply(c))
    }

    /// Helix `r<ch>`: replace every selected char with `ch`.
    pub(crate) fn replace_selection_with_char(&mut self, ch: char, model: RowModel) -> bool {
        self.map_selection_chars(model, |_| ch)
    }

    /// Vim visual `~` / `r<ch>`: transform the selection, then return to normal
    /// mode with the cursor at the selection start.
    pub(crate) fn map_visual_selection_vim(
        &mut self,
        model: RowModel,
        map: impl Fn(char) -> char,
    ) -> bool {
        let (start, _) = self.selection_endpoints();
        let edited = self.map_selection_chars(model, map);
        self.exit_highlight_mode_vim();
        self.move_cursor_to((start.0, start.1.min(self.row_len(start.0))));
        self.ui_state.selection = SelectionState::None;
        edited
    }

    /// Vim normal `~`: toggle the case of `count` chars from the cursor and
    /// step past them (staying on the line).
    pub(crate) fn toggle_case_chars_vim(&mut self, count: usize) -> bool {
        let field = self.current_field();
        let mut line = self.row_chars(field);
        let len = line.len();
        if len == 0 {
            return false;
        }
        let cursor = self.cursor_position().min(len - 1);
        let end = (cursor + count.max(1) - 1).min(len - 1);
        let mut changed = false;
        for c in &mut line[cursor..=end] {
            let toggled = CaseChange::Toggle.apply(*c);
            changed |= toggled != *c;
            *c = toggled;
        }
        if changed {
            self.record_checkpoint(EditKind::Other);
            self.replace_field_value(field, line.into_iter().collect());
        }
        let len = self.row_len(field);
        self.ui_state
            .set_cursor((end + 1).min(len.saturating_sub(1)), len, false);
        self.ui_state.selection = SelectionState::None;
        changed
    }

    /// Vim normal `r<ch>`: replace `count` chars under the cursor. Does nothing
    /// when fewer than `count` chars remain, like Vim. `r<Enter>` replaces them
    /// with one line break in a text area and is refused in a form.
    pub(crate) fn replace_chars_vim(&mut self, ch: char, count: usize, model: RowModel) -> bool {
        let field = self.current_field();
        let line = self.row_chars(field);
        let len = line.len();
        let cursor = self.cursor_position();
        let count = count.max(1);
        if len == 0 || cursor + count > len {
            return false;
        }
        let end = cursor + count - 1;

        if ch == '\n' {
            if model == RowModel::Fixed {
                return false;
            }
            self.record_checkpoint(EditKind::Other);
            let head: String = line[..cursor].iter().collect();
            let tail: String = line[end + 1..].iter().collect();
            self.splice_rows_dynamic(field, 1, vec![head, tail]);
            self.move_cursor_to((field + 1, 0));
            self.ui_state.selection = SelectionState::None;
            return true;
        }

        let mut new_line = line.clone();
        for c in &mut new_line[cursor..=end] {
            *c = ch;
        }
        let changed = new_line != line;
        if changed {
            self.record_checkpoint(EditKind::Other);
            self.replace_field_value(field, new_line.into_iter().collect());
        }
        // Vim leaves the cursor on the last replaced char.
        let len = self.row_len(field);
        self.ui_state.set_cursor(end, len, false);
        self.ui_state.selection = SelectionState::None;
        changed
    }

    /// `Ctrl-a`/`Ctrl-x`: add `delta * count` to the first integer that ends at
    /// or after the cursor on the current line. Helix selects the new number;
    /// Vim leaves the cursor on its last digit.
    pub(crate) fn change_number(&mut self, delta: i64, count: usize) -> bool {
        let field = self.current_field();
        let line = self.row_chars(field);
        let n = line.len();
        let cursor = self.cursor_position();

        let mut i = 0;
        while i < n {
            if !line[i].is_ascii_digit() {
                i += 1;
                continue;
            }
            let mut end = i;
            while end + 1 < n && line[end + 1].is_ascii_digit() {
                end += 1;
            }
            if end < cursor {
                i = end + 1;
                continue;
            }
            let negative = i > 0 && line[i - 1] == '-';
            let num_start = if negative { i - 1 } else { i };
            let text: String = line[num_start..=end].iter().collect();
            let Ok(value) = text.parse::<i64>() else {
                return false;
            };
            let new_value = value.saturating_add(delta.saturating_mul(count.max(1) as i64));
            let new_text = new_value.to_string();
            let mut new_line: Vec<char> = Vec::with_capacity(n);
            new_line.extend_from_slice(&line[..num_start]);
            new_line.extend(new_text.chars());
            new_line.extend_from_slice(&line[end + 1..]);

            self.record_checkpoint(EditKind::Other);
            self.replace_field_value(field, new_line.into_iter().collect());
            let new_end = num_start + new_text.chars().count() - 1;
            let len = self.row_len(field);
            let edit = self.ui_state.current_mode == AppMode::Ins;
            self.ui_state.set_cursor(new_end, len, edit);
            self.ui_state.selection = if self.keybinding_paradigm() == KeybindingParadigm::Helix {
                SelectionState::Characterwise {
                    anchor: (field, num_start),
                }
            } else if self.ui_state.current_mode == AppMode::Sel {
                self.ui_state.selection.clone()
            } else {
                SelectionState::None
            };
            return true;
        }
        false
    }
}
