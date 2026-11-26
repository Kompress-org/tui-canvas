// src/textarea/secondary.rs
//! Secondary selection and cursor overlay styles for `TextArea` and
//! `TextAreaSyntax`.

use ratatui::style::{Color, Style};

use crate::canvas::selection::SelectionRange;

pub(crate) fn default_secondary_selection_style() -> Style {
    Style::default().fg(Color::White).bg(Color::Blue)
}

pub(crate) fn default_secondary_cursor_style() -> Style {
    Style::default().fg(Color::Black).bg(Color::Cyan)
}

/// The selections and cursors other than the primary one, painted as styled
/// cells (the primary keeps the terminal cursor).
pub(crate) struct SecondaryPaint {
    ranges: Vec<SelectionRange>,
    inclusive: bool,
    pub(crate) selection: Style,
    pub(crate) cursor: Style,
}

impl SecondaryPaint {
    pub(crate) fn new<D: crate::DataProvider>(
        core: &crate::editor::EditorCore<D>,
        selection: Style,
        cursor: Style,
    ) -> Self {
        let set = core.selections();
        let ranges = if set.len() > 1 {
            set.secondary().copied().collect()
        } else {
            Vec::new()
        };
        Self {
            ranges,
            inclusive: !core.ui_state.selection_half_open,
            selection,
            cursor,
        }
    }

    /// The secondary ranges touching `line`.
    pub(crate) fn line(&self, line: usize) -> LinePaint<'_> {
        LinePaint {
            paint: self,
            line,
            ranges: self
                .ranges
                .iter()
                .filter(|range| range.start().row <= line && line <= range.end().row)
                .collect(),
        }
    }
}

/// [`SecondaryPaint`] for one line.
pub(crate) struct LinePaint<'a> {
    paint: &'a SecondaryPaint,
    line: usize,
    ranges: Vec<&'a SelectionRange>,
}

impl LinePaint<'_> {
    pub(crate) fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// The style a secondary cursor or selection gives char `col`.
    pub(crate) fn style_at(&self, col: usize) -> Option<Style> {
        if self
            .ranges
            .iter()
            .any(|range| range.head.row == self.line && range.head.col == col)
        {
            return Some(self.paint.cursor);
        }
        self.ranges
            .iter()
            .any(|range| self.covers(range, col))
            .then_some(self.paint.selection)
    }

    fn covers(&self, range: &SelectionRange, col: usize) -> bool {
        if range.linewise {
            return true;
        }
        if !range.active {
            return false;
        }
        let at = (self.line, col);
        let start = range.start();
        let end = range.end();
        if at < (start.row, start.col) {
            return false;
        }
        if self.paint.inclusive {
            at <= (end.row, end.col)
        } else {
            at < (end.row, end.col)
        }
    }

    /// The style of the cell just past the line's last char (`len`): a
    /// secondary cursor there, or a selection running through the line break.
    pub(crate) fn style_past_end(&self, len: usize) -> Option<Style> {
        if self
            .ranges
            .iter()
            .any(|range| range.head.row == self.line && range.head.col >= len)
        {
            return Some(self.paint.cursor);
        }
        (len == 0 && self.ranges.iter().any(|range| self.covers(range, 0)))
            .then_some(self.paint.selection)
    }
}
