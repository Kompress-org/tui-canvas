// src/textarea/actions/selection/helix.rs
use crate::{
    canvas::{modes::AppMode, state::SelectionState},
    editor::{features::history::EditKind, paradigm::helix_word::HelixWordTarget},
    textarea::{TextAreaDataProvider, TextAreaState},
};

impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub(crate) fn select_next_word_helix(&mut self, count: usize) {
        self.core
            .select_word_motion_helix(count, HelixWordTarget::NextWordStart);
    }

    pub(crate) fn select_prev_word_helix(&mut self, count: usize) {
        self.core
            .select_word_motion_helix(count, HelixWordTarget::PrevWordStart);
    }

    pub(crate) fn select_word_end_helix(&mut self, count: usize) {
        self.core
            .select_word_motion_helix(count, HelixWordTarget::NextWordEnd);
    }

    pub(crate) fn select_word_end_prev_helix(&mut self, count: usize) {
        self.core
            .select_word_motion_helix(count, HelixWordTarget::PrevWordEnd);
    }

    pub(crate) fn select_next_big_word_helix(&mut self, count: usize) {
        self.core
            .select_word_motion_helix(count, HelixWordTarget::NextLongWordStart);
    }

    pub(crate) fn select_prev_big_word_helix(&mut self, count: usize) {
        self.core
            .select_word_motion_helix(count, HelixWordTarget::PrevLongWordStart);
    }

    pub(crate) fn select_big_word_end_helix(&mut self, count: usize) {
        self.core
            .select_word_motion_helix(count, HelixWordTarget::NextLongWordEnd);
    }

    pub(crate) fn select_big_word_end_prev_helix(&mut self, count: usize) {
        self.core
            .select_word_motion_helix(count, HelixWordTarget::PrevLongWordEnd);
    }

    /// `n` — go to the next search match and select it.
    pub(crate) fn search_next_helix(&mut self, count: usize) {
        self.navigate_search_helix(true, count);
    }

    /// `N` — go to the previous search match and select it.
    pub(crate) fn search_prev_helix(&mut self, count: usize) {
        self.navigate_search_helix(false, count);
    }

    /// Move to the next/previous search match relative to the *active match*
    /// (falling back to the cursor), wrapping around, then select it. Using the
    /// active match as the reference is what makes `N` work: after a match is
    /// selected the cursor sits at the match's end, so a cursor-relative search
    /// would keep re-finding the current match.
    fn navigate_search_helix(&mut self, forward: bool, count: usize) {
        let matches = self.search_matches();
        if matches.is_empty() {
            return;
        }
        let reference = self
            .active_search_match()
            .map(|m| (m.line, m.start))
            .unwrap_or_else(|| (self.current_field(), self.cursor_position()));

        let mut idx = if forward {
            matches
                .iter()
                .position(|m| (m.line, m.start) > reference)
                .unwrap_or(0)
        } else {
            matches
                .iter()
                .rposition(|m| (m.line, m.start) < reference)
                .unwrap_or(matches.len() - 1)
        };
        for _ in 1..count.max(1) {
            idx = if forward {
                (idx + 1) % matches.len()
            } else {
                (idx + matches.len() - 1) % matches.len()
            };
        }

        self.active_search_match = Some(matches[idx]);
        self.select_active_search_match_helix();
    }

    /// Turn the active search match into the Helix primary selection: anchor on
    /// the first matched char, block cursor (head) on the last matched char.
    pub(crate) fn select_active_search_match_helix(&mut self) {
        let Some(m) = self.active_search_match() else {
            return;
        };
        if m.end <= m.start {
            return;
        }
        let anchor = if self.mode() == AppMode::Sel {
            match self.selection_state() {
                SelectionState::Characterwise { anchor } => *anchor,
                SelectionState::Linewise { anchor_field } => (*anchor_field, 0),
                SelectionState::None => self.core.cursor_pair(),
            }
        } else {
            (m.line, m.start)
        };
        let _ = self.transition_to_field(m.line);
        let len = self.current_text().chars().count();
        let cursor = m.end.saturating_sub(1).min(len.saturating_sub(1));
        let cursor = if (m.line, m.start) < anchor {
            m.start
        } else {
            cursor
        };
        self.core.ui_state.set_cursor(cursor, len, false);
        self.core.ui_state.selection = SelectionState::Characterwise { anchor };
    }

    fn current_text_for_field(&self, field: usize) -> Vec<char> {
        self.core
            .data_provider()
            .field_value(field)
            .chars()
            .collect()
    }

    /// `*` — use the current selection as the search pattern (single line),
    /// without moving. `n`/`N` then navigate the matches.
    pub(crate) fn search_selection_helix(&mut self) {
        let linewise = matches!(self.selection_state(), SelectionState::Linewise { .. });
        let (start, end) = if linewise {
            let row = self.current_field();
            ((row, 0), (row, self.core.row_len(row).saturating_sub(1)))
        } else {
            self.selection_endpoints()
        };
        if start.0 != end.0 {
            return;
        }
        let line = self.current_text_for_field(start.0);
        let pattern: String = line
            .iter()
            .skip(start.1)
            .take(end.1 + 1 - start.1)
            .collect();
        if !pattern.trim().is_empty() {
            self.set_search_query(if linewise {
                pattern.trim().to_owned()
            } else {
                pattern
            });
        }
    }

    /// `>` — indent every line touched by the selection by `INDENT` spaces.
    pub(crate) fn indent_selection_helix(&mut self, count: usize) {
        const INDENT: usize = 4;
        let width = INDENT * count.max(1);
        let (start, end) = self.selection_endpoints();
        let mut content = self.core.data_provider().capture_content();
        if end.0 >= content.len() {
            return;
        }
        self.core.record_checkpoint(EditKind::Other);
        let indent: String = " ".repeat(width);
        let mut deltas = vec![0isize; content.len()];
        for f in start.0..=end.0 {
            if content[f].is_empty() {
                continue;
            }
            content[f] = format!("{indent}{}", content[f]);
            deltas[f] = width as isize;
        }
        self.core.data_provider_mut().restore_content(&content);
        self.shift_selection_columns_helix(&deltas);
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
    }

    /// `<` — remove up to `INDENT` leading spaces from each selected line.
    pub(crate) fn unindent_selection_helix(&mut self, count: usize) {
        const INDENT: usize = 4;
        let width = INDENT * count.max(1);
        let (start, end) = self.selection_endpoints();
        let mut content = self.core.data_provider().capture_content();
        if end.0 >= content.len() {
            return;
        }
        self.core.record_checkpoint(EditKind::Other);
        let mut deltas = vec![0isize; content.len()];
        for f in start.0..=end.0 {
            let leading = if content[f].starts_with('\t') {
                1
            } else {
                content[f]
                    .chars()
                    .take_while(|c| *c == ' ')
                    .count()
                    .min(width)
            };
            if leading > 0 {
                content[f] = content[f].chars().skip(leading).collect();
                deltas[f] = -(leading as isize);
            }
        }
        self.core.data_provider_mut().restore_content(&content);
        self.shift_selection_columns_helix(&deltas);
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
    }

    /// Shift the cursor and characterwise anchor columns by per-line `deltas`
    /// after an indent/unindent so the selection still covers the same text.
    fn shift_selection_columns_helix(&mut self, deltas: &[isize]) {
        let field = self.current_field();
        let cursor = self.cursor_position();
        let anchor = match self.selection_state() {
            SelectionState::Characterwise { anchor } => Some(*anchor),
            _ => None,
        };
        let shift = |f: usize, col: usize| -> usize {
            let d = deltas.get(f).copied().unwrap_or(0);
            (col as isize + d).max(0) as usize
        };
        let len = self.current_text().chars().count();
        self.core
            .ui_state
            .set_cursor(shift(field, cursor).min(len), len, false);
        if let Some(a) = anchor {
            self.core.ui_state.selection = SelectionState::Characterwise {
                anchor: (a.0, shift(a.0, a.1)),
            };
        }
    }

    pub(crate) fn delete_selection_helix(&mut self, yank: bool, count: usize) {
        for _ in 0..count.max(1) {
            if !self.delete_selection_once(yank) {
                break;
            }
        }
        self.core.finish_helix_selection_edit();
    }

    pub(crate) fn change_selection_helix(&mut self, yank: bool, count: usize) {
        for _ in 0..count.max(1) {
            if !self.delete_selection_once(yank) {
                break;
            }
        }
        self.enter_edit_mode_helix();
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
    }

    pub(crate) fn yank_primary_selection_helix(&mut self) {
        self.yank_selection();
        if self.mode() == AppMode::Sel {
            self.core.exit_highlight_mode_helix();
        }
    }

    pub(crate) fn extend_line_below_helix(&mut self) {
        self.core.extend_line_below_helix();
    }

    pub(crate) fn extend_to_line_bounds_helix(&mut self) {
        self.core.extend_to_line_bounds_helix();
    }
}
