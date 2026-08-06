use crate::{
    DataProvider,
    editor::EditorCore,
    keybindings::{CanvasKeyAction, KeyStroke, SequenceTimeout},
};

impl<D: DataProvider> EditorCore<D> {
    /// Whether a key sequence, count, or operator is waiting for more input.
    pub(crate) fn is_sequence_pending(&self) -> bool {
        self.sequence.is_pending(&self.behavior_state)
    }

    /// The fixed key prefix currently waiting.
    pub(crate) fn pending_sequence(&self) -> &[KeyStroke] {
        self.sequence.prefix()
    }

    /// Immediate key continuations for the current fixed prefix.
    pub(crate) fn sequence_hints(&self) -> Vec<(KeyStroke, CanvasKeyAction)> {
        self.sequence
            .hints(self.keybindings.as_ref(), self.ui_state.mode())
    }

    /// Drop the sequence, count, and pending operator without executing them.
    pub(crate) fn abandon_sequence(&mut self) {
        self.sequence.abandon(&mut self.behavior_state);
    }

    /// Set the key-sequence timeout in milliseconds.
    pub fn set_key_sequence_timeout_ms(&mut self, timeout_ms: u64) {
        self.sequence.replace(timeout_ms);
    }

    /// Set the expiration policy for unfinished key sequences.
    pub fn set_key_sequence_timeout(&mut self, timeout: SequenceTimeout) {
        self.sequence.replace(timeout);
    }
}
