// src/editor/multicursor/prompt.rs
//! Inline regex prompt (`s`, `S`, `K`, `Alt-K`) shared by forms, inputs, and text areas.

use crate::DataProvider;
use crate::canvas::state::SelectionRange;
use crate::editor::EditorCore;
use crate::editor::behavior::{PendingPrompt, PromptKind};
use crate::editor::product::KeybindingProduct;
use crate::editor::rows::RowModel;
use crate::keybindings::{KeyCode, KeyEventOutcome, KeyModifiers, KeyStroke};

use super::batch::{byte_to_char, segment_position};

impl<D: DataProvider> EditorCore<D> {
    /// Helix `s`/`S`/`K`/`Alt-K` and their prompt: open the inline prompt.
    pub(super) fn open_prompt(&mut self, kind: PromptKind) -> bool {
        self.behavior_state.prompt = Some(PendingPrompt {
            kind,
            input: String::new(),
        });
        false
    }

    /// The inline prompt (`s`, `S`, `K`, `Alt-K`) waiting for its pattern.
    pub fn pending_prompt(&self) -> Option<&PendingPrompt> {
        self.behavior_state.prompt.as_ref()
    }

    /// Feed one key to the open prompt. Returns whether the text changed.
    pub(crate) fn handle_prompt_key(&mut self, stroke: &KeyStroke, model: RowModel) -> bool {
        let Some(prompt) = self.behavior_state.prompt.as_mut() else {
            return false;
        };
        match stroke.code {
            KeyCode::Esc => {
                self.behavior_state.prompt = None;
            }
            KeyCode::Enter => {
                let prompt = self.behavior_state.prompt.take().expect("prompt is open");
                self.apply_selection_regex(prompt.kind, &prompt.input, model);
            }
            KeyCode::Backspace => {
                if prompt.input.pop().is_none() {
                    self.behavior_state.prompt = None;
                }
            }
            KeyCode::Char(ch)
                if !stroke
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                prompt.input.push(ch);
            }
            _ => {}
        }
        false
    }

    /// Run a prompt pattern against every selection. An invalid pattern, or
    /// one that would leave no selection, changes nothing.
    pub(crate) fn apply_selection_regex(
        &mut self,
        kind: PromptKind,
        pattern: &str,
        model: RowModel,
    ) {
        if pattern.is_empty() {
            return;
        }
        let Ok(regex) = regex::Regex::new(pattern) else {
            return;
        };
        let set = self.selections();
        let mut ranges: Vec<SelectionRange> = Vec::new();
        let mut primary = None;
        for (index, range) in set.ranges.iter().enumerate() {
            let first_new = ranges.len();
            let segments = self.range_segments(range, model);
            match kind {
                PromptKind::SelectRegex => {
                    for (start, text) in &segments {
                        for found in regex.find_iter(text) {
                            if found.start() == found.end() {
                                continue;
                            }
                            let from =
                                segment_position(*start, text, byte_to_char(text, found.start()));
                            let to =
                                segment_position(*start, text, byte_to_char(text, found.end()));
                            ranges.push(self.range_for_span(from, to));
                        }
                    }
                }
                PromptKind::SplitSelection => {
                    for (start, text) in &segments {
                        let mut cursor = 0;
                        let char_len = text.chars().count();
                        let mut pieces = Vec::new();
                        for found in regex.find_iter(text) {
                            pieces.push((cursor, byte_to_char(text, found.start())));
                            cursor = byte_to_char(text, found.end());
                        }
                        pieces.push((cursor, char_len));
                        for (a, b) in pieces {
                            if b > a {
                                let from = segment_position(*start, text, a);
                                let to = segment_position(*start, text, b);
                                ranges.push(self.range_for_span(from, to));
                            }
                        }
                    }
                }
                PromptKind::KeepSelections | PromptKind::RemoveSelections => {
                    let matched = segments.iter().any(|(_, text)| regex.is_match(text));
                    if matched == (kind == PromptKind::KeepSelections) {
                        ranges.push(*range);
                    }
                }
            }
            if index == set.primary && ranges.len() > first_new {
                primary = Some(first_new);
            }
        }
        if ranges.is_empty() {
            return;
        }
        let primary = primary.unwrap_or(ranges.len() - 1);
        self.install_ranges(ranges, primary);
        self.after_multi_cursor_command();
    }
}

/// Feed a key to an open inline prompt.
pub(crate) fn prompt_key<P: KeybindingProduct>(
    product: &mut P,
    stroke: &KeyStroke,
) -> KeyEventOutcome {
    let model = product.row_model();
    if product.core_mut().handle_prompt_key(stroke, model) {
        product.note_text_edited();
    }
    KeyEventOutcome::Consumed(None)
}
