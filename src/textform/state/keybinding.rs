// src/textform/state/keybinding.rs
//! Deref to the editor core and the `KeybindingProduct` integration.

use std::ops::{Deref, DerefMut};

use crate::{DataProvider, editor::EditorCore};

#[cfg(feature = "keybindings")]
use crate::{
    canvas::modes::AppMode,
    editor::{
        behavior::{KeybindingParadigm, VimOperator},
        paradigm::helix_word::HelixWordTarget,
        product::KeybindingProduct,
        rows::RowModel,
    },
    keybindings::{CanvasKeyAction, KeyEventOutcome},
};

use super::*;

impl<D: DataProvider> Deref for TextFormState<D> {
    type Target = EditorCore<D>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl<D: DataProvider> DerefMut for TextFormState<D> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.sync_fixed_rows();
        &mut self.core
    }
}

#[cfg(feature = "keybindings")]
impl<D: DataProvider> KeybindingProduct for TextFormState<D> {
    type Provider = D;

    fn core(&self) -> &EditorCore<Self::Provider> {
        &self.core
    }

    fn core_mut(&mut self) -> &mut EditorCore<Self::Provider> {
        &mut self.core
    }

    fn row_model(&self) -> RowModel {
        RowModel::Fixed
    }

    fn handle_insert_enter(&mut self) -> KeyEventOutcome {
        self.move_next_field_count(1);
        KeyEventOutcome::Consumed(None)
    }

    fn handle_insert_tab(&mut self) -> KeyEventOutcome {
        self.move_next_field_count(1);
        KeyEventOutcome::Consumed(None)
    }

    fn handle_plain_insert_char(&mut self, ch: char) -> KeyEventOutcome {
        // Typing over a VSCode selection (`Ctrl+d`) replaces it.
        if self.core.keybinding_paradigm() == KeybindingParadigm::Vscode {
            self.core.delete_half_open_selection_in_field(
                crate::editor::features::history::EditKind::Insert,
            );
        }
        self.core.enter_edit_mode();
        if self.core.insert_char(ch).is_ok() {
            KeyEventOutcome::Consumed(None)
        } else {
            KeyEventOutcome::NotMatched
        }
    }

    fn dispatch_product_key_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> KeyEventOutcome {
        let had_pending_operator = self.core.behavior_state.vim().has_pending_operator();
        let outcome = self.dispatch_textform_key_action(action, count);

        // Helix normal mode: a cursor motion always leaves a collapsed
        // selection, even when it could not move (`h` at column 0, `k` on the
        // first field, `gg` on field 0) — matching the text area.
        if !had_pending_operator
            && self.core.keybinding_paradigm() == KeybindingParadigm::Helix
            && self.core.mode() == AppMode::Nor
            && is_normal_mode_motion(action)
        {
            self.core.collapse_selection_to_cursor();
        }
        outcome
    }
}

/// Fields a half-page motion (`Ctrl-u`/`Ctrl-d`) moves in a form.
#[cfg(feature = "keybindings")]
const HALF_PAGE_FIELDS: usize = 5;
/// Fields a full-page motion (`Ctrl-b`/`Ctrl-f`, `PageUp`/`PageDown`) moves.
#[cfg(feature = "keybindings")]
const PAGE_FIELDS: usize = 10;

/// Cursor motions after which Helix normal mode collapses the selection.
#[cfg(feature = "keybindings")]
fn is_normal_mode_motion(action: &CanvasKeyAction) -> bool {
    matches!(
        action,
        CanvasKeyAction::MoveLeft
            | CanvasKeyAction::MoveRight
            | CanvasKeyAction::MoveUp
            | CanvasKeyAction::MoveDown
            | CanvasKeyAction::MoveLineStart
            | CanvasKeyAction::MoveLineEnd
            | CanvasKeyAction::MoveFirstLine
            | CanvasKeyAction::MoveLastLine
            | CanvasKeyAction::NextField
            | CanvasKeyAction::PrevField
            | CanvasKeyAction::MoveHalfPageUp
            | CanvasKeyAction::MoveHalfPageDown
            | CanvasKeyAction::MovePageUp
            | CanvasKeyAction::MovePageDown
    )
}

#[cfg(feature = "keybindings")]
impl<D: DataProvider> TextFormState<D> {
    /// Move `step` fields (negative = up) `count` times, clamped to the form.
    /// The selection anchor is untouched, so select/visual modes extend.
    fn move_fields_by_page(&mut self, step: isize, count: usize) {
        let field_count = self.fixed_field_count;
        if field_count == 0 {
            return;
        }
        let distance = step.unsigned_abs().saturating_mul(count.max(1));
        let current = self.core.current_field();
        let target = if step < 0 {
            current.saturating_sub(distance)
        } else {
            current.saturating_add(distance)
        }
        .min(field_count - 1);
        if target != current {
            let _ = self.core.transition_to_field(target);
        }
    }

    fn dispatch_textform_key_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> KeyEventOutcome {
        let policy = textform_action_policy(action);

        if action.is_multi_cursor_command() {
            self.core
                .dispatch_multicursor_action(action, count, RowModel::Fixed);
            return KeyEventOutcome::Consumed(None);
        }

        // Deleting over a VSCode selection (`Ctrl+d`) removes just the
        // selection.
        if matches!(
            action,
            CanvasKeyAction::DeleteCharBackward | CanvasKeyAction::DeleteCharForward
        ) && self.core.keybinding_paradigm() == KeybindingParadigm::Vscode
            && self.core.delete_half_open_selection_in_field(
                crate::editor::features::history::EditKind::Delete,
            )
        {
            return KeyEventOutcome::Consumed(None);
        }

        if self.core.behavior_state.vim().has_pending_operator() {
            return self.apply_operator_motion_vim(action, count);
        }

        // Pure text edits (finds, `r`, case, numbers, trim, surround, word
        // deletes, …) share one implementation with the text area; a form
        // keeps them inside the current field.
        if self
            .core
            .dispatch_pure_edit_action(action, count, RowModel::Fixed)
            .is_some()
        {
            return KeyEventOutcome::Consumed(None);
        }

        if self.core.keybinding_paradigm() == KeybindingParadigm::Helix {
            match action {
                CanvasKeyAction::MoveWordNext => {
                    self.core
                        .select_word_motion_helix(count, HelixWordTarget::NextWordStart);
                    return KeyEventOutcome::Consumed(None);
                }
                CanvasKeyAction::MoveWordPrev => {
                    self.core
                        .select_word_motion_helix(count, HelixWordTarget::PrevWordStart);
                    return KeyEventOutcome::Consumed(None);
                }
                CanvasKeyAction::MoveWordEnd => {
                    self.core
                        .select_word_motion_helix(count, HelixWordTarget::NextWordEnd);
                    return KeyEventOutcome::Consumed(None);
                }
                CanvasKeyAction::MoveWordEndPrev => {
                    self.core
                        .select_word_motion_helix(count, HelixWordTarget::PrevWordEnd);
                    return KeyEventOutcome::Consumed(None);
                }
                CanvasKeyAction::MoveBigWordNext => {
                    self.core
                        .select_word_motion_helix(count, HelixWordTarget::NextLongWordStart);
                    return KeyEventOutcome::Consumed(None);
                }
                CanvasKeyAction::MoveBigWordPrev => {
                    self.core
                        .select_word_motion_helix(count, HelixWordTarget::PrevLongWordStart);
                    return KeyEventOutcome::Consumed(None);
                }
                CanvasKeyAction::MoveBigWordEnd => {
                    self.core
                        .select_word_motion_helix(count, HelixWordTarget::NextLongWordEnd);
                    return KeyEventOutcome::Consumed(None);
                }
                CanvasKeyAction::MoveBigWordEndPrev => {
                    self.core
                        .select_word_motion_helix(count, HelixWordTarget::PrevLongWordEnd);
                    return KeyEventOutcome::Consumed(None);
                }
                _ => {}
            }
        }

        match action {
            CanvasKeyAction::OperatorDelete => {
                self.core.begin_operator_vim(VimOperator::Delete, count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::OperatorChange => {
                self.core.begin_operator_vim(VimOperator::Change, count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::OperatorYank => {
                self.core.begin_operator_vim(VimOperator::Yank, count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::NextField => {
                self.move_next_field_count(count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::PrevField => {
                self.move_prev_field_count(count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::OpenLineBelow => {
                self.move_next_field_count(count);
                self.core.collapse_selection_to_cursor();
                self.core.enter_edit_mode();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::OpenLineAbove => {
                self.move_prev_field_count(count);
                self.core.collapse_selection_to_cursor();
                self.core.enter_edit_mode();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::EnterEditModeLineStart => {
                self.core.enter_insert_at_first_nonwhitespace();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::EnterEditModeLineEnd => {
                // Enter insert mode first: in normal mode `move_line_end` clamps
                // onto the last char, while `A` must land past it.
                self.core.enter_edit_mode();
                self.core.move_line_end();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::DeleteLine => {
                self.clear_current_and_following_fields(count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::DeleteToLineEnd => {
                self.delete_to_field_end();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::ChangeLine => {
                self.change_current_field();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::ChangeToLineEnd => {
                let cursor = self.core.cursor_position();
                self.delete_to_field_end();
                self.core.enter_edit_mode();
                self.core.set_cursor_position(cursor);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::YankLine | CanvasKeyAction::CopyLine => {
                self.yank_current_and_following_fields(count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::CutLine => {
                self.cut_current_and_following_fields(count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::ExtendLineBelow => {
                for _ in 0..count {
                    self.core.extend_line_below_helix();
                }
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::ExtendToLineBounds => {
                for _ in 0..count {
                    self.core.extend_to_line_bounds_helix();
                }
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::CollapseSelection => {
                self.core.collapse_selection_to_cursor();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::DeleteSelection | CanvasKeyAction::DeleteSelectionNoYank => {
                let yank = matches!(action, CanvasKeyAction::DeleteSelection);
                if self.core.keybinding_paradigm() == KeybindingParadigm::Vim {
                    for _ in 0..count.max(1) {
                        if !self.core.delete_selection_once_fixed(yank) {
                            break;
                        }
                    }
                    self.core.exit_highlight_mode_vim();
                } else {
                    self.delete_selection_helix(yank, count);
                }
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::ChangeSelection | CanvasKeyAction::ChangeSelectionNoYank => {
                self.change_selection_helix(
                    matches!(action, CanvasKeyAction::ChangeSelection),
                    count,
                );
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::YankSelection => {
                if self.core.keybinding_paradigm() == KeybindingParadigm::Vim {
                    // Vim visual `y`: yank the selection, then drop back to
                    // normal mode (leaving no selection behind).
                    for _ in 0..count {
                        self.core.yank_selection_core();
                    }
                    self.core.exit_highlight_mode_vim();
                } else {
                    // Helix keeps the primary selection alive after yank.
                    for _ in 0..count {
                        self.core.yank_primary_selection_helix();
                    }
                }
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::JoinLineBelow
            | CanvasKeyAction::MoveLineUp
            | CanvasKeyAction::MoveLineDown
            | CanvasKeyAction::DuplicateLineUp
            | CanvasKeyAction::DuplicateLineDown => KeyEventOutcome::Consumed(None),
            CanvasKeyAction::MoveHalfPageUp => {
                self.move_fields_by_page(-(HALF_PAGE_FIELDS as isize), count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::MoveHalfPageDown => {
                self.move_fields_by_page(HALF_PAGE_FIELDS as isize, count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::MovePageUp => {
                self.move_fields_by_page(-(PAGE_FIELDS as isize), count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::MovePageDown => {
                self.move_fields_by_page(PAGE_FIELDS as isize, count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::FlipSelections => {
                self.core.flip_selection_helix();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::PasteAfter => {
                self.paste_register_helix(true, count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::PasteBefore => {
                self.paste_register_helix(false, count);
                KeyEventOutcome::Consumed(None)
            }
            _ => match policy {
                TextFormActionPolicy::SharedCore => self.execute_canvas_key_action(action, count),
                TextFormActionPolicy::StructuralNoOp => KeyEventOutcome::Consumed(None),
                TextFormActionPolicy::Unsupported => KeyEventOutcome::NotMatched,
                TextFormActionPolicy::ProductHandled => KeyEventOutcome::Consumed(Some(format!(
                    "Unhandled textform action: {}",
                    action.as_str()
                ))),
            },
        }
    }
}
