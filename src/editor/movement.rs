// src/editor/movement.rs

use crate::DataProvider;
use crate::canvas::actions::movement::line::{line_end_position, line_start_position};
use crate::canvas::modes::AppMode;
use crate::editor::EditorCore;

impl<D: DataProvider> EditorCore<D> {
    /// Move cursor left within current field (mask-aware)
    pub fn move_left(&mut self) -> anyhow::Result<()> {
        self.break_undo_coalescing();

        #[cfg(feature = "jiff")]
        if self.try_jiff_move_left()? {
            return Ok(());
        }

        #[cfg(feature = "validation")]
        let mut moved = false;
        #[cfg(not(feature = "validation"))]
        let moved = false;

        #[cfg(feature = "validation")]
        {
            let field_index = self.ui_state.current_field;
            if let Some(cfg) = self.ui_state.validation.get_field_config(field_index) {
                if let Some(mask) = &cfg.display_mask {
                    let display_pos = mask.raw_pos_to_display_pos(self.ui_state.cursor_pos);
                    if let Some(prev_input) =
                        display_pos.checked_sub(1).and_then(|pos| mask.prev_input_position(pos))
                    {
                        let raw_pos = mask.display_pos_to_raw_pos(prev_input);
                        let max_pos = self.current_text().chars().count();
                        self.set_cursor_raw(raw_pos.min(max_pos));
                        moved = true;
                    } else {
                        self.set_cursor_raw(0);
                        moved = true;
                    }
                }
            }
        }

        if !moved && self.ui_state.cursor_pos > 0 {
            self.set_cursor_raw(self.ui_state.cursor_pos - 1);
        }
        Ok(())
    }

    /// Move cursor right within current field (mask-aware)
    pub fn move_right(&mut self) -> anyhow::Result<()> {
        self.break_undo_coalescing();

        #[cfg(feature = "jiff")]
        if self.try_jiff_move_right()? {
            return Ok(());
        }

        #[cfg(feature = "validation")]
        let mut moved = false;
        #[cfg(not(feature = "validation"))]
        let moved = false;

        #[cfg(feature = "validation")]
        {
            let field_index = self.ui_state.current_field;
            if let Some(cfg) = self.ui_state.validation.get_field_config(field_index) {
                if let Some(mask) = &cfg.display_mask {
                    let display_pos = mask.raw_pos_to_display_pos(self.ui_state.cursor_pos);
                    let next_display_pos = mask.next_input_position(display_pos.saturating_add(1));
                    let next_pos = mask.display_pos_to_raw_pos(next_display_pos);
                    let max_pos = self.current_text().chars().count();
                    self.set_cursor_raw(next_pos.min(max_pos));
                    moved = true;
                }
            }
        }

        if !moved {
            let max_pos = self.current_text().chars().count();
            if self.ui_state.cursor_pos < max_pos {
                self.set_cursor_raw(self.ui_state.cursor_pos + 1);
            }
        }
        Ok(())
    }

    /// Move to start of current field (vim 0)
    pub fn move_line_start(&mut self) {
        #[cfg(feature = "jiff")]
        if self.try_jiff_move_start() {
            return;
        }
        let new_pos = line_start_position();
        self.set_cursor_raw(new_pos);
    }

    /// Move to end of current field (vim $)
    pub fn move_line_end(&mut self) {
        #[cfg(feature = "jiff")]
        if self.try_jiff_move_end() {
            return;
        }
        let current_text = self.current_text();
        let is_edit_mode = self.ui_state.current_mode == AppMode::Ins;

        let new_pos = line_end_position(current_text, is_edit_mode);
        self.set_cursor_raw(new_pos);
    }

    /// Set cursor to exact position (for f/F/t/T etc.)
    pub fn set_cursor_position(&mut self, position: usize) {
        let current_text = self.current_text();
        let char_len = current_text.chars().count();
        self.set_cursor_for_mode(position, char_len);
    }
}

#[cfg(all(test, feature = "validation"))]
mod tests {
    use super::*;
    use crate::{DisplayMask, ValidationConfigBuilder};

    struct TestProvider {
        value: String,
    }

    impl DataProvider for TestProvider {
        fn field_count(&self) -> usize {
            1
        }

        fn field_name(&self, _index: usize) -> &str {
            "masked"
        }

        fn field_value(&self, _index: usize) -> &str {
            &self.value
        }

        fn set_field_value(&mut self, _index: usize, value: String) {
            self.value = value;
        }
    }

    #[test]
    fn horizontal_movement_advances_between_mask_input_positions() {
        let mut editor = EditorCore::new(TestProvider {
            value: "1234".to_string(),
        });
        editor.set_field_validation(
            0,
            ValidationConfigBuilder::new()
                .with_display_mask(DisplayMask::new("(##)-##", '#'))
                .build(),
        );
        editor.set_cursor_position(2);

        editor.move_left().unwrap();
        assert_eq!(editor.cursor_position(), 1);

        editor.move_right().unwrap();
        assert_eq!(editor.cursor_position(), 2);
    }

    #[test]
    fn masked_word_movement_treats_literals_as_whitespace() {
        let mut editor = EditorCore::new(TestProvider {
            value: "1234".to_string(),
        });
        editor.set_field_validation(
            0,
            ValidationConfigBuilder::new()
                .with_display_mask(DisplayMask::new("(##)-##", '#'))
                .build(),
        );

        editor.move_word_next();
        assert_eq!(editor.cursor_position(), 2);

        editor.move_word_prev();
        assert_eq!(editor.cursor_position(), 0);

        editor.move_word_end();
        assert_eq!(editor.cursor_position(), 1);

        editor.set_cursor_position(2);
        editor.move_word_end_prev();
        assert_eq!(editor.cursor_position(), 1);

        editor.set_cursor_position(0);
        editor.move_big_word_next();
        assert_eq!(editor.cursor_position(), 2);

        editor.move_big_word_prev();
        assert_eq!(editor.cursor_position(), 0);

        editor.move_big_word_end();
        assert_eq!(editor.cursor_position(), 1);

        editor.set_cursor_position(2);
        editor.move_big_word_end_prev();
        assert_eq!(editor.cursor_position(), 1);
    }
}

impl<D: DataProvider> EditorCore<D> {
    fn move_up_to_previous_field_word(&mut self, long: bool, end: bool) -> bool {
        let current_field = self.ui_state.current_field;
        if !self.move_up() || self.ui_state.current_field == current_field {
            return false;
        }

        let projection = self.navigation_projection(self.ui_state.current_field);
        if let Some(span) = projection.word_spans(long).last() {
            let pos = if end { span.end } else { span.start };
            self.set_cursor_raw(pos);
        }
        true
    }

    fn move_down_to_next_field_word(&mut self, long: bool, end: bool) -> bool {
        if !self.move_down() {
            return false;
        }

        let projection = self.navigation_projection(self.ui_state.current_field);
        if let Some(span) = projection.word_spans(long).first() {
            let pos = if end { span.end } else { span.start };
            let char_len = self.current_text().chars().count();
            self.set_cursor_for_mode(pos, char_len);
        } else {
            self.set_cursor_raw(0);
        }
        true
    }

    /// Move to start of next word (vim w) - can cross field boundaries
    pub fn move_word_next(&mut self) {
        let field_index = self.ui_state.current_field;
        let projection = self.navigation_projection(field_index);
        if let Some(new_pos) = projection.next_word_start(self.ui_state.cursor_pos, false) {
            let char_len = self.current_text().chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        } else {
            self.move_down_to_next_field_word(false, false);
        }
    }

    /// Move to start of previous word (vim b) - can cross field boundaries
    pub fn move_word_prev(&mut self) {
        let field_index = self.ui_state.current_field;
        let current_pos = self.ui_state.cursor_pos;
        let projection = self.navigation_projection(field_index);
        if let Some(new_pos) = projection.previous_word_start(current_pos, false) {
            self.set_cursor_raw(new_pos);
        } else {
            self.move_up_to_previous_field_word(false, false);
        }
    }

    /// Move to end of current/next word (vim e) - can cross field boundaries
    pub fn move_word_end(&mut self) {
        let field_index = self.ui_state.current_field;
        let current_pos = self.ui_state.cursor_pos;
        let projection = self.navigation_projection(field_index);
        if let Some(target_pos) = projection.next_word_end(current_pos, false) {
            let char_len = self.current_text().chars().count();
            self.set_cursor_for_mode(target_pos, char_len);
        } else {
            self.move_down_to_next_field_word(false, true);
        }
    }

    /// Move to end of previous word (vim ge) - can cross field boundaries
    pub fn move_word_end_prev(&mut self) {
        let field_index = self.ui_state.current_field;
        let current_pos = self.ui_state.cursor_pos;
        let projection = self.navigation_projection(field_index);
        if let Some(new_pos) = projection.previous_word_end(current_pos, false) {
            let char_len = self.current_text().chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        } else {
            self.move_up_to_previous_field_word(false, true);
        }
    }

    /// Move to start of next big_word (vim W) - can cross field boundaries
    pub fn move_big_word_next(&mut self) {
        let field_index = self.ui_state.current_field;
        let projection = self.navigation_projection(field_index);
        if let Some(new_pos) = projection.next_word_start(self.ui_state.cursor_pos, true) {
            let char_len = self.current_text().chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        } else {
            self.move_down_to_next_field_word(true, false);
        }
    }

    /// Move to start of previous big_word (vim B) - can cross field boundaries
    pub fn move_big_word_prev(&mut self) {
        let field_index = self.ui_state.current_field;
        let current_pos = self.ui_state.cursor_pos;
        let projection = self.navigation_projection(field_index);
        if let Some(new_pos) = projection.previous_word_start(current_pos, true) {
            self.set_cursor_raw(new_pos);
        } else {
            self.move_up_to_previous_field_word(true, false);
        }
    }

    /// Move to end of current/next big_word (vim E) - can cross field boundaries
    pub fn move_big_word_end(&mut self) {
        let field_index = self.ui_state.current_field;
        let current_pos = self.ui_state.cursor_pos;
        let projection = self.navigation_projection(field_index);
        if let Some(new_pos) = projection.next_word_end(current_pos, true) {
            let char_len = self.current_text().chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        } else {
            self.move_down_to_next_field_word(true, true);
        }
    }

    /// Move to end of previous big_word (vim gE) - can cross field boundaries
    pub fn move_big_word_end_prev(&mut self) {
        let field_index = self.ui_state.current_field;
        let current_pos = self.ui_state.cursor_pos;
        let projection = self.navigation_projection(field_index);
        if let Some(new_pos) = projection.previous_word_end(current_pos, true) {
            let char_len = self.current_text().chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        } else {
            self.move_up_to_previous_field_word(true, true);
        }
    }
}
