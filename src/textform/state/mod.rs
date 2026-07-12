// src/textform/state/mod.rs
//! Form state built on the shared [`EditorCore`]: struct and outcome types
//! here, behavior in `api`, keybinding integration in `keybinding`, and the
//! key-action support policy in `policy`.

mod api;
mod keybinding;
#[cfg(feature = "keybindings")]
mod policy;

#[cfg(test)]
mod tests;

#[cfg(feature = "keybindings")]
use policy::*;



use crate::{DataProvider, editor::EditorCore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFormEventOutcome {
    Ignored,
    Handled,
    Submitted,
}

#[derive(Debug)]
pub struct TextFormState<D: DataProvider> {
    pub(crate) core: EditorCore<D>,
    fixed_field_count: usize,
}

impl<D: DataProvider + Default> Default for TextFormState<D> {
    fn default() -> Self {
        Self::new(D::default())
    }
}

