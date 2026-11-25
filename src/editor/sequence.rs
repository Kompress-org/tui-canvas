//! The editor's in-flight key sequence: the prefix typed so far toward a
//! multi-key binding, plus the lifecycle shared by every editor surface.
//!
//! A prefix has no clock. Once a sequence starts it waits indefinitely for the
//! key that resolves it; it ends by matching a binding, by matching nothing, or
//! by being abandoned — never by elapsed time.

use crate::{
    DataProvider,
    canvas::modes::AppMode,
    editor::{EditorCore, behavior::EditorBehaviorState},
    keybindings::{CanvasKeyAction, CanvasKeyBindings, KeyStroke, key_sequence},
};

/// Sequence state and lifecycle shared by every editor surface.
///
/// The count and pending operator live on [`EditorBehaviorState`] rather than
/// here, because that state serves the whole editor (yank registers, paradigm)
/// and not just sequencing — so the methods that need it take it as an argument.
#[derive(Debug, Default)]
pub(crate) struct EditorSequence {
    prefix: Vec<KeyStroke>,
}

impl EditorSequence {
    pub(crate) fn add_key(&mut self, stroke: KeyStroke) {
        self.prefix.push(key_sequence::normalize_stroke(stroke));
    }

    pub(crate) fn reset(&mut self) {
        self.prefix.clear();
    }

    pub(crate) fn prefix(&self) -> &[KeyStroke] {
        &self.prefix
    }

    pub(crate) fn is_pending(&self, behavior: &EditorBehaviorState) -> bool {
        !self.prefix.is_empty()
            || behavior.vim().has_count()
            || behavior.vim().has_pending_operator()
            || behavior.pending().is_waiting()
    }

    pub(crate) fn hints(
        &self,
        keybindings: Option<&CanvasKeyBindings>,
        mode: AppMode,
    ) -> Vec<(KeyStroke, CanvasKeyAction)> {
        if self.prefix.is_empty() {
            return Vec::new();
        }
        keybindings
            .map(|keybindings| keybindings.sequence_hints(mode, &self.prefix))
            .unwrap_or_default()
    }

    pub(crate) fn abandon(&mut self, behavior: &mut EditorBehaviorState) {
        self.reset();
        behavior.vim_mut().reset_count();
        behavior.vim_mut().clear_pending_operator();
        behavior.pending_mut().cancel();
    }
}

impl<D: DataProvider> EditorCore<D> {
    /// Whether a key sequence, count, operator, or literal-character capture
    /// is waiting for more input.
    pub(crate) fn is_sequence_pending(&self) -> bool {
        self.sequence.is_pending(&self.behavior_state)
    }

    /// The fixed key prefix currently waiting. Literal-character captures are
    /// not enumerable and therefore report an empty prefix.
    pub(crate) fn pending_sequence(&self) -> &[KeyStroke] {
        if self.behavior_state.pending().is_waiting() {
            return &[];
        }
        self.sequence.prefix()
    }

    /// Immediate key continuations for the current fixed prefix.
    pub(crate) fn sequence_hints(&self) -> Vec<(KeyStroke, CanvasKeyAction)> {
        if self.behavior_state.pending().is_waiting() {
            return Vec::new();
        }
        self.sequence
            .hints(self.keybindings.as_ref(), self.ui_state.mode())
    }

    /// Drop the sequence, count, pending operator, and literal-character
    /// capture without executing them.
    pub(crate) fn abandon_sequence(&mut self) {
        self.sequence.abandon(&mut self.behavior_state);
        if !self.behavior_state.repeat.recording_insert {
            self.behavior_state.repeat.pending.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keybindings::{KeyCode, KeyModifiers};

    fn stroke(ch: char) -> KeyStroke {
        KeyStroke {
            code: KeyCode::Char(ch),
            modifiers: KeyModifiers::empty(),
        }
    }

    #[test]
    fn a_prefix_accumulates_without_any_expiry() {
        let mut sequence = EditorSequence::default();
        sequence.add_key(stroke('g'));
        sequence.add_key(stroke('e'));

        assert_eq!(sequence.prefix().len(), 2);
    }

    #[test]
    fn reset_drops_the_prefix() {
        let mut sequence = EditorSequence::default();
        sequence.add_key(stroke('g'));
        sequence.reset();

        assert!(sequence.prefix().is_empty());
    }
}
