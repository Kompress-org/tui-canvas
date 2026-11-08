// tests/suggestions_lifecycle.rs
#![cfg(feature = "suggestions")]

use tui_canvas::editor::EditorCore;
use tui_canvas::{DataProvider, InteractionIntent, SuggestionItem};

struct Provider {
    value: String,
}

impl DataProvider for Provider {
    fn field_count(&self) -> usize {
        1
    }

    fn field_name(&self, _index: usize) -> &str {
        "value"
    }

    fn field_value(&self, _index: usize) -> &str {
        &self.value
    }

    fn set_field_value(&mut self, _index: usize, value: String) {
        self.value = value;
    }
}

fn editor() -> EditorCore<Provider> {
    EditorCore::new(Provider {
        value: String::new(),
    })
}

#[test]
fn dismissed_suggestions_ignore_late_updates() {
    let mut editor = editor();
    editor.open_suggestions(0);
    assert!(editor.is_suggestions_open());
    assert!(editor.is_suggestions_loading());

    assert!(editor.handle_suggestion_intent(InteractionIntent::Exit));
    editor.update_suggestions(vec![SuggestionItem::new("late", "late")]);

    assert!(!editor.is_suggestions_open());
    assert!(!editor.is_suggestions_loading());
    assert!(editor.suggestions().is_empty());
    assert!(!editor.handle_suggestion_intent(InteractionIntent::Exit));
}

#[test]
fn applying_results_transitions_loading_surface_to_active() {
    let mut editor = editor();
    editor.open_suggestions(0);

    editor.apply_suggestions(vec![SuggestionItem::new("ready", "ready")]);

    assert!(editor.is_suggestions_open());
    assert!(!editor.is_suggestions_loading());
    assert_eq!(editor.suggestions().len(), 1);
}

#[test]
fn exit_closes_suggestions_and_leaves_insert_mode() {
    let mut editor = editor();
    editor.enter_edit_mode();
    editor.open_suggestions(0);
    editor.apply_suggestions(vec![SuggestionItem::new("ready", "ready")]);
    assert!(editor.is_suggestions_open());

    assert!(editor.handle_interaction_intent(InteractionIntent::Exit));

    assert!(!editor.is_suggestions_open());
    assert_eq!(editor.mode(), tui_canvas::AppMode::Nor);
}
