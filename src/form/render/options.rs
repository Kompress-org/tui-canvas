// src/form/render/options.rs
//! Public display options for canvas rendering.
//! Canvas GUI rendering helpers.

#[derive(Debug, Clone, Copy)]
/// How to handle overflow when rendering a field's content.
pub enum OverflowMode {
    /// Show an indicator character at the left/right when text is truncated.
    /// Common default is '$'.
    Indicator(char),
    /// Wrap content into multiple visual lines.
    Wrap,
}

#[derive(Debug, Clone, Copy)]
/// Display options controlling canvas rendering behavior.
///
/// Override visual form widths with struct update syntax:
///
/// ```rust
/// # use tui_canvas::{CanvasDisplayOptions, OverflowMode};
/// let opts = CanvasDisplayOptions {
///     max_label_width: 18,
///     max_input_width: Some(40),
///     ..Default::default()
/// };
/// ```
///
/// Override individual row widths with `row_input_width`:
///
/// ```rust
/// # use tui_canvas::CanvasDisplayOptions;
/// let opts = CanvasDisplayOptions {
///     row_input_width: Some(|row, available| match row {
///         0 => 12.min(available),
///         1 => 40.min(available),
///         _ => available,
///     }),
///     ..Default::default()
/// };
/// ```
pub struct CanvasDisplayOptions<'a> {
    /// Optional inactive label styles, indexed by logical field index.
    pub label_styles: &'a [Option<ratatui::style::Style>],
    /// How to handle horizontal overflow for fields.
    pub overflow: OverflowMode,
    /// Maximum label column width, including the trailing space before the input.
    ///
    /// Change this by setting `CanvasDisplayOptions::max_label_width`.
    /// Labels wider than this are visually truncated with `...`.
    pub max_label_width: u16,
    /// Maximum visual width of the input column.
    ///
    /// Change this by setting `CanvasDisplayOptions::max_input_width`.
    /// `Some(width)` caps the rendered input width; `None` uses all remaining space.
    pub max_input_width: Option<u16>,
    /// Optional per-row input width override.
    ///
    /// Change this by setting `CanvasDisplayOptions::row_input_width`.
    /// The callback receives `(row_index, available_width)` and returns the visual
    /// input width for that row.
    pub row_input_width: Option<fn(usize, u16) -> u16>,
    /// Wrap the active field's text onto extra rows while it overflows the
    /// input width (textarea-style), pushing subsequent rows down. The moment
    /// the cursor moves to another field — in any mode — the field collapses
    /// back to a single clipped row. Inactive fields always stay collapsed.
    #[cfg(feature = "field-wrap")]
    pub wrap_active_field: bool,
    /// Optional per-row opt-out from [`Self::wrap_active_field`].
    ///
    /// The callback receives the row index; returning `false` keeps that row
    /// on classic single-row indicator scrolling even while it is active:
    ///
    /// ```rust
    /// # use tui_canvas::CanvasDisplayOptions;
    /// let opts = CanvasDisplayOptions {
    ///     wrap_active_field: true,
    ///     row_wrap: Some(|row| row != 2),
    ///     ..Default::default()
    /// };
    /// ```
    #[cfg(feature = "field-wrap")]
    pub row_wrap: Option<fn(usize) -> bool>,
}

impl Default for CanvasDisplayOptions<'_> {
    fn default() -> Self {
        Self {
            label_styles: &[],
            overflow: OverflowMode::Indicator('$'),
            max_label_width: 60,
            max_input_width: Some(60),
            row_input_width: None,
            #[cfg(feature = "field-wrap")]
            wrap_active_field: false,
            #[cfg(feature = "field-wrap")]
            row_wrap: None,
        }
    }
}

impl CanvasDisplayOptions<'_> {
    pub(super) fn input_width_for_row(
        self,
        row_index: usize,
        available_width: u16,
        field_max_input_width: Option<u16>,
    ) -> u16 {
        let width = if let Some(row_input_width) = self.row_input_width {
            row_input_width(row_index, available_width)
        } else {
            field_max_input_width
                .or(self.max_input_width)
                .map(|max_width| max_width.min(available_width))
                .unwrap_or(available_width)
        };

        width.min(available_width)
    }
}
