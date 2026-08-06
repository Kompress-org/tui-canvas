use crate::{
    canvas::modes::AppMode,
    keybindings::{CanvasKeyAction, CanvasKeyBindings, KeyStroke},
};

impl CanvasKeyBindings {
    /// The immediate continuations of `prefix` in `mode`, paired with their
    /// eventual actions and deduplicated by key.
    pub fn sequence_hints(
        &self,
        mode: AppMode,
        prefix: &[KeyStroke],
    ) -> Vec<(KeyStroke, CanvasKeyAction)> {
        let Some(bindings) = self.bindings_for_mode(mode) else {
            return Vec::new();
        };

        let mut hints = Vec::new();
        for binding in bindings {
            if binding.sequence.len() <= prefix.len() || !binding.sequence.starts_with(prefix) {
                continue;
            }
            let next = binding.sequence[prefix.len()].clone();
            if hints.iter().any(|(stroke, _)| *stroke == next) {
                continue;
            }
            hints.push((next, binding.action.clone()));
        }
        hints
    }
}
