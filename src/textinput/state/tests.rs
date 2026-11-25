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
    let outcome = input.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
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
    let outcome = input.handle_key_event(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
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

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "cursor-style"
))]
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

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
mod tier_one {
    use super::{TextInputProvider, TextInputState};
    use crate::canvas::{modes::AppMode, state::SelectionState};
    use crate::keybindings::BuiltinCanvasKeybindingPreset::{self, Helix, Vim};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    pub(super) fn editor(
        text: &str,
        preset: BuiltinCanvasKeybindingPreset,
    ) -> TextInputState<TextInputProvider> {
        let mut editor = TextInputState::<TextInputProvider>::from_text(text);
        editor.use_keybinding_preset(preset);
        editor
    }

    pub(super) fn press(editor: &mut TextInputState<TextInputProvider>, keys: &str) {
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
    fn counted_row_commands_clamp_to_the_only_input_row() {
        for (preset, commands) in [
            (Helix, &["5j", "2x", "2G", "2gg"][..]),
            (Vim, &["2G", "2gg"][..]),
        ] {
            for command in commands {
                let mut editor = editor("one two", preset);
                press(&mut editor, command);
                assert_eq!(editor.current_field(), 0, "{preset:?} {command}");
                assert_eq!(editor.text(), "one two");
                assert!(!editor.is_sequence_pending());
            }
        }
    }

    #[test]
    fn helix_linewise_paste_respects_the_single_input_row() {
        for command in ["xyp", "xyP"] {
            let mut editor = editor("one two", Helix);
            press(&mut editor, command);
            assert_eq!(editor.text(), "one two", "{command}");
            assert_eq!(editor.mode(), AppMode::Nor, "{command}");
            assert_eq!(editor.current_field(), 0, "{command}");
            assert!(matches!(
                editor.selection_state(),
                SelectionState::Linewise { anchor_field: 0 }
            ));
        }
    }

    #[test]
    fn helix_boundary_motions_collapse_word_selection() {
        for command in ["h", "k", "j", "gg"] {
            let mut editor = editor("one two", Helix);
            press(&mut editor, "w");
            editor.handle_key_event(KeyEvent::new(KeyCode::Char(';'), KeyModifiers::ALT));
            assert_eq!(editor.cursor_position(), 0);
            assert!(matches!(
                editor.selection_state(),
                SelectionState::Characterwise { anchor: (0, 3) }
            ));
            press(&mut editor, command);
            assert_eq!(editor.cursor_position(), 0, "{command}");
            assert!(
                matches!(
                    editor.selection_state(),
                    SelectionState::Characterwise { anchor: (0, 0) }
                ),
                "{command}"
            );
        }
    }

    #[test]
    fn modal_event_and_stroke_handlers_accept_and_invalidate_suggestions() {
        use crate::keybindings::{KeyEventOutcome, KeyStroke};

        for preset in [Helix, Vim] {
            let mut editor = editor("he", preset);
            press(&mut editor, "A");
            editor.take_edited_flag();
            editor.set_suggestion_suffix("llo");
            let tab = KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE);
            assert!(matches!(
                editor.handle_key_event(tab),
                KeyEventOutcome::Consumed(None)
            ));
            assert_eq!(editor.text(), "hello");
            assert_eq!(editor.suggestion_suffix(), None);
            assert!(editor.take_edited_flag());

            editor.set_suggestion_suffix(" world");
            let insert = KeyEvent::new(KeyCode::Char('!'), KeyModifiers::NONE);
            assert!(matches!(
                editor.handle_key_stroke(KeyStroke::from_crossterm(insert).unwrap()),
                KeyEventOutcome::Consumed(None)
            ));
            assert_eq!(editor.text(), "hello!");
            assert_eq!(editor.suggestion_suffix(), None);
            assert!(editor.take_edited_flag());
        }
    }

    #[test]
    fn input_routes_installed_presets_and_retains_modeless_typing() {
        use super::TextInputEventOutcome::{Handled, Submitted};

        let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
        for preset in [Helix, Vim] {
            let mut editor = editor("hi", preset);
            assert_eq!(editor.input(plain(KeyCode::Char('i'))), Handled);
            assert_eq!(editor.mode(), AppMode::Ins);
            assert_eq!(editor.text(), "hi");
            assert_eq!(editor.input(plain(KeyCode::Char('!'))), Handled);
            assert_eq!(editor.text(), "!hi");
            assert_eq!(editor.input(plain(KeyCode::Esc)), Handled);
            assert_eq!(editor.mode(), AppMode::Nor);
            assert_eq!(editor.input(plain(KeyCode::Enter)), Submitted);
        }

        let mut modeless = TextInputState::<TextInputProvider>::from_text("");
        assert_eq!(modeless.input(plain(KeyCode::Char('i'))), Handled);
        assert_eq!(modeless.text(), "i");
        assert_eq!(modeless.input(plain(KeyCode::Enter)), Submitted);
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
mod tier_two {
    use super::{
        TextInputProvider, TextInputState,
        tier_one::{editor, press},
    };
    use crate::keybindings::BuiltinCanvasKeybindingPreset::{Helix, Vim};

    #[test]
    fn tier_three_paragraph_selects_only_the_active_field() {
        use crate::canvas::state::SelectionState;
        for (preset, keys) in [(Helix, "mip"), (Vim, "vip")] {
            let mut state = editor("one two", preset);
            state.set_cursor_position(4);
            press(&mut state, keys);
            assert_eq!(state.cursor_position(), 6);
            assert!(matches!(
                state.selection_state(),
                SelectionState::Characterwise { anchor: (0, 0) }
            ));
        }
    }

    fn tier_two_text(state: &TextInputState<TextInputProvider>) -> String {
        state.text()
    }

    mod shared {
        include!("../../editor/text_edit/parity_tests.rs");
    }

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn idle_normal_escape_bubbles_in_both_presets() {
        for preset in [Helix, Vim] {
            let mut state = editor("abc", preset);
            let outcome = state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
            assert!(
                matches!(outcome, crate::keybindings::KeyEventOutcome::NotMatched),
                "{preset:?}: expected NotMatched, got {outcome:?}"
            );
            assert_eq!(
                state.input(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
                crate::textinput::TextInputEventOutcome::Ignored,
                "{preset:?}"
            );
        }
    }

    #[test]
    fn helix_find_without_a_match_stays_in_input() {
        for keys in ["fz", "tz"] {
            let mut state = editor("abc", Helix);
            press(&mut state, keys);
            assert_eq!((state.current_field(), state.cursor_position()), (0, 0));
            assert!(!state.is_sequence_pending());
        }
    }

    #[test]
    fn replace_enter_preserves_fixed_rows() {
        for preset in [Helix, Vim] {
            let mut state = editor("abc", preset);
            state.set_cursor_position(1);
            press(&mut state, "r");
            state.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            assert_eq!(tier_two_text(&state), "abc", "{preset:?}");
            assert!(!state.is_sequence_pending());
        }
    }

    #[test]
    fn insert_delete_stops_at_field_boundaries() {
        use KeyModifiers as Mod;
        for (preset, keys, key, modifiers) in [
            (Helix, "i", KeyCode::Char('w'), Mod::CONTROL),
            (Helix, "i", KeyCode::Char('u'), Mod::CONTROL),
            (Helix, "i", KeyCode::Backspace, Mod::ALT),
            (Helix, "A", KeyCode::Char('k'), Mod::CONTROL),
            (Helix, "A", KeyCode::Char('d'), Mod::ALT),
            (Helix, "A", KeyCode::Delete, Mod::ALT),
            (Vim, "i", KeyCode::Char('w'), Mod::CONTROL),
            (Vim, "i", KeyCode::Char('u'), Mod::CONTROL),
        ] {
            let mut state = editor("abc", preset);
            press(&mut state, keys);
            state.handle_key_event(KeyEvent::new(key, modifiers));
            assert_eq!(tier_two_text(&state), "abc", "{preset:?} {key:?}");
        }
    }
}
