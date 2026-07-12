// src/form/render/diagnostics.rs
//! Inline validation diagnostics shown next to fields.
//! Canvas GUI rendering helpers.

use ratatui::style::Style;

use crate::canvas::theme::CanvasTheme;
use crate::gui_utils::display_width;
use unicode_width::UnicodeWidthChar;




#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenderDiagnosticSeverity {
    Warning,
    Error,
}

impl RenderDiagnosticSeverity {
    /// Sort rank: most severe first, matching how Helix orders diagnostics.
    pub(crate) fn rank(self) -> u8 {
        match self {
            Self::Error => 0,
            Self::Warning => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct RenderDiagnostic {
    pub(crate) severity: RenderDiagnosticSeverity,
    pub(crate) message: String,
}

impl RenderDiagnostic {
    pub(crate) fn style<T: CanvasTheme>(&self, theme: &T) -> Style {
        match self.severity {
            RenderDiagnosticSeverity::Warning => theme.warning(),
            RenderDiagnosticSeverity::Error => theme.error(),
        }
    }
}

/// Fit `text` into `max_width` terminal cells, replacing the overflow with a
/// trailing `…` when it does not fit.
pub(super) fn ellipsize(text: &str, max_width: u16) -> String {
    if display_width(text) <= max_width {
        return text.to_string();
    }
    let budget = max_width.saturating_sub(1);
    let mut out = String::new();
    let mut used: u16 = 0;
    for ch in text.chars() {
        let ch_width = ch.width().unwrap_or(0) as u16;
        if used.saturating_add(ch_width) > budget {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    out.push('…');
    out
}

