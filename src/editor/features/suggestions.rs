// src/editor/features/suggestions.rs

use crate::editor::EditorCore;
use crate::{
    ChoiceOutcome, DataProvider, InteractionIntent, InteractionMovement, RowsBoundaryBehavior,
    RowsSelectionAfterChange, SuggestionItem, SuggestionQuery,
};

impl<D: DataProvider> EditorCore<D> {
    #[cfg(all(feature = "suggestions", feature = "validation"))]
    fn allowed_value_suggestions(
        &self,
        field_index: usize,
        query: &str,
    ) -> Option<Vec<SuggestionItem>> {
        let allowed = self
            .ui_state
            .validation
            .get_field_config(field_index)?
            .allowed_values
            .as_ref()?;

        let items = allowed
            .values()
            .iter()
            .filter(|value| {
                if allowed.is_case_insensitive() {
                    value
                        .to_ascii_lowercase()
                        .starts_with(&query.to_ascii_lowercase())
                } else {
                    value.starts_with(query)
                }
            })
            .map(|value| SuggestionItem::new(value, value))
            .collect();

        Some(items)
    }

    #[cfg(feature = "suggestions")]
    fn field_supports_suggestions(&self, field_index: usize) -> bool {
        if self.data_provider.supports_suggestions(field_index) {
            return true;
        }

        #[cfg(feature = "validation")]
        {
            return self
                .ui_state
                .validation
                .get_field_config(field_index)
                .is_some_and(|config| config.allowed_values.is_some());
        }

        #[cfg(not(feature = "validation"))]
        false
    }

    #[cfg(feature = "suggestions")]
    fn suggestion_items(&self, field_index: usize, query: &str) -> Vec<SuggestionItem> {
        #[cfg(feature = "validation")]
        if let Some(items) = self.allowed_value_suggestions(field_index, query) {
            return items;
        }

        self.data_provider
            .fetch_suggestions_sync(field_index, query)
    }

    #[cfg(feature = "suggestions")]
    fn current_suggestion_query(&self) -> Option<SuggestionQuery> {
        let idx = self.current_field();
        if !self.field_supports_suggestions(idx) {
            return None;
        }

        self.data_provider
            .suggestion_query(idx, self.cursor_position())
    }

    #[cfg(feature = "suggestions")]
    fn set_active_suggestion_query(&mut self, field_index: usize, query: &SuggestionQuery) {
        self.ui_state.set_suggestion_context(field_index);
        self.ui_state.suggestions.active_query = Some(query.query.clone());
        self.ui_state.suggestions.replace_range = query.replace_range;
        self.suggestions.begin_loading();
        self.suggestions.rows_mut().clear();
        self.ui_state.suggestions.completion_text = None;
    }

    #[cfg(feature = "suggestions")]
    pub(crate) fn fetch_and_open_suggestions(&mut self) -> bool {
        let Some((idx, query)) = self.trigger_suggestions() else {
            return false;
        };

        let items = self.suggestion_items(idx, &query);
        if items.is_empty() {
            self.dismiss_suggestions();
            return false;
        }

        self.apply_suggestions(items);
        true
    }

    /// Compute inline completion for current selection and text
    fn compute_current_completion(&self) -> Option<String> {
        let typed = self
            .ui_state
            .suggestions
            .active_query
            .as_deref()
            .unwrap_or_else(|| self.current_text());
        let sugg = self.suggestions.rows().selected()?;
        self.data_provider
            .suggestion_completion(self.ui_state.current_field, typed, sugg)
    }

    /// Update UI state's completion text from current selection
    pub fn update_inline_completion(&mut self) {
        self.ui_state.suggestions.completion_text = self.compute_current_completion();
    }

    /// Open the suggestions UI for `field_index`
    pub fn open_suggestions(&mut self, field_index: usize) {
        self.ui_state.set_suggestion_context(field_index);
        self.suggestions.begin_loading();
        self.suggestions.rows_mut().clear();
    }

    /// Trigger suggestions - opens UI and returns request info for client to fetch data.
    /// Client should fetch data and call apply_suggestions().
    /// Returns Some((field_index, query)) if suggestions can be triggered, None otherwise.
    #[cfg(feature = "suggestions")]
    pub fn trigger_suggestions(&mut self) -> Option<(usize, String)> {
        // Suggestions complete one cursor's text; with several cursors there
        // is no single query.
        if self.has_multiple_cursors() {
            return None;
        }
        let idx = self.current_field();
        let query = self.current_suggestion_query()?;
        let query_text = query.query.clone();
        self.set_active_suggestion_query(idx, &query);
        Some((idx, query_text))
    }

    /// Apply fetched suggestions to the current open request.
    /// Does nothing when the request was dismissed or was never opened.
    #[cfg(feature = "suggestions")]
    pub fn apply_suggestions(&mut self, items: Vec<SuggestionItem>) {
        if !self.is_suggestions_open() {
            return;
        }
        self.suggestions
            .rows_mut()
            .replace(items, RowsSelectionAfterChange::First);
        self.suggestions
            .rows_mut()
            .set_boundary(RowsBoundaryBehavior::Wrap);
        self.suggestions.activate();

        if !self.suggestions.rows().is_empty() {
            self.update_inline_completion();
        } else {
            self.ui_state.suggestions.completion_text = None;
        }
    }

    /// Update the current open request with new query results.
    /// Does nothing when the request was dismissed or was never opened.
    #[cfg(feature = "suggestions")]
    pub fn update_suggestions(&mut self, items: Vec<SuggestionItem>) {
        if !self.is_suggestions_open() {
            return;
        }
        self.suggestions
            .rows_mut()
            .replace(items, RowsSelectionAfterChange::KeepVisibleIndex);
        self.suggestions
            .rows_mut()
            .set_boundary(RowsBoundaryBehavior::Wrap);
        self.suggestions.activate();

        if !self.suggestions.rows().is_empty() {
            self.update_inline_completion();
        } else {
            self.ui_state.suggestions.completion_text = None;
        }
    }

    /// Dismiss suggestions - closes UI and clears data.
    #[cfg(feature = "suggestions")]
    pub fn dismiss_suggestions(&mut self) {
        self.ui_state.clear_suggestion_context();
        self.suggestions.deactivate();
        self.suggestions.rows_mut().clear();
        self.ui_state.suggestions.completion_text = None;
    }

    /// Check suggestion trigger condition and update suggestions accordingly.
    /// This is called automatically when entering insert mode or changing text.
    #[cfg(feature = "suggestions")]
    pub fn check_suggestion_trigger(&mut self) {
        if self.has_multiple_cursors() {
            if self.is_suggestions_open() {
                self.dismiss_suggestions();
            }
            return;
        }
        let idx = self.current_field();
        if !self.field_supports_suggestions(idx) {
            if self.is_suggestions_open() {
                self.dismiss_suggestions();
            }
            return;
        }

        #[cfg(feature = "validation")]
        let has_allowed_values = self
            .ui_state
            .validation
            .get_field_config(idx)
            .is_some_and(|config| config.allowed_values.is_some());
        #[cfg(not(feature = "validation"))]
        let has_allowed_values = false;

        let trigger = if has_allowed_values {
            crate::SuggestionTrigger::WhenFieldStarts
        } else {
            self.data_provider.suggestion_trigger(idx)
        };
        let Some(query) = self.current_suggestion_query() else {
            if self.is_suggestions_open() {
                self.dismiss_suggestions();
            }
            return;
        };
        let query_text = query.query.as_str();
        let should_show = match trigger {
            crate::SuggestionTrigger::None => false,
            // WhenFieldStarts: show when in insert mode (empty shows all, typed filters)
            crate::SuggestionTrigger::WhenFieldStarts => true,
            crate::SuggestionTrigger::SpecialChar(ch) => query_text.starts_with(ch),
        };

        if should_show {
            let items = self.suggestion_items(idx, query_text);
            if items.is_empty() {
                if self.is_suggestions_open() {
                    self.dismiss_suggestions();
                }
            } else {
                if !self.is_suggestions_open() {
                    self.set_active_suggestion_query(idx, &query);
                } else {
                    self.ui_state.suggestions.active_query = Some(query.query.clone());
                    self.ui_state.suggestions.replace_range = query.replace_range;
                }
                self.apply_suggestions(items);
            }
        } else {
            if self.is_suggestions_open() {
                self.dismiss_suggestions();
            }
        }
    }

    /// Handle Escape key in normal mode (closes suggestions if active)
    pub fn handle_escape_readonly(&mut self) {
        if self.is_suggestions_open() {
            self.dismiss_suggestions();
        }
    }

    pub fn cancel_suggestions(&mut self) {
        self.dismiss_suggestions();
    }

    pub fn suggestions_next(&mut self) {
        self.handle_suggestion_intent(InteractionIntent::Move(InteractionMovement::Next));
    }

    pub fn suggestions_prev(&mut self) {
        self.handle_suggestion_intent(InteractionIntent::Move(InteractionMovement::Previous));
    }

    pub fn handle_suggestion_intent(&mut self, intent: InteractionIntent) -> bool {
        if self.suggestions.is_loading() {
            if matches!(intent, InteractionIntent::Exit) {
                self.dismiss_suggestions();
                return true;
            }
            return false;
        }

        if !self.suggestions.is_active() {
            let movement = match intent {
                InteractionIntent::Move(InteractionMovement::Next) => {
                    Some(InteractionMovement::Next)
                }
                InteractionIntent::Move(InteractionMovement::Previous) => {
                    Some(InteractionMovement::Previous)
                }
                _ => None,
            };
            let Some(movement) = movement else {
                return false;
            };
            if !self.fetch_and_open_suggestions() {
                return false;
            }
            if matches!(
                self.suggestions.handle(InteractionIntent::Move(movement)),
                ChoiceOutcome::Moved { .. }
            ) {
                self.update_inline_completion();
            }
            return true;
        }

        match self.suggestions.handle(intent) {
            ChoiceOutcome::Moved { .. } => {
                self.update_inline_completion();
                true
            }
            ChoiceOutcome::Selected { .. } => {
                let _ = self.apply_suggestion();
                true
            }
            ChoiceOutcome::ExitRequested => {
                self.dismiss_suggestions();
                true
            }
            ChoiceOutcome::Inactive
            | ChoiceOutcome::BoundaryReached { .. }
            | ChoiceOutcome::Unchanged { .. } => false,
        }
    }

    pub fn apply_suggestion(&mut self) -> Option<String> {
        if let Some(suggestion) = self.suggestions.rows().selected().cloned() {
            let field_index = self.ui_state.current_field;
            let query = SuggestionQuery {
                query: self
                    .ui_state
                    .suggestions
                    .active_query
                    .clone()
                    .unwrap_or_else(|| self.current_text().to_string()),
                replace_range: self.ui_state.suggestions.replace_range,
            };
            self.record_checkpoint(crate::editor::features::history::EditKind::Other);

            let cursor = self.data_provider.accept_suggestion(
                field_index,
                self.cursor_position(),
                &suggestion,
                &query,
            );

            self.set_cursor_raw(cursor);

            self.dismiss_suggestions();
            self.suggestions.rows_mut().clear();

            #[cfg(feature = "validation")]
            {
                let text = self.data_provider.field_value(field_index).to_string();
                let _ = self
                    .ui_state
                    .validation
                    .validate_field_content(field_index, &text);
            }

            return Some(suggestion.display_text);
        }
        None
    }
}

#[cfg(all(test, feature = "suggestions", feature = "validation"))]
mod tests {
    use super::*;
    use crate::ValidationConfigBuilder;

    struct AllowedValuesProvider {
        value: String,
    }

    impl DataProvider for AllowedValuesProvider {
        fn field_count(&self) -> usize {
            1
        }

        fn field_name(&self, _index: usize) -> &str {
            "choice"
        }

        fn field_value(&self, _index: usize) -> &str {
            &self.value
        }

        fn set_field_value(&mut self, _index: usize, value: String) {
            self.value = value;
        }

        fn validation_config(&self, _field_index: usize) -> Option<crate::ValidationConfig> {
            Some(
                ValidationConfigBuilder::new()
                    .with_allowed_values(vec!["alpha", "beta", "gamma"])
                    .build(),
            )
        }
    }

    #[test]
    fn allowed_values_automatically_drive_suggestions() {
        let mut editor = EditorCore::new(AllowedValuesProvider {
            value: String::new(),
        });

        editor.check_suggestion_trigger();

        assert!(editor.is_suggestions_open());
        assert_eq!(editor.suggestions().len(), 3);
        assert_eq!(editor.suggestions()[0].value_to_store, "alpha");

        editor.data_provider_mut().value = "g".to_string();
        editor.set_cursor_position(1);
        editor.check_suggestion_trigger();

        assert_eq!(editor.suggestions().len(), 1);
        assert_eq!(editor.suggestions()[0].value_to_store, "gamma");
        assert_eq!(editor.apply_suggestion().as_deref(), Some("gamma"));
        assert_eq!(editor.current_text(), "gamma");
        assert!(editor.validate_current_field().is_acceptable());
    }
}
