// src/textinput/state/mod.rs
#[cfg(feature = "crossterm")]
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
#[cfg(feature = "cursor-style")]
use std::io;

#[cfg(feature = "cursor-style")]
use crate::CursorManager;
#[cfg(feature = "gui")]
use crate::gui_utils::{
    compute_h_scroll_with_padding, display_cols_up_to, display_width, effective_right_pad,
};
use crate::textinput::provider::{TextInputDataProvider, TextInputProvider};
#[cfg(feature = "keybindings")]
use crate::{
    canvas::modes::AppMode,
    keybindings::{KeyCode as StrokeKeyCode, KeyEventOutcome, KeyStroke},
};
use crate::{canvas::state::EditorState, textform::TextFormState};

#[cfg(feature = "gui")]
use ratatui::{layout::Rect, widgets::Block};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputEventOutcome {
    Ignored,
    Handled,
    Submitted,
}

/// Single-line text input widget state.
///
/// Wraps a single-field [`TextFormState`]. Editing, cursor, and movement methods
/// from the form are available directly, and the form can be reached explicitly
/// via [`TextInputState::form`] / [`TextInputState::form_mut`].
/// With the `validation` and `computed` features enabled, the corresponding
/// helper methods are re-exposed as inherent methods on this type.
pub struct TextInputState<P: TextInputDataProvider = TextInputProvider> {
    pub(crate) form: TextFormState<P>,
    pub(crate) placeholder: Option<String>,
    pub(crate) suggestion_suffix: Option<String>,
    pub(crate) overflow_indicator: char,
    pub(crate) h_scroll: u16,
    #[cfg(feature = "gui")]
    pub(crate) edited_this_frame: bool,
}

impl<P: TextInputDataProvider + Default> Default for TextInputState<P> {
    fn default() -> Self {
        Self {
            form: TextFormState::new(P::default()),
            placeholder: None,
            suggestion_suffix: None,
            overflow_indicator: '$',
            h_scroll: 0,
            #[cfg(feature = "gui")]
            edited_this_frame: false,
        }
    }
}

impl<P: TextInputDataProvider> std::ops::Deref for TextInputState<P> {
    type Target = TextFormState<P>;

    fn deref(&self) -> &Self::Target {
        &self.form
    }
}

impl<P: TextInputDataProvider> std::ops::DerefMut for TextInputState<P> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.form
    }
}

impl<P: TextInputDataProvider> TextInputState<P> {
    pub fn with_provider(provider: P) -> Self {
        Self {
            form: TextFormState::new(provider),
            placeholder: None,
            suggestion_suffix: None,
            overflow_indicator: '$',
            h_scroll: 0,
            #[cfg(feature = "gui")]
            edited_this_frame: false,
        }
    }

    pub fn from_text<S: Into<String>>(text: S) -> Self {
        Self::with_provider(P::from_text(text.into()))
    }

    pub fn text(&self) -> String {
        self.form.data_provider().to_text()
    }

    pub fn set_text<S: Into<String>>(&mut self, text: S) {
        self.form.data_provider_mut().set_text(text.into());
        self.form.ui_state.current_field = 0;
        let cursor = self.current_text().chars().count();
        self.form.set_cursor_raw(cursor);
        self.form.clear_secondary_cursors();
        self.clear_suggestion_suffix();
        self.h_scroll = 0;
    }

    pub fn set_placeholder<S: Into<String>>(&mut self, s: S) {
        self.placeholder = Some(s.into());
    }

    pub fn suggestion_suffix(&self) -> Option<&str> {
        self.suggestion_suffix.as_deref()
    }

    pub fn set_suggestion_suffix<S: Into<String>>(&mut self, suffix: S) {
        let suffix = suffix.into();
        self.suggestion_suffix = if suffix.is_empty() {
            None
        } else {
            Some(suffix)
        };
    }

    pub fn clear_suggestion_suffix(&mut self) {
        self.suggestion_suffix = None;
    }

    pub fn accept_suggestion_suffix(&mut self) -> TextInputEventOutcome {
        let Some(suffix) = self.suggestion_suffix.clone() else {
            return TextInputEventOutcome::Ignored;
        };

        if suffix.is_empty() {
            self.clear_suggestion_suffix();
            return TextInputEventOutcome::Ignored;
        }

        self.enter_edit_mode();
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
        self.clear_suggestion_suffix();
        let _ = self.insert_text(&suffix);
        TextInputEventOutcome::Handled
    }

    pub fn set_overflow_indicator(&mut self, ch: char) {
        self.overflow_indicator = ch;
    }

    pub fn paste(&mut self, text: &str) -> TextInputEventOutcome {
        let filtered: String = text
            .chars()
            .filter(|&ch| ch != '\n' && ch != '\r')
            .collect();

        if filtered.is_empty() {
            return TextInputEventOutcome::Ignored;
        }

        self.enter_edit_mode();
        self.clear_suggestion_suffix();
        #[cfg(feature = "gui")]
        {
            self.edited_this_frame = true;
        }
        let _ = self.insert_text(&filtered);
        TextInputEventOutcome::Handled
    }

    /// Update terminal cursor style for this single-line input.
    ///
    /// Follows the editor's current mode so that Helix/Vim-style modal editing
    /// produces the correct cursor: a steady block in normal mode, a beam in
    /// insert mode, and a blinking block for selections.
    #[cfg(feature = "cursor-style")]
    pub fn update_cursor_style(&self) -> io::Result<()> {
        CursorManager::update_for_mode(self.form.mode())
    }

    #[cfg(not(feature = "cursor-style"))]
    pub fn update_cursor_style(&self) -> std::io::Result<()> {
        Ok(())
    }

    // TODO: Replace direct crossterm event coupling with a backend-agnostic
    // input abstraction so terminal input backends can be swapped cleanly.
    #[cfg(feature = "crossterm")]
    pub fn handle_event(&mut self, event: Event) -> TextInputEventOutcome {
        match event {
            Event::Key(key) => self.input(key),
            Event::Paste(text) => self.paste(&text),
            _ => TextInputEventOutcome::Ignored,
        }
    }

    /// Route a key through the installed modal keybindings.
    ///
    /// Shadows [`TextFormState::handle_key_stroke`] to add the single-line
    /// input's own behavior: `Tab` in insert mode accepts the inline
    /// suggestion suffix, and any edit or cursor move drops a stale suffix.
    #[cfg(feature = "keybindings")]
    pub fn handle_key_stroke(&mut self, stroke: KeyStroke) -> KeyEventOutcome {
        if self.form.mode() == AppMode::Ins
            && stroke.code == StrokeKeyCode::Tab
            && stroke.modifiers.is_empty()
            && self.accept_suggestion_suffix() == TextInputEventOutcome::Handled
        {
            return KeyEventOutcome::Consumed(None);
        }

        let before = self.key_effect_snapshot();
        let outcome = self.form.handle_key_stroke(stroke);
        if self.key_effect_snapshot() != before {
            self.clear_suggestion_suffix();
            #[cfg(feature = "gui")]
            {
                self.edited_this_frame = true;
            }
        }
        outcome
    }

    /// Crossterm entry point for [`TextInputState::handle_key_stroke`].
    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    pub fn handle_key_event(&mut self, evt: KeyEvent) -> KeyEventOutcome {
        match KeyStroke::from_crossterm(evt) {
            Some(stroke) => self.handle_key_stroke(stroke),
            None => KeyEventOutcome::NotMatched,
        }
    }

    /// Text, cursors, and mode — what a key must change to count as an edit.
    #[cfg(feature = "keybindings")]
    fn key_effect_snapshot(&self) -> (String, usize, AppMode, crate::SelectionSet) {
        (
            self.current_text().to_string(),
            self.cursor_position(),
            self.form.mode(),
            self.form.selections(),
        )
    }

    /// Modal input: `Enter` submits unless a suggestion dropdown or a pending
    /// key sequence wants it; every other key goes through the keybindings.
    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    fn input_with_keybindings(&mut self, key: KeyEvent) -> TextInputEventOutcome {
        if key.code == KeyCode::Enter && !self.form.is_sequence_pending() {
            #[cfg(feature = "suggestions")]
            let dropdown_open = self.form.is_suggestions_open();
            #[cfg(not(feature = "suggestions"))]
            let dropdown_open = false;
            if !dropdown_open {
                return TextInputEventOutcome::Submitted;
            }
        }

        match self.handle_key_event(key) {
            KeyEventOutcome::Consumed(_) | KeyEventOutcome::Pending => {
                TextInputEventOutcome::Handled
            }
            KeyEventOutcome::NotMatched
            | KeyEventOutcome::ExitTop
            | KeyEventOutcome::ExitBottom => TextInputEventOutcome::Ignored,
        }
    }

    #[cfg(feature = "crossterm")]
    pub fn input(&mut self, key: KeyEvent) -> TextInputEventOutcome {
        if key.kind != KeyEventKind::Press {
            return TextInputEventOutcome::Ignored;
        }

        #[cfg(feature = "keybindings")]
        if self.form.core().keybindings.is_some() {
            return self.input_with_keybindings(key);
        }

        match (key.code, key.modifiers) {
            (KeyCode::Enter, _) => TextInputEventOutcome::Submitted,
            (KeyCode::Tab, KeyModifiers::NONE) => self.accept_suggestion_suffix(),
            (KeyCode::Backspace, _) => {
                self.clear_suggestion_suffix();
                #[cfg(feature = "gui")]
                {
                    self.edited_this_frame = true;
                }
                let _ = self.delete_backward();
                TextInputEventOutcome::Handled
            }
            (KeyCode::Delete, _) => {
                self.clear_suggestion_suffix();
                #[cfg(feature = "gui")]
                {
                    self.edited_this_frame = true;
                }
                let _ = self.delete_forward();
                TextInputEventOutcome::Handled
            }
            (KeyCode::Left, _) => {
                let _ = self.move_left();
                TextInputEventOutcome::Handled
            }
            (KeyCode::Right, _) => {
                let _ = self.move_right();
                TextInputEventOutcome::Handled
            }
            (KeyCode::Up, _) | (KeyCode::Down, _) => TextInputEventOutcome::Ignored,
            (KeyCode::Home, _) | (KeyCode::Char('a'), KeyModifiers::CONTROL) => {
                self.move_line_start();
                TextInputEventOutcome::Handled
            }
            (KeyCode::End, _) | (KeyCode::Char('e'), KeyModifiers::CONTROL) => {
                self.move_line_end();
                TextInputEventOutcome::Handled
            }
            (KeyCode::Char('b'), KeyModifiers::ALT) => {
                self.move_word_prev();
                TextInputEventOutcome::Handled
            }
            (KeyCode::Char('f'), KeyModifiers::ALT) => {
                self.move_word_next();
                TextInputEventOutcome::Handled
            }
            (KeyCode::Char('e'), KeyModifiers::ALT) => {
                self.move_word_end();
                TextInputEventOutcome::Handled
            }
            (KeyCode::Char(c), m) if m.is_empty() => {
                self.enter_edit_mode();
                self.clear_suggestion_suffix();
                #[cfg(feature = "gui")]
                {
                    self.edited_this_frame = true;
                }
                let _ = self.insert_char(c);
                TextInputEventOutcome::Handled
            }
            _ => TextInputEventOutcome::Ignored,
        }
    }

    #[cfg(feature = "gui")]
    pub fn cursor(&self, area: Rect, block: Option<&Block<'_>>) -> (u16, u16) {
        let inner = if let Some(b) = block {
            b.inner(area)
        } else {
            area
        };
        #[cfg(feature = "keybindings")]
        if let Some(prompt) = self.pending_prompt() {
            return crate::gui_utils::prompt_cursor_position(prompt, inner);
        }
        let text = self.current_display_text_for_render();
        let cursor_cols = display_cols_up_to(&text, self.display_cursor_position());
        let total_cols = display_width(&text);
        if total_cols <= inner.width {
            return (inner.x.saturating_add(cursor_cols), inner.y);
        }
        let left_cols = if self.h_scroll > 0 { 1 } else { 0 };
        let h_scroll = crate::gui_utils::display_scroll_boundary(text.chars(), self.h_scroll);

        let mut x_off_visible = cursor_cols
            .saturating_sub(h_scroll)
            .saturating_add(left_cols);

        let limit = inner
            .width
            .saturating_sub(1 + effective_right_pad(cursor_cols, total_cols));
        if x_off_visible > limit {
            x_off_visible = limit;
        }

        (inner.x.saturating_add(x_off_visible), inner.y)
    }

    #[cfg(feature = "field-wrap")]
    pub fn wrapped_cursor(&self, area: Rect, block: Option<&Block<'_>>) -> (u16, u16) {
        let inner = if let Some(b) = block {
            b.inner(area)
        } else {
            area
        };
        #[cfg(feature = "keybindings")]
        if let Some(prompt) = self.pending_prompt() {
            return crate::gui_utils::prompt_cursor_position(prompt, inner);
        }
        let text = self.current_display_text_for_render();
        let (row, column) = crate::gui_utils::wrapped_cursor_position(
            &text,
            self.display_cursor_position(),
            inner.width,
        );
        (inner.x.saturating_add(column), inner.y.saturating_add(row))
    }

    #[cfg(feature = "field-wrap")]
    pub fn wrapped_row_count(&self, width: u16) -> u16 {
        let text = self.current_display_text_for_render();
        let mut content = text.clone();
        if let Some(suggestion) = self.suggestion_suffix() {
            content.push_str(suggestion);
        }
        let content_rows = crate::gui_utils::wrapped_row_count(&content, width);
        let selections = self.core().selections();
        let last_cursor = selections
            .secondary()
            .map(|range| self.core().display_position_for_field(0, range.head.col))
            .fold(self.display_cursor_position(), usize::max);
        let (cursor_row, _) = crate::gui_utils::wrapped_cursor_position(&text, last_cursor, width);
        content_rows.max(cursor_row.saturating_add(1))
    }

    #[cfg(feature = "gui")]
    pub(crate) fn ensure_visible(&mut self, area: Rect, block: Option<&Block<'_>>) {
        let inner = if let Some(b) = block {
            b.inner(area)
        } else {
            area
        };
        if inner.width == 0 {
            return;
        }

        let total_cols = display_width(&self.current_display_text_for_render());
        let cursor_cols = self.current_cursor_cols();
        let (target_h, _) = compute_h_scroll_with_padding(cursor_cols, total_cols, inner.width);

        if target_h > self.h_scroll {
            self.h_scroll = target_h;
        } else if cursor_cols < self.h_scroll {
            self.h_scroll = cursor_cols;
        }
    }

    #[cfg(feature = "gui")]
    pub(crate) fn take_edited_flag(&mut self) -> bool {
        let v = self.edited_this_frame;
        self.edited_this_frame = false;
        v
    }

    #[cfg(feature = "gui")]
    pub(crate) fn current_display_text_for_render(&self) -> String {
        #[cfg(feature = "validation")]
        {
            self.current_display_text()
        }

        #[cfg(not(feature = "validation"))]
        {
            self.current_text().to_string()
        }
    }

    #[cfg(feature = "gui")]
    fn current_cursor_cols(&self) -> u16 {
        let text = self.current_display_text_for_render();
        display_cols_up_to(&text, self.display_cursor_position())
    }
}

impl<P: TextInputDataProvider> TextInputState<P> {
    /// Borrow the underlying [`TextFormState`].
    pub fn form(&self) -> &TextFormState<P> {
        &self.form
    }

    /// Mutably borrow the underlying [`TextFormState`].
    pub fn form_mut(&mut self) -> &mut TextFormState<P> {
        &mut self.form
    }

    pub fn current_field(&self) -> usize {
        self.form.current_field()
    }

    pub fn cursor_position(&self) -> usize {
        self.form.cursor_position()
    }

    pub fn current_text(&self) -> &str {
        self.form.current_text()
    }

    pub fn mode(&self) -> crate::canvas::modes::AppMode {
        self.form.mode()
    }

    pub fn ui_state(&self) -> &EditorState {
        self.form.ui_state()
    }

    pub fn data_provider(&self) -> &P {
        self.form.data_provider()
    }

    pub fn data_provider_mut(&mut self) -> &mut P {
        self.form.data_provider_mut()
    }

    pub fn move_left(&mut self) -> anyhow::Result<()> {
        self.form.move_left()
    }

    pub fn move_right(&mut self) -> anyhow::Result<()> {
        self.form.move_right()
    }

    pub fn move_line_start(&mut self) {
        self.form.move_line_start();
    }

    pub fn move_line_end(&mut self) {
        self.form.move_line_end();
    }

    pub fn set_cursor_position(&mut self, position: usize) {
        self.form.set_cursor_position(position);
    }

    pub fn enter_edit_mode(&mut self) {
        self.form.enter_edit_mode();
    }

    pub fn exit_edit_mode(&mut self) -> anyhow::Result<()> {
        self.form.exit_edit_mode()
    }

    pub fn insert_char(&mut self, ch: char) -> anyhow::Result<()> {
        self.form.insert_char(ch)
    }

    pub fn insert_text(&mut self, text: &str) -> anyhow::Result<()> {
        self.form.insert_text(text)
    }

    pub fn set_current_field_value(&mut self, value: String) {
        self.form.set_current_field_value(value);
    }

    pub fn delete_backward(&mut self) -> anyhow::Result<()> {
        self.form.delete_backward()
    }

    pub fn delete_forward(&mut self) -> anyhow::Result<()> {
        self.form.delete_forward()
    }

    /// Move to the start of the next word.
    pub fn move_word_next(&mut self) {
        self.form.move_word_next();
    }

    /// Move to the start of the previous word.
    pub fn move_word_prev(&mut self) {
        self.form.move_word_prev();
    }

    /// Move to the end of the current/next word.
    pub fn move_word_end(&mut self) {
        self.form.move_word_end();
    }

    /// Move to the end of the previous word.
    pub fn move_word_end_prev(&mut self) {
        self.form.move_word_end_prev();
    }

    /// Move to the start of the next WORD (whitespace-delimited, vim `W`).
    pub fn move_big_word_next(&mut self) {
        self.form.move_big_word_next();
    }

    /// Move to the start of the previous WORD (vim `B`).
    pub fn move_big_word_prev(&mut self) {
        self.form.move_big_word_prev();
    }

    /// Move to the end of the current/next WORD (vim `E`).
    pub fn move_big_word_end(&mut self) {
        self.form.move_big_word_end();
    }

    /// Move to the end of the previous WORD (vim `gE`).
    pub fn move_big_word_end_prev(&mut self) {
        self.form.move_big_word_end_prev();
    }

    /// Enter edit mode with the cursor positioned for append (vim `a`).
    pub fn enter_append_mode(&mut self) {
        self.form.enter_append_mode();
    }

    /// The current field's display text (mask/formatter-aware when the
    /// `validation` feature is enabled; otherwise the raw text).
    #[cfg(feature = "validation")]
    pub fn current_display_text(&self) -> String {
        self.form.current_display_text()
    }

    /// The current field's text (raw; no validation feature for masking).
    #[cfg(not(feature = "validation"))]
    pub fn current_display_text(&self) -> String {
        self.form.current_text().to_string()
    }

    /// Cursor position in display coordinates (accounts for a display mask).
    pub fn display_cursor_position(&self) -> usize {
        self.form.display_cursor_position()
    }
}

/// Validation helpers, re-exposed from the underlying [`TextFormState`] so they are
/// part of `TextInputState`'s own public API.
#[cfg(feature = "validation")]
impl<P: TextInputDataProvider> TextInputState<P> {
    pub fn set_validation_enabled(&mut self, enabled: bool) {
        self.form.set_validation_enabled(enabled);
    }

    pub fn is_validation_enabled(&self) -> bool {
        self.form.is_validation_enabled()
    }

    pub fn set_field_validation(
        &mut self,
        field_index: usize,
        config: crate::validation::ValidationConfig,
    ) {
        self.form.set_field_validation(field_index, config);
    }

    pub fn remove_field_validation(&mut self, field_index: usize) {
        self.form.remove_field_validation(field_index);
    }

    pub fn validate_current_field(&mut self) -> crate::validation::ValidationResult {
        self.form.validate_current_field()
    }

    pub fn validate_field(
        &mut self,
        field_index: usize,
    ) -> Option<crate::validation::ValidationResult> {
        self.form.validate_field(field_index)
    }

    pub fn clear_validation_results(&mut self) {
        self.form.clear_validation_results();
    }

    pub fn validation_summary(&self) -> crate::validation::ValidationSummary {
        self.form.validation_summary()
    }

    pub fn can_switch_fields(&self) -> bool {
        self.form.can_switch_fields()
    }

    pub fn field_switch_block_reason(&self) -> Option<String> {
        self.form.field_switch_block_reason()
    }

    pub fn last_switch_block(&self) -> Option<&str> {
        self.form.last_switch_block()
    }

    pub fn current_limits_status_text(&self) -> Option<String> {
        self.form.current_limits_status_text()
    }

    pub fn current_formatter_warning(&self) -> Option<String> {
        self.form.current_formatter_warning()
    }

    pub fn external_validation_of(
        &self,
        field_index: usize,
    ) -> crate::validation::ExternalValidationState {
        self.form.external_validation_of(field_index)
    }

    pub fn clear_all_external_validation(&mut self) {
        self.form.clear_all_external_validation();
    }

    pub fn clear_external_validation(&mut self, field_index: usize) {
        self.form.clear_external_validation(field_index);
    }

    pub fn set_external_validation(
        &mut self,
        field_index: usize,
        state: crate::validation::ExternalValidationState,
    ) {
        self.form.set_external_validation(field_index, state);
    }

    pub fn set_external_validation_callback<F>(&mut self, callback: F)
    where
        F: FnMut(usize, &str) -> crate::validation::ExternalValidationState + Send + Sync + 'static,
    {
        self.form.set_external_validation_callback(callback);
    }
}

/// Computed-field helpers, re-exposed from the underlying [`TextFormState`].
#[cfg(feature = "computed")]
impl<P: TextInputDataProvider> TextInputState<P> {
    pub fn register_computed_provider<C>(&mut self, provider: &C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.form.register_computed_provider(provider);
    }

    pub fn set_computed_provider<C>(&mut self, provider: C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.form.set_computed_provider(provider);
    }

    pub fn recompute_fields<C>(&mut self, provider: &mut C, field_indices: &[usize])
    where
        C: crate::computed::ComputedProvider,
    {
        self.form.recompute_fields(provider, field_indices);
    }

    pub fn recompute_all_fields<C>(&mut self, provider: &mut C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.form.recompute_all_fields(provider);
    }

    pub fn on_field_changed<C>(&mut self, provider: &mut C, changed_field: usize)
    where
        C: crate::computed::ComputedProvider,
    {
        self.form.on_field_changed(provider, changed_field);
    }

    pub fn effective_field_value(&self, field_index: usize) -> String {
        self.form.effective_field_value(field_index)
    }
}

/// Undo/redo, re-exposed from the underlying [`TextFormState`].
impl<P: TextInputDataProvider> TextInputState<P> {
    pub fn undo(&mut self) -> bool {
        self.form.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.form.redo()
    }

    pub fn can_undo(&self) -> bool {
        self.form.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.form.can_redo()
    }

    pub fn clear_history(&mut self) {
        self.form.clear_history();
    }

    pub fn set_history_limit(&mut self, limit: usize) {
        self.form.set_history_limit(limit);
    }
}

/// Dropdown suggestions, re-exposed from the underlying [`TextFormState`] so that
/// `TextInput`, `TextArea`, and `TextFormState` all share one suggestions
/// mechanism. Render the dropdown with
/// `canvas::suggestions::render::render_suggestions_dropdown(.., self.form())`.
///
/// This is distinct from the lightweight inline-suffix completion
/// ([`TextInputState::set_suggestion_suffix`]), which `TextInput` also offers.
#[cfg(feature = "suggestions")]
impl<P: TextInputDataProvider> TextInputState<P> {
    pub fn open_suggestions(&mut self, field_index: usize) {
        self.form.open_suggestions(field_index);
    }

    pub fn check_suggestion_trigger(&mut self) {
        self.form.check_suggestion_trigger();
    }

    pub fn trigger_suggestions(&mut self) -> Option<(usize, String)> {
        self.form.trigger_suggestions()
    }

    /// Apply results only when a suggestions request is open; otherwise does nothing.
    pub fn apply_suggestions(&mut self, items: Vec<crate::SuggestionItem>) {
        self.form.apply_suggestions(items);
    }

    /// Update results only when a suggestions request is open; otherwise does nothing.
    pub fn update_suggestions(&mut self, items: Vec<crate::SuggestionItem>) {
        self.form.update_suggestions(items);
    }

    pub fn dismiss_suggestions(&mut self) {
        self.form.dismiss_suggestions();
    }

    pub fn cancel_suggestions(&mut self) {
        self.form.cancel_suggestions();
    }

    pub fn suggestions_next(&mut self) {
        self.form.suggestions_next();
    }

    pub fn suggestions_prev(&mut self) {
        self.form.suggestions_prev();
    }

    pub fn apply_suggestion(&mut self) -> Option<String> {
        self.form.apply_suggestion()
    }

    pub fn is_suggestions_open(&self) -> bool {
        self.form.is_suggestions_open()
    }

    pub fn is_suggestions_loading(&self) -> bool {
        self.form.core().is_suggestions_loading()
    }

    pub fn dropdown_suggestions(&self) -> &[crate::SuggestionItem] {
        self.form.suggestions()
    }
}

#[cfg(test)]
mod tests;
