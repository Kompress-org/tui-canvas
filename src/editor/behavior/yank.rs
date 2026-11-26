// src/editor/behavior/yank.rs

/// The yank register: one entry per cursor that yanked.
///
/// A single-cursor yank stores one entry. A multi-cursor yank stores one entry
/// per cursor, in document order, so a later paste with the same number of
/// cursors puts entry `i` at cursor `i`. [`YankBehaviorState::register`] is
/// the entry the current paste reads: the first one, or the one the
/// multi-cursor engine selected for the cursor it is running.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct YankBehaviorState {
    entries: Vec<YankRegister>,
    /// The entry [`Self::register`] returns while the multi-cursor engine runs
    /// one cursor; `None` reads the first entry.
    active: Option<usize>,
    /// Bumped on every yank, so the multi-cursor engine can tell which cursor
    /// produced a new register entry.
    generation: u64,
    /// While set, yanks do not touch the system clipboard (the multi-cursor
    /// engine mirrors the joined entries once at the end).
    suppress_clipboard: bool,
    /// Every entry joined with newlines: what a single cursor pastes after a
    /// multi-cursor yank.
    joined: Option<YankRegister>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum YankRegister {
    Lines(Vec<String>),
    Text(Vec<String>),
}

#[cfg(all(feature = "clipboard", feature = "keybindings"))]
impl YankRegister {
    /// The register as clipboard text: lines joined with `\n`, linewise
    /// yanks with a trailing newline.
    pub(crate) fn clipboard_text(&self) -> String {
        match self {
            Self::Lines(lines) => {
                let mut joined = lines.join("\n");
                joined.push('\n');
                joined
            }
            Self::Text(lines) => lines.join("\n"),
        }
    }
}

impl YankBehaviorState {
    pub(crate) fn set_line_register(&mut self, lines: Vec<String>) {
        self.store(YankRegister::Lines(lines));
    }

    pub(crate) fn set_text_register(&mut self, lines: Vec<String>) {
        self.store(YankRegister::Text(lines));
    }

    fn store(&mut self, register: YankRegister) {
        // Linewise yanks carry a trailing newline, matching how a full line
        // lands in the system clipboard from a real editor.
        #[cfg(all(feature = "clipboard", feature = "keybindings"))]
        if !self.suppress_clipboard {
            crate::clipboard::set_system_clipboard(&register.clipboard_text());
        }
        self.entries = vec![register];
        self.active = None;
        self.joined = None;
        self.generation = self.generation.wrapping_add(1);
    }

    /// The register the current paste reads: the entry selected for the
    /// cursor the multi-cursor engine is running, or — for a single cursor —
    /// every entry joined with newlines.
    pub(crate) fn register(&self) -> Option<&YankRegister> {
        match self.active {
            Some(index) => self.entries.get(index),
            None => self.joined.as_ref().or_else(|| self.entries.first()),
        }
    }

    /// Every stored entry, in document order of the cursors that yanked.
    pub(crate) fn entries(&self) -> &[YankRegister] {
        &self.entries
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Make [`Self::register`] read entry `index`.
    pub(crate) fn select_entry(&mut self, index: Option<usize>) {
        self.active = index.filter(|index| *index < self.entries.len());
    }

    pub(crate) fn set_suppress_clipboard(&mut self, suppress: bool) {
        self.suppress_clipboard = suppress;
    }

    /// Store one entry per cursor, mirroring their joined text to the system
    /// clipboard.
    pub(crate) fn set_entries(&mut self, entries: Vec<YankRegister>) {
        self.joined = (entries.len() > 1).then(|| join_entries(&entries));
        self.entries = entries;
        self.active = None;
        self.generation = self.generation.wrapping_add(1);
        #[cfg(all(feature = "clipboard", feature = "keybindings"))]
        if !self.suppress_clipboard
            && let Some(text) = self.entries_clipboard_text()
        {
            crate::clipboard::set_system_clipboard(&text);
        }
    }

    #[cfg(all(feature = "clipboard", feature = "keybindings"))]
    fn entries_clipboard_text(&self) -> Option<String> {
        self.register().map(YankRegister::clipboard_text)
    }
}

/// Join entries with newlines: linewise when every entry is linewise.
fn join_entries(entries: &[YankRegister]) -> YankRegister {
    if entries
        .iter()
        .all(|entry| matches!(entry, YankRegister::Lines(_)))
    {
        return YankRegister::Lines(
            entries
                .iter()
                .flat_map(|entry| match entry {
                    YankRegister::Lines(lines) | YankRegister::Text(lines) => lines.clone(),
                })
                .collect(),
        );
    }
    let text = entries
        .iter()
        .map(|entry| match entry {
            YankRegister::Lines(lines) => lines.join("\n"),
            YankRegister::Text(lines) => lines.join("\n"),
        })
        .collect::<Vec<_>>()
        .join("\n");
    YankRegister::Text(text.split('\n').map(str::to_string).collect())
}

#[cfg(all(test, feature = "clipboard", feature = "keybindings"))]
mod tests {
    use super::{YankBehaviorState, YankRegister::{Lines, Text}};

    #[test]
    fn entries_clipboard_text_matches_joined_register() {
        let mut yank = YankBehaviorState::default();
        yank.set_suppress_clipboard(true);

        for (entries, expected) in [
            (vec![Lines(vec!["a".into()]), Lines(vec!["b".into()])], "a\nb\n"),
            (vec![Text(vec!["a".into()]), Text(vec!["b".into()])], "a\nb"),
            (vec![Lines(vec!["a".into()])], "a\n"),
            (vec![Lines(vec!["a".into()]), Text(vec!["b".into()])], "a\nb"),
        ] {
            yank.set_entries(entries);
            assert_eq!(yank.entries_clipboard_text().as_deref(), Some(expected));
        }
    }
}
