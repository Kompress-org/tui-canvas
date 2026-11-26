// src/editor/text_edit/surround.rs
//! Pair commands: `mm`, `ms`, `md`, `mr`.

use std::ops::RangeInclusive;

use ropey::RopeSlice;

use super::{RowModel, TextView};
use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::{Position, SelectionState};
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
/// Streams forward from `open_idx` without allocating.
fn matching_close(text: RopeSlice<'_>, open_idx: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in (open_idx..).zip(text.chars_at(open_idx)) {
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
/// Streams backward from `close_idx` without allocating.
fn matching_open(text: RopeSlice<'_>, close_idx: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    let mut chars = text.chars_at(close_idx + 1);
    let mut i = close_idx + 1;
    while let Some(c) = chars.prev() {
        i -= 1;
        if c == close {
            depth += 1;
        } else if c == open {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// The nearest unmatched `open` before `cursor`, skipping nested pairs.
fn unmatched_open_before(
    text: RopeSlice<'_>,
    cursor: usize,
    open: char,
    close: char,
) -> Option<usize> {
    let mut depth = 0usize;
    let mut chars = text.chars_at(cursor);
    let mut i = cursor;
    while let Some(c) = chars.prev() {
        i -= 1;
        if c == close {
            depth += 1;
        } else if c == open {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

/// The innermost `(open, close)` pair enclosing `cursor` (a cursor on either
/// pair char counts as inside). Brackets track nesting; same-char pairs
/// (quotes) are paired in order from the start of `text`, so a cursor between
/// two quoted strings is not mistaken for being inside one.
pub(crate) fn find_enclosing_pair(
    text: RopeSlice<'_>,
    cursor: usize,
    open: char,
    close: char,
) -> Option<(usize, usize)> {
    let len = text.len_chars();
    if len == 0 {
        return None;
    }
    let cursor = cursor.min(len - 1);

    if open == close {
        let mut escaped = false;
        let mut pending = None;
        for (i, c) in text.chars().enumerate() {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == open {
                match pending.take() {
                    None if i > cursor => return None,
                    None => pending = Some(i),
                    Some(o) if cursor <= i => return Some((o, i)),
                    Some(_) => {}
                }
            }
        }
        return None;
    }

    let here = text.char(cursor);
    let open_idx = if here == open {
        cursor
    } else if here == close {
        matching_open(text, cursor, open, close)?
    } else {
        unmatched_open_before(text, cursor, open, close)?
    };
    let close_idx = matching_close(text, open_idx, open, close)?;
    (close_idx >= cursor).then_some((open_idx, close_idx))
}

/// Like [`find_enclosing_pair`], but walks outward `count` enclosing levels
/// for nested bracket pairs (`d2i(`). Quotes cannot nest, so `count` resolves
/// to the enclosing quote pair.
pub(super) fn find_enclosing_pair_nth(
    text: RopeSlice<'_>,
    cursor: usize,
    open: char,
    close: char,
    count: usize,
) -> Option<(usize, usize)> {
    let mut pair = find_enclosing_pair(text, cursor, open, close)?;
    if open == close {
        return Some(pair);
    }
    for _ in 1..count.max(1) {
        let open_idx = unmatched_open_before(text, pair.0, open, close)?;
        let close_idx = matching_close(text, open_idx, open, close)?;
        pair = (open_idx, close_idx);
    }
    Some(pair)
}

/// Where a position lands once the chars at `open` and `close` (with
/// `open < close`) are deleted: on the open char it lands on the first inner
/// char, on the close char on the last inner char, and elsewhere it follows
/// the text it was on. Columns are not clamped to the shortened rows.
fn remap_after_pair_delete(
    pos: (usize, usize),
    open: (usize, usize),
    close: (usize, usize),
) -> (usize, usize) {
    let removed_before = |p: (usize, usize)| {
        usize::from(open.0 == p.0 && open.1 < p.1) + usize::from(close.0 == p.0 && close.1 < p.1)
    };
    if pos == close {
        if close.0 == open.0 && close.1 == open.1 + 1 {
            // An empty pair collapses onto what followed it.
            return open;
        }
        if close.1 == 0 {
            // The last inner char is the previous row's line break.
            return (close.0 - 1, usize::MAX);
        }
        let before = (close.0, close.1 - 1);
        return (before.0, before.1 - removed_before(before));
    }
    (pos.0, pos.1 - removed_before(pos))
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
        for (row, col) in [(end.0, close_at), (start.0, open_at)] {
            let at = Position::new(row, col);
            self.log_edit(at, at, Position::new(row, col + 1));
        }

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
        let cursor = self.cursor_pair();
        let anchor = match self.selection_state() {
            SelectionState::Characterwise { anchor } => Some(*anchor),
            _ => None,
        };
        let (open_pos, close_pos, cursor, anchor, scanned) = {
            let view = TextView::from_rows(self, rows);
            let Some((o, c)) = find_enclosing_pair(view.slice(), view.index(cursor), open, close)
            else {
                return false;
            };
            let (open_pos, close_pos) = (view.position(o), view.position(c));
            // Positions in the scanned rows follow the edit (a column past
            // the row end first snaps onto its line break, as `index` does).
            let remap = |pos: (usize, usize)| {
                if view.contains_row(pos.0) {
                    let pos = view.position(view.index(pos));
                    remap_after_pair_delete(pos, open_pos, close_pos)
                } else {
                    pos
                }
            };
            let scanned = view.first_row()..=view.first_row() + view.row_count() - 1;
            (
                open_pos,
                close_pos,
                remap(cursor),
                anchor.map(remap),
                scanned,
            )
        };

        // Only the one or two rows holding the pair change. Remove the close
        // first so the open's column stays valid on a shared row.
        self.record_checkpoint(EditKind::Other);
        let remove_char = |line: &str, col: usize| -> String {
            line.chars()
                .enumerate()
                .filter_map(|(i, ch)| (i != col).then_some(ch))
                .collect()
        };
        let close_row = remove_char(self.data_provider.field_value(close_pos.0), close_pos.1);
        if close_pos.0 == open_pos.0 {
            self.replace_field_value(open_pos.0, remove_char(&close_row, open_pos.1));
        } else {
            self.replace_field_value(close_pos.0, close_row);
            let open_row = remove_char(self.data_provider.field_value(open_pos.0), open_pos.1);
            self.replace_field_value(open_pos.0, open_row);
        }
        for (row, col) in [close_pos, open_pos] {
            let at = Position::new(row, col);
            self.log_edit(at, Position::new(row, col + 1), at);
        }

        // Clamp remapped positions onto the shortened rows.
        let clamp = |core: &Self, pos: (usize, usize)| {
            if scanned.contains(&pos.0) {
                (pos.0, pos.1.min(core.row_len(pos.0).saturating_sub(1)))
            } else {
                pos
            }
        };
        let selection = match anchor {
            Some(anchor) => SelectionState::Characterwise {
                anchor: clamp(self, anchor),
            },
            None => self.selection_state().clone(),
        };
        let cursor = clamp(self, cursor);
        self.move_cursor_to(cursor);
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
        let cursor = self.cursor_pair();
        let (open_pos, close_pos) = {
            let view = TextView::from_rows(self, rows);
            let text = view.slice();
            let Some((o, c)) = find_enclosing_pair(text, view.index(cursor), from_open, from_close)
            else {
                return false;
            };
            if text.char(o) == to_open && text.char(c) == to_close {
                return false;
            }
            (view.position(o), view.position(c))
        };

        // Only the one or two rows holding the pair change.
        self.record_checkpoint(EditKind::Other);
        if open_pos.0 == close_pos.0 {
            let mut line = self.row_chars(open_pos.0);
            line[open_pos.1] = to_open;
            line[close_pos.1] = to_close;
            self.replace_field_value(open_pos.0, line.into_iter().collect());
        } else {
            for ((row, col), ch) in [(open_pos, to_open), (close_pos, to_close)] {
                let mut line = self.row_chars(row);
                if line[col] != ch {
                    line[col] = ch;
                    self.replace_field_value(row, line.into_iter().collect());
                }
            }
        }
        // Two one-for-one swaps: no position moves, so log them rather than
        // let a diff collapse every cursor between the pair.
        for (row, col) in [close_pos, open_pos] {
            let after = Position::new(row, col + 1);
            self.log_edit(Position::new(row, col), after, after);
        }
        true
    }

    /// `mm`: jump to the bracket matching the one under the cursor (across
    /// lines in a text area, within the field in a form). Replaces the
    /// selection in normal mode, extends it in select mode.
    pub(crate) fn match_brackets(&mut self, model: RowModel) {
        let Some(rows) = self.scope_rows(model) else {
            return;
        };
        let target = {
            let view = TextView::from_rows(self, rows);
            let text = view.slice();
            let cursor = view.index(self.cursor_pair());
            let Some(here) = text.get_char(cursor) else {
                return;
            };
            let target = if let Some(&(open, close)) = BRACKETS.iter().find(|(o, _)| *o == here) {
                matching_close(text, cursor, open, close)
            } else if let Some(&(open, close)) = BRACKETS.iter().find(|(_, c)| *c == here) {
                matching_open(text, cursor, open, close)
            } else {
                None
            };
            let Some(target) = target else {
                return;
            };
            view.position(target)
        };
        self.move_cursor_to(target);
        if self.ui_state.current_mode != AppMode::Sel {
            self.ui_state.selection = SelectionState::Characterwise { anchor: target };
        }
    }
}
