// src/textform/state/tests.rs
#[cfg(feature = "crossterm")]
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[cfg(feature = "crossterm")]
use super::TextFormEventOutcome;
use super::TextFormState;
use crate::DataProvider;

#[derive(Default)]
struct TestProvider {
    fields: [String; 2],
}

impl DataProvider for TestProvider {
    fn field_count(&self) -> usize {
        2
    }

    fn field_name(&self, index: usize) -> &str {
        match index {
            0 => "first",
            1 => "second",
            _ => "",
        }
    }

    fn field_value(&self, index: usize) -> &str {
        self.fields.get(index).map(String::as_str).unwrap_or("")
    }

    fn set_field_value(&mut self, index: usize, value: String) {
        if let Some(field) = self.fields.get_mut(index) {
            *field = value;
        }
    }
}

#[derive(Default)]
struct VecProvider {
    fields: Vec<String>,
}

impl DataProvider for VecProvider {
    fn field_count(&self) -> usize {
        self.fields.len()
    }

    fn field_name(&self, index: usize) -> &str {
        match index {
            0 => "first",
            1 => "second",
            _ => "",
        }
    }

    fn field_value(&self, index: usize) -> &str {
        self.fields.get(index).map(String::as_str).unwrap_or("")
    }

    fn set_field_value(&mut self, index: usize, value: String) {
        if let Some(field) = self.fields.get_mut(index) {
            *field = value;
        }
    }
}

#[derive(Default)]
struct StrictVecProvider {
    fields: Vec<String>,
}

impl DataProvider for StrictVecProvider {
    fn field_count(&self) -> usize {
        self.fields.len()
    }

    fn field_name(&self, index: usize) -> &str {
        match index {
            0 => "first",
            1 => "second",
            _ => "",
        }
    }

    fn field_value(&self, index: usize) -> &str {
        &self.fields[index]
    }

    fn set_field_value(&mut self, index: usize, value: String) {
        self.fields[index] = value;
    }
}

#[cfg(feature = "keybindings")]
#[derive(Clone)]
struct FixedPolicyProvider {
    names: [&'static str; 3],
    fields: [String; 3],
}

#[cfg(feature = "keybindings")]
impl FixedPolicyProvider {
    fn new() -> Self {
        Self {
            names: ["first", "second", "third"],
            fields: ["alpha beta".into(), "gamma delta".into(), "epsilon".into()],
        }
    }

    fn names(&self) -> Vec<String> {
        self.names.iter().map(|name| (*name).to_string()).collect()
    }
}

#[cfg(feature = "keybindings")]
impl DataProvider for FixedPolicyProvider {
    fn field_count(&self) -> usize {
        self.fields.len()
    }

    fn field_name(&self, index: usize) -> &str {
        self.names.get(index).copied().unwrap_or("")
    }

    fn field_value(&self, index: usize) -> &str {
        self.fields.get(index).map(String::as_str).unwrap_or("")
    }

    fn set_field_value(&mut self, index: usize, value: String) {
        if let Some(field) = self.fields.get_mut(index) {
            *field = value;
        }
    }
}

#[cfg(feature = "keybindings")]
fn all_known_key_actions() -> Vec<crate::keybindings::CanvasKeyAction> {
    use crate::keybindings::CanvasKeyAction::*;

    vec![
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        NextField,
        PrevField,
        MoveLineStart,
        MoveLineEnd,
        MoveHalfPageUp,
        MoveHalfPageDown,
        MoveFirstLine,
        MoveLastLine,
        MoveWordNext,
        MoveWordPrev,
        MoveWordEnd,
        MoveWordEndPrev,
        MoveBigWordNext,
        MoveBigWordPrev,
        MoveBigWordEnd,
        MoveBigWordEndPrev,
        DeleteCharBackward,
        DeleteCharForward,
        Undo,
        Redo,
        OpenLineBelow,
        OpenLineAbove,
        EnterEditModeLineStart,
        EnterEditModeLineEnd,
        DeleteLine,
        DeleteToLineEnd,
        ChangeLine,
        ChangeToLineEnd,
        OperatorDelete,
        OperatorChange,
        OperatorYank,
        JoinLineBelow,
        JoinLineBelowSelectSpace,
        ReplaceWithYanked,
        SelectTextObjectInner,
        SelectTextObjectAround,
        RepeatLastEdit,
        GotoCountedLine,
        ShrinkToLineBounds,
        AddNewlineAbove,
        AddNewlineBelow,
        ViewCenter,
        ViewTop,
        ViewBottom,
        ViewScrollDown,
        ViewScrollUp,
        InsertRegister,
        YankLine,
        PasteAfter,
        PasteBefore,
        OpenSuggestions,
        MovePrevious,
        MoveNext,
        Select,
        EnterDecider,
        EnterEditModeBefore,
        EnterEditModeAfter,
        Exit,
        ExitEditMode,
        EnterHighlightMode,
        EnterHighlightModeLinewise,
        ExitHighlightMode,
        DeleteSelection,
        DeleteSelectionNoYank,
        ChangeSelection,
        ChangeSelectionNoYank,
        YankSelection,
        CollapseSelection,
        ExtendLineBelow,
        ExtendToLineBounds,
        SearchNext,
        SearchPrev,
        SelectAll,
        FlipSelections,
        SwitchCase,
        SwitchToLowercase,
        SwitchToUppercase,
        TrimSelections,
        GotoFirstNonWhitespace,
        MovePageUp,
        MovePageDown,
        SearchSelection,
        EnsureSelectionForward,
        MatchBrackets,
        IndentSelection,
        UnindentSelection,
        IncrementNumber,
        DecrementNumber,
        FindNextChar,
        FindPrevChar,
        TillNextChar,
        TillPrevChar,
        ReplaceChar,
        RepeatLastFind,
        RepeatLastFindReverse,
        SurroundAdd,
        SurroundDelete,
        SurroundReplace,
        DeleteWordBackward,
        DeleteToLineStart,
        DeleteWordForward,
        ClearSearch,
        MoveLineUp,
        MoveLineDown,
        DuplicateLineUp,
        DuplicateLineDown,
        CopyLine,
        CutLine,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordPrev,
        SelectWordNext,
        SelectLineStart,
        SelectLineEnd,
        SelectDocStart,
        SelectDocEnd,
    ]
}

#[cfg(feature = "crossterm")]
#[test]
fn enter_moves_between_fields_then_submits() {
    let mut form = TextFormState::new(TestProvider::default());

    let first = form.input(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(first, TextFormEventOutcome::Handled);
    assert_eq!(form.current_field(), 1);

    let second = form.input(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(second, TextFormEventOutcome::Submitted);
    assert_eq!(form.current_field(), 1);
}

#[cfg(feature = "keybindings")]
#[test]
fn every_known_key_action_preserves_textform_fixed_slots() {
    use crate::editor::product::KeybindingProduct;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    for action in all_known_key_actions() {
        let provider = FixedPolicyProvider::new();
        let expected_names = provider.names();
        let mut form = TextFormState::new(provider);
        form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        form.core
            .behavior_state
            .yank_mut()
            .set_text_register(vec!["paste".to_string()]);

        let outcome = form.dispatch_product_key_action(&action, 1);
        assert!(
            !matches!(
                outcome,
                KeyEventOutcome::Consumed(Some(ref msg))
                    if msg.starts_with("Unhandled textform action:")
            ),
            "action is classified as product-handled but not implemented: {}",
            action.as_str()
        );

        assert_eq!(
            form.data_provider().field_count(),
            3,
            "action changed field count: {}",
            action.as_str()
        );
        assert_eq!(
            form.fixed_field_count(),
            3,
            "action changed fixed count: {}",
            action.as_str()
        );
        let names: Vec<String> = (0..form.data_provider().field_count())
            .map(|index| form.data_provider().field_name(index).to_string())
            .collect();
        assert_eq!(
            names,
            expected_names,
            "action changed field identity/order: {}",
            action.as_str()
        );
    }
}

#[cfg(feature = "keybindings")]
#[test]
fn structural_noop_actions_leave_fixed_field_values_unchanged() {
    use crate::editor::product::KeybindingProduct;
    use crate::keybindings::CanvasKeyAction;

    let actions = [
        CanvasKeyAction::JoinLineBelow,
        CanvasKeyAction::MoveLineUp,
        CanvasKeyAction::MoveLineDown,
        CanvasKeyAction::DuplicateLineUp,
        CanvasKeyAction::DuplicateLineDown,
    ];

    for action in actions {
        let provider = FixedPolicyProvider::new();
        let expected = provider.capture_content();
        let mut form = TextFormState::new(provider);

        let _ = form.dispatch_product_key_action(&action, 1);

        assert_eq!(
            form.data_provider().capture_content(),
            expected,
            "structural no-op changed fixed field values: {}",
            action.as_str()
        );
    }
}

#[test]
fn delete_line_clears_current_field_without_removing_it() {
    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "def".to_string()],
    });
    form.clear_current_field();

    assert_eq!(form.data_provider().field_count(), 2);
    assert_eq!(form.current_text(), "");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn keybinding_enter_moves_to_next_field_without_splitting_rows() {
    use crate::keybindings::KeyEventOutcome;

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "def".to_string()],
    });
    form.enter_edit_mode();

    let outcome = form.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(outcome, KeyEventOutcome::Consumed(None));
    assert_eq!(form.data_provider().field_count(), 2);
    assert_eq!(form.current_field(), 1);
    assert_eq!(form.data_provider().field_value(0), "abc");
    assert_eq!(form.current_text(), "def");
}

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "suggestions"
))]
#[test]
fn enter_with_active_suggestions_falls_back_without_keybindings() {
    use crate::keybindings::KeyEventOutcome;

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "def".to_string()],
    });
    form.enter_edit_mode();
    form.open_suggestions(0);
    form.apply_suggestions(vec![crate::SuggestionItem::new("abcx", "abcx")]);

    let outcome = form.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(outcome, KeyEventOutcome::Consumed(None));
    assert_eq!(form.current_field(), 1);
    assert_eq!(form.data_provider().field_value(0), "abc");
}

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "suggestions"
))]
#[test]
fn enter_with_active_suggestions_applies_preset_binding() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "def".to_string()],
    });
    form.set_keybindings(CanvasKeyBindings::vim_defaults());
    form.enter_edit_mode();
    form.open_suggestions(0);
    form.apply_suggestions(vec![crate::SuggestionItem::new("abcx", "abcx")]);

    let outcome = form.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(outcome, KeyEventOutcome::Consumed(None));
    assert_eq!(form.current_field(), 0);
    assert_eq!(form.data_provider().field_value(0), "abcx");
}

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "suggestions"
))]
#[test]
fn escape_closes_active_rows_before_exiting_edit_mode() {
    use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "def".to_string()],
    });
    form.set_keybindings(CanvasKeyBindings::vim_defaults());
    form.enter_edit_mode();
    form.open_suggestions(0);
    form.apply_suggestions(vec![crate::SuggestionItem::new("abcx", "abcx")]);

    let outcome = form.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert_eq!(outcome, KeyEventOutcome::Consumed(None));
    assert!(!form.is_suggestions_open());
    assert_eq!(form.mode(), crate::canvas::modes::AppMode::Ins);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(form.mode(), crate::canvas::modes::AppMode::Nor);
}

// Escape peels exactly one layer per press. The suggestion rung is covered
// above; this pins the highlight-mode rung, which the preset used to reach
// through a separate `exit_highlight_mode` binding.
#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "suggestions"
))]
#[test]
fn escape_peels_suggestions_then_highlight_mode_one_layer_per_press() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::CanvasKeyBindings;

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "def".to_string()],
    });
    form.set_keybindings(CanvasKeyBindings::vim_defaults());

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Sel);

    form.open_suggestions(0);
    form.apply_suggestions(vec![crate::SuggestionItem::new("abcx", "abcx")]);
    assert!(form.is_suggestions_open());

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!form.is_suggestions_open());
    assert_eq!(
        form.mode(),
        AppMode::Sel,
        "the first Escape closes the dropdown and nothing else"
    );

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Nor);
}

#[cfg(all(
    feature = "keybindings",
    feature = "crossterm",
    feature = "suggestions"
))]
#[test]
fn enter_with_active_suggestions_falls_back_when_apply_uses_custom_key() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::{CanvasKeyAction, CanvasKeyBindings, KeyEventOutcome};

    let mut bindings = CanvasKeyBindings::default();
    bindings
        .bind(AppMode::Ins, CanvasKeyAction::Select, "Ctrl+j")
        .unwrap();

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "def".to_string()],
    });
    form.set_keybindings(bindings);
    form.enter_edit_mode();
    form.open_suggestions(0);
    form.apply_suggestions(vec![crate::SuggestionItem::new("abcx", "abcx")]);

    let outcome = form.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(outcome, KeyEventOutcome::Consumed(None));
    assert_eq!(form.current_field(), 1);
    assert_eq!(form.data_provider().field_value(0), "abc");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_esc_exits_select_mode() {
    use crate::canvas::modes::AppMode;

    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.set_keybindings(crate::keybindings::CanvasKeyBindings::vim_defaults());

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Sel);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_v_up_delete_collapses_selection() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Onto the second field, enter select, extend UP, delete.
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    // No stale multi-field selection should remain after the delete.
    match form.selection_state() {
        SelectionState::None => {}
        SelectionState::Characterwise { anchor } => {
            assert_eq!(*anchor, (form.current_field(), form.cursor_position()));
        }
        other => panic!("expected collapsed selection, got {other:?}"),
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_esc_exits_select_but_keeps_selection_in_normal_mode() {
    use crate::canvas::modes::AppMode;
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // `v` enters select (highlight) mode; Esc leaves it back to Normal.
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Sel, "v should enter select");
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Nor, "esc from v-select");

    // `x` leaves a linewise selection but stays in Normal mode. Esc must NOT
    // collapse it — in Helix the selection persists; `;` collapses it.
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(
        matches!(form.selection_state(), SelectionState::Linewise { .. }),
        "esc in Nor must keep the x-selection, got {:?}",
        form.selection_state()
    );
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_dd_clears_current_field_without_shifting_following_fields() {
    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.set_keybindings(crate::keybindings::CanvasKeyBindings::vim_defaults());

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert_eq!(form.fixed_field_count(), 2);
    assert_eq!(form.data_provider().field_count(), 2);
    assert_eq!(form.data_provider().field_value(0), "");
    assert_eq!(form.data_provider().field_value(1), "row2");
    assert_eq!(form.current_field(), 0);
}

#[cfg(feature = "keybindings")]
#[test]
fn cut_line_clears_fixed_slot_without_shifting_later_fields() {
    use crate::editor::product::KeybindingProduct;
    use crate::keybindings::CanvasKeyAction;

    let mut form = TextFormState::new(VecProvider {
        fields: vec!["row1".to_string(), "row2".to_string(), "row3".to_string()],
    });
    let _ = form.transition_to_field(1);

    let _ = form.dispatch_product_key_action(&CanvasKeyAction::CutLine, 1);

    assert_eq!(form.fixed_field_count(), 3);
    assert_eq!(
        form.data_provider().capture_content(),
        vec!["row1", "", "row3"]
    );
    assert_eq!(form.current_field(), 1);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_counted_dd_clears_fixed_slots_without_shifting_later_fields() {
    let mut form = TextFormState::new(VecProvider {
        fields: vec!["row1".to_string(), "row2".to_string(), "row3".to_string()],
    });
    form.set_keybindings(crate::keybindings::CanvasKeyBindings::vim_defaults());

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert_eq!(form.fixed_field_count(), 3);
    assert_eq!(form.data_provider().capture_content(), vec!["", "", "row3"]);
    assert_eq!(form.current_field(), 0);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_visual_yank_copies_selection_and_exits_to_normal() {
    use crate::canvas::modes::AppMode;
    use crate::editor::behavior::YankRegister;

    let mut form = TextFormState::new(VecProvider {
        fields: vec!["hello world".to_string(), "second".to_string()],
    });
    form.set_keybindings(crate::keybindings::CanvasKeyBindings::vim_defaults());

    // Enter visual mode and extend the selection over "hel".
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));

    // The selection (not the whole field) lands in the register...
    assert_eq!(
        form.core.behavior_state.yank().register().cloned(),
        Some(YankRegister::Text(vec!["hel".to_string()]))
    );
    // ...and visual mode is left behind.
    assert_eq!(form.mode(), AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_join_line_below_does_not_merge_or_remove_fixed_fields() {
    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.set_keybindings(crate::keybindings::CanvasKeyBindings::vim_defaults());

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('J'), KeyModifiers::SHIFT));

    assert_eq!(form.fixed_field_count(), 2);
    assert_eq!(form.data_provider().field_value(0), "row1");
    assert_eq!(form.data_provider().field_value(1), "row2");
    assert_eq!(form.current_field(), 0);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_x_then_d_clears_selected_fixed_slot_without_shifting_following_fields() {
    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(crate::keybindings::BuiltinCanvasKeybindingPreset::Helix);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert_eq!(form.fixed_field_count(), 2);
    assert_eq!(form.data_provider().field_count(), 2);
    assert_eq!(form.data_provider().field_value(0), "");
    assert_eq!(form.data_provider().field_value(1), "row2");
    assert_eq!(form.current_field(), 0);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_d_on_last_character_clamps_fixed_form_cursor() {
    use crate::canvas::state::SelectionState;

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(crate::keybindings::BuiltinCanvasKeybindingPreset::Helix);
    form.move_line_end();

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert_eq!(form.data_provider().field_value(0), "ab");
    assert_eq!(form.cursor_position(), 1);
    assert!(matches!(
        form.selection_state(),
        SelectionState::Characterwise { anchor: (0, 1) }
    ));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_extended_line_delete_clears_fixed_slots_without_shifting_later_fields() {
    let mut form = TextFormState::new(VecProvider {
        fields: vec!["row1".to_string(), "row2".to_string(), "row3".to_string()],
    });
    form.use_keybinding_preset(crate::keybindings::BuiltinCanvasKeybindingPreset::Helix);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert_eq!(form.fixed_field_count(), 3);
    assert_eq!(form.data_provider().capture_content(), vec!["", "", "row3"]);
    assert_eq!(form.current_field(), 0);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_word_motion_sets_characterwise_selection_for_highlight() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    let mut form = TextFormState::new(TestProvider {
        fields: ["one two three".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let outcome = form.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));

    assert!(matches!(outcome, KeyEventOutcome::Consumed(None)));
    assert_eq!(form.cursor_position(), 3);
    assert!(matches!(
        form.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));
    assert_eq!(form.data_provider().field_value(1), "row2");
}

#[cfg(all(feature = "keybindings", feature = "crossterm", feature = "validation"))]
#[test]
fn helix_word_motion_stops_before_mask_literal() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["1234".to_string(), "row2".to_string()],
    });
    form.set_field_validation(
        0,
        crate::validation::ValidationConfigBuilder::new()
            .with_display_mask(crate::DisplayMask::new("(##)-##", '#'))
            .build(),
    );
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));

    assert_eq!(form.cursor_position(), 1);
    assert!(matches!(
        form.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));

    assert_eq!(form.cursor_position(), 3);
    assert!(matches!(
        form.selection_state(),
        SelectionState::Characterwise { anchor: (0, 2) }
    ));

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));

    assert_eq!(form.cursor_position(), 0);
    assert!(matches!(
        form.selection_state(),
        SelectionState::Characterwise { anchor: (0, 1) }
    ));
}

#[cfg(all(feature = "keybindings", feature = "crossterm", feature = "validation"))]
#[test]
fn helix_select_mode_word_next_extends_to_next_masked_span() {
    use crate::canvas::{modes::AppMode, state::SelectionState};
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["1234".to_string(), "row2".to_string()],
    });
    form.set_field_validation(
        0,
        crate::validation::ValidationConfigBuilder::new()
            .with_display_mask(crate::DisplayMask::new("(##)-##", '#'))
            .build(),
    );
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));

    assert_eq!(form.mode(), AppMode::Sel);
    assert_eq!(form.cursor_position(), 3);
    assert!(matches!(
        form.selection_state(),
        SelectionState::Characterwise { anchor: (0, 0) }
    ));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_word_then_delete_removes_selection_without_clearing_field() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    let mut form = TextFormState::new(TestProvider {
        fields: ["one two three".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
    let outcome = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert!(matches!(outcome, KeyEventOutcome::Consumed(None)));
    assert_eq!(form.fixed_field_count(), 2);
    assert_eq!(form.data_provider().field_value(0), "two three");
    assert_eq!(form.data_provider().field_value(1), "row2");
    assert_eq!(form.current_field(), 0);
    assert_eq!(form.cursor_position(), 0);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_cross_field_character_delete_does_not_merge_fixed_fields() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "def".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    let _ = form.transition_to_field(1);
    form.set_cursor_position(1);
    form.core.ui_state.selection = SelectionState::Characterwise { anchor: (0, 1) };

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert_eq!(form.fixed_field_count(), 2);
    assert_eq!(form.data_provider().field_value(0), "a");
    assert_eq!(form.data_provider().field_value(1), "f");
    assert_eq!(form.current_field(), 0);
    assert_eq!(form.cursor_position(), 0);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_characterwise_yank_then_paste_inserts_inside_field() {
    use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};

    let mut form = TextFormState::new(TestProvider {
        fields: ["one two".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    let outcome = form.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));

    assert!(matches!(outcome, KeyEventOutcome::Consumed(None)));
    assert_eq!(form.fixed_field_count(), 2);
    assert_eq!(form.data_provider().field_value(0), "one one two");
    assert_eq!(form.data_provider().field_value(1), "row2");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_linewise_yank_then_paste_writes_fixed_slots_without_shifting() {
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(VecProvider {
        fields: vec!["row1".to_string(), "row2".to_string(), "row3".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));

    assert_eq!(form.fixed_field_count(), 3);
    assert_eq!(
        form.data_provider().capture_content(),
        vec!["row1", "row1", "row3"]
    );
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_extend_line_stays_in_normal_mode_like_textarea() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Helix `x` selects the whole line but stays in normal mode (there is no
    // separate visual mode for it) — exactly like the text area.
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_delete_after_extend_returns_to_normal_mode() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // `x` then `d`: the slot clears and we end in normal mode (no stuck SEL).
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Nor);
    assert_eq!(form.data_provider().field_value(0), "");
    assert_eq!(form.data_provider().field_value(1), "row2");
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_highlight_yank_returns_to_normal_mode() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["row1".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // `v` enters the genuine highlight (select) mode; `y` yanks and must
    // leave it, matching the text area.
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Sel);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Nor);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn helix_append_on_last_character_inserts_after_it() {
    use crate::canvas::modes::AppMode;
    use crate::keybindings::BuiltinCanvasKeybindingPreset;

    let mut form = TextFormState::new(TestProvider {
        fields: ["abc".to_string(), "row2".to_string()],
    });
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

    // Selection on the last character of the field; `a` must position the
    // cursor *after* it, not clamp back onto it.
    form.move_line_end();
    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    assert_eq!(form.mode(), AppMode::Ins);
    assert_eq!(form.cursor_position(), 3);

    let _ = form.handle_key_event(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE));
    assert_eq!(form.current_text(), "abcX");
}

#[cfg(feature = "keybindings")]
#[test]
fn multiline_text_register_paste_preserves_suffix_in_fixed_slot() {
    use crate::editor::product::KeybindingProduct;
    use crate::keybindings::CanvasKeyAction;

    let mut form = TextFormState::new(VecProvider {
        fields: vec!["aaZZ".to_string(), "row2".to_string(), "row3".to_string()],
    });
    form.set_cursor_position(2);
    form.core
        .behavior_state
        .yank_mut()
        .set_text_register(vec!["X".to_string(), "Y".to_string()]);

    let _ = form.dispatch_product_key_action(&CanvasKeyAction::PasteBefore, 1);

    assert_eq!(form.fixed_field_count(), 3);
    assert_eq!(
        form.data_provider().capture_content(),
        vec!["aaX", "YZZ", "row3"]
    );
}

#[test]
fn guard_resyncs_field_count_changes_before_textform_mutation() {
    let mut form = TextFormState::new(VecProvider {
        fields: vec!["one".to_string(), "two".to_string()],
    });
    form.core.data_provider_mut().fields.pop();

    let _ = form.paste("x");

    assert_eq!(form.fixed_field_count(), 1);
    assert_eq!(form.data_provider().capture_content(), vec!["xone"]);
}

#[test]
fn deref_mut_resyncs_field_count_changes_before_core_method() {
    let mut form = TextFormState::new(StrictVecProvider {
        fields: vec!["one".to_string(), "two".to_string()],
    });
    let _ = form.transition_to_field(1);
    form.core.data_provider_mut().fields.pop();

    let moved = form.move_down();

    assert!(!moved);
    assert_eq!(form.fixed_field_count(), 1);
    assert_eq!(form.current_field(), 0);
}

#[cfg(feature = "validation")]
#[test]
fn transition_clamps_stale_previous_field_before_validation() {
    let mut form = TextFormState::new(StrictVecProvider {
        fields: vec!["one".to_string(), "two".to_string()],
    });
    let _ = form.transition_to_field(1);
    form.core.data_provider_mut().fields.pop();

    assert!(form.core.transition_to_field(0).is_ok());
    assert_eq!(form.core.current_field(), 0);
}
// ---------------------------------------------------------------------------
// Suggestion-dropdown behaviour that the pre-generalization editor guaranteed..
// A provider that actually serves suggestions, so the "closed dropdown" paths
// are reachable.
// ---------------------------------------------------------------------------

#[cfg(feature = "suggestions")]
#[derive(Default)]
struct SuggestingProvider {
    fields: [String; 2],
}

#[cfg(feature = "suggestions")]
impl DataProvider for SuggestingProvider {
    fn field_count(&self) -> usize {
        2
    }

    fn field_name(&self, index: usize) -> &str {
        match index {
            0 => "first",
            1 => "second",
            _ => "",
        }
    }

    fn field_value(&self, index: usize) -> &str {
        self.fields.get(index).map(String::as_str).unwrap_or("")
    }

    fn set_field_value(&mut self, index: usize, value: String) {
        if let Some(field) = self.fields.get_mut(index) {
            *field = value;
        }
    }

    fn supports_suggestions(&self, _field_index: usize) -> bool {
        true
    }

    fn fetch_suggestions_sync(
        &self,
        _field_index: usize,
        _query: &str,
    ) -> Vec<crate::SuggestionItem> {
        vec![
            crate::SuggestionItem::new("alpha", "alpha"),
            crate::SuggestionItem::new("beta", "beta"),
            crate::SuggestionItem::new("gamma", "gamma"),
        ]
    }
}

#[cfg(feature = "suggestions")]
fn suggesting_form() -> TextFormState<SuggestingProvider> {
    let mut form = TextFormState::new(SuggestingProvider::default());
    form.enter_edit_mode();
    form
}

// ===========================================================================
// Characterization of the pre-generalization suggestion dropdown.
// Each of these describes a guarantee the old `handle_suggestion_rows_action`
// made. They are written against the editor API, not the action enum, so they
// mean the same thing before and after the intent refactor.
// ===========================================================================

#[cfg(feature = "suggestions")]
#[test]
fn moving_next_opens_a_closed_dropdown() {
    let mut form = suggesting_form();
    assert!(!form.is_suggestions_open());

    form.suggestions_next();

    assert!(
        form.is_suggestions_open(),
        "a downward move with no dropdown open must fetch and open one"
    );
    assert_eq!(form.suggestions().len(), 3);
}

#[cfg(feature = "suggestions")]
#[test]
fn moving_previous_opens_a_closed_dropdown_on_the_last_entry() {
    let mut form = suggesting_form();
    assert!(!form.is_suggestions_open());

    form.suggestions_prev();

    assert!(
        form.is_suggestions_open(),
        "an upward move with no dropdown open must fetch and open one"
    );
    assert_eq!(
        form.suggestion_rows().selected_visible_index(),
        Some(2),
        "opening upwards starts at the last entry"
    );
}

#[cfg(feature = "suggestions")]
#[test]
fn moving_next_walks_down_an_open_dropdown() {
    // Opening downwards lands on the *second* entry: the fetch selects the
    // first, then the same keystroke's move advances past it.
    let mut form = suggesting_form();
    form.suggestions_next();
    assert_eq!(form.suggestion_rows().selected_visible_index(), Some(1));

    form.suggestions_next();
    assert_eq!(form.suggestion_rows().selected_visible_index(), Some(2));
}

#[cfg(feature = "suggestions")]
#[test]
fn moving_past_the_last_entry_wraps_to_the_first() {
    let mut form = suggesting_form();
    form.suggestions_next();
    form.suggestions_next();
    assert_eq!(form.suggestion_rows().selected_visible_index(), Some(2));

    form.suggestions_next();
    assert_eq!(
        form.suggestion_rows().selected_visible_index(),
        Some(0),
        "the dropdown wraps; it does not clamp or close"
    );
}

#[cfg(feature = "suggestions")]
#[test]
fn moving_before_the_first_entry_wraps_to_the_last() {
    let mut form = suggesting_form();
    form.suggestions_next();
    form.suggestions_prev();
    assert_eq!(form.suggestion_rows().selected_visible_index(), Some(0));

    form.suggestions_prev();
    assert_eq!(form.suggestion_rows().selected_visible_index(), Some(2));
}

#[cfg(feature = "suggestions")]
#[test]
fn an_open_dropdown_survives_a_move_that_finds_no_new_entry() {
    let mut form = suggesting_form();
    form.suggestions_next();
    assert!(form.is_suggestions_open());

    for _ in 0..10 {
        form.suggestions_next();
    }
    assert!(
        form.is_suggestions_open(),
        "repeated movement must never close the dropdown"
    );
}

#[cfg(all(feature = "keybindings", feature = "computed"))]
struct SecondIsComputed;

#[cfg(all(feature = "keybindings", feature = "computed"))]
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

#[cfg(all(feature = "keybindings", feature = "computed"))]
fn press<D: DataProvider>(form: &mut TextFormState<D>, keys: &str) {
    use crate::keybindings::{KeyCode, KeyModifiers, KeyStroke};

    for ch in keys.chars() {
        form.handle_key_stroke(KeyStroke {
            code: KeyCode::Char(ch),
            modifiers: KeyModifiers::empty(),
        });
    }
}

#[cfg(all(feature = "keybindings", feature = "computed"))]
fn form_with_computed_second(values: &[&str]) -> TextFormState<VecProvider> {
    use crate::keybindings::CanvasKeyBindings;

    let mut form = TextFormState::new(VecProvider {
        fields: values.iter().map(|value| value.to_string()).collect(),
    });
    form.set_keybindings(CanvasKeyBindings::vim_defaults());
    form.register_computed_provider(&SecondIsComputed);
    form
}

#[cfg(all(feature = "keybindings", feature = "computed"))]
fn values(form: &TextFormState<VecProvider>) -> Vec<&str> {
    form.data_provider()
        .fields
        .iter()
        .map(String::as_str)
        .collect()
}

#[cfg(all(feature = "keybindings", feature = "computed"))]
#[test]
fn normal_mode_keys_cannot_edit_a_reachable_computed_field() {
    use crate::AppMode;

    let mut form = form_with_computed_second(&["abc", "def"]);

    press(&mut form, "j");
    assert_eq!(form.current_field(), 1);

    press(&mut form, "xddi");
    assert_eq!(values(&form), ["abc", "def"]);
    assert_eq!(form.mode(), AppMode::Nor);

    press(&mut form, "k");
    assert_eq!(form.current_field(), 0);
    press(&mut form, "dd");
    assert_eq!(values(&form), ["", "def"]);
}

#[cfg(all(feature = "keybindings", feature = "computed"))]
#[test]
fn edits_spanning_a_computed_field_leave_it_unchanged() {
    for keys in ["dj", "3dd", "dG", "Vjjd", "3cc"] {
        let mut form = form_with_computed_second(&["a", "b", "c"]);
        press(&mut form, keys);
        assert_eq!(values(&form)[1], "b", "{keys} changed the computed field");
        assert_eq!(values(&form)[0], "", "{keys} did not edit the first field");
    }
}

#[cfg(all(feature = "keybindings", feature = "computed"))]
#[test]
fn dot_skips_computed_fields_without_losing_the_last_edit() {
    let mut form = form_with_computed_second(&["abc", "def", "ghi"]);

    press(&mut form, "xj2.");
    assert_eq!(form.current_field(), 1);
    assert_eq!(values(&form), ["bc", "def", "ghi"]);

    press(&mut form, "j0.");
    assert_eq!(values(&form), ["bc", "def", "hi"]);
}

#[cfg(all(feature = "keybindings", feature = "computed"))]
#[test]
fn pasted_lines_skip_a_computed_field() {
    let mut form = form_with_computed_second(&["a", "b", "c"]);

    press(&mut form, "yyp");

    assert_eq!(values(&form), ["a", "b", "a"]);
}

#[cfg(all(feature = "keybindings", feature = "computed"))]
#[test]
fn open_line_can_leave_a_computed_field_for_an_editable_neighbor() {
    use crate::AppMode;

    let mut form = form_with_computed_second(&["abc", "def", "ghi"]);
    press(&mut form, "j");
    assert_eq!(form.current_field(), 1);

    press(&mut form, "o");
    assert_eq!(form.current_field(), 2);
    assert_eq!(form.mode(), AppMode::Ins);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_form_visual_delete_and_paste_do_not_leave_helix_selection() {
    use crate::canvas::state::SelectionState;
    use crate::keybindings::CanvasKeyBindings;

    let mut form = TextFormState::new(VecProvider {
        fields: vec!["abcdef".into(), "xyz".into()],
    });
    form.set_keybindings(CanvasKeyBindings::vim_defaults());

    tier_one::press(&mut form, "vld");
    assert_eq!(form.data_provider().fields[0], "cdef");
    assert!(matches!(form.selection_state(), SelectionState::None));

    tier_one::press(&mut form, "p");
    assert_eq!(form.data_provider().fields[0], "cabdef");
    assert!(matches!(form.selection_state(), SelectionState::None));
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn vim_form_linewise_operators_yank_abort_at_boundary_and_coalesce_undo() {
    use crate::keybindings::CanvasKeyBindings;

    // `dd` yanks before clearing so `ddp` pastes it back.
    let mut form = TextFormState::new(VecProvider {
        fields: vec!["first".into(), "second".into()],
    });
    form.set_keybindings(CanvasKeyBindings::vim_defaults());
    tier_one::press(&mut form, "ddp");
    assert_eq!(form.data_provider().fields, ["", "first"]);

    // `dk` at field 0 and `dj` at the last field abort cleanly.
    let mut form = TextFormState::new(VecProvider {
        fields: vec!["top".into(), "bottom".into()],
    });
    form.set_keybindings(CanvasKeyBindings::vim_defaults());
    tier_one::press(&mut form, "dk");
    assert_eq!(form.data_provider().fields, ["top", "bottom"]);
    tier_one::press(&mut form, "jdj");
    assert_eq!(form.data_provider().fields, ["top", "bottom"]);

    // `2dd` records a single undo checkpoint restoring both fields at once.
    let mut form = TextFormState::new(VecProvider {
        fields: vec!["one".into(), "two".into(), "three".into()],
    });
    form.set_keybindings(CanvasKeyBindings::vim_defaults());
    tier_one::press(&mut form, "2dd");
    assert_eq!(form.data_provider().fields, ["", "", "three"]);
    assert!(form.undo());
    assert_eq!(form.data_provider().fields, ["one", "two", "three"]);
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn handle_key_event_without_keybindings_does_not_leak_pending_sequence() {
    let mut form = TextFormState::new(VecProvider {
        fields: vec!["abc".into()],
    });
    form.handle_key_event(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('g'),
        crossterm::event::KeyModifiers::NONE,
    ));
    assert!(!form.is_sequence_pending());
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
mod tier_one {
    use super::{TextFormState, VecProvider};
    use crate::DataProvider;
    use crate::canvas::{modes::AppMode, state::SelectionState};
    use crate::keybindings::BuiltinCanvasKeybindingPreset::{self, Helix, Vim};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    pub(super) fn editor(
        text: &str,
        preset: BuiltinCanvasKeybindingPreset,
    ) -> TextFormState<VecProvider> {
        let mut editor = TextFormState::new(VecProvider {
            fields: text.lines().map(str::to_owned).collect(),
        });
        editor.use_keybinding_preset(preset);
        editor
    }

    pub(super) fn press(editor: &mut TextFormState<VecProvider>, keys: &str) {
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
            assert_eq!(editor.data_provider().field_value(0), "héllo 🌍!");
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
            assert_eq!(editor.data_provider().field_value(0), expected, "{command}");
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
                assert_eq!(editor.data_provider().field_value(first), "b");
                assert_eq!(editor.data_provider().field_value(last), "c");
            }
        }
    }

    #[test]
    fn helix_boundary_motions_collapse_word_selection() {
        for command in ["h", "k", "j", "gg"] {
            let mut editor = editor("one two\none two", Helix);
            let field = usize::from(command == "j");
            if field == 1 {
                press(&mut editor, "j");
            }
            press(&mut editor, "w");
            editor.handle_key_event(KeyEvent::new(KeyCode::Char(';'), KeyModifiers::ALT));
            assert_eq!(editor.cursor_position(), 0);
            assert!(
                matches!(editor.selection_state(), SelectionState::Characterwise { anchor } if *anchor == (field, 3))
            );
            press(&mut editor, command);
            assert_eq!(editor.current_field(), field, "{command}");
            assert_eq!(editor.cursor_position(), 0, "{command}");
            assert!(
                matches!(editor.selection_state(), SelectionState::Characterwise { anchor } if *anchor == (field, 0)),
                "{command}"
            );
        }
    }

    #[test]
    fn page_motions_jump_fields_and_apply_helix_selection_policy() {
        let text = vec!["one two"; 15].join("\n");
        for (preset, select) in [(Vim, false), (Helix, false), (Helix, true)] {
            let mut editor = editor(&text, preset);
            press(&mut editor, "w");
            if select {
                press(&mut editor, "v");
            }
            let motions = [
                (KeyCode::Char('d'), KeyModifiers::CONTROL, 5),
                (KeyCode::Char('d'), KeyModifiers::CONTROL, 10),
                (KeyCode::Char('u'), KeyModifiers::CONTROL, 5),
                (KeyCode::Char('u'), KeyModifiers::CONTROL, 0),
                (KeyCode::Char('u'), KeyModifiers::CONTROL, 0),
                (KeyCode::Char('f'), KeyModifiers::CONTROL, 10),
                (KeyCode::PageDown, KeyModifiers::NONE, 14),
                (KeyCode::Char('b'), KeyModifiers::CONTROL, 4),
                (KeyCode::PageUp, KeyModifiers::NONE, 0),
            ];
            for (code, modifiers, field) in motions {
                editor.handle_key_event(KeyEvent::new(code, modifiers));
                assert_eq!(editor.current_field(), field, "{preset:?} {code:?}");
                if preset == Helix {
                    let expected_anchor = if select {
                        (0, 0)
                    } else {
                        (field, editor.cursor_position())
                    };
                    assert!(
                        matches!(editor.selection_state(), SelectionState::Characterwise { anchor } if *anchor == expected_anchor),
                        "{code:?}, select={select}"
                    );
                }
            }
        }
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
mod tier_two {
    use super::{
        TextFormState, VecProvider,
        tier_one::{editor, press},
    };
    use crate::DataProvider;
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

    fn tier_two_text(state: &TextFormState<VecProvider>) -> String {
        state.data_provider().field_value(0).to_owned()
    }

    mod shared {
        include!("../../editor/text_edit/parity_tests.rs");
    }

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn dot_replays_enter_and_tab_field_navigation() {
        let mut state = editor("one\ntwo\nthree\nfour\nfive\nsix", Vim);
        press(&mut state, "iA");
        for (key, text) in [(KeyCode::Enter, "B"), (KeyCode::Tab, "C")] {
            state.handle_key_event(KeyEvent::new(key, KeyModifiers::NONE));
            state.handle_key_event(KeyEvent::new(KeyCode::Home, KeyModifiers::NONE));
            press(&mut state, text);
        }
        state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

        state.transition_to_field(3).unwrap();
        state.set_cursor_position(0);
        press(&mut state, ".");
        assert_eq!(
            state.data_provider().capture_content(),
            ["Aone", "Btwo", "Cthree", "Afour", "Bfive", "Csix"]
        );
    }

    #[test]
    fn idle_normal_escape_bubbles_in_both_presets() {
        for preset in [Helix, Vim] {
            let mut state = editor("abc", preset);
            let outcome = state.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
            assert!(
                matches!(outcome, crate::keybindings::KeyEventOutcome::NotMatched),
                "{preset:?}: expected NotMatched, got {outcome:?}"
            );
        }
    }

    #[test]
    fn replace_enter_preserves_fixed_rows() {
        for preset in [Helix, Vim] {
            let mut state = editor("abc\nxyz", preset);
            state.set_cursor_position(1);
            press(&mut state, "r");
            state.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            assert_eq!(tier_two_text(&state), "abc", "{preset:?}");
            assert!(!state.is_sequence_pending());
            assert_eq!(state.data_provider().field_value(1), "xyz");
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
            let mut state = editor("abc\nxyz", preset);
            if keys == "i" {
                press(&mut state, "j");
            }
            let field = state.current_field();
            assert_eq!(field, usize::from(keys == "i"));
            press(&mut state, keys);
            state.handle_key_event(KeyEvent::new(key, modifiers));
            assert_eq!(state.current_field(), field);
            assert_eq!(tier_two_text(&state), "abc", "{preset:?} {key:?}");
            assert_eq!(state.data_provider().field_value(1), "xyz");
        }
    }

    #[test]
    fn helix_find_and_select_all_stay_in_current_field() {
        for keys in ["fz", "tz"] {
            let mut state = editor("abc\nxyz", Helix);
            press(&mut state, keys);
            assert_eq!((state.current_field(), state.cursor_position()), (0, 0));
        }
        for (keys, expected) in [("%r!", ["!!!", "xyz"]), ("j%r!", ["abc", "!!!"])] {
            let mut state = editor("abc\nxyz", Helix);
            press(&mut state, keys);
            assert_eq!(state.data_provider().field_value(0), expected[0]);
            assert_eq!(state.data_provider().field_value(1), expected[1]);
        }
    }
}

#[cfg(all(feature = "keybindings", feature = "crossterm"))]
#[test]
fn tier_three_linewise_register_replace_and_insert_keep_fixed_rows() {
    use crate::keybindings::BuiltinCanvasKeybindingPreset::{Helix, Vim};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    for (preset, yank) in [(Helix, "xxy"), (Vim, "2yy")] {
        let mut form = tier_one::editor("one\ntwo\nthree\nfour", preset);
        tier_one::press(&mut form, yank);
        tier_one::press(&mut form, "3G");
        if preset == Helix {
            tier_one::press(&mut form, "xxR");
            assert_eq!(form.data_provider().field_value(2), "one");
            assert_eq!(form.data_provider().field_value(3), "two");
        }
        tier_one::press(&mut form, "A");
        form.handle_key_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert!(form.current_text().ends_with("onetwo"));
        assert_eq!(form.fixed_field_count(), 4);
    }
}
