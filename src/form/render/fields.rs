// src/form/render/fields.rs
//! The field grid renderer.
//! Canvas GUI rendering helpers.

use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};

use crate::canvas::modes::{AppMode, HighlightState};
use crate::canvas::theme::CanvasTheme;
use crate::gui_utils::{
    clip_line_with_indicator_padded, compute_h_scroll_with_padding, display_width,
};
use unicode_width::UnicodeWidthChar;

use super::*;

/// Core canvas field rendering with options
pub(super) fn render_canvas_fields_with_options<T: CanvasTheme, F1>(
    f: &mut Frame,
    area: Rect,
    fields: &[&str],
    field_max_input_widths: &[Option<u16>],
    current_field_idx: &usize,
    inputs: &[String],
    field_selectable_positions: &[Option<Vec<bool>>],
    secondary_paint: &[FieldSecondaryPaint],
    field_diagnostics: &[Vec<RenderDiagnostic>],
    logical_field_indices: &[usize],
    logical_field_count: usize,
    theme: &T,
    highlight_state: &HighlightState,
    half_open_selection: bool,
    current_cursor_pos: usize,
    current_mode: AppMode,
    get_display_value: F1,
    active_completion: Option<String>,
    opts: CanvasDisplayOptions,
    draw_cursor: bool,
    #[cfg(feature = "field-wrap")] wrap_width_sink: &std::cell::RefCell<Vec<Option<u16>>>,
) -> Option<Rect>
where
    F1: Fn(usize) -> String,
{
    // Fill the canvas area with the theme's background so the surface
    // never inherits whatever the parent frame had underneath.
    let bg_block = Block::default().style(theme.background());
    f.render_widget(bg_block, area);

    let label_width = form_label_width(fields, opts.max_label_width, area.width);
    let available_input_width = area.width.saturating_sub(label_width);
    let active_diagnostic_rows = field_diagnostics
        .get(*current_field_idx)
        .map(Vec::len)
        .unwrap_or(0)
        .min(u16::MAX as usize) as u16;

    // With field-wrap enabled, the active field grows downward while its text
    // overflows the input width, so every row after it shifts down by the
    // extra rows. Row count and cursor row come from the same wrap walker that
    // later splits the line, keeping the cursor cell on its glyph.
    #[cfg(feature = "field-wrap")]
    let active_wrap_on = opts.wrap_active_field
        && opts.row_wrap.map_or(true, |row_wrap| {
            row_wrap(logical_field_indices[*current_field_idx])
        });

    // Publish every field's wrap width so vertical navigation can move
    // through a wrapped field's visual rows and pick the right visual row
    // when entering one.
    #[cfg(feature = "field-wrap")]
    {
        let mut widths = wrap_width_sink.borrow_mut();
        widths.clear();
        widths.resize(logical_field_count, None);
        for i in 0..inputs.len() {
            let logical_index = logical_field_indices[i];
            let wraps = opts.wrap_active_field
                && opts
                    .row_wrap
                    .map_or(true, |row_wrap| row_wrap(logical_index));
            let row_available_input_width = if field_diagnostics
                .get(i)
                .is_some_and(|items| !items.is_empty())
            {
                available_input_width.saturating_sub(1)
            } else {
                available_input_width
            };
            let width = wraps.then(|| {
                opts.input_width_for_row(
                    logical_index,
                    row_available_input_width,
                    field_max_input_widths.get(i).copied().flatten(),
                )
            });
            widths[logical_index] = width;
        }
    }

    #[cfg(feature = "field-wrap")]
    let active_wrap_width: Option<u16> = if active_wrap_on && *current_field_idx < inputs.len() {
        let row_available_input_width = if field_diagnostics
            .get(*current_field_idx)
            .is_some_and(|items| !items.is_empty())
        {
            available_input_width.saturating_sub(1)
        } else {
            available_input_width
        };
        let width = opts.input_width_for_row(
            logical_field_indices[*current_field_idx],
            row_available_input_width,
            field_max_input_widths
                .get(*current_field_idx)
                .copied()
                .flatten(),
        );
        Some(width)
    } else {
        None
    };

    #[cfg(feature = "field-wrap")]
    let active_extra_rows: u16 = if let Some(wrap_width) = active_wrap_width {
        let text = get_display_value(*current_field_idx);
        let mut content = text.clone();
        if let Some(completion) = active_completion.as_deref() {
            content.push_str(completion);
        }
        let content_rows = crate::gui_utils::wrapped_row_count(&content, wrap_width);
        let cursor_placement = wrapped_cursor_placement(
            &text,
            active_completion.as_deref(),
            current_cursor_pos,
            wrap_width,
        );
        let cursor_row = secondary_paint
            .get(*current_field_idx)
            .and_then(|paint| paint.cursors.iter().max())
            .map_or(cursor_placement.row, |&index| {
                let (row, _) = crate::gui_utils::wrapped_cursor_position(&text, index, wrap_width);
                cursor_placement.row.max(row)
            });
        let rows = content_rows.max(cursor_row + 1);
        let max_rows = (area.height.saturating_sub(active_diagnostic_rows) as usize)
            .saturating_sub(*current_field_idx)
            .max(1) as u16;
        rows.min(max_rows).saturating_sub(1)
    } else {
        0
    };
    #[cfg(not(feature = "field-wrap"))]
    let active_extra_rows: u16 = 0;
    let active_total_extra_rows = active_extra_rows.saturating_add(active_diagnostic_rows);

    render_cursorline_row(f, area, *current_field_idx, 1 + active_extra_rows, theme);

    render_field_labels(
        f,
        area,
        label_width,
        fields,
        *current_field_idx,
        active_total_extra_rows,
        logical_field_indices,
        opts.label_styles,
        theme,
    );

    let mut active_field_input_rect = None;

    for i in 0..inputs.len() {
        let is_active = i == *current_field_idx;
        let typed_text = get_display_value(i);
        let row_shift = if i > *current_field_idx {
            active_total_extra_rows
        } else {
            0
        };
        let row_y = area.y + i as u16 + row_shift;
        if row_y >= area.bottom() {
            continue;
        }
        let row_height = if is_active { 1 + active_extra_rows } else { 1 };
        let row_available_input_width = if field_diagnostics
            .get(i)
            .is_some_and(|items| !items.is_empty())
        {
            available_input_width.saturating_sub(1)
        } else {
            available_input_width
        };
        let configured_input_width = opts.input_width_for_row(
            logical_field_indices[i],
            row_available_input_width,
            field_max_input_widths.get(i).copied().flatten(),
        );
        let input_row = Rect {
            x: area.x + label_width,
            y: row_y,
            width: configured_input_width,
            height: row_height.min(area.bottom() - row_y),
        };
        let inner_width = input_row.width;

        if field_diagnostics
            .get(i)
            .is_some_and(|items| !items.is_empty())
            && input_row.right() < area.right()
        {
            // Diagnostics are sorted most severe first, so the first entry
            // decides the marker color and supplies the inline message.
            let worst = &field_diagnostics[i][0];
            let marker_style = worst.style(theme);
            let marker_width = area.right().saturating_sub(input_row.right());
            let mut spans = vec![Span::styled("●", marker_style)];
            // The active field lists every message below itself, so inline
            // text would duplicate it; other fields get the worst message
            // next to the dot, ellipsized to the remaining row width.
            if !is_active && marker_width > 2 {
                spans.push(Span::styled(
                    format!(
                        " {}",
                        ellipsize(&worst.message, marker_width.saturating_sub(2))
                    ),
                    marker_style,
                ));
            }
            f.render_widget(
                Paragraph::new(Line::from(spans)),
                Rect {
                    x: input_row.right(),
                    y: row_y,
                    width: marker_width,
                    height: 1,
                },
            );
        }

        // Wrapped active field: render the styled line hard-wrapped across the
        // expanded rect and place the cursor by (row, col) instead of via
        // horizontal scrolling, then skip the single-row path entirely.
        #[cfg(feature = "field-wrap")]
        if active_wrap_on && is_active {
            let cursor_placement = wrapped_cursor_placement(
                &typed_text,
                active_completion.as_deref(),
                current_cursor_pos,
                inner_width,
            );
            let line = match highlight_state {
                HighlightState::Off => {
                    if draw_cursor {
                        active_line_with_cursor(
                            &typed_text,
                            active_completion.as_deref(),
                            cursor_placement.visual_char,
                            current_mode,
                            theme,
                        )
                    } else {
                        active_line_without_cursor(&typed_text, active_completion.as_deref(), theme)
                    }
                }
                _ => apply_highlighting(
                    &typed_text,
                    i,
                    current_field_idx,
                    current_cursor_pos,
                    highlight_state,
                    field_selectable_positions.get(i).and_then(Option::as_deref),
                    theme,
                    half_open_selection,
                ),
            };
            let lines = crate::gui_utils::wrap_line_by_display_cols(
                line,
                inner_width,
                active_text_style(theme),
            );
            let paragraph = Paragraph::new(lines)
                .style(active_text_style(theme))
                .alignment(Alignment::Left);
            f.render_widget(paragraph, input_row);
            active_field_input_rect = Some(input_row);
            if let Some(paint) = secondary_paint.get(i) {
                paint_secondary_cells(
                    f.buffer_mut(),
                    input_row,
                    &typed_text,
                    paint,
                    field_selectable_positions.get(i).and_then(Option::as_deref),
                    FieldCellLayout::Wrapped,
                    theme,
                );
            }

            let cursor_x = input_row.x.saturating_add(cursor_placement.column);
            let cursor_y = input_row.y.saturating_add(cursor_placement.row);
            if draw_cursor {
                if cursor_x < input_row.right() && cursor_y < input_row.bottom() {
                    if let Some(cell) = f.buffer_mut().cell_mut((cursor_x, cursor_y)) {
                        let has_completion = active_completion
                            .as_deref()
                            .is_some_and(|completion| !completion.is_empty());
                        if cursor_placement.uses_blank_cell && !has_completion {
                            cell.set_symbol(" ");
                        }
                        cell.set_style(cursor_style_for_mode(current_mode, theme));
                    }
                }
            } else {
                f.set_cursor_position((cursor_x, cursor_y));
            }
            continue;
        }

        let mut h_scroll_for_cursor: u16 = 0;
        let mut left_offset_for_cursor: u16 = 0;
        let mut cursor_placement: Option<CursorPlacement> = None;

        let line = match highlight_state {
            HighlightState::Characterwise { .. } | HighlightState::Linewise { .. } => {
                let highlighted = apply_highlighting(
                    &typed_text,
                    i,
                    current_field_idx,
                    current_cursor_pos,
                    highlight_state,
                    field_selectable_positions.get(i).and_then(Option::as_deref),
                    theme,
                    half_open_selection,
                );

                if is_active {
                    // Compute scroll values for cursor positioning, exactly as
                    // render_active_line_with_indicator does for the no-selection path.
                    let mut cursor_cols: u16 = 0;
                    for (j, ch) in typed_text.chars().enumerate() {
                        if j >= current_cursor_pos {
                            break;
                        }
                        cursor_cols = cursor_cols
                            .saturating_add(UnicodeWidthChar::width(ch).unwrap_or(0) as u16);
                    }
                    let total_cols = display_width(&typed_text);
                    // Only scroll when the text actually overflows the field. The
                    // highlighted line below is clipped under the same condition,
                    // so computing a non-zero scroll here (which
                    // `compute_h_scroll_with_padding` does even for fitting text,
                    // to reserve a right-hand margin) would shift the cursor while
                    // leaving the un-clipped selection in place — desyncing them.
                    if total_cols > inner_width {
                        let (hs, lc) =
                            compute_h_scroll_with_padding(cursor_cols, total_cols, inner_width);
                        h_scroll_for_cursor = hs;
                        left_offset_for_cursor = lc;
                    }
                }

                // Clip the highlighted line when text overflows, preserving
                // span styles through horizontal scrolling.
                match opts.overflow {
                    OverflowMode::Indicator(ind) => {
                        if inner_width > 0 && display_width(&typed_text) > inner_width {
                            clip_line_with_indicator_padded(
                                highlighted,
                                inner_width,
                                ind,
                                h_scroll_for_cursor,
                            )
                        } else {
                            highlighted
                        }
                    }
                    OverflowMode::Wrap => highlighted,
                }
            }

            HighlightState::Off => match opts.overflow {
                OverflowMode::Indicator(ind) => {
                    if is_active {
                        if draw_cursor {
                            let (l, hs, left_cols, placement) = render_active_line_with_indicator(
                                &typed_text,
                                active_completion.as_deref(),
                                inner_width,
                                ind,
                                current_cursor_pos,
                                current_mode,
                                theme,
                            );
                            h_scroll_for_cursor = hs;
                            left_offset_for_cursor = left_cols;
                            cursor_placement = Some(placement);
                            l
                        } else if display_width(&typed_text) <= inner_width {
                            active_line_without_cursor(
                                &typed_text,
                                active_completion.as_deref(),
                                theme,
                            )
                        } else {
                            clip_with_indicator_line(
                                &typed_text,
                                inner_width,
                                ind,
                                active_text_style(theme),
                            )
                        }
                    } else if display_width(&typed_text) <= inner_width {
                        Line::from(Span::styled(typed_text.clone(), theme.input()))
                    } else {
                        clip_with_indicator_line(&typed_text, inner_width, ind, theme.input())
                    }
                }

                OverflowMode::Wrap => {
                    if is_active {
                        if draw_cursor {
                            let placement = single_line_cursor_placement(
                                &typed_text,
                                active_completion.as_deref(),
                                current_cursor_pos,
                                inner_width,
                                0,
                                0,
                            );
                            cursor_placement = Some(placement);
                            active_line_with_cursor(
                                &typed_text,
                                active_completion.as_deref(),
                                placement.visual_char,
                                current_mode,
                                theme,
                            )
                        } else {
                            active_line_without_cursor(
                                &typed_text,
                                active_completion.as_deref(),
                                theme,
                            )
                        }
                    } else {
                        Line::from(Span::styled(typed_text.clone(), theme.input()))
                    }
                }
            },
        };

        if is_active && cursor_placement.is_none() {
            cursor_placement = Some(single_line_cursor_placement(
                &typed_text,
                active_completion.as_deref(),
                current_cursor_pos,
                inner_width,
                h_scroll_for_cursor,
                left_offset_for_cursor,
            ));
        }

        // Revert form-field background: remove this paragraph base style.
        let mut p = Paragraph::new(line)
            .style(active_text_style(theme))
            .alignment(Alignment::Left);

        if matches!(opts.overflow, OverflowMode::Wrap) {
            p = p.wrap(Wrap { trim: false });
        }

        f.render_widget(p, input_row);

        if let Some(paint) = secondary_paint.get(i) {
            let layout = if is_active {
                FieldCellLayout::Line {
                    h_scroll: h_scroll_for_cursor,
                    left_offset: left_offset_for_cursor,
                    indicator: matches!(opts.overflow, OverflowMode::Indicator(_)),
                }
            } else {
                FieldCellLayout::Line {
                    h_scroll: 0,
                    left_offset: 0,
                    indicator: matches!(opts.overflow, OverflowMode::Indicator(_)),
                }
            };
            paint_secondary_cells(
                f.buffer_mut(),
                input_row,
                &typed_text,
                paint,
                field_selectable_positions.get(i).and_then(Option::as_deref),
                layout,
                theme,
            );
        }

        if is_active {
            active_field_input_rect = Some(input_row);
        }

        if is_active && draw_cursor {
            let placement = cursor_placement.expect("active field cursor placement");
            let cursor_x = input_row.x.saturating_add(placement.column);
            let cursor_y = input_row.y.saturating_add(placement.row);
            if cursor_x >= input_row.x
                && cursor_x < input_row.right()
                && cursor_y >= input_row.y
                && cursor_y < input_row.bottom()
            {
                if let Some(cell) = f.buffer_mut().cell_mut((cursor_x, cursor_y)) {
                    let has_completion = active_completion
                        .as_deref()
                        .is_some_and(|completion| !completion.is_empty());
                    // Past the end of the typed text the cursor normally paints a
                    // blank cell, but when an inline completion follows we keep the
                    // completion's first character so the ghost text starts at the
                    // cursor column (aligned with the suggestions dropdown).
                    if placement.uses_blank_cell && !has_completion {
                        cell.set_symbol(" ");
                    }
                    cell.set_style(cursor_style_for_mode(current_mode, theme));
                }
            }
        } else if is_active {
            let placement = cursor_placement.expect("active field cursor placement");
            let cursor_x = input_row.x.saturating_add(placement.column);
            let cursor_y = input_row.y.saturating_add(placement.row);
            f.set_cursor_position((cursor_x, cursor_y));
        }
    }

    let diagnostic_y = area
        .y
        .saturating_add(*current_field_idx as u16)
        .saturating_add(1)
        .saturating_add(active_extra_rows);
    let diagnostic_x = area.x.saturating_add(label_width);
    let diagnostic_width = area.right().saturating_sub(diagnostic_x);
    if diagnostic_width > 0 {
        if let Some(diagnostics) = field_diagnostics.get(*current_field_idx) {
            for (index, diagnostic) in diagnostics.iter().enumerate() {
                let y = diagnostic_y.saturating_add(index.min(u16::MAX as usize) as u16);
                if y >= area.bottom() {
                    break;
                }
                let connector = if index + 1 == diagnostics.len() {
                    "╰─ "
                } else {
                    "├─ "
                };
                f.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled(connector, diagnostic.style(theme)),
                        Span::styled(diagnostic.message.clone(), diagnostic.style(theme)),
                    ])),
                    Rect {
                        x: diagnostic_x,
                        y,
                        width: diagnostic_width,
                        height: 1,
                    },
                );
            }
        }
    }

    active_field_input_rect
}

pub(super) fn render_cursorline_row<T: CanvasTheme>(
    f: &mut Frame,
    area: Rect,
    current_field_idx: usize,
    rows: u16,
    theme: &T,
) {
    if current_field_idx as u16 >= area.height {
        return;
    }

    let y = area.y + current_field_idx as u16;
    f.render_widget(
        Block::default().style(theme.cursorline()),
        Rect {
            x: area.x,
            y,
            width: area.width,
            height: rows.max(1).min(area.bottom() - y),
        },
    );
}

/// Render field labels
pub(super) fn render_field_labels<T: CanvasTheme>(
    f: &mut Frame,
    area: Rect,
    label_width: u16,
    fields: &[&str],
    current_field_idx: usize,
    active_extra_rows: u16,
    logical_field_indices: &[usize],
    label_styles: &[Option<ratatui::style::Style>],
    theme: &T,
) {
    if label_width == 0 {
        return;
    }

    let label_text_width = label_width.saturating_sub(1);

    for (i, field) in fields.iter().enumerate() {
        let row_shift = if i > current_field_idx {
            active_extra_rows
        } else {
            0
        };
        let y = area.y + i as u16 + row_shift;
        if y >= area.bottom() {
            continue;
        }
        let clipped_label = clip_label_with_ellipsis(field, label_text_width);
        let label_style = if i == current_field_idx {
            theme.label_active()
        } else {
            theme.label().patch(
                label_styles
                    .get(logical_field_indices[i])
                    .copied()
                    .flatten()
                    .unwrap_or_default(),
            )
        };
        let label = Paragraph::new(Line::from(Span::styled(clipped_label, label_style)));
        f.render_widget(
            label,
            Rect {
                x: area.x,
                y,
                width: label_text_width,
                height: 1,
            },
        );
    }
}
