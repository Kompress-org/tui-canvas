use crate::canvas::modes::AppMode;
use crate::keybindings::CanvasKeyAction;

use super::{LiteralCommand, VimOperator};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CountedAction {
    pub(crate) action: CanvasKeyAction,
    pub(crate) explicit_count: Option<usize>,
}

impl CountedAction {
    pub(crate) fn count(&self) -> usize {
        self.explicit_count.unwrap_or(1).max(1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EditCommand {
    Action(CountedAction),
    VimOperator {
        operator: VimOperator,
        count: usize,
        // This includes a second operator action for a linewise range.
        motion: CountedAction,
    },
    Literal(LiteralCommand),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InsertOp {
    Command(EditCommand),
    Char(char),
    Enter,
    Tab,
    RegisterText(String),
}

impl InsertOp {
    pub(crate) fn edits_text(&self) -> bool {
        match self {
            Self::Command(EditCommand::Action(binding)) => {
                binding.action.edits_text() || binding.action == CanvasKeyAction::Select
            }
            Self::Command(EditCommand::VimOperator { operator, .. }) => {
                *operator != VimOperator::Yank
            }
            Self::Command(EditCommand::Literal(command)) => command.edits_text(),
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InsertSession {
    pub(crate) start_mode: AppMode,
    pub(crate) entry: EditCommand,
    pub(crate) ops: Vec<InsertOp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RepeatCommand {
    Edit(EditCommand),
    Insert(InsertSession),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InsertRecording {
    session: InsertSession,
    changed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RepeatState {
    insert: Option<InsertRecording>,
    pub(crate) last: Option<RepeatCommand>,
}

impl RepeatState {
    pub(crate) fn is_recording_insert(&self) -> bool {
        self.insert.is_some()
    }

    /// Whether an editing op in `mode` still needs a before/after text check.
    /// Once an insert session has already recorded a change, subsequent ops
    /// inside the same session do not need to diff the buffer again.
    pub(crate) fn needs_change_check(&self, mode: AppMode) -> bool {
        if mode == AppMode::Ins {
            self.insert.as_ref().is_some_and(|r| !r.changed)
        } else {
            true
        }
    }

    /// Commit an active insert session when leaving Insert mode, including when
    /// a host exits insert mode directly via `exit_edit_mode()` / `set_mode()`.
    pub(crate) fn finish_insert(&mut self) {
        if let Some(recording) = self.insert.take() {
            if recording.changed {
                self.last = Some(RepeatCommand::Insert(recording.session));
            }
        }
    }

    pub(crate) fn record(
        &mut self,
        op: InsertOp,
        mode: AppMode,
        next_mode: AppMode,
        changed: bool,
        repeat_normal_edits: bool,
    ) {
        if mode == AppMode::Ins {
            let is_exit = matches!(
                op,
                InsertOp::Command(EditCommand::Action(CountedAction {
                    action: CanvasKeyAction::Exit,
                    ..
                }))
            );
            if !is_exit {
                if let Some(recording) = &mut self.insert {
                    recording.session.ops.push(op);
                    recording.changed |= changed;
                }
            }
            if next_mode != AppMode::Ins {
                self.finish_insert();
            }
            return;
        }

        self.insert = None;
        let InsertOp::Command(entry) = op else {
            return;
        };
        if next_mode == AppMode::Ins {
            self.insert = Some(InsertRecording {
                session: InsertSession {
                    start_mode: mode,
                    entry,
                    ops: Vec::new(),
                },
                changed,
            });
        } else if mode == AppMode::Nor && repeat_normal_edits && changed {
            self.last = Some(RepeatCommand::Edit(entry));
        }
    }
}
