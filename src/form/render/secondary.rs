// src/form/render/secondary.rs
//! Secondary selection and cursor cell overlays for rendered form fields.

use crate::canvas::theme::CanvasTheme;
use ratatui::{buffer::Buffer, layout::Rect, style::Style};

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
pub(crate) enum FieldCellLayout {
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
    buf: &mut Buffer,
    rect: Rect,
    text: &str,
    paint: &FieldSecondaryPaint,
    selectable_positions: Option<&[bool]>,
    layout: FieldCellLayout,
    theme: &T,
) {
    paint.paint_cells(
        buf,
        (rect, layout),
        text,
        selectable_positions,
        theme.secondary_selection(),
        theme.secondary_cursor(),
    );
}

impl FieldSecondaryPaint {
    #[cfg(feature = "textinput")]
    pub(crate) fn text_input_layout(h_scroll: u16, wrap: bool) -> FieldCellLayout {
        #[cfg(feature = "field-wrap")]
        if wrap {
            return FieldCellLayout::Wrapped;
        }
        #[cfg(not(feature = "field-wrap"))]
        let _ = wrap;
        FieldCellLayout::Line {
            h_scroll,
            left_offset: u16::from(h_scroll > 0),
            indicator: true,
        }
    }

    pub(crate) fn paint_cells(
        &self,
        buf: &mut Buffer,
        (rect, layout): (Rect, FieldCellLayout),
        text: &str,
        selectable_positions: Option<&[bool]>,
        selection_style: Style,
        cursor_style: Style,
    ) {
        if self.is_empty() || rect.width == 0 || rect.height == 0 {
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
        for &(from, to) in &self.selected {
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
                    cell.set_style(selection_style);
                }
            }
        }
        for &index in &self.cursors {
            if let Some(pos) = cell(index)
                && let Some(cell) = buf.cell_mut(pos)
            {
                if index >= len {
                    cell.set_symbol(" ");
                }
                cell.set_style(cursor_style);
            }
        }
    }
}
