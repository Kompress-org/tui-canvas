// src/editor/rows/fixed.rs
//! Fixed-row operations (text forms). The row count never changes: deleting a
//! selection clears the affected slots in place and pasting writes into existing
//! slots. Nothing here shifts later rows or creates new ones.

use crate::DataProvider;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;
use crate::editor::features::history::EditKind;

impl<D: DataProvider> EditorCore<D> {
    /// Delete the active selection, clearing slots in place. Returns `true` if
    /// anything changed.
    pub(crate) fn delete_selection_once_fixed(&mut self, yank: bool) -> bool {
        match self.selection_state().clone() {
            SelectionState::Linewise { anchor_field } => {
                let current = self.current_field();
                let start = anchor_field.min(current);
                let field_count = self.data_provider().field_count();
                if field_count == 0 || start >= field_count {
                    return false;
                }
                let end = anchor_field.max(current).min(field_count - 1);

                if yank {
                    let lines: Vec<String> = (start..=end)
                        .filter(|i| self.field_is_visible(*i))
                        .map(|i| self.data_provider().field_value(i).to_string())
                        .collect();
                    self.behavior_state.yank_mut().set_line_register(lines);
                }
                self.record_checkpoint(EditKind::Delete);

                let visible_fields = (start..=end)
                    .filter(|i| self.field_is_visible(*i))
                    .collect::<Vec<_>>();
                for i in visible_fields {
                    self.replace_field_value(i, String::new());
                }
                let _ = self.transition_to_field(start);
                self.move_line_start();
                // Drop the now-stale anchor; the caller re-establishes a
                // collapsed selection at the cursor.
                self.ui_state.selection = SelectionState::None;
                true
            }
            SelectionState::Characterwise { anchor } => {
                let cursor = (self.current_field(), self.cursor_position());
                if anchor == cursor {
                    return self.delete_primary_character_fixed(yank);
                }
                let start = anchor.min(cursor);
                let end = anchor.max(cursor);
                let field_count = self.data_provider().field_count();
                if start.0 >= field_count || end.0 >= field_count {
                    return false;
                }

                if yank {
                    let lines = (start.0..=end.0)
                        .filter(|field| self.field_is_visible(*field))
                        .map(|field| self.data_provider().field_value(field).to_string())
                        .collect::<Vec<_>>();
                    if lines.is_empty() {
                        return false;
                    }
                    let yanked = Self::extract_characterwise_text_core(
                        &lines,
                        (0, start.1),
                        (lines.len() - 1, end.1),
                    );
                    self.behavior_state.yank_mut().set_text_register(yanked);
                }
                self.record_checkpoint(EditKind::Delete);

                if start.0 == end.0 {
                    let kept = Self::remove_char_range(
                        self.data_provider().field_value(start.0),
                        start.1,
                        end.1,
                    );
                    self.replace_field_value(start.0, kept);
                } else {
                    // Keep every row: trim the head row's tail, clear interior
                    // rows, trim the tail row's head. No merge.
                    let first: String = self
                        .data_provider()
                        .field_value(start.0)
                        .chars()
                        .take(start.1)
                        .collect();
                    self.replace_field_value(start.0, first);
                    let visible_fields = (start.0 + 1..end.0)
                        .filter(|i| self.field_is_visible(*i))
                        .collect::<Vec<_>>();
                    for i in visible_fields {
                        self.replace_field_value(i, String::new());
                    }
                    let last: String = self
                        .data_provider()
                        .field_value(end.0)
                        .chars()
                        .skip(end.1 + 1)
                        .collect();
                    self.replace_field_value(end.0, last);
                }

                let _ = self.transition_to_field(start.0);
                self.set_cursor_position(start.1);
                self.ui_state.selection = SelectionState::None;
                true
            }
            SelectionState::None => self.delete_primary_character_fixed(yank),
        }
    }

    /// Delete the character under the cursor. At end-of-field this does nothing
    /// (a fixed row is never pulled up into another).
    pub(crate) fn delete_primary_character_fixed(&mut self, yank: bool) -> bool {
        let field = self.current_field();
        let col = self.cursor_position();
        let current = self.current_text().to_string();
        if col >= current.chars().count() {
            return false;
        }

        if yank {
            let ch: String = current.chars().skip(col).take(1).collect();
            self.behavior_state.yank_mut().set_text_register(vec![ch]);
        }
        self.record_checkpoint(EditKind::Delete);
        let kept = Self::remove_char_range(&current, col, col);
        self.replace_field_value(field, kept);
        self.set_cursor_position(col);
        true
    }

    /// Paste whole rows from the line register into the existing slots, starting
    /// at field `at` (or the next one, `after`). Clamped to the row count;
    /// nothing shifts. Returns the `(first, last)` written fields.
    pub(crate) fn paste_lines_fixed(
        &mut self,
        at: usize,
        after: bool,
        count: usize,
        lines: Vec<String>,
    ) -> Option<(usize, usize)> {
        if lines.is_empty() {
            return None;
        }
        let fields = (0..self.data_provider().field_count())
            .filter(|field| self.field_is_editable(*field))
            .collect::<Vec<_>>();
        if fields.is_empty() {
            return None;
        }
        let current_position = fields.iter().position(|field| *field == at)?;
        let start_position = current_position + usize::from(after);
        let &start = fields.get(start_position)?;

        self.record_checkpoint(EditKind::Other);
        let repeat = count.max(1);
        let mut offset = 0;
        let mut last = start;
        for _ in 0..repeat {
            for line in &lines {
                let Some(&field) = fields.get(start_position + offset) else {
                    break;
                };
                self.replace_field_value(field, line.clone());
                last = field;
                offset += 1;
            }
        }
        let _ = self.transition_to_field(start);
        self.move_line_start();
        Some((start, last))
    }

    /// Insert register text at `(field, col)`, distributing extra lines across
    /// the following slots in place. Returns where the pasted text starts and
    /// the cursor landing position just past its last char.
    pub(crate) fn insert_text_fixed(
        &mut self,
        field: usize,
        col: usize,
        text: &str,
    ) -> ((usize, usize), (usize, usize)) {
        let fields = (0..self.data_provider().field_count())
            .filter(|field| self.field_is_editable(*field))
            .collect::<Vec<_>>();
        if fields.is_empty() {
            return ((field, col), (field, col));
        }
        let field_position = fields
            .iter()
            .position(|candidate| *candidate == field)
            .unwrap_or_default();
        let field = fields[field_position];

        self.record_checkpoint(EditKind::Other);
        let current = self.data_provider().field_value(field).to_string();
        let col = col.min(current.chars().count());
        let prefix: String = current.chars().take(col).collect();
        let suffix: String = current.chars().skip(col).collect();
        let parts: Vec<&str> = text.split('\n').collect();

        if parts.len() == 1 {
            self.replace_field_value(field, format!("{prefix}{}{suffix}", parts[0]));
            return (
                (field, col),
                (field, col.saturating_add(parts[0].chars().count())),
            );
        }

        let available = fields.len() - field_position;
        let last_offset = parts.len().min(available).saturating_sub(1);
        self.replace_field_value(field, format!("{prefix}{}", parts[0]));

        let mut target = (field, col.saturating_add(parts[0].chars().count()));
        for (offset, part) in parts.iter().enumerate().skip(1) {
            let Some(&next_field) = fields.get(field_position + offset) else {
                break;
            };
            let value = if offset == last_offset {
                format!("{part}{suffix}")
            } else {
                (*part).to_string()
            };
            self.replace_field_value(next_field, value);
            target = (next_field, part.chars().count());
        }

        // Only the first row fit: re-attach the suffix to it.
        if last_offset == 0 {
            self.replace_field_value(field, format!("{prefix}{}{suffix}", parts[0]));
        }
        ((field, col), target)
    }
}
