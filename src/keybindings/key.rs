// src/keybindings/key.rs
//! The keys the keybinding engine understands, as plain data independent of
//! any terminal backend. With the `crossterm` feature, crossterm key events
//! convert to and from these types.

use std::ops::{BitOr, BitOrAssign};

/// A key the keybinding engine can bind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    F(u8),
    Enter,
    Tab,
    BackTab,
    Esc,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Insert,
}

/// Modifier keys held with a [`KeyCode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct KeyModifiers(u8);

impl KeyModifiers {
    pub const NONE: Self = Self(0);
    pub const SHIFT: Self = Self(1);
    pub const CONTROL: Self = Self(1 << 1);
    pub const ALT: Self = Self(1 << 2);
    pub const SUPER: Self = Self(1 << 3);
    pub const HYPER: Self = Self(1 << 4);
    pub const META: Self = Self(1 << 5);

    pub const fn empty() -> Self {
        Self::NONE
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether any modifier of `other` is held.
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }
}

impl BitOr for KeyModifiers {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for KeyModifiers {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[cfg(feature = "crossterm")]
mod crossterm_conversion {
    use crossterm::event::{
        KeyCode as CrosstermKeyCode, KeyEvent, KeyEventKind, KeyModifiers as CrosstermModifiers,
    };

    use super::{KeyCode, KeyModifiers};
    use crate::keybindings::KeyStroke;

    const MODIFIERS: [(CrosstermModifiers, KeyModifiers); 6] = [
        (CrosstermModifiers::SHIFT, KeyModifiers::SHIFT),
        (CrosstermModifiers::CONTROL, KeyModifiers::CONTROL),
        (CrosstermModifiers::ALT, KeyModifiers::ALT),
        (CrosstermModifiers::SUPER, KeyModifiers::SUPER),
        (CrosstermModifiers::HYPER, KeyModifiers::HYPER),
        (CrosstermModifiers::META, KeyModifiers::META),
    ];

    impl KeyCode {
        /// `None` for crossterm keys the engine never binds (media keys,
        /// lock keys, lone modifiers, ...).
        pub fn from_crossterm(code: CrosstermKeyCode) -> Option<Self> {
            Some(match code {
                CrosstermKeyCode::Char(ch) => Self::Char(ch),
                CrosstermKeyCode::F(number) => Self::F(number),
                CrosstermKeyCode::Enter => Self::Enter,
                CrosstermKeyCode::Tab => Self::Tab,
                CrosstermKeyCode::BackTab => Self::BackTab,
                CrosstermKeyCode::Esc => Self::Esc,
                CrosstermKeyCode::Backspace => Self::Backspace,
                CrosstermKeyCode::Up => Self::Up,
                CrosstermKeyCode::Down => Self::Down,
                CrosstermKeyCode::Left => Self::Left,
                CrosstermKeyCode::Right => Self::Right,
                CrosstermKeyCode::Home => Self::Home,
                CrosstermKeyCode::End => Self::End,
                CrosstermKeyCode::PageUp => Self::PageUp,
                CrosstermKeyCode::PageDown => Self::PageDown,
                CrosstermKeyCode::Delete => Self::Delete,
                CrosstermKeyCode::Insert => Self::Insert,
                _ => return None,
            })
        }

        pub fn to_crossterm(self) -> CrosstermKeyCode {
            match self {
                Self::Char(ch) => CrosstermKeyCode::Char(ch),
                Self::F(number) => CrosstermKeyCode::F(number),
                Self::Enter => CrosstermKeyCode::Enter,
                Self::Tab => CrosstermKeyCode::Tab,
                Self::BackTab => CrosstermKeyCode::BackTab,
                Self::Esc => CrosstermKeyCode::Esc,
                Self::Backspace => CrosstermKeyCode::Backspace,
                Self::Up => CrosstermKeyCode::Up,
                Self::Down => CrosstermKeyCode::Down,
                Self::Left => CrosstermKeyCode::Left,
                Self::Right => CrosstermKeyCode::Right,
                Self::Home => CrosstermKeyCode::Home,
                Self::End => CrosstermKeyCode::End,
                Self::PageUp => CrosstermKeyCode::PageUp,
                Self::PageDown => CrosstermKeyCode::PageDown,
                Self::Delete => CrosstermKeyCode::Delete,
                Self::Insert => CrosstermKeyCode::Insert,
            }
        }
    }

    impl KeyModifiers {
        pub fn from_crossterm(modifiers: CrosstermModifiers) -> Self {
            let mut out = Self::NONE;
            for (crossterm, plain) in MODIFIERS {
                if modifiers.contains(crossterm) {
                    out.insert(plain);
                }
            }
            out
        }

        pub fn to_crossterm(self) -> CrosstermModifiers {
            let mut out = CrosstermModifiers::NONE;
            for (crossterm, plain) in MODIFIERS {
                if self.contains(plain) {
                    out.insert(crossterm);
                }
            }
            out
        }
    }

    impl KeyStroke {
        /// The stroke a crossterm key press stands for. `None` for repeats and
        /// releases, and for keys the engine never binds.
        pub fn from_crossterm(event: KeyEvent) -> Option<Self> {
            if event.kind != KeyEventKind::Press {
                return None;
            }
            Some(Self {
                code: KeyCode::from_crossterm(event.code)?,
                modifiers: KeyModifiers::from_crossterm(event.modifiers),
            })
        }
    }
}
