// SPDX-License-Identifier: MIT

//! DSH's agent pointer, its glow, and the box beside it that names the
//! current action. Lengths are points unless they are units of the drawing.

use crate::CursorAction;
use crate::session_badge::font;
use std::cell::RefCell;
use std::rc::Rc;
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LineJoin, LinearGradient, Mask, Paint,
    Path, PathBuilder, Pixmap, PixmapPaint, Point, Rect, SpreadMode, Stroke, Transform,
};

/// Points per unit of the pointer's drawing, which is 720 units high.
const UNIT: f32 = 20.0 / 720.0;
/// Outline of the blue body. The white ring and the black edge are strokes of it.
const BODY: &str = "M53.1874 141.401C43.6735 115.131 68.1463 89.2362 94.9106 97.2524L597.414 247.757C627.725 256.836 633.395 297.305 606.746 314.364L419.962 433.929C414.863 437.193 410.643 441.659 407.672 446.934L298.838 640.167C283.31 667.737 242.586 664.36 231.811 634.609L53.1874 141.401Z";
const BODY_RING: f32 = 82.0;
const BODY_EDGE: f32 = 102.0;
/// The outermost point of the rounded tip of the body, which is the hotspot.
const TIP: (f32, f32) = (60.0, 107.0);
const BODY_SHADE: [(f32, f32); 2] = [(271.705, 173.272), (380.884, 647.965)];
const BLUE: [u8; 3] = [0x4d, 0x6b, 0xfe];
const DEEP_BLUE: [u8; 3] = [0x19, 0x35, 0xba];

/// How far the glow reaches past the pointer and the box.
pub const GLOW_REACH: f32 = 8.0;
/// Opacity of the glow where it starts, around the pointer and around the box.
const GLOW: f32 = 0.45;
const BOX_GLOW: f32 = 0.3;
const GLOW_LAYERS: u8 = 12;
/// Part of the glow that stays while no action is shown.
const REST_GLOW: f32 = 0.7;

const BOX_HEIGHT: f32 = 19.0;
const BOX_PADDING: f32 = 8.0;
const BOX_RING: f32 = 1.25;
const BOX_EDGE: f32 = 1.55;
/// Radius of the corner next to the pointer; the others are round.
const NEAR_CORNER: f32 = 4.0;
/// From the hotspot to the box at its lower right.
const BOX_AT: (f32, f32) = (14.0, 14.5);
/// Between the hotspot and a box on the other side of it.
const BOX_GAP: f32 = 5.0;
const FONT_SIZE: f32 = 11.0;
const CAP_HEIGHT: f32 = 0.727;

/// The motion of DSH's changing texts (`ui-prelude/src/morph.rs`): how long a
/// part moves, when old and new ones have faded, and how far they roll.
const MOVE_SECS: f64 = 0.4;
const FADE_PART: f64 = 0.35;
const ROLL: f32 = 0.95 * FONT_SIZE;
/// Each letter starts this much after the one before it.
const STAGGER_SECS: f64 = 0.018;

const LABEL_MIN_SECS: f64 = 1.2;
/// Ends a label whose action never reports its end.
const LABEL_MAX_SECS: f64 = 10.0;
const FADE_IN_SECS: f64 = 0.12;
const FADE_OUT_SECS: f64 = 0.2;

/// What the box says. All end alike, so that the end stays while the
/// beginning rolls. Actions that do not happen at the pointer have none.
fn words(action: CursorAction) -> Option<&'static str> {
    match action {
        CursorAction::Click => Some("Clicking"),
        CursorAction::Drag => Some("Dragging"),
        CursorAction::Scroll => Some("Scrolling"),
        CursorAction::Text => Some("Typing"),
        CursorAction::Key => Some("Pressing"),
        CursorAction::Observe => Some("Looking"),
        CursorAction::Navigate => Some("Browsing"),
        CursorAction::Idle
        | CursorAction::App
        | CursorAction::Transfer
        | CursorAction::Record
        | CursorAction::System => None,
    }
}

fn ease(t: f64) -> f32 {
    if t >= 1.0 {
        1.0
    } else {
        1.0 - 2.0_f32.powf(-10.0 * t.max(0.0) as f32)
    }
}

/// Place in the text's line, distance below it, and opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    x: f32,
    y: f32,
    alpha: f32,
}

#[derive(Debug, Clone)]
struct Letter {
    ch: char,
    from: Pose,
    to: Pose,
    /// Below zero until its turn comes.
    secs: f64,
}

impl Letter {
    fn now(&self) -> Pose {
        let t = self.secs / MOVE_SECS;
        let (way, fade) = (ease(t), (t / FADE_PART).clamp(0.0, 1.0) as f32);
        Pose {
            x: self.from.x + (self.to.x - self.from.x) * way,
            y: self.from.y + (self.to.y - self.from.y) * way,
            alpha: self.from.alpha + (self.to.alpha - self.from.alpha) * fade,
        }
    }
}

/// One line of text whose letters roll up to the next value.
#[derive(Debug, Clone, Default)]
struct Rolling {
    text: &'static str,
    letters: Vec<Letter>,
    leaving: Vec<Letter>,
    from_width: f32,
    width: f32,
    secs: f64,
}

impl Rolling {
    fn set(&mut self, text: &'static str) {
        if text == self.text {
            return;
        }
        let Some(font) = font() else { return };
        let kept = text
            .chars()
            .rev()
            .zip(self.text.chars().rev())
            .take_while(|(new, old)| new == old)
            .count();
        let old = std::mem::take(&mut self.letters);
        let (gone, stays) = old.split_at(old.len() - kept);
        self.leaving
            .extend(gone.iter().enumerate().map(|(index, letter)| {
                let from = letter.now();
                let to = Pose {
                    y: -ROLL,
                    alpha: 0.0,
                    ..from
                };
                Letter {
                    ch: letter.ch,
                    from,
                    to,
                    secs: -STAGGER_SECS * index as f64,
                }
            }));
        let fresh = text.chars().count() - kept;
        let mut x = 0.0;
        for (index, ch) in text.chars().enumerate() {
            let to = Pose {
                x,
                y: 0.0,
                alpha: 1.0,
            };
            let (from, secs) = match index.checked_sub(fresh) {
                Some(kept) => (stays[kept].now(), 0.0),
                None => (
                    Pose {
                        y: ROLL,
                        alpha: 0.0,
                        ..to
                    },
                    -STAGGER_SECS * index as f64,
                ),
            };
            self.letters.push(Letter { ch, from, to, secs });
            x += font.metrics(ch, FONT_SIZE).advance_width;
        }
        (self.from_width, self.width, self.secs, self.text) = (self.shown_width(), x, 0.0, text);
    }

    fn shown_width(&self) -> f32 {
        self.from_width + (self.width - self.from_width) * ease(self.secs / MOVE_SECS)
    }

    fn tick(&mut self, dt: f64) {
        self.secs += dt;
        for letter in self.letters.iter_mut().chain(&mut self.leaving) {
            letter.secs += dt;
        }
        self.leaving
            .retain(|letter| letter.secs < MOVE_SECS * FADE_PART);
    }

    fn settled(&self) -> bool {
        self.leaving.is_empty() && self.letters.iter().all(|letter| letter.secs >= MOVE_SECS)
    }
}

/// The box of one cursor. A text stays long enough to be read, also when the
/// action took a few milliseconds.
#[derive(Debug, Clone, Default)]
pub struct ActionLabel {
    action: Option<CursorAction>,
    /// A look that began while another action was shown.
    next: Option<CursorAction>,
    text: Rolling,
    secs: f64,
    ended: bool,
    presence: f64,
}

impl ActionLabel {
    pub(crate) fn begin(&mut self, action: CursorAction) {
        if words(action).is_none() {
            return;
        }
        // A look follows nearly every action and would replace its name at once.
        if action == CursorAction::Observe && self.live() {
            self.next = Some(action);
        } else {
            self.show(action);
        }
    }

    pub(crate) fn end(&mut self, action: CursorAction) {
        if self.next == Some(action) {
            self.next = None;
        } else {
            self.ended |= self.action == Some(action);
        }
    }

    fn show(&mut self, action: CursorAction) {
        self.text.set(words(action).unwrap_or_default());
        (self.action, self.next, self.secs, self.ended) = (Some(action), None, 0.0, false);
    }

    fn live(&self) -> bool {
        self.action.is_some()
            && self.secs
                < if self.ended {
                    LABEL_MIN_SECS
                } else {
                    LABEL_MAX_SECS
                }
    }

    pub(crate) fn tick(&mut self, dt: f64, reduced_motion: bool) {
        if self.action.is_none() {
            return;
        }
        self.secs += dt;
        if let Some(next) = self.next.filter(|_| self.secs >= LABEL_MIN_SECS) {
            self.show(next);
        }
        let live = self.live();
        let step = if live {
            dt / FADE_IN_SECS
        } else {
            -dt / FADE_OUT_SECS
        };
        if reduced_motion {
            self.presence = f64::from(u8::from(live));
            self.text.tick(60.0);
        } else {
            self.presence = (self.presence + step).clamp(0.0, 1.0);
            self.text.tick(dt);
        }
        if !live && self.presence == 0.0 {
            *self = Self::default();
        }
    }

    pub(crate) fn needs_frame_tick(&self) -> bool {
        self.action.is_some()
    }

    /// How strongly the pointer glows.
    pub(crate) fn glow(&self) -> f32 {
        REST_GLOW + (1.0 - REST_GLOW) * self.presence as f32
    }

    /// Where the box goes for a hotspot at `tip`: at its lower right, on the
    /// other side where that would leave the `clip` area.
    pub(crate) fn layout(
        &self,
        tip: (f32, f32),
        scale: f32,
        clip: (f32, f32),
    ) -> Option<LabelLayout> {
        if self.presence <= 0.0 {
            return None;
        }
        // It opens out of the pointer and goes back to it.
        let away = 3.0 * (self.presence as f32 - 1.0);
        let edge = BOX_EDGE;
        let place = |tip: f32, at: f32, full: f32, now: f32, end: f32| {
            let (tip, end) = (tip / scale, end / scale);
            let flipped = tip + at + full + edge > end;
            let start = if flipped {
                tip - BOX_GAP - away - full
            } else {
                tip + at + away
            };
            let start = start.min(end - full - edge).max(edge);
            (
                start,
                if flipped { start + full - now } else { start },
                flipped,
            )
        };
        let now = self.text.shown_width() + 2.0 * BOX_PADDING;
        let full = now.max(self.text.width + 2.0 * BOX_PADDING);
        let (start, x, left) = place(tip.0, BOX_AT.0, full, now, clip.0);
        let (_, y, above) = place(tip.1, BOX_AT.1, BOX_HEIGHT, BOX_HEIGHT, clip.1);
        let settled = self.presence >= 1.0 && self.text.settled();
        // Straight edges are sharp on whole pixels.
        let [x, y, start] = [x, y, start].map(|at| {
            if settled {
                (at * scale).round() / scale
            } else {
                at
            }
        });
        Some(LabelLayout {
            text: self.text.text,
            letters: self
                .text
                .leaving
                .iter()
                .chain(&self.text.letters)
                .map(|l| (l.ch, l.now()))
                .collect(),
            body: Rect::from_xywh(x, y, now, BOX_HEIGHT)?,
            room: Rect::from_xywh(start, y, full, BOX_HEIGHT)?,
            near: usize::from(left) + 2 * usize::from(above),
            scale,
            presence: self.presence as f32,
            settled,
        })
    }
}

/// Tells settled boxes that look the same: text, scale, near corner and size.
type LabelKey = (&'static str, f32, usize, [u32; 2]);

pub struct LabelLayout {
    text: &'static str,
    letters: Vec<(char, Pose)>,
    body: Rect,
    /// The box when its width has settled.
    room: Rect,
    /// The corner next to the pointer: 1 is a right one, 2 a lower one.
    near: usize,
    scale: f32,
    presence: f32,
    settled: bool,
}

impl LabelLayout {
    pub fn text(&self) -> &'static str {
        self.text
    }

    /// The box without its glow, in the pixels of its layout.
    pub fn area(&self) -> Rect {
        scaled(grown(self.body, BOX_EDGE), self.scale)
    }

    /// Everything the box paints until its text has settled, in the pixels of
    /// its layout. A surface of this size places the box as a whole screen does.
    pub fn bounds(&self) -> Rect {
        scaled(grown(self.room, BOX_EDGE + GLOW_REACH), self.scale)
    }

    pub(crate) fn paint(&self, target: &mut Pixmap, alpha: f32) {
        thread_local!(static LAST: RefCell<Option<(LabelKey, Pixmap)>> = const { RefCell::new(None) });
        let bounds = self.bounds();
        let (left, top) = (bounds.left().floor() - 1.0, bounds.top().floor() - 1.0);
        let size = [
            bounds.right().ceil() + 1.0 - left,
            bounds.bottom().ceil() + 1.0 - top,
        ]
        .map(|side| side as u32);
        let paint = PixmapPaint {
            opacity: alpha * self.presence,
            ..Default::default()
        };
        let mut show = |picture: &Pixmap| {
            target.draw_pixmap(
                left as i32,
                top as i32,
                picture.as_ref(),
                &paint,
                Transform::identity(),
                None,
            );
        };
        if !self.settled {
            if let Some(picture) = self.draw(left, top, size) {
                show(&picture);
            }
            return;
        }
        let key = (self.text, self.scale, self.near, size);
        LAST.with_borrow_mut(|last| {
            if last.as_ref().is_none_or(|(known, _)| *known != key) {
                *last = self.draw(left, top, size).map(|picture| (key, picture));
            }
            if let Some((_, picture)) = last {
                show(picture);
            }
        });
    }

    fn draw(&self, left: f32, top: f32, size: [u32; 2]) -> Option<Pixmap> {
        let mut layer = Pixmap::new(size[0], size[1])?;
        let place = Transform::from_scale(self.scale, self.scale).post_translate(-left, -top);
        let round = |by: f32| {
            let mut corners = [BOX_HEIGHT * 0.5 + by; 4];
            corners[self.near] = NEAR_CORNER + by;
            rounded(grown(self.body, by), corners)
        };
        for (reach, alpha) in glow_layers(BOX_GLOW) {
            if let Some(path) = round(BOX_EDGE + reach) {
                layer.fill_path(&path, &solid(BLUE, alpha), FillRule::Winding, place, None);
            }
        }
        for (by, color) in [(BOX_EDGE, [0; 3]), (BOX_RING, [255; 3])] {
            if let Some(path) = round(by) {
                layer.fill_path(&path, &solid(color, 1.0), FillRule::Winding, place, None);
            }
        }
        let body = round(0.0)?;
        let shade = shade(
            (self.body.left(), self.body.top()),
            (self.body.left(), self.body.bottom()),
            0.45,
        );
        layer.fill_path(&body, &shade, FillRule::Winding, place, None);
        self.paint_letters(&mut layer, &body, place);
        Some(layer)
    }

    fn paint_letters(&self, layer: &mut Pixmap, body: &Path, place: Transform) {
        let (Some(font), Some(mut inside)) = (font(), Mask::new(layer.width(), layer.height()))
        else {
            return;
        };
        inside.fill_path(body, FillRule::Winding, true, place);
        let baseline = self.body.top() + (BOX_HEIGHT + CAP_HEIGHT * FONT_SIZE) * 0.5;
        for (ch, pose) in &self.letters {
            let (metrics, coverage) = font.rasterize(*ch, FONT_SIZE * self.scale);
            let Some(mut glyph) = Pixmap::new(metrics.width as u32, metrics.height as u32) else {
                continue;
            };
            for (pixel, coverage) in glyph.data_mut().chunks_exact_mut(4).zip(&coverage) {
                pixel.fill(*coverage);
            }
            let mut at = Point::from_xy(self.body.left() + BOX_PADDING + pose.x, baseline + pose.y);
            place.map_point(&mut at);
            let (x, y) = (
                at.x + metrics.xmin as f32,
                at.y - (metrics.ymin + metrics.height as i32) as f32,
            );
            stamp(
                layer,
                &glyph,
                (x, y),
                !self.settled,
                pose.alpha,
                Some(&inside),
            );
        }
    }
}

/// tiny-skia rounds a plain shift to whole pixels, so one between them comes
/// with this scale, which itself moves nothing.
const BETWEEN_PIXELS: f32 = 1.000_01;

/// Draw `picture` with its corner at `at`: between pixels while it moves, on
/// whole ones, which is sharper, at rest.
fn stamp(
    target: &mut Pixmap,
    picture: &Pixmap,
    at: (f32, f32),
    moving: bool,
    alpha: f32,
    mask: Option<&Mask>,
) {
    let (place, quality) = if moving {
        let scale = Transform::from_scale(BETWEEN_PIXELS, BETWEEN_PIXELS);
        (scale.post_translate(at.0, at.1), FilterQuality::Bilinear)
    } else {
        (
            Transform::from_translate(at.0.round(), at.1.round()),
            FilterQuality::Nearest,
        )
    };
    let paint = PixmapPaint {
        opacity: alpha,
        quality,
        ..Default::default()
    };
    target.draw_pixmap(0, 0, picture.as_ref(), &paint, place, mask);
}

/// The pointer and its glow at one scale. Neither changes, so a frame only
/// copies them.
struct Art {
    scale: f32,
    tip: f32,
    glow: Pixmap,
    body: Pixmap,
}

impl Art {
    /// The hotspot is at the same distance from the left and from the top.
    fn draw(scale: f32) -> Option<Self> {
        let outline = parse(BODY)?;
        let reach = BODY_EDGE * 0.5 * UNIT + GLOW_REACH;
        let tip = ((reach + TIP.1 * UNIT) * scale).ceil();
        let place = Transform::from_translate(-TIP.0, -TIP.1)
            .post_scale(UNIT * scale, UNIT * scale)
            .post_translate(tip, tip);
        let bounds = outline.bounds().transform(place)?;
        let size =
            [bounds.right(), bounds.bottom()].map(|end| (end + reach * scale).ceil() as u32 + 1);
        let (mut glow, mut body) = (
            Pixmap::new(size[0], size[1])?,
            Pixmap::new(size[0], size[1])?,
        );
        let stroke = |layer: &mut Pixmap, width: f32, paint: Paint| {
            let stroke = Stroke {
                width,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            layer.stroke_path(&outline, &paint, &stroke, place, None);
        };
        for (reach, alpha) in glow_layers(GLOW) {
            stroke(
                &mut glow,
                BODY_EDGE + 2.0 * reach / UNIT,
                solid(BLUE, alpha),
            );
        }
        stroke(&mut body, BODY_EDGE, solid([0; 3], 1.0));
        stroke(&mut body, BODY_RING, solid([255; 3], 1.0));
        let [from, to] = BODY_SHADE;
        body.fill_path(
            &outline,
            &shade(from, to, 1.0),
            FillRule::Winding,
            place,
            None,
        );
        // The glow starts at the edge, so it does not show through a faded body.
        let cut = PixmapPaint {
            blend_mode: BlendMode::DestinationOut,
            ..Default::default()
        };
        glow.draw_pixmap(0, 0, body.as_ref(), &cut, Transform::identity(), None);
        Some(Self {
            scale,
            tip,
            glow,
            body,
        })
    }

    fn at(scale: f32) -> Option<Rc<Self>> {
        thread_local!(static KNOWN: RefCell<Vec<Rc<Art>>> = const { RefCell::new(Vec::new()) });
        KNOWN.with_borrow_mut(|known| {
            if let Some(art) = known.iter().find(|art| art.scale == scale) {
                return Some(art.clone());
            }
            let art = Rc::new(Self::draw(scale)?);
            // One for each display; scales of unplugged ones do not pile up.
            known.truncate(3);
            known.insert(0, art.clone());
            Some(art)
        })
    }
}

/// How one frame shows the pointer.
pub(crate) struct Pointer {
    pub tip: (f32, f32),
    /// Pixels from the tip, for a blur sample.
    pub offset: (f32, f32),
    /// Radians.
    pub rotation: f32,
    pub scale: f32,
    pub zoom: f32,
    pub alpha: f32,
}

impl Pointer {
    /// The glow lies below the box, the pointer above it.
    pub(crate) fn paint_glow(&self, target: &mut Pixmap, strength: f32) {
        self.stamp(target, |art| &art.glow, strength);
    }

    pub(crate) fn paint(&self, target: &mut Pixmap) {
        self.stamp(target, |art| &art.body, 1.0);
    }

    fn stamp(&self, target: &mut Pixmap, layer: impl Fn(&Art) -> &Pixmap, opacity: f32) {
        let Some(art) = Art::at(self.scale) else {
            return;
        };
        let still = self.offset == (0.0, 0.0) && self.rotation == 0.0 && self.zoom == 1.0;
        let zoom = if still {
            1.0
        } else {
            self.zoom * BETWEEN_PIXELS
        };
        let place = Transform::from_translate(-art.tip, -art.tip)
            .post_scale(zoom, zoom)
            .post_rotate(self.rotation.to_degrees())
            .post_translate(
                self.tip.0.round() + self.offset.0,
                self.tip.1.round() + self.offset.1,
            );
        let quality = if still {
            FilterQuality::Nearest
        } else {
            FilterQuality::Bilinear
        };
        let paint = PixmapPaint {
            opacity: opacity * self.alpha,
            quality,
            ..Default::default()
        };
        target.draw_pixmap(0, 0, layer(&art).as_ref(), &paint, place, None);
    }
}

/// Shapes that together fade from the opacity `most` to nothing: how far each
/// reaches and its opacity.
fn glow_layers(most: f32) -> impl Iterator<Item = (f32, f32)> {
    let each = 1.0 - (1.0 - most).powf(1.0 / f32::from(GLOW_LAYERS));
    (1..=GLOW_LAYERS).map(move |layer| {
        (
            GLOW_REACH * (f32::from(layer) / f32::from(GLOW_LAYERS)).powf(1.6),
            each,
        )
    })
}

fn solid([r, g, b]: [u8; 3], alpha: f32) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    paint.set_color_rgba8(r, g, b, (alpha * 255.0).round() as u8);
    paint
}

/// Blue at `from` that is `depth` of the way to the deep blue at `to`.
fn shade(from: (f32, f32), to: (f32, f32), depth: f32) -> Paint<'static> {
    let mix = |at: f32| {
        let [r, g, b] = [0, 1, 2].map(|part| {
            let (light, deep) = (f32::from(BLUE[part]), f32::from(DEEP_BLUE[part]));
            (light + (deep - light) * at).round() as u8
        });
        GradientStop::new(at / depth, Color::from_rgba8(r, g, b, 255))
    };
    let (start, end) = (Point::from_xy(from.0, from.1), Point::from_xy(to.0, to.1));
    LinearGradient::new(
        start,
        end,
        vec![mix(0.0), mix(depth)],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .map_or_else(
        || solid(BLUE, 1.0),
        |shader| Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        },
    )
}

fn grown(area: Rect, by: f32) -> Rect {
    Rect::from_ltrb(
        area.left() - by,
        area.top() - by,
        area.right() + by,
        area.bottom() + by,
    )
    .unwrap_or(area)
}

fn scaled(area: Rect, scale: f32) -> Rect {
    area.transform(Transform::from_scale(scale, scale))
        .unwrap_or(area)
}

/// A rectangle with the radii of its upper left, upper right, lower left and
/// lower right corners.
fn rounded(area: Rect, radii: [f32; 4]) -> Option<Path> {
    let most = area.width().min(area.height()) * 0.5;
    let [upper_left, upper_right, lower_left, lower_right] = radii.map(|radius| radius.min(most));
    let (l, t, r, b) = (area.left(), area.top(), area.right(), area.bottom());
    // Distance of a control point from its corner, for a quarter circle.
    let k = 1.0 - 0.552_285;
    let mut path = PathBuilder::new();
    path.move_to(l + upper_left, t);
    path.line_to(r - upper_right, t);
    path.cubic_to(
        r - upper_right * k,
        t,
        r,
        t + upper_right * k,
        r,
        t + upper_right,
    );
    path.line_to(r, b - lower_right);
    path.cubic_to(
        r,
        b - lower_right * k,
        r - lower_right * k,
        b,
        r - lower_right,
        b,
    );
    path.line_to(l + lower_left, b);
    path.cubic_to(
        l + lower_left * k,
        b,
        l,
        b - lower_left * k,
        l,
        b - lower_left,
    );
    path.line_to(l, t + upper_left);
    path.cubic_to(
        l,
        t + upper_left * k,
        l + upper_left * k,
        t,
        l + upper_left,
        t,
    );
    path.close();
    path.finish()
}

/// Reads the absolute `M`, `L`, `C` and `Z` commands the design exports.
fn parse(data: &str) -> Option<Path> {
    let mut path = PathBuilder::new();
    let mut rest = data;
    while let Some(command) = rest.chars().next() {
        let end = rest[1..]
            .find(char::is_alphabetic)
            .map_or(rest.len(), |at| at + 1);
        let numbers: Vec<f32> = rest[1..end]
            .split([' ', ','])
            .filter(|part| !part.is_empty())
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        match (command, numbers.as_slice()) {
            ('M', &[x, y]) => path.move_to(x, y),
            ('L', &[x, y]) => path.line_to(x, y),
            ('C', &[a, b, c, d, x, y]) => path.cubic_to(a, b, c, d, x, y),
            ('Z', []) => path.close(),
            _ => return None,
        }
        rest = &rest[end..];
    }
    path.finish()
}
