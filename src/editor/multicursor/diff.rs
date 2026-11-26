// src/editor/multicursor/diff.rs
//! Document snapshots and position mapping across single-cursor edits.

use std::borrow::Cow;

use ropey::{Rope, RopeSlice};

use crate::DataProvider;
use crate::canvas::state::{Position, SelectionRange};
use crate::editor::behavior::{EditCommand, RecordedOp};
use crate::editor::rows::RowModel;
use crate::keybindings::CanvasKeyAction;

/// The document before or after one cursor's run. A rope-backed provider is
/// captured in O(1) (copy-on-write); others copy their field values.
pub(super) enum DocState {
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
    pub(super) fn capture(provider: &impl DataProvider) -> Self {
        match provider.rope() {
            Some(rope) => Self::Rope(rope.clone()),
            None => Self::Lines(provider.capture_content()),
        }
    }

    pub(super) fn line_count(&self) -> usize {
        match self {
            Self::Rope(rope) => rope.len_lines().max(1),
            Self::Lines(lines) => lines.len(),
        }
    }

    pub(super) fn line(&self, index: usize) -> Cow<'_, str> {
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

    pub(super) fn line_eq(&self, index: usize, other: &Self, other_index: usize) -> bool {
        match (self, other) {
            (Self::Rope(a), Self::Rope(b))
                if index < a.len_lines() && other_index < b.len_lines() =>
            {
                stripped_line(a, index) == stripped_line(b, other_index)
            }
            _ => self.line(index) == other.line(other_index),
        }
    }

    pub(super) fn same_instance(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Rope(a), Self::Rope(b)) if a.is_instance(b))
    }
}

/// A single contiguous change inside a char sequence: `prefix` chars kept,
/// `old_mid` chars replaced by `new_mid` chars, the rest kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CharDiff {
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
pub(super) enum DocChange {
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

pub(super) fn flat_offset(lens: &[usize], first_row: usize, pos: Position) -> usize {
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
    pub(super) fn compute(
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
                let (old_flat, new_flat, old_lens, new_lens) =
                    if old_count == new_count && old_end == top + 1 {
                        // One row changed in place: diff it directly.
                        let old: Vec<char> = before.line(top).chars().collect();
                        let new: Vec<char> = after.line(top).chars().collect();
                        let (old_len, new_len) = (old.len(), new.len());
                        (old, new, vec![old_len], vec![new_len])
                    } else {
                        let old_lines: Vec<String> = (top..old_end)
                            .map(|row| before.line(row).into_owned())
                            .collect();
                        let new_lines: Vec<String> = (top..new_end)
                            .map(|row| after.line(row).into_owned())
                            .collect();
                        (
                            old_lines.join("\n").chars().collect(),
                            new_lines.join("\n").chars().collect(),
                            old_lines.iter().map(|l| l.chars().count()).collect(),
                            new_lines.iter().map(|l| l.chars().count()).collect(),
                        )
                    };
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

    pub(super) fn map_range(&self, range: SelectionRange) -> SelectionRange {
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

pub(super) fn map_replacement(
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

pub(super) fn edit_start(
    op: &RecordedOp,
    range: SelectionRange,
    head: Position,
    model: RowModel,
) -> Position {
    use CanvasKeyAction::*;

    let start = range.start();
    if model == RowModel::Fixed {
        return start;
    }
    match op {
        RecordedOp::Command(EditCommand::Action(binding)) => match binding.action {
            OpenLineBelow => Position::new(range.head.row + 1, 0),
            AddNewlineBelow => Position::new(range.end().row + 1, 0),
            OpenLineAbove | AddNewlineAbove => Position::new(start.row, 0),
            DeleteLine | CutLine => Position::new(start.row, 0),
            _ => start.min(head),
        },
        RecordedOp::Command(EditCommand::VimOperator { count, motion, .. }) => match motion.action {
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
