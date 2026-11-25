use super::surround::{find_enclosing_pair, surround_pair};
use super::{FlatText, RowModel};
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
        model: RowModel,
        operator: Option<VimOperator>,
    ) -> bool {
        let scope = match object {
            'p' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | 'm' => model,
            _ => RowModel::Fixed,
        };
        let Some(rows) = self.scope_rows(scope) else {
            return false;
        };
        let flat = FlatText::from_rows(self, rows.clone());
        let chars = flat.chars();
        let cursor = flat.index(self.cursor_pair());
        let range = match object {
            'w' | 'W' => word_bounds(chars, cursor, object == 'W', inner),
            'p' if model == RowModel::Fixed => Some((0, flat.len())),
            'p' => {
                let mut first = self.current_field();
                let mut last = first;
                let blank = |row| self.data_provider().field_value(row).trim().is_empty();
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
                Some((
                    flat.index((first, 0)),
                    flat.index((last, self.row_len(last))),
                ))
            }
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | '`' | 'm' => {
                let pair = |(open, close)| {
                    if open == close {
                        enclosing_quotes(chars, cursor, open)
                    } else {
                        find_enclosing_pair(chars, cursor, open, close)
                    }
                };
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
        let paragraph = object == 'p' && model == RowModel::Dynamic;
        if start == end && !paragraph {
            if operator == Some(VimOperator::Change) {
                self.enter_edit_mode_vim();
                self.move_cursor_to(flat.position(start));
            }
            return false;
        }
        let lo = flat.position(start);
        let hi = flat.position(if paragraph { end } else { end - 1 });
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

fn word_bounds(chars: &[char], cursor: usize, big: bool, inner: bool) -> Option<(usize, usize)> {
    let class = |ch: char| {
        if ch.is_whitespace() {
            0
        } else if big || ch.is_alphanumeric() || ch == '_' {
            1
        } else {
            2
        }
    };
    let current = class(*chars.get(cursor)?);
    let mut start = cursor;
    let mut end = cursor + 1;
    while start > 0 && class(chars[start - 1]) == current {
        start -= 1;
    }
    while end < chars.len() && class(chars[end]) == current {
        end += 1;
    }
    if !inner {
        if current == 0 {
            if let Some(next) = chars.get(end) {
                let next = class(*next);
                while end < chars.len() && class(chars[end]) == next {
                    end += 1;
                }
            }
        } else if chars.get(end).is_some_and(|ch| ch.is_whitespace()) {
            while end < chars.len() && chars[end].is_whitespace() {
                end += 1;
            }
        } else {
            while start > 0 && chars[start - 1].is_whitespace() {
                start -= 1;
            }
        }
    }
    Some((start, end))
}

fn enclosing_quotes(chars: &[char], cursor: usize, quote: char) -> Option<(usize, usize)> {
    let mut escaped = false;
    let mut open = None;
    for (index, &ch) in chars.iter().enumerate() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            match open.take() {
                Some(start) if start <= cursor && cursor <= index => return Some((start, index)),
                Some(_) => {}
                None => open = Some(index),
            }
        }
    }
    None
}
