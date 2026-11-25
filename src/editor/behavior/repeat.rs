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
pub(crate) enum RecordedOp {
    Command(EditCommand),
    Char(char),
    Enter,
    Tab,
    RegisterText(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InsertSession {
    pub(crate) start_mode: AppMode,
    pub(crate) entry: EditCommand,
    pub(crate) ops: Vec<RecordedOp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RepeatCommand {
    Edit(EditCommand),
    Insert(InsertSession),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RepeatState {
    insert: Option<InsertSession>,
    insert_changed: bool,
    pub(crate) last: Option<RepeatCommand>,
    pub(crate) edit_revision: usize,
}

impl RepeatState {
    pub(crate) fn is_recording_insert(&self) -> bool {
        self.insert.is_some()
    }

    /// Commit an active insert session when leaving Insert mode, including when
    /// a host exits insert mode directly via `exit_edit_mode()` / `set_mode()`.
    pub(crate) fn finish_insert(&mut self) {
        let changed = std::mem::take(&mut self.insert_changed);
        if let Some(session) = self.insert.take() {
            if changed {
                self.last = Some(RepeatCommand::Insert(session));
            }
        }
    }

    pub(crate) fn record(
        &mut self,
        op: RecordedOp,
        mode: AppMode,
        next_mode: AppMode,
        changed: bool,
        repeat_normal_edits: bool,
    ) {
        if mode == AppMode::Ins {
            let is_exit = matches!(
                op,
                RecordedOp::Command(EditCommand::Action(CountedAction {
                    action: CanvasKeyAction::Exit,
                    ..
                }))
            );
            if !is_exit {
                if let Some(session) = &mut self.insert {
                    session.ops.push(op);
                    self.insert_changed |= changed;
                }
            }
            if next_mode != AppMode::Ins {
                self.finish_insert();
            }
            return;
        }

        self.insert = None;
        self.insert_changed = false;
        let RecordedOp::Command(entry) = op else {
            return;
        };
        if next_mode == AppMode::Ins {
            self.insert = Some(InsertSession {
                start_mode: mode,
                entry,
                ops: Vec::new(),
            });
            self.insert_changed = changed;
        } else if mode == AppMode::Nor && repeat_normal_edits && changed {
            self.last = Some(RepeatCommand::Edit(entry));
        }
    }
}
