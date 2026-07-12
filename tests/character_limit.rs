#![cfg(feature = "validation")]

use tui_canvas::DataProvider;
use tui_canvas::editor::EditorCore;
use tui_canvas::validation::ValidationConfigBuilder;

struct Provider {
    value: String,
}

impl DataProvider for Provider {
    fn field_count(&self) -> usize {
        1
    }

    fn field_name(&self, _index: usize) -> &str {
        "field"
    }

    fn field_value(&self, _index: usize) -> &str {
        &self.value
    }

    fn set_field_value(&mut self, _index: usize, value: String) {
        self.value = value;
    }
}

#[test]
fn typing_stops_at_the_maximum_character_limit() {
    let mut editor = EditorCore::new(Provider {
        value: String::new(),
    });
    editor.set_field_validation(
        0,
        ValidationConfigBuilder::new().with_max_length(3).build(),
    );
    editor.enter_edit_mode();

    editor.insert_text("abcdef").unwrap();

    assert_eq!(editor.data_provider().field_value(0), "abX");
    assert_eq!(editor.cursor_position(), 3);
}

#[test]
fn character_limit_counts_characters_across_the_wrapped_length() {
    let mut editor = EditorCore::new(Provider {
        value: String::new(),
    });
    editor.set_field_validation(
        0,
        ValidationConfigBuilder::new().with_max_length(8).build(),
    );
    editor.enter_edit_mode();

    editor.insert_text("abcdefghijk").unwrap();

    assert_eq!(editor.data_provider().field_value(0), "abcdefgX");
    assert_eq!(editor.cursor_position(), 8);
}

#[test]
fn replacement_x_can_be_deleted_normally() {
    let mut editor = EditorCore::new(Provider {
        value: String::new(),
    });
    editor.set_field_validation(
        0,
        ValidationConfigBuilder::new().with_max_length(3).build(),
    );
    editor.enter_edit_mode();
    editor.insert_text("abcd").unwrap();

    editor.delete_backward().unwrap();

    assert_eq!(editor.data_provider().field_value(0), "ab");
}

#[cfg(feature = "validation-diagnostics")]
#[test]
fn replacement_x_has_a_warning_only_when_created_by_the_editor() {
    let mut generated = EditorCore::new(Provider {
        value: String::new(),
    });
    generated.set_field_validation(
        0,
        ValidationConfigBuilder::new().with_max_length(3).build(),
    );
    generated.enter_edit_mode();
    generated.insert_text("abcd").unwrap();

    assert_eq!(generated.data_provider().field_value(0), "abX");
    assert_eq!(generated.validation_diagnostics(0).len(), 1);

    generated.delete_backward().unwrap();
    generated.insert_text("X").unwrap();
    assert_eq!(generated.data_provider().field_value(0), "abX");
    assert!(generated.validation_diagnostics(0).is_empty());

    let mut typed = EditorCore::new(Provider {
        value: String::new(),
    });
    typed.set_field_validation(
        0,
        ValidationConfigBuilder::new().with_max_length(3).build(),
    );
    typed.enter_edit_mode();
    typed.insert_text("abX").unwrap();

    assert!(typed.validation_diagnostics(0).is_empty());
}

#[cfg(feature = "validation-diagnostics")]
#[test]
fn reported_diagnostic_expires_on_programmatic_field_change() {
    let mut editor = EditorCore::new(Provider {
        value: "abc".to_string(),
    });
    editor.set_field_validation(
        0,
        ValidationConfigBuilder::new().with_max_length(3).build(),
    );
    editor.report_diagnostic(
        0,
        tui_canvas::ValidationSeverity::Warning,
        "Generated warning",
    );
    assert_eq!(editor.validation_diagnostics(0).len(), 1);

    editor.set_field_value(0, "xyz".to_string());

    assert!(editor.validation_diagnostics(0).is_empty());
}

#[cfg(feature = "validation-diagnostics")]
#[test]
fn mutable_provider_access_does_not_discard_reported_diagnostic() {
    let mut editor = EditorCore::new(Provider {
        value: "abc".to_string(),
    });
    editor.set_field_validation(
        0,
        ValidationConfigBuilder::new().with_max_length(3).build(),
    );
    editor.report_diagnostic(
        0,
        tui_canvas::ValidationSeverity::Warning,
        "Generated warning",
    );

    let _ = editor.data_provider_mut();

    assert_eq!(editor.validation_diagnostics(0).len(), 1);
}
