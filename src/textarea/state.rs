// src/textarea/state.rs
#[cfg(all(feature = "commandline", feature = "keybindings"))]
use crate::commandline::CommandLineSubmit;
#[cfg(feature = "commandline")]
use crate::commandline::{CommandLineCommand, CommandLineRegistry, CommandLineState};
#[cfg(feature = "cursor-style")]
use crate::cursor::CursorManager;
#[cfg(feature = "gui")]
use crate::gui_utils::{compute_h_scroll_with_padding, effective_right_pad};
#[cfg(feature = "keybindings")]
use crate::keybindings::CanvasKeyBindings;
#[cfg(all(feature = "commandline", feature = "keybindings"))]
use crate::keybindings::KeyEventOutcome;
use crate::textarea::provider::{TextAreaDataProvider, TextAreaProvider};
use crate::{
    canvas::modes::AppMode,
    canvas::state::{EditorState, SelectionState},
    editor::EditorCore,
};
#[cfg(feature = "cursor-style")]
use std::io;
#[cfg(feature = "gui")]
use std::{fmt, str::FromStr};

#[cfg(feature = "gui")]
use ratatui::{layout::Rect, widgets::Block};

#[cfg(feature = "gui")]
use unicode_width::UnicodeWidthChar;

#[cfg(feature = "gui")]
fn normalize_indent(width: u16, indent: u16) -> u16 {
    indent.min(width.saturating_sub(1))
}

#[cfg(feature = "gui")]
pub(crate) fn continuation_prefix(width: u16, indent: u16) -> String {
    if width == 0 {
        return String::new();
    }

    let max_cols = width.saturating_sub(1) as usize;
    let spaces = (indent as usize).min(max_cols.saturating_sub(1));
    let mut prefix = " ".repeat(spaces);
    if prefix.chars().count() < max_cols {
        prefix.push('↪');
    }
    if prefix.chars().count() < max_cols {
        prefix.push(' ');
    }
    prefix
}

#[cfg(feature = "gui")]
pub(crate) fn continuation_prefix_width(width: u16, indent: u16) -> u16 {
    continuation_prefix(width, indent)
        .chars()
        .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0) as u16)
        .sum()
}

#[cfg(feature = "gui")]
fn indent_prefix_cols(width: u16, indent: u16) -> u16 {
    continuation_prefix_width(width, normalize_indent(width, indent))
}

#[cfg(feature = "gui")]
pub(crate) fn count_wrapped_rows_indented(s: &str, width: u16, indent: u16) -> u16 {
    crate::gui_utils::wrapped_row_count_with_prefix(s, width, indent_prefix_cols(width, indent))
}

#[cfg(feature = "gui")]
fn wrapped_rows_to_cursor_indented(
    s: &str,
    width: u16,
    indent: u16,
    cursor_chars: usize,
) -> (u16, u16) {
    if width == 0 {
        return (0, 0);
    }
    let (row, col) = crate::gui_utils::wrapped_cursor_position_with_prefix(
        s,
        cursor_chars,
        width,
        indent_prefix_cols(width, indent),
    );
    (row, col.min(width.saturating_sub(1)))
}

#[cfg(feature = "gui")]
pub(crate) fn wrap_segment_ranges(s: &str, width: u16, indent: u16) -> Vec<(usize, usize)> {
    crate::gui_utils::wrap_segment_ranges_with_prefix(s, width, indent_prefix_cols(width, indent))
}

#[cfg(feature = "gui")]
fn char_index_for_visual_col(
    s: &str,
    start: usize,
    end: usize,
    prefix_cols: u16,
    target_col: u16,
) -> usize {
    if start >= end {
        return start;
    }
    if target_col <= prefix_cols {
        return start;
    }

    let mut col = prefix_cols;
    for (char_idx, ch) in s
        .chars()
        .enumerate()
        .skip(start)
        .take(end.saturating_sub(start))
    {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if col.saturating_add(w) > target_col {
            return char_idx;
        }
        col = col.saturating_add(w);
    }

    end
}

/// Outcome of feeding a single input event to a [`TextAreaState`].
///
/// Unlike the single-line input there is no `Submitted` variant: in a textarea
/// `Enter` inserts a newline rather than submitting. Hosts can use `Ignored` to
/// detect keys the textarea did not consume (e.g. to drive focus handoff).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAreaEventOutcome {
    /// The event was not recognized/consumed by the textarea.
    Ignored,
    /// The event was handled (text edited or cursor moved).
    Handled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOverflowMode {
    Indicator { ch: char },
    Wrap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextAreaSearchMatch {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

#[cfg(feature = "commandline")]
pub struct TextAreaCommandLineState {
    state: CommandLineState,
    commands: CommandLineRegistry,
}

#[cfg(feature = "commandline")]
impl Default for TextAreaCommandLineState {
    fn default() -> Self {
        Self {
            state: CommandLineState::new(),
            commands: default_textarea_commandline_commands(),
        }
    }
}

#[cfg(feature = "commandline")]
impl TextAreaCommandLineState {
    pub fn state(&self) -> &CommandLineState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut CommandLineState {
        &mut self.state
    }

    pub fn commands(&self) -> &CommandLineRegistry {
        &self.commands
    }

    pub fn commands_mut(&mut self) -> &mut CommandLineRegistry {
        &mut self.commands
    }
}

#[cfg(feature = "commandline")]
fn default_textarea_commandline_commands() -> CommandLineRegistry {
    let mut registry = CommandLineRegistry::new();
    registry
        .register(
            CommandLineCommand::new("set-number")
                .alias("number")
                .alias("nu")
                .pattern(["set", "number"])
                .pattern(["set", "nu"]),
        )
        .unwrap()
        .register(
            CommandLineCommand::new("set-relative-number")
                .alias("relativenumber")
                .alias("rnu")
                .pattern(["set", "relativenumber"])
                .pattern(["set", "rnu"]),
        )
        .unwrap()
        .register(
            CommandLineCommand::new("set-no-number")
                .alias("nonumber")
                .alias("nonu")
                .pattern(["set", "nonumber"])
                .pattern(["set", "nonu"]),
        )
        .unwrap()
        .register(
            CommandLineCommand::new("no-highlight")
                .alias("noh")
                .alias("nohlsearch"),
        )
        .unwrap();
    registry
}

#[cfg(feature = "gui")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAreaLineNumberMode {
    None,
    Absolute,
    Relative,
}

#[cfg(feature = "gui")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseTextAreaLineNumberModeError {
    name: String,
}

#[cfg(feature = "gui")]
impl ParseTextAreaLineNumberModeError {
    pub fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(feature = "gui")]
impl fmt::Display for ParseTextAreaLineNumberModeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown textarea line number mode {:?}", self.name)
    }
}

#[cfg(feature = "gui")]
impl std::error::Error for ParseTextAreaLineNumberModeError {}

#[cfg(feature = "gui")]
impl TextAreaLineNumberMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TextAreaLineNumberMode::None => "none",
            TextAreaLineNumberMode::Absolute => "absolute",
            TextAreaLineNumberMode::Relative => "relative",
        }
    }
}

#[cfg(feature = "gui")]
impl FromStr for TextAreaLineNumberMode {
    type Err = ParseTextAreaLineNumberModeError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "none" => Ok(TextAreaLineNumberMode::None),
            "absolute" => Ok(TextAreaLineNumberMode::Absolute),
            "relative" => Ok(TextAreaLineNumberMode::Relative),
            _ => Err(ParseTextAreaLineNumberModeError {
                name: name.to_string(),
            }),
        }
    }
}

#[cfg(feature = "gui")]
impl fmt::Display for TextAreaLineNumberMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(all(test, feature = "gui"))]
mod line_number_mode_tests {
    use super::*;

    #[derive(Debug, serde::Deserialize, serde::Serialize)]
    struct LineNumberConfig {
        mode: TextAreaLineNumberMode,
    }

    #[test]
    fn line_number_modes_round_trip_through_traits_and_serde() {
        assert_eq!(
            "relative".parse::<TextAreaLineNumberMode>(),
            Ok(TextAreaLineNumberMode::Relative)
        );
        assert_eq!(TextAreaLineNumberMode::Absolute.to_string(), "absolute");
        assert_eq!(
            toml::from_str::<LineNumberConfig>("mode = \"none\"")
                .unwrap()
                .mode,
            TextAreaLineNumberMode::None
        );
        assert_eq!(
            toml::to_string(&LineNumberConfig {
                mode: TextAreaLineNumberMode::Relative,
            })
            .unwrap(),
            "mode = \"relative\"\n"
        );
    }
}

/// Multi-line textarea widget state.
///
/// Owns a shared editor core plus textarea-specific state and behavior. Editing,
/// cursor, and movement methods from the core are available directly, and the
/// core can be reached explicitly via [`TextAreaState::core`] /
/// [`TextAreaState::core_mut`]. With the `validation` and `computed` features
/// enabled, the corresponding helper methods are re-exposed as inherent methods
/// on this type.
pub struct TextAreaState<P: TextAreaDataProvider = TextAreaProvider> {
    pub(crate) core: EditorCore<P>,
    pub(crate) scroll_y: u16,
    pub(crate) placeholder: Option<String>,
    pub(crate) overflow_mode: TextOverflowMode,
    pub(crate) h_scroll: u16,
    pub(crate) search_query: Option<String>,
    pub(crate) active_search_match: Option<TextAreaSearchMatch>,
    /// A Helix command waiting for the next literal character (`f`, `t`, `r`, …).
    pub(crate) helix_pending: Option<crate::textarea::actions::selection::helix::HelixPending>,
    /// The last `f`/`t`/`F`/`T` for `Alt-.` to repeat.
    pub(crate) helix_last_find: Option<crate::textarea::actions::selection::helix::HelixFind>,
    /// A Vim command waiting for the next literal character (`f`, `t`, `r`, …).
    pub(crate) vim_pending: Option<crate::textarea::actions::selection::vim::VimPending>,
    /// The last `f`/`t`/`F`/`T` for `;`/`,` to repeat.
    pub(crate) vim_last_find: Option<crate::textarea::actions::selection::vim::VimFind>,
    #[cfg(feature = "gui")]
    pub(crate) line_number_mode: TextAreaLineNumberMode,
    #[cfg(feature = "gui")]
    pub(crate) wrap_indent_cols: u16,
    #[cfg(feature = "gui")]
    pub(crate) viewport_width: u16,
    #[cfg(feature = "gui")]
    pub(crate) viewport_height: u16,
    #[cfg(feature = "gui")]
    pub(crate) edited_this_frame: bool,
    #[cfg(feature = "commandline")]
    pub(crate) commandline: Option<TextAreaCommandLineState>,
}

impl<P: TextAreaDataProvider + Default> Default for TextAreaState<P> {
    fn default() -> Self {
        Self {
            core: EditorCore::new(P::default()),
            scroll_y: 0,
            placeholder: None,
            overflow_mode: TextOverflowMode::Indicator { ch: '$' },
            h_scroll: 0,
            search_query: None,
            active_search_match: None,
            helix_pending: None,
            helix_last_find: None,
            vim_pending: None,
            vim_last_find: None,
            #[cfg(feature = "gui")]
            line_number_mode: TextAreaLineNumberMode::None,
            #[cfg(feature = "gui")]
            wrap_indent_cols: 0,
            #[cfg(feature = "gui")]
            viewport_width: 80,
            #[cfg(feature = "gui")]
            viewport_height: 10,
            #[cfg(feature = "gui")]
            edited_this_frame: false,
            #[cfg(feature = "commandline")]
            commandline: None,
        }
    }
}

impl<P: TextAreaDataProvider> std::ops::Deref for TextAreaState<P> {
    type Target = EditorCore<P>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl<P: TextAreaDataProvider> std::ops::DerefMut for TextAreaState<P> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.core
    }
}

impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn with_provider(provider: P) -> Self {
        Self {
            core: EditorCore::new(provider),
            scroll_y: 0,
            placeholder: None,
            overflow_mode: TextOverflowMode::Indicator { ch: '$' },
            h_scroll: 0,
            search_query: None,
            active_search_match: None,
            helix_pending: None,
            helix_last_find: None,
            vim_pending: None,
            vim_last_find: None,
            #[cfg(feature = "gui")]
            line_number_mode: TextAreaLineNumberMode::None,
            #[cfg(feature = "gui")]
            wrap_indent_cols: 0,
            #[cfg(feature = "gui")]
            viewport_width: 80,
            #[cfg(feature = "gui")]
            viewport_height: 10,
            #[cfg(feature = "gui")]
            edited_this_frame: false,
            #[cfg(feature = "commandline")]
            commandline: None,
        }
    }

    pub fn from_text<S: Into<String>>(text: S) -> Self {
        Self::with_provider(P::from_text(text.into()))
    }

    #[cfg(feature = "commandline")]
    pub fn use_default_commandline(&mut self) {
        self.commandline = Some(TextAreaCommandLineState::default());
    }

    #[cfg(feature = "commandline")]
    pub fn commandline(&self) -> Option<&TextAreaCommandLineState> {
        self.commandline.as_ref()
    }

    #[cfg(feature = "commandline")]
    pub fn commandline_mut(&mut self) -> Option<&mut TextAreaCommandLineState> {
        self.commandline.as_mut()
    }

    #[cfg(all(feature = "gui", feature = "commandline"))]
    pub fn commandline_textarea_area(&self, area: Rect) -> Rect {
        if self.commandline.is_some() {
            Rect {
                height: area.height.saturating_sub(1),
                ..area
            }
        } else {
            area
        }
    }

    #[cfg(all(feature = "gui", feature = "commandline"))]
    pub fn cursor_with_commandline(&self, area: Rect, block: Option<&Block<'_>>) -> (u16, u16) {
        self.cursor(area, block)
    }

    #[cfg(all(
        feature = "commandline",
        feature = "keybindings",
        feature = "crossterm"
    ))]
    pub fn handle_key_event_with_commandline(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> KeyEventOutcome {
        self.handle_key_event(key)
    }

    #[cfg(all(feature = "commandline", feature = "keybindings"))]
    pub(crate) fn apply_default_commandline_submit(&mut self, submit: CommandLineSubmit) {
        let is_helix = self.core.keybinding_paradigm().is_helix();
        match submit {
            CommandLineSubmit::SearchForward(query) => {
                self.set_search_query(query);
                self.find_next();
                if is_helix {
                    self.select_active_search_match_helix();
                }
            }
            CommandLineSubmit::SearchBackward(query) => {
                self.set_search_query(query);
                self.find_previous();
                if is_helix {
                    self.select_active_search_match_helix();
                }
            }
            CommandLineSubmit::Command(command) => self.apply_default_commandline_command(&command),
        }
    }

    #[cfg(all(feature = "commandline", feature = "keybindings"))]
    pub(crate) fn apply_default_commandline_command(&mut self, command: &str) {
        let Some(commandline) = &self.commandline else {
            return;
        };
        let Ok(invocation) = commandline.commands.dispatch(command) else {
            return;
        };

        match invocation.command.name.as_str() {
            #[cfg(feature = "gui")]
            "set-number" => self.show_absolute_line_numbers(),
            #[cfg(feature = "gui")]
            "set-relative-number" => self.show_relative_line_numbers(),
            #[cfg(feature = "gui")]
            "set-no-number" => self.hide_line_numbers(),
            "no-highlight" => self.clear_search(),
            _ => {}
        }
    }

    pub fn text(&self) -> String {
        self.core.data_provider().to_text()
    }

    pub fn set_text<S: Into<String>>(&mut self, text: S) {
        self.core.data_provider_mut().set_text(text.into());
        self.core.ui_state.current_field = 0;
        self.core.set_cursor_raw(0);
        self.active_search_match = None;
    }

    pub fn set_placeholder<S: Into<String>>(&mut self, s: S) {
        self.placeholder = Some(s.into());
    }

    pub fn use_overflow_indicator(&mut self, ch: char) {
        self.overflow_mode = TextOverflowMode::Indicator { ch };
    }

    pub fn use_wrap(&mut self) {
        self.overflow_mode = TextOverflowMode::Wrap;
    }

    pub fn set_search_query<S: Into<String>>(&mut self, query: S) {
        let query = query.into();
        if query.is_empty() {
            self.clear_search();
        } else {
            self.search_query = Some(query);
            self.active_search_match = None;
        }
    }

    pub fn clear_search(&mut self) {
        self.search_query = None;
        self.active_search_match = None;
    }

    pub fn search_query(&self) -> Option<&str> {
        self.search_query.as_deref()
    }

    pub fn active_search_match(&self) -> Option<TextAreaSearchMatch> {
        // Self-validate: a stored match goes stale as soon as the text is
        // edited (delete/change/paste shift positions). Only report it while the
        // text it points at still equals the query, so a deleted match's
        // highlight disappears instead of landing on whatever shifted into place.
        let m = self.active_search_match?;
        let query = self.search_query.as_deref()?;
        let provider = self.core.data_provider();
        if m.line >= provider.line_count() || m.end <= m.start {
            return None;
        }
        let actual: String = provider
            .field_value(m.line)
            .chars()
            .skip(m.start)
            .take(m.end - m.start)
            .collect();
        (actual == query).then_some(m)
    }

    pub fn search_matches_in_line(&self, line_idx: usize) -> Vec<TextAreaSearchMatch> {
        let Some(query) = self.search_query.as_deref() else {
            return Vec::new();
        };
        if query.is_empty() || line_idx >= self.core.data_provider().line_count() {
            return Vec::new();
        }

        let line = self.core.data_provider().field_value(line_idx);
        line.match_indices(query)
            .map(|(byte_start, matched)| {
                let start = line[..byte_start].chars().count();
                let end = start + matched.chars().count();
                TextAreaSearchMatch {
                    line: line_idx,
                    start,
                    end,
                }
            })
            .collect()
    }

    pub fn search_matches(&self) -> Vec<TextAreaSearchMatch> {
        let mut matches = Vec::new();
        let total = self.core.data_provider().line_count();
        for line_idx in 0..total {
            matches.extend(self.search_matches_in_line(line_idx));
        }
        matches
    }

    pub fn find_next(&mut self) -> bool {
        let matches = self.search_matches();
        if matches.is_empty() {
            self.active_search_match = None;
            return false;
        }

        let cursor = (self.current_field(), self.cursor_position());
        let target = matches
            .iter()
            .copied()
            .find(|m| (m.line, m.start) > cursor)
            .unwrap_or(matches[0]);
        self.move_to_search_match(target)
    }

    pub fn find_previous(&mut self) -> bool {
        let matches = self.search_matches();
        if matches.is_empty() {
            self.active_search_match = None;
            return false;
        }

        let cursor = (self.current_field(), self.cursor_position());
        let target = matches
            .iter()
            .rev()
            .copied()
            .find(|m| (m.line, m.start) < cursor)
            .unwrap_or(*matches.last().unwrap());
        self.move_to_search_match(target)
    }

    fn move_to_search_match(&mut self, target: TextAreaSearchMatch) -> bool {
        let moved = self.core.transition_to_field(target.line).is_ok();
        self.core
            .set_cursor_for_mode(target.start, self.core.current_text().chars().count());
        self.active_search_match = Some(target);
        moved
    }

    pub fn set_wrap_indent_cols(&mut self, cols: u16) {
        #[cfg(feature = "gui")]
        {
            self.wrap_indent_cols = cols;
        }
    }

    #[cfg(feature = "gui")]
    pub fn set_line_number_mode(&mut self, mode: TextAreaLineNumberMode) {
        self.line_number_mode = mode;
        self.h_scroll = 0;
    }

    #[cfg(feature = "gui")]
    pub fn line_number_mode(&self) -> TextAreaLineNumberMode {
        self.line_number_mode
    }

    #[cfg(feature = "gui")]
    pub fn show_absolute_line_numbers(&mut self) {
        self.set_line_number_mode(TextAreaLineNumberMode::Absolute);
    }

    #[cfg(feature = "gui")]
    pub fn show_relative_line_numbers(&mut self) {
        self.set_line_number_mode(TextAreaLineNumberMode::Relative);
    }

    #[cfg(feature = "gui")]
    pub fn hide_line_numbers(&mut self) {
        self.set_line_number_mode(TextAreaLineNumberMode::None);
    }

    #[cfg(feature = "gui")]
    pub(crate) fn line_number_gutter_width(&self) -> u16 {
        if matches!(self.line_number_mode, TextAreaLineNumberMode::None) {
            return 0;
        }

        let line_count = self.core.data_provider().line_count().max(1);
        let digits = line_count.ilog10() as u16 + 1;
        digits.saturating_add(1)
    }

    #[cfg(feature = "gui")]
    pub(crate) fn content_area(&self, inner: Rect) -> Rect {
        let gutter_width = self.line_number_gutter_width().min(inner.width);
        Rect {
            x: inner.x.saturating_add(gutter_width),
            y: inner.y,
            width: inner.width.saturating_sub(gutter_width),
            height: inner.height,
        }
    }

    #[cfg(feature = "gui")]
    pub(crate) fn line_number_prefix(&self, line_idx: usize, first_visual_row: bool) -> String {
        let width = self.line_number_gutter_width() as usize;
        if width == 0 {
            return String::new();
        }

        if !first_visual_row {
            return " ".repeat(width);
        }

        let number = match self.line_number_mode {
            TextAreaLineNumberMode::None => return String::new(),
            TextAreaLineNumberMode::Absolute => line_idx.saturating_add(1),
            TextAreaLineNumberMode::Relative if line_idx == self.current_field() => {
                line_idx.saturating_add(1)
            }
            TextAreaLineNumberMode::Relative => line_idx.abs_diff(self.current_field()),
        };

        format!("{number:>digits$} ", digits = width.saturating_sub(1))
    }

    #[cfg(feature = "gui")]
    fn visual_rows_before_line_and_intra_indented(&self, width: u16, line_idx: usize) -> u16 {
        let provider = self.core.data_provider();
        let mut acc: u16 = 0;
        let indent = self.wrap_indent_cols;

        for i in 0..line_idx {
            let s = provider.field_value(i);
            acc = acc.saturating_add(count_wrapped_rows_indented(s, width, indent));
        }
        acc
    }

    #[cfg(feature = "gui")]
    pub fn cursor(&self, area: Rect, block: Option<&Block<'_>>) -> (u16, u16) {
        #[cfg(feature = "commandline")]
        {
            if let Some(commandline) = &self.commandline {
                if commandline.state.is_active() {
                    return commandline.state.cursor(area);
                }
            }
        }

        #[cfg(feature = "commandline")]
        let area = self.commandline_textarea_area(area);

        let inner = if let Some(b) = block {
            b.inner(area)
        } else {
            area
        };
        let inner = self.content_area(inner);
        let line_idx = self.current_field();

        match self.overflow_mode {
            TextOverflowMode::Wrap => {
                let width = inner.width;
                let y_top = inner.y;
                let indent = self.wrap_indent_cols;

                if width == 0 {
                    let prefix = self.visual_rows_before_line_and_intra_indented(1, line_idx);
                    let y = y_top.saturating_add(prefix.saturating_sub(self.scroll_y));
                    return (inner.x, y);
                }

                let prefix_rows = self.visual_rows_before_line_and_intra_indented(width, line_idx);
                let current_line = self.current_text();
                let col_chars = self.display_cursor_position();

                let (subrow, x_cols) =
                    wrapped_rows_to_cursor_indented(current_line, width, indent, col_chars);

                let caret_vis_row = prefix_rows.saturating_add(subrow);
                let y = y_top.saturating_add(caret_vis_row.saturating_sub(self.scroll_y));
                let x = inner.x.saturating_add(x_cols);
                (x, y)
            }
            TextOverflowMode::Indicator { .. } => {
                let y = inner.y + (line_idx as u16).saturating_sub(self.scroll_y);
                let current_line = self.current_text();
                let col = self.display_cursor_position();

                let mut x_cols: u16 = 0;
                let mut total_cols: u16 = 0;
                for (i, ch) in current_line.chars().enumerate() {
                    let w = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
                    if i < col {
                        x_cols = x_cols.saturating_add(w);
                    }
                    total_cols = total_cols.saturating_add(w);
                }

                let left_cols = if self.h_scroll > 0 { 1 } else { 0 };

                let mut x_off_visible = x_cols
                    .saturating_sub(self.h_scroll)
                    .saturating_add(left_cols);

                let limit = inner
                    .width
                    .saturating_sub(1 + effective_right_pad(x_cols, total_cols));

                if x_off_visible > limit {
                    x_off_visible = limit;
                }

                let x = inner.x.saturating_add(x_off_visible);
                (x, y)
            }
        }
    }

    #[cfg(feature = "gui")]
    pub(crate) fn ensure_visible(&mut self, area: Rect, block: Option<&Block<'_>>) {
        let inner = if let Some(b) = block {
            b.inner(area)
        } else {
            area
        };
        let inner = self.content_area(inner);
        if inner.height == 0 {
            return;
        }
        self.viewport_width = inner.width;
        self.viewport_height = inner.height;

        match self.overflow_mode {
            TextOverflowMode::Indicator { .. } => {
                let line_idx_u16 = self.current_field() as u16;
                if line_idx_u16 < self.scroll_y {
                    self.scroll_y = line_idx_u16;
                } else if line_idx_u16 >= self.scroll_y + inner.height {
                    self.scroll_y = line_idx_u16.saturating_sub(inner.height - 1);
                }

                let width = inner.width;
                if width == 0 {
                    return;
                }

                let current_line = self.current_text();
                let mut total_cols: u16 = 0;
                for ch in current_line.chars() {
                    total_cols =
                        total_cols.saturating_add(UnicodeWidthChar::width(ch).unwrap_or(0) as u16);
                }
                if total_cols <= width {
                    self.h_scroll = 0;
                    return;
                }

                let col = self.display_cursor_position();
                let mut cursor_cols: u16 = 0;
                for (i, ch) in current_line.chars().enumerate() {
                    if i >= col {
                        break;
                    }
                    cursor_cols =
                        cursor_cols.saturating_add(UnicodeWidthChar::width(ch).unwrap_or(0) as u16);
                }

                let (target_h, _left_cols) =
                    compute_h_scroll_with_padding(cursor_cols, total_cols, width);

                if target_h > self.h_scroll {
                    self.h_scroll = target_h;
                } else if cursor_cols < self.h_scroll {
                    self.h_scroll = cursor_cols;
                }
            }
            TextOverflowMode::Wrap => {
                let width = inner.width;
                if width == 0 {
                    self.h_scroll = 0;
                    return;
                }

                let indent = self.wrap_indent_cols;
                let line_idx = self.current_field();

                let prefix_rows = self.visual_rows_before_line_and_intra_indented(width, line_idx);

                let current_line = self.current_text();
                let col = self.display_cursor_position();

                let (subrow, _x_cols) =
                    wrapped_rows_to_cursor_indented(current_line, width, indent, col);

                let caret_vis_row = prefix_rows.saturating_add(subrow);

                let top = self.scroll_y;
                let height = inner.height;

                if caret_vis_row < top {
                    self.scroll_y = caret_vis_row;
                } else {
                    let bottom = top.saturating_add(height.saturating_sub(1));
                    if caret_vis_row > bottom {
                        let shift = caret_vis_row.saturating_sub(bottom);
                        self.scroll_y = top.saturating_add(shift);
                    }
                }

                self.h_scroll = 0;
            }
        }
    }

    #[cfg(feature = "gui")]
    pub(crate) fn move_visual_line_helix(&mut self, down: bool, count: usize) -> bool {
        if !matches!(self.overflow_mode, TextOverflowMode::Wrap) || self.viewport_width == 0 {
            let mut moved = false;
            for _ in 0..count.max(1) {
                moved |= if down {
                    self.move_down()
                } else {
                    self.move_up()
                };
            }
            return moved;
        }

        let mut moved = false;
        let target_col = self
            .core
            .ui_state
            .ideal_cursor_column
            .min(u16::MAX as usize) as u16;
        for _ in 0..count.max(1) {
            moved |= self.move_visual_line_once(down, target_col);
        }
        self.core.ui_state.ideal_cursor_column = target_col as usize;
        moved
    }

    #[cfg(feature = "gui")]
    fn move_visual_line_once(&mut self, down: bool, target_col: u16) -> bool {
        let width = self.viewport_width;
        let indent = self.wrap_indent_cols;
        let line_idx = self.current_field();
        let current_line = self.current_text().to_string();
        let cursor = self.display_cursor_position();
        let (subrow, _cursor_col) =
            wrapped_rows_to_cursor_indented(&current_line, width, indent, cursor);
        let current_ranges = wrap_segment_ranges(&current_line, width, indent);

        let target_line = if down {
            if (subrow as usize) + 1 < current_ranges.len() {
                Some(line_idx)
            } else if line_idx + 1 < self.core.data_provider().field_count() {
                Some(line_idx + 1)
            } else {
                None
            }
        } else if subrow > 0 {
            Some(line_idx)
        } else if line_idx > 0 {
            Some(line_idx - 1)
        } else {
            None
        };

        let Some(target_line) = target_line else {
            return false;
        };

        let target_text = self
            .core
            .data_provider()
            .field_value(target_line)
            .to_string();
        let target_ranges = wrap_segment_ranges(&target_text, width, indent);
        let target_subrow = if target_line == line_idx {
            if down {
                subrow as usize + 1
            } else {
                subrow.saturating_sub(1) as usize
            }
        } else if down {
            0
        } else {
            target_ranges.len().saturating_sub(1)
        };

        let (start, end) = target_ranges
            .get(target_subrow)
            .copied()
            .unwrap_or((0, target_text.chars().count()));
        let prefix_cols = if target_subrow == 0 {
            0
        } else {
            continuation_prefix_width(width, indent)
        };
        let target_pos =
            char_index_for_visual_col(&target_text, start, end, prefix_cols, target_col);

        if target_line != line_idx && self.core.transition_to_field(target_line).is_err() {
            return false;
        }
        let char_len = self.current_text().chars().count();
        self.core.set_cursor_for_mode(target_pos, char_len);
        self.core.ui_state.ideal_cursor_column = target_col as usize;
        true
    }

    #[cfg(feature = "gui")]
    pub(crate) fn take_edited_flag(&mut self) -> bool {
        let v = self.edited_this_frame;
        self.edited_this_frame = false;
        v
    }
}

impl<P: TextAreaDataProvider> TextAreaState<P> {
    /// Borrow the underlying [`EditorCore`].
    ///
    /// `TextAreaState` owns an editor core plus textarea behavior. Use this for
    /// core functionality not re-exposed directly on the wrapper.
    /// Borrow the underlying [`EditorCore`].
    pub fn core(&self) -> &EditorCore<P> {
        &self.core
    }

    /// Mutably borrow the underlying [`EditorCore`].
    pub fn core_mut(&mut self) -> &mut EditorCore<P> {
        &mut self.core
    }

    pub fn editor(&self) -> &EditorCore<P> {
        &self.core
    }

    pub fn editor_mut(&mut self) -> &mut EditorCore<P> {
        &mut self.core
    }

    pub fn current_field(&self) -> usize {
        self.core.current_field()
    }

    pub fn cursor_position(&self) -> usize {
        self.core.cursor_position()
    }

    pub fn current_text(&self) -> &str {
        self.core.current_text()
    }

    pub fn mode(&self) -> AppMode {
        self.core.mode()
    }

    pub fn ui_state(&self) -> &EditorState {
        self.core.ui_state()
    }

    pub fn selection_state(&self) -> &SelectionState {
        self.core.selection_state()
    }

    pub(crate) fn selection_endpoints(&self) -> ((usize, usize), (usize, usize)) {
        self.core.selection_endpoints()
    }

    pub fn data_provider(&self) -> &P {
        self.core.data_provider()
    }

    pub fn data_provider_mut(&mut self) -> &mut P {
        self.core.data_provider_mut()
    }

    pub fn move_left(&mut self) -> anyhow::Result<()> {
        self.core.move_left()
    }

    pub fn move_right(&mut self) -> anyhow::Result<()> {
        self.core.move_right()
    }

    pub fn move_up(&mut self) -> bool {
        self.core.move_up()
    }

    pub fn move_down(&mut self) -> bool {
        self.core.move_down()
    }

    pub fn move_first_line(&mut self) -> anyhow::Result<()> {
        self.core.move_first_line()
    }

    pub fn move_last_line(&mut self) -> anyhow::Result<()> {
        self.core.move_last_line()
    }

    pub fn move_line_start(&mut self) {
        self.core.move_line_start();
    }

    pub fn move_line_end(&mut self) {
        self.core.move_line_end();
    }

    pub fn set_cursor_position(&mut self, position: usize) {
        self.core.set_cursor_position(position);
    }

    pub(crate) fn transition_to_field(&mut self, new_field: usize) -> anyhow::Result<()> {
        self.core.transition_to_field(new_field)
    }

    pub fn enter_edit_mode(&mut self) {
        self.core.enter_edit_mode();
    }

    pub fn exit_edit_mode(&mut self) -> anyhow::Result<()> {
        self.core.exit_edit_mode()
    }

    pub fn set_mode(&mut self, mode: AppMode) {
        self.core.set_mode(mode);
    }

    pub fn is_highlight_mode(&self) -> bool {
        self.core.is_highlight_mode()
    }

    pub fn enter_highlight_mode(&mut self) {
        self.core.enter_highlight_mode();
    }

    pub fn enter_highlight_line_mode(&mut self) {
        self.core.enter_highlight_line_mode();
    }

    pub fn exit_highlight_mode(&mut self) {
        self.core.exit_highlight_mode();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn enter_edit_mode_vim(&mut self) {
        self.core.enter_edit_mode_vim();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn set_mode_vim(&mut self, mode: AppMode) {
        self.core.set_mode_vim(mode);
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn exit_highlight_mode_vim(&mut self) {
        self.core.exit_highlight_mode_vim();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn enter_edit_mode_helix(&mut self) {
        self.core.enter_edit_mode_helix();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn ensure_helix_primary_selection(&mut self) {
        self.core.ensure_helix_primary_selection();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn collapse_selection_to_cursor(&mut self) {
        self.core.collapse_selection_to_cursor();
    }

    #[cfg(feature = "keybindings")]
    pub(crate) fn exit_highlight_mode_emacs(&mut self) {
        self.core.exit_highlight_mode_emacs();
    }

    pub fn insert_char(&mut self, ch: char) -> anyhow::Result<()> {
        self.core.insert_char(ch)
    }

    pub fn insert_text(&mut self, text: &str) -> anyhow::Result<()> {
        self.core.insert_text(text)
    }

    pub fn delete_backward(&mut self) -> anyhow::Result<()> {
        self.core.delete_backward()
    }

    pub fn delete_forward(&mut self) -> anyhow::Result<()> {
        self.core.delete_forward()
    }

    /// Install a built-in keybinding preset and its editing paradigm.
    #[cfg(feature = "keybindings")]
    pub fn use_keybinding_preset(
        &mut self,
        preset: crate::keybindings::BuiltinCanvasKeybindingPreset,
    ) {
        self.core.set_keybinding_preset(preset);
    }

    /// Set custom keybindings for this textarea instance.
    #[cfg(feature = "keybindings")]
    pub fn set_keybindings(&mut self, keybindings: CanvasKeyBindings) {
        self.core.set_keybindings(keybindings);
    }

    /// Move to the start of the next word.
    pub fn move_word_next(&mut self) {
        self.core.move_word_next();
    }

    /// Move to the start of the previous word.
    pub fn move_word_prev(&mut self) {
        self.core.move_word_prev();
    }

    /// Move to the end of the current/next word.
    pub fn move_word_end(&mut self) {
        self.core.move_word_end();
    }

    /// Move to the end of the previous word.
    pub fn move_word_end_prev(&mut self) {
        self.core.move_word_end_prev();
    }

    /// Move to the start of the next WORD (whitespace-delimited, vim `W`).
    pub fn move_big_word_next(&mut self) {
        self.core.move_big_word_next();
    }

    /// Move to the start of the previous WORD (vim `B`).
    pub fn move_big_word_prev(&mut self) {
        self.core.move_big_word_prev();
    }

    /// Move to the end of the current/next WORD (vim `E`).
    pub fn move_big_word_end(&mut self) {
        self.core.move_big_word_end();
    }

    /// Move to the end of the previous WORD (vim `gE`).
    pub fn move_big_word_end_prev(&mut self) {
        self.core.move_big_word_end_prev();
    }

    /// Enter edit mode with the cursor positioned for append (vim `a`).
    pub fn enter_append_mode(&mut self) {
        self.core.enter_append_mode();
    }

    /// The current line's display text (mask/formatter-aware when the
    /// `validation` feature is enabled; otherwise the raw text).
    #[cfg(feature = "validation")]
    pub fn current_display_text(&self) -> String {
        self.core.current_display_text()
    }

    /// The current line's text (raw; no validation feature for masking).
    #[cfg(not(feature = "validation"))]
    pub fn current_display_text(&self) -> String {
        self.core.current_text().to_string()
    }

    /// Cursor position in display coordinates (accounts for a display mask).
    pub fn display_cursor_position(&self) -> usize {
        self.core.display_cursor_position()
    }

    /// Update the terminal cursor style to match the textarea's current mode.
    ///
    /// Unlike the single-line input (which is always insert-style), the textarea
    /// honours the editor's mode: in vim mode this yields a steady block cursor
    /// in normal mode and a bar cursor in insert mode. With the
    /// `cursor-style` feature disabled this is a no-op.
    #[cfg(feature = "cursor-style")]
    pub fn update_cursor_style(&self) -> io::Result<()> {
        CursorManager::update_for_mode(self.core.mode())
    }

    /// No-op when the `cursor-style` feature is disabled.
    #[cfg(not(feature = "cursor-style"))]
    pub fn update_cursor_style(&self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Validation helpers, re-exposed from the underlying [`EditorCore`] so they are
/// part of `TextAreaState`'s own public API.
#[cfg(feature = "validation")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn set_validation_enabled(&mut self, enabled: bool) {
        self.core.set_validation_enabled(enabled);
    }

    pub fn is_validation_enabled(&self) -> bool {
        self.core.is_validation_enabled()
    }

    pub fn set_field_validation(
        &mut self,
        field_index: usize,
        config: crate::validation::ValidationConfig,
    ) {
        self.core.set_field_validation(field_index, config);
    }

    pub fn remove_field_validation(&mut self, field_index: usize) {
        self.core.remove_field_validation(field_index);
    }

    pub fn validate_current_field(&mut self) -> crate::validation::ValidationResult {
        self.core.validate_current_field()
    }

    pub fn validate_field(
        &mut self,
        field_index: usize,
    ) -> Option<crate::validation::ValidationResult> {
        self.core.validate_field(field_index)
    }

    pub fn clear_validation_results(&mut self) {
        self.core.clear_validation_results();
    }

    pub fn validation_summary(&self) -> crate::validation::ValidationSummary {
        self.core.validation_summary()
    }

    pub fn can_switch_fields(&self) -> bool {
        self.core.can_switch_fields()
    }

    pub fn field_switch_block_reason(&self) -> Option<String> {
        self.core.field_switch_block_reason()
    }

    pub fn last_switch_block(&self) -> Option<&str> {
        self.core.last_switch_block()
    }

    pub fn current_limits_status_text(&self) -> Option<String> {
        self.core.current_limits_status_text()
    }

    pub fn current_formatter_warning(&self) -> Option<String> {
        self.core.current_formatter_warning()
    }

    pub fn external_validation_of(
        &self,
        field_index: usize,
    ) -> crate::validation::ExternalValidationState {
        self.core.external_validation_of(field_index)
    }

    pub fn clear_all_external_validation(&mut self) {
        self.core.clear_all_external_validation();
    }

    pub fn clear_external_validation(&mut self, field_index: usize) {
        self.core.clear_external_validation(field_index);
    }

    pub fn set_external_validation(
        &mut self,
        field_index: usize,
        state: crate::validation::ExternalValidationState,
    ) {
        self.core.set_external_validation(field_index, state);
    }

    pub fn set_external_validation_callback<F>(&mut self, callback: F)
    where
        F: FnMut(usize, &str) -> crate::validation::ExternalValidationState + Send + Sync + 'static,
    {
        self.core.set_external_validation_callback(callback);
    }
}

/// Computed-field helpers, re-exposed from the underlying [`EditorCore`].
#[cfg(feature = "computed")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn register_computed_provider<C>(&mut self, provider: &C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.register_computed_provider(provider);
    }

    pub fn set_computed_provider<C>(&mut self, provider: C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.set_computed_provider(provider);
    }

    pub fn recompute_fields<C>(&mut self, provider: &mut C, field_indices: &[usize])
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.recompute_fields(provider, field_indices);
    }

    pub fn recompute_all_fields<C>(&mut self, provider: &mut C)
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.recompute_all_fields(provider);
    }

    pub fn on_field_changed<C>(&mut self, provider: &mut C, changed_field: usize)
    where
        C: crate::computed::ComputedProvider,
    {
        self.core.on_field_changed(provider, changed_field);
    }

    pub fn effective_field_value(&self, field_index: usize) -> String {
        self.core.effective_field_value(field_index)
    }
}

/// Undo/redo, re-exposed from the underlying [`EditorCore`].
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn undo(&mut self) -> bool {
        self.core.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.core.redo()
    }

    pub fn can_undo(&self) -> bool {
        self.core.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.core.can_redo()
    }

    pub fn clear_history(&mut self) {
        self.core.clear_history();
    }

    pub fn set_history_limit(&mut self, limit: usize) {
        self.core.set_history_limit(limit);
    }
}

/// Dropdown suggestions, re-exposed from the underlying [`EditorCore`] so that
/// `TextInput`, `TextArea`, and `TextFormState` all share one suggestions
/// mechanism. Render the dropdown with
/// `canvas::suggestions::render::render_suggestions_dropdown(.., self.core())`.
#[cfg(feature = "suggestions")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub fn open_suggestions(&mut self, field_index: usize) {
        self.core.open_suggestions(field_index);
    }

    pub fn check_suggestion_trigger(&mut self) {
        self.core.check_suggestion_trigger();
    }

    pub fn trigger_suggestions(&mut self) -> Option<(usize, String)> {
        self.core.trigger_suggestions()
    }

    pub fn apply_suggestions(&mut self, items: Vec<crate::SuggestionItem>) {
        self.core.apply_suggestions(items);
    }

    pub fn update_suggestions(&mut self, items: Vec<crate::SuggestionItem>) {
        self.core.update_suggestions(items);
    }

    pub fn dismiss_suggestions(&mut self) {
        self.core.dismiss_suggestions();
    }

    pub fn cancel_suggestions(&mut self) {
        self.core.cancel_suggestions();
    }

    pub fn suggestions_next(&mut self) {
        self.core.suggestions_next();
    }

    pub fn suggestions_prev(&mut self) {
        self.core.suggestions_prev();
    }

    pub fn apply_suggestion(&mut self) -> Option<String> {
        self.core.apply_suggestion()
    }

    pub fn is_suggestions_active(&self) -> bool {
        self.core.is_suggestions_active()
    }

    pub fn is_suggestions_loading(&self) -> bool {
        self.core.ui_state().is_suggestions_loading()
    }

    pub fn dropdown_suggestions(&self) -> &[crate::SuggestionItem] {
        self.core.suggestions()
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "crossterm")]
    use super::TextAreaEventOutcome;
    use super::TextAreaState;
    use crate::textarea::provider::TextAreaProvider;

    #[test]
    fn paste_splits_lines() {
        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("ab");
        textarea.enter_edit_mode();
        textarea.set_cursor_position(2);

        textarea.paste("c\r\nd\nef");

        assert_eq!(textarea.text(), "abc\nd\nef");
    }

    #[cfg(feature = "crossterm")]
    #[test]
    fn input_reports_handled_and_ignored() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("");

        // A printable character is consumed.
        let out = textarea.input(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert_eq!(out, TextAreaEventOutcome::Handled);
        assert_eq!(textarea.text(), "x");

        // Enter inserts a newline and is handled (never "submitted").
        let out = textarea.input(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(out, TextAreaEventOutcome::Handled);
        assert_eq!(textarea.text(), "x\n");

        // An unrecognized key is ignored so a host can react to it.
        let out = textarea.input(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(out, TextAreaEventOutcome::Ignored);
    }

    #[test]
    fn undo_textarea_newline_and_typing() {
        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("");
        textarea.enter_edit_mode();
        let _ = textarea.insert_text("ab"); // Insert run
        textarea.insert_newline(); // structural -> its own step
        let _ = textarea.insert_text("cd"); // new Insert run
        assert_eq!(textarea.text(), "ab\ncd");

        assert!(textarea.undo()); // undo "cd"
        assert_eq!(textarea.text(), "ab\n");
        assert!(textarea.undo()); // undo the newline
        assert_eq!(textarea.text(), "ab");
        assert!(textarea.undo()); // undo "ab"
        assert_eq!(textarea.text(), "");
        assert!(!textarea.undo());

        assert!(textarea.redo()); // redo "ab"
        assert_eq!(textarea.text(), "ab");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_open_line_below_inserts_textarea_line() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\n\ntwo");
        assert_eq!(textarea.current_field(), 1);
        assert_eq!(textarea.cursor_position(), 0);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_open_line_above_inserts_textarea_line() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        let _ = textarea.move_down();

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('O'), KeyModifiers::SHIFT));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\n\ntwo");
        assert_eq!(textarea.current_field(), 1);
        assert_eq!(textarea.cursor_position(), 0);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vscode_move_and_duplicate_line_ops() {
        use crate::keybindings::CanvasKeyBindings;

        let mut ta = TextAreaState::<TextAreaProvider>::from_text("a\nb\nc");
        ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
        let _ = ta.move_down(); // on "b"
        assert_eq!(ta.current_field(), 1);

        ta.move_line_up(1);
        assert_eq!(ta.text(), "b\na\nc");
        assert_eq!(ta.current_field(), 0);

        ta.move_line_down(1);
        assert_eq!(ta.text(), "a\nb\nc");
        assert_eq!(ta.current_field(), 1);

        ta.duplicate_line_down(1);
        assert_eq!(ta.text(), "a\nb\nb\nc");
        assert_eq!(ta.current_field(), 2);

        ta.duplicate_line_up(1);
        assert_eq!(ta.text(), "a\nb\nb\nb\nc");
        assert_eq!(ta.current_field(), 2);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vscode_copy_and_cut_current_line() {
        use crate::editor::behavior::YankRegister;
        use crate::keybindings::CanvasKeyBindings;

        let mut ta = TextAreaState::<TextAreaProvider>::from_text("first\nsecond\nthird");
        ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
        let _ = ta.move_down(); // on "second"

        ta.copy_current_line();
        assert_eq!(
            ta.core.behavior_state.yank().register(),
            Some(&YankRegister::Lines(vec!["second".to_string()]))
        );

        ta.cut_current_line();
        assert_eq!(ta.text(), "first\nthird");
        assert_eq!(
            ta.core.behavior_state.yank().register(),
            Some(&YankRegister::Lines(vec!["second".to_string()]))
        );
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vscode_shift_select_then_type_replaces() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut ta = TextAreaState::<TextAreaProvider>::from_text("hello");
        ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
        ta.enter_edit_mode();
        ta.set_cursor_position(0);

        for _ in 0..3 {
            let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }
        assert!(matches!(
            ta.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));
        assert_eq!(ta.cursor_position(), 3);

        // Typing over the "hel" selection replaces it.
        let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE));
        assert_eq!(ta.text(), "Xlo");
        assert!(matches!(ta.selection_state(), SelectionState::None));
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vscode_copy_selection_and_collapse() {
        use crate::canvas::state::SelectionState;
        use crate::editor::behavior::YankRegister;
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut ta = TextAreaState::<TextAreaProvider>::from_text("hello");
        ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
        ta.enter_edit_mode();
        ta.set_cursor_position(0);
        for _ in 0..3 {
            let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }

        // Ctrl+C copies the selection (exclusive range "hel").
        let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert_eq!(
            ta.core.behavior_state.yank().register(),
            Some(&YankRegister::Text(vec!["hel".to_string()]))
        );
        assert_eq!(ta.text(), "hello");

        // A plain arrow collapses the selection without editing.
        let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert!(matches!(ta.selection_state(), SelectionState::None));
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vscode_backspace_deletes_selection() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut ta = TextAreaState::<TextAreaProvider>::from_text("hello");
        ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
        ta.enter_edit_mode();
        ta.set_cursor_position(0);
        for _ in 0..3 {
            let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }

        let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(ta.text(), "lo");
        assert!(matches!(ta.selection_state(), SelectionState::None));
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vscode_alt_up_moves_line_through_keymap() {
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut ta = TextAreaState::<TextAreaProvider>::from_text("a\nb\nc");
        ta.set_keybindings(CanvasKeyBindings::vscode_defaults());
        ta.enter_edit_mode(); // modeless: the [ins] bindings are the active ones
        let _ = ta.move_down(); // on "b"

        let _ = ta.handle_key_event(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
        assert_eq!(ta.text(), "b\na\nc");
        assert_eq!(ta.current_field(), 0);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_edit_enter_inserts_newline() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        textarea.enter_edit_mode();
        textarea.set_cursor_position(3);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\n");
        assert_eq!(textarea.current_field(), 1);
        assert_eq!(textarea.cursor_position(), 0);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_edit_backspace_and_delete_join_textarea_lines() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        textarea.enter_edit_mode();
        let _ = textarea.move_down();

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "onetwo");
        assert_eq!(textarea.current_field(), 0);
        assert_eq!(textarea.cursor_position(), 3);

        textarea.set_text("one\ntwo");
        textarea.enter_edit_mode();
        textarea.set_cursor_position(3);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "onetwo");
        assert_eq!(textarea.current_field(), 0);
        assert_eq!(textarea.cursor_position(), 3);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_normal_x_and_x_delete_without_entering_edit_mode() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        let _ = textarea.move_right();

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ac");
        assert_eq!(textarea.cursor_position(), 1);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::SHIFT));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "c");
        assert_eq!(textarea.cursor_position(), 0);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_edit_tab_inserts_spaces_in_textarea() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("ab");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        textarea.enter_edit_mode();
        textarea.set_cursor_position(1);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "a    b");
        assert_eq!(textarea.cursor_position(), 5);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_keybinding_path_ignores_key_releases() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        textarea.enter_edit_mode();

        let out = textarea.handle_key_event(KeyEvent {
            code: KeyCode::Char('x'),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: crossterm::event::KeyEventState::NONE,
        });

        assert!(matches!(out, KeyEventOutcome::NotMatched));
        assert_eq!(textarea.text(), "");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_line_end_preserves_preferred_column_across_vertical_moves() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abcde\nxy\nabcdef");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('$'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 0);
        assert_eq!(textarea.cursor_position(), 4);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 1);
        assert_eq!(textarea.cursor_position(), 1);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 2);
        assert_eq!(textarea.cursor_position(), 4);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_capital_i_and_a_enter_insert_at_line_edges() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abcd");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        textarea.set_cursor_position(2);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('I'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 0);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);

        let _ = textarea.exit_edit_mode();
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 4);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_d_and_c_change_to_line_end() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abcdef");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        textarea.set_cursor_position(2);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ab");
        assert_eq!(textarea.cursor_position(), 1);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);

        textarea.set_text("abcdef");
        textarea.set_cursor_position(2);
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('C'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ab");
        assert_eq!(textarea.cursor_position(), 2);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_dd_and_cc_delete_or_change_current_line() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        let _ = textarea.move_down();

        // `d` now arms the operator (consumed), and the second `d` completes it.
        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
            KeyEventOutcome::Consumed(None)
        ));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\nthree");
        assert_eq!(textarea.current_field(), 1);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);

        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE)),
            KeyEventOutcome::Consumed(None)
        ));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\n");
        assert_eq!(textarea.current_field(), 1);
        assert_eq!(textarea.cursor_position(), 0);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_j_joins_line_below() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('J'), KeyModifiers::NONE));

        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "onetwo");
        assert_eq!(textarea.current_field(), 0);
        assert_eq!(textarea.cursor_position(), 3);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_counts_repeat_motion_and_delete_actions() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abcde\none\ntwo\nthree");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE)),
            KeyEventOutcome::Pending
        ));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 3);

        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
            KeyEventOutcome::Pending
        ));
        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
            KeyEventOutcome::Consumed(None)
        ));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "two\nthree");
        assert_eq!(textarea.current_field(), 0);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_ctrl_u_and_ctrl_d_move_half_page() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea =
            TextAreaState::<TextAreaProvider>::from_text("0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        textarea.viewport_height = 6;

        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 3);

        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 0);

        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
            KeyEventOutcome::Pending
        ));
        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 6);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_yank_line_and_paste_after_or_before() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());
        let _ = textarea.move_down();

        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE)),
            KeyEventOutcome::Consumed(None)
        ));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\ntwo\ntwo\nthree");
        assert_eq!(textarea.current_field(), 2);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\ntwo\ntwo\ntwo\nthree");
        assert_eq!(textarea.current_field(), 2);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_visual_y_yanks_selection_and_exits_highlight_mode() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('V'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
        assert_eq!(textarea.text(), "one\ntwo\nthree");

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\ntwo\none\ntwo\nthree");
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_visual_d_and_c_act_on_selection() {
        use crate::canvas::modes::AppMode;
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let n = KeyModifiers::NONE;
        let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
        };

        // Visual `d` deletes the (inclusive) selection and returns to normal.
        let mut t = TextAreaState::<TextAreaProvider>::from_text("hello");
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        press(&mut t, 'v'); // anchor at 0
        press(&mut t, 'l'); // head -> 1
        press(&mut t, 'l'); // head -> 2  (covers "hel")
        press(&mut t, 'd');
        assert_eq!(t.text(), "lo");
        assert_eq!(t.mode(), AppMode::Nor);

        // Visual `c` deletes the selection and drops into insert mode.
        let mut t = TextAreaState::<TextAreaProvider>::from_text("hello");
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        press(&mut t, 'v');
        press(&mut t, 'l');
        press(&mut t, 'l');
        press(&mut t, 'c');
        assert_eq!(t.text(), "lo");
        assert_eq!(t.mode(), AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_find_char_with_repeat_and_reverse() {
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let n = KeyModifiers::NONE;
        let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
        };

        let mut t = TextAreaState::<TextAreaProvider>::from_text("hello world");
        t.set_keybindings(CanvasKeyBindings::vim_defaults());

        press(&mut t, 'f');
        press(&mut t, 'o'); // first 'o' at index 4
        assert_eq!(t.cursor_position(), 4);

        press(&mut t, ';'); // repeat -> 'o' at index 7
        assert_eq!(t.cursor_position(), 7);

        press(&mut t, ','); // reverse -> back to index 4
        assert_eq!(t.cursor_position(), 4);

        // `t` (till) stops one short of the target.
        let mut t = TextAreaState::<TextAreaProvider>::from_text("hello");
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        press(&mut t, 't');
        press(&mut t, 'l'); // first 'l' at index 2 -> till lands on index 1
        assert_eq!(t.cursor_position(), 1);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_replace_char_and_toggle_case() {
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let n = KeyModifiers::NONE;
        let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
        };

        // `r` replaces the single character under the cursor.
        let mut t = TextAreaState::<TextAreaProvider>::from_text("hello");
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        press(&mut t, 'r');
        press(&mut t, 'x');
        assert_eq!(t.text(), "xello");
        assert_eq!(t.cursor_position(), 0);

        // `~` toggles case and advances the cursor.
        let mut t = TextAreaState::<TextAreaProvider>::from_text("abc");
        t.set_keybindings(CanvasKeyBindings::vim_defaults());
        press(&mut t, '~');
        assert_eq!(t.text(), "Abc");
        assert_eq!(t.cursor_position(), 1);
    }

    /// Data-driven sweep checking that whole key sequences produce the same
    /// buffer a real Vim would. `\x1b` in a sequence stands for Esc; everything
    /// else is fed as a literal `Char`. The starting cursor is moved with
    /// leading motions inside each sequence.
    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_operator_behaviour_matches_vim() {
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let cases: &[(&str, &str, &str)] = &[
            // --- charwise delete, inclusive vs exclusive ---
            ("hello world", "dw", "world"), // exclusive to next word
            ("hello", "dw", ""),            // dw on the last word -> EOL
            ("hello", "dW", ""),            // dW on the last word -> EOL
            ("foo bar", "wdw", "foo "),     // dw on last word keeps the space
            ("foo.bar", "dw", ".bar"),      // w stops at punctuation
            ("ab\ncd", "dw", "\ncd"),       // exclusive end-of-line rule
            ("hello world", "lldw", "heworld"), // dw from mid-word
            ("hello world", "de", " world"), // inclusive to word end
            ("hello", "llde", "he"),        // de from mid-word
            ("hello world", "d$", ""),      // to end of line
            ("hello world", "llld0", "lo world"), // d0 deletes before cursor
            ("hello", "dl", "ello"),        // dl == one char right
            ("hello", "lldh", "hllo"),      // dh deletes the char to the left
            ("hello", "dh", "hello"),       // dh at col 0 is a no-op
            // --- backward word ---
            ("hello world", "$db", "hello d"), // db from last col
            // --- counts ---
            ("a b c d", "2dw", "c d"), // 2dw
            ("a b c d", "d2w", "c d"), // d2w (count on motion)
            ("a b", "d3w", ""),        // count past last word -> EOL
            // --- delete yanks, then paste ---
            ("one\ntwo", "ddp", "two\none"), // dd yanks the line
            ("foo bar baz", "dwP", "foo bar baz"), // dw yanks "foo ", P puts it back
            ("abc", "cc\x1bp", "\nabc"),     // cc yanks before changing
            ("one\ntwo\nthree", "cj\x1bp", "\none\ntwo\nthree"),
            // --- linewise ---
            ("one\ntwo\nthree", "dd", "two\nthree"),
            ("only", "dd", ""),                 // dd on the sole line
            ("one\ntwo\nthree", "dj", "three"), // dj deletes 2 lines
            ("one\ntwo", "jdj", "one\ntwo"),    // dj on last line: no-op
            ("one\ntwo", "dk", "one\ntwo"),     // dk on first line: no-op
            ("one\ntwo", "jdk", ""),            // dk from last line deletes both
            ("a\nb\nc\nd", "jdG", "a"),         // dG to end of buffer
            ("a\nb\nc", "jjdgg", ""),           // dgg to start of buffer
            // --- find-motion operators ---
            ("hello world", "dfo", " world"),      // df<o> inclusive
            ("hello world", "dto", "o world"),     // dt<o> stops short
            ("hello world", "dfz", "hello world"), // find miss: no-op
            ("hello world", "fod;", "hellrld"),    // repeat last find as a motion
            ("hello world", "fo;d,", "hellorld"),  // reverse-repeat as a motion
            // --- cancellation ---
            ("hello", "d\x1b", "hello"), // Esc cancels operator
            ("hello", "dx", "hello"),    // d + non-motion cancels
            // --- non-operator deletes still work ---
            ("hello", "x", "ello"),
            ("hello", "llX", "hllo"),
        ];

        for (start, keys, expected) in cases {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(*start);
            t.set_keybindings(CanvasKeyBindings::vim_defaults());
            for ch in keys.chars() {
                let code = if ch == '\x1b' {
                    KeyCode::Esc
                } else {
                    KeyCode::Char(ch)
                };
                let _ = t.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE));
            }
            assert_eq!(
                t.text(),
                *expected,
                "start={start:?} keys={keys:?} -> got {:?}, want {expected:?}",
                t.text()
            );
        }
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_operator_charwise_motions() {
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let n = KeyModifiers::NONE;
        let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
        };
        let vim = |s: &str| {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(s);
            t.set_keybindings(CanvasKeyBindings::vim_defaults());
            t
        };

        // `dw` is exclusive: deletes up to the start of the next word.
        let mut t = vim("hello world");
        press(&mut t, 'd');
        press(&mut t, 'w');
        assert_eq!(t.text(), "world");
        assert_eq!(t.cursor_position(), 0);

        // `de` is inclusive: deletes through the end of the word.
        let mut t = vim("hello world");
        press(&mut t, 'd');
        press(&mut t, 'e');
        assert_eq!(t.text(), " world");

        // `d$` deletes to the end of the line.
        let mut t = vim("hello world");
        press(&mut t, 'd');
        press(&mut t, '$');
        assert_eq!(t.text(), "");

        // `2dw` deletes two words.
        let mut t = vim("a b c d");
        press(&mut t, '2');
        press(&mut t, 'd');
        press(&mut t, 'w');
        assert_eq!(t.text(), "c d");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_operator_linewise_and_change() {
        use crate::canvas::modes::AppMode;
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let n = KeyModifiers::NONE;
        let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
        };
        let vim = |s: &str| {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(s);
            t.set_keybindings(CanvasKeyBindings::vim_defaults());
            t
        };

        // `dd` deletes the current line.
        let mut t = vim("one\ntwo\nthree");
        press(&mut t, 'd');
        press(&mut t, 'd');
        assert_eq!(t.text(), "two\nthree");

        // `dj` is linewise: deletes the current and next line.
        let mut t = vim("one\ntwo\nthree");
        press(&mut t, 'd');
        press(&mut t, 'j');
        assert_eq!(t.text(), "three");

        // `cw` behaves like `ce` and drops into insert mode.
        let mut t = vim("hello world");
        press(&mut t, 'c');
        press(&mut t, 'w');
        assert_eq!(t.text(), " world");
        assert_eq!(t.mode(), AppMode::Ins);

        // `cc` clears the line content and enters insert mode.
        let mut t = vim("abc");
        press(&mut t, 'c');
        press(&mut t, 'c');
        assert_eq!(t.text(), "");
        assert_eq!(t.mode(), AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_operator_yank_and_find() {
        use crate::keybindings::CanvasKeyBindings;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let n = KeyModifiers::NONE;
        let press = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), n));
        };
        let vim = |s: &str| {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(s);
            t.set_keybindings(CanvasKeyBindings::vim_defaults());
            t
        };

        // `yw` yanks without modifying; `P` pastes it before the cursor.
        let mut t = vim("hello world");
        press(&mut t, 'y');
        press(&mut t, 'w');
        assert_eq!(t.text(), "hello world");
        assert_eq!(t.cursor_position(), 0);
        press(&mut t, 'P');
        assert_eq!(t.text(), "hello hello world");

        // `df<char>` is inclusive of the found character.
        let mut t = vim("hello world");
        press(&mut t, 'd');
        press(&mut t, 'f');
        press(&mut t, 'o');
        assert_eq!(t.text(), " world");

        // `dt<char>` stops one short of the found character.
        let mut t = vim("hello world");
        press(&mut t, 'd');
        press(&mut t, 't');
        press(&mut t, 'o');
        assert_eq!(t.text(), "o world");
    }

    #[cfg(all(
        feature = "keybindings",
        feature = "crossterm",
        feature = "commandline"
    ))]
    #[test]
    fn helix_active_search_match_invalidated_by_edit() {
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let n = KeyModifiers::NONE;
        let mut t = TextAreaState::<TextAreaProvider>::from_text("foo bar foo baz foo");
        t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        t.use_default_commandline();
        let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
        };

        k(&mut t, 'e', n); // select first "foo"
        k(&mut t, '*', n); // search "foo"
        k(&mut t, 'n', n); // active match = second "foo"
        assert!(t.active_search_match().is_some());

        // Deleting the matched word removes its highlight (no stale match
        // landing on the text that shifts into its place) and leaves the other
        // matches highlighted at their new positions.
        k(&mut t, 'd', n);
        assert_eq!(t.text(), "foo bar  baz foo");
        assert!(t.active_search_match().is_none());
        let starts: Vec<usize> = t.search_matches().iter().map(|m| m.start).collect();
        assert_eq!(starts, vec![0, 13]);
    }

    #[cfg(all(
        feature = "keybindings",
        feature = "crossterm",
        feature = "commandline"
    ))]
    #[test]
    fn helix_star_then_n_and_shift_n_navigate() {
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let n = KeyModifiers::NONE;
        let mut t = TextAreaState::<TextAreaProvider>::from_text("foo bar foo baz foo");
        t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        t.use_default_commandline();
        let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
        };

        // Select the first "foo" (chars 0..2) and search for it.
        k(&mut t, 'e', n);
        k(&mut t, '*', n);
        assert_eq!(t.search_query(), Some("foo"));

        // `n` advances to the second match (chars 8..10).
        k(&mut t, 'n', n);
        assert_eq!(t.cursor_position(), 10);

        // `N` goes back to the first match — previously this stayed put because
        // navigation was cursor-relative instead of match-relative.
        k(&mut t, 'N', KeyModifiers::SHIFT);
        assert_eq!(t.cursor_position(), 2);

        // `N` again wraps around to the last match (chars 16..18).
        k(&mut t, 'N', KeyModifiers::SHIFT);
        assert_eq!(t.cursor_position(), 18);

        // The search (and its highlight) persists for navigation...
        assert_eq!(t.search_matches().len(), 3);
        // ...until Esc clears it.
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Esc, n));
        assert_eq!(t.search_query(), None);
        assert!(t.search_matches().is_empty());
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_wave4_surround_and_insert_deletes() {
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mk = |text: &str| {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
            t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            t
        };
        let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
        };
        let n = KeyModifiers::NONE;
        let ctrl = KeyModifiers::CONTROL;
        let alt = KeyModifiers::ALT;

        // `ms(` wraps the selection in a pair.
        let mut t = mk("abc");
        k(&mut t, '%', n);
        k(&mut t, 'm', n);
        k(&mut t, 's', n);
        k(&mut t, '(', n);
        assert_eq!(t.text(), "(abc)");

        // `md(` removes the surrounding pair.
        let mut t = mk("(abc)");
        t.set_cursor_position(2);
        k(&mut t, 'm', n);
        k(&mut t, 'd', n);
        k(&mut t, '(', n);
        assert_eq!(t.text(), "abc");

        // `mr({` replaces the surrounding pair (two pending chars).
        let mut t = mk("(abc)");
        t.set_cursor_position(2);
        k(&mut t, 'm', n);
        k(&mut t, 'r', n);
        k(&mut t, '(', n);
        k(&mut t, '{', n);
        assert_eq!(t.text(), "{abc}");

        // Insert-mode deletes.
        let mut t = mk("foo bar");
        k(&mut t, 'A', n); // insert at end of line
        k(&mut t, 'w', ctrl);
        assert_eq!(t.text(), "foo ");

        let mut t = mk("foo bar");
        k(&mut t, 'A', n);
        k(&mut t, 'u', ctrl);
        assert_eq!(t.text(), "");

        let mut t = mk("foo bar");
        k(&mut t, 'i', n); // insert at start of line
        k(&mut t, 'd', alt);
        assert_eq!(t.text(), "bar");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_wave3_find_till_replace() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mk = |text: &str| {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
            t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            t
        };
        let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
        };
        let n = KeyModifiers::NONE;
        let alt = KeyModifiers::ALT;

        // `f<char>` selects up to and including the next match.
        let mut t = mk("one two three");
        k(&mut t, 'f', n);
        k(&mut t, 'o', n);
        assert_eq!(t.cursor_position(), 6);
        assert!(matches!(
            t.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));

        // `t<char>` stops one short of the match.
        let mut t = mk("one two three");
        k(&mut t, 't', n);
        k(&mut t, 'o', n);
        assert_eq!(t.cursor_position(), 5);

        // `F<char>` searches backward.
        let mut t = mk("one two three");
        t.set_cursor_position(6);
        k(&mut t, 'F', n);
        k(&mut t, 'o', n);
        assert_eq!(t.cursor_position(), 0);

        // `Alt-.` repeats the last find.
        let mut t = mk("oxoxox");
        k(&mut t, 'f', n);
        k(&mut t, 'x', n);
        assert_eq!(t.cursor_position(), 1);
        k(&mut t, '.', alt);
        assert_eq!(t.cursor_position(), 3);

        // `r<char>` replaces every selected char; single-char and word.
        let mut t = mk("abcd");
        k(&mut t, 'w', n);
        k(&mut t, 'r', n);
        k(&mut t, 'x', n);
        assert_eq!(t.text(), "xxxx");

        let mut t = mk("abcd");
        k(&mut t, 'r', n);
        k(&mut t, 'Z', n);
        assert_eq!(t.text(), "Zbcd");

        // Esc cancels a pending command without editing.
        let mut t = mk("abcd");
        k(&mut t, 'r', n);
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Esc, n));
        assert_eq!(t.text(), "abcd");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_wave2_indent_and_number_ops() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mk = |text: &str| {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
            t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            t
        };
        let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
        };
        let n = KeyModifiers::NONE;
        let ctrl = KeyModifiers::CONTROL;

        // `>` indents every selected line; `<` unindents back.
        let mut t = mk("ab\ncd");
        k(&mut t, '%', n);
        k(&mut t, '>', n);
        assert_eq!(t.text(), "    ab\n    cd");
        k(&mut t, '<', n);
        assert_eq!(t.text(), "ab\ncd");

        // `Ctrl-a` increments the number, selecting it.
        let mut t = mk("x 5 y");
        k(&mut t, 'a', ctrl);
        assert_eq!(t.text(), "x 6 y");
        assert_eq!(t.cursor_position(), 2);
        assert!(matches!(
            t.selection_state(),
            SelectionState::Characterwise { anchor: (0, 2) }
        ));

        // `Ctrl-x` decrements; negative numbers are handled.
        let mut t = mk("x 5 y");
        k(&mut t, 'x', ctrl);
        assert_eq!(t.text(), "x 4 y");

        let mut t = mk("v -3 w");
        k(&mut t, 'a', ctrl);
        assert_eq!(t.text(), "v -2 w");
    }

    #[cfg(all(
        feature = "keybindings",
        feature = "crossterm",
        feature = "commandline"
    ))]
    #[test]
    fn helix_wave1_movement_and_selection_ops() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mk = |text: &str| {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
            t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            t
        };
        let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
        };
        let n = KeyModifiers::NONE;
        let alt = KeyModifiers::ALT;

        // `mm` jumps between matching brackets.
        let mut t = mk("a(bc)d");
        t.set_cursor_position(1);
        k(&mut t, 'm', n);
        k(&mut t, 'm', n);
        assert_eq!(t.cursor_position(), 4);
        k(&mut t, 'm', n);
        k(&mut t, 'm', n);
        assert_eq!(t.cursor_position(), 1);

        // `*` sets the search pattern from the selection.
        let mut t = mk("bc x bc");
        k(&mut t, 'w', n);
        k(&mut t, '*', n);
        assert_eq!(t.search_query(), Some("bc "));

        // `Alt-:` makes a backward selection face forward.
        let mut t = mk("one two");
        t.set_cursor_position(4);
        k(&mut t, 'b', n);
        assert_eq!(t.cursor_position(), 0);
        k(&mut t, ':', alt);
        assert_eq!(t.cursor_position(), 3);
        assert!(matches!(
            t.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));

        // `J` joins the next line with a single space.
        let mut t = mk("ab\ncd");
        k(&mut t, 'J', n);
        assert_eq!(t.text(), "ab cd");

        // `G` jumps to the last line.
        let mut t = mk("l0\nl1\nl2");
        k(&mut t, 'G', n);
        assert_eq!(t.current_field(), 2);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_selection_and_case_ops() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mk = |text: &str| {
            let mut t = TextAreaState::<TextAreaProvider>::from_text(text);
            t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
            t
        };
        let k = |t: &mut TextAreaState<TextAreaProvider>, c: char, m: KeyModifiers| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), m));
        };
        let n = KeyModifiers::NONE;
        let alt = KeyModifiers::ALT;

        // `%` selects the whole document.
        let mut t = mk("ab\ncd");
        k(&mut t, '%', n);
        assert_eq!((t.current_field(), t.cursor_position()), (1, 1));
        assert!(matches!(
            t.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));

        // Case operations transform the selection in place.
        let mut t = mk("Hello");
        k(&mut t, '%', n);
        k(&mut t, '~', n);
        assert_eq!(t.text(), "hELLO");

        let mut t = mk("Hello");
        k(&mut t, '%', n);
        k(&mut t, '`', n);
        assert_eq!(t.text(), "hello");

        let mut t = mk("Hello");
        k(&mut t, '%', n);
        k(&mut t, '`', alt);
        assert_eq!(t.text(), "HELLO");

        // `_` trims leading/trailing whitespace from the selection.
        let mut t = mk("  hi");
        k(&mut t, '%', n);
        k(&mut t, '_', n);
        assert_eq!(t.cursor_position(), 3);
        assert!(matches!(
            t.selection_state(),
            SelectionState::Characterwise { anchor: (0, 2) }
        ));

        // `gs` jumps to the first non-whitespace char of the line.
        let mut t = mk("   abc");
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char('g'), n));
        let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char('s'), n));
        assert_eq!(t.cursor_position(), 3);

        // `Alt-;` flips anchor and head without changing the covered range.
        let mut t = mk("one two three");
        k(&mut t, 'w', n); // selects "one ", anchor (0,0), head 3
        k(&mut t, ';', alt);
        assert_eq!(t.cursor_position(), 0);
        assert!(matches!(
            t.selection_state(),
            SelectionState::Characterwise { anchor: (0, 3) }
        ));
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_w_crosses_line_boundary_cleanly() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let key = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        };

        let mut t = TextAreaState::<TextAreaProvider>::from_text("ab cd\nef gh");
        t.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        // Within line 0: "ab " then "cd".
        key(&mut t, 'w');
        assert_eq!((t.current_field(), t.cursor_position()), (0, 2));
        key(&mut t, 'w');
        assert_eq!((t.current_field(), t.cursor_position()), (0, 4));

        // `w` at the end of line 0 crosses into line 1 and selects its first
        // word "ef " entirely on line 1 — no span back into line 0, and the
        // anchor is not the previous word's last char.
        key(&mut t, 'w');
        assert_eq!((t.current_field(), t.cursor_position()), (1, 2));
        assert!(matches!(
            t.selection_state(),
            SelectionState::Characterwise { anchor: (1, 0) }
        ));

        // Deleting that word removes exactly "ef " from line 1.
        key(&mut t, 'd');
        assert_eq!(t.text(), "ab cd\ngh");
        assert_eq!(t.current_field(), 1);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn vim_counted_yank_and_paste_repeat_lines() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree\nfour");
        textarea.set_keybindings(CanvasKeyBindings::vim_defaults());

        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
            KeyEventOutcome::Pending
        ));
        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE)),
            KeyEventOutcome::Consumed(None)
        ));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));

        assert!(matches!(
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
            KeyEventOutcome::Pending
        ));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "one\none\ntwo\none\ntwo\ntwo\nthree\nfour");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_d_deletes_primary_selection_without_pending_operator() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        let _ = textarea.move_right();

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ac");
        assert_eq!(textarea.cursor_position(), 1);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_delete_in_highlight_mode_returns_to_normal() {
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_v_up_delete_collapses_selection() {
        use crate::canvas::modes::AppMode;
        use crate::canvas::state::SelectionState;
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        // Move onto the middle line, enter select, extend UP, delete.
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

        assert_eq!(textarea.mode(), AppMode::Nor);
        // After the delete the selection must be collapsed to the cursor, not a
        // stale multi-character range left over from the upward extend.
        match textarea.selection_state() {
            SelectionState::None => {}
            SelectionState::Characterwise { anchor } => {
                assert_eq!(
                    *anchor,
                    (textarea.current_field(), textarea.cursor_position()),
                    "selection anchor should sit on the cursor"
                );
            }
            other => panic!("expected collapsed selection, got {other:?}"),
        }
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_esc_does_not_collapse_selection_in_normal_mode() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        // `x` leaves a linewise selection but stays in Normal mode.
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Linewise { .. }
        ));

        // Esc must NOT collapse the selection — in Helix it persists in normal
        // mode and is collapsed explicitly with `;`.
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Linewise { .. }
        ));
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_append_on_last_character_inserts_after_it() {
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        // Put the primary selection on the last character.
        textarea.move_line_end();

        // `a` should enter insert mode positioned *after* the last char.
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
        assert_eq!(textarea.cursor_position(), 3);

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE));
        assert_eq!(textarea.text(), "abcX");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_y_and_p_yank_and_paste_selection() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        let _ = textarea.move_right();

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "onne\ntwo");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_defaults_set_keybindings_installs_helix_paradigm() {
        use crate::keybindings::{CanvasKeyBindings, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.set_keybindings(CanvasKeyBindings::helix_defaults());

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ac");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_linewise_yank_pastes_as_lines() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));

        assert_eq!(textarea.text(), "one\ntwo\none\nthree");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_goto_mode_motions_use_helix_keys() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Pending));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 2);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Pending));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 0);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Pending));
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 2);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_word_motions_replace_primary_selection() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two three");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 3);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 6);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 3) }
        ));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 7);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 6) }
        ));

        textarea.set_cursor_position(8);
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        // `b` from the start of "three" selects "two " backwards, landing the
        // block cursor on the 't' of "two" (char 4) with the inclusive anchor
        // on the trailing space (char 7).
        assert_eq!(textarea.cursor_position(), 4);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 7) }
        ));

        // Repeated forward word motions must keep advancing (the previous patch
        // got stuck on the trailing space after the first `w`).
        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two three four");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        let expected = [(3usize, 0usize), (7, 4), (13, 8), (17, 14)];
        for (cursor, anchor) in expected {
            let out =
                textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
            assert!(matches!(out, KeyEventOutcome::Consumed(None)));
            assert_eq!(textarea.cursor_position(), cursor);
            assert!(matches!(
                textarea.selection_state(),
                SelectionState::Characterwise { anchor: (0, a) } if *a == anchor
            ));
        }
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_select_mode_word_motions_extend_with_pinned_anchor() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two three four");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        // Enter select/extend mode; the anchor pins at the cursor.
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);

        // The heads must match normal-mode word motions (3, 7, 12) exactly,
        // while the anchor stays pinned at (0, 0) and the mode stays Sel.
        for (k, head) in [('w', 3usize), ('w', 7), ('e', 12)] {
            let out =
                textarea.handle_key_event(KeyEvent::new(KeyCode::Char(k), KeyModifiers::NONE));
            assert!(matches!(out, KeyEventOutcome::Consumed(None)));
            assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);
            assert_eq!(textarea.cursor_position(), head);
            assert!(matches!(
                textarea.selection_state(),
                SelectionState::Characterwise { anchor: (0, 0) }
            ));
        }

        // Extending backward moves only the head; the anchor is still pinned.
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.cursor_position(), 8);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));
    }

    #[cfg(all(
        feature = "keybindings",
        feature = "crossterm",
        feature = "commandline"
    ))]
    #[test]
    fn helix_search_selects_match_and_n_advances() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::BuiltinCanvasKeybindingPreset;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc foo xyz foo end");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        textarea.use_default_commandline();

        let key = |t: &mut TextAreaState<TextAreaProvider>, c: char| {
            let _ = t.handle_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        };

        // `/foo` then Enter: the first match after the cursor becomes the
        // primary selection (anchor on 'f', head on the last 'o').
        key(&mut textarea, '/');
        for c in "foo".chars() {
            key(&mut textarea, c);
        }
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(textarea.cursor_position(), 6);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 4) }
        ));

        // `n` advances to the next match and selects it.
        key(&mut textarea, 'n');
        assert_eq!(textarea.cursor_position(), 14);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 12) }
        ));

        // `n` again wraps back to the first match.
        key(&mut textarea, 'n');
        assert_eq!(textarea.cursor_position(), 6);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 4) }
        ));
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_c_enters_insert_after_deleting_selection() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        let _ = textarea.move_right();

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ac");
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_U_redoes_change() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);
        let _ = textarea.move_right();

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert_eq!(textarea.text(), "ac");
        assert!(textarea.undo());
        assert_eq!(textarea.text(), "abc");

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('U'), KeyModifiers::SHIFT));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ac");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_x_extends_line_selection() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo\nthree\nfour");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Linewise { anchor_field: 0 }
        ));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 1);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Linewise { anchor_field: 0 }
        ));

        // Third and fourth presses must keep growing downward (anchor stays on
        // line 0) instead of collapsing onto the current line.
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 2);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Linewise { anchor_field: 0 }
        ));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.current_field(), 3);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Linewise { anchor_field: 0 }
        ));

        // `;` collapses the line selection back to a single-char cursor.
        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(';'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (3, _) }
        ));
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn helix_visual_mode_y_yanks_and_returns_to_normal() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one\ntwo");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Helix);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "onone\ntwo");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn emacs_ctrl_space_sets_mark_and_esc_deactivates() {
        use crate::canvas::state::SelectionState;
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);

        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);
        assert!(matches!(
            textarea.selection_state(),
            SelectionState::Characterwise { anchor: (0, 0) }
        ));

        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
        assert!(matches!(textarea.selection_state(), SelectionState::None));
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn emacs_ctrl_w_kills_region() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);
        let _ = textarea.move_right();

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));

        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ac");
        assert_eq!(textarea.cursor_position(), 1);
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Nor);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn emacs_alt_w_copies_region_without_deleting() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);
        let _ = textarea.move_right();

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));

        let out = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::ALT));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "abc");
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Sel);
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn emacs_ctrl_y_yanks_killed_text_in_insert_mode() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("abc");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);
        let _ = textarea.move_right();

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(textarea.text(), "ac");

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
        assert_eq!(textarea.mode(), crate::canvas::modes::AppMode::Ins);

        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "abc");
    }

    #[cfg(all(feature = "keybindings", feature = "crossterm"))]
    #[test]
    fn emacs_ctrl_y_preserves_newlines_in_insert_mode() {
        use crate::keybindings::{BuiltinCanvasKeybindingPreset, KeyEventOutcome};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("ab\ncd");
        textarea.use_keybinding_preset(BuiltinCanvasKeybindingPreset::Emacs);

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "d");

        let _ = textarea.handle_key_event(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
        let out =
            textarea.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
        assert!(matches!(out, KeyEventOutcome::Consumed(None)));
        assert_eq!(textarea.text(), "ab\ncd");
    }

    #[test]
    fn textarea_search_collects_matches_by_line_and_char_offsets() {
        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("alpha beta\nbeta alpha");
        textarea.set_search_query("alpha");

        assert_eq!(
            textarea.search_matches(),
            vec![
                super::TextAreaSearchMatch {
                    line: 0,
                    start: 0,
                    end: 5,
                },
                super::TextAreaSearchMatch {
                    line: 1,
                    start: 5,
                    end: 10,
                },
            ]
        );
    }

    #[test]
    fn textarea_find_next_and_previous_wrap() {
        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two\nthree two\none");
        textarea.set_search_query("two");

        assert!(textarea.find_next());
        assert_eq!(textarea.current_field(), 0);
        assert_eq!(textarea.cursor_position(), 4);

        assert!(textarea.find_next());
        assert_eq!(textarea.current_field(), 1);
        assert_eq!(textarea.cursor_position(), 6);

        assert!(textarea.find_next());
        assert_eq!(textarea.current_field(), 0);
        assert_eq!(textarea.cursor_position(), 4);

        assert!(textarea.find_previous());
        assert_eq!(textarea.current_field(), 1);
        assert_eq!(textarea.cursor_position(), 6);
    }

    #[test]
    fn textarea_clear_search_removes_query_and_active_match() {
        let mut textarea = TextAreaState::<TextAreaProvider>::from_text("one two");
        textarea.set_search_query("two");
        assert!(textarea.find_next());

        textarea.clear_search();

        assert_eq!(textarea.search_query(), None);
        assert_eq!(textarea.active_search_match(), None);
        assert!(textarea.search_matches().is_empty());
    }
}
