use super::{Helix, Vim, editor, press};
use crate::canvas::state::SelectionState;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[test]
fn find_directions_and_repeats() {
    for preset in [Helix, Vim] {
        for (keys, start, end) in [("fa", 0, 2), ("Fa", 7, 5), ("ta", 0, 1), ("Ta", 7, 6)] {
            let mut state = editor("xxaxxaxx", preset);
            state.set_cursor_position(start);
            press(&mut state, &keys[..1]);
            assert!(state.is_sequence_pending(), "{preset:?} {keys}");
            press(&mut state, &keys[1..]);
            assert!(!state.is_sequence_pending(), "{preset:?} {keys}");
            assert_eq!(state.cursor_position(), end, "{preset:?} {keys}");
        }
    }

    let mut state = editor("xxaxxaxx", Helix);
    press(&mut state, "ta");
    state.handle_key_event(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::ALT));
    assert_eq!(state.cursor_position(), 4);

    let mut state = editor("xaxaxaxax", Vim);
    press(&mut state, "2fa");
    assert_eq!(state.cursor_position(), 3);
    press(&mut state, ";");
    assert_eq!(state.cursor_position(), 5);
    press(&mut state, ",");
    assert_eq!(state.cursor_position(), 3);
}

#[test]
fn pending_escape_preserves_text_and_clears_sequence() {
    for (preset, commands) in [(Helix, &["f", "r", "ms", "md", "mr", "mr("][..]), (Vim, &["f", "r", "df"][..])] {
        for command in commands {
            let mut state = editor("(abc)", preset);
            press(&mut state, command);
            assert!(state.is_sequence_pending(), "{preset:?} {command}");
            state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
            assert!(!state.is_sequence_pending(), "{preset:?} {command}");
            assert_eq!(super::tier_two_text(&state), "(abc)", "{preset:?} {command}");
            assert_eq!(state.cursor_position(), 0);
        }
    }
}

#[test]
fn vim_find_operators() {
    for (input, keys, expected) in [
        ("abxcd", "dfx", "cd"),
        ("abc)def", "ct)", ")def"),
        ("a)def", "ct)X", "X)def"),
        ("abc", "dt)", "abc"),
        ("abx", "fxd;", "abx"),
        ("xaxaxax", "fald;", "xaxax"),
        ("xaxaxax", "fafac,", "xaxax"),
        ("ab;cd", "yf;P", "ab;ab;cd"),
        ("xaxaxax", "fay;P", "xaxaaxaxax"),
    ] {
        let mut state = editor(input, Vim);
        press(&mut state, keys);
        assert_eq!(super::tier_two_text(&state), expected, "{keys}");
        assert!(!state.is_sequence_pending(), "{keys}");
    }
}

#[test]
fn replace_and_case_transformations() {
    for (preset, input, keys, expected) in [
        (Helix, "abc", "%rx", "xxx"),
        (Vim, "abcd", "3rx", "xxxd"),
        (Vim, "abcd", "vlrx", "xxcd"),
        (Helix, "aBc", "%~", "AbC"),
        (Helix, "aBc", "%`", "abc"),
        (Vim, "aBc", "2~", "Abc"),
        (Vim, "aBc", "vl~", "Abc"),
    ] {
        let mut state = editor(input, preset);
        press(&mut state, keys);
        assert_eq!(super::tier_two_text(&state), expected, "{preset:?} {keys}");
        assert!(!state.is_sequence_pending());
    }

    let mut state = editor("aBc", Helix);
    press(&mut state, "%");
    state.handle_key_event(KeyEvent::new(KeyCode::Char('`'), KeyModifiers::ALT));
    assert_eq!(super::tier_two_text(&state), "ABC");
}

#[test]
fn counted_number_changes() {
    for preset in [Helix, Vim] {
        let mut state = editor("x 98 y", preset);
        for (count, key, expected, end) in [("5", 'a', "x 103 y", 4), ("", 'x', "x 102 y", 4), ("5", 'x', "x 97 y", 3)] {
            press(&mut state, count);
            state.handle_key_event(KeyEvent::new(KeyCode::Char(key), KeyModifiers::CONTROL));
            assert_eq!(super::tier_two_text(&state), expected, "{preset:?}");
            assert_eq!(state.cursor_position(), end, "{preset:?}");
            if preset == Helix {
                assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, 2) }));
            } else {
                assert!(matches!(state.selection_state(), SelectionState::None));
            }
        }
    }
}

#[test]
fn helix_selection_direction_and_first_nonwhitespace() {
    let mut state = editor("  abc ", Helix);
    press(&mut state, "%");
    assert_eq!(state.cursor_position(), 5);
    for (key, cursor, anchor) in [(';', 0, 5), (':', 5, 0)] {
        state.handle_key_event(KeyEvent::new(KeyCode::Char(key), KeyModifiers::ALT));
        assert_eq!(state.cursor_position(), cursor);
        assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, col) } if *col == anchor));
    }

    for (keys, anchor) in [("%gs", 2), ("%vgs", 0)] {
        let mut state = editor("  abc ", Helix);
        press(&mut state, keys);
        assert_eq!(state.cursor_position(), 2, "{keys}");
        assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, col) } if *col == anchor));
    }
}

#[test]
fn helix_trim_characterwise_and_linewise() {
    for keys in ["%_", "x_"] {
        let mut state = editor("  abc  ", Helix);
        press(&mut state, keys);
        assert_eq!(state.cursor_position(), 4, "{keys}");
        assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, 2) }));
        assert_eq!(super::tier_two_text(&state), "  abc  ");
    }

    let mut state = editor("   ", Helix);
    press(&mut state, "%");
    press(&mut state, "_");
    assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, 0) }));
    assert_eq!(state.cursor_position(), 2);
}

#[test]
fn helix_surround_uses_enclosing_pairs() {
    for (input, cursor, keys, expected) in [
        ("abc", 0, "%ms(", "(abc)"),
        ("(a (b) c)", 7, "md(", "a (b) c"),
        ("(a (b) c)", 7, "mr({", "{a (b) c}"),
        ("\"a\" x \"b\"", 4, "md\"", "\"a\" x \"b\""),
        ("\"a\" x \"b\"", 4, "mr\"(", "\"a\" x \"b\""),
        ("\"a\" x \"b\"", 1, "md\"", "a x \"b\""),
        ("\"a\" x \"b\"", 1, "mr\"(", "(a) x \"b\""),
    ] {
        let mut state = editor(input, Helix);
        state.set_cursor_position(cursor);
        press(&mut state, keys);
        assert_eq!(super::tier_two_text(&state), expected, "{input} {keys}");
        assert!(!state.is_sequence_pending());
    }

    let mut state = editor("(a[b]c)", Helix);
    press(&mut state, "mm");
    assert_eq!(state.cursor_position(), 6);
    press(&mut state, "mm");
    assert_eq!(state.cursor_position(), 0);

    for (cursor, expected) in [(0, 0), (2, 1), (4, 2)] {
        let mut state = editor("(abc)", Helix);
        state.set_cursor_position(cursor);
        press(&mut state, "md(");
        assert_eq!(super::tier_two_text(&state), "abc");
        assert_eq!(state.cursor_position(), expected, "initial column {cursor}");
        if let SelectionState::Characterwise { anchor } = state.selection_state() {
            assert_eq!(anchor.0, 0);
            assert!(anchor.1 < 3);
        }
    }
}

#[test]
fn insert_delete_keys() {
    use KeyModifiers as Mod;
    for (preset, command, key, modifiers, expected) in [
        (Helix, "A", KeyCode::Char('w'), Mod::CONTROL, "foo "),
        (Helix, "A", KeyCode::Char('u'), Mod::CONTROL, ""),
        (Helix, "i", KeyCode::Char('k'), Mod::CONTROL, ""),
        (Helix, "i", KeyCode::Char('d'), Mod::ALT, "bar"),
        (Helix, "A", KeyCode::Backspace, Mod::ALT, "foo "),
        (Helix, "i", KeyCode::Delete, Mod::ALT, "bar"),
        (Vim, "A", KeyCode::Char('w'), Mod::CONTROL, "foo "),
        (Vim, "A", KeyCode::Char('u'), Mod::CONTROL, ""),
    ] {
        let mut state = editor("foo bar", preset);
        press(&mut state, command);
        state.handle_key_event(KeyEvent::new(key, modifiers));
        assert_eq!(super::tier_two_text(&state), expected, "{preset:?} {key:?}");
    }
}

#[test]
fn helix_find_from_linewise_selection_preserves_anchor() {
    for (keys, end) in [("vxfa", 4), ("vxta", 3)] {
        let mut state = editor("xx  a", Helix);
        state.set_cursor_position(1);
        press(&mut state, keys);
        assert_eq!(state.cursor_position(), end, "{keys}");
        assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, 0) }));
    }
}

#[test]
fn tier_three_word_pair_and_quote_objects() {
    for (text, col, object, anchor, head) in [
        ("éclair next", 2, "iw", 0, 5),
        ("éclair next", 2, "aw", 0, 6),
        ("x-y z", 1, "iW", 0, 2),
        ("x(y[z])", 4, "im", 4, 4),
        ("x(y[z])", 4, "a)", 1, 6),
        ("'one' 'two'", 8, "i'", 7, 9),
    ] {
        for (preset, prefix) in [(Helix, "m"), (Vim, "v")] {
            let mut state = editor(text, preset);
            state.set_cursor_position(col);
            press(&mut state, &format!("{prefix}{object}"));
            assert_eq!(state.cursor_position(), head, "{preset:?} {object}");
            assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, col) } if *col == anchor));
        }
    }
}

#[test]
fn tier_three_repeat_insert_and_vim_operators() {
    for preset in [Helix, Vim] {
        let mut state = editor("  abc", preset);
        press(&mut state, "I!");
        assert_eq!(super::tier_two_text(&state), "  !abc");
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        press(&mut state, "..");
        assert_eq!(super::tier_two_text(&state), "  !!!abc");
    }

    for (text, keys, expected) in [
        ("one two three", "daw.", "three"),
        ("one two three", "dw.", "three"),
        ("(abc) (xyz)", "di(w.", "() ()"),
        ("abcde", "2x.", "e"),
        ("abcde", "rZl.", "ZZcde"),
    ] {
        let mut state = editor(text, Vim);
        press(&mut state, keys);
        assert_eq!(super::tier_two_text(&state), expected, "{keys}");
    }

    for command in ["ciwZ", "cwZ"] {
        let mut state = editor("one two", Vim);
        press(&mut state, command);
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        press(&mut state, "w.");
        assert_eq!(super::tier_two_text(&state), "Z Z", "{command}");
    }
}

#[test]
fn dot_replays_resolved_actions_after_remapping() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::{CanvasKeyAction, CanvasKeyBindings};

    let mut state = editor("abcdef", Vim);
    press(&mut state, "2x");
    let mut bindings = CanvasKeyBindings::vim_defaults();
    bindings
        .remap_action(AppMode::Nor, CanvasKeyAction::DeleteCharForward, vec!["q".into()])
        .unwrap();
    bindings
        .remap_action(AppMode::Nor, CanvasKeyAction::MoveRight, vec!["x".into()])
        .unwrap();
    state.set_keybindings(bindings);
    press(&mut state, ".");
    assert_eq!(super::tier_two_text(&state), "ef");

    let mut state = editor("(one) (two)", Vim);
    press(&mut state, "ci(qz");
    state.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let mut bindings = CanvasKeyBindings::vim_defaults();
    for (mode, action, key) in [
        (AppMode::Nor, CanvasKeyAction::OperatorChange, "q"),
        (AppMode::Sel, CanvasKeyAction::SelectTextObjectInner, "q"),
        (AppMode::Ins, CanvasKeyAction::DeleteCharBackward, "F9"),
        (AppMode::Ins, CanvasKeyAction::DeleteCharForward, "q"),
        (AppMode::Ins, CanvasKeyAction::Exit, "F10"),
    ] {
        bindings.remap_action(mode, action, vec![key.into()]).unwrap();
    }
    state.set_keybindings(bindings);
    state.set_cursor_position(5);
    press(&mut state, ".");
    assert_eq!(super::tier_two_text(&state), "(q) (q)");
    assert_eq!(state.mode(), AppMode::Nor);
}

#[test]
fn dot_records_without_history_and_ignores_noop_edits() {
    for preset in [Vim, Helix] {
        let mut state = editor("abc", preset);
        state.set_history_enabled(false);
        press(&mut state, "A!");
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        press(&mut state, "A");
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        press(&mut state, "2.");
        assert_eq!(super::tier_two_text(&state), "abc!!!");
        assert!(!state.can_undo());
    }

    let mut state = editor("abcde", Vim);
    state.set_history_enabled(false);
    press(&mut state, "xrb2.");
    assert_eq!(super::tier_two_text(&state), "de");
    assert!(!state.can_undo());
}

#[test]
fn dot_commits_and_replays_after_direct_exit_edit_mode() {
    use crate::canvas::modes::AppMode;

    for preset in [Helix, Vim] {
        let mut state = editor("abc", preset);
        press(&mut state, "A!");
        state.exit_edit_mode().unwrap();
        assert_eq!(state.mode(), AppMode::Nor);
        press(&mut state, "..");
        assert_eq!(super::tier_two_text(&state), "abc!!!");
        assert_eq!(state.mode(), AppMode::Nor);
    }
}

#[test]
fn helix_dot_keeps_the_last_insert_session_after_a_normal_edit() {
    let mut state = editor("abc", Helix);
    press(&mut state, "A!");
    state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    state.set_cursor_position(0);
    press(&mut state, "d.");
    assert_eq!(super::tier_two_text(&state), "bc!!");
}

#[test]
fn dot_replays_vim_substitute_and_line_changes() {
    for keys in ["sX", "SX", "CX"] {
        let mut state = editor("first", Vim);
        press(&mut state, keys);
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_ne!(super::tier_two_text(&state), "first", "{keys}");
        state.set_current_field_value("second".into());
        state.set_cursor_position(2);
        press(&mut state, ".");

        let mut direct = editor("second", Vim);
        direct.set_cursor_position(2);
        press(&mut direct, keys);
        direct.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(
            super::tier_two_text(&state),
            super::tier_two_text(&direct),
            "{keys}"
        );
        assert_eq!(state.cursor_position(), direct.cursor_position(), "{keys}");
    }
}

#[test]
fn dot_replays_vim_substitute_at_the_end_of_a_line() {
    let mut state = editor("abcdef", Vim);
    state.set_cursor_position(2);
    press(&mut state, "2sX");
    state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    state.set_cursor_position(4);
    press(&mut state, ".");
    assert_eq!(super::tier_two_text(&state), "abXeX");
}

#[test]
fn dot_replays_insert_actions_and_cursor_moves() {
    let mut state = editor("abc", Vim);
    press(&mut state, "iz wordQ");
    for (code, modifiers) in [
        (KeyCode::Backspace, KeyModifiers::NONE),
        (KeyCode::Char('w'), KeyModifiers::CONTROL),
    ] {
        state.handle_key_event(KeyEvent::new(code, modifiers));
    }
    press(&mut state, "!");
    state.handle_key_event(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
    state.handle_key_event(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
    press(&mut state, "X");
    state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(super::tier_two_text(&state), "z Xabc");
    state.set_cursor_position(3);
    press(&mut state, ".");
    assert_eq!(super::tier_two_text(&state), "z Xz Xabc");
}

#[test]
fn dot_replays_counted_motions_and_literal_operator_targets() {
    for (text, keys, expected) in [
        ("one two three four five", "2dw.", "five"),
        ("one two three four five", "d2w.", "five"),
        ("abxcdxef", "dfx.", "ef"),
        ("ab) cd)", "dt)w.", ") )"),
        ("abx cdxy ef", "fx0d;fy0.", " ef"),
    ] {
        let mut state = editor(text, Vim);
        press(&mut state, keys);
        assert_eq!(super::tier_two_text(&state), expected, "{keys}");
        assert!(!state.is_sequence_pending(), "{keys}");
    }

    // Replaying `dfx` via `.` does not overwrite the last find used by `;`.
    let mut state = editor("ax by ax by", Vim);
    press(&mut state, "dfxfyw.;");
    assert_eq!(super::tier_two_text(&state), " by  by");
    assert_eq!(state.cursor_position(), 6);
}

#[test]
fn dot_replays_doubled_linewise_operators() {
    for (keys, expected) in [("dd", ""), ("ccZ", "Z")] {
        let mut state = editor("first", Vim);
        press(&mut state, keys);
        if keys == "ccZ" {
            state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        }
        state.set_current_field_value("second".into());
        press(&mut state, ".");
        assert_eq!(super::tier_two_text(&state), expected, "{keys}");
    }
}

#[test]
fn tier_three_yank_replace_and_insert() {
    let mut state = editor("ab xy", Helix);
    press(&mut state, "miwyllmiwR");
    assert_eq!(super::tier_two_text(&state), "ab ab");
    assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, 3) }));
    assert_eq!(state.cursor_position(), 4);

    for (preset, keys) in [(Helix, "miwyA"), (Vim, "yiwA")] {
        let mut state = editor("abc def", preset);
        press(&mut state, keys);
        state.handle_key_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(super::tier_two_text(&state), "abc defabc");
    }
}

#[test]
fn tier_three_goto_columns() {
    for (preset, last) in [(Helix, "ge"), (Vim, "G")] {
        let mut state = editor("first", preset);
        state.set_cursor_position(3);
        press(&mut state, last);
        assert_eq!(state.cursor_position(), 0);
        state.set_cursor_position(3);
        press(&mut state, "gg");
        assert_eq!(state.cursor_position(), 0);
    }
}

#[test]
fn tier_three_failed_repeat_leaves_unrelated_text_alone() {
    use crate::canvas::modes::AppMode;

    let mut state = editor("(abc) tail (def)", Vim);
    press(&mut state, "ci(x");
    state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    state.set_cursor_position(5);
    press(&mut state, "2.");
    assert_eq!(super::tier_two_text(&state), "(x) tail (def)");
    assert_eq!(state.mode(), AppMode::Nor);
    assert!(!state.is_sequence_pending());

    state.set_cursor_position(11);
    press(&mut state, ".");
    assert_eq!(super::tier_two_text(&state), "(x) tail (x)");
}

#[test]
fn tier_three_repeat_reuses_inserted_register_text() {
    for (preset, yank) in [(Helix, "miwy"), (Vim, "yiw")] {
        let mut state = editor("one two", preset);
        press(&mut state, yank);
        press(&mut state, "A");
        state.handle_key_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        state.set_cursor_position(5);
        press(&mut state, yank);
        press(&mut state, ".");
        assert_eq!(super::tier_two_text(&state), "one twooneone");
    }
}

#[test]
fn helix_counted_find_and_till() {
    // `a` at 1, 3, 5, 7; `)` at 2, 5, 8.
    for (text, keys, start, end) in [
        ("xaxaxaxax", "2fa", 0, 3),
        ("xaxaxaxax", "3ta", 0, 6),
        ("xaxaxaxax", "2Fa", 8, 5),
        ("xaxaxaxaxx", "2Ta", 9, 6),
        // An adjacent till match would not move the cursor, so it is not counted.
        ("xaxaxaxax", "2ta", 0, 4),
        ("xaxaxaxax", "2Ta", 8, 4),
        ("a ) b) c) d", "3t)", 0, 7),
        // Too few matches leaves the cursor alone.
        ("xaxaxaxax", "5fa", 0, 0),
        ("xaxaxaxax", "3Fa", 4, 4),
    ] {
        let mut state = editor(text, Helix);
        state.set_cursor_position(start);
        press(&mut state, keys);
        assert!(!state.is_sequence_pending(), "{keys}");
        assert_eq!(state.cursor_position(), end, "{text} {keys}");
        if end != start {
            assert!(
                matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, col) } if *col == start),
                "{keys}"
            );
        }
    }

    // `Alt-.` replays the whole counted motion, `count` times.
    let mut state = editor("xaxaxaxaxaxa", Helix);
    press(&mut state, "2fa");
    assert_eq!(state.cursor_position(), 3);
    state.handle_key_event(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::ALT));
    assert_eq!(state.cursor_position(), 7);
    press(&mut state, "2Fa");
    assert_eq!(state.cursor_position(), 3);

    // Select mode extends from the pinned anchor.
    let mut state = editor("xaxaxaxax", Helix);
    press(&mut state, "v2fa");
    assert_eq!(state.cursor_position(), 3);
    assert!(matches!(state.selection_state(), SelectionState::Characterwise { anchor: (0, 0) }));

    // Unicode chars count as one char each.
    let mut state = editor("éaéaé", Helix);
    press(&mut state, "2fé");
    assert_eq!(state.cursor_position(), 4);
}

#[test]
fn audit_fixes_shifted_punctuation_modifiers_operators_and_counts() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::{CanvasKeyAction, CanvasKeyBindings};

    // Shifted punctuation (`Char('$') + SHIFT`, `Char('~') + SHIFT`) matches
    // preset bindings just like unshifted punctuation.
    let mut state = editor("abc", Vim);
    state.handle_key_event(KeyEvent::new(KeyCode::Char('$'), KeyModifiers::SHIFT));
    assert_eq!(state.cursor_position(), 2);
    state.handle_key_event(KeyEvent::new(KeyCode::Char('~'), KeyModifiers::SHIFT));
    assert_eq!(super::tier_two_text(&state), "abC");

    // Modified digits (`Ctrl+2`) never start a count prefix.
    let mut state = editor("abcdef", Vim);
    state.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::CONTROL));
    assert!(!state.is_sequence_pending());
    press(&mut state, "x");
    assert_eq!(super::tier_two_text(&state), "bcdef");

    // Mismatched operator pairs (`dy`, `cd`, `yd`) cancel cleanly.
    for keys in ["dy", "cd", "yd"] {
        let mut state = editor("abc", Vim);
        press(&mut state, keys);
        assert_eq!(super::tier_two_text(&state), "abc", "{keys}");
        assert_eq!(state.mode(), AppMode::Nor, "{keys}");
        assert!(!state.is_sequence_pending(), "{keys}");
    }

    // `C` and `d$` on the last character match across TextInput, TextForm, and TextArea.
    let mut state = editor("abc", Vim);
    state.set_cursor_position(2);
    press(&mut state, "CZ");
    assert_eq!(super::tier_two_text(&state), "abZ");

    let mut state = editor("abc", Vim);
    state.set_cursor_position(2);
    press(&mut state, "d$");
    assert_eq!(super::tier_two_text(&state), "ab");

    // Counted text objects (`d2aw`, `d2iw`, `d2i(`) preserve their count and replay with `.`.
    let mut state = editor("one two three four", Vim);
    press(&mut state, "d2aw");
    assert_eq!(super::tier_two_text(&state), "three four");
    press(&mut state, ".");
    assert_eq!(super::tier_two_text(&state), "");

    let mut state = editor("((inner))", Vim);
    state.set_cursor_position(3);
    press(&mut state, "d2i(");
    assert_eq!(super::tier_two_text(&state), "()");

    // Multi-key remaps of `select_text_object_inner` work while an operator is pending.
    let mut state = editor("one two", Vim);
    let mut bindings = CanvasKeyBindings::vim_defaults();
    bindings
        .remap_action(
            AppMode::Sel,
            CanvasKeyAction::SelectTextObjectInner,
            vec!["m+i".into()],
        )
        .unwrap();
    state.set_keybindings(bindings);
    press(&mut state, "dmiw");
    assert_eq!(super::tier_two_text(&state), " two");
}

#[test]
fn vim_operator_text_objects_follow_remapped_bindings() {
    let mut bindings = crate::keybindings::CanvasKeyBindings::vim_defaults();
    bindings
        .remap_action(
            crate::canvas::modes::AppMode::Sel,
            crate::keybindings::CanvasKeyAction::SelectTextObjectInner,
            vec!["q".to_string()],
        )
        .unwrap();

    let mut state = editor("one two three", Vim);
    state.set_keybindings(bindings.clone());
    state.set_cursor_position(5);
    // Remapped inner prefix works with `d` operator (`dqw`).
    press(&mut state, "dqw");
    assert_eq!(super::tier_two_text(&state), "one  three");

    // Old hardcoded `i` no longer triggers inner text object under `d`.
    let mut state = editor("one two three", Vim);
    state.set_keybindings(bindings);
    state.set_cursor_position(5);
    press(&mut state, "diw");
    assert_eq!(super::tier_two_text(&state), "one two three");
}

#[test]
fn helix_surround_quotes_skip_escaped_quotes() {
    let mut state = editor(r#"say "hi \"there\"!" ok"#, Helix);
    state.set_cursor_position(10);
    press(&mut state, "mr\"'");
    assert_eq!(super::tier_two_text(&state), r#"say 'hi \"there\"!' ok"#);
    press(&mut state, "md'");
    assert_eq!(super::tier_two_text(&state), r#"say hi \"there\"! ok"#);
}
