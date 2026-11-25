// src/editor/text_edit/operator.rs
//! Applying a Vim operator to a characterwise motion range (`dw`, `dfx`,
//! `ct)`, `y;`), shared by every surface.

use super::RowModel;
use crate::DataProvider;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;
use crate::editor::behavior::{VimOperator, VimPendingOperator};

impl<D: DataProvider> EditorCore<D> {
    /// Capture an operator at the current cursor and wait for its motion.
    pub(crate) fn begin_operator_vim(&mut self, operator: VimOperator, count: usize) {
        let anchor = self.cursor_pair();
        self.behavior_state
            .vim_mut()
            .set_pending_operator(VimPendingOperator {
                operator,
                count: count.max(1),
                anchor,
            });
    }

    pub(crate) fn substitute_chars_vim(&mut self, count: usize, model: RowModel) -> bool {
        let anchor = self.cursor_pair();
        let len = self.row_len(anchor.0);
        if anchor.1 >= len {
            self.enter_edit_mode();
            return false;
        }

        let end = anchor
            .1
            .saturating_add(count.saturating_sub(1))
            .min(len - 1);
        self.move_cursor_to((anchor.0, end));
        self.finish_operator_charwise_vim(VimOperator::Change, anchor, true, model)
    }

    /// Delete the active selection once under `model`'s row rules.
    pub(crate) fn delete_selection_once_for(&mut self, model: RowModel, yank: bool) -> bool {
        match model {
            RowModel::Fixed => self.delete_selection_once_fixed(yank),
            RowModel::Dynamic => self.delete_selection_once_dynamic(yank),
        }
    }

    /// The position one char before `pos`, crossing into the previous row's
    /// last char at a row start. `None` at the very start.
    fn dec_position_vim(&self, pos: (usize, usize)) -> Option<(usize, usize)> {
        if pos.1 > 0 {
            Some((pos.0, pos.1 - 1))
        } else if pos.0 > 0 {
            Some((pos.0 - 1, self.row_len(pos.0 - 1).saturating_sub(1)))
        } else {
            None
        }
    }

    /// Apply `operator` to the characterwise span between `anchor` and the
    /// cursor. `inclusive` controls whether the char at the far end is part of
    /// the range. An inclusive motion can resolve to the anchor itself.
    /// Returns whether the text changed.
    pub(crate) fn finish_operator_charwise_vim(
        &mut self,
        operator: VimOperator,
        anchor: (usize, usize),
        inclusive: bool,
        model: RowModel,
    ) -> bool {
        let cursor = self.cursor_pair();
        let (lo, mut hi) = if anchor <= cursor {
            (anchor, cursor)
        } else {
            (cursor, anchor)
        };
        if !inclusive {
            match self.dec_position_vim(hi) {
                Some(p) if p >= lo => hi = p,
                _ => return false, // exclusive range collapsed to nothing
            }
        }

        self.ui_state.selection = SelectionState::Characterwise { anchor: lo };
        let _ = self.transition_to_field(hi.0);
        let len = self.row_len(hi.0);
        self.ui_state.set_cursor(hi.1, len, false);

        self.apply_vim_operator_to_selection(operator, lo, model)
    }

    pub(super) fn apply_vim_operator_to_selection(
        &mut self,
        operator: VimOperator,
        lo: (usize, usize),
        model: RowModel,
    ) -> bool {
        match operator {
            VimOperator::Delete => {
                let edited = self.delete_selection_once_for(model, true);
                self.ui_state.selection = SelectionState::None;
                edited
            }
            VimOperator::Yank => {
                match model {
                    RowModel::Fixed => self.yank_selection_core(),
                    RowModel::Dynamic => self.yank_selection_dynamic(),
                }
                let _ = self.transition_to_field(lo.0);
                self.set_cursor_position(lo.1);
                self.ui_state.selection = SelectionState::None;
                false
            }
            VimOperator::Change => {
                let edited = self.delete_selection_once_for(model, true);
                self.ui_state.selection = SelectionState::None;
                self.enter_edit_mode_vim();
                self.move_cursor_to(lo);
                edited
            }
        }
    }
}

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn apply_fixed_operator_motion_vim(
        &mut self,
        pending: VimPendingOperator,
        action: &crate::keybindings::CanvasKeyAction,
        count: usize,
    ) {
        use crate::keybindings::CanvasKeyAction::*;

        let row = pending.anchor.0;
        let len = self.row_len(row);
        if len == 0 {
            return;
        }
        let long = matches!(
            action,
            MoveBigWordNext | MoveBigWordPrev | MoveBigWordEnd | MoveBigWordEndPrev
        );
        let forwards = matches!(action, MoveWordNext | MoveBigWordNext);
        let change_word = forwards && pending.operator == VimOperator::Change;
        let mut inclusive = change_word
            || matches!(
                action,
                MoveLineEnd | MoveWordEnd | MoveBigWordEnd | MoveWordEndPrev | MoveBigWordEndPrev
            );
        let projection = self.navigation_projection(row);
        let mut col = pending.anchor.1;
        for _ in 0..count {
            let next = match action {
                MoveLineStart => Some(0),
                MoveLineEnd => Some(len - 1),
                MoveLeft => col.checked_sub(1),
                MoveRight => Some((col + 1).min(len)),
                MoveWordNext | MoveBigWordNext if !change_word => {
                    projection.next_word_start(col, long)
                }
                MoveWordNext | MoveBigWordNext | MoveWordEnd | MoveBigWordEnd => {
                    projection.next_word_end(col, long)
                }
                MoveWordPrev | MoveBigWordPrev => projection.previous_word_start(col, long),
                MoveWordEndPrev | MoveBigWordEndPrev => projection.previous_word_end(col, long),
                _ => return,
            };
            match next {
                Some(next) if next != col => col = next,
                None if forwards => {
                    col = len - 1;
                    inclusive = true;
                    break;
                }
                _ => break,
            }
        }
        // An exclusive right motion can target the insertion point at EOL.
        if col >= len {
            col = len - 1;
            inclusive = true;
        }
        self.move_cursor_to((row, col));
        self.finish_operator_charwise_vim(
            pending.operator,
            pending.anchor,
            inclusive,
            RowModel::Fixed,
        );
    }
}
