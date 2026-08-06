// src/choice/history.rs
//! Reusable history navigation with optional draft restoration.

use super::{InteractionMovement, Rows, RowsSelectionAfterChange};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryOutcome<T> {
    Recalled(T),
    RestoredDraft(T),
    Unchanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History<T> {
    rows: Rows<T>,
    draft: Option<T>,
    limit: usize,
    restore_draft: bool,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self {
            rows: Rows::default(),
            draft: None,
            limit: 100,
            restore_draft: true,
        }
    }
}

impl<T> History<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[T] {
        self.rows.entries()
    }

    pub fn rows(&self) -> &Rows<T> {
        &self.rows
    }

    pub fn is_empty(&self) -> bool {
        self.rows.entries().is_empty()
    }

    pub fn is_navigating(&self) -> bool {
        self.rows.selected_visible_index().is_some()
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    pub fn set_limit(&mut self, limit: usize)
    where
        T: Clone,
    {
        self.limit = limit;
        if self.rows.source_len() > limit {
            let entries = self.rows.entries()[self.rows.source_len() - limit..].to_vec();
            self.rows.replace(entries, RowsSelectionAfterChange::None);
        }
        self.reset_navigation();
    }

    pub fn set_restore_draft(&mut self, restore: bool) {
        self.restore_draft = restore;
        if !restore {
            self.draft = None;
        }
    }

    pub fn reset_navigation(&mut self) {
        self.rows.set_selected_visible_index(None);
        self.draft = None;
    }
}

impl<T: Clone + PartialEq> History<T> {
    pub fn push(&mut self, entry: T) -> bool {
        if self.limit == 0 || self.rows.entries().last() == Some(&entry) {
            self.reset_navigation();
            return false;
        }
        let mut entries = self.rows.entries().to_vec();
        entries.push(entry);
        if entries.len() > self.limit {
            let extra = entries.len() - self.limit;
            entries.drain(0..extra);
        }
        self.rows.replace(entries, RowsSelectionAfterChange::None);
        self.reset_navigation();
        true
    }

    pub fn previous(&mut self, draft: T) -> HistoryOutcome<T> {
        if self.rows.is_empty() {
            return HistoryOutcome::Unchanged;
        }
        if self.rows.selected_visible_index().is_none() {
            if self.restore_draft {
                self.draft = Some(draft);
            }
            self.rows
                .set_selected_visible_index(Some(self.rows.visible_len() - 1));
        } else {
            self.rows.move_selection(InteractionMovement::Previous);
        }
        self.rows
            .selected()
            .cloned()
            .map(HistoryOutcome::Recalled)
            .unwrap_or(HistoryOutcome::Unchanged)
    }

    pub fn next(&mut self) -> HistoryOutcome<T> {
        let Some(index) = self.rows.selected_visible_index() else {
            return HistoryOutcome::Unchanged;
        };
        if index + 1 < self.rows.visible_len() {
            self.rows.move_selection(InteractionMovement::Next);
            return self
                .rows
                .selected()
                .cloned()
                .map(HistoryOutcome::Recalled)
                .unwrap_or(HistoryOutcome::Unchanged);
        }
        self.rows.set_selected_visible_index(None);
        match self.draft.take() {
            Some(draft) if self.restore_draft => HistoryOutcome::RestoredDraft(draft),
            _ => HistoryOutcome::Unchanged,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_recalls_entries_and_restores_the_draft() {
        let mut history = History::new();
        history.push("one".to_string());
        history.push("two".to_string());
        assert_eq!(
            history.previous("draft".to_string()),
            HistoryOutcome::Recalled("two".to_string())
        );
        assert_eq!(
            history.previous(String::new()),
            HistoryOutcome::Recalled("one".to_string())
        );
        assert_eq!(
            history.next(),
            HistoryOutcome::Recalled("two".to_string())
        );
        assert_eq!(
            history.next(),
            HistoryOutcome::RestoredDraft("draft".to_string())
        );
    }
}
