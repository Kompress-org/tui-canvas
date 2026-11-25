use ropey::RopeSlice;

use super::surround::{find_enclosing_pair_nth, surround_pair};
use super::{RowModel, TextView};
use crate::DataProvider;
use crate::canvas::{modes::AppMode, state::SelectionState};
use crate::editor::{
    EditorCore,
    behavior::{KeybindingParadigm, VimOperator},
};

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn apply_text_object(
        &mut self,
        object: char,
        inner: bool,
        count: usize,
        model: RowModel,
        operator: Option<VimOperator>,
    ) -> bool {
        let count = count.max(1);
        let scope = match object {
            'p' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | 'm' => model,
            _ => RowModel::Fixed,
        };
        let Some(rows) = self.scope_rows(scope) else {
            return false;
        };
        let paragraph = object == 'p' && model == RowModel::Dynamic;
        let (start, end, lo, hi) = {
            let view = TextView::from_rows(self, rows.clone());
            let text = view.slice();
            let cursor = view.index(self.cursor_pair());
            let range = match object {
                'w' | 'W' => word_bounds(text, cursor, object == 'W', inner, count),
                'p' if model == RowModel::Fixed => Some((0, view.len_chars())),
                'p' => {
                    let mut first = self.current_field();
                    let mut last = first;
                    let blank = |row| view.row_slice(row).chars().all(char::is_whitespace);
                    if !blank(first) {
                        while first > *rows.start() && !blank(first - 1) {
                            first -= 1;
                        }
                        while last < *rows.end() && !blank(last + 1) {
                            last += 1;
                        }
                    }
                    if !inner {
                        while last < *rows.end() && blank(last + 1) {
                            last += 1;
                        }
                    }
                    for _ in 1..count {
                        if last >= *rows.end() {
                            break;
                        }
                        if inner {
                            let next_blank = blank(last + 1);
                            while last < *rows.end() && blank(last + 1) == next_blank {
                                last += 1;
                            }
                        } else {
                            while last < *rows.end() && !blank(last + 1) {
                                last += 1;
                            }
                            while last < *rows.end() && blank(last + 1) {
                                last += 1;
                            }
                        }
                    }
                    Some((
                        view.index((first, 0)),
                        view.index((last, view.row_len(last))),
                    ))
                }
                '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | '`' | 'm' => {
                    let pair =
                        |(open, close)| find_enclosing_pair_nth(text, cursor, open, close, count);
                    let matched = if object == 'm' {
                        [('(', ')'), ('[', ']'), ('{', '}'), ('<', '>')]
                            .into_iter()
                            .filter_map(pair)
                            .min_by_key(|(a, b)| b - a)
                    } else {
                        pair(surround_pair(object))
                    };
                    matched.map(|(a, b)| if inner { (a + 1, b) } else { (a, b + 1) })
                }
                _ => None,
            };
            let Some((start, end)) = range else {
                return false;
            };
            let lo = view.position(start);
            let hi = if start == end && !paragraph {
                lo
            } else {
                view.position(if paragraph { end } else { end - 1 })
            };
            (start, end, lo, hi)
        };
        if start == end && !paragraph {
            if operator == Some(VimOperator::Change) {
                self.enter_edit_mode_vim();
                self.move_cursor_to(lo);
            }
            return false;
        }
        if let Some(operator) = operator {
            if paragraph {
                self.move_cursor_to(hi);
                self.ui_state.selection = SelectionState::Linewise { anchor_field: lo.0 };
                let edited = match operator {
                    VimOperator::Yank => {
                        self.yank_selection_core();
                        self.move_cursor_to(lo);
                        false
                    }
                    VimOperator::Delete | VimOperator::Change => {
                        self.delete_selection_once_for(model, true)
                    }
                };
                self.ui_state.selection = SelectionState::None;
                if operator == VimOperator::Change {
                    self.enter_edit_mode_vim();
                }
                return edited;
            }
            if model == RowModel::Dynamic {
                self.select_text_object_span(lo, hi, model);
                return self.apply_vim_operator_to_selection(operator, lo, model);
            }
            self.move_cursor_to(hi);
            return self.finish_operator_charwise_vim(operator, lo, true, model);
        }
        if paragraph
            && (self.ui_state.mode() != AppMode::Sel
                || self.keybinding_paradigm() == KeybindingParadigm::Vim)
        {
            self.move_cursor_to(hi);
            self.ui_state.selection = SelectionState::Linewise { anchor_field: lo.0 };
        } else if self.ui_state.mode() == AppMode::Sel
            && self.keybinding_paradigm() == KeybindingParadigm::Helix
        {
            let (old_lo, old_hi) = self.selection_endpoints();
            if self.cursor_pair() < old_hi {
                self.select_text_object_span(old_hi.max(hi), old_lo.min(lo), model);
            } else {
                self.select_text_object_span(old_lo.min(lo), old_hi.max(hi), model);
            }
        } else {
            self.select_text_object_span(lo, hi, model);
        }
        false
    }

    fn select_text_object_span(
        &mut self,
        anchor: (usize, usize),
        head: (usize, usize),
        model: RowModel,
    ) {
        self.select_object_span(anchor, head);
        if model == RowModel::Dynamic && head.0 == self.current_field() {
            // A bracket object can end on the line break just before its closing delimiter.
            self.ui_state.set_cursor(head.1, self.row_len(head.0), true);
        }
    }

    pub(super) fn select_object_span(&mut self, anchor: (usize, usize), head: (usize, usize)) {
        self.move_cursor_to(head);
        self.ui_state.selection = SelectionState::Characterwise { anchor };
    }

    pub(crate) fn shrink_to_line_bounds(&mut self) {
        let (lo, hi) = self.selection_endpoints();
        if lo.0 == hi.0 {
            let full_line = matches!(self.selection_state(), SelectionState::Linewise { .. })
                || (lo.1 == 0 && hi.1 >= self.row_len(hi.0).saturating_sub(1));
            if !full_line {
                return;
            }
        }
        let backward = self.cursor_pair() < hi;
        let first = lo.0 + usize::from(lo.1 > 0 && lo.0 != hi.0);
        let last = hi.0.saturating_sub(usize::from(
            hi.1 < self.row_len(hi.0).saturating_sub(1) && lo.0 != hi.0,
        ));
        if first > last {
            self.collapse_selection_to_cursor();
            return;
        }
        let (anchor, head) = if backward {
            (last, first)
        } else {
            (first, last)
        };
        self.move_cursor_to((
            head,
            if backward {
                0
            } else {
                self.row_len(head).saturating_sub(1)
            },
        ));
        self.ui_state.selection = SelectionState::Linewise {
            anchor_field: anchor,
        };
    }
}

/// The `iw`/`aw` (`iW`/`aW` with `big`) span around `cursor`, as a half-open
/// char range. Streams outward from the cursor with `chars_at`.
fn word_bounds(
    text: RopeSlice<'_>,
    cursor: usize,
    big: bool,
    inner: bool,
    count: usize,
) -> Option<(usize, usize)> {
    let class = |ch: char| {
        if ch.is_whitespace() {
            0
        } else if big || ch.is_alphanumeric() || ch == '_' {
            1
        } else {
            2
        }
    };
    // Extend `start` backward / `end` forward while `keep` holds.
    let back = |start: &mut usize, keep: &dyn Fn(char) -> bool| {
        let mut chars = text.chars_at(*start);
        while let Some(ch) = chars.prev() {
            if !keep(ch) {
                break;
            }
            *start -= 1;
        }
    };
    let forward = |end: &mut usize, keep: &dyn Fn(char) -> bool| {
        for ch in text.chars_at(*end) {
            if !keep(ch) {
                break;
            }
            *end += 1;
        }
    };

    let current = class(text.get_char(cursor)?);
    let mut start = cursor;
    let mut end = cursor + 1;
    back(&mut start, &|ch| class(ch) == current);
    forward(&mut end, &|ch| class(ch) == current);
    if !inner {
        let following = text.get_char(end);
        if current == 0 {
            if let Some(next) = following {
                let next = class(next);
                forward(&mut end, &|ch| class(ch) == next);
            }
        } else if following.is_some_and(char::is_whitespace) {
            forward(&mut end, &char::is_whitespace);
        } else {
            back(&mut start, &char::is_whitespace);
        }
    }
    for _ in 1..count.max(1) {
        let Some(next) = text.get_char(end) else {
            break;
        };
        let next_class = class(next);
        forward(&mut end, &|ch| class(ch) == next_class);
        if !inner && next_class != 0 {
            forward(&mut end, &char::is_whitespace);
        }
    }
    Some((start, end))
}
