// src/keybindings/action.rs
use std::{fmt, str::FromStr};

use crate::canvas::actions::CanvasAction;

/// Declares the canvas key vocabulary once: the enum, its config names, and
/// [`ALL_CANVAS_KEY_ACTIONS`].
///
/// One list is the single source of truth, so a new action cannot be added to
/// the enum and forgotten by `from_name`, `as_str`, or `ALL_CANVAS_KEY_ACTIONS` — they are
/// all generated from the same arms.
macro_rules! canvas_key_actions {
    ($($(#[$meta:meta])* $variant:ident => $name:literal),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum CanvasKeyAction {
            $($(#[$meta])* $variant,)+
        }

        impl CanvasKeyAction {
            /// Parse an action's config name. `None` for anything unrecognised — a
            /// typo in a config file is a parse failure, reported by the caller as a
            /// [`CanvasKeybindingPresetIssue::UnknownAction`], not a value of this type.
            pub fn from_name(name: &str) -> Option<Self> {
                Some(match name {
                    $($name => Self::$variant,)+
                    _ => return None,
                })
            }

            pub fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }
        }

        /// Every canvas key action, in declaration order.
        ///
        /// The canonical list for anything that must enumerate the editor's
        /// vocabulary: a keybinding reference, a config validator, a "did you
        /// mean" suggestion. Generated from the same arms as the enum itself, so
        /// it cannot fall behind it.
        pub const ALL_CANVAS_KEY_ACTIONS: &[CanvasKeyAction] = &[
            $(CanvasKeyAction::$variant,)+
        ];
    };
}

canvas_key_actions! {
    MoveLeft => "move_left",
    MoveRight => "move_right",
    MoveUp => "move_up",
    MoveDown => "move_down",
    NextField => "next_field",
    PrevField => "prev_field",
    MoveLineStart => "move_line_start",
    MoveLineEnd => "move_line_end",
    MoveHalfPageUp => "move_half_page_up",
    MoveHalfPageDown => "move_half_page_down",
    MoveFirstLine => "move_first_line",
    MoveLastLine => "move_last_line",
    MoveWordNext => "move_word_next",
    MoveWordPrev => "move_word_prev",
    MoveWordEnd => "move_word_end",
    MoveWordEndPrev => "move_word_end_prev",
    MoveBigWordNext => "move_big_word_next",
    MoveBigWordPrev => "move_big_word_prev",
    MoveBigWordEnd => "move_big_word_end",
    MoveBigWordEndPrev => "move_big_word_end_prev",
    DeleteCharBackward => "delete_char_backward",
    DeleteCharForward => "delete_char_forward",
    Undo => "undo",
    Redo => "redo",
    OpenLineBelow => "open_line_below",
    OpenLineAbove => "open_line_above",
    EnterEditModeLineStart => "enter_edit_mode_line_start",
    EnterEditModeLineEnd => "enter_edit_mode_line_end",
    DeleteLine => "delete_line",
    DeleteToLineEnd => "delete_to_line_end",
    ChangeLine => "change_line",
    ChangeToLineEnd => "change_to_line_end",
    OperatorDelete => "operator_delete",
    OperatorChange => "operator_change",
    OperatorYank => "operator_yank",
    ReplaceWithYanked => "replace_with_yanked",
    SelectTextObjectInner => "select_text_object_inner",
    SelectTextObjectAround => "select_text_object_around",
    RepeatLastEdit => "repeat_last_edit",
    GotoCountedLine => "goto_counted_line",
    ShrinkToLineBounds => "shrink_to_line_bounds",
    JoinLineBelowSelectSpace => "join_line_below_select_space",
    AddNewlineAbove => "add_newline_above",
    AddNewlineBelow => "add_newline_below",
    ViewCenter => "view_center",
    ViewTop => "view_top",
    ViewBottom => "view_bottom",
    ViewScrollDown => "view_scroll_down",
    ViewScrollUp => "view_scroll_up",
    InsertRegister => "insert_register",
    JoinLineBelow => "join_line_below",
    YankLine => "yank_line",
    PasteAfter => "paste_after",
    PasteBefore => "paste_before",
    OpenSuggestions => "open_suggestions",
    MovePrevious => "move_previous",
    MoveNext => "move_next",
    Select => "select",
    EnterDecider => "enter_decider",
    EnterEditModeBefore => "enter_edit_mode_before",
    EnterEditModeAfter => "enter_edit_mode_after",
    Exit => "exit",
    ExitEditMode => "exit_edit_mode",
    EnterHighlightMode => "enter_highlight_mode",
    EnterHighlightModeLinewise => "enter_highlight_mode_linewise",
    ExitHighlightMode => "exit_highlight_mode",
    DeleteSelection => "delete_selection",
    DeleteSelectionNoYank => "delete_selection_noyank",
    ChangeSelection => "change_selection",
    ChangeSelectionNoYank => "change_selection_noyank",
    YankSelection => "yank_selection",
    CollapseSelection => "collapse_selection",
    ExtendLineBelow => "extend_line_below",
    ExtendToLineBounds => "extend_to_line_bounds",
    SearchNext => "search_next",
    SearchPrev => "search_prev",
    SelectAll => "select_all",
    FlipSelections => "flip_selections",
    SwitchCase => "switch_case",
    SwitchToLowercase => "switch_to_lowercase",
    SwitchToUppercase => "switch_to_uppercase",
    TrimSelections => "trim_selections",
    GotoFirstNonWhitespace => "goto_first_nonwhitespace",
    MovePageUp => "move_page_up",
    MovePageDown => "move_page_down",
    SearchSelection => "search_selection",
    EnsureSelectionForward => "ensure_selection_forward",
    MatchBrackets => "match_brackets",
    IndentSelection => "indent_selection",
    UnindentSelection => "unindent_selection",
    IncrementNumber => "increment_number",
    DecrementNumber => "decrement_number",
    FindNextChar => "find_next_char",
    FindPrevChar => "find_prev_char",
    TillNextChar => "till_next_char",
    TillPrevChar => "till_prev_char",
    ReplaceChar => "replace_char",
    RepeatLastFind => "repeat_last_find",
    RepeatLastFindReverse => "repeat_last_find_reverse",
    SurroundAdd => "surround_add",
    SurroundDelete => "surround_delete",
    SurroundReplace => "surround_replace",
    DeleteWordBackward => "delete_word_backward",
    DeleteToLineStart => "delete_to_line_start",
    DeleteWordForward => "delete_word_forward",
    ClearSearch => "clear_search",
    // VSCode-style line operations (paradigm-agnostic; see textarea line ops).
    MoveLineUp => "move_line_up",
    MoveLineDown => "move_line_down",
    DuplicateLineUp => "duplicate_line_up",
    DuplicateLineDown => "duplicate_line_down",
    CopyLine => "copy_line",
    CutLine => "cut_line",
    // VSCode-style Shift+movement selection extension (modeless).
    SelectLeft => "select_left",
    SelectRight => "select_right",
    SelectUp => "select_up",
    SelectDown => "select_down",
    SelectWordPrev => "select_word_prev",
    SelectWordNext => "select_word_next",
    SelectLineStart => "select_line_start",
    SelectLineEnd => "select_line_end",
    SelectDocStart => "select_doc_start",
    SelectDocEnd => "select_doc_end",
    // Multi-cursor: spawning, combining and reshaping selections.
    CopySelectionOnNextLine => "copy_selection_on_next_line",
    CopySelectionOnPrevLine => "copy_selection_on_prev_line",
    KeepPrimarySelection => "keep_primary_selection",
    RemovePrimarySelection => "remove_primary_selection",
    RotateSelectionPrev => "rotate_selection_prev",
    RotateSelectionNext => "rotate_selection_next",
    RotateSelectionContentsBackward => "rotate_selection_contents_backward",
    RotateSelectionContentsForward => "rotate_selection_contents_forward",
    SplitSelectionOnNewlines => "split_selection_on_newlines",
    AlignSelections => "align_selections",
    SelectRegex => "select_regex",
    SplitSelection => "split_selection",
    KeepSelections => "keep_selections",
    RemoveSelections => "remove_selections",
    SelectNextOccurrence => "select_next_occurrence",
    EnterHighlightModeBlockwise => "enter_highlight_mode_blockwise",
}

impl CanvasKeyAction {
    /// Whether the action works on the whole selection set at once (spawning,
    /// combining or reshaping cursors) instead of being run once per cursor.
    pub fn is_multi_cursor_command(&self) -> bool {
        matches!(
            self,
            Self::CopySelectionOnNextLine
                | Self::CopySelectionOnPrevLine
                | Self::KeepPrimarySelection
                | Self::RemovePrimarySelection
                | Self::RotateSelectionPrev
                | Self::RotateSelectionNext
                | Self::RotateSelectionContentsBackward
                | Self::RotateSelectionContentsForward
                | Self::SplitSelectionOnNewlines
                | Self::AlignSelections
                | Self::SelectRegex
                | Self::SplitSelection
                | Self::KeepSelections
                | Self::RemoveSelections
                | Self::SelectNextOccurrence
                | Self::EnterHighlightModeBlockwise
        )
    }

    /// Human-readable text for this action, in the same terse lowercase style as
    /// [`CanvasAction::description`]. Actions that map to a `CanvasAction`
    /// delegate to it so the two cannot drift; the rest — the modal editing verbs
    /// the canvas handles internally — are described here.
    pub fn description(&self) -> &'static str {
        match self {
            Self::ChangeLine => "change line",
            Self::ChangeSelection => "change selection",
            Self::ChangeSelectionNoYank => "change selection without yanking",
            Self::ChangeToLineEnd => "change to line end",
            Self::ClearSearch => "clear search",
            Self::EnterDecider => "open the decider",
            Self::CollapseSelection => "collapse selection to cursor",
            Self::CopyLine => "copy line",
            Self::CutLine => "cut line",
            Self::DecrementNumber => "decrement number",
            Self::DeleteLine => "delete line",
            Self::DeleteSelection => "delete selection",
            Self::DeleteSelectionNoYank => "delete selection without yanking",
            Self::DeleteToLineEnd => "delete to line end",
            Self::DeleteToLineStart => "delete to line start",
            Self::DeleteWordBackward => "delete previous word",
            Self::DeleteWordForward => "delete next word",
            Self::DuplicateLineDown => "duplicate line below",
            Self::DuplicateLineUp => "duplicate line above",
            Self::EnsureSelectionForward => "point selection forward",
            Self::EnterEditModeLineEnd => "insert at line end",
            Self::EnterEditModeLineStart => "insert at line start",
            Self::ExtendLineBelow => "extend selection a line below",
            Self::ExtendToLineBounds => "extend selection to whole lines",
            Self::FindNextChar => "find next character",
            Self::FindPrevChar => "find previous character",
            Self::FlipSelections => "flip selection ends",
            Self::GotoFirstNonWhitespace => "first non-whitespace character",
            Self::IncrementNumber => "increment number",
            Self::IndentSelection => "indent selection",
            Self::ReplaceWithYanked => "replace with yanked text",
            Self::SelectTextObjectInner => "select inner text object",
            Self::SelectTextObjectAround => "select around text object",
            Self::RepeatLastEdit => "repeat last edit",
            Self::GotoCountedLine => "go to numbered line",
            Self::ShrinkToLineBounds => "shrink selection to full lines",
            Self::JoinLineBelowSelectSpace => "join lines and select space",
            Self::AddNewlineAbove => "add blank line above",
            Self::AddNewlineBelow => "add blank line below",
            Self::ViewCenter => "center cursor in view",
            Self::ViewTop => "place cursor at top of view",
            Self::ViewBottom => "place cursor at bottom of view",
            Self::ViewScrollDown => "scroll view down",
            Self::ViewScrollUp => "scroll view up",
            Self::InsertRegister => "insert yank register",
            Self::JoinLineBelow => "join line below",
            Self::MatchBrackets => "matching bracket",
            Self::MoveHalfPageDown => "half page down",
            Self::MoveHalfPageUp => "half page up",
            Self::MoveLineDown => "move line down",
            Self::MoveLineUp => "move line up",
            Self::MovePageDown => "page down",
            Self::MovePageUp => "page up",
            Self::OperatorChange => "change operator",
            Self::OperatorDelete => "delete operator",
            Self::OperatorYank => "yank operator",
            Self::PasteAfter => "paste after cursor",
            Self::PasteBefore => "paste before cursor",
            Self::RepeatLastFind => "repeat last find",
            Self::RepeatLastFindReverse => "repeat last find backward",
            Self::ReplaceChar => "replace character",
            Self::SearchNext => "next search match",
            Self::SearchPrev => "previous search match",
            Self::SearchSelection => "search for selection",
            Self::SelectAll => "select all",
            Self::SelectDocEnd => "select to end",
            Self::SelectDocStart => "select to start",
            Self::SelectDown => "extend selection down",
            Self::SelectLeft => "extend selection left",
            Self::SelectLineEnd => "select to line end",
            Self::SelectLineStart => "select to line start",
            Self::SelectRight => "extend selection right",
            Self::SelectUp => "extend selection up",
            Self::SelectWordNext => "select next word",
            Self::SelectWordPrev => "select previous word",
            Self::SurroundAdd => "surround selection",
            Self::SurroundDelete => "delete surrounding pair",
            Self::SurroundReplace => "replace surrounding pair",
            Self::SwitchCase => "switch case",
            Self::SwitchToLowercase => "lowercase",
            Self::SwitchToUppercase => "uppercase",
            Self::TillNextChar => "till next character",
            Self::TillPrevChar => "till previous character",
            Self::TrimSelections => "trim selection whitespace",
            Self::UnindentSelection => "unindent selection",
            Self::YankLine => "yank line",
            Self::YankSelection => "yank selection",
            Self::CopySelectionOnNextLine => "add cursor on next line",
            Self::CopySelectionOnPrevLine => "add cursor on previous line",
            Self::KeepPrimarySelection => "keep only the primary selection",
            Self::RemovePrimarySelection => "remove the primary selection",
            Self::RotateSelectionPrev => "make the previous selection primary",
            Self::RotateSelectionNext => "make the next selection primary",
            Self::RotateSelectionContentsBackward => "rotate selection contents backward",
            Self::RotateSelectionContentsForward => "rotate selection contents forward",
            Self::SplitSelectionOnNewlines => "split selections into lines",
            Self::AlignSelections => "align selections",
            Self::SelectRegex => "select regex matches in selections",
            Self::SplitSelection => "split selections on regex",
            Self::KeepSelections => "keep selections matching regex",
            Self::RemoveSelections => "remove selections matching regex",
            Self::SelectNextOccurrence => "add next occurrence to selections",
            Self::EnterHighlightModeBlockwise => "visual block mode",
            // Everything else is a canvas action under another name, so it
            // borrows the prose that already exists there.
            other => other
                .to_canvas_action()
                .map(|action| action.description())
                .unwrap_or_else(|| other.as_str()),
        }
    }

    /// Whether the action changes text or enters insert mode, so a read-only
    /// field must refuse it. Undo and redo restore whole-form snapshots and are
    /// not counted.
    pub fn edits_text(&self) -> bool {
        match self {
            Self::DeleteCharBackward
            | Self::DeleteCharForward
            | Self::OpenLineBelow
            | Self::OpenLineAbove
            | Self::EnterEditModeLineStart
            | Self::EnterEditModeLineEnd
            | Self::EnterEditModeBefore
            | Self::EnterEditModeAfter
            | Self::DeleteLine
            | Self::DeleteToLineEnd
            | Self::ChangeLine
            | Self::ChangeToLineEnd
            | Self::OperatorDelete
            | Self::OperatorChange
            | Self::ReplaceWithYanked
            | Self::RepeatLastEdit
            | Self::InsertRegister
            | Self::JoinLineBelowSelectSpace
            | Self::AddNewlineAbove
            | Self::AddNewlineBelow
            | Self::JoinLineBelow
            | Self::PasteAfter
            | Self::PasteBefore
            | Self::OpenSuggestions
            | Self::DeleteSelection
            | Self::DeleteSelectionNoYank
            | Self::ChangeSelection
            | Self::ChangeSelectionNoYank
            | Self::SwitchCase
            | Self::SwitchToLowercase
            | Self::SwitchToUppercase
            | Self::IndentSelection
            | Self::UnindentSelection
            | Self::IncrementNumber
            | Self::DecrementNumber
            | Self::ReplaceChar
            | Self::SurroundAdd
            | Self::SurroundDelete
            | Self::SurroundReplace
            | Self::DeleteWordBackward
            | Self::DeleteToLineStart
            | Self::DeleteWordForward
            | Self::MoveLineUp
            | Self::MoveLineDown
            | Self::DuplicateLineUp
            | Self::DuplicateLineDown
            | Self::CutLine
            | Self::RotateSelectionContentsBackward
            | Self::RotateSelectionContentsForward
            | Self::AlignSelections => true,

            Self::MoveLeft
            | Self::MoveRight
            | Self::MoveUp
            | Self::MoveDown
            | Self::NextField
            | Self::PrevField
            | Self::MoveLineStart
            | Self::MoveLineEnd
            | Self::MoveHalfPageUp
            | Self::MoveHalfPageDown
            | Self::MoveFirstLine
            | Self::MoveLastLine
            | Self::MoveWordNext
            | Self::MoveWordPrev
            | Self::MoveWordEnd
            | Self::MoveWordEndPrev
            | Self::MoveBigWordNext
            | Self::MoveBigWordPrev
            | Self::MoveBigWordEnd
            | Self::MoveBigWordEndPrev
            | Self::Undo
            | Self::Redo
            | Self::OperatorYank
            | Self::YankLine
            | Self::MovePrevious
            | Self::MoveNext
            | Self::Select
            | Self::EnterDecider
            | Self::Exit
            | Self::ExitEditMode
            | Self::EnterHighlightMode
            | Self::EnterHighlightModeLinewise
            | Self::ExitHighlightMode
            | Self::YankSelection
            | Self::CollapseSelection
            | Self::ExtendLineBelow
            | Self::ExtendToLineBounds
            | Self::SearchNext
            | Self::SearchPrev
            | Self::SelectAll
            | Self::FlipSelections
            | Self::TrimSelections
            | Self::GotoFirstNonWhitespace
            | Self::MovePageUp
            | Self::MovePageDown
            | Self::SearchSelection
            | Self::EnsureSelectionForward
            | Self::MatchBrackets
            | Self::FindNextChar
            | Self::FindPrevChar
            | Self::TillNextChar
            | Self::TillPrevChar
            | Self::RepeatLastFind
            | Self::RepeatLastFindReverse
            | Self::ClearSearch
            | Self::CopyLine
            | Self::SelectLeft
            | Self::SelectRight
            | Self::SelectUp
            | Self::SelectDown
            | Self::SelectWordPrev
            | Self::SelectWordNext
            | Self::SelectLineStart
            | Self::SelectLineEnd
            | Self::SelectDocStart
            | Self::SelectDocEnd
            | Self::SelectTextObjectInner
            | Self::SelectTextObjectAround
            | Self::GotoCountedLine
            | Self::ShrinkToLineBounds
            | Self::ViewCenter
            | Self::ViewTop
            | Self::ViewBottom
            | Self::ViewScrollDown
            | Self::ViewScrollUp
            | Self::CopySelectionOnNextLine
            | Self::CopySelectionOnPrevLine
            | Self::KeepPrimarySelection
            | Self::RemovePrimarySelection
            | Self::RotateSelectionPrev
            | Self::RotateSelectionNext
            | Self::SplitSelectionOnNewlines
            | Self::SelectRegex
            | Self::SplitSelection
            | Self::KeepSelections
            | Self::RemoveSelections
            | Self::SelectNextOccurrence
            | Self::EnterHighlightModeBlockwise => false,
        }
    }

    pub fn to_canvas_action(&self) -> Option<CanvasAction> {
        Some(match self {
            Self::MoveLeft => CanvasAction::MoveLeft,
            Self::MoveRight => CanvasAction::MoveRight,
            Self::MoveUp => CanvasAction::MoveUp,
            Self::MoveDown => CanvasAction::MoveDown,
            Self::MoveWordNext => CanvasAction::MoveWordNext,
            Self::MoveWordPrev => CanvasAction::MoveWordPrev,
            Self::MoveWordEnd => CanvasAction::MoveWordEnd,
            Self::MoveWordEndPrev => CanvasAction::MoveWordEndPrev,
            Self::MoveBigWordNext => CanvasAction::MoveBigWordNext,
            Self::MoveBigWordPrev => CanvasAction::MoveBigWordPrev,
            Self::MoveBigWordEnd => CanvasAction::MoveBigWordEnd,
            Self::MoveBigWordEndPrev => CanvasAction::MoveBigWordEndPrev,
            Self::MoveLineStart => CanvasAction::MoveLineStart,
            Self::MoveLineEnd => CanvasAction::MoveLineEnd,
            Self::MoveHalfPageUp | Self::MoveHalfPageDown => return None,
            Self::NextField => CanvasAction::NextField,
            Self::PrevField => CanvasAction::PrevField,
            Self::MoveFirstLine => CanvasAction::MoveFirstLine,
            Self::MoveLastLine => CanvasAction::MoveLastLine,
            Self::DeleteCharBackward => CanvasAction::DeleteBackward,
            Self::DeleteCharForward => CanvasAction::DeleteForward,
            Self::Undo => CanvasAction::Undo,
            Self::Redo => CanvasAction::Redo,
            Self::OpenSuggestions => CanvasAction::TriggerSuggestions,
            Self::MovePrevious => CanvasAction::Intent(crate::InteractionIntent::Move(
                crate::InteractionMovement::Previous,
            )),
            Self::MoveNext => CanvasAction::Intent(crate::InteractionIntent::Move(
                crate::InteractionMovement::Next,
            )),
            Self::Select => CanvasAction::Intent(crate::InteractionIntent::Select),
            Self::Exit => CanvasAction::Intent(crate::InteractionIntent::Exit),
            Self::EnterEditModeBefore => CanvasAction::EnterEditMode,
            Self::EnterEditModeAfter => CanvasAction::EnterEditModeAfter,
            Self::ExitEditMode => CanvasAction::ExitEditMode,
            Self::EnterHighlightMode => CanvasAction::EnterHighlightMode,
            Self::EnterHighlightModeLinewise => CanvasAction::EnterHighlightModeLinewise,
            Self::ExitHighlightMode => CanvasAction::ExitHighlightMode,
            Self::OpenLineBelow => CanvasAction::OpenLineBelow,
            Self::OpenLineAbove => CanvasAction::OpenLineAbove,
            Self::EnterEditModeLineStart
            | Self::EnterEditModeLineEnd
            | Self::DeleteLine
            | Self::DeleteToLineEnd
            | Self::ChangeLine
            | Self::ChangeToLineEnd
            | Self::OperatorDelete
            | Self::OperatorChange
            | Self::OperatorYank
            | Self::JoinLineBelow
            | Self::YankLine
            | Self::PasteAfter
            | Self::PasteBefore
            | Self::DeleteSelection
            | Self::DeleteSelectionNoYank
            | Self::ChangeSelection
            | Self::ChangeSelectionNoYank
            | Self::YankSelection
            | Self::CollapseSelection
            | Self::ExtendLineBelow
            | Self::ExtendToLineBounds
            | Self::SearchNext
            | Self::SearchPrev
            | Self::SelectAll
            | Self::FlipSelections
            | Self::SwitchCase
            | Self::SwitchToLowercase
            | Self::SwitchToUppercase
            | Self::TrimSelections
            | Self::GotoFirstNonWhitespace
            | Self::MovePageUp
            | Self::MovePageDown
            | Self::SearchSelection
            | Self::EnsureSelectionForward
            | Self::MatchBrackets
            | Self::IndentSelection
            | Self::UnindentSelection
            | Self::IncrementNumber
            | Self::DecrementNumber
            | Self::FindNextChar
            | Self::FindPrevChar
            | Self::TillNextChar
            | Self::TillPrevChar
            | Self::ReplaceChar
            | Self::RepeatLastFind
            | Self::RepeatLastFindReverse
            | Self::SurroundAdd
            | Self::SurroundDelete
            | Self::SurroundReplace
            | Self::DeleteWordBackward
            | Self::DeleteToLineStart
            | Self::DeleteWordForward
            | Self::ClearSearch
            | Self::MoveLineUp
            | Self::MoveLineDown
            | Self::DuplicateLineUp
            | Self::DuplicateLineDown
            | Self::CopyLine
            | Self::CutLine
            | Self::SelectLeft
            | Self::SelectRight
            | Self::SelectUp
            | Self::SelectDown
            | Self::SelectWordPrev
            | Self::SelectWordNext
            | Self::SelectLineStart
            | Self::SelectLineEnd
            | Self::SelectDocStart
            | Self::SelectDocEnd
            | Self::SelectTextObjectInner
            | Self::SelectTextObjectAround
            | Self::GotoCountedLine
            | Self::ShrinkToLineBounds
            | Self::ViewCenter
            | Self::ViewTop
            | Self::ViewBottom
            | Self::ViewScrollDown
            | Self::ViewScrollUp
            | Self::ReplaceWithYanked
            | Self::RepeatLastEdit
            | Self::InsertRegister
            | Self::JoinLineBelowSelectSpace
            | Self::AddNewlineAbove
            | Self::AddNewlineBelow => return None,
            Self::EnterDecider => return None,
            Self::CopySelectionOnNextLine
            | Self::CopySelectionOnPrevLine
            | Self::KeepPrimarySelection
            | Self::RemovePrimarySelection
            | Self::RotateSelectionPrev
            | Self::RotateSelectionNext
            | Self::RotateSelectionContentsBackward
            | Self::RotateSelectionContentsForward
            | Self::SplitSelectionOnNewlines
            | Self::AlignSelections
            | Self::SelectRegex
            | Self::SplitSelection
            | Self::KeepSelections
            | Self::RemoveSelections
            | Self::SelectNextOccurrence
            | Self::EnterHighlightModeBlockwise => return None,
        })
    }
}

/// An action name that matches no known canvas action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownCanvasKeyAction(pub String);

impl fmt::Display for UnknownCanvasKeyAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown canvas key action {:?}", self.0)
    }
}

impl std::error::Error for UnknownCanvasKeyAction {}

impl FromStr for CanvasKeyAction {
    type Err = UnknownCanvasKeyAction;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::from_name(name).ok_or_else(|| UnknownCanvasKeyAction(name.to_string()))
    }
}

impl fmt::Display for CanvasKeyAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for CanvasKeyAction {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for CanvasKeyAction {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let name = <String as serde::Deserialize>::deserialize(deserializer)?;
        Self::from_name(&name).ok_or_else(|| serde::de::Error::custom(UnknownCanvasKeyAction(name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every action must read as prose. `description` falls back to the raw
    /// config name for anything undescribed, so this catches a new variant that
    /// neither maps to a `CanvasAction` nor got its own text. Single-word names
    /// that already read as prose are the legitimate exception.
    #[test]
    fn every_action_has_a_description_that_is_not_just_its_name() {
        const READS_AS_PROSE: &[&str] = &["undo", "redo", "select", "exit"];

        let undescribed: Vec<_> = ALL_CANVAS_KEY_ACTIONS
            .iter()
            .filter(|action| action.description() == action.as_str())
            .map(|action| action.as_str())
            .filter(|name| !READS_AS_PROSE.contains(name))
            .collect();

        assert!(
            undescribed.is_empty(),
            "actions falling back to their config name: {undescribed:?}"
        );
    }

    /// `ALL_CANVAS_KEY_ACTIONS`, `from_name` and `as_str` are generated from one list, so
    /// completeness is structural — what is left to check is that the list has
    /// no repeats, which the macro would happily accept (the duplicate name
    /// would simply be unreachable in `from_name`).
    #[test]
    fn every_action_has_a_distinct_name_that_round_trips() {
        let mut names = Vec::new();
        for action in ALL_CANVAS_KEY_ACTIONS {
            let name = action.as_str();
            assert_eq!(
                CanvasKeyAction::from_name(name),
                Some(action.clone()),
                "{name} does not round-trip"
            );
            assert!(!names.contains(&name), "{name} is listed twice");
            names.push(name);
        }
    }

    #[test]
    fn action_names_round_trip_through_traits_and_serde() {
        assert_eq!("undo".parse::<CanvasKeyAction>(), Ok(CanvasKeyAction::Undo));
        assert_eq!(CanvasKeyAction::Redo.to_string(), "redo");
        assert!(
            toml::from_str::<ActionConfig>("action = \"custom_action\"").is_err(),
            "an unrecognised action name is a parse error, not a value"
        );
        assert_eq!(
            "custom_action".parse::<CanvasKeyAction>(),
            Err(UnknownCanvasKeyAction("custom_action".to_string()))
        );
        assert_eq!(
            toml::to_string(&ActionConfig {
                action: CanvasKeyAction::MoveLeft,
            })
            .unwrap(),
            "action = \"move_left\"\n"
        );
    }

    #[derive(Debug, serde::Deserialize, serde::Serialize)]
    struct ActionConfig {
        action: CanvasKeyAction,
    }
}
