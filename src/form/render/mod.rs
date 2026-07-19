// src/form/render/mod.rs
//! Canvas GUI rendering, split by stage: `options` (display options),
//! `diagnostics` (inline validation diagnostics), `text` (clipping/label
//! helpers), `active_line` (active-row rendering), `fields` (the field grid),
//! `highlight` (selection highlighting), and `cursor` (cursor placement).

mod active_line;
mod cursor;
mod diagnostics;
mod fields;
mod highlight;
mod options;
mod text;

#[cfg(test)]
mod tests;

pub use options::{CanvasDisplayOptions, OverflowMode};
use active_line::*;
use cursor::*;
use diagnostics::*;
use fields::*;
use highlight::*;
use text::*;


use ratatui::{
    Frame,
    layout::Rect,
    widgets::Block,
};

use crate::canvas::modes::HighlightState;
use crate::canvas::theme::{CanvasTheme, DefaultCanvasTheme};
use crate::data_provider::DataProvider;
use crate::editor::EditorCore;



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
    let highlight_state =
        convert_selection_to_highlight(editor, editor.ui_state().selection_state());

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
    let visible_fields = editor.visible_fields().collect::<Vec<_>>();
    let visible_field_count = visible_fields.len();
    let mut fields: Vec<&str> = Vec::with_capacity(visible_field_count);
    let mut inputs: Vec<String> = Vec::with_capacity(visible_field_count);
    let mut field_max_input_widths: Vec<Option<u16>> = Vec::with_capacity(visible_field_count);
    let mut field_selectable_positions: Vec<Option<Vec<bool>>> =
        Vec::with_capacity(visible_field_count);

    for &i in &visible_fields {
        fields.push(data_provider.field_name(i));
        let max_input_width = data_provider.max_input_width(i);
        let max_input_width = max_input_width.or_else(|| editor.semantic_input_width(i));
        field_max_input_widths.push(max_input_width);
        inputs.push(editor.display_text_for_field(i));
        let projection = editor.navigation_projection(i);
        field_selectable_positions.push(
            projection
                .has_virtual_cells()
                .then(|| projection.selectable_display_positions()),
        );
    }

    let current_logical_field_idx = ui_state.current_field();
    let current_field_idx = visible_fields
        .iter()
        .position(|field| *field == current_logical_field_idx)
        .unwrap_or_default();

    if visible_fields.is_empty() {
        f.render_widget(Block::default().style(theme.background()), area);
        return None;
    }

    #[cfg(feature = "validation-diagnostics")]
    let field_diagnostics = visible_fields
        .iter()
        .copied()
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
    let field_diagnostics: Vec<Vec<RenderDiagnostic>> = vec![Vec::new(); visible_field_count];

    #[cfg(all(feature = "field-wrap", feature = "validation"))]
    let active_at_character_limit = editor.cursor_position()
        == data_provider
            .field_value(current_logical_field_idx)
            .chars()
            .count()
        && ui_state
            .validation_state()
            .get_field_config(current_logical_field_idx)
            .and_then(|cfg| cfg.character_limits.as_ref())
            .and_then(|limits| {
                limits.max_length().map(|max| {
                    crate::validation::limits::count_text(
                        data_provider.field_value(current_logical_field_idx),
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
        &field_selectable_positions,
        &field_diagnostics,
        &visible_fields,
        field_count,
        theme,
        highlight_state,
        editor.display_cursor_position(),
        editor.mode(),
        |field_idx| editor.display_text_for_field(visible_fields[field_idx]),
        #[cfg(feature = "validation")]
        |field_idx| {
            editor
                .ui_state()
                .validation_state()
                .get_field_config(visible_fields[field_idx])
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

fn convert_selection_to_highlight<D: DataProvider>(
    editor: &EditorCore<D>,
    selection: &crate::canvas::state::SelectionState,
) -> HighlightState {
    use crate::canvas::state::SelectionState;

    match selection {
        SelectionState::None => HighlightState::Off,
        SelectionState::Characterwise { anchor } => HighlightState::Characterwise {
            anchor: (
                editor.visible_position(anchor.0).unwrap_or_default(),
                editor.display_position_for_field(anchor.0, anchor.1),
            ),
        },
        SelectionState::Linewise { anchor_field } => HighlightState::Linewise {
            anchor_line: editor.visible_position(*anchor_field).unwrap_or_default(),
        },
    }
}

pub fn render_canvas_default<D: DataProvider>(
    f: &mut Frame,
    area: Rect,
    editor: &EditorCore<D>,
) -> Option<Rect> {
    let theme = DefaultCanvasTheme;
    render_canvas(f, area, editor, &theme)
}
