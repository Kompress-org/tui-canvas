// src/editor/multicursor/tests/textarea.rs

use super::*;
use crate::textarea::{TextAreaProvider, TextAreaState};

fn area(text: &str, preset: BuiltinCanvasKeybindingPreset) -> TextAreaState<TextAreaProvider> {
    let mut area = TextAreaState::<TextAreaProvider>::from_text(text);
    area.use_keybinding_preset(preset);
    area
}

fn press(area: &mut TextAreaState<TextAreaProvider>, keys: &str) {
    for stroke in strokes(keys) {
        let event = crossterm::event::KeyEvent::new(
            stroke.code.to_crossterm(),
            stroke.modifiers.to_crossterm(),
        );
        area.handle_key_event(event);
    }
}

#[test]
fn helix_copy_selection_then_insert_and_undo() {
    let mut ta = area("abc\ndef\nghi", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "lCC");
    assert_eq!(heads(&ta.selections()), [(0, 1), (1, 1), (2, 1)]);

    press(&mut ta, "iX<esc>");
    assert_eq!(ta.text(), "aXbc\ndXef\ngXhi");
    press(&mut ta, "u");
    assert_eq!(ta.text(), "abc\ndef\nghi");
    assert_eq!(ta.cursor_count(), 3);
    press(&mut ta, "U");
    assert_eq!(ta.text(), "aXbc\ndXef\ngXhi");
}

#[test]
fn helix_copy_selection_skips_short_lines() {
    let mut ta = area("abcd\nx\nabcd", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "llC");
    assert_eq!(heads(&ta.selections()), [(0, 2), (2, 2)]);
    press(&mut ta, "<A-C>");
    assert_eq!(ta.cursor_count(), 2);
}

#[test]
fn helix_counted_copies_preserve_both_multiline_endpoints() {
    let mut ta = area(
        "abc\nabc\nx\nabc\nabc\n\nabc\nabc",
        BuiltinCanvasKeybindingPreset::Helix,
    );
    seed(ta.core_mut(), &[((1, 2), (0, 1))], 0);
    press(&mut ta, "2C");
    assert_eq!(heads(&ta.selections()), [(0, 1), (3, 1), (6, 1)]);
    assert_eq!(ta.selections().primary().anchor, Position::new(7, 2));
    press(&mut ta, ",2<A-C>");
    assert_eq!(heads(&ta.selections()), [(0, 1), (3, 1), (6, 1)]);
}

#[test]
fn enter_and_open_line_shift_later_cursors() {
    let mut ta = area("ab\ncd", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "lCi<ret><esc>");
    assert_eq!(ta.text(), "a\nb\nc\nd");
    assert_eq!(heads(&ta.selections()), [(1, 0), (3, 0)]);

    let mut ta = area("a\nb", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "CoX<esc>");
    assert_eq!(ta.text(), "a\nX\nb\nX");
}

#[test]
fn insert_mode_edits_run_at_every_cursor() {
    let mut ta = area("one two\none two", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "CA<bs><C-w>!<esc>");
    assert_eq!(ta.text(), "one !\none !");

    let mut ta = area("ab\ncd", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "Ci<tab><esc>");
    assert_eq!(ta.text(), "    ab\n    cd");
}

#[test]
fn yank_and_paste_are_per_cursor() {
    let mut ta = area("ab\ncd", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "Cyp");
    assert_eq!(ta.text(), "aab\nccd");

    // One cursor pastes every entry joined with newlines.
    let mut ta = area("ab\ncd\n", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "Cy,jjP");
    assert_eq!(ta.text(), "ab\ncd\na\nc");
}

#[test]
fn deletes_with_several_cursors_on_one_line() {
    let mut ta = area("a1 b1 c1", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "%s\\d<ret>d");
    assert_eq!(ta.text(), "a b c");
    assert_eq!(ta.cursor_count(), 3);
    press(&mut ta, "u");
    assert_eq!(ta.text(), "a1 b1 c1");
}

#[test]
fn regex_select_across_lines_and_split_on_newlines() {
    let mut ta = area("ab\ncd\nef", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "%<A-s>");
    assert_eq!(ta.cursor_count(), 3);
    press(&mut ta, "~");
    assert_eq!(ta.text(), "AB\nCD\nEF");

    let mut ta = area("x = 1\ny = 2", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "%s\\d<ret>");
    assert_eq!(heads(&ta.selections()), [(0, 4), (1, 4)]);
    press(&mut ta, "<C-a>");
    assert_eq!(ta.text(), "x = 2\ny = 3");
}

#[test]
fn helix_motions_move_every_cursor_and_merge_overlaps() {
    let mut ta = area("abc\nabc", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "Cl");
    assert_eq!(heads(&ta.selections()), [(0, 1), (1, 1)]);
    press(&mut ta, "gg");
    assert_eq!(ta.cursor_count(), 1);
}

#[test]
fn vim_block_delete_and_append() {
    let mut ta = area("abcd\nefgh\nijkl", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "l<C-v>jjld");
    assert_eq!(ta.text(), "ad\neh\nil");
    assert_eq!(ta.mode(), AppMode::Nor);
    assert_eq!(ta.cursor_count(), 1);

    let mut ta = area("ab\nabcd\na", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "<C-v>jj$A;<esc>");
    assert_eq!(ta.text(), "ab;\nabcd;\na;");
    assert_eq!(ta.cursor_count(), 1);
}

#[test]
fn vim_block_skips_short_rows_and_escape_collapses() {
    let mut ta = area("abcd\nx\nabcd", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "ll<C-v>jj");
    assert_eq!(heads(&ta.selections()), [(0, 2), (2, 2)]);
    press(&mut ta, "<esc>");
    assert_eq!(ta.cursor_count(), 1);
    assert_eq!(ta.mode(), AppMode::Nor);
    assert!(!ta.is_block_selection());

    let mut ta = area("abc\ndef", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "<C-v>jlrx");
    assert_eq!(ta.text(), "xxc\nxxf");
    let mut ta = area("abc\ndef", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "<C-v>jl~");
    assert_eq!(ta.text(), "ABc\nDEf");
    let mut ta = area("abc\ndef", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "<C-v>jcZ<esc>");
    assert_eq!(ta.text(), "Zbc\nZef");
}

#[test]
fn vim_block_yank_then_paste_per_row() {
    let mut ta = area("abc\ndef", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "<C-v>jy");
    assert_eq!(ta.cursor_count(), 1);
    // A single cursor pastes the rows' entries joined with newlines.
    press(&mut ta, "$p");
    assert_eq!(ta.text(), "abca\nd\ndef");
}

#[test]
fn helix_align_pads_selection_starts_to_one_column() {
    let mut ta = area("a=1\nbb=2", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "%s=<ret>&");
    assert_eq!(ta.text(), "a =1\nbb=2");
    assert_eq!(heads(&ta.selections()), [(0, 2), (1, 2)]);
}

#[test]
fn aligns_columns_with_leading_spaces_and_a_cursor_on_an_empty_row() {
    let mut ta = area("a  b!\nabc !\n\ntail", BuiltinCanvasKeybindingPreset::Helix);
    seed(
        ta.core_mut(),
        &[
            ((0, 2), (0, 1)),
            ((0, 4), (0, 4)),
            ((1, 3), (1, 3)),
            ((1, 4), (1, 4)),
            ((2, 0), (2, 0)),
        ],
        2,
    );
    press(&mut ta, "&");
    assert_eq!(ta.text(), "a    b!\nabc   !\n   \ntail");
    assert_eq!(
        heads(&ta.selections()),
        [(0, 3), (0, 6), (1, 3), (1, 6), (2, 3)]
    );
    assert_eq!(ta.selections().ranges()[0].anchor, Position::new(0, 4));
    press(&mut ta, "&");
    assert_eq!(ta.text(), "a    b!\nabc   !\n   \ntail");
}

#[test]
fn batch_history_evicts_only_one_snapshot_and_restores_direction_and_primary() {
    let mut ta = area("abc d\nxyz q", BuiltinCanvasKeybindingPreset::Helix);
    ta.core_mut().set_history_limit(3);
    press(&mut ta, "~~~");
    let before_edit = ta.text();
    seed(ta.core_mut(), &[((0, 2), (0, 1)), ((1, 0), (1, 1))], 1);
    let selections = ta.selections();
    press(&mut ta, "~");
    let after_edit = ta.text();
    let after_selections = ta.selections();
    press(&mut ta, "u");
    assert_eq!(ta.text(), before_edit);
    assert_eq!(ta.selections(), selections);
    press(&mut ta, "U");
    assert_eq!(ta.text(), after_edit);
    assert_eq!(ta.selections(), after_selections);
    press(&mut ta, "uuu");
    assert_eq!(ta.text(), "Abc d\nxyz q");
    assert!(!ta.core().can_undo());
}

#[test]
fn line_break_edits_map_duplicate_blank_and_identical_rows() {
    for (keys, expected, expected_heads) in [
        ("oQ", "\nQ\n\nQ\na", [(1, 1), (3, 1)]),
        ("OQ", "Q\n\nQ\n\na", [(0, 1), (2, 1)]),
    ] {
        let mut ta = area("\n\na", BuiltinCanvasKeybindingPreset::Helix);
        press(&mut ta, "C");
        press(&mut ta, keys);
        assert_eq!(ta.text(), expected, "{keys}");
        assert_eq!(heads(&ta.selections()), expected_heads, "{keys}");
    }
    for (keys, expected, expected_heads) in [
        ("i<ret>", "a\naa\na", [(1, 0), (2, 0)]),
        ("il", "alaala", [(0, 2), (0, 5)]),
        ("ia", "aaaaaa", [(0, 2), (0, 5)]),
        ("i<bs>", "aa", [(0, 0), (0, 1)]),
        ("r<ret>", "a\na\n", [(0, 0), (1, 0)]),
    ] {
        let mut ta = area("aaaa", BuiltinCanvasKeybindingPreset::Helix);
        seed(ta.core_mut(), &[((0, 1), (0, 1)), ((0, 3), (0, 3))], 1);
        press(&mut ta, keys);
        assert_eq!(ta.text(), expected, "{keys}");
        assert_eq!(heads(&ta.selections()), expected_heads, "{keys}");
    }
    let mut ta = area("aa\n\naa\n", BuiltinCanvasKeybindingPreset::Helix);
    seed(ta.core_mut(), &[((1, 0), (1, 0)), ((3, 0), (3, 0))], 1);
    press(&mut ta, "i<bs>");
    assert_eq!(ta.text(), "aa\naa");
    assert_eq!(heads(&ta.selections()), [(0, 2), (1, 2)]);

    let mut ta = area("aaaa", BuiltinCanvasKeybindingPreset::Vim);
    seed(ta.core_mut(), &[((0, 1), (0, 1)), ((0, 3), (0, 3))], 0);
    press(&mut ta, "r<ret>");
    assert_eq!(ta.text(), "a\na\n");
    assert_eq!(heads(&ta.selections()), [(1, 0), (2, 0)]);
}

#[test]
fn vim_normal_row_edits_use_each_cursors_operator_anchor() {
    for (keys, expected) in [
        ("dd", "same\nsame\ntail"),
        ("dk", "tail"),
        ("J", "same\nsamesame\nsametail"),
    ] {
        let mut ta = area(
            "same\nsame\nsame\nsame\ntail",
            BuiltinCanvasKeybindingPreset::Vim,
        );
        seed(ta.core_mut(), &[((1, 0), (1, 0)), ((3, 0), (3, 0))], 0);
        press(&mut ta, keys);
        assert_eq!(ta.text(), expected, "{keys}");
        press(&mut ta, "u");
        assert_eq!(ta.text(), "same\nsame\nsame\nsame\ntail");
        assert_eq!(heads(&ta.selections()), [(1, 0), (3, 0)]);
    }
}

#[test]
fn modeless_same_row_and_cross_row_occurrences_have_atomic_history() {
    for (keys, expected) in [("X!", "X! X!\nX!"), ("<bs>", " \n"), ("<del>", " \n")] {
        let mut ta = area("界é 界é\n界é", BuiltinCanvasKeybindingPreset::Vscode);
        ta.enter_edit_mode();
        ta.set_cursor_position(3);
        press(&mut ta, "<C-d><C-d><C-d><C-d>");
        let initial = ta.selections();
        assert_eq!(heads(&initial), [(0, 2), (0, 5), (1, 2)]);
        assert_eq!(initial.primary_index(), 0);
        press(&mut ta, keys);
        assert_eq!(ta.text(), expected, "{keys}");
        let edited = ta.selections();
        press(&mut ta, "<C-z>");
        assert_eq!(ta.text(), "界é 界é\n界é");
        assert_eq!(ta.selections(), initial);
        press(&mut ta, "<C-y>");
        assert_eq!(ta.selections(), edited);
        assert_eq!(ta.text(), expected);
        press(&mut ta, "<esc>");
        assert_eq!(ta.cursor_count(), 1);
    }
}

#[test]
fn vim_block_backward_motion_and_ragged_edit_history() {
    for (keys, expected) in [
        ("I!<esc>", "a!bcd\nx!\n\ny!zqr"),
        ("A!<esc>", "abc!d\nx  !\n   !\nyzq!r"),
        ("$A!<esc>", "abcd!\nx!\n!\nyzqr!"),
        ("cZQ<esc>", "aZQd\nxZQ\n\nyZQr"),
        ("d", "ad\nx\n\nyr"),
        ("r!", "a!!d\nx\n\ny!!r"),
        ("~", "aBCd\nx\n\nyZQr"),
        (">", "a    bcd\nx\n\ny    zqr"),
    ] {
        let mut ta = area("abcd\nx\n\nyzqr", BuiltinCanvasKeybindingPreset::Vim);
        press(&mut ta, &format!("Gll<C-v>ggl{keys}"));
        assert_eq!(ta.text(), expected, "{keys}");
        assert_eq!(ta.cursor_count(), 1);
        press(&mut ta, "u");
        assert_eq!(ta.text(), "abcd\nx\n\nyzqr");
        assert!(!ta.core().can_undo());
        press(&mut ta, "<C-r>");
        assert_eq!(ta.text(), expected);
    }
    let mut ta = area("ab\n\ncd", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "<C-v>Gd");
    assert_eq!(ta.text(), "b\n\nd");

    let mut ta = area("one two\none two", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "<C-v>jwe");
    assert_eq!(heads(&ta.selections()), [(0, 6), (1, 6)]);
    press(&mut ta, "b0");
    assert_eq!(heads(&ta.selections()), [(0, 0), (1, 0)]);

    let mut ta = area("abcd\nx\nyzqr", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "ll<C-v>GA<esc>");
    assert_eq!(ta.text(), "abcd\nx\nyzqr");
    assert!(!ta.core().can_undo());
}

#[test]
fn helix_regex_and_alt_s_keep_unicode_and_empty_interior_rows() {
    let mut ta = area("é\n\n界\nend", BuiltinCanvasKeybindingPreset::Helix);
    seed(ta.core_mut(), &[((0, 0), (2, 1))], 0);
    press(&mut ta, "<A-s>");
    assert_eq!(heads(&ta.selections()), [(0, 0), (1, 0), (2, 0)]);
    let set = ta.selections();
    for keys in ["s<bs>", "S界<esc>", "s(<ret>", "s^<ret>"] {
        press(&mut ta, keys);
        assert!(ta.pending_prompt().is_none());
        assert_eq!(ta.selections(), set, "{keys}");
    }
    press(&mut ta, "K[é界]<ret><A-K>é<ret>");
    assert_eq!(heads(&ta.selections()), [(2, 0)]);
    press(&mut ta, "%s界\\n<ret>");
    assert_eq!(ta.selections().primary().anchor, Position::new(2, 0));
    assert_eq!(ta.selections().primary().head, Position::new(2, 1));
}

#[test]
fn helix_rotates_different_length_and_multiline_selections_in_both_directions() {
    let mut ta = area("a BB\nc中 dd", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "%sa|BB\\nc中|dd<ret><A-)>");
    assert_eq!(ta.text(), "dd a BB\nc中");
    assert_eq!(heads(&ta.selections()), [(0, 1), (0, 3), (1, 1)]);
    press(&mut ta, "<A-(>");
    assert_eq!(ta.text(), "a BB\nc中 dd");
}

#[cfg(feature = "commandline")]
#[test]
fn regex_prompt_owns_commandline_trigger_keys_in_textarea() {
    let mut ta = area("a/b:c:d", BuiltinCanvasKeybindingPreset::Helix);
    ta.use_default_commandline();
    press(&mut ta, "%s/|:<ret>");
    assert!(!ta.commandline().unwrap().state().is_active());
    assert_eq!(heads(&ta.selections()), [(0, 1), (0, 3), (0, 5)]);
    press(&mut ta, "/");
    assert!(ta.commandline().unwrap().state().is_active());
}

#[test]
fn repeat_and_register_insertion_reapply_to_the_target_cursor_count() {
    let mut ta = area("ab\ncd", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "Cyi<C-r><esc>");
    assert_eq!(ta.text(), "aab\nccd");
    ta.core_mut()
        .behavior_state
        .yank_mut()
        .set_text_register(vec!["Z".into()]);
    press(&mut ta, ".");
    assert_eq!(ta.text(), "aaab\ncccd");
    press(&mut ta, ",.");
    assert_eq!(ta.text(), "aaab\ncca\nccd");

    let mut ta = area("ab\ncd", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "yi<C-r><esc>C.");
    assert_eq!(ta.text(), "aaab\ncad");

    let mut ta = area("abcd\nefgh", BuiltinCanvasKeybindingPreset::Vim);
    press(&mut ta, "x");
    seed(ta.core_mut(), &[((0, 0), (0, 0)), ((1, 0), (1, 0))], 1);
    press(&mut ta, ".x<esc>.");
    assert_eq!(ta.text(), "d\nh");
}

#[test]
fn vscode_ctrl_d_and_ctrl_alt_down() {
    let mut ta = area("foo bar\nfoo", BuiltinCanvasKeybindingPreset::Vscode);
    ta.enter_edit_mode();
    press(&mut ta, "<C-d><C-d>");
    assert_eq!(ta.cursor_count(), 2);
    press(&mut ta, "x");
    assert_eq!(ta.text(), "x bar\nx");
    press(&mut ta, "<esc>");
    assert_eq!(ta.cursor_count(), 1);

    let mut ta = area("ab\ncd\nef", BuiltinCanvasKeybindingPreset::Vscode);
    ta.enter_edit_mode();
    press(&mut ta, "<C-A-down><C-A-down>-");
    assert_eq!(ta.text(), "-ab\n-cd\n-ef");
    press(&mut ta, "<C-A-up>");
    assert_eq!(ta.cursor_count(), 3);
}

#[test]
fn vscode_ctrl_d_wraps_around_to_earlier_occurrences() {
    let mut ta = area("ab ab ab", BuiltinCanvasKeybindingPreset::Vscode);
    ta.enter_edit_mode();
    ta.set_cursor_position(4);
    press(&mut ta, "<C-d><C-d><C-d><C-d>");
    assert_eq!(ta.cursor_count(), 3);
    press(&mut ta, "<bs>");
    assert_eq!(ta.text(), "  ");
}

#[test]
fn set_text_drops_secondary_cursors() {
    let mut ta = area("a\nb", BuiltinCanvasKeybindingPreset::Helix);
    press(&mut ta, "C");
    assert_eq!(ta.cursor_count(), 2);
    ta.set_text("z");
    assert_eq!(ta.cursor_count(), 1);
}

fn press_with(area: &mut TextAreaState<TextAreaProvider>, code: KeyCode, modifiers: KeyModifiers) {
    let event = crossterm::event::KeyEvent::new(code.to_crossterm(), modifiers.to_crossterm());
    area.handle_key_event(event);
}

fn cursors<D: DataProvider>(
    core: &mut crate::editor::EditorCore<D>,
    positions: &[(usize, usize)],
    primary: usize,
) {
    core.install_ranges(
        positions
            .iter()
            .map(|&pos| SelectionRange::cursor(pos.into()))
            .collect(),
        primary,
    );
}

const SHARED_ROW: &str = "foo foo\nkeep\nalso keep";

#[test]
fn vscode_delete_line_runs_once_for_two_selections_on_one_row() {
    let mut ta = area(SHARED_ROW, BuiltinCanvasKeybindingPreset::Vscode);
    ta.enter_edit_mode();
    press(&mut ta, "<C-d><C-d>");
    assert_eq!(ta.cursor_count(), 2);
    press(&mut ta, "<C-K>");
    assert_eq!(ta.text(), "keep\nalso keep");
    assert_eq!(ta.cursor_count(), 1);
    press(&mut ta, "<C-z>");
    assert_eq!(ta.text(), SHARED_ROW);
    assert_eq!(ta.cursor_count(), 2);
    assert!(!ta.core().can_undo());
}

#[test]
fn vscode_cut_line_cuts_a_shared_row_once() {
    let mut ta = area(SHARED_ROW, BuiltinCanvasKeybindingPreset::Vscode);
    ta.enter_edit_mode();
    cursors(ta.core_mut(), &[(0, 1), (0, 5)], 1);
    press(&mut ta, "<C-x>");
    assert_eq!(ta.text(), "keep\nalso keep");
    assert_eq!(ta.cursor_count(), 1);
    assert_eq!(ta.core().behavior_state.yank().entries().len(), 1);
    press(&mut ta, "<C-z>");
    assert_eq!(ta.text(), SHARED_ROW);
}

#[test]
fn vscode_move_and_duplicate_line_carry_every_cursor_on_the_row() {
    for (modifiers, expected) in [
        (KeyModifiers::ALT, "keep\nfoo foo\nalso keep"),
        (
            KeyModifiers::ALT | KeyModifiers::SHIFT,
            "foo foo\nfoo foo\nkeep\nalso keep",
        ),
    ] {
        let mut ta = area(SHARED_ROW, BuiltinCanvasKeybindingPreset::Vscode);
        ta.enter_edit_mode();
        cursors(ta.core_mut(), &[(0, 1), (0, 5)], 0);
        press_with(&mut ta, KeyCode::Down, modifiers);
        assert_eq!(ta.text(), expected);
        assert_eq!(heads(&ta.selections()), [(1, 1), (1, 5)]);
        press(&mut ta, "<C-z>");
        assert_eq!(ta.text(), SHARED_ROW);
        assert_eq!(heads(&ta.selections()), [(0, 1), (0, 5)]);
    }
}

#[test]
fn vim_dd_deletes_a_shared_row_once_and_counts_stop_at_rows_already_deleted() {
    let mut ta = area(SHARED_ROW, BuiltinCanvasKeybindingPreset::Vim);
    cursors(ta.core_mut(), &[(0, 1), (0, 5)], 0);
    press(&mut ta, "dd");
    assert_eq!(ta.text(), "keep\nalso keep");
    press(&mut ta, "u");
    assert_eq!(ta.text(), SHARED_ROW);
    assert!(!ta.core().can_undo());

    // Overlapping `2dd` spans delete their union, never a row below it.
    let mut ta = area("a\nb\nc\nd", BuiltinCanvasKeybindingPreset::Vim);
    cursors(ta.core_mut(), &[(0, 0), (1, 0)], 0);
    press(&mut ta, "2dd");
    assert_eq!(ta.text(), "d");
    press(&mut ta, "u");
    assert_eq!(ta.text(), "a\nb\nc\nd");

    let mut ta = area(SHARED_ROW, BuiltinCanvasKeybindingPreset::Vim);
    cursors(ta.core_mut(), &[(0, 1), (0, 5)], 0);
    press(&mut ta, "yy");
    assert_eq!(ta.core().behavior_state.yank().entries().len(), 1);
}

#[test]
fn helix_surround_delete_maps_a_cursor_between_the_deleted_pair() {
    let mut ta = area("((abc)def)", BuiltinCanvasKeybindingPreset::Helix);
    seed(ta.core_mut(), &[((0, 5), (0, 5)), ((0, 6), (0, 6))], 0);
    press(&mut ta, "md(");
    assert_eq!(ta.text(), "abcdef");
    press(&mut ta, "u");
    assert_eq!(ta.text(), "((abc)def)");
    assert!(!ta.core().can_undo());
}

#[test]
fn helix_surround_add_and_replace_with_cursors_on_one_row() {
    for (text, seeds, keys, expected, expected_heads) in [
        ("ab cd", [(0, 0), (0, 3)], "ms(", "(a)b (c)d", [(0, 1), (0, 6)]),
        ("ab", [(0, 0), (0, 1)], "ms(", "(a)(b)", [(0, 1), (0, 4)]),
        ("(a) (b)", [(0, 1), (0, 5)], "mr([", "[a] [b]", [(0, 1), (0, 5)]),
        ("(a)(b)", [(0, 1), (0, 4)], "mr([", "[a][b]", [(0, 1), (0, 4)]),
        ("((ab))", [(0, 2), (0, 3)], "mr([", "[[ab]]", [(0, 2), (0, 3)]),
    ] {
        let mut ta = area(text, BuiltinCanvasKeybindingPreset::Helix);
        seed(
            ta.core_mut(),
            &[(seeds[0], seeds[0]), (seeds[1], seeds[1])],
            0,
        );
        press(&mut ta, keys);
        assert_eq!(ta.text(), expected, "{text} {keys}");
        assert_eq!(heads(&ta.selections()), expected_heads, "{text} {keys}");
        press(&mut ta, "u");
        assert_eq!(ta.text(), text);
    }
}
