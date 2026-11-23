// src/editor/visibility.rs
use crate::{DataProvider, FieldVisibilityContext, editor::EditorCore};

impl<D: DataProvider> EditorCore<D> {
    pub fn field_is_visible(&self, field_index: usize) -> bool {
        field_index < self.data_provider.field_count()
            && self
                .data_provider
                .field_visibility(
                    field_index,
                    FieldVisibilityContext::new(Some(self.ui_state.current_field)),
                )
                .is_visible()
    }

    pub fn visible_fields(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        (0..self.data_provider.field_count())
            .filter(|field_index| self.field_is_visible(*field_index))
    }

    pub fn visible_field_indices(&self) -> Vec<usize> {
        self.visible_fields().collect()
    }

    pub fn visible_field_count(&self) -> usize {
        self.visible_fields().count()
    }

    pub fn field_is_navigable(&self, field_index: usize) -> bool {
        if !self.field_is_visible(field_index) {
            return false;
        }
        #[cfg(feature = "computed")]
        if self.ui_state.is_computed_field(field_index) {
            return self.ui_state.computed_navigation
                == crate::computed::ComputedFieldNavigation::Reachable
                && self.ui_state.current_mode != crate::canvas::modes::AppMode::Ins;
        }
        true
    }

    /// Whether an edit here would change a computed field: the current field,
    /// or any field the active selection spans.
    pub(crate) fn edit_touches_computed_field(&self) -> bool {
        #[cfg(feature = "computed")]
        {
            use crate::canvas::state::SelectionState;
            let current = self.ui_state.current_field;
            let anchor = match self.ui_state.selection {
                SelectionState::Characterwise { anchor } => anchor.0,
                SelectionState::Linewise { anchor_field } => anchor_field,
                SelectionState::None => current,
            };
            (anchor.min(current)..=anchor.max(current))
                .any(|field| self.ui_state.is_computed_field(field))
        }
        #[cfg(not(feature = "computed"))]
        false
    }

    pub fn navigable_fields(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        (0..self.data_provider.field_count())
            .filter(|field_index| self.field_is_navigable(*field_index))
    }

    pub fn navigable_field_indices(&self) -> Vec<usize> {
        self.navigable_fields().collect()
    }

    pub fn visible_position(&self, field_index: usize) -> Option<usize> {
        self.visible_fields()
            .position(|visible| visible == field_index)
    }

    pub fn first_visible_field(&self) -> Option<usize> {
        self.visible_fields().next()
    }

    pub fn last_visible_field(&self) -> Option<usize> {
        self.visible_fields().next_back()
    }

    pub fn first_navigable_field(&self) -> Option<usize> {
        self.navigable_fields().next()
    }

    pub fn last_navigable_field(&self) -> Option<usize> {
        self.navigable_fields().next_back()
    }

    pub(crate) fn previous_navigable_field(&self, field_index: usize) -> Option<usize> {
        (0..field_index.min(self.data_provider.field_count()))
            .rev()
            .find(|candidate| self.field_is_navigable(*candidate))
    }

    pub(crate) fn next_navigable_field(&self, field_index: usize) -> Option<usize> {
        (field_index.saturating_add(1)..self.data_provider.field_count())
            .find(|candidate| self.field_is_navigable(*candidate))
    }

    pub(crate) fn nearest_navigable_field(
        &self,
        requested: usize,
        previous: usize,
    ) -> Option<usize> {
        if self.field_is_navigable(requested) {
            return Some(requested);
        }
        if requested >= previous {
            self.next_navigable_field(requested)
                .or_else(|| self.previous_navigable_field(requested))
        } else {
            self.previous_navigable_field(requested)
                .or_else(|| self.next_navigable_field(requested))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FieldVisibility;

    struct ConditionalFields {
        values: Vec<String>,
        show_optional: bool,
    }

    impl ConditionalFields {
        fn new(show_optional: bool) -> Self {
            Self {
                values: vec![String::new(); 5],
                show_optional,
            }
        }
    }

    impl DataProvider for ConditionalFields {
        fn field_count(&self) -> usize {
            self.values.len()
        }

        fn field_name(&self, index: usize) -> &str {
            [
                "hidden start",
                "first",
                "optional",
                "controller",
                "dependent",
            ][index]
        }

        fn field_value(&self, index: usize) -> &str {
            &self.values[index]
        }

        fn set_field_value(&mut self, index: usize, value: String) {
            self.values[index] = value;
        }

        fn field_visibility(
            &self,
            field_index: usize,
            context: FieldVisibilityContext,
        ) -> FieldVisibility {
            match field_index {
                0 => FieldVisibility::Hidden,
                2 => FieldVisibility::when(self.show_optional),
                4 => FieldVisibility::when(
                    !self.values[4].is_empty()
                        || (!self.values[3].is_empty() && context.is_any_active(&[3, 4])),
                ),
                _ => FieldVisibility::Visible,
            }
        }
    }

    #[test]
    fn stable_indexes_skip_hidden_fields_during_navigation() {
        let mut editor = EditorCore::new(ConditionalFields::new(false));

        assert_eq!(editor.current_field(), 1);
        assert_eq!(editor.visible_field_indices(), vec![1, 3]);
        assert!(editor.move_down());
        assert_eq!(editor.current_field(), 3);
        assert!(!editor.move_down());

        editor.data_provider.show_optional = true;
        assert_eq!(editor.visible_field_indices(), vec![1, 2, 3]);
        assert!(editor.move_up());
        assert_eq!(editor.current_field(), 2);
    }

    #[test]
    fn dependent_field_can_follow_focus_then_hide_after_the_group() {
        let mut editor = EditorCore::new(ConditionalFields::new(false));
        editor.transition_to_field(3).unwrap();
        editor.data_provider.values[3] = "0905 123 456".to_string();

        assert_eq!(editor.visible_field_indices(), vec![1, 3, 4]);
        assert!(editor.move_down());
        assert_eq!(editor.current_field(), 4);
        assert!(editor.move_down() == false);

        editor.transition_to_field(1).unwrap();
        assert_eq!(editor.visible_field_indices(), vec![1, 3]);
    }
}
