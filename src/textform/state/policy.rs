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
        | MoveHalfPageUp
        | MoveHalfPageDown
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
        | ApplySuggestion
        | ExitSuggestions
        | SuggestionDown
        | SuggestionUp
        | EnterEditModeBefore
        | EnterEditModeAfter
        | ExitEditMode
        | EnterHighlightMode
        | EnterHighlightModeLinewise
        | ExitHighlightMode => TextFormActionPolicy::SharedCore,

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
        | ExtendToLineBounds => TextFormActionPolicy::ProductHandled,

        JoinLineBelow | MoveLineUp | MoveLineDown | DuplicateLineUp | DuplicateLineDown => {
            TextFormActionPolicy::StructuralNoOp
        }

        EnterDecider
        | Exit
        | SearchNext
        | SearchPrev
        | SelectAll
        | FlipSelections
        | SwitchCase
        | SwitchToLowercase
        | SwitchToUppercase
        | TrimSelections
        | GotoFirstNonWhitespace
        | MovePageUp
        | MovePageDown
        | SearchSelection
        | EnsureSelectionForward
        | MatchBrackets
        | IndentSelection
        | UnindentSelection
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
        | DeleteWordForward
        | ClearSearch
        | SelectLeft
        | SelectRight
        | SelectUp
        | SelectDown
        | SelectWordPrev
        | SelectWordNext
        | SelectLineStart
        | SelectLineEnd
        | SelectDocStart
        | SelectDocEnd
        | Unknown(_) => TextFormActionPolicy::Unsupported,
    }
}

