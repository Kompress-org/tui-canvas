// src/gui_utils.rs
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
        .fold(0, u16::saturating_add)
}

/// Map visible characters (and the trailing cursor cell) after indicator clipping.
#[cfg(feature = "gui")]
pub(crate) fn clipped_char_positions(
    text: &str,
    width: u16,
    scroll: u16,
    left: u16,
    indicator: bool,
) -> Vec<Option<u16>> {
    let scroll = display_scroll_boundary(text.chars(), scroll);
    let available = width.saturating_sub(left);
    let right = indicator && display_width(text).saturating_sub(scroll) > available;
    let end = width.saturating_sub(u16::from(right));
    let mut col = left;
    let mut remaining_scroll = scroll;
    let mut exhausted = false;
    let mut positions = Vec::new();
    for ch in text.chars() {
        let advance = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if remaining_scroll > 0 && advance <= remaining_scroll {
            remaining_scroll -= advance;
            positions.push(None);
            continue;
        }
        remaining_scroll = 0;
        exhausted |= col >= end || advance > end - col;
        positions.push((!exhausted).then_some(col));
        col = col.saturating_add(advance);
    }
    positions.push((!right && !exhausted && remaining_scroll == 0 && col < end).then_some(col));
    positions
}

#[cfg(feature = "gui")]
pub(crate) fn display_scroll_boundary(chars: impl Iterator<Item = char>, scroll: u16) -> u16 {
    if scroll == 0 {
        return 0;
    }
    let mut boundary = 0u16;
    for ch in chars {
        let next = boundary.saturating_add(UnicodeWidthChar::width(ch).unwrap_or(0) as u16);
        if next > scroll {
            break;
        }
        boundary = next;
    }
    boundary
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

/// Marker drawn at the start of every wrapped continuation row of an
/// expanded form field.
#[cfg(feature = "field-wrap")]
pub(crate) const WRAP_CONTINUATION_PREFIX: &str = "↪ ";

/// Continuation-marker width for a wrapped form field. A field narrower than
/// the marker drops it rather than wrapping rows with no room left for content.
#[cfg(feature = "field-wrap")]
fn marker_prefix_cols(width: u16) -> u16 {
    let marker_cols = display_width(WRAP_CONTINUATION_PREFIX);
    if width > marker_cols { marker_cols } else { 0 }
}

#[cfg(feature = "field-wrap")]
pub(crate) fn wrapped_content_col(row: u16, col: u16, width: u16) -> u16 {
    if row == 0 {
        col
    } else {
        col.saturating_sub(marker_prefix_cols(width))
    }
}

#[cfg(feature = "field-wrap")]
pub(crate) fn wrapped_visual_col(row: u16, content_col: u16, width: u16) -> u16 {
    if row == 0 {
        content_col
    } else {
        marker_prefix_cols(width).saturating_add(content_col)
    }
}

/// The single placement rule for hard-wrapping text to `width` display
/// columns: rows after the first start at `prefix_cols` (behind whatever
/// continuation prefix the surface draws), and a character that would cross
/// the right edge moves entirely to the next row. Both the form's field-wrap
/// (marker-prefixed) and the textarea's soft wrap (indent-prefixed) walk
/// cells through this struct, so splitting, row counting and cursor mapping
/// can never disagree on where a glyph lands.
#[cfg(any(feature = "field-wrap", feature = "textarea"))]
pub(crate) struct WrapWalker {
    width: u16,
    prefix_cols: u16,
    row: u16,
    col: u16,
}

#[cfg(any(feature = "field-wrap", feature = "textarea"))]
impl WrapWalker {
    pub(crate) fn new(width: u16, prefix_cols: u16) -> Self {
        Self {
            width,
            prefix_cols,
            row: 0,
            col: 0,
        }
    }

    /// Place the next cell of `w` display columns; returns its (row, col).
    fn place(&mut self, w: u16) -> (u16, u16) {
        if self.col.saturating_add(w) > self.width && self.col > 0 {
            self.row = self.row.saturating_add(1);
            self.col = self.prefix_cols;
        }
        let pos = (self.row, self.col);
        self.col = self.col.saturating_add(w);
        pos
    }
}

/// Hard-wrap a styled line into visual rows of at most `width` display
/// columns, preserving span styles. Continuation rows are prefixed with
/// [`WRAP_CONTINUATION_PREFIX`] styled as `prefix_style`.
#[cfg(feature = "field-wrap")]
pub(crate) fn wrap_line_by_display_cols(
    line: Line<'_>,
    width: u16,
    prefix_style: Style,
) -> Vec<Line<'static>> {
    if width == 0 {
        return vec![Line::from("")];
    }

    let mut walker = WrapWalker::new(width, marker_prefix_cols(width));
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];

    for span in &line.spans {
        let mut chunk = String::new();
        for ch in span.content.chars() {
            let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
            let (row, _) = walker.place(w);
            if row as usize >= rows.len() {
                if !chunk.is_empty() {
                    rows.last_mut()
                        .unwrap()
                        .push(Span::styled(std::mem::take(&mut chunk), span.style));
                }
                let mut new_row = Vec::new();
                if walker.prefix_cols > 0 {
                    new_row.push(Span::styled(WRAP_CONTINUATION_PREFIX, prefix_style));
                }
                rows.push(new_row);
            }
            chunk.push(ch);
        }
        if !chunk.is_empty() {
            rows.last_mut()
                .unwrap()
                .push(Span::styled(chunk, span.style));
        }
    }

    rows.into_iter().map(Line::from).collect()
}

/// Number of visual rows `text` occupies when hard-wrapped to `width`
/// columns with continuation rows starting at `prefix_cols`.
#[cfg(any(feature = "field-wrap", feature = "textarea"))]
pub(crate) fn wrapped_row_count_with_prefix(text: &str, width: u16, prefix_cols: u16) -> u16 {
    if width == 0 {
        return 1;
    }
    let mut walker = WrapWalker::new(width, prefix_cols);
    for ch in text.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        walker.place(w);
    }
    walker.row + 1
}

/// [`wrapped_row_count_with_prefix`] for a marker-prefixed form field.
#[cfg(feature = "field-wrap")]
pub(crate) fn wrapped_row_count(text: &str, width: u16) -> u16 {
    wrapped_row_count_with_prefix(text, width, marker_prefix_cols(width))
}

/// Char ranges `(start, end)` of each wrapped visual row of `text`, under the
/// shared [`WrapWalker`] placement rule. Always returns at least one range;
/// the last range's `end` is the text's char count.
#[cfg(any(feature = "field-wrap", feature = "textarea"))]
pub(crate) fn wrap_segment_ranges_with_prefix(
    text: &str,
    width: u16,
    prefix_cols: u16,
) -> Vec<(usize, usize)> {
    if width == 0 {
        return vec![(0, 0)];
    }

    let mut walker = WrapWalker::new(width, prefix_cols);
    let mut ranges = Vec::new();
    let mut segment_start = 0;
    let mut char_len = 0;
    let mut prev_row = 0u16;

    for (i, ch) in text.chars().enumerate() {
        char_len = i + 1;
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        let (row, _) = walker.place(w);
        if row != prev_row {
            ranges.push((segment_start, i));
            segment_start = i;
            prev_row = row;
        }
    }

    ranges.push((segment_start, char_len));
    ranges
}

/// Char index of the cell on wrapped visual row `target_row` closest to (but
/// not past) display column `target_col`, under the same placement rule as
/// [`wrap_line_by_display_cols`]. Falls back to the row's first character when
/// `target_col` lands before the row's content, and to the end of the text
/// when the row holds no characters (the blank cursor row).
#[cfg(feature = "field-wrap")]
pub(crate) fn char_index_at_wrapped_rowcol(
    text: &str,
    target_row: u16,
    target_col: u16,
    width: u16,
) -> usize {
    if width == 0 {
        return 0;
    }

    let mut walker = WrapWalker::new(width, marker_prefix_cols(width));
    let mut result: Option<usize> = None;
    for (i, ch) in text.chars().enumerate() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        let (row, col) = walker.place(w);
        if row > target_row {
            break;
        }
        if row == target_row && (result.is_none() || col <= target_col) {
            result = Some(i);
        }
    }
    result.unwrap_or_else(|| text.chars().count())
}

/// (row, col) of the cursor cell when `text` is hard-wrapped to `width`
/// columns with continuation rows starting at `prefix_cols`. `cursor_chars`
/// past the end addresses the blank cursor cell one column after the last
/// character.
#[cfg(any(feature = "field-wrap", feature = "textarea"))]
pub(crate) fn wrapped_cursor_position_with_prefix(
    text: &str,
    cursor_chars: usize,
    width: u16,
    prefix_cols: u16,
) -> (u16, u16) {
    if width == 0 {
        return (0, 0);
    }

    let mut walker = WrapWalker::new(width, prefix_cols);
    for (i, ch) in text.chars().enumerate() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if i == cursor_chars {
            return walker.place(w.max(1));
        }
        walker.place(w);
    }

    // Past the end: the blank cursor cell is one column wide.
    walker.place(1)
}

/// [`wrapped_cursor_position_with_prefix`] for a marker-prefixed form field.
#[cfg(feature = "field-wrap")]
pub(crate) fn wrapped_cursor_position(text: &str, cursor_chars: usize, width: u16) -> (u16, u16) {
    wrapped_cursor_position_with_prefix(text, cursor_chars, width, marker_prefix_cols(width))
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
    let start_cols = display_scroll_boundary(text.chars(), start_cols);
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
    let start_cols = display_scroll_boundary(
        line.spans.iter().flat_map(|span| span.content.chars()),
        start_cols,
    );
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
        .fold(0, u16::saturating_add)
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
            if skip_cols > 0 && w <= skip_cols {
                skip_cols -= w;
                continue;
            }
            skip_cols = 0;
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

/// Draw the inline selection prompt (`select:`, `split:`, …) on the last row
/// of `area`, with a cursor cell after the typed pattern.
#[cfg(all(feature = "gui", feature = "keybindings"))]
fn prompt_window(text: &str, width: u16) -> (usize, u16) {
    let mut start = text.len();
    let mut visible = 0;
    let capacity = width.saturating_sub(1);
    for (index, ch) in text.char_indices().rev() {
        let advance = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if advance > capacity - visible {
            break;
        }
        start = index;
        visible += advance;
    }
    (start, visible)
}

#[cfg(all(
    feature = "gui",
    feature = "keybindings",
    any(feature = "textarea", feature = "textinput")
))]
pub(crate) fn prompt_cursor_position(
    prompt: &crate::editor::PendingPrompt,
    area: ratatui::layout::Rect,
) -> (u16, u16) {
    let text = format!("{} {}", prompt.kind.label(), prompt.input);
    let (_, width) = prompt_window(&text, area.width);
    (
        area.x.saturating_add(width),
        area.y.saturating_add(area.height.saturating_sub(1)),
    )
}

/// Draw the prompt and its caret over the last visible row.
#[cfg(all(feature = "gui", feature = "keybindings"))]
pub(crate) fn render_prompt(
    prompt: &crate::editor::PendingPrompt,
    area: ratatui::layout::Rect,
    buf: &mut ratatui::buffer::Buffer,
    cursor_style: Style,
) {
    use ratatui::{
        layout::Rect,
        style::Modifier,
        widgets::{Paragraph, Widget},
    };

    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    let y = area.bottom() - 1;
    let text = format!("{} {}", prompt.kind.label(), prompt.input);
    let (start, width) = prompt_window(&text, area.width);
    let row = Rect::new(area.x, y, area.width, 1);
    for x in area.x..area.right() {
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.reset();
        }
    }
    let line = if start == 0 {
        Line::from(vec![
            Span::styled(
                prompt.kind.label(),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(" {}", prompt.input)),
        ])
    } else {
        Line::raw(&text[start..])
    };
    Paragraph::new(line).render(row, buf);
    if let Some(cell) = buf.cell_mut((area.x + width, y)) {
        cell.set_style(cursor_style);
    }
}
