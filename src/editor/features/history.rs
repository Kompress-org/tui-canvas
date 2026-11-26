// src/editor/features/history.rs
//! Snapshot-based undo/redo history for [`EditorCore`].
//!
//! See `analysis/UNDO_REDO_DESIGN.md` for the rationale. In short: each
//! checkpoint stores the full editable content (via
//! [`DataProvider::capture_content`]) plus the caret, which is robust against
//! the mask/validation/rope edit paths that an inverse-op log would have to
//! track. Consecutive same-kind edits coalesce into one undo step.

use crate::DataProvider;
use crate::canvas::state::{SelectionSet, SelectionState};
use crate::editor::EditorCore;

/// Default number of undo steps retained before the oldest is dropped.
pub(crate) const DEFAULT_HISTORY_LIMIT: usize = 100;

/// The kind of an edit, used to coalesce consecutive same-kind edits into a
/// single undo step (e.g. a run of typed characters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    Insert,
    Delete,
    /// Structural / bulk edits that never coalesce (paste, set-field, clear).
    Other,
}

impl EditKind {
    fn coalesces(self) -> bool {
        matches!(self, EditKind::Insert | EditKind::Delete)
    }
}

/// A point-in-time snapshot of the editable state.
#[derive(Debug, Clone)]
pub(crate) struct EditSnapshot {
    content: Vec<String>,
    current_field: usize,
    cursor_pos: usize,
    /// Every cursor, so undoing one multi-cursor edit restores all of them.
    selections: SelectionSet,
}

/// The undo target of a multi-cursor batch, held until some cursor's run
/// records a checkpoint: most batched keys (motions, coalesced typing) never
/// do, so the content is kept in its cheapest form and only copied into an
/// [`EditSnapshot`] when an undo step is actually pushed.
#[cfg(feature = "keybindings")]
#[derive(Debug)]
pub(crate) struct HistoryBatch {
    origin: Option<BatchOrigin>,
}

#[cfg(feature = "keybindings")]
#[derive(Debug)]
struct BatchOrigin {
    content: BatchContent,
    current_field: usize,
    cursor_pos: usize,
    selections: SelectionSet,
}

/// A rope-backed provider is captured in O(1) (copy-on-write); others copy
/// their field values.
#[cfg(feature = "keybindings")]
#[derive(Debug)]
enum BatchContent {
    Rope(ropey::Rope),
    Lines(Vec<String>),
}

#[cfg(feature = "keybindings")]
impl BatchOrigin {
    fn into_snapshot(self) -> EditSnapshot {
        let content = match self.content {
            // `rope()` is only exposed for `\n`-only text, and restoring
            // joins rows with `\n`, so splitting on it round-trips exactly.
            BatchContent::Rope(rope) => {
                rope.to_string().split('\n').map(str::to_owned).collect()
            }
            BatchContent::Lines(lines) => lines,
        };
        EditSnapshot {
            content,
            current_field: self.current_field,
            cursor_pos: self.cursor_pos,
            selections: self.selections,
        }
    }
}

#[cfg(feature = "keybindings")]
impl HistoryBatch {
    /// Whether a cursor's run recorded the batch's undo step.
    pub(crate) fn started_edit(&self) -> bool {
        self.origin.is_none()
    }
}

impl<D: DataProvider> EditorCore<D> {
    /// Remember the pre-batch state as the undo target of a multi-cursor
    /// batch (a no-op while history is disabled).
    #[cfg(feature = "keybindings")]
    pub(crate) fn begin_history_batch(&mut self) {
        if !self.history_enabled {
            return;
        }
        let content = match self.data_provider.rope() {
            Some(rope) => BatchContent::Rope(rope.clone()),
            None => BatchContent::Lines(self.data_provider.capture_content()),
        };
        self.history_batch = Some(HistoryBatch {
            origin: Some(BatchOrigin {
                content,
                current_field: self.ui_state.current_field,
                cursor_pos: self.ui_state.cursor_pos,
                selections: self.selections(),
            }),
        });
    }

    pub(crate) fn snapshot_now(&self) -> EditSnapshot {
        EditSnapshot {
            content: self.data_provider.capture_content(),
            current_field: self.ui_state.current_field,
            cursor_pos: self.ui_state.cursor_pos,
            selections: self.selections(),
        }
    }

    /// Record a pre-mutation checkpoint. Call this immediately *before* applying
    /// a content change so the snapshot captures the state to return to.
    ///
    /// Consecutive edits of the same coalescible kind extend the current run
    /// instead of pushing a new undo step.
    pub(crate) fn record_checkpoint(&mut self, kind: EditKind) {
        #[cfg(feature = "keybindings")]
        {
            let revision = &mut self.behavior_state.repeat.edit_revision;
            *revision = revision.wrapping_add(1);
        }
        if !self.history_enabled {
            return;
        }

        // Continue an in-progress run of the same kind: the run's undo target
        // was already captured by the first checkpoint in the run.
        if kind.coalesces() && self.history_last_kind == Some(kind) {
            return;
        }

        self.history_last_kind = Some(kind);
        #[cfg(feature = "keybindings")]
        let snapshot = match &mut self.history_batch {
            Some(batch) => {
                let Some(origin) = batch.origin.take() else {
                    return;
                };
                origin.into_snapshot()
            }
            None => self.snapshot_now(),
        };
        #[cfg(not(feature = "keybindings"))]
        let snapshot = self.snapshot_now();
        self.undo_stack.push(snapshot);
        if self.undo_stack.len() > self.history_limit {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// End the current coalescing run so the next edit starts a fresh undo step.
    /// Called on navigation / mode changes.
    pub(crate) fn break_undo_coalescing(&mut self) {
        self.history_last_kind = None;
    }

    fn apply_snapshot(&mut self, snapshot: EditSnapshot) {
        self.data_provider.restore_content(&snapshot.content);

        let field_count = self.data_provider.field_count();
        self.ui_state.current_field = snapshot.current_field;
        self.clamp_current_field_to_count(field_count);

        let len = self.current_text().chars().count();
        self.set_cursor_raw(snapshot.cursor_pos.min(len));
        self.ui_state.selection = SelectionState::None;
        self.restore_snapshot_cursors(snapshot.selections);

        self.after_history_restore();
    }

    /// Restore each saved range, including its anchor, direction and ideal column.
    fn restore_snapshot_cursors(&mut self, saved: SelectionSet) {
        self.ui_state.block_anchor = None;
        self.ui_state.block_to_eol = false;
        self.ui_state.block_append_column = None;
        if saved.len() <= 1 {
            self.ui_state.collapse_to_primary();
            return;
        }
        let field_count = self.data_provider.field_count();
        let mut saved = saved;
        for range in &mut saved.ranges {
            *range = self.clamp_range(*range, field_count);
        }
        saved.normalize(!self.ui_state.selection_half_open);
        self.ui_state.install_selections(saved);
    }

    /// Re-sync derived state after a restore.
    ///
    /// Validation results are recomputed from the restored content and the
    /// suggestions dropdown is dismissed. Computed fields are *not* recomputed
    /// here: the editor does not retain the user's `ComputedProvider`, so a host
    /// using computed fields should call its recompute path after `undo`/`redo`.
    fn after_history_restore(&mut self) {
        #[cfg(feature = "validation")]
        {
            let count = self.data_provider.field_count();
            for i in 0..count {
                let text = self.data_provider.field_value(i).to_string();
                let _ = self.ui_state.validation.validate_field_content(i, &text);
            }
        }
        #[cfg(feature = "suggestions")]
        self.dismiss_suggestions();
    }

    /// Undo the most recent edit (or run). Returns `false` if there is nothing
    /// to undo.
    pub fn undo(&mut self) -> bool {
        if let Some(previous) = self.undo_stack.pop() {
            let current = self.snapshot_now();
            self.redo_stack.push(current);
            self.apply_snapshot(previous);
            self.history_last_kind = None;
            true
        } else {
            false
        }
    }

    /// Redo the most recently undone edit. Returns `false` if there is nothing
    /// to redo.
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            let current = self.snapshot_now();
            self.undo_stack.push(current);
            self.apply_snapshot(next);
            self.history_last_kind = None;
            true
        } else {
            false
        }
    }

    /// Whether there is any edit to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Whether there is any undone edit to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Clear all undo/redo history.
    pub fn clear_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.history_last_kind = None;
    }

    /// Set the maximum number of retained undo steps (oldest dropped first).
    pub fn set_history_limit(&mut self, limit: usize) {
        self.history_limit = limit.max(1);
        while self.undo_stack.len() > self.history_limit {
            self.undo_stack.remove(0);
        }
    }

    /// Enable or disable undo/redo history capture (enabled by default).
    ///
    /// While disabled, edits do not record checkpoints, so apps that don't want
    /// undo — or want to avoid the per-edit snapshot cost — can switch it off.
    /// Existing history is cleared when disabling.
    pub fn set_history_enabled(&mut self, enabled: bool) {
        self.history_enabled = enabled;
        if !enabled {
            self.clear_history();
        }
    }

    /// Whether undo/redo history capture is currently enabled.
    pub fn is_history_enabled(&self) -> bool {
        self.history_enabled
    }
}
