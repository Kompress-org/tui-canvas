// src/textarea/state/mod.rs
//! Textarea state: struct definition and core types. Behavior is split into
//! submodules: `wrap` (visual-wrap geometry), `commandline`, `line_numbers`,
//! `api` (textarea-specific methods), `sequence` (pending key-sequence
//! lifecycle), `delegate` (methods re-exposed from [`EditorCore`]), and
//! `features` (feature-gated re-exports).

mod api;
#[cfg(feature = "commandline")]
mod commandline;
mod delegate;
mod features;
#[cfg(feature = "gui")]
mod line_numbers;
#[cfg(feature = "keybindings")]
mod sequence;
#[cfg(feature = "gui")]
pub(crate) mod wrap;

#[cfg(test)]
mod tests;

#[cfg(feature = "commandline")]
pub use commandline::TextAreaCommandLineState;
#[cfg(feature = "gui")]
pub use line_numbers::{ParseTextAreaLineNumberModeError, TextAreaLineNumberMode};
#[cfg(feature = "gui")]
pub(crate) use wrap::*;

// src/textarea/state.rs
use crate::editor::EditorCore;
use crate::textarea::provider::{TextAreaDataProvider, TextAreaProvider};

/// Outcome of feeding a single input event to a [`TextAreaState`].
///
/// Unlike the single-line input there is no `Submitted` variant: in a textarea
/// `Enter` inserts a newline rather than submitting. Hosts can use `Ignored` to
/// detect keys the textarea did not consume (e.g. to drive focus handoff).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAreaEventOutcome {
    /// The event was not recognized/consumed by the textarea.
    Ignored,
    /// The event was handled (text edited or cursor moved).
    Handled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOverflowMode {
    Indicator { ch: char },
    Wrap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextAreaSearchMatch {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

/// Multi-line textarea widget state.
///
/// Owns a shared editor core plus textarea-specific state and behavior. Editing,
/// cursor, and movement methods from the core are available directly, and the
/// core can be reached explicitly via [`TextAreaState::core`] /
/// [`TextAreaState::core_mut`]. With the `validation` and `computed` features
/// enabled, the corresponding helper methods are re-exposed as inherent methods
/// on this type.
pub struct TextAreaState<P: TextAreaDataProvider = TextAreaProvider> {
    pub(crate) core: EditorCore<P>,
    pub(crate) scroll_y: u16,
    pub(crate) placeholder: Option<String>,
    pub(crate) overflow_mode: TextOverflowMode,
    pub(crate) h_scroll: u16,
    pub(crate) search_query: Option<String>,
    pub(crate) active_search_match: Option<TextAreaSearchMatch>,
    /// A Helix command waiting for the next literal character (`f`, `t`, `r`, …).
    pub(crate) helix_pending: Option<crate::textarea::actions::selection::helix::HelixPending>,
    /// The last `f`/`t`/`F`/`T` for `Alt-.` to repeat.
    pub(crate) helix_last_find: Option<crate::textarea::actions::selection::helix::HelixFind>,
    /// A Vim command waiting for the next literal character (`f`, `t`, `r`, …).
    pub(crate) vim_pending: Option<crate::textarea::actions::selection::vim::VimPending>,
    /// The last `f`/`t`/`F`/`T` for `;`/`,` to repeat.
    pub(crate) vim_last_find: Option<crate::textarea::actions::selection::vim::VimFind>,
    #[cfg(feature = "gui")]
    pub(crate) line_number_mode: TextAreaLineNumberMode,
    #[cfg(feature = "gui")]
    pub(crate) wrap_indent_cols: u16,
    #[cfg(feature = "gui")]
    pub(crate) viewport_width: u16,
    #[cfg(feature = "gui")]
    pub(crate) viewport_height: u16,
    #[cfg(feature = "gui")]
    pub(crate) edited_this_frame: bool,
    #[cfg(feature = "commandline")]
    pub(crate) commandline: Option<TextAreaCommandLineState>,
}

impl<P: TextAreaDataProvider + Default> Default for TextAreaState<P> {
    fn default() -> Self {
        Self {
            core: EditorCore::new(P::default()),
            scroll_y: 0,
            placeholder: None,
            overflow_mode: TextOverflowMode::Indicator { ch: '$' },
            h_scroll: 0,
            search_query: None,
            active_search_match: None,
            helix_pending: None,
            helix_last_find: None,
            vim_pending: None,
            vim_last_find: None,
            #[cfg(feature = "gui")]
            line_number_mode: TextAreaLineNumberMode::None,
            #[cfg(feature = "gui")]
            wrap_indent_cols: 0,
            #[cfg(feature = "gui")]
            viewport_width: 80,
            #[cfg(feature = "gui")]
            viewport_height: 10,
            #[cfg(feature = "gui")]
            edited_this_frame: false,
            #[cfg(feature = "commandline")]
            commandline: None,
        }
    }
}

impl<P: TextAreaDataProvider> std::ops::Deref for TextAreaState<P> {
    type Target = EditorCore<P>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl<P: TextAreaDataProvider> std::ops::DerefMut for TextAreaState<P> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.core
    }
}
