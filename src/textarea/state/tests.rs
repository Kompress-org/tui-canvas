// src/textarea/state/tests.rs
#[cfg(feature = "crossterm")]
use super::TextAreaEventOutcome;
use super::TextAreaState;
use crate::textarea::provider::TextAreaProvider;

#[test]
fn paste_splits_lines() {
    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("ab");
    textarea.enter_edit_mode();
    textarea.set_cursor_position(2);

    textarea.paste("c\r\nd\nef");

    assert_eq!(textarea.text(), "abc\nd\nef");
}

#[cfg(feature = "crossterm")]
#[test]
fn input_reports_handled_and_ignored() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("");

    // A printable character is consumed.
    let out = textarea.input(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert_eq!(out, TextAreaEventOutcome::Handled);
    assert_eq!(textarea.text(), "x");

    // Enter inserts a newline and is handled (never "submitted").
    let out = textarea.input(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(out, TextAreaEventOutcome::Handled);
    assert_eq!(textarea.text(), "x\n");

    // An unrecognized key is ignored so a host can react to it.
    let out = textarea.input(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(out, TextAreaEventOutcome::Ignored);
}

#[test]
fn undo_textarea_newline_and_typing() {
    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("");
    textarea.enter_edit_mode();
    let _ = textarea.insert_text("ab"); // Insert run
    textarea.insert_newline(); // structural -> its own step
    let _ = textarea.insert_text("cd"); // new Insert run
    assert_eq!(textarea.text(), "ab\ncd");

    assert!(textarea.undo()); // undo "cd"
    assert_eq!(textarea.text(), "ab\n");
    assert!(textarea.undo()); // undo the newline
    assert_eq!(textarea.text(), "ab");
    assert!(textarea.undo()); // undo "ab"
    assert_eq!(textarea.text(), "");
    assert!(!textarea.undo());

    assert!(textarea.redo()); // redo "ab"
    assert_eq!(textarea.text(), "ab");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_open_line_below_inserts_textarea_line() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\n\ntwo");
    assert_eq!(textarea.current_field(), 1);
    assert_eq!(textarea.cursor_position(), 0);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_open_line_above_inserts_textarea_line() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    let _ = textarea.move_down();

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('O'), KeyModifiers::SHIFT));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\n\ntwo");
    assert_eq!(textarea.current_field(), 1);
    assert_eq!(textarea.cursor_position(), 0);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vscode_move_and_duplicate_line_ops() {
    use crate::keybindings::CanvasKeyBindings;

    let mut ta = TextAreaState::<TextAreaProvider>::from_text("a\nb\nc");
    ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
    let _ = ta.move_down(); // on "b"
    assert_eq!(ta.current_field(), 1);

    ta.move_line_up(1);
    assert_eq!(ta.text(), "b\na\nc");
    assert_eq!(ta.current_field(), 0);

    ta.move_line_down(1);
    assert_eq!(ta.text(), "a\nb\nc");
    assert_eq!(ta.current_field(), 1);

    ta.duplicate_line_down(1);
    assert_eq!(ta.text(), "a\nb\nb\nc");
    assert_eq!(ta.current_field(), 2);

    ta.duplicate_line_up(1);
    assert_eq!(ta.text(), "a\nb\nb\nb\nc");
    assert_eq!(ta.current_field(), 2);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vscode_copy_and_cut_current_line() {
    use crate::editor::behavior::YankRegister;
    use crate::keybindings::CanvasKeyBindings;

    let mut ta = TextAreaState::<TextAreaProvider>::from_text("first\nsecond\nthird");
    ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
    let _ = ta.move_down(); // on "second"

    ta.copy_current_line();
    assert_eq!(
        ta.core.behavior_state.yank().register(),
        Some(&YankRegister::Lines(vec!["second".to_string()]))
    );

    ta.cut_current_line();
    assert_eq!(ta.text(), "first\nthird");
    assert_eq!(
        ta.core.behavior_state.yank().register(),
        Some(&YankRegister::Lines(vec!["second".to_string()]))
    );
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vscode_shift_select_then_type_replaces() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut ta = TextAreaState::<TextAreaProvider>::from_text("hello");
    ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
    ta.enter_edit_mode();
    ta.set_cursor_position(0);

    for _ in 0..3 {
        let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
    }
    assert!(matches!(
        ta.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));
    assert_eq!(ta.cursor_position(), 3);

    // Typing over the "hel" selection replaces it.
    let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE));
    assert_eq!(ta.text(), "Xlo");
    assert!(matches!(ta.selection_state(), SelectionState::None));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vscode_copy_selection_and_collapse() {
    use crate::canvas::state::SelectionState;
    use crate::editor::behavior::YankRegister;
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut ta = TextAreaState::<TextAreaProvider>::from_text("hello");
    ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
    ta.enter_edit_mode();
    ta.set_cursor_position(0);
    for _ in 0..3 {
        let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
    }

    // Ctrl+C copies the selection (exclusive range "hel").
    let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert_eq!(
        ta.core.behavior_state.yank().register(),
        Some(&YankRegister::Text(vec!["hel".to_string()]))
    );
    assert_eq!(ta.text(), "hello");

    // A plain arrow collapses the selection without editing.
    let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    assert!(matches!(ta.selection_state(), SelectionState::None));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vscode_backspace_deletes_selection() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut ta = TextAreaState::<TextAreaProvider>::from_text("hello");
    ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
    ta.enter_edit_mode();
    ta.set_cursor_position(0);
    for _ in 0..3 {
        let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
    }

    let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(ta.text(), "lo");
    assert!(matches!(ta.selection_state(), SelectionState::None));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vscode_alt_up_moves_line_through_keymap() {
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut ta = TextAreaState::<TextAreaProvider>::from_text("a\nb\nc");
    ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
    ta.enter_edit_mode(); // modeless: the [ins] bindings are the active ones
    let _ = ta.move_down(); // on "b"

    let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
    assert_eq!(ta.text(), "b\na\nc");
    assert_eq!(ta.current_field(), 0);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_edit_enter_inserts_newline() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    textarea.enter_edit_mode();
    textarea.set_cursor_position(3);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\n");
    assert_eq!(textarea.current_field(), 1);
    assert_eq!(textarea.cursor_position(), 0);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_edit_backspace_and_delete_join_textarea_lines() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    textarea.enter_edit_mode();
    let _ = textarea.move_down();

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "onetwo");
    assert_eq!(textarea.current_field(), 0);
    assert_eq!(textarea.cursor_position(), 3);

    textarea.set_text("one\ntwo");
    textarea.enter_edit_mode();
    textarea.set_cursor_position(3);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "onetwo");
    assert_eq!(textarea.current_field(), 0);
    assert_eq!(textarea.cursor_position(), 3);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_normal_x_and_x_delete_without_entering_edit_mode() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    let _ = textarea.move_right();

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ac");
    assert_eq!(textarea.cursor_position(), 1);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::SHIFT));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "c");
    assert_eq!(textarea.cursor_position(), 0);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_edit_tab_inserts_spaces_in_textarea() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("ab");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    textarea.enter_edit_mode();
    textarea.set_cursor_position(1);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "a    b");
    assert_eq!(textarea.cursor_position(), 5);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_keybinding_path_ignores_key_releases() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    textarea.enter_edit_mode();

    let out = textarea.handle_key_event(KeyEvent {
        code: KeyCode::Char('x'),
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Release,
        state: crossterm::event::KeyEventState::NONE,
    });

    assert!(matches!(out, KeyEventOutcome::NotMatched));
    assert_eq!(textarea.text(), "");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_line_end_preserves_preferred_column_across_vertical_moves() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abcde\nxy\nabcdef");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('$'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 0);
    assert_eq!(textarea.cursor_position(), 4);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 1);
    assert_eq!(textarea.cursor_position(), 1);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 2);
    assert_eq!(textarea.cursor_position(), 4);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_capital_i_and_a_enter_insert_at_line_edges() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abcd");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    textarea.set_cursor_position(2);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('I'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 0);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);

    let _ = textarea.exit_edit_mode();
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 4);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_d_and_c_change_to_line_end() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abcdef");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    textarea.set_cursor_position(2);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ab");
    assert_eq!(textarea.cursor_position(), 1);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);

    textarea.set_text("abcdef");
    textarea.set_cursor_position(2);
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('C'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ab");
    assert_eq!(textarea.cursor_position(), 2);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_dd_and_cc_delete_or_change_current_line() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    let _ = textarea.move_down();

    // `d` now arms the operator (consumed), and the second `d` completes it.
    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
        KeyEventOutcome::Consumed(None)
    ));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\nthree");
    assert_eq!(textarea.current_field(), 1);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);

    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE)),
        KeyEventOutcome::Consumed(None)
    ));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\n");
    assert_eq!(textarea.current_field(), 1);
    assert_eq!(textarea.cursor_position(), 0);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_j_joins_line_below() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('J'), KeyModifiers::NONE));

    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "onetwo");
    assert_eq!(textarea.current_field(), 0);
    assert_eq!(textarea.cursor_position(), 3);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_counts_repeat_motion_and_delete_actions() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abcde\none\ntwo\nthree");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE)),
        KeyEventOutcome::Pending
    ));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 3);

    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
        KeyEventOutcome::Pending
    ));
    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
        KeyEventOutcome::Consumed(None)
    ));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "two\nthree");
    assert_eq!(textarea.current_field(), 0);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_ctrl_u_and_ctrl_d_move_half_page() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea =
        TextAreaState::<TextAreaProvider>::from_text("0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    textarea.viewport_height = 6;

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 3);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 0);

    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
        KeyEventOutcome::Pending
    ));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 6);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_yank_line_and_paste_after_or_before() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
    let _ = textarea.move_down();

    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE)),
        KeyEventOutcome::Consumed(None)
    ));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\ntwo\ntwo\nthree");
    assert_eq!(textarea.current_field(), 2);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\ntwo\ntwo\ntwo\nthree");
    assert_eq!(textarea.current_field(), 2);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_visual_y_yanks_selection_and_exits_highlight_mode() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('V'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
    assert_eq!(textarea.text(), "one\ntwo\nthree");

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\ntwo\none\ntwo\nthree");
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_visual_d_and_c_act_on_selection() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let n = KeyModifiers::NONE;
    let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
    };

    // Visual `d` deletes the (inclusive) selection and returns to normal.
    let mut t = TextAreaState::<TextAreaProvider>::from_text("hello");
    t.set_keybindings(CanvasKeyBindings::vim_defaults());
    press(&mut t, 'v'); // anchor at 0
    press(&mut t, 'l'); // head -> 1
    press(&mut t, 'l'); // head -> 2  (covers "hel")
    press(&mut t, 'd');
    assert_eq!(t.text(), "lo");
    assert_eq!(t.mode(), AppMode::Nor);

    // Visual `c` deletes the selection and drops into insert mode.
    let mut t = TextAreaState::<TextAreaProvider>::from_text("hello");
    t.set_keybindings(CanvasKeyBindings::vim_defaults());
    press(&mut t, 'v');
    press(&mut t, 'l');
    press(&mut t, 'l');
    press(&mut t, 'c');
    assert_eq!(t.text(), "lo");
    assert_eq!(t.mode(), AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_find_char_with_repeat_and_reverse() {
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let n = KeyModifiers::NONE;
    let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
    };

    let mut t = TextAreaState::<TextAreaProvider>::from_text("hello world");
    t.set_keybindings(CanvasKeyBindings::vim_defaults());

    press(&mut t, 'f');
    press(&mut t, 'o'); // first 'o' at index 4
    assert_eq!(t.cursor_position(), 4);

    press(&mut t, ';'); // repeat -> 'o' at index 7
    assert_eq!(t.cursor_position(), 7);

    press(&mut t, ','); // reverse -> back to index 4
    assert_eq!(t.cursor_position(), 4);

    // `t` (till) stops one short of the target.
    let mut t = TextAreaState::<TextAreaProvider>::from_text("hello");
    t.set_keybindings(CanvasKeyBindings::vim_defaults());
    press(&mut t, 't');
    press(&mut t, 'l'); // first 'l' at index 2 -> till lands on index 1
    assert_eq!(t.cursor_position(), 1);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_replace_char_and_toggle_case() {
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let n = KeyModifiers::NONE;
    let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
    };

    // `r` replaces the single character under the cursor.
    let mut t = TextAreaState::<TextAreaProvider>::from_text("hello");
    t.set_keybindings(CanvasKeyBindings::vim_defaults());
    press(&mut t, 'r');
    press(&mut t, 'x');
    assert_eq!(t.text(), "xello");
    assert_eq!(t.cursor_position(), 0);

    // `~` toggles case and advances the cursor.
    let mut t = TextAreaState::<TextAreaProvider>::from_text("abc");
    t.set_keybindings(CanvasKeyBindings::vim_defaults());
    press(&mut t, '~');
    assert_eq!(t.text(), "Abc");
    assert_eq!(t.cursor_position(), 1);
}

/// Data-driven sweep checking that whole key sequences produce the same
/// buffer a real Vim would. `\x1b` in a sequence stands for Esc; everything
/// else is fed as a literal `Char`. The starting cursor is moved with
/// leading motions inside each sequence.
#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_operator_behaviour_matches_vim() {
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let cases: &[(&str, &str, &str)] = &[
        // --- charwise delete, inclusive vs exclusive ---
        ("hello world", "dw", "world"),       // exclusive to next word
        ("hello", "dw", ""),                  // dw on the last word -> EOL
        ("hello", "dW", ""),                  // dW on the last word -> EOL
        ("foo bar", "wdw", "foo "),           // dw on last word keeps the space
        ("foo.bar", "dw", ".bar"),            // w stops at punctuation
        ("ab\ncd", "dw", "\ncd"),             // exclusive end-of-line rule
        ("hello world", "lldw", "heworld"),   // dw from mid-word
        ("hello world", "de", " world"),      // inclusive to word end
        ("hello", "llde", "he"),              // de from mid-word
        ("hello world", "d$", ""),            // to end of line
        ("hello world", "llld0", "lo world"), // d0 deletes before cursor
        ("hello", "dl", "ello"),              // dl == one char right
        ("hello", "lldh", "hllo"),            // dh deletes the char to the left
        ("hello", "dh", "hello"),             // dh at col 0 is a no-op
        // --- backward word ---
        ("hello world", "$db", "hello d"), // db from last col
        // --- counts ---
        ("a b c d", "2dw", "c d"), // 2dw
        ("a b c d", "d2w", "c d"), // d2w (count on motion)
        ("a b", "d3w", ""),        // count past last word -> EOL
        // --- delete yanks, then paste ---
        ("one\ntwo", "ddp", "two\none"),       // dd yanks the line
        ("foo bar baz", "dwP", "foo bar baz"), // dw yanks "foo ", P puts it back
        ("abc", "cc\x1bp", "\nabc"),           // cc yanks before changing
        ("one\ntwo\nthree", "cj\x1bp", "\none\ntwo\nthree"),
        // --- linewise ---
        ("one\ntwo\nthree", "dd", "two\nthree"),
        ("only", "dd", ""),                 // dd on the sole line
        ("one\ntwo\nthree", "dj", "three"), // dj deletes 2 lines
        ("one\ntwo", "jdj", "one\ntwo"),    // dj on last line: no-op
        ("one\ntwo", "dk", "one\ntwo"),     // dk on first line: no-op
        ("one\ntwo", "jdk", ""),            // dk from last line deletes both
        ("a\nb\nc\nd", "jdG", "a"),         // dG to end of buffer
        ("a\nb\nc", "jjdgg", ""),           // dgg to start of buffer
        // --- find-motion operators ---
        ("hello world", "dfo", " world"),      // df<o> inclusive
        ("hello world", "dto", "o world"),     // dt<o> stops short
        ("hello world", "dfz", "hello world"), // find miss: no-op
        ("hello world", "fod;", "hellrld"),    // repeat last find as a motion
        ("hello world", "fo;d,", "hellorld"),  // reverse-repeat as a motion
        // --- cancellation ---
        ("hello", "d\x1b", "hello"), // Esc cancels operator
        ("hello", "dx", "hello"),    // d + non-motion cancels
        // --- non-operator deletes still work ---
        ("hello", "x", "ello"),
        ("hello", "llX", "hllo"),
    ];

    for (start, keys, expected) in cases {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(*start);
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        for ch in keys.chars() {
            let code = if ch == '\x1b' {
                KeyCode::Esc
            } else {
                KeyCode::Char(ch)
            };
            let _ = t.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE));
        }
        assert_eq!(
            t.text(),
            *expected,
            "start={start:?} keys={keys:?} -> got {:?}, want {expected:?}",
            t.text()
        );
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_operator_charwise_motions() {
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let n = KeyModifiers::NONE;
    let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
    };
    let vim = |s: &str| {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(s);
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        t
    };

    // `dw` is exclusive: deletes up to the start of the next word.
    let mut t = vim("hello world");
    press(&mut t, 'd');
    press(&mut t, 'w');
    assert_eq!(t.text(), "world");
    assert_eq!(t.cursor_position(), 0);

    // `de` is inclusive: deletes through the end of the word.
    let mut t = vim("hello world");
    press(&mut t, 'd');
    press(&mut t, 'e');
    assert_eq!(t.text(), " world");

    // `d$` deletes to the end of the line.
    let mut t = vim("hello world");
    press(&mut t, 'd');
    press(&mut t, '$');
    assert_eq!(t.text(), "");

    // `2dw` deletes two words.
    let mut t = vim("a b c d");
    press(&mut t, '2');
    press(&mut t, 'd');
    press(&mut t, 'w');
    assert_eq!(t.text(), "c d");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_operator_linewise_and_change() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let n = KeyModifiers::NONE;
    let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
    };
    let vim = |s: &str| {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(s);
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        t
    };

    // `dd` deletes the current line.
    let mut t = vim("one\ntwo\nthree");
    press(&mut t, 'd');
    press(&mut t, 'd');
    assert_eq!(t.text(), "two\nthree");

    // `dj` is linewise: deletes the current and next line.
    let mut t = vim("one\ntwo\nthree");
    press(&mut t, 'd');
    press(&mut t, 'j');
    assert_eq!(t.text(), "three");

    // `cw` behaves like `ce` and drops into insert mode.
    let mut t = vim("hello world");
    press(&mut t, 'c');
    press(&mut t, 'w');
    assert_eq!(t.text(), " world");
    assert_eq!(t.mode(), AppMode::Ins);

    // `cc` clears the line content and enters insert mode.
    let mut t = vim("abc");
    press(&mut t, 'c');
    press(&mut t, 'c');
    assert_eq!(t.text(), "");
    assert_eq!(t.mode(), AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_operator_yank_and_find() {
    use crate::keybindings::CanvasKeyBindings;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let n = KeyModifiers::NONE;
    let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
    };
    let vim = |s: &str| {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(s);
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        t
    };

    // `yw` yanks without modifying; `P` pastes it before the cursor.
    let mut t = vim("hello world");
    press(&mut t, 'y');
    press(&mut t, 'w');
    assert_eq!(t.text(), "hello world");
    assert_eq!(t.cursor_position(), 0);
    press(&mut t, 'P');
    assert_eq!(t.text(), "hello hello world");

    // `df<char>` is inclusive of the found character.
    let mut t = vim("hello world");
    press(&mut t, 'd');
    press(&mut t, 'f');
    press(&mut t, 'o');
    assert_eq!(t.text(), " world");

    // `dt<char>` stops one short of the found character.
    let mut t = vim("hello world");
    press(&mut t, 'd');
    press(&mut t, 't');
    press(&mut t, 'o');
    assert_eq!(t.text(), "o world");
}

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "commandline"
))]
#[test]
fn helix_active_search_match_invalidated_by_edit() {
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let n = KeyModifiers::NONE;
    let mut t = TextAreaState::<TextAreaProvider>::from_text("foo bar foo baz foo");
    t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    t.use_default_commandline();
    let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
    };

    k(&mut t, 'e', n); // select first "foo"
    k(&mut t, '*', n); // search "foo"
    k(&mut t, 'n', n); // active match = second "foo"
    assert!(t.active_search_match().is_some());

    // Deleting the matched word removes its highlight (no stale match
    // landing on the text that shifts into its place) and leaves the other
    // matches highlighted at their new positions.
    k(&mut t, 'd', n);
    assert_eq!(t.text(), "foo bar  baz foo");
    assert!(t.active_search_match().is_none());
    let starts: Vec<usize> = t.search_matches().iter().map(|m| m.start).collect();
    assert_eq!(starts, vec![0, 13]);
}

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "commandline"
))]
#[test]
fn helix_star_then_n_and_shift_n_navigate() {
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let n = KeyModifiers::NONE;
    let mut t = TextAreaState::<TextAreaProvider>::from_text("foo bar foo baz foo");
    t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    t.use_default_commandline();
    let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
    };

    // Select the first "foo" (chars 0..2) and search for it.
    k(&mut t, 'e', n);
    k(&mut t, '*', n);
    assert_eq!(t.search_query(), Some("foo"));

    // `n` advances to the second match (chars 8..10).
    k(&mut t, 'n', n);
    assert_eq!(t.cursor_position(), 10);

    // `N` goes back to the first match — previously this stayed put because
    // navigation was cursor-relative instead of match-relative.
    k(&mut t, 'N', KeyModifiers::SHIFT);
    assert_eq!(t.cursor_position(), 2);

    // `N` again wraps around to the last match (chars 16..18).
    k(&mut t, 'N', KeyModifiers::SHIFT);
    assert_eq!(t.cursor_position(), 18);

    // The search (and its highlight) persists for navigation...
    assert_eq!(t.search_matches().len(), 3);
    // ...until Esc clears it.
    let _ = t.handle_key_event(KeyEvent::new(KeyCode::Esc, n));
    assert_eq!(t.search_query(), None);
    assert!(t.search_matches().is_empty());
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_wave4_surround_and_insert_deletes() {
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mk = |text: &str| {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
        t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        t
    };
    let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
    };
    let n = KeyModifiers::NONE;
    let ctrl = KeyModifiers::CONTROL;
    let alt = KeyModifiers::ALT;

    // `ms(` wraps the selection in a pair.
    let mut t = mk("abc");
    k(&mut t, '%', n);
    k(&mut t, 'm', n);
    k(&mut t, 's', n);
    k(&mut t, '(', n);
    assert_eq!(t.text(), "(abc)");

    // `md(` removes the surrounding pair.
    let mut t = mk("(abc)");
    t.set_cursor_position(2);
    k(&mut t, 'm', n);
    k(&mut t, 'd', n);
    k(&mut t, '(', n);
    assert_eq!(t.text(), "abc");

    // `mr({` replaces the surrounding pair (two pending chars).
    let mut t = mk("(abc)");
    t.set_cursor_position(2);
    k(&mut t, 'm', n);
    k(&mut t, 'r', n);
    k(&mut t, '(', n);
    k(&mut t, '{', n);
    assert_eq!(t.text(), "{abc}");

    // Insert-mode deletes.
    let mut t = mk("foo bar");
    k(&mut t, 'A', n); // insert at end of line
    k(&mut t, 'w', ctrl);
    assert_eq!(t.text(), "foo ");

    let mut t = mk("foo bar");
    k(&mut t, 'A', n);
    k(&mut t, 'u', ctrl);
    assert_eq!(t.text(), "");

    let mut t = mk("foo bar");
    k(&mut t, 'i', n); // insert at start of line
    k(&mut t, 'd', alt);
    assert_eq!(t.text(), "bar");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_wave3_find_till_replace() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mk = |text: &str| {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
        t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        t
    };
    let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
    };
    let n = KeyModifiers::NONE;
    let alt = KeyModifiers::ALT;

    // `f<char>` selects up to and including the next match.
    let mut t = mk("one two three");
    k(&mut t, 'f', n);
    k(&mut t, 'o', n);
    assert_eq!(t.cursor_position(), 6);
    assert!(matches!(
        t.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));

    // `t<char>` stops one short of the match.
    let mut t = mk("one two three");
    k(&mut t, 't', n);
    k(&mut t, 'o', n);
    assert_eq!(t.cursor_position(), 5);

    // `F<char>` searches backward.
    let mut t = mk("one two three");
    t.set_cursor_position(6);
    k(&mut t, 'F', n);
    k(&mut t, 'o', n);
    assert_eq!(t.cursor_position(), 0);

    // `Alt-.` repeats the last find.
    let mut t = mk("oxoxox");
    k(&mut t, 'f', n);
    k(&mut t, 'x', n);
    assert_eq!(t.cursor_position(), 1);
    k(&mut t, '.', alt);
    assert_eq!(t.cursor_position(), 3);

    // `r<char>` replaces every selected char; single-char and word.
    let mut t = mk("abcd");
    k(&mut t, 'w', n);
    k(&mut t, 'r', n);
    k(&mut t, 'x', n);
    assert_eq!(t.text(), "xxxx");

    let mut t = mk("abcd");
    k(&mut t, 'r', n);
    k(&mut t, 'Z', n);
    assert_eq!(t.text(), "Zbcd");

    // Esc cancels a pending command without editing.
    let mut t = mk("abcd");
    k(&mut t, 'r', n);
    let _ = t.handle_key_event(KeyEvent::new(KeyCode::Esc, n));
    assert_eq!(t.text(), "abcd");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_wave2_indent_and_number_ops() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mk = |text: &str| {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
        t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        t
    };
    let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
    };
    let n = KeyModifiers::NONE;
    let ctrl = KeyModifiers::CONTROL;

    // `>` indents every selected line; `<` unindents back.
    let mut t = mk("ab\ncd");
    k(&mut t, '%', n);
    k(&mut t, '>', n);
    assert_eq!(t.text(), "    ab\n    cd");
    k(&mut t, '<', n);
    assert_eq!(t.text(), "ab\ncd");

    // `Ctrl-a` increments the number, selecting it.
    let mut t = mk("x 5 y");
    k(&mut t, 'a', ctrl);
    assert_eq!(t.text(), "x 6 y");
    assert_eq!(t.cursor_position(), 2);
    assert!(matches!(
        t.selection_state(),
        SelectionState::Characterwise { anchor: (0, 2) }
    ));

    // `Ctrl-x` decrements; negative numbers are handled.
    let mut t = mk("x 5 y");
    k(&mut t, 'x', ctrl);
    assert_eq!(t.text(), "x 4 y");

    let mut t = mk("v -3 w");
    k(&mut t, 'a', ctrl);
    assert_eq!(t.text(), "v -2 w");
}

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "commandline"
))]
#[test]
fn helix_wave1_movement_and_selection_ops() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mk = |text: &str| {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
        t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        t
    };
    let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
    };
    let n = KeyModifiers::NONE;
    let alt = KeyModifiers::ALT;

    // `mm` jumps between matching brackets.
    let mut t = mk("a(bc)d");
    t.set_cursor_position(1);
    k(&mut t, 'm', n);
    k(&mut t, 'm', n);
    assert_eq!(t.cursor_position(), 4);
    k(&mut t, 'm', n);
    k(&mut t, 'm', n);
    assert_eq!(t.cursor_position(), 1);

    // `*` sets the search pattern from the selection.
    let mut t = mk("bc x bc");
    k(&mut t, 'w', n);
    k(&mut t, '*', n);
    assert_eq!(t.search_query(), Some("bc "));

    // `Alt-:` makes a backward selection face forward.
    let mut t = mk("one two");
    t.set_cursor_position(4);
    k(&mut t, 'b', n);
    assert_eq!(t.cursor_position(), 0);
    k(&mut t, ':', alt);
    assert_eq!(t.cursor_position(), 3);
    assert!(matches!(
        t.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));

    // `J` joins the next line with a single space.
    let mut t = mk("ab\ncd");
    k(&mut t, 'J', n);
    assert_eq!(t.text(), "ab cd");

    // Helix `G` requires a count.
    let mut t = mk("l0\nl1\nl2");
    k(&mut t, 'G', n);
    assert_eq!(t.current_field(), 0);
    k(&mut t, '3', n);
    k(&mut t, 'G', n);
    assert_eq!(t.current_field(), 2);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_selection_and_case_ops() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mk = |text: &str| {
        let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
        t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        t
    };
    let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
    };
    let n = KeyModifiers::NONE;
    let alt = KeyModifiers::ALT;

    // `%` selects the whole document.
    let mut t = mk("ab\ncd");
    k(&mut t, '%', n);
    assert_eq!((t.current_field(), t.cursor_position()), (1, 1));
    assert!(matches!(
        t.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));

    // Case operations transform the selection in place.
    let mut t = mk("Hello");
    k(&mut t, '%', n);
    k(&mut t, '~', n);
    assert_eq!(t.text(), "hELLO");

    let mut t = mk("Hello");
    k(&mut t, '%', n);
    k(&mut t, '`', n);
    assert_eq!(t.text(), "hello");

    let mut t = mk("Hello");
    k(&mut t, '%', n);
    k(&mut t, '`', alt);
    assert_eq!(t.text(), "HELLO");

    // `_` trims leading/trailing whitespace from the selection.
    let mut t = mk("  hi");
    k(&mut t, '%', n);
    k(&mut t, '_', n);
    assert_eq!(t.cursor_position(), 3);
    assert!(matches!(
        t.selection_state(),
        SelectionState::Characterwise { anchor: (0, 2) }
    ));

    // `gs` jumps to the first non-whitespace char of the line.
    let mut t = mk("   abc");
    let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char('g'), n));
    let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char('s'), n));
    assert_eq!(t.cursor_position(), 3);

    // `Alt-;` flips anchor and head without changing the covered range.
    let mut t = mk("one two three");
    k(&mut t, 'w', n); // selects "one ", anchor (0,0), head 3
    k(&mut t, ';', alt);
    assert_eq!(t.cursor_position(), 0);
    assert!(matches!(
        t.selection_state(),
        SelectionState::Characterwise { anchor: (0, 3) }
    ));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_w_crosses_line_boundary_cleanly() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let key = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    };

    let mut t = TextAreaState::<TextAreaProvider>::from_text("ab cd\nef gh");
    t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Within line 0: "ab " then "cd".
    key(&mut t, 'w');
    assert_eq!((t.current_field(), t.cursor_position()), (0, 2));
    key(&mut t, 'w');
    assert_eq!((t.current_field(), t.cursor_position()), (0, 4));

    // `w` at the end of line 0 crosses into line 1 and selects its first
    // word "ef " entirely on line 1 — no span back into line 0, and the
    // anchor is not the previous word's last char.
    key(&mut t, 'w');
    assert_eq!((t.current_field(), t.cursor_position()), (1, 2));
    assert!(matches!(
        t.selection_state(),
        SelectionState::Characterwise { anchor: (1, 0) }
    ));

    // Deleting that word removes exactly "ef " from line 1.
    key(&mut t, 'd');
    assert_eq!(t.text(), "ab cd\ngh");
    assert_eq!(t.current_field(), 1);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_counted_yank_and_paste_repeat_lines() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree\nfour");
    textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
        KeyEventOutcome::Pending
    ));
    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE)),
        KeyEventOutcome::Consumed(None)
    ));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));

    assert!(matches!(
        textarea.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
        KeyEventOutcome::Pending
    ));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "one\none\ntwo\none\ntwo\ntwo\nthree\nfour");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_d_deletes_primary_selection_without_pending_operator() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    let _ = textarea.move_right();

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ac");
    assert_eq!(textarea.cursor_position(), 1);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_delete_in_highlight_mode_returns_to_normal() {
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_v_up_delete_collapses_selection() {
    use crate::canvas::modes::AppMode;
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Move onto the middle line, enter select, extend UP, delete.
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert_eq!(textarea.mode(), AppMode::Nor);
    // After the delete the selection must be collapsed to the cursor, not a
    // stale multi-character range left over from the upward extend.
    match textarea.selection_state() {
        SelectionState::None => {}
        SelectionState::Characterwise { anchor } => {
            assert_eq!(
                *anchor,
                (textarea.current_field(), textarea.cursor_position()),
                "selection anchor should sit on the cursor"
            );
        }
        other => panic!("expected collapsed selection, got {other:?}"),
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_esc_does_not_collapse_selection_in_normal_mode() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // `x` leaves a linewise selection but stays in Normal mode.
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Linewise { .. }
    ));

    // Esc must NOT collapse the selection — in Helix it persists in normal
    // mode and is collapsed explicitly with `;`.
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Linewise { .. }
    ));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_append_on_last_character_inserts_after_it() {
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Put the primary selection on the last character.
    textarea.move_line_end();

    // `a` should enter insert mode positioned *after* the last char.
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    assert_eq!(textarea.cursor_position(), 3);

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE));
    assert_eq!(textarea.text(), "abcX");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_y_and_p_yank_and_paste_selection() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    let _ = textarea.move_right();

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "onne\ntwo");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_defaults_set_keybindings_installs_helix_paradigm() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.set_keybindings(CanvasKeyBindings::helix_defaults());

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ac");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_linewise_yank_pastes_as_lines() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));

    assert_eq!(textarea.text(), "one\ntwo\none\nthree");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_goto_mode_motions_use_helix_keys() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Pending));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 2);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Pending));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 0);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Pending));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 2);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_word_motions_replace_primary_selection() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two three");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 3);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 6);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 3) }
    ));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 7);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 6) }
    ));

    textarea.set_cursor_position(8);
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    // `b` from the start of "three" selects "two " backwards, landing the
    // block cursor on the 't' of "two" (char 4) with the inclusive anchor
    // on the trailing space (char 7).
    assert_eq!(textarea.cursor_position(), 4);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 7) }
    ));

    // Repeated forward word motions must keep advancing (the previous patch
    // got stuck on the trailing space after the first `w`).
    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two three four");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    let expected = [(3usize, 0usize), (7, 4), (13, 8), (17, 14)];
    for (cursor, anchor) in expected {
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), cursor);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, a) } if *a == anchor
        ));
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_select_mode_word_motions_extend_with_pinned_anchor() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two three four");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Enter select/extend mode; the anchor pins at the cursor.
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);

    // The heads must match normal-mode word motions (3, 7, 12) exactly,
    // while the anchor stays pinned at (0, 0) and the mode stays Sel.
    for (k, head) in [('w', 3usize), ('w', 7), ('e', 12)] {
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(k), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);
        assert_eq!(textarea.cursor_position(), head);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));
    }

    // Extending backward moves only the head; the anchor is still pinned.
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.cursor_position(), 8);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));
}

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "commandline"
))]
#[test]
fn helix_search_selects_match_and_n_advances() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc foo xyz foo end");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    textarea.use_default_commandline();

    let key = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    };

    // `/foo` then Enter: the first match after the cursor becomes the
    // primary selection (anchor on 'f', head on the last 'o').
    key(&mut textarea, '/');
    for c in "foo".chars() {
        key(&mut textarea, c);
    }
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(textarea.cursor_position(), 6);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 4) }
    ));

    // `n` advances to the next match and selects it.
    key(&mut textarea, 'n');
    assert_eq!(textarea.cursor_position(), 14);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 12) }
    ));

    // `n` again wraps back to the first match.
    key(&mut textarea, 'n');
    assert_eq!(textarea.cursor_position(), 6);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 4) }
    ));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_c_enters_insert_after_deleting_selection() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    let _ = textarea.move_right();

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ac");
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_U_redoes_change() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    let _ = textarea.move_right();

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert_eq!(textarea.text(), "ac");
    assert!(textarea.undo());
    assert_eq!(textarea.text(), "abc");

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('U'), KeyModifiers::SHIFT));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ac");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_x_extends_line_selection() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree\nfour");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Linewise { anchor_field: 0 }
    ));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 1);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Linewise { anchor_field: 0 }
    ));

    // Third and fourth presses must keep growing downward (anchor stays on
    // line 0) instead of collapsing onto the current line.
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 2);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Linewise { anchor_field: 0 }
    ));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.current_field(), 3);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Linewise { anchor_field: 0 }
    ));

    // `;` collapses the line selection back to a single-char cursor.
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(';'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (3, _) }
    ));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_visual_mode_y_yanks_and_returns_to_normal() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "onone\ntwo");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn emacs_ctrl_space_sets_mark_and_esc_deactivates() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);
    assert!(matches!(
        textarea.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
    assert!(matches!(textarea.selection_state(), SelectionState::None));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn emacs_ctrl_w_kills_region() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);
    let _ = textarea.move_right();

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ac");
    assert_eq!(textarea.cursor_position(), 1);
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn emacs_alt_w_copies_region_without_deleting() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);
    let _ = textarea.move_right();

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::ALT));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "abc");
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn emacs_ctrl_y_yanks_killed_text_in_insert_mode() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);
    let _ = textarea.move_right();

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert_eq!(textarea.text(), "ac");

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
    assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);

    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "abc");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn emacs_ctrl_y_preserves_newlines_in_insert_mode() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("ab\ncd");
    textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "d");

    let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
    let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
    assert!(matches!(out, KeyEventOutcome::Consumed(None)));
    assert_eq!(textarea.text(), "ab\ncd");
}

#[test]
fn textarea_search_collects_matches_by_line_and_char_offsets() {
    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("alpha beta\nbeta alpha");
    textarea.set_search_query("alpha");

    assert_eq!(
        textarea.search_matches(),
        vec![
            super::TextAreaSearchMatch {
                line: 0,
                start: 0,
                end: 5,
            },
            super::TextAreaSearchMatch {
                line: 1,
                start: 5,
                end: 10,
            },
        ]
    );
}

#[test]
fn textarea_find_next_and_previous_wrap() {
    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two\nthree two\none");
    textarea.set_search_query("two");

    assert!(textarea.find_next());
    assert_eq!(textarea.current_field(), 0);
    assert_eq!(textarea.cursor_position(), 4);

    assert!(textarea.find_next());
    assert_eq!(textarea.current_field(), 1);
    assert_eq!(textarea.cursor_position(), 6);

    assert!(textarea.find_next());
    assert_eq!(textarea.current_field(), 0);
    assert_eq!(textarea.cursor_position(), 4);

    assert!(textarea.find_previous());
    assert_eq!(textarea.current_field(), 1);
    assert_eq!(textarea.cursor_position(), 6);
}

#[test]
fn textarea_clear_search_removes_query_and_active_match() {
    let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two");
    textarea.set_search_query("two");
    assert!(textarea.find_next());

    textarea.clear_search();

    assert_eq!(textarea.search_query(), None);
    assert_eq!(textarea.active_search_match(), None);
    assert!(textarea.search_matches().is_empty());
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
mod tier_one {
    use super::{TextAreaProvider, TextAreaState};
    use crate::canvas::{modes::AppMode, state::SelectionState};
    use crate::keybindings::BuiltinCanvasKeybindingPreset::{self, Helix, Vim};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    pub(super) fn editor(
        text: &str,
        preset: BuiltinCanvasKeybindingPreset,
    ) -> TextAreaState<TextAreaProvider> {
        let mut editor = TextAreaState::<TextAreaProvider>::from_text(text);
        editor.use_keybinding_preset(preset);
        editor
    }

    pub(super) fn press(editor: &mut TextAreaState<TextAreaProvider>, keys: &str) {
        for ch in keys.chars() {
            editor.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
    }

    #[test]
    fn unicode_motions_and_append_use_character_offsets() {
        for (preset, line_end) in [(Helix, "gl"), (Vim, "$")] {
            let mut editor = editor("héllo 🌍", preset);
            press(&mut editor, "ll");
            assert_eq!(editor.cursor_position(), 2, "{preset:?}");
            press(&mut editor, "h");
            assert_eq!(editor.cursor_position(), 1, "{preset:?}");
            press(&mut editor, line_end);
            assert_eq!(editor.cursor_position(), 6, "{preset:?}");
            press(&mut editor, "A");
            assert_eq!(editor.mode(), AppMode::Ins);
            assert_eq!(editor.cursor_position(), 7, "{preset:?}");
            press(&mut editor, "!");
            assert_eq!(editor.text(), "héllo 🌍!");
        }
    }

    #[test]
    fn helix_insert_alt_word_motions_leave_selection_inactive() {
        let mut editor = editor("héllo 🌍", Helix);
        press(&mut editor, "A");
        for (key, expected) in [('b', 6), ('b', 0), ('f', 6), ('f', 7)] {
            editor.handle_key_event(KeyEvent::new(KeyCode::Char(key), KeyModifiers::ALT));
            assert_eq!(editor.cursor_position(), expected, "Alt+{key}");
            assert!(matches!(editor.selection_state(), SelectionState::None));
            assert_eq!(editor.mode(), AppMode::Ins);
        }
    }

    #[test]
    fn helix_counts_repeat_word_motion_and_can_be_abandoned() {
        let mut editor = editor("one two three four", Helix);
        press(&mut editor, "3");
        assert!(editor.is_sequence_pending());
        editor.abandon_sequence();
        assert!(!editor.is_sequence_pending());
        press(&mut editor, "w");
        assert_eq!(editor.cursor_position(), 3);
        press(&mut editor, "gh3w");
        assert_eq!(editor.cursor_position(), 13);
        assert!(!editor.is_sequence_pending());
    }

    #[test]
    fn helix_characterwise_paste_selects_only_inserted_text() {
        for (command, expected, start, end) in [
            ("wyp", "one one two", 4, 7),
            ("wyP", "one one two", 0, 3),
            ("wy3p", "one one one one two", 4, 15),
        ] {
            let mut editor = editor("one two", Helix);
            press(&mut editor, command);
            assert_eq!(editor.text(), expected, "{command}");
            assert_eq!(editor.cursor_position(), end, "{command}");
            assert!(
                matches!(editor.selection_state(), SelectionState::Characterwise { anchor: (0, col) } if *col == start),
                "{command}"
            );
            assert_eq!(editor.mode(), AppMode::Nor);
        }
    }

    #[test]
    fn helix_line_selection_commands_preserve_select_mode() {
        for command in ["vx", "vX"] {
            let mut editor = editor("one", Helix);
            press(&mut editor, command);
            assert_eq!(editor.mode(), AppMode::Sel, "{command}");
            assert!(matches!(
                editor.selection_state(),
                SelectionState::Linewise { anchor_field: 0 }
            ));
        }
    }

    #[test]
    fn counted_goto_uses_one_based_rows_in_both_presets() {
        for preset in [Helix, Vim] {
            for command in ["2G", "2gg"] {
                let mut editor = editor("one\ntwo\nthree", preset);
                press(&mut editor, command);
                assert_eq!(editor.current_field(), 1, "{preset:?} {command}");
                assert!(!editor.is_sequence_pending());
            }
        }
    }

    #[test]
    fn helix_counts_repeat_vertical_motion_and_line_extension() {
        let mut movement = editor("a\nb\nc\nd\ne\nf\ng", Helix);
        press(&mut movement, "5j");
        assert_eq!(movement.current_field(), 5);

        let mut selection = editor("a\nb\nc", Helix);
        press(&mut selection, "2x");
        assert_eq!(selection.current_field(), 1);
        assert!(matches!(
            selection.selection_state(),
            SelectionState::Linewise { anchor_field: 0 }
        ));
        selection.handle_key_event(KeyEvent::new(KeyCode::Char(';'), KeyModifiers::ALT));
        assert_eq!(selection.current_field(), 0);
        assert!(matches!(
            selection.selection_state(),
            SelectionState::Linewise { anchor_field: 1 }
        ));
        press(&mut selection, "x");
        assert_eq!(selection.current_field(), 2);
        assert!(matches!(
            selection.selection_state(),
            SelectionState::Linewise { anchor_field: 0 }
        ));
    }

    #[test]
    fn helix_linewise_paste_targets_selection_bounds_in_either_direction() {
        for backward in [false, true] {
            for (command, first, last) in [('p', 3, 4), ('P', 1, 2)] {
                let mut editor = editor("a\nb\nc\nd\ne\nf", Helix);
                press(&mut editor, "jv2x");
                if backward {
                    editor.handle_key_event(KeyEvent::new(KeyCode::Char(';'), KeyModifiers::ALT));
                }
                press(&mut editor, &format!("y{command}"));
                assert_eq!(editor.mode(), AppMode::Nor);
                assert_eq!(
                    editor.current_field(),
                    last,
                    "{command}, backward={backward}"
                );
                assert!(matches!(
                    editor.selection_state(),
                    SelectionState::Linewise {
                        anchor_field: first
                    }
                ));
                assert_eq!(editor.text(), "a\nb\nc\nb\nc\nd\ne\nf");
            }
        }
    }

    #[test]
    fn helix_page_motions_collapse_normal_selection_and_extend_select_mode() {
        let text = "one two\nabcdefgh\nabcdefgh\nabcdefgh\nabcdefgh\nabcdefgh\nabcdefgh\nabcdefgh";
        for (code, modifiers) in [
            (KeyCode::Char('d'), KeyModifiers::CONTROL),
            (KeyCode::Char('u'), KeyModifiers::CONTROL),
            (KeyCode::Char('f'), KeyModifiers::CONTROL),
            (KeyCode::Char('b'), KeyModifiers::CONTROL),
            (KeyCode::PageDown, KeyModifiers::NONE),
            (KeyCode::PageUp, KeyModifiers::NONE),
        ] {
            for select in [false, true] {
                let mut editor = editor(text, Helix);
                editor.viewport_height = 4;
                press(&mut editor, "3jw");
                let start = editor.current_field();
                assert!(matches!(
                    editor.selection_state(),
                    SelectionState::Characterwise { anchor: (3, 0) }
                ));
                if select {
                    press(&mut editor, "v");
                }
                editor.handle_key_event(KeyEvent::new(code, modifiers));
                let field = editor.current_field();
                let column = editor.cursor_position();
                assert_ne!(field, start, "{code:?}");
                let expected_anchor = if select { (3, 0) } else { (field, column) };
                assert!(
                    matches!(editor.selection_state(), SelectionState::Characterwise { anchor } if *anchor == expected_anchor),
                    "{code:?}, select={select}"
                );
                if !select {
                    press(&mut editor, "d");
                    assert_eq!(editor.text().len(), text.len() - 1);
                    assert_eq!(editor.text().lines().count(), text.lines().count());
                }
            }
        }
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
mod tier_two {
    use super::{
        TextAreaProvider, TextAreaState,
        tier_one::{editor, press},
    };
    use crate::canvas::modes::AppMode;
    use crate::keybindings::BuiltinCanvasKeybindingPreset::{Helix, Vim};

    fn tier_two_text(state: &TextAreaState<TextAreaProvider>) -> String {
        state.text()
    }

    mod shared {
        include!("../../editor/text_edit/parity_tests.rs");
    }

    use crate::canvas::state::SelectionState;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn dot_replays_insert_tabs_and_line_breaks() {
        let mut state = editor("left\nright", Vim);
        press(&mut state, "iA");
        state.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        press(&mut state, "B");
        state.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        press(&mut state, "C");
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(state.text(), "A    B\nCleft\nright");

        state.transition_to_field(2).unwrap();
        state.set_cursor_position(0);
        press(&mut state, ".");
        assert_eq!(state.text(), "A    B\nCleft\nA    B\nCright");
        assert_eq!(state.mode(), AppMode::Nor);
    }

    #[test]
    fn dot_replays_normal_mode_join() {
        let mut state = editor("one\ntwo\nthree", Vim);
        press(&mut state, "J.");
        assert_eq!(state.text(), "onetwothree");
    }

    #[test]
    fn vim_d_dollar_on_empty_line_is_a_noop_and_does_not_join() {
        let mut state = editor("\nnext", Vim);
        press(&mut state, "d$");
        assert_eq!(state.text(), "\nnext");
    }

    #[test]
    fn handle_event_routes_through_keybindings_when_installed() {
        let mut state = editor("base", Vim);
        state.handle_event(crossterm::event::Event::Key(KeyEvent::new(
            KeyCode::Char('O'),
            KeyModifiers::NONE,
        )));
        assert_eq!(state.mode(), AppMode::Ins);
        assert_eq!(state.text(), "\nbase");
    }

    #[test]
    fn open_line_and_typed_text_undo_in_one_step() {
        let mut state = editor("base", Vim);
        press(&mut state, "Ohello");
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(state.text(), "hello\nbase");
        assert!(state.undo());
        assert_eq!(state.text(), "base");
    }

    #[test]
    fn dot_replays_open_line_above_after_direct_exit_edit_mode() {
        for preset in [Helix, Vim] {
            let mut state = editor("base", preset);
            press(&mut state, "Otop");
            state.exit_edit_mode().unwrap();
            assert_eq!(state.text(), "top\nbase");
            press(&mut state, ".");
            assert_eq!(state.text(), "top\ntop\nbase");
            assert_eq!(state.mode(), AppMode::Nor);
        }
    }

    #[test]
    fn dot_recording_and_replay_preserve_lazy_line_cache() {
        use crate::DataProvider;

        let text = (0..200)
            .map(|i| format!("line-{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut state = editor(&text, Vim);
        state.set_history_enabled(false);
        press(&mut state, "A!");
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        press(&mut state, "j.");
        assert_eq!(state.data_provider().field_value(0), "line-0!");
        assert_eq!(state.data_provider().field_value(1), "line-1!");
        assert!(
            state.data_provider().cached_line_count() <= 4,
            "dot recording/replay should not materialize untouched lines (cached={})",
            state.data_provider().cached_line_count()
        );
    }

    #[test]
    fn helix_find_crosses_lines_and_accepts_enter() {
        for (keys, column) in [("fz", 2), ("tz", 1)] {
            let mut state = editor("abc\nxxz", Helix);
            press(&mut state, keys);
            assert_eq!(
                (state.current_field(), state.cursor_position()),
                (1, column),
                "{keys}"
            );
        }

        for (keys, column) in [("vxfz", 2), ("vxtz", 1)] {
            let mut state = editor("abc\nxxz", Helix);
            state.set_cursor_position(1);
            press(&mut state, keys);
            assert_eq!(
                (state.current_field(), state.cursor_position()),
                (1, column),
                "{keys}"
            );
            assert!(matches!(
                state.selection_state(),
                SelectionState::Characterwise { anchor: (0, 0) }
            ));
        }

        let mut state = editor("abc\nxxz\nend", Helix);
        press(&mut state, "f");
        state.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!((state.current_field(), state.cursor_position()), (0, 2));
        state.handle_key_event(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::ALT));
        assert_eq!((state.current_field(), state.cursor_position()), (1, 2));
        assert!(!state.is_sequence_pending());
    }

    #[test]
    fn helix_counted_find_crosses_lines() {
        let mut state = editor("ab\nxa\nxxa", Helix);
        press(&mut state, "2fa");
        assert_eq!((state.current_field(), state.cursor_position()), (2, 2));
        press(&mut state, "2Fa");
        assert_eq!((state.current_field(), state.cursor_position()), (0, 0));
        press(&mut state, "2ta");
        assert_eq!((state.current_field(), state.cursor_position()), (2, 1));

        // Counted `f<Enter>` jumps to the n-th line break.
        let mut state = editor("ab\n\ncd\nef", Helix);
        press(&mut state, "3f");
        state.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!((state.current_field(), state.cursor_position()), (2, 1));
    }

    #[test]
    fn helix_multiline_surround_edits_only_pair_rows() {
        // `md(` on a pair spanning lines removes the two delimiters and
        // leaves every other row (and Unicode text) intact.
        let mut state = editor("héllo (\n  ünïcode\n\n) wörld", Helix);
        state.transition_to_field(1).unwrap();
        state.set_cursor_position(3);
        press(&mut state, "md(");
        assert_eq!(state.text(), "héllo \n  ünïcode\n\n wörld");
        assert_eq!((state.current_field(), state.cursor_position()), (1, 3));

        // `mr([` replaces both delimiters across lines.
        let mut state = editor("fn é(\n\n  x\n)", Helix);
        state.transition_to_field(2).unwrap();
        press(&mut state, "mr([");
        assert_eq!(state.text(), "fn é[\n\n  x\n]");
        assert!(!state.is_sequence_pending());

        // Cursor on the close delimiter at column 0 lands on the previous
        // row's last char; on the open delimiter, on the first inner char.
        let mut state = editor("ab(\ncd\n)ef", Helix);
        state.transition_to_field(2).unwrap();
        state.set_cursor_position(0);
        press(&mut state, "md(");
        assert_eq!(state.text(), "ab\ncd\nef");
        assert_eq!((state.current_field(), state.cursor_position()), (1, 1));

        let mut state = editor("ab(\ncd\n)ef", Helix);
        state.set_cursor_position(2);
        press(&mut state, "md(");
        assert_eq!(state.text(), "ab\ncd\nef");
        assert_eq!((state.current_field(), state.cursor_position()), (0, 1));

        // An empty pair on its own line collapses to an empty row.
        let mut state = editor("x\n()\ny", Helix);
        state.transition_to_field(1).unwrap();
        state.set_cursor_position(1);
        press(&mut state, "md(");
        assert_eq!(state.text(), "x\n\ny");
        assert_eq!((state.current_field(), state.cursor_position()), (1, 0));

        // Undo restores the original text in one step.
        let mut state = editor("a(\nb)", Helix);
        state.transition_to_field(1).unwrap();
        press(&mut state, "md(u");
        assert_eq!(state.text(), "a(\nb)");
    }

    /// Commands run near the top of a long rope-backed buffer must stream the
    /// rope rather than materialize every line in the provider's lazy cache.
    #[test]
    fn rope_commands_leave_far_lines_uncached() {
        let mut text = String::from("fn main(a, [b]) {\n    let x = (1 + 2);\n}\n");
        for i in 0..200 {
            text.push_str(&format!("line {i} (with) [brackets] and words\n"));
        }
        let cached =
            |state: &TextAreaState<TextAreaProvider>| state.data_provider().cached_line_count();
        for (preset, keys) in [
            (Helix, "fa"),
            (Helix, "2t)"),
            (Helix, "Fx"),
            (Helix, "w"),
            (Helix, "3w"),
            (Helix, "e"),
            (Helix, "wb"),
            (Helix, "W"),
            (Helix, "mm"),
            (Helix, "mi("),
            (Helix, "ma["),
            (Helix, "mim"),
            (Helix, "md("),
            (Helix, "mr(["),
            (Helix, "x_"),
            (Helix, "mi(~"),
            (Helix, "zz"),
            (Helix, "2zj"),
            (Vim, "fa;,"),
            (Vim, "di("),
            (Vim, "ciwZ"),
        ] {
            let mut state = editor(&text, preset);
            state.set_history_enabled(false);
            state.set_cursor_position(7);
            press(&mut state, keys);
            if keys == "fa" {
                state.handle_key_event(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::ALT));
            }
            let edits = ["md(", "mr([", "mi(~", "di(", "ciwZ"].contains(&keys);
            assert_eq!(state.text() != text, edits, "{preset:?} {keys}");
            assert!(
                cached(&state) <= 3,
                "{preset:?} {keys} materialized {} lines",
                cached(&state)
            );
        }

        // Insert-mode `Alt-f`/`Alt-b` word motions too.
        let mut state = editor(&text, Helix);
        press(&mut state, "i");
        for code in ['f', 'f', 'b'] {
            state.handle_key_event(KeyEvent::new(KeyCode::Char(code), KeyModifiers::ALT));
        }
        assert!(cached(&state) <= 3, "Alt-f/Alt-b: {}", cached(&state));
    }

    /// A rope with `\r\n` line breaks is not an exact image of its field
    /// values, so commands fall back to the field values (and stay correct).
    #[test]
    fn crlf_rope_falls_back_to_field_values() {
        let mut state = editor("ab(\r\ncd)\r\nef", Helix);
        assert!(crate::DataProvider::rope(state.data_provider()).is_none());
        press(&mut state, "f)");
        assert_eq!((state.current_field(), state.cursor_position()), (1, 2));
        press(&mut state, "Fb");
        assert_eq!((state.current_field(), state.cursor_position()), (0, 1));
        let mut state = editor("ab(\r\ncd)\r\nef", Helix);
        press(&mut state, "mm");
        state.set_cursor_position(2);
        press(&mut state, "mm");
        assert_eq!((state.current_field(), state.cursor_position()), (1, 2));
        press(&mut state, "w");
        assert_eq!(state.current_field(), 2);

        let state = editor("ab\ncd", Helix);
        assert!(crate::DataProvider::rope(state.data_provider()).is_some());
    }

    #[cfg(feature = "commandline")]
    #[test]
    fn pending_find_takes_colon_before_command_line() {
        let mut state = editor("a:b", Helix);
        state.use_default_commandline();
        press(&mut state, "f:");
        assert_eq!(state.cursor_position(), 1);
        assert!(!state.is_sequence_pending());
        assert_eq!(state.mode(), AppMode::Nor);
        assert!(!state.commandline().unwrap().state().is_active());
    }

    #[test]
    fn helix_document_selection_and_multiline_replacement() {
        let mut state = editor("ab\ncde", Helix);
        press(&mut state, "%");
        assert_eq!((state.current_field(), state.cursor_position()), (1, 2));
        assert!(matches!(
            state.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));
        press(&mut state, "rx");
        assert_eq!(state.text(), "xx\nxxx");
    }

    #[test]
    fn replace_enter_splits_textarea_line() {
        for preset in [Helix, Vim] {
            let mut state = editor("abc", preset);
            state.set_cursor_position(1);
            press(&mut state, "r");
            state.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            assert_eq!(state.text(), "a\nc", "{preset:?}");
            assert!(!state.is_sequence_pending());
        }
    }

    #[test]
    fn helix_trim_multiline_backward_selection() {
        let mut state = editor(" \n  abc\n def  \n ", Helix);
        press(&mut state, "%");
        state.handle_key_event(KeyEvent::new(KeyCode::Char(';'), KeyModifiers::ALT));
        press(&mut state, "_");
        assert_eq!((state.current_field(), state.cursor_position()), (1, 2));
        assert!(matches!(
            state.selection_state(),
            SelectionState::Characterwise { anchor: (2, 3) }
        ));
        assert_eq!(state.text(), " \n  abc\n def  \n ");
    }

    #[test]
    fn helix_surround_finds_outer_pair_across_lines() {
        for (keys, expected) in [("md(", "a\n (b)\n c"), ("mr({", "{a\n (b)\n c}")] {
            let mut state = editor("(a\n (b)\n c)", Helix);
            state.move_down();
            state.move_down();
            state.set_cursor_position(1);
            press(&mut state, keys);
            assert_eq!(state.text(), expected, "{keys}");
        }
    }

    #[test]
    fn helix_insert_delete_joins_neighboring_lines() {
        use KeyModifiers as Mod;
        for (keys, key, modifiers) in [
            ("ji", KeyCode::Char('w'), Mod::CONTROL),
            ("ji", KeyCode::Char('u'), Mod::CONTROL),
            ("ji", KeyCode::Backspace, Mod::ALT),
            ("A", KeyCode::Char('k'), Mod::CONTROL),
            ("A", KeyCode::Char('d'), Mod::ALT),
            ("A", KeyCode::Delete, Mod::ALT),
        ] {
            let mut state = editor("abc\ndef", Helix);
            press(&mut state, keys);
            state.handle_key_event(KeyEvent::new(key, modifiers));
            assert_eq!(state.text(), "abcdef", "{keys} {key:?}");
            assert_eq!((state.current_field(), state.cursor_position()), (0, 3));
        }
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
mod tier_three {
    use super::*;
    use crate::canvas::{modes::AppMode, state::SelectionState};
    use crate::keybindings::BuiltinCanvasKeybindingPreset::{Helix, Vim};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(state: &mut TextAreaState, ch: char, mods: KeyModifiers) {
        state.handle_key_event(KeyEvent::new(KeyCode::Char(ch), mods));
    }

    fn press(state: &mut TextAreaState, keys: &str) {
        for ch in keys.chars() {
            key(state, ch, KeyModifiers::NONE);
        }
    }

    #[test]
    fn structural_edits_preserve_mode_and_indentation() {
        let mut state = TextAreaState::from_text("  one\n\ttwo\n  three\nfour");
        state.use_keybinding_preset(Helix);
        press(&mut state, "vjj");
        key(&mut state, 'J', KeyModifiers::ALT);
        assert_eq!(state.text(), "  one two three\nfour");
        assert_eq!(state.mode(), AppMode::Sel);
        assert_eq!(state.cursor_position(), 9);
        assert!(matches!(
            state.selection_state(),
            SelectionState::Characterwise { anchor: (0, 9) }
        ));

        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        press(&mut state, "[ ] ");
        assert_eq!(state.text(), "\n  one two three\n\nfour");
        assert_eq!(state.mode(), AppMode::Nor);
        assert_eq!(state.current_field(), 1);

        for preset in [Helix, Vim] {
            let mut state = TextAreaState::from_text("\t one\nnext");
            state.use_keybinding_preset(preset);
            press(&mut state, "oX");
            assert_eq!(state.text(), "\t one\n\t X\nnext");
            state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
            press(&mut state, "O");
            assert_eq!(state.text(), "\t one\n\t \n\t X\nnext");
        }
        let mut state = TextAreaState::from_text("\tone");
        state.use_keybinding_preset(Helix);
        press(&mut state, "<");
        assert_eq!(state.text(), "one");
    }

    #[test]
    fn multiline_objects_shrink_and_linewise_register() {
        let mut state = TextAreaState::from_text("before (a\nb) after\n\nlast");
        state.use_keybinding_preset(Helix);
        state.set_cursor_position(8);
        press(&mut state, "mim");
        assert!(matches!(
            state.selection_state(),
            SelectionState::Characterwise { anchor: (0, 8) }
        ));
        assert_eq!((state.current_field(), state.cursor_position()), (1, 0));
        press(&mut state, "mapygeR");
        assert_eq!(state.text(), "before (a\nb) after\n\nbefore (a\nb) after\n");
        assert!(matches!(
            state.selection_state(),
            SelectionState::Linewise { anchor_field: 3 }
        ));

        let mut state = TextAreaState::from_text("first\nsecond\nthird");
        state.use_keybinding_preset(Helix);
        press(&mut state, "lvjj");
        key(&mut state, 'x', KeyModifiers::ALT);
        assert_eq!(state.current_field(), 1);
        assert!(matches!(
            state.selection_state(),
            SelectionState::Linewise { anchor_field: 1 }
        ));

        let mut state = TextAreaState::from_text("one\ntwo\n\nthree");
        state.use_keybinding_preset(Vim);
        press(&mut state, "dip");
        assert_eq!(state.text(), "\nthree");
    }

    #[test]
    fn bracket_objects_can_end_on_a_line_break() {
        for (preset, keys) in [(Helix, "mi(d"), (Vim, "di("), (Vim, "vi(d")] {
            let mut state = TextAreaState::from_text("before (\na\n) after");
            state.use_keybinding_preset(preset);
            state.set_cursor_position(7);
            press(&mut state, keys);
            assert_eq!(state.text(), "before () after", "{keys}");
        }
    }

    #[test]
    fn insert_register_preserves_line_breaks() {
        for (preset, yank) in [(Helix, "xxy"), (Vim, "2yy")] {
            let mut state = TextAreaState::from_text("one\ntwo\nthree");
            state.use_keybinding_preset(preset);
            press(&mut state, yank);
            press(&mut state, "3GA");
            key(&mut state, 'r', KeyModifiers::CONTROL);
            assert_eq!(state.text(), "one\ntwo\nthreeone\ntwo\n");
            assert_eq!((state.current_field(), state.cursor_position()), (4, 0));
        }
    }

    #[test]
    fn viewport_actions_keep_the_cursor_visible() {
        for preset in [Helix, Vim] {
            let mut state = TextAreaState::from_text(&vec!["line"; 20].join("\n"));
            state.use_keybinding_preset(preset);
            state.viewport_height = 5;
            press(&mut state, "11Gzz");
            assert_eq!(state.scroll_y, 8);
            press(&mut state, "zt");
            assert_eq!(state.scroll_y, 10);
            press(&mut state, "zb");
            assert_eq!(state.scroll_y, 6);
            assert_eq!(state.current_field(), 10);
            if preset == Helix {
                press(&mut state, "2zk");
                assert_eq!(state.scroll_y, 4);
                assert_eq!(state.current_field(), 8);
                press(&mut state, "20zj");
                assert_eq!(state.scroll_y, 15);
                assert_eq!(state.current_field(), 15);
                press(&mut state, "zc");
                assert_eq!(state.scroll_y, 13);
            }
        }
    }

    #[cfg(feature = "commandline")]
    #[test]
    fn search_smart_case_extends_and_leaves_prefixes_in_charge() {
        let mut state = TextAreaState::from_text("  word\nWord\nWORD\nword");
        state.use_keybinding_preset(Helix);
        state.use_default_commandline();
        press(&mut state, "m/");
        assert!(!state.commandline().unwrap().state().is_active());
        press(&mut state, "x");
        key(&mut state, '*', KeyModifiers::ALT);
        assert_eq!(state.search_query(), Some("word"));
        assert_eq!(state.search_matches().len(), 4);

        press(&mut state, "ggv/word");
        state.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        press(&mut state, "n");
        assert_eq!(state.mode(), AppMode::Sel);
        assert!(matches!(
            state.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));
        assert_eq!(state.current_field(), 1);
        press(&mut state, "?Word");
        state.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(state.search_matches().len(), 1);
        assert!(matches!(
            state.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));
    }

    #[test]
    fn helix_join_skips_trailing_space_on_empty_lines() {
        let mut state = TextAreaState::from_text("foo\n\nbar");
        state.use_keybinding_preset(Helix);
        press(&mut state, "J");
        assert_eq!(state.text(), "foo\nbar");
        press(&mut state, "J");
        assert_eq!(state.text(), "foo bar");

        let mut state = TextAreaState::from_text("\n  bar");
        state.use_keybinding_preset(Helix);
        press(&mut state, "J");
        assert_eq!(state.text(), "bar");
    }
}
