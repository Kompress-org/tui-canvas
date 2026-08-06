// tests/undo_coalescing.rs
use tui_canvas::DataProvider;
use tui_canvas::canvas::actions::CanvasAction;
use tui_canvas::editor::EditorCore;
use tui_canvas::keybindings::BuiltinCanvasKeybindingPreset;

struct Provider {
    values: Vec<String>,
}

impl DataProvider for Provider {
    fn field_count(&self) -> usize {
        self.values.len()
    }
    fn field_name(&self, i: usize) -> &str {
        ["a", "b", "c"][i]
    }
    fn field_value(&self, i: usize) -> &str {
        &self.values[i]
    }
    fn set_field_value(&mut self, i: usize, v: String) {
        self.values[i] = v;
    }
}

fn editor(preset: BuiltinCanvasKeybindingPreset) -> EditorCore<Provider> {
    let mut editor = EditorCore::new(Provider {
        values: vec![String::new(), String::new()],
    });
    editor.set_keybinding_preset(preset);
    editor
}

// Typing a run of characters in insert mode, re-entering edit mode per
// keystroke as the textform wrappers do, must still coalesce into one undo step.
fn insert_run_coalesces(preset: BuiltinCanvasKeybindingPreset) {
    let mut editor = editor(preset);
    for ch in "abc".chars() {
        editor.enter_edit_mode();
        let _ = editor.insert_char(ch);
    }
    let _ = editor.execute(CanvasAction::ExitEditMode);
    assert_eq!(editor.data_provider().field_value(0), "abc");
    let _ = editor.execute(CanvasAction::Undo);
    assert_eq!(
        editor.data_provider().field_value(0),
        "",
        "undo should remove the whole insert run"
    );
}

#[test]
fn insert_run_coalesces_vim() {
    insert_run_coalesces(BuiltinCanvasKeybindingPreset::Vim);
}

#[test]
fn insert_run_coalesces_helix() {
    insert_run_coalesces(BuiltinCanvasKeybindingPreset::Helix);
}

// An insert session spanning two fields undoes one field (row) at a time.
#[test]
fn undo_is_per_field_across_row_changes() {
    let mut editor = editor(BuiltinCanvasKeybindingPreset::Helix);
    for ch in "ab".chars() {
        editor.enter_edit_mode();
        let _ = editor.insert_char(ch);
    }
    let _ = editor.move_down();
    for ch in "cd".chars() {
        editor.enter_edit_mode();
        let _ = editor.insert_char(ch);
    }
    let _ = editor.execute(CanvasAction::ExitEditMode);
    assert_eq!(editor.data_provider().field_value(0), "ab");
    assert_eq!(editor.data_provider().field_value(1), "cd");

    let _ = editor.execute(CanvasAction::Undo);
    assert_eq!(
        editor.data_provider().field_value(1),
        "",
        "second row undone first"
    );
    assert_eq!(
        editor.data_provider().field_value(0),
        "ab",
        "first row untouched"
    );

    let _ = editor.execute(CanvasAction::Undo);
    assert_eq!(
        editor.data_provider().field_value(0),
        "",
        "first row undone second"
    );
}
