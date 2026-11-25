// src/editor/paradigm/helix_word.rs
use ropey::RopeSlice;

use crate::{
    DataProvider,
    canvas::{modes::AppMode, state::SelectionState},
    editor::{EditorCore, text_edit::TextView},
};

/// The navigable fields as one `\n`-joined text for the Helix word motions.
struct WordText<'a> {
    view: TextView<'a>,
    /// The field behind each view row, or `None` when the view's rows are the
    /// buffer's rows (every field navigable).
    fields: Option<Vec<usize>>,
}

impl WordText<'_> {
    /// Char index of `(field, col)`. A field outside the view maps onto the
    /// view's first row.
    fn index(&self, pos: (usize, usize)) -> usize {
        let row = match &self.fields {
            None => pos.0,
            Some(fields) => fields
                .iter()
                .position(|field| *field == pos.0)
                .unwrap_or_default(),
        };
        self.view.index((row, pos.1))
    }

    /// `(field, col)` of a char index; one on a `\n` is the end of its line.
    fn position(&self, idx: usize) -> (usize, usize) {
        self.to_field(self.view.position(idx))
    }

    /// `(field, col)` of a char index, clamped onto a real char of its line.
    fn clamped_position(&self, idx: usize) -> (usize, usize) {
        self.to_field(self.view.clamp(self.view.position(idx)))
    }

    fn to_field(&self, (row, col): (usize, usize)) -> (usize, usize) {
        match &self.fields {
            None => (row, col),
            Some(fields) => (fields[row], col),
        }
    }
}

/// What a Helix word motion runs over.
enum WordSource<'a> {
    /// No navigable field.
    Empty,
    /// A field projects through a display mask: use projected word spans.
    Projected,
    Text(WordText<'a>),
}

/// Which Helix word motion a selection step performs. These mirror Helix's
/// `WordMotionTarget` variants and drive the faithful Helix word-motion port.
#[derive(Clone, Copy)]
pub(crate) enum HelixWordTarget {
    NextWordStart,
    NextWordEnd,
    PrevWordStart,
    PrevWordEnd,
    NextLongWordStart,
    NextLongWordEnd,
    PrevLongWordStart,
    PrevLongWordEnd,
}

impl<D: DataProvider> EditorCore<D> {
    /// Apply a Helix word motion `count` times.
    ///
    /// Unmasked input runs the faithful Helix `word_move`/`range_to_target`
    /// port. If a field has a display mask, navigation uses projected raw-word
    /// spans so virtual mask cells remain boundaries without becoming selected
    /// content or cursor positions.
    ///
    /// Normal mode replaces the whole selection with the moved-over range;
    /// select/extend mode (`v`) keeps the anchor pinned and only advances the
    /// head. Projected motions choose a selectable span for that head because
    /// virtual mask cells cannot hold a cursor or selection endpoint.
    pub(crate) fn select_word_motion_helix(&mut self, count: usize, target: HelixWordTarget) {
        if self.mode() == AppMode::Ins {
            // Insert mode (`Alt-f`/`Alt-b`) moves the bar cursor without making
            // a selection, and may land past the last char of a line.
            for _ in 0..count.max(1) {
                self.insert_word_motion_step_helix(target);
            }
            return;
        }
        let extend = self.mode() != AppMode::Nor;
        for _ in 0..count.max(1) {
            self.select_word_motion_step_helix(target, extend);
        }
    }

    /// The text a Helix word motion runs over. When every field is navigable
    /// the view covers the whole buffer and borrows the provider's rope when it
    /// has one (no allocation, no line materialization); otherwise only the
    /// navigable fields are copied into an owned rope.
    fn helix_word_source(&self) -> WordSource<'_> {
        let count = self.data_provider().field_count();
        if count == 0 {
            return WordSource::Empty;
        }
        if self.navigable_fields().count() == count {
            if (0..count).any(|field| self.field_has_virtual_cells(field)) {
                return WordSource::Projected;
            }
            return WordSource::Text(WordText {
                view: TextView::from_rows(self, 0..=count - 1),
                fields: None,
            });
        }
        let fields = self.navigable_fields().collect::<Vec<_>>();
        if fields.is_empty() {
            return WordSource::Empty;
        }
        if fields
            .iter()
            .any(|field| self.field_has_virtual_cells(*field))
        {
            return WordSource::Projected;
        }
        let view = TextView::from_strs(
            fields
                .iter()
                .map(|field| self.data_provider().field_value(*field)),
            0,
        );
        WordSource::Text(WordText {
            view,
            fields: Some(fields),
        })
    }

    fn select_word_motion_step_helix(&mut self, target: HelixWordTarget, extend: bool) {
        let field = self.current_field();
        let cursor = self.cursor_position();
        let pinned_anchor = match self.selection_state() {
            SelectionState::Characterwise { anchor } => *anchor,
            _ => (field, cursor),
        };

        let (new_cursor, anchor) = match self.helix_word_source() {
            WordSource::Empty => return,
            WordSource::Projected => {
                self.select_projected_word_motion_helix(target, extend);
                return;
            }
            WordSource::Text(doc) => {
                let text = doc.view.slice();
                let len = text.len_chars();
                if len == 0 {
                    return;
                }
                let flat_cursor = doc.index((field, cursor));
                let flat_anchor = doc.index(pinned_anchor);

                // Map our inclusive (anchor, cursor) selection to Helix's
                // (anchor, head) gap range. `head` is exclusive: just past the
                // block-cursor char for a forward selection, on the
                // block-cursor char for a backward one.
                let input = if flat_cursor >= flat_anchor {
                    HelixRange {
                        anchor: flat_anchor,
                        head: flat_cursor + 1,
                    }
                } else {
                    HelixRange {
                        anchor: flat_anchor + 1,
                        head: flat_cursor,
                    }
                };

                let result = helix_word_move(text, input, target);

                // Convert Helix's exclusive-head range back to inclusive endpoints.
                let (motion_anchor, new_cursor) = if result.anchor < result.head {
                    (result.anchor, result.head - 1)
                } else if result.head < result.anchor {
                    (result.anchor - 1, result.head)
                } else {
                    let c = result.head.min(len - 1);
                    (c, c)
                };

                // Nothing moved (already at the document edge).
                if new_cursor == flat_cursor && (extend || motion_anchor == flat_anchor) {
                    return;
                }

                // Extend keeps the pinned anchor; replace adopts the motion's.
                let anchor = if extend {
                    pinned_anchor
                } else {
                    doc.clamped_position(motion_anchor)
                };
                (doc.clamped_position(new_cursor), anchor)
            }
        };

        let _ = self.transition_to_field(new_cursor.0);
        let field_len = self.current_text().chars().count();
        self.ui_state.set_cursor(new_cursor.1, field_len, false);
        self.ui_state.selection = SelectionState::Characterwise { anchor };
    }

    /// One insert-mode word motion: the cursor is a gap, so the target is
    /// Helix's exclusive head with no block-cursor adjustment and no selection.
    fn insert_word_motion_step_helix(&mut self, target: HelixWordTarget) {
        let field = self.current_field();
        let target_pos = match self.helix_word_source() {
            WordSource::Empty => return,
            WordSource::Projected => {
                // Masked input: fall back to the projected (mask-aware) word
                // moves, which already respect insert-mode cursor bounds.
                match target {
                    HelixWordTarget::NextWordStart => self.move_word_next(),
                    HelixWordTarget::NextWordEnd => self.move_word_end(),
                    HelixWordTarget::PrevWordStart => self.move_word_prev(),
                    HelixWordTarget::PrevWordEnd => self.move_word_end_prev(),
                    HelixWordTarget::NextLongWordStart => self.move_big_word_next(),
                    HelixWordTarget::NextLongWordEnd => self.move_big_word_end(),
                    HelixWordTarget::PrevLongWordStart => self.move_big_word_prev(),
                    HelixWordTarget::PrevLongWordEnd => self.move_big_word_end_prev(),
                }
                self.ui_state.selection = SelectionState::None;
                return;
            }
            WordSource::Text(doc) => {
                if doc
                    .fields
                    .as_ref()
                    .is_some_and(|fields| !fields.contains(&field))
                {
                    return;
                }
                let text = doc.view.slice();
                let len = text.len_chars();
                let flat_cursor = doc.index((field, self.cursor_position())).min(len);

                let new_flat = if !target.is_prev()
                    && text.get_char(flat_cursor).is_some_and(char_is_line_ending)
                {
                    // At end of line: step onto the start of the next line.
                    flat_cursor + 1
                } else {
                    range_to_target(
                        text,
                        target,
                        HelixRange {
                            anchor: flat_cursor,
                            head: flat_cursor,
                        },
                    )
                    .head
                    .min(len)
                };
                // A gap on a `\n` is the end of that line.
                doc.position(new_flat)
            }
        };

        let _ = self.transition_to_field(target_pos.0);
        let field_len = self.current_text().chars().count();
        self.ui_state.set_cursor(target_pos.1, field_len, true);
        self.ui_state.selection = SelectionState::None;
    }

    fn select_projected_word_motion_helix(&mut self, target: HelixWordTarget, extend: bool) {
        #[derive(Clone, Copy)]
        struct ProjectedWord {
            field: usize,
            start: usize,
            end: usize,
        }

        let mut words = Vec::new();
        for field in self.navigable_fields() {
            words.extend(
                self.navigation_projection(field)
                    .word_spans(target.is_long())
                    .into_iter()
                    .map(|span| ProjectedWord {
                        field,
                        start: span.start,
                        end: span.end,
                    }),
            );
        }
        if words.is_empty() {
            return;
        }

        let current = (self.current_field(), self.cursor_position());
        let containing = words.iter().position(|word| {
            word.field == current.0 && current.1 >= word.start && current.1 <= word.end
        });
        let selection = match self.selection_state() {
            SelectionState::Characterwise { anchor } => Some(*anchor),
            _ => None,
        };
        let exactly_selected = containing.is_some_and(|index| {
            let word = words[index];
            selection.is_some_and(|anchor| {
                (anchor == (word.field, word.start) && current == (word.field, word.end))
                    || (anchor == (word.field, word.end) && current == (word.field, word.start))
            })
        });

        let target_index = if target.is_prev() {
            match containing {
                Some(index) if !exactly_selected && current.1 > words[index].start => Some(index),
                Some(index) => index.checked_sub(1),
                None => words.iter().rposition(|word| {
                    word.field < current.0 || (word.field == current.0 && word.end < current.1)
                }),
            }
        } else {
            match (target, containing) {
                // A projected span is atomic: virtual mask cells between spans cannot
                // hold the inclusive selection head. Extending a start motion must
                // therefore cross the current span and land on the following one.
                (
                    HelixWordTarget::NextWordStart | HelixWordTarget::NextLongWordStart,
                    Some(index),
                ) if extend => (index + 1 < words.len()).then_some(index + 1),
                (_, Some(index)) if !exactly_selected => Some(index),
                (_, Some(index)) => (index + 1 < words.len()).then_some(index + 1),
                (_, None) => words.iter().position(|word| {
                    word.field > current.0 || (word.field == current.0 && word.start > current.1)
                }),
            }
        };
        let Some(word) = target_index.and_then(|index| words.get(index)).copied() else {
            return;
        };

        let (anchor, cursor) = if target.is_prev() {
            ((word.field, word.end), (word.field, word.start))
        } else {
            ((word.field, word.start), (word.field, word.end))
        };
        let anchor = if extend {
            selection.unwrap_or(current)
        } else {
            anchor
        };

        let _ = self.transition_to_field(cursor.0);
        let field_len = self.current_text().chars().count();
        self.ui_state.set_cursor(cursor.1, field_len, false);
        self.ui_state.selection = SelectionState::Characterwise { anchor };
    }
}

/// A Helix selection range expressed as gap indices, where `head` is exclusive
/// of the block-cursor character. Mirrors `helix_core::selection::Range`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct HelixRange {
    anchor: usize,
    head: usize,
}

impl HelixWordTarget {
    fn is_prev(self) -> bool {
        matches!(
            self,
            HelixWordTarget::PrevWordStart
                | HelixWordTarget::PrevWordEnd
                | HelixWordTarget::PrevLongWordStart
                | HelixWordTarget::PrevLongWordEnd
        )
    }

    fn is_long(self) -> bool {
        matches!(
            self,
            HelixWordTarget::NextLongWordStart
                | HelixWordTarget::NextLongWordEnd
                | HelixWordTarget::PrevLongWordStart
                | HelixWordTarget::PrevLongWordEnd
        )
    }

    /// Whether the target boundary is reached "after" the previous char (word
    /// starts) rather than "before" the next char (word ends).
    fn stops_at_word_start(self) -> bool {
        matches!(
            self,
            HelixWordTarget::NextWordStart
                | HelixWordTarget::PrevWordEnd
                | HelixWordTarget::NextLongWordStart
                | HelixWordTarget::PrevLongWordEnd
        )
    }
}

#[derive(PartialEq, Clone, Copy)]
enum CharClass {
    Eol,
    Whitespace,
    Word,
    Punctuation,
}

fn char_is_line_ending(c: char) -> bool {
    c == '\n' || c == '\r'
}

fn classify(c: char) -> CharClass {
    if char_is_line_ending(c) {
        CharClass::Eol
    } else if c.is_whitespace() {
        CharClass::Whitespace
    } else if c.is_alphanumeric() {
        CharClass::Word
    } else {
        CharClass::Punctuation
    }
}

/// Short-word boundary: every character class is distinct.
fn is_word_boundary(a: char, b: char) -> bool {
    classify(a) != classify(b)
}

/// Long-word ("WORD") boundary: word and punctuation are grouped together, so
/// only transitions to/from whitespace or end-of-line count.
fn is_long_word_boundary(a: char, b: char) -> bool {
    match (classify(a), classify(b)) {
        (CharClass::Word, CharClass::Punctuation) | (CharClass::Punctuation, CharClass::Word) => {
            false
        }
        (x, y) => x != y,
    }
}

fn reached_target(target: HelixWordTarget, prev: char, next: char) -> bool {
    let boundary = if target.is_long() {
        is_long_word_boundary(prev, next)
    } else {
        is_word_boundary(prev, next)
    };
    if !boundary {
        return false;
    }
    // A word start stops where the next char begins a word or a line ends; a
    // word end stops where the previous char ends one. `Eol` is its own class,
    // so it is never treated as plain whitespace here (this is what lets a
    // motion cross a line break instead of stalling on it).
    if target.stops_at_word_start() {
        classify(next) != CharClass::Whitespace
    } else {
        classify(prev) != CharClass::Whitespace
    }
}

/// Port of Helix's `range_to_target`. Walks from `origin.head` toward `target`
/// with a `chars_at` cursor over text that may contain `\n` line separators,
/// returning the resulting `(anchor, head)` gap range.
fn range_to_target(text: RopeSlice<'_>, target: HelixWordTarget, origin: HelixRange) -> HelixRange {
    let is_prev = target.is_prev();
    let mut cursor = text.chars_at(origin.head);
    if is_prev {
        cursor.reverse();
    }

    let advance = |head: &mut usize| {
        if is_prev {
            *head = head.saturating_sub(1);
        } else {
            *head += 1;
        }
    };

    let mut anchor = origin.anchor;
    let mut head = origin.head;

    // Peek the character just behind the head without moving the cursor.
    let mut prev_ch = {
        let ch = cursor.prev();
        if ch.is_some() {
            cursor.next();
        }
        ch
    };

    // Skip over any line endings at the head, advancing past them. When the
    // head started on a line ending, re-anchor just past it so the resulting
    // selection lives on the destination line rather than spanning the break.
    while let Some(ch) = cursor.next() {
        if char_is_line_ending(ch) {
            prev_ch = Some(ch);
            advance(&mut head);
        } else {
            cursor.prev();
            break;
        }
    }
    if prev_ch.map(char_is_line_ending).unwrap_or(false) {
        anchor = head;
    }

    let head_start = head;
    while let Some(next_ch) = cursor.next() {
        if prev_ch.is_none() || reached_target(target, prev_ch.unwrap(), next_ch) {
            if head == head_start {
                // Boundary at the very first step: skip it, re-anchoring here.
                anchor = head;
            } else {
                break;
            }
        }
        prev_ch = Some(next_ch);
        advance(&mut head);
    }

    HelixRange { anchor, head }
}

/// Port of Helix's `word_move`: prepares the start range to honor block-cursor
/// semantics, then advances toward `target` once.
fn helix_word_move(text: RopeSlice<'_>, range: HelixRange, target: HelixWordTarget) -> HelixRange {
    let is_prev = target.is_prev();
    let len = text.len_chars();

    // Early-out when there is nowhere left to move.
    if (is_prev && range.head == 0) || (!is_prev && range.head == len) {
        return range;
    }

    let start_range = if is_prev {
        if range.anchor < range.head {
            HelixRange {
                anchor: range.head,
                head: range.head.saturating_sub(1),
            }
        } else {
            HelixRange {
                anchor: (range.head + 1).min(len),
                head: range.head,
            }
        }
    } else if range.anchor < range.head {
        HelixRange {
            anchor: range.head.saturating_sub(1),
            head: range.head,
        }
    } else {
        HelixRange {
            anchor: range.head,
            head: (range.head + 1).min(len),
        }
    };

    let next = range_to_target(text, target, start_range);
    if next == start_range { range } else { next }
}
