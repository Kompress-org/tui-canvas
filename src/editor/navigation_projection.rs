// src/editor/navigation_projection.rs
use crate::{DataProvider, editor::EditorCore};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavigationCell {
    Raw { raw_index: usize, ch: char },
    VirtualBoundary { display_char: char },
    EmptySlot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawWordSpan {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct NavigationProjection {
    cells: Vec<NavigationCell>,
    raw_to_cell: Vec<usize>,
    has_virtual_cells: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RawClass {
    Whitespace,
    Word,
    Punctuation,
}

impl NavigationProjection {
    fn from_raw(raw: &str) -> Self {
        let cells = raw
            .chars()
            .enumerate()
            .map(|(raw_index, ch)| NavigationCell::Raw { raw_index, ch })
            .collect::<Vec<_>>();
        let raw_to_cell = (0..=cells.len()).collect();
        Self {
            cells,
            raw_to_cell,
            has_virtual_cells: false,
        }
    }

    #[cfg(feature = "validation")]
    fn from_mask(raw: &str, mask: &crate::validation::DisplayMask) -> Self {
        let raw_chars = raw.chars().collect::<Vec<_>>();
        let mut cells = Vec::new();
        let mut raw_to_cell = Vec::with_capacity(raw_chars.len() + 1);
        let mut raw_index = 0usize;

        for pattern_char in mask.pattern().chars() {
            if pattern_char == mask.input_char() {
                if raw_to_cell.len() == raw_index {
                    raw_to_cell.push(cells.len());
                }
                if let Some(&ch) = raw_chars.get(raw_index) {
                    cells.push(NavigationCell::Raw { raw_index, ch });
                    raw_index += 1;
                } else {
                    cells.push(NavigationCell::EmptySlot);
                }
            } else {
                cells.push(NavigationCell::VirtualBoundary {
                    display_char: pattern_char,
                });
            }
        }

        for &ch in raw_chars.iter().skip(raw_index) {
            if raw_to_cell.len() == raw_index {
                raw_to_cell.push(cells.len());
            }
            cells.push(NavigationCell::Raw { raw_index, ch });
            raw_index += 1;
        }
        if raw_to_cell.len() == raw_index {
            raw_to_cell.push(cells.len());
        }

        Self {
            cells,
            raw_to_cell,
            has_virtual_cells: true,
        }
    }

    // Only a display mask (the `validation` feature) creates virtual cells.
    #[cfg_attr(not(feature = "validation"), allow(dead_code))]
    pub(crate) fn has_virtual_cells(&self) -> bool {
        self.has_virtual_cells
    }

    pub(crate) fn cell_for_raw(&self, raw_index: usize) -> usize {
        self.raw_to_cell
            .get(raw_index)
            .copied()
            .unwrap_or(self.cells.len())
    }

    pub(crate) fn selectable_display_positions(&self) -> Vec<bool> {
        self.cells
            .iter()
            .map(|cell| matches!(cell, NavigationCell::Raw { .. }))
            .collect()
    }

    pub(crate) fn word_spans(&self, long: bool) -> Vec<RawWordSpan> {
        let mut spans = Vec::new();
        let mut active: Option<(RawClass, usize, usize)> = None;

        for cell in &self.cells {
            let NavigationCell::Raw { raw_index, ch } = *cell else {
                if let Some((_, start, end)) = active.take() {
                    spans.push(RawWordSpan { start, end });
                }
                continue;
            };

            let class = classify_raw(ch, long);
            if class == RawClass::Whitespace {
                if let Some((_, start, end)) = active.take() {
                    spans.push(RawWordSpan { start, end });
                }
                continue;
            }

            match active {
                Some((active_class, start, _)) if active_class == class => {
                    active = Some((active_class, start, raw_index));
                }
                Some((_, start, end)) => {
                    spans.push(RawWordSpan { start, end });
                    active = Some((class, raw_index, raw_index));
                }
                None => active = Some((class, raw_index, raw_index)),
            }
        }

        if let Some((_, start, end)) = active {
            spans.push(RawWordSpan { start, end });
        }

        spans
    }

    pub(crate) fn next_word_start(&self, raw_index: usize, long: bool) -> Option<usize> {
        let spans = self.word_spans(long);
        let current = spans
            .iter()
            .position(|span| raw_index >= span.start && raw_index <= span.end);
        current
            .and_then(|index| spans.get(index + 1))
            .or_else(|| spans.iter().find(|span| span.start > raw_index))
            .map(|span| span.start)
    }

    pub(crate) fn previous_word_start(&self, raw_index: usize, long: bool) -> Option<usize> {
        let spans = self.word_spans(long);
        if let Some(span) = spans
            .iter()
            .find(|span| raw_index > span.start && raw_index <= span.end)
        {
            return Some(span.start);
        }
        spans
            .iter()
            .rev()
            .find(|span| span.start < raw_index)
            .map(|span| span.start)
    }

    pub(crate) fn next_word_end(&self, raw_index: usize, long: bool) -> Option<usize> {
        let spans = self.word_spans(long);
        if let Some(span) = spans
            .iter()
            .find(|span| raw_index >= span.start && raw_index < span.end)
        {
            return Some(span.end);
        }
        spans
            .iter()
            .find(|span| span.end > raw_index)
            .map(|span| span.end)
    }

    pub(crate) fn previous_word_end(&self, raw_index: usize, long: bool) -> Option<usize> {
        let spans = self.word_spans(long);
        spans
            .iter()
            .rev()
            .find(|span| span.end < raw_index)
            .map(|span| span.end)
            .or_else(|| {
                spans
                    .iter()
                    .find(|span| raw_index > span.start && raw_index <= span.end)
                    .map(|span| span.start)
            })
    }
}

fn classify_raw(ch: char, long: bool) -> RawClass {
    if ch.is_whitespace() {
        RawClass::Whitespace
    } else if long || ch.is_alphanumeric() {
        RawClass::Word
    } else {
        RawClass::Punctuation
    }
}

impl<D: DataProvider> EditorCore<D> {
    /// Whether `field_index` projects through a display mask with virtual
    /// cells. Unlike [`Self::navigation_projection`] this reads the field
    /// value only when a mask is configured, so scanning every row of a large
    /// buffer stays cheap (and leaves a lazy provider's line cache cold).
    #[cfg(feature = "keybindings")]
    pub(crate) fn field_has_virtual_cells(&self, field_index: usize) -> bool {
        #[cfg(feature = "validation")]
        {
            let semantic_mask = self
                .field_semantic(field_index)
                .is_some_and(|semantic| semantic.display_mask().is_some());
            let config_mask = self
                .ui_state
                .validation
                .get_field_config(field_index)
                .is_some_and(|config| {
                    config.custom_formatter.is_none() && config.display_mask.is_some()
                });
            if semantic_mask || config_mask {
                return self.navigation_projection(field_index).has_virtual_cells();
            }
        }
        let _ = field_index;
        false
    }

    pub(crate) fn navigation_projection(&self, field_index: usize) -> NavigationProjection {
        let raw = if field_index < self.data_provider.field_count() {
            self.data_provider.field_value(field_index)
        } else {
            ""
        };

        #[cfg(feature = "validation")]
        if let Some(semantic) = self.field_semantic(field_index) {
            if semantic.display_value(raw) != raw {
                if let Some(mask) = semantic.display_mask() {
                    return NavigationProjection::from_mask(raw, &mask);
                }
            }
        }

        #[cfg(feature = "validation")]
        if let Some(mask) = self
            .ui_state
            .validation
            .get_field_config(field_index)
            .filter(|config| config.custom_formatter.is_none())
            .and_then(|config| config.display_mask.as_ref())
        {
            return NavigationProjection::from_mask(raw, mask);
        }

        NavigationProjection::from_raw(raw)
    }
}

#[cfg(all(test, feature = "validation"))]
mod tests {
    use super::*;
    use crate::DisplayMask;

    #[test]
    fn mask_projection_separates_raw_word_spans_from_virtual_cells() {
        let mask = DisplayMask::new("(##)-##", '#');
        let projection = NavigationProjection::from_mask("1234", &mask);

        assert_eq!(
            projection.selectable_display_positions(),
            vec![false, true, true, false, false, true, true]
        );
        assert_eq!(
            projection.word_spans(false),
            vec![
                RawWordSpan { start: 0, end: 1 },
                RawWordSpan { start: 2, end: 3 },
            ]
        );
        assert_eq!(projection.cell_for_raw(0), 1);
        assert_eq!(projection.cell_for_raw(2), 5);
        assert_eq!(projection.cell_for_raw(4), 7);
    }

    #[test]
    fn partial_mask_maps_insert_cursor_to_next_empty_slot() {
        let mask = DisplayMask::new("(##)-##", '#');
        let projection = NavigationProjection::from_mask("12", &mask);

        assert_eq!(projection.cell_for_raw(2), 5);
        assert_eq!(
            projection.word_spans(false),
            vec![RawWordSpan { start: 0, end: 1 }]
        );
    }
}
