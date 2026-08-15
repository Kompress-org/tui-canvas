// src/editor/navigation.rs
use crate::DataProvider;
use crate::canvas::state::SelectionState;
use crate::editor::EditorCore;

/// Where a host-requested cursor placement lands within the target field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorColumnPlacement {
    Start,
    End,
    Preserve,
    Column(usize),
}

/// The resolved cursor location after a host-requested placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorLocation {
    pub field_index: usize,
    pub column: usize,
}

impl<D: DataProvider> EditorCore<D> {
    /// Place the cursor in a field as one atomic, host-controlled operation.
    ///
    /// This is intended for page-level state changes such as loading another
    /// record. It deliberately does not run the previous field's blur
    /// validation: the host has already replaced the page data, so there is no
    /// previous field value left to validate. Hidden and computed fields are
    /// resolved to the nearest navigable field.
    pub fn place_cursor(
        &mut self,
        requested_field: usize,
        placement: CursorColumnPlacement,
    ) -> Option<CursorLocation> {
        let field_count = self.data_provider.field_count();
        if field_count == 0 {
            self.clamp_current_field_to_count(0);
            return None;
        }

        let previous_field = self.clamp_current_field_to_count(field_count).unwrap_or(0);
        let preserved_column = self.ui_state.ideal_cursor_column;

        #[cfg(feature = "computed")]
        let requested_field =
            self.resolved_navigable_field(requested_field, previous_field, field_count);
        #[cfg(not(feature = "computed"))]
        let requested_field = requested_field.min(field_count - 1);

        let target_field = self
            .nearest_navigable_field(requested_field, previous_field)
            .or_else(|| self.first_navigable_field())?;

        if target_field != previous_field {
            self.break_undo_coalescing();
            self.ui_state.move_to_field(target_field, field_count);
        }

        let value_len = self.current_text().chars().count();
        let requested_column = match placement {
            CursorColumnPlacement::Start => 0,
            CursorColumnPlacement::End => value_len,
            CursorColumnPlacement::Preserve => preserved_column,
            CursorColumnPlacement::Column(column) => column,
        };
        self.set_cursor_for_mode(requested_column, value_len);
        if matches!(placement, CursorColumnPlacement::Preserve) {
            self.ui_state.ideal_cursor_column = preserved_column;
        }
        self.ui_state.selection = SelectionState::None;

        #[cfg(feature = "suggestions")]
        self.dismiss_suggestions();

        Some(CursorLocation {
            field_index: self.current_field(),
            column: self.cursor_position(),
        })
    }

    /// Resolves the target field, skipping those computed by scripts rather than human input.
    #[cfg(feature = "computed")]
    fn resolved_navigable_field(
        &self,
        requested_field: usize,
        prev_field: usize,
        field_count: usize,
    ) -> usize {
        let target_field = requested_field.min(field_count - 1);

        let Some(computed_state) = &self.ui_state.computed else {
            return target_field;
        };

        if !computed_state.is_computed_field(target_field) {
            return target_field;
        }

        let search_forward_first = target_field >= prev_field;

        let mut search_forward =
            || ((target_field + 1)..field_count).find(|&i| !computed_state.is_computed_field(i));
        let mut search_backward = || {
            (0..target_field)
                .rev()
                .find(|&i| !computed_state.is_computed_field(i))
        };

        if search_forward_first {
            search_forward()
                .or_else(&mut search_backward)
                .unwrap_or(prev_field)
        } else {
            search_backward()
                .or_else(&mut search_forward)
                .unwrap_or(prev_field)
        }
    }

    pub fn transition_to_field(&mut self, new_field: usize) -> anyhow::Result<()> {
        let field_count = self.data_provider.field_count();
        if field_count == 0 {
            self.clamp_current_field_to_count(field_count);
            return Ok(());
        }

        let prev_field = self.clamp_current_field_to_count(field_count).unwrap_or(0);

        #[cfg(feature = "computed")]
        let requested_field = self.resolved_navigable_field(new_field, prev_field, field_count);
        #[cfg(not(feature = "computed"))]
        let requested_field = new_field.min(field_count - 1);
        let Some(target_field) = self.nearest_navigable_field(requested_field, prev_field) else {
            return Ok(());
        };

        if target_field == prev_field {
            return Ok(());
        }

        // Actually switching fields ends any in-progress undo-coalescing run, so
        // each field's insert run stays its own undo step. A no-op transition must
        // not break the run: paradigm insert-entry goes through here on every
        // keystroke (the wrappers call `enter_edit_mode` per typed character),
        // which would otherwise degrade undo to one character at a time.
        self.break_undo_coalescing();

        #[cfg(feature = "validation")]
        self.ui_state.validation.clear_last_switch_block();

        #[cfg(all(feature = "validation", not(feature = "validation-diagnostics")))]
        {
            let current_text = self.current_text();
            if !self
                .ui_state
                .validation
                .allows_field_switch(prev_field, current_text)
            {
                if let Some(reason) = self
                    .ui_state
                    .validation
                    .field_switch_block_reason(prev_field, current_text)
                {
                    self.ui_state
                        .validation
                        .set_last_switch_block(reason.clone());
                    tracing::debug!("Field switch blocked: {}", reason);
                    return Err(anyhow::anyhow!("Cannot switch fields: {}", reason));
                }
            }
        }

        #[cfg(feature = "validation")]
        {
            let text = self.data_provider.field_value(prev_field).to_string();
            let _ = self
                .ui_state
                .validation
                .validate_field_content(prev_field, &text);

            if let Some(cfg) = self.ui_state.validation.get_field_config(prev_field) {
                if cfg.external_validation_enabled && !text.is_empty() {
                    self.set_external_validation(
                        prev_field,
                        crate::validation::ExternalValidationState::Validating,
                    );

                    if let Some(cb) = self.external_validation_callback.as_mut() {
                        let final_state = cb(prev_field, &text);
                        self.set_external_validation(prev_field, final_state);
                    }
                }
            }

            self.ui_state.validation.mark_field_blurred(prev_field);
        }

        let ideal_cursor_column = self.ui_state.ideal_cursor_column;
        self.ui_state.move_to_field(target_field, field_count);

        let current_text = self.current_text();
        let max_pos = current_text.chars().count();
        self.set_cursor_for_mode(ideal_cursor_column, max_pos);
        self.ui_state.ideal_cursor_column = ideal_cursor_column;

        #[cfg(feature = "suggestions")]
        {
            self.dismiss_suggestions();
        }

        Ok(())
    }

    /// Move to first line (vim gg)
    pub fn move_first_line(&mut self) -> anyhow::Result<()> {
        if let Some(first) = self.first_navigable_field() {
            self.transition_to_field(first)
        } else {
            Ok(())
        }
    }

    /// Move to last line (vim G)
    pub fn move_last_line(&mut self) -> anyhow::Result<()> {
        if let Some(last) = self.last_navigable_field() {
            self.transition_to_field(last)
        } else {
            Ok(())
        }
    }

    /// Wrap width of `field` as published by the last render pass, when that
    /// field renders wrapped (field-wrap).
    #[cfg(feature = "field-wrap")]
    fn field_wrap_width(&self, field: usize) -> Option<u16> {
        let width = self
            .ui_state
            .field_wrap_widths
            .borrow()
            .get(field)
            .copied()
            .flatten()?;
        (width > 0).then_some(width)
    }

    /// Move the cursor to the visual row of the wrapped active field nearest
    /// its ideal column, without disturbing the ideal column itself: walking
    /// through a wrapped field and back out must return the cursor to where
    /// it started.
    #[cfg(feature = "field-wrap")]
    fn set_cursor_to_wrapped_row(
        &mut self,
        text: &str,
        target_row: u16,
        content_col: u16,
        width: u16,
    ) {
        let target_col = crate::gui_utils::wrapped_visual_col(target_row, content_col, width);
        let target =
            crate::gui_utils::char_index_at_wrapped_rowcol(text, target_row, target_col, width);
        let ideal_cursor_column = self.ui_state.ideal_cursor_column;
        self.set_cursor_for_mode(target, text.chars().count());
        self.ui_state.ideal_cursor_column = ideal_cursor_column;
    }

    /// Move one visual row within the active field when it renders wrapped
    /// across several rows (field-wrap). Returns false when the cursor sits on
    /// the field's first/last visual row — the caller then leaves the field —
    /// or when the active field is not wrapped at all.
    #[cfg(feature = "field-wrap")]
    fn move_within_wrapped_field(&mut self, down: bool) -> bool {
        let Some(width) = self.field_wrap_width(self.ui_state.current_field) else {
            return false;
        };

        let text = self.current_text().to_string();
        let cursor = self.cursor_position().min(text.chars().count());
        let (row, col) = crate::gui_utils::wrapped_cursor_position(&text, cursor, width);
        let content_col = crate::gui_utils::wrapped_content_col(row, col, width);
        let target_row = if down {
            // The cursor itself can occupy a blank row past the content, so
            // count it as a visual row too.
            let rows = crate::gui_utils::wrapped_row_count(&text, width).max(row + 1);
            if row + 1 >= rows {
                return false;
            }
            row + 1
        } else {
            if row == 0 {
                return false;
            }
            row - 1
        };

        self.set_cursor_to_wrapped_row(&text, target_row, content_col, width);
        true
    }

    /// After entering a wrapped field vertically, land on the visual row
    /// adjacent to where the cursor came from — the last row when arriving
    /// from below, the first when arriving from above — at the ideal column.
    #[cfg(feature = "field-wrap")]
    fn enter_wrapped_field_edge_row(&mut self, from_below: bool) {
        let Some(width) = self.field_wrap_width(self.ui_state.current_field) else {
            return;
        };
        let text = self.current_text().to_string();
        let target_row = if from_below {
            crate::gui_utils::wrapped_row_count(&text, width).saturating_sub(1)
        } else {
            0
        };
        let col = self.ui_state.ideal_cursor_column.min(u16::MAX as usize) as u16;
        self.set_cursor_to_wrapped_row(&text, target_row, col, width);
    }

    /// Move to previous field (vim k / up)
    /// Returns true if moved, false if already at top
    pub fn move_up(&mut self) -> bool {
        #[cfg(feature = "field-wrap")]
        if self.move_within_wrapped_field(false) {
            return true;
        }
        let before = self.ui_state.current_field;
        let Some(new_field) = self.previous_navigable_field(before) else {
            return false;
        };
        let moved =
            self.transition_to_field(new_field).is_ok() && self.ui_state.current_field != before;
        #[cfg(feature = "field-wrap")]
        if moved {
            self.enter_wrapped_field_edge_row(true);
        }
        moved
    }

    /// Move to next field (vim j / down)
    /// Returns true if moved, false if already at bottom
    pub fn move_down(&mut self) -> bool {
        #[cfg(feature = "field-wrap")]
        if self.move_within_wrapped_field(true) {
            return true;
        }
        let before = self.ui_state.current_field;
        let Some(new_field) = self.next_navigable_field(before) else {
            return false;
        };
        let moved =
            self.transition_to_field(new_field).is_ok() && self.ui_state.current_field != before;
        #[cfg(feature = "field-wrap")]
        if moved {
            self.enter_wrapped_field_edge_row(false);
        }
        moved
    }

    /// Move to next field cyclic
    pub fn move_to_next_field(&mut self) -> anyhow::Result<()> {
        let Some(new_field) = self
            .next_navigable_field(self.ui_state.current_field)
            .or_else(|| self.first_navigable_field())
        else {
            return Ok(());
        };
        self.transition_to_field(new_field)
    }

    pub fn prev_field(&mut self) -> bool {
        self.move_up()
    }

    pub fn next_field(&mut self) -> bool {
        self.move_down()
    }
}

#[cfg(all(test, feature = "computed"))]
mod tests {
    use super::*;
    use crate::computed::{ComputedContext, ComputedProvider};

    #[derive(Clone, Default)]
    struct TestProvider {
        fields: Vec<(&'static str, String)>,
    }

    impl TestProvider {
        fn new(names: &[&'static str]) -> Self {
            Self {
                fields: names.iter().map(|name| (*name, String::new())).collect(),
            }
        }
    }

    impl DataProvider for TestProvider {
        fn field_count(&self) -> usize {
            self.fields.len()
        }

        fn field_name(&self, index: usize) -> &str {
            self.fields[index].0
        }

        fn field_value(&self, index: usize) -> &str {
            &self.fields[index].1
        }

        fn set_field_value(&mut self, index: usize, value: String) {
            self.fields[index].1 = value;
        }
    }

    struct TestComputedProvider;

    impl ComputedProvider for TestComputedProvider {
        fn handles_field(&self, field_index: usize) -> bool {
            matches!(field_index, 2 | 3 | 4)
        }

        fn field_dependencies(&self, _field_index: usize) -> Vec<usize> {
            vec![0]
        }

        fn compute_field(&mut self, _context: ComputedContext) -> String {
            String::new()
        }
    }

    #[test]
    fn move_down_skips_trailing_computed_fields() {
        let provider = TestProvider::new(&["a", "b", "c", "d", "e"]);
        let mut editor = EditorCore::new(provider);
        editor.register_computed_provider(&TestComputedProvider);

        assert!(editor.transition_to_field(1).is_ok());
        assert_eq!(editor.current_field(), 1);

        assert!(!editor.move_down());
        assert_eq!(editor.current_field(), 1);
    }

    #[test]
    fn move_last_line_lands_on_last_editable_field() {
        let provider = TestProvider::new(&["a", "b", "c", "d", "e"]);
        let mut editor = EditorCore::new(provider);
        editor.register_computed_provider(&TestComputedProvider);

        assert!(editor.move_last_line().is_ok());
        assert_eq!(editor.current_field(), 1);
    }

}

#[cfg(test)]
mod cursor_placement_tests {
    use super::*;

    #[derive(Default)]
    struct CursorProvider {
        values: Vec<String>,
    }

    impl DataProvider for CursorProvider {
        fn field_count(&self) -> usize {
            self.values.len()
        }

        fn field_name(&self, _index: usize) -> &str {
            "field"
        }

        fn field_value(&self, index: usize) -> &str {
            &self.values[index]
        }

        fn set_field_value(&mut self, index: usize, value: String) {
            self.values[index] = value;
        }
    }

    #[test]
    fn host_cursor_placement_changes_field_and_uses_requested_edge() {
        let provider = CursorProvider {
            values: vec![String::new(), "value".to_string()],
        };
        let mut editor = EditorCore::new(provider);
        editor.enter_edit_mode();

        let location = editor
            .place_cursor(1, CursorColumnPlacement::End)
            .unwrap();

        assert_eq!(
            location,
            CursorLocation {
                field_index: 1,
                column: 5,
            }
        );
        assert_eq!(editor.current_field(), 1);
        assert_eq!(editor.cursor_position(), 5);
    }

    #[test]
    fn host_cursor_placement_preserves_and_clamps_column() {
        let provider = CursorProvider {
            values: vec!["source".to_string(), "to".to_string()],
        };
        let mut editor = EditorCore::new(provider);
        editor.enter_edit_mode();
        editor.set_cursor_position(4);

        let location = editor
            .place_cursor(1, CursorColumnPlacement::Preserve)
            .unwrap();

        assert_eq!(
            location,
            CursorLocation {
                field_index: 1,
                column: 2,
            }
        );
        assert_eq!(editor.ui_state.ideal_cursor_column(), 4);

        editor.data_provider_mut().values[0] = "long enough".to_string();
        let location = editor
            .place_cursor(0, CursorColumnPlacement::Preserve)
            .unwrap();
        assert_eq!(location.column, 4);
    }
}
