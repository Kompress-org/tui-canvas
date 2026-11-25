// src/editor/multicursor/commands.rs
//! Whole-selection-set multi-cursor commands (Helix and VSCode).

use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::{Position, SelectionSet, SelectionState};
use crate::editor::EditorCore;
use crate::editor::behavior::{KeybindingParadigm, PromptKind};
use crate::editor::features::history::EditKind;
use crate::editor::rows::RowModel;
use crate::keybindings::CanvasKeyAction;

use super::batch::{byte_to_char, is_word_char, occurrence_offsets, segment_position};
use super::diff::{DocState, flat_offset, map_replacement};

impl<D: DataProvider> EditorCore<D> {
    /// Run a command that acts on the whole selection set. Returns whether
    /// the text changed.
    pub(crate) fn dispatch_multicursor_action(
        &mut self,
        action: &CanvasKeyAction,
        count: usize,
        model: RowModel,
    ) -> bool {
        use CanvasKeyAction::*;
        self.break_undo_coalescing();
        let count = count.max(1);
        match action {
            CopySelectionOnNextLine => {
                self.copy_selections_vertically(true, count, model);
                false
            }
            CopySelectionOnPrevLine => {
                self.copy_selections_vertically(false, count, model);
                false
            }
            KeepPrimarySelection => {
                self.clear_secondary_cursors();
                false
            }
            RemovePrimarySelection => {
                self.remove_primary_selection();
                false
            }
            RotateSelectionPrev => {
                self.rotate_primary(false, count);
                false
            }
            RotateSelectionNext => {
                self.rotate_primary(true, count);
                false
            }
            RotateSelectionContentsBackward => self.rotate_selection_contents(false, model),
            RotateSelectionContentsForward => self.rotate_selection_contents(true, model),
            SplitSelectionOnNewlines => {
                self.split_selections_on_newlines(model);
                false
            }
            AlignSelections => self.align_selections(model),
            SelectRegex => self.open_prompt(PromptKind::SelectRegex),
            SplitSelection => self.open_prompt(PromptKind::SplitSelection),
            KeepSelections => self.open_prompt(PromptKind::KeepSelections),
            RemoveSelections => self.open_prompt(PromptKind::RemoveSelections),
            SelectNextOccurrence => {
                self.select_next_occurrence(model);
                false
            }
            EnterHighlightModeBlockwise => {
                self.toggle_block_selection(model);
                false
            }
            _ => false,
        }
    }

    /// Helix `C`/`Alt-C`, VSCode `Ctrl+Alt+Down`/`Ctrl+Alt+Up`: copy every
    /// selection onto the next (previous) line — the next visible, editable
    /// field in a form. The copy of the primary becomes primary.
    pub(crate) fn copy_selections_vertically(&mut self, down: bool, count: usize, model: RowModel) {
        let set = self.selections();
        let fixed_rows: Vec<_> = if model == RowModel::Fixed {
            (0..self.data_provider.field_count())
                .filter(|&row| self.mc_row_usable(row, model))
                .collect()
        } else {
            Vec::new()
        };
        let row_count = match model {
            RowModel::Dynamic => self.data_provider.field_count(),
            RowModel::Fixed => fixed_rows.len(),
        };
        let row_at = |index| match model {
            RowModel::Dynamic => index,
            RowModel::Fixed => fixed_rows[index],
        };
        let mut ranges = set.ranges.clone();
        let mut new_primary = set.primary;
        let skip_short = self.keybinding_paradigm() == KeybindingParadigm::Helix;
        let edit = self.ui_state.current_mode == AppMode::Ins || self.ui_state.selection_half_open;

        for (index, range) in set.iter().enumerate() {
            let start = range.start();
            let end = range.end();
            let (first, after) = match model {
                RowModel::Dynamic => (start.row, end.row + 1),
                RowModel::Fixed => (
                    fixed_rows.partition_point(|&row| row < start.row),
                    fixed_rows.partition_point(|&row| row <= end.row),
                ),
            };
            let height = after - first;
            if height == 0 {
                continue;
            }
            let mut boundary = if down { after } else { first };
            let head_col = if range.active {
                range.head.col
            } else {
                range.ideal_col
            };
            let fits = |row, col| {
                let len = self.mc_row_len(row);
                if edit {
                    len >= col
                } else {
                    len > col || (len == 0 && col == 0)
                }
            };
            let targets_fit = |target| {
                if !skip_short || range.linewise {
                    return true;
                }
                let head = if range.is_forward() {
                    target + height - 1
                } else {
                    target
                };
                let anchor = if range.is_forward() {
                    target
                } else {
                    target + height - 1
                };
                fits(row_at(head), head_col)
                    && (!range.active || fits(row_at(anchor), range.anchor.col))
            };
            for _ in 0..count {
                let target = if down {
                    (boundary..row_count.saturating_sub(height - 1))
                        .find(|&target| targets_fit(target))
                } else {
                    boundary
                        .checked_sub(height)
                        .and_then(|last| (0..=last).rev().find(|&target| targets_fit(target)))
                };
                let Some(target) = target else {
                    break;
                };
                let shift = |pos: Position| {
                    let row = row_at(if pos.row == start.row {
                        target
                    } else {
                        target + height - 1
                    });
                    let len = self.mc_row_len(row);
                    let max = if edit { len } else { len.saturating_sub(1) };
                    Position::new(row, pos.col.min(max))
                };
                let mut copy = *range;
                copy.head = shift(Position::new(range.head.row, head_col));
                copy.anchor = if range.active {
                    shift(range.anchor)
                } else {
                    copy.head
                };
                if range.linewise {
                    copy.anchor.col = 0;
                }
                ranges.push(copy);
                if index == set.primary {
                    new_primary = ranges.len() - 1;
                }
                boundary = if down { target + height } else { target };
            }
        }
        self.install_ranges(ranges, new_primary);
        self.after_multi_cursor_command();
    }

    /// Helix `Alt-,`: drop the primary selection; the next one becomes
    /// primary.
    pub(crate) fn remove_primary_selection(&mut self) {
        let set = self.selections();
        if set.len() <= 1 {
            return;
        }
        let mut ranges = set.ranges.clone();
        ranges.remove(set.primary);
        let primary = set.primary.min(ranges.len() - 1);
        self.install_ranges(ranges, primary);
    }

    /// Helix `(`/`)`: make the previous (next) selection primary, wrapping.
    pub(crate) fn rotate_primary(&mut self, forward: bool, count: usize) {
        let set = self.selections();
        let len = set.len();
        if len <= 1 {
            return;
        }
        let step = count % len;
        let primary = if forward {
            (set.primary + step) % len
        } else {
            (set.primary + len - step) % len
        };
        self.ui_state.install_selections(SelectionSet {
            ranges: set.ranges,
            primary,
        });
    }

    /// Helix `Alt-(`/`Alt-)`: move each selection's text into the previous
    /// (next) selection, wrapping.
    pub(crate) fn rotate_selection_contents(&mut self, forward: bool, model: RowModel) -> bool {
        let set = self.selections();
        let eligible: Vec<_> = set
            .ranges
            .iter()
            .enumerate()
            .filter_map(|(index, range)| {
                let (from, to) = self.range_span(range, model);
                (model == RowModel::Dynamic
                    || (from.row == to.row && self.field_is_editable(from.row)))
                .then_some((index, self.span_text(from, to)))
            })
            .collect();
        let len = eligible.len();
        if len <= 1 {
            return false;
        }
        let edits = (0..len)
            .map(|index| {
                let source = if forward {
                    (index + len - 1) % len
                } else {
                    (index + 1) % len
                };
                (eligible[index].0, eligible[source].1.clone())
            })
            .collect();
        self.replace_ranges(model, edits)
    }

    /// Helix `&`: align each successive selection on a row with its peers.
    pub(crate) fn align_selections(&mut self, model: RowModel) -> bool {
        let set = self.selections();
        let mut rows: Vec<Vec<(usize, usize)>> = Vec::new();
        let mut last_row = None;
        for (index, range) in set.iter().enumerate() {
            let start = range.start();
            if !self.mc_row_usable(start.row, model) {
                continue;
            }
            if last_row != Some(start.row) {
                rows.push(Vec::new());
                last_row = Some(start.row);
            }
            rows.last_mut()
                .expect("the row was added")
                .push((index, start.col));
        }
        let mut offsets = vec![0; rows.len()];
        let mut padding = vec![0; set.len()];
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        for column in 0..columns {
            let starts = rows
                .iter()
                .zip(&offsets)
                .filter_map(|(row, offset)| row.get(column).map(|&(_, start)| start + offset));
            let Some(target) = starts.max() else {
                continue;
            };
            for (row, offset) in rows.iter().zip(&mut offsets) {
                if let Some(&(index, start)) = row.get(column) {
                    let pad = target - (start + *offset);
                    padding[index] = pad;
                    *offset += pad;
                }
            }
        }
        if padding.iter().all(|&pad| pad == 0) {
            return false;
        }
        let before = DocState::capture(&self.data_provider);
        self.record_checkpoint(EditKind::Other);
        let mut ranges = set.ranges;
        for (index, pad) in padding.into_iter().enumerate().rev() {
            if pad == 0 {
                continue;
            }
            let start = ranges[index].start();
            if let Some(end) = self.replace_span(model, start, start, &" ".repeat(pad)) {
                for range in &mut ranges {
                    *range = map_replacement(*range, start, start, end);
                }
            }
        }
        self.break_undo_coalescing();
        if model == RowModel::Fixed {
            self.revalidate_changed_fields(&before);
        }
        self.install_ranges(ranges, set.primary);
        true
    }

    /// Helix `Alt-s`: split every multi-line selection into one selection per
    /// line (per editable field in a form).
    pub(crate) fn split_selections_on_newlines(&mut self, model: RowModel) {
        let set = self.selections();
        let mut ranges = Vec::new();
        let mut primary = None;
        for (index, range) in set.ranges.iter().enumerate() {
            let (from, to) = self.range_span(range, model);
            if from.row == to.row && !range.linewise {
                if index == set.primary {
                    primary = Some(ranges.len());
                }
                ranges.push(*range);
                continue;
            }
            let first_new = ranges.len();
            for row in from.row..=to.row {
                if !self.mc_row_usable(row, model) {
                    continue;
                }
                let start = if row == from.row { from.col } else { 0 };
                let end = if row == to.row {
                    to.col
                } else {
                    self.mc_row_len(row)
                };
                if end <= start && (row == to.row || self.mc_row_len(row) != 0) {
                    continue;
                }
                let mut piece =
                    self.range_for_span(Position::new(row, start), Position::new(row, end));
                if !range.is_forward() {
                    std::mem::swap(&mut piece.anchor, &mut piece.head);
                    piece.ideal_col = piece.head.col;
                }
                if index == set.primary && row == range.head.row {
                    primary = Some(ranges.len());
                }
                ranges.push(piece);
            }
            if ranges.len() == first_new {
                ranges.push(*range);
            }
            if index == set.primary && primary.is_none() {
                primary = Some(if range.is_forward() {
                    ranges.len() - 1
                } else {
                    first_new
                });
            }
        }
        self.install_ranges(ranges, primary.unwrap_or(0));
    }

    /// VSCode `Ctrl+d`: with a bare cursor, select the word under it;
    /// otherwise add the next occurrence of the primary selection's text
    /// (wrapping around the buffer, or across editable fields in a form) as
    /// the new primary selection.
    pub(crate) fn select_next_occurrence(&mut self, model: RowModel) {
        let set = self.selections();
        let primary = *set.primary();
        let (from, to) = self.range_span(&primary, model);
        let collapsed = !primary.active || (from == to);
        if collapsed {
            let row = primary.head.row;
            if !self.mc_row_usable(row, model) {
                return;
            }
            let chars: Vec<char> = self.data_provider.field_value(row).chars().collect();
            let mut col = primary.head.col.min(chars.len());
            if col == chars.len() || !is_word_char(chars[col]) {
                if col > 0 && is_word_char(chars[col - 1]) {
                    col -= 1;
                } else {
                    return;
                }
            }
            let mut start = col;
            while start > 0 && is_word_char(chars[start - 1]) {
                start -= 1;
            }
            let mut end = col + 1;
            while end < chars.len() && is_word_char(chars[end]) {
                end += 1;
            }
            let mut ranges = set.ranges.clone();
            ranges[set.primary] =
                self.range_for_span(Position::new(row, start), Position::new(row, end));
            if self.ui_state.current_mode == AppMode::Nor
                && self.keybinding_paradigm() != KeybindingParadigm::Helix
                && !self.ui_state.selection_half_open
            {
                self.enter_highlight_mode();
            }
            self.install_ranges(ranges, set.primary);
            return;
        }

        let needle = self.span_text(from, to);
        if needle.is_empty() {
            return;
        }
        let needle_len = needle.chars().count();
        let rows = self.data_provider.field_count();
        // Candidate start positions, in search order from the primary's end.
        let candidates: Vec<Position> = match model {
            RowModel::Dynamic => {
                let lines = self.data_provider.capture_content();
                let text = lines.join("\n");
                let start_flat = {
                    let lens: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
                    flat_offset(&lens, 0, to)
                };
                let mut hits: Vec<usize> = occurrence_offsets(&text, &needle)
                    .map(|byte| byte_to_char(&text, byte))
                    .collect();
                hits.sort_by_key(|hit| (*hit < start_flat, *hit));
                hits.into_iter()
                    .map(|hit| segment_position(Position::new(0, 0), &text, hit))
                    .collect()
            }
            RowModel::Fixed => {
                if needle.contains('\n') {
                    return;
                }
                let mut hits = Vec::new();
                for row in 0..rows {
                    if !self.mc_row_usable(row, model) {
                        continue;
                    }
                    let line = self.data_provider.field_value(row);
                    for byte in occurrence_offsets(line, &needle) {
                        hits.push(Position::new(row, byte_to_char(line, byte)));
                    }
                }
                hits.sort_by_key(|hit| (*hit < to, *hit));
                hits
            }
        };
        let inclusive = self.selections_inclusive();
        for start in candidates {
            let end = segment_position(start, &needle, needle_len);
            let candidate = self.range_for_span(start, end);
            if set
                .ranges
                .iter()
                .any(|range| range.overlaps(&candidate, inclusive))
            {
                continue;
            }
            let mut ranges = set.ranges.clone();
            ranges.push(candidate);
            let primary = ranges.len() - 1;
            self.install_ranges(ranges, primary);
            self.after_multi_cursor_command();
            return;
        }
    }

    /// In a form, typing or deleting over a VSCode-style (half-open)
    /// selection replaces it. Returns whether a selection was removed.
    pub(crate) fn delete_half_open_selection_in_field(&mut self, kind: EditKind) -> bool {
        let SelectionState::Characterwise { anchor } = self.ui_state.selection else {
            return false;
        };
        let cursor = self.cursor_pair();
        if anchor.0 != cursor.0 || anchor == cursor || !self.field_is_editable(cursor.0) {
            self.ui_state.selection = SelectionState::None;
            return false;
        }
        let (from, to) = (anchor.1.min(cursor.1), anchor.1.max(cursor.1));
        let line = self.data_provider.field_value(cursor.0);
        let value: String = line
            .chars()
            .take(from)
            .chain(line.chars().skip(to))
            .collect();
        self.record_checkpoint(kind);
        self.ui_state.selection = SelectionState::None;
        self.replace_field_value(cursor.0, value);
        self.ui_state.cursor_pos = from;
        self.ui_state.ideal_cursor_column = from;
        true
    }
}
