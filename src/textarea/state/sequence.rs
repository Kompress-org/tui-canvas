use crate::{
    keybindings::{CanvasKeyAction, KeyStroke},
    textarea::{TextAreaDataProvider, TextAreaState},
};

impl<P: TextAreaDataProvider> TextAreaState<P> {
    /// Whether a key sequence, count, operator, or literal-character capture is
    /// currently waiting for more input.
    pub fn is_sequence_pending(&self) -> bool {
        self.core.is_sequence_pending()
            || self.vim_pending.is_some()
            || self.helix_pending.is_some()
    }

    /// The fixed key prefix currently waiting. Literal-character captures are
    /// intentionally not enumerable and therefore return an empty prefix.
    pub fn pending_sequence(&self) -> &[KeyStroke] {
        if self.vim_pending.is_some() || self.helix_pending.is_some() {
            return &[];
        }
        self.core.pending_sequence()
    }

    /// Immediate key continuations for the current fixed prefix.
    pub fn sequence_hints(&self) -> Vec<(KeyStroke, CanvasKeyAction)> {
        if self.vim_pending.is_some() || self.helix_pending.is_some() {
            return Vec::new();
        }
        self.core.sequence_hints()
    }

    /// Drop every pending sequence form without executing it.
    pub fn abandon_sequence(&mut self) {
        self.core.abandon_sequence();
        self.vim_pending = None;
        self.helix_pending = None;
    }
}
