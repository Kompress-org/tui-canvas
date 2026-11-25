// src/editor/mod.rs
//! Editor submodule exports.
//!
//! This module exposes the internal editor pieces (core, editing, movement,
//! navigation, mode, and optional features like suggestions, validation, and
//! computed field helpers). Only module declarations and re-exports live here.

#[cfg(feature = "keybindings")]
pub(crate) mod behavior;
pub mod core;
pub mod display;
pub mod editing;
pub mod features;
pub mod mode;
pub mod movement;
#[cfg(feature = "keybindings")]
pub(crate) mod multicursor;
#[cfg(all(test, feature = "keybindings"))]
mod multicursor_tests;
pub mod navigation;
pub(crate) mod navigation_projection;
pub(crate) mod paradigm;
#[cfg(feature = "keybindings")]
pub(crate) mod product;
#[cfg(feature = "keybindings")]
pub(crate) mod rows;
#[cfg(feature = "keybindings")]
pub(crate) mod selection;
pub(crate) mod semantic;
#[cfg(feature = "keybindings")]
pub(crate) mod sequence;
#[cfg(feature = "keybindings")]
pub(crate) mod text_edit;
pub(crate) mod visibility;

#[cfg(feature = "keybindings")]
pub use behavior::{PendingPrompt, PromptKind};
pub use core::EditorCore;
pub use navigation::{CursorColumnPlacement, CursorLocation};
