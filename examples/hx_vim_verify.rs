//! Interactive Helix and Vim verification. F5 restores a clean starting point
//! between key sequences, and Ctrl+Q exits from any mode.

use std::{array, io};

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};
use tui_canvas::{
    DataProvider, TextArea, TextAreaState, TextFormState, TextInput, TextInputEventOutcome,
    TextInputState,
    canvas::state::SelectionState,
    integration::crossterm_input::{CrosstermInputOptions, CrosstermInputSession},
    keybindings::BuiltinCanvasKeybindingPreset,
    render_canvas_default,
};

const FIELDS: [&str; 6] = ["Name", "Email", "City", "Code", "Note", "Extra"];

#[derive(Debug, Default)]
struct Fields([String; 6]);

impl DataProvider for Fields {
    fn field_count(&self) -> usize {
        FIELDS.len()
    }

    fn field_name(&self, index: usize) -> &str {
        FIELDS[index]
    }

    fn field_value(&self, index: usize) -> &str {
        &self.0[index]
    }

    fn set_field_value(&mut self, index: usize, value: String) {
        self.0[index] = value.replace('\n', "");
    }

    fn restore_content(&mut self, fields: &[String]) {
        self.0 = array::from_fn(|i| fields.get(i).cloned().unwrap_or_default());
    }
}

#[derive(Clone, Copy)]
enum Widget {
    Area,
    Form,
    Input,
}

impl Widget {
    fn label(self) -> &'static str {
        match self {
            Self::Area => "TextArea",
            Self::Form => "TextForm",
            Self::Input => "TextInput",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Area => Self::Form,
            Self::Form => Self::Input,
            Self::Input => Self::Area,
        }
    }
}

struct Scenario {
    tier: u8,
    title: &'static str,
    starter: &'static str,
    keys: [&'static str; 2],
    expected: &'static str,
    widget_details: [&'static str; 3],
}

const SCENARIOS: [Scenario; 12] = [
    Scenario {
        tier: 1,
        title: "Counts & Goto",
        starter: "one two three four five\nsecond row\nthird row\nfourth row\nfifth row\nsixth row",
        keys: ["3w, 2x, 3G, 2gg, G", "3w, 2x, 3G, 2gg, G"],
        expected: "3w lands on ‘four’. Helix 2x selects lines. Vim 2x deletes two characters.",
        widget_details: [
            "3G and 2gg target rows 3 and 2. Bare Helix G stays put. Bare Vim G goes to row 6.",
            "3G and 2gg target City and Email. Bare Helix G stays put. Bare Vim G goes to Extra. Helix ge and gg jump to Extra and Name.",
            "Try 3w and 2x on the single line. All row targets clamp to the only row.",
        ],
    },
    Scenario {
        tier: 1,
        title: "Unicode & Line End",
        starter: "héllo 🌍 café\nnaïve 🦀 résumé",
        keys: ["gl, A, type !, Esc", "$, A, type !, Esc"],
        expected: "Line-end motion reaches the final é. A places the insertion point after it. Moving through 🌍 should keep the cursor aligned.",
        widget_details: [
            "Try again on row 2 with j.",
            "The label stays fixed while the cursor moves within the value.",
            "The position stays on row 1.",
        ],
    },
    Scenario {
        tier: 1,
        title: "Insert Word Move & x/X in Select",
        starter: "alpha beta gamma delta\nsecond line\nthird line",
        keys: [
            "i Alt+f Alt+b Esc. Then vx. Try vll Alt+; x or X.",
            "i Ctrl+Right Ctrl+Left Esc. Then vllx. Try X in Normal.",
        ],
        expected: "Insert motions cross word boundaries. Helix x/X extend to line edges, including after reversing the selection. Vim visual x deletes the selection.",
        widget_details: [
            "Repeat Helix x to extend across rows.",
            "Repeat Helix x to extend across fixed fields.",
            "Helix line selection stays within the input. Vim Normal X deletes left of the cursor.",
        ],
    },
    Scenario {
        tier: 1,
        title: "Paste Selection & Page Moves",
        starter: "red green blue gold\nsecond\nthird\nfourth\nfifth\nsixth\nseventh\neighth\nninth\ntenth",
        keys: [
            "wyp or xyp, then 3p. Ctrl+d / Ctrl+u. Reset and try w Ctrl+u at the top.",
            "yw then p or 3p. Ctrl+d / Ctrl+u.",
        ],
        expected: "Helix paste selects the inserted text. 3p inserts three copies. Check selection collapse on a blocked Normal-mode page move after making a selection with w.",
        widget_details: [
            "xyp pastes linewise. Watch the viewport follow page moves.",
            "Use wyp to inspect insertion in the value. Page targets stay within the six fields.",
            "Use wyp and 3p for in-field paste. Page moves have no other row to reach.",
        ],
    },
    Scenario {
        tier: 1,
        title: "Modal Keys & Submit",
        starter: "demo\nsecond value",
        keys: ["i, End, Tab, Esc, Enter"; 2],
        expected: "Watch the mode and event status after each key.",
        widget_details: [
            "Try A, type !, Esc. The textarea remains open and editable after Enter.",
            "Insert Tab changes the active field. Enter follows form navigation.",
            "End moves past demo. Tab accepts .example.com. Esc returns to Normal. Enter reports Submitted and preserves the submitted value below the input.",
        ],
    },
    Scenario {
        tier: 2,
        title: "Find & Repeat",
        starter: "t x:x x) (one) (two)\nnext: z\nlast: z",
        keys: [
            "fx, Alt+., Fx, tx, Tx, f:. Try fz on row 1.",
            "fx, ;, ,, Fx, tx, Tx, f:. Reset for dfx or ct).",
        ],
        expected: "f: finds the colon as its target. After tx, repeat advances past an adjacent target. Vim dfx includes x, while ct) leaves the closing parenthesis.",
        widget_details: [
            "Helix fz can reach the next row. Repeat to reach the last one.",
            "Find within the current value. Use j to choose another field.",
            "Find stays within the input value.",
        ],
    },
    Scenario {
        tier: 2,
        title: "Replace, Case & Numbers",
        starter: "AbC 009 -12 café\nsecond row",
        keys: [
            "rZ, r<Enter>, ~, ` or Alt+`. Reset, then w Ctrl+a / Ctrl+x.",
            "rZ, r<Enter>, ~. Reset, then w Ctrl+a / Ctrl+x.",
        ],
        expected: "rZ replaces the current character. Case edits preserve neighboring text. Ctrl+a and Ctrl+x change the number under the cursor.",
        widget_details: [
            "r<Enter> can split the row.",
            "Check that r<Enter> leaves the fixed field structure intact.",
            "Check that r<Enter> keeps a single line. Watch Pending and the event outcome.",
        ],
    },
    Scenario {
        tier: 2,
        title: "Trim, Surround & Matching Brackets",
        starter: "  (a (b) c)  \n  \"a\" x \"b\"  \n  spaced words  ",
        keys: [
            "x_. Reset for xx_, llmm, llmd( or llvlllms(.",
            "Use v to inspect the text selected by a motion, then try va( inside the outer pair.",
        ],
        expected: "Trim removes whitespace from selection edges. Helix mm matches the outer pair from its opening bracket. md( removes the enclosing pair, leaving the nested pair intact.",
        widget_details: [
            "xx_ tests trimming across lines. On row 2, try md\" on the x between two quoted strings.",
            "Try x_ in one field, then xx_ across fields. Use j for the quoted value.",
            "Try x_, llmm and llmd( within the single value.",
        ],
    },
    Scenario {
        tier: 2,
        title: "Selection Helpers & Insert Deletes",
        starter: "   alpha beta gamma\nsecond field\nthird field",
        keys: [
            "%, gs, vll Alt+; Alt+:, then test insert Ctrl+w / Ctrl+u / Ctrl+k / Alt+d / Alt+Backspace.",
            "I then Esc. Try insert Ctrl+w / Ctrl+u.",
        ],
        expected: "gs finds the first non-whitespace character. Alt+; swaps selection ends and Alt+: makes it forward. Place the insert cursor inside the text to compare deletion boundaries.",
        widget_details: [
            "% selects the document. Use A then Alt+Backspace to remove ‘gamma’.",
            "% selects the current field. Try A then Ctrl+u and check adjacent fields.",
            "% selects the input value. Try i then Alt+d from inside a word.",
        ],
    },
    Scenario {
        tier: 3,
        title: "Text Objects",
        starter: "alpha (beta gamma) \"delta\"\nparagraph continuation\n\nnext paragraph",
        keys: [
            "miw / maw, f(ll mi( / ma( / mim, f\"l mi\", mip",
            "diw, f(ll ci(, f\"l va\", dip",
        ],
        expected: "Inner objects exclude delimiters. Around objects include them. Vim delete and change apply to the chosen object.",
        widget_details: [
            "mip and dip use the blank row as a paragraph boundary.",
            "Word and pair objects operate within field text. Check that paragraph edits preserve the six slots.",
            "Try word and pair objects within the value. There is no second paragraph.",
        ],
    },
    Scenario {
        tier: 3,
        title: "Register Replace, Insert & Dot Repeat",
        starter: "zero one two three four\nnext line",
        keys: [
            "wy then wR. Try i Ctrl+r Esc. Reset, then cHI Esc w .",
            "yiw then w i Ctrl+r Esc. Reset, then x . or rZ l .",
        ],
        expected: "Helix R replaces the selection with yanked text. Ctrl+r inserts the unnamed register. Dot repeats the last edit at the new cursor position.",
        widget_details: [
            "Try moving to row 2 before register insert.",
            "Try moving to Email before register insert.",
            "Try register insert at either end of the value.",
        ],
    },
    Scenario {
        tier: 3,
        title: "Line, Search & View Polish",
        starter: "\talpha one\n    Alpha two\n    alpha three\n\n    beta\n    gamma\n    delta\n    epsilon\n    zeta\n    eta\n    theta\n    iota\n    kappa\n    lambda\n    mu\n    nu",
        keys: [
            "I, o/O, J/Alt+J, <, [Space/]Space, Alt+x, zz/zt/zb/zj/zk, /, n/N, *, m/",
            "I, o/O, J, v<, zz/zt/zb",
        ],
        expected: "I starts after indent. Check join spacing and unindenting a tab. Reset between edits.",
        widget_details: [
            "o/O inherit indent. [Space/]Space add blank lines. Alt+x trims to line bounds. Try 9G before z motions in a short viewport. /alpha matches both cases, /Alpha matches the capitalized form. Try ?alpha, n/N, miw*, m/ (the prompt stays closed) and :set-number.",
            "Try I and joins on adjacent fields. The form keeps its six slots. Use TextArea for commandline search and viewport alignment.",
            "Try I and a tab unindent. Line insertion and joins cannot add input rows. Use TextArea for commandline and viewport keys.",
        ],
    },
];

impl Scenario {
    fn keys_for(&self, widget: Widget) -> [&str; 2] {
        match (self.title, widget) {
            ("Counts & Goto", Widget::Input) => ["3w, 2x", "3w, 2x"],
            ("Paste Selection & Page Moves", Widget::Input) => ["wyp, 3p, w Ctrl+u", "yw, p, 3p"],
            ("Modal Keys & Submit", Widget::Area) => ["A, type !, Esc, Enter"; 2],
            ("Find & Repeat", Widget::Form | Widget::Input) => {
                ["fx, Alt+., Fx, tx, Tx, f:", self.keys[1]]
            }
            ("Text Objects", Widget::Input) => [
                "miw / maw, f(ll mi( / ma( / mim, f\"l mi\"",
                "diw, f(ll ci(, f\"l va\"",
            ],
            ("Line, Search & View Polish", Widget::Form) => ["I, J / Alt+J, <, Alt+x", "I, J, v<"],
            ("Line, Search & View Polish", Widget::Input) => ["I, <, Alt+x", "I, v<"],
            _ => self.keys,
        }
    }
}

struct App {
    active: Widget,
    preset: BuiltinCanvasKeybindingPreset,
    scenario: usize,
    area: TextAreaState,
    form: TextFormState<Fields>,
    input: TextInputState,
    submitted: Option<String>,
    feedback: String,
}

impl App {
    fn new() -> Self {
        let mut app = Self {
            active: Widget::Area,
            preset: BuiltinCanvasKeybindingPreset::Helix,
            scenario: 0,
            area: TextAreaState::default(),
            form: TextFormState::default(),
            input: TextInputState::default(),
            submitted: None,
            feedback: "Ready".into(),
        };
        app.load_scenario();
        app
    }

    fn load_scenario(&mut self) {
        for widget in [Widget::Area, Widget::Form, Widget::Input] {
            self.reset(widget);
        }
    }

    fn reset(&mut self, widget: Widget) {
        let starter = SCENARIOS[self.scenario].starter;
        match widget {
            Widget::Area => {
                self.area = TextAreaState::from_text(starter);
                self.area.use_keybinding_preset(self.preset);
                self.area.use_default_commandline();
            }
            Widget::Form => {
                let mut lines = starter.split('\n');
                let fields = Fields(array::from_fn(|_| lines.next().unwrap_or("").into()));
                self.form = TextFormState::new(fields);
                self.form.use_keybinding_preset(self.preset);
            }
            Widget::Input => {
                self.input = TextInputState::from_text(starter.split('\n').next().unwrap_or(""));
                self.input.use_keybinding_preset(self.preset);
                self.input.set_suggestion_suffix(".example.com");
                self.submitted = None;
            }
        }
    }

    fn handle_event(&mut self, event: Event) -> bool {
        if let Event::Key(key) = &event {
            if key.kind == KeyEventKind::Release {
                return true;
            }
            match (key.code, key.modifiers) {
                (KeyCode::Char('q'), KeyModifiers::CONTROL) => return false,
                (KeyCode::F(1), KeyModifiers::NONE) => {
                    self.active = self.active.next();
                    self.feedback = format!("Switched to {}", self.active.label());
                    return true;
                }
                (KeyCode::F(2), KeyModifiers::NONE) => {
                    self.preset = match self.preset {
                        BuiltinCanvasKeybindingPreset::Helix => BuiltinCanvasKeybindingPreset::Vim,
                        _ => BuiltinCanvasKeybindingPreset::Helix,
                    };
                    self.area.use_keybinding_preset(self.preset);
                    self.form.use_keybinding_preset(self.preset);
                    self.input.use_keybinding_preset(self.preset);
                    self.feedback = format!("Switched to {:?}", self.preset);
                    return true;
                }
                (KeyCode::F(3 | 4), KeyModifiers::NONE) => {
                    let step = if key.code == KeyCode::F(3) {
                        SCENARIOS.len() - 1
                    } else {
                        1
                    };
                    self.scenario = (self.scenario + step) % SCENARIOS.len();
                    self.load_scenario();
                    self.feedback = "Loaded scenario".into();
                    return true;
                }
                (KeyCode::F(5), KeyModifiers::NONE) => {
                    self.reset(self.active);
                    self.feedback = "Reset active widget".into();
                    return true;
                }
                _ => {}
            }
        }
        let label = match &event {
            Event::Key(key) if key.modifiers.is_empty() => format!("{:?}", key.code),
            Event::Key(key) => format!("{:?} {:?}", key.modifiers, key.code),
            Event::Paste(_) => "Paste".into(),
            Event::Resize(..) => "Resize".into(),
            _ => "Terminal event".into(),
        };
        let outcome = match self.active {
            Widget::Area => match event {
                Event::Key(key) => format!("{:?}", self.area.handle_key_event(key)),
                other => format!("{:?}", self.area.handle_event(other)),
            },
            Widget::Form => match event {
                Event::Key(key) => format!("{:?}", self.form.handle_key_event(key)),
                other => format!("{:?}", self.form.handle_event(other)),
            },
            Widget::Input => {
                // This sample suggestion depends only on the text. Keep it
                // available across mode and cursor changes until an edit.
                let suggestion = self.input.suggestion_suffix().map(str::to_owned);
                let before = self.input.text();
                let outcome = self.input.handle_event(event);
                if let Some(suffix) = suggestion {
                    if self.input.text() == before {
                        self.input.set_suggestion_suffix(suffix);
                    }
                }
                if outcome == TextInputEventOutcome::Submitted {
                    self.submitted = Some(self.input.text());
                }
                format!("{outcome:?}")
            }
        };
        self.feedback = format!("{label} → {outcome}");
        true
    }

    fn update_cursor_style(&self) -> io::Result<()> {
        match self.active {
            Widget::Area => self.area.update_cursor_style(),
            Widget::Form => self.form.update_cursor_style(),
            Widget::Input => self.input.update_cursor_style(),
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let screen = frame.area();
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(3),
        ])
        .areas(screen);
        let direction = if screen.width >= 96 {
            Direction::Horizontal
        } else {
            Direction::Vertical
        };
        let constraints = if direction == Direction::Horizontal {
            [Constraint::Percentage(60), Constraint::Percentage(40)]
        } else {
            let editor_height = match self.active {
                Widget::Area => 7,
                Widget::Form => 8,
                Widget::Input => 5,
            };
            [Constraint::Length(editor_height), Constraint::Min(0)]
        };
        let [editor, hints] = Layout::new(direction, constraints).areas(body);

        frame.render_widget(
            Paragraph::new(format!(
                "Active Widget  {}    Preset  {:?}\nF1 Widget | F2 Preset | F3/F4 Scenario | F5 Reset | Ctrl+Q Quit",
                self.active.label(), self.preset
            )).wrap(Wrap { trim: true }),
            header,
        );
        self.draw_editor(frame, editor);
        self.draw_hints(frame, hints);

        let (mode, row, col, selection, pending) = match self.active {
            Widget::Area => (
                self.area.mode(),
                self.area.current_field(),
                self.area.cursor_position(),
                self.area.selection_state(),
                self.area.is_sequence_pending(),
            ),
            Widget::Form => (
                self.form.mode(),
                self.form.current_field(),
                self.form.core().cursor_position(),
                self.form.core().selection_state(),
                self.form.is_sequence_pending(),
            ),
            Widget::Input => (
                self.input.mode(),
                0,
                self.input.cursor_position(),
                self.input.form().core().selection_state(),
                self.input.form().is_sequence_pending(),
            ),
        };
        let selection = match selection {
            SelectionState::None => "None".into(),
            SelectionState::Characterwise { anchor: (row, col) } => {
                format!("Char({},{})", row + 1, col + 1)
            }
            SelectionState::Linewise { anchor_field } => format!("Line({})", anchor_field + 1),
        };
        let row = match self.active {
            Widget::Form => format!("Field {} ({})", row + 1, FIELDS[row]),
            _ => format!("Row {}", row + 1),
        };
        let pending = if pending { "yes" } else { "no" };
        frame.render_widget(
            Paragraph::new(format!(
                "Mode {mode:?} | {row} | Col {} | Selection {selection} | Pending {pending}\nLast event  {}",
                col + 1, self.feedback
            )).wrap(Wrap { trim: true }),
            footer,
        );
    }

    fn draw_editor(&mut self, frame: &mut Frame, area: Rect) {
        let block = Block::bordered().title(self.active.label());
        if block.inner(area).is_empty() {
            return;
        }
        let cursor = match self.active {
            Widget::Area => {
                frame.render_stateful_widget(
                    TextArea::default().block(block.clone()),
                    area,
                    &mut self.area,
                );
                Some(self.area.cursor_with_commandline(area, Some(&block)))
            }
            Widget::Form => {
                let inner = block.inner(area);
                frame.render_widget(block, area);
                render_canvas_default(frame, inner, self.form.core());
                None
            }
            Widget::Input => {
                let [input, feedback] =
                    Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).areas(area);
                frame.render_stateful_widget(
                    TextInput::default().block(block.clone()),
                    input,
                    &mut self.input,
                );
                frame.render_widget(
                    Paragraph::new(format!(
                        "Last submitted: {}",
                        self.submitted.as_deref().unwrap_or("—")
                    ))
                    .wrap(Wrap { trim: true }),
                    feedback,
                );
                Some(self.input.cursor(input, Some(&block)))
            }
        };
        if let Some((x, y)) = cursor {
            if x >= area.x && x < area.right() && y >= area.y && y < area.bottom() {
                frame.set_cursor_position((x, y));
            }
        }
    }

    fn draw_hints(&self, frame: &mut Frame, area: Rect) {
        let scenario = &SCENARIOS[self.scenario];
        let [helix, vim] = scenario.keys_for(self.active);
        let details = match self.active {
            Widget::Area => scenario.widget_details[0],
            Widget::Form => scenario.widget_details[1],
            Widget::Input => scenario.widget_details[2],
        };
        let heading = Style::default().fg(Color::Cyan).bold();
        let lines = vec![
            Line::styled(
                format!(
                    "Scenario {} / {}  [Tier {}]  {}",
                    self.scenario + 1,
                    SCENARIOS.len(),
                    scenario.tier,
                    scenario.title
                ),
                heading,
            ),
            Line::from(vec![
                Span::styled("Helix keys to try  ", heading),
                Span::raw(helix),
            ]),
            Line::from(vec![
                Span::styled("Vim keys to try  ", heading),
                Span::raw(vim),
            ]),
            Line::from(vec![
                Span::styled("What to look for  ", heading),
                Span::raw(scenario.expected),
            ]),
            Line::raw(details),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .block(Block::bordered().title("Guided Test"))
                .wrap(Wrap { trim: true }),
            area,
        );
    }
}

fn main() -> io::Result<()> {
    let mut session =
        CrosstermInputSession::install_with_options(CrosstermInputOptions::tui_defaults())?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut app = App::new();

    let result = (|| {
        loop {
            app.update_cursor_style()?;
            terminal.draw(|frame| app.draw(frame))?;
            if !app.handle_event(session.read_event()?) {
                return Ok(());
            }
        }
    })();
    let uninstall = session.uninstall();
    let show_cursor = terminal.show_cursor();
    result.and(uninstall).and(show_cursor)
}
