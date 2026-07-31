//! General state and actions for a displayed collection of selectable rows.

use std::ops::Range;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntentOutcome {
    Consumed,
    Bubble,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BoundaryBehavior {
    #[default]
    Clamp,
    Wrap,
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SelectionAfterChange {
    None,
    #[default]
    First,
    KeepVisibleIndex,
    KeepSourceIndex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowsOutcome {
    Moved {
        previous: Option<usize>,
        selected: Option<usize>,
    },
    Selected(usize),
    Exit,
    Unchanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows<T> {
    entries: Vec<T>,
    visible: Vec<usize>,
    selected: Option<usize>,
    boundary: BoundaryBehavior,
}

impl<T> Rows<T> {
    pub fn new(entries: impl IntoIterator<Item = T>) -> Self {
        let entries = entries.into_iter().collect::<Vec<_>>();
        let visible = (0..entries.len()).collect::<Vec<_>>();
        let selected = (!visible.is_empty()).then_some(0);
        Self {
            entries,
            visible,
            selected,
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

    pub fn visible_indices(&self) -> &[usize] {
        &self.visible
    }

    pub fn visible_len(&self) -> usize {
        self.visible.len()
    }

    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    pub fn selected_visible_index(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_source_index(&self) -> Option<usize> {
        self.selected.and_then(|index| self.visible.get(index).copied())
    }

    pub fn selected(&self) -> Option<&T> {
        self.selected_source_index()
            .and_then(|index| self.entries.get(index))
    }

    pub fn visible_entries(&self) -> impl Iterator<Item = (usize, &T)> {
        self.visible
            .iter()
            .enumerate()
            .filter_map(|(visible_index, source_index)| {
                self.entries
                    .get(*source_index)
                    .map(|entry| (visible_index, entry))
            })
    }

    pub fn replace(
        &mut self,
        entries: impl IntoIterator<Item = T>,
        selection: SelectionAfterChange,
    ) {
        let previous_visible = self.selected;
        let previous_source = self.selected_source_index();
        self.entries = entries.into_iter().collect();
        self.visible = (0..self.entries.len()).collect();
        self.selected = selection.resolve(previous_visible, previous_source, &self.visible);
    }

    pub fn set_visible_indices(
        &mut self,
        visible: impl IntoIterator<Item = usize>,
        selection: SelectionAfterChange,
    ) {
        let previous_visible = self.selected;
        let previous_source = self.selected_source_index();
        self.visible = visible
            .into_iter()
            .filter(|index| *index < self.entries.len())
            .collect();
        self.selected = selection.resolve(previous_visible, previous_source, &self.visible);
    }

    pub fn reset_visible(&mut self, selection: SelectionAfterChange) {
        self.set_visible_indices(0..self.entries.len(), selection);
    }

    pub fn set_selected_visible_index(&mut self, selected: Option<usize>) -> bool {
        let next = selected.filter(|index| *index < self.visible.len());
        if self.selected == next {
            return false;
        }
        self.selected = next;
        true
    }

    pub fn set_selected_source_index(&mut self, selected: Option<usize>) -> bool {
        let next = selected.and_then(|source_index| {
            self.visible
                .iter()
                .position(|candidate| *candidate == source_index)
        });
        self.set_selected_visible_index(next)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.visible.clear();
        self.selected = None;
    }

    pub fn handle(&mut self, intent: InteractionIntent) -> RowsOutcome {
        match intent {
            InteractionIntent::Move(movement) => self.move_selection(movement),
            InteractionIntent::Select => self
                .selected_source_index()
                .map(RowsOutcome::Selected)
                .unwrap_or(RowsOutcome::Unchanged),
            InteractionIntent::Exit => RowsOutcome::Exit,
        }
    }

    pub fn move_selection(&mut self, movement: InteractionMovement) -> RowsOutcome {
        if self.visible.is_empty() {
            return RowsOutcome::Unchanged;
        }

        let previous = self.selected;
        let last = self.visible.len() - 1;
        let requested = match movement {
            InteractionMovement::Next => previous.map_or(0, |index| index.saturating_add(1)),
            InteractionMovement::Previous => previous.map_or(last, |index| index.saturating_sub(1)),
            InteractionMovement::First => 0,
            InteractionMovement::Last => last,
            InteractionMovement::PageNext(count) => previous
                .unwrap_or(0)
                .saturating_add(count.max(1)),
            InteractionMovement::PagePrevious(count) => previous
                .unwrap_or(last)
                .saturating_sub(count.max(1)),
        };

        let next = if requested <= last {
            requested
        } else {
            match self.boundary {
                BoundaryBehavior::Clamp => last,
                BoundaryBehavior::Wrap => 0,
                BoundaryBehavior::Exit => return RowsOutcome::Exit,
            }
        };

        let crosses_previous_boundary =
            matches!(
                movement,
                InteractionMovement::Previous | InteractionMovement::PagePrevious(_)
            )
                && previous == Some(0);
        if crosses_previous_boundary {
            match self.boundary {
                BoundaryBehavior::Clamp => {}
                BoundaryBehavior::Wrap => {
                    self.selected = Some(last);
                }
                BoundaryBehavior::Exit => return RowsOutcome::Exit,
            }
        } else {
            self.selected = Some(next);
        }

        if self.selected == previous {
            RowsOutcome::Unchanged
        } else {
            RowsOutcome::Moved {
                previous,
                selected: self.selected,
            }
        }
    }

    pub fn visible_range(&self, max_rows: usize) -> Range<usize> {
        if self.visible.is_empty() || max_rows == 0 {
            return 0..0;
        }

        let selected = self.selected.unwrap_or(0);
        let end = self
            .visible
            .len()
            .min(selected.saturating_add(1).max(max_rows));
        end.saturating_sub(max_rows)..end
    }
}

impl SelectionAfterChange {
    fn resolve(
        self,
        previous_visible: Option<usize>,
        previous_source: Option<usize>,
        visible: &[usize],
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
                .and_then(|source| visible.iter().position(|candidate| *candidate == source))
                .or(Some(0)),
        }
    }
}

impl<T> Default for Rows<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            visible: Vec::new(),
            selected: None,
            boundary: BoundaryBehavior::Clamp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BoundaryBehavior, InteractionIntent, InteractionMovement, Rows, RowsOutcome,
        SelectionAfterChange,
    };

    #[test]
    fn visible_order_maps_selection_back_to_source_entries() {
        let mut rows = Rows::new(["zero", "one", "two"]);
        rows.set_visible_indices([2, 0], SelectionAfterChange::First);

        assert_eq!(rows.selected_visible_index(), Some(0));
        assert_eq!(rows.selected_source_index(), Some(2));
        assert_eq!(rows.selected(), Some(&"two"));
    }

    #[test]
    fn movement_supports_clamp_wrap_and_exit_boundaries() {
        let mut rows = Rows::new([1, 2]);
        assert_eq!(
            rows.handle(InteractionIntent::Move(InteractionMovement::Previous)),
            RowsOutcome::Unchanged
        );

        rows.set_boundary(BoundaryBehavior::Wrap);
        assert!(matches!(
            rows.handle(InteractionIntent::Move(InteractionMovement::Previous)),
            RowsOutcome::Moved {
                selected: Some(1),
                ..
            }
        ));

        rows.set_boundary(BoundaryBehavior::Exit);
        assert_eq!(
            rows.handle(InteractionIntent::Move(InteractionMovement::Next)),
            RowsOutcome::Exit
        );
    }

    #[test]
    fn visible_replacement_can_keep_source_identity() {
        let mut rows = Rows::new(["zero", "one", "two"]);
        rows.set_selected_source_index(Some(1));
        rows.set_visible_indices([2, 1], SelectionAfterChange::KeepSourceIndex);

        assert_eq!(rows.selected_visible_index(), Some(1));
        assert_eq!(rows.selected(), Some(&"one"));
    }

    #[test]
    fn selecting_returns_the_source_index() {
        let mut rows = Rows::new(["zero", "one"]);
        rows.set_visible_indices([1], SelectionAfterChange::First);

        assert_eq!(
            rows.handle(InteractionIntent::Select),
            RowsOutcome::Selected(1)
        );
    }
}
