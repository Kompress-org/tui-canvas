//! Deterministic state and actions for an ordered collection of choices.

use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InteractionMovement {
    Next,
    Previous,
    First,
    Last,
    PageNext(usize),
    PagePrevious(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InteractionIntent {
    Move(InteractionMovement),
    Select,
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceIndex(usize);

impl SourceIndex {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn get(self) -> usize {
        self.0
    }
}

impl From<usize> for SourceIndex {
    fn from(index: usize) -> Self {
        Self::new(index)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VisibleIndex(usize);

impl VisibleIndex {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn get(self) -> usize {
        self.0
    }
}

impl From<usize> for VisibleIndex {
    fn from(index: usize) -> Self {
        Self::new(index)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RowSelection {
    pub visible: VisibleIndex,
    pub source: SourceIndex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BoundaryBehavior {
    #[default]
    Clamp,
    Wrap,
    Report,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowBoundary {
    First,
    Last,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowsUnchangedReason {
    Empty,
    NoSelection,
    AlreadySelected,
    ClampedAtBoundary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SelectionAfterChange {
    None,
    #[default]
    First,
    KeepVisibleIndex,
    KeepSourceIndex,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionError {
    SourceIndexOutOfBounds {
        index: SourceIndex,
        source_len: usize,
    },
    DuplicateSourceIndex {
        index: SourceIndex,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowsChange {
    pub source_len_before: usize,
    pub source_len_after: usize,
    pub visible_len_before: usize,
    pub visible_len_after: usize,
    pub selection_before: Option<RowSelection>,
    pub selection_after: Option<RowSelection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowsOutcome {
    Moved {
        previous: Option<RowSelection>,
        selected: RowSelection,
    },
    Selected {
        selection: RowSelection,
    },
    BoundaryReached {
        boundary: RowBoundary,
        movement: InteractionMovement,
        selection: Option<RowSelection>,
    },
    ExitRequested,
    Unchanged {
        reason: RowsUnchangedReason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RowCursor {
    selected: Option<VisibleIndex>,
}

impl RowCursor {
    pub fn selected(&self) -> Option<VisibleIndex> {
        self.selected
    }

    fn set(&mut self, selected: Option<VisibleIndex>, visible_len: usize) -> bool {
        let next = selected.filter(|index| index.get() < visible_len);
        if self.selected == next {
            return false;
        }
        self.selected = next;
        true
    }

    fn resolve_movement(
        &self,
        visible_len: usize,
        movement: InteractionMovement,
        boundary: BoundaryBehavior,
    ) -> CursorMovementOutcome {
        if visible_len == 0 {
            return CursorMovementOutcome::Unchanged(RowsUnchangedReason::Empty);
        }

        let previous = self.selected;
        let last = visible_len - 1;
        let requested = match movement {
            InteractionMovement::First => Some(0),
            InteractionMovement::Last => Some(last),
            InteractionMovement::Next => match previous {
                None => Some(0),
                Some(index) if index.get() < last => Some(index.get() + 1),
                Some(_) => None,
            },
            InteractionMovement::Previous => match previous {
                None => Some(last),
                Some(index) if index.get() > 0 => Some(index.get() - 1),
                Some(_) => None,
            },
            InteractionMovement::PageNext(count) => match previous {
                None => Some(0),
                Some(index) if index.get() < last => {
                    Some(index.get().saturating_add(count.max(1)).min(last))
                }
                Some(_) => None,
            },
            InteractionMovement::PagePrevious(count) => match previous {
                None => Some(last),
                Some(index) if index.get() > 0 => {
                    Some(index.get().saturating_sub(count.max(1)))
                }
                Some(_) => None,
            },
        };

        let next = match requested {
            Some(index) => VisibleIndex::new(index),
            None => {
                let edge = match movement {
                    InteractionMovement::Next | InteractionMovement::PageNext(_) => {
                        RowBoundary::Last
                    }
                    _ => RowBoundary::First,
                };
                return match boundary {
                    BoundaryBehavior::Clamp => CursorMovementOutcome::Unchanged(
                        RowsUnchangedReason::ClampedAtBoundary,
                    ),
                    BoundaryBehavior::Report => CursorMovementOutcome::Boundary(edge),
                    BoundaryBehavior::Wrap => CursorMovementOutcome::Moved {
                        previous,
                        selected: match edge {
                            RowBoundary::First => VisibleIndex::new(last),
                            RowBoundary::Last => VisibleIndex::new(0),
                        },
                    },
                };
            }
        };

        if previous == Some(next) {
            CursorMovementOutcome::Unchanged(RowsUnchangedReason::AlreadySelected)
        } else {
            CursorMovementOutcome::Moved {
                previous,
                selected: next,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CursorMovementOutcome {
    Moved {
        previous: Option<VisibleIndex>,
        selected: VisibleIndex,
    },
    Boundary(RowBoundary),
    Unchanged(RowsUnchangedReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows<T> {
    entries: Vec<T>,
    visible: Vec<SourceIndex>,
    cursor: RowCursor,
    boundary: BoundaryBehavior,
}

impl<T> Rows<T> {
    pub fn new(entries: impl IntoIterator<Item = T>) -> Self {
        let entries = entries.into_iter().collect::<Vec<_>>();
        let visible = (0..entries.len()).map(SourceIndex::new).collect::<Vec<_>>();
        let cursor = RowCursor {
            selected: (!visible.is_empty()).then_some(VisibleIndex::new(0)),
        };
        Self {
            entries,
            visible,
            cursor,
            boundary: BoundaryBehavior::Clamp,
        }
    }

    pub fn with_boundary(mut self, boundary: BoundaryBehavior) -> Self {
        self.boundary = boundary;
        self
    }

    pub fn boundary(&self) -> BoundaryBehavior {
        self.boundary
    }

    pub fn set_boundary(&mut self, boundary: BoundaryBehavior) {
        self.boundary = boundary;
    }

    pub fn entries(&self) -> &[T] {
        &self.entries
    }

    pub fn source_len(&self) -> usize {
        self.entries.len()
    }

    pub fn visible_indices(&self) -> &[SourceIndex] {
        &self.visible
    }

    pub fn visible_len(&self) -> usize {
        self.visible.len()
    }

    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    pub fn selected_visible(&self) -> Option<VisibleIndex> {
        self.cursor.selected()
    }

    pub fn selected_visible_index(&self) -> Option<usize> {
        self.selected_visible().map(VisibleIndex::get)
    }

    pub fn selected_source(&self) -> Option<SourceIndex> {
        self.cursor
            .selected()
            .and_then(|index| self.visible.get(index.get()).copied())
    }

    pub fn selected_source_index(&self) -> Option<usize> {
        self.selected_source().map(SourceIndex::get)
    }

    pub fn selection(&self) -> Option<RowSelection> {
        Some(RowSelection {
            visible: self.selected_visible()?,
            source: self.selected_source()?,
        })
    }

    pub fn selected(&self) -> Option<&T> {
        self.selected_source()
            .and_then(|index| self.entries.get(index.get()))
    }

    pub fn visible_entries(&self) -> impl Iterator<Item = (usize, &T)> {
        self.visible
            .iter()
            .enumerate()
            .filter_map(|(visible_index, source_index)| {
                self.entries
                    .get(source_index.get())
                    .map(|entry| (visible_index, entry))
            })
    }

    pub fn replace(
        &mut self,
        entries: impl IntoIterator<Item = T>,
        selection: SelectionAfterChange,
    ) -> RowsChange {
        let before = self.snapshot();
        let previous_visible = self.selected_visible_index();
        let previous_source = self.selected_source_index();
        self.entries = entries.into_iter().collect();
        self.visible = (0..self.entries.len()).map(SourceIndex::new).collect();
        self.cursor.selected = selection
            .resolve(
                previous_visible,
                previous_source,
                &self.visible,
            )
            .map(VisibleIndex::new);
        self.change_from(before)
    }

    pub fn set_visible_indices(
        &mut self,
        visible: impl IntoIterator<Item = usize>,
        selection: SelectionAfterChange,
    ) -> Result<RowsChange, ProjectionError> {
        let candidate = visible.into_iter().map(SourceIndex::new).collect::<Vec<_>>();
        self.validate_projection(&candidate)?;

        let before = self.snapshot();
        let previous_visible = self.selected_visible_index();
        let previous_source = self.selected_source_index();
        self.visible = candidate;
        self.cursor.selected = selection
            .resolve(
                previous_visible,
                previous_source,
                &self.visible,
            )
            .map(VisibleIndex::new);
        Ok(self.change_from(before))
    }

    pub fn reset_visible(
        &mut self,
        selection: SelectionAfterChange,
    ) -> Result<RowsChange, ProjectionError> {
        self.set_visible_indices(0..self.entries.len(), selection)
    }

    pub fn set_selected_visible_index(&mut self, selected: Option<usize>) -> bool {
        self.cursor
            .set(selected.map(VisibleIndex::new), self.visible.len())
    }

    pub fn set_selected_source_index(&mut self, selected: Option<usize>) -> bool {
        let next = selected.and_then(|source_index| {
            self.visible
                .iter()
                .position(|candidate| candidate.get() == source_index)
                .map(VisibleIndex::new)
        });
        self.cursor.set(next, self.visible.len())
    }

    pub fn clear(&mut self) -> RowsChange {
        self.replace(Vec::new(), SelectionAfterChange::None)
    }

    pub fn handle(&mut self, intent: InteractionIntent) -> RowsOutcome {
        match intent {
            InteractionIntent::Move(movement) => self.move_selection(movement),
            InteractionIntent::Select => self
                .selection()
                .map(|selection| RowsOutcome::Selected { selection })
                .unwrap_or(RowsOutcome::Unchanged {
                    reason: RowsUnchangedReason::NoSelection,
                }),
            InteractionIntent::Exit => RowsOutcome::ExitRequested,
        }
    }

    pub fn move_selection(&mut self, movement: InteractionMovement) -> RowsOutcome {
        match self.cursor.resolve_movement(
            self.visible.len(),
            movement,
            self.boundary,
        ) {
            CursorMovementOutcome::Moved { previous, selected } => {
                self.cursor.selected = Some(selected);
                RowsOutcome::Moved {
                    previous: previous.and_then(|visible| self.selection_at(visible)),
                    selected: self
                        .selection_at(selected)
                        .expect("cursor movement always resolves to a visible row"),
                }
            }
            CursorMovementOutcome::Boundary(boundary) => RowsOutcome::BoundaryReached {
                boundary,
                movement,
                selection: self.selection(),
            },
            CursorMovementOutcome::Unchanged(reason) => RowsOutcome::Unchanged { reason },
        }
    }

    fn selection_at(&self, visible: VisibleIndex) -> Option<RowSelection> {
        Some(RowSelection {
            visible,
            source: *self.visible.get(visible.get())?,
        })
    }

    fn validate_projection(&self, visible: &[SourceIndex]) -> Result<(), ProjectionError> {
        let mut seen = HashSet::with_capacity(visible.len());
        for index in visible {
            if index.get() >= self.entries.len() {
                return Err(ProjectionError::SourceIndexOutOfBounds {
                    index: *index,
                    source_len: self.entries.len(),
                });
            }
            if !seen.insert(*index) {
                return Err(ProjectionError::DuplicateSourceIndex { index: *index });
            }
        }
        Ok(())
    }

    fn snapshot(&self) -> RowsSnapshot {
        RowsSnapshot {
            source_len: self.entries.len(),
            visible_len: self.visible.len(),
            selection: self.selection(),
        }
    }

    fn change_from(&self, before: RowsSnapshot) -> RowsChange {
        RowsChange {
            source_len_before: before.source_len,
            source_len_after: self.entries.len(),
            visible_len_before: before.visible_len,
            visible_len_after: self.visible.len(),
            selection_before: before.selection,
            selection_after: self.selection(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RowsSnapshot {
    source_len: usize,
    visible_len: usize,
    selection: Option<RowSelection>,
}

impl SelectionAfterChange {
    fn resolve(
        self,
        previous_visible: Option<usize>,
        previous_source: Option<usize>,
        visible: &[SourceIndex],
    ) -> Option<usize> {
        if visible.is_empty() {
            return None;
        }

        match self {
            SelectionAfterChange::None => None,
            SelectionAfterChange::First => Some(0),
            SelectionAfterChange::KeepVisibleIndex => {
                Some(previous_visible.unwrap_or(0).min(visible.len() - 1))
            }
            SelectionAfterChange::KeepSourceIndex => previous_source
                .and_then(|source| {
                    visible
                        .iter()
                        .position(|candidate| candidate.get() == source)
                })
                .or(Some(0)),
        }
    }
}

impl<T> Default for Rows<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            visible: Vec::new(),
            cursor: RowCursor::default(),
            boundary: BoundaryBehavior::Clamp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_maps_selection_and_rejects_invalid_state_atomically() {
        let mut rows = Rows::new(["zero", "one", "two"]);
        rows.set_visible_indices([2, 0], SelectionAfterChange::First).unwrap();
        assert_eq!(rows.selected_source_index(), Some(2));
        assert_eq!(rows.selected(), Some(&"two"));

        let before = rows.clone();
        assert!(matches!(
            rows.set_visible_indices([0, 0], SelectionAfterChange::First),
            Err(ProjectionError::DuplicateSourceIndex { .. })
        ));
        assert_eq!(rows, before);
        assert!(matches!(
            rows.set_visible_indices([3], SelectionAfterChange::First),
            Err(ProjectionError::SourceIndexOutOfBounds { .. })
        ));
        assert_eq!(rows, before);
    }

    #[test]
    fn movement_reports_clamp_wrap_and_boundaries_precisely() {
        let mut rows = Rows::new([1, 2]);
        assert!(matches!(
            rows.handle(InteractionIntent::Move(InteractionMovement::Previous)),
            RowsOutcome::Unchanged {
                reason: RowsUnchangedReason::ClampedAtBoundary
            }
        ));

        rows.set_boundary(BoundaryBehavior::Wrap);
        assert!(matches!(
            rows.handle(InteractionIntent::Move(InteractionMovement::Previous)),
            RowsOutcome::Moved {
                selected: RowSelection {
                    visible: VisibleIndex(1),
                    ..
                },
                ..
            }
        ));

        rows.set_boundary(BoundaryBehavior::Report);
        assert!(matches!(
            rows.handle(InteractionIntent::Move(InteractionMovement::Next)),
            RowsOutcome::BoundaryReached {
                boundary: RowBoundary::Last,
                ..
            }
        ));
    }

    #[test]
    fn page_movement_reaches_edge_before_applying_boundary_policy() {
        let mut rows = Rows::new([0, 1, 2, 3, 4]).with_boundary(BoundaryBehavior::Wrap);
        rows.move_selection(InteractionMovement::PageNext(10));
        assert_eq!(rows.selected_visible_index(), Some(4));
        rows.move_selection(InteractionMovement::PageNext(10));
        assert_eq!(rows.selected_visible_index(), Some(0));
    }

    #[test]
    fn select_and_exit_are_distinct_requests() {
        let mut rows = Rows::new(["zero", "one"]);
        rows.set_visible_indices([1], SelectionAfterChange::First).unwrap();
        assert!(matches!(
            rows.handle(InteractionIntent::Select),
            RowsOutcome::Selected {
                selection: RowSelection {
                    source: SourceIndex(1),
                    ..
                }
            }
        ));
        assert_eq!(
            rows.handle(InteractionIntent::Exit),
            RowsOutcome::ExitRequested
        );
    }

    #[test]
    fn empty_rows_report_why_nothing_changed() {
        let mut rows = Rows::<&str>::default();
        assert_eq!(
            rows.handle(InteractionIntent::Move(InteractionMovement::Next)),
            RowsOutcome::Unchanged {
                reason: RowsUnchangedReason::Empty
            }
        );
        assert_eq!(
            rows.handle(InteractionIntent::Select),
            RowsOutcome::Unchanged {
                reason: RowsUnchangedReason::NoSelection
            }
        );
    }
}
