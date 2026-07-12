// src/textarea/state/delegate.rs
//! Accessors, movement, mode, and editing methods re-exposed from the
//! underlying [`EditorCore`].
// src/textarea/state.rs
#[cfg(feature = "cursor-style")]
use crate::cursor::CursorManager;
#[cfg(feature = "keybindings")]
use crate::keybindings::CanvasKeyBindings;
use crate::textarea::provider::TextAreaDataProvider;
use crate::{
    canvas::modes::AppMode,
    canvas::state::{EditorState, SelectionState},
    editor::EditorCore,
};
#[cfg(feature = "cursor-style")]
use std::io;




use super::*;

impl<P: TextAreaDataProvider> TextAreaState<P> {
    /// Borrow the underlying [`EditorCore`].
    ///
    /// `TextAreaState` owns an editor core plus textarea behavior. Use this for
    /// core functionality not re-exposed directly on the wrapper.
    /// Borrow the underlying [`EditorCore`].
    pub fn core(&self) -> &EditorCore<P> {
        &self.core
    }

    /// Mutably borrow the underlying [`EditorCore`].
    pub fn core_mut(&mut self) -> &mut EditorCore<P> {
        &mut self.core
    }

    pub fn editor(&self) -> &EditorCore<P> {
        &self.core
    }

    pub fn editor_mut(&mut self) -> &mut EditorCore<P> {
        &mut self.core
    }

    pub fn current_field(&self) -> usize {
        self.core.current_field()
    }

    pub fn cursor_position(&self) -> usize {
        self.core.cursor_position()
    }

    pub fn current_text(&self) -> &str {
        self.core.current_text()
    }

    pub fn mode(&self) -> AppMode {
        self.core.mode()
    }

    pub fn ui_state(&self) -> &EditorState {
        self.core.ui_state()
    }

    pub fn selection_state(&self) -> &SelectionState {
        self.core.selection_state()
    }

    pub(crate) fn selection_endpoints(&self) -> ((usize, usize), (usize, usize)) {
        self.core.selection_endpoints()
    }

    pub fn data_provider(&self) -> &P {
        self.core.data_provider()
    }

    pub fn data_provider_mut(&mut self) -> &mut P {
        self.core.data_provider_mut()
    }

    pub fn move_left(&mut self) -> anyhow::Result<()> {
        self.core.move_left()
    }

    pub fn move_right(&mut self) -> anyhow::Result<()> {
        self.core.move_right()
    }

    pub fn move_up(&mut self) -> bool {
        self.core.move_up()
    }

    pub fn move_down(&mut self) -> bool {
        self.core.move_down()
    }

    pub fn move_first_line(&mut self) -> anyhow::Result<()> {
        self.core.move_first_line()
    }

    pub fn move_last_line(&mut self) -> anyhow::Result<()> {
        self.core.move_last_line()
    }

    pub fn move_line_start(&mut self) {
        self.core.move_line_start();
    }

    pub fn move_line_end(&mut self) {
        self.core.move_line_end();
    }

    pub fn set_cursor_position(&mut self, position: usize) {
        self.core.set_cursor_position(position);
    }

    pub(crate) fn transition_to_field(&mut self, new_field: usize) -> anyhow::Result<()> {
        self.core.transition_to_field(new_field)
    }

    pub fn enter_edit_mode(&mut self) {
        self.core.enter_edit_mode();
    }

    pub fn exit_edit_mode(&mut self) -> anyhow::Result<()> {
        self.core.exit_edit_mode()
    }

    pub fn set_mode(&mut self, mode: AppMode) {
        self.core.set_mode(mode);
    }

    pub fn is_highlight_mode(&self) -> bool {
        self.core.is_highlight_mode()
    }

    pub fn enter_highlight_mode(&mut self) {
        self.core.enter_highlight_mode();
    }

    pub fn enter_highlight_line_mode(&mut self) {
        self.core.enter_highlight_line_mode();
    }

    pub fn exit_highlight_mode(&mut self) {
        self.core.exit_highlight_mode();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn enter_edit_mode_vim(&mut self) {
        self.core.enter_edit_mode_vim();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn set_mode_vim(&mut self, mode: AppMode) {
        self.core.set_mode_vim(mode);
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn exit_highlight_mode_vim(&mut self) {
        self.core.exit_highlight_mode_vim();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn enter_edit_mode_helix(&mut self) {
        self.core.enter_edit_mode_helix();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn ensure_helix_primary_selection(&mut self) {
        self.core.ensure_helix_primary_selection();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn collapse_selection_to_cursor(&mut self) {
        self.core.collapse_selection_to_cursor();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn exit_highlight_mode_emacs(&mut self) {
        self.core.exit_highlight_mode_emacs();
    }

    pub fn insert_char(&mut self, ch: char) -> anyhow::Result<()> {
        self.core.insert_char(ch)
    }

    pub fn insert_text(&mut self, text: &str) -> anyhow::Result<()> {
        self.core.insert_text(text)
    }

    pub fn delete_backward(&mut self) -> anyhow::Result<()> {
        self.core.delete_backward()
    }

    pub fn delete_forward(&mut self) -> anyhow::Result<()> {
        self.core.delete_forward()
    }

    /// Install a built-in keybinding preset and its editing paradigm.
    #[cfg(feature = "keybindings")]
    pub fn use_keybinding_preset(
        &mut self,
        preset: crate::keybindings::BuiltinCanvasKeybindingPreset,
    ) {
        self.core.set_keybinding_preset(preset);
    }

    /// Set custom keybindings for this textarea instance.
    #[cfg(feature = "keybindings")]
    pub fn set_keybindings(&mut self, keybindings: CanvasKeyBindings) {
        self.core.set_keybindings(keybindings);
    }

    /// Move to the start of the next word.
    pub fn move_word_next(&mut self) {
        self.core.move_word_next();
    }

    /// Move to the start of the previous word.
    pub fn move_word_prev(&mut self) {
        self.core.move_word_prev();
    }

    /// Move to the end of the current/next word.
    pub fn move_word_end(&mut self) {
        self.core.move_word_end();
    }

    /// Move to the end of the previous word.
    pub fn move_word_end_prev(&mut self) {
        self.core.move_word_end_prev();
    }

    /// Move to the start of the next WORD (whitespace-delimited, vim `W`).
    pub fn move_big_word_next(&mut self) {
        self.core.move_big_word_next();
    }

    /// Move to the start of the previous WORD (vim `B`).
    pub fn move_big_word_prev(&mut self) {
        self.core.move_big_word_prev();
    }

    /// Move to the end of the current/next WORD (vim `E`).
    pub fn move_big_word_end(&mut self) {
        self.core.move_big_word_end();
    }

    /// Move to the end of the previous WORD (vim `gE`).
    pub fn move_big_word_end_prev(&mut self) {
        self.core.move_big_word_end_prev();
    }

    /// Enter edit mode with the cursor positioned for append (vim `a`).
    pub fn enter_append_mode(&mut self) {
        self.core.enter_append_mode();
    }

    /// The current line's display text (mask/formatter-aware when the
    /// `validation` feature is enabled; otherwise the raw text).
    #[cfg(feature = "validation")]
    pub fn current_display_text(&self) -> String {
        self.core.current_display_text()
    }

    /// The current line's text (raw; no validation feature for masking).
    #[cfg(not(feature = "validation"))]
    pub fn current_display_text(&self) -> String {
        self.core.current_text().to_string()
    }

    /// Cursor position in display coordinates (accounts for a display mask).
    pub fn display_cursor_position(&self) -> usize {
        self.core.display_cursor_position()
    }

    /// Update the terminal cursor style to match the textarea's current mode.
    ///
    /// Unlike the single-line input (which is always insert-style), the textarea
    /// honours the editor's mode: in vim mode this yields a steady block cursor
    /// in normal mode and a bar cursor in insert mode. With the
    /// `cursor-style` feature disabled this is a no-op.
    #[cfg(feature = "cursor-style")]
    pub fn update_cursor_style(&self) -> io::Result<()> {
        CursorManager::update_for_mode(self.core.mode())
    }

    /// No-op when the `cursor-style` feature is disabled.
    #[cfg(not(feature = "cursor-style"))]
    pub fn update_cursor_style(&self) -> std::io::Result<()> {
        Ok(())
    }
}

