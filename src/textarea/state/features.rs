// src/textarea/state/features.rs
//! Feature-gated helpers (validation, computed, history, suggestions)
//! re-exposed from the underlying [`EditorCore`].
// src/textarea/state.rs
use crate::textarea::provider::TextAreaDataProvider;




use super::*;

/// Validation helpers, re-exposed from the underlying [`EditorCore`] so they are
/// part of `TextAreaState`'s own public API.
#[cfg(feature = "validation")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn set_validation_enabled(&mut self, enabled: bool) {
        self.core.set_validation_enabled(enabled);
    }

    pub fn is_validation_enabled(&self) -> bool {
        self.core.is_validation_enabled()
    }

    pub fn set_field_validation(
        &mut self,
        field_index: usize,
        config: crate::validation::ValidationConfig,
    ) {
        self.core.set_field_validation(field_index, config);
    }

    pub fn remove_field_validation(&mut self, field_index: usize) {
        self.core.remove_field_validation(field_index);
    }

    pub fn validate_current_field(&mut self) -> crate::validation::ValidationResult {
        self.core.validate_current_field()
    }

    pub fn validate_field(
        &mut self,
        field_index: usize,
    ) -> Option<crate::validation::ValidationResult> {
        self.core.validate_field(field_index)
    }

    pub fn clear_validation_results(&mut self) {
        self.core.clear_validation_results();
    }

    pub fn validation_summary(&self) -> crate::validation::ValidationSummary {
        self.core.validation_summary()
    }

    pub fn can_switch_fields(&self) -> bool {
        self.core.can_switch_fields()
    }

    pub fn field_switch_block_reason(&self) -> Option<String> {
        self.core.field_switch_block_reason()
    }

    pub fn last_switch_block(&self) -> Option<&str> {
        self.core.last_switch_block()
    }

    pub fn current_limits_status_text(&self) -> Option<String> {
        self.core.current_limits_status_text()
    }

    pub fn current_formatter_warning(&self) -> Option<String> {
        self.core.current_formatter_warning()
    }

    pub fn external_validation_of(
        &self,
        field_index: usize,
    ) -> crate::validation::ExternalValidationState {
        self.core.external_validation_of(field_index)
    }

    pub fn clear_all_external_validation(&mut self) {
        self.core.clear_all_external_validation();
    }

    pub fn clear_external_validation(&mut self, field_index: usize) {
        self.core.clear_external_validation(field_index);
    }

    pub fn set_external_validation(
        &mut self,
        field_index: usize,
        state: crate::validation::ExternalValidationState,
    ) {
        self.core.set_external_validation(field_index, state);
    }

    pub fn set_external_validation_callback<F>(&mut self, callback: F)
    where
        F: FnMut(usize, &str) -> crate::validation::ExternalValidationState + Send + Sync + 'static,
    {
        self.core.set_external_validation_callback(callback);
    }
}

/// Computed-field helpers, re-exposed from the underlying [`EditorCore`].
#[cfg(feature = "computed")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn register_computed_provider<C>(&mut self, provider: &C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.register_computed_provider(provider);
    }

    pub fn set_computed_provider<C>(&mut self, provider: C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.set_computed_provider(provider);
    }

    pub fn recompute_fields<C>(&mut self, provider: &mut C, field_indices: &[usize])
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.recompute_fields(provider, field_indices);
    }

    pub fn recompute_all_fields<C>(&mut self, provider: &mut C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.recompute_all_fields(provider);
    }

    pub fn on_field_changed<C>(&mut self, provider: &mut C, changed_field: usize)
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.on_field_changed(provider, changed_field);
    }

    pub fn effective_field_value(&self, field_index: usize) -> String {
        self.core.effective_field_value(field_index)
    }
}

/// Undo/redo, re-exposed from the underlying [`EditorCore`].
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn undo(&mut self) -> bool {
        self.core.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.core.redo()
    }

    pub fn can_undo(&self) -> bool {
        self.core.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.core.can_redo()
    }

    pub fn clear_history(&mut self) {
        self.core.clear_history();
    }

    pub fn set_history_limit(&mut self, limit: usize) {
        self.core.set_history_limit(limit);
    }
}

/// Dropdown suggestions, re-exposed from the underlying [`EditorCore`] so that
/// `TextInput`, `TextArea`, and `TextFormState` all share one suggestions
/// mechanism. Render the dropdown with
/// `canvas::suggestions::render::render_suggestions_dropdown(.., self.core())`.
#[cfg(feature = "suggestions")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn open_suggestions(&mut self, field_index: usize) {
        self.core.open_suggestions(field_index);
    }

    pub fn check_suggestion_trigger(&mut self) {
        self.core.check_suggestion_trigger();
    }

    pub fn trigger_suggestions(&mut self) -> Option<(usize, String)> {
        self.core.trigger_suggestions()
    }

    /// Apply results only when a suggestions request is open; otherwise does nothing.
    pub fn apply_suggestions(&mut self, items: Vec<crate::SuggestionItem>) {
        self.core.apply_suggestions(items);
    }

    /// Update results only when a suggestions request is open; otherwise does nothing.
    pub fn update_suggestions(&mut self, items: Vec<crate::SuggestionItem>) {
        self.core.update_suggestions(items);
    }

    pub fn dismiss_suggestions(&mut self) {
        self.core.dismiss_suggestions();
    }

    pub fn cancel_suggestions(&mut self) {
        self.core.cancel_suggestions();
    }

    pub fn suggestions_next(&mut self) {
        self.core.suggestions_next();
    }

    pub fn suggestions_prev(&mut self) {
        self.core.suggestions_prev();
    }

    pub fn apply_suggestion(&mut self) -> Option<String> {
        self.core.apply_suggestion()
    }

    pub fn is_suggestions_open(&self) -> bool {
        self.core.is_suggestions_open()
    }

    pub fn is_suggestions_loading(&self) -> bool {
        self.core.is_suggestions_loading()
    }

    pub fn dropdown_suggestions(&self) -> &[crate::SuggestionItem] {
        self.core.suggestions()
    }
}
