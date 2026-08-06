// tests/character_limit.rs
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
fn overflow_insertion_preserves_text_inserted_at_the_cursor() {
    let mut editor = EditorCore::new(Provider {
        value: "12345".to_string(),
    });
    editor.set_field_validation(
        0,
        ValidationConfigBuilder::new().with_max_length(5).build(),
    );
    editor.enter_edit_mode();
    editor.set_cursor_position(2);

    editor.insert_char('a').unwrap();

    assert_eq!(editor.data_provider().field_value(0), "12a3X");
    assert_eq!(editor.cursor_position(), 5);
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
