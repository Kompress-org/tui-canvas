// src/canvas/selection.rs
//! Multi-cursor / selection coordinate model (`Position`, `SelectionRange`,
//! `SelectionSet`, and legacy `SelectionState`).

#[derive(Debug, Clone)]
/// SelectionState represents the current selection/visual mode state used by
/// the canvas (for example, Vim-like visual modes).
pub enum SelectionState {
    /// No selection is active.
    None,
    /// Characterwise selection: (field_index, char_position)
    Characterwise { anchor: (usize, usize) },
    /// Linewise selection anchored at a field (field index).
    Linewise { anchor_field: usize },
}

/// A `(row, col)` text position: `row` is a field index in a form or a line
/// index in a text area, `col` a char index inside it.
///
/// Rows, not flat offsets, address positions so that editing one form field
/// never shifts the coordinates of cursors in another field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Position {
    pub row: usize,
    pub col: usize,
}

impl Position {
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }

    pub(crate) const fn pair(self) -> (usize, usize) {
        (self.row, self.col)
    }
}

impl From<(usize, usize)> for Position {
    fn from((row, col): (usize, usize)) -> Self {
        Self { row, col }
    }
}

impl From<Position> for (usize, usize) {
    fn from(pos: Position) -> Self {
        (pos.row, pos.col)
    }
}

/// One cursor and its selection.
///
/// `head` is where the cursor sits; `anchor` is the fixed end of the
/// selection. An inactive range is a bare cursor (`anchor == head`). Whether
/// the head char is included is decided by the paradigm, exactly like the
/// single-cursor [`SelectionState`]: Helix and Vim include it, the modeless
/// VSCode-style paradigms treat the range as half-open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRange {
    pub anchor: Position,
    pub head: Position,
    /// The column vertical motions try to return to.
    pub ideal_col: usize,
    /// Whether the selection covers whole rows (`anchor.col` is unused).
    pub linewise: bool,
    /// Whether the range carries a selection at all.
    pub active: bool,
}

impl SelectionRange {
    /// A bare cursor at `pos`.
    pub const fn cursor(pos: Position) -> Self {
        Self {
            anchor: pos,
            head: pos,
            ideal_col: pos.col,
            linewise: false,
            active: false,
        }
    }

    /// A characterwise selection from `anchor` to `head`.
    pub const fn new(anchor: Position, head: Position) -> Self {
        Self {
            anchor,
            head,
            ideal_col: head.col,
            linewise: false,
            active: true,
        }
    }

    /// A linewise selection spanning `anchor_row..=head.row`.
    pub const fn linewise(anchor_row: usize, head: Position) -> Self {
        Self {
            anchor: Position::new(anchor_row, 0),
            head,
            ideal_col: head.col,
            linewise: true,
            active: true,
        }
    }

    /// The earlier end in document order (a linewise range starts at the
    /// beginning of its first row).
    pub fn start(&self) -> Position {
        if self.linewise {
            Position::new(self.anchor.row.min(self.head.row), 0)
        } else if self.active {
            self.anchor.min(self.head)
        } else {
            self.head
        }
    }

    /// The later end in document order (a linewise range ends past the last
    /// char of its last row).
    pub fn end(&self) -> Position {
        if self.linewise {
            Position::new(self.anchor.row.max(self.head.row), usize::MAX)
        } else if self.active {
            self.anchor.max(self.head)
        } else {
            self.head
        }
    }

    /// Whether the selection runs forward (the head is not before the anchor).
    pub fn is_forward(&self) -> bool {
        self.head >= self.anchor
    }

    /// Whether the range covers no more than its head position.
    pub fn is_collapsed(&self) -> bool {
        !self.linewise && (!self.active || self.anchor == self.head)
    }

    /// Collapse the range onto its head, keeping whether it is active.
    pub fn collapsed(&self) -> Self {
        Self {
            anchor: self.head,
            linewise: false,
            ..*self
        }
    }

    pub(crate) fn overlaps(&self, other: &Self, inclusive: bool) -> bool {
        let (a0, a1) = (self.start(), self.end());
        let (b0, b1) = (other.start(), other.end());
        if (a0, a1) == (b0, b1) {
            return true;
        }
        if inclusive {
            a0 <= b1 && b0 <= a1
        } else {
            a0 < b1 && b0 < a1
        }
    }

    /// Union of two overlapping ranges, keeping `self`'s direction.
    pub(crate) fn merge(&self, other: &Self) -> Self {
        let linewise = self.linewise || other.linewise;
        let start = self.start().min(other.start());
        let end = self.end().max(other.end());
        if linewise {
            let (anchor_row, head_row) = if self.is_forward() {
                (start.row, end.row)
            } else {
                (end.row, start.row)
            };
            let head_col = if self.head.row == head_row {
                self.head.col
            } else {
                other.head.col
            };
            return Self {
                ideal_col: self.ideal_col,
                ..Self::linewise(anchor_row, Position::new(head_row, head_col))
            };
        }
        let active = self.active || other.active || start != end;
        let (anchor, head) = if self.is_forward() {
            (start, end)
        } else {
            (end, start)
        };
        Self {
            anchor,
            head,
            ideal_col: if head == self.head {
                self.ideal_col
            } else {
                head.col
            },
            linewise: false,
            active,
        }
    }

    pub(crate) fn from_legacy(
        cursor: (usize, usize),
        ideal_col: usize,
        selection: &SelectionState,
    ) -> Self {
        let head = Position::from(cursor);
        let mut range = match selection {
            SelectionState::None => Self::cursor(head),
            SelectionState::Characterwise { anchor } => Self::new(Position::from(*anchor), head),
            SelectionState::Linewise { anchor_field } => Self::linewise(*anchor_field, head),
        };
        range.ideal_col = ideal_col;
        range
    }

    pub(crate) fn legacy_selection(&self) -> SelectionState {
        if self.linewise {
            SelectionState::Linewise {
                anchor_field: self.anchor.row,
            }
        } else if self.active {
            SelectionState::Characterwise {
                anchor: self.anchor.pair(),
            }
        } else {
            SelectionState::None
        }
    }
}

/// Every cursor/selection of an editor.
///
/// Invariants: never empty, sorted in document order by `(start, end)`, and
/// free of overlaps (overlapping ranges coalesce, keeping the primary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSet {
    pub(crate) ranges: Vec<SelectionRange>,
    pub(crate) primary: usize,
}

#[allow(clippy::len_without_is_empty)]
impl SelectionSet {
    /// A set holding only `range`.
    pub fn single(range: SelectionRange) -> Self {
        Self {
            ranges: vec![range],
            primary: 0,
        }
    }

    /// Build a normalized set from `ranges`, with `ranges[primary]` primary.
    /// `None` when `ranges` is empty.
    pub fn from_ranges(ranges: Vec<SelectionRange>, primary: usize) -> Option<Self> {
        if ranges.is_empty() {
            return None;
        }
        let primary = primary.min(ranges.len() - 1);
        let mut set = Self { ranges, primary };
        set.normalize(true);
        Some(set)
    }

    pub fn ranges(&self) -> &[SelectionRange] {
        &self.ranges
    }

    pub fn iter(&self) -> impl Iterator<Item = &SelectionRange> {
        self.ranges.iter()
    }

    /// Number of ranges (always at least one).
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn primary_index(&self) -> usize {
        self.primary
    }

    pub fn primary(&self) -> &SelectionRange {
        &self.ranges[self.primary]
    }

    /// Every range except the primary, in document order.
    pub fn secondary(&self) -> impl Iterator<Item = &SelectionRange> {
        let primary = self.primary;
        self.ranges
            .iter()
            .enumerate()
            .filter(move |(index, _)| *index != primary)
            .map(|(_, range)| range)
    }

    /// Sort into document order and coalesce overlapping ranges, keeping track
    /// of which range is primary. `inclusive` treats each range's end as part
    /// of it (Helix/Vim); otherwise ranges are half-open (VSCode).
    pub(crate) fn normalize(&mut self, inclusive: bool) {
        if self.ranges.is_empty() {
            return;
        }
        let primary = self.primary.min(self.ranges.len() - 1);
        let mut tagged: Vec<(SelectionRange, bool)> = self
            .ranges
            .drain(..)
            .enumerate()
            .map(|(index, range)| (range, index == primary))
            .collect();
        tagged.sort_by_key(|(range, _)| (range.start(), range.end()));
        let mut merged: Vec<(SelectionRange, bool)> = Vec::with_capacity(tagged.len());
        for (mut range, mut is_primary) in tagged {
            // A merge can move the start backward (a linewise union starts at
            // column 0), so keep folding into earlier ranges it now reaches.
            while let Some((last, last_primary)) = merged.last()
                && last.overlaps(&range, inclusive)
            {
                range = if is_primary && !*last_primary {
                    range.merge(last)
                } else {
                    last.merge(&range)
                };
                is_primary |= *last_primary;
                merged.pop();
            }
            merged.push((range, is_primary));
        }
        self.primary = merged.iter().position(|(_, p)| *p).unwrap_or(0);
        self.ranges = merged.into_iter().map(|(range, _)| range).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_folds_a_linewise_union_back_into_earlier_ranges() {
        for inclusive in [true, false] {
            for primary in 0..3 {
                let ranges = vec![
                    SelectionRange::new(Position::new(0, 1), Position::new(0, 2)),
                    SelectionRange::new(Position::new(0, 5), Position::new(1, 1)),
                    SelectionRange::linewise(1, Position::new(1, 3)),
                ];
                let mut set = SelectionSet { ranges, primary };
                set.normalize(inclusive);
                assert_eq!(set.len(), 1, "inclusive={inclusive} primary={primary}");
                assert_eq!(set.primary_index(), 0);
                let range = *set.primary();
                assert!(range.linewise);
                assert_eq!((range.start(), range.end().row), (Position::new(0, 0), 1));
            }
        }
    }

    #[test]
    fn normalize_keeps_disjoint_ranges_and_their_primary() {
        let ranges = vec![
            SelectionRange::new(Position::new(0, 1), Position::new(0, 2)),
            SelectionRange::new(Position::new(0, 5), Position::new(1, 1)),
            SelectionRange::linewise(2, Position::new(2, 0)),
        ];
        let set = SelectionSet::from_ranges(ranges, 2).unwrap();
        assert_eq!(set.len(), 3);
        assert_eq!(set.primary_index(), 2);
        for pair in set.ranges().windows(2) {
            assert!(!pair[0].overlaps(&pair[1], true));
        }
    }

    #[test]
    fn normalize_tracks_the_primary_through_a_backward_fold() {
        for (primary, expected) in [(0, 0), (1, 0), (2, 0), (3, 1)] {
            let ranges = vec![
                SelectionRange::new(Position::new(0, 1), Position::new(0, 2)),
                SelectionRange::new(Position::new(0, 5), Position::new(1, 1)),
                SelectionRange::linewise(1, Position::new(1, 3)),
                SelectionRange::new(Position::new(3, 0), Position::new(3, 1)),
            ];
            let set = SelectionSet::from_ranges(ranges, primary).unwrap();
            assert_eq!(set.len(), 2);
            assert_eq!(set.primary_index(), expected, "primary={primary}");
            assert!(!set.ranges()[0].overlaps(&set.ranges()[1], true));
        }
    }
}
