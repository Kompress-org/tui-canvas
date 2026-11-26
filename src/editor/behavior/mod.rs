// src/editor/behavior/mod.rs
mod paradigm;
mod pending;
#[cfg(feature = "keybindings")]
mod repeat;
mod vim;
mod yank;

pub(crate) use paradigm::KeybindingParadigm;
pub(crate) use pending::{
    CaseChange, CharFind, HelixFind, HelixPending, LiteralCommand, PendingCharState, VimPending,
};
pub use pending::{PendingPrompt, PromptKind};
#[cfg(feature = "keybindings")]
pub(crate) use repeat::{CountedAction, EditCommand, RecordedOp, RepeatCommand};
pub(crate) use vim::VimBehaviorState;
#[allow(unused_imports)]
pub(crate) use vim::{VimOperator, VimPendingOperator};
pub(crate) use yank::{YankBehaviorState, YankRegister};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EditorBehaviorState {
    vim: VimBehaviorState,
    yank: YankBehaviorState,
    paradigm: KeybindingParadigm,
    pending: PendingCharState,
    pub(crate) prompt: Option<PendingPrompt>,
    #[cfg(feature = "keybindings")]
    pub(crate) repeat: repeat::RepeatState,
}

impl EditorBehaviorState {
    pub(crate) fn vim_mut(&mut self) -> &mut VimBehaviorState {
        &mut self.vim
    }

    pub(crate) fn vim(&self) -> &VimBehaviorState {
        &self.vim
    }

    pub(crate) fn yank(&self) -> &YankBehaviorState {
        &self.yank
    }

    pub(crate) fn yank_mut(&mut self) -> &mut YankBehaviorState {
        &mut self.yank
    }

    pub(crate) fn pending(&self) -> &PendingCharState {
        &self.pending
    }

    pub(crate) fn pending_mut(&mut self) -> &mut PendingCharState {
        &mut self.pending
    }

    pub(crate) fn paradigm(&self) -> KeybindingParadigm {
        self.paradigm
    }

    pub(crate) fn set_paradigm(&mut self, paradigm: KeybindingParadigm) {
        self.paradigm = paradigm;
    }
}
