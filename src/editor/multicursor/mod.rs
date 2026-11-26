// src/editor/multicursor/mod.rs
//! Multi-cursor / multi-selection execution, shared by every editor surface
//! (text area: [`RowModel::Dynamic`]; text form and text input:
//! [`RowModel::Fixed`]).
//!
//! Split by responsibility:
//! - `diff`: document snapshots and `(row, col)` coordinate mapping across edits
//! - `batch`: reverse-order per-cursor execution, atomic undo, yank merging, and span helpers
//! - `commands`: Helix/VSCode multi-cursor spawners and selection combinators
//! - `prompt`: inline regex prompt (`s`, `S`, `K`, `Alt-K`)
//! - `block`: Vim visual-block (`Ctrl+v`) mode

mod batch;
mod block;
mod commands;
mod diff;
mod prompt;

#[cfg(test)]
mod tests;

pub(crate) use batch::{execute_batched, intercept};
pub(crate) use prompt::prompt_key;
