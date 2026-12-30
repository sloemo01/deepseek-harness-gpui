//! Pixel geometry for the members of a capped work group.

use std::ops::Range;

use gpui::{Pixels, px};

#[derive(Clone, Copy)]
struct Extra {
    index: usize,
    delta: Pixels,
    prefix: Pixels,
}

/// Most members use the same single-line height. Only members whose actual
/// height differs (open bodies, plugin overrides and moving rows) need an entry.
#[derive(Default)]
pub(super) struct Extent {
    count: usize,
    stride: Pixels,
    first: Pixels,
    extra: Vec<Extra>,
}

impl Extent {
    pub(super) fn replace_tail(&mut self, len: usize, keep: usize) {
        self.resize(len, keep, self.stride, self.first);
    }

    pub(super) fn base(&self, index: usize) -> Pixels {
        if index == 0 { self.first } else { self.stride }
    }

    /// Retain corrections measured for the shared prefix of the same layout.
    pub(super) fn resize(&mut self, len: usize, keep: usize, stride: Pixels, first: Pixels) {
        if self.stride != stride || self.first != first {
            self.extra.clear();
        } else {
            self.extra.truncate(
                self.extra
                    .partition_point(|extra| extra.index < keep.min(len)),
            );
        }
        self.count = len;
        self.stride = stride;
        self.first = first;
    }

    /// Top edge of a member, or end of the group at `count`.
    pub(super) fn edge(&self, index: usize) -> Pixels {
        let index = index.min(self.count);
        let prefix = self.extra.partition_point(|extra| extra.index < index);
        let delta = prefix
            .checked_sub(1)
            .map_or(px(0.0), |i| self.extra[i].prefix);
        if index == 0 {
            px(0.0)
        } else {
            self.first + self.stride * (index - 1) as f32 + delta
        }
    }

    pub(super) fn full(&self) -> Pixels {
        self.edge(self.count)
    }

    /// The member at this position, without allocating bounds for unseen rows.
    pub(super) fn item_at(&self, top: Pixels) -> usize {
        let (mut lo, mut hi) = (0, self.count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.edge(mid + 1) <= top {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    pub(super) fn intersecting(&self, top: Pixels, bottom: Pixels) -> Range<usize> {
        let first = self.item_at(top);
        let last = self.item_at(bottom);
        first..last.saturating_add(1).min(self.count)
    }

    /// Report an actual row height, returning the change in extent. Heights
    /// that match the default do not leave an entry behind.
    pub(super) fn measure(&mut self, index: usize, height: Pixels) -> Pixels {
        if index >= self.count {
            return px(0.0);
        }
        let base = self.base(index);
        let mut delta = height - base;
        if delta.abs() < px(0.01) {
            delta = px(0.0);
        }
        let at = self.extra.partition_point(|extra| extra.index < index);
        let change = if self.extra.get(at).is_some_and(|extra| extra.index == index) {
            let change = delta - self.extra[at].delta;
            if change == px(0.0) {
                return change;
            }
            if delta == px(0.0) {
                self.extra.remove(at);
            } else {
                self.extra[at].delta = delta;
            }
            change
        } else if delta != px(0.0) {
            self.extra.insert(
                at,
                Extra {
                    index,
                    delta,
                    prefix: px(0.0),
                },
            );
            delta
        } else {
            return px(0.0);
        };
        let mut prefix = at.checked_sub(1).map_or(px(0.0), |i| self.extra[i].prefix);
        for extra in &mut self.extra[at..] {
            prefix += extra.delta;
            extra.prefix = prefix;
        }
        change
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_members_have_bounds_without_a_per_member_allocation() {
        let mut extent = Extent::default();
        extent.resize(2_000, 0, px(28.0), px(24.0));
        assert_eq!(extent.full(), px(55_996.0));
        assert_eq!(
            extent.intersecting(px(55_596.0), px(55_996.0)),
            1_985..2_000
        );
        assert_eq!(extent.extra.capacity(), 0);
    }

    #[test]
    fn changing_height_above_the_reader_preserves_the_logical_anchor() {
        let mut extent = Extent::default();
        extent.resize(30, 0, px(28.0), px(24.0));
        let inset = px(4.0);
        let before = extent.edge(20) + inset;
        assert_eq!(extent.measure(2, px(268.0)), px(240.0));
        assert_eq!(extent.measure(3, px(0.0)), px(-28.0));
        let after = extent.edge(20) + inset;
        assert_eq!(after - before, px(212.0));
        assert_eq!(extent.item_at(after), 20);
        assert_eq!(extent.measure(2, px(28.0)), px(-240.0));
        assert_eq!(extent.measure(3, px(28.0)), px(28.0));
        assert_eq!(extent.edge(20) + inset, before);
        assert!(extent.extra.is_empty());
    }

    #[test]
    fn geometry_after_an_insertion_or_font_change_reuses_only_valid_heights() {
        let mut extent = Extent::default();
        extent.resize(300, 0, px(28.0), px(24.0));
        extent.measure(2, px(58.0));
        extent.measure(180, px(148.0));
        extent.resize(301, 100, px(28.0), px(24.0));
        assert_eq!(extent.edge(3) - extent.edge(2), px(58.0));
        assert_eq!(extent.edge(181) - extent.edge(180), px(28.0));
        extent.resize(301, 301, px(30.0), px(26.0));
        assert!(extent.extra.is_empty());
    }
}
