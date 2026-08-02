//! Shared protocol for composing deterministic interaction controllers.

use super::InteractionIntent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Propagation {
    Stop,
    Continue(InteractionIntent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateChange {
    Changed,
    Unchanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractionResponse<E> {
    pub propagation: Propagation,
    pub change: StateChange,
    pub effects: Vec<E>,
}

impl<E> InteractionResponse<E> {
    pub fn stop(change: StateChange) -> Self {
        Self {
            propagation: Propagation::Stop,
            change,
            effects: Vec::new(),
        }
    }

    pub fn continue_with(intent: InteractionIntent) -> Self {
        Self {
            propagation: Propagation::Continue(intent),
            change: StateChange::Unchanged,
            effects: Vec::new(),
        }
    }

    pub fn with_effect(mut self, effect: E) -> Self {
        self.effects.push(effect);
        self
    }

    pub fn map_effect<F, O>(self, mut map: F) -> InteractionResponse<O>
    where
        F: FnMut(E) -> O,
    {
        InteractionResponse {
            propagation: self.propagation,
            change: self.change,
            effects: self.effects.into_iter().map(&mut map).collect(),
        }
    }

    pub fn is_stopped(&self) -> bool {
        matches!(self.propagation, Propagation::Stop)
    }
}

pub trait InteractionController {
    type Effect;

    fn interact(
        &mut self,
        intent: InteractionIntent,
    ) -> InteractionResponse<Self::Effect>;
}

pub fn route_child_first<Child, Owner, Effect, Map>(
    child: Option<&mut Child>,
    owner: &mut Owner,
    intent: InteractionIntent,
    map_child_effect: Map,
) -> InteractionResponse<Effect>
where
    Child: InteractionController,
    Owner: InteractionController<Effect = Effect>,
    Map: FnMut(Child::Effect) -> Effect,
{
    let Some(child) = child else {
        return owner.interact(intent);
    };

    let child_response = child.interact(intent).map_effect(map_child_effect);
    match child_response.propagation {
        Propagation::Stop => child_response,
        Propagation::Continue(next) => {
            let mut owner_response = owner.interact(next);
            if child_response.change == StateChange::Changed {
                owner_response.change = StateChange::Changed;
            }
            let mut effects = child_response.effects;
            effects.append(&mut owner_response.effects);
            owner_response.effects = effects;
            owner_response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{InteractionMovement, Rows, RowsOutcome};

    struct RowsController {
        rows: Rows<i32>,
    }

    impl InteractionController for RowsController {
        type Effect = &'static str;

        fn interact(
            &mut self,
            intent: InteractionIntent,
        ) -> InteractionResponse<Self::Effect> {
            match self.rows.handle(intent) {
                RowsOutcome::Moved { .. } => InteractionResponse::stop(StateChange::Changed),
                RowsOutcome::Selected { .. } => InteractionResponse::stop(StateChange::Unchanged)
                    .with_effect("selected"),
                RowsOutcome::BoundaryReached { .. }
                | RowsOutcome::ExitRequested
                | RowsOutcome::Unchanged { .. } => InteractionResponse::continue_with(intent),
            }
        }
    }

    #[test]
    fn child_first_routing_stops_or_continues_without_state_inspection() {
        let mut child = RowsController { rows: Rows::new([1, 2]) };
        let mut owner = RowsController { rows: Rows::new([3, 4]) };
        let response = route_child_first(
            Some(&mut child),
            &mut owner,
            InteractionIntent::Move(InteractionMovement::Next),
            |effect| effect,
        );
        assert!(response.is_stopped());
        assert_eq!(child.rows.selected_visible_index(), Some(1));
        assert_eq!(owner.rows.selected_visible_index(), Some(0));

        child.rows.clear();
        let response = route_child_first(
            Some(&mut child),
            &mut owner,
            InteractionIntent::Move(InteractionMovement::Next),
            |effect| effect,
        );
        assert!(response.is_stopped());
        assert_eq!(owner.rows.selected_visible_index(), Some(1));
    }
}
