//! Which part of a page to draw, how large, and which pictures to drop.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;

/// Largest side of a picture.
const MAX_SIDE: f32 = 4096.0;
/// Largest number of pixels of a picture.
const MAX_PIXELS: f32 = 8_000_000.0;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Area {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

impl Area {
    pub(super) fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// The part of `self` inside `other`.
    pub(super) fn within(&self, other: &Area) -> Area {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Area {
            x,
            y,
            width: (self.x + self.width).min(other.x + other.width) - x,
            height: (self.y + self.height).min(other.y + other.height) - y,
        }
    }

    pub(super) fn shifted(&self, x: f32, y: f32) -> Area {
        Area {
            x: self.x + x,
            y: self.y + y,
            ..*self
        }
    }

    fn grown(&self, x: f32, y: f32) -> Area {
        Area {
            x: self.x - x,
            y: self.y - y,
            width: self.width + 2.0 * x,
            height: self.height + 2.0 * y,
        }
    }

    fn scaled(&self, by: f32) -> Area {
        Area {
            x: self.x * by,
            y: self.y * by,
            width: self.width * by,
            height: self.height * by,
        }
    }

    fn covers(&self, other: &Area) -> bool {
        const SLACK: f32 = 2.0;
        self.x <= other.x + SLACK
            && self.y <= other.y + SLACK
            && self.x + self.width + SLACK >= other.x + other.width
            && self.y + self.height + SLACK >= other.y + other.height
    }
}

/// A picture to draw: `area` of a page, in twips from the page's corner.
#[derive(Clone, Copy, Debug)]
pub(super) struct Want {
    pub(super) page: usize,
    pub(super) area: Area,
    /// What a picture must show to do without a new one.
    must: Area,
    pub(super) pixels: (u32, u32),
    /// Device pixels per twip.
    density: f32,
}

impl Want {
    /// The picture for a page of `size` CSS pixels of which `seen` is in the
    /// pane: the whole page if it is small enough, else `seen` with as much
    /// around it as fits. `budget` limits the pixels.
    pub(super) fn new(
        page: usize,
        size: (f32, f32),
        seen: Area,
        device: f32,
        budget: f32,
        twips: f32,
    ) -> Self {
        let whole = Area {
            x: 0.0,
            y: 0.0,
            width: size.0,
            height: size.1,
        };
        let fits = |area: &Area, density: f32| {
            area.width * density <= MAX_SIDE
                && area.height * density <= MAX_SIDE
                && area.width * area.height * density * density <= budget
        };
        let around = |share: f32| {
            seen.grown(seen.width * share, seen.height * share)
                .within(&whole)
        };
        let area = [whole, around(0.5), around(0.25)]
            .into_iter()
            .find(|area| fits(area, device))
            .unwrap_or(seen);
        // Only when even the visible part is too large is it drawn coarser.
        let density = device
            .min(MAX_SIDE / area.width.max(area.height).max(1.0))
            .min((budget / (area.width * area.height).max(1.0)).sqrt());
        let pixels = |length: f32| ((length * density).floor() as u32).max(1);
        let must = if area == whole {
            seen
        } else {
            around(0.125).within(&area)
        };
        Self {
            page,
            area: area.scaled(twips),
            must: must.scaled(twips),
            pixels: (pixels(area.width), pixels(area.height)),
            density: density / twips,
        }
    }

    pub(super) fn done_by(&self, shot: Option<&Shot>) -> bool {
        shot.is_some_and(|shot| {
            (shot.density / self.density - 1.0).abs() < 0.01 && shot.area.covers(&self.must)
        })
    }
}

/// A picture the engine drew.
pub(super) struct Shot {
    pub(super) picture: Arc<RenderImage>,
    pub(super) area: Area,
    density: f32,
    bytes: usize,
}

impl Shot {
    pub(super) fn new(want: Want, picture: Arc<RenderImage>) -> Self {
        Self {
            picture,
            area: want.area,
            density: want.density,
            bytes: want.pixels.0 as usize * want.pixels.1 as usize * 4,
        }
    }
}

/// The pixels each of `visible` pictures may have, so that together they stay
/// within `kept` bytes.
pub(super) fn budget(kept: usize, visible: usize) -> f32 {
    ((kept / 4 / visible.max(1)) as f32).min(MAX_PIXELS)
}

/// The pages whose pictures go: those farthest from the visible ones, until the
/// rest has at most `limit` bytes.
pub(super) fn evicted(shots: &HashMap<usize, Shot>, visible: &[usize], limit: usize) -> Vec<usize> {
    let sizes = shots
        .iter()
        .map(|(page, shot)| (*page, shot.bytes))
        .collect();
    farthest(sizes, visible, limit)
}

fn farthest(mut sizes: Vec<(usize, usize)>, visible: &[usize], limit: usize) -> Vec<usize> {
    let distance = |page: usize| {
        visible
            .iter()
            .map(|seen| seen.abs_diff(page))
            .min()
            .unwrap_or(page)
    };
    sizes.sort_by_key(|(page, _)| (distance(*page), *page));
    let mut total = 0;
    sizes
        .into_iter()
        .filter_map(|(page, bytes)| {
            total += bytes;
            (total > limit && distance(page) > 0).then_some(page)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_small_page_is_drawn_whole_at_the_screen_s_density() {
        let want = Want::new(
            0,
            (816.0, 1056.0),
            area(0.0, 0.0, 816.0, 500.0),
            2.0,
            MAX_PIXELS,
            15.0,
        );
        assert_eq!(want.pixels, (1632, 2112));
        assert_eq!(want.area, area(0.0, 0.0, 816.0 * 15.0, 1056.0 * 15.0));
    }

    #[test]
    fn a_large_page_is_drawn_around_what_is_visible_and_stays_sharp() {
        let seen = area(1000.0, 1000.0, 600.0, 700.0);
        let want = Want::new(0, (3264.0, 4224.0), seen, 2.0, MAX_PIXELS, 15.0 / 4.0);
        assert!(want.pixels.0 <= 4096 && want.pixels.1 <= 4096);
        assert!(want.pixels.0 as f32 * want.pixels.1 as f32 <= MAX_PIXELS);
        let shown = seen.scaled(15.0 / 4.0);
        assert!(want.area.covers(&shown), "{:?}", want.area);
        assert!((want.pixels.0 as f32 / want.area.width / want.density - 1.0).abs() < 0.01);
    }

    #[test]
    fn what_is_visible_is_never_more_than_the_budget() {
        let seen = area(0.0, 0.0, 4000.0, 3000.0);
        let want = Want::new(0, (9000.0, 9000.0), seen, 2.0, budget(64 << 20, 4), 15.0);
        assert!(want.pixels.0 as usize * want.pixels.1 as usize * 4 <= 16 << 20);
    }

    #[test]
    fn the_farthest_pictures_go_first_and_visible_ones_stay() {
        let sizes = vec![(0, 10), (1, 10), (5, 10), (9, 10)];
        assert_eq!(farthest(sizes.clone(), &[5], 20), [9, 0]);
        assert_eq!(farthest(sizes, &[0, 1], 5), [5, 9]);
    }
}
