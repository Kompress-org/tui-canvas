// src/editor/multicursor/tests/mod.rs
//! Behavior tests for multiple cursors and selections across the text area,
//! the text form and the text input.

use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::{Position, SelectionRange, SelectionSet};
use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyCode, KeyModifiers, KeyStroke};
use crate::textform::TextFormState;

/// Parse `keys` into strokes: plain chars, plus `<esc>`, `<ret>`, `<bs>`,
/// `<del>`, `<up>`, `<down>`, `<left>`, `<right>` and modifier forms such as
/// `<A-C>`, `<C-v>`, `<C-A-down>`.
fn strokes(keys: &str) -> Vec<KeyStroke> {
    let mut out = Vec::new();
    let mut chars = keys.chars();
    while let Some(ch) = chars.next() {
        if ch != '<' {
            out.push(KeyStroke {
                code: KeyCode::Char(ch),
                modifiers: KeyModifiers::NONE,
            });
            continue;
        }
        let name: String = chars.by_ref().take_while(|c| *c != '>').collect();
        let mut modifiers = KeyModifiers::NONE;
        let mut rest = name.as_str();
        loop {
            if let Some(tail) = rest.strip_prefix("C-") {
                modifiers |= KeyModifiers::CONTROL;
                rest = tail;
            } else if let Some(tail) = rest.strip_prefix("A-") {
                modifiers |= KeyModifiers::ALT;
                rest = tail;
            } else {
                break;
            }
        }
        let code = match rest {
            "esc" => KeyCode::Esc,
            "ret" => KeyCode::Enter,
            "bs" => KeyCode::Backspace,
            "del" => KeyCode::Delete,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "tab" => KeyCode::Tab,
            "lt" => KeyCode::Char('<'),
            other => {
                let mut it = other.chars();
                let ch = it.next().expect("key name");
                assert!(it.next().is_none(), "unknown key <{other}>");
                KeyCode::Char(ch)
            }
        };
        out.push(KeyStroke { code, modifiers });
    }
    out
}

fn heads(set: &SelectionSet) -> Vec<(usize, usize)> {
    set.iter().map(|range| range.head.pair()).collect()
}

type SelectionEndpoints = ((usize, usize), (usize, usize));

fn seed<D: DataProvider>(
    core: &mut crate::editor::EditorCore<D>,
    ranges: &[SelectionEndpoints],
    primary: usize,
) {
    core.install_ranges(
        ranges
            .iter()
            .map(|&(anchor, head)| SelectionRange::new(anchor.into(), head.into()))
            .collect(),
        primary,
    );
}

// ---------------------------------------------------------------------------
// Forms
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Fields {
    values: Vec<String>,
    hidden: Vec<usize>,
}

impl Fields {
    fn new(values: &[&str]) -> Self {
        Self {
            values: values.iter().map(|v| v.to_string()).collect(),
            hidden: Vec::new(),
        }
    }
}

impl DataProvider for Fields {
    fn field_count(&self) -> usize {
        self.values.len()
    }

    fn field_name(&self, _index: usize) -> &str {
        "field"
    }

    fn field_value(&self, index: usize) -> &str {
        self.values.get(index).map_or("", String::as_str)
    }

    fn set_field_value(&mut self, index: usize, value: String) {
        if let Some(field) = self.values.get_mut(index) {
            *field = value;
        }
    }

    fn field_visibility(
        &self,
        index: usize,
        _context: crate::FieldVisibilityContext,
    ) -> crate::FieldVisibility {
        if self.hidden.contains(&index) {
            crate::FieldVisibility::Hidden
        } else {
            crate::FieldVisibility::Visible
        }
    }
}

fn form(values: &[&str], preset: BuiltinCanvasKeybindingPreset) -> TextFormState<Fields> {
    let mut form = TextFormState::new(Fields::new(values));
    form.use_keybinding_preset(preset);
    form
}

fn press_form<D: DataProvider>(form: &mut TextFormState<D>, keys: &str) {
    for stroke in strokes(keys) {
        form.handle_key_stroke(stroke);
    }
}

fn form_values(form: &TextFormState<Fields>) -> Vec<&str> {
    form.data_provider()
        .values
        .iter()
        .map(String::as_str)
        .collect()
}

#[test]
fn selection_set_sorts_merges_and_keeps_primary() {
    let ranges = vec![
        SelectionRange::new(Position::new(0, 4), Position::new(0, 6)),
        SelectionRange::new(Position::new(0, 0), Position::new(0, 2)),
        SelectionRange::new(Position::new(0, 2), Position::new(0, 3)),
    ];
    let set = SelectionSet::from_ranges(ranges, 2).unwrap();
    assert_eq!(set.len(), 2);
    assert_eq!(set.ranges()[0].start(), Position::new(0, 0));
    assert_eq!(set.ranges()[0].end(), Position::new(0, 3));
    assert_eq!(set.primary_index(), 0);
    assert!(SelectionSet::from_ranges(Vec::new(), 0).is_none());
}

#[test]
fn single_cursor_state_reports_one_cursor() {
    let form = form(&["abc"], BuiltinCanvasKeybindingPreset::Helix);
    assert_eq!(form.cursor_count(), 1);
    assert!(!form.has_multiple_cursors());
    assert_eq!(form.status().cursor_count, 1);
}

#[test]
fn helix_form_copy_selection_skips_hidden_fields_and_edits_each_field() {
    let mut form = TextFormState::new(Fields {
        values: vec!["abc".into(), "hidden".into(), "def".into(), "ghi".into()],
        hidden: vec![1],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    press_form(&mut form, "lC");
    let set = form.selections();
    assert_eq!(heads(&set), [(0, 1), (2, 1)]);
    assert_eq!(set.primary_index(), 1);
    assert_eq!(form.status().cursor_count, 2);
    assert_eq!(form.current_field(), 2);

    press_form(&mut form, "iX<esc>");
    assert_eq!(form_values(&form), ["aXbc", "hidden", "dXef", "ghi"]);
    assert_eq!(form.cursor_count(), 2);

    // The whole multi-cursor insert is one undo step.
    press_form(&mut form, "u");
    assert_eq!(form_values(&form), ["abc", "hidden", "def", "ghi"]);
    assert_eq!(form.cursor_count(), 2);
}

#[test]
fn helix_form_multi_cursor_enter_is_a_no_op_and_text_has_no_newlines() {
    let mut form = form(&["ab", "cd"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "Ci<ret>x<esc>");
    assert_eq!(form_values(&form), ["xab", "xcd"]);
}

#[test]
fn helix_form_yank_and_paste_per_cursor() {
    let mut form = form(&["ab", "cd"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "Cyp");
    assert_eq!(form_values(&form), ["aab", "ccd"]);

    press_form(&mut form, ",");
    assert_eq!(form.cursor_count(), 1);
    press_form(&mut form, "u");
    assert_eq!(form_values(&form), ["ab", "cd"]);
}

#[test]
fn helix_form_keep_remove_and_rotate_primary() {
    let mut form = form(&["a", "b", "c"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "CC");
    assert_eq!(form.cursor_count(), 3);
    assert_eq!(form.selections().primary_index(), 2);

    press_form(&mut form, "(");
    assert_eq!(form.selections().primary_index(), 1);
    assert_eq!(form.current_field(), 1);
    press_form(&mut form, ")");
    assert_eq!(form.selections().primary_index(), 2);

    press_form(&mut form, "<A-,>");
    assert_eq!(form.cursor_count(), 2);

    press_form(&mut form, ",");
    assert_eq!(form.cursor_count(), 1);
}

#[test]
fn helix_form_regex_prompt_selects_and_edits_matches() {
    let mut form = form(&["foo bar foo"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "%s");
    assert_eq!(
        form.pending_prompt().map(|p| p.kind.label()),
        Some("select:")
    );
    press_form(&mut form, "foo");
    assert_eq!(form.pending_prompt().unwrap().input, "foo");
    press_form(&mut form, "<ret>");
    assert!(form.pending_prompt().is_none());
    assert_eq!(form.cursor_count(), 2);

    press_form(&mut form, "cX<esc>");
    assert_eq!(form_values(&form), ["X bar X"]);
}

#[test]
fn helix_prompt_escape_and_invalid_patterns_change_nothing() {
    let mut form = form(&["abc"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "%sa<esc>");
    assert!(form.pending_prompt().is_none());
    assert_eq!(form.cursor_count(), 1);

    press_form(&mut form, "%s(<ret>");
    assert_eq!(form.cursor_count(), 1);
    press_form(&mut form, "%sz<ret>");
    assert_eq!(form.cursor_count(), 1);
    assert_eq!(form_values(&form), ["abc"]);
}

#[test]
fn helix_form_split_keep_and_remove() {
    let mut form = form(&["a,bb,c"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "%S,<ret>");
    assert_eq!(form.cursor_count(), 3);

    press_form(&mut form, "Kb<ret>");
    assert_eq!(form.cursor_count(), 1);
    assert_eq!(form.cursor_position(), 3);

    press_form(&mut form, "%S,<ret><A-K>b<ret>");
    assert_eq!(form.cursor_count(), 2);
    press_form(&mut form, "d");
    assert_eq!(form_values(&form), [",bb,"]);
}

#[test]
fn helix_form_rotate_contents() {
    let mut form = form(&["a b"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "%s\\w<ret><A-)>");
    assert_eq!(form_values(&form), ["b a"]);
    press_form(&mut form, "<A-(>");
    assert_eq!(form_values(&form), ["a b"]);
}

#[test]
fn helix_dot_repeats_an_insert_at_every_cursor() {
    let mut form = form(&["ab", "cd"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "CiX<esc>.");
    assert_eq!(form_values(&form), ["XXab", "XXcd"]);
}

#[test]
fn vim_form_delete_to_end_on_empty_field_preserves_dot_repeat() {
    let mut form = form(&["abc", "", "def"], BuiltinCanvasKeybindingPreset::Vim);
    press_form(&mut form, "xj");
    assert_eq!(form.current_field(), 1);
    assert_eq!(form_values(&form), ["bc", "", "def"]);

    press_form(&mut form, "Dj.");
    assert_eq!(form_values(&form), ["bc", "", "ef"]);
}

#[cfg(feature = "computed")]
#[test]
fn copy_selection_skips_computed_fields() {
    struct SecondIsComputed;
    impl crate::computed::ComputedProvider for SecondIsComputed {
        fn handles_field(&self, field_index: usize) -> bool {
            field_index == 1
        }
        fn field_dependencies(&self, _field_index: usize) -> Vec<usize> {
            vec![0]
        }
        fn compute_field(&mut self, _context: crate::computed::ComputedContext) -> String {
            String::new()
        }
    }

    let mut copied = form(&["abc", "def", "ghi"], BuiltinCanvasKeybindingPreset::Helix);
    copied.register_computed_provider(&SecondIsComputed);
    press_form(&mut copied, "C");
    assert_eq!(heads(&copied.selections()), [(0, 0), (2, 0)]);
    press_form(&mut copied, "%");
    press_form(&mut copied, "<A-s>");
    // Splitting on newlines never lands on the computed field.
    assert!(copied.selections().iter().all(|range| range.head.row != 1));

    let mut form = form(
        &["x!", "read!", "hidden!", "long !", "tail!"],
        BuiltinCanvasKeybindingPreset::Helix,
    );
    form.register_computed_provider(&SecondIsComputed);
    form.core.data_provider_mut().hidden.push(2);
    seed(
        &mut form.core,
        &[((0, 1), (0, 1)), ((1, 4), (1, 4)), ((3, 5), (3, 5))],
        1,
    );
    press_form(&mut form, "&");
    assert_eq!(
        form_values(&form),
        ["x    !", "read!", "hidden!", "long !", "tail!"]
    );
    seed(
        &mut form.core,
        &[((0, 0), (0, 0)), ((1, 0), (1, 3)), ((3, 0), (3, 3))],
        1,
    );
    press_form(&mut form, "<A-)><A-(>");
    assert_eq!(
        form_values(&form),
        ["x    !", "read!", "hidden!", "long !", "tail!"]
    );
    seed(&mut form.core, &[((0, 0), (3, 5))], 0);
    press_form(&mut form, "s!<ret>");
    assert_eq!(heads(&form.selections()), [(0, 5), (3, 5)]);
    seed(&mut form.core, &[((0, 0), (3, 5))], 0);
    press_form(&mut form, "<A-s>");
    assert_eq!(heads(&form.selections()), [(0, 5), (3, 5)]);

    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Vim);
    press_form(&mut form, "gg<C-v>Gd");
    assert_eq!(
        form_values(&form),
        ["    !", "read!", "hidden!", "ong !", "ail!"]
    );
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Vscode);
    form.enter_edit_mode();
    seed(&mut form.core, &[((0, 4), (0, 5)), ((3, 4), (3, 5))], 0);
    press_form(&mut form, "<C-d>");
    assert_eq!(heads(&form.selections()), [(0, 5), (3, 5), (4, 4)]);
}

#[test]
fn vim_form_block_insert_and_escape_collapses() {
    let mut form = form(&["abc", "def", "ghi"], BuiltinCanvasKeybindingPreset::Vim);
    press_form(&mut form, "l<C-v>jj");
    assert!(form.is_block_selection());
    assert_eq!(form.cursor_count(), 3);

    press_form(&mut form, "IX<esc>");
    assert_eq!(form_values(&form), ["aXbc", "dXef", "gXhi"]);
    assert_eq!(form.mode(), AppMode::Nor);
    assert_eq!(form.cursor_count(), 1);
    assert_eq!(form.current_field(), 0);
}

#[test]
fn vscode_form_ctrl_d_selects_occurrences_across_fields() {
    let mut form = form(&["foo bar", "a foo"], BuiltinCanvasKeybindingPreset::Vscode);
    form.enter_edit_mode();
    press_form(&mut form, "<C-d>");
    assert_eq!(form.cursor_count(), 1);
    press_form(&mut form, "<C-d>");
    assert_eq!(form.cursor_count(), 2);
    assert_eq!(form.current_field(), 1);

    press_form(&mut form, "x");
    assert_eq!(form_values(&form), ["x bar", "a x"]);

    press_form(&mut form, "<esc>");
    assert_eq!(form.cursor_count(), 1);
}

#[test]
fn form_aligns_each_selection_column_and_keeps_original_spaces_selected() {
    let mut form = form(
        &["a  b!", "abc !", "a"],
        BuiltinCanvasKeybindingPreset::Helix,
    );
    seed(
        &mut form.core,
        &[
            ((0, 2), (0, 1)),
            ((0, 4), (0, 4)),
            ((1, 3), (1, 3)),
            ((1, 4), (1, 4)),
            ((2, 0), (2, 0)),
        ],
        0,
    );
    let before = form.selections();
    press_form(&mut form, "&");
    assert_eq!(form_values(&form), ["a    b!", "abc   !", "   a"]);
    assert_eq!(
        heads(&form.selections()),
        [(0, 3), (0, 6), (1, 3), (1, 6), (2, 3)]
    );
    assert_eq!(form.selections().primary().anchor, Position::new(0, 4));
    let after = form.selections();
    press_form(&mut form, "u");
    assert_eq!(form.selections(), before);
    press_form(&mut form, "U");
    assert_eq!(form.selections(), after);
}

#[test]
fn form_batch_history_preserves_existing_checkpoints_at_capacity() {
    let mut form = form(&["abc", "def"], BuiltinCanvasKeybindingPreset::Helix);
    form.core.set_history_limit(3);
    press_form(&mut form, "~~~CiXY<esc>");
    assert_eq!(form_values(&form), ["XYAbc", "XYdef"]);
    let edited = form.selections();
    press_form(&mut form, "u");
    assert_eq!(form_values(&form), ["Abc", "def"]);
    assert_eq!(heads(&form.selections()), [(0, 0), (1, 0)]);
    press_form(&mut form, "U");
    assert_eq!(form_values(&form), ["XYAbc", "XYdef"]);
    assert_eq!(form.selections(), edited);
    press_form(&mut form, "uuu");
    assert_eq!(form_values(&form), ["Abc", "def"]);
    assert!(!form.core().can_undo());
}

#[test]
fn form_modeless_unicode_replace_and_delete_restore_the_full_selection() {
    for (keys, expected) in [
        ("X!", ["X! X!", "X!"]),
        ("<bs>", [" ", ""]),
        ("<del>", [" ", ""]),
    ] {
        let mut form = form(&["界é 界é", "界é"], BuiltinCanvasKeybindingPreset::Vscode);
        form.enter_edit_mode();
        form.set_cursor_position(3);
        press_form(&mut form, "<C-d><C-d><C-d><C-d>");
        let initial = form.selections();
        assert_eq!(heads(&initial), [(0, 2), (0, 5), (1, 2)]);
        assert_eq!(initial.primary_index(), 0);
        press_form(&mut form, keys);
        assert_eq!(form_values(&form), expected, "{keys}");
        let edited = form.selections();
        press_form(&mut form, "<C-z>");
        assert_eq!(form_values(&form), ["界é 界é", "界é"]);
        assert_eq!(form.selections(), initial);
        press_form(&mut form, "<C-y>");
        assert_eq!(form.selections(), edited);
        assert_eq!(form_values(&form), expected);
        press_form(&mut form, "<esc>");
        assert_eq!(form.cursor_count(), 1);
    }
}

#[test]
fn modeless_occurrence_search_steps_past_an_overlapping_match() {
    let mut form = form(&["界界界界界"], BuiltinCanvasKeybindingPreset::Vscode);
    form.enter_edit_mode();
    seed(&mut form.core, &[((0, 1), (0, 3))], 0);
    press_form(&mut form, "<C-d>");
    assert_eq!(heads(&form.selections()), [(0, 3), (0, 5)]);
}

#[test]
fn form_counts_copy_both_directions_across_short_and_hidden_fields() {
    let mut form = form(
        &["abc", "", "hidden", "x", "abc", "abc"],
        BuiltinCanvasKeybindingPreset::Helix,
    );
    form.core.data_provider_mut().hidden.push(2);
    press_form(&mut form, "ll2C");
    assert_eq!(heads(&form.selections()), [(0, 2), (4, 2), (5, 2)]);
    press_form(&mut form, ",2<A-C>");
    assert_eq!(heads(&form.selections()), [(0, 2), (4, 2), (5, 2)]);
    press_form(&mut form, ",ggC");
    assert_eq!(heads(&form.selections()), [(0, 0), (1, 0)]);

    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Vscode);
    form.enter_edit_mode();
    form.core
        .place_cursor(4, crate::editor::navigation::CursorColumnPlacement::Start);
    press_form(&mut form, "<C-A-up><C-A-down>");
    assert_eq!(heads(&form.selections()), [(3, 0), (4, 0), (5, 0)]);
    press_form(&mut form, "<esc>");
    assert_eq!(form.cursor_count(), 1);
}

#[test]
fn form_regex_zero_width_split_and_prompt_cancellation_across_fields() {
    let mut form = form(&["界a界", "é界"], BuiltinCanvasKeybindingPreset::Helix);
    seed(&mut form.core, &[((0, 0), (1, 1))], 0);
    press_form(&mut form, "s^<ret>");
    assert_eq!(form.cursor_count(), 1);
    press_form(&mut form, "S\\b|^<ret>");
    assert_eq!(heads(&form.selections()), [(0, 2), (1, 1)]);
    let set = form.selections();
    for keys in ["s<bs>", "S界<esc>", "K(<ret>", "<A-K>界<ret>"] {
        press_form(&mut form, keys);
        assert!(form.pending_prompt().is_none());
        assert_eq!(form.selections(), set, "{keys}");
    }
    press_form(&mut form, "s界<ret>");
    assert_eq!(heads(&form.selections()), [(0, 0), (0, 2), (1, 1)]);
}

#[test]
fn vim_form_block_ragged_insert_append_change_shift_and_history() {
    for (keys, expected) in [
        ("I!<esc>", ["a!bcd", "x!", "", "y!zqr"]),
        ("A!<esc>", ["ab!cd", "x !", "  !", "yz!qr"]),
        ("$A!<esc>", ["abcd!", "x!", "!", "yzqr!"]),
        ("cZQ<esc>", ["aZQcd", "xZQ", "", "yZQqr"]),
        ("x", ["acd", "x", "", "yqr"]),
        (">", ["a    bcd", "x", "", "y    zqr"]),
    ] {
        let mut form = form(
            &["abcd", "x", "", "yzqr"],
            BuiltinCanvasKeybindingPreset::Vim,
        );
        press_form(&mut form, &format!("l<C-v>Gllh{keys}"));
        assert_eq!(form_values(&form), expected, "{keys}");
        assert_eq!(form.mode(), AppMode::Nor);
        assert_eq!(form.cursor_count(), 1);
        press_form(&mut form, "u");
        assert_eq!(form_values(&form), ["abcd", "x", "", "yzqr"], "{keys}");
        assert!(!form.core().can_undo());
        press_form(&mut form, "<C-r>");
        assert_eq!(form_values(&form), expected, "{keys}");
    }

    let mut form = form(&["ab    cd", "ab  ef"], BuiltinCanvasKeybindingPreset::Vim);
    press_form(&mut form, "ll<C-v>j<lt>");
    assert_eq!(form_values(&form), ["abcd", "abef"]);
}

#[test]
fn vim_form_block_shift_handles_saturated_count() {
    let mut form = form(&["  a", "     b"], BuiltinCanvasKeybindingPreset::Vim);
    press_form(&mut form, "<C-v>j9999999999999999999999<lt>");
    assert_eq!(form_values(&form), ["a", "b"]);

    press_form(&mut form, "<C-v>j9999999999999999999999>");
    let indent = " ".repeat(1024);
    assert_eq!(
        form_values(&form),
        [format!("{indent}a"), format!("{indent}b")]
    );
    assert_eq!(form.mode(), AppMode::Nor);
}

#[test]
fn vim_form_block_word_motions_replace_case_and_yank_each_row() {
    let mut form = form(&["one two", "one two"], BuiltinCanvasKeybindingPreset::Vim);
    press_form(&mut form, "<C-v>jweb0");
    assert_eq!(heads(&form.selections()), [(0, 0), (1, 0)]);
    press_form(&mut form, "kGlrX");
    assert_eq!(form_values(&form), ["XXe two", "XXe two"]);
    press_form(&mut form, "u");
    assert_eq!(form_values(&form), ["one two", "one two"]);
    form.core.clear_secondary_cursors();
    press_form(&mut form, "gg<C-v>jl~");
    assert_eq!(form_values(&form), ["ONe two", "ONe two"]);
    press_form(&mut form, "gg<C-v>jly");
    assert_eq!(
        form.core.behavior_state.yank().entries(),
        [
            crate::editor::behavior::YankRegister::Text(vec!["ON".into()]),
            crate::editor::behavior::YankRegister::Text(vec!["ON".into()]),
        ]
    );
}

#[test]
fn form_dot_replays_a_vim_normal_edit_with_one_or_multiple_cursors() {
    let mut form = form(&["abcd", "efgh"], BuiltinCanvasKeybindingPreset::Vim);
    press_form(&mut form, "x");
    seed(&mut form.core, &[((0, 0), (0, 0)), ((1, 0), (1, 0))], 1);
    press_form(&mut form, ".");
    assert_eq!(form_values(&form), ["cd", "fgh"]);
    press_form(&mut form, "x<esc>.");
    assert_eq!(form_values(&form), ["d", "h"]);
}

#[test]
fn form_register_insertion_broadcasts_and_replays_recorded_entries() {
    for (keys, expected) in [
        ("Cyi<C-r><esc>", ["aab", "ccd"]),
        ("yCi<C-r><esc>", ["aab", "acd"]),
    ] {
        let mut form = form(&["ab", "cd"], BuiltinCanvasKeybindingPreset::Helix);
        press_form(&mut form, keys);
        assert_eq!(form_values(&form), expected);
    }
    let mut form = form(&["ab", "cd"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "Cyi<C-r><esc>");
    form.core
        .behavior_state
        .yank_mut()
        .set_text_register(vec!["Z".into()]);
    press_form(&mut form, ".");
    assert_eq!(form_values(&form), ["aaab", "cccd"]);
    press_form(&mut form, ",.");
    assert_eq!(form_values(&form), ["aaab", "ccaccd"]);
}

#[test]
fn form_copy_multifield_selection_preserves_endpoints_and_range_direction() {
    let mut form = form(
        &["abcd", "abcd", "hidden", "abcd", "abcd", "", "abcd", "abcd"],
        BuiltinCanvasKeybindingPreset::Helix,
    );
    form.core.data_provider_mut().hidden.push(2);
    seed(&mut form.core, &[((1, 2), (0, 1))], 0);
    press_form(&mut form, "2C");
    assert_eq!(heads(&form.selections()), [(0, 1), (3, 1), (6, 1)]);
    assert_eq!(form.selections().primary().anchor, Position::new(7, 2));
    press_form(&mut form, ",2<A-C>");
    assert_eq!(heads(&form.selections()), [(0, 1), (3, 1), (6, 1)]);
}

// ---------------------------------------------------------------------------

#[cfg(feature = "gui")]
mod rendering;
#[cfg(feature = "textarea")]
mod textarea;
#[cfg(feature = "textinput")]
mod textinput;
