use crate::{
    canvas::modes::AppMode,
    editor::behavior::EditorBehaviorState,
    keybindings::{CanvasKeyAction, CanvasKeyBindings, KeySequenceTracker, KeyStroke, SequenceTimeout},
};

/// Sequence state and lifecycle shared by every editor surface.
#[derive(Debug)]
pub(crate) struct EditorSequence {
    tracker: KeySequenceTracker,
}

impl EditorSequence {
    pub(crate) fn new(timeout: impl Into<SequenceTimeout>) -> Self {
        Self {
            tracker: KeySequenceTracker::new(timeout),
        }
    }

    pub(crate) fn replace(&mut self, timeout: impl Into<SequenceTimeout>) {
        self.tracker = KeySequenceTracker::new(timeout);
    }

    pub(crate) fn add_key(&mut self, stroke: KeyStroke) {
        self.tracker.add_key(stroke);
    }

    pub(crate) fn reset(&mut self) {
        self.tracker.reset();
    }

    pub(crate) fn prefix(&self) -> &[KeyStroke] {
        self.tracker.sequence()
    }

    pub(crate) fn is_pending(&self, behavior: &EditorBehaviorState) -> bool {
        !self.prefix().is_empty()
            || behavior.vim().has_count()
            || behavior.vim().has_pending_operator()
    }

    pub(crate) fn hints(
        &self,
        keybindings: Option<&CanvasKeyBindings>,
        mode: AppMode,
    ) -> Vec<(KeyStroke, CanvasKeyAction)> {
        if self.prefix().is_empty() {
            return Vec::new();
        }
        keybindings
            .map(|keybindings| keybindings.sequence_hints(mode, self.prefix()))
            .unwrap_or_default()
    }

    pub(crate) fn abandon(&mut self, behavior: &mut EditorBehaviorState) {
        self.reset();
        behavior.vim_mut().reset_count();
        behavior.vim_mut().clear_pending_operator();
    }
}
