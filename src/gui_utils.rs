#[cfg(feature = "gui")]
use ratatui::style::Style;

#[cfg(feature = "gui")]
use ratatui::text::{Line, Span};

#[cfg(feature = "gui")]
use unicode_width::UnicodeWidthChar;

#[cfg(feature = "gui")]
pub(crate) const RIGHT_PAD: u16 = 3;

#[cfg(feature = "gui")]
pub(crate) const END_RIGHT_PAD: u16 = 2;

#[cfg(feature = "gui")]
pub(crate) fn display_width(s: &str) -> u16 {
    s.chars()
        .map(|c| UnicodeWidthChar::width(c).unwrap_or(0) as u16)
        .sum()
}

#[cfg(feature = "gui")]
pub(crate) fn display_cols_up_to(s: &str, char_count: usize) -> u16 {
    let mut cols: u16 = 0;
    for (i, ch) in s.chars().enumerate() {
        if i >= char_count {
            break;
        }
        cols = cols.saturating_add(UnicodeWidthChar::width(ch).unwrap_or(0) as u16);
    }
    cols
}

#[cfg(feature = "gui")]
pub(crate) fn slice_by_display_cols(s: &str, start_cols: u16, max_cols: u16) -> String {
    if max_cols == 0 {
        return String::new();
    }

    let mut cols: u16 = 0;
    let mut out = String::new();
    let mut taken: u16 = 0;
    let mut started = false;

    for ch in s.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        let next = cols.saturating_add(w);

        if !started {
            if next <= start_cols {
                cols = next;
                continue;
            }
            started = true;
        }

        if taken.saturating_add(w) > max_cols {
            break;
        }

        out.push(ch);
        taken = taken.saturating_add(w);
        cols = next;
    }

    out
}

/// The number of right-hand scroll-ahead columns to reserve for the cursor.
///
/// `RIGHT_PAD` is a scroll margin: it keeps a few columns of text visible to the
/// right of the cursor as you move through a line. At end-of-line, keep a small
/// trailing margin so typing does not pin the cursor to the right border.
#[cfg(feature = "gui")]
pub(crate) fn effective_right_pad(cursor_cols: u16, total_cols: u16) -> u16 {
    let right_text_cols = total_cols.saturating_sub(cursor_cols);
    if right_text_cols == 0 {
        END_RIGHT_PAD
    } else {
        RIGHT_PAD.min(right_text_cols)
    }
}

#[cfg(feature = "gui")]
pub(crate) fn compute_h_scroll_with_padding(
    cursor_cols: u16,
    total_cols: u16,
    width: u16,
) -> (u16, u16) {
    if width == 0 {
        return (0, 0);
    }

    let right_pad = effective_right_pad(cursor_cols, total_cols);
    let mut h = 0u16;
    for _ in 0..2 {
        let left_cols = if h > 0 { 1 } else { 0 };
        let right_indicator_cols = if cursor_cols < total_cols { 1 } else { 0 };
        let max_x_visible = width.saturating_sub(1 + right_pad + left_cols + right_indicator_cols);
        let needed = cursor_cols.saturating_sub(max_x_visible);
        if needed <= h {
            return (h, left_cols);
        }
        h = needed;
    }
    let left_cols = if h > 0 { 1 } else { 0 };
    (h, left_cols)
}

/// Hard-wrap a styled line into visual rows of at most `width` display
/// columns, preserving span styles. A wide character that would straddle a
/// row boundary moves entirely to the next row. Placement matches
/// [`wrapped_cursor_position`] exactly, so cursor coordinates computed there
/// always land on the glyph this function put in that cell.
#[cfg(feature = "field-wrap")]
pub(crate) fn wrap_line_by_display_cols(line: Line<'_>, width: u16) -> Vec<Line<'static>> {
    if width == 0 {
        return vec![Line::from("")];
    }

    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut col: u16 = 0;

    for span in &line.spans {
        let mut chunk = String::new();
        for ch in span.content.chars() {
            let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
            if col + w > width && col > 0 {
                if !chunk.is_empty() {
                    rows.last_mut()
                        .unwrap()
                        .push(Span::styled(std::mem::take(&mut chunk), span.style));
                }
                rows.push(Vec::new());
                col = 0;
            }
            chunk.push(ch);
            col = col.saturating_add(w);
        }
        if !chunk.is_empty() {
            rows.last_mut().unwrap().push(Span::styled(chunk, span.style));
        }
    }

    rows.into_iter().map(Line::from).collect()
}

/// Number of visual rows `text` occupies when hard-wrapped to `width` columns.
#[cfg(feature = "field-wrap")]
pub(crate) fn wrapped_row_count(text: &str, width: u16) -> u16 {
    if width == 0 {
        return 1;
    }
    let mut row: u16 = 0;
    let mut col: u16 = 0;
    for ch in text.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if col + w > width && col > 0 {
            row += 1;
            col = 0;
        }
        col = col.saturating_add(w);
    }
    row + 1
}

/// (row, col) of the cursor cell when `text` is hard-wrapped to `width`
/// columns. `cursor_chars` past the end addresses the blank cursor cell one
/// column after the last character. Uses the same placement rule as
/// [`wrap_line_by_display_cols`].
#[cfg(feature = "field-wrap")]
pub(crate) fn wrapped_cursor_position(text: &str, cursor_chars: usize, width: u16) -> (u16, u16) {
    if width == 0 {
        return (0, 0);
    }

    let mut row: u16 = 0;
    let mut col: u16 = 0;
    for (i, ch) in text.chars().enumerate() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if i == cursor_chars {
            if col + w.max(1) > width && col > 0 {
                return (row + 1, 0);
            }
            return (row, col);
        }
        if col + w > width && col > 0 {
            row += 1;
            col = 0;
        }
        col = col.saturating_add(w);
    }

    // Past the end: the blank cursor cell is one column wide.
    if col + 1 > width && col > 0 {
        (row + 1, 0)
    } else {
        (row, col)
    }
}

#[cfg(feature = "gui")]
#[allow(dead_code)]
pub(crate) fn clip_window_with_indicator_padded(
    text: &str,
    view_width: u16,
    indicator: char,
    start_cols: u16,
) -> Line<'static> {
    if view_width == 0 {
        return Line::from("");
    }

    let total = display_width(text);
    let show_left = start_cols > 0;
    let left_cols: u16 = if show_left { 1 } else { 0 };
    let remaining = total.saturating_sub(start_cols);
    let cap_without_right = view_width.saturating_sub(left_cols);
    let show_right = remaining > cap_without_right;
    let cap_with_right = view_width.saturating_sub(left_cols + 1);
    let max_visible = if show_right {
        cap_with_right
    } else {
        cap_without_right
    };

    let visible = slice_by_display_cols(text, start_cols, max_visible);

    let mut spans: Vec<Span> = Vec::new();
    if show_left {
        spans.push(Span::raw(indicator.to_string()));
    }

    spans.push(Span::raw(visible.clone()));

    if show_right {
        let used_cols = left_cols + display_width(&visible);
        let right_pos = view_width.saturating_sub(1);
        let filler = right_pos.saturating_sub(used_cols);
        if filler > 0 {
            spans.push(Span::raw(" ".repeat(filler as usize)));
        }
        spans.push(Span::raw(indicator.to_string()));
    }

    Line::from(spans)
}

/// Same as [`clip_window_with_indicator_padded`] but preserves span styles
/// from the input [`Line`] so that selection highlighting is not lost during
/// horizontal scrolling.
#[cfg(feature = "gui")]
pub(crate) fn clip_line_with_indicator_padded(
    line: Line<'_>,
    view_width: u16,
    indicator: char,
    start_cols: u16,
) -> Line<'static> {
    if view_width == 0 {
        return Line::from("");
    }

    let total = display_width_of_line(&line);
    let show_left = start_cols > 0;
    let left_cols: u16 = if show_left { 1 } else { 0 };
    let remaining = total.saturating_sub(start_cols);
    let cap_without_right = view_width.saturating_sub(left_cols);
    let show_right = remaining > cap_without_right;
    let right_cols: u16 = if show_right { 1 } else { 0 };
    let visible_cols = view_width.saturating_sub(left_cols + right_cols);

    let clipped_spans = extract_line_display_cols(&line, start_cols, visible_cols);

    let mut spans: Vec<Span<'static>> = Vec::with_capacity(clipped_spans.len() + 2);
    if show_left {
        spans.push(Span::raw(indicator.to_string()));
    }
    spans.extend(clipped_spans);
    if show_right {
        spans.push(Span::raw(indicator.to_string()));
    }
    Line::from(spans)
}

/// Sum of [`display_width`] across all spans.
#[cfg(feature = "gui")]
fn display_width_of_line(line: &Line) -> u16 {
    line.spans
        .iter()
        .map(|span| display_width(&span.content))
        .sum()
}

/// Extract `max_cols` display columns of styled content from `line`,
/// skipping the first `skip_cols` display columns.
///
/// Preserves span styles. If the extraction window falls in the middle of
/// a span, that span is split so styles remain correct.
#[cfg(feature = "gui")]
fn extract_line_display_cols(line: &Line, mut skip_cols: u16, max_cols: u16) -> Vec<Span<'static>> {
    if max_cols == 0 {
        return vec![];
    }

    let mut result: Vec<Span<'static>> = Vec::new();
    let mut taken: u16 = 0;

    for span in &line.spans {
        if taken >= max_cols {
            break;
        }

        let mut span_out = String::new();
        for ch in span.content.chars() {
            let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
            if skip_cols > 0 {
                skip_cols = skip_cols.saturating_sub(w);
                continue;
            }
            if taken + w > max_cols {
                taken = max_cols;
                break;
            }
            span_out.push(ch);
            taken += w;
        }

        if !span_out.is_empty() {
            result.push(Span::styled(span_out, span.style));
        }
    }

    result
}

#[cfg(all(test, feature = "gui"))]
mod tests {
    use super::{
        clip_inline_completion_with_indicator_padded, clip_window_with_indicator_padded,
        compute_h_scroll_with_padding,
    };
    use ratatui::style::Style;

    fn rendered(line: ratatui::text::Line<'_>) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    }

    #[test]
    fn horizontal_scroll_does_not_show_right_indicator_at_end() {
        let (start_cols, _) = compute_h_scroll_with_padding(11, 11, 10);
        let line = clip_window_with_indicator_padded("abcdefghijk", 10, '$', start_cols);

        assert_eq!(start_cols, 5);
        assert_eq!(rendered(line), "$fghijk");
    }

    #[test]
    fn horizontal_scroll_keeps_cursor_before_right_indicator() {
        let (start_cols, _) = compute_h_scroll_with_padding(8, 20, 10);
        let line = clip_window_with_indicator_padded("abcdefghijklmnopqrst", 10, '$', start_cols);

        assert_eq!(rendered(line), "$efghijkl$");
    }

    #[test]
    fn exact_fit_does_not_show_right_indicator() {
        let line = clip_window_with_indicator_padded("abcdefghij", 10, '$', 0);

        assert_eq!(rendered(line), "abcdefghij");
    }

    #[test]
    fn exact_fit_after_left_scroll_does_not_show_right_indicator() {
        let line = clip_window_with_indicator_padded("abcdefghijk", 10, '$', 2);

        assert_eq!(rendered(line), "$cdefghijk");
    }

    #[test]
    fn exact_fit_inline_completion_does_not_show_right_indicator() {
        let line = clip_inline_completion_with_indicator_padded(
            "abcdefghij",
            None,
            10,
            '$',
            0,
            Style::default(),
            Style::default(),
        );

        assert_eq!(rendered(line), "abcdefghij");
    }
}

#[cfg(feature = "gui")]
pub(crate) fn clip_inline_completion_with_indicator_padded(
    typed_text: &str,
    completion: Option<&str>,
    view_width: u16,
    indicator: char,
    start_cols: u16,
    typed_style: Style,
    completion_style: Style,
) -> Line<'static> {
    if view_width == 0 {
        return Line::from("");
    }

    let total = display_width(typed_text);
    let show_left = start_cols > 0;
    let left_cols: u16 = if show_left { 1 } else { 0 };
    let remaining = total.saturating_sub(start_cols);
    let cap_without_right = view_width.saturating_sub(left_cols);
    let show_right = remaining > cap_without_right;
    let right_cols: u16 = if show_right { 1 } else { 0 };
    let visible_cols = view_width.saturating_sub(left_cols + right_cols);

    let visible_typed = slice_by_display_cols(typed_text, start_cols, visible_cols);
    let used_typed_cols = display_width(&visible_typed);
    let remaining_cols = visible_cols.saturating_sub(used_typed_cols);

    let mut visible_completion = String::new();
    if let Some(comp) = completion {
        if !comp.is_empty() && remaining_cols > 0 {
            visible_completion = slice_by_display_cols(comp, 0, remaining_cols);
        }
    }

    let mut spans: Vec<Span> = Vec::with_capacity(4);
    if show_left {
        spans.push(Span::raw(indicator.to_string()));
    }

    if !visible_typed.is_empty() {
        spans.push(Span::styled(visible_typed, typed_style));
    }

    if !visible_completion.is_empty() {
        spans.push(Span::styled(visible_completion, completion_style));
    }

    if show_right {
        spans.push(Span::raw(indicator.to_string()));
    }

    Line::from(spans)
}
