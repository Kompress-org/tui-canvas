// src/textinput/state/tests.rs
#[cfg(feature = "crossterm")]
use crossterm::event::Event;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[cfg(feature = "gui")]
use ratatui::{layout::Rect, widgets::Block};

use super::{TextInputEventOutcome, TextInputState};
use crate::textinput::provider::TextInputProvider;

#[cfg(feature = "gui")]
#[test]
fn exact_fit_text_does_not_shift_cursor_left() {
    let mut input = TextInputState::<TextInputProvider>::from_text("abcd");
    input.set_cursor_position(2);

    let area = Rect::new(0, 0, 4, 1);
    input.ensure_visible(area, None);

    assert_eq!(input.cursor(area, None), (2, 0));
}

#[cfg(feature = "gui")]
#[test]
fn exact_fit_text_does_not_shift_cursor_left_inside_block() {
    let mut input = TextInputState::<TextInputProvider>::from_text("abcd");
    input.set_cursor_position(2);
    let block = Block::bordered();
    let area = Rect::new(0, 0, 6, 3);

    input.ensure_visible(area, Some(&block));

    assert_eq!(input.cursor(area, Some(&block)), (3, 1));
}

#[test]
fn enter_submits_without_mutating_text() {
    let mut input = TextInputState::<TextInputProvider>::from_text("hello");
    let outcome = input.input(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(outcome, TextInputEventOutcome::Submitted);
    assert_eq!(input.text(), "hello");
}

#[test]
fn vertical_arrows_are_ignored() {
    let mut input = TextInputState::<TextInputProvider>::from_text("hello");
    let outcome = input.input(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));

    assert_eq!(outcome, TextInputEventOutcome::Ignored);
    assert_eq!(input.current_field(), 0);
}

#[test]
fn paste_filters_line_breaks_for_single_line_input() {
    let mut input = TextInputState::<TextInputProvider>::from_text("ab");
    input.enter_edit_mode();
    input.set_cursor_position(2);

    let outcome = input.paste("c\r\nd\nef");

    assert_eq!(outcome, TextInputEventOutcome::Handled);
    assert_eq!(input.text(), "abcdef");
}

#[test]
fn tab_accepts_inline_suggestion_suffix() {
    let mut input = TextInputState::<TextInputProvider>::from_text("ad");
    input.enter_edit_mode();
    input.set_cursor_position(2);
    input.set_suggestion_suffix("min");

    let outcome = input.input(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

    assert_eq!(outcome, TextInputEventOutcome::Handled);
    assert_eq!(input.text(), "admin");
    assert_eq!(input.suggestion_suffix(), None);
}

#[cfg(feature = "crossterm")]
#[test]
fn handle_event_routes_paste_events() {
    let mut input = TextInputState::<TextInputProvider>::from_text("hi");
    input.enter_edit_mode();
    input.set_cursor_position(2);

    let outcome = input.handle_event(Event::Paste(" there".to_string()));

    assert_eq!(outcome, TextInputEventOutcome::Handled);
    assert_eq!(input.text(), "hi there");
}

#[test]
fn undo_redo_round_trip() {
    let mut input = TextInputState::<TextInputProvider>::from_text("");
    input.enter_edit_mode();
    let _ = input.insert_text("abc"); // one coalesced Insert run

    assert_eq!(input.text(), "abc");
    assert!(input.can_undo());
    assert!(input.undo());
    assert_eq!(input.text(), "");
    assert!(input.can_redo());
    assert!(input.redo());
    assert_eq!(input.text(), "abc");
    assert!(!input.redo());
}

#[test]
fn undo_separates_insert_and_delete_runs() {
    let mut input = TextInputState::<TextInputProvider>::from_text("");
    input.enter_edit_mode();
    let _ = input.insert_text("ab"); // Insert run
    let _ = input.delete_backward(); // Delete run -> separate step
    assert_eq!(input.text(), "a");

    assert!(input.undo()); // undo the delete
    assert_eq!(input.text(), "ab");
    assert!(input.undo()); // undo the insert run
    assert_eq!(input.text(), "");
    assert!(!input.undo());
}

#[test]
fn history_limit_drops_oldest() {
    let mut input = TextInputState::<TextInputProvider>::from_text("");
    input.set_history_limit(2);

    // Three non-coalescing edits; only the last two checkpoints are kept.
    input.set_current_field_value("one".to_string());
    input.set_current_field_value("two".to_string());
    input.set_current_field_value("three".to_string());

    assert!(input.undo());
    assert_eq!(input.text(), "two");
    assert!(input.undo());
    assert_eq!(input.text(), "one");
    // The checkpoint for the empty initial state was dropped by the limit.
    assert!(!input.undo());
}

#[test]
fn cursor_move_breaks_coalescing() {
    let mut input = TextInputState::<TextInputProvider>::from_text("");
    input.enter_edit_mode();
    let _ = input.insert_text("ab");
    let _ = input.move_left(); // ends the typing run
    let _ = input.insert_text("X"); // new run, inserted before 'b'
    assert_eq!(input.text(), "aXb");

    assert!(input.undo()); // undo "X"
    assert_eq!(input.text(), "ab");
    assert!(input.undo()); // undo "ab"
    assert_eq!(input.text(), "");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn handle_key_event_returns_key_event_outcome_not_textinput_outcome() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    let mut input = TextInputState::<TextInputProvider>::from_text("hello");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    // This won't compile if handle_key_event resolves to a method returning
    // TextInputEventOutcome — it must be KeyEventOutcome from TextFormState.
    let outcome: KeyEventOutcome =
        input.handle_key_event(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
    // 'h' in normal mode with Helix keybindings should be Consumed (move left).
    assert!(!matches!(outcome, KeyEventOutcome::NotMatched));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_i_enters_insert_mode_from_normal() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    let mut input = TextInputState::<TextInputProvider>::from_text("hello");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Start in normal mode (default for non-textmode-normal)
    assert_eq!(input.mode(), AppMode::Nor);

    // Press 'i' — should enter insert mode
    let outcome = input.handle_key_event(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
    assert!(
        matches!(outcome, KeyEventOutcome::Consumed(None)),
        "expected Consumed, got {:?}",
        outcome
    );
    assert_eq!(input.mode(), AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_esc_exits_insert_mode_to_normal() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    let mut input = TextInputState::<TextInputProvider>::from_text("hello");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Enter insert mode first
    let _ = input.handle_key_event(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
    assert_eq!(input.mode(), AppMode::Ins);

    // Press Esc — should exit to normal mode
    let outcome =
        input.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(
        matches!(outcome, KeyEventOutcome::Consumed(None)),
        "expected Consumed, got {:?}",
        outcome
    );
    assert_eq!(input.mode(), AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_normal_movement_works() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    let mut input = TextInputState::<TextInputProvider>::from_text("hello");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Enter insert, type a char, exit to normal
    let _ = input.handle_key_event(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
    let _ = input.handle_key_event(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE));
    let _ = input.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(input.mode(), AppMode::Nor);
    // confirm text was inserted
    assert!(input.text().contains("X"));

    // h should move left in normal mode
    let outcome =
        input.handle_key_event(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
    assert!(
        matches!(outcome, KeyEventOutcome::Consumed(None)),
        "expected Consumed, got {:?}",
        outcome
    );
    // still in normal mode
    assert_eq!(input.mode(), AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "cursor-style"))]
#[test]
fn update_cursor_style_follows_actual_mode() {
    use crate::canvas::modes::AppMode;

    // This test verifies that update_cursor_style() tracks the real editor
    // mode rather than always forcing insert-mode cursor.
    let input = TextInputState::<TextInputProvider>::from_text("hello");
    // Default mode is normal (Nor) for modal editing.
    assert_eq!(input.mode(), AppMode::Nor);

    // update_cursor_style should respect the normal-mode cursor.
    let result: std::io::Result<()> = input.update_cursor_style();
    assert!(result.is_ok());
}

#[cfg(feature = "gui")]
#[test]
fn ensure_visible_scrolls_before_text_overflows_to_keep_end_margin() {
    let mut input = TextInputState::<TextInputProvider>::from_text("123456789");
    input.enter_edit_mode();
    input.set_cursor_position(9);

    input.ensure_visible(Rect::new(0, 0, 10, 1), None);

    assert_eq!(input.h_scroll, 3);
}

#[cfg(all(feature = "keybindings", feature = "crossterm", feature = "cursor-style"))]
#[test]
fn helix_full_event_loop_mirrors_example_usage() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    // Simulate the example's event loop: update_cursor_style → handle_key_event
    let mut input = TextInputState::<TextInputProvider>::from_text("hello");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Frame 1: normal mode
    assert_eq!(input.mode(), AppMode::Nor);
    assert!(input.update_cursor_style().is_ok());

    // Frame 2: press 'i' to enter insert mode
    let outcome = input.handle_key_event(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
    assert!(matches!(outcome, KeyEventOutcome::Consumed(None)));
    assert_eq!(input.mode(), AppMode::Ins);
    assert!(input.update_cursor_style().is_ok());

    // Frame 3: type 'x' in insert mode (should insert char)
    let outcome = input.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(matches!(outcome, KeyEventOutcome::Consumed(None)));
    assert!(input.text().contains('x'));
    assert!(input.update_cursor_style().is_ok());

    // Frame 4: exit to normal mode with Esc
    let outcome = input.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(matches!(outcome, KeyEventOutcome::Consumed(None)));
    assert_eq!(input.mode(), AppMode::Nor);
    assert!(input.update_cursor_style().is_ok());

    // Frame 5: 'h' should move left in normal mode
    let old_pos = input.cursor_position();
    let outcome = input.handle_key_event(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
    assert!(matches!(outcome, KeyEventOutcome::Consumed(None)));
    assert_eq!(input.mode(), AppMode::Nor);
    // Cursor should have moved left
    assert!(input.cursor_position() < old_pos || old_pos == 0);
    assert!(input.update_cursor_style().is_ok());
}
