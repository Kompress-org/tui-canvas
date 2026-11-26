// src/textarea/state/api.rs
//! Textarea-specific behavior: construction, text/search, wrapping,
//! scrolling, and cursor placement.
// src/textarea/state.rs
#[cfg(all(feature = "commandline", feature = "keybindings"))]
use crate::commandline::CommandLineSubmit;
use crate::editor::EditorCore;
#[cfg(feature = "gui")]
use crate::gui_utils::{compute_h_scroll_with_padding, effective_right_pad};
#[cfg(all(feature = "commandline", feature = "keybindings"))]
use crate::keybindings::KeyEventOutcome;
use crate::textarea::provider::TextAreaDataProvider;

#[cfg(feature = "gui")]
use ratatui::{layout::Rect, widgets::Block};

#[cfg(feature = "gui")]
use unicode_width::UnicodeWidthChar;

use super::*;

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
        self.core.clear_secondary_cursors();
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
        self.search_matches_in_line(m.line)
            .contains(&m)
            .then_some(m)
    }

    pub fn search_matches_in_line(&self, line_idx: usize) -> Vec<TextAreaSearchMatch> {
        let Some(query) = self.search_query.as_deref() else {
            return Vec::new();
        };
        if query.is_empty() || line_idx >= self.core.data_provider().line_count() {
            return Vec::new();
        }

        let sensitive = query.chars().any(char::is_uppercase);
        let query: Vec<char> = query.chars().collect();
        let line: Vec<char> = self
            .core
            .data_provider()
            .field_value(line_idx)
            .chars()
            .collect();
        let mut next_start = 0;
        let mut matches = Vec::new();
        for (start, window) in line.windows(query.len()).enumerate() {
            if start < next_start {
                continue;
            }
            if window.iter().zip(&query).all(|(&actual, &expected)| {
                actual == expected
                    || (!sensitive && actual.to_lowercase().eq(expected.to_lowercase()))
            }) {
                next_start = start + query.len();
                matches.push(TextAreaSearchMatch {
                    line: line_idx,
                    start,
                    end: next_start,
                });
            }
        }
        matches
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
        #[cfg(feature = "keybindings")]
        if self.mode() == crate::canvas::modes::AppMode::Sel
            && self.core.keybinding_paradigm() == crate::editor::behavior::KeybindingParadigm::Helix
            && matches!(
                self.core.selection_state(),
                crate::canvas::state::SelectionState::None
            )
        {
            self.core.collapse_selection_to_cursor();
        }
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
    pub(crate) fn secondary_eol_rows(&self) -> Vec<usize> {
        let mut rows: Vec<_> = self
            .core
            .selections()
            .secondary()
            .filter_map(|range| {
                let row = range.head.row;
                let len = self.core.data_provider().field_value(row).chars().count();
                (range.head.col == len).then_some(row)
            })
            .collect();
        rows.sort_unstable();
        rows.dedup();
        rows
    }

    #[cfg(feature = "gui")]
    pub(crate) fn wrapped_display_rows(&self, text: &str, width: u16, eol: bool) -> u16 {
        if eol {
            let (row, _) = wrapped_rows_to_cursor_indented(
                text,
                width,
                self.wrap_indent_cols,
                text.chars().count(),
            );
            row.saturating_add(1)
        } else {
            count_wrapped_rows_indented(text, width, self.wrap_indent_cols)
        }
    }

    #[cfg(feature = "gui")]
    fn visual_rows_before_line_and_intra_indented(&self, width: u16, line_idx: usize) -> u16 {
        let provider = self.core.data_provider();
        let mut acc: u16 = 0;
        let eol = self.secondary_eol_rows();

        for i in 0..line_idx {
            let s = provider.field_value(i);
            acc = acc.saturating_add(self.wrapped_display_rows(
                s,
                width,
                eol.binary_search(&i).is_ok(),
            ));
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
        #[cfg(feature = "keybindings")]
        if let Some(prompt) = self.pending_prompt() {
            return crate::gui_utils::prompt_cursor_position(prompt, inner);
        }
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
                let h_scroll =
                    crate::gui_utils::display_scroll_boundary(current_line.chars(), self.h_scroll);

                let mut x_off_visible = x_cols.saturating_sub(h_scroll).saturating_add(left_cols);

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

#[cfg(feature = "keybindings")]
impl<P: TextAreaDataProvider> TextAreaState<P> {
    pub(crate) fn position_view(
        &mut self,
        action: &crate::keybindings::CanvasKeyAction,
        count: usize,
    ) {
        use crate::keybindings::CanvasKeyAction::*;

        #[cfg(feature = "gui")]
        let height = usize::from(self.viewport_height.max(1));
        #[cfg(not(feature = "gui"))]
        let height = 10;
        let total_lines = self.core.data_provider().field_count();
        if total_lines == 0 {
            return;
        }
        let cursor = self.core.cursor_pair();

        #[cfg(feature = "gui")]
        let wrapping =
            matches!(self.overflow_mode, TextOverflowMode::Wrap) && self.viewport_width > 0;
        #[cfg(not(feature = "gui"))]
        let wrapping = false;

        let (visual, total_visual, wrapped_rows) = if wrapping {
            let mut rows = Vec::new();
            for row in 0..total_lines {
                #[cfg(feature = "gui")]
                {
                    let text = self.core.data_provider().field_value(row);
                    let segments =
                        wrap_segment_ranges(text, self.viewport_width, self.wrap_indent_cols);
                    if !segments.is_empty() {
                        rows.extend(segments.into_iter().map(|(start, _)| (row, start)));
                        continue;
                    }
                }
                rows.push((row, 0));
            }
            let visual = rows
                .partition_point(|&position| position <= cursor)
                .saturating_sub(1);
            let len = rows.len();
            (visual, len, Some(rows))
        } else {
            (cursor.0.min(total_lines - 1), total_lines, None)
        };

        let current = usize::from(self.scroll_y);
        let top = match action {
            ViewCenter => visual.saturating_sub(height / 2),
            ViewTop => visual,
            ViewBottom => visual.saturating_sub(height - 1),
            ViewScrollDown => current.saturating_add(count),
            ViewScrollUp => current.saturating_sub(count),
            _ => return,
        }
        .min(total_visual.saturating_sub(height))
        .min(usize::from(u16::MAX));
        self.scroll_y = top as u16;
        let visible = visual.clamp(top, (top + height - 1).min(total_visual - 1));
        if visible != visual {
            let (row, col) = match wrapped_rows {
                Some(rows) => {
                    let (row, start) = rows[visible];
                    let col = if rows.get(visible + 1).is_some_and(|next| next.0 == row)
                        || (visible > 0 && rows[visible - 1].0 == row)
                    {
                        start
                    } else {
                        cursor.1
                    };
                    (row, col)
                }
                None => (visible, cursor.1),
            };
            self.core.move_cursor_to((row, col));
            if self.mode() == crate::canvas::modes::AppMode::Nor
                && self.core.keybinding_paradigm()
                    == crate::editor::behavior::KeybindingParadigm::Helix
            {
                self.core.collapse_selection_to_cursor();
            }
        }
    }
}
