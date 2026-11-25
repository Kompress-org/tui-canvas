// src/textinput/widget.rs
#[cfg(feature = "gui")]
use crate::canvas::AppMode;
#[cfg(feature = "gui")]
use crate::canvas::state::SelectionState;
#[cfg(feature = "gui")]
use crate::gui_utils::{
    clip_inline_completion_with_indicator_padded, clip_line_with_indicator_padded,
    clip_window_with_indicator_padded, compute_h_scroll_with_padding, display_cols_up_to,
    display_width,
};
#[cfg(feature = "gui")]
use crate::textinput::provider::{TextInputDataProvider, TextInputProvider};
#[cfg(feature = "gui")]
use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, StatefulWidget, Widget},
};

#[cfg(feature = "gui")]
use crate::textinput::state::TextInputState;

#[cfg(feature = "gui")]
#[derive(Debug, Clone)]
pub struct TextInput<'a, P: TextInputDataProvider = TextInputProvider> {
    pub(crate) block: Option<Block<'a>>,
    pub(crate) style: Style,
    pub(crate) suggestion_style: Style,
    pub(crate) highlight_style: Style,
    pub(crate) cursor_normal_style: Style,
    pub(crate) cursor_insert_style: Style,
    pub(crate) cursor_select_style: Style,
    pub(crate) secondary_selection_style: Style,
    pub(crate) secondary_cursor_style: Style,
    pub(crate) border_type: BorderType,
    #[cfg(feature = "field-wrap")]
    pub(crate) wrap: bool,
    pub(crate) _provider: std::marker::PhantomData<P>,
}

#[cfg(feature = "gui")]
impl<'a, P: TextInputDataProvider> Default for TextInput<'a, P> {
    fn default() -> Self {
        Self {
            block: Some(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded),
            ),
            style: Style::default(),
            suggestion_style: Style::default().fg(Color::DarkGray),
            highlight_style: Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
            cursor_normal_style: Style::default().fg(Color::Black).bg(Color::White),
            cursor_insert_style: Style::default().fg(Color::Black).bg(Color::Green),
            cursor_select_style: Style::default().fg(Color::Black).bg(Color::Blue),
            secondary_selection_style: Style::default().fg(Color::White).bg(Color::Blue),
            secondary_cursor_style: Style::default().fg(Color::Black).bg(Color::Cyan),
            border_type: BorderType::Rounded,
            #[cfg(feature = "field-wrap")]
            wrap: false,
            _provider: std::marker::PhantomData,
        }
    }
}

#[cfg(feature = "gui")]
impl<'a, P: TextInputDataProvider> TextInput<'a, P> {
    pub fn block(mut self, block: Block<'a>) -> Self {
        self.block = Some(block);
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn suggestion_style(mut self, style: Style) -> Self {
        self.suggestion_style = style;
        self
    }

    pub fn highlight_style(mut self, style: Style) -> Self {
        self.highlight_style = style;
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

    #[cfg(feature = "field-wrap")]
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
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
impl<'a, P: TextInputDataProvider> StatefulWidget for TextInput<'a, P> {
    type State = TextInputState<P>;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        #[cfg(feature = "field-wrap")]
        let wrap = self.wrap;
        #[cfg(not(feature = "field-wrap"))]
        let wrap = false;

        if wrap {
            state.h_scroll = 0;
        } else {
            state.ensure_visible(area, self.block.as_ref());
        }

        let inner = if let Some(b) = &self.block {
            b.clone().render(area, buf);
            b.inner(area)
        } else {
            area
        };

        let _ = state.take_edited_flag();
        let text = state.current_display_text_for_render();
        let suggestion = state.suggestion_suffix();
        let selection = match state.core().ui_state().selection_state() {
            SelectionState::Characterwise { anchor } if suggestion.is_none() => Some(*anchor),
            _ => None,
        };
        let fits = wrap || display_width(&text) <= inner.width;
        let start_cols = if wrap || (fits && selection.is_some()) {
            0
        } else if fits {
            state.h_scroll
        } else {
            let cursor_cols = display_cols_up_to(&text, state.display_cursor_position());
            let (target_h, _) =
                compute_h_scroll_with_padding(cursor_cols, display_width(&text), inner.width);
            target_h.max(state.h_scroll)
        };

        let line = if text.is_empty() && suggestion.is_none() {
            Line::from(Span::raw(state.placeholder.clone().unwrap_or_default()))
        } else if let Some((_, anchor_char)) = selection {
            let anchor_char = state.core().display_position_for_field(0, anchor_char);
            let cursor_pos = state.display_cursor_position();
            let text_len = text.chars().count();

            let start = anchor_char.min(cursor_pos).min(text_len);
            let inclusive = !state.core().ui_state.selection_half_open;
            let end = anchor_char
                .max(cursor_pos)
                .saturating_add(usize::from(inclusive))
                .min(text_len);

            let before: String = text.chars().take(start).collect();
            let highlighted: String = text.chars().skip(start).take(end - start).collect();
            let after: String = text.chars().skip(end).collect();
            let full_line = Line::from(vec![
                Span::styled(before, self.style),
                Span::styled(highlighted, self.highlight_style),
                Span::styled(after, self.style),
            ]);

            if fits {
                full_line
            } else {
                clip_line_with_indicator_padded(
                    full_line,
                    inner.width,
                    state.overflow_indicator,
                    start_cols,
                )
            }
        } else {
            // Plain text rendering (with optional suggestion) when there is no
            // active characterwise selection.
            if wrap {
                let mut spans = vec![Span::styled(text.clone(), self.style)];
                if let Some(suggestion) = suggestion {
                    spans.push(Span::styled(suggestion.to_string(), self.suggestion_style));
                }
                Line::from(spans)
            } else if suggestion.is_some() {
                clip_inline_completion_with_indicator_padded(
                    &text,
                    suggestion,
                    inner.width,
                    state.overflow_indicator,
                    start_cols,
                    self.style,
                    self.suggestion_style,
                )
            } else {
                clip_window_with_indicator_padded(
                    &text,
                    inner.width,
                    state.overflow_indicator,
                    start_cols,
                )
            }
        };

        #[cfg(feature = "field-wrap")]
        let lines = if wrap {
            crate::gui_utils::wrap_line_by_display_cols(line, inner.width, self.style)
        } else {
            vec![line]
        };
        #[cfg(not(feature = "field-wrap"))]
        let lines = vec![line];

        let p = Paragraph::new(lines)
            .alignment(Alignment::Left)
            .style(self.style);

        p.render(inner, buf);

        self.paint_secondaries(state, &text, inner, start_cols, wrap, buf);

        #[cfg(feature = "keybindings")]
        if let Some(prompt) = state.pending_prompt() {
            crate::gui_utils::render_prompt(
                prompt,
                inner,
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

        let (cursor_x, cursor_y) = if wrap {
            #[cfg(feature = "field-wrap")]
            {
                state.wrapped_cursor(area, self.block.as_ref())
            }
            #[cfg(not(feature = "field-wrap"))]
            {
                unreachable!()
            }
        } else {
            state.cursor(area, self.block.as_ref())
        };
        if cursor_x >= inner.x
            && cursor_x < inner.right()
            && cursor_y >= inner.y
            && cursor_y < inner.bottom()
        {
            if let Some(cell) = buf.cell_mut((cursor_x, cursor_y)) {
                if state.display_cursor_position() >= text.chars().count()
                    && !suggestion.is_some_and(|suggestion| !suggestion.is_empty())
                {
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

#[cfg(feature = "gui")]
impl<'a, P: TextInputDataProvider> TextInput<'a, P> {
    /// Paint the secondary selections and cursors over the rendered text,
    /// using the same horizontal scroll as the primary cursor.
    fn paint_secondaries(
        &self,
        state: &TextInputState<P>,
        text: &str,
        inner: Rect,
        start_cols: u16,
        wrap: bool,
        buf: &mut Buffer,
    ) {
        let paints = crate::form::render::secondary_paint_for_fields(state.core(), &[0]);
        let Some(paint) = paints.first().filter(|paint| !paint.is_empty()) else {
            return;
        };
        if inner.width == 0 || inner.height == 0 {
            return;
        }
        let left_cols = u16::from(start_cols > 0);
        let len = text.chars().count();
        let positions = if wrap {
            Vec::new()
        } else {
            crate::gui_utils::clipped_char_positions(text, inner.width, start_cols, left_cols, true)
        };
        let cell = |index: usize| -> Option<(u16, u16)> {
            #[cfg(feature = "field-wrap")]
            if wrap {
                let (row, col) =
                    crate::gui_utils::wrapped_cursor_position(text, index, inner.width);
                return (row < inner.height && col < inner.width)
                    .then(|| (inner.x + col, inner.y + row));
            }
            let _ = wrap;
            Some((inner.x + positions[index.min(len)]?, inner.y))
        };
        for &(from, to) in &paint.selected {
            for index in from..to.min(len) {
                if let Some(pos) = cell(index)
                    && let Some(cell) = buf.cell_mut(pos)
                {
                    cell.set_style(self.secondary_selection_style);
                }
            }
        }
        for &index in &paint.cursors {
            if let Some(pos) = cell(index)
                && let Some(cell) = buf.cell_mut(pos)
            {
                if index >= len {
                    cell.set_symbol(" ");
                }
                cell.set_style(self.secondary_cursor_style);
            }
        }
    }
}

#[cfg(all(test, feature = "gui"))]
mod tests {
    use ratatui::{
        buffer::Buffer,
        layout::Rect,
        style::{Color, Style},
        widgets::StatefulWidget,
    };

    use super::TextInput;
    use crate::{
        canvas::state::SelectionState,
        textinput::{TextInputProvider, TextInputState},
    };

    #[test]
    fn cursor_at_end_preserves_first_suggestion_character() {
        let mut input = TextInputState::<TextInputProvider>::from_text("a");
        input.set_cursor_position(1);
        input.set_suggestion_suffix("bc".to_string());

        let mut widget = TextInput::default().cursor_styles(
            Style::default(),
            Style::default(),
            Style::default(),
        );
        widget.block = None;

        let area = Rect::new(0, 0, 3, 1);
        let mut buf = Buffer::empty(area);
        widget.render(area, &mut buf, &mut input);

        assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "a");
        assert_eq!(buf.cell((1, 0)).unwrap().symbol(), "b");
        assert_eq!(buf.cell((2, 0)).unwrap().symbol(), "c");
    }

    #[test]
    fn characterwise_selection_highlight_uses_inclusive_end() {
        let mut input = TextInputState::<TextInputProvider>::from_text("abcd");
        input.set_cursor_position(2);
        input.form.core.ui_state.selection = SelectionState::Characterwise { anchor: (0, 0) };

        let mut widget = TextInput::default()
            .highlight_style(Style::default().bg(Color::Red))
            .cursor_styles(Style::default(), Style::default(), Style::default());
        widget.block = None;

        let area = Rect::new(0, 0, 4, 1);
        let mut buf = Buffer::empty(area);
        widget.render(area, &mut buf, &mut input);

        assert_eq!(buf.cell((0, 0)).unwrap().bg, Color::Red);
        assert_eq!(buf.cell((1, 0)).unwrap().bg, Color::Red);
        assert_eq!(buf.cell((2, 0)).unwrap().bg, Color::Red);
        assert_ne!(buf.cell((3, 0)).unwrap().bg, Color::Red);
    }

    #[cfg(feature = "field-wrap")]
    #[test]
    fn wrapped_input_uses_following_rows_and_places_cursor_at_the_end() {
        let mut input = TextInputState::<TextInputProvider>::from_text("xxxxxxxxxx");
        input.set_cursor_position(10);

        let mut widget = TextInput::default().wrap(true).cursor_styles(
            Style::default(),
            Style::default(),
            Style::default(),
        );
        widget.block = None;

        let area = Rect::new(0, 0, 7, 2);
        let mut buf = Buffer::empty(area);
        widget.render(area, &mut buf, &mut input);

        let first_row = (0..7)
            .map(|x| buf.cell((x, 0)).unwrap().symbol())
            .collect::<String>();
        let second_row = (0..7)
            .map(|x| buf.cell((x, 1)).unwrap().symbol())
            .collect::<String>();
        assert_eq!(first_row, "xxxxxxx");
        assert_eq!(second_row, "↪ xxx  ");
        assert_eq!(input.wrapped_cursor(area, None), (5, 1));
        assert_eq!(input.wrapped_row_count(area.width), 2);
    }

    #[cfg(feature = "field-wrap")]
    #[test]
    fn wrapped_input_reserves_a_new_row_for_cursor_at_exact_width() {
        let mut input = TextInputState::<TextInputProvider>::from_text("abcd");
        input.set_cursor_position(4);

        assert_eq!(input.wrapped_cursor(Rect::new(0, 0, 4, 2), None), (2, 1));
        assert_eq!(input.wrapped_row_count(4), 2);
    }
}
