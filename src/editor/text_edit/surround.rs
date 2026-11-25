// src/editor/text_edit/surround.rs
//! Pair commands: `mm`, `ms`, `md`, `mr`.

use std::ops::RangeInclusive;

use super::{FlatText, RowModel};
use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;
use crate::editor::features::history::EditKind;

const BRACKETS: &[(char, char)] = &[('(', ')'), ('[', ']'), ('{', '}'), ('<', '>')];

/// Map a typed char to its surround pair (open, close). Bracket-likes mirror;
/// everything else (quotes included) surrounds with the literal char.
pub(crate) fn surround_pair(ch: char) -> (char, char) {
    BRACKETS
        .iter()
        .copied()
        .find(|(open, close)| *open == ch || *close == ch)
        .unwrap_or((ch, ch))
}

/// Index of the `close` matching the `open` at `open_idx`, tracking nesting.
fn matching_close(chars: &[char], open_idx: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (i, &c) in chars.iter().enumerate().skip(open_idx) {
        if c == open {
            depth += 1;
        } else if c == close {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// Index of the `open` matching the `close` at `close_idx`, tracking nesting.
fn matching_open(chars: &[char], close_idx: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for i in (0..=close_idx).rev() {
        if chars[i] == close {
            depth += 1;
        } else if chars[i] == open {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// The innermost `(open, close)` pair enclosing `cursor` (a cursor on either
/// pair char counts as inside). Brackets track nesting; same-char pairs
/// (quotes) are paired in order from the start of `chars`, so a cursor between
/// two quoted strings is not mistaken for being inside one.
pub(crate) fn find_enclosing_pair(
    chars: &[char],
    cursor: usize,
    open: char,
    close: char,
) -> Option<(usize, usize)> {
    if chars.is_empty() {
        return None;
    }
    let cursor = cursor.min(chars.len() - 1);

    if open == close {
        let quotes: Vec<usize> = (0..chars.len()).filter(|&i| chars[i] == open).collect();
        return quotes
            .chunks_exact(2)
            .map(|pair| (pair[0], pair[1]))
            .find(|&(o, c)| o <= cursor && cursor <= c);
    }

    let open_idx = if chars[cursor] == open {
        cursor
    } else if chars[cursor] == close {
        matching_open(chars, cursor, open, close)?
    } else {
        let mut depth = 0usize;
        let mut found = None;
        for i in (0..cursor).rev() {
            if chars[i] == close {
                depth += 1;
            } else if chars[i] == open {
                if depth == 0 {
                    found = Some(i);
                    break;
                }
                depth -= 1;
            }
        }
        found?
    };
    let close_idx = matching_close(chars, open_idx, open, close)?;
    (close_idx >= cursor).then_some((open_idx, close_idx))
}

impl<D: DataProvider> EditorCore<D> {
    /// The rows a pair for `open`/`close` may span: brackets search the whole
    /// buffer of a text area (only the field of a form); quotes stay on the
    /// current line so a stray quote elsewhere cannot skew the pairing.
    fn pair_scope(
        &self,
        open: char,
        close: char,
        model: RowModel,
    ) -> Option<RangeInclusive<usize>> {
        let model = if open == close {
            RowModel::Fixed
        } else {
            model
        };
        self.scope_rows(model)
    }

    /// `ms<ch>`: wrap the selection (any shape) in the pair for `ch`.
    pub(crate) fn surround_add(&mut self, ch: char) -> bool {
        if ch == '\n' || self.data_provider.field_count() == 0 {
            return false;
        }
        let (open, close) = surround_pair(ch);
        let (start, end) = self.selection_endpoints();
        let mut rows: Vec<Vec<char>> = (start.0..=end.0).map(|row| self.row_chars(row)).collect();

        // Insert the close first so the open insert doesn't shift it.
        let last = rows.len() - 1;
        let close_at = (end.1 + 1).min(rows[last].len());
        rows[last].insert(close_at, close);
        let open_at = start.1.min(rows[0].len());
        rows[0].insert(open_at, open);

        self.record_checkpoint(EditKind::Other);
        self.write_rows(
            start.0,
            rows.into_iter().map(|r| r.into_iter().collect()).collect(),
        );

        // The open char shifts everything at/after it on the start row.
        let bump = |pos: (usize, usize)| {
            if pos.0 == start.0 && pos.1 >= open_at {
                (pos.0, pos.1 + 1)
            } else {
                pos
            }
        };
        let cursor = self.cursor_pair();
        let selection = match self.selection_state().clone() {
            SelectionState::Characterwise { anchor } => SelectionState::Characterwise {
                anchor: bump(anchor),
            },
            other => other,
        };
        self.move_cursor_to(bump(cursor));
        self.ui_state.selection = selection;
        true
    }

    /// `md<ch>`: delete the innermost pair for `ch` enclosing the cursor.
    pub(crate) fn surround_delete(&mut self, ch: char, model: RowModel) -> bool {
        if ch == '\n' {
            return false;
        }
        let (open, close) = surround_pair(ch);
        let Some(rows) = self.pair_scope(open, close, model) else {
            return false;
        };
        let flat = FlatText::from_rows(self, rows);
        let cursor = self.cursor_pair();
        let Some((o, c)) = find_enclosing_pair(flat.chars(), flat.index(cursor), open, close)
        else {
            return false;
        };

        let mut chars = flat.chars().to_vec();
        chars.remove(c);
        chars.remove(o);
        self.record_checkpoint(EditKind::Other);
        let first_row = flat.position(0).0;
        self.write_rows(first_row, FlatText::into_rows(&chars));

        // Shift positions past the removed chars. A position on the open char
        // lands on the first inner char; one on the close char lands on the
        // last inner char.
        let new_flat = FlatText::from_chars(chars, first_row);
        let shift = |f: usize| {
            if f <= o {
                f
            } else if f < c {
                f - 1
            } else if f == c {
                if c > o + 1 { c - 2 } else { o }
            } else {
                f - 2
            }
        };
        let remap = |pos: (usize, usize)| {
            if flat.contains_row(pos.0) {
                new_flat.clamp(new_flat.position(shift(flat.index(pos))))
            } else {
                pos
            }
        };
        let selection = match self.selection_state().clone() {
            SelectionState::Characterwise { anchor } => SelectionState::Characterwise {
                anchor: remap(anchor),
            },
            other => other,
        };
        self.move_cursor_to(remap(cursor));
        self.ui_state.selection = selection;
        true
    }

    /// `mr<from><to>`: replace the innermost `from` pair enclosing the cursor
    /// with the `to` pair.
    pub(crate) fn surround_replace(&mut self, from: char, to: char, model: RowModel) -> bool {
        if from == '\n' || to == '\n' {
            return false;
        }
        let (from_open, from_close) = surround_pair(from);
        let (to_open, to_close) = surround_pair(to);
        let Some(rows) = self.pair_scope(from_open, from_close, model) else {
            return false;
        };
        let flat = FlatText::from_rows(self, rows);
        let cursor = flat.index(self.cursor_pair());
        let Some((o, c)) = find_enclosing_pair(flat.chars(), cursor, from_open, from_close) else {
            return false;
        };
        let mut chars = flat.chars().to_vec();
        chars[o] = to_open;
        chars[c] = to_close;
        if chars == flat.chars() {
            return false;
        }
        self.record_checkpoint(EditKind::Other);
        let first_row = flat.position(0).0;
        self.write_rows(first_row, FlatText::into_rows(&chars));
        true
    }

    /// `mm`: jump to the bracket matching the one under the cursor (across
    /// lines in a text area, within the field in a form). Replaces the
    /// selection in normal mode, extends it in select mode.
    pub(crate) fn match_brackets(&mut self, model: RowModel) {
        let Some(rows) = self.scope_rows(model) else {
            return;
        };
        let flat = FlatText::from_rows(self, rows);
        let cursor = flat.index(self.cursor_pair());
        let Some(&here) = flat.chars().get(cursor) else {
            return;
        };
        let target = if let Some(&(open, close)) = BRACKETS.iter().find(|(o, _)| *o == here) {
            matching_close(flat.chars(), cursor, open, close)
        } else if let Some(&(open, close)) = BRACKETS.iter().find(|(_, c)| *c == here) {
            matching_open(flat.chars(), cursor, open, close)
        } else {
            None
        };
        let Some(target) = target else {
            return;
        };
        let target = flat.position(target);
        self.move_cursor_to(target);
        if self.ui_state.current_mode != AppMode::Sel {
            self.ui_state.selection = SelectionState::Characterwise { anchor: target };
        }
    }
}
