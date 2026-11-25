// src/textform/state/policy.rs
//! Which canvas key actions a fixed-row form supports.

#[cfg(feature = "keybindings")]
use crate::keybindings::CanvasKeyAction;

#[cfg(feature = "keybindings")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextFormActionPolicy {
    SharedCore,
    ProductHandled,
    StructuralNoOp,
    Unsupported,
}

#[cfg(feature = "keybindings")]
pub(super) fn textform_action_policy(action: &CanvasKeyAction) -> TextFormActionPolicy {
    use CanvasKeyAction::*;

    match action {
        MoveLeft
        | MoveRight
        | MoveUp
        | MoveDown
        | MoveLineStart
        | MoveLineEnd
        | MoveFirstLine
        | MoveLastLine
        | MoveWordNext
        | MoveWordPrev
        | MoveWordEnd
        | MoveWordEndPrev
        | MoveBigWordNext
        | MoveBigWordPrev
        | MoveBigWordEnd
        | MoveBigWordEndPrev
        | DeleteCharBackward
        | DeleteCharForward
        | Undo
        | Redo
        | OpenSuggestions
        | MovePrevious
        | MoveNext
        | Select
        | Exit
        | EnterEditModeBefore
        | EnterEditModeAfter
        | ExitEditMode
        | EnterHighlightMode
        | EnterHighlightModeLinewise
        | ExitHighlightMode
        // Pure text edits shared with the text area through
        // `EditorCore::dispatch_pure_edit_action`, scoped to the current field.
        | SelectAll
        | FlipSelections
        | SwitchCase
        | SwitchToLowercase
        | SwitchToUppercase
        | TrimSelections
        | GotoFirstNonWhitespace
        | EnsureSelectionForward
        | MatchBrackets
        | IncrementNumber
        | DecrementNumber
        | FindNextChar
        | FindPrevChar
        | TillNextChar
        | TillPrevChar
        | ReplaceChar
        | RepeatLastFind
        | RepeatLastFindReverse
        | SurroundAdd
        | SurroundDelete
        | SurroundReplace
        | DeleteWordBackward
        | DeleteToLineStart
        | ReplaceWithYanked
        | SelectTextObjectInner
        | SelectTextObjectAround
        | RepeatLastEdit
        | GotoCountedLine
        | ShrinkToLineBounds
        | InsertRegister
        | DeleteWordForward => TextFormActionPolicy::SharedCore,

        NextField
        | PrevField
        | OpenLineBelow
        | OpenLineAbove
        | EnterEditModeLineStart
        | EnterEditModeLineEnd
        | DeleteLine
        | DeleteToLineEnd
        | ChangeLine
        | ChangeToLineEnd
        | OperatorDelete
        | OperatorChange
        | OperatorYank
        | YankLine
        | CopyLine
        | CutLine
        | PasteAfter
        | PasteBefore
        | DeleteSelection
        | DeleteSelectionNoYank
        | ChangeSelection
        | ChangeSelectionNoYank
        | YankSelection
        | CollapseSelection
        | ExtendLineBelow
        | ExtendToLineBounds
        | MoveHalfPageUp
        | MoveHalfPageDown
        | MovePageUp
        | MovePageDown
        // Multi-cursor commands, run on the whole selection set by
        // `EditorCore::dispatch_multicursor_action`.
        | CopySelectionOnNextLine
        | CopySelectionOnPrevLine
        | KeepPrimarySelection
        | RemovePrimarySelection
        | RotateSelectionPrev
        | RotateSelectionNext
        | RotateSelectionContentsBackward
        | RotateSelectionContentsForward
        | SplitSelectionOnNewlines
        | AlignSelections
        | SelectRegex
        | SplitSelection
        | KeepSelections
        | RemoveSelections
        | SelectNextOccurrence
        | EnterHighlightModeBlockwise => TextFormActionPolicy::ProductHandled,

        JoinLineBelow | JoinLineBelowSelectSpace | AddNewlineAbove | AddNewlineBelow
        | ViewCenter | ViewTop | ViewBottom | ViewScrollDown | ViewScrollUp | MoveLineUp | MoveLineDown | DuplicateLineUp | DuplicateLineDown => {
            TextFormActionPolicy::StructuralNoOp
        }

        EnterDecider
        | ClearSearch
        | SearchNext
        | SearchPrev
        | SearchSelection
        | IndentSelection
        | UnindentSelection
        | SelectLeft
        | SelectRight
        | SelectUp
        | SelectDown
        | SelectWordPrev
        | SelectWordNext
        | SelectLineStart
        | SelectLineEnd
        | SelectDocStart
        | SelectDocEnd => TextFormActionPolicy::Unsupported,
    }
}
