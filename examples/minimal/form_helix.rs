// examples/minimal/form_helix.rs
//! Minimal fixed-row form example using the default Helix keybindings.
//!
//! This uses `TextFormState`, so each row is a fixed slot. Deleting a row clears
//! that slot instead of shifting later rows upward.
//!
//! Run with:
//!   cargo run --example form_helix --features "gui,keybindings,cursor-style"

#[cfg(not(feature = "keybindings"))]
compile_error!(
    "This example requires the 'keybindings' feature. \
     Run with: cargo run --example form_helix --features \"gui,keybindings,cursor-style\""
);

#[cfg(not(feature = "gui"))]
compile_error!(
    "This example requires the 'gui' feature. \
     Run with: cargo run --example form_helix --features \"gui,keybindings,cursor-style\""
);

#[cfg(not(feature = "cursor-style"))]
compile_error!(
    "This example requires the 'cursor-style' feature. \
     Run with: cargo run --example form_helix --features \"gui,keybindings,cursor-style\""
);

use std::io;

use crossterm::event::{Event, KeyCode, KeyModifiers};
use ratatui::{
    Frame, Terminal,
    backend::{Backend, CrosstermBackend},
    layout::{Constraint, Direction, Layout},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use tui_canvas::{
    DataProvider, TextFormState,
    integration::crossterm_input::{CrosstermInputOptions, CrosstermInputSession},
    keybindings::BuiltinCanvasKeybindingPreset,
    render_canvas_default,
};

const ROW_NAMES: [&str; 3] = ["Name", "Email", "Message"];

struct App {
    form: TextFormState<FixedRowsProvider>,
}

#[derive(Debug, Clone)]
struct FixedRowsProvider {
    rows: Vec<(&'static str, String)>,
}

impl Default for FixedRowsProvider {
    fn default() -> Self {
        Self {
            rows: ROW_NAMES
                .iter()
                .copied()
                .map(|name| (name, String::new()))
                .collect(),
        }
    }
}

impl FixedRowsProvider {
    fn assign_lines(&mut self, lines: impl IntoIterator<Item = String>) {
        for row in &mut self.rows {
            row.1.clear();
        }

        let mut last = self.rows.len().saturating_sub(1);
        for (index, line) in lines.into_iter().enumerate() {
            if index < self.rows.len() {
                self.rows[index].1 = line.replace('\n', "");
                last = index;
            } else if let Some((_, value)) = self.rows.get_mut(last) {
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(&line.replace('\n', ""));
            }
        }
    }
}

impl DataProvider for FixedRowsProvider {
    fn field_count(&self) -> usize {
        self.rows.len()
    }

    fn field_name(&self, index: usize) -> &str {
        self.rows[index].0
    }

    fn field_value(&self, index: usize) -> &str {
        &self.rows[index].1
    }

    fn set_field_value(&mut self, index: usize, value: String) {
        if let Some((_, row)) = self.rows.get_mut(index) {
            *row = value.replace('\n', "");
        }
    }

    fn restore_content(&mut self, fields: &[String]) {
        self.assign_lines(fields.iter().cloned());
    }
}

fn run_app<B: Backend<Error = io::Error>>(
    terminal: &mut Terminal<B>,
    session: &CrosstermInputSession,
    mut app: App,
) -> io::Result<()> {
    loop {
        app.form.update_cursor_style()?;
        terminal.draw(|f| ui(f, &mut app))?;

        match session.read_event()? {
            Event::Key(key)
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && key.code == KeyCode::Char('c') =>
            {
                return Ok(());
            }
            Event::Key(key) => {
                let _ = app.form.handle_key_event(key);
            }
            // Bracketed paste (enabled by the session) and any other non-key
            // events are routed through the high-level `handle_event`, which
            // inserts the pasted text in one shot rather than key-by-key.
            other => {
                let _ = app.form.handle_event(other);
            }
        }
    }
}

fn ui(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(5), Constraint::Length(3)])
        .split(f.area());

    render_canvas_default(f, chunks[0], app.form.core());

    let status = format!(
        "mode: {:?}  row: {}/{}  -  Helix keys  fixed rows  Ctrl+C quit",
        app.form.mode(),
        app.form.current_field() + 1,
        app.form.data_provider().field_count(),
    );
    let bar = Paragraph::new(Line::from(Span::raw(status)))
        .block(Block::default().borders(Borders::ALL).title("form_helix"));
    f.render_widget(bar, chunks[1]);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut session =
        CrosstermInputSession::install_with_options(CrosstermInputOptions::tui_defaults())?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    let mut form = TextFormState::<FixedRowsProvider>::default();
    form.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
    form.update_cursor_style()?;

    let res = run_app(&mut terminal, &session, App { form });

    let _ = session.uninstall();
    terminal.show_cursor()?;

    if let Err(err) = res {
        println!("{err:?}");
    }
    Ok(())
}
