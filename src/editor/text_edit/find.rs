// src/editor/text_edit/find.rs
//! `f`/`F`/`t`/`T` and their repeats (Helix `Alt-.`, Vim `;`/`,`).

use ropey::RopeSlice;

use super::{RowModel, TextView};
use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;
use crate::editor::behavior::HelixFind;

/// Char index of the `n`-th char at or after `pos` that `accept(index, char)`
/// takes, streaming forward with [`RopeSlice::chars_at`] (Helix's
/// `find_nth_next`, with a predicate that also sees the index).
pub(crate) fn find_nth_next(
    text: RopeSlice<'_>,
    pos: usize,
    n: usize,
    mut accept: impl FnMut(usize, char) -> bool,
) -> Option<usize> {
    if pos >= text.len_chars() || n == 0 {
        return None;
    }
    let mut remaining = n;
    for (idx, ch) in (pos..).zip(text.chars_at(pos)) {
        if accept(idx, ch) {
            remaining -= 1;
            if remaining == 0 {
                return Some(idx);
            }
        }
    }
    None
}

/// Char index of the `n`-th char before `pos` that `accept(index, char)`
/// takes, streaming backward with [`RopeSlice::chars_at`] (Helix's
/// `find_nth_prev`, with a predicate that also sees the index).
pub(crate) fn find_nth_prev(
    text: RopeSlice<'_>,
    pos: usize,
    n: usize,
    mut accept: impl FnMut(usize, char) -> bool,
) -> Option<usize> {
    if pos == 0 || pos > text.len_chars() || n == 0 {
        return None;
    }
    let mut chars = text.chars_at(pos);
    let mut idx = pos;
    let mut remaining = n;
    while let Some(ch) = chars.prev() {
        idx -= 1;
        if accept(idx, ch) {
            remaining -= 1;
            if remaining == 0 {
                return Some(idx);
            }
        }
    }
    None
}

impl<D: DataProvider> EditorCore<D> {
    /// Helix `f`/`F`/`t`/`T`: select from the cursor to (or up to) the
    /// `count`-th `ch`, replacing the selection in normal mode and extending it
    /// in select mode.
    ///
    /// A text area searches across lines (a typed `Enter` matches the line
    /// break); a form stays inside the current field. A target that would not
    /// move the cursor — `t` with the match right next to it, or a match on a
    /// line break the cursor already sits before — is skipped (and not
    /// counted), so repeating with `Alt-.` always advances to the next match.
    pub(crate) fn find_char_helix(&mut self, find: HelixFind, model: RowModel) {
        let HelixFind { find, count } = find;
        let cursor_pos = self.cursor_pair();
        let target = {
            let Some(view) = TextView::from_scope(self, model) else {
                return;
            };
            let cursor = view.index(cursor_pos);
            let target_of = |hit: usize| {
                let idx = match (find.till, find.forward) {
                    (false, _) => hit,
                    (true, true) => hit - 1,
                    (true, false) => hit + 1,
                };
                view.clamp(view.position(idx))
            };
            let accept = |idx: usize, c: char| c == find.ch && target_of(idx) != cursor_pos;
            let hit = if find.forward {
                find_nth_next(view.slice(), cursor + 1, count, accept)
            } else {
                find_nth_prev(view.slice(), cursor, count, accept)
            };
            let Some(hit) = hit else {
                return;
            };
            target_of(hit)
        };

        let anchor = if self.ui_state.current_mode == AppMode::Sel {
            match self.selection_state().clone() {
                SelectionState::Characterwise { anchor } => anchor,
                SelectionState::Linewise { anchor_field } => {
                    // Keep the whole anchor line selected: anchor at the edge
                    // of the anchor line facing away from the new head.
                    let at_start = match anchor_field.cmp(&cursor_pos.0) {
                        std::cmp::Ordering::Less => true,
                        std::cmp::Ordering::Greater => false,
                        std::cmp::Ordering::Equal => target >= cursor_pos,
                    };
                    if at_start {
                        (anchor_field, 0)
                    } else {
                        (anchor_field, self.row_len(anchor_field).saturating_sub(1))
                    }
                }
                SelectionState::None => cursor_pos,
            }
        } else {
            cursor_pos
        };
        self.move_cursor_to(target);
        self.ui_state.selection = SelectionState::Characterwise { anchor };
    }

    /// Helix `Alt-.`: repeat the last find/till.
    pub(crate) fn repeat_last_find_helix(&mut self, model: RowModel) {
        if let Some(find) = self.behavior_state.pending().helix_last_find {
            self.find_char_helix(find, model);
        }
    }

    /// Vim `f`/`F`/`t`/`T`: move to the `count`-th `ch` on the current line
    /// (Vim never crosses lines). In visual mode the selection head follows.
    /// `repeat` (from `;`/`,`) skips a match right next to the cursor for a
    /// till, so a repeated `t` advances instead of sticking. Returns whether
    /// a match was found, even when the till motion leaves the cursor in place.
    pub(crate) fn find_char_vim(
        &mut self,
        ch: char,
        till: bool,
        forward: bool,
        count: usize,
        repeat: bool,
    ) -> bool {
        let field = self.current_field();
        let count = count.max(1);
        let (len, cursor, pos) = {
            let view = TextView::from_rows(self, field..=field);
            let line = view.slice();
            let len = line.len_chars();
            let cursor = self.cursor_position().min(len.saturating_sub(1));

            let mut start = cursor;
            if till && repeat {
                let adjacent = if forward {
                    cursor + 1
                } else {
                    cursor.wrapping_sub(1)
                };
                if line.get_char(adjacent) == Some(ch) {
                    start = adjacent;
                }
            }
            let is_ch = |_: usize, c: char| c == ch;
            let pos = if forward {
                match find_nth_next(line, start + 1, count, is_ch) {
                    Some(hit) if till => hit - 1,
                    Some(hit) => hit,
                    None => return false,
                }
            } else {
                match find_nth_prev(line, start, count, is_ch) {
                    Some(hit) if till => hit + 1,
                    Some(hit) => hit,
                    None => return false,
                }
            };
            (len, cursor, pos)
        };
        if pos == cursor {
            return true;
        }

        self.ui_state.set_cursor(pos, len, false);
        if self.ui_state.current_mode == AppMode::Sel {
            if matches!(self.ui_state.selection, SelectionState::None) {
                self.ui_state.selection = SelectionState::Characterwise {
                    anchor: (field, cursor),
                };
            }
        } else {
            self.ui_state.selection = SelectionState::None;
        }
        true
    }

    /// Vim `;` (and `,` with `reverse`): repeat the last find. Returns the
    /// direction of a successful repeat, or `None` if it found no match.
    pub(crate) fn repeat_last_find_vim(&mut self, reverse: bool, count: usize) -> Option<bool> {
        let find = self.behavior_state.pending().vim_last_find?;
        let forward = find.forward != reverse;
        self.find_char_vim(find.ch, find.till, forward, count, true)
            .then_some(forward)
    }
}
