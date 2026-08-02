//! Reusable lifecycle around selectable rows.

use super::{
    InteractionController, InteractionIntent, InteractionResponse, Propagation,
    RowSelection, Rows, RowsOutcome, StateChange,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChoiceLifecycle {
    #[default]
    Inactive,
    Loading,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceEffect {
    Selected(RowSelection),
    ExitRequested,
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
}

impl<T> Default for ChoiceSurface<T> {
    fn default() -> Self {
        Self::new(Rows::default())
    }
}

impl<T> InteractionController for ChoiceSurface<T> {
    type Effect = ChoiceEffect;

    fn interact(
        &mut self,
        intent: InteractionIntent,
    ) -> InteractionResponse<Self::Effect> {
        if !self.is_active() {
            return InteractionResponse::continue_with(intent);
        }

        match self.rows.handle(intent) {
            RowsOutcome::Moved { .. } => InteractionResponse::stop(StateChange::Changed),
            RowsOutcome::Selected { selection } => {
                InteractionResponse::stop(StateChange::Unchanged)
                    .with_effect(ChoiceEffect::Selected(selection))
            }
            RowsOutcome::ExitRequested => InteractionResponse::stop(StateChange::Unchanged)
                .with_effect(ChoiceEffect::ExitRequested),
            RowsOutcome::BoundaryReached { .. } | RowsOutcome::Unchanged { .. } => {
                InteractionResponse {
                    propagation: Propagation::Continue(intent),
                    change: StateChange::Unchanged,
                    effects: Vec::new(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InteractionMovement;

    #[test]
    fn inactive_choices_continue_and_active_choices_handle_rows() {
        let mut choices = ChoiceSurface::new(Rows::new([1, 2]));
        let intent = InteractionIntent::Move(InteractionMovement::Next);
        assert!(matches!(
            choices.interact(intent).propagation,
            Propagation::Continue(_)
        ));
        choices.activate();
        assert!(choices.interact(intent).is_stopped());
        assert_eq!(choices.rows().selected_visible_index(), Some(1));
    }
}
