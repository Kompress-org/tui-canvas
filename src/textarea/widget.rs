// src/textarea/widget.rs
#[cfg(feature = "gui")]
use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, StatefulWidget, Widget},
};

#[cfg(feature = "gui")]
use crate::canvas::AppMode;
#[cfg(feature = "gui")]
use crate::canvas::state::{SelectionRange, SelectionState};
#[cfg(all(feature = "gui", feature = "commandline"))]
use crate::commandline::CommandLine;
#[cfg(feature = "gui")]
use crate::gui_utils::{compute_h_scroll_with_padding, display_cols_up_to, display_width};
#[cfg(feature = "gui")]
use crate::textarea::provider::{TextAreaDataProvider, TextAreaProvider};

#[cfg(feature = "gui")]
use crate::textarea::state::{
    TextAreaState, TextOverflowMode, continuation_prefix, continuation_prefix_width,
};

#[cfg(feature = "gui")]
use unicode_width::UnicodeWidthChar;

#[cfg(feature = "gui")]
#[derive(Debug, Clone)]
pub struct TextArea<'a, P: TextAreaDataProvider = TextAreaProvider> {
    pub(crate) block: Option<Block<'a>>,
    pub(crate) style: Style,
    pub(crate) cursor_normal_style: Style,
    pub(crate) cursor_insert_style: Style,
    pub(crate) cursor_select_style: Style,
    pub(crate) secondary_selection_style: Style,
    pub(crate) secondary_cursor_style: Style,
    pub(crate) border_type: BorderType,
    pub(crate) _provider: std::marker::PhantomData<P>,
}

#[cfg(feature = "gui")]
impl<'a, P: TextAreaDataProvider> Default for TextArea<'a, P> {
    fn default() -> Self {
        Self {
            block: Some(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded),
            ),
            style: Style::default(),
            cursor_normal_style: Style::default().fg(Color::Black).bg(Color::White),
            cursor_insert_style: Style::default().fg(Color::Black).bg(Color::Green),
            cursor_select_style: Style::default().fg(Color::Black).bg(Color::Blue),
            secondary_selection_style: default_secondary_selection_style(),
            secondary_cursor_style: default_secondary_cursor_style(),
            border_type: BorderType::Rounded,
            _provider: std::marker::PhantomData,
        }
    }
}

#[cfg(feature = "gui")]
impl<'a, P: TextAreaDataProvider> TextArea<'a, P> {
    pub fn block(mut self, block: Block<'a>) -> Self {
        self.block = Some(block);
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn cursor_styles(mut self, normal: Style, insert: Style, select: Style) -> Self {
        self.cursor_normal_style = normal;
        self.cursor_insert_style = insert;
        self.cursor_select_style = select;
        self
    }

    /// Styles for the selections and cursors other than the primary one.
    pub fn secondary_styles(mut self, selection: Style, cursor: Style) -> Self {
        self.secondary_selection_style = selection;
        self.secondary_cursor_style = cursor;
        self
    }

    pub fn border_type(mut self, ty: BorderType) -> Self {
        self.border_type = ty;
        if let Some(b) = &mut self.block {
            *b = b.clone().border_type(ty);
        }
        self
    }
}

#[cfg(feature = "gui")]
fn cursor_style_for_mode(mode: AppMode, normal: Style, insert: Style, select: Style) -> Style {
    match mode {
        AppMode::Ins => insert,
        AppMode::Sel => select,
        AppMode::Nor | AppMode::General | AppMode::Command => normal,
    }
}

#[cfg(feature = "gui")]
pub(crate) fn selection_style() -> Style {
    Style::default()
        .fg(Color::Yellow)
        .bg(Color::Blue)
        .add_modifier(Modifier::BOLD)
}

#[cfg(feature = "gui")]
pub(crate) fn default_secondary_selection_style() -> Style {
    Style::default().fg(Color::White).bg(Color::Blue)
}

#[cfg(feature = "gui")]
pub(crate) fn default_secondary_cursor_style() -> Style {
    Style::default().fg(Color::Black).bg(Color::Cyan)
}

/// The selections and cursors other than the primary one, painted as styled
/// cells (the primary keeps the terminal cursor).
#[cfg(feature = "gui")]
pub(crate) struct SecondaryPaint {
    ranges: Vec<SelectionRange>,
    inclusive: bool,
    pub(crate) selection: Style,
    pub(crate) cursor: Style,
}

#[cfg(feature = "gui")]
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
#[cfg(feature = "gui")]
pub(crate) struct LinePaint<'a> {
    paint: &'a SecondaryPaint,
    line: usize,
    ranges: Vec<&'a SelectionRange>,
}

#[cfg(feature = "gui")]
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

#[cfg(feature = "gui")]
fn search_match_style() -> Style {
    Style::default().fg(Color::Black).bg(Color::Yellow)
}

#[cfg(feature = "gui")]
fn active_search_match_style() -> Style {
    Style::default()
        .fg(Color::Black)
        .bg(Color::LightYellow)
        .add_modifier(Modifier::BOLD)
}

#[cfg(feature = "gui")]
pub(crate) fn char_selection_range<P: TextAreaDataProvider>(
    state: &TextAreaState<P>,
    line_idx: usize,
    text_len: usize,
) -> Option<(usize, usize)> {
    let SelectionState::Characterwise { anchor } = *state.selection_state() else {
        return None;
    };

    let cursor = (state.current_field(), state.cursor_position());
    let start = anchor.min(cursor);
    let end = anchor.max(cursor);
    let half_open = state.core.ui_state.selection_half_open;

    if line_idx < start.0
        || line_idx > end.0
        || (half_open && (start == end || (line_idx == end.0 && end.1 == 0)))
    {
        return None;
    }

    let end_col = end.1.saturating_sub(usize::from(half_open)).min(text_len);
    if start.0 == end.0 {
        return Some((start.1.min(text_len), end_col));
    }

    if line_idx == start.0 {
        Some((start.1.min(text_len), text_len.saturating_sub(1)))
    } else if line_idx == end.0 {
        Some((0, end_col))
    } else {
        Some((0, text_len.saturating_sub(1)))
    }
}

#[cfg(feature = "gui")]
pub(crate) fn line_is_linewise_selected<P: TextAreaDataProvider>(
    state: &TextAreaState<P>,
    line_idx: usize,
) -> bool {
    let SelectionState::Linewise { anchor_field } = *state.selection_state() else {
        return false;
    };

    let start = anchor_field.min(state.current_field());
    let end = anchor_field.max(state.current_field());
    line_idx >= start && line_idx <= end
}

#[cfg(feature = "gui")]
fn styled_segment_line<'a, P: TextAreaDataProvider>(
    visible: String,
    line_idx: usize,
    original_char_offset: usize,
    state: &TextAreaState<P>,
    paint: &SecondaryPaint,
    paint_end: bool,
    prefix: Option<String>,
    suffix: Option<String>,
) -> Line<'a> {
    let normal = Style::default();
    let selected = selection_style();
    let search = search_match_style();
    let active_search = active_search_match_style();
    let mut spans = Vec::new();

    if let Some(prefix) = prefix {
        spans.push(Span::styled(prefix, normal));
    }

    let linewise_selected = line_is_linewise_selected(state, line_idx);
    if linewise_selected {
        let selected_text = if visible.is_empty() {
            " ".to_string()
        } else {
            visible
        };
        spans.push(Span::styled(selected_text, selected));
    } else {
        let line_len = state
            .core
            .data_provider()
            .field_value(line_idx)
            .chars()
            .count();
        let char_selection = char_selection_range(state, line_idx, line_len);
        let search_matches = state.search_matches_in_line(line_idx);
        let active_match = state.active_search_match();
        let secondary = paint.line(line_idx);
        let reaches_end = paint_end
            && suffix.is_none()
            && original_char_offset + visible.chars().count() >= line_len;

        if visible.is_empty() {
            if let Some(style) = secondary.style_past_end(line_len).filter(|_| reaches_end) {
                spans.push(Span::styled(" ", style));
            } else if char_selection == Some((0, 0)) {
                spans.push(Span::styled(" ", selected));
            } else {
                spans.push(Span::styled(visible, normal));
            }
        } else {
            let mut current_text = String::new();
            let mut current_style: Option<Style> = None;

            for (i, ch) in visible.chars().enumerate() {
                let original_idx = original_char_offset + i;
                let secondary_style = if secondary.is_empty() {
                    None
                } else {
                    secondary.style_at(original_idx)
                };
                let style = if let Some(style) = secondary_style {
                    style
                } else if char_selection
                    .map(|(start, end)| original_idx >= start && original_idx <= end)
                    .unwrap_or(false)
                {
                    selected
                } else if active_match
                    .map(|m| m.line == line_idx && original_idx >= m.start && original_idx < m.end)
                    .unwrap_or(false)
                {
                    active_search
                } else if search_matches
                    .iter()
                    .any(|m| original_idx >= m.start && original_idx < m.end)
                {
                    search
                } else {
                    normal
                };

                if current_style == Some(style) {
                    current_text.push(ch);
                } else {
                    if !current_text.is_empty() {
                        spans.push(Span::styled(current_text, current_style.unwrap_or(normal)));
                    }
                    current_text = ch.to_string();
                    current_style = Some(style);
                }
            }

            if !current_text.is_empty() {
                spans.push(Span::styled(current_text, current_style.unwrap_or(normal)));
            }
            if reaches_end
                && let Some(style) = secondary
                    .style_past_end(line_len)
                    .filter(|style| *style == paint.cursor)
            {
                spans.push(Span::styled(" ", style));
            }
        }
    }

    if let Some(suffix) = suffix {
        spans.push(Span::styled(suffix, normal));
    }

    Line::from(spans)
}

#[cfg(feature = "gui")]
fn wrap_segments_with_offsets(s: &str, width: u16, indent: u16) -> Vec<(String, usize)> {
    let mut segments: Vec<(String, usize)> = Vec::new();
    if width == 0 {
        segments.push((String::new(), 0));
        return segments;
    }

    let indent = indent.min(width.saturating_sub(1));
    let cont_prefix_width = continuation_prefix_width(width, indent);

    let mut buf = String::new();
    let mut used: u16 = 0;
    let mut segment_start = 0;

    for (char_idx, ch) in s.chars().enumerate() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;

        if used > 0 && used.saturating_add(w) > width {
            segments.push((buf, segment_start));
            buf = String::new();
            segment_start = char_idx;
            used = cont_prefix_width;
        }

        buf.push(ch);
        used = used.saturating_add(w);
    }

    segments.push((buf, segment_start));
    segments
}

#[cfg(feature = "gui")]
fn slice_by_display_cols_with_offset(s: &str, start_cols: u16, max_cols: u16) -> (String, usize) {
    if max_cols == 0 {
        return (String::new(), 0);
    }

    let mut cols: u16 = 0;
    let mut out = String::new();
    let mut taken: u16 = 0;
    let mut started = false;
    let mut start_char = 0;

    for (char_idx, ch) in s.chars().enumerate() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        let next = cols.saturating_add(w);

        if !started {
            if next <= start_cols {
                cols = next;
                start_char = char_idx + 1;
                continue;
            }
            started = true;
            start_char = char_idx;
        }

        if taken.saturating_add(w) > max_cols {
            break;
        }

        out.push(ch);
        taken = taken.saturating_add(w);
        cols = next;
    }

    (out, start_char)
}

#[cfg(feature = "gui")]
fn clipped_line_with_selection<'a, P: TextAreaDataProvider>(
    text: &str,
    line_idx: usize,
    state: &TextAreaState<P>,
    paint: &SecondaryPaint,
    view_width: u16,
    indicator: char,
    start_cols: u16,
    prefix: Option<String>,
) -> Line<'a> {
    if view_width == 0 {
        return Line::from(prefix.unwrap_or_default());
    }

    let total = display_width(text);
    let show_left = start_cols > 0;
    let left_cols: u16 = if show_left { 1 } else { 0 };
    let cap_without_right = view_width.saturating_sub(left_cols);
    let start_cols = crate::gui_utils::display_scroll_boundary(text.chars(), start_cols);
    let remaining = total.saturating_sub(start_cols);
    let show_right = remaining > cap_without_right;
    let max_visible = cap_without_right.saturating_sub(u16::from(show_right));

    let (visible, char_offset) = slice_by_display_cols_with_offset(text, start_cols, max_visible);

    let suffix = if show_right {
        let used_cols = left_cols + display_width(&visible);
        let right_pos = view_width.saturating_sub(1);
        let filler = right_pos.saturating_sub(used_cols);
        let mut suffix = String::new();
        if filler > 0 {
            suffix.push_str(&" ".repeat(filler as usize));
        }
        suffix.push(indicator);
        Some(suffix)
    } else {
        None
    };

    styled_segment_line(
        visible,
        line_idx,
        char_offset,
        state,
        paint,
        true,
        match (prefix, show_left) {
            (Some(mut prefix), true) => {
                prefix.push(indicator);
                Some(prefix)
            }
            (Some(prefix), false) => Some(prefix),
            (None, true) => Some(indicator.to_string()),
            (None, false) => None,
        },
        suffix,
    )
}

// Map visual row offset to (logical line, intra segment)
#[cfg(feature = "gui")]
pub(crate) fn resolve_start_line_and_intra_indented(
    state: &TextAreaState<impl TextAreaDataProvider>,
    inner: Rect,
) -> (usize, u16) {
    let provider = state.core.data_provider();
    let total = provider.line_count();

    if total == 0 {
        return (0, 0);
    }

    let wrap = matches!(state.overflow_mode, TextOverflowMode::Wrap);
    let width = inner.width;
    let target_vis = state.scroll_y;

    if !wrap {
        let start = (target_vis as usize).min(total);
        return (start, 0);
    }

    let eol = state.secondary_eol_rows();

    let mut acc: u16 = 0;
    for i in 0..total {
        let s = provider.field_value(i);
        let rows = state.wrapped_display_rows(s, width, eol.binary_search(&i).is_ok());
        if acc.saturating_add(rows) > target_vis {
            let intra = target_vis.saturating_sub(acc);
            return (i, intra);
        }
        acc = acc.saturating_add(rows);
    }

    (total.saturating_sub(1), 0)
}

#[cfg(feature = "gui")]
impl<'a, P: TextAreaDataProvider> StatefulWidget for TextArea<'a, P> {
    type State = TextAreaState<P>;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        #[cfg(feature = "commandline")]
        let textarea_area = state.commandline_textarea_area(area);
        #[cfg(not(feature = "commandline"))]
        let textarea_area = area;

        state.ensure_visible(textarea_area, self.block.as_ref());

        let inner = if let Some(b) = &self.block {
            b.clone().render(textarea_area, buf);
            b.inner(textarea_area)
        } else {
            textarea_area
        };
        let content = state.content_area(inner);

        let edited_now = state.take_edited_flag();

        let wrap_mode = matches!(state.overflow_mode, TextOverflowMode::Wrap);
        let provider = state.core.data_provider();
        let total = provider.line_count();

        let (start, intra) = resolve_start_line_and_intra_indented(state, content);
        let paint = SecondaryPaint::new(
            &state.core,
            self.secondary_selection_style,
            self.secondary_cursor_style,
        );

        let mut display_lines: Vec<Line> = Vec::new();

        if total == 0 || start >= total {
            if let Some(ph) = &state.placeholder {
                let mut spans = Vec::new();
                let prefix = state.line_number_prefix(0, true);
                if !prefix.is_empty() {
                    spans.push(Span::raw(prefix));
                }
                spans.push(Span::raw(ph.clone()));
                display_lines.push(Line::from(spans));
            }
        } else if wrap_mode {
            let mut rows_left = content.height;
            let indent = state.wrap_indent_cols;
            let mut i = start;
            while i < total && rows_left > 0 {
                let s = provider.field_value(i);
                let mut segments = wrap_segments_with_offsets(s, content.width, indent);
                let len = s.chars().count();
                let eol = paint.line(i).style_past_end(len) == Some(paint.cursor);
                let reserve_row = eol
                    && usize::from(state.wrapped_display_rows(s, content.width, true))
                        > segments.len();
                if reserve_row {
                    segments.push((String::new(), len));
                }
                let skip = if i == start { intra as usize } else { 0 };
                for (seg_idx, (seg, offset)) in segments.into_iter().enumerate().skip(skip) {
                    let mut prefix = state.line_number_prefix(i, seg_idx == 0);
                    if seg_idx > 0 {
                        prefix.push_str(&continuation_prefix(content.width, indent));
                    }
                    let paint_end = !reserve_row || seg.is_empty();
                    display_lines.push(styled_segment_line(
                        seg,
                        i,
                        offset,
                        state,
                        &paint,
                        paint_end,
                        (!prefix.is_empty()).then_some(prefix),
                        None,
                    ));
                    rows_left = rows_left.saturating_sub(1);
                    if rows_left == 0 {
                        break;
                    }
                }
                i += 1;
            }
        } else {
            // Indicator mode: full inner width; RIGHT_PAD only affects cursor clamp and h-scroll
            let end = (start.saturating_add(content.height as usize)).min(total);

            for i in start..end {
                let s = provider.field_value(i);
                match state.overflow_mode {
                    TextOverflowMode::Wrap => unreachable!(),
                    TextOverflowMode::Indicator { ch } => {
                        let fits = display_width(s) <= content.width;

                        let start_cols = if i == state.current_field() {
                            let col_idx = state.display_cursor_position();
                            let cursor_cols = display_cols_up_to(s, col_idx);
                            let (target_h, _left_cols) = compute_h_scroll_with_padding(
                                cursor_cols,
                                display_width(s),
                                content.width,
                            );

                            if fits {
                                if edited_now { target_h } else { 0 }
                            } else {
                                target_h.max(state.h_scroll)
                            }
                        } else {
                            0
                        };

                        let prefix = state.line_number_prefix(i, true);
                        display_lines.push(clipped_line_with_selection(
                            s,
                            i,
                            state,
                            &paint,
                            content.width,
                            ch,
                            start_cols,
                            (!prefix.is_empty()).then_some(prefix),
                        ));
                    }
                }
            }
        }

        let p = Paragraph::new(display_lines)
            .alignment(Alignment::Left)
            .style(self.style);

        // No Paragraph::wrap/scroll in wrap mode — we pre-wrap.
        p.render(inner, buf);

        #[cfg(feature = "commandline")]
        if let Some(commandline) = state.commandline_mut() {
            let commandline_active = commandline.state().is_active();
            CommandLine::default()
                .cursor_styles(
                    self.cursor_normal_style,
                    self.cursor_insert_style,
                    self.cursor_select_style,
                )
                .render(area, buf, commandline.state_mut());
            if commandline_active {
                return;
            }
        }

        #[cfg(feature = "keybindings")]
        if let Some(prompt) = state.pending_prompt() {
            crate::gui_utils::render_prompt(
                prompt,
                content,
                buf,
                cursor_style_for_mode(
                    AppMode::Ins,
                    self.cursor_normal_style,
                    self.cursor_insert_style,
                    self.cursor_select_style,
                ),
            );
            return;
        }

        let (cursor_x, cursor_y) = state.cursor(area, self.block.as_ref());
        if cursor_x >= content.x
            && cursor_x < content.right()
            && cursor_y >= content.y
            && cursor_y < content.bottom()
        {
            if let Some(cell) = buf.cell_mut((cursor_x, cursor_y)) {
                if state.display_cursor_position() >= state.current_text().chars().count() {
                    cell.set_symbol(" ");
                }
                cell.set_style(cursor_style_for_mode(
                    state.mode(),
                    self.cursor_normal_style,
                    self.cursor_insert_style,
                    self.cursor_select_style,
                ));
            }
        }
    }
}
