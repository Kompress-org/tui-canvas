// src/editor/text_edit/pending.rs
//! Arming and resolving commands that wait for a literal character.

use super::RowModel;
use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::editor::EditorCore;
use crate::editor::behavior::{
    CharFind, HelixFind, HelixPending, LiteralCommand, VimOperator, VimPending,
};
use crate::keybindings::{CanvasKeyAction, KeyCode, KeyModifiers, KeyStroke};

/// The literal char a key stands for while a command waits for one: a plain
/// (or shifted) char, or `Enter` as a line break. `None` cancels the command.
pub(crate) fn pending_literal(stroke: &KeyStroke) -> Option<char> {
    let plain = !stroke.modifiers.contains(KeyModifiers::CONTROL)
        && !stroke.modifiers.contains(KeyModifiers::ALT);
    match stroke.code {
        KeyCode::Char(ch) if plain => Some(ch),
        KeyCode::Enter if plain => Some('\n'),
        _ => None,
    }
}

impl<D: DataProvider> EditorCore<D> {
    /// Whether a command is waiting for a literal character.
    pub(crate) fn has_pending_char(&self) -> bool {
        self.behavior_state.pending().is_waiting()
    }

    pub(crate) fn arm_helix_pending(&mut self, pending: HelixPending) {
        self.behavior_state.pending_mut().helix_pending = Some(pending);
    }

    pub(crate) fn arm_vim_pending(&mut self, pending: VimPending) {
        self.behavior_state.pending_mut().vim_pending = Some(pending);
    }

    /// While a Vim operator (`d`/`c`/`y`) is pending, arm any motion action
    /// that needs a trailing literal character (`f`/`F`/`t`/`T` or text-object
    /// prefixes `select_text_object_inner`/`around`), keeping the operator
    /// armed. Returns `true` when armed.
    pub(crate) fn arm_vim_operator_pending_char(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> bool {
        let pending = match action {
            CanvasKeyAction::FindNextChar => VimPending::Find {
                till: false,
                forward: true,
                count,
            },
            CanvasKeyAction::FindPrevChar => VimPending::Find {
                till: false,
                forward: false,
                count,
            },
            CanvasKeyAction::TillNextChar => VimPending::Find {
                till: true,
                forward: true,
                count,
            },
            CanvasKeyAction::TillPrevChar => VimPending::Find {
                till: true,
                forward: false,
                count,
            },
            CanvasKeyAction::SelectTextObjectInner => VimPending::TextObject { inner: true, count },
            CanvasKeyAction::SelectTextObjectAround => VimPending::TextObject {
                inner: false,
                count,
            },
            _ => return false,
        };
        self.arm_vim_pending(pending);
        true
    }

    /// Resolve the waiting command with its literal, or cancel it.
    pub(crate) fn take_pending_literal(&mut self, ch: Option<char>) -> Option<LiteralCommand> {
        let pending = self.behavior_state.pending_mut();
        if let Some(pending) = pending.helix_pending.take() {
            return ch.map(|ch| LiteralCommand::Helix { pending, ch });
        }
        let pending = pending.vim_pending.take()?;
        let Some(ch) = ch else {
            self.behavior_state.vim_mut().clear_pending_operator();
            return None;
        };
        let operator = self
            .behavior_state
            .vim()
            .pending_operator()
            .map(|op| op.operator);
        Some(match pending {
            VimPending::TextObject { inner, count } => LiteralCommand::VimTextObject {
                operator,
                inner,
                count,
                ch,
            },
            VimPending::Find {
                till,
                forward,
                count,
            } => LiteralCommand::VimFind {
                operator,
                find: CharFind { ch, till, forward },
                count,
                repeated: false,
            },
            VimPending::Replace { count } => LiteralCommand::VimReplace { count, ch },
        })
    }

    /// Resolve an operator's `;` or `,` to the find it uses now.
    pub(crate) fn resolve_operator_repeat_find(
        &self,
        operator: VimOperator,
        count: usize,
        reverse: bool,
    ) -> Option<LiteralCommand> {
        let mut find = self.behavior_state.pending().vim_last_find?;
        find.forward ^= reverse;
        Some(LiteralCommand::VimFind {
            operator: Some(operator),
            find,
            count,
            repeated: true,
        })
    }

    pub(crate) fn apply_literal_command(
        &mut self,
        command: LiteralCommand,
        model: RowModel,
    ) -> bool {
        let anchor = self
            .behavior_state
            .vim()
            .pending_operator()
            .map_or_else(|| self.cursor_pair(), |op| op.anchor);
        self.behavior_state.vim_mut().clear_pending_operator();
        match command {
            LiteralCommand::Helix { pending, ch } => self.resolve_helix_pending(pending, ch, model),
            LiteralCommand::VimTextObject {
                operator,
                inner,
                count,
                ch,
            } => self.apply_text_object(ch, inner, count, model, operator),
            LiteralCommand::VimFind {
                operator,
                find,
                count,
                repeated,
            } => {
                let CharFind { ch, till, forward } = find;
                if ch == '\n' {
                    return false; // Vim finds never cross the line
                }
                if !repeated {
                    self.behavior_state.pending_mut().vim_last_find = Some(find);
                }
                // `f`/`t` are inclusive, `F`/`T` exclusive for a Vim operator.
                self.find_char_vim(ch, till, forward, count, repeated)
                    && operator.is_some_and(|operator| {
                        self.finish_operator_charwise_vim(operator, anchor, forward, model)
                    })
            }
            LiteralCommand::VimReplace { count, ch } => {
                if self.ui_state.current_mode == AppMode::Sel {
                    (ch != '\n' || model != RowModel::Fixed)
                        && self.map_visual_selection_vim(model, |_| ch)
                } else {
                    self.replace_chars_vim(ch, count, model)
                }
            }
        }
    }

    fn resolve_helix_pending(&mut self, pending: HelixPending, ch: char, model: RowModel) -> bool {
        match pending {
            HelixPending::Find {
                till,
                forward,
                count,
            } => {
                let find = HelixFind {
                    find: CharFind { ch, till, forward },
                    count,
                };
                self.behavior_state.pending_mut().helix_last_find = Some(find);
                self.find_char_helix(find, model);
                false
            }
            HelixPending::TextObject { inner } => self.apply_text_object(ch, inner, 1, model, None),
            HelixPending::Replace => self.replace_selection_with_char(ch, model),
            HelixPending::SurroundAdd => self.surround_add(ch),
            HelixPending::SurroundDelete => self.surround_delete(ch, model),
            HelixPending::SurroundReplaceFrom => {
                if ch != '\n' {
                    self.arm_helix_pending(HelixPending::SurroundReplaceTo { from: ch });
                }
                false
            }
            HelixPending::SurroundReplaceTo { from } => self.surround_replace(from, ch, model),
        }
    }
}
