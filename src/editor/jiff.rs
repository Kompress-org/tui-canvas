use crate::{DataProvider, editor::EditorCore, jiff::JiffFieldType};

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn jiff_field_type(&self, field_index: usize) -> Option<JiffFieldType> {
        self.data_provider.jiff_field_type(field_index)
    }

    pub(crate) fn jiff_display_text(&self, field_index: usize) -> Option<String> {
        let field_type = self.jiff_field_type(field_index)?;
        Some(field_type.display_value(self.data_provider.field_value(field_index)))
    }

    pub(crate) fn jiff_display_cursor_position(&self, field_index: usize) -> Option<usize> {
        let field_type = self.jiff_field_type(field_index)?;
        let value = self.data_provider.field_value(field_index);
        Some(field_type.display_position(value, self.ui_state.cursor_pos))
    }

    pub(crate) fn jiff_input_width(&self, field_index: usize) -> Option<u16> {
        self.jiff_field_type(field_index)
            .map(JiffFieldType::display_width)
            .map(|width| width.saturating_add(3))
    }

    pub(crate) fn jiff_validation_error(&self, field_index: usize) -> Option<String> {
        let field_type = self.jiff_field_type(field_index)?;
        field_type
            .validate(self.data_provider.field_value(field_index))
            .err()
            .map(|error| error.to_string())
    }
}

#[cfg(all(test, feature = "validation"))]
mod tests {
    use super::*;
    use crate::canvas::modes::AppMode;

    struct Provider {
        values: Vec<String>,
    }

    impl DataProvider for Provider {
        fn field_count(&self) -> usize {
            self.values.len()
        }

        fn field_name(&self, index: usize) -> &str {
            if index == 0 { "date" } else { "plain" }
        }

        fn field_value(&self, index: usize) -> &str {
            &self.values[index]
        }

        fn set_field_value(&mut self, index: usize, value: String) {
            self.values[index] = value;
        }

        fn jiff_field_type(&self, field_index: usize) -> Option<JiffFieldType> {
            (field_index == 0).then_some(JiffFieldType::Date)
        }
    }

    fn editor() -> EditorCore<Provider> {
        EditorCore::new(Provider {
            values: vec![String::new(), String::new()],
        })
    }

    #[test]
    fn jiff_field_stores_every_character_and_never_blocks_navigation() {
        let mut editor = editor();
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor.insert_text("abcdXYZ!more").unwrap();

        assert_eq!(editor.data_provider().field_value(0), "abcdXYZ!more");
        assert!(editor.transition_to_field(1).is_ok());
        assert_eq!(editor.data_provider().field_value(0), "abcdXYZ!more");
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn invalid_jiff_value_is_only_a_diagnostic_after_blur() {
        let mut editor = editor();
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor.insert_text("20260231").unwrap();

        assert_eq!(editor.data_provider().field_value(0), "20260231");
        assert!(editor.validation_diagnostics(0).is_empty());
        editor.transition_to_field(1).unwrap();
        assert_eq!(editor.validation_diagnostics(0).len(), 1);
    }
}
