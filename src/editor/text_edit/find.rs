// src/editor/text_edit/find.rs
//! `f`/`F`/`t`/`T` and their repeats (Helix `Alt-.`, Vim `;`/`,`).

use super::{FlatText, RowModel};
use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;
use crate::editor::behavior::CharFind;

impl<D: DataProvider> EditorCore<D> {
    /// Helix `f`/`F`/`t`/`T`: select from the cursor to (or up to) `ch`,
    /// replacing the selection in normal mode and extending it in select mode.
    ///
    /// A text area searches across lines (a typed `Enter` matches the line
    /// break); a form stays inside the current field. A target that would not
    /// move the cursor — `t` with the match right next to it, or a match on a
    /// line break the cursor already sits before — is skipped, so repeating
    /// with `Alt-.` always advances to the next match.
    pub(crate) fn find_char_helix(&mut self, find: CharFind, model: RowModel) {
        let Some(rows) = self.scope_rows(model) else {
            return;
        };
        let flat = FlatText::from_rows(self, rows);
        let cursor_pos = self.cursor_pair();
        let cursor = flat.index(cursor_pos);
        let chars = flat.chars();

        let hits: Vec<usize> = if find.forward {
            ((cursor + 1)..chars.len())
                .filter(|&i| chars[i] == find.ch)
                .collect()
        } else {
            (0..cursor).rev().filter(|&i| chars[i] == find.ch).collect()
        };
        let target = hits.into_iter().find_map(|hit| {
            let idx = match (find.till, find.forward) {
                (false, _) => hit,
                (true, true) => hit - 1,
                (true, false) => hit + 1,
            };
            let pos = flat.clamp(flat.position(idx));
            (pos != cursor_pos).then_some(pos)
        });
        let Some(target) = target else {
            return;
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
        let line = self.row_chars(field);
        let len = line.len();
        let cursor = self.cursor_position().min(len.saturating_sub(1));
        let count = count.max(1);

        let mut pos = cursor;
        if till && repeat {
            if forward && cursor + 1 < len && line[cursor + 1] == ch {
                pos = cursor + 1;
            } else if !forward && cursor > 0 && line[cursor - 1] == ch {
                pos = cursor - 1;
            }
        }
        if forward {
            for _ in 0..count {
                match ((pos + 1)..len).find(|&j| line[j] == ch) {
                    Some(hit) => pos = hit,
                    None => return false,
                }
            }
            if till {
                pos -= 1;
            }
        } else {
            for _ in 0..count {
                match (0..pos).rev().find(|&j| line[j] == ch) {
                    Some(hit) => pos = hit,
                    None => return false,
                }
            }
            if till {
                pos += 1;
            }
        }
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
