//! Keyboard selection within a list that shows a scrolling window of rows.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    /// Index of the selected item.
    pub selected: usize,
    /// Index of the first visible item.
    pub scroll: usize,
}

impl Selection {
    /// Moves the selection by `delta`, clamped to `0..len`, and scrolls so the
    /// selected item stays within `visible` rows.
    pub fn moved(self, delta: isize, len: usize, visible: usize) -> Self {
        if len == 0 || visible == 0 {
            return Self::default();
        }
        let selected = self.selected.saturating_add_signed(delta).min(len - 1);
        let scroll = if selected < self.scroll {
            selected
        } else if selected >= self.scroll + visible {
            selected + 1 - visible
        } else {
            self.scroll
        };
        Self { selected, scroll }
    }

    /// Range of item indices currently on screen.
    pub fn visible_range(self, len: usize, visible: usize) -> std::ops::Range<usize> {
        let start = self.scroll.min(len);
        start..(start + visible).min(len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_down_and_clamps_at_end() {
        let s = Selection::default().moved(1, 3, 8).moved(1, 3, 8).moved(1, 3, 8);
        assert_eq!(s.selected, 2);
    }

    #[test]
    fn moves_up_and_clamps_at_start() {
        let s = Selection::default().moved(-1, 3, 8);
        assert_eq!(s, Selection::default());
    }

    #[test]
    fn scrolls_to_keep_selection_visible() {
        let mut s = Selection::default();
        for _ in 0..4 {
            s = s.moved(1, 10, 3);
        }
        assert_eq!(s, Selection { selected: 4, scroll: 2 });
        assert_eq!(s.visible_range(10, 3), 2..5);

        let s = s.moved(-3, 10, 3);
        assert_eq!(s, Selection { selected: 1, scroll: 1 });
    }

    #[test]
    fn empty_list_resets() {
        let s = Selection { selected: 5, scroll: 2 }.moved(1, 0, 8);
        assert_eq!(s, Selection::default());
    }

    #[test]
    fn visible_range_is_bounded_by_length() {
        assert_eq!(Selection::default().visible_range(2, 8), 0..2);
        assert_eq!(Selection { selected: 0, scroll: 9 }.visible_range(3, 8), 3..3);
    }
}
