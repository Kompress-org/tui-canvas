// src/form/render/text.rs
//! Text clipping and label layout helpers.
//! Canvas GUI rendering helpers.

use ratatui::{
    style::Style,
    text::{Line, Span},
};

use crate::gui_utils::display_width;
use unicode_width::UnicodeWidthChar;

/// Utility: clip a string to fit width, append indicator if overflow.
/// All spans inherit `style` so that inactive plain-text fields remain themed.
pub(super) fn clip_with_indicator_line(
    s: &str,
    width: u16,
    indicator: char,
    style: Style,
) -> Line<'static> {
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

pub(super) fn clip_label_with_ellipsis(s: &str, width: u16) -> String {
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

pub(super) fn form_label_width(fields: &[&str], max_label_width: u16, area_width: u16) -> u16 {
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
