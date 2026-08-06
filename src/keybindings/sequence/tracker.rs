use crate::keybindings::{KeyStroke, key_sequence};

/// The key prefix typed so far toward a multi-key binding.
///
/// A prefix has no clock. Once a sequence starts it waits indefinitely for the
/// key that resolves it; it ends by matching a binding, by matching nothing, or
/// by being reset — never by elapsed time.
#[derive(Debug, Clone, Default)]
pub struct KeySequenceTracker {
    sequence: Vec<KeyStroke>,
}

impl KeySequenceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.sequence.clear();
    }

    pub fn add_key(&mut self, stroke: KeyStroke) {
        self.sequence.push(key_sequence::normalize_stroke(stroke));
    }

    pub fn sequence(&self) -> &[KeyStroke] {
        &self.sequence
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};

    fn stroke(ch: char) -> KeyStroke {
        KeyStroke {
            code: KeyCode::Char(ch),
            modifiers: KeyModifiers::empty(),
        }
    }

    #[test]
    fn a_prefix_accumulates_without_any_expiry() {
        let mut tracker = KeySequenceTracker::new();
        tracker.add_key(stroke('g'));
        tracker.add_key(stroke('e'));

        assert_eq!(tracker.sequence().len(), 2);
    }

    #[test]
    fn reset_drops_the_prefix() {
        let mut tracker = KeySequenceTracker::new();
        tracker.add_key(stroke('g'));
        tracker.reset();

        assert!(tracker.sequence().is_empty());
    }
}
