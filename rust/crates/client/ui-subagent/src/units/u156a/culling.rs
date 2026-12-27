//! Which rows of a long subagent list are built. The others only keep their
//! place, so a list of thousands scrolls like one of twenty.

use std::collections::HashMap;
use std::ops::Range;

use dsh_ui_prelude::gpui::{Pixels, px};

use super::model::SessionId;

/// Levels up to this many rows are built whole.
pub(super) const LONG: usize = 60;
/// What the first frame builds, before the visible part is known.
const FIRST: Pixels = px(1200.0);

pub(super) struct Culling {
    /// Height of each row that was drawn, with the branch below it.
    heights: HashMap<SessionId, Pixels>,
    /// Height of a row without a branch, for rows not drawn yet.
    typical: Pixels,
    /// The visible part, measured from the top of the list.
    view: Option<Range<Pixels>>,
    /// The part this frame builds.
    built: Range<Pixels>,
}

impl Default for Culling {
    fn default() -> Self {
        Self {
            heights: HashMap::new(),
            typical: px(36.0),
            view: None,
            built: px(0.0)..FIRST,
        }
    }
}

impl Culling {
    /// Start a frame. It builds the visible part and as much above and below,
    /// for what a scroll brings into view before the next frame.
    pub(super) fn begin(&mut self) {
        if let Some(view) = &self.view {
            let more = view.end - view.start;
            self.built = view.start - more..view.end + more;
        }
    }

    pub(super) fn height(&self, row: &str) -> Pixels {
        self.heights.get(row).copied().unwrap_or(self.typical)
    }

    pub(super) fn typical(&self) -> Pixels {
        self.typical
    }

    /// Whether a row at `top` is in the part this frame builds.
    pub(super) fn builds(&self, top: Pixels, height: Pixels) -> bool {
        top < self.built.end && top + height > self.built.start
    }

    pub(super) fn drawn(&mut self, row: &str, height: Pixels, branch: bool) {
        if !branch {
            self.typical = height;
        }
        if self.heights.get(row) != Some(&height) {
            self.heights.insert(row.to_owned(), height);
        }
    }

    /// Note the visible part of a list of `height`. Answers whether it reaches
    /// beyond what was built, so that another frame is needed.
    pub(super) fn viewed(&mut self, view: Range<Pixels>, height: Pixels) -> bool {
        let start = view.start.max(px(0.0));
        let end = view.end.min(height);
        self.view = Some(view);
        start < end && (start < self.built.start || end > self.built.end)
    }

    pub(super) fn keep(&mut self, known: impl Fn(&str) -> bool) {
        self.heights.retain(|row, _| known(row));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows built of `count` rows of 40 px.
    fn built(culling: &Culling, count: usize) -> Range<usize> {
        let row = |index: usize| culling.builds(px(40.0 * index as f32), px(40.0));
        let first = (0..count).find(|index| row(*index)).unwrap_or(count);
        let last = (0..count)
            .rev()
            .find(|index| row(*index))
            .map_or(first, |index| index + 1);
        first..last
    }

    #[test]
    fn only_rows_near_the_visible_part_are_built() {
        let mut culling = Culling::default();
        culling.begin();
        assert_eq!(built(&culling, 5000), 0..30);

        let height = px(40.0 * 5000.0);
        assert!(!culling.viewed(px(0.0)..px(400.0), height));
        culling.begin();
        assert_eq!(built(&culling, 5000), 0..20);

        assert!(
            !culling.viewed(px(120.0)..px(520.0), height),
            "already built"
        );
        assert!(
            culling.viewed(px(100_000.0)..px(100_400.0), height),
            "a jump needs a frame"
        );
        culling.begin();
        assert_eq!(built(&culling, 5000), 2490..2520);
        assert!(!culling.viewed(px(100_000.0)..px(100_400.0), height));
    }

    #[test]
    fn a_view_beyond_the_end_asks_for_no_further_frame() {
        let mut culling = Culling::default();
        culling.viewed(px(0.0)..px(900.0), px(400.0));
        culling.begin();
        assert!(!culling.viewed(px(0.0)..px(900.0), px(400.0)));
        assert!(
            !culling.viewed(px(-500.0)..px(-10.0), px(400.0)),
            "scrolled out of view"
        );
    }

    #[test]
    fn a_row_keeps_the_height_it_was_drawn_with() {
        let mut culling = Culling::default();
        culling.drawn("a", px(44.0), false);
        culling.drawn("open", px(300.0), true);
        assert_eq!(culling.height("open"), px(300.0));
        assert_eq!(culling.height("not drawn"), px(44.0));
        culling.keep(|row| row != "open");
        assert_eq!(culling.height("open"), px(44.0));
    }
}
