// src/textform/state/api.rs
//! TextFormState behavior: construction, events, editing, and rendering.
#[cfg(feature = "crossterm")]
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
#[cfg(feature = "cursor-style")]
use std::io;

#[cfg(feature = "cursor-style")]
use crate::CursorManager;
use crate::canvas::actions::{ActionResult, CanvasAction};
#[cfg(feature = "keybindings")]
use crate::canvas::state::SelectionState;
#[cfg(feature = "gui")]
use crate::gui_utils::{display_cols_up_to, display_width};
use crate::{DataProvider, InteractionIntent, editor::EditorCore};
#[cfg(feature = "gui")]
use ratatui::{layout::Rect, widgets::Block};

#[cfg(feature = "keybindings")]
use crate::{
    editor::{
        behavior::{VimOperator, YankRegister},
        product::handle_product_key_event,
    },
    integration::focus_handoff::{BoundaryExit, key_outcome_for_vertical_navigation},
    keybindings::{CanvasKeyAction, CanvasKeyBindings, KeyEventOutcome, KeyStroke},
};

use super::*;

impl<D: DataProvider> TextFormState<D> {
    pub fn new(data_provider: D) -> Self {
        let fixed_field_count = data_provider.field_count();
        Self {
            // A form is a fixed-row buffer: its dispatch calls the `fixed`
            // row operations (clear/overwrite slots) rather than the `dynamic`
            // ones a text area uses.
            core: EditorCore::new(data_provider),
            fixed_field_count,
        }
    }

    pub fn with_provider(data_provider: D) -> Self {
        Self::new(data_provider)
    }

    pub fn core(&self) -> &EditorCore<D> {
        &self.core
    }

    pub fn fixed_field_count(&self) -> usize {
        self.fixed_field_count
    }

    pub(super) fn sync_fixed_rows(&mut self) {
        let actual = self.core.data_provider().field_count();
        self.fixed_field_count = actual;
        self.core
            .clamp_current_field_to_count(self.fixed_field_count);
    }

    fn with_fixed_rows<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.sync_fixed_rows();
        let result = f(self);
        self.sync_fixed_rows();
        result
    }

    #[cfg(feature = "crossterm")]
    pub fn handle_event(&mut self, event: Event) -> TextFormEventOutcome {
        self.with_fixed_rows(|this| match event {
            Event::Key(key) => this.input(key),
            Event::Paste(text) => this.paste(&text),
            _ => TextFormEventOutcome::Ignored,
        })
    }

    pub fn paste(&mut self, text: &str) -> TextFormEventOutcome {
        self.with_fixed_rows(|this| {
            let filtered: String = text
                .chars()
                .filter(|&ch| ch != '\n' && ch != '\r')
                .collect();

            if filtered.is_empty() {
                return TextFormEventOutcome::Ignored;
            }

            this.core.enter_edit_mode();
            let _ = this.core.insert_text(&filtered);
            TextFormEventOutcome::Handled
        })
    }

    #[cfg(feature = "crossterm")]
    pub fn input(&mut self, key: KeyEvent) -> TextFormEventOutcome {
        self.with_fixed_rows(|this| {
            if key.kind != KeyEventKind::Press {
                return TextFormEventOutcome::Ignored;
            }

            match (key.code, key.modifiers) {
                (KeyCode::Enter, _) => this.enter_next_field_or_submit(),
                (KeyCode::Tab, _) => {
                    let _ = this.core.next_field();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::BackTab, _) => {
                    let _ = this.core.prev_field();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Backspace, _) => {
                    let _ = this.core.delete_backward();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Delete, _) => {
                    let _ = this.core.delete_forward();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Left, m) if m.contains(KeyModifiers::CONTROL) => {
                    this.core.move_word_prev();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Right, m) if m.contains(KeyModifiers::CONTROL) => {
                    this.core.move_word_next();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Left, _) => {
                    let _ = this.core.move_left();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Right, _) => {
                    let _ = this.core.move_right();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Up, _) => {
                    let _ = this.core.move_up();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Down, _) => {
                    let _ = this.core.move_down();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Home, _) | (KeyCode::Char('a'), KeyModifiers::CONTROL) => {
                    this.core.move_line_start();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::End, _) | (KeyCode::Char('e'), KeyModifiers::CONTROL) => {
                    this.core.move_line_end();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Char('b'), KeyModifiers::ALT) => {
                    this.core.move_word_prev();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Char('f'), KeyModifiers::ALT) => {
                    this.core.move_word_next();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Char('e'), KeyModifiers::ALT) => {
                    this.core.move_word_end();
                    TextFormEventOutcome::Handled
                }
                (KeyCode::Esc, _) => {
                    if this.core.mode() == crate::canvas::modes::AppMode::Ins {
                        let _ = this.core.exit_edit_mode();
                        TextFormEventOutcome::Handled
                    } else {
                        TextFormEventOutcome::Ignored
                    }
                }
                (KeyCode::Char(c), m)
                    if !m.contains(KeyModifiers::CONTROL) && !m.contains(KeyModifiers::ALT) =>
                {
                    this.core.enter_edit_mode();
                    let _ = this.core.insert_char(c);
                    TextFormEventOutcome::Handled
                }
                _ => TextFormEventOutcome::Ignored,
            }
        })
    }

    #[cfg(feature = "keybindings")]
    pub fn handle_key_stroke(&mut self, stroke: KeyStroke) -> KeyEventOutcome {
        self.with_fixed_rows(|this| handle_product_key_event(this, stroke))
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    pub fn handle_key_event(&mut self, evt: KeyEvent) -> KeyEventOutcome {
        match KeyStroke::from_crossterm(evt) {
            Some(stroke) => self.handle_key_stroke(stroke),
            None => KeyEventOutcome::NotMatched,
        }
    }

    #[cfg(feature = "cursor-style")]
    pub fn update_cursor_style(&self) -> io::Result<()> {
        CursorManager::update_for_mode(self.core.mode())
    }

    #[cfg(not(feature = "cursor-style"))]
    pub fn update_cursor_style(&self) -> std::io::Result<()> {
        Ok(())
    }

    #[cfg(feature = "gui")]
    pub fn cursor(&self, area: Rect, block: Option<&Block<'_>>) -> (u16, u16) {
        let inner = if let Some(block) = block {
            block.inner(area)
        } else {
            area
        };
        let provider = self.core.data_provider();
        let label_width = (0..provider.field_count())
            .map(|index| display_width(provider.field_name(index)))
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let row = self.core.current_field() as u16;
        let current_text = self.core.current_text();
        let cursor_cols = display_cols_up_to(current_text, self.core.display_cursor_position());

        (
            inner
                .x
                .saturating_add(label_width)
                .saturating_add(cursor_cols),
            inner.y.saturating_add(row),
        )
    }

    #[cfg(feature = "keybindings")]
    pub fn use_keybinding_preset(
        &mut self,
        preset: crate::keybindings::BuiltinCanvasKeybindingPreset,
    ) {
        self.core.set_keybinding_preset(preset);
    }

    #[cfg(feature = "keybindings")]
    pub fn set_keybindings(&mut self, keybindings: CanvasKeyBindings) {
        self.core.set_keybindings(keybindings);
    }

    pub fn clear_current_field(&mut self) {
        self.with_fixed_rows(|this| this.core.set_current_field_value(String::new()))
    }

    pub fn clear_field(&mut self, field_index: usize) {
        self.with_fixed_rows(|this| {
            if field_index < this.fixed_field_count {
                this.core.set_field_value(field_index, String::new());
            }
        })
    }

    pub fn clear_current_and_following_fields(&mut self, count: usize) {
        self.with_fixed_rows(|this| {
            if this.fixed_field_count == 0 {
                return;
            }

            let start = this.core.current_field();
            let end = start
                .saturating_add(count.max(1))
                .saturating_sub(1)
                .min(this.fixed_field_count - 1);
            this.clear_field_range(start, end);
        })
    }

    #[cfg(feature = "keybindings")]
    fn selected_fixed_field_values(&self, start: usize, end: usize) -> Vec<String> {
        if self.fixed_field_count == 0 || start > end {
            return Vec::new();
        }

        let end = end.min(self.fixed_field_count - 1);
        (start..=end)
            .map(|field_index| {
                self.core
                    .data_provider()
                    .field_value(field_index)
                    .to_string()
            })
            .collect()
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn yank_current_and_following_fields(&mut self, count: usize) {
        if self.fixed_field_count == 0 {
            return;
        }

        let start = self.core.current_field();
        let end = start
            .saturating_add(count.max(1))
            .saturating_sub(1)
            .min(self.fixed_field_count - 1);
        let lines = self.selected_fixed_field_values(start, end);
        if !lines.is_empty() {
            self.core.behavior_state.yank_mut().set_line_register(lines);
        }
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn cut_current_and_following_fields(&mut self, count: usize) {
        self.yank_current_and_following_fields(count);
        self.clear_current_and_following_fields(count);
    }

    fn clear_field_indices(&mut self, fields: &[usize]) {
        if self.fixed_field_count == 0 || fields.is_empty() {
            return;
        }
        let editable: Vec<usize> = fields
            .iter()
            .copied()
            .filter(|&i| i < self.fixed_field_count && self.core.field_is_editable(i))
            .collect();
        if editable.is_empty() {
            return;
        }

        self.core
            .record_checkpoint(crate::editor::features::history::EditKind::Other);
        let current = self.core.current_field();
        for field_index in editable {
            self.core.replace_field_value(field_index, String::new());
            if field_index == current {
                self.core.set_cursor_raw(0);
            }
        }
    }

    fn clear_field_range(&mut self, start: usize, end: usize) {
        if self.fixed_field_count == 0 {
            return;
        }

        let start = start.min(self.fixed_field_count - 1);
        let end = end.min(self.fixed_field_count - 1);
        if start > end {
            return;
        }

        let fields: Vec<usize> = (start..=end)
            .filter(|&i| self.core.field_is_visible(i))
            .collect();
        self.clear_field_indices(&fields);
    }

    #[cfg(feature = "keybindings")]
    fn field_char_len(&self, field_index: usize) -> usize {
        self.core
            .data_provider()
            .field_value(field_index)
            .chars()
            .count()
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn delete_selection_helix(&mut self, yank: bool, count: usize) {
        for _ in 0..count.max(1) {
            if !self.core.delete_selection_once_fixed(yank) {
                break;
            }
        }
        self.core.finish_helix_selection_edit();
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn change_selection_helix(&mut self, yank: bool, count: usize) {
        let cursor = (self.core.current_field(), self.core.cursor_position());
        let start = match self.core.selection_state() {
            SelectionState::Characterwise { anchor } => Some((*anchor).min(cursor)),
            _ => None,
        };
        for _ in 0..count.max(1) {
            if !self.core.delete_selection_once_fixed(yank) {
                break;
            }
        }
        self.core.enter_edit_mode();
        // Normal mode clamped the cursor onto the last char; insert where the
        // selection started, even when that is past the remaining text.
        if let Some(start) = start
            && self.core.current_field() == start.0
        {
            let len = self.field_char_len(start.0);
            self.core.set_cursor_raw(start.1.min(len));
            self.core.ui_state.ideal_cursor_column = start.1.min(len);
        }
    }

    #[cfg(feature = "keybindings")]
    fn character_paste_position_helix(&self, after: bool) -> (usize, usize) {
        match self.core.selection_state() {
            SelectionState::Characterwise { anchor } => {
                let cursor = (self.core.current_field(), self.core.cursor_position());
                let start = (*anchor).min(cursor);
                let end = (*anchor).max(cursor);
                if after {
                    (end.0, end.1.saturating_add(1))
                } else {
                    start
                }
            }
            _ => {
                let field = self.core.current_field();
                let len = self.field_char_len(field);
                let cursor = self.core.cursor_position().min(len);
                if after {
                    (field, cursor.saturating_add(1).min(len))
                } else {
                    (field, cursor)
                }
            }
        }
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn paste_register_helix(&mut self, after: bool, count: usize) {
        let Some(register) = self.core.behavior_state.yank().register().cloned() else {
            return;
        };

        match register {
            YankRegister::Lines(lines) => {
                // Paste below the selection's last field (`p`) or into its
                // first (`P`), whichever way the selection was made.
                if !self.core.keybinding_paradigm().is_helix() {
                    let at = self.core.current_field();
                    self.core.paste_lines_fixed(at, after, count, lines);
                    return;
                }
                let (start, end) = self.core.selection_endpoints();
                let at = if after { end.0 } else { start.0 };
                if let Some((first, last)) = self.core.paste_lines_fixed(at, after, count, lines) {
                    self.core.select_pasted_lines_helix(first, last);
                }
            }
            YankRegister::Text(lines) => {
                let text = if self.core.keybinding_paradigm().is_helix() {
                    lines.join("\n").repeat(count.max(1))
                } else {
                    crate::editor::rows::repeated_text(&lines, count)
                };
                if text.is_empty() || self.fixed_field_count == 0 {
                    return;
                }
                let (field, col) = self.character_paste_position_helix(after);
                if field >= self.fixed_field_count {
                    return;
                }
                let (pasted_start, pasted_end) = self.core.insert_text_fixed(field, col, &text);
                if self.core.keybinding_paradigm().is_helix() {
                    self.core.select_pasted_text_helix(pasted_start, pasted_end);
                } else {
                    let _ = self.core.transition_to_field(pasted_end.0);
                    self.core.set_cursor_position(pasted_end.1);
                }
            }
        }
    }

    pub fn change_current_field(&mut self) {
        self.with_fixed_rows(|this| {
            this.core.set_current_field_value(String::new());
            this.core.enter_edit_mode();
        })
    }

    pub fn delete_to_field_end(&mut self) {
        self.with_fixed_rows(|this| {
            let cursor = this.core.cursor_position();
            let text = this.core.current_text();
            let end = EditorCore::<D>::char_to_byte_index(text, cursor);
            if end == text.len() {
                return;
            }
            this.core.set_current_field_value(text[..end].to_owned());
            this.core.set_cursor_position(cursor);
        })
    }

    pub fn execute(&mut self, action: CanvasAction) -> ActionResult {
        self.with_fixed_rows(|this| match action {
            CanvasAction::OpenLineBelow => {
                let _ = this.core.open_line_below();
                ActionResult::Success
            }
            CanvasAction::OpenLineAbove => {
                let _ = this.core.open_line_above();
                ActionResult::Success
            }
            other => this.core.execute(other),
        })
    }

    pub fn handle_interaction_intent(&mut self, intent: InteractionIntent) -> bool {
        self.with_fixed_rows(|this| this.core.handle_interaction_intent(intent))
    }

    pub fn undo(&mut self) -> bool {
        self.with_fixed_rows(|this| this.core.undo())
    }

    pub fn redo(&mut self) -> bool {
        self.with_fixed_rows(|this| this.core.redo())
    }

    #[cfg(feature = "crossterm")]
    fn enter_next_field_or_submit(&mut self) -> TextFormEventOutcome {
        if self
            .core
            .last_navigable_field()
            .map_or(true, |last| self.core.current_field() >= last)
        {
            TextFormEventOutcome::Submitted
        } else {
            let _ = self.core.next_field();
            TextFormEventOutcome::Handled
        }
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn move_next_field_count(&mut self, count: usize) {
        for _ in 0..count {
            let _ = self.core.next_field();
        }
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn move_prev_field_count(&mut self, count: usize) {
        for _ in 0..count {
            let _ = self.core.prev_field();
        }
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn execute_canvas_key_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
    ) -> KeyEventOutcome {
        let Some(canvas_action) = action.to_canvas_action() else {
            return KeyEventOutcome::NotMatched;
        };

        let boundary = match action {
            CanvasKeyAction::MoveUp | CanvasKeyAction::PrevField => Some(BoundaryExit::Top),
            CanvasKeyAction::MoveDown | CanvasKeyAction::NextField => Some(BoundaryExit::Bottom),
            _ => None,
        };
        let before_field = self.core.current_field();
        let before_cursor = self.core.cursor_position();

        let mut result = ActionResult::Success;
        for _ in 0..count {
            result = self.execute(canvas_action.clone());
        }

        if let Some(boundary) = boundary {
            // A cursor move within the same field also counts as movement: with
            // field-wrap, j/k walk the wrapped visual rows of the active field
            // without changing fields, and that must not read as a boundary exit.
            let moved = self.core.current_field() != before_field
                || self.core.cursor_position() != before_cursor;
            return key_outcome_for_vertical_navigation(moved, boundary);
        }

        match result {
            ActionResult::Success => KeyEventOutcome::Consumed(None),
            ActionResult::Message(msg) | ActionResult::Error(msg) => {
                KeyEventOutcome::Consumed(Some(msg))
            }
        }
    }

    #[cfg(feature = "keybindings")]
    pub(super) fn apply_operator_motion_vim(
        &mut self,
        action: &CanvasKeyAction,
        motion_count: usize,
    ) -> KeyEventOutcome {
        let Some(pending) = self.core.behavior_state.vim().pending_operator() else {
            return self.execute_canvas_key_action(action, motion_count);
        };

        let total = pending.count.saturating_mul(motion_count.max(1)).max(1);

        // `f`/`t`/`F`/`T` and text-object prefixes (`i`/`a`) need a trailing
        // literal character: arm the capture and keep the operator armed.
        if self.core.arm_vim_operator_pending_char(action, total) {
            return KeyEventOutcome::Consumed(None);
        }

        self.core.behavior_state.vim_mut().clear_pending_operator();

        // Doubled operator (`dd`, `cc`, `yy`) → linewise on `total` visible
        // fields from the anchor. Mismatched pairs (`dy`, `cd`, `yd`) cancel.
        if pending.operator.matches_action(action) {
            let visible = self.core.visible_field_indices();
            if let Some(pos) = visible.iter().position(|&i| i == pending.anchor.0) {
                let end_pos = pos
                    .saturating_add(total)
                    .saturating_sub(1)
                    .min(visible.len() - 1);
                let fields = &visible[pos..=end_pos];
                self.apply_linewise_operator_on_fields(pending.operator, fields);
            }
            return KeyEventOutcome::Consumed(None);
        }

        let visible = self.core.visible_field_indices();
        let linewise_span = if let Some(anchor_pos) =
            visible.iter().position(|&i| i == pending.anchor.0)
        {
            match action {
                CanvasKeyAction::MoveUp => {
                    // Relative: abort if already at the first visible field.
                    (anchor_pos > 0).then(|| anchor_pos.saturating_sub(total)..=anchor_pos)
                }
                CanvasKeyAction::MoveDown => {
                    // Relative: abort if already at the last visible field.
                    let last = visible.len().saturating_sub(1);
                    (anchor_pos < last)
                        .then(|| anchor_pos..=anchor_pos.saturating_add(total).min(last))
                }
                CanvasKeyAction::MoveFirstLine => {
                    let target_field = self
                        .core
                        .counted_goto_line()
                        .unwrap_or(0)
                        .min(self.fixed_field_count.saturating_sub(1));
                    let target_pos = visible.iter().position(|&i| i >= target_field).unwrap_or(0);
                    Some(anchor_pos.min(target_pos)..=anchor_pos.max(target_pos))
                }
                CanvasKeyAction::MoveLastLine => {
                    let last = visible.len().saturating_sub(1);
                    let target_pos = match self.core.counted_goto_line() {
                        Some(target_field) => visible
                            .iter()
                            .position(|&i| i >= target_field)
                            .unwrap_or(last),
                        None => last,
                    };
                    Some(anchor_pos.min(target_pos)..=anchor_pos.max(target_pos))
                }
                _ => None,
            }
        } else {
            None
        };

        if let Some(span) = linewise_span {
            self.apply_linewise_operator_on_fields(pending.operator, &visible[span]);
            return KeyEventOutcome::Consumed(None);
        }

        if matches!(action, CanvasKeyAction::MoveUp | CanvasKeyAction::MoveDown) {
            return KeyEventOutcome::Consumed(None);
        }

        self.core
            .apply_fixed_operator_motion_vim(pending, action, total);
        KeyEventOutcome::Consumed(None)
    }

    #[cfg(feature = "keybindings")]
    fn apply_linewise_operator_on_fields(&mut self, operator: VimOperator, fields: &[usize]) {
        if fields.is_empty() {
            return;
        }
        let lines: Vec<String> = fields
            .iter()
            .map(|&field_index| {
                self.core
                    .data_provider()
                    .field_value(field_index)
                    .to_string()
            })
            .collect();
        self.core.behavior_state.yank_mut().set_line_register(lines);
        match operator {
            VimOperator::Delete => self.clear_field_indices(fields),
            VimOperator::Change => {
                self.clear_field_indices(fields);
                self.core.enter_edit_mode();
            }
            VimOperator::Yank => {}
        }
    }
}
