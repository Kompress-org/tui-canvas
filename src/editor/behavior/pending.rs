// src/editor/behavior/pending.rs
//! Commands waiting for the next literal character the user types (`f`, `t`,
//! `r`, `ms`, …), plus the last find so it can be repeated. Shared by every
//! editor surface, so text areas, forms, and inputs capture characters alike.

/// Case transformation applied by `~`, `` ` ``, and `` Alt-` ``.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaseChange {
    Toggle,
    Lower,
    Upper,
}

impl CaseChange {
    pub(crate) fn apply(self, c: char) -> char {
        match self {
            Self::Lower => c.to_lowercase().next().unwrap_or(c),
            Self::Upper => c.to_uppercase().next().unwrap_or(c),
            Self::Toggle => {
                if c.is_uppercase() {
                    c.to_lowercase().next().unwrap_or(c)
                } else if c.is_lowercase() {
                    c.to_uppercase().next().unwrap_or(c)
                } else {
                    c
                }
            }
        }
    }
}

/// A Helix command waiting for the next character the user types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HelixPending {
    TextObject {
        inner: bool,
    },
    /// `f`/`F`/`t`/`T`: select to (or up to) the `count`-th typed char.
    Find {
        till: bool,
        forward: bool,
        count: usize,
    },
    /// `r`: replace every character of the selection with the typed char.
    Replace,
    /// `ms`: wrap the selection in the pair for the typed char.
    SurroundAdd,
    /// `md`: delete the surrounding pair for the typed char.
    SurroundDelete,
    /// `mr`: waiting for the existing pair char to replace.
    SurroundReplaceFrom,
    /// `mr`: existing pair captured; waiting for the replacement pair char.
    SurroundReplaceTo {
        from: char,
    },
}

/// A Vim command waiting for the next literal character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VimPending {
    TextObject {
        inner: bool,
        count: usize,
    },
    /// `f`/`F`/`t`/`T`: move to (or up to) the `count`-th typed char on the line.
    Find {
        till: bool,
        forward: bool,
        count: usize,
    },
    /// `r`: replace `count` characters under the cursor (or the visual
    /// selection) with the typed char.
    Replace {
        count: usize,
    },
}

/// The most recent `f`/`F`/`t`/`T`, for Helix `Alt-.` and Vim `;`/`,`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CharFind {
    pub ch: char,
    pub till: bool,
    pub forward: bool,
}

/// A character command with its literal operand resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiteralCommand {
    Helix {
        pending: HelixPending,
        ch: char,
    },
    VimReplace {
        count: usize,
        ch: char,
    },
    VimTextObject {
        operator: Option<super::VimOperator>,
        inner: bool,
        count: usize,
        ch: char,
    },
    VimFind {
        operator: Option<super::VimOperator>,
        find: CharFind,
        count: usize,
        repeated: bool,
    },
}

impl LiteralCommand {
    pub(crate) fn edits_text(&self) -> bool {
        use super::VimOperator::{Change, Delete};

        match self {
            Self::VimFind { operator, .. } | Self::VimTextObject { operator, .. } => {
                matches!(operator, Some(Change | Delete))
            }
            Self::Helix { pending, .. } => !matches!(
                pending,
                HelixPending::Find { .. }
                    | HelixPending::TextObject { .. }
                    | HelixPending::SurroundReplaceFrom
            ),
            Self::VimReplace { .. } => true,
        }
    }
}

/// The most recent Helix find with its count: like Helix, `Alt-.` replays the
/// whole counted motion (`2fa` then `Alt-.` jumps two more matches).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HelixFind {
    pub find: CharFind,
    pub count: usize,
}

/// Vim `;`/`,` take their own count, so the last Vim find keeps none.
pub(crate) type VimFind = CharFind;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PendingCharState {
    pub(crate) helix_pending: Option<HelixPending>,
    pub(crate) helix_last_find: Option<HelixFind>,
    pub(crate) vim_pending: Option<VimPending>,
    pub(crate) vim_last_find: Option<VimFind>,
}

impl PendingCharState {
    /// Whether a command is waiting for a literal character.
    pub(crate) fn is_waiting(&self) -> bool {
        self.helix_pending.is_some() || self.vim_pending.is_some()
    }

    /// Drop the waiting command (the last find is kept for repeats).
    pub(crate) fn cancel(&mut self) {
        self.helix_pending = None;
        self.vim_pending = None;
    }
}

/// What an inline [`PendingPrompt`] does with its pattern on `Enter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    /// Helix `s`: select every regex match inside the selections.
    SelectRegex,
    /// Helix `S`: split the selections on regex matches.
    SplitSelection,
    /// Helix `K`: keep the selections that match the regex.
    KeepSelections,
    /// Helix `Alt-K`: remove the selections that match the regex.
    RemoveSelections,
}

impl PromptKind {
    /// The prompt label shown before the typed pattern.
    pub fn label(self) -> &'static str {
        match self {
            Self::SelectRegex => "select:",
            Self::SplitSelection => "split:",
            Self::KeepSelections => "keep:",
            Self::RemoveSelections => "remove:",
        }
    }
}

/// A one-line prompt owned by the editor itself (no command line needed):
/// typed chars append, `Backspace` deletes, `Enter` runs, `Esc` cancels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPrompt {
    pub kind: PromptKind,
    pub input: String,
}
