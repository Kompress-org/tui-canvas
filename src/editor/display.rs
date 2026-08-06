// src/editor/display.rs

use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::editor::EditorCore;

impl<D: DataProvider> EditorCore<D> {
    /// Get current field text for display.
    pub fn current_display_text(&self) -> String {
        let field_index = self.ui_state.current_field;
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
