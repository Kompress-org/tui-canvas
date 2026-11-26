// src/editor/multicursor/block.rs
//! Vim visual-block (`Ctrl+v`) selection and editing.

use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::{Position, SelectionRange, SelectionSet, SelectionState};
use crate::editor::EditorCore;
use crate::editor::behavior::{EditCommand, RecordedOp};
use crate::editor::features::history::EditKind;
use crate::editor::product::KeybindingProduct;
use crate::editor::rows::RowModel;
use crate::keybindings::{CanvasKeyAction, KeyEventOutcome};

use super::batch::{CursorRunner, execute_batched};
use super::diff::DocState;

impl<D: DataProvider> EditorCore<D> {
    pub(super) fn block_columns(&self) -> Option<(usize, usize)> {
        let (_, anchor) = self.ui_state.block_anchor?;
        let head = self.ui_state.ideal_cursor_column;
        Some(if self.ui_state.block_to_eol {
            (anchor, head)
        } else {
            (anchor.min(head), anchor.max(head))
        })
    }

    /// `Ctrl-v`: enter visual-block mode (or leave it).
    pub(crate) fn toggle_block_selection(&mut self, model: RowModel) {
        if self.ui_state.block_anchor.is_some() {
            self.end_block_selection();
            self.exit_highlight_mode();
            return;
        }
        self.clear_secondary_cursors();
        let anchor = if self.ui_state.current_mode == AppMode::Sel {
            match self.ui_state.selection {
                SelectionState::Characterwise { anchor } => anchor,
                SelectionState::Linewise { anchor_field } => (anchor_field, self.cursor_position()),
                SelectionState::None => self.cursor_pair(),
            }
        } else {
            let cursor = self.cursor_pair();
            self.enter_highlight_mode();
            cursor
        };
        if self.ui_state.current_mode != AppMode::Sel {
            return;
        }
        self.ui_state.block_anchor = Some(anchor);
        self.ui_state.block_to_eol = false;
        self.rebuild_block_selection(model);
    }

    pub(crate) fn end_block_selection(&mut self) {
        self.ui_state.block_anchor = None;
        self.ui_state.block_to_eol = false;
        self.ui_state.collapse_to_primary();
    }

    /// Re-derive one selection per row from the block anchor and the cursor.
    pub(crate) fn rebuild_block_selection(&mut self, model: RowModel) {
        let Some(anchor) = self.ui_state.block_anchor else {
            return;
        };
        let head = self.cursor_pair();
        let ideal = self.ui_state.ideal_cursor_column;
        let to_eol = self.ui_state.block_to_eol;
        let (r0, r1) = (anchor.0.min(head.0), anchor.0.max(head.0));
        let (c0, c1) = self.block_columns().expect("block has an anchor");
        let forward = to_eol || ideal >= anchor.1;
        let mut ranges = Vec::new();
        let mut primary = 0;
        for row in r0..=r1 {
            if row != head.0 && !self.mc_row_usable(row, model) {
                continue;
            }
            let len = self.mc_row_len(row);
            if row != head.0 && len < c0 {
                continue;
            }
            let last = if to_eol {
                len.saturating_sub(1)
            } else {
                c1.min(len.saturating_sub(1))
            };
            let first = c0.min(last);
            let (a, h) = if forward {
                (first, last)
            } else {
                (last, first)
            };
            let mut range = if len <= c0 {
                SelectionRange::cursor(Position::new(row, len))
            } else {
                SelectionRange::new(Position::new(row, a), Position::new(row, h))
            };
            if row == head.0 {
                range.ideal_col = ideal;
                primary = ranges.len();
            }
            ranges.push(range);
        }
        let mut set = SelectionSet { ranges, primary };
        set.normalize(true);
        self.ui_state.install_selections(set);
    }

    /// Block `I`/`A`: a bare cursor at the block's left edge (or past its
    /// right edge) on every row, in insert mode.
    fn block_insert(&mut self, append: bool) {
        let Some(anchor) = self.ui_state.block_anchor else {
            return;
        };
        let head = self.cursor_pair();
        let (c0, c1) = self.block_columns().expect("block has an anchor");
        let to_eol = self.ui_state.block_to_eol;
        let mut cursors = Vec::new();
        for row in anchor.0.min(head.0)..=anchor.0.max(head.0) {
            let len = self.mc_row_len(row);
            if !self.field_is_editable(row) {
                continue;
            }
            let col = if append {
                if to_eol { len } else { c1 + 1 }
            } else {
                if len < c0 {
                    continue;
                }
                c0
            };
            let mut range = SelectionRange::cursor(Position::new(row, col.min(len)));
            range.ideal_col = col;
            cursors.push(range);
        }
        self.ui_state.block_anchor = None;
        self.ui_state.block_to_eol = false;
        if cursors.is_empty() {
            self.ui_state.collapse_to_primary();
            self.exit_highlight_mode();
            return;
        }
        self.ui_state.selection = SelectionState::None;
        self.ui_state.load_range(cursors[0]);
        self.set_mode(AppMode::Ins);
        self.ui_state.block_append_column = (append && !to_eol).then_some(c1 + 1);
        self.ui_state.selection = SelectionState::None;
        self.install_ranges(cursors, 0);
    }

    fn shift_block(&mut self, model: RowModel, right: bool, count: usize) -> bool {
        const MAX_INDENT_WIDTH: usize = 1024;

        let (left, _) = self.block_columns().expect("block has an anchor");
        let set = self.selections();
        let width = count.saturating_mul(4);
        let edits: Vec<_> = set
            .iter()
            .filter_map(|range| {
                let row = range.head.row;
                if !self.mc_row_usable(row, model) || left >= self.mc_row_len(row) {
                    return None;
                }
                let from = Position::new(row, left);
                let removed = if right {
                    0
                } else {
                    self.data_provider
                        .field_value(row)
                        .chars()
                        .skip(left)
                        .take(width)
                        .take_while(|ch| matches!(ch, ' ' | '\t'))
                        .count()
                };
                (right || removed > 0).then_some((from, Position::new(row, left + removed)))
            })
            .collect();
        let changed = !edits.is_empty();
        if changed {
            self.record_checkpoint(EditKind::Other);
            let before = DocState::capture(&self.data_provider);
            let padding = if right {
                " ".repeat(width.min(MAX_INDENT_WIDTH))
            } else {
                String::new()
            };
            for (from, to) in edits {
                self.replace_span(model, from, to, &padding);
            }
            if model == RowModel::Fixed {
                self.revalidate_changed_fields(&before);
            }
        }
        let first = set.ranges[0];
        self.ui_state
            .install_selections(SelectionSet::single(first.collapsed()));
        self.end_block_selection();
        self.exit_highlight_mode();
        self.set_cursor_position(left);
        changed
    }
}

/// Visual-block routing: motions move the block's corner, edits run once per
/// block row, `I`/`A` start a multi-cursor insert, `Esc` leaves the block.
pub(super) fn block_op<P: KeybindingProduct>(
    product: &mut P,
    op: &RecordedOp,
    replaying: bool,
    run: CursorRunner<P>,
) -> KeyEventOutcome {
    use CanvasKeyAction::*;
    let model = product.row_model();
    let action = match op {
        RecordedOp::Command(EditCommand::Action(binding)) => Some(binding.action.clone()),
        _ => None,
    };
    let arming = matches!(
        action,
        Some(
            ReplaceChar
                | SurroundAdd
                | SurroundDelete
                | SurroundReplace
                | OperatorDelete
                | OperatorChange
                | OperatorYank
                | FindNextChar
                | FindPrevChar
                | TillNextChar
                | TillPrevChar
        )
    );
    let edits = !arming
        && match op {
            RecordedOp::Command(EditCommand::Action(binding)) => {
                binding.action.edits_text() || binding.action == YankSelection
            }
            RecordedOp::Command(EditCommand::Literal(command)) => command.edits_text(),
            RecordedOp::Command(EditCommand::VimOperator { .. }) => true,
            _ => false,
        };

    match action {
        Some(Exit | ExitHighlightMode | EnterHighlightModeBlockwise) => {
            let core = product.core_mut();
            core.end_block_selection();
            core.exit_highlight_mode();
            KeyEventOutcome::Consumed(None)
        }
        Some(EnterHighlightMode | EnterHighlightModeLinewise) => {
            let core = product.core_mut();
            let anchor = core.ui_state.block_anchor;
            core.end_block_selection();
            if let Some(anchor) = anchor {
                core.ui_state.selection = SelectionState::Characterwise { anchor };
            }
            run(product, op, replaying)
        }
        Some(Undo | Redo) => {
            product.core_mut().end_block_selection();
            run(product, op, replaying)
        }
        Some(EnterEditModeLineStart) => {
            product.core_mut().block_insert(false);
            KeyEventOutcome::Consumed(None)
        }
        Some(EnterEditModeLineEnd) => {
            product.core_mut().block_insert(true);
            KeyEventOutcome::Consumed(None)
        }
        Some(IndentSelection | UnindentSelection) => {
            let RecordedOp::Command(EditCommand::Action(binding)) = op else {
                unreachable!();
            };
            if product.core_mut().shift_block(
                model,
                action == Some(IndentSelection),
                binding.count(),
            ) {
                product.note_text_edited();
            }
            KeyEventOutcome::Consumed(None)
        }
        _ if edits => {
            let outcome = execute_batched(product, op, replaying, run);
            let core = product.core_mut();
            if core.ui_state.current_mode == AppMode::Sel {
                let first = core.selections().ranges[0];
                core.ui_state
                    .install_selections(SelectionSet::single(first.collapsed()));
                core.exit_highlight_mode();
                core.ui_state.collapse_to_primary();
            }
            outcome
        }
        _ => {
            let core = product.core_mut();
            let anchor = core.ui_state.block_anchor.expect("block mode is active");
            let to_eol = core.ui_state.block_to_eol;
            core.ui_state.collapse_to_primary();
            core.ui_state.selection = SelectionState::Characterwise { anchor };
            let outcome = run(product, op, replaying);
            let core = product.core_mut();
            if core.ui_state.current_mode != AppMode::Sel || core.ui_state.block_anchor.is_none() {
                core.ui_state.block_anchor = None;
                core.ui_state.block_to_eol = false;
                core.ui_state.collapse_to_primary();
                return outcome;
            }
            core.ui_state.block_to_eol = match action {
                Some(MoveLineEnd) => true,
                Some(
                    MoveUp | MoveDown | MoveFirstLine | MoveLastLine | NextField | PrevField
                    | MoveHalfPageUp | MoveHalfPageDown | MovePageUp | MovePageDown
                    | GotoCountedLine,
                ) => to_eol,
                _ => false,
            };
            core.rebuild_block_selection(model);
            outcome
        }
    }
}
