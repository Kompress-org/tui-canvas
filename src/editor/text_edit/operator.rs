// src/editor/text_edit/operator.rs
//! Applying a Vim operator to a characterwise motion range (`dw`, `dfx`,
//! `ct)`, `y;`), shared by every surface.

use super::RowModel;
use crate::DataProvider;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;
use crate::editor::behavior::VimOperator;

impl<D: DataProvider> EditorCore<D> {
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

        match operator {
            VimOperator::Delete => {
                let edited = self.delete_selection_once_for(model, true);
                self.ui_state.selection = SelectionState::None;
                edited
            }
            VimOperator::Yank => {
                self.yank_selection_core();
                let _ = self.transition_to_field(lo.0);
                self.set_cursor_position(lo.1);
                self.ui_state.selection = SelectionState::None;
                false
            }
            VimOperator::Change => {
                let edited = self.delete_selection_once_for(model, true);
                self.ui_state.selection = SelectionState::None;
                self.enter_edit_mode_vim();
                edited
            }
        }
    }
}
