// src/editor/multicursor/tests/rendering.rs

use super::*;
use crate::canvas::theme::{CanvasTheme, DefaultCanvasTheme};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Color};

fn cyan_cells(buffer: &Buffer, row: u16) -> Vec<(u16, String)> {
    (0..buffer.area.width)
        .filter(|x| buffer[(*x, row)].bg == Color::Cyan)
        .map(|x| (x, buffer[(x, row)].symbol().to_string()))
        .collect()
}

fn x_of(buffer: &Buffer, row: u16, symbol: &str) -> u16 {
    (0..buffer.area.width)
        .find(|x| buffer[(*x, row)].symbol() == symbol)
        .unwrap_or_else(|| panic!("{symbol} not on row {row}"))
}

fn draw_form<D: DataProvider>(form: &TextFormState<D>) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(30, 4)).unwrap();
    terminal
        .draw(|frame| {
            crate::form::render::render_canvas(frame, frame.area(), form, &DefaultCanvasTheme);
        })
        .unwrap();
    terminal.backend().buffer().clone()
}

#[test]
fn theme_has_distinct_secondary_styles() {
    let theme = DefaultCanvasTheme;
    assert_eq!(theme.secondary_cursor().bg, Some(Color::Cyan));
    assert_ne!(theme.secondary_selection(), theme.selection());
}

#[test]
fn form_paints_secondary_cursor_on_its_field() {
    let mut form = form(&["abc", "def"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "lC");
    let buffer = draw_form(&form);
    let a = x_of(&buffer, 0, "a");
    assert_eq!(cyan_cells(&buffer, 0), [(a + 1, "b".to_string())]);
    // The primary (field 1) keeps the canvas cursor, not the secondary style.
    assert!(cyan_cells(&buffer, 1).is_empty());

    // In insert mode a secondary cursor past the end is a blank cell.
    press_form(&mut form, "A");
    let buffer = draw_form(&form);
    assert_eq!(cyan_cells(&buffer, 0), [(a + 3, " ".to_string())]);
}

#[test]
fn form_paints_secondary_selections() {
    let mut form = form(&["foo bar foo"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "%sfoo<ret>");
    let buffer = draw_form(&form);
    // The label ("field") also has an "f"; locate the input by its "r".
    let f = x_of(&buffer, 0, "r") - 6;
    let blue: Vec<u16> = (0..buffer.area.width)
        .filter(|x| buffer[(*x, 0)].bg == Color::Blue && buffer[(*x, 0)].fg == Color::White)
        .collect();
    // The secondary ("foo" at 8..11) is selected up to its head, which
    // gets the secondary cursor style.
    assert_eq!(blue, [f + 8, f + 9]);
    assert_eq!(cyan_cells(&buffer, 0), [(f + 10, "o".to_string())]);
}

#[test]
fn form_scrolled_secondary_cells_align_with_wide_glyphs_and_indicators() {
    use crate::form::render::{CanvasDisplayOptions, render_canvas_with_options};
    let mut form = form(&["a界bcdef"], BuiltinCanvasKeybindingPreset::Helix);
    seed(
        &mut form.core,
        &[((0, 1), (0, 1)), ((0, 2), (0, 2)), ((0, 3), (0, 4))],
        1,
    );
    let mut terminal = Terminal::new(TestBackend::new(30, 2)).unwrap();
    let mut input = None;
    terminal
        .draw(|frame| {
            input = render_canvas_with_options(
                frame,
                frame.area(),
                form.core(),
                &DefaultCanvasTheme,
                CanvasDisplayOptions {
                    max_input_width: Some(7),
                    ..Default::default()
                },
            );
        })
        .unwrap();
    let input = input.unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(
        cyan_cells(buffer, 0),
        [(input.x + 1, "界".into()), (input.x + 5, "d".into())]
    );
    assert_eq!(buffer[(input.x + 4, 0)].bg, Color::Blue);
    assert_eq!(buffer[(input.x + 6, 0)].symbol(), "$");
}

#[cfg(feature = "validation")]
#[test]
fn form_secondary_cursor_respects_display_masks() {
    let mut form = form(&["1234", "5678"], BuiltinCanvasKeybindingPreset::Helix);
    form.set_field_validation(
        0,
        crate::validation::ValidationConfigBuilder::new()
            .with_display_mask(crate::DisplayMask::new("(##)-##", '#'))
            .build(),
    );
    press_form(&mut form, "lllC");
    assert_eq!(heads(&form.selections()), [(0, 3), (1, 3)]);
    let buffer = draw_form(&form);
    let open = x_of(&buffer, 0, "(");
    // Raw col 3 ('4') is display col 6 in "(12)-34".
    assert_eq!(cyan_cells(&buffer, 0), [(open + 6, "4".to_string())]);
    press_form(&mut form, "A");
    let buffer = draw_form(&form);
    assert_eq!(cyan_cells(&buffer, 0), [(open + 7, " ".to_string())]);
}

#[cfg(feature = "field-wrap")]
#[test]
fn form_wrap_reserves_a_row_for_secondary_eol_after_wide_text() {
    use crate::form::render::{CanvasDisplayOptions, render_canvas_with_options};
    let mut form = form(&["界ab", "next"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "%s界|b<ret>a");
    let mut terminal = Terminal::new(TestBackend::new(30, 5)).unwrap();
    let mut input = None;
    terminal
        .draw(|frame| {
            input = render_canvas_with_options(
                frame,
                frame.area(),
                form.core(),
                &DefaultCanvasTheme,
                CanvasDisplayOptions {
                    wrap_active_field: true,
                    max_input_width: Some(4),
                    ..Default::default()
                },
            );
        })
        .unwrap();
    let input = input.unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(input.height, 2);
    assert_eq!(buffer[(input.x, input.y)].symbol(), "界");
    assert_eq!(
        cyan_cells(buffer, input.y + 1),
        [(input.x + 2, " ".to_string())]
    );
    assert_eq!(buffer[(input.x, input.y + 2)].symbol(), "n");
}

#[test]
fn narrow_and_empty_prompt_rectangles_keep_the_cursor_inside_the_buffer() {
    use crate::editor::{PendingPrompt, PromptKind};
    use ratatui::{layout::Rect, style::Style};
    let prompt = PendingPrompt {
        kind: PromptKind::SelectRegex,
        input: "abc界é".into(),
    };
    let mut buffer = Buffer::empty(Rect::new(4, 5, 4, 2));
    let cursor = Style::default().bg(Color::Green);
    for area in [
        Rect::new(4, 5, 0, 2),
        Rect::new(4, 5, 4, 0),
        Rect::new(0, 0, 1, 1),
    ] {
        crate::gui_utils::render_prompt(&prompt, area, &mut buffer, cursor);
        assert!(buffer.content().iter().all(|cell| cell.bg != Color::Green));
    }
    crate::gui_utils::render_prompt(&prompt, Rect::new(4, 5, 4, 2), &mut buffer, cursor);
    assert_eq!(buffer[(4, 6)].symbol(), "界");
    assert_eq!(buffer[(6, 6)].symbol(), "é");
    assert_eq!(buffer[(7, 6)].bg, Color::Green);
    crate::gui_utils::render_prompt(&prompt, Rect::new(4, 5, 1, 1), &mut buffer, cursor);
    assert_eq!(buffer[(4, 5)].bg, Color::Green);
}

#[test]
fn renderers_accept_zero_width_and_height_with_secondary_cursors_and_prompt() {
    use ratatui::layout::Rect;
    #[cfg(any(feature = "textarea", feature = "textinput"))]
    use ratatui::widgets::StatefulWidget;

    let mut form = form(&["界x", "界y"], BuiltinCanvasKeybindingPreset::Helix);
    press_form(&mut form, "Cs界");
    let mut terminal = Terminal::new(TestBackend::new(8, 3)).unwrap();
    for rect in [
        Rect::new(0, 0, 0, 2),
        Rect::new(0, 0, 3, 0),
        Rect::new(0, 0, 1, 1),
    ] {
        terminal
            .draw(|frame| {
                crate::form::render::render_canvas(frame, rect, form.core(), &DefaultCanvasTheme);
            })
            .unwrap();

        #[cfg(feature = "textarea")]
        {
            use crate::textarea::{TextArea, TextAreaProvider, TextAreaState};
            let mut ta = TextAreaState::<TextAreaProvider>::from_text("界x\n界y");
            ta.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            seed(ta.core_mut(), &[((0, 0), (0, 0)), ((1, 0), (1, 0))], 1);
            let mut buffer = Buffer::empty(rect);
            TextArea::default().render(rect, &mut buffer, &mut ta);
        }
        #[cfg(feature = "textinput")]
        {
            use crate::textinput::{TextInput, TextInputProvider, TextInputState};
            let mut input = TextInputState::<TextInputProvider>::from_text("界界");
            input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            seed(
                &mut input.form.core,
                &[((0, 0), (0, 0)), ((0, 1), (0, 1))],
                1,
            );
            let mut buffer = Buffer::empty(rect);
            TextInput::default().render(rect, &mut buffer, &mut input);
        }
        #[cfg(feature = "syntect")]
        {
            use crate::textarea::highlight::{TextAreaSyntax, TextAreaSyntaxState};
            let mut syntax = TextAreaSyntaxState::from_text("界x\n界y");
            syntax.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            seed(syntax.core_mut(), &[((0, 0), (0, 0)), ((1, 0), (1, 0))], 1);
            let mut buffer = Buffer::empty(rect);
            TextAreaSyntax::default().render(rect, &mut buffer, &mut syntax);
        }
    }
}

#[cfg(feature = "textarea")]
#[test]
fn textarea_paints_secondary_cursors_and_selections() {
    use crate::textarea::{TextArea, TextAreaProvider, TextAreaState};
    use ratatui::widgets::StatefulWidget;

    let mut ta = TextAreaState::<TextAreaProvider>::from_text("abc\nabc\nabc");
    ta.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    for stroke in strokes("CCvl") {
        ta.handle_key_event(crossterm::event::KeyEvent::new(
            stroke.code.to_crossterm(),
            stroke.modifiers.to_crossterm(),
        ));
    }
    let widget = TextArea {
        block: None,
        ..Default::default()
    };
    let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 10, 3));
    widget.render(buffer.area, &mut buffer, &mut ta);
    for row in 0..2 {
        assert_eq!(buffer[(0, row)].bg, Color::Blue, "row {row}");
        assert_eq!(
            cyan_cells(&buffer, row),
            [(1, "b".to_string())],
            "row {row}"
        );
    }
    // The primary (last row) is drawn with the primary selection style.
    assert!(cyan_cells(&buffer, 2).is_empty());

    // Insert mode at line end: the secondary cursors are blank cells.
    for stroke in strokes("<esc>A") {
        ta.handle_key_event(crossterm::event::KeyEvent::new(
            stroke.code.to_crossterm(),
            stroke.modifiers.to_crossterm(),
        ));
    }
    let widget = TextArea {
        block: None,
        ..Default::default()
    };
    let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 10, 3));
    widget.render(buffer.area, &mut buffer, &mut ta);
    assert_eq!(cyan_cells(&buffer, 0), [(3, " ".to_string())]);
}

#[cfg(feature = "textarea")]
#[test]
fn textarea_shows_the_inline_prompt() {
    use crate::textarea::{TextArea, TextAreaProvider, TextAreaState};
    use ratatui::widgets::StatefulWidget;

    let mut ta = TextAreaState::<TextAreaProvider>::from_text("abc\ndef");
    ta.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    for stroke in strokes("%sb") {
        ta.handle_key_event(crossterm::event::KeyEvent::new(
            stroke.code.to_crossterm(),
            stroke.modifiers.to_crossterm(),
        ));
    }
    let widget = TextArea {
        block: None,
        ..Default::default()
    };
    let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 12, 3));
    widget.render(buffer.area, &mut buffer, &mut ta);
    let row: String = (0..12)
        .map(|x| buffer[(x, 2)].symbol().to_string())
        .collect();
    assert!(row.starts_with("select: b"), "{row:?}");
    assert_eq!(ta.cursor(buffer.area, None), (9, 2));
}

#[cfg(feature = "textarea")]
#[test]
fn textarea_secondary_cells_match_wide_clipping_and_wrapped_eol_with_or_without_gutter() {
    use crate::textarea::{TextArea, TextAreaProvider, TextAreaState};
    use ratatui::{layout::Rect, widgets::StatefulWidget};
    for gutter in [false, true] {
        let gutter_width = if gutter { 2 } else { 0 };
        let mut ta = TextAreaState::<TextAreaProvider>::from_text("a界bcdef");
        ta.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        ta.use_overflow_indicator('$');
        if gutter {
            ta.show_absolute_line_numbers();
        }
        seed(
            ta.core_mut(),
            &[((0, 1), (0, 1)), ((0, 2), (0, 2)), ((0, 3), (0, 4))],
            1,
        );
        let widget = TextArea {
            block: None,
            ..Default::default()
        };
        let mut buffer = Buffer::empty(Rect::new(0, 0, 7 + gutter_width, 1));
        widget.render(buffer.area, &mut buffer, &mut ta);
        assert_eq!(
            cyan_cells(&buffer, 0),
            [
                (gutter_width + 1, "界".into()),
                (gutter_width + 5, "d".into())
            ]
        );
        assert_eq!(buffer[(gutter_width + 4, 0)].bg, Color::Blue);
        assert_eq!(buffer[(gutter_width + 6, 0)].symbol(), "$");

        ta.set_text("界ab\nnext");
        ta.use_wrap();
        ta.enter_edit_mode();
        seed(ta.core_mut(), &[((0, 3), (0, 3)), ((1, 0), (1, 0))], 1);
        let widget = TextArea {
            block: None,
            ..Default::default()
        };
        let mut buffer = Buffer::empty(Rect::new(0, 0, 4 + gutter_width, 3));
        widget.render(buffer.area, &mut buffer, &mut ta);
        assert_eq!(cyan_cells(&buffer, 1), [(gutter_width + 2, " ".into())]);
        assert_eq!(buffer[(gutter_width, 2)].symbol(), "n");
    }
}

#[cfg(feature = "syntect")]
#[test]
fn syntect_textarea_overlays_secondary_cursors() {
    use crate::textarea::highlight::{TextAreaSyntax, TextAreaSyntaxState};
    use ratatui::widgets::StatefulWidget;

    let mut state = TextAreaSyntaxState::from_text("abc\nabc");
    state.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    for stroke in strokes("lC") {
        state.handle_key_event(crossterm::event::KeyEvent::new(
            stroke.code.to_crossterm(),
            stroke.modifiers.to_crossterm(),
        ));
    }
    let widget = TextAreaSyntax {
        block: None,
        ..Default::default()
    };
    let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 10, 2));
    widget.render(buffer.area, &mut buffer, &mut state);
    assert_eq!(cyan_cells(&buffer, 0), [(1, "b".to_string())]);
    assert!(cyan_cells(&buffer, 1).is_empty());
}

#[cfg(feature = "syntect")]
#[test]
fn syntect_preserves_wide_clipping_wrapped_eol_and_narrow_prompt() {
    use crate::textarea::highlight::{TextAreaSyntax, TextAreaSyntaxState};
    use ratatui::{layout::Rect, widgets::StatefulWidget};
    let mut state = TextAreaSyntaxState::from_text("a界bcdef");
    state.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    state.use_overflow_indicator('$');
    state.show_absolute_line_numbers();
    seed(
        state.core_mut(),
        &[((0, 1), (0, 1)), ((0, 2), (0, 2)), ((0, 3), (0, 4))],
        1,
    );
    let widget = TextAreaSyntax {
        block: None,
        ..Default::default()
    };
    let mut buffer = Buffer::empty(Rect::new(0, 0, 9, 1));
    widget.clone().render(buffer.area, &mut buffer, &mut state);
    assert_eq!(cyan_cells(&buffer, 0), [(3, "界".into()), (7, "d".into())]);
    assert_eq!(buffer[(6, 0)].bg, Color::Blue);

    state.set_text("界ab\nnext");
    state.use_wrap();
    state.enter_edit_mode();
    seed(state.core_mut(), &[((0, 3), (0, 3)), ((1, 0), (1, 0))], 1);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 6, 3));
    widget.clone().render(buffer.area, &mut buffer, &mut state);
    assert_eq!(cyan_cells(&buffer, 1), [(4, " ".into())]);
    assert_eq!(buffer[(2, 2)].symbol(), "n");

    state.exit_edit_mode().unwrap();
    for stroke in strokes("s界a") {
        state.handle_key_event(crossterm::event::KeyEvent::new(
            stroke.code.to_crossterm(),
            stroke.modifiers.to_crossterm(),
        ));
    }
    let mut buffer = Buffer::empty(Rect::new(0, 0, 6, 1));
    widget.render(buffer.area, &mut buffer, &mut state);
    assert_eq!(buffer[(2, 0)].symbol(), "界");
    assert_eq!(buffer[(5, 0)].bg, Color::Green);
}

#[cfg(feature = "textinput")]
#[test]
fn textinput_paints_secondary_cursors() {
    use crate::textinput::{TextInput, TextInputProvider, TextInputState};
    use ratatui::widgets::StatefulWidget;

    let mut input = TextInputState::<TextInputProvider>::from_text("a-b-c");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    input.set_cursor_position(0);
    for stroke in strokes("%s-<ret>") {
        input.handle_key_stroke(stroke);
    }
    assert_eq!(input.cursor_count(), 2);
    let widget = TextInput {
        block: None,
        ..Default::default()
    };
    let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 10, 1));
    widget.render(buffer.area, &mut buffer, &mut input);
    let cyan = cyan_cells(&buffer, 0);
    assert_eq!(cyan.len(), 1);
    assert_eq!(cyan[0].1, "-");
}

#[cfg(feature = "textinput")]
#[test]
fn textinput_secondary_styles_follow_unicode_through_horizontal_scroll() {
    use crate::textinput::{TextInput, TextInputProvider, TextInputState};
    use ratatui::{layout::Rect, widgets::StatefulWidget};
    let mut input = TextInputState::<TextInputProvider>::from_text("a界bcdef");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    seed(
        &mut input.form.core,
        &[((0, 1), (0, 1)), ((0, 2), (0, 2)), ((0, 3), (0, 4))],
        1,
    );
    let widget = TextInput {
        block: None,
        ..Default::default()
    };
    let mut buffer = Buffer::empty(Rect::new(0, 0, 7, 1));
    widget.clone().render(buffer.area, &mut buffer, &mut input);
    assert_eq!(cyan_cells(&buffer, 0), [(1, "界".into()), (5, "d".into())]);
    assert_eq!(buffer[(4, 0)].bg, Color::Blue);

    seed(
        &mut input.form.core,
        &[((0, 1), (0, 1)), ((0, 6), (0, 6))],
        1,
    );
    let mut buffer = Buffer::empty(Rect::new(0, 0, 8, 1));
    widget.render(buffer.area, &mut buffer, &mut input);
    assert!(input.h_scroll > 0);
    assert_eq!(cyan_cells(&buffer, 0), [(1, "界".into())]);
}

#[cfg(all(feature = "textinput", feature = "validation"))]
#[test]
fn textinput_secondary_selection_skips_display_mask_literals() {
    use crate::textinput::{TextInput, TextInputProvider, TextInputState};
    use ratatui::{layout::Rect, widgets::StatefulWidget};

    let mut input = TextInputState::<TextInputProvider>::from_text("12345");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    input.set_field_validation(
        0,
        crate::validation::ValidationConfigBuilder::new()
            .with_display_mask(crate::DisplayMask::new("(##)-###", '#'))
            .build(),
    );
    seed(&mut input.form.core, &[((0, 0), (0, 0)), ((0, 1), (0, 3))], 0);

    let widget = TextInput {
        block: None,
        ..Default::default()
    };
    let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 1));
    widget.render(buffer.area, &mut buffer, &mut input);

    assert_eq!(buffer[(2, 0)].bg, Color::Blue);
    assert_eq!(buffer[(5, 0)].bg, Color::Blue);
    assert_eq!(buffer[(3, 0)].symbol(), ")");
    assert_eq!(buffer[(4, 0)].symbol(), "-");
    assert_eq!(buffer[(3, 0)].bg, Color::Reset);
    assert_eq!(buffer[(4, 0)].bg, Color::Reset);
    assert_eq!(cyan_cells(&buffer, 0), [(6, "4".into())]);
}

#[cfg(all(feature = "textinput", feature = "field-wrap"))]
#[test]
fn textinput_secondary_eol_at_exact_wrap_width_uses_the_next_visual_row() {
    use crate::textinput::{TextInput, TextInputProvider, TextInputState};
    use ratatui::{layout::Rect, widgets::StatefulWidget};
    let mut input = TextInputState::<TextInputProvider>::from_text("界ab");
    input.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    for stroke in strokes("%s界|b<ret>a") {
        input.handle_key_stroke(stroke);
    }
    let widget = TextInput {
        block: None,
        ..Default::default()
    }
    .wrap(true);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 4, 2));
    widget.render(buffer.area, &mut buffer, &mut input);
    assert_eq!(buffer[(0, 0)].symbol(), "界");
    assert_eq!(cyan_cells(&buffer, 1), [(2, " ".into())]);
    assert_eq!(input.wrapped_row_count(4), 2);
}
