// src/editor/text_edit/view.rs
//! A `ropey` view over a run of rows, used by every search, pair match, word
//! motion, and range edit so they can stream chars with
//! [`RopeSlice::chars_at`] instead of flattening the buffer into a `Vec<char>`.
//!
//! Rows are separated by exactly one `\n` char in the view, so a row boundary
//! is a searchable character (`f<Enter>` in a text area) and char indices map
//! to `(row, col)` with plain arithmetic:
//!
//! ```text
//! rows:   "ab"  ""  "c"
//! chars:  a b \n \n c
//! index:  0 1 2  3  4
//! ```
//!
//! The view is either *borrowed* straight from the provider's rope (a text
//! area: no allocation and no `field_value` calls, so the provider's lazy line
//! cache stays cold) or *owned*, built with a [`RopeBuilder`] from the field
//! values of only the requested rows (forms, inputs, custom providers).

use std::ops::RangeInclusive;

use ropey::{Rope, RopeBuilder, RopeSlice};

use super::RowModel;
use crate::DataProvider;
use crate::editor::EditorCore;

#[derive(Debug, Clone)]
enum Backing<'a> {
    /// A slice of the provider's rope covering exactly the requested rows.
    /// The provider guarantees `\n` is its only line break (see
    /// [`DataProvider::rope`]), so `ropey`'s line index is the row index.
    Borrowed(RopeSlice<'a>),
    /// Rows copied out of field values. Field values may contain chars that
    /// `ropey` counts as line breaks (`\r`, `\u{2028}`, …), so row starts are
    /// tracked explicitly instead of trusting `ropey`'s line index.
    Owned {
        rope: Rope,
        /// Char index where each row starts.
        starts: Vec<usize>,
    },
}

/// A run of rows `first_row..first_row + row_count()` as one char sequence
/// with `\n` between rows. Indices are local to the view.
#[derive(Debug, Clone)]
pub(crate) struct TextView<'a> {
    backing: Backing<'a>,
    first_row: usize,
}

impl<'a> TextView<'a> {
    /// The rows a search or pair match may span under `model` (see
    /// [`EditorCore::scope_rows`]), or `None` for an empty buffer.
    pub(crate) fn from_scope<D: DataProvider>(
        core: &'a EditorCore<D>,
        model: RowModel,
    ) -> Option<Self> {
        Some(Self::from_rows(core, core.scope_rows(model)?))
    }

    /// A view over `rows`, borrowing the provider's rope when it has one.
    /// `rows` must lie within the buffer.
    pub(crate) fn from_rows<D: DataProvider>(
        core: &'a EditorCore<D>,
        rows: RangeInclusive<usize>,
    ) -> Self {
        let provider = core.data_provider();
        let (first, last) = (*rows.start(), *rows.end());
        if let Some(rope) = provider.rope() {
            let start = rope.line_to_char(first);
            let end = if last + 1 < rope.len_lines() {
                // Stop before the last row's `\n`.
                rope.line_to_char(last + 1) - 1
            } else {
                rope.len_chars()
            };
            return Self {
                backing: Backing::Borrowed(rope.slice(start..end)),
                first_row: first,
            };
        }
        TextView::from_strs(rows.map(|row| provider.field_value(row)), first)
    }
}

impl TextView<'static> {
    /// An owned view over `rows` (joined with `\n`), whose first row is
    /// numbered `first_row`.
    pub(crate) fn from_strs<'s>(rows: impl IntoIterator<Item = &'s str>, first_row: usize) -> Self {
        let mut builder = RopeBuilder::new();
        let mut starts = Vec::new();
        let mut len = 0;
        for (i, row) in rows.into_iter().enumerate() {
            if i > 0 {
                builder.append("\n");
                len += 1;
            }
            starts.push(len);
            builder.append(row);
            len += row.chars().count();
        }
        if starts.is_empty() {
            starts.push(0);
        }
        Self {
            backing: Backing::Owned {
                rope: builder.finish(),
                starts,
            },
            first_row,
        }
    }

    /// An owned view over `text`, split into rows at each `\n`.
    pub(crate) fn from_text(text: &str, first_row: usize) -> Self {
        Self::from_strs(text.split('\n'), first_row)
    }
}

impl TextView<'_> {
    /// The whole view as a rope slice.
    pub(crate) fn slice(&self) -> RopeSlice<'_> {
        match &self.backing {
            Backing::Borrowed(slice) => *slice,
            Backing::Owned { rope, .. } => rope.slice(..),
        }
    }

    pub(crate) fn len_chars(&self) -> usize {
        self.slice().len_chars()
    }

    pub(crate) fn row_count(&self) -> usize {
        match &self.backing {
            Backing::Borrowed(slice) => slice.len_lines(),
            Backing::Owned { starts, .. } => starts.len(),
        }
    }

    pub(crate) fn first_row(&self) -> usize {
        self.first_row
    }

    pub(crate) fn contains_row(&self, row: usize) -> bool {
        row >= self.first_row && row - self.first_row < self.row_count()
    }

    /// Char index where local row `local` starts.
    fn local_start(&self, local: usize) -> usize {
        match &self.backing {
            Backing::Borrowed(slice) => slice.line_to_char(local),
            Backing::Owned { starts, .. } => starts[local],
        }
    }

    /// Chars in local row `local`, excluding its `\n`.
    fn local_len(&self, local: usize) -> usize {
        let end = if local + 1 < self.row_count() {
            self.local_start(local + 1) - 1
        } else {
            self.len_chars()
        };
        end - self.local_start(local)
    }

    /// The local row of `row`, clamped into the view.
    fn local(&self, row: usize) -> usize {
        row.saturating_sub(self.first_row).min(self.row_count() - 1)
    }

    /// Chars in `row` (clamped into the view), excluding its `\n`.
    pub(crate) fn row_len(&self, row: usize) -> usize {
        self.local_len(self.local(row))
    }

    /// The chars of `row` (clamped into the view), excluding its `\n`.
    pub(crate) fn row_slice(&self, row: usize) -> RopeSlice<'_> {
        let local = self.local(row);
        let start = self.local_start(local);
        self.slice().slice(start..start + self.local_len(local))
    }

    /// Char index of `(row, col)`. A column past the row end lands on the
    /// row's `\n` (or the view end for the last row); a row outside the view
    /// is clamped onto its first or last row.
    pub(crate) fn index(&self, pos: (usize, usize)) -> usize {
        let local = self.local(pos.0);
        self.local_start(local) + pos.1.min(self.local_len(local))
    }

    /// `(row, col)` of `char_idx` (at most [`Self::len_chars`]). An index on a
    /// `\n` yields the column just past that row's last char.
    pub(crate) fn position(&self, char_idx: usize) -> (usize, usize) {
        let local = match &self.backing {
            Backing::Borrowed(slice) => slice.char_to_line(char_idx),
            Backing::Owned { starts, .. } => {
                starts.partition_point(|&s| s <= char_idx).saturating_sub(1)
            }
        };
        (self.first_row + local, char_idx - self.local_start(local))
    }

    /// Clamp a position onto a real char of its row (column 0 on an empty row).
    pub(crate) fn clamp(&self, pos: (usize, usize)) -> (usize, usize) {
        (pos.0, pos.1.min(self.row_len(pos.0).saturating_sub(1)))
    }

    /// The chars in `range` split into rows at each `\n` (a range ending on a
    /// `\n` yields a trailing empty row).
    pub(crate) fn split_rows(&self, range: RangeInclusive<usize>) -> Vec<String> {
        let text = self
            .slice()
            .slice(*range.start()..*range.end() + 1)
            .to_string();
        text.split('\n').map(String::from).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::TextView;
    use ropey::Rope;

    /// A borrowed view over `rows` of `text`, as `TextView::from_rows` builds
    /// it from a provider's rope.
    fn borrowed(rope: &Rope, rows: std::ops::RangeInclusive<usize>) -> TextView<'_> {
        let (first, last) = (*rows.start(), *rows.end());
        let start = rope.line_to_char(first);
        let end = if last + 1 < rope.len_lines() {
            rope.line_to_char(last + 1) - 1
        } else {
            rope.len_chars()
        };
        TextView {
            backing: super::Backing::Borrowed(rope.slice(start..end)),
            first_row: first,
        }
    }

    fn check_mapping(view: &TextView<'_>, rows: &[&str], first: usize) {
        assert_eq!(view.row_count(), rows.len());
        assert_eq!(view.first_row(), first);
        let joined = rows.join("\n");
        assert_eq!(view.slice().to_string(), joined);
        let mut idx = 0;
        for (local, row) in rows.iter().enumerate() {
            let len = row.chars().count();
            assert_eq!(view.row_len(first + local), len);
            assert_eq!(view.row_slice(first + local).to_string(), *row);
            for col in 0..=len {
                assert_eq!(view.index((first + local, col)), idx);
                assert_eq!(view.position(idx), (first + local, col));
                idx += 1;
            }
            // A column past the end lands on the line break.
            assert_eq!(view.index((first + local, len + 5)), idx - 1);
        }
        assert_eq!(idx - 1, view.len_chars());
    }

    #[test]
    fn borrowed_and_owned_views_map_positions_identically() {
        for text in ["", "a", "ab\n\nc", "héllo\n🌍x\n", "\n\n", "x\ny\nz"] {
            let rope = Rope::from_str(text);
            let rows: Vec<&str> = text.split('\n').collect();
            for first in 0..rows.len() {
                for last in first..rows.len() {
                    let view = borrowed(&rope, first..=last);
                    check_mapping(&view, &rows[first..=last], first);
                    let owned = TextView::from_strs(rows[first..=last].iter().copied(), first);
                    check_mapping(&owned, &rows[first..=last], first);
                }
            }
        }
    }

    #[test]
    fn owned_view_ignores_ropey_only_line_breaks() {
        let rows = ["a\rb", "c\u{2028}d", ""];
        let view = TextView::from_strs(rows, 3);
        check_mapping(&view, &rows, 3);
        assert_eq!(view.clamp((5, 9)), (5, 0));
        assert_eq!(view.clamp((3, 9)), (3, 2));
    }

    #[test]
    fn split_rows_keeps_trailing_line_break() {
        let view = TextView::from_text("ab\ncd", 0);
        assert_eq!(view.split_rows(1..=2), vec!["b", ""]);
        assert_eq!(view.split_rows(0..=4), vec!["ab", "cd"]);
    }
}
