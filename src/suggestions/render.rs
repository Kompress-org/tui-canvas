// src/suggestions/render.rs
//! Suggestions dropdown rendering helpers.

#[cfg(feature = "gui")]
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    widgets::{Block, List, ListItem, ListState, Paragraph},
};

#[cfg(feature = "gui")]
use crate::canvas::theme::CanvasTheme;
use crate::data_provider::{DataProvider, SuggestionItem};
use crate::editor::EditorCore;

#[cfg(feature = "gui")]
use unicode_width::UnicodeWidthStr;

/// Render suggestions dropdown for an editor core - call this AFTER rendering canvas
#[cfg(feature = "gui")]
pub fn render_suggestions_dropdown<T: CanvasTheme, D: DataProvider>(
    f: &mut Frame,
    frame_area: Rect,
    input_rect: Rect,
    theme: &T,
    editor: &EditorCore<D>,
) {
    let ui_state = editor.ui_state();

    if !ui_state.is_suggestions_active() {
        return;
    }

    if ui_state.suggestions.is_loading {
        render_loading_indicator(f, frame_area, input_rect, theme);
    } else if !editor.suggestions().is_empty() {
        render_suggestions_dropdown_list(
            f,
            frame_area,
            input_rect,
            theme,
            editor.suggestions(),
            editor.suggestion_rows().selected_visible_index(),
        );
    }
}

/// Show loading spinner/text
#[cfg(feature = "gui")]
fn render_loading_indicator<T: CanvasTheme>(
    f: &mut Frame,
    frame_area: Rect,
    input_rect: Rect,
    theme: &T,
) {
    let loading_text = "Loading suggestions...";
    let loading_width = loading_text.width() as u16 + 4; // +4 for borders and padding
    let loading_height = 3;

    let dropdown_area =
        calculate_dropdown_position(input_rect, frame_area, loading_width, loading_height);

    let loading_block = Block::default().style(theme.background());

    let loading_paragraph = Paragraph::new(loading_text)
        .block(loading_block)
        .style(theme.input())
        .alignment(Alignment::Center);

    f.render_widget(loading_paragraph, dropdown_area);
}

/// Show actual suggestions list
#[cfg(feature = "gui")]
fn render_suggestions_dropdown_list<T: CanvasTheme>(
    f: &mut Frame,
    frame_area: Rect,
    input_rect: Rect,
    theme: &T,
    suggestions: &[SuggestionItem],
    selected_index: Option<usize>,
) {
    let display_texts: Vec<&str> = suggestions
        .iter()
        .map(|item| item.display_text.as_str())
        .collect();

    let dropdown_dimensions = calculate_dropdown_dimensions(&display_texts);
    let dropdown_area = calculate_dropdown_position(
        input_rect,
        frame_area,
        dropdown_dimensions.width,
        dropdown_dimensions.height,
    );

    // Background
    let dropdown_block = Block::default().style(theme.background());

    // List items
    let items = create_suggestion_list_items(
        &display_texts,
        selected_index,
        dropdown_dimensions.width,
        theme,
    );

    let list = List::new(items).block(dropdown_block);
    let mut list_state = ListState::default();
    list_state.select(selected_index);

    f.render_stateful_widget(list, dropdown_area, &mut list_state);
}

/// Calculate dropdown size based on suggestions
#[cfg(feature = "gui")]
fn calculate_dropdown_dimensions(display_texts: &[&str]) -> DropdownDimensions {
    let max_width = display_texts
        .iter()
        .map(|text| text.width())
        .max()
        .unwrap_or(0) as u16;

    let horizontal_padding = 2;
    let width = (max_width + horizontal_padding).max(10);
    let height = (display_texts.len() as u16).min(5);

    DropdownDimensions { width, height }
}

/// Position dropdown to stay in bounds
#[cfg(feature = "gui")]
fn calculate_dropdown_position(
    input_rect: Rect,
    frame_area: Rect,
    dropdown_width: u16,
    dropdown_height: u16,
) -> Rect {
    let mut dropdown_area = Rect {
        x: input_rect.x,
        y: input_rect.y + 1, // below input field
        width: dropdown_width,
        height: dropdown_height,
    };

    // Keep in bounds
    if dropdown_area.bottom() > frame_area.height {
        dropdown_area.y = input_rect.y.saturating_sub(dropdown_height);
    }
    if dropdown_area.right() > frame_area.width {
        dropdown_area.x = frame_area.width.saturating_sub(dropdown_width);
    }
    dropdown_area
}

/// Create styled list items
#[cfg(feature = "gui")]
fn create_suggestion_list_items<'a, T: CanvasTheme>(
    display_texts: &'a [&'a str],
    selected_index: Option<usize>,
    dropdown_width: u16,
    theme: &T,
) -> Vec<ListItem<'a>> {
    let available_width = dropdown_width;

    display_texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let is_selected = selected_index == Some(i);
            let text_width = text.width() as u16;
            let padding_needed = available_width.saturating_sub(text_width);
            let padded_text = format!("{}{}", text, " ".repeat(padding_needed as usize));

            ListItem::new(padded_text).style(if is_selected {
                theme.suggestion_selected()
            } else {
                theme.suggestions()
            })
        })
        .collect()
}

/// Helper struct for dropdown dimensions
#[cfg(feature = "gui")]
struct DropdownDimensions {
    width: u16,
    height: u16,
}

#[cfg(all(test, feature = "gui", feature = "suggestions"))]
mod alignment_tests {
    use super::*;
    use crate::canvas::theme::DefaultCanvasTheme;
    use crate::data_provider::SuggestionItem;
    use crate::AppMode;
    use crate::form::render::render_canvas_with_options;
    use crate::form::CanvasDisplayOptions;
    use ratatui::{Terminal, backend::TestBackend};

    struct Provider {
        values: Vec<String>,
    }
    impl DataProvider for Provider {
        fn field_count(&self) -> usize {
            self.values.len()
        }
        fn field_name(&self, _index: usize) -> &str {
            ""
        }
        fn field_value(&self, index: usize) -> &str {
            &self.values[index]
        }
        fn set_field_value(&mut self, index: usize, value: String) {
            self.values[index] = value;
        }
        fn supports_suggestions(&self, _index: usize) -> bool {
            true
        }
    }

    fn first_text_col(buffer: &ratatui::buffer::Buffer, y: u16, width: u16) -> Option<u16> {
        (0..width).find(|&x| buffer[(x, y)].symbol().trim() != "")
    }

    /// With an empty field and an inline completion, the ghost completion text
    /// on the input row must start at the same column as the suggestions
    /// dropdown below it. Regression test for the "dropdown shifted one column"
    /// bug where the cursor cell pushed the completion one column to the right.
    #[test]
    fn dropdown_x_matches_input_completion_x() {
        let mut editor = EditorCore::new(Provider {
            values: vec![String::new()],
        });
        editor.ui_state.current_mode = AppMode::Ins;
        editor.open_suggestions(0);
        editor.apply_suggestions(vec![
            SuggestionItem::new("admin", "admin"),
            SuggestionItem::new("moderator", "moderator"),
        ]);

        let backend = TestBackend::new(30, 6);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut input_rect = None;
        terminal
            .draw(|f| {
                let opts = CanvasDisplayOptions {
                    max_input_width: None,
                    ..Default::default()
                };
                let rect =
                    render_canvas_with_options(f, f.area(), &editor, &DefaultCanvasTheme, opts)
                        .expect("active input rect");
                render_suggestions_dropdown(f, f.area(), rect, &DefaultCanvasTheme, &editor);
                input_rect = Some(rect);
            })
            .unwrap();

        let input_rect = input_rect.unwrap();
        let buffer = terminal.backend().buffer();

        let input_text_col = first_text_col(buffer, 0, 30);
        let dropdown_col = first_text_col(buffer, 1, 30);

        assert_eq!(
            input_text_col,
            Some(input_rect.x),
            "input completion should start at the field text column",
        );
        assert_eq!(
            input_text_col, dropdown_col,
            "dropdown must line up with the input completion text",
        );
    }
}
