use std::time::{Duration, Instant};

use crate::keybindings::{KeyStroke, key_sequence};

/// Expiration policy for an unfinished multi-key sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceTimeout {
    /// Keep waiting until the sequence resolves or is explicitly reset.
    Disabled,
    /// Reset the sequence after this much inactivity.
    After(Duration),
}

impl From<u64> for SequenceTimeout {
    fn from(timeout_ms: u64) -> Self {
        Self::After(Duration::from_millis(timeout_ms))
    }
}

#[derive(Debug, Clone)]
pub struct KeySequenceTracker {
    sequence: Vec<KeyStroke>,
    last_key_time: Instant,
    timeout: SequenceTimeout,
}

impl KeySequenceTracker {
    pub fn new(timeout: impl Into<SequenceTimeout>) -> Self {
        Self {
            sequence: Vec::new(),
            last_key_time: Instant::now(),
            timeout: timeout.into(),
        }
    }

    pub fn reset(&mut self) {
        self.sequence.clear();
        self.last_key_time = Instant::now();
    }

    pub fn add_key(&mut self, stroke: KeyStroke) {
        let now = Instant::now();
        if matches!(self.timeout, SequenceTimeout::After(timeout) if now.duration_since(self.last_key_time) > timeout)
        {
            self.reset();
        }
        self.sequence.push(key_sequence::normalize_stroke(stroke));
        self.last_key_time = now;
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
    fn disabled_timeout_keeps_old_keys() {
        let mut tracker = KeySequenceTracker::new(SequenceTimeout::Disabled);
        tracker.add_key(stroke('g'));
        tracker.last_key_time = Instant::now() - Duration::from_secs(60);

        tracker.add_key(stroke('e'));

        assert_eq!(tracker.sequence().len(), 2);
    }

    #[test]
    fn duration_timeout_resets_old_keys() {
        let mut tracker = KeySequenceTracker::new(SequenceTimeout::After(Duration::from_secs(1)));
        tracker.add_key(stroke('g'));
        tracker.last_key_time = Instant::now() - Duration::from_secs(2);

        tracker.add_key(stroke('e'));

        assert_eq!(tracker.sequence().len(), 1);
    }
}
