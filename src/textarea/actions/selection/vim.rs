// src/textarea/actions/selection/vim.rs
use crate::textarea::{TextAreaDataProvider, TextAreaState};

impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub(crate) fn yank_primary_selection_vim(&mut self) {
        self.yank_selection();
        self.exit_highlight_mode_vim();
    }

    /// Visual-mode `d`/`x`: delete the selection (optionally yanking) and drop
    /// back to normal mode. Reuses the shared selection-delete primitive.
    pub(crate) fn delete_selection_vim(&mut self, yank: bool, count: usize) {
        for _ in 0..count.max(1) {
            if !self.delete_selection_once(yank) {
                break;
            }
        }
        self.exit_highlight_mode_vim();
    }

    /// Visual-mode `c`/`s`: delete the selection and enter insert mode at the
    /// start of the removed text.
    pub(crate) fn change_selection_vim(&mut self, count: usize) {
        for _ in 0..count.max(1) {
            if !self.delete_selection_once(true) {
                break;
            }
        }
        self.enter_edit_mode_vim();
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
    }

    /// Visual-mode `>`: indent the selected lines once and return to normal.
    pub(crate) fn indent_selection_vim(&mut self, count: usize) {
        self.indent_selection_helix(count);
        self.exit_highlight_mode_vim();
    }

    /// Visual-mode `<`: unindent the selected lines once and return to normal.
    pub(crate) fn unindent_selection_vim(&mut self, count: usize) {
        self.unindent_selection_helix(count);
        self.exit_highlight_mode_vim();
    }
}
