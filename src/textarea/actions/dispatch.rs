// src/textarea/actions/dispatch.rs
#[cfg(feature = "keybindings")]
use crossterm::event::KeyEvent;

#[cfg(all(feature = "keybindings", feature = "commandline"))]
use crate::commandline::CommandLineEventOutcome;

#[cfg(all(feature = "keybindings", feature = "commandline"))]
use crate::canvas::modes::AppMode;
#[cfg(feature = "keybindings")]
use crate::{
    editor::{
        behavior::KeybindingParadigm,
        product::{KeybindingProduct, handle_product_key_event},
        rows::RowModel,
    },
    keybindings::{CanvasKeyAction, KeyEventOutcome},
    textarea::{TextAreaDataProvider, TextAreaState},
};

#[cfg(feature = "keybindings")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn handle_key_event(&mut self, evt: KeyEvent) -> KeyEventOutcome {
        #[cfg(feature = "commandline")]
        {
            // A command waiting for a literal char (`f`, `r`, …) owns the next
            // key, so `:` or `/` there is a literal, not a command line.
            let should_route_commandline = self
                .commandline
                .as_ref()
                .map(|commandline| {
                    commandline.state().is_active()
                        || (!self.is_sequence_pending()
                            && matches!(self.mode(), AppMode::Nor | AppMode::Sel))
                })
                .unwrap_or(false);

            if should_route_commandline && self.pending_prompt().is_none() {
                let outcome = self
                    .commandline
                    .as_mut()
                    .expect("checked commandline presence")
                    .state_mut()
                    .input_key(evt);

                match outcome {
                    CommandLineEventOutcome::Ignored => {}
                    CommandLineEventOutcome::Handled | CommandLineEventOutcome::Cancelled => {
                        return KeyEventOutcome::Consumed(None);
                    }
                    CommandLineEventOutcome::Submitted(submit) => {
                        self.apply_default_commandline_submit(submit);
                        return KeyEventOutcome::Consumed(None);
                    }
                }
            }
        }

        match crate::keybindings::KeyStroke::from_crossterm(evt) {
            Some(stroke) => handle_product_key_event(self, stroke),
            None => KeyEventOutcome::NotMatched,
        }
    }

    /// Run `action` through the pure-editing commands shared with forms and
    /// inputs. `None` when the text area must handle it itself.
    pub(crate) fn dispatch_pure_edit_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> Option<KeyEventOutcome> {
        let edited = self
            .core
            .dispatch_pure_edit_action(action, count, RowModel::Dynamic)?;
        if edited {
            self.note_text_edited();
        }
        Some(KeyEventOutcome::Consumed(None))
    }

    fn dispatch_textarea_key_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> KeyEventOutcome {
        match self.core.keybinding_paradigm() {
            KeybindingParadigm::Helix => self.dispatch_textarea_key_action_helix(action, count),
            KeybindingParadigm::Emacs => self.dispatch_textarea_key_action_emacs(action, count),
            KeybindingParadigm::Vscode => self.dispatch_textarea_key_action_vscode(action, count),
            KeybindingParadigm::Vim => self.dispatch_textarea_key_action_vim(action, count),
        }
    }
}

#[cfg(feature = "keybindings")]
impl<P: TextAreaDataProvider> KeybindingProduct for TextAreaState<P> {
    type Provider = P;

    fn core(&self) -> &crate::editor::EditorCore<Self::Provider> {
        &self.core
    }

    fn core_mut(&mut self) -> &mut crate::editor::EditorCore<Self::Provider> {
        &mut self.core
    }

    fn row_model(&self) -> RowModel {
        RowModel::Dynamic
    }

    fn note_text_edited(&mut self) {
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
    }

    fn handle_insert_enter(&mut self) -> KeyEventOutcome {
        if self.core.keybinding_paradigm() == KeybindingParadigm::Vscode
            && self.vscode_selection_active()
        {
            self.vscode_delete_selection(crate::editor::features::history::EditKind::Other);
        }
        self.insert_newline();
        KeyEventOutcome::Consumed(None)
    }

    fn handle_insert_tab(&mut self) -> KeyEventOutcome {
        self.insert_tab_spaces();
        KeyEventOutcome::Consumed(None)
    }

    fn handle_plain_insert_char(&mut self, ch: char) -> KeyEventOutcome {
        if self.core.keybinding_paradigm() == KeybindingParadigm::Vscode
            && self.vscode_selection_active()
        {
            self.vscode_delete_selection(crate::editor::features::history::EditKind::Insert);
        }
        self.enter_edit_mode();
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
        if self.insert_char(ch).is_ok() {
            KeyEventOutcome::Consumed(None)
        } else {
            KeyEventOutcome::NotMatched
        }
    }

    fn dispatch_product_key_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> KeyEventOutcome {
        if action.is_multi_cursor_command() {
            if self
                .core
                .dispatch_multicursor_action(action, count, RowModel::Dynamic)
            {
                self.note_text_edited();
            }
            return KeyEventOutcome::Consumed(None);
        }
        self.dispatch_textarea_key_action(action, count)
    }
}
