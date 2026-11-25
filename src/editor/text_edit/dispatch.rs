// src/editor/text_edit/dispatch.rs
//! Routing of the pure text-editing key actions, shared by every surface.

use super::RowModel;
use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::editor::EditorCore;
use crate::editor::behavior::{CaseChange, HelixPending, KeybindingParadigm, VimPending};
use crate::keybindings::CanvasKeyAction;

impl<D: DataProvider> EditorCore<D> {
    /// Run `action` if it is a pure text-editing command for the active
    /// paradigm. Returns `None` when the surface must handle the action itself,
    /// otherwise `Some(edited)` with whether the text changed.
    pub(crate) fn dispatch_pure_edit_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
        model: RowModel,
    ) -> Option<bool> {
        use CanvasKeyAction::*;

        // Insert-mode word/line deletes are paradigm-agnostic.
        match action {
            InsertRegister => return Some(self.insert_yank_register(model)),
            DeleteWordBackward => return Some(self.delete_word_backward(model)),
            DeleteToLineStart => return Some(self.delete_to_line_start(model)),
            DeleteWordForward => return Some(self.delete_word_forward(model)),
            _ => {}
        }

        match self.keybinding_paradigm() {
            KeybindingParadigm::Helix => self.dispatch_pure_edit_helix(action, count, model),
            KeybindingParadigm::Vim => self.dispatch_pure_edit_vim(action, count, model),
            KeybindingParadigm::Emacs | KeybindingParadigm::Vscode => None,
        }
    }

    fn dispatch_pure_edit_helix(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
        model: RowModel,
    ) -> Option<bool> {
        use CanvasKeyAction::*;

        let find = |till, forward| HelixPending::Find {
            till,
            forward,
            count: count.max(1),
        };
        let edited = match action {
            FindNextChar => self.arm(find(false, true)),
            FindPrevChar => self.arm(find(false, false)),
            TillNextChar => self.arm(find(true, true)),
            TillPrevChar => self.arm(find(true, false)),
            ReplaceChar => self.arm(HelixPending::Replace),
            SurroundAdd => self.arm(HelixPending::SurroundAdd),
            SurroundDelete => self.arm(HelixPending::SurroundDelete),
            SurroundReplace => self.arm(HelixPending::SurroundReplaceFrom),
            RepeatLastFind => {
                for _ in 0..count.max(1) {
                    self.repeat_last_find_helix(model);
                }
                false
            }
            ReplaceWithYanked => self.replace_with_yanked(model),
            ShrinkToLineBounds => {
                self.shrink_to_line_bounds();
                false
            }
            GotoCountedLine => {
                if let Some(row) = self.counted_goto_line() {
                    self.move_cursor_to((row, 0));
                    if self.ui_state.mode() == AppMode::Nor {
                        self.collapse_selection_to_cursor();
                    }
                }
                false
            }
            SelectTextObjectInner | SelectTextObjectAround => self.arm(HelixPending::TextObject {
                inner: *action == SelectTextObjectInner,
            }),
            MatchBrackets => {
                self.match_brackets(model);
                false
            }
            SwitchCase => self.switch_case_selection(CaseChange::Toggle, model),
            SwitchToLowercase => self.switch_case_selection(CaseChange::Lower, model),
            SwitchToUppercase => self.switch_case_selection(CaseChange::Upper, model),
            TrimSelections => {
                self.trim_selection();
                false
            }
            GotoFirstNonWhitespace => {
                self.goto_first_nonwhitespace_helix();
                false
            }
            EnsureSelectionForward => {
                self.ensure_selection_forward_helix();
                false
            }
            FlipSelections => {
                self.flip_selection_helix();
                false
            }
            SelectAll => {
                self.select_all(model);
                false
            }
            IncrementNumber => self.change_number(1, count),
            DecrementNumber => self.change_number(-1, count),
            _ => return None,
        };
        Some(edited)
    }

    fn dispatch_pure_edit_vim(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
        model: RowModel,
    ) -> Option<bool> {
        use CanvasKeyAction::*;

        let find = |till, forward| VimPending::Find {
            till,
            forward,
            count,
        };
        let edited = match action {
            FindNextChar => self.arm_vim(find(false, true)),
            FindPrevChar => self.arm_vim(find(false, false)),
            TillNextChar => self.arm_vim(find(true, true)),
            TillPrevChar => self.arm_vim(find(true, false)),
            ReplaceChar => self.arm_vim(VimPending::Replace { count }),
            RepeatLastFind => {
                self.repeat_last_find_vim(false, count);
                false
            }
            DeleteCharForward | DeleteCharBackward
                if model == RowModel::Fixed && self.ui_state.mode() == AppMode::Nor =>
            {
                let mut changed = false;
                for _ in 0..count {
                    if *action == DeleteCharBackward {
                        let col = self.cursor_position();
                        if col == 0 {
                            break;
                        }
                        self.set_cursor_position(col - 1);
                    }
                    changed |= self.delete_primary_character_fixed(false);
                }
                changed
            }
            SelectTextObjectInner | SelectTextObjectAround => {
                self.arm_vim(VimPending::TextObject {
                    inner: *action == SelectTextObjectInner,
                    count,
                })
            }
            ChangeSelection if self.mode() == AppMode::Nor => {
                self.substitute_chars_vim(count, model)
            }
            RepeatLastFindReverse => {
                self.repeat_last_find_vim(true, count);
                false
            }
            SwitchCase => {
                if self.ui_state.current_mode == AppMode::Sel {
                    self.map_visual_selection_vim(model, |c| CaseChange::Toggle.apply(c))
                } else {
                    self.toggle_case_chars_vim(count)
                }
            }
            IncrementNumber => self.change_number(1, count),
            DecrementNumber => self.change_number(-1, count),
            _ => return None,
        };
        Some(edited)
    }

    fn arm(&mut self, pending: HelixPending) -> bool {
        self.arm_helix_pending(pending);
        false
    }

    fn arm_vim(&mut self, pending: VimPending) -> bool {
        self.arm_vim_pending(pending);
        false
    }
}
