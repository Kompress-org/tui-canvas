// src/form/render/tests.rs
use super::*;
use crate::canvas::modes::AppMode;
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
    fn validation_config(&self, index: usize) -> Option<crate::validation::ValidationConfig> {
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
fn unvisited_invalid_field_does_not_render_diagnostics() {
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
    assert_ne!(buffer[(10, 0)].symbol(), "●");
    assert_ne!(buffer[(7, 1)].symbol(), "╰");
    assert_eq!(buffer[(0, 1)].symbol(), "s");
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
    let mut editor = EditorCore::new(Provider::with_validations(
        &["", "beta"],
        &[None, None],
        vec![Some(validation), None],
    ));
    editor.transition_to_field(1).unwrap();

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
    editor.transition_to_field(1).unwrap();
    editor.transition_to_field(0).unwrap();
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
fn validation_diagnostics_do_not_restrict_field_switching() {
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

    // Typing is capped at the maximum character limit (see
    // tests/character_limit.rs), but leaving the invalid field stays allowed.
    assert_eq!(editor.data_provider().field_value(0).chars().count(), 6);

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
        &["before", "second"],
        &[None, None],
        vec![Some(validation), None],
    ));

    editor.transition_to_field(1).unwrap();
    editor.set_external_validation(
        0,
        crate::validation::ExternalValidationState::Warning {
            message: "Server warning".to_string(),
        },
    );
    assert_eq!(editor.validation_diagnostics(0).len(), 1);

    editor.set_field_value(0, "after".to_string());
    assert!(editor.validation_diagnostics(0).is_empty());
}

#[cfg(feature = "validation-diagnostics")]
#[test]
fn reported_diagnostics_are_hidden_when_content_is_restored_directly() {
    let mut editor = EditorCore::new(Provider::new(&["before", "second"]));
    editor.report_diagnostic(
        0,
        crate::diagnostics::ValidationSeverity::Warning,
        "Character limit exceeded",
    );
    editor.transition_to_field(1).unwrap();
    assert_eq!(editor.validation_diagnostics(0).len(), 1);

    editor
        .data_provider_mut()
        .restore_content(&["restored".to_string()]);

    assert!(editor.validation_diagnostics(0).is_empty());
}

#[cfg(feature = "validation-diagnostics")]
#[test]
fn reported_diagnostics_follow_undo_and_redo_content() {
    let mut editor = EditorCore::new(Provider::new(&["within limit", "second"]));
    editor.set_field_value(0, "over limit".to_string());
    editor.report_diagnostic(
        0,
        crate::diagnostics::ValidationSeverity::Warning,
        "Character limit exceeded",
    );
    editor.transition_to_field(1).unwrap();
    assert_eq!(editor.validation_diagnostics(0).len(), 1);

    assert!(editor.undo());
    assert!(editor.validation_diagnostics(0).is_empty());

    assert!(editor.redo());
    assert_eq!(editor.validation_diagnostics(0).len(), 1);
}

#[test]
fn diag_probe() {
    use crate::canvas::actions::CanvasAction;
    let text = std::env::var("DIAG_TEXT").unwrap_or_else(|_| "LUBOVNA".to_string());
    let iw: u16 = std::env::var("DIAG_IW")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(7);
    let sel = std::env::var("DIAG_SEL").is_ok();
    let n = text.chars().count();
    println!(
        "text='{text}' len={n} iw={iw} sel={sel} ({})",
        if iw >= n as u16 { "FITS" } else { "OVERFLOW" }
    );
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
        let sc: Vec<usize> = marks
            .char_indices()
            .filter(|(_, m)| *m == 'S' || *m == 'C')
            .map(|(i, _)| i)
            .collect();
        let gap = sc.windows(2).any(|w| w[1] != w[0] + 1);
        println!(
            "  step={step:2} raw={} disp={} [{syms}] {marks}{}",
            editor.cursor_position(),
            editor.display_cursor_position(),
            if gap { "  <<GAP" } else { "" }
        );
        let _ = editor.execute(CanvasAction::MoveRight);
    }
}

#[test]
fn insert_mode_uses_free_cells_before_scrolling_overflow() {
    use crate::canvas::actions::CanvasAction;

    let inner_width: u16 = 7;
    let field_x: u16 = 7;
    let mut editor = EditorCore::new(Provider::new(&["", "beta"]));
    let _ = editor.execute(CanvasAction::EnterEditModeAfter);

    // Fitting text uses every available cell. Once content itself overflows,
    // the existing scroll margin takes over.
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

        let expected = if n < inner_width {
            field_x + n
        } else if n == inner_width {
            field_x + inner_width - 1
        } else {
            held_x
        };
        assert_eq!(
            cursor_x, expected,
            "cursor at wrong column after typing {n} chars"
        );
    }
}

#[test]
fn exact_single_line_width_keeps_last_glyph_under_cursor() {
    use crate::canvas::actions::CanvasAction;

    let inner_width: u16 = 7;
    let field_x: u16 = 7;
    let mut editor = EditorCore::new(Provider::with_max_widths(
        &["1234567", "beta"],
        &[Some(inner_width), None],
    ));
    editor.move_line_end();
    let _ = editor.execute(CanvasAction::EnterEditModeAfter);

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
                    ..Default::default()
                },
            );
        })
        .unwrap();

    let final_cell = &terminal.backend().buffer()[(field_x + inner_width - 1, 0)];
    assert_eq!(final_cell.symbol(), "7");
    assert_eq!(final_cell.bg, Color::Green);
}

#[cfg(feature = "field-wrap")]
fn draw_wrapped(editor: &EditorCore<Provider>, inner_width: u16) -> ratatui::buffer::Buffer {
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
fn full_row_keeps_configured_width_and_cursor_on_last_cell() {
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
    assert_eq!(buffer[(field_x + 6, 0)].bg, Color::Green);
    assert_ne!(buffer[(field_x + 7, 0)].bg, Color::Green);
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
    assert_eq!(
        cursor_cell.bg,
        Color::Green,
        "insert cursor after last char"
    );
    assert_eq!(buffer[(0, 2)].symbol(), "s", "second label shifted down");

    // Leaving insert mode keeps the field expanded: it is still active.
    let _ = editor.execute(CanvasAction::ExitEditMode);
    let buffer = draw_wrapped(&editor, inner_width);
    assert_eq!(buffer[(field_x + 2, 1)].symbol(), "x");
    assert_eq!(
        buffer[(0, 2)].symbol(),
        "s",
        "still expanded in normal mode"
    );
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
    assert_eq!(
        editor.current_field(),
        1,
        "collapsed and moved to next field"
    );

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
    assert_eq!(
        buffer[(field_x + 6, 0)].symbol(),
        "$",
        "clipped with indicator"
    );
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

#[cfg(feature = "field-wrap")]
#[test]
fn wrap_active_field_exact_width_keeps_cursor_on_last_glyph() {
    use crate::canvas::actions::CanvasAction;

    let inner_width: u16 = 7;
    let field_x: u16 = 7;
    let mut editor = EditorCore::new(Provider::with_max_widths(
        &["1234567", "beta"],
        &[Some(inner_width), None],
    ));
    editor.move_line_end();
    let _ = editor.execute(CanvasAction::EnterEditModeAfter);

    let buffer = draw_wrapped(&editor, inner_width);
    let final_cell = &buffer[(field_x + inner_width - 1, 0)];
    assert_eq!(final_cell.symbol(), "7");
    assert_eq!(final_cell.bg, Color::Green);
    assert_eq!(buffer[(0, 1)].symbol(), "s", "second field stays on row 1");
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
    editor.ui_state.selection =
        crate::canvas::state::SelectionState::Characterwise { anchor: (0, 0) };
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

#[cfg(feature = "validation")]
#[test]
fn masked_form_selection_maps_anchor_to_display_position() {
    let mut editor = EditorCore::new(Provider::new(&["1234", "beta"]));
    editor.set_field_validation(
        0,
        crate::validation::ValidationConfigBuilder::new()
            .with_display_mask(crate::DisplayMask::new("(##)-##", '#').with_template(' '))
            .build(),
    );
    editor.ui_state.current_mode = AppMode::Sel;
    editor.ui_state.selection =
        crate::canvas::state::SelectionState::Characterwise { anchor: (0, 0) };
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
    assert_eq!(buffer[(7, 0)].symbol(), "(");
    assert_eq!(buffer[(7, 0)].bg, Color::DarkGray);
    assert_eq!(buffer[(8, 0)].symbol(), "1");
    assert_eq!(buffer[(8, 0)].bg, Color::Blue);
    assert_eq!(buffer[(9, 0)].symbol(), "2");
    assert_eq!(buffer[(9, 0)].bg, Color::Blue);

    editor.ui_state.selection =
        crate::canvas::state::SelectionState::Characterwise { anchor: (0, 0) };
    editor.set_cursor_position(3);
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
    assert_eq!(buffer[(8, 0)].bg, Color::Blue);
    assert_eq!(buffer[(9, 0)].bg, Color::Blue);
    assert_eq!(buffer[(10, 0)].bg, Color::DarkGray);
    assert_eq!(buffer[(11, 0)].bg, Color::DarkGray);
    assert_eq!(buffer[(12, 0)].bg, Color::Blue);
    assert_eq!(buffer[(13, 0)].bg, Color::Blue);
}
