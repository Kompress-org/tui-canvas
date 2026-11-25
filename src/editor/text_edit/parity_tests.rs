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
