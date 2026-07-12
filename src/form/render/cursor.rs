// src/form/render/cursor.rs
//! Cursor placement with scrolling applied.
//! Canvas GUI rendering helpers.

use ratatui::layout::Rect;

use unicode_width::UnicodeWidthChar;




/// Calculate cursor position (x clamp only; no Y offset with wrap in this version)
pub(super) fn cursor_position_scrolled(
    field_rect: Rect,
    text: &str,
    current_cursor_pos: usize,
    _has_display_override: bool,
    h_scroll: u16,
    left_offset: u16,
) -> (u16, u16) {
    let mut cols: u16 = 0;
    for (i, ch) in text.chars().enumerate() {
        if i >= current_cursor_pos {
            break;
        }
        cols = cols.saturating_add(UnicodeWidthChar::width(ch).unwrap_or(0) as u16);
    }

    let mut visible_x = cols.saturating_sub(h_scroll).saturating_add(left_offset);

    // Clamp only to the field's right edge. The right-hand scroll margin
    // (`RIGHT_PAD`, via `effective_right_pad`) is a *scrolling* concern and is
    // already accounted for by `compute_h_scroll_with_padding` when it decides
    // `h_scroll`. Subtracting it again here as a hard clamp double-counts the
    // margin: near the end of a field whose text fits without scrolling it pulls
    // the block cursor left of the glyph it belongs to, so the cursor no longer
    // sits on the same cell as the selection highlight / rendered character.
    let limit = field_rect.width.saturating_sub(1);
    if visible_x > limit {
        visible_x = limit;
    }

    let cursor_x = field_rect.x.saturating_add(visible_x);
    let cursor_y = field_rect.y;
    (cursor_x, cursor_y)
}

