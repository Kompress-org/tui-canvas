// src/editor/semantic.rs
use crate::{DataProvider, FieldSemantic, editor::EditorCore};
#[cfg(any(test, feature = "validation-diagnostics"))]
use crate::FieldSemanticDiagnostic;

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn field_semantic(&self, field_index: usize) -> Option<&dyn FieldSemantic> {
        self.data_provider.field_semantic(field_index)
    }

    pub(crate) fn semantic_display_text(&self, field_index: usize) -> Option<String> {
        let semantic = self.field_semantic(field_index)?;
        Some(semantic.display_value(self.data_provider.field_value(field_index)))
    }

    pub(crate) fn semantic_display_cursor_position(&self, field_index: usize) -> Option<usize> {
        let semantic = self.field_semantic(field_index)?;
        let value = self.data_provider.field_value(field_index);
        Some(semantic.display_position(value, self.ui_state.cursor_pos))
    }

    pub(crate) fn semantic_input_width(&self, field_index: usize) -> Option<u16> {
        self.field_semantic(field_index)?.preferred_width()
    }

    pub(crate) fn normalize_semantic_value(
        &self,
        field_index: usize,
        value: String,
        raw_position: usize,
    ) -> (String, usize) {
        self.field_semantic(field_index)
            .and_then(|semantic| semantic.normalize_value(&value, raw_position))
            .unwrap_or((value, raw_position))
    }

    #[cfg(feature = "validation-diagnostics")]
    pub(crate) fn semantic_validation_diagnostics(
        &self,
        field_index: usize,
    ) -> Vec<FieldSemanticDiagnostic> {
        let Some(semantic) = self.field_semantic(field_index) else {
            return Vec::new();
        };
        semantic.diagnostics(self.data_provider.field_value(field_index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::modes::AppMode;

    struct InvalidSemantic;

    impl FieldSemantic for InvalidSemantic {
        fn display_value(&self, raw: &str) -> String {
            format!("<{raw}>")
        }

        fn display_position(&self, _raw: &str, raw_position: usize) -> usize {
            raw_position + 1
        }

        fn preferred_width(&self) -> Option<u16> {
            Some(12)
        }

        fn diagnostics(&self, raw: &str) -> Vec<FieldSemanticDiagnostic> {
            if raw.is_empty() {
                Vec::new()
            } else {
                vec![
                    FieldSemanticDiagnostic::error("first semantic error"),
                    FieldSemanticDiagnostic::warning("semantic warning"),
                ]
            }
        }
    }

    struct Provider {
        values: Vec<String>,
        semantic: InvalidSemantic,
    }

    impl DataProvider for Provider {
        fn field_count(&self) -> usize {
            self.values.len()
        }

        fn field_name(&self, index: usize) -> &str {
            if index == 0 { "semantic" } else { "plain" }
        }

        fn field_value(&self, index: usize) -> &str {
            &self.values[index]
        }

        fn set_field_value(&mut self, index: usize, value: String) {
            self.values[index] = value;
        }

        fn field_semantic(&self, field_index: usize) -> Option<&dyn FieldSemantic> {
            (field_index == 0).then_some(&self.semantic as &dyn FieldSemantic)
        }
    }

    fn editor() -> EditorCore<Provider> {
        EditorCore::new(Provider {
            values: vec![String::new(), String::new()],
            semantic: InvalidSemantic,
        })
    }

    #[test]
    fn semantic_field_stores_every_character_and_never_blocks_navigation() {
        let mut editor = editor();
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor.insert_text("abcdXYZ!more").unwrap();

        assert_eq!(editor.data_provider().field_value(0), "abcdXYZ!more");
        assert_eq!(editor.current_display_text(), "<abcdXYZ!more>");
        assert!(editor.transition_to_field(1).is_ok());
        assert_eq!(editor.data_provider().field_value(0), "abcdXYZ!more");
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn semantic_error_is_only_a_diagnostic_after_blur() {
        let mut editor = editor();
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor.insert_text("anything").unwrap();

        assert!(editor.validation_diagnostics(0).is_empty());
        editor.transition_to_field(1).unwrap();
        assert_eq!(editor.validation_diagnostics(0).len(), 2);
    }
}
