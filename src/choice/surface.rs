// src/choice/surface.rs
//! Reusable lifecycle around selectable rows.

use super::{
    InteractionIntent, InteractionMovement, RowBoundary, RowSelection, Rows, RowsOutcome,
    RowsUnchangedReason,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChoiceLifecycle {
    #[default]
    Inactive,
    Loading,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceOutcome {
    Inactive,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceSurface<T> {
    lifecycle: ChoiceLifecycle,
    rows: Rows<T>,
}

impl<T> ChoiceSurface<T> {
    pub fn new(rows: Rows<T>) -> Self {
        Self {
            lifecycle: ChoiceLifecycle::Inactive,
            rows,
        }
    }

    pub fn lifecycle(&self) -> ChoiceLifecycle {
        self.lifecycle
    }

    pub fn is_active(&self) -> bool {
        self.lifecycle == ChoiceLifecycle::Active
    }

    pub fn is_loading(&self) -> bool {
        self.lifecycle == ChoiceLifecycle::Loading
    }

    pub fn begin_loading(&mut self) {
        self.lifecycle = ChoiceLifecycle::Loading;
    }

    pub fn activate(&mut self) {
        self.lifecycle = ChoiceLifecycle::Active;
    }

    pub fn deactivate(&mut self) {
        self.lifecycle = ChoiceLifecycle::Inactive;
    }

    pub fn rows(&self) -> &Rows<T> {
        &self.rows
    }

    pub fn rows_mut(&mut self) -> &mut Rows<T> {
        &mut self.rows
    }

    pub fn into_rows(self) -> Rows<T> {
        self.rows
    }

    pub fn handle(&mut self, intent: InteractionIntent) -> ChoiceOutcome {
        if !self.is_active() {
            return ChoiceOutcome::Inactive;
        }

        match self.rows.handle(intent) {
            RowsOutcome::Moved { previous, selected } => {
                ChoiceOutcome::Moved { previous, selected }
            }
            RowsOutcome::Selected { selection } => ChoiceOutcome::Selected { selection },
            RowsOutcome::BoundaryReached {
                boundary,
                movement,
                selection,
            } => ChoiceOutcome::BoundaryReached {
                boundary,
                movement,
                selection,
            },
            RowsOutcome::ExitRequested => ChoiceOutcome::ExitRequested,
            RowsOutcome::Unchanged { reason } => ChoiceOutcome::Unchanged { reason },
        }
    }
}

impl<T> Default for ChoiceSurface<T> {
    fn default() -> Self {
        Self::new(Rows::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_choices_report_inactive_and_active_choices_handle_rows() {
        let mut choices = ChoiceSurface::new(Rows::new([1, 2]));
        let intent = InteractionIntent::Move(InteractionMovement::Next);
        assert_eq!(choices.handle(intent), ChoiceOutcome::Inactive);
        choices.activate();
        assert!(matches!(
            choices.handle(intent),
            ChoiceOutcome::Moved { .. }
        ));
        assert_eq!(choices.rows().selected_visible_index(), Some(1));
    }
}
