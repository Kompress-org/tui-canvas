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
