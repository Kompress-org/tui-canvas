// src/editor/product.rs
#[cfg(feature = "keybindings")]
use crate::{
    DataProvider, InteractionIntent, InteractionMovement,
    canvas::modes::AppMode,
    editor::{
        EditorCore,
        behavior::{
            CountedAction, EditCommand, InsertOp, KeybindingParadigm, RepeatCommand, VimOperator,
        },
        multicursor,
        rows::RowModel,
        text_edit::pending::pending_literal,
    },
    keybindings::{CanvasKeyAction, KeyCode, KeyEventOutcome, KeyModifiers, KeyStroke},
};

#[cfg(feature = "keybindings")]
pub(crate) trait KeybindingProduct {
    type Provider: DataProvider;

    fn core(&self) -> &EditorCore<Self::Provider>;

    fn core_mut(&mut self) -> &mut EditorCore<Self::Provider>;

    /// The row structure the shared pure-editing commands operate under.
    fn row_model(&self) -> RowModel;

    /// Called after a shared command changed the text, so a surface can track
    /// its own redraw state.
    fn note_text_edited(&mut self) {}

    fn handle_insert_enter(&mut self) -> KeyEventOutcome;

    fn handle_insert_tab(&mut self) -> KeyEventOutcome;

    fn handle_plain_insert_char(&mut self, ch: char) -> KeyEventOutcome;

    fn dispatch_product_key_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> KeyEventOutcome;

    /// Take the typed count prefix: `None` when the user typed no count.
    fn take_count(&mut self) -> Option<usize> {
        self.core_mut().behavior_state.vim_mut().take_count()
    }

    fn clear_unmatched_pending(&mut self) {
        self.core_mut()
            .behavior_state
            .vim_mut()
            .clear_pending_operator();
    }
}

#[cfg(feature = "keybindings")]
pub(crate) fn handle_product_key_event<P: KeybindingProduct>(
    product: &mut P,
    stroke: KeyStroke,
) -> KeyEventOutcome {
    // The inline selection prompt (`s`, `S`, `K`, `Alt-K`) owns every key
    // until it is confirmed or cancelled.
    if product.core().behavior_state.prompt.is_some() {
        return multicursor::prompt_key(product, &stroke);
    }

    // A command waiting for a literal char (`f`, `t`, `r`, …) owns the
    // next key. Any non-char key (`Esc`) cancels it.
    if product.core().has_pending_char() {
        let command = product
            .core_mut()
            .take_pending_literal(pending_literal(&stroke));
        return match command {
            Some(command) => record_op(product, InsertOp::Command(EditCommand::Literal(command))),
            None => KeyEventOutcome::Consumed(None),
        };
    }

    let mode = product.core().ui_state.mode();

    // Enter in insert mode has inherently composite behavior:
    // "apply the active suggestion, or move to the next field."
    // The keybinding engine maps key → action; it cannot express
    // key → if(condition) action1 else action2.
    //
    // This routing layer resolves it: when a suggestion dropdown
    // is open, the preset mapping select = ["Enter"]
    // takes priority.  Otherwise Enter moves to the next field.
    if mode == AppMode::Ins && matches!(stroke.code, KeyCode::Enter) {
        #[cfg(feature = "suggestions")]
        {
            if !product.core().is_suggestions_open() {
                return record_op(product, InsertOp::Enter);
            }
        }
        #[cfg(not(feature = "suggestions"))]
        return record_op(product, InsertOp::Enter);
    }

    // Count prefixes: Vim and Helix accumulate plain digits in normal and
    // select modes. A leading `0` is a motion (line start), not a count digit,
    // and modified digits (`Ctrl+2`, `Alt+2`) are never counts.
    if mode != AppMode::Ins
        && stroke.modifiers.is_empty()
        && matches!(
            product.core().keybinding_paradigm(),
            KeybindingParadigm::Vim | KeybindingParadigm::Helix
        )
    {
        if let KeyCode::Char(ch) = stroke.code {
            if let Some(digit) = ch.to_digit(10) {
                let vim = product.core_mut().behavior_state.vim_mut();
                if digit > 0 || vim.has_count() {
                    vim.push_count_digit(digit as usize);
                    return KeyEventOutcome::Pending;
                }
            }
        }
    }

    #[cfg(feature = "suggestions")]
    let active_suggestion_enter = mode == AppMode::Ins
        && matches!(stroke.code, KeyCode::Enter)
        && product.core().is_suggestions_open();

    if product.core().keybindings.is_none() {
        #[cfg(feature = "suggestions")]
        if active_suggestion_enter {
            product.core_mut().sequence.reset();
            product.core_mut().behavior_state.vim_mut().reset_count();
            product.clear_unmatched_pending();
            return record_op(product, InsertOp::Enter);
        }

        return KeyEventOutcome::NotMatched;
    }

    product.core_mut().sequence.add_key(stroke.clone());

    let (matched, is_prefix) = {
        let core = product.core();
        let keybindings = core
            .keybindings
            .as_ref()
            .expect("checked keybindings presence");
        let prefix = core.sequence.prefix();
        // While a Vim operator (`d`/`c`/`y`) is pending, honor the selection
        // keymap's text-object prefix bindings (`select_text_object_inner` /
        // `select_text_object_around`) — including multi-key remaps — instead
        // of hardcoding `i`/`a`.
        let (matched, is_prefix) = if core.behavior_state.vim().has_pending_operator() {
            let (sel_match, sel_prefix) = keybindings.lookup_sel_text_object(prefix);
            if sel_match.is_some() {
                (sel_match, false)
            } else {
                let (mode_match, mode_prefix) = keybindings.lookup_action(mode, prefix);
                (mode_match, mode_prefix || sel_prefix)
            }
        } else {
            keybindings.lookup_action(mode, prefix)
        };
        (matched.cloned(), is_prefix)
    };

    if let Some(action) = matched {
        #[cfg(feature = "suggestions")]
        if active_suggestion_enter && action != CanvasKeyAction::Select {
            product.core_mut().sequence.reset();
            product.core_mut().behavior_state.vim_mut().reset_count();
            product.clear_unmatched_pending();
            return record_op(product, InsertOp::Enter);
        }

        let binding = CountedAction {
            action,
            explicit_count: product.take_count(),
        };
        product.core_mut().sequence.reset();
        if binding.action == CanvasKeyAction::RepeatLastEdit {
            return repeat_last_edit(product, binding.count());
        }

        let op = resolve_action(product, binding);
        return record_op(product, op);
    }

    #[cfg(feature = "suggestions")]
    if active_suggestion_enter {
        product.core_mut().sequence.reset();
        product.core_mut().behavior_state.vim_mut().reset_count();
        product.clear_unmatched_pending();
        return record_op(product, InsertOp::Enter);
    }

    if is_prefix {
        return KeyEventOutcome::Pending;
    }

    product.core_mut().sequence.reset();
    product.core_mut().behavior_state.vim_mut().reset_count();
    product.clear_unmatched_pending();

    if mode == AppMode::Nor
        && matches!(stroke.code, KeyCode::Esc)
        && product.core().keybinding_paradigm() == KeybindingParadigm::Vim
        && product.core().has_multiple_cursors()
    {
        product.core_mut().clear_secondary_cursors();
        return KeyEventOutcome::Consumed(None);
    }

    if mode == AppMode::Ins {
        match stroke.code {
            KeyCode::Tab => {
                return record_op(product, InsertOp::Tab);
            }
            KeyCode::Char(c) => {
                let m = stroke.modifiers;
                let is_plain = m.is_empty() || m == KeyModifiers::SHIFT;
                if is_plain {
                    return record_op(product, InsertOp::Char(c));
                }
            }
            _ => {}
        }
    }

    KeyEventOutcome::NotMatched
}

#[cfg(feature = "keybindings")]
fn resolve_action<P: KeybindingProduct>(product: &P, binding: CountedAction) -> InsertOp {
    let core = product.core();
    let command = if let Some(pending) = core.behavior_state.vim().pending_operator()
        && interaction_intent(&binding.action).is_none()
    {
        if matches!(
            binding.action,
            CanvasKeyAction::RepeatLastFind | CanvasKeyAction::RepeatLastFindReverse
        ) && let Some(command) = core.resolve_operator_repeat_find(
            pending.operator,
            pending.count.saturating_mul(binding.count()),
            binding.action == CanvasKeyAction::RepeatLastFindReverse,
        ) {
            EditCommand::Literal(command)
        } else {
            EditCommand::VimOperator {
                operator: pending.operator,
                count: pending.count,
                motion: binding,
            }
        }
    } else if core.mode() == AppMode::Ins && binding.action == CanvasKeyAction::InsertRegister {
        let model = product.row_model();
        let register = core.behavior_state.yank();
        return InsertOp::RegisterText {
            joined: core.yank_register_insert_text(model).unwrap_or_default(),
            entries: register
                .entries()
                .iter()
                .map(|entry| crate::editor::text_edit::register_insert_text(entry, model))
                .collect(),
        };
    } else {
        EditCommand::Action(binding)
    };
    InsertOp::Command(command)
}

#[cfg(feature = "keybindings")]
fn record_op<P: KeybindingProduct>(product: &mut P, op: InsertOp) -> KeyEventOutcome {
    let core = product.core();
    let paradigm = core.keybinding_paradigm();
    if !matches!(
        paradigm,
        KeybindingParadigm::Vim | KeybindingParadigm::Helix
    ) {
        return execute_op(product, &op);
    }
    let mode = core.mode();
    let capture = core.behavior_state.repeat.needs_change_check(mode) && op.edits_text();
    let before = capture.then(|| TextBeforeEdit::capture(core.data_provider()));
    let outcome = execute_op(product, &op);

    let core = product.core_mut();
    if !core.is_sequence_pending() {
        let changed = before.is_some_and(|before| before.changed(core.data_provider()));
        let next_mode = core.mode();
        if changed || next_mode != mode || outcome != KeyEventOutcome::NotMatched {
            core.behavior_state.repeat.record(
                op,
                mode,
                next_mode,
                changed,
                paradigm == KeybindingParadigm::Vim,
            );
        }
    }
    outcome
}

// Use the provider's copy-on-write rope when available. `Rope::clone` and
// `Rope::is_instance` are O(1), avoiding per-keystroke scans and line-cache
// materialization on large text areas.
#[cfg(feature = "keybindings")]
enum TextBeforeEdit {
    Rope(ropey::Rope),
    Fields(Vec<String>),
}

#[cfg(feature = "keybindings")]
impl TextBeforeEdit {
    fn capture(provider: &impl DataProvider) -> Self {
        match provider.rope() {
            Some(rope) => Self::Rope(rope.clone()),
            None => Self::Fields(provider.capture_content()),
        }
    }

    fn changed(self, provider: &impl DataProvider) -> bool {
        match self {
            Self::Rope(before) => provider
                .rope()
                .is_none_or(|after| !before.is_instance(after)),
            Self::Fields(before) => {
                before.len() != provider.field_count()
                    || before
                        .iter()
                        .enumerate()
                        .any(|(i, text)| text != provider.field_value(i))
            }
        }
    }
}

/// Run `op` for every cursor: once when there is a single cursor, once per
/// cursor through the multi-cursor engine otherwise.
#[cfg(feature = "keybindings")]
fn execute_op<P: KeybindingProduct>(product: &mut P, op: &InsertOp) -> KeyEventOutcome {
    if let Some(outcome) = multicursor::intercept(product, op, execute_op_single) {
        return outcome;
    }
    if product.core().has_multiple_cursors()
        || product.core().ui_state.block_append_column.is_some()
    {
        return multicursor::execute_batched(product, op, execute_op_single);
    }
    execute_op_single(product, op)
}

/// Run `op` for the single loaded cursor.
#[cfg(feature = "keybindings")]
fn execute_op_single<P: KeybindingProduct>(product: &mut P, op: &InsertOp) -> KeyEventOutcome {
    match op {
        InsertOp::Command(command) => execute_command(product, command),
        InsertOp::Char(ch) => product.handle_plain_insert_char(*ch),
        InsertOp::Enter => product.handle_insert_enter(),
        InsertOp::Tab => product.handle_insert_tab(),
        InsertOp::RegisterText { joined, .. } => {
            let model = product.row_model();
            if product.core_mut().insert_register_text(joined, model) {
                product.note_text_edited();
            }
            KeyEventOutcome::Consumed(None)
        }
    }
}

#[cfg(feature = "keybindings")]
fn execute_command<P: KeybindingProduct>(
    product: &mut P,
    command: &EditCommand,
) -> KeyEventOutcome {
    match command {
        EditCommand::Action(binding) => dispatch_action(product, binding),
        EditCommand::VimOperator {
            operator,
            count,
            motion,
        } => {
            let core = product.core_mut();
            if *operator != VimOperator::Yank && core.current_field_is_computed() {
                core.behavior_state.vim_mut().clear_pending_operator();
                return KeyEventOutcome::Consumed(None);
            }
            if !core.behavior_state.vim().has_pending_operator() {
                core.begin_operator_vim(*operator, *count);
            }
            dispatch_action(product, motion)
        }
        EditCommand::Literal(command) => {
            if command.edits_text() && product.core().current_field_is_computed() {
                product.clear_unmatched_pending();
            } else {
                let model = product.row_model();
                if product.core_mut().apply_literal_command(*command, model) {
                    product.note_text_edited();
                }
            }
            KeyEventOutcome::Consumed(None)
        }
    }
}

#[cfg(feature = "keybindings")]
fn interaction_intent(action: &CanvasKeyAction) -> Option<InteractionIntent> {
    match action {
        CanvasKeyAction::MovePrevious => {
            Some(InteractionIntent::Move(InteractionMovement::Previous))
        }
        CanvasKeyAction::MoveNext => Some(InteractionIntent::Move(InteractionMovement::Next)),
        CanvasKeyAction::Select => Some(InteractionIntent::Select),
        CanvasKeyAction::Exit => Some(InteractionIntent::Exit),
        _ => None,
    }
}

#[cfg(feature = "keybindings")]
fn dispatch_action<P: KeybindingProduct>(
    product: &mut P,
    binding: &CountedAction,
) -> KeyEventOutcome {
    if let Some(intent) = interaction_intent(&binding.action) {
        return if product.core_mut().handle_interaction_intent(intent) {
            KeyEventOutcome::Consumed(None)
        } else {
            KeyEventOutcome::NotMatched
        };
    }
    // A computed field the cursor may stop on stays read-only. In fixed-row
    // forms, `o`/`O` navigate to an adjacent field before entering insert mode,
    // so they are allowed to move off a computed field (while `enter_edit_mode`
    // still refuses to enter insert mode if the target field is computed).
    let edits_current_field = binding.action.edits_text()
        && !(product.row_model() == RowModel::Fixed
            && matches!(
                binding.action,
                CanvasKeyAction::OpenLineAbove | CanvasKeyAction::OpenLineBelow
            ));
    if edits_current_field
        && !binding.action.is_multi_cursor_command()
        && product.core().current_field_is_computed()
    {
        product.clear_unmatched_pending();
        return KeyEventOutcome::Consumed(None);
    }

    product
        .core_mut()
        .behavior_state
        .vim_mut()
        .set_dispatch_count(binding.explicit_count);
    let outcome = product.dispatch_product_key_action(&binding.action, binding.count());
    product
        .core_mut()
        .behavior_state
        .vim_mut()
        .set_dispatch_count(None);
    outcome
}

#[cfg(feature = "keybindings")]
fn repeat_last_edit<P: KeybindingProduct>(product: &mut P, count: usize) -> KeyEventOutcome {
    product.core_mut().abandon_sequence();
    let Some(command) = product.core().behavior_state.repeat.last.clone() else {
        return KeyEventOutcome::Consumed(None);
    };
    'repeat: for _ in 0..count {
        let core = product.core();
        if core.current_field_is_computed() {
            break;
        }
        match &command {
            RepeatCommand::Edit(command) if core.mode() == AppMode::Nor => {
                execute_op(product, &InsertOp::Command(command.clone()));
            }
            RepeatCommand::Insert(session)
                if core.mode() == AppMode::Nor || core.mode() == session.start_mode =>
            {
                execute_op(product, &InsertOp::Command(session.entry.clone()));
                for op in &session.ops {
                    if product.core().mode() != AppMode::Ins {
                        break 'repeat;
                    }
                    execute_op(product, op);
                }
                if product.core().mode() == AppMode::Ins {
                    product.core_mut().for_each_cursor(|core| {
                        let _ = core.exit_edit_mode();
                    });
                }
                if product.core().mode() != AppMode::Nor {
                    break;
                }
            }
            _ => break,
        }
    }
    KeyEventOutcome::Consumed(None)
}
