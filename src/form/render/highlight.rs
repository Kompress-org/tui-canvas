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
    is_active: bool,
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
            is_active,
        ),
        HighlightState::Linewise { anchor_line } => apply_linewise_highlighting(
            text,
            field_index,
            current_field_idx,
            anchor_line,
            selectable_positions,
            theme,
            is_active,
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
    _is_active: bool,
) -> Line<'a> {
    let (anchor_field, anchor_char) = *anchor;
    let start_field = min(anchor_field, *current_field_idx);
    let end_field = max(anchor_field, *current_field_idx);

    let highlight_style = theme.selection();

    let normal_style = theme.input();

    if field_index >= start_field && field_index <= end_field {
        if start_field == end_field {
            let (start_char, end_char) = if anchor_field == *current_field_idx {
                (
                    min(anchor_char, current_cursor_pos),
                    max(anchor_char, current_cursor_pos),
                )
            } else if anchor_field < *current_field_idx {
                (anchor_char, current_cursor_pos)
            } else {
                (current_cursor_pos, anchor_char)
            };

            let clamped_start = start_char.min(text_len);
            let clamped_end = end_char.min(text_len);

            styled_selection_line(
                text,
                Some((clamped_start, clamped_end)),
                selectable_positions,
                normal_style,
                highlight_style,
            )
        } else if field_index == anchor_field {
            if anchor_field < *current_field_idx {
                let clamped_start = anchor_char.min(text_len);
                styled_selection_line(
                    text,
                    Some((clamped_start, text_len.saturating_sub(1))),
                    selectable_positions,
                    normal_style,
                    highlight_style,
                )
            } else {
                let clamped_end = anchor_char.min(text_len);
                styled_selection_line(
                    text,
                    Some((0, clamped_end)),
                    selectable_positions,
                    normal_style,
                    highlight_style,
                )
            }
        } else if field_index == *current_field_idx {
            if anchor_field < *current_field_idx {
                let clamped_end = current_cursor_pos.min(text_len);
                styled_selection_line(
                    text,
                    Some((0, clamped_end)),
                    selectable_positions,
                    normal_style,
                    highlight_style,
                )
            } else {
                let clamped_start = current_cursor_pos.min(text_len);
                styled_selection_line(
                    text,
                    Some((clamped_start, text_len.saturating_sub(1))),
                    selectable_positions,
                    normal_style,
                    highlight_style,
                )
            }
        } else {
            styled_selection_line(
                text,
                Some((0, text_len.saturating_sub(1))),
                selectable_positions,
                normal_style,
                highlight_style,
            )
        }
    } else {
        Line::from(Span::styled(text, normal_style))
    }
}

/// Apply linewise highlighting.
pub(super) fn apply_linewise_highlighting<'a, T: CanvasTheme>(
    text: &'a str,
    field_index: usize,
    current_field_idx: &usize,
    anchor_line: &usize,
    selectable_positions: Option<&[bool]>,
    theme: &T,
    _is_active: bool,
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
            let in_selection = selected
                .is_some_and(|(start, end)| index >= start && index <= end);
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
