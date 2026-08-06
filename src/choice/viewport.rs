// src/choice/viewport.rs
//! Viewport state kept separate from choice selection.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RowsViewport {
    offset: usize,
}

impl RowsViewport {
    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn reset(&mut self) {
        self.offset = 0;
    }

    pub fn ensure_visible(
        &mut self,
        visible_len: usize,
        selected: Option<usize>,
        capacity: usize,
    ) -> Range<usize> {
        if visible_len == 0 || capacity == 0 {
            self.offset = 0;
            return 0..0;
        }
        let selected = selected.unwrap_or(0).min(visible_len - 1);
        if selected < self.offset {
            self.offset = selected;
        } else if selected >= self.offset.saturating_add(capacity) {
            self.offset = selected + 1 - capacity;
        }
        let max_offset = visible_len.saturating_sub(capacity);
        self.offset = self.offset.min(max_offset);
        self.offset..visible_len.min(self.offset.saturating_add(capacity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_scrolls_only_enough_to_keep_selection_visible() {
        let mut viewport = RowsViewport::default();
        assert_eq!(viewport.ensure_visible(8, Some(6), 4), 3..7);
        assert_eq!(viewport.ensure_visible(8, Some(5), 4), 3..7);
        assert_eq!(viewport.ensure_visible(8, Some(1), 4), 1..5);
    }
}
