// src/form/render/highlight.rs
//! Selection highlighting applied over rendered lines.
//! Canvas GUI rendering helpers.

use ratatui::text::{Line, Span};

use crate::canvas::modes::HighlightState;
use crate::canvas::theme::CanvasTheme;

use std::cmp::{max, min};

/// Apply highlighting based on highlight state
pub(super) fn apply_highlighting<'a, T: CanvasTheme>(
    text: &'a str,
    field_index: usize,
    current_field_idx: &usize,
    current_cursor_pos: usize,
    highlight_state: &HighlightState,
    selectable_positions: Option<&[bool]>,
    theme: &T,
    half_open: bool,
) -> Line<'a> {
    let text_len = text.chars().count();

    match highlight_state {
        HighlightState::Off => Line::from(Span::styled(text, theme.input())),
        HighlightState::Characterwise { anchor } => apply_characterwise_highlighting(
            text,
            text_len,
            field_index,
            current_field_idx,
            current_cursor_pos,
            anchor,
            selectable_positions,
            theme,
            half_open,
        ),
        HighlightState::Linewise { anchor_line } => apply_linewise_highlighting(
            text,
            field_index,
            current_field_idx,
            anchor_line,
            selectable_positions,
            theme,
        ),
    }
}

/// Apply characterwise highlighting.
pub(super) fn apply_characterwise_highlighting<'a, T: CanvasTheme>(
    text: &'a str,
    text_len: usize,
    field_index: usize,
    current_field_idx: &usize,
    current_cursor_pos: usize,
    anchor: &(usize, usize),
    selectable_positions: Option<&[bool]>,
    theme: &T,
    half_open: bool,
) -> Line<'a> {
    let cursor = (*current_field_idx, current_cursor_pos);
    let start = (*anchor).min(cursor);
    let end = (*anchor).max(cursor);
    let empty = half_open && (start == end || (field_index == end.0 && end.1 == 0));
    if empty || field_index < start.0 || field_index > end.0 {
        return Line::from(Span::styled(text, theme.input()));
    }

    let from = if field_index == start.0 {
        start.1.min(text_len)
    } else {
        0
    };
    let to = if field_index == end.0 {
        end.1.saturating_sub(usize::from(half_open)).min(text_len)
    } else {
        text_len.saturating_sub(1)
    };
    styled_selection_line(
        text,
        Some((from, to)),
        selectable_positions,
        theme.input(),
        theme.selection(),
    )
}

/// Apply linewise highlighting.
pub(super) fn apply_linewise_highlighting<'a, T: CanvasTheme>(
    text: &'a str,
    field_index: usize,
    current_field_idx: &usize,
    anchor_line: &usize,
    selectable_positions: Option<&[bool]>,
    theme: &T,
) -> Line<'a> {
    let start_field = min(*anchor_line, *current_field_idx);
    let end_field = max(*anchor_line, *current_field_idx);

    let highlight_style = theme.selection();

    let normal_style = theme.input();

    if field_index >= start_field && field_index <= end_field {
        styled_selection_line(
            text,
            Some((0, text.chars().count().saturating_sub(1))),
            selectable_positions,
            normal_style,
            highlight_style,
        )
    } else {
        Line::from(Span::styled(text, normal_style))
    }
}

fn styled_selection_line<'a>(
    text: &'a str,
    selected: Option<(usize, usize)>,
    selectable_positions: Option<&[bool]>,
    normal_style: ratatui::style::Style,
    highlight_style: ratatui::style::Style,
) -> Line<'a> {
    let spans = text
        .chars()
        .enumerate()
        .map(|(index, ch)| {
            let in_selection = selected.is_some_and(|(start, end)| index >= start && index <= end);
            let selectable = selectable_positions
                .and_then(|positions| positions.get(index))
                .copied()
                .unwrap_or(true);
            Span::styled(
                ch.to_string(),
                if in_selection && selectable {
                    highlight_style
                } else {
                    normal_style
                },
            )
        })
        .collect::<Vec<_>>();
    Line::from(spans)
}

/// The secondary selections and cursors of one rendered field, in display
/// char positions (after display masks).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FieldSecondaryPaint {
    /// Half-open display char spans covered by a secondary selection.
    pub(crate) selected: Vec<(usize, usize)>,
    /// Display char positions of secondary cursors.
    pub(crate) cursors: Vec<usize>,
}

impl FieldSecondaryPaint {
    pub(crate) fn is_empty(&self) -> bool {
        self.selected.is_empty() && self.cursors.is_empty()
    }
}

/// Collect every secondary selection/cursor per visible field.
pub(crate) fn secondary_paint_for_fields<D: crate::DataProvider>(
    editor: &crate::editor::EditorCore<D>,
    visible_fields: &[usize],
) -> Vec<FieldSecondaryPaint> {
    let mut out = vec![FieldSecondaryPaint::default(); visible_fields.len()];
    let set = editor.selections();
    if set.len() <= 1 {
        return out;
    }
    let inclusive = !editor.ui_state().selection_half_open;
    let provider = editor.data_provider();
    for range in set.secondary() {
        let start = range.start();
        let end = range.end();
        for row in start.row..=end.row.min(provider.field_count().saturating_sub(1)) {
            let Some(visible) = visible_fields.iter().position(|field| *field == row) else {
                continue;
            };
            let len = provider.field_value(row).chars().count();
            if range.linewise || range.active {
                let from = if range.linewise || row != start.row {
                    0
                } else {
                    start.col
                };
                let to = if range.linewise || row != end.row {
                    len
                } else if inclusive {
                    (end.col + 1).min(len)
                } else {
                    end.col.min(len)
                };
                if to > from {
                    let from = editor.display_position_for_field(row, from);
                    let to = editor.display_position_for_field(row, to - 1) + 1;
                    out[visible].selected.push((from, to));
                }
            }
            if range.head.row == row {
                out[visible]
                    .cursors
                    .push(editor.display_position_for_field(row, range.head.col.min(len)));
            }
        }
    }
    out
}

/// How a field's display chars map onto its input rect.
#[derive(Debug, Clone, Copy)]
pub(super) enum FieldCellLayout {
    /// One row, scrolled by `h_scroll` columns and shifted by `left_offset`.
    Line {
        h_scroll: u16,
        left_offset: u16,
        indicator: bool,
    },
    /// Hard-wrapped onto rows of the rect's width.
    #[cfg(feature = "field-wrap")]
    Wrapped,
}

/// Paint the secondary selections and cursors of one field over its
/// rendered input rect.
pub(super) fn paint_secondary_cells<T: CanvasTheme>(
    buf: &mut ratatui::buffer::Buffer,
    rect: ratatui::layout::Rect,
    text: &str,
    paint: &FieldSecondaryPaint,
    selectable_positions: Option<&[bool]>,
    layout: FieldCellLayout,
    theme: &T,
) {
    if paint.is_empty() || rect.width == 0 || rect.height == 0 {
        return;
    }
    let len = text.chars().count();
    let positions = match layout {
        FieldCellLayout::Line {
            h_scroll,
            left_offset,
            indicator,
        } => crate::gui_utils::clipped_char_positions(
            text,
            rect.width,
            h_scroll,
            left_offset,
            indicator,
        ),
        #[cfg(feature = "field-wrap")]
        FieldCellLayout::Wrapped => Vec::new(),
    };
    let cell = |index: usize| -> Option<(u16, u16)> {
        let (row, col) = match layout {
            FieldCellLayout::Line { .. } => (0, positions[index.min(len)]?),
            #[cfg(feature = "field-wrap")]
            FieldCellLayout::Wrapped => {
                crate::gui_utils::wrapped_cursor_position(text, index, rect.width)
            }
        };
        (col < rect.width && row < rect.height).then(|| (rect.x + col, rect.y + row))
    };
    let selection = theme.secondary_selection();
    for &(from, to) in &paint.selected {
        for index in from..to.min(len) {
            let selectable = selectable_positions
                .and_then(|positions| positions.get(index))
                .copied()
                .unwrap_or(true);
            if !selectable {
                continue;
            }
            if let Some(pos) = cell(index)
                && let Some(cell) = buf.cell_mut(pos)
            {
                cell.set_style(selection);
            }
        }
    }
    let cursor = theme.secondary_cursor();
    for &index in &paint.cursors {
        if let Some(pos) = cell(index)
            && let Some(cell) = buf.cell_mut(pos)
        {
            if index >= len {
                cell.set_symbol(" ");
            }
            cell.set_style(cursor);
        }
    }
}
