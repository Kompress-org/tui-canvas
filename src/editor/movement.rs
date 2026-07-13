// src/editor/movement.rs

use crate::DataProvider;
use crate::canvas::actions::movement::line::{line_end_position, line_start_position};
use crate::canvas::actions::movement::word::{
    find_last_big_word_start_in_field, find_last_word_start_in_field,
};
use crate::canvas::modes::AppMode;
use crate::editor::EditorCore;

impl<D: DataProvider> EditorCore<D> {
    /// Move cursor left within current field (mask-aware)
    pub fn move_left(&mut self) -> anyhow::Result<()> {
        self.break_undo_coalescing();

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
        let new_pos = line_start_position();
        self.set_cursor_raw(new_pos);
    }

    /// Move to end of current field (vim $)
    pub fn move_line_end(&mut self) {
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
    }
}

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn word_navigation_text(&self, field_index: usize) -> String {
        let raw = self.data_provider.field_value(field_index);

        #[cfg(feature = "validation")]
        if let Some(mask) = self
            .ui_state
            .validation
            .get_field_config(field_index)
            .and_then(|cfg| cfg.display_mask.as_ref())
        {
            let mut raw_chars = raw.chars();
            return mask
                .pattern()
                .chars()
                .map(|pattern_char| {
                    if pattern_char == mask.input_char() {
                        raw_chars.next().unwrap_or(' ')
                    } else {
                        ' '
                    }
                })
                .collect();
        }

        raw.to_string()
    }

    pub(crate) fn raw_to_word_navigation_position(
        &self,
        field_index: usize,
        raw_pos: usize,
    ) -> usize {
        #[cfg(feature = "validation")]
        if let Some(mask) = self
            .ui_state
            .validation
            .get_field_config(field_index)
            .and_then(|cfg| cfg.display_mask.as_ref())
        {
            return mask.raw_pos_to_display_pos(raw_pos);
        }

        raw_pos
    }

    fn word_navigation_to_raw_position(
        &self,
        field_index: usize,
        navigation_pos: usize,
    ) -> usize {
        let raw_len = self.data_provider.field_value(field_index).chars().count();

        #[cfg(feature = "validation")]
        if let Some(mask) = self
            .ui_state
            .validation
            .get_field_config(field_index)
            .and_then(|cfg| cfg.display_mask.as_ref())
        {
            return mask.display_pos_to_raw_pos(navigation_pos).min(raw_len);
        }

        navigation_pos.min(raw_len)
    }

    pub(crate) fn word_navigation_to_raw_cursor_position(
        &self,
        field_index: usize,
        navigation_pos: usize,
    ) -> usize {
        let raw_len = self.data_provider.field_value(field_index).chars().count();

        #[cfg(feature = "validation")]
        if let Some(mask) = self
            .ui_state
            .validation
            .get_field_config(field_index)
            .and_then(|cfg| cfg.display_mask.as_ref())
        {
            let input_position = if mask.is_input_position(navigation_pos) {
                Some(navigation_pos)
            } else {
                mask.prev_input_position(navigation_pos)
            };
            return input_position
                .map(|pos| mask.display_pos_to_raw_pos(pos))
                .unwrap_or(0)
                .min(raw_len.saturating_sub(1));
        }

        navigation_pos.min(raw_len.saturating_sub(1))
    }

    fn move_up_to_previous_field_and_set_last<F>(&mut self, mut position_for_field: F) -> bool
    where
        F: FnMut(&str) -> usize,
    {
        let current_field = self.ui_state.current_field;
        if !self.move_up() || self.ui_state.current_field == current_field {
            return false;
        }

        let new_text = self.current_text();
        if !new_text.is_empty() {
            let pos = position_for_field(new_text);
            self.set_cursor_raw(pos);
        }
        true
    }

    fn move_down_to_next_field_and_set<F>(
        &mut self,
        set_zero_when_empty: bool,
        mut position_for_field: F,
    ) -> bool
    where
        F: FnMut(&str) -> usize,
    {
        if !self.move_down() {
            return false;
        }

        let new_text = self.current_text();
        if new_text.is_empty() {
            if set_zero_when_empty {
                self.set_cursor_raw(0);
            }
        } else {
            let pos = position_for_field(new_text);
            let char_len = new_text.chars().count();
            self.set_cursor_for_mode(pos, char_len);
        }
        true
    }

    /// Move to start of next word (vim w) - can cross field boundaries
    pub fn move_word_next(&mut self) {
        use crate::canvas::actions::movement::word::find_next_word_start;
        let field_index = self.ui_state.current_field;
        let current_text = self.current_text();

        if current_text.is_empty() {
            self.move_down_to_next_field_and_set(false, |new_text| {
                if new_text.chars().next().is_some_and(|c| !c.is_whitespace()) {
                    0
                } else {
                    find_next_word_start(new_text, 0)
                }
            });
            return;
        }

        let navigation_text = self.word_navigation_text(field_index);
        let navigation_pos =
            self.raw_to_word_navigation_position(field_index, self.ui_state.cursor_pos);
        let new_navigation_pos = find_next_word_start(&navigation_text, navigation_pos);
        let new_pos =
            self.word_navigation_to_raw_position(field_index, new_navigation_pos);

        if new_pos >= current_text.chars().count() {
            self.move_down_to_next_field_and_set(true, |new_text| {
                if new_text.chars().next().is_some_and(|c| !c.is_whitespace()) {
                    0
                } else {
                    find_next_word_start(new_text, 0)
                }
            });
        } else {
            let char_len = current_text.chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        }
    }

    /// Move to start of previous word (vim b) - can cross field boundaries
    pub fn move_word_prev(&mut self) {
        use crate::canvas::actions::movement::word::find_prev_word_start;
        let field_index = self.ui_state.current_field;
        let current_text = self.current_text();

        if current_text.is_empty() {
            self.move_up_to_previous_field_and_set_last(find_last_word_start_in_field);
            return;
        }

        let current_pos = self.ui_state.cursor_pos;

        if current_pos == 0 {
            self.move_up_to_previous_field_and_set_last(find_last_word_start_in_field);
            return;
        }

        let navigation_text = self.word_navigation_text(field_index);
        let navigation_pos = self.raw_to_word_navigation_position(field_index, current_pos);
        let new_navigation_pos = find_prev_word_start(&navigation_text, navigation_pos);
        let new_pos =
            self.word_navigation_to_raw_position(field_index, new_navigation_pos);

        if new_pos < current_pos {
            self.set_cursor_raw(new_pos);
        } else {
            self.move_up_to_previous_field_and_set_last(find_last_word_start_in_field);
        }
    }

    /// Move to end of current/next word (vim e) - can cross field boundaries
    pub fn move_word_end(&mut self) {
        use crate::canvas::actions::movement::word::find_word_end;
        let field_index = self.ui_state.current_field;
        let current_text = self.current_text();
        let char_len = current_text.chars().count();
        let current_pos = self.ui_state.cursor_pos;

        if current_text.is_empty() {
            if self.move_down() {
                self.set_cursor_raw(0);
            }
            return;
        }

        let navigation_text = self.word_navigation_text(field_index);
        let navigation_pos = self.raw_to_word_navigation_position(field_index, current_pos);
        let mut target_navigation_pos = find_word_end(&navigation_text, navigation_pos);

        if target_navigation_pos <= navigation_pos && current_pos + 1 < char_len {
            let next_navigation_pos =
                self.raw_to_word_navigation_position(field_index, current_pos + 1);
            target_navigation_pos = find_word_end(&navigation_text, next_navigation_pos);
        }
        let target_pos =
            self.word_navigation_to_raw_position(field_index, target_navigation_pos);

        if target_pos > current_pos {
            self.set_cursor_for_mode(target_pos, char_len);
        } else {
            if self.move_down() {
                self.set_cursor_raw(0);

                let next_text = self.current_text();
                if !next_text.is_empty() {
                    let first_word_end = find_word_end(next_text, 0);
                    let next_char_len = next_text.chars().count();
                    self.set_cursor_for_mode(first_word_end, next_char_len);
                }
            }
        }
    }

    /// Move to end of previous word (vim ge) - can cross field boundaries
    pub fn move_word_end_prev(&mut self) {
        use crate::canvas::actions::movement::word::{
            find_last_word_end_in_field, find_prev_word_end,
        };
        let field_index = self.ui_state.current_field;
        let current_text = self.current_text();

        if current_text.is_empty() {
            self.move_up_to_previous_field_and_set_last(find_last_word_end_in_field);
            return;
        }

        let current_pos = self.ui_state.cursor_pos;

        if current_pos == 0 {
            self.move_up_to_previous_field_and_set_last(find_last_word_end_in_field);
            return;
        }

        let navigation_text = self.word_navigation_text(field_index);
        let navigation_pos = self.raw_to_word_navigation_position(field_index, current_pos);
        let new_navigation_pos = find_prev_word_end(&navigation_text, navigation_pos);
        let new_pos =
            self.word_navigation_to_raw_position(field_index, new_navigation_pos);

        if new_pos == current_pos {
            self.move_up_to_previous_field_and_set_last(find_last_word_end_in_field);
        } else {
            let char_len = current_text.chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        }
    }

    /// Move to start of next big_word (vim W) - can cross field boundaries
    pub fn move_big_word_next(&mut self) {
        use crate::canvas::actions::movement::word::find_next_big_word_start;
        let field_index = self.ui_state.current_field;
        let current_text = self.current_text();

        if current_text.is_empty() {
            self.move_down_to_next_field_and_set(false, |new_text| {
                if new_text.chars().next().is_some_and(|c| !c.is_whitespace()) {
                    0
                } else {
                    find_next_big_word_start(new_text, 0)
                }
            });
            return;
        }

        let navigation_text = self.word_navigation_text(field_index);
        let navigation_pos =
            self.raw_to_word_navigation_position(field_index, self.ui_state.cursor_pos);
        let new_navigation_pos = find_next_big_word_start(&navigation_text, navigation_pos);
        let new_pos =
            self.word_navigation_to_raw_position(field_index, new_navigation_pos);

        if new_pos >= current_text.chars().count() {
            self.move_down_to_next_field_and_set(true, |new_text| {
                if new_text.chars().next().is_some_and(|c| !c.is_whitespace()) {
                    0
                } else {
                    find_next_big_word_start(new_text, 0)
                }
            });
        } else {
            let char_len = current_text.chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        }
    }

    /// Move to start of previous big_word (vim B) - can cross field boundaries
    pub fn move_big_word_prev(&mut self) {
        use crate::canvas::actions::movement::word::find_prev_big_word_start;
        let field_index = self.ui_state.current_field;
        let current_text = self.current_text();

        if current_text.is_empty() {
            self.move_up_to_previous_field_and_set_last(find_last_big_word_start_in_field);
            return;
        }

        let current_pos = self.ui_state.cursor_pos;

        if current_pos == 0 {
            self.move_up_to_previous_field_and_set_last(find_last_big_word_start_in_field);
            return;
        }

        let navigation_text = self.word_navigation_text(field_index);
        let navigation_pos = self.raw_to_word_navigation_position(field_index, current_pos);
        let new_navigation_pos = find_prev_big_word_start(&navigation_text, navigation_pos);
        let new_pos =
            self.word_navigation_to_raw_position(field_index, new_navigation_pos);

        if new_pos < current_pos {
            self.set_cursor_raw(new_pos);
        } else {
            self.move_up_to_previous_field_and_set_last(find_last_big_word_start_in_field);
        }
    }

    /// Move to end of current/next big_word (vim E) - can cross field boundaries
    pub fn move_big_word_end(&mut self) {
        use crate::canvas::actions::movement::word::find_big_word_end;
        let field_index = self.ui_state.current_field;
        let current_text = self.current_text();

        if current_text.is_empty() {
            self.move_down_to_next_field_and_set(false, |new_text| find_big_word_end(new_text, 0));
            return;
        }

        let current_pos = self.ui_state.cursor_pos;
        let char_len = current_text.chars().count();
        let navigation_text = self.word_navigation_text(field_index);
        let navigation_pos = self.raw_to_word_navigation_position(field_index, current_pos);
        let new_navigation_pos = find_big_word_end(&navigation_text, navigation_pos);
        let new_pos =
            self.word_navigation_to_raw_position(field_index, new_navigation_pos);

        if new_pos == current_pos && current_pos + 1 < char_len {
            let next_navigation_pos =
                self.raw_to_word_navigation_position(field_index, current_pos + 1);
            let next_navigation_pos = find_big_word_end(&navigation_text, next_navigation_pos);
            let next_pos =
                self.word_navigation_to_raw_position(field_index, next_navigation_pos);
            if next_pos < char_len {
                self.set_cursor_for_mode(next_pos, char_len);
                return;
            }
        }

        if new_pos >= char_len.saturating_sub(1) {
            self.move_down_to_next_field_and_set(false, |new_text| find_big_word_end(new_text, 0));
        } else {
            self.set_cursor_for_mode(new_pos, char_len);
        }
    }

    /// Move to end of previous big_word (vim gE) - can cross field boundaries
    pub fn move_big_word_end_prev(&mut self) {
        use crate::canvas::actions::movement::word::{find_big_word_end, find_prev_big_word_end};

        let field_index = self.ui_state.current_field;
        let current_text = self.current_text();

        if current_text.is_empty() {
            self.move_up_to_previous_field_and_set_last(|new_text| find_big_word_end(new_text, 0));
            return;
        }

        let current_pos = self.ui_state.cursor_pos;
        let navigation_text = self.word_navigation_text(field_index);
        let navigation_pos = self.raw_to_word_navigation_position(field_index, current_pos);
        let new_navigation_pos = find_prev_big_word_end(&navigation_text, navigation_pos);
        let new_pos =
            self.word_navigation_to_raw_position(field_index, new_navigation_pos);

        if new_pos == current_pos {
            self.move_up_to_previous_field_and_set_last(|new_text| find_big_word_end(new_text, 0));
        } else {
            let char_len = current_text.chars().count();
            self.set_cursor_for_mode(new_pos, char_len);
        }
    }
}
