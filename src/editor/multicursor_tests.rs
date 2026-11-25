// src/editor/multicursor_tests.rs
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

fn seed<D: DataProvider>(
    core: &mut crate::editor::EditorCore<D>,
    ranges: &[((usize, usize), (usize, usize))],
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
// Text area
// ---------------------------------------------------------------------------

#[cfg(feature = "textarea")]
mod textarea {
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
}

// ---------------------------------------------------------------------------
// Text input
// ---------------------------------------------------------------------------

#[cfg(feature = "textinput")]
mod textinput {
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
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

#[cfg(feature = "gui")]
mod rendering {
    use super::*;
    use crate::canvas::theme::{CanvasTheme, DefaultCanvasTheme};
    use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Color};

    fn cyan_cells(buffer: &Buffer, row: u16) -> Vec<(u16, String)> {
        (0..buffer.area.width)
            .filter(|x| buffer[(*x, row)].bg == Color::Cyan)
            .map(|x| (x, buffer[(x, row)].symbol().to_string()))
            .collect()
    }

    fn x_of(buffer: &Buffer, row: u16, symbol: &str) -> u16 {
        (0..buffer.area.width)
            .find(|x| buffer[(*x, row)].symbol() == symbol)
            .unwrap_or_else(|| panic!("{symbol} not on row {row}"))
    }

    fn draw_form<D: DataProvider>(form: &TextFormState<D>) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(30, 4)).unwrap();
        terminal
            .draw(|frame| {
                crate::form::render::render_canvas(frame, frame.area(), form, &DefaultCanvasTheme);
            })
            .unwrap();
        terminal.backend().buffer().clone()
    }

    #[test]
    fn theme_has_distinct_secondary_styles() {
        let theme = DefaultCanvasTheme;
        assert_eq!(theme.secondary_cursor().bg, Some(Color::Cyan));
        assert_ne!(theme.secondary_selection(), theme.selection());
    }

    #[test]
    fn form_paints_secondary_cursor_on_its_field() {
        let mut form = form(&["abc", "def"], BuiltinCanvasKeybindingPreset::Helix);
        press_form(&mut form, "lC");
        let buffer = draw_form(&form);
        let a = x_of(&buffer, 0, "a");
        assert_eq!(cyan_cells(&buffer, 0), [(a + 1, "b".to_string())]);
        // The primary (field 1) keeps the canvas cursor, not the secondary style.
        assert!(cyan_cells(&buffer, 1).is_empty());

        // In insert mode a secondary cursor past the end is a blank cell.
        press_form(&mut form, "A");
        let buffer = draw_form(&form);
        assert_eq!(cyan_cells(&buffer, 0), [(a + 3, " ".to_string())]);
    }

    #[test]
    fn form_paints_secondary_selections() {
        let mut form = form(&["foo bar foo"], BuiltinCanvasKeybindingPreset::Helix);
        press_form(&mut form, "%sfoo<ret>");
        let buffer = draw_form(&form);
        // The label ("field") also has an "f"; locate the input by its "r".
        let f = x_of(&buffer, 0, "r") - 6;
        let blue: Vec<u16> = (0..buffer.area.width)
            .filter(|x| buffer[(*x, 0)].bg == Color::Blue && buffer[(*x, 0)].fg == Color::White)
            .collect();
        // The secondary ("foo" at 8..11) is selected up to its head, which
        // gets the secondary cursor style.
        assert_eq!(blue, [f + 8, f + 9]);
        assert_eq!(cyan_cells(&buffer, 0), [(f + 10, "o".to_string())]);
    }

    #[test]
    fn form_scrolled_secondary_cells_align_with_wide_glyphs_and_indicators() {
        use crate::form::render::{CanvasDisplayOptions, render_canvas_with_options};
        let mut form = form(&["a界bcdef"], BuiltinCanvasKeybindingPreset::Helix);
        seed(
            &mut form.core,
            &[((0, 1), (0, 1)), ((0, 2), (0, 2)), ((0, 3), (0, 4))],
            1,
        );
        let mut terminal = Terminal::new(TestBackend::new(30, 2)).unwrap();
        let mut input = None;
        terminal
            .draw(|frame| {
                input = render_canvas_with_options(
                    frame,
                    frame.area(),
                    form.core(),
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_input_width: Some(7),
                        ..Default::default()
                    },
                );
            })
            .unwrap();
        let input = input.unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(
            cyan_cells(buffer, 0),
            [(input.x + 1, "界".into()), (input.x + 5, "d".into())]
        );
        assert_eq!(buffer[(input.x + 4, 0)].bg, Color::Blue);
        assert_eq!(buffer[(input.x + 6, 0)].symbol(), "$");
    }

    #[cfg(feature = "validation")]
    #[test]
    fn form_secondary_cursor_respects_display_masks() {
        let mut form = form(&["1234", "5678"], BuiltinCanvasKeybindingPreset::Helix);
        form.set_field_validation(
            0,
            crate::validation::ValidationConfigBuilder::new()
                .with_display_mask(crate::DisplayMask::new("(##)-##", '#'))
                .build(),
        );
        press_form(&mut form, "lllC");
        assert_eq!(heads(&form.selections()), [(0, 3), (1, 3)]);
        let buffer = draw_form(&form);
        let open = x_of(&buffer, 0, "(");
        // Raw col 3 ('4') is display col 6 in "(12)-34".
        assert_eq!(cyan_cells(&buffer, 0), [(open + 6, "4".to_string())]);
        press_form(&mut form, "A");
        let buffer = draw_form(&form);
        assert_eq!(cyan_cells(&buffer, 0), [(open + 7, " ".to_string())]);
    }

    #[cfg(feature = "field-wrap")]
    #[test]
    fn form_wrap_reserves_a_row_for_secondary_eol_after_wide_text() {
        use crate::form::render::{CanvasDisplayOptions, render_canvas_with_options};
        let mut form = form(&["界ab", "next"], BuiltinCanvasKeybindingPreset::Helix);
        press_form(&mut form, "%s界|b<ret>a");
        let mut terminal = Terminal::new(TestBackend::new(30, 5)).unwrap();
        let mut input = None;
        terminal
            .draw(|frame| {
                input = render_canvas_with_options(
                    frame,
                    frame.area(),
                    form.core(),
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        wrap_active_field: true,
                        max_input_width: Some(4),
                        ..Default::default()
                    },
                );
            })
            .unwrap();
        let input = input.unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(input.height, 2);
        assert_eq!(buffer[(input.x, input.y)].symbol(), "界");
        assert_eq!(
            cyan_cells(buffer, input.y + 1),
            [(input.x + 2, " ".to_string())]
        );
        assert_eq!(buffer[(input.x, input.y + 2)].symbol(), "n");
    }

    #[test]
    fn narrow_and_empty_prompt_rectangles_keep_the_cursor_inside_the_buffer() {
        use crate::editor::{PendingPrompt, PromptKind};
        use ratatui::{layout::Rect, style::Style};
        let prompt = PendingPrompt {
            kind: PromptKind::SelectRegex,
            input: "abc界é".into(),
        };
        let mut buffer = Buffer::empty(Rect::new(4, 5, 4, 2));
        let cursor = Style::default().bg(Color::Green);
        for area in [
            Rect::new(4, 5, 0, 2),
            Rect::new(4, 5, 4, 0),
            Rect::new(0, 0, 1, 1),
        ] {
            crate::gui_utils::render_prompt(&prompt, area, &mut buffer, cursor);
            assert!(buffer.content().iter().all(|cell| cell.bg != Color::Green));
        }
        crate::gui_utils::render_prompt(&prompt, Rect::new(4, 5, 4, 2), &mut buffer, cursor);
        assert_eq!(buffer[(4, 6)].symbol(), "界");
        assert_eq!(buffer[(6, 6)].symbol(), "é");
        assert_eq!(buffer[(7, 6)].bg, Color::Green);
        crate::gui_utils::render_prompt(&prompt, Rect::new(4, 5, 1, 1), &mut buffer, cursor);
        assert_eq!(buffer[(4, 5)].bg, Color::Green);
    }

    #[test]
    fn renderers_accept_zero_width_and_height_with_secondary_cursors_and_prompt() {
        use ratatui::layout::Rect;
        #[cfg(any(feature = "textarea", feature = "textinput"))]
        use ratatui::widgets::StatefulWidget;

        let mut form = form(&["界x", "界y"], BuiltinCanvasKeybindingPreset::Helix);
        press_form(&mut form, "Cs界");
        let mut terminal = Terminal::new(TestBackend::new(8, 3)).unwrap();
        for rect in [
            Rect::new(0, 0, 0, 2),
            Rect::new(0, 0, 3, 0),
            Rect::new(0, 0, 1, 1),
        ] {
            terminal
                .draw(|frame| {
                    crate::form::render::render_canvas(
                        frame,
                        rect,
                        form.core(),
                        &DefaultCanvasTheme,
                    );
                })
                .unwrap();

            #[cfg(feature = "textarea")]
            {
                use crate::textarea::{TextArea, TextAreaProvider, TextAreaState};
                let mut ta = TextAreaState::<TextAreaProvider>::from_text("界x\n界y");
                ta.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
                seed(ta.core_mut(), &[((0, 0), (0, 0)), ((1, 0), (1, 0))], 1);
                let mut buffer = Buffer::empty(rect);
                TextArea::default().render(rect, &mut buffer, &mut ta);
            }
            #[cfg(feature = "textinput")]
            {
                use crate::textinput::{TextInput, TextInputProvider, TextInputState};
                let mut input = TextInputState::<TextInputProvider>::from_text("界界");
                input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
                seed(
                    &mut input.form.core,
                    &[((0, 0), (0, 0)), ((0, 1), (0, 1))],
                    1,
                );
                let mut buffer = Buffer::empty(rect);
                TextInput::default().render(rect, &mut buffer, &mut input);
            }
            #[cfg(feature = "syntect")]
            {
                use crate::textarea::highlight::{TextAreaSyntax, TextAreaSyntaxState};
                let mut syntax = TextAreaSyntaxState::from_text("界x\n界y");
                syntax.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
                seed(syntax.core_mut(), &[((0, 0), (0, 0)), ((1, 0), (1, 0))], 1);
                let mut buffer = Buffer::empty(rect);
                TextAreaSyntax::default().render(rect, &mut buffer, &mut syntax);
            }
        }
    }

    #[cfg(feature = "textarea")]
    #[test]
    fn textarea_paints_secondary_cursors_and_selections() {
        use crate::textarea::{TextArea, TextAreaProvider, TextAreaState};
        use ratatui::widgets::StatefulWidget;

        let mut ta = TextAreaState::<TextAreaProvider>::from_text("abc\nabc\nabc");
        ta.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        for stroke in strokes("CCvl") {
            ta.handle_key_event(crossterm::event::KeyEvent::new(
                stroke.code.to_crossterm(),
                stroke.modifiers.to_crossterm(),
            ));
        }
        let mut widget = TextArea::default();
        widget.block = None;
        let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 10, 3));
        widget.render(buffer.area, &mut buffer, &mut ta);
        for row in 0..2 {
            assert_eq!(buffer[(0, row)].bg, Color::Blue, "row {row}");
            assert_eq!(
                cyan_cells(&buffer, row),
                [(1, "b".to_string())],
                "row {row}"
            );
        }
        // The primary (last row) is drawn with the primary selection style.
        assert!(cyan_cells(&buffer, 2).is_empty());

        // Insert mode at line end: the secondary cursors are blank cells.
        for stroke in strokes("<esc>A") {
            ta.handle_key_event(crossterm::event::KeyEvent::new(
                stroke.code.to_crossterm(),
                stroke.modifiers.to_crossterm(),
            ));
        }
        let mut widget = TextArea::default();
        widget.block = None;
        let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 10, 3));
        widget.render(buffer.area, &mut buffer, &mut ta);
        assert_eq!(cyan_cells(&buffer, 0), [(3, " ".to_string())]);
    }

    #[cfg(feature = "textarea")]
    #[test]
    fn textarea_shows_the_inline_prompt() {
        use crate::textarea::{TextArea, TextAreaProvider, TextAreaState};
        use ratatui::widgets::StatefulWidget;

        let mut ta = TextAreaState::<TextAreaProvider>::from_text("abc\ndef");
        ta.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        for stroke in strokes("%sb") {
            ta.handle_key_event(crossterm::event::KeyEvent::new(
                stroke.code.to_crossterm(),
                stroke.modifiers.to_crossterm(),
            ));
        }
        let mut widget = TextArea::default();
        widget.block = None;
        let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 12, 3));
        widget.render(buffer.area, &mut buffer, &mut ta);
        let row: String = (0..12)
            .map(|x| buffer[(x, 2)].symbol().to_string())
            .collect();
        assert!(row.starts_with("select: b"), "{row:?}");
        assert_eq!(ta.cursor(buffer.area, None), (9, 2));
    }

    #[cfg(feature = "textarea")]
    #[test]
    fn textarea_secondary_cells_match_wide_clipping_and_wrapped_eol_with_or_without_gutter() {
        use crate::textarea::{TextArea, TextAreaProvider, TextAreaState};
        use ratatui::{layout::Rect, widgets::StatefulWidget};
        for gutter in [false, true] {
            let gutter_width = if gutter { 2 } else { 0 };
            let mut ta = TextAreaState::<TextAreaProvider>::from_text("a界bcdef");
            ta.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            ta.use_overflow_indicator('$');
            if gutter {
                ta.show_absolute_line_numbers();
            }
            seed(
                ta.core_mut(),
                &[((0, 1), (0, 1)), ((0, 2), (0, 2)), ((0, 3), (0, 4))],
                1,
            );
            let mut widget = TextArea::default();
            widget.block = None;
            let mut buffer = Buffer::empty(Rect::new(0, 0, 7 + gutter_width, 1));
            widget.render(buffer.area, &mut buffer, &mut ta);
            assert_eq!(
                cyan_cells(&buffer, 0),
                [
                    (gutter_width + 1, "界".into()),
                    (gutter_width + 5, "d".into())
                ]
            );
            assert_eq!(buffer[(gutter_width + 4, 0)].bg, Color::Blue);
            assert_eq!(buffer[(gutter_width + 6, 0)].symbol(), "$");

            ta.set_text("界ab\nnext");
            ta.use_wrap();
            ta.enter_edit_mode();
            seed(ta.core_mut(), &[((0, 3), (0, 3)), ((1, 0), (1, 0))], 1);
            let mut widget = TextArea::default();
            widget.block = None;
            let mut buffer = Buffer::empty(Rect::new(0, 0, 4 + gutter_width, 3));
            widget.render(buffer.area, &mut buffer, &mut ta);
            assert_eq!(cyan_cells(&buffer, 1), [(gutter_width + 2, " ".into())]);
            assert_eq!(buffer[(gutter_width, 2)].symbol(), "n");
        }
    }

    #[cfg(feature = "syntect")]
    #[test]
    fn syntect_textarea_overlays_secondary_cursors() {
        use crate::textarea::highlight::{TextAreaSyntax, TextAreaSyntaxState};
        use ratatui::widgets::StatefulWidget;

        let mut state = TextAreaSyntaxState::from_text("abc\nabc");
        state.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        for stroke in strokes("lC") {
            state.handle_key_event(crossterm::event::KeyEvent::new(
                stroke.code.to_crossterm(),
                stroke.modifiers.to_crossterm(),
            ));
        }
        let mut widget = TextAreaSyntax::default();
        widget.block = None;
        let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 10, 2));
        widget.render(buffer.area, &mut buffer, &mut state);
        assert_eq!(cyan_cells(&buffer, 0), [(1, "b".to_string())]);
        assert!(cyan_cells(&buffer, 1).is_empty());
    }

    #[cfg(feature = "syntect")]
    #[test]
    fn syntect_preserves_wide_clipping_wrapped_eol_and_narrow_prompt() {
        use crate::textarea::highlight::{TextAreaSyntax, TextAreaSyntaxState};
        use ratatui::{layout::Rect, widgets::StatefulWidget};
        let mut state = TextAreaSyntaxState::from_text("a界bcdef");
        state.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        state.use_overflow_indicator('$');
        state.show_absolute_line_numbers();
        seed(
            state.core_mut(),
            &[((0, 1), (0, 1)), ((0, 2), (0, 2)), ((0, 3), (0, 4))],
            1,
        );
        let mut widget = TextAreaSyntax::default();
        widget.block = None;
        let mut buffer = Buffer::empty(Rect::new(0, 0, 9, 1));
        widget.clone().render(buffer.area, &mut buffer, &mut state);
        assert_eq!(cyan_cells(&buffer, 0), [(3, "界".into()), (7, "d".into())]);
        assert_eq!(buffer[(6, 0)].bg, Color::Blue);

        state.set_text("界ab\nnext");
        state.use_wrap();
        state.enter_edit_mode();
        seed(state.core_mut(), &[((0, 3), (0, 3)), ((1, 0), (1, 0))], 1);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 6, 3));
        widget.clone().render(buffer.area, &mut buffer, &mut state);
        assert_eq!(cyan_cells(&buffer, 1), [(4, " ".into())]);
        assert_eq!(buffer[(2, 2)].symbol(), "n");

        state.exit_edit_mode().unwrap();
        for stroke in strokes("s界a") {
            state.handle_key_event(crossterm::event::KeyEvent::new(
                stroke.code.to_crossterm(),
                stroke.modifiers.to_crossterm(),
            ));
        }
        let mut buffer = Buffer::empty(Rect::new(0, 0, 6, 1));
        widget.render(buffer.area, &mut buffer, &mut state);
        assert_eq!(buffer[(2, 0)].symbol(), "界");
        assert_eq!(buffer[(5, 0)].bg, Color::Green);
    }

    #[cfg(feature = "textinput")]
    #[test]
    fn textinput_paints_secondary_cursors() {
        use crate::textinput::{TextInput, TextInputProvider, TextInputState};
        use ratatui::widgets::StatefulWidget;

        let mut input = TextInputState::<TextInputProvider>::from_text("a-b-c");
        input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        input.set_cursor_position(0);
        for stroke in strokes("%s-<ret>") {
            input.handle_key_stroke(stroke);
        }
        assert_eq!(input.cursor_count(), 2);
        let mut widget = TextInput::default();
        widget.block = None;
        let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 10, 1));
        widget.render(buffer.area, &mut buffer, &mut input);
        let cyan = cyan_cells(&buffer, 0);
        assert_eq!(cyan.len(), 1);
        assert_eq!(cyan[0].1, "-");
    }

    #[cfg(feature = "textinput")]
    #[test]
    fn textinput_secondary_styles_follow_unicode_through_horizontal_scroll() {
        use crate::textinput::{TextInput, TextInputProvider, TextInputState};
        use ratatui::{layout::Rect, widgets::StatefulWidget};
        let mut input = TextInputState::<TextInputProvider>::from_text("a界bcdef");
        input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        seed(
            &mut input.form.core,
            &[((0, 1), (0, 1)), ((0, 2), (0, 2)), ((0, 3), (0, 4))],
            1,
        );
        let mut widget = TextInput::default();
        widget.block = None;
        let mut buffer = Buffer::empty(Rect::new(0, 0, 7, 1));
        widget.clone().render(buffer.area, &mut buffer, &mut input);
        assert_eq!(cyan_cells(&buffer, 0), [(1, "界".into()), (5, "d".into())]);
        assert_eq!(buffer[(4, 0)].bg, Color::Blue);

        seed(
            &mut input.form.core,
            &[((0, 1), (0, 1)), ((0, 6), (0, 6))],
            1,
        );
        let mut buffer = Buffer::empty(Rect::new(0, 0, 8, 1));
        widget.render(buffer.area, &mut buffer, &mut input);
        assert!(input.h_scroll > 0);
        assert_eq!(cyan_cells(&buffer, 0), [(1, "界".into())]);
    }

    #[cfg(all(feature = "textinput", feature = "field-wrap"))]
    #[test]
    fn textinput_secondary_eol_at_exact_wrap_width_uses_the_next_visual_row() {
        use crate::textinput::{TextInput, TextInputProvider, TextInputState};
        use ratatui::{layout::Rect, widgets::StatefulWidget};
        let mut input = TextInputState::<TextInputProvider>::from_text("界ab");
        input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        for stroke in strokes("%s界|b<ret>a") {
            input.handle_key_stroke(stroke);
        }
        let mut widget = TextInput::default().wrap(true);
        widget.block = None;
        let mut buffer = Buffer::empty(Rect::new(0, 0, 4, 2));
        widget.render(buffer.area, &mut buffer, &mut input);
        assert_eq!(buffer[(0, 0)].symbol(), "界");
        assert_eq!(cyan_cells(&buffer, 1), [(2, " ".into())]);
        assert_eq!(input.wrapped_row_count(4), 2);
    }
}
