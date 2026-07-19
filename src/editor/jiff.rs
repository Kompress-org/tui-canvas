use crate::{DataProvider, editor::EditorCore, jiff::JiffFieldType};

impl<D: DataProvider> EditorCore<D> {
    pub(crate) fn jiff_field_type(&self, field_index: usize) -> Option<JiffFieldType> {
        self.data_provider.jiff_field_type(field_index)
    }

    pub(crate) fn begin_jiff_edit(&mut self, field_index: usize) -> anyhow::Result<bool> {
        let Some(field_type) = self.jiff_field_type(field_index) else {
            return Ok(false);
        };
        if self.jiff_sessions.contains_key(&field_index) {
            return Ok(true);
        }

        let value = self.data_provider.field_value(field_index).to_string();
        let mut session = field_type
            .begin_edit(&value)
            .map_err(|error| anyhow::anyhow!(error))?;
        session.set_cursor_slot(self.ui_state.cursor_pos);
        self.jiff_sessions.insert(field_index, session);
        Ok(true)
    }

    pub(crate) fn try_jiff_insert(&mut self, character: char) -> anyhow::Result<bool> {
        let field_index = self.ui_state.current_field;
        if !self.begin_jiff_edit(field_index)? {
            return Ok(false);
        }

        let changed = self
            .jiff_sessions
            .get_mut(&field_index)
            .is_some_and(|session| session.insert(character));
        if changed {
            self.sync_jiff_value(field_index, crate::editor::features::history::EditKind::Insert);
            self.sync_cursor_from_jiff_session(field_index);
        }
        Ok(true)
    }

    pub(crate) fn try_jiff_delete_backward(&mut self) -> anyhow::Result<bool> {
        let field_index = self.ui_state.current_field;
        if !self.begin_jiff_edit(field_index)? {
            return Ok(false);
        }
        let changed = self
            .jiff_sessions
            .get_mut(&field_index)
            .is_some_and(|session| session.delete_backward());
        if changed {
            self.sync_jiff_value(field_index, crate::editor::features::history::EditKind::Delete);
            self.sync_cursor_from_jiff_session(field_index);
        }
        Ok(true)
    }

    pub(crate) fn try_jiff_delete_forward(&mut self) -> anyhow::Result<bool> {
        let field_index = self.ui_state.current_field;
        if !self.begin_jiff_edit(field_index)? {
            return Ok(false);
        }
        let changed = self
            .jiff_sessions
            .get_mut(&field_index)
            .is_some_and(|session| session.delete_forward());
        if changed {
            self.sync_jiff_value(field_index, crate::editor::features::history::EditKind::Delete);
            self.sync_cursor_from_jiff_session(field_index);
        }
        Ok(true)
    }

    pub(crate) fn try_jiff_move_left(&mut self) -> anyhow::Result<bool> {
        let field_index = self.ui_state.current_field;
        if !self.begin_jiff_edit(field_index)? {
            return Ok(false);
        }
        if let Some(session) = self.jiff_sessions.get_mut(&field_index) {
            session.move_left();
        }
        self.sync_cursor_from_jiff_session(field_index);
        Ok(true)
    }

    pub(crate) fn try_jiff_move_right(&mut self) -> anyhow::Result<bool> {
        let field_index = self.ui_state.current_field;
        if !self.begin_jiff_edit(field_index)? {
            return Ok(false);
        }
        if let Some(session) = self.jiff_sessions.get_mut(&field_index) {
            session.move_right();
        }
        self.sync_cursor_from_jiff_session(field_index);
        Ok(true)
    }

    pub(crate) fn try_jiff_move_start(&mut self) -> bool {
        let field_index = self.ui_state.current_field;
        let Some(session) = self.jiff_sessions.get_mut(&field_index) else {
            return false;
        };
        session.move_start();
        self.sync_cursor_from_jiff_session(field_index);
        true
    }

    pub(crate) fn try_jiff_move_end(&mut self) -> bool {
        let field_index = self.ui_state.current_field;
        let Some(session) = self.jiff_sessions.get_mut(&field_index) else {
            return false;
        };
        session.move_end();
        self.sync_cursor_from_jiff_session(field_index);
        true
    }

    pub(crate) fn finish_jiff_edit(&mut self, field_index: usize) -> anyhow::Result<()> {
        let result = self
            .jiff_sessions
            .get(&field_index)
            .map(|session| session.canonical_value());
        let Some(result) = result else {
            return Ok(());
        };

        match result {
            Ok(value) => {
                self.store_jiff_value(
                    field_index,
                    value,
                    crate::editor::features::history::EditKind::Other,
                );
                self.jiff_sessions.remove(&field_index);
                Ok(())
            }
            Err(error) => {
                if let Some(session) = self.jiff_sessions.get_mut(&field_index) {
                    session.set_last_error(error.to_string());
                }
                Err(anyhow::anyhow!(error))
            }
        }
    }

    pub(crate) fn cancel_jiff_edit(&mut self, field_index: usize) {
        let Some(session) = self.jiff_sessions.remove(&field_index) else {
            return;
        };
        let committed = session.committed_value().to_string();
        if self.data_provider.field_value(field_index) != committed {
            self.replace_field_value(field_index, committed);
        }
    }

    pub(crate) fn jiff_display_text(&self, field_index: usize) -> Option<String> {
        let field_type = self.jiff_field_type(field_index)?;
        if let Some(session) = self.jiff_sessions.get(&field_index) {
            return Some(session.render());
        }

        let value = self.data_provider.field_value(field_index);
        if value.is_empty() {
            return field_type.begin_edit("").ok().map(|session| session.render());
        }
        Some(field_type.display_value(value))
    }

    pub(crate) fn jiff_display_cursor_position(&self, field_index: usize) -> Option<usize> {
        self.jiff_sessions
            .get(&field_index)
            .map(|session| session.display_cursor_position())
    }

    pub fn current_jiff_error(&self) -> Option<&str> {
        self.jiff_sessions
            .get(&self.ui_state.current_field)
            .and_then(|session| session.last_error())
    }

    /// Finalize the active structured Jiff field before the host consumes the
    /// provider, for example when saving a form.
    pub fn finish_current_jiff_edit(&mut self) -> anyhow::Result<()> {
        self.finish_jiff_edit(self.ui_state.current_field)
    }

    pub(crate) fn clear_jiff_sessions(&mut self) {
        self.jiff_sessions.clear();
    }

    fn sync_jiff_value(
        &mut self,
        field_index: usize,
        edit_kind: crate::editor::features::history::EditKind,
    ) {
        let result = self
            .jiff_sessions
            .get(&field_index)
            .filter(|session| session.is_empty() || session.is_complete())
            .map(|session| session.canonical_value());

        match result {
            Some(Ok(value)) => {
                self.store_jiff_value(field_index, value.clone(), edit_kind);
                if let Some(session) = self.jiff_sessions.get_mut(&field_index) {
                    session.set_committed_value(value);
                }
            }
            Some(Err(error)) => {
                if let Some(session) = self.jiff_sessions.get_mut(&field_index) {
                    session.set_last_error(error.to_string());
                }
            }
            None => {}
        }
    }

    fn store_jiff_value(
        &mut self,
        field_index: usize,
        value: String,
        edit_kind: crate::editor::features::history::EditKind,
    ) {
        if self.data_provider.field_value(field_index) == value {
            return;
        }
        self.record_checkpoint(edit_kind);
        self.replace_field_value(field_index, value.clone());

        #[cfg(feature = "validation")]
        {
            let _ = self
                .ui_state
                .validation
                .validate_field_content(field_index, &value);
        }
    }

    fn sync_cursor_from_jiff_session(&mut self, field_index: usize) {
        if let Some(session) = self.jiff_sessions.get(&field_index) {
            self.set_cursor_raw(session.cursor_slot());
        }
    }
}

#[cfg(all(test, feature = "validation"))]
mod tests {
    use super::*;
    use crate::canvas::modes::AppMode;

    #[derive(Clone)]
    struct Provider {
        values: Vec<String>,
        types: Vec<Option<JiffFieldType>>,
    }

    impl DataProvider for Provider {
        fn field_count(&self) -> usize {
            self.values.len()
        }

        fn field_name(&self, index: usize) -> &str {
            if index == 0 { "temporal" } else { "plain" }
        }

        fn field_value(&self, index: usize) -> &str {
            &self.values[index]
        }

        fn set_field_value(&mut self, index: usize, value: String) {
            self.values[index] = value;
        }

        fn jiff_field_type(&self, field_index: usize) -> Option<JiffFieldType> {
            self.types.get(field_index).copied().flatten()
        }
    }

    fn date_editor() -> EditorCore<Provider> {
        EditorCore::new(Provider {
            values: vec![String::new(), String::new()],
            types: vec![Some(JiffFieldType::Date), None],
        })
    }

    #[test]
    fn date_field_is_automatic_and_commits_only_when_complete() {
        let mut editor = date_editor();
        assert_eq!(editor.current_display_text(), "____-__-__");
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        assert_eq!(editor.current_display_text(), "____-__-__");

        editor.insert_text("2026071").unwrap();
        assert_eq!(editor.current_display_text(), "2026-07-1_");
        assert_eq!(editor.data_provider().field_value(0), "");
        assert!(editor.transition_to_field(1).is_err());

        editor.insert_char('8').unwrap();
        assert_eq!(editor.data_provider().field_value(0), "2026-07-18");
        assert!(editor.transition_to_field(1).is_ok());
    }

    #[test]
    fn temporal_field_rejects_non_digits_and_ignores_display_masks() {
        let mut editor = date_editor();
        editor.set_field_validation(
            0,
            crate::ValidationConfigBuilder::new()
                .with_display_mask(crate::DisplayMask::new("##/##", '#'))
                .build(),
        );
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor.insert_char('x').unwrap();
        assert_eq!(editor.current_display_text(), "____-__-__");
    }

    #[test]
    fn escape_restores_last_complete_value_after_partial_edit() {
        let mut editor = EditorCore::new(Provider {
            values: vec!["2026-07-18".to_string()],
            types: vec![Some(JiffFieldType::Date)],
        });
        editor.set_mode(AppMode::Ins);
        editor.enter_edit_mode();
        editor.delete_forward().unwrap();
        assert_eq!(editor.current_display_text(), "_026-07-18");
        editor.exit_edit_mode().unwrap();
        assert_eq!(editor.data_provider().field_value(0), "2026-07-18");
    }
}
