// src/editor/multicursor/tests/textinput.rs

use super::*;
use crate::textinput::{TextInputProvider, TextInputState};

#[test]
fn helix_text_input_selects_regex_matches_and_changes_them() {
    let mut input = TextInputState::<TextInputProvider>::from_text("a-b-c");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    input.set_cursor_position(0);
    for stroke in strokes("%s-<ret>") {
        input.handle_key_stroke(stroke);
    }
    assert_eq!(input.cursor_count(), 2);
    for stroke in strokes("r+") {
        input.handle_key_stroke(stroke);
    }
    assert_eq!(input.text(), "a+b+c");

    // `C` has no next line in a single-line input.
    for stroke in strokes(",C") {
        input.handle_key_stroke(stroke);
    }
    assert_eq!(input.cursor_count(), 1);
}

#[test]
fn unicode_regex_split_keep_remove_and_cancel_leave_valid_input_ranges() {
    let mut input = TextInputState::<TextInputProvider>::from_text("界a-é界");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    for stroke in strokes("%S\\b<ret>") {
        input.handle_key_stroke(stroke);
    }
    assert_eq!(heads(&input.selections()), [(0, 1), (0, 2), (0, 4)]);
    for stroke in strokes("s<bs>K界<ret><A-K>é<ret>") {
        input.handle_key_stroke(stroke);
    }
    assert_eq!(heads(&input.selections()), [(0, 1)]);
    assert!(input.pending_prompt().is_none());
    for stroke in strokes("s(<ret>s界<esc>") {
        input.handle_key_stroke(stroke);
    }
    assert_eq!(heads(&input.selections()), [(0, 1)]);
    assert_eq!(input.text(), "界a-é界");
}
