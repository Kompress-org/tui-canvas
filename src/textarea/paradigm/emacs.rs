// src/textarea/paradigm/emacs.rs
#[cfg(feature = "keybindings")]
use crate::{
    keybindings::{CanvasKeyAction, KeyEventOutcome},
    textarea::{TextAreaDataProvider, TextAreaState},
};

#[cfg(feature = "keybindings")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub(crate) fn dispatch_textarea_key_action_emacs(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> KeyEventOutcome {
        // Word/line kills (VSCode's Ctrl+Backspace / Ctrl+Delete, Emacs-style
        // line kills) are the paradigm-agnostic pure-editing commands.
        if let Some(outcome) = self.dispatch_pure_edit_action(action, count) {
            return outcome;
        }

        if let Some(outcome) = self.dispatch_shared_textarea_key_action(action, count) {
            return outcome;
        }

        match action {
            CanvasKeyAction::DeleteSelection => {
                self.kill_region_emacs();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::DeleteSelectionNoYank => {
                self.delete_region_emacs();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::YankSelection => {
                self.copy_region_emacs();
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::PasteAfter => {
                self.paste_after_emacs(count);
                KeyEventOutcome::Consumed(None)
            }
            CanvasKeyAction::PasteBefore => {
                self.paste_before_emacs(count);
                KeyEventOutcome::Consumed(None)
            }
            _ => self.execute_canvas_key_action(action, count),
        }
    }
}
