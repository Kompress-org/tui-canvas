// src/choice/intent.rs
//! Operations understood by the choice state machine.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InteractionMovement {
    Next,
    Previous,
    First,
    Last,
    PageNext(usize),
    PagePrevious(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InteractionIntent {
    Move(InteractionMovement),
    Select,
    Exit,
}
