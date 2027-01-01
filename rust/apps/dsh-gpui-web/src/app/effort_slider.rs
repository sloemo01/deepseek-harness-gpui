//! Effort slider for the model menu's Effort pane: a track whose filled part is
//! a field of square dots that flow from the thumb toward the left edge and
//! flicker, coloured by the chosen level (Figma "Effort Slider" 6:1001).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use dsh_client_ui_core::spring::Spring;
use gpui::Instant;

use gpui::{
    canvas, div, fill, linear_color_stop, linear_gradient, prelude::FluentBuilder, point, px, size, App, Bounds, BoxShadow, Corners, Hsla, InteractiveElement,
    HitboxBehavior, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, StatefulInteractiveElement,
    Styled, Window,
};

/// Square dot edge and grid pitch, in px (Figma: ~3.5 px dots on a 6 px grid).
const DOT: f32 = 2.6;
const PITCH: f32 = 3.7;
/// Horizontal flow of the field, px per second, thumb → left edge.
const FLOW_SPEED: f32 = 24.0;
/// Track height, thumb size and corner radii at menu scale.
pub(super) const TRACK_HEIGHT: f32 = 36.0;
const THUMB_WIDTH: f32 = 40.0;
const THUMB_HEIGHT: f32 = 28.0;
const TRACK_RADIUS: f32 = TRACK_HEIGHT / 2.0;
const THUMB_RADIUS: f32 = THUMB_HEIGHT / 2.0;
/// Inset between the track edge and the thumb at either end.
const INSET: f32 = (TRACK_HEIGHT - THUMB_HEIGHT) / 2.0;
/// Top row height (level label + dot).
pub(super) const LABEL_ROW: f32 = 22.0;
/// The least space between two level names.
const LABEL_GAP: f32 = 6.0;
/// How far the glow shines past the middle of the thumb, in px.
const GLOW_REACH: f32 = 28.0;
/// Slices the glow is painted in, each with its own two colours.
const GLOW_SLICES: usize = 16;

/// Opacity of the glow under the field at `x`: a wash up to the thumb at `end`
/// and a brighter part just behind it, both gone `GLOW_REACH` further on.
fn under_glow(x: f32, end: f32, lively: f32) -> f32 {
    let wash = (0.09 + 0.08 * lively).min(0.18) * smooth(2.0, 38.0, x);
    let behind = end - (end * 0.35).clamp(12.0, 120.0);
    let hot = (0.12 + 0.16 * lively).min(0.30) * smooth(behind - 18.0, behind + 22.0, x);
    (1.0 - (1.0 - wash) * (1.0 - hot)) * (1.0 - smooth(end - 8.0, end + GLOW_REACH, x))
}

/// How far the outer names can stand out over the ends of the track.
const LABEL_SPILL: f32 = 8.0;
/// Text size of the level names, and the least they shrink to.
pub(super) const LABEL_SIZE: f32 = 11.0;
const LABEL_MIN_SIZE: f32 = 9.0;
/// Seconds and bounce of the spring that takes the thumb to a level, and the most
/// speed it takes over from the pointer, in track lengths per second.
const SETTLE: (f32, f32) = (0.42, 0.16);
const THROW: f32 = 3.5;
/// How fast the thumb catches up with a pointer that pressed elsewhere, per second.
const CATCH_RATE: f32 = 18.0;
/// How fast colour and liveliness follow the thumb, per second.
const BLEND_RATE: f32 = 17.0;
/// Seconds a change takes from the thumb to the left edge.
const RUN: f32 = 0.32;
/// Seconds in which a level name moves, comes, or takes the ink of the chosen one.
const NAME: f32 = 0.34;

/// One selectable effort level.
#[derive(Clone)]
pub(super) struct Level {
    pub label: String,
    /// Width of `label` as the row draws it.
    pub width: f32,
}

/// What the slider lies on. On a dark ground light stands out, on a light one
/// a deeper colour does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Ground {
    Dark,
    Light,
}

impl Ground {
    fn thumb(self) -> Hsla {
        gpui::rgb(if self == Ground::Dark { 0xdcdcdc } else { 0xffffff }).into()
    }

    /// What surrounds the thumb while it is `grown` px larger: a shadow under it,
    /// on a light ground a white glow and only a trace of a shadow.
    fn thumb_shadows(self, grown: f32) -> Vec<BoxShadow> {
        let shadow = |lightness: f32, alpha: f32, down: f32, blur: f32, spread: f32| BoxShadow {
            color: gpui::hsla(0.0, 0.0, lightness, alpha),
            offset: point(px(0.0), px(down + grown)),
            blur_radius: px(blur + 4.0 * grown),
            spread_radius: px(spread),
        };
        match self {
            Ground::Dark => vec![shadow(0.0, 0.35, 2.0, 6.0, 0.0)],
            Ground::Light => vec![shadow(1.0, 0.9, 0.0, 7.0, 2.0), shadow(0.0, 0.06, 1.0, 3.0, 0.0)],
        }
    }

    /// Colour of the halo around a lit dot of `color`.
    fn halo(self, color: Hsla) -> Hsla {
        if self == Ground::Dark { color } else { gpui::white().alpha(0.85) }
    }

    /// What a dot of this colour turns into where it is fully lit.
    fn lit(self, shade: Shade) -> Hsla {
        match self {
            Ground::Dark => gpui::rgb(0xffffff).into(),
            Ground::Light => Shade { light: shade.light * 0.85, ..shade }.color(),
        }
    }

    /// How far a dot goes towards [`Ground::lit`] in a flare, under the whale or
    /// the sign, and in the wake.
    fn turn(self, flare: f32, body: f32, wake: f32) -> f32 {
        match self {
            Ground::Dark => (flare * 0.45 + body * 0.55 + wake * 0.2).min(0.85),
            Ground::Light => (flare * 0.12 + body + wake * 0.3).min(1.0),
        }
    }

    /// How far the other dots step back for the whale and the sign. Light shows
    /// the whale among bright dots, a deeper colour needs paler ones around it.
    fn quiet(self, whale: f32, sign: f32) -> f32 {
        match self {
            Ground::Dark => 0.55 * sign,
            Ground::Light => 0.5 * sign.max(whale),
        }
    }

    /// Strength of the glow under the dots.
    fn glow(self) -> f32 {
        if self == Ground::Dark { 1.0 } else { 0.45 }
    }
}

/// Visual family of a level, from its id or name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tone {
    Off,
    Low,
    Medium,
    High,
    XHigh,
    Max,
    Ultra,
    Persistent,
}

impl Tone {
    /// Classifies a level by its id first, then its display name.
    pub(super) fn of(id: Option<&str>, label: &str) -> Tone {
        let key = id.unwrap_or(label).to_ascii_lowercase().replace([' ', '-', '_'], "");
        match key.as_str() {
            k if k.contains("persist") => Tone::Persistent,
            k if k.contains("off") || k == "none" || k.contains("disable") => Tone::Off,
            k if k.contains("ultra") => Tone::Ultra,
            k if k.contains("xhigh") || k.contains("extra") => Tone::XHigh,
            k if k.contains("max") => Tone::Max,
            k if k.contains("high") => Tone::High,
            k if k.contains("med") => Tone::Medium,
            _ => Tone::Low,
        }
    }

    /// Field and marker colour (Figma variants: grey, amber, orange, red, blue).
    /// How lively the field is: flow speed, blink rate and glow all scale with it.
    pub(super) fn intensity(self) -> f32 {
        match self {
            Tone::Off => 0.0,
            Tone::Low => 0.35,
            Tone::Medium => 0.55,
            Tone::High => 0.72,
            Tone::XHigh => 0.87,
            Tone::Max | Tone::Ultra | Tone::Persistent => 1.0,
        }
    }

    fn color(self, ground: Ground) -> Hsla {
        let both = |hex| (hex, hex);
        let (on_dark, on_light) = match self {
            Tone::Off => (0xf2f2f2, 0xb7b7b7),
            Tone::Low => (0x9a9a9a, 0x929292),
            Tone::Medium => both(0xd9a62e),
            Tone::High => both(0xe2792f),
            Tone::XHigh => both(0xe0463b),
            Tone::Max => both(0x3b82f6),
            Tone::Ultra => both(0x8b5cf6),
            Tone::Persistent => (0x2dd4bf, 0x1fb8a5),
        };
        let hex = if ground == Ground::Dark { on_dark } else { on_light };
        gpui::rgb(hex).into()
    }
}

/// A colour by its lightness, chroma and hue as the eye sees them (OKLCH). Halfway
/// between two of them the hue is halfway too, where their RGB values give a grey.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shade {
    light: f32,
    chroma: f32,
    /// In radians, from below red to yellow: the way the levels go through the
    /// colours, amber to red to blue to teal, has no step in it.
    hue: f32,
}

impl Shade {
    /// Below this chroma a colour is a grey without a hue.
    const GREY: f32 = 0.02;

    fn of(color: Hsla) -> Self {
        let color = gpui::Rgba::from(color);
        let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (linear(color.r), linear(color.g), linear(color.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
        let hue = b.atan2(a);
        Self {
            light: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            chroma: a.hypot(b),
            hue: if hue > 2.2 { hue - std::f32::consts::TAU } else { hue },
        }
    }

    fn color(self) -> Hsla {
        let (b, a) = self.hue.sin_cos();
        let (a, b) = (a * self.chroma, b * self.chroma);
        let l = (self.light + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (self.light - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (self.light - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        let coded = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
        };
        gpui::Rgba {
            r: coded(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
            g: coded(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s),
            b: coded(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
            a: 1.0,
        }
        .into()
    }

    fn toward(self, to: Self, t: f32) -> Self {
        let (from, hue) = match (self.chroma < Self::GREY, to.chroma < Self::GREY) {
            (true, _) => (to.hue, to.hue),
            (_, true) => (self.hue, self.hue),
            _ => (self.hue, to.hue),
        };
        Self { light: lerp(self.light, to.light, t), chroma: lerp(self.chroma, to.chroma, t), hue: lerp(from, hue, t) }
    }
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// What the field looks like at one time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    shade: Shade,
    /// How much of the field shows, 0 at Off.
    strength: f32,
    /// See [`Tone::intensity`].
    intensity: f32,
}

impl Look {
    fn of(tone: Tone, ground: Ground) -> Self {
        // Off has no field, so no colour of its own.
        let seen = if tone == Tone::Off { Tone::Low } else { tone };
        Self {
            shade: Shade::of(seen.color(ground)),
            strength: if tone == Tone::Off { 0.0 } else { 1.0 },
            intensity: tone.intensity(),
        }
    }

    /// The look for a thumb at this fraction of its travel, between two levels a
    /// mix of both.
    fn at(tones: &[Tone], position: f32, ground: Ground) -> Self {
        let place = position.clamp(0.0, 1.0) * tones.len().saturating_sub(1) as f32;
        let tone = |at: usize| Self::of(tones.get(at).or(tones.last()).copied().unwrap_or(Tone::Low), ground);
        let at = place.floor() as usize;
        tone(at).toward(tone(at + 1), smooth(0.0, 1.0, place.fract()))
    }

    fn toward(self, to: Self, t: f32) -> Self {
        Self {
            // Nothing is seen of a field that is off: it comes in its new colour.
            shade: if self.strength < 0.02 { to.shade } else { self.shade.toward(to.shade, t) },
            strength: lerp(self.strength, to.strength, t),
            intensity: lerp(self.intensity, to.intensity, t),
        }
    }
}

/// Animated state shared across frames (one slider is on screen at a time).
struct Motion {
    last: Instant,
    /// Seconds the slider has been drawn for.
    clock: f32,
    /// Thumb centre as a fraction of travel, as it is drawn.
    position: f32,
    /// Takes the thumb to its level.
    spring: Spring,
    /// Distance of a dragged thumb from the pointer, and its speed.
    behind: f32,
    speed: f32,
    /// How pressed the thumb looks, 0 to 1.
    held: f32,
    /// The look of the field at the thumb, which follows the first one, which
    /// follows the level: a change starts and ends softly.
    looks: [Look; 2],
    /// The looks of the last [`RUN`] seconds, the newest last.
    trail: VecDeque<(f32, Look)>,
    /// Accumulated flow offset in px and blink phase, so speed changes never jump.
    flow: f32,
    blink: f32,
    /// Burst after a level change: faster flow, more flares, stronger glow. The
    /// kick is 1 right after it and decays, the surge follows.
    kick: f32,
    surge: f32,
    tone: Option<Tone>,
    /// Max level only: how visible the whale is (eased 0..1) and its swim clock.
    whale: f32,
    swim: f32,
    /// Persistent level only: how much of the infinity sign is drawn (0..1).
    infinity: f32,
    /// Pointer x while dragging, as a fraction of travel.
    drag: Option<f32>,
    /// Level picked on release, held until the Host reports it as selected, so
    /// the thumb stays where it was dropped instead of springing back.
    pending: Option<usize>,
    initialised: bool,
}

thread_local! {
    static MOTION: RefCell<Motion> = RefCell::new(Motion {
        last: Instant::now(),
        clock: 0.0,
        position: 0.0,
        spring: Spring::from_duration(0.0, SETTLE.0, SETTLE.1),
        behind: 0.0,
        speed: 0.0,
        held: 0.0,
        looks: [Look::of(Tone::Low, Ground::Dark); 2],
        trail: VecDeque::new(),
        flow: 0.0,
        blink: 0.0,
        kick: 0.0,
        surge: 0.0,
        tone: None,
        whale: 0.0,
        swim: 0.0,
        infinity: 0.0,
        drag: None,
        pending: None,
        initialised: false,
    });
}

/// Looks sampled between the thumb and the left edge for one drawing.
const LOOKS: usize = 24;

/// What one drawing of the slider needs of its [`Motion`].
struct Frame {
    position: f32,
    /// From the thumb to the left edge.
    looks: [Look; LOOKS],
    surge: f32,
    flow: f32,
    blink: f32,
    whale: f32,
    swim: f32,
    infinity: f32,
    held: f32,
}

impl Motion {
    fn frame(&self) -> Frame {
        Frame {
            position: self.position,
            looks: std::array::from_fn(|at| self.past(at as f32 / (LOOKS - 1) as f32 * RUN)),
            surge: self.surge,
            flow: self.flow,
            blink: self.blink,
            whale: self.whale,
            swim: self.swim,
            infinity: self.infinity,
            held: self.held,
        }
    }

    /// Move everything on to `now`, with the thumb on its way to `target`.
    fn advance(&mut self, now: Instant, target: f32, tones: &[Tone], ground: Ground) {
        let tone = tones.get(nearest(target, tones.len())).copied().unwrap_or(Tone::Low);
        let look = Look::at(tones, target, ground);
        if !self.initialised || super::motion::reduced() {
            self.spring.snap(target);
            (self.position, self.behind) = (target, 0.0);
            self.looks = [look; 2];
            self.trail.clear();
            self.initialised = true;
        }
        let dt = now.saturating_duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        self.clock += dt;
        let part = |rate: f32| 1.0 - (-dt * rate).exp();
        if self.drag.is_some() {
            self.behind *= (-dt * CATCH_RATE).exp();
            if self.behind.abs() < 0.001 {
                self.behind = 0.0;
            }
            let at = (target + self.behind).clamp(0.0, 1.0);
            if dt > 0.0 {
                self.speed += ((at - self.position) / dt - self.speed) * part(30.0);
            }
            self.spring.snap(at);
        } else {
            self.spring.set_target(target);
            self.spring.step(dt);
        }
        self.position = self.spring.value().clamp(0.0, 1.0);
        self.held += (if self.drag.is_some() { 1.0 } else { 0.0 } - self.held) * part(20.0);
        self.looks[0] = self.looks[0].toward(look, part(BLEND_RATE));
        self.looks[1] = self.looks[1].toward(self.looks[0], part(BLEND_RATE));
        self.trail.push_back((self.clock, self.looks[1]));
        while self.trail.get(1).is_some_and(|(at, _)| *at < self.clock - RUN) {
            self.trail.pop_front();
        }
        if self.tone != Some(tone) {
            if self.tone.is_some() && tone != Tone::Off {
                self.kick = 1.0;
            }
            self.tone = Some(tone);
        }
        self.kick *= (-dt * 3.2).exp();
        self.surge += (self.kick - self.surge) * part(12.0);
        let boost = 1.0 + 1.5 * self.surge;
        self.flow += dt * flow_speed(self.looks[1].intensity) * boost;
        self.blink += dt * blink_rate(self.looks[1].intensity) * boost;
        let whale = if matches!(tone, Tone::Max | Tone::Ultra) { 1.0 } else { 0.0 };
        self.whale += (whale - self.whale) * part(4.0);
        let infinity = if tone == Tone::Persistent { 1.0 } else { 0.0 };
        self.infinity += (infinity - self.infinity) * part(4.0);
        self.swim += dt;
    }

    /// The look this many seconds ago.
    fn past(&self, seconds: f32) -> Look {
        let at = self.clock - seconds;
        let after = self.trail.partition_point(|(time, _)| *time <= at);
        match (after.checked_sub(1).and_then(|before| self.trail.get(before)), self.trail.get(after)) {
            (Some((start, before)), Some((end, after))) => {
                before.toward(*after, ((at - start) / (end - start).max(1e-4)).clamp(0.0, 1.0))
            }
            (Some((_, look)), None) | (None, Some((_, look))) => *look,
            (None, None) => self.looks[1],
        }
    }
}

/// Have the thumb stand on its level when the slider is next drawn, instead of
/// going there from where another one left it.
pub(super) fn place() {
    MOTION.with_borrow_mut(|motion| motion.initialised = false);
    NAMES.take().iter().for_each(|name| forget_name(name));
}

/// The level the thumb is on or on its way to.
fn aimed(selected: usize, count: usize) -> usize {
    MOTION.with_borrow(|motion| match motion.drag {
        Some(at) => nearest(at, count),
        None => motion.pending.unwrap_or(selected),
    })
}

thread_local! {
    /// Level names of the slider as it was last drawn.
    static NAMES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

const NAME_KEYS: [&str; 3] = ["place", "ink", "seen"];

fn name_key(part: &str, name: &str) -> gpui::SharedString {
    format!("effort-name-{part}:{name}").into()
}

fn forget_name(name: &str) {
    NAME_KEYS.iter().for_each(|part| super::motion::forget(&name_key(part, name)));
}

/// The level picked but not yet confirmed by the Host, if any.
pub(super) fn pending() -> Option<usize> {
    MOTION.with(|m| m.borrow().pending)
}

/// Marks `index` as picked so the thumb moves there before the Host confirms.
/// Show the level in use again: a pick failed, or another chat is on screen.
pub(super) fn clear_pending() {
    MOTION.with(|m| m.borrow_mut().pending = None);
}

pub(super) fn set_pending(index: usize) {
    MOTION.with(|m| m.borrow_mut().pending = Some(index));
}

/// Fraction of travel for level `index` of `count` levels.
pub(super) fn fraction(index: usize, count: usize) -> f32 {
    if count <= 1 { 0.0 } else { index as f32 / (count - 1) as f32 }
}

/// Nearest level to a travel fraction.
pub(super) fn nearest(fraction: f32, count: usize) -> usize {
    if count <= 1 {
        return 0;
    }
    ((fraction.clamp(0.0, 1.0) * (count - 1) as f32).round() as usize).min(count - 1)
}

/// Where each level name goes: its left edge and width, and the text size all of
/// them share. A name stands under its stop unless it would touch a neighbour or
/// leave the card; then the neighbours share the shift. Names that take more
/// than the card shrink a little, and only then are the widest cut short.
fn arrange(widths: &[f32], centres: &[f32], room: f32) -> (Vec<(f32, f32)>, f32) {
    let space = (room - LABEL_GAP * widths.len().saturating_sub(1) as f32).max(0.0);
    let total: f32 = widths.iter().sum();
    let scale = (space / total.max(1.0)).clamp(LABEL_MIN_SIZE / LABEL_SIZE, 1.0);
    let mut sizes: Vec<f32> = widths.iter().map(|width| width * scale).collect();
    let mut sorted = sizes.clone();
    sorted.sort_by(f32::total_cmp);
    let (mut left, mut cap) = (space, f32::MAX);
    for (at, size) in sorted.iter().enumerate() {
        let share = left / (sorted.len() - at) as f32;
        if *size > share {
            cap = share;
            break;
        }
        left -= size;
    }
    sizes.iter_mut().for_each(|size| *size = size.min(cap));

    let ideal: Vec<f32> = centres.iter().zip(&sizes).map(|(centre, size)| centre - size / 2.0).collect();
    let rightward = |mut lefts: Vec<f32>| {
        let mut edge = 0.0;
        for (left, size) in lefts.iter_mut().zip(&sizes) {
            *left = left.max(edge);
            edge = *left + size + LABEL_GAP;
        }
        lefts
    };
    let leftward = |mut lefts: Vec<f32>| {
        let mut edge = room;
        for (left, size) in lefts.iter_mut().zip(&sizes).rev() {
            *left = left.min(edge - size);
            edge = *left - LABEL_GAP;
        }
        lefts
    };
    let (one, two) = (leftward(rightward(ideal.clone())), rightward(leftward(ideal)));
    let lefts = one.iter().zip(&two).map(|(one, two)| (one + two) / 2.0);
    (lefts.zip(sizes.iter().copied()).collect(), LABEL_SIZE * scale)
}

/// At most this many dot halos per frame, so the field stays cheap to draw.
const MAX_GLOWS: usize = 240;

/// Flow speed in px/s for a liveliness 0..1 (calm at Low, rushing at Max).
pub(super) fn flow_speed(intensity: f32) -> f32 {
    FLOW_SPEED + FLOW_SPEED * 3.0 * intensity
}

/// Blink cycles per second for a liveliness 0..1.
pub(super) fn blink_rate(intensity: f32) -> f32 {
    0.7 + 2.6 * intensity
}

/// A short bright flare once per cycle: 0 most of the time, peaks at 1.
pub(super) fn pulse(phase: f32) -> f32 {
    let t = phase.fract();
    let x = (t - 0.5).abs() * 2.0; // 1 at the cycle edges, 0 at the peak
    let p = (1.0 - x).max(0.0);
    p * p * p * p * p * p
}

/// Seconds for the whale to cross the field once.
const SWIM_PERIOD: f32 = 8.0;
/// Whale size relative to the track height.
const WHALE_LENGTH: f32 = 3.6;
const WHALE_HEIGHT: f32 = 0.66;

/// Body girth along the whale, 0 at the nose and tail stock: a round head,
/// widest at 30 %, a long taper to a narrow tail stock.
fn girth(u: f32) -> f32 {
    if u <= 0.3 {
        let k = (0.3 - u) / 0.3;
        (1.0 - k * k).max(0.0).sqrt()
    } else {
        (1.0 - ((u - 0.3) / 0.55).clamp(0.0, 1.0).powf(1.35) * 0.88).max(0.0)
    }
}

/// Distance from point p to segment ab, in px.
fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * abx + (p.1 - a.1) * aby) / (abx * abx + aby * aby).max(1e-6)).clamp(0.0, 1.0);
    let (qx, qy) = (a.0 + abx * t, a.1 + aby * t);
    (((p.0 - qx).powi(2) + (p.1 - qy).powi(2)).sqrt(), t)
}

/// Light from the swimming whale at field point (`x`, `y`): `(body, wake)`,
/// each 0..1. Side view of a humpback facing left: rounded head with a mouth
/// line, eye and throat pleats, long pectoral flipper, small dorsal fin,
/// tapering tail stock and forked flukes that beat up and down. It swims
/// from the thumb to the left edge, its wake rippling behind the flukes.
pub(super) fn whale_light(x: f32, y: f32, field_end: f32, h: f32, t: f32) -> (f32, f32) {
    let length = (h * WHALE_LENGTH).max(60.0);
    let height = h * WHALE_HEIGHT;
    let travel = field_end + length * 1.3;
    let head = head_at(t, field_end, length);
    let mid = mid_at(t, h);
    // Rising or diving tilts the body: the nose leads the turn.
    let vx = travel / SWIM_PERIOD;
    let vy = (t * DIVE_RATE).cos() * DIVE_RATE * h * DIVE_DEPTH;
    let centre_x = head + length * 0.4;
    let line = mid + (vy / vx) * (centre_x - x);
    let u = (x - head) / length; // 0 = nose, 1 = fluke tips
    // Flukes beat up and down; a softer wave runs down the whole body.
    let beat = (t * BEAT_RATE - u * 2.0).sin() * 0.14 * ((u - 0.45) / 0.55).clamp(0.0, 1.0).powi(2);
    let ripple = (t * BEAT_RATE - u * 5.0).sin() * 0.025 * u.clamp(0.0, 1.0);
    let v = (y - line) / height - beat - ripple; // -0.5 top .. 0.5 bottom
    let mut body: f32 = 0.0;
    if (0.0..0.86).contains(&u) {
        let g = girth(u);
        let mut top = -0.40 * g * (0.86 + 0.14 * smooth(0.06, 0.26, u)); // flatter rostrum
        let bottom = 0.47 * g; // throat bulge below
        // Small dorsal fin on the back.
        if (0.6..0.7).contains(&u) {
            let k = 1.0 - ((u - 0.66) / 0.04).abs().min(1.0);
            top -= 0.1 * k * (if u > 0.66 { 1.0 } else { 0.6 });
        }
        body = smooth(top - 0.06, top + 0.02, v) * smooth(bottom + 0.06, bottom - 0.02, v);
    }
    // Flukes are horizontal, so from the side they read as a long thin blade
    // past the tail stock, tilting up and down as the tail beats.
    if (0.82..1.1).contains(&u) {
        let k = (u - 0.82) / 0.28;
        let tilt = -0.12 + (t * 2.6 - 2.0).sin() * 0.22;
        let centre = tilt * k;
        let half = 0.035 + 0.13 * (std::f32::consts::PI * k.powf(0.8)).sin().max(0.0) * (1.0 - 0.35 * k);
        body = body.max(smooth(half + 0.05, half - 0.01, (v - centre).abs()));
    }
    // Long pectoral flipper, swept back and down from under the body.
    let p = ((x - head) / length * length, (y - mid) / height * height);
    let sweep = (t * 1.6).sin();
    let p = (p.0, p.1 - (line - mid));
    let (fd, ft) = segment_distance(
        p,
        (0.27 * length, 0.28 * height),
        ((0.46 - 0.03 * sweep) * length, (0.66 + 0.1 * sweep) * height),
    );
    let fin_width = (3.2 * (1.0 - ft) + 1.0) * (h / 40.0);
    body = body.max(smooth(fin_width + 1.2, fin_width - 0.6, fd));
    if body > 0.0 {
        // Eye and mouth line read as dark dots inside the lit body.
        let eye = (((u - 0.15) * length).powi(2) + ((v - 0.04) * height).powi(2)).sqrt();
        if eye < 2.4 {
            body *= 0.15;
        }
        if (0.01..0.19).contains(&u) {
            let mouth = 0.13 + 0.06 * (u / 0.19);
            if ((v - mouth) * height).abs() < 1.1 {
                body *= 0.35;
            }
        }
        // Throat pleats: faint stripes along the lower jaw and belly.
        if (0.05..0.42).contains(&u) && v > 0.17 {
            let stripe = ((v * height) / 2.6 * std::f32::consts::PI).sin().abs();
            body *= 0.72 + 0.28 * stripe;
        }
        // Light from above: the back is brighter than the belly.
        body *= 0.78 + 0.22 * (0.5 - v).clamp(0.0, 1.0);
    }
    let behind = u - 1.1;
    let wake = if behind > 0.0 && behind < 1.8 {
        let ripple = (behind * 13.0 - t * 6.0).sin().max(0.0);
        ripple * (-behind * 1.6).exp() * (-((y - mid) / height).powi(2) * 4.0).exp() * 0.8
    } else {
        0.0
    };
    let spray = water_light(x, y, field_end, h, t);
    (body.clamp(0.0, 1.0).max(spray), wake)
}

/// Seconds for the light to run round the infinity sign once.
const LOOP_PERIOD: f32 = 3.2;

/// An infinity sign in the middle of the field: its points in the order the
/// light runs through them, as far as the sign is drawn.
pub(super) struct Infinity {
    points: Vec<(f32, f32)>,
    /// Where the light is, as a fraction of the way round.
    head: f32,
}

impl Infinity {
    const POINTS: usize = 96;

    /// The sign `drawn` 0..1 of the way round, at time `t`.
    pub(super) fn new(field_end: f32, h: f32, drawn: f32, t: f32) -> Self {
        let across = (h * 1.75).min(field_end * 0.4);
        let centre = (field_end / 2.0, h / 2.0);
        let shown = (Self::POINTS as f32 * drawn.clamp(0.0, 1.0)).round() as usize;
        let points = (0..shown).map(|at| {
            // Lemniscate of Bernoulli, from the crossing, stretched to the height.
            let angle = std::f32::consts::FRAC_PI_2 + at as f32 / Self::POINTS as f32 * std::f32::consts::TAU;
            let (sin, cos) = angle.sin_cos();
            let below = 1.0 + sin * sin;
            (centre.0 - across * cos / below, centre.1 + h * 0.95 * sin * cos / below)
        });
        Self { points: points.collect(), head: (t / LOOP_PERIOD).fract() }
    }

    /// How lit the dot at (`x`, `y`) is, 0..1: the line glows, brightest at the
    /// running light and fading behind it.
    pub(super) fn light(&self, x: f32, y: f32) -> f32 {
        self.points.iter().enumerate().fold(0.0, |light: f32, (at, (px_, py))| {
            let far = ((x - px_).powi(2) + (y - py).powi(2)).sqrt();
            if far > 3.8 {
                return light;
            }
            let behind = (self.head - at as f32 / Self::POINTS as f32).rem_euclid(1.0);
            light.max(smooth(3.8, 2.0, far) * (0.5 + 0.5 * (-behind * 5.0).exp()))
        })
    }
}

/// Swim rhythm: dive arc, tail beat.
const DIVE_RATE: f32 = 0.7;
const DIVE_DEPTH: f32 = 0.09;
const BEAT_RATE: f32 = 2.6;

/// Nose x at time `t`; each tail stroke gives a small surge forward.
fn head_at(t: f32, field_end: f32, length: f32) -> f32 {
    let travel = field_end + length * 1.3;
    let cycle = (t / SWIM_PERIOD).fract();
    let surge = (t * BEAT_RATE).sin() * 0.004;
    field_end + length * 0.1 - (cycle + surge) * travel
}

/// Body centre line y at time `t`: a slow rise and dive.
fn mid_at(t: f32, h: f32) -> f32 {
    h / 2.0 + (t * DIVE_RATE).sin() * h * DIVE_DEPTH
}

/// One spray droplet launched at `start` from (`x0`, `y0`) with velocity
/// (`vx`, `vy`) px/s under gravity `g`; its light at (`x`, `y`) and time `t`.
fn droplet(x: f32, y: f32, t: f32, start: f32, life: f32, from: (f32, f32), vel: (f32, f32), g: f32) -> f32 {
    let age = t - start;
    if !(0.0..life).contains(&age) {
        return 0.0;
    }
    let px_ = from.0 + vel.0 * age;
    let py = from.1 + vel.1 * age + 0.5 * g * age * age;
    let d = ((x - px_).powi(2) + (y - py).powi(2)).sqrt();
    smooth(2.6, 0.8, d) * (1.0 - age / life)
}

/// Water around the whale: a spout from the blowhole once per pass, spray
/// off the fluke tip on each stroke, and bubbles rising from the mouth.
pub(super) fn water_light(x: f32, y: f32, field_end: f32, h: f32, t: f32) -> f32 {
    let length = (h * WHALE_LENGTH).max(60.0);
    let height = h * WHALE_HEIGHT;
    let mut light: f32 = 0.0;
    // Spout: starts when the whale is a third of the way across.
    let pass = (t / SWIM_PERIOD).floor();
    let blow = pass * SWIM_PERIOD + SWIM_PERIOD * 0.35;
    if (blow..blow + 1.6).contains(&t) {
        let from = (
            head_at(blow, field_end, length) + length * 0.13,
            mid_at(blow, h) - height * 0.36,
        );
        for k in 0..18 {
            let a = hash(k, pass as i32, 21);
            let b = hash(k, pass as i32, 23);
            let vel = ((a - 0.5) * 26.0, -(16.0 + 20.0 * b));
            light = light.max(droplet(x, y, t, blow + a * 0.15, 1.4, from, vel, 34.0));
        }
    }
    // Fluke spray: on each downstroke.
    let stroke_len = std::f32::consts::TAU / BEAT_RATE;
    let stroke = (t / stroke_len).floor();
    let start = stroke * stroke_len + stroke_len * 0.25;
    if (start..start + 0.9).contains(&t) {
        let head = head_at(start, field_end, length);
        let from = (head + length * 1.08, mid_at(start, h) + height * 0.1);
        for k in 0..8 {
            let a = hash(k, stroke as i32, 31);
            let b = hash(k, stroke as i32, 33);
            let vel = (10.0 + 22.0 * a, -(4.0 + 16.0 * b));
            light = light.max(0.7 * droplet(x, y, t, start + b * 0.1, 0.9, from, vel, 26.0));
        }
    }
    // Bubbles: a few at a time from the mouth, rising and wobbling.
    for k in 0..4 {
        let every = 1.3;
        let born = ((t - k as f32 * every / 4.0) / every).floor() * every + k as f32 * every / 4.0;
        let age = t - born;
        if (0.0..1.3).contains(&age) {
            let from = (
                head_at(born, field_end, length) + length * 0.06,
                mid_at(born, h) + height * 0.1,
            );
            let bx = from.0 + (age * 6.0 + k as f32).sin() * 1.5;
            let by = from.1 - age * 13.0;
            let d = ((x - bx).powi(2) + (y - by).powi(2)).sqrt();
            light = light.max(0.6 * smooth(2.2, 0.6, d) * (1.0 - age / 1.3));
        }
    }
    light
}

/// Smoothstep from `edge0` (0) to `edge1` (1).
fn smooth(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The gap kept between a dot's square and the track's edges.
const CORNER_GAP: f32 = 1.5;

/// Whether any part of the dot square at `x`..`x + size`, `y`..`y + size`
/// (track-local) falls outside the track `h` tall, inset by [`CORNER_GAP`],
/// including its rounded left corners.
fn outside_corner(x: f32, y: f32, size: f32, h: f32) -> bool {
    if x < CORNER_GAP || y < CORNER_GAP || y + size > h - CORNER_GAP {
        return true;
    }
    let r = TRACK_RADIUS;
    if x >= r {
        return false;
    }
    // Distance from each left corner's arc centre to the square's point
    // farthest toward that corner.
    let reach = r - CORNER_GAP;
    let dx = r - x;
    let beyond = |dy: f32| dy > 0.0 && dx * dx + dy * dy > reach * reach;
    beyond(r - y) || beyond((y + size) - (h - r))
}

/// Deterministic per-cell noise in 0..1.
fn hash(x: i32, y: i32, salt: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Dot visibility at distance `d` (0 = far left edge, 1 = just behind the thumb):
/// sparse and dim on the left, dense and bright near the thumb.
pub(super) fn density(d: f32) -> f32 {
    let d = d.clamp(0.0, 1.0);
    0.48 + 0.52 * d.powf(1.3)
}

fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (gpui::Rgba::from(a), gpui::Rgba::from(b));
    gpui::Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

/// The slider: level labels above, animated track below.
///
/// `tones` and `levels` are parallel; `selected` indexes them; `pick` applies a level.
pub(super) fn effort_slider(
    levels: Vec<Level>,
    tones: Vec<Tone>,
    selected: usize,
    width: f32,
    label_color: Hsla,
    dim_color: Hsla,
    track_color: Hsla,
    track_border: Hsla,
    ground: Ground,
    pick: Rc<dyn Fn(usize, &mut Window, &mut App)>,
) -> impl IntoElement {
    let count = levels.len().max(1);
    let travel = (width - 2.0 * INSET - THUMB_WIDTH).max(1.0);
    let centre = |index: usize| INSET + THUMB_WIDTH / 2.0 + fraction(index, count) * travel;

    let widths: Vec<f32> = levels.iter().map(|level| level.width.ceil() + 1.0).collect();
    let centres: Vec<f32> = (0..levels.len()).map(|at| centre(at) + LABEL_SPILL).collect();
    let (places, label_size) = arrange(&widths, &centres, width + 2.0 * LABEL_SPILL);
    let names: Vec<String> = levels.iter().map(|level| level.label.clone()).collect();
    NAMES.with_borrow_mut(|last| {
        last.iter().filter(|name| !names.contains(name)).for_each(|name| forget_name(name));
        for name in names.iter().filter(|name| !last.contains(name) && !last.is_empty()) {
            super::motion::begin(name_key("seen", name), 0.0, NAME);
        }
        *last = names;
    });
    let on = aimed(selected, count);
    let labels = div().relative().w(px(width)).h(px(LABEL_ROW)).children(levels.into_iter().zip(places).enumerate().map(|(at, (level, (left, wide)))| {
        let name = level.label;
        let keys = NAME_KEYS.map(|part| name_key(part, &name));
        let pick = pick.clone();
        let [place, ink, seen] = keys;
        // The names stay where they are, or go to their new stop, when the levels
        // are those of another model.
        super::motion::sprung(place, left, NAME, move |left| {
            super::motion::sprung(ink, if at == on { 1.0 } else { 0.0 }, NAME, move |ink| {
                super::motion::sprung(seen, 1.0, NAME, move |seen| {
                    div()
                        .id(("effort-name", at))
                        .absolute()
                        .top_0()
                        .left(px(left - LABEL_SPILL))
                        .w(px(wide))
                        .h(px(LABEL_ROW))
                        .pt(px(6.0))
                        .text_center()
                        .truncate()
                        .text_size(px(label_size))
                        .line_height(px(14.0))
                        .whitespace_nowrap()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(mix(dim_color, label_color, ink.clamp(0.0, 1.0)))
                        .opacity(seen.clamp(0.0, 1.0))
                        .cursor_pointer()
                        .on_click(move |_, window, cx| {
                            set_pending(at);
                            if at != selected {
                                pick(at, window, cx);
                            }
                            window.refresh();
                        })
                        .child(name)
                        .into_any_element()
                })
            })
        })
    }));

    let pick_paint = pick.clone();
    let track = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _cx| {
            let now = gpui::frame_now();
            let Frame { position, looks, surge, flow, blink, whale: whale_weight, swim, infinity: drawn, held } =
                MOTION.with_borrow_mut(|m| {
                    if m.pending == Some(selected) {
                        m.pending = None;
                    }
                    let target = m.drag.unwrap_or_else(|| fraction(m.pending.unwrap_or(selected), count));
                    m.advance(now, target, &tones, ground);
                    m.frame()
                });
            // The field at this distance from the left edge (0) to the thumb (1).
            let look = |d: f32| looks[((1.0 - d.clamp(0.0, 1.0)) * (LOOKS - 1) as f32).round() as usize];
            let lively = |look: Look| (look.intensity + 0.5 * surge).min(1.3);
            let origin = bounds.origin;
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            window.paint_quad(
                fill(bounds, track_color)
                    .corner_radii(Corners::all(px(TRACK_RADIUS)))
                    .border_widths(px(1.0))
                    .border_color(track_border),
            );

            let thumb_x = INSET + position * (w - 2.0 * INSET - THUMB_WIDTH).max(1.0);
            // Dot field between the left edge and the thumb.
            // Field: clipped to the track so halos never spill out.
            window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            let field_end = thumb_x + THUMB_WIDTH / 2.0;
            // At Off there is no room for dots left of the thumb's centre.
            let room = smooth(0.0, 0.05, position);
            if room > 0.0 && looks.iter().any(|look| look.strength > 0.004) {
                let rows = ((h - 3.0) / PITCH).floor().max(1.0) as i32;
                let top = (h - rows as f32 * PITCH) / 2.0;
                // Under-glow, in slices of the track's own shape, so it ends in its
                // round corners.
                let reach = (field_end + GLOW_REACH).min(w);
                let shine = |x: f32| {
                    let look = look(x / field_end.max(1.0));
                    look.shade.color().alpha(under_glow(x, field_end, lively(look)) * look.strength * room * ground.glow())
                };
                // Whole pixels of the screen, or a line shows where two slices meet.
                let (left, scale) = (f32::from(origin.x), window.scale_factor());
                for at in 0..GLOW_SLICES {
                    let edge = |at: usize| ((left + reach * at as f32 / GLOW_SLICES as f32) * scale).round() / scale - left;
                    let (from, to) = (edge(at), edge(at + 1));
                    let slice = Bounds::new(point(origin.x + px(from), origin.y), size(px(to - from), px(h)));
                    let shade = linear_gradient(
                        90.0,
                        linear_color_stop(shine(from), from / w),
                        linear_color_stop(shine(to), to / w),
                    );
                    window.with_content_mask(Some(gpui::ContentMask { bounds: slice }), |window| {
                        window.paint_quad(fill(bounds, shade).corner_radii(Corners::all(px(TRACK_RADIUS))));
                    });
                }
                let mut glows = 0usize;
                // White halos would cover the dots beside them: those come on top.
                let mut above = Vec::new();
                let infinity = (drawn > 0.01).then(|| Infinity::new(field_end, h, drawn * 1.02, swim));
                let shift = flow % PITCH;
                let base = (flow / PITCH).floor() as i32;
                let cols = (field_end / PITCH).ceil() as i32 + 1;
                for c in 0..cols {
                    // Columns move left; `base` keeps each dot's identity while it travels.
                    let x = c as f32 * PITCH + PITCH - shift;
                    if x < 3.0 || x + DOT > field_end {
                        continue;
                    }
                    let d = x / field_end.max(1.0);
                    let visible = density(d);
                    let look = look(d);
                    let (color, peak, intensity) = (look.shade.color(), ground.lit(look.shade), lively(look));
                    // Dots come in at the left edge and go under the thumb without a step.
                    let fade = look.strength * room * smooth(0.0, PITCH, x - 3.0 + 0.6);
                    if fade < 0.004 {
                        continue;
                    }
                    for r in 0..rows {
                        let id_x = c + base;
                        let y = top + r as f32 * PITCH + (PITCH - DOT) / 2.0;
                        // The whale lights the dots it swims through, and its wake
                        // ripples behind it; the dots themselves stay in place.
                        let (body, wake) = if whale_weight > 0.01 {
                            whale_light(x + DOT / 2.0, y + DOT / 2.0, field_end, h, swim)
                        } else {
                            (0.0, 0.0)
                        };
                        let sign = infinity
                            .as_ref()
                            .map_or(0.0, |sign| sign.light(x + DOT / 2.0, y + DOT / 2.0));
                        let body = (body * whale_weight).max(sign);
                        let wake = wake * whale_weight;
                        // A dot fades where the field thins out, and in again under the whale.
                        let there = smooth(-0.05, 0.05, visible - hash(id_x, r, 7)).max(smooth(0.15, 0.35, body));
                        if there <= 0.0 {
                            continue;
                        }
                        let fade = fade * there;
                        let flare = pulse(blink * (0.6 + 0.8 * hash(id_x, r, 11)) + hash(id_x, r, 13));
                        let edge = ((d - 0.82) / 0.18).clamp(0.0, 1.0);
                        let base = (0.26 + 0.6 * d + 0.25 * edge) * (0.6 + 0.4 * hash(id_x, r, 17));
                        // The other dots step back, so the sign stands out.
                        let (base, flare) = (base * (1.0 - ground.quiet(whale_weight, drawn)), flare * (1.0 - 0.7 * drawn));
                        let lit = (base + flare * (0.35 + 0.65 * intensity) * (0.4 + 0.6 * d) + body * 0.85 + wake * 0.45).min(1.0);
                        if outside_corner(x, y, DOT, h) {
                            continue;
                        }
                        let cell = Bounds::new(point(origin.x + px(x), origin.y + px(y)), size(px(DOT), px(DOT)));
                        // A flaring dot lights a halo around itself, then fades.
                        let glow = (flare * intensity * d).max(body * 0.9);
                        // Halos spread several pixels; keep them off the
                        // rounded corners, where the rectangle clip can't trim them.
                        if glow > 0.18 && glows < MAX_GLOWS && x > TRACK_RADIUS + 4.0 {
                            glows += 1;
                            let mut halo = ground.halo(color);
                            halo.a *= (glow * 0.75 * fade).min(0.8);
                            window.paint_shadows(
                                cell,
                                Corners::all(px(1.0)),
                                &[BoxShadow {
                                    color: halo,
                                    offset: point(px(0.0), px(0.0)),
                                    blur_radius: px(3.0 + 5.0 * glow),
                                    spread_radius: px(0.5 + 1.0 * glow),
                                }],
                            );
                        }
                        let mut dot = mix(color, peak, ground.turn(flare * intensity, body, wake));
                        dot.a = (lit * fade).clamp(0.0, 1.0);
                        let dot = fill(cell, dot).corner_radii(Corners::all(px(0.8)));
                        if ground == Ground::Dark {
                            window.paint_quad(dot);
                        } else {
                            above.push(dot);
                        }
                    }
                }
                above.into_iter().for_each(|dot| window.paint_quad(dot));
            }

            });
            // The thumb with its soft shadow, a little larger while it is held.
            let grown = held.clamp(0.0, 1.0);
            let thumb = Bounds::new(
                point(origin.x + px(thumb_x - grown), origin.y + px((h - THUMB_HEIGHT) / 2.0 - grown)),
                size(px(THUMB_WIDTH + 2.0 * grown), px(THUMB_HEIGHT + 2.0 * grown)),
            );
            window.paint_shadows(
                thumb,
                Corners::all(px(THUMB_RADIUS + grown)),
                &ground.thumb_shadows(grown),
            );
            window.paint_quad(fill(thumb, ground.thumb()).corner_radii(Corners::all(px(THUMB_RADIUS + grown))));
            let near = looks[0];
            // At Off the mark is the pale grey of that level.
            let color = mix(Tone::Off.color(ground), near.shade.color(), near.strength.clamp(0.0, 1.0));
            let dot = 6.0;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(
                            origin.x + px(thumb_x + (THUMB_WIDTH - dot) / 2.0),
                            origin.y + px((h - dot) / 2.0),
                        ),
                        size(px(dot), px(dot)),
                    ),
                    color,
                )
                .corner_radii(Corners::all(px(dot / 2.0))),
            );
            let travel_px = (w - 2.0 * INSET - THUMB_WIDTH).max(1.0);
            let left = f32::from(origin.x) + INSET + THUMB_WIDTH / 2.0;
            let to_fraction = move |x: Pixels| ((f32::from(x) - left) / travel_px).clamp(0.0, 1.0);
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == gpui::DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && hitbox.is_hovered(window)
                {
                    cx.stop_propagation();
                    MOTION.with_borrow_mut(|motion| {
                        let at = to_fraction(event.position.x);
                        motion.behind = motion.position - at;
                        motion.speed = 0.0;
                        motion.drag = Some(at);
                    });
                    window.only_drags(|window| window.refresh());
                }
            });
            let scope = window.motion_scope();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _cx| {
                if phase != gpui::DispatchPhase::Bubble {
                    return;
                }
                let moved = MOTION.with_borrow_mut(|motion| {
                    let Some(drag) = &mut motion.drag else { return false };
                    let next = to_fraction(event.position.x);
                    std::mem::replace(drag, next) != next
                });
                if moved {
                    window.only_drags(|window| scope.invalidate(window));
                }
            });
            let pick = pick_paint.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                let dragged = MOTION.with_borrow_mut(|motion| {
                    let held = motion.drag.take().is_some();
                    if held {
                        motion.spring.push(motion.speed.clamp(-THROW, THROW));
                    }
                    held
                });
                if !dragged {
                    return;
                }
                let at = nearest(to_fraction(event.position.x), count);
                MOTION.with(|m| m.borrow_mut().pending = Some(at));
                if at != selected {
                    pick(at, window, cx);
                }
                window.refresh();
            });
            window.request_frame_here();
        },
    )
    .w(px(width))
    .h(px(TRACK_HEIGHT));

    div()
        .id("effort-slider")
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(0.0))
        .child(labels)
        .child(
            div()
                .id("effort-slider-track")
                .debug_selector(|| "effort-slider-track".into())
                .when(dsh_ui_prelude::touch::is(), |track| track.cursor_grab())
                .child(track)
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct SliderFixture {
        builds: Rc<Cell<usize>>,
        picks: Rc<RefCell<Vec<usize>>>,
    }

    impl gpui::Render for SliderFixture {
        fn render(&mut self, window: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let sibling = (!window.keeps("effort-stationary-pane", 0)).then(|| {
                self.builds.set(self.builds.get() + 1);
                div().children((0..48).map(|ix| div().child(format!("Stationary row {ix}")))).into_any_element()
            });
            let levels = [("Off", 16.0), ("Low", 20.0), ("Medium", 43.0), ("High", 28.0)]
                .into_iter().map(|(label, width)| Level { label: label.into(), width }).collect();
            let color = gpui::rgb(0x666666).into();
            let picks = self.picks.clone();
            div().size_full()
                .child(div().w(px(332.0)).child(effort_slider(levels, vec![Tone::Off, Tone::Low, Tone::Medium, Tone::High],
                    1, 332.0, color, color, color, color, Ground::Dark,
                    Rc::new(move |at, _, _| picks.borrow_mut().push(at)))))
                .child(div().w_full().h(px(520.0)).child(gpui::kept("effort-stationary-pane", 0, sibling)))
        }
    }

    #[gpui::test]
    fn dragging_effort_repaints_the_thumb_without_rebuilding_the_stationary_pane(cx: &mut gpui::TestAppContext) {
        use crate::stack_segment::measurement::{current, measured};
        let builds = Rc::new(Cell::new(0));
        let picks = Rc::new(RefCell::new(Vec::new()));
        let now = gpui::Instant::now();
        MOTION.with_borrow_mut(|motion| {
            motion.last = now;
            motion.initialised = false;
            motion.drag = None;
            motion.pending = None;
            motion.tone = None;
            motion.flow = 0.0;
            motion.blink = 0.0;
            motion.surge = 0.0;
        });
        let mut unrelated = 0;
        let mut retained = [0; 3];
        let sample = measured(|| {
            let (_, cx) = cx.add_window_view(|_, _| SliderFixture { builds: builds.clone(), picks: picks.clone() });
            gpui::at_test_frame(now, || cx.update(|window, cx| window.draw(cx).clear()));
            let track = cx.debug_bounds("effort-slider-track").expect("the real Effort slider is drawn");
            let pos = |fraction: f32| {
                let travel = f32::from(track.size.width) - 2.0 * INSET - THUMB_WIDTH;
                point(track.left() + px(INSET + THUMB_WIDTH / 2.0 + fraction * travel), track.center().y)
            };
            gpui::at_test_frame(now, || {
                cx.simulate_mouse_move(pos(1.0 / 3.0), None, Default::default());
                cx.simulate_mouse_down(pos(1.0 / 3.0), MouseButton::Left, Default::default());
            });
            assert!(MOTION.with_borrow(|motion| motion.drag.is_some()), "the thumb accepts the press at {track:?}");
            retained[0] = current().retained;
            builds.set(0);
            for frame in 1..=12 {
                gpui::at_test_frame(now + std::time::Duration::from_millis(8 * frame), || {
                    let fraction = 1.0 / 3.0 + (frame as f32) * 0.05;
                    cx.simulate_mouse_move(pos(fraction), MouseButton::Left, Default::default());
                    cx.simulate_frame();
                    let drawn = MOTION.with_borrow(|motion| motion.position);
                    assert!((drawn - fraction).abs() < 0.005,
                        "the painted thumb follows each held move: {drawn} of {fraction}");
                    assert!(picks.borrow().is_empty(), "do not pick before release");
                });
            }
            unrelated = builds.get();
            retained[1] = current().retained;
            gpui::at_test_frame(now + std::time::Duration::from_millis(104), || {
                cx.simulate_mouse_up(pos(0.93), MouseButton::Left, Default::default());
                cx.simulate_frame();
            });
            retained[2] = current().retained;
            assert_eq!(&*picks.borrow(), &[3]);
            assert_eq!(pending(), Some(3));
            assert!(MOTION.with_borrow(|motion| motion.drag.is_none()));
            clear_pending();
        });
        eprintln!("effort slider held moves: sibling={unrelated}, retained={retained:?}, peak={}", sample.peak);
        assert_eq!(unrelated, 0, "the held slider should leave the neighboring pane still");
    }

    fn motion_at_rest(at: usize, tones: &[Tone], now: gpui::Instant) {
        MOTION.with_borrow_mut(|motion| {
            motion.last = now;
            motion.initialised = false;
            (motion.drag, motion.pending, motion.tone) = (None, None, None);
            (motion.kick, motion.surge) = (0.0, 0.0);
            motion.advance(now, fraction(at, tones.len()), tones, Ground::Dark);
        });
    }

    #[test]
    fn a_change_of_level_has_no_step_in_place_or_colour() {
        let tones = [Tone::Off, Tone::Low, Tone::Medium, Tone::High, Tone::XHigh, Tone::Max, Tone::Ultra, Tone::Persistent];
        let start = gpui::Instant::now();
        for (from, to) in [(0, 3), (3, 0), (1, 7), (4, 5), (7, 2)] {
            motion_at_rest(from, &tones, start);
            let mut last = MOTION.with_borrow(Motion::frame);
            let way = fraction(to, 8) - fraction(from, 8);
            let mut beyond: f32 = 0.0;
            for frame in 1..=96 {
                let now = start + std::time::Duration::from_micros(8_333 * frame);
                let next = MOTION.with_borrow_mut(|motion| {
                    motion.advance(now, fraction(to, 8), &tones, Ground::Dark);
                    motion.frame()
                });
                assert!((next.position - last.position).abs() < 0.12 * way.abs(), "{from} to {to}: the thumb jumps at {frame}");
                beyond = beyond.max((next.position - fraction(to, 8)) * way.signum());
                for (at, (was, is)) in last.looks.iter().zip(&next.looks).enumerate() {
                    assert!((is.strength - was.strength).abs() < 0.12, "{from} to {to}: the field pops at {frame}, {at}");
                    if was.strength > 0.1 {
                        let (a, b) = (gpui::Rgba::from(was.shade.color()), gpui::Rgba::from(is.shade.color()));
                        let far = (a.r - b.r).abs().max((a.g - b.g).abs()).max((a.b - b.b).abs());
                        assert!(far < 0.16, "{from} to {to}: the colour steps by {far} at {frame}, {at}");
                    }
                }
                last = next;
            }
            assert!((last.position - fraction(to, 8)).abs() < 0.001);
            assert_eq!(last.looks[LOOKS - 1].strength.round(), if to == 0 { 0.0 } else { 1.0 });
            assert!(beyond < 0.03, "{from} to {to} goes {beyond} too far");
        }
    }

    #[test]
    fn a_colour_change_runs_from_the_thumb_to_the_left_edge() {
        let tones = [Tone::Low, Tone::Max];
        let start = gpui::Instant::now();
        motion_at_rest(0, &tones, start);
        for frame in 1..=20 {
            let now = start + std::time::Duration::from_millis(8 * frame);
            MOTION.with_borrow_mut(|motion| motion.advance(now, 1.0, &tones, Ground::Dark));
        }
        let looks = MOTION.with_borrow(Motion::frame).looks;
        assert!(looks[0].shade.chroma > looks[LOOKS / 2].shade.chroma + 0.02);
        assert!((looks[LOOKS - 1].shade.chroma - Look::of(Tone::Low, Ground::Dark).shade.chroma).abs() < 0.005);
    }

    #[test]
    fn the_glow_is_brightest_behind_the_thumb_and_ends_past_it() {
        for end in [24.0, 90.0, 200.0, 308.0] {
            let glow = |x: f32| under_glow(x, end, 1.0);
            assert!(glow(0.0) < 0.12 && glow(end + GLOW_REACH) == 0.0);
            let steps = end as usize + GLOW_REACH as usize;
            assert!((0..steps).all(|x| (glow(x as f32 + 1.0) - glow(x as f32)).abs() < 0.03), "a step with the thumb at {end}");
        }
        assert!(under_glow(290.0, 308.0, 1.0) > under_glow(120.0, 308.0, 1.0) * 1.5);
    }

    #[test]
    fn halfway_between_two_levels_the_colour_is_no_grey() {
        for ground in [Ground::Dark, Ground::Light] {
            for (a, b) in [(Tone::Medium, Tone::High), (Tone::XHigh, Tone::Max), (Tone::Max, Tone::Ultra), (Tone::Ultra, Tone::Persistent)] {
                let (a, b) = (Shade::of(a.color(ground)), Shade::of(b.color(ground)));
                assert!(a.toward(b, 0.5).chroma > a.chroma.min(b.chroma) * 0.95);
                assert!((a.hue - b.hue).abs() < 2.4, "the way from {a:?} to {b:?} goes round the colours");
            }
            for tone in [Tone::Low, Tone::Medium, Tone::XHigh, Tone::Max, Tone::Ultra, Tone::Persistent] {
                let (was, is) = (gpui::Rgba::from(tone.color(ground)), gpui::Rgba::from(Shade::of(tone.color(ground)).color()));
                assert!((was.r - is.r).abs().max((was.g - is.g).abs()).max((was.b - is.b).abs()) < 0.004, "{tone:?}");
            }
        }
    }

    #[test]
    fn the_whale_and_the_sign_stand_out_on_both_grounds() {
        // The dots around them at their densest, just behind the thumb.
        let plain = 1.0;
        for (ground, track) in [(Ground::Dark, 0x3c3c40), (Ground::Light, 0xf0f1f3)] {
            for (tone, whale, sign, body) in [(Tone::Max, 1.0, 0.0, 0.9), (Tone::Ultra, 1.0, 0.0, 0.9), (Tone::Persistent, 0.0, 1.0, 0.5)] {
                let shade = Shade::of(tone.color(ground));
                let seen = |dot: Hsla, alpha: f32| Shade::of(mix(gpui::rgb(track).into(), dot, alpha)).light;
                let around = seen(shade.color(), plain * (1.0 - ground.quiet(whale, sign)));
                let lit = seen(mix(shade.color(), ground.lit(shade), ground.turn(0.0, body, 0.0)), 1.0);
                let way = if ground == Ground::Dark { lit - around } else { around - lit };
                assert!(way > 0.12, "{tone:?} on {ground:?}: {around} around, {lit} lit");
            }
        }
    }

    #[test]
    fn a_grey_level_takes_no_hue_from_the_next_level() {
        for ground in [Ground::Dark, Ground::Light] {
            for tone in [Tone::Off, Tone::Low] {
                // A grey passes its chroma on and takes the other colour's hue.
                let chroma = Shade::of(tone.color(ground)).chroma;
                assert!(chroma < 0.001, "{tone:?} on {ground:?}: {chroma}");
            }
        }
    }

    #[test]
    fn every_level_name_has_its_own_place() {
        let stops = |count: usize| -> Vec<f32> { (0..count).map(|at| 24.0 + fraction(at, count) * 284.0).collect() };
        // Off, Low, Medium, High, Extra high, Maximum, Ultra; then longer names
        // and the narrowest card.
        let gpt = [20.0, 22.0, 43.0, 25.0, 53.0, 51.0, 27.0];
        let long = [38.0, 78.0, 43.0, 45.0, 47.0, 84.0, 84.0];
        for (names, room, whole) in [(&gpt, 332.0, true), (&long, 332.0, false), (&gpt, 212.0, false)] {
            let centres: Vec<f32> = stops(7).iter().map(|x| x * room / 332.0).collect();
            let (places, size) = arrange(names, &centres, room);
            assert!((LABEL_MIN_SIZE..=LABEL_SIZE).contains(&size));
            assert!(places[0].0 >= -0.01 && places[6].0 + places[6].1 <= room + 0.01);
            for pair in places.windows(2) {
                assert!(pair[0].0 + pair[0].1 + LABEL_GAP <= pair[1].0 + 0.01, "{places:?}");
            }
            if whole {
                assert_eq!(size, LABEL_SIZE);
                assert!(places.iter().zip(names).all(|((_, wide), name)| wide == name));
            }
        }
        // The eight short names of the longest list stay by their stops.
        let short = [17.0, 22.0, 24.0, 26.0, 33.0, 23.0, 27.0, 53.0];
        let centres: Vec<f32> = stops(8).iter().map(|x| x + LABEL_SPILL).collect();
        let (places, size) = arrange(&short, &centres, 332.0 + 2.0 * LABEL_SPILL);
        assert_eq!(size, LABEL_SIZE);
        for ((left, wide), stop) in places.iter().zip(&centres) {
            assert!((left + wide / 2.0 - stop).abs() < 4.0, "{places:?} for {centres:?}");
        }
        // Names with room stay centred under their stops.
        let (places, _) = arrange(&[22.0, 43.0, 25.0], &stops(3), 332.0);
        assert!(places.iter().zip(stops(3)).all(|((left, wide), stop)| (left + wide / 2.0 - stop).abs() < 0.01));
    }

    #[test]
    fn fractions_span_the_track_and_snap_back() {
        assert_eq!(fraction(0, 6), 0.0);
        assert_eq!(fraction(5, 6), 1.0);
        for at in 0..6 {
            assert_eq!(nearest(fraction(at, 6), 6), at);
        }
        assert_eq!(nearest(-0.4, 6), 0);
        assert_eq!(nearest(1.7, 6), 5);
        assert_eq!(nearest(0.31, 6), 2);
    }

    #[test]
    fn tones_follow_level_ids() {
        assert_eq!(Tone::of(Some("off"), "Off"), Tone::Off);
        assert_eq!(Tone::of(Some("low"), "Low"), Tone::Low);
        assert_eq!(Tone::of(Some("medium"), "Medium"), Tone::Medium);
        assert_eq!(Tone::of(Some("high"), "High"), Tone::High);
        assert_eq!(Tone::of(Some("xhigh"), "X High"), Tone::XHigh);
        assert_eq!(Tone::of(None, "X high"), Tone::XHigh);
        assert_eq!(Tone::of(Some("max"), "Max"), Tone::Max);
        assert_eq!(Tone::of(Some("ultra"), "Ultra"), Tone::Ultra);
        assert_eq!(Tone::of(Some("persistent"), "Persistent"), Tone::Persistent);
    }

    #[test]
    fn dots_stay_inside_the_rounded_left_corners() {
        let h = TRACK_HEIGHT;
        // Tucked into a left corner square, a dot pokes past the curve.
        assert!(outside_corner(3.0, 2.0, 2.6, h));
        assert!(outside_corner(3.0, h - 4.6, 2.6, h));
        // Off the curve, or right of it, a dot stays.
        assert!(!outside_corner(TRACK_RADIUS - 4.0, TRACK_RADIUS - 4.0, 2.6, h));
        assert!(!outside_corner(TRACK_RADIUS + 1.0, 2.0, 2.6, h));
        assert!(!outside_corner(3.0, h / 2.0, 2.6, h));
    }

    #[test]
    fn density_ramps_toward_the_thumb() {
        assert!(density(0.0) < density(0.5));
        assert!(density(0.5) < density(1.0));
        assert!((density(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn liveliness_grows_with_effort() {
        let tones = [Tone::Off, Tone::Low, Tone::Medium, Tone::High, Tone::XHigh, Tone::Max];
        for pair in tones.windows(2) {
            assert!(pair[0].intensity() < pair[1].intensity());
            assert!(flow_speed(pair[0].intensity()) < flow_speed(pair[1].intensity()));
            assert!(blink_rate(pair[0].intensity()) < blink_rate(pair[1].intensity()));
        }
    }

    #[test]
    fn whale_lights_its_body_and_leaves_a_wake() {
        let (h, end) = (40.0, 300.0);
        // Find the head at t = 1 s and sample the body centre and empty water.
        let length = h * WHALE_LENGTH;
        let head = head_at(1.0, end, length);
        let mid = mid_at(1.0, h);
        let (inside, _) = whale_light(head + length * 0.35, mid - 2.0, end, h, 1.0);
        let (outside, _) = whale_light(head - 30.0, mid, end, h, 1.0);
        assert!(inside > 0.7, "body {inside}");
        assert!(outside < 0.01, "water {outside}");
        let wakes = (0..60).map(|i| whale_light(head + length * (1.02 + i as f32 * 0.015), mid, end, h, 1.0).1);
        assert!(wakes.fold(0.0f32, f32::max) > 0.2);
    }

    #[test]
    fn the_infinity_sign_has_two_loops_and_a_light_that_runs_round() {
        let (h, end) = (TRACK_HEIGHT, 300.0);
        let sign = |drawn, t| Infinity::new(end, h, drawn, t);
        let whole = sign(1.0, 0.0);
        // The crossing and both ends are lit, the holes and the rest are not.
        let reach = h * 1.75;
        for x in [end / 2.0, end / 2.0 - reach, end / 2.0 + reach] {
            assert!(whole.light(x, h / 2.0) > 0.45, "{x}");
        }
        for x in [end / 2.0 - reach * 0.6, end / 2.0 + reach * 0.6, 20.0, end - 10.0] {
            assert_eq!(whole.light(x, h / 2.0), 0.0, "{x}");
        }
        // It stays inside the track, and is drawn bit by bit.
        assert!(whole.points.iter().all(|(_, y)| (3.0..h - 3.0).contains(y)));
        assert!(sign(0.0, 0.0).points.is_empty() && sign(0.5, 0.0).points.len() == Infinity::POINTS / 2);
        // The light passes the same place once per round.
        let (x, y) = whole.points[Infinity::POINTS / 4];
        let at = |part: f32| sign(1.0, LOOP_PERIOD * part).light(x, y);
        assert!(at(0.26) > 0.9 && at(0.2) < 0.55 && at(0.8) < 0.6);
    }

    /// Writes the infinity sign as dots to $INFINITY_PGM, for a look at it.
    #[test]
    #[ignore]
    fn render_infinity_preview() {
        let Ok(path) = std::env::var("INFINITY_PGM") else { return };
        let (h, end, scale) = (TRACK_HEIGHT, 300.0f32, 4.0f32);
        let sign = Infinity::new(end, h, 1.0, 1.0);
        let (w, hh) = ((end * scale) as usize, (h * scale) as usize);
        let mut out = format!("P2\n{w} {hh}\n255\n");
        for py in 0..hh {
            for px_ in 0..w {
                let (c, r) = ((px_ as f32 / scale / PITCH).floor(), ((py as f32 / scale - 3.0) / PITCH).floor());
                let (dx, dy) = (px_ as f32 / scale - c * PITCH, py as f32 / scale - 3.0 - r * PITCH);
                let dot = dx < DOT && dy < DOT && (0.0..8.0).contains(&r);
                let light = sign.light(c * PITCH + DOT / 2.0, 3.0 + r * PITCH + DOT / 2.0);
                let value = if dot { (0.2 + 0.8 * light) * 255.0 } else { 20.0 };
                out.push_str(&format!("{} ", value as u8));
            }
            out.push('\n');
        }
        std::fs::write(path, out).unwrap();
    }

    /// Writes the whale mask to $WHALE_PGM (run with --ignored) for a visual check.
    #[test]
    #[ignore]
    fn render_whale_preview() {
        let Ok(path) = std::env::var("WHALE_PGM") else { return };
        let (h, end, scale) = (40.0f32, 300.0f32, 4usize);
        let length = h * WHALE_LENGTH;
        let t = SWIM_PERIOD * 0.36;
        let head = head_at(t, end, length);
        let (w, hh) = ((length * 1.6) as usize * scale, h as usize * scale);
        let mut out = format!("P2\n{w} {hh}\n255\n");
        for py in 0..hh {
            for px_ in 0..w {
                let x = head - 10.0 + px_ as f32 / scale as f32;
                let y = py as f32 / scale as f32;
                let (b, wk) = whale_light(x, y, end, h, t);
                out.push_str(&format!("{} ", ((b + wk * 0.5).min(1.0) * 255.0) as u8));
            }
            out.push('\n');
        }
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn pulse_is_a_short_flare() {
        assert!((pulse(0.5) - 1.0).abs() < 1e-6);
        assert!(pulse(0.0) < 1e-6);
        assert!(pulse(0.25) < 0.02);
        assert!((pulse(1.5) - pulse(0.5)).abs() < 1e-6);
    }

}
