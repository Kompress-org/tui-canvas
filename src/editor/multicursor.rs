// src/editor/multicursor.rs
//! Multi-cursor / multi-selection execution, shared by every editor surface
//! (text area: [`RowModel::Dynamic`]; text form and text input:
//! [`RowModel::Fixed`]).
//!
//! The editor's single-cursor commands stay the source of truth for what a key
//! does. With several cursors, the engine runs a command once per cursor:
//!
//! 1. Each [`SelectionRange`] is loaded into the single-cursor state
//!    (`current_field`, `cursor_pos`, `ideal_cursor_column`, `selection`) and the
//!    command runs exactly as it would for one cursor. Per-key transient state
//!    (mode, count, pending operator, pending literal) is reset to its
//!    pre-command value before every run, so all cursors see the same command.
//! 2. Cursors run in reverse document order. After every run the document
//!    before and after is diffed and every *other* range is mapped through the
//!    change, so same-row edits shift columns to the right and text-area edits
//!    that add or remove line breaks shift rows below. In a form each field is
//!    diffed on its own: an edit in one field never moves cursors in another.
//! 3. Only one undo checkpoint survives (holding every cursor), yanks are
//!    collected into one register entry per cursor, and the resulting ranges
//!    are clamped, sorted and coalesced (keeping the primary).
//!
//! Commands that act on the selection set as a whole — spawning cursors,
//! combining or reshaping selections, Vim visual block, the inline regex
//! prompt — live here as well.

use std::borrow::Cow;

use ropey::{Rope, RopeSlice};

use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::{Position, SelectionRange, SelectionSet, SelectionState};
use crate::editor::EditorCore;
use crate::editor::behavior::{
    EditCommand, InsertOp, KeybindingParadigm, PendingCharState, PendingPrompt, PromptKind,
    VimBehaviorState, YankRegister,
};
use crate::editor::features::history::{EditKind, HistoryBatch};
use crate::editor::product::KeybindingProduct;
use crate::editor::rows::RowModel;
use crate::keybindings::{CanvasKeyAction, KeyCode, KeyEventOutcome, KeyModifiers, KeyStroke};

/// Runs one [`InsertOp`] for the single loaded cursor.
pub(crate) type CursorRunner<P> = fn(&mut P, &InsertOp) -> KeyEventOutcome;

// ---------------------------------------------------------------------------
// Document snapshots and coordinate mapping
// ---------------------------------------------------------------------------

/// The document before or after one cursor's run. A rope-backed provider is
/// captured in O(1) (copy-on-write); others copy their field values.
enum DocState {
    Rope(Rope),
    Lines(Vec<String>),
}

fn stripped_line(rope: &Rope, index: usize) -> RopeSlice<'_> {
    let line = rope.line(index);
    let len = line.len_chars();
    if len > 0 && line.char(len - 1) == '\n' {
        line.slice(..len - 1)
    } else {
        line
    }
}

impl DocState {
    fn capture(provider: &impl DataProvider) -> Self {
        match provider.rope() {
            Some(rope) => Self::Rope(rope.clone()),
            None => Self::Lines(provider.capture_content()),
        }
    }

    fn line_count(&self) -> usize {
        match self {
            Self::Rope(rope) => rope.len_lines().max(1),
            Self::Lines(lines) => lines.len(),
        }
    }

    fn line(&self, index: usize) -> Cow<'_, str> {
        match self {
            Self::Rope(rope) => {
                if index < rope.len_lines() {
                    Cow::Owned(stripped_line(rope, index).to_string())
                } else {
                    Cow::Borrowed("")
                }
            }
            Self::Lines(lines) => Cow::Borrowed(lines.get(index).map_or("", String::as_str)),
        }
    }

    fn line_eq(&self, index: usize, other: &Self, other_index: usize) -> bool {
        match (self, other) {
            (Self::Rope(a), Self::Rope(b))
                if index < a.len_lines() && other_index < b.len_lines() =>
            {
                stripped_line(a, index) == stripped_line(b, other_index)
            }
            _ => self.line(index) == other.line(other_index),
        }
    }

    fn same_instance(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Rope(a), Self::Rope(b)) if a.is_instance(b))
    }
}

/// A single contiguous change inside a char sequence: `prefix` chars kept,
/// `old_mid` chars replaced by `new_mid` chars, the rest kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CharDiff {
    prefix: usize,
    old_mid: usize,
    new_mid: usize,
}

impl CharDiff {
    /// Diff `old` against `new`. The common prefix is capped at `cap` (where
    /// the editing cursor was) so a change inside a run of identical chars is
    /// attributed to the cursor's position rather than to the end of the run.
    fn compute(old: &[char], new: &[char], cap: usize) -> Option<Self> {
        if old == new {
            return None;
        }
        let shortest = old.len().min(new.len());
        let prefix = old
            .iter()
            .zip(new)
            .take(shortest.min(cap))
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take(shortest - prefix)
            .take_while(|(a, b)| a == b)
            .count();
        Some(Self {
            prefix,
            old_mid: old.len() - prefix - suffix,
            new_mid: new.len() - prefix - suffix,
        })
    }

    fn map(&self, index: usize) -> usize {
        if index < self.prefix {
            index
        } else if index >= self.prefix + self.old_mid {
            index - self.old_mid + self.new_mid
        } else {
            self.prefix + (index - self.prefix).min(self.new_mid)
        }
    }
}

/// How one cursor's run changed the document, as a position mapping.
enum DocChange {
    /// Form fields changed in place; each entry is one changed field.
    Fixed(Vec<(usize, CharDiff)>),
    /// A text area region `top..old_end` (old rows) became `top..top +
    /// new_lens.len()` (new rows); rows below shift by the row delta.
    Dynamic {
        top: usize,
        old_end: usize,
        old_lens: Vec<usize>,
        new_lens: Vec<usize>,
        diff: Option<CharDiff>,
    },
}

fn flat_offset(lens: &[usize], first_row: usize, pos: Position) -> usize {
    if pos.row < first_row {
        return 0;
    }
    let local = pos.row - first_row;
    if local >= lens.len() {
        return lens.iter().sum::<usize>() + lens.len().saturating_sub(1);
    }
    lens[..local].iter().sum::<usize>() + local + pos.col.min(lens[local])
}

impl DocChange {
    fn compute(
        before: &DocState,
        after: &DocState,
        model: RowModel,
        edit_start: Position,
        head_after: Position,
    ) -> Option<Self> {
        if before.same_instance(after) {
            return None;
        }
        let old_count = before.line_count();
        let new_count = after.line_count();
        match model {
            RowModel::Fixed => {
                let mut changes = Vec::new();
                for row in 0..old_count.min(new_count) {
                    if before.line_eq(row, after, row) {
                        continue;
                    }
                    let old: Vec<char> = before.line(row).chars().collect();
                    let new: Vec<char> = after.line(row).chars().collect();
                    let cap = match (edit_start.row == row, head_after.row == row) {
                        (true, true) => edit_start.col.min(head_after.col),
                        (true, false) => edit_start.col,
                        (false, true) => head_after.col,
                        (false, false) => usize::MAX,
                    };
                    if let Some(diff) = CharDiff::compute(&old, &new, cap) {
                        changes.push((row, diff));
                    }
                }
                (!changes.is_empty()).then_some(Self::Fixed(changes))
            }
            RowModel::Dynamic => {
                let shortest = old_count.min(new_count);
                let row_cap = edit_start.row;
                let mut top = 0;
                while top < shortest && top < row_cap && before.line_eq(top, after, top) {
                    top += 1;
                }
                let mut bottom = 0;
                while bottom < shortest - top
                    && before.line_eq(old_count - 1 - bottom, after, new_count - 1 - bottom)
                {
                    bottom += 1;
                }
                if top + bottom == old_count && old_count == new_count {
                    return None;
                }
                let old_end = old_count - bottom;
                let new_end = new_count - bottom;
                let old_lines: Vec<String> = (top..old_end)
                    .map(|row| before.line(row).into_owned())
                    .collect();
                let new_lines: Vec<String> = (top..new_end)
                    .map(|row| after.line(row).into_owned())
                    .collect();
                let old_lens: Vec<usize> = old_lines.iter().map(|l| l.chars().count()).collect();
                let new_lens: Vec<usize> = new_lines.iter().map(|l| l.chars().count()).collect();
                let old_flat: Vec<char> = old_lines.join("\n").chars().collect();
                let new_flat: Vec<char> = new_lines.join("\n").chars().collect();
                let cap = flat_offset(&old_lens, top, edit_start)
                    .min(flat_offset(&new_lens, top, head_after));
                let diff = CharDiff::compute(&old_flat, &new_flat, cap);
                Some(Self::Dynamic {
                    top,
                    old_end,
                    old_lens,
                    new_lens,
                    diff,
                })
            }
        }
    }

    fn map(&self, pos: Position) -> Position {
        match self {
            Self::Fixed(changes) => changes
                .iter()
                .find(|(row, _)| *row == pos.row)
                .map_or(pos, |(_, diff)| Position::new(pos.row, diff.map(pos.col))),
            Self::Dynamic {
                top,
                old_end,
                old_lens,
                new_lens,
                diff,
            } => {
                if pos.row < *top {
                    return pos;
                }
                if pos.row >= *old_end {
                    return Position::new(pos.row - old_end + top + new_lens.len(), pos.col);
                }
                let flat = flat_offset(old_lens, *top, pos);
                let mut mapped = diff.map_or(flat, |diff| diff.map(flat));
                if new_lens.is_empty() {
                    return Position::new(*top, 0);
                }
                let mut row = 0;
                while row + 1 < new_lens.len() && mapped > new_lens[row] {
                    mapped -= new_lens[row] + 1;
                    row += 1;
                }
                Position::new(top + row, mapped.min(new_lens[row]))
            }
        }
    }

    fn map_range(&self, range: SelectionRange) -> SelectionRange {
        let head = self.map(range.head);
        let anchor = if range.active {
            self.map(range.anchor)
        } else {
            head
        };
        let ideal_col = if head == range.head {
            range.ideal_col
        } else {
            head.col
        };
        SelectionRange {
            anchor,
            head,
            ideal_col,
            ..range
        }
    }
}

fn map_replacement(
    range: SelectionRange,
    from: Position,
    to: Position,
    end: Position,
) -> SelectionRange {
    let map = |pos: Position| {
        if pos < from {
            pos
        } else if pos < to {
            from
        } else if pos.row == to.row {
            Position::new(end.row, end.col + pos.col - to.col)
        } else {
            Position::new(end.row + pos.row - to.row, pos.col)
        }
    };
    let head = map(range.head);
    SelectionRange {
        anchor: if range.active {
            map(range.anchor)
        } else {
            head
        },
        head,
        ideal_col: if head == range.head {
            range.ideal_col
        } else {
            head.col
        },
        ..range
    }
}

// ---------------------------------------------------------------------------
// Per-key transient state
// ---------------------------------------------------------------------------

/// The per-key state every cursor's run must start from: mode, count,
/// pending operator and pending literal.
#[derive(Clone)]
struct Transient {
    mode: AppMode,
    vim: VimBehaviorState,
    pending: PendingCharState,
}

impl Transient {
    fn capture<D: DataProvider>(core: &EditorCore<D>) -> Self {
        Self {
            mode: core.ui_state.current_mode,
            vim: core.behavior_state.vim().clone(),
            pending: core.behavior_state.pending().clone(),
        }
    }

    fn restore<D: DataProvider>(&self, core: &mut EditorCore<D>) {
        core.ui_state.current_mode = self.mode;
        *core.behavior_state.vim_mut() = self.vim.clone();
        *core.behavior_state.pending_mut() = self.pending.clone();
    }
}

// ---------------------------------------------------------------------------
// Batch execution
// ---------------------------------------------------------------------------

/// Actions that run once for the whole editor even with several cursors.
fn is_single_shot(action: &CanvasKeyAction) -> bool {
    use CanvasKeyAction::*;
    action.is_multi_cursor_command()
        || matches!(
            action,
            Undo | Redo
                | ViewCenter
                | ViewTop
                | ViewBottom
                | ViewScrollDown
                | ViewScrollUp
                | EnterDecider
                | OpenSuggestions
                | ClearSearch
                | SearchSelection
        )
}

/// Route `op` around the per-cursor engine when it must not run once per
/// cursor: Vim visual block, multi-cursor commands, collapsing `Esc`, and the
/// form `Enter` no-op. `None` lets the caller decide between one run and a
/// per-cursor batch.
pub(crate) fn intercept<P: KeybindingProduct>(
    product: &mut P,
    op: &InsertOp,
    run: CursorRunner<P>,
) -> Option<KeyEventOutcome> {
    if product.core().ui_state.block_anchor.is_some() {
        return Some(block_op(product, op, run));
    }
    let core = product.core();
    if !core.has_multiple_cursors() {
        return None;
    }
    let paradigm = core.keybinding_paradigm();
    let mode = core.mode();
    match op {
        InsertOp::Enter if product.row_model() == RowModel::Fixed => {
            Some(KeyEventOutcome::Consumed(None))
        }
        InsertOp::Command(EditCommand::Action(binding)) => match binding.action {
            CanvasKeyAction::Exit
                if (mode == AppMode::Ins
                    && matches!(
                        paradigm,
                        KeybindingParadigm::Vscode | KeybindingParadigm::Emacs
                    ))
                    || (mode == AppMode::Nor && paradigm == KeybindingParadigm::Vim) =>
            {
                product.core_mut().clear_secondary_cursors();
                Some(KeyEventOutcome::Consumed(None))
            }
            ref action if is_single_shot(action) => Some(run(product, op)),
            _ => None,
        },
        _ => None,
    }
}

/// Run `op` once per cursor (see the module docs).
pub(crate) fn execute_batched<P: KeybindingProduct>(
    product: &mut P,
    op: &InsertOp,
    run: CursorRunner<P>,
) -> KeyEventOutcome {
    let model = product.row_model();
    let core = product.core_mut();
    let set = core.selections();
    let count = set.len();
    let primary = set.primary_index();
    let mut ranges = set.ranges.clone();
    let transient = Transient::capture(core);
    let block_left = core.block_columns().map(|(left, _)| left);
    let append_column = core
        .ui_state
        .block_append_column
        .take()
        .filter(|_| transient.mode == AppMode::Ins);
    let history_kind_before = core.history_last_kind;
    if core.history_enabled {
        core.history_batch = Some(HistoryBatch {
            snapshot: Some(core.snapshot_now()),
        });
    }
    let doc_before = DocState::capture(&core.data_provider);
    let yank_before = core.behavior_state.yank().clone();
    let entries = yank_before.entries().len();
    let mut yanked: Vec<Option<YankRegister>> = vec![None; count];
    let mut results = Vec::with_capacity(count);
    let mut edited_history_kind = None;

    for index in (0..count).rev() {
        let core = product.core_mut();
        transient.restore(core);
        core.history_last_kind = history_kind_before;
        let mut yank = yank_before.clone();
        yank.set_suppress_clipboard(true);
        if entries > 1 {
            yank.select_entry(Some(index % entries));
        }
        *core.behavior_state.yank_mut() = yank;
        core.ui_state.load_range(ranges[index]);
        if let Some(operator) = core.behavior_state.vim().pending_operator() {
            core.begin_operator_vim(operator.operator, operator.count);
        }
        let cursor_op = match op {
            InsertOp::RegisterText { entries, .. } if entries.len() > 1 => InsertOp::RegisterText {
                joined: entries[index % entries.len()].clone(),
                entries: Vec::new(),
            },
            _ => op.clone(),
        };
        let generation = core.behavior_state.yank().generation();
        let before = DocState::capture(&core.data_provider);
        let range = ranges[index];

        let outcome = if block_left.is_some_and(|left| core.mc_row_len(range.head.row) <= left) {
            if matches!(&cursor_op, InsertOp::Command(EditCommand::Action(binding))
                if binding.action == CanvasKeyAction::ChangeSelection)
                && core.field_is_editable(range.head.row)
                && block_left == Some(core.mc_row_len(range.head.row))
            {
                core.set_mode(AppMode::Ins);
                core.set_cursor_position(core.mc_row_len(range.head.row));
            }
            KeyEventOutcome::Consumed(None)
        } else {
            if let Some(column) = append_column.filter(|&column| column > range.head.col)
                && matches!(
                    cursor_op,
                    InsertOp::Char(_) | InsertOp::Tab | InsertOp::RegisterText { .. }
                )
            {
                core.record_checkpoint(EditKind::Insert);
                let padding = " ".repeat(column - range.head.col);
                if let Some(end) = core.replace_span(model, range.head, range.head, &padding) {
                    core.set_cursor_position(end.col);
                }
            }
            run(product, &cursor_op)
        };

        let core = product.core_mut();
        let after = core.ui_state.primary_selection();
        ranges[index] = after;
        if core.behavior_state.yank().generation() != generation {
            yanked[index] = core.behavior_state.yank().register().cloned();
        }
        let after_doc = DocState::capture(&core.data_provider);
        let start = edit_start(op, range, after.head, model);
        if let Some(change) = DocChange::compute(&before, &after_doc, model, start, after.head) {
            edited_history_kind = Some(core.history_last_kind);
            for (other, range) in ranges.iter_mut().enumerate() {
                if other != index {
                    *range = change.map_range(*range);
                }
            }
        }
        results.push((Transient::capture(core), outcome, core.history_last_kind));
    }

    let core = product.core_mut();

    let started_edit = core
        .history_batch
        .take()
        .is_some_and(|batch| batch.snapshot.is_none());

    // One register entry per cursor that yanked, in document order.
    let mut yank = yank_before;
    yank.set_suppress_clipboard(false);
    if yanked.iter().any(Option::is_some) {
        yank.set_entries(yanked.into_iter().flatten().collect());
    }
    *core.behavior_state.yank_mut() = yank;

    // The mode after the command is the primary's, unless the primary sat on
    // a read-only field that refused it.
    let editable: Vec<_> = (0..count)
        .map(|index| {
            let row = set.ranges[index].head.row;
            core.field_is_editable(ranges[index].head.row)
                && block_left.is_none_or(|left| doc_before.line(row).chars().count() >= left)
        })
        .collect();
    let chosen = if editable[primary] {
        primary
    } else {
        (0..count).find(|index| editable[*index]).unwrap_or(primary)
    };
    let consumed = results
        .iter()
        .any(|(_, outcome, _)| matches!(outcome, KeyEventOutcome::Consumed(_)));
    let (state, mut outcome, history_kind) = results.swap_remove(count - 1 - chosen);
    state.restore(core);
    core.history_last_kind =
        if started_edit && transient.mode != AppMode::Ins && state.mode == AppMode::Ins {
            Some(EditKind::Insert)
        } else if state.mode == transient.mode {
            edited_history_kind.unwrap_or(history_kind)
        } else {
            history_kind
        };
    if outcome == KeyEventOutcome::NotMatched && consumed {
        outcome = KeyEventOutcome::Consumed(None);
    }

    if model == RowModel::Fixed {
        core.revalidate_changed_fields(&doc_before);
    }
    core.ui_state.block_anchor = None;
    core.ui_state.block_to_eol = false;
    let mut primary = primary;
    if block_left.is_some() && state.mode == AppMode::Ins {
        let mut index = 0;
        let mut kept = 0;
        ranges.retain(|_| {
            let keep = editable[index];
            if index == chosen {
                primary = kept;
            }
            index += 1;
            kept += usize::from(keep);
            keep
        });
    }
    core.install_ranges(ranges, primary);
    if transient.mode != AppMode::Nor {
        core.collapse_vim_cursors_in_normal_mode();
    }
    core.after_multi_cursor_command();
    outcome
}

fn edit_start(op: &InsertOp, range: SelectionRange, head: Position, model: RowModel) -> Position {
    use CanvasKeyAction::*;

    let start = range.start();
    if model == RowModel::Fixed {
        return start;
    }
    match op {
        InsertOp::Command(EditCommand::Action(binding)) => match binding.action {
            OpenLineBelow => Position::new(range.head.row + 1, 0),
            AddNewlineBelow => Position::new(range.end().row + 1, 0),
            OpenLineAbove | AddNewlineAbove => Position::new(start.row, 0),
            DeleteLine | CutLine => Position::new(start.row, 0),
            _ => start.min(head),
        },
        InsertOp::Command(EditCommand::VimOperator { count, motion, .. }) => match motion.action {
            OperatorDelete | OperatorChange | OperatorYank | MoveDown => {
                Position::new(start.row, 0)
            }
            MoveUp => Position::new(
                start
                    .row
                    .saturating_sub(count.saturating_mul(motion.count())),
                0,
            ),
            MoveFirstLine | MoveLastLine if motion.explicit_count.is_some() => {
                Position::new(start.row.min(motion.count() - 1), 0)
            }
            MoveFirstLine => Position::new(0, 0),
            MoveLastLine => Position::new(start.row, 0),
            _ => start.min(head),
        },
        _ if range.linewise => Position::new(start.row, 0),
        _ => start.min(head),
    }
}

impl<D: DataProvider> EditorCore<D> {
    /// Whether selections include their head char (Helix/Vim) rather than
    /// being half-open (VSCode/Emacs).
    pub(crate) fn selections_inclusive(&self) -> bool {
        !self.ui_state.selection_half_open
    }

    /// Clamp, sort and coalesce `ranges`, then make them the selection set
    /// with `ranges[primary]` primary.
    pub(crate) fn install_ranges(&mut self, ranges: Vec<SelectionRange>, primary: usize) {
        if ranges.is_empty() {
            return;
        }
        let edit = self.ui_state.current_mode == AppMode::Ins || self.ui_state.selection_half_open;
        let field_count = self.data_provider.field_count();
        let ranges: Vec<SelectionRange> = ranges
            .into_iter()
            .map(|range| self.clamp_range_for_mode(range, field_count, edit))
            .collect();
        let primary = primary.min(ranges.len() - 1);
        let mut set = SelectionSet { ranges, primary };
        set.normalize(self.selections_inclusive());
        self.ui_state.install_selections(set);
    }

    fn clamp_range_for_mode(
        &self,
        range: SelectionRange,
        field_count: usize,
        edit: bool,
    ) -> SelectionRange {
        let mut range = self.clamp_range(range, field_count);
        if !edit && !(range.active && self.keybinding_paradigm() == KeybindingParadigm::Helix) {
            let clamp = |pos: Position| {
                let len = self.data_provider.field_value(pos.row).chars().count();
                Position::new(pos.row, pos.col.min(len.saturating_sub(1)))
            };
            range.head = clamp(range.head);
            range.anchor = if range.active {
                clamp(range.anchor)
            } else {
                range.head
            };
        }
        range
    }

    /// Re-run field validation on every form field whose value differs from
    /// `before` (single-cursor edits validate as they go; a multi-cursor
    /// command may write fields the primary cursor never visited).
    fn revalidate_changed_fields(&mut self, before: &DocState) {
        #[cfg(feature = "validation")]
        {
            let after = DocState::capture(&self.data_provider);
            if before.same_instance(&after) {
                return;
            }
            for row in 0..before.line_count().min(after.line_count()) {
                if !before.line_eq(row, &after, row) {
                    let _ = self.validate_field(row);
                }
            }
        }
        #[cfg(not(feature = "validation"))]
        let _ = before;
    }

    fn collapse_vim_cursors_in_normal_mode(&mut self) {
        if self.keybinding_paradigm() == KeybindingParadigm::Vim
            && self.ui_state.current_mode == AppMode::Nor
            && self.ui_state.block_anchor.is_none()
            && self.ui_state.selection_set.len() > 1
        {
            let first = self.selections().ranges[0];
            self.ui_state
                .install_selections(SelectionSet::single(first.collapsed()));
            self.ui_state.selection = SelectionState::None;
        }
    }

    fn after_multi_cursor_command(&mut self) {
        #[cfg(feature = "suggestions")]
        if self.has_multiple_cursors() && self.is_suggestions_open() {
            self.dismiss_suggestions();
        }
    }

    /// Run `f` once per cursor with that cursor loaded, for commands that
    /// move cursors or change mode without editing text.
    pub(crate) fn for_each_cursor(&mut self, mut f: impl FnMut(&mut Self)) {
        let set = self.selections();
        if set.len() <= 1 {
            f(self);
            return;
        }
        let transient = Transient::capture(self);
        let mut ranges = set.ranges.clone();
        let mut final_state = None;
        for (index, range) in ranges.iter_mut().enumerate() {
            transient.restore(self);
            self.ui_state.load_range(*range);
            f(self);
            *range = self.ui_state.primary_selection();
            if index == set.primary {
                final_state = Some(Transient::capture(self));
            }
        }
        if let Some(state) = final_state {
            state.restore(self);
        }
        self.install_ranges(ranges, set.primary);
        self.collapse_vim_cursors_in_normal_mode();
        self.after_multi_cursor_command();
    }
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

impl<D: DataProvider> EditorCore<D> {
    fn mc_row_len(&self, row: usize) -> usize {
        if row < self.data_provider.field_count() {
            self.data_provider.field_value(row).chars().count()
        } else {
            0
        }
    }

    /// Rows a multi-cursor command may place a cursor on.
    fn mc_row_usable(&self, row: usize, model: RowModel) -> bool {
        match model {
            RowModel::Dynamic => row < self.data_provider.field_count(),
            RowModel::Fixed => self.field_is_editable(row),
        }
    }

    /// The half-open `[from, to)` span a range covers under the paradigm's
    /// selection semantics.
    fn range_span(&self, range: &SelectionRange, model: RowModel) -> (Position, Position) {
        let inclusive = self.selections_inclusive();
        if range.linewise {
            let start = range.start();
            let last = range.end().row;
            return (start, Position::new(last, self.mc_row_len(last)));
        }
        let start = range.start();
        let end = range.end();
        if !range.active && !inclusive {
            return (start, start);
        }
        if inclusive {
            let len = self.mc_row_len(end.row);
            if model == RowModel::Dynamic
                && range.active
                && end.col == len
                && end.row + 1 < self.data_provider.field_count()
            {
                return (start, Position::new(end.row + 1, 0));
            }
            (start, Position::new(end.row, (end.col + 1).min(len)))
        } else {
            (start, end)
        }
    }

    fn span_text(&self, from: Position, to: Position) -> String {
        let mut out = String::new();
        for row in from.row
            ..=to
                .row
                .min(self.data_provider.field_count().saturating_sub(1))
        {
            if row > from.row {
                out.push('\n');
            }
            let first = if row == from.row { from.col } else { 0 };
            let line = self.data_provider.field_value(row);
            let len = line.chars().count();
            let last = if row == to.row { to.col.min(len) } else { len };
            out.extend(line.chars().skip(first).take(last.saturating_sub(first)));
        }
        out
    }

    /// Replace the half-open span `[from, to)` with `text`, returning the
    /// position just past the inserted text. A form only edits inside one
    /// editable field and drops line breaks.
    fn replace_span(
        &mut self,
        model: RowModel,
        from: Position,
        to: Position,
        text: &str,
    ) -> Option<Position> {
        match model {
            RowModel::Fixed => {
                if from.row != to.row || !self.field_is_editable(from.row) {
                    return None;
                }
                let text: String = text.chars().filter(|c| *c != '\n').collect();
                let line = self.data_provider.field_value(from.row);
                let value: String = line
                    .chars()
                    .take(from.col)
                    .chain(text.chars())
                    .chain(line.chars().skip(to.col))
                    .collect();
                if value != line {
                    self.replace_field_value(from.row, value);
                }
                Some(Position::new(from.row, from.col + text.chars().count()))
            }
            RowModel::Dynamic => {
                let head: String = self
                    .data_provider
                    .field_value(from.row)
                    .chars()
                    .take(from.col)
                    .collect();
                let tail: String = self
                    .data_provider
                    .field_value(to.row)
                    .chars()
                    .skip(to.col)
                    .collect();
                let joined = format!("{head}{text}{tail}");
                let rows: Vec<String> = joined.split('\n').map(str::to_string).collect();
                let inserted = format!("{head}{text}");
                let end_row = from.row + inserted.matches('\n').count();
                let end_col = inserted.rsplit('\n').next().unwrap_or("").chars().count();
                self.splice_rows_dynamic(from.row, to.row - from.row + 1, rows);
                Some(Position::new(end_row, end_col))
            }
        }
    }

    /// Apply `edits` (`(range index, replacement text)`) in reverse document
    /// order as one undo step, selecting each replacement and mapping every
    /// other range through each change.
    fn replace_ranges(&mut self, model: RowModel, edits: Vec<(usize, String)>) -> bool {
        let set = self.selections();
        let mut ranges = set.ranges.clone();
        let inclusive = self.selections_inclusive();
        let mut recorded = false;
        let doc_before = DocState::capture(&self.data_provider);
        let mut edits = edits;
        edits.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
        for (index, text) in edits {
            let range = ranges[index];
            let (from, to) = self.range_span(&range, model);
            if self.span_text(from, to) == text {
                continue;
            }
            if model == RowModel::Fixed && (from.row != to.row || !self.field_is_editable(from.row))
            {
                continue;
            }
            if !recorded {
                self.break_undo_coalescing();
                self.record_checkpoint(EditKind::Other);
                recorded = true;
            }
            let Some(end) = self.replace_span(model, from, to, &text) else {
                continue;
            };
            for (other, other_range) in ranges.iter_mut().enumerate() {
                if other != index {
                    *other_range = map_replacement(*other_range, from, to, end);
                }
            }
            let last = if inclusive && end != from {
                self.position_before(end)
            } else {
                end
            };
            let mut replaced = SelectionRange::new(from, last);
            if !range.is_forward() {
                std::mem::swap(&mut replaced.anchor, &mut replaced.head);
            }
            replaced.ideal_col = replaced.head.col;
            replaced.active = range.active || from != last;
            ranges[index] = replaced;
        }
        if recorded {
            self.break_undo_coalescing();
            if model == RowModel::Fixed {
                self.revalidate_changed_fields(&doc_before);
            }
            self.install_ranges(ranges, set.primary);
        }
        recorded
    }

    /// The char position just before `pos` (crossing a row boundary).
    fn position_before(&self, pos: Position) -> Position {
        if pos.col > 0 {
            Position::new(pos.row, pos.col - 1)
        } else if pos.row > 0 {
            let row = pos.row - 1;
            Position::new(row, self.mc_row_len(row))
        } else {
            pos
        }
    }

    /// The text segments of a range a regex runs over: the whole span in a
    /// text area, one segment per editable field in a form.
    fn range_segments(&self, range: &SelectionRange, model: RowModel) -> Vec<(Position, String)> {
        let (from, to) = self.range_span(range, model);
        match model {
            RowModel::Dynamic => vec![(from, self.span_text(from, to))],
            RowModel::Fixed => (from.row..=to.row)
                .filter(|row| self.mc_row_usable(*row, model))
                .map(|row| {
                    let first = if row == from.row { from.col } else { 0 };
                    let last = if row == to.row {
                        to.col
                    } else {
                        self.mc_row_len(row)
                    };
                    let start = Position::new(row, first);
                    (start, self.span_text(start, Position::new(row, last)))
                })
                .collect(),
        }
    }

    /// A range covering the half-open span `[from, to)` under the paradigm's
    /// selection semantics.
    fn range_for_span(&self, from: Position, to: Position) -> SelectionRange {
        let head = if self.selections_inclusive() && to != from {
            self.position_before(to)
        } else {
            to
        };
        SelectionRange::new(from, head)
    }
}

/// Walk `text` (starting at `start`) to the position of char `offset`.
fn segment_position(start: Position, text: &str, offset: usize) -> Position {
    let mut pos = start;
    for ch in text.chars().take(offset) {
        if ch == '\n' {
            pos = Position::new(pos.row + 1, 0);
        } else {
            pos.col += 1;
        }
    }
    pos
}

fn byte_to_char(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn occurrence_offsets<'a>(text: &'a str, needle: &'a str) -> impl Iterator<Item = usize> + 'a {
    let advance = needle.chars().next().map_or(1, char::len_utf8);
    std::iter::successors(text.find(needle), move |&found| {
        let next = found + advance;
        text.get(next..)?.find(needle).map(|offset| next + offset)
    })
}

// ---------------------------------------------------------------------------
// Multi-cursor commands
// ---------------------------------------------------------------------------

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

    /// Helix `s`/`S`/`K`/`Alt-K` and their prompt: open the inline prompt.
    fn open_prompt(&mut self, kind: PromptKind) -> bool {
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

// ---------------------------------------------------------------------------
// Vim visual block
// ---------------------------------------------------------------------------

impl<D: DataProvider> EditorCore<D> {
    fn block_columns(&self) -> Option<(usize, usize)> {
        let (_, anchor) = self.ui_state.block_anchor?;
        let head = self.ui_state.ideal_cursor_column;
        Some(if self.ui_state.block_to_eol {
            (anchor, head)
        } else {
            (anchor.min(head), anchor.max(head))
        })
    }

    /// `Ctrl-v`: enter visual-block mode (or leave it).
    pub(crate) fn toggle_block_selection(&mut self, model: RowModel) {
        if self.ui_state.block_anchor.is_some() {
            self.end_block_selection();
            self.exit_highlight_mode();
            return;
        }
        self.clear_secondary_cursors();
        let anchor = if self.ui_state.current_mode == AppMode::Sel {
            match self.ui_state.selection {
                SelectionState::Characterwise { anchor } => anchor,
                SelectionState::Linewise { anchor_field } => (anchor_field, self.cursor_position()),
                SelectionState::None => self.cursor_pair(),
            }
        } else {
            let cursor = self.cursor_pair();
            self.enter_highlight_mode();
            cursor
        };
        if self.ui_state.current_mode != AppMode::Sel {
            return;
        }
        self.ui_state.block_anchor = Some(anchor);
        self.ui_state.block_to_eol = false;
        self.rebuild_block_selection(model);
    }

    pub(crate) fn end_block_selection(&mut self) {
        self.ui_state.block_anchor = None;
        self.ui_state.block_to_eol = false;
        self.ui_state.collapse_to_primary();
    }

    /// Re-derive one selection per row from the block anchor and the cursor.
    pub(crate) fn rebuild_block_selection(&mut self, model: RowModel) {
        let Some(anchor) = self.ui_state.block_anchor else {
            return;
        };
        let head = self.cursor_pair();
        let ideal = self.ui_state.ideal_cursor_column;
        let to_eol = self.ui_state.block_to_eol;
        let (r0, r1) = (anchor.0.min(head.0), anchor.0.max(head.0));
        let (c0, c1) = self.block_columns().expect("block has an anchor");
        let forward = to_eol || ideal >= anchor.1;
        let mut ranges = Vec::new();
        let mut primary = 0;
        for row in r0..=r1 {
            if row != head.0 && !self.mc_row_usable(row, model) {
                continue;
            }
            let len = self.mc_row_len(row);
            if row != head.0 && len < c0 {
                continue;
            }
            let last = if to_eol {
                len.saturating_sub(1)
            } else {
                c1.min(len.saturating_sub(1))
            };
            let first = c0.min(last);
            let (a, h) = if forward {
                (first, last)
            } else {
                (last, first)
            };
            let mut range = if len <= c0 {
                SelectionRange::cursor(Position::new(row, len))
            } else {
                SelectionRange::new(Position::new(row, a), Position::new(row, h))
            };
            if row == head.0 {
                range.ideal_col = ideal;
                primary = ranges.len();
            }
            ranges.push(range);
        }
        let mut set = SelectionSet { ranges, primary };
        set.normalize(true);
        self.ui_state.install_selections(set);
    }

    /// Block `I`/`A`: a bare cursor at the block's left edge (or past its
    /// right edge) on every row, in insert mode.
    fn block_insert(&mut self, append: bool) {
        let Some(anchor) = self.ui_state.block_anchor else {
            return;
        };
        let head = self.cursor_pair();
        let (c0, c1) = self.block_columns().expect("block has an anchor");
        let to_eol = self.ui_state.block_to_eol;
        let mut cursors = Vec::new();
        for row in anchor.0.min(head.0)..=anchor.0.max(head.0) {
            let len = self.mc_row_len(row);
            if !self.field_is_editable(row) {
                continue;
            }
            let col = if append {
                if to_eol { len } else { c1 + 1 }
            } else {
                if len < c0 {
                    continue;
                }
                c0
            };
            let mut range = SelectionRange::cursor(Position::new(row, col.min(len)));
            range.ideal_col = col;
            cursors.push(range);
        }
        self.ui_state.block_anchor = None;
        self.ui_state.block_to_eol = false;
        if cursors.is_empty() {
            self.ui_state.collapse_to_primary();
            self.exit_highlight_mode();
            return;
        }
        self.ui_state.selection = SelectionState::None;
        self.ui_state.load_range(cursors[0]);
        self.set_mode(AppMode::Ins);
        self.ui_state.block_append_column = (append && !to_eol).then_some(c1 + 1);
        self.ui_state.selection = SelectionState::None;
        self.install_ranges(cursors, 0);
    }

    fn shift_block(&mut self, model: RowModel, right: bool, count: usize) -> bool {
        let (left, _) = self.block_columns().expect("block has an anchor");
        let set = self.selections();
        let width = 4 * count;
        let edits: Vec<_> = set
            .iter()
            .filter_map(|range| {
                let row = range.head.row;
                if !self.mc_row_usable(row, model) || left >= self.mc_row_len(row) {
                    return None;
                }
                let from = Position::new(row, left);
                let removed = if right {
                    0
                } else {
                    self.data_provider
                        .field_value(row)
                        .chars()
                        .skip(left)
                        .take(width)
                        .take_while(|ch| matches!(ch, ' ' | '\t'))
                        .count()
                };
                (right || removed > 0).then_some((from, Position::new(row, left + removed)))
            })
            .collect();
        let changed = !edits.is_empty();
        if changed {
            self.record_checkpoint(EditKind::Other);
            let before = DocState::capture(&self.data_provider);
            let padding = if right {
                " ".repeat(width)
            } else {
                String::new()
            };
            for (from, to) in edits {
                self.replace_span(model, from, to, &padding);
            }
            if model == RowModel::Fixed {
                self.revalidate_changed_fields(&before);
            }
        }
        let first = set.ranges[0];
        self.ui_state
            .install_selections(SelectionSet::single(first.collapsed()));
        self.end_block_selection();
        self.exit_highlight_mode();
        self.set_cursor_position(left);
        changed
    }
}

/// Visual-block routing: motions move the block's corner, edits run once per
/// block row, `I`/`A` start a multi-cursor insert, `Esc` leaves the block.
fn block_op<P: KeybindingProduct>(
    product: &mut P,
    op: &InsertOp,
    run: CursorRunner<P>,
) -> KeyEventOutcome {
    use CanvasKeyAction::*;
    let model = product.row_model();
    let action = match op {
        InsertOp::Command(EditCommand::Action(binding)) => Some(binding.action.clone()),
        _ => None,
    };
    let arming = matches!(
        action,
        Some(
            ReplaceChar
                | SurroundAdd
                | SurroundDelete
                | SurroundReplace
                | OperatorDelete
                | OperatorChange
                | OperatorYank
                | FindNextChar
                | FindPrevChar
                | TillNextChar
                | TillPrevChar
        )
    );
    let edits = !arming
        && match op {
            InsertOp::Command(EditCommand::Action(binding)) => {
                binding.action.edits_text() || binding.action == YankSelection
            }
            InsertOp::Command(EditCommand::Literal(command)) => command.edits_text(),
            InsertOp::Command(EditCommand::VimOperator { .. }) => true,
            _ => false,
        };

    match action {
        Some(Exit | ExitHighlightMode | EnterHighlightModeBlockwise) => {
            let core = product.core_mut();
            core.end_block_selection();
            core.exit_highlight_mode();
            KeyEventOutcome::Consumed(None)
        }
        Some(EnterHighlightMode | EnterHighlightModeLinewise) => {
            let core = product.core_mut();
            let anchor = core.ui_state.block_anchor;
            core.end_block_selection();
            if let Some(anchor) = anchor {
                core.ui_state.selection = SelectionState::Characterwise { anchor };
            }
            run(product, op)
        }
        Some(Undo | Redo) => {
            product.core_mut().end_block_selection();
            run(product, op)
        }
        Some(EnterEditModeLineStart) => {
            product.core_mut().block_insert(false);
            KeyEventOutcome::Consumed(None)
        }
        Some(EnterEditModeLineEnd) => {
            product.core_mut().block_insert(true);
            KeyEventOutcome::Consumed(None)
        }
        Some(IndentSelection | UnindentSelection) => {
            let InsertOp::Command(EditCommand::Action(binding)) = op else {
                unreachable!();
            };
            if product.core_mut().shift_block(
                model,
                action == Some(IndentSelection),
                binding.count(),
            ) {
                product.note_text_edited();
            }
            KeyEventOutcome::Consumed(None)
        }
        _ if edits => {
            let outcome = execute_batched(product, op, run);
            let core = product.core_mut();
            if core.ui_state.current_mode == AppMode::Sel {
                let first = core.selections().ranges[0];
                core.ui_state
                    .install_selections(SelectionSet::single(first.collapsed()));
                core.exit_highlight_mode();
                core.ui_state.collapse_to_primary();
            }
            outcome
        }
        _ => {
            let core = product.core_mut();
            let anchor = core.ui_state.block_anchor.expect("block mode is active");
            let to_eol = core.ui_state.block_to_eol;
            core.ui_state.collapse_to_primary();
            core.ui_state.selection = SelectionState::Characterwise { anchor };
            let outcome = run(product, op);
            let core = product.core_mut();
            if core.ui_state.current_mode != AppMode::Sel || core.ui_state.block_anchor.is_none() {
                core.ui_state.block_anchor = None;
                core.ui_state.block_to_eol = false;
                core.ui_state.collapse_to_primary();
                return outcome;
            }
            core.ui_state.block_to_eol = match action {
                Some(MoveLineEnd) => true,
                Some(
                    MoveUp | MoveDown | MoveFirstLine | MoveLastLine | NextField | PrevField
                    | MoveHalfPageUp | MoveHalfPageDown | MovePageUp | MovePageDown
                    | GotoCountedLine,
                ) => to_eol,
                _ => false,
            };
            core.rebuild_block_selection(model);
            outcome
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_diff_attributes_insert_inside_a_run_to_the_cursor() {
        let old: Vec<char> = "aaaa".chars().collect();
        let new: Vec<char> = "aaaaa".chars().collect();
        let diff = CharDiff::compute(&old, &new, 1).unwrap();
        assert_eq!(
            diff,
            CharDiff {
                prefix: 1,
                old_mid: 0,
                new_mid: 1
            }
        );
        assert_eq!(diff.map(0), 0);
        assert_eq!(diff.map(3), 4);
    }

    #[test]
    fn char_diff_collapses_positions_inside_a_deletion() {
        let old: Vec<char> = "abcdef".chars().collect();
        let new: Vec<char> = "abf".chars().collect();
        let diff = CharDiff::compute(&old, &new, usize::MAX).unwrap();
        assert_eq!(diff.map(3), 2);
        assert_eq!(diff.map(5), 2);
        assert_eq!(diff.map(1), 1);
    }

    #[test]
    fn dynamic_change_shifts_rows_after_a_split() {
        let before = DocState::Lines(vec!["abcd".into(), "xy".into()]);
        let after = DocState::Lines(vec!["ab".into(), "cd".into(), "xy".into()]);
        let change = DocChange::compute(
            &before,
            &after,
            RowModel::Dynamic,
            Position::new(0, 2),
            Position::new(1, 0),
        )
        .unwrap();
        assert_eq!(change.map(Position::new(0, 3)), Position::new(1, 1));
        assert_eq!(change.map(Position::new(1, 1)), Position::new(2, 1));
        assert_eq!(change.map(Position::new(0, 1)), Position::new(0, 1));
    }

    #[test]
    fn fixed_change_never_moves_other_fields() {
        let before = DocState::Lines(vec!["abc".into(), "def".into()]);
        let after = DocState::Lines(vec!["aXbc".into(), "def".into()]);
        let change = DocChange::compute(
            &before,
            &after,
            RowModel::Fixed,
            Position::new(0, 1),
            Position::new(0, 2),
        )
        .unwrap();
        assert_eq!(change.map(Position::new(0, 2)), Position::new(0, 3));
        assert_eq!(change.map(Position::new(1, 2)), Position::new(1, 2));
    }
}
