// src/form/render/active_line.rs
//! Rendering of the active field's line and cursor cell.
//! Canvas GUI rendering helpers.

use ratatui::{
    style::Style,
    text::{Line, Span},
};

use crate::canvas::modes::AppMode;
use crate::canvas::theme::CanvasTheme;
use crate::gui_utils::{
    clip_line_with_indicator_padded, compute_h_scroll_with_padding, display_width,
};
use unicode_width::UnicodeWidthChar;

use super::{CursorPlacement, single_line_cursor_placement};



pub(super) fn render_active_line_with_indicator<T: CanvasTheme>(
    typed_text: &str,
    completion: Option<&str>,
    width: u16,
    indicator: char,
    cursor_chars: usize,
    mode: AppMode,
    theme: &T,
) -> (Line<'static>, u16, u16, CursorPlacement) {
    if width == 0 {
        return (
            Line::from(""),
            0,
            0,
            single_line_cursor_placement(
                typed_text,
                completion,
                cursor_chars,
                width,
                0,
                0,
            ),
        );
    }

    // Cursor display column
    let mut cursor_cols: u16 = 0;
    for (i, ch) in typed_text.chars().enumerate() {
        if i >= cursor_chars {
            break;
        }
        cursor_cols = cursor_cols.saturating_add(UnicodeWidthChar::width(ch).unwrap_or(0) as u16);
    }

    let total_cols = display_width(typed_text);
    // Fitting text stays unscrolled. When it exactly fills the field, the
    // virtual end caret is painted on the final glyph instead of reserving an
    // extra blank cell. Scrolling starts only after content itself overflows.
    let (h_scroll, left_cols) = if total_cols > width {
        compute_h_scroll_with_padding(cursor_cols, total_cols, width)
    } else {
        (0, 0)
    };

    let placement = single_line_cursor_placement(
        typed_text,
        completion,
        cursor_chars,
        width,
        h_scroll,
        left_cols,
    );

    (
        clip_line_with_indicator_padded(
            active_line_with_cursor(
                typed_text,
                completion,
                placement.visual_char,
                mode,
                theme,
            ),
            width,
            indicator,
            h_scroll,
        ),
        h_scroll,
        left_cols,
        placement,
    )
}

pub(super) fn cursor_style_for_mode<T: CanvasTheme>(mode: AppMode, theme: &T) -> Style {
    match mode {
        AppMode::Ins => theme.cursor_insert(),
        AppMode::Sel => theme.cursor_select(),
        AppMode::Nor | AppMode::General | AppMode::Command => theme.cursor_normal(),
    }
}

pub(super) fn active_text_style<T: CanvasTheme>(theme: &T) -> Style {
    // Revert form-field background: change this back to
    // `theme.input().patch(theme.cursorline())`.
    theme.input_active()
}

pub(super) fn active_line_with_cursor<T: CanvasTheme>(
    typed_text: &str,
    completion: Option<&str>,
    cursor_chars: usize,
    mode: AppMode,
    theme: &T,
) -> Line<'static> {
    let char_count = typed_text.chars().count();
    let cursor_pos = cursor_chars.min(char_count);
    let before: String = typed_text.chars().take(cursor_pos).collect();
    let completion = completion.filter(|completion| !completion.is_empty());

    let mut spans = Vec::new();
    if !before.is_empty() {
        spans.push(Span::styled(before, active_text_style(theme)));
    }

    if cursor_pos < char_count {
        // Cursor sits on an existing character.
        let cursor_char = typed_text.chars().nth(cursor_pos).unwrap_or(' ');
        let after: String = typed_text.chars().skip(cursor_pos + 1).collect();
        spans.push(Span::styled(
            cursor_char.to_string(),
            cursor_style_for_mode(mode, theme),
        ));
        if !after.is_empty() {
            spans.push(Span::styled(after, active_text_style(theme)));
        }
        if let Some(completion) = completion {
            spans.push(Span::styled(
                completion.to_string(),
                theme.completion().patch(theme.cursorline()),
            ));
        }
    } else if let Some(completion) = completion {
        // Cursor is at the end of the typed text and an inline completion
        // follows. Render the completion starting at the cursor column (no
        // blank cursor cell in between) so the ghost text lines up with the
        // suggestions dropdown, which anchors at the field's text column. The
        // cursor block is painted onto the completion's first cell by the
        // caller's cell override.
        spans.push(Span::styled(
            completion.to_string(),
            theme.completion().patch(theme.cursorline()),
        ));
    } else {
        // Cursor is at the end with no completion: draw a blank cursor cell.
        spans.push(Span::styled(
            " ".to_string(),
            cursor_style_for_mode(mode, theme),
        ));
    }

    Line::from(spans)
}

pub(super) fn active_line_without_cursor<T: CanvasTheme>(
    typed_text: &str,
    completion: Option<&str>,
    theme: &T,
) -> Line<'static> {
    let mut spans = vec![Span::styled(typed_text.to_string(), active_text_style(theme))];
    if let Some(completion) = completion {
        if !completion.is_empty() {
            spans.push(Span::styled(
                completion.to_string(),
                theme.completion().patch(theme.cursorline()),
            ));
        }
    }

    Line::from(spans)
}
