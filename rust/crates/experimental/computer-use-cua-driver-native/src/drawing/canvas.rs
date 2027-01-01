//! Where a canvas lies in a window's picture, and where it lies after the
//! window was zoomed, scrolled or resized. The agent says it once; later
//! pictures are compared with the one it was seen in. A place that is not
//! certain is not used: the agent is asked to look again.

use dsh_prelude::serde_json::Value;
use image::RgbImage;

use super::path::Point;

/// A canvas in pixels of a picture, and its size in its own units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub width: f64,
    pub height: f64,
}

/// How far the scales along both axes may differ in what the agent gives.
const SKEWED: f64 = 0.04;

impl Canvas {
    /// # Errors
    /// A side that is missing or not positive, or another shape in the
    /// picture than in its own units.
    pub fn read(value: &Value) -> Result<Self, String> {
        let side = |key: &str| value[key].as_f64().filter(|side| side.is_finite());
        let long = |key: &str| side(key).filter(|side| *side > 0.0);
        let (Some(x), Some(y), Some(w), Some(h)) = (side("x"), side("y"), long("w"), long("h"))
        else {
            return Err(
                "canvas needs x, y, w and h: where all of it lies in the latest picture, in pixels"
                    .into(),
            );
        };
        let (width, height) = match (long("width"), long("height")) {
            (Some(width), Some(height)) => (width, height),
            (None, None) if value["width"].is_null() && value["height"].is_null() => (w, h),
            _ => {
                return Err("canvas needs both width and height, its own size in its units".into());
            }
        };
        let skew = (width / w) / (height / h);
        if (skew - 1.0).abs() > SKEWED {
            return Err(format!(
                "canvas is {w:.0} by {h:.0} pixels in the picture but {width:.0} by {height:.0} units, another shape. Look at its edges again, or zoom until all of it is in view"
            ));
        }
        Ok(Self {
            x,
            y,
            w,
            h,
            width,
            height,
        })
    }

    /// The length of one pixel of the picture in units of the canvas.
    pub fn unit(&self) -> f64 {
        self.width / self.w
    }

    pub fn in_picture(&self, (x, y): Point) -> Point {
        (
            self.x + x * self.w / self.width,
            self.y + y * self.h / self.height,
        )
    }

    pub fn from_picture(&self, (x, y): Point) -> Point {
        (
            (x - self.x) * self.width / self.w,
            (y - self.y) * self.height / self.h,
        )
    }

    pub fn describe(&self) -> String {
        format!(
            "the canvas, {:.0} by {:.0} units, lies at x {:.0}, y {:.0}, {:.0} by {:.0} pixels of the window's picture",
            self.width, self.height, self.x, self.y, self.w, self.h
        )
    }

    /// The canvas with each side on the edge that `picture` shows beside it:
    /// a place read off a picture is a few pixels off.
    pub fn snapped(&self, picture: &RgbImage) -> Self {
        /// How far off a side may be, in pixels.
        const REACH: i32 = 10;
        self.on_edges(&Gray::of(picture), REACH)
    }

    /// The canvas with each side on the clearest edge of `picture` up to
    /// `reach` pixels away, to half a pixel.
    fn on_edges(&self, picture: &Gray, reach: i32) -> Self {
        let moved = |side: Side| {
            let is = side.of(self);
            let steps = (-2 * reach..=2 * reach).filter_map(|half| {
                let step = ((is * 2.0).round() + f64::from(half)) / 2.0 - is;
                Some((side.step(&side.moved(self, step), picture)?, step))
            });
            // The nearest of equally clear edges.
            let best = steps.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.abs().total_cmp(&a.1.abs())));
            best.map_or(0.0, |(_, step)| step)
        };
        let snapped = Side::ALL.iter().fold(*self, |canvas, side| side.moved(&canvas, moved(*side)));
        let skew = (snapped.width / snapped.w) / (snapped.height / snapped.h);
        if (skew - 1.0).abs() > SKEWED { *self } else { snapped }
    }

    /// Whether it is all of `picture`.
    fn fills(&self, picture: &Gray) -> bool {
        self.x.abs() <= MARGIN
            && self.y.abs() <= MARGIN
            && (self.x + self.w - picture.width as f64).abs() <= MARGIN
            && (self.y + self.h - picture.height as f64).abs() <= MARGIN
    }

    /// Whether all of it is in `picture`, which shows none of its edges: a
    /// part of a whiteboard rather than a sheet.
    fn is_unframed(&self, picture: &Gray) -> bool {
        let inside = self.x >= 0.0
            && self.y >= 0.0
            && self.x + self.w <= picture.width as f64
            && self.y + self.h <= picture.height as f64;
        inside && Side::ALL.iter().all(|side| side.seen(self, picture).is_none())
    }

    /// The canvas `by` pixels further right and down.
    pub fn moved(&self, by: Point) -> Self {
        Self {
            x: self.x + by.0,
            y: self.y + by.1,
            ..*self
        }
    }

    /// The canvas where `view` moves it.
    fn seen(&self, view: &View) -> Self {
        let (x, y) = view.apply((self.x, self.y));
        Self {
            x,
            y,
            w: self.w * view.scale,
            h: self.h * view.scale,
            ..*self
        }
    }
}

/// A canvas and the part of the window it is seen in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub canvas: Canvas,
    pane: Pane,
}

/// Where a canvas is in a newer picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Found {
    Still,
    Moved(Place),
    /// It moved, or may have, and is not found with certainty.
    Lost,
}

/// How far, in pixels, a found canvas may be off its edges.
const NEAR_EDGE: i32 = 2;
/// Pixels outside the canvas that count to it, so that its edges do.
const MARGIN: f64 = 4.0;
/// Pixels of the blocks that are compared one by one, and how much a block
/// must differ on average to have changed.
const BLOCK: usize = 16;
const BLOCK_CHANGED: f32 = 3.0;
/// The least gradient of a pixel that shows something.
const EDGE: f32 = 9.0;
/// Pixels a block needs to show something.
const EDGES: usize = 6;
/// Blocks that may change while the canvas stays, such as under the cursor.
const FEW_BLOCKS: usize = 3;
/// The share of the canvas's edges that must stay for it to have stayed.
const EDGES_KEPT: f64 = 0.85;
/// The share of an edge that must look like one, to be the canvas's.
const EDGES_SEEN: f64 = 0.6;
/// The share of what a canvas shows that stays while it is drawn on, and the
/// least it must show to tell.
const KEPT: f64 = 0.6;
const FEWEST_SHOWN: usize = 12;
/// Blocks along each side of the parts of a canvas that are each looked at
/// for whether they stayed, and the blocks a part must show to tell.
const PART: usize = 8;
const PART_SHOWN: usize = 3;
/// The share of what a part shows that stays while it is drawn on.
const PART_KEPT: f64 = 0.5;
/// The share of a canvas that shows something once it is filled. One part in
/// so many of a filled one may be covered, such as by a menu.
const FILLED: f64 = 0.4;
const PARTS_COVERED: usize = 8;
/// The share of a canvas that may change while it stays. On one that is
/// almost empty, what stays can be the tools over it, so little may.
const MOST_CHANGED: f64 = 0.35;
const EMPTY_CHANGED: f64 = 0.03;
/// The share of the compared parts that may show something else, such as a
/// panel that lies over the canvas now, or what was drawn since.
const COVERED: f64 = 0.25;
/// The longest side of the pictures searched first.
const COARSE: usize = 200;
/// The largest zoom between two pictures, and the ratio of two zooms tried.
const FARTHEST: f64 = 6.0;
const ZOOM_STEP: f64 = 1.03;
/// How alike the found place must be, and how much less every other: in what
/// it shows, or in how much of the canvas shows there.
const ALIKE: f32 = 0.88;
const UNLIKE: f32 = 0.12;
const CLEAR: f32 = 0.04;
/// Places made exact for each doubling of the canvas's size.
const EACH_SIZE: usize = 4;
/// What a place loses that would show almost nothing of the canvas.
const UNSEEN: f32 = 0.2;
/// The least part of the canvas, one in so many, that a place must show.
const LEAST_SEEN: usize = 10;
/// Points compared at least, and the parts of the canvas they come from.
const FEWEST: usize = 60;
const FEWEST_PARTS: usize = 8;

impl Place {
    /// `canvas` as the agent gave it for `picture`.
    pub fn new(canvas: Canvas, picture: &RgbImage) -> Self {
        Self::seen_in(canvas, &Gray::of(picture))
    }

    /// Its pane is known when all of its edges are in view: nothing lies
    /// over it then.
    fn seen_in(canvas: Canvas, picture: &Gray) -> Self {
        let sure = Side::ALL
            .iter()
            .all(|side| side.seen(&canvas, picture).is_some());
        Self {
            canvas,
            pane: Pane {
                area: Region::around(&canvas, picture),
                sure,
            },
        }
    }

    /// Find the canvas, seen in the picture `old`, in the picture `new` of
    /// the same window.
    pub fn follow(&self, old: &RgbImage, new: &RgbImage) -> Found {
        let (old, new) = (Gray::of(old), Gray::of(new));
        let canvas = &self.canvas;
        let region = self.pane.area;
        let same_size = (old.width, old.height) == (new.width, new.height);
        // All of the picture is a frame to measure in, not a canvas that
        // can move in it.
        if canvas.fills(&old) {
            return if same_size { Found::Still } else { Found::Lost };
        }
        let blocks = Blocks::compare(&old, &new);
        if same_size {
            let inside = || {
                (0..blocks.all.len())
                    .filter(|index| region.has(blocks.centre(*index)))
                    .map(|index| &blocks.all[index])
            };
            let changed = inside().filter(|block| block.changed).count();
            let (shown, kept) = inside()
                .filter(|block| block.shows)
                .fold((0, 0), |(shown, kept), block| {
                    (shown + 1, kept + usize::from(!block.changed))
                });
            // A canvas without anything on it can move unseen. Something else
            // in the window, such as a scroll bar, shows that it may have.
            // On a whiteboard without edges, only what is around it can.
            let bare = shown == 0 && canvas.is_unframed(&old);
            let elsewhere = shown == 0 && !bare && blocks.all.iter().any(|block| block.changed);
            if (changed <= FEW_BLOCKS && !elsewhere)
                || (bare && blocks.keep_most(&region))
                || blocks.keep_edges(canvas, &old)
                || (self.pane.sure && shown >= FEWEST_SHOWN && kept as f64 >= shown as f64 * KEPT)
            {
                return Found::Still;
            }
            // What changed is beside the canvas, such as the title of a tab,
            // or was drawn on it. Without this, a shape drawn again in
            // another size is taken for a zoom.
            if blocks.stay_everywhere(&region) && in_place(&old, &new, &region, &blocks) {
                return Found::Still;
            }
        }
        // Outside a known pane, and anywhere without one, what stayed the
        // same while the canvas moved is not the canvas.
        let stays = if same_size {
            stays(&old, &new)
        } else {
            Vec::new()
        };
        let sure = self.pane.sure;
        let fixed = |(x, y): Point| {
            let inside = x >= 0.0 && y >= 0.0 && x < old.width as f64 && y < old.height as f64;
            inside
                && !(sure && region.has((x, y)))
                && stays.get(y as usize * old.width + x as usize) == Some(&true)
        };
        // Zoomed in, little of the canvas is left in view, but all that is in
        // view was there before.
        let back = || {
            (sure && same_size)
                .then(|| search(&new, &old, &region, &fixed))
                .flatten()
                .map(|view| view.inverse())
        };
        let view = search(&old, &new, &region, &fixed).or_else(back);
        // All of its edges are where they were, whatever it shows now: a place
        // without edges of its own is none. An empty canvas was painted all
        // over then, as a page does at the first stroke. One that showed
        // something may be another canvas.
        let edges_stay = sure && same_size && Self::seen_in(*canvas, &new).pane.sure;
        let in_edges = if edges_stay && blocks.show_little(canvas) { Found::Still } else { Found::Lost };
        match view {
            Some(view) if view.is_none() && same_size => Found::Still,
            None if edges_stay => in_edges,
            Some(view) => {
                let mut place = Self::seen_in(canvas.seen(&view).on_edges(&new, NEAR_EDGE), &new);
                if edges_stay && !place.pane.sure {
                    return in_edges;
                }
                if !place.pane.sure && same_size {
                    let known = sure.then_some(region);
                    if let Some(area) =
                        moved_with(&view, &old, &new, &region, &place.pane.area, known)
                    {
                        place.pane = Pane { area, sure: true };
                    }
                }
                Found::Moved(place)
            }
            None => Found::Lost,
        }
    }
}

/// Whether what `region` shows fits best where it was: a shift of a few
/// pixels changes little of what has soft edges.
fn in_place(old: &Gray, new: &Gray, region: &Region, blocks: &Blocks) -> bool {
    const SHIFTS: [isize; 4] = [1, 2, 4, 8];
    /// The most a pixel counts, so that what was drawn since does not decide.
    const MOST: f32 = 24.0;
    let mut places = Vec::new();
    for index in (0..blocks.all.len()).filter(|index| blocks.all[*index].shows) {
        let (left, top) = (index % blocks.across * BLOCK, index / blocks.across * BLOCK);
        if !region.has(blocks.centre(index)) {
            continue;
        }
        for (x, y) in (0..BLOCK * BLOCK).map(|at| (left + at % BLOCK, top + at / BLOCK)) {
            if x < old.width && y < old.height && old.edge(x, y) >= EDGE {
                places.push((x as isize, y as isize, old.data[y * old.width + x]));
            }
        }
    }
    let off = |dx: isize, dy: isize| -> f64 {
        let each = places.iter().map(|(x, y, was)| f64::from((new.near(x + dx, y + dy) - was).abs().min(MOST)));
        each.sum()
    };
    let here = off(0, 0);
    SHIFTS.iter().all(|by| {
        (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (dx, dy)))
            .filter(|to| *to != (0, 0))
            .all(|(dx, dy)| off(dx * by, dy * by) > here)
    })
}

/// The part of `area` that shows what `view` brought there from `region` of
/// the old picture, with the part that was `known` before. What lies beside
/// or over the canvas did not move with it.
fn moved_with(
    view: &View,
    old: &Gray,
    new: &Gray,
    region: &Region,
    area: &Region,
    known: Option<Region>,
) -> Option<Region> {
    /// Blocks beside each other that tell.
    const LEAST: usize = 3;
    const LEAST_BESIDE: usize = 2;
    const BORDER: f64 = 5.0;
    /// How alike a block and what the view brings there are.
    const SAME: f32 = 0.8;
    let (across, down) = (new.width / BLOCK, new.height / BLOCK);
    let moved: Vec<bool> = (0..across * down)
        .map(|index| {
            let (left, top) = (index % across * BLOCK, index / across * BLOCK);
            let (mut edges, mut there, mut here) = (0, Alike::default(), 0.0);
            for (x, y) in
                (0..BLOCK * BLOCK).map(|pixel| (left + pixel % BLOCK, top + pixel / BLOCK))
            {
                let at = view.back((x as f64 + 0.5, y as f64 + 0.5));
                let Some(value) = old
                    .between(at.0 - 0.5, at.1 - 0.5)
                    .filter(|_| region.has(at))
                else {
                    continue;
                };
                let now = new.data[y * new.width + x];
                edges += usize::from(new.edge(x, y) >= EDGE);
                there.add(now, value);
                here += f64::from((now - old.data[y * old.width + x]).abs());
            }
            let enough = there.count as usize > BLOCK * BLOCK / 2 && edges >= EDGES;
            enough && there.off * 2.0 < here && there.score() > SAME
        })
        .collect();
    let mut pane = known.and_then(|known| known.shared(area));
    let mut found = 0;
    for index in (0..moved.len()).filter(|index| moved[*index]) {
        let (column, row) = (index % across, index / across);
        let beside = (row.saturating_sub(1)..(row + 2).min(down))
            .flat_map(|y| {
                (column.saturating_sub(1)..(column + 2).min(across)).map(move |x| y * across + x)
            })
            .filter(|other| *other != index && moved[*other])
            .count();
        if beside < LEAST_BESIDE {
            continue;
        }
        let (left, top) = ((column * BLOCK) as f64, (row * BLOCK) as f64);
        // The last block can reach over the border of the pane.
        let (right, bottom) = (left + BLOCK as f64 - BORDER, top + BLOCK as f64 - BORDER);
        let own = Region {
            left: left + BORDER,
            top: top + BORDER,
            right,
            bottom,
        };
        pane = Some(pane.map_or(own, |pane| pane.with(&own)));
        found += 1;
    }
    pane.filter(|_| found >= LEAST)?.shared(area)
}

/// Each pixel around which both pictures show the same, and a few pixels
/// beside an edge that stayed. What moved cannot have come from there, nor
/// be there now.
fn stays(old: &Gray, new: &Gray) -> Vec<bool> {
    /// Pixels to both sides that count, and their mean difference in two
    /// JPEGs of the same.
    const REACH: usize = 3;
    const SAME: f32 = 7.0;
    /// The edge of what changed blurs into what did not.
    const BESIDE: usize = 12;
    let (width, height) = (old.width, old.height);
    let off = Gray {
        width,
        height,
        data: old
            .data
            .iter()
            .zip(&new.data)
            .map(|(a, b)| (a - b).abs())
            .collect(),
    };
    let edges =
        (0..width * height).map(|index| f32::from(old.edge(index % width, index / width) >= EDGE));
    let edges = Gray {
        width,
        height,
        data: edges.collect(),
    };
    let (off, edges) = (off.averaged(REACH), edges.averaged(REACH));
    let kept = off
        .data
        .iter()
        .zip(&edges.data)
        .map(|(off, edge)| f32::from(*off <= SAME && *edge > 0.01));
    let kept = Gray {
        width,
        height,
        data: kept.collect(),
    }
    .averaged(BESIDE);
    off.data
        .iter()
        .zip(&kept.data)
        .map(|(off, share)| *off <= SAME / 2.0 || *share > 0.12)
        .collect()
}

/// How a picture's content moved: `to = anchor_to + (from - anchor) * scale`.
#[derive(Clone, Copy, Debug)]
struct View {
    scale: f64,
    anchor: Point,
    to: Point,
}

impl View {
    fn apply(&self, (x, y): Point) -> Point {
        (
            self.to.0 + (x - self.anchor.0) * self.scale,
            self.to.1 + (y - self.anchor.1) * self.scale,
        )
    }

    /// The place `apply` brings to `(x, y)`.
    fn back(&self, (x, y): Point) -> Point {
        (
            self.anchor.0 + (x - self.to.0) / self.scale,
            self.anchor.1 + (y - self.to.1) / self.scale,
        )
    }

    fn inverse(&self) -> Self {
        Self {
            scale: 1.0 / self.scale,
            anchor: self.to,
            to: self.anchor,
        }
    }

    /// `times` as large, with the place `pivot` of the old picture staying
    /// where it is.
    fn grown(&self, times: f64, pivot: Point) -> Self {
        let stays = self.apply(pivot);
        let scale = self.scale * times;
        let to = (
            stays.0 + (self.anchor.0 - pivot.0) * scale,
            stays.1 + (self.anchor.1 - pivot.1) * scale,
        );
        Self { scale, to, ..*self }
    }

    fn is_none(&self) -> bool {
        (self.scale - 1.0).abs() < 0.002
            && (self.to.0 - self.anchor.0).abs() < 0.75
            && (self.to.1 - self.anchor.1).abs() < 0.75
    }

    /// Whether both put the canvas at about the same place.
    fn like(&self, other: &Self, region: &Region) -> bool {
        region.corners().iter().all(|corner| {
            let (a, b) = (self.apply(*corner), other.apply(*corner));
            (a.0 - b.0).hypot(a.1 - b.1) < 12.0 * self.scale.max(1.0)
        })
    }
}

/// The part of a window's picture a canvas is seen in.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pane {
    area: Region,
    /// Nothing else lies in it, such as a panel over the canvas.
    sure: bool,
}

/// The part of the canvas that is in the picture, with its margin.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Region {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Region {
    fn around(canvas: &Canvas, picture: &Gray) -> Self {
        Self {
            left: (canvas.x - MARGIN).max(0.0),
            top: (canvas.y - MARGIN).max(0.0),
            right: (canvas.x + canvas.w + MARGIN).min(picture.width as f64),
            bottom: (canvas.y + canvas.h + MARGIN).min(picture.height as f64),
        }
    }

    fn has(&self, (x, y): Point) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    fn shared(&self, other: &Self) -> Option<Self> {
        let shared = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (shared.left < shared.right && shared.top < shared.bottom).then_some(shared)
    }

    fn with(&self, other: &Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn corners(&self) -> [Point; 4] {
        [
            (self.left, self.top),
            (self.right, self.top),
            (self.left, self.bottom),
            (self.right, self.bottom),
        ]
    }
}

#[derive(Clone, Copy, Debug)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];

    /// Where this side of `canvas` is.
    fn of(self, canvas: &Canvas) -> f64 {
        match self {
            Self::Left => canvas.x,
            Self::Right => canvas.x + canvas.w,
            Self::Top => canvas.y,
            Self::Bottom => canvas.y + canvas.h,
        }
    }

    /// `canvas` with this side `by` pixels further right or down.
    fn moved(self, canvas: &Canvas, by: f64) -> Canvas {
        let mut canvas = *canvas;
        match self {
            Self::Left => (canvas.x, canvas.w) = (canvas.x + by, canvas.w - by),
            Self::Right => canvas.w += by,
            Self::Top => (canvas.y, canvas.h) = (canvas.y + by, canvas.h - by),
            Self::Bottom => canvas.h += by,
        }
        canvas
    }

    /// How much the brightness steps from pixel to pixel right at this side
    /// of `canvas`, on average, when it looks like an edge.
    fn step(self, canvas: &Canvas, picture: &Gray) -> Option<f32> {
        let places = self.seen(canvas, picture)?;
        let across = |(x, y): Point| {
            let (dx, dy) = if matches!(self, Self::Left | Self::Right) { (0.5, 0.0) } else { (0.0, 0.5) };
            // `between` reads the middle of a pixel at its whole number.
            let side = |sign: f64| picture.between(x + dx * sign - 0.5, y + dy * sign - 0.5);
            Some((side(1.0)? - side(-1.0)?).abs())
        };
        let steps: Vec<f32> = places.iter().filter_map(|at| across(*at)).collect();
        (!steps.is_empty()).then(|| steps.iter().sum::<f32>() / steps.len() as f32)
    }

    /// The places along this edge of `canvas` that look like one, when most
    /// of it does: an even ground beyond it and something else within.
    fn seen(self, canvas: &Canvas, picture: &Gray) -> Option<Vec<Point>> {
        const LEAST: usize = 5;
        const OFF: f64 = 3.0;
        let (right, bottom) = (canvas.x + canvas.w, canvas.y + canvas.h);
        let place = |along: f64, off: f64| match self {
            Self::Left => (canvas.x + off, canvas.y + along),
            Self::Right => (right - off, canvas.y + along),
            Self::Top => (canvas.x + along, canvas.y + off),
            Self::Bottom => (canvas.x + along, bottom - off),
        };
        let long = if matches!(self, Self::Left | Self::Right) {
            canvas.h
        } else {
            canvas.w
        };
        let steps = (long / BLOCK as f64) as usize;
        let value = |(x, y): Point| picture.between(x, y);
        let sides: Vec<(Point, f32, f32)> = (0..steps)
            .map(|step| (step as f64 + 0.5) * BLOCK as f64)
            .filter_map(|along| {
                Some((
                    place(along, 0.0),
                    value(place(along, OFF))?,
                    value(place(along, -OFF))?,
                ))
            })
            .collect();
        let mut ground: Vec<f32> = sides.iter().map(|(_, _, beyond)| *beyond).collect();
        ground.sort_unstable_by(f32::total_cmp);
        let ground = *ground.get(ground.len() / 2)?;
        let seen: Vec<Point> = sides
            .iter()
            .filter(|(_, within, beyond)| {
                (beyond - ground).abs() < 6.0 && (within - beyond).abs() > EDGE
            })
            .map(|(at, _, _)| *at)
            .collect();
        (seen.len() >= LEAST && seen.len() as f64 >= steps as f64 * EDGES_SEEN).then_some(seen)
    }
}

struct Block {
    shows: bool,
    changed: bool,
}

struct Blocks {
    across: usize,
    all: Vec<Block>,
}

impl Blocks {
    /// Compare block by block what both pictures have at the same place.
    fn compare(old: &Gray, new: &Gray) -> Self {
        let (across, down) = (old.width.div_ceil(BLOCK), old.height.div_ceil(BLOCK));
        let mut all = Vec::with_capacity(across * down);
        for row in 0..down {
            for column in 0..across {
                let (mut edges, mut off, mut count) = (0, 0.0, 0);
                for y in row * BLOCK..((row + 1) * BLOCK).min(old.height) {
                    for x in column * BLOCK..((column + 1) * BLOCK).min(old.width) {
                        edges += usize::from(old.edge(x, y) >= EDGE);
                        off += match new.get(x, y) {
                            Some(value) => (value - old.data[y * old.width + x]).abs(),
                            None => 255.0,
                        };
                        count += 1;
                    }
                }
                all.push(Block {
                    shows: edges >= EDGES,
                    changed: off / count.max(1) as f32 > BLOCK_CHANGED,
                });
            }
        }
        Self { across, all }
    }

    /// Whether an upright and a level edge of `canvas` are in the picture
    /// `old` and are still there. One of them alone can slide along itself.
    fn keep_edges(&self, canvas: &Canvas, old: &Gray) -> bool {
        let kept = |side: Side| {
            side.seen(canvas, old).is_some_and(|places| {
                let same = places
                    .iter()
                    .filter(|at| self.at(**at).is_some_and(|block| !block.changed))
                    .count();
                same as f64 >= places.len() as f64 * EDGES_KEPT
            })
        };
        (kept(Side::Left) || kept(Side::Right)) && (kept(Side::Top) || kept(Side::Bottom))
    }

    /// Whether `canvas` showed next to nothing within its edges.
    fn show_little(&self, canvas: &Canvas) -> bool {
        let within = |(x, y): Point| {
            let edge = BLOCK as f64;
            x > canvas.x + edge
                && y > canvas.y + edge
                && x < canvas.x + canvas.w - edge
                && y < canvas.y + canvas.h - edge
        };
        let shown = (0..self.all.len()).filter(|index| self.all[*index].shows && within(self.centre(*index)));
        shown.count() < FEWEST_SHOWN
    }

    /// Whether most of what the window showed outside `region` is still
    /// there.
    fn keep_most(&self, region: &Region) -> bool {
        let outside = (0..self.all.len()).filter(|index| !region.has(self.centre(*index)));
        let shown: Vec<&Block> = outside
            .map(|index| &self.all[index])
            .filter(|block| block.shows)
            .collect();
        let kept = shown.iter().filter(|block| !block.changed).count();
        kept as f64 >= shown.len() as f64 * KEPT
    }

    /// Whether what `region` shows is still there in each part of it. When
    /// the canvas moves, the parts that show it all change.
    fn stay_everywhere(&self, region: &Region) -> bool {
        let wide = self.across.div_ceil(PART);
        let mut parts = vec![(0, 0); wide * self.all.len().div_ceil(self.across * PART)];
        let (mut inside, mut shown, mut kept, mut changed) = (0, 0, 0, 0);
        for (index, block) in self.all.iter().enumerate() {
            if !region.has(self.centre(index)) {
                continue;
            }
            inside += 1;
            changed += i32::from(block.changed);
            if block.shows {
                let part = index / self.across / PART * wide + index % self.across / PART;
                let stays = usize::from(!block.changed);
                (shown, kept) = (shown + 1, kept + stays);
                parts[part] = (parts[part].0 + 1, parts[part].1 + stays);
            }
        }
        let tell: Vec<_> = parts.iter().filter(|(shown, _)| *shown >= PART_SHOWN).collect();
        let gone = tell
            .iter()
            .filter(|(shown, kept)| (*kept as f64) < *shown as f64 * PART_KEPT)
            .count();
        let filled = shown as f64 >= f64::from(inside) * FILLED;
        let most = if filled { MOST_CHANGED } else { EMPTY_CHANGED };
        shown >= FEWEST_SHOWN
            && f64::from(changed) <= f64::from(inside) * most
            && kept as f64 >= shown as f64 * KEPT
            && gone <= if filled { tell.len() / PARTS_COVERED } else { 0 }
    }

    fn centre(&self, index: usize) -> Point {
        let half = BLOCK as f64 / 2.0;
        (
            (index % self.across * BLOCK) as f64 + half,
            (index / self.across * BLOCK) as f64 + half,
        )
    }

    fn at(&self, (x, y): Point) -> Option<&Block> {
        if x < 0.0 || y < 0.0 || x as usize / BLOCK >= self.across {
            return None;
        }
        self.all
            .get(y as usize / BLOCK * self.across + x as usize / BLOCK)
    }
}

/// A picture's brightness, 0 to 255.
#[derive(Clone)]
struct Gray {
    width: usize,
    height: usize,
    data: Vec<f32>,
}

impl Gray {
    fn of(picture: &RgbImage) -> Self {
        let data = picture.pixels().map(|pixel| {
            let [r, g, b] = pixel.0.map(f32::from);
            0.3 * r + 0.55 * g + 0.15 * b
        });
        Self {
            width: picture.width() as usize,
            height: picture.height() as usize,
            data: data.collect(),
        }
    }

    fn get(&self, x: usize, y: usize) -> Option<f32> {
        (x < self.width && y < self.height).then(|| self.data[y * self.width + x])
    }

    fn near(&self, x: isize, y: isize) -> f32 {
        let x = x.clamp(0, self.width as isize - 1) as usize;
        let y = y.clamp(0, self.height as isize - 1) as usize;
        self.data[y * self.width + x]
    }

    fn slope(&self, x: usize, y: usize) -> (f32, f32) {
        let (x, y) = (x as isize, y as isize);
        (
            self.near(x + 1, y) - self.near(x - 1, y),
            self.near(x, y + 1) - self.near(x, y - 1),
        )
    }

    fn edge(&self, x: usize, y: usize) -> f32 {
        let (dx, dy) = self.slope(x, y);
        dx.hypot(dy)
    }

    /// The brightness between pixels; `None` outside.
    fn between(&self, x: f64, y: f64) -> Option<f32> {
        if x < 0.0 || y < 0.0 || x > (self.width - 1) as f64 || y > (self.height - 1) as f64 {
            return None;
        }
        let (left, top) = (x.floor() as isize, y.floor() as isize);
        let (fx, fy) = ((x - x.floor()) as f32, (y - y.floor()) as f32);
        let upper = self.near(left, top) * (1.0 - fx) + self.near(left + 1, top) * fx;
        let lower = self.near(left, top + 1) * (1.0 - fx) + self.near(left + 1, top + 1) * fx;
        Some(upper * (1.0 - fy) + lower * fy)
    }

    /// Each pixel as the average of those up to `reach` away.
    fn averaged(&self, reach: usize) -> Self {
        let along = |count: usize, get: &dyn Fn(usize) -> f32, out: &mut dyn FnMut(usize, f32)| {
            let mut sum: f32 = (0..reach.min(count)).map(get).sum();
            for index in 0..count {
                sum += if index + reach < count {
                    get(index + reach)
                } else {
                    0.0
                };
                sum -= if index > reach {
                    get(index - reach - 1)
                } else {
                    0.0
                };
                let covered = (index + reach).min(count - 1) - index.saturating_sub(reach) + 1;
                // Sums of whole numbers stay exact enough; never below 0.
                out(index, (sum / covered as f32).max(0.0));
            }
        };
        let mut rows = self.clone();
        for y in 0..self.height {
            let start = y * self.width;
            along(self.width, &|x| self.data[start + x], &mut |x, value| {
                rows.data[start + x] = value
            });
        }
        let mut all = rows.clone();
        for x in 0..self.width {
            along(
                self.height,
                &|y| rows.data[y * self.width + x],
                &mut |y, value| all.data[y * self.width + x] = value,
            );
        }
        all
    }

    /// The picture at `share` of its size, from 0 to 1, each pixel the
    /// average of those it covers.
    fn shrunk(&self, share: f64) -> Self {
        if share >= 1.0 {
            return self.clone();
        }
        let width = ((self.width as f64 * share).round() as usize).max(1);
        let height = ((self.height as f64 * share).round() as usize).max(1);
        let across = shares(self.width, width);
        let down = shares(self.height, height);
        let mut rows = vec![0.0; width * self.height];
        for y in 0..self.height {
            let row = &self.data[y * self.width..(y + 1) * self.width];
            for (x, (first, weights)) in across.iter().enumerate() {
                rows[y * width + x] = weights
                    .iter()
                    .zip(&row[*first..])
                    .map(|(weight, value)| weight * value)
                    .sum();
            }
        }
        let mut data = vec![0.0; width * height];
        for (y, (first, weights)) in down.iter().enumerate() {
            for (weight, from) in weights.iter().zip(*first..) {
                for x in 0..width {
                    data[y * width + x] += weight * rows[from * width + x];
                }
            }
        }
        Self {
            width,
            height,
            data,
        }
    }
}

/// For each of `to` pixels, the first of `from` it covers and their weights.
fn shares(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let step = from as f64 / to as f64;
    (0..to)
        .map(|index| {
            let (start, end) = (
                index as f64 * step,
                ((index + 1) as f64 * step).min(from as f64),
            );
            let first = (start as usize).min(from - 1);
            let last = (end.ceil() as usize).clamp(first + 1, from);
            let weights = (first..last)
                .map(|pixel| {
                    ((end.min((pixel + 1) as f64) - start.max(pixel as f64)).max(0.0)
                        / (end - start)) as f32
                })
                .collect();
            (first, weights)
        })
        .collect()
}

/// A place in the old picture, in its pixels, and its brightness there.
#[derive(Clone, Copy)]
struct Sample {
    at: Point,
    value: f32,
    /// The part of the canvas it is in.
    cell: usize,
}

/// The canvas is compared in so many parts along each side, and in fewer at
/// first.
const CELLS: usize = 12;
const PARTS: usize = 4;
/// The least likeness of a place worth a closer look.
const HOPEFUL: f32 = 0.3;

/// Up to about `most` places on both sides of the clearest edges in
/// `region`, spread over it. `picture` is the old one at `share` of its size.
fn samples(
    picture: &Gray,
    share: f64,
    region: &Region,
    fixed: &dyn Fn(Point) -> bool,
    most: usize,
) -> Vec<Sample> {
    let across = (region.right - region.left).max(1.0) / CELLS as f64;
    let down = (region.bottom - region.top).max(1.0) / CELLS as f64;
    let mut cells: Vec<Vec<(f32, usize, usize)>> = vec![Vec::new(); CELLS * CELLS];
    let range = |from: f64, to: f64, most: usize| {
        (from * share) as usize..((to * share).ceil() as usize).min(most)
    };
    for y in range(region.top, region.bottom, picture.height) {
        for x in range(region.left, region.right, picture.width) {
            let edge = picture.edge(x, y);
            let at = ((x as f64 + 0.5) / share, (y as f64 + 0.5) / share);
            if edge < EDGE || !region.has(at) || fixed(at) {
                continue;
            }
            let column = (((at.0 - region.left) / across) as usize).min(CELLS - 1);
            let row = (((at.1 - region.top) / down) as usize).min(CELLS - 1);
            cells[row * CELLS + column].push((edge, x, y));
        }
    }
    let filled = cells.iter().filter(|cell| !cell.is_empty()).count().max(1);
    let each = (most / 2 / filled).max(2);
    let mut samples = Vec::with_capacity(most + CELLS);
    for (index, cell) in cells.iter_mut().enumerate() {
        cell.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        // Not all from the one strongest edge.
        let step = (cell.len() / each / 2).max(1);
        for (_, x, y) in cell.iter().step_by(step).take(each) {
            let (dx, dy) = picture.slope(*x, *y);
            let long = dx.hypot(dy).max(1e-6);
            for side in [-1.0, 1.0] {
                let (sx, sy) = (
                    *x as f64 + f64::from(dx / long) * side,
                    *y as f64 + f64::from(dy / long) * side,
                );
                if let Some(value) = picture.between(sx, sy) {
                    samples.push(Sample {
                        at: ((sx + 0.5) / share, (sy + 0.5) / share),
                        value,
                        cell: index,
                    });
                }
            }
        }
    }
    samples
}

/// The share of the parts that may differ. A canvas that shows nothing but
/// its edges is only found by all of them.
fn covered(samples: &[Sample]) -> f64 {
    let edge = |line: usize| line == 0 || line == CELLS - 1;
    let bare = samples
        .iter()
        .all(|sample| edge(sample.cell / CELLS) || edge(sample.cell % CELLS));
    if bare { 0.0 } else { COVERED }
}

/// How alike the values are, from -1 to 1, when there are enough of them.
#[derive(Clone, Copy, Default)]
struct Alike {
    /// The sum of the differences.
    off: f64,
    count: f64,
    a: f64,
    b: f64,
    aa: f64,
    bb: f64,
    ab: f64,
}

impl Alike {
    fn add(&mut self, a: f32, b: f32) {
        let (a, b) = (f64::from(a), f64::from(b));
        self.count += 1.0;
        self.off += (a - b).abs();
        self.a += a;
        self.b += b;
        self.aa += a * a;
        self.bb += b * b;
        self.ab += a * b;
    }

    fn join(&mut self, other: &Self) {
        self.count += other.count;
        self.off += other.off;
        self.a += other.a;
        self.b += other.b;
        self.aa += other.aa;
        self.bb += other.bb;
        self.ab += other.ab;
    }

    /// All `parts` but the `covered` share of them that differs most.
    fn of_most(parts: &mut Vec<Self>, covered: f64) -> Self {
        parts.retain(|part| part.count > 0.0);
        parts.sort_unstable_by(|a, b| (a.off / a.count).total_cmp(&(b.off / b.count)));
        let most = (parts.len() as f64 * (1.0 - covered)).ceil() as usize;
        let mut all = Self::default();
        parts.iter().take(most).for_each(|part| all.join(part));
        all
    }

    fn score(&self) -> f32 {
        /// The least variance of a place that shows something.
        const FLAT: f64 = 40.0;
        let spread = |sum: f64, squares: f64| squares - sum * sum / self.count;
        let (a, b) = (spread(self.a, self.aa), spread(self.b, self.bb));
        if a.min(b) < FLAT * self.count {
            return 0.0;
        }
        ((self.ab - self.a * self.b / self.count) / (a * b).sqrt()) as f32
    }
}

/// The view that puts what `old` shows in `region` where `new` shows it.
fn search(
    old: &Gray,
    new: &Gray,
    region: &Region,
    fixed: &(dyn Fn(Point) -> bool + Sync),
) -> Option<View> {
    let coarse = (COARSE as f64 / old.width.max(old.height) as f64).min(1.0);
    let most = (FARTHEST.ln() / ZOOM_STEP.ln()) as i32;
    let zooms: Vec<f64> = (-most..=most).map(|step| ZOOM_STEP.powi(step)).collect();
    let threads = std::thread::available_parallelism()
        .map_or(2, usize::from)
        .clamp(1, 6);
    let mut places: Vec<(f32, View)> = std::thread::scope(|scope| {
        let zooms = &zooms;
        let work = (0..threads.min(zooms.len())).map(|thread| {
            scope.spawn(move || {
                let mine = zooms.iter().skip(thread).step_by(threads);
                mine.flat_map(|zoom| slide(old, new, region, fixed, coarse, *zoom))
                    .collect::<Vec<_>>()
            })
        });
        let work: Vec<_> = work.collect();
        work.into_iter()
            .flat_map(|thread| thread.join().unwrap_or_default())
            .collect()
    });
    places.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    // The best few places that differ, each made exact. A small canvas looks
    // like more places than a large one, so each size has its own few.
    let size = |view: &View| view.scale.log2().floor() as i32;
    let mut distinct: Vec<View> = Vec::new();
    for (_, view) in places {
        if distinct
            .iter()
            .filter(|known| size(known) == size(&view))
            .count()
            < EACH_SIZE
            && !distinct.iter().any(|known| known.like(&view, region))
        {
            distinct.push(view);
        }
    }
    let mut exact: Vec<(Likeness, View)> = std::thread::scope(|scope| {
        let distinct = &distinct;
        let work = (0..threads.min(distinct.len())).map(|thread| {
            scope.spawn(move || {
                let mine = distinct.iter().skip(thread).step_by(threads);
                mine.filter_map(|view| refine(old, new, region, fixed, coarse, *view))
                    .collect::<Vec<_>>()
            })
        });
        let work: Vec<_> = work.collect();
        work.into_iter()
            .flat_map(|thread| thread.join().unwrap_or_default())
            .collect()
    });
    // Alike enough comes before showing more.
    exact.sort_unstable_by(|a, b| {
        (b.0.alike >= ALIKE)
            .cmp(&(a.0.alike >= ALIKE))
            .then(b.0.score.total_cmp(&a.0.score))
    });
    let (best, view) = *exact.first()?;
    let rival = exact.iter().skip(1).any(|(other, there)| {
        !there.like(&view, region)
            && best.alike - other.alike < UNLIKE
            && best.score - other.score < CLEAR
    });
    (best.alike >= ALIKE && !rival).then_some(view)
}

/// The best places of the canvas `zoom` times as large, at every shift of
/// two small pictures in which it has the same size.
fn slide(
    old: &Gray,
    new: &Gray,
    region: &Region,
    fixed: &dyn Fn(Point) -> bool,
    coarse: f64,
    zoom: f64,
) -> Vec<(f32, View)> {
    let (old_share, new_share) = if zoom >= 1.0 {
        (coarse, coarse / zoom)
    } else {
        (coarse * zoom, coarse)
    };
    let points = samples(&old.shrunk(old_share), old_share, region, fixed, 260);
    if points.len() < FEWEST {
        return Vec::new();
    }
    let covered = covered(&points);
    let small = new.shrunk(new_share);
    let points: Vec<(i32, i32, f32, usize)> = points
        .iter()
        .map(|point| {
            let part =
                point.cell / CELLS * PARTS / CELLS * PARTS + point.cell % CELLS * PARTS / CELLS;
            (
                (point.at.0 * old_share).floor() as i32,
                (point.at.1 * old_share).floor() as i32,
                point.value,
                part,
            )
        })
        .collect();
    let hidden: Vec<bool> = (0..small.width * small.height)
        .map(|index| {
            let at = (
                (index % small.width) as f64 + 0.5,
                (index / small.width) as f64 + 0.5,
            );
            fixed((at.0 / new_share, at.1 / new_share))
        })
        .collect();
    let bounds = |values: &mut dyn Iterator<Item = i32>| {
        values.fold((i32::MAX, i32::MIN), |(a, b), v| (a.min(v), b.max(v)))
    };
    let (left, right) = bounds(&mut points.iter().map(|point| point.0));
    let (top, bottom) = bounds(&mut points.iter().map(|point| point.1));
    let (width, height) = (small.width as i32, small.height as i32);
    let needed = (points.len() / LEAST_SEEN).max(FEWEST / 2);
    let mut best: Vec<(f32, View)> = Vec::new();
    for dy in -bottom..height - top {
        for dx in -right..width - left {
            let seen = points.iter().filter_map(|(x, y, value, part)| {
                let (x, y) = (x + dx, y + dy);
                if x < 0 || y < 0 || x >= width || y >= height {
                    return None;
                }
                let index = (y * width + x) as usize;
                (!hidden[index]).then(|| (*value, small.data[index], *part))
            });
            let mut alike = Alike::default();
            seen.clone().for_each(|(a, b, _)| alike.add(a, b));
            if (alike.count as usize) < needed || alike.score() < HOPEFUL {
                continue;
            }
            let mut parts = vec![Alike::default(); PARTS * PARTS];
            seen.for_each(|(a, b, part)| parts[part].add(a, b));
            let most = Alike::of_most(&mut parts, covered);
            // A place that shows more of the canvas counts more.
            let score = (most.score() + alike.score()) / 2.0
                * (1.0 - UNSEEN * (1.0 - alike.count as f32 / points.len() as f32));
            if score > 0.45
                && best
                    .last()
                    .is_none_or(|(least, _)| best.len() < 6 || score > *least)
            {
                let view = View {
                    scale: zoom,
                    anchor: (0.0, 0.0),
                    to: (f64::from(dx) / new_share, f64::from(dy) / new_share),
                };
                // One of several shifts beside each other is enough.
                let near = |other: &View| {
                    (other.to.0 - view.to.0)
                        .abs()
                        .max((other.to.1 - view.to.1).abs())
                        <= 3.0 / new_share
                };
                match best.iter().position(|(_, other)| near(other)) {
                    Some(index) if best[index].0 >= score => continue,
                    Some(index) => _ = best.remove(index),
                    None => {}
                }
                best.push((score, view));
                best.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
                best.truncate(6);
            }
        }
    }
    best
}

/// How alike the canvas and a place are, and the same with less for a place
/// that shows little of it.
#[derive(Clone, Copy, Debug)]
struct Likeness {
    alike: f32,
    score: f32,
}

/// `view` made exact: at finer and finer pictures, the zoom and shift that
/// look most alike. Returns how alike the canvas is there at full size.
fn refine(
    old: &Gray,
    new: &Gray,
    region: &Region,
    fixed: &dyn Fn(Point) -> bool,
    coarse: f64,
    mut view: View,
) -> Option<(Likeness, View)> {
    // Around the middle of the canvas, zoom and shift do not depend on each
    // other.
    let middle = (
        (region.left + region.right) / 2.0,
        (region.top + region.bottom) / 2.0,
    );
    view = View {
        scale: view.scale,
        anchor: middle,
        to: view.apply(middle),
    };
    let wide = (region.right - region.left).max(region.bottom - region.top);
    let mut share = coarse;
    loop {
        share = (share * 2.0).min(1.0);
        let (old_share, new_share) = if view.scale >= 1.0 {
            (share, share / view.scale)
        } else {
            (share * view.scale, share)
        };
        let points = samples(&old.shrunk(old_share), old_share, region, fixed, 900);
        if points.len() < FEWEST {
            return None;
        }
        let covered = covered(&points);
        let small = new.shrunk(new_share);
        let (sx, sy) = (
            small.width as f64 / new.width as f64,
            small.height as f64 / new.height as f64,
        );
        let look = |view: &View| {
            let mut parts = vec![Alike::default(); CELLS * CELLS];
            for point in &points {
                let at = view.apply(point.at);
                if fixed(at) {
                    continue;
                }
                if let Some(value) = small.between(at.0 * sx - 0.5, at.1 * sy - 0.5) {
                    parts[point.cell].add(point.value, value);
                }
            }
            let seen: f64 = parts.iter().map(|part| part.count).sum();
            let spread = parts.iter().filter(|part| part.count > 0.0).count();
            if (seen as usize) < FEWEST.max(points.len() / LEAST_SEEN) || spread < FEWEST_PARTS {
                return Likeness {
                    alike: 0.0,
                    score: -1.0,
                };
            }
            let mut all = Alike::default();
            parts.iter().for_each(|part| all.join(part));
            let alike = Alike::of_most(&mut parts, covered).score();
            // A place where all of it fits, and that shows more of the canvas,
            // counts more.
            let score = (alike + all.score()) / 2.0;
            Likeness {
                alike,
                score: score * (1.0 - UNSEEN * (1.0 - seen as f32 / points.len() as f32)),
            }
        };
        let mut score = look(&view);
        // One pixel of the pictures compared, and the zoom that moves the
        // canvas's edge by as much.
        let mut shift = 2.0 / new_share;
        let mut turn = 4.0 / (wide * old_share);
        while shift > 0.12 / new_share {
            let mut better = false;
            let mut now = view;
            let mut attempt = |next: View, better: &mut bool| {
                let there = look(&next);
                if there.score > score.score {
                    (score, view, *better) = (there, next, true);
                }
                view
            };
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                now = attempt(
                    View {
                        to: (now.to.0 + dx * shift, now.to.1 + dy * shift),
                        ..now
                    },
                    &mut better,
                );
            }
            for times in [1.0 + turn, 1.0 - turn] {
                now = attempt(now.grown(times, middle), &mut better);
            }
            // With only two edges in view, the size changes from their corner.
            if !better {
                for (pivot, times) in region
                    .corners()
                    .iter()
                    .flat_map(|corner| [(corner, 1.0 + turn), (corner, 1.0 - turn)])
                {
                    now = attempt(now.grown(times, *pivot), &mut better);
                }
            }
            if !better {
                (shift, turn) = (shift / 2.0, turn / 2.0);
            }
        }
        if share >= 1.0 {
            return Some((score, view));
        }
    }
}

#[cfg(test)]
mod tests {
    use dsh_prelude::serde_json::json;
    use image::Rgb;

    use super::*;

    const UNITS: (f64, f64) = (1600.0, 1200.0);

    /// A made-up painting: what it shows at a place in its own units.
    fn painting(x: f64, y: f64) -> [f64; 3] {
        let mut color = [235.0, 228.0, 210.0];
        // Strokes and shapes at irregular places.
        let mut seed = 7_u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            f64::from(seed >> 16 & 0x7fff) / 32_767.0
        };
        for _ in 0..34 {
            let (cx, cy, r, bend) = (
                next() * UNITS.0,
                next() * UNITS.1,
                20.0 + next() * 150.0,
                next() * 3.0,
            );
            let paint = [next() * 255.0, next() * 255.0, next() * 255.0];
            let (dx, dy) = (x - cx, (y - cy) * (0.6 + bend / 3.0));
            if dx.hypot(dy) < r {
                color = paint;
            }
        }
        color
    }

    fn blank(_: f64, _: f64) -> [f64; 3] {
        [250.0; 3]
    }

    /// A sky with stars over hills, as a page paints it in one go.
    fn night(x: f64, y: f64) -> [f64; 3] {
        let star = (x as usize / 7 * 31 + y as usize / 5 * 17) % 53 == 0;
        let hill = 800.0 + (x / 90.0).sin() * 120.0 + (x / 37.0).cos() * 40.0;
        let down = y / UNITS.1;
        match (y > hill, star) {
            (true, _) => [18.0 + down * 20.0, 40.0, 60.0],
            (false, true) => [240.0, 235.0, 215.0],
            (false, false) => [20.0 + down * 210.0, 40.0 + down * 150.0, 70.0 + down * 90.0],
        }
    }

    /// A painting program's window with the canvas at `canvas`: tools on the
    /// left, panels on the right, a bar at the top.
    fn window(canvas: &Canvas, art: &dyn Fn(f64, f64) -> [f64; 3], size: (u32, u32)) -> RgbImage {
        let picture = RgbImage::from_fn(size.0, size.1, |x, y| {
            let panel = x < 46 || x >= size.0 - 230 || y < 60;
            if panel {
                let letter = (x / 3 * 7 + y / 4 * 13 + x * y / 97) % 5 == 0 && y % 14 < 8;
                return Rgb(if letter { [205; 3] } else { [52; 3] });
            }
            // Four places in each pixel, as a program smooths what it shows.
            let mut sum = [0.0; 3];
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (cx, cy) = canvas.from_picture((f64::from(x) + ox, f64::from(y) + oy));
                let inside =
                    (0.0..canvas.width).contains(&cx) && (0.0..canvas.height).contains(&cy);
                let color = if inside { art(cx, cy) } else { [83.0; 3] };
                sum.iter_mut()
                    .zip(color)
                    .for_each(|(sum, part)| *sum += part / 4.0);
            }
            Rgb(sum.map(|part| part as u8))
        });
        let jpeg = crate::marks::encode(&picture).unwrap();
        image::load_from_memory(&jpeg).unwrap().to_rgb8()
    }

    fn at(x: f64, y: f64, scale: f64) -> Canvas {
        Canvas {
            x,
            y,
            w: UNITS.0 * scale,
            h: UNITS.1 * scale,
            width: UNITS.0,
            height: UNITS.1,
        }
    }

    /// How far the corners of the window's middle are from where they are.
    fn off(found: &Canvas, is: &Canvas) -> f64 {
        [
            (100.0, 100.0),
            (1000.0, 100.0),
            (100.0, 700.0),
            (1000.0, 700.0),
        ]
        .iter()
        .map(|place| {
            let there = is.in_picture(found.from_picture(*place));
            (there.0 - place.0).hypot(there.1 - place.1)
        })
        .fold(0.0, f64::max)
    }

    const SIZE: (u32, u32) = (1280, 800);

    #[test]
    fn a_canvas_is_found_again_after_zoom_and_scroll() {
        let first = at(180.0, 110.0, 0.5);
        let old = window(&first, &painting, SIZE);
        assert_eq!(Place::new(first, &old).follow(&old, &old), Found::Still);
        for (is, what) in [
            (at(240.0, 60.0, 0.5), "scrolled"),
            (at(-220.0, -190.0, 1.0), "zoomed in"),
            (at(-900.0, -700.0, 1.58), "zoomed far in"),
            (at(330.0, 230.0, 0.25), "zoomed out"),
            (at(150.0, 90.0, 0.5333), "zoomed a little"),
        ] {
            match Place::new(first, &old).follow(&old, &window(&is, &painting, SIZE)) {
                Found::Moved(Place { canvas: found, .. }) => assert!(
                    off(&found, &is) < 1.6,
                    "{what}: {} {found:?}",
                    off(&found, &is)
                ),
                other => panic!("{what}: {other:?}"),
            }
        }
    }

    #[test]
    fn panels_over_a_zoomed_in_canvas_do_not_hold_it() {
        let first = at(-600.0, -420.0, 1.4);
        let old = window(&first, &painting, SIZE);
        let is = at(-760.0, -300.0, 1.4);
        match Place::new(first, &old).follow(&old, &window(&is, &painting, SIZE)) {
            Found::Moved(Place { canvas: found, .. }) => {
                assert!(off(&found, &is) < 1.6, "{found:?}")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_canvas_given_a_few_pixels_off_is_put_on_its_edges() {
        let is = at(180.0, 110.0, 0.5);
        for art in [&painting as &dyn Fn(f64, f64) -> [f64; 3], &blank] {
            let picture = window(&is, art, SIZE);
            let given = Canvas { x: 186.0, y: 104.0, w: 790.0, h: 607.0, ..is };
            let snapped = given.snapped(&picture);
            assert!(off(&snapped, &is) < 1.5, "{snapped:?}");
            assert_eq!(is.snapped(&picture), is);
        }
        // Its edges are not in view: nothing to put it on.
        let near = at(-600.0, -420.0, 1.4);
        assert_eq!(near.snapped(&window(&near, &painting, SIZE)), near);
    }

    #[test]
    fn a_window_of_another_size_still_shows_its_canvas() {
        let first = at(180.0, 110.0, 0.5);
        let old = window(&first, &painting, SIZE);
        let is = at(90.0, 100.0, 0.5);
        match Place::new(first, &old).follow(&old, &window(&is, &painting, (1040, 760))) {
            Found::Moved(Place { canvas: found, .. }) => {
                assert!(off(&found, &is) < 1.6, "{found:?}")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn drawing_on_a_canvas_does_not_move_it() {
        let first = at(180.0, 110.0, 0.5);
        let old = window(&first, &painting, SIZE);
        let drawn = |x: f64, y: f64| {
            if (y - 500.0 - x / 5.0).abs() < 30.0 {
                [20.0; 3]
            } else {
                painting(x, y)
            }
        };
        assert_eq!(
            Place::new(first, &old).follow(&old, &window(&first, &drawn, SIZE)),
            Found::Still
        );
        let empty = window(&first, &blank, SIZE);
        let begun = |x: f64, y: f64| {
            if (y - 500.0 - x / 5.0).abs() < 30.0 {
                [20.0; 3]
            } else {
                blank(x, y)
            }
        };
        assert_eq!(
            Place::new(first, &empty).follow(&empty, &window(&first, &begun, SIZE)),
            Found::Still
        );
    }

    #[test]
    fn a_canvas_a_page_paints_all_over_stays() {
        let first = at(180.0, 110.0, 0.5);
        let dark = |_: f64, _: f64| [40.0, 49.0, 68.0];
        for empty in [&dark as &dyn Fn(f64, f64) -> [f64; 3], &blank] {
            let empty = window(&first, empty, SIZE);
            let painted = window(&first, &night, SIZE);
            assert_eq!(Place::new(first, &empty).follow(&empty, &painted), Found::Still);
            let begun = |x: f64, y: f64| {
                let hill = (y - 640.0 - (x / 70.0).sin() * 90.0).abs() < 14.0;
                if hill { [30.0, 52.0, 74.0] } else { night(x, y) }
            };
            let begun = window(&first, &begun, SIZE);
            assert_eq!(Place::new(first, &empty).follow(&empty, &begun), Found::Still);
        }
    }

    #[test]
    fn an_uncertain_place_is_not_used() {
        let first = at(180.0, 110.0, 0.5);
        let old = window(&first, &painting, SIZE);
        let other = |x: f64, y: f64| painting(UNITS.1 - y, x * 0.7);
        assert_eq!(
            Place::new(first, &old).follow(&old, &window(&first, &other, SIZE)),
            Found::Lost
        );
        // Only blank canvas is in view, before and after.
        let near = at(-3000.0, -2400.0, 4.0);
        let empty = window(&near, &blank, SIZE);
        assert_eq!(
            Place::new(near, &empty).follow(&empty, &window(&at(180.0, 110.0, 0.5), &blank, SIZE)),
            Found::Lost
        );
        assert_eq!(
            Place::new(near, &empty).follow(&empty, &empty),
            Found::Still
        );
    }

    /// A whiteboard's window: a bar of tools at the top, white below it, a
    /// panel at the left when `panel` is set, and `art` drawn on the white.
    fn whiteboard(panel: bool, art: &dyn Fn(f64, f64) -> Option<[f64; 3]>) -> RgbImage {
        let letters = |x: u32, y: u32| (x / 3 * 7 + y / 4 * 13 + x * y / 97) % 5 == 0;
        let picture = RgbImage::from_fn(SIZE.0, SIZE.1, |x, y| {
            let tools = y < 80 || panel && x < 150 && (140..580).contains(&y);
            if tools {
                return Rgb(if letters(x, y) { [60; 3] } else { [225; 3] });
            }
            let color = art(f64::from(x), f64::from(y)).unwrap_or([255.0; 3]);
            Rgb(color.map(|part| part as u8))
        });
        let jpeg = crate::marks::encode(&picture).unwrap();
        image::load_from_memory(&jpeg).unwrap().to_rgb8()
    }

    #[test]
    fn an_empty_part_of_a_whiteboard_stays_while_the_tools_around_it_change() {
        let board = Canvas { x: 340.0, y: 150.0, w: 600.0, h: 600.0, width: 400.0, height: 400.0 };
        let empty = whiteboard(false, &|_, _| None);
        let place = Place::new(board, &empty);
        assert_eq!(place.follow(&empty, &whiteboard(true, &|_, _| None)), Found::Still);
        let filled = |x: f64, y: f64| {
            ((346.0..934.0).contains(&x) && (156.0..744.0).contains(&y)).then_some([26.0, 42.0, 56.0])
        };
        assert_eq!(place.follow(&empty, &whiteboard(true, &filled)), Found::Still);
    }

    /// A whiteboard filled with a painting that begins at `(x, y)`.
    fn filled_board(x: f64, y: f64) -> RgbImage {
        whiteboard(true, &|px, py| Some(painting(px * 1.3 - x + 60.0, py * 1.3 - y)))
    }

    const BOARD: Canvas = Canvas { x: 0.0, y: 0.0, w: 1100.0, h: 760.0, width: 1100.0, height: 760.0 };

    #[test]
    fn a_filled_whiteboard_stays_while_something_beside_it_changes() {
        let old = filled_board(0.0, 0.0);
        let mut new = old.clone();
        // Another title of a tab.
        for (x, y) in (280..360).flat_map(|x| (4..28).map(move |y| (x, y))) {
            new.put_pixel(x, y, Rgb(if x % 5 < 2 { [70; 3] } else { [225; 3] }));
        }
        assert_eq!(Place::new(BOARD, &old).follow(&old, &new), Found::Still);
        // A few pixels are a move, although soft edges change little.
        for by in [2.0, 3.0, 6.0, 40.0] {
            let found = Place::new(BOARD, &old).follow(&old, &filled_board(by * 1.3, 0.0));
            assert_ne!(found, Found::Still, "{by}");
        }
    }

    #[test]
    fn a_shape_drawn_again_in_another_size_is_no_zoom() {
        let head = |size: f64| {
            whiteboard(true, &|x, y| {
                let (dx, dy) = (x - 560.0, y - 330.0);
                let curls = (dx / size / 9.0).sin() * (dy / size / 7.0).cos() > 0.2;
                let inside = dx.hypot(dy) < 130.0 * size;
                let bricks = (x / 26.0 + (y / 14.0).floor() * 0.5).fract() < 0.15 || (y / 14.0).fract() < 0.2;
                let wall = if bricks { [120.0, 90.0, 80.0] } else { painting(x * 1.3 + 60.0, y * 1.3) };
                Some(if inside { [if curls { 60.0 } else { 15.0 }; 3] } else { wall })
            })
        };
        let old = head(1.0);
        assert_eq!(Place::new(BOARD, &old).follow(&old, &head(0.8)), Found::Still);
    }

    #[test]
    fn a_few_strokes_on_a_whiteboard_show_that_it_moved() {
        let strokes = |by: f64| {
            whiteboard(true, &|x, y| {
                let line = |cx: f64, cy: f64| (x - by - cx).abs() < 60.0 && (y - cy - (x - by - cx) / 3.0).abs() < 3.0;
                (line(420.0, 300.0) || line(700.0, 420.0) || line(560.0, 620.0)).then_some([20.0; 3])
            })
        };
        let old = strokes(0.0);
        for by in [5.0, 90.0] {
            assert_ne!(Place::new(BOARD, &old).follow(&old, &strokes(by)), Found::Still, "{by}");
        }
        assert_eq!(Place::new(BOARD, &old).follow(&old, &old), Found::Still);
    }

    #[test]
    fn all_of_the_picture_never_moves_in_it() {
        let (width, height) = (f64::from(SIZE.0), f64::from(SIZE.1));
        let frame = Canvas { x: 0.0, y: 0.0, w: width, h: height, width, height };
        let old = whiteboard(true, &|_, _| None);
        let drawn = |x: f64, y: f64| {
            let art = painting(x * 1.6 - 300.0, y * 1.6 - 200.0);
            ((300.0..1100.0).contains(&x) && y > 120.0).then_some(art)
        };
        let new = whiteboard(true, &drawn);
        let place = Place::new(frame, &old);
        assert_eq!(place.follow(&old, &new), Found::Still);
        assert_eq!(place.follow(&old, &RgbImage::new(900, 700)), Found::Lost);
    }

    #[test]
    fn a_blank_canvas_is_found_by_all_of_its_edges() {
        let first = at(180.0, 110.0, 0.5);
        let empty = window(&first, &blank, SIZE);
        let is = at(150.0, 90.0, 0.42);
        match Place::new(first, &empty).follow(&empty, &window(&is, &blank, SIZE)) {
            Found::Moved(Place { canvas: found, .. }) => {
                assert!(off(&found, &is) < 2.5, "{} {found:?}", off(&found, &is))
            }
            other => panic!("{other:?}"),
        }
        // Two edges do not tell its size.
        let near = window(&at(90.0, 150.0, 0.9), &blank, SIZE);
        assert_eq!(Place::new(first, &empty).follow(&empty, &near), Found::Lost);
    }

    #[test]
    fn a_canvas_is_read_with_its_own_units() {
        let canvas = Canvas::read(&json!({ "x": 10, "y": 20, "w": 400, "h": 300 })).unwrap();
        assert_eq!(
            (canvas.width, canvas.height, canvas.unit()),
            (400.0, 300.0, 1.0)
        );
        for wrong in [
            json!({ "x": 1, "y": 1, "w": 400 }),
            json!({ "x": 1, "y": 1, "w": 0, "h": 3 }),
            json!({ "x": 1, "y": 1, "w": 400, "h": 300, "width": 800 }),
            json!({ "x": 1, "y": 1, "w": 400, "h": 300, "width": 1600, "height": 900 }),
        ] {
            assert!(Canvas::read(&wrong).is_err(), "{wrong}");
        }
    }
}
