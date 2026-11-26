// src/form/render/cursor.rs
//! Cursor placement shared by single-line and wrapped field rendering.
//! Canvas GUI rendering helpers.

use crate::gui_utils::display_width;
use unicode_width::UnicodeWidthChar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CursorPlacement {
    pub(super) row: u16,
    pub(super) column: u16,
    pub(super) visual_char: usize,
    pub(super) uses_blank_cell: bool,
}

pub(super) fn single_line_cursor_placement(
    text: &str,
    completion: Option<&str>,
    cursor_chars: usize,
    width: u16,
    h_scroll: u16,
    left_offset: u16,
) -> CursorPlacement {
    let char_count = text.chars().count();
    let cursor_is_at_end = cursor_chars >= char_count;
    let has_completion = completion.is_some_and(|completion| !completion.is_empty());
    let mut cols: u16 = 0;
    for (i, ch) in text.chars().enumerate() {
        if i >= cursor_chars {
            break;
        }
        cols = cols.saturating_add(UnicodeWidthChar::width(ch).unwrap_or(0) as u16);
    }

    let cursor_is_at_full_end = cursor_is_at_end
        && !has_completion
        && char_count > 0
        && h_scroll == 0
        && display_width(text) == width;
    let visual_char = if cursor_is_at_full_end {
        char_count - 1
    } else {
        cursor_chars
    };
    let mut visible_x = if cursor_is_at_full_end {
        let last_width = text
            .chars()
            .last()
            .and_then(UnicodeWidthChar::width)
            .unwrap_or(1)
            .max(1) as u16;
        width.saturating_sub(last_width)
    } else {
        cols.saturating_sub(crate::gui_utils::display_scroll_boundary(
            text.chars(),
            h_scroll,
        ))
        .saturating_add(left_offset)
    };

    // Clamp only to the field's right edge. The right-hand scroll margin
    // (`RIGHT_PAD`, via `effective_right_pad`) is a *scrolling* concern and is
    // already accounted for by `compute_h_scroll_with_padding` when it decides
    // `h_scroll`. Subtracting it again here as a hard clamp double-counts the
    // margin: near the end of a field whose text fits without scrolling it pulls
    // the block cursor left of the glyph it belongs to, so the cursor no longer
    // sits on the same cell as the selection highlight / rendered character.
    let limit = width.saturating_sub(1);
    if visible_x > limit {
        visible_x = limit;
    }

    CursorPlacement {
        row: 0,
        column: visible_x,
        visual_char,
        uses_blank_cell: cursor_is_at_end && !has_completion && !cursor_is_at_full_end,
    }
}

#[cfg(feature = "field-wrap")]
pub(super) fn wrapped_cursor_placement(
    text: &str,
    completion: Option<&str>,
    cursor_chars: usize,
    width: u16,
) -> CursorPlacement {
    let char_count = text.chars().count();
    let cursor_is_at_end = cursor_chars >= char_count;
    let has_completion = completion.is_some_and(|completion| !completion.is_empty());
    let (cursor_row, cursor_col) =
        crate::gui_utils::wrapped_cursor_position(text, cursor_chars, width);
    let content_rows = crate::gui_utils::wrapped_row_count(text, width);
    let cursor_is_past_content =
        cursor_is_at_end && !has_completion && char_count > 0 && cursor_row >= content_rows;

    if cursor_is_past_content {
        let visual_char = char_count - 1;
        let (row, column) = crate::gui_utils::wrapped_cursor_position(text, visual_char, width);
        CursorPlacement {
            row,
            column,
            visual_char,
            uses_blank_cell: false,
        }
    } else {
        CursorPlacement {
            row: cursor_row,
            column: cursor_col,
            visual_char: cursor_chars,
            uses_blank_cell: cursor_is_at_end && !has_completion,
        }
    }
}
