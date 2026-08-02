//! Deterministic behavior for navigating and choosing from ordered options.
//!
//! This module owns only the reusable interaction protocol and choice state.
//! Suggestions, pickers, completion menus, and application-specific selectors
//! remain adapters that translate their inputs and consume the resulting effects.

mod history;
mod interaction;
mod rows;
mod surface;
mod viewport;

pub use history::{History, HistoryOutcome};
pub use interaction::{
    InteractionController, InteractionResponse, Propagation, StateChange, route_child_first,
};
pub use rows::{
    BoundaryBehavior as RowsBoundaryBehavior, InteractionIntent, InteractionMovement,
    ProjectionError as RowsProjectionError, RowBoundary, RowCursor, RowSelection, Rows,
    RowsChange, RowsOutcome, RowsUnchangedReason, SelectionAfterChange as RowsSelectionAfterChange,
    SourceIndex, VisibleIndex,
};
pub use surface::{ChoiceEffect, ChoiceLifecycle, ChoiceSurface};
pub use viewport::RowsViewport;
