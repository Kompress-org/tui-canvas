use crate::canvas::modes::AppMode;
use crate::keybindings::KeyStroke;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RepeatStep {
    Key { stroke: KeyStroke, mode: AppMode },
    InsertText(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RepeatState {
    pub(crate) pending: Vec<RepeatStep>,
    pub(crate) last: Vec<RepeatStep>,
    pub(crate) recording_insert: bool,
    pub(crate) insert_changed: bool,
    pub(crate) replaying: bool,
    pub(crate) edit_revision: usize,
}
