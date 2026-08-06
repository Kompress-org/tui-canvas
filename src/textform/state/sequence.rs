use crate::{
    DataProvider,
    keybindings::{CanvasKeyAction, KeyStroke},
    textform::TextFormState,
};

impl<D: DataProvider> TextFormState<D> {
    /// Whether a key sequence, count, or operator is waiting for more input.
    pub fn is_sequence_pending(&self) -> bool {
        self.core.is_sequence_pending()
    }

    /// The fixed key prefix currently waiting.
    pub fn pending_sequence(&self) -> &[KeyStroke] {
        self.core.pending_sequence()
    }

    /// Immediate key continuations for the current fixed prefix.
    pub fn sequence_hints(&self) -> Vec<(KeyStroke, CanvasKeyAction)> {
        self.core.sequence_hints()
    }

    /// Drop every pending sequence form without executing it.
    pub fn abandon_sequence(&mut self) {
        self.core.abandon_sequence();
    }
}
