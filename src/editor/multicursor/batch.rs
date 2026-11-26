// src/editor/multicursor/batch.rs
//! Reverse-order batch execution, atomic undo, yank merging, and span helpers.

use crate::DataProvider;
use crate::canvas::modes::AppMode;
use crate::canvas::state::{Position, SelectionRange, SelectionSet, SelectionState};
use crate::editor::EditorCore;
use crate::editor::behavior::{
    EditCommand, KeybindingParadigm, PendingCharState, RecordedOp, VimBehaviorState, VimOperator,
    YankRegister,
};
use crate::editor::features::history::EditKind;
use crate::editor::product::KeybindingProduct;
use crate::editor::rows::RowModel;
use crate::keybindings::{CanvasKeyAction, KeyEventOutcome};

use super::block::block_op;
use super::diff::{DocChange, DocState, edit_start, map_replacement};

/// Runs one [`RecordedOp`] for the single loaded cursor.
pub(crate) type CursorRunner<P> = fn(&mut P, &RecordedOp, bool) -> KeyEventOutcome;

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

/// How the other cursors on a row follow a whole-line command that ran once
/// for that row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineFollow {
    /// The row was removed or replaced: they join the cursor that ran.
    Join,
    /// The row moved, was copied or was only read: they keep their columns
    /// and move with it.
    Shift,
}

/// The original rows a whole-line command acts on for one cursor: `lines`
/// rows from `row`.
#[derive(Debug, Clone, Copy)]
struct LineTarget {
    row: usize,
    lines: usize,
    follow: LineFollow,
}

impl LineTarget {
    fn covers(&self, row: usize) -> bool {
        (self.row..self.row.saturating_add(self.lines)).contains(&row)
    }
}

/// The rows `op` acts on as a whole-line command at `range`, or `None` when
/// it is not one. Running such a command once per cursor would repeat it on
/// a row that two cursors share, and the second run would hit whatever row
/// took the first one's place.
fn line_target(
    op: &RecordedOp,
    range: &SelectionRange,
    paradigm: KeybindingParadigm,
    model: RowModel,
) -> Option<LineTarget> {
    use CanvasKeyAction::*;
    let counted = |lines: usize| match model {
        RowModel::Dynamic => lines.max(1),
        RowModel::Fixed => 1,
    };
    let mut row = range.head.row;
    let (lines, follow) = match op {
        RecordedOp::Command(EditCommand::Action(binding)) => match binding.action {
            DeleteLine => (counted(binding.count()), LineFollow::Join),
            ChangeLine => (1, LineFollow::Join),
            // With a selection, VSCode `Ctrl+x` cuts the selection instead.
            CutLine if !range.active => (1, LineFollow::Join),
            JoinLineBelow | JoinLineBelowSelectSpace if paradigm == KeybindingParadigm::Helix => {
                row = range.start().row;
                (1, LineFollow::Shift)
            }
            YankLine | MoveLineUp | MoveLineDown | DuplicateLineUp | DuplicateLineDown
            | JoinLineBelow => (1, LineFollow::Shift),
            _ => return None,
        },
        RecordedOp::Command(EditCommand::VimOperator {
            operator,
            count,
            motion,
        }) if operator.matches_action(&motion.action) => match operator {
            VimOperator::Yank => (1, LineFollow::Shift),
            VimOperator::Delete | VimOperator::Change => (
                counted(count.saturating_mul(motion.count())),
                LineFollow::Join,
            ),
        },
        _ => return None,
    };
    Some(LineTarget { row, lines, follow })
}

/// `op` with its line count replaced by `lines` (`2dd` → `dd`).
fn with_line_count(op: &RecordedOp, lines: usize) -> RecordedOp {
    let mut op = op.clone();
    match &mut op {
        RecordedOp::Command(EditCommand::Action(binding)) => {
            binding.explicit_count = Some(lines);
        }
        RecordedOp::Command(EditCommand::VimOperator { count, motion, .. }) => {
            *count = lines;
            motion.explicit_count = None;
        }
        _ => {}
    }
    op
}

/// `range` moved by the rows its line moved from `from` to `to`.
fn shift_rows(range: SelectionRange, from: usize, to: usize) -> SelectionRange {
    let shift = |pos: Position| Position::new((pos.row + to).saturating_sub(from), pos.col);
    SelectionRange {
        anchor: shift(range.anchor),
        head: shift(range.head),
        ..range
    }
}

/// Route `op` around the per-cursor engine when it must not run once per
/// cursor: Vim visual block, multi-cursor commands, collapsing `Esc`, and the
/// form `Enter` no-op. `None` lets the caller decide between one run and a
/// per-cursor batch.
pub(crate) fn intercept<P: KeybindingProduct>(
    product: &mut P,
    op: &RecordedOp,
    replaying: bool,
    run: CursorRunner<P>,
) -> Option<KeyEventOutcome> {
    if product.core().ui_state.block_anchor.is_some() {
        return Some(block_op(product, op, replaying, run));
    }
    let core = product.core();
    if !core.has_multiple_cursors() {
        return None;
    }
    let paradigm = core.keybinding_paradigm();
    let mode = core.mode();
    match op {
        RecordedOp::Enter if product.row_model() == RowModel::Fixed => {
            Some(KeyEventOutcome::Consumed(None))
        }
        RecordedOp::Command(EditCommand::Action(binding)) => match binding.action {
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
            ref action if is_single_shot(action) => Some(run(product, op, replaying)),
            _ => None,
        },
        _ => None,
    }
}

/// Run `op` once per cursor (see the module docs).
pub(crate) fn execute_batched<P: KeybindingProduct>(
    product: &mut P,
    op: &RecordedOp,
    replaying: bool,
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
    core.begin_history_batch();
    let doc_before = DocState::capture(&core.data_provider);
    let yank_before = core.behavior_state.yank().clone();
    let entries = yank_before.entries().len();
    let paradigm = core.keybinding_paradigm();
    let mut yanked: Vec<Option<YankRegister>> = vec![None; count];
    let mut results: Vec<Option<(Transient, KeyEventOutcome, Option<EditKind>)>> =
        vec![None; count];
    let mut edited_history_kind = None;
    // Whole-line commands already run, with the cursor that ran each.
    let mut line_runs: Vec<(LineTarget, usize)> = Vec::new();

    for index in (0..count).rev() {
        // A whole-line command runs once per original row: a cursor on a
        // row another cursor already ran it for follows that cursor, and a
        // count reaching into such rows stops short of them.
        let mut line_count = None;
        if let Some(mut target) = line_target(op, &set.ranges[index], paradigm, model) {
            if let Some(&(run, runner)) = line_runs.iter().find(|(run, _)| run.covers(target.row))
            {
                let followed = ranges[runner];
                ranges[index] = match run.follow {
                    LineFollow::Join => followed,
                    LineFollow::Shift => shift_rows(
                        set.ranges[index],
                        set.ranges[runner].head.row,
                        followed.head.row,
                    ),
                };
                results[index] = results[runner].clone();
                continue;
            }
            if target.follow == LineFollow::Join
                && let Some(next) = line_runs
                    .iter()
                    .map(|(run, _)| run.row)
                    .filter(|&row| row > target.row)
                    .min()
                && target.row.saturating_add(target.lines) > next
            {
                target.lines = next - target.row;
                line_count = Some(target.lines);
            }
            line_runs.push((target, index));
        }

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
            core.begin_operator_vim(operator.operator, line_count.unwrap_or(operator.count));
        }
        let cursor_op = match op {
            RecordedOp::RegisterText { entries, .. } if entries.len() > 1 => {
                RecordedOp::RegisterText {
                    joined: entries[index % entries.len()].clone(),
                    entries: Vec::new(),
                }
            }
            _ => match line_count {
                Some(lines) => with_line_count(op, lines),
                None => op.clone(),
            },
        };
        let generation = core.behavior_state.yank().generation();
        let before = DocState::capture(&core.data_provider);
        let range = ranges[index];

        let outcome = if block_left.is_some_and(|left| core.mc_row_len(range.head.row) <= left) {
            if matches!(&cursor_op, RecordedOp::Command(EditCommand::Action(binding))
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
                    RecordedOp::Char(_) | RecordedOp::Tab | RecordedOp::RegisterText { .. }
                )
            {
                core.record_checkpoint(EditKind::Insert);
                let padding = " ".repeat(column - range.head.col);
                if let Some(end) = core.replace_span(model, range.head, range.head, &padding) {
                    core.set_cursor_position(end.col);
                }
            }
            product.core_mut().edit_log = Some(Vec::new());
            run(product, &cursor_op, replaying)
        };

        let core = product.core_mut();
        let edit_log = core.edit_log.take().unwrap_or_default();
        let after = core.ui_state.primary_selection();
        ranges[index] = after;
        if core.behavior_state.yank().generation() != generation {
            yanked[index] = core.behavior_state.yank().register().cloned();
        }
        if !edit_log.is_empty() {
            // The run named its exact edits: map the others through each in
            // turn rather than through one diff spanning all of them.
            edited_history_kind = Some(core.history_last_kind);
            for (other, range) in ranges.iter_mut().enumerate() {
                if other != index {
                    for edit in &edit_log {
                        *range = map_replacement(*range, edit.from, edit.to, edit.end);
                    }
                }
            }
        } else {
            let after_doc = DocState::capture(&core.data_provider);
            let start = edit_start(op, range, after.head, model);
            if let Some(change) = DocChange::compute(&before, &after_doc, model, start, after.head)
            {
                edited_history_kind = Some(core.history_last_kind);
                for (other, range) in ranges.iter_mut().enumerate() {
                    if other != index {
                        *range = change.map_range(*range);
                    }
                }
            }
        }
        results[index] = Some((Transient::capture(core), outcome, core.history_last_kind));
    }

    let core = product.core_mut();

    let started_edit = core
        .history_batch
        .take()
        .is_some_and(|batch| batch.started_edit());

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
        .flatten()
        .any(|(_, outcome, _)| matches!(outcome, KeyEventOutcome::Consumed(_)));
    let (state, mut outcome, history_kind) = results[chosen]
        .take()
        .expect("every cursor ran or followed one that did");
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
    pub(super) fn revalidate_changed_fields(&mut self, before: &DocState) {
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

    pub(super) fn after_multi_cursor_command(&mut self) {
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
    pub(super) fn mc_row_len(&self, row: usize) -> usize {
        if row < self.data_provider.field_count() {
            self.data_provider.field_value(row).chars().count()
        } else {
            0
        }
    }

    /// Rows a multi-cursor command may place a cursor on.
    pub(super) fn mc_row_usable(&self, row: usize, model: RowModel) -> bool {
        match model {
            RowModel::Dynamic => row < self.data_provider.field_count(),
            RowModel::Fixed => self.field_is_editable(row),
        }
    }

    /// The half-open `[from, to)` span a range covers under the paradigm's
    /// selection semantics.
    pub(super) fn range_span(
        &self,
        range: &SelectionRange,
        model: RowModel,
    ) -> (Position, Position) {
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

    pub(super) fn span_text(&self, from: Position, to: Position) -> String {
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
    pub(super) fn replace_span(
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
    pub(super) fn replace_ranges(&mut self, model: RowModel, edits: Vec<(usize, String)>) -> bool {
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
    pub(super) fn range_segments(
        &self,
        range: &SelectionRange,
        model: RowModel,
    ) -> Vec<(Position, String)> {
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
    pub(super) fn range_for_span(&self, from: Position, to: Position) -> SelectionRange {
        let head = if self.selections_inclusive() && to != from {
            self.position_before(to)
        } else {
            to
        };
        SelectionRange::new(from, head)
    }
}

/// Walk `text` (starting at `start`) to the position of char `offset`.
pub(super) fn segment_position(start: Position, text: &str, offset: usize) -> Position {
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

/// Turns ascending byte offsets into `text` (which starts at `start`) into
/// positions in one forward pass, so converting every match of a scan costs
/// O(text) in total instead of O(text) per match.
pub(super) struct PosScanner<'a> {
    text: &'a str,
    start: Position,
    byte: usize,
    pos: Position,
}

impl<'a> PosScanner<'a> {
    pub(super) fn new(start: Position, text: &'a str) -> Self {
        Self {
            text,
            start,
            byte: 0,
            pos: start,
        }
    }

    /// The position of the char at `byte` (a char boundary). An offset before
    /// the previous one rescans from the start.
    pub(super) fn advance_to_byte(&mut self, byte: usize) -> Position {
        if byte < self.byte {
            self.byte = 0;
            self.pos = self.start;
        }
        for ch in self.text[self.byte..byte].chars() {
            if ch == '\n' {
                self.pos = Position::new(self.pos.row + 1, 0);
            } else {
                self.pos.col += 1;
            }
        }
        self.byte = byte;
        self.pos
    }
}

pub(super) fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

pub(super) fn occurrence_offsets<'a>(
    text: &'a str,
    needle: &'a str,
) -> impl Iterator<Item = usize> + 'a {
    let advance = needle.chars().next().map_or(1, char::len_utf8);
    std::iter::successors(text.find(needle), move |&found| {
        let next = found + advance;
        text.get(next..)?.find(needle).map(|offset| next + offset)
    })
}
