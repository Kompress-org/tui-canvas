// src/editor/display.rs

use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::editor::EditorCore;

impl<D: DataProvider> EditorCore<D> {
    /// Get current field text for display.
    pub fn current_display_text(&self) -> String {
        let field_index = self.ui_state.current_field;
        if let Some(text) = self.data_provider.display_value(field_index) {
            return text.to_string();
        }
        if let Some(text) = self.semantic_display_text(field_index) {
            return text;
        }
        let raw = if field_index < self.data_provider.field_count() {
            self.data_provider.field_value(field_index)
        } else {
            ""
        };

        #[cfg(feature = "validation")]
        {
            if let Some(cfg) = self.ui_state.validation.get_field_config(field_index) {
                if cfg.custom_formatter.is_none() {
                    if let Some(mask) = &cfg.display_mask {
                        return mask.apply_to_display(raw);
                    }
                }

                if cfg.custom_formatter.is_some() {
                    if matches!(self.ui_state.current_mode, AppMode::Ins) {
                        return raw.to_string();
                    }
                    if let Some((formatted, _mapper, _warning)) = cfg.run_custom_formatter(raw) {
                        return formatted;
                    }
                }

                if let Some(mask) = &cfg.display_mask {
                    return mask.apply_to_display(raw);
                }
            }
        }

        raw.to_string()
    }

    /// Get effective display text for any field index (Feature 4 + masks).
    pub fn display_text_for_field(&self, field_index: usize) -> String {
        if let Some(text) = self.data_provider.display_value(field_index) {
            return text.to_string();
        }
        if let Some(text) = self.semantic_display_text(field_index) {
            return text;
        }
        let raw = if field_index < self.data_provider.field_count() {
            self.data_provider.field_value(field_index)
        } else {
            ""
        };

        #[cfg(feature = "validation")]
        {
            if let Some(cfg) = self.ui_state.validation.get_field_config(field_index) {
                if cfg.custom_formatter.is_none() {
                    if let Some(mask) = &cfg.display_mask {
                        return mask.apply_to_display(raw);
                    }
                }

                if cfg.custom_formatter.is_some() {
                    if field_index == self.ui_state.current_field
                        && matches!(self.ui_state.current_mode, AppMode::Ins)
                    {
                        return raw.to_string();
                    }
                    if let Some((formatted, _mapper, _warning)) = cfg.run_custom_formatter(raw) {
                        return formatted;
                    }
                }

                if let Some(mask) = &cfg.display_mask {
                    return mask.apply_to_display(raw);
                }
            }
        }

        raw.to_string()
    }

    /// Map raw cursor to display position (formatter/mask aware).
    pub fn display_cursor_position(&self) -> usize {
        if let Some(display) = self
            .data_provider
            .display_value(self.ui_state.current_field)
        {
            let raw_len = self.current_text().chars().count();
            let display_len = display.chars().count();
            return match self.ui_state.current_mode {
                AppMode::Ins if self.ui_state.cursor_pos >= raw_len => display_len,
                AppMode::Ins => self.ui_state.cursor_pos.min(display_len),
                _ if raw_len == 0 => 0,
                _ if self.ui_state.cursor_pos >= raw_len.saturating_sub(1) => {
                    display_len.saturating_sub(1)
                }
                _ => self.ui_state.cursor_pos.min(display_len.saturating_sub(1)),
            };
        }
        if let Some(position) = self.semantic_display_cursor_position(self.ui_state.current_field) {
            return position;
        }
        let current_text = self.current_text();
        let char_count = current_text.chars().count();

        let raw_pos = match self.ui_state.current_mode {
            AppMode::Ins => self.ui_state.cursor_pos.min(char_count),
            _ => {
                if char_count == 0 {
                    0
                } else {
                    self.ui_state.cursor_pos.min(char_count.saturating_sub(1))
                }
            }
        };

        self.display_position_for_field(self.ui_state.current_field, raw_pos)
    }

    /// Map a raw position in any field to its rendered position.
    pub fn display_position_for_field(&self, field_index: usize, raw_pos: usize) -> usize {
        if let Some(semantic) = self.field_semantic(field_index) {
            return semantic.display_position(self.data_provider.field_value(field_index), raw_pos);
        }

        #[cfg(feature = "validation")]
        {
            let raw = if field_index < self.data_provider.field_count() {
                self.data_provider.field_value(field_index)
            } else {
                ""
            };

            if let Some(cfg) = self.ui_state.validation.get_field_config(field_index) {
                let shows_raw_custom_value = field_index == self.ui_state.current_field
                    && matches!(self.ui_state.current_mode, AppMode::Ins);
                if !shows_raw_custom_value {
                    if let Some((formatted, mapper, _)) = cfg.run_custom_formatter(raw) {
                        return mapper.raw_to_formatted(raw, &formatted, raw_pos);
                    }
                }
                if cfg.display_mask.is_some() {
                    return self
                        .navigation_projection(field_index)
                        .cell_for_raw(raw_pos);
                }
            }
        }

        raw_pos
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Provider {
        raw: String,
        display: String,
    }

    impl DataProvider for Provider {
        fn field_count(&self) -> usize {
            1
        }

        fn field_name(&self, _index: usize) -> &str {
            "customer"
        }

        fn field_value(&self, _index: usize) -> &str {
            &self.raw
        }

        fn set_field_value(&mut self, _index: usize, value: String) {
            self.raw = value;
        }

        fn display_value(&self, _index: usize) -> Option<&str> {
            Some(&self.display)
        }
    }

    #[test]
    fn data_provider_display_override_is_rendered_instead_of_raw_value() {
        let editor = EditorCore::new(Provider {
            raw: "42".to_string(),
            display: "Acme:42".to_string(),
        });

        assert_eq!(editor.current_display_text(), "Acme:42");
        assert_eq!(editor.display_text_for_field(0), "Acme:42");
    }
}
