// src/textarea/state/wrap.rs
//! Visual-wrap geometry helpers shared by cursor placement and scrolling.
// src/textarea/state.rs


#[cfg(feature = "gui")]
use unicode_width::UnicodeWidthChar;


#[cfg(feature = "gui")]
pub(crate) fn normalize_indent(width: u16, indent: u16) -> u16 {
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
pub(crate) fn indent_prefix_cols(width: u16, indent: u16) -> u16 {
    continuation_prefix_width(width, normalize_indent(width, indent))
}

#[cfg(feature = "gui")]
pub(crate) fn count_wrapped_rows_indented(s: &str, width: u16, indent: u16) -> u16 {
    crate::gui_utils::wrapped_row_count_with_prefix(s, width, indent_prefix_cols(width, indent))
}

#[cfg(feature = "gui")]
pub(crate) fn wrapped_rows_to_cursor_indented(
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
pub(crate) fn char_index_for_visual_col(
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

