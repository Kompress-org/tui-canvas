// src/form/render.rs
//! Canvas GUI rendering helpers.

use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};

use crate::canvas::modes::{AppMode, HighlightState};
use crate::canvas::theme::{CanvasTheme, DefaultCanvasTheme};
use crate::data_provider::DataProvider;
use crate::editor::EditorCore;
use crate::gui_utils::{
    clip_line_with_indicator_padded, compute_h_scroll_with_padding, display_width,
};
use unicode_width::UnicodeWidthChar;

use std::cmp::{max, min};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenderDiagnosticSeverity {
    Warning,
    Error,
}

impl RenderDiagnosticSeverity {
    /// Sort rank: most severe first, matching how Helix orders diagnostics.
    fn rank(self) -> u8 {
        match self {
            Self::Error => 0,
            Self::Warning => 1,
        }
    }
}

#[derive(Debug, Clone)]
struct RenderDiagnostic {
    severity: RenderDiagnosticSeverity,
    message: String,
}

impl RenderDiagnostic {
    fn style<T: CanvasTheme>(&self, theme: &T) -> Style {
        match self.severity {
            RenderDiagnosticSeverity::Warning => theme.warning(),
            RenderDiagnosticSeverity::Error => theme.error(),
        }
    }
}

/// Fit `text` into `max_width` terminal cells, replacing the overflow with a
/// trailing `…` when it does not fit.
fn ellipsize(text: &str, max_width: u16) -> String {
    if display_width(text) <= max_width {
        return text.to_string();
    }
    let budget = max_width.saturating_sub(1);
    let mut out = String::new();
    let mut used: u16 = 0;
    for ch in text.chars() {
        let ch_width = ch.width().unwrap_or(0) as u16;
        if used.saturating_add(ch_width) > budget {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    out.push('…');
    out
}

#[derive(Debug, Clone, Copy)]
/// How to handle overflow when rendering a field's content.
pub enum OverflowMode {
    /// Show an indicator character at the left/right when text is truncated.
    /// Common default is '$'.
    Indicator(char),
    /// Wrap content into multiple visual lines.
    Wrap,
}

#[derive(Debug, Clone, Copy)]
/// Display options controlling canvas rendering behavior.
///
/// Override visual form widths with struct update syntax:
///
/// ```rust
/// # use canvas::{CanvasDisplayOptions, OverflowMode};
/// let opts = CanvasDisplayOptions {
///     max_label_width: 18,
///     max_input_width: Some(40),
///     ..Default::default()
/// };
/// ```
///
/// Override individual row widths with `row_input_width`:
///
/// ```rust
/// # use canvas::CanvasDisplayOptions;
/// let opts = CanvasDisplayOptions {
///     row_input_width: Some(|row, available| match row {
///         0 => 12.min(available),
///         1 => 40.min(available),
///         _ => available,
///     }),
///     ..Default::default()
/// };
/// ```
pub struct CanvasDisplayOptions {
    /// How to handle horizontal overflow for fields.
    pub overflow: OverflowMode,
    /// Maximum label column width, including the trailing space before the input.
    ///
    /// Change this by setting `CanvasDisplayOptions::max_label_width`.
    /// Labels wider than this are visually truncated with `...`.
    pub max_label_width: u16,
    /// Maximum visual width of the input column.
    ///
    /// Change this by setting `CanvasDisplayOptions::max_input_width`.
    /// `Some(width)` caps the rendered input width; `None` uses all remaining space.
    pub max_input_width: Option<u16>,
    /// Optional per-row input width override.
    ///
    /// Change this by setting `CanvasDisplayOptions::row_input_width`.
    /// The callback receives `(row_index, available_width)` and returns the visual
    /// input width for that row.
    pub row_input_width: Option<fn(usize, u16) -> u16>,
    /// Wrap the active field's text onto extra rows while it overflows the
    /// input width (textarea-style), pushing subsequent rows down. The moment
    /// the cursor moves to another field — in any mode — the field collapses
    /// back to a single clipped row. Inactive fields always stay collapsed.
    #[cfg(feature = "field-wrap")]
    pub wrap_active_field: bool,
    /// Optional per-row opt-out from [`Self::wrap_active_field`].
    ///
    /// The callback receives the row index; returning `false` keeps that row
    /// on classic single-row indicator scrolling even while it is active:
    ///
    /// ```rust
    /// # use canvas::CanvasDisplayOptions;
    /// let opts = CanvasDisplayOptions {
    ///     wrap_active_field: true,
    ///     row_wrap: Some(|row| row != 2),
    ///     ..Default::default()
    /// };
    /// ```
    #[cfg(feature = "field-wrap")]
    pub row_wrap: Option<fn(usize) -> bool>,
}

impl Default for CanvasDisplayOptions {
    fn default() -> Self {
        Self {
            overflow: OverflowMode::Indicator('$'),
            max_label_width: 60,
            max_input_width: Some(60),
            row_input_width: None,
            #[cfg(feature = "field-wrap")]
            wrap_active_field: false,
            #[cfg(feature = "field-wrap")]
            row_wrap: None,
        }
    }
}

impl CanvasDisplayOptions {
    fn input_width_for_row(
        self,
        row_index: usize,
        available_width: u16,
        field_max_input_width: Option<u16>,
    ) -> u16 {
        let width = if let Some(row_input_width) = self.row_input_width {
            row_input_width(row_index, available_width)
        } else {
            field_max_input_width
                .or(self.max_input_width)
                .map(|max_width| max_width.min(available_width))
                .unwrap_or(available_width)
        };

        width.min(available_width)
    }
}

/// Utility: clip a string to fit width, append indicator if overflow.
/// All spans inherit `style` so that inactive plain-text fields remain themed.
fn clip_with_indicator_line(s: &str, width: u16, indicator: char, style: Style) -> Line<'static> {
    if width == 0 {
        return Line::from("");
    }
    if display_width(s) <= width {
        return Line::from(Span::styled(s.to_string(), style));
    }
    let budget = width.saturating_sub(1);
    let mut out = String::new();
    let mut used: u16 = 0;
    for ch in s.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if used + w > budget {
            break;
        }
        out.push(ch);
        used = used.saturating_add(w);
    }
    Line::from(vec![
        Span::styled(out, style),
        Span::styled(indicator.to_string(), style),
    ])
}

fn clip_label_with_ellipsis(s: &str, width: u16) -> String {
    if width == 0 {
        return String::new();
    }
    if display_width(s) <= width {
        return s.to_string();
    }
    if width <= 3 {
        return ".".repeat(width as usize);
    }

    let budget = width - 3;
    let mut out = String::new();
    let mut used: u16 = 0;

    for ch in s.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if used + ch_width > budget {
            break;
        }
        out.push(ch);
        used = used.saturating_add(ch_width);
    }

    out.push_str("...");
    out
}

fn form_label_width(fields: &[&str], max_label_width: u16, area_width: u16) -> u16 {
    if area_width == 0 {
        return 0;
    }

    let longest = fields
        .iter()
        .map(|field| display_width(field))
        .max()
        .unwrap_or(0)
        .saturating_add(1);

    longest.min(max_label_width).min(area_width)
}

fn render_active_line_with_indicator<T: CanvasTheme>(
    typed_text: &str,
    completion: Option<&str>,
    width: u16,
    indicator: char,
    cursor_chars: usize,
    mode: AppMode,
    theme: &T,
) -> (Line<'static>, u16, u16) {
    if width == 0 {
        return (Line::from(""), 0, 0);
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
    // In insert mode the scroll-ahead margin applies even to fitting text, so the
    // cursor starts holding its distance from the right edge before the text
    // overflows instead of hitting the edge and snapping back on overflow. In the
    // other modes fitting text must not scroll, or the cursor drifts off the
    // glyph it sits on while merely moving right.
    let (h_scroll, left_cols) = if total_cols > width || mode == AppMode::Ins {
        compute_h_scroll_with_padding(cursor_cols, total_cols, width)
    } else {
        (0, 0)
    };

    (
        clip_line_with_indicator_padded(
            active_line_with_cursor(typed_text, completion, cursor_chars, mode, theme),
            width,
            indicator,
            h_scroll,
        ),
        h_scroll,
        left_cols,
    )
}

fn cursor_style_for_mode<T: CanvasTheme>(mode: AppMode, theme: &T) -> Style {
    match mode {
        AppMode::Ins => theme.cursor_insert(),
        AppMode::Sel => theme.cursor_select(),
        AppMode::Nor | AppMode::General | AppMode::Command => theme.cursor_normal(),
    }
}

fn active_text_style<T: CanvasTheme>(theme: &T) -> Style {
    // Revert form-field background: change this back to
    // `theme.input().patch(theme.cursorline())`.
    theme.input_active()
}

fn active_line_with_cursor<T: CanvasTheme>(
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

fn active_line_without_cursor<T: CanvasTheme>(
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

/// Render the canvas into the provided frame using default display options.
/// Returns the rectangle of the active input field if present.
pub fn render_canvas<T: CanvasTheme, D: DataProvider>(
    f: &mut Frame,
    area: Rect,
    editor: &EditorCore<D>,
    theme: &T,
) -> Option<Rect> {
    let opts = CanvasDisplayOptions::default();
    render_canvas_with_options(f, area, editor, theme, opts)
}

/// Render the canvas without drawing the canvas-owned cursor cell.
///
/// Use this when the canvas is visible but focus is outside of it, so the host
/// terminal cursor can show the inactive cursor shape.
pub fn render_canvas_without_cursor<T: CanvasTheme, D: DataProvider>(
    f: &mut Frame,
    area: Rect,
    editor: &EditorCore<D>,
    theme: &T,
) -> Option<Rect> {
    let opts = CanvasDisplayOptions::default();
    render_canvas_with_options_without_cursor(f, area, editor, theme, opts)
}

/// Render the canvas into the provided frame with explicit display options.
///
/// This is the more configurable entrypoint for rendering and is useful for
/// tests or when callers need to override overflow handling.
pub fn render_canvas_with_options<T: CanvasTheme, D: DataProvider>(
    f: &mut Frame,
    area: Rect,
    editor: &EditorCore<D>,
    theme: &T,
    opts: CanvasDisplayOptions,
) -> Option<Rect> {
    render_canvas_with_options_inner(f, area, editor, theme, opts, true)
}

/// Render the canvas with explicit display options, without drawing the
/// canvas-owned cursor cell.
pub fn render_canvas_with_options_without_cursor<T: CanvasTheme, D: DataProvider>(
    f: &mut Frame,
    area: Rect,
    editor: &EditorCore<D>,
    theme: &T,
    opts: CanvasDisplayOptions,
) -> Option<Rect> {
    render_canvas_with_options_inner(f, area, editor, theme, opts, false)
}

fn render_canvas_with_options_inner<T: CanvasTheme, D: DataProvider>(
    f: &mut Frame,
    area: Rect,
    editor: &EditorCore<D>,
    theme: &T,
    opts: CanvasDisplayOptions,
    draw_cursor: bool,
) -> Option<Rect> {
    let highlight_state = convert_selection_to_highlight(editor.ui_state().selection_state());

    #[cfg(feature = "suggestions")]
    let active_completion = if editor.ui_state().is_suggestions_active()
        && editor.ui_state().suggestions.active_field == Some(editor.ui_state().current_field())
    {
        editor.ui_state().suggestions.completion_text.clone()
    } else {
        None
    };
    #[cfg(not(feature = "suggestions"))]
    let active_completion: Option<String> = None;

    render_canvas_with_highlight_and_options(
        f,
        area,
        editor,
        theme,
        &highlight_state,
        active_completion,
        opts,
        draw_cursor,
    )
}

fn render_canvas_with_highlight_and_options<T: CanvasTheme, D: DataProvider>(
    f: &mut Frame,
    area: Rect,
    editor: &EditorCore<D>,
    theme: &T,
    highlight_state: &HighlightState,
    active_completion: Option<String>,
    opts: CanvasDisplayOptions,
    draw_cursor: bool,
) -> Option<Rect> {
    let ui_state = editor.ui_state();
    let data_provider = editor.data_provider();

    let field_count = data_provider.field_count();
    let mut fields: Vec<&str> = Vec::with_capacity(field_count);
    let mut inputs: Vec<String> = Vec::with_capacity(field_count);
    let mut field_max_input_widths: Vec<Option<u16>> = Vec::with_capacity(field_count);

    for i in 0..field_count {
        fields.push(data_provider.field_name(i));
        field_max_input_widths.push(data_provider.max_input_width(i));
        #[cfg(feature = "validation")]
        {
            inputs.push(editor.display_text_for_field(i));
        }
        #[cfg(not(feature = "validation"))]
        {
            inputs.push(data_provider.field_value(i).to_string());
        }
    }

    let current_field_idx = ui_state.current_field();

    #[cfg(feature = "validation-diagnostics")]
    let field_diagnostics = (0..field_count)
        .map(|field_index| {
            let mut diagnostics = editor
                .validation_diagnostics(field_index)
                .into_iter()
                .map(|diagnostic| RenderDiagnostic {
                    severity: match diagnostic.severity {
                        crate::diagnostics::ValidationSeverity::Warning => {
                            RenderDiagnosticSeverity::Warning
                        }
                        crate::diagnostics::ValidationSeverity::Error => {
                            RenderDiagnosticSeverity::Error
                        }
                    },
                    message: diagnostic.message,
                })
                .collect::<Vec<_>>();
            diagnostics.sort_by_key(|diagnostic| diagnostic.severity.rank());
            diagnostics
        })
        .collect::<Vec<_>>();
    #[cfg(not(feature = "validation-diagnostics"))]
    let field_diagnostics: Vec<Vec<RenderDiagnostic>> = vec![Vec::new(); field_count];

    #[cfg(all(feature = "field-wrap", feature = "validation"))]
    let active_at_character_limit = editor.cursor_position()
            == data_provider.field_value(current_field_idx).chars().count()
        && ui_state
            .validation_state()
            .get_field_config(current_field_idx)
            .and_then(|cfg| cfg.character_limits.as_ref())
            .and_then(|limits| {
                limits.max_length().map(|max| {
                    crate::validation::limits::count_text(
                        data_provider.field_value(current_field_idx),
                        limits.count_mode(),
                    ) >= max
                })
            })
            .unwrap_or(false);
    #[cfg(all(feature = "field-wrap", not(feature = "validation")))]
    let active_at_character_limit = false;

    render_canvas_fields_with_options(
        f,
        area,
        &fields,
        &field_max_input_widths,
        &current_field_idx,
        &inputs,
        &field_diagnostics,
        theme,
        highlight_state,
        editor.display_cursor_position(),
        editor.mode(),
        #[cfg(feature = "validation")]
        |field_idx| editor.display_text_for_field(field_idx),
        #[cfg(not(feature = "validation"))]
        |field_idx| data_provider.field_value(field_idx).to_string(),
        #[cfg(feature = "validation")]
        |field_idx| {
            editor
                .ui_state()
                .validation_state()
                .get_field_config(field_idx)
                .map(|cfg| cfg.custom_formatter.is_some() || cfg.display_mask.is_some())
                .unwrap_or(false)
        },
        #[cfg(not(feature = "validation"))]
        |_field_idx| false,
        active_completion,
        opts,
        draw_cursor,
        #[cfg(feature = "field-wrap")]
        active_at_character_limit,
        #[cfg(feature = "field-wrap")]
        &ui_state.field_wrap_widths,
    )
}

fn convert_selection_to_highlight(
    selection: &crate::canvas::state::SelectionState,
) -> HighlightState {
    use crate::canvas::state::SelectionState;

    match selection {
        SelectionState::None => HighlightState::Off,
        SelectionState::Characterwise { anchor } => {
            HighlightState::Characterwise { anchor: *anchor }
        }
        SelectionState::Linewise { anchor_field } => HighlightState::Linewise {
            anchor_line: *anchor_field,
        },
    }
}

/// Core canvas field rendering with options
fn render_canvas_fields_with_options<T: CanvasTheme, F1, F2>(
    f: &mut Frame,
    area: Rect,
    fields: &[&str],
    field_max_input_widths: &[Option<u16>],
    current_field_idx: &usize,
    inputs: &[String],
    field_diagnostics: &[Vec<RenderDiagnostic>],
    theme: &T,
    highlight_state: &HighlightState,
    current_cursor_pos: usize,
    current_mode: AppMode,
    get_display_value: F1,
    has_display_override: F2,
    active_completion: Option<String>,
    opts: CanvasDisplayOptions,
    draw_cursor: bool,
    #[cfg(feature = "field-wrap")] active_at_character_limit: bool,
    #[cfg(feature = "field-wrap")] wrap_width_sink: &std::cell::RefCell<Vec<Option<u16>>>,
) -> Option<Rect>
where
    F1: Fn(usize) -> String,
    F2: Fn(usize) -> bool,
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
        && opts
            .row_wrap
            .map_or(true, |row_wrap| row_wrap(*current_field_idx));

    // Publish every field's wrap width so vertical navigation can move
    // through a wrapped field's visual rows and pick the right visual row
    // when entering one.
    #[cfg(feature = "field-wrap")]
    {
        let mut widths = wrap_width_sink.borrow_mut();
        widths.clear();
        widths.extend((0..inputs.len()).map(|i| {
            let wraps = opts.wrap_active_field && opts.row_wrap.map_or(true, |row_wrap| row_wrap(i));
            let row_available_input_width = if field_diagnostics
                .get(i)
                .is_some_and(|items| !items.is_empty())
            {
                available_input_width.saturating_sub(1)
            } else {
                available_input_width
            };
            wraps.then(|| {
                let width = opts.input_width_for_row(
                    i,
                    row_available_input_width,
                    field_max_input_widths.get(i).copied().flatten(),
                );
                if i == *current_field_idx && active_at_character_limit {
                    width.saturating_add(1).min(row_available_input_width)
                } else {
                    width
                }
            })
        }));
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
            *current_field_idx,
            row_available_input_width,
            field_max_input_widths
                .get(*current_field_idx)
                .copied()
                .flatten(),
        );
        Some(if active_at_character_limit {
            width.saturating_add(1).min(row_available_input_width)
        } else {
            width
        })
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
        let (cursor_row, _) =
            crate::gui_utils::wrapped_cursor_position(&text, current_cursor_pos, wrap_width);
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
            i,
            row_available_input_width,
            field_max_input_widths.get(i).copied().flatten(),
        );
        let input_width = if is_active && active_at_character_limit {
            configured_input_width
                .saturating_add(1)
                .min(row_available_input_width)
        } else {
            configured_input_width
        };
        let input_row = Rect {
            x: area.x + label_width,
            y: row_y,
            width: input_width,
            height: row_height.min(area.bottom() - row_y),
        };
        let inner_width = input_row.width;

        if field_diagnostics.get(i).is_some_and(|items| !items.is_empty())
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
            let line = match highlight_state {
                HighlightState::Off => {
                    if draw_cursor {
                        active_line_with_cursor(
                            &typed_text,
                            active_completion.as_deref(),
                            current_cursor_pos,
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
                }
                _ => apply_highlighting(
                    &typed_text,
                    i,
                    current_field_idx,
                    current_cursor_pos,
                    highlight_state,
                    theme,
                    is_active,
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

            let (cursor_row, cursor_col) = crate::gui_utils::wrapped_cursor_position(
                &typed_text,
                current_cursor_pos,
                inner_width,
            );
            let cursor_x = input_row.x.saturating_add(cursor_col);
            let cursor_y = input_row.y.saturating_add(cursor_row);
            if draw_cursor {
                if cursor_x < input_row.right() && cursor_y < input_row.bottom() {
                    if let Some(cell) = f.buffer_mut().cell_mut((cursor_x, cursor_y)) {
                        let has_completion = active_completion
                            .as_deref()
                            .is_some_and(|completion| !completion.is_empty());
                        if current_cursor_pos >= typed_text.chars().count() && !has_completion {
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

        let line = match highlight_state {
            HighlightState::Characterwise { .. } | HighlightState::Linewise { .. } => {
                let highlighted = apply_highlighting(
                    &typed_text,
                    i,
                    current_field_idx,
                    current_cursor_pos,
                    highlight_state,
                    theme,
                    is_active,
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
                            let (l, hs, left_cols) = render_active_line_with_indicator(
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
                        clip_with_indicator_line(
                            &typed_text,
                            inner_width,
                            ind,
                            theme.input(),
                        )
                    }
                }

                OverflowMode::Wrap => {
                    if is_active {
                        if draw_cursor {
                            active_line_with_cursor(
                                &typed_text,
                                active_completion.as_deref(),
                                current_cursor_pos,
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

        // Revert form-field background: remove this paragraph base style.
        let mut p = Paragraph::new(line)
            .style(active_text_style(theme))
            .alignment(Alignment::Left);

        if matches!(opts.overflow, OverflowMode::Wrap) {
            p = p.wrap(Wrap { trim: false });
        }

        f.render_widget(p, input_row);

        if is_active {
            active_field_input_rect = Some(input_row);
        }

        if is_active && draw_cursor {
            let (cursor_x, cursor_y) = cursor_position_scrolled(
                input_row,
                &typed_text,
                current_cursor_pos,
                has_display_override(i),
                h_scroll_for_cursor,
                left_offset_for_cursor,
            );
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
                    if current_cursor_pos >= typed_text.chars().count() && !has_completion {
                        cell.set_symbol(" ");
                    }
                    cell.set_style(cursor_style_for_mode(current_mode, theme));
                }
            }
        } else if is_active {
            let (cursor_x, cursor_y) = cursor_position_scrolled(
                input_row,
                &typed_text,
                current_cursor_pos,
                has_display_override(i),
                h_scroll_for_cursor,
                left_offset_for_cursor,
            );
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

fn render_cursorline_row<T: CanvasTheme>(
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
fn render_field_labels<T: CanvasTheme>(
    f: &mut Frame,
    area: Rect,
    label_width: u16,
    fields: &[&str],
    current_field_idx: usize,
    active_extra_rows: u16,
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
            theme.label()
        };
        let label = Paragraph::new(Line::from(Span::styled(
            clipped_label,
            label_style,
        )));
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

/// Apply highlighting based on highlight state
fn apply_highlighting<'a, T: CanvasTheme>(
    text: &'a str,
    field_index: usize,
    current_field_idx: &usize,
    current_cursor_pos: usize,
    highlight_state: &HighlightState,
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
            theme,
            is_active,
        ),
        HighlightState::Linewise { anchor_line } => apply_linewise_highlighting(
            text,
            field_index,
            current_field_idx,
            anchor_line,
            theme,
            is_active,
        ),
    }
}

/// Apply characterwise highlighting.
fn apply_characterwise_highlighting<'a, T: CanvasTheme>(
    text: &'a str,
    text_len: usize,
    field_index: usize,
    current_field_idx: &usize,
    current_cursor_pos: usize,
    anchor: &(usize, usize),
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

            let before: String = text.chars().take(clamped_start).collect();
            let highlighted: String = text
                .chars()
                .skip(clamped_start)
                .take(clamped_end.saturating_sub(clamped_start) + 1)
                .collect();
            let after: String = text.chars().skip(clamped_end + 1).collect();

            Line::from(vec![
                Span::styled(before, normal_style),
                Span::styled(highlighted, highlight_style),
                Span::styled(after, normal_style),
            ])
        } else if field_index == anchor_field {
            if anchor_field < *current_field_idx {
                let clamped_start = anchor_char.min(text_len);
                let before: String = text.chars().take(clamped_start).collect();
                let highlighted: String = text.chars().skip(clamped_start).collect();

                Line::from(vec![
                    Span::styled(before, normal_style),
                    Span::styled(highlighted, highlight_style),
                ])
            } else {
                let clamped_end = anchor_char.min(text_len);
                let highlighted: String = text.chars().take(clamped_end + 1).collect();
                let after: String = text.chars().skip(clamped_end + 1).collect();

                Line::from(vec![
                    Span::styled(highlighted, highlight_style),
                    Span::styled(after, normal_style),
                ])
            }
        } else if field_index == *current_field_idx {
            if anchor_field < *current_field_idx {
                let clamped_end = current_cursor_pos.min(text_len);
                let highlighted: String = text.chars().take(clamped_end + 1).collect();
                let after: String = text.chars().skip(clamped_end + 1).collect();

                Line::from(vec![
                    Span::styled(highlighted, highlight_style),
                    Span::styled(after, normal_style),
                ])
            } else {
                let clamped_start = current_cursor_pos.min(text_len);
                let before: String = text.chars().take(clamped_start).collect();
                let highlighted: String = text.chars().skip(clamped_start).collect();

                Line::from(vec![
                    Span::styled(before, normal_style),
                    Span::styled(highlighted, highlight_style),
                ])
            }
        } else {
            Line::from(Span::styled(text, highlight_style))
        }
    } else {
        Line::from(Span::styled(text, normal_style))
    }
}

/// Apply linewise highlighting.
fn apply_linewise_highlighting<'a, T: CanvasTheme>(
    text: &'a str,
    field_index: usize,
    current_field_idx: &usize,
    anchor_line: &usize,
    theme: &T,
    _is_active: bool,
) -> Line<'a> {
    let start_field = min(*anchor_line, *current_field_idx);
    let end_field = max(*anchor_line, *current_field_idx);

    let highlight_style = theme.selection();

    let normal_style = theme.input();

    if field_index >= start_field && field_index <= end_field {
        Line::from(Span::styled(text, highlight_style))
    } else {
        Line::from(Span::styled(text, normal_style))
    }
}

/// Calculate cursor position (x clamp only; no Y offset with wrap in this version)
fn cursor_position_scrolled(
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

pub fn render_canvas_default<D: DataProvider>(
    f: &mut Frame,
    area: Rect,
    editor: &EditorCore<D>,
) -> Option<Rect> {
    let theme = DefaultCanvasTheme;
    render_canvas(f, area, editor, &theme)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend, style::Color};

    struct Provider {
        values: Vec<String>,
        max_widths: Vec<Option<u16>>,
        #[cfg(feature = "validation-diagnostics")]
        validations: Vec<Option<crate::validation::ValidationConfig>>,
    }

    impl Provider {
        fn new(values: &[&str]) -> Self {
            Self {
                values: values.iter().map(|value| value.to_string()).collect(),
                max_widths: vec![None; values.len()],
                #[cfg(feature = "validation-diagnostics")]
                validations: vec![None; values.len()],
            }
        }

        fn with_max_widths(values: &[&str], max_widths: &[Option<u16>]) -> Self {
            Self {
                values: values.iter().map(|value| value.to_string()).collect(),
                max_widths: max_widths.to_vec(),
                #[cfg(feature = "validation-diagnostics")]
                validations: vec![None; values.len()],
            }
        }

        #[cfg(feature = "validation-diagnostics")]
        fn with_validations(
            values: &[&str],
            max_widths: &[Option<u16>],
            validations: Vec<Option<crate::validation::ValidationConfig>>,
        ) -> Self {
            Self {
                values: values.iter().map(|value| value.to_string()).collect(),
                max_widths: max_widths.to_vec(),
                validations,
            }
        }
    }

    impl DataProvider for Provider {
        fn field_count(&self) -> usize {
            self.values.len()
        }

        fn field_name(&self, index: usize) -> &str {
            match index {
                0 => "first",
                1 => "second",
                _ => "",
            }
        }

        fn field_value(&self, index: usize) -> &str {
            &self.values[index]
        }

        fn max_input_width(&self, index: usize) -> Option<u16> {
            self.max_widths.get(index).copied().flatten()
        }

        fn set_field_value(&mut self, index: usize, value: String) {
            self.values[index] = value;
        }

        #[cfg(feature = "validation")]
        fn validation_config(
            &self,
            index: usize,
        ) -> Option<crate::validation::ValidationConfig> {
            #[cfg(feature = "validation-diagnostics")]
            {
                return self.validations.get(index).cloned().flatten();
            }

            #[cfg(not(feature = "validation-diagnostics"))]
            {
                let _ = index;
                None
            }
        }
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn invalid_active_field_renders_marker_and_inline_message() {
        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_max_length(3)
            .build();
        let editor = EditorCore::new(Provider::with_validations(
            &["abcdef", "beta"],
            &[Some(3), None],
            vec![Some(validation), None],
        ));

        let backend = TestBackend::new(50, 5);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        #[cfg(feature = "field-wrap")]
                        wrap_active_field: false,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(9, 0)].symbol(), "$");
        assert_eq!(buffer[(10, 0)].symbol(), "●");
        assert_eq!(buffer[(10, 0)].fg, Color::Red);
        assert_eq!(buffer[(7, 1)].symbol(), "╰");
        assert_eq!(buffer[(10, 1)].symbol(), "C");
        assert_eq!(buffer[(10, 1)].fg, Color::Red);
        assert_eq!(buffer[(0, 2)].symbol(), "s");
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn diagnostics_collapse_to_marker_when_cursor_leaves_field() {
        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_max_length(3)
            .build();
        let mut editor = EditorCore::new(Provider::with_validations(
            &["abcdef", "beta"],
            &[Some(3), None],
            vec![Some(validation), None],
        ));
        editor.transition_to_field(1).unwrap();

        let backend = TestBackend::new(50, 4);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        #[cfg(feature = "field-wrap")]
                        wrap_active_field: false,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(10, 0)].symbol(), "●");
        assert_eq!(buffer[(0, 1)].symbol(), "s");
        assert_ne!(buffer[(7, 1)].symbol(), "└");
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn inactive_field_shows_inline_message_with_ellipsis() {
        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_max_length(30)
            .build();
        let mut editor = EditorCore::new(Provider::with_validations(
            &["abc", "beta"],
            &[Some(3), None],
            vec![Some(validation), None],
        ));
        editor.transition_to_field(1).unwrap();
        editor.report_diagnostic(
            0,
            crate::diagnostics::ValidationSeverity::Error,
            "Server rejected value",
        );

        let backend = TestBackend::new(30, 4);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        #[cfg(feature = "field-wrap")]
                        wrap_active_field: false,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(10, 0)].symbol(), "●");
        assert_eq!(buffer[(10, 0)].fg, Color::Red);
        // "Server rejected value" starts after "● " and overflows the row,
        // so the last cell must hold the ellipsis.
        assert_eq!(buffer[(12, 0)].symbol(), "S");
        assert_eq!(buffer[(12, 0)].fg, Color::Red);
        assert_eq!(buffer[(29, 0)].symbol(), "…");
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn inactive_field_shows_warning_message_when_no_errors() {
        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_max_length(30)
            .build();
        let mut editor = EditorCore::new(Provider::with_validations(
            &["abc", "beta"],
            &[Some(3), None],
            vec![Some(validation), None],
        ));
        editor.transition_to_field(1).unwrap();
        editor.report_diagnostic(
            0,
            crate::diagnostics::ValidationSeverity::Warning,
            "Check this value",
        );

        let backend = TestBackend::new(40, 4);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        #[cfg(feature = "field-wrap")]
                        wrap_active_field: false,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(10, 0)].symbol(), "●");
        assert_eq!(buffer[(10, 0)].fg, Color::Yellow);
        assert_eq!(buffer[(12, 0)].symbol(), "C");
        assert_eq!(buffer[(12, 0)].fg, Color::Yellow);
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn marker_reserves_last_cell_for_unbounded_input_width() {
        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_character_limits(crate::validation::CharacterLimits::new_min(3))
            .build();
        let editor = EditorCore::new(Provider::with_validations(
            &["", "beta"],
            &[None, None],
            vec![Some(validation), None],
        ));

        let backend = TestBackend::new(20, 4);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        #[cfg(feature = "field-wrap")]
                        wrap_active_field: false,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let marker = &terminal.backend().buffer()[(19, 0)];
        assert_eq!(marker.symbol(), "●");
        assert_eq!(marker.fg, Color::Red);
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn each_diagnostic_uses_its_own_row() {
        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_max_length(3)
            .with_external_validation_enabled(true)
            .build();
        let mut editor = EditorCore::new(Provider::with_validations(
            &["abcdef", "beta"],
            &[Some(3), None],
            vec![Some(validation), None],
        ));
        editor.set_external_validation(
            0,
            crate::validation::ExternalValidationState::Warning {
                message: "Server warning".to_string(),
            },
        );

        let backend = TestBackend::new(50, 6);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        #[cfg(feature = "field-wrap")]
                        wrap_active_field: false,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(7, 1)].symbol(), "├");
        assert_eq!(buffer[(7, 1)].fg, Color::Red);
        assert_eq!(buffer[(10, 1)].fg, Color::Red);
        assert_eq!(buffer[(7, 2)].symbol(), "╰");
        assert_eq!(buffer[(7, 2)].fg, Color::Yellow);
        assert_eq!(buffer[(10, 2)].fg, Color::Yellow);
        assert_eq!(buffer[(0, 3)].symbol(), "s");
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn validation_diagnostics_do_not_restrict_typing_or_field_switching() {
        use crate::canvas::actions::CanvasAction;

        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_character_limits(crate::validation::CharacterLimits::new_range(5, 6))
            .build();
        let mut editor = EditorCore::new(Provider::with_validations(
            &["", "beta"],
            &[Some(6), None],
            vec![Some(validation), None],
        ));
        let _ = editor.execute(CanvasAction::EnterEditModeAfter);
        for ch in "x".repeat(200).chars() {
            let _ = editor.execute(CanvasAction::InsertChar(ch));
        }

        assert_eq!(editor.data_provider().field_value(0).chars().count(), 200);
        assert_eq!(editor.validation_diagnostics(0).len(), 1);

        editor.set_current_field_value("abc".to_string());
        assert!(editor.transition_to_field(1).is_ok());
        assert_eq!(editor.current_field(), 1);
    }

    #[cfg(feature = "validation-diagnostics")]
    #[test]
    fn external_diagnostics_are_hidden_when_their_field_value_changes() {
        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_external_validation_enabled(true)
            .build();
        let mut editor = EditorCore::new(Provider::with_validations(
            &["before"],
            &[None],
            vec![Some(validation)],
        ));

        editor.set_external_validation(
            0,
            crate::validation::ExternalValidationState::Warning {
                message: "Server warning".to_string(),
            },
        );
        assert_eq!(editor.validation_diagnostics(0).len(), 1);

        editor.set_current_field_value("after".to_string());
        assert!(editor.validation_diagnostics(0).is_empty());
    }

    #[test]
    fn diag_probe() {
        use crate::canvas::actions::CanvasAction;
        let text = std::env::var("DIAG_TEXT").unwrap_or_else(|_| "LUBOVNA".to_string());
        let iw: u16 = std::env::var("DIAG_IW").ok().and_then(|s| s.parse().ok()).unwrap_or(7);
        let sel = std::env::var("DIAG_SEL").is_ok();
        let n = text.chars().count();
        println!("text='{text}' len={n} iw={iw} sel={sel} ({})",
            if iw >= n as u16 { "FITS" } else { "OVERFLOW" });
        let mut editor = EditorCore::new(Provider::new(&[text.as_str(), "beta"]));
        editor.set_keybinding_preset(crate::keybindings::BuiltinCanvasKeybindingPreset::Helix);
        if sel {
            let _ = editor.execute(CanvasAction::EnterHighlightMode);
        }
        for step in 0..(n + 3) {
            let backend = TestBackend::new(40, 4);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|frame| {
                    render_canvas_with_options(
                        frame,
                        frame.area(),
                        &editor,
                        &DefaultCanvasTheme,
                        CanvasDisplayOptions {
                            max_label_width: 8,
                            max_input_width: Some(iw),
                            row_input_width: None,
                            ..Default::default()
                        },
                    );
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            let mut syms = String::new();
            let mut marks = String::new();
            for x in 7..(7 + iw) {
                let cell = &buffer[(x, 0)];
                syms.push_str(cell.symbol());
                let m = match (cell.bg, cell.fg) {
                    (Color::Blue, Color::Yellow) => 'S',
                    (_, Color::Black) => 'C',
                    _ => '.',
                };
                marks.push(m);
            }
            let sc: Vec<usize> = marks.char_indices().filter(|(_, m)| *m == 'S' || *m == 'C').map(|(i, _)| i).collect();
            let gap = sc.windows(2).any(|w| w[1] != w[0] + 1);
            println!("  step={step:2} raw={} disp={} [{syms}] {marks}{}",
                editor.cursor_position(), editor.display_cursor_position(),
                if gap { "  <<GAP" } else { "" });
            let _ = editor.execute(CanvasAction::MoveRight);
        }
    }

    #[test]
    fn insert_mode_typing_holds_cursor_before_right_edge() {
        use crate::canvas::actions::CanvasAction;

        let inner_width: u16 = 7;
        let field_x: u16 = 7;
        let mut editor = EditorCore::new(Provider::new(&["", "beta"]));
        let _ = editor.execute(CanvasAction::EnterEditModeAfter);

        // Once the cursor would come within the end-of-line scroll margin of the
        // right edge, it must hold position there instead of reaching the edge
        // and snapping back when the text starts overflowing.
        let held_x = field_x + inner_width - 1 - crate::gui_utils::END_RIGHT_PAD;

        for n in 1..=12u16 {
            let _ = editor.execute(CanvasAction::InsertChar('x'));

            let backend = TestBackend::new(20, 4);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|frame| {
                    render_canvas_with_options(
                        frame,
                        frame.area(),
                        &editor,
                        &DefaultCanvasTheme,
                        CanvasDisplayOptions {
                            max_label_width: 8,
                            max_input_width: Some(inner_width),
                            row_input_width: None,
                            ..Default::default()
                        },
                    );
                })
                .unwrap();

            let buffer = terminal.backend().buffer();
            let cursor_x = (field_x..field_x + inner_width)
                .find(|&x| {
                    let cell = &buffer[(x, 0)];
                    cell.bg == Color::Green && cell.fg == Color::Black
                })
                .unwrap_or_else(|| panic!("no insert cursor cell found after {n} chars"));

            let expected = (field_x + n).min(held_x);
            assert_eq!(
                cursor_x, expected,
                "cursor at wrong column after typing {n} chars"
            );
        }
    }

    #[cfg(feature = "field-wrap")]
    fn draw_wrapped(
        editor: &EditorCore<Provider>,
        inner_width: u16,
    ) -> ratatui::buffer::Buffer {
        let backend = TestBackend::new(20, 6);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: Some(inner_width),
                        wrap_active_field: true,
                        ..Default::default()
                    },
                );
            })
            .unwrap();
        terminal.backend().buffer().clone()
    }

    #[cfg(all(feature = "field-wrap", feature = "validation-diagnostics"))]
    #[test]
    fn append_after_full_row_places_cursor_after_last_character() {
        use crate::canvas::actions::CanvasAction;

        let inner_width: u16 = 7;
        let field_x: u16 = 7;
        let validation = crate::validation::ValidationConfigBuilder::new()
            .with_max_length(7)
            .build();
        let mut editor = EditorCore::new(Provider::with_validations(
            &["1234567", "beta"],
            &[Some(7), None],
            vec![Some(validation), None],
        ));
        editor.move_line_end();
        assert_eq!(editor.cursor_position(), 6);

        let _ = editor.execute(CanvasAction::EnterEditModeAfter);

        assert_eq!(editor.cursor_position(), 7);
        let buffer = draw_wrapped(&editor, inner_width);
        assert_eq!(buffer[(field_x + 7, 0)].bg, Color::Green);
        assert_eq!(buffer[(0, 1)].symbol(), "s");
    }

    #[cfg(feature = "field-wrap")]
    #[test]
    fn wrap_active_field_expands_while_typing_and_holds_in_normal_mode() {
        use crate::canvas::actions::CanvasAction;

        let inner_width: u16 = 7;
        let field_x: u16 = 7;
        let mut editor = EditorCore::new(Provider::new(&["", "beta"]));
        let _ = editor.execute(CanvasAction::EnterEditModeAfter);
        for _ in 0..10 {
            let _ = editor.execute(CanvasAction::InsertChar('x'));
        }

        // Ten chars in a 7-wide field: 7 on the first row, then a continuation
        // row starting with the "↪ " marker followed by the remaining 3 chars,
        // the cursor cell right after them, and the next field pushed to row 2.
        let buffer = draw_wrapped(&editor, inner_width);
        for x in field_x..field_x + 7 {
            assert_eq!(buffer[(x, 0)].symbol(), "x", "first wrapped row");
        }
        assert_eq!(buffer[(field_x, 1)].symbol(), "↪", "continuation marker");
        assert_eq!(buffer[(field_x + 1, 1)].symbol(), " ");
        for x in field_x + 2..field_x + 5 {
            assert_eq!(buffer[(x, 1)].symbol(), "x", "second wrapped row");
        }
        let cursor_cell = &buffer[(field_x + 5, 1)];
        assert_eq!(cursor_cell.bg, Color::Green, "insert cursor after last char");
        assert_eq!(buffer[(0, 2)].symbol(), "s", "second label shifted down");

        // Leaving insert mode keeps the field expanded: it is still active.
        let _ = editor.execute(CanvasAction::ExitEditMode);
        let buffer = draw_wrapped(&editor, inner_width);
        assert_eq!(buffer[(field_x + 2, 1)].symbol(), "x");
        assert_eq!(buffer[(0, 2)].symbol(), "s", "still expanded in normal mode");
    }

    #[cfg(feature = "field-wrap")]
    #[test]
    fn normal_mode_vertical_moves_walk_wrapped_rows_before_leaving_field() {
        // 17 chars in a 7-wide field: row 0 holds 7, continuation rows hold 5
        // behind the "↪ " marker → visual rows are chars 0..7, 7..12, 12..17.
        let text = "x".repeat(17);
        let mut editor = EditorCore::new(Provider::new(&[text.as_str(), "beta"]));

        // Rendering publishes the active field's wrap width for navigation.
        let _ = draw_wrapped(&editor, 7);

        assert!(editor.move_down(), "first j moves to second visual row");
        assert_eq!(editor.current_field(), 0, "still in the wrapped field");
        assert_eq!(editor.cursor_position(), 7);

        assert!(editor.move_down(), "second j moves to third visual row");
        assert_eq!(editor.current_field(), 0);
        assert_eq!(editor.cursor_position(), 12);

        assert!(editor.move_down(), "third j leaves the field");
        assert_eq!(editor.current_field(), 1, "collapsed and moved to next field");

        assert!(editor.move_up(), "k re-enters the wrapped field");
        assert_eq!(editor.current_field(), 0);
        let _ = draw_wrapped(&editor, 7);
        while editor.cursor_position() > 7 {
            assert!(editor.move_up(), "k walks back up the visual rows");
            assert_eq!(editor.current_field(), 0);
        }
        assert!(editor.move_up(), "k from a middle row stays in the field");
        assert_eq!(editor.current_field(), 0);
    }

    #[cfg(feature = "field-wrap")]
    #[test]
    fn row_wrap_opts_a_field_out_of_wrapping() {
        use crate::canvas::actions::CanvasAction;

        let inner_width: u16 = 7;
        let field_x: u16 = 7;
        let mut editor = EditorCore::new(Provider::new(&["", "beta"]));
        let _ = editor.execute(CanvasAction::EnterEditModeAfter);
        for _ in 0..10 {
            let _ = editor.execute(CanvasAction::InsertChar('x'));
        }

        let backend = TestBackend::new(20, 6);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: Some(inner_width),
                        wrap_active_field: true,
                        row_wrap: Some(|row| row != 0),
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        // Field 0 is opted out: despite overflowing it stays a single scrolled
        // row and the second field keeps its place on row 1.
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 1)].symbol(), "s", "second label not shifted");
        assert_eq!(buffer[(field_x, 1)].symbol(), "b", "second value on row 1");
        assert_ne!(buffer[(field_x, 1)].symbol(), "x", "no wrapped content");
    }

    #[cfg(feature = "field-wrap")]
    #[test]
    fn wrap_collapses_when_cursor_moves_to_another_field() {
        use crate::canvas::actions::CanvasAction;

        let inner_width: u16 = 7;
        let field_x: u16 = 7;
        let mut editor = EditorCore::new(Provider::new(&["", "beta"]));
        let _ = editor.execute(CanvasAction::EnterEditModeAfter);
        for _ in 0..10 {
            let _ = editor.execute(CanvasAction::InsertChar('x'));
        }
        let _ = editor.execute(CanvasAction::ExitEditMode);
        assert!(editor.move_down());

        // The overflowing field is no longer active, so it collapses back to a
        // single clipped row and the second field returns to row 1.
        let buffer = draw_wrapped(&editor, inner_width);
        assert_eq!(buffer[(field_x + 6, 0)].symbol(), "$", "clipped with indicator");
        assert_eq!(buffer[(0, 1)].symbol(), "s", "second label back on row 1");
        assert_eq!(buffer[(field_x, 1)].symbol(), "b", "second value on row 1");
    }

    #[cfg(feature = "field-wrap")]
    #[test]
    fn wrap_active_field_fitting_text_stays_single_row() {
        use crate::canvas::actions::CanvasAction;

        let mut editor = EditorCore::new(Provider::new(&["", "beta"]));
        let _ = editor.execute(CanvasAction::EnterEditModeAfter);
        for _ in 0..3 {
            let _ = editor.execute(CanvasAction::InsertChar('x'));
        }

        let buffer = draw_wrapped(&editor, 7);
        assert_eq!(buffer[(10, 0)].bg, Color::Green, "cursor right after text");
        assert_eq!(buffer[(0, 1)].symbol(), "s", "second label undisturbed");
    }

    #[test]
    fn insert_mode_active_line_uses_direct_cursor_style() {
        let theme = DefaultCanvasTheme;
        let line = active_line_with_cursor("abc", None, 3, AppMode::Ins, &theme);

        let cursor = line.spans.last().unwrap();
        assert_eq!(cursor.content.as_ref(), " ");
        assert_eq!(cursor.style.fg, Some(Color::Black));
        assert_eq!(cursor.style.bg, Some(Color::Green));
    }

    #[test]
    fn current_row_has_cursorline_background_in_normal_mode() {
        let mut editor = EditorCore::new(Provider::new(&["alpha", "beta"]));
        editor.ui_state.current_mode = AppMode::Nor;

        let backend = TestBackend::new(20, 4);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        row_input_width: None,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].bg, Color::DarkGray);
        assert_eq!(buffer[(19, 0)].bg, Color::DarkGray);
        assert_eq!(buffer[(0, 1)].bg, Color::Black);
        assert_eq!(buffer[(8, 1)].bg, Color::DarkGray);
        assert_eq!(buffer[(0, 0)].fg, Color::Yellow);
        assert_eq!(buffer[(0, 1)].fg, Color::White);
        assert_eq!(buffer[(8, 0)].bg, Color::DarkGray);
    }

    #[test]
    fn provider_max_input_width_applies_to_only_matching_row() {
        let editor = EditorCore::new(Provider::with_max_widths(
            &["abcdef", "abcdef"],
            &[Some(3), None],
        ));

        let backend = TestBackend::new(20, 4);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        row_input_width: None,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(7, 0)].symbol(), "a");
        assert_eq!(buffer[(8, 0)].symbol(), "b");
        assert_eq!(buffer[(9, 0)].symbol(), "$");
        assert_eq!(buffer[(10, 0)].symbol(), " ");
        assert_eq!(buffer[(12, 1)].symbol(), "f");
    }

    #[test]
    fn form_selection_background_overrides_active_input_background() {
        let mut editor = EditorCore::new(Provider::new(&["alpha", "beta"]));
        editor.ui_state.current_mode = AppMode::Sel;
        editor.ui_state.selection = crate::canvas::state::SelectionState::Characterwise {
            anchor: (0, 0),
        };
        editor.set_cursor_position(1);

        let backend = TestBackend::new(20, 4);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                render_canvas_with_options(
                    frame,
                    frame.area(),
                    &editor,
                    &DefaultCanvasTheme,
                    CanvasDisplayOptions {
                        max_label_width: 8,
                        max_input_width: None,
                        row_input_width: None,
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(7, 0)].bg, Color::Blue);
        assert_eq!(buffer[(8, 0)].bg, Color::Blue);
        assert_eq!(buffer[(9, 0)].bg, Color::DarkGray);
        assert_eq!(buffer[(19, 0)].bg, Color::DarkGray);
        assert_eq!(buffer[(0, 1)].bg, Color::Black);
        assert_eq!(buffer[(8, 1)].bg, Color::DarkGray);
    }
}
