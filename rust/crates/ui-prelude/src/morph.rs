//! Text that turns into its next value.
//!
//! [`morph`] draws one line of text. When the text changes, the parts both
//! values share slide to their new place, new ones fade in, old ones fade out,
//! digits roll, and the width follows, after Torph (<https://torph.dev>).
//! Motion is painted over the finished layout, so it looks the same on Metal,
//! WebGPU and WebGL2. At rest the element is the plain text.
//!
//! [`Morph::by_words`] is the calmer change of a title that runs: whole words
//! slide or fade, and what is next to the text does not move along.
//! [`Morph::rising`] is for sentences: one that shares little with the next
//! moves up and out of the line while the next one comes from below.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_core::spring::Instant;
use gpui::{
    AnyElement, App, Bounds, ContentMask, Element, ElementId, GlobalElementId, Hsla, InspectorElementId,
    IntoElement, LayoutId, PaintMotion, Pixels, ShapedLine, SharedString, Style, StyledText,
    TextRun, Window, point, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::metrics::motion::{EASE_IN, EASE_OUT, GLIDE, cubic_bezier};
use crate::surface::reduced_motion;

/// Torph's duration.
const DURATION: Duration = Duration::from_millis(400);
/// When new text starts to show and how long it takes, as parts of the whole.
const ENTER: (f32, f32) = (0.15, 0.45);
/// How long old text takes to go.
const LEAVE: f32 = 0.35;
/// Size new text grows from and old text shrinks to.
const SCALE: f32 = 0.92;
/// Way of a rolling digit, in line heights.
const ROLL: f32 = 0.7;

/// Seconds of a change by words: a kept word slides, a new one comes, each a
/// little after the one before it, and an old one goes.
const SLIDE: f32 = 0.62;
const COME: f32 = 0.42;
const COME_AFTER: f32 = 0.02;
const COME_STEP: f32 = 0.026;
const GO: f32 = 0.26;

/// Seconds in which a line moves up and out, until the next one follows, and
/// how long that one takes.
const RISE_GO: f32 = 0.24;
const RISE_AFTER: f32 = 0.09;
const RISE_COME: f32 = 0.48;
/// Way of both, in line heights.
const RISE: f32 = 0.6;
/// Share of the letters that two texts have in common, below which the whole
/// line moves up.
const ALIKE: f32 = 1.0 / 3.0;

/// Draw `text`, morphing from what the element with this `key` drew before.
/// The key is unique among its siblings' descendants, as every element id is.
pub fn morph(key: impl Into<SharedString>, text: impl Into<SharedString>) -> Morph {
    let text = text.into();
    Morph { key: key.into(), rest: StyledText::new(text.clone()).into_any_element(), text, light: None, words: false, rises: false }
}

/// Element of [`morph`].
pub struct Morph {
    key: SharedString,
    text: SharedString,
    rest: AnyElement,
    light: Option<Light>,
    words: bool,
    rises: bool,
}

/// The light that passes over a line while what it names runs.
#[derive(Clone, Copy)]
pub struct Light {
    pub tint: Hsla,
    /// Where it is this long after the line came, as an offset of
    /// [`StyledText::with_glyph_highlight`].
    pub place: fn(Duration) -> Option<f32>,
}

impl Morph {
    /// Change by whole words: those in both texts slide to their new place, the
    /// others fade where they stand, and the text has its new width at once.
    /// `light` passes on over the words that move.
    pub fn by_words(mut self, light: Light) -> Self {
        self.words = true;
        self.lit(light)
    }

    /// Move the whole line up when the next text shares less than a third of its
    /// letters with this one, instead of the few parts they share.
    pub fn rising(mut self) -> Self {
        self.rises = true;
        self
    }

    /// Let `light` pass on over the text while it changes.
    pub fn lit(mut self, light: Light) -> Self {
        self.light = Some(light);
        self
    }

    /// Draw `element`, which shows the same text, while nothing moves.
    pub fn at_rest(mut self, element: impl IntoElement) -> Self {
        self.rest = element.into_any_element();
        self
    }
}

/// Where a part of the new text comes from.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    /// The same text, at these bytes of the old one.
    Same(Range<usize>),
    /// A digit in the place of another one.
    Roll,
    New,
}

/// What moves in a change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum By {
    #[default]
    Letters,
    Words,
    /// The old line goes up and the new one follows it.
    Line,
}

/// How the old text becomes the new one.
#[derive(Clone, Debug, Default, PartialEq)]
struct Change {
    parts: Vec<(Range<usize>, Source)>,
    /// Old parts that go, and whether they roll.
    gone: Vec<(Range<usize>, bool)>,
}

/// A part on its way out.
struct Leaving {
    line: ShapedLine,
    x: f32,
    /// Where it was above or below the line, in line heights.
    y: f32,
    /// How far it goes along with the text around it.
    drift: f32,
    opacity: f32,
    roll: bool,
    by: By,
    since: Instant,
}

impl Leaving {
    /// How far it has gone, from 0 to 1.
    fn gone(&self) -> f32 {
        let share = match self.by {
            By::Letters => progress(self.since) / LEAVE,
            By::Words => elapsed(self.since) / GO,
            By::Line => elapsed(self.since) / RISE_GO,
        };
        share.min(1.0)
    }
}

/// A part on its way in, or sliding.
struct Part {
    range: Range<usize>,
    x: f32,
    from: f32,
    source: Source,
    /// Opacity it had when the text changed.
    opacity: f32,
    /// Seconds until it starts to come, in a change by words.
    delay: f32,
}

#[derive(Default)]
struct State {
    text: SharedString,
    width: f32,
    from_width: f32,
    since: Option<Instant>,
    parts: Vec<Part>,
    leaving: Vec<Leaving>,
    /// Digits roll up when the value grows.
    up: bool,
    /// The text took more than one line when it last was at rest.
    wrapped: bool,
    /// What moves in the change under way, and how many seconds it takes.
    by: By,
    whole: f32,
    /// How far the text was below its line before the change, in line heights.
    from_below: f32,
    /// Width the text was given when it was last painted, and before the change.
    room: f32,
    from_room: f32,
    light: Option<(Light, Instant)>,
}

impl IntoElement for Morph {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

/// Exponential ease out, as Torph's `cubic-bezier(0.19, 1, 0.22, 1)`.
fn ease(t: f32) -> f32 {
    if t >= 1.0 { 1.0 } else { 1.0 - 2.0_f32.powf(-10.0 * t) }
}

fn elapsed(since: Instant) -> f32 {
    gpui::frame_now().saturating_duration_since(since).as_secs_f32()
}

fn progress(since: Instant) -> f32 {
    (elapsed(since) / DURATION.as_secs_f32()).min(1.0)
}

fn entered(t: f32) -> f32 {
    ((t - ENTER.0) / ENTER.1).clamp(0.0, 1.0)
}

impl State {
    fn moving(&self) -> bool {
        self.since.is_some_and(|since| elapsed(since) < self.whole)
    }

    /// The motion under way moves what is next to the text.
    fn resizing(&self) -> bool {
        self.by == By::Letters && self.moving() && (self.shown_width() - self.width).abs() > 0.05
    }

    /// Progress of the motion under way; 1 at rest.
    fn now(&self) -> f32 {
        self.since.map_or(1.0, progress)
    }

    fn shown_width(&self) -> f32 {
        if self.by != By::Letters {
            // As wide as the plain text is laid out, or what is next to it
            // would move once more when the change ends.
            return self.width.ceil();
        }
        self.from_width + (self.width - self.from_width) * ease(self.now())
    }

    /// Offset from its place, and opacity, of the old text at byte `at`.
    fn shown(&self, at: usize) -> (f32, f32) {
        let t = self.now();
        self.parts.iter().find(|part| part.range.contains(&at)).map_or((0.0, 1.0), |part| {
            match self.by {
                By::Letters => {}
                By::Words => return self.word(part),
                By::Line => return (0.0, self.risen()),
            }
            let offset = (part.from - part.x) * (1.0 - ease(t));
            let opacity = match part.source {
                Source::Same(_) => part.opacity + (1.0 - part.opacity) * t,
                _ => entered(t),
            };
            (offset, opacity)
        })
    }

    /// How far the new line has come up, from 0 to 1. It gets its place and its
    /// opacity together.
    fn risen(&self) -> f32 {
        let spent = self.since.map_or(f32::MAX, elapsed);
        cubic_bezier(GLIDE, (spent - RISE_AFTER) / RISE_COME)
    }

    /// How far the text is below its line, in line heights.
    fn below(&self) -> f32 {
        match self.by {
            By::Line => RISE * (1.0 - self.risen()),
            _ => self.from_below * (1.0 - ease(self.now())),
        }
    }

    /// The same as [`Self::shown`] for a part of a change by words.
    fn word(&self, part: &Part) -> (f32, f32) {
        let spent = self.since.map_or(f32::MAX, elapsed);
        let offset = (part.from - part.x) * (1.0 - cubic_bezier(GLIDE, spent / SLIDE));
        let opacity = match part.source {
            Source::Same(_) => part.opacity + (1.0 - part.opacity) * (spent / COME).min(1.0),
            _ => cubic_bezier(EASE_OUT, (spent - part.delay) / COME),
        };
        (offset, opacity)
    }

    /// Width the light passes over.
    fn lit_width(&self) -> f32 {
        if self.by == By::Letters {
            return self.shown_width();
        }
        let spent = self.since.map_or(f32::MAX, elapsed);
        self.from_width + (self.width - self.from_width) * cubic_bezier(GLIDE, spent / SLIDE)
    }

    /// Start towards `text`. `shape` lays out a piece of text in one line.
    fn change(&mut self, text: &SharedString, by: By, shape: impl Fn(SharedString) -> ShapedLine) {
        let old = shape(self.text.clone());
        let new = shape(text.clone());
        let words = by == By::Words;
        let (by, change) = match by {
            By::Letters => (by, diff(&self.text, text)),
            By::Words => (by, by_words(&self.text, text)),
            By::Line => {
                let change = diff(&self.text, text);
                if !self.text.is_empty() && change.alike(&self.text, text) < ALIKE {
                    (by, self.by_line(text))
                } else {
                    (By::Letters, change)
                }
            }
        };
        let below = self.below();
        let x = |line: &ShapedLine, at: usize| f32::from(line.x_for_index(at));
        let mut parts: Vec<Part> = Vec::with_capacity(change.parts.len());
        for (range, source) in change.parts {
            let place = x(&new, range.start);
            let (from, opacity) = match &source {
                Source::Same(was) => {
                    let (offset, opacity) = self.shown(was.start);
                    (x(&old, was.start) + offset, opacity)
                }
                _ => (place, 0.0),
            };
            parts.push(Part { range, x: place, from, source, opacity, delay: 0.0 });
        }
        // New text keeps the distance to the kept text before it. A new word
        // stands still and only waits for its turn.
        let mut lead = None;
        let mut delay = COME_AFTER;
        for part in &mut parts {
            match part.source {
                Source::Same(_) => lead = Some(part.from - part.x),
                _ if words => {
                    part.delay = delay;
                    delay += COME_STEP;
                }
                _ => part.from = part.x + lead.unwrap_or(0.0) * 0.5,
            }
        }
        let now = gpui::frame_now();
        let mut leaving = std::mem::take(&mut self.leaving);
        leaving.retain(|part| part.gone() < 1.0);
        for (range, roll) in change.gone {
            let (offset, opacity) = self.shown(range.start);
            let place = x(&old, range.start) + offset;
            let drift = parts
                .iter()
                .filter(|part| !words && matches!(&part.source, Source::Same(was) if was.end <= range.start))
                .next_back()
                .map_or(0.0, |part| part.x - part.from);
            if opacity > 0.01 {
                let line = shape(SharedString::from(self.text[range].to_owned()));
                leaving.push(Leaving { line, x: place, y: below, drift, opacity, roll, by, since: now });
            }
        }
        self.up = grows(&self.text, text);
        self.from_width = if by == By::Letters { self.shown_width() } else { self.lit_width() };
        self.from_room = if self.moving() { self.from_room.max(self.room) } else { self.room };
        self.by = by;
        self.from_below = below;
        self.whole = match by {
            By::Letters => DURATION.as_secs_f32(),
            By::Words => SLIDE.max(delay - COME_STEP + COME),
            By::Line => RISE_AFTER + RISE_COME,
        };
        self.width = f32::from(new.width);
        self.text = text.clone();
        self.parts = parts;
        self.leaving = leaving;
        self.since = Some(now);
    }

    /// The whole line gives way to `text`; what still moves goes from where it is.
    fn by_line(&self, text: &str) -> Change {
        let gone = if self.moving() && self.by != By::Line {
            self.parts.iter().map(|part| (part.range.clone(), false)).collect()
        } else {
            vec![(0..self.text.len(), false)]
        };
        Change { parts: vec![(0..text.len(), Source::New)], gone }
    }

    fn rest(&mut self, text: &SharedString, width: f32) {
        self.text = text.clone();
        self.width = width;
        self.from_width = width;
        self.since = None;
        self.from_below = 0.0;
        self.parts.clear();
        self.leaving.clear();
    }
}

/// Lay out `text` in one line with the style in force.
fn shape(text: SharedString, window: &Window) -> ShapedLine {
    let style = window.text_style();
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = style.font_size.to_pixels(window.rem_size());
    window.text_system().shape_line(text, size, &[run], None)
}

impl Element for Morph {
    type RequestLayoutState = bool;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name(self.key.clone()))
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, bool) {
        let text = self.text.clone();
        let light = self.light;
        let by = match (self.words, self.rises) {
            (true, _) => By::Words,
            (_, true) => By::Line,
            _ => By::Letters,
        };
        let width = id.and_then(|id| {
            window.with_element_state(id, |shared: Option<Rc<RefCell<State>>>, window| {
                let known = shared.is_some();
                let shared = shared.unwrap_or_default();
                let mut state = shared.borrow_mut();
                state.light = light.map(|light| (light, state.light.map_or_else(gpui::frame_now, |(_, since)| since)));
                let single = !text.contains('\n') && !state.text.contains('\n') && !state.wrapped;
                if !known || !single || reduced_motion() {
                    if !known || state.text != text {
                        state.rest(&text, if single { f32::from(shape(text.clone(), window).width) } else { 0.0 });
                    }
                } else if state.text != text {
                    state.change(&text, by, |text| shape(text, window));
                }
                let width = state.moving().then(|| state.shown_width());
                drop(state);
                (width, shared)
            })
        });
        let rest = self.rest.request_layout(window, cx);
        let mut style = Style::default();
        if let Some(width) = width {
            style.size = size(px(width).into(), window.line_height().into());
            if by == By::Words {
                style.max_size.width = relative(1.0).into();
            }
        }
        (window.request_layout(style, [rest], cx), width.is_some())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.rest.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        moving: &mut bool,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if !*moving {
            self.rest.paint(window, cx);
        }
        let Some(id) = id else { return };
        window.with_element_state(id, |state: Option<Rc<RefCell<State>>>, window| {
            let state = state.unwrap_or_default();
            state.borrow_mut().room = f32::from(bounds.size.width);
            if !*moving {
                state.borrow_mut().wrapped = bounds.size.height > window.line_height() * 1.5;
            } else if state.borrow().resizing() {
                window.request_frame_here();
                state.borrow().paint(bounds, window, cx);
            } else {
                let again = state.clone();
                window.paint_live(
                    gpui::frame_now(),
                    |window| state.borrow().paint(bounds, window, cx),
                    Rc::new(move |now, window, cx| {
                        let state = again.borrow();
                        state.paint(bounds, window, cx);
                        state.moving().then_some(now)
                    }),
                );
            }
            ((), state)
        });
    }
}

impl State {
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let t = self.now();
        let height = bounds.size.height;
        // A digit rolls inside its line, and text in a narrow place is cut off.
        let room = px(2.0);
        // Words of the old text go where they stood, beside a shorter new one.
        let right = if self.by != By::Letters { bounds.right().max(bounds.left() + px(self.from_room)) } else { bounds.right() };
        let mask = ContentMask {
            bounds: Bounds::from_corners(
                point(bounds.left() - room, bounds.top()),
                point(right + room, bounds.bottom()),
            ),
        };
        let part = |line: &ShapedLine, x: f32, y: f32, scale: f32, opacity: f32, window: &mut Window, cx: &mut App| {
            if opacity <= 0.0 {
                return;
            }
            let origin = point(bounds.left() + px(x), bounds.top());
            let motion = PaintMotion {
                origin: point(origin.x + line.width / 2.0, origin.y + height / 2.0),
                scale,
                shift: point(px(0.0), height * y),
                opacity,
            };
            window.with_paint_motion(motion, |window| {
                let _ = line.paint(origin, height, window, cx);
            });
        };
        let way = if self.up { 1.0 } else { -1.0 };
        let mut draw = |window: &mut Window| {
            for old in &self.leaving {
                let gone = old.gone();
                if old.by != By::Letters {
                    let gone = cubic_bezier(EASE_IN, gone);
                    let y = if old.by == By::Line { old.y - RISE * gone } else { old.y };
                    part(&old.line, old.x, y, 1.0, old.opacity * (1.0 - gone), window, cx);
                    continue;
                }
                let x = old.x + old.drift * ease(progress(old.since));
                let (y, scale) = if old.roll {
                    (-way * ROLL * ease(progress(old.since)), 1.0)
                } else {
                    (0.0, 1.0 - (1.0 - SCALE) * gone)
                };
                part(&old.line, x, old.y + y, scale, old.opacity * (1.0 - gone), window, cx);
            }
            for new in &self.parts {
                let line = shape(SharedString::from(self.text[new.range.clone()].to_owned()), window);
                if self.by == By::Line {
                    part(&line, new.x, self.below(), 1.0, self.risen(), window, cx);
                    continue;
                }
                if self.by == By::Words {
                    let (offset, opacity) = self.word(new);
                    part(&line, new.x + offset, 0.0, 1.0, opacity, window, cx);
                    continue;
                }
                let x = new.x + (new.from - new.x) * (1.0 - ease(t));
                let (y, scale, opacity) = match new.source {
                    Source::Same(_) => (0.0, 1.0, new.opacity + (1.0 - new.opacity) * t),
                    Source::Roll => (way * ROLL * (1.0 - ease(t)), 1.0, (t / LEAVE).min(1.0)),
                    Source::New => (0.0, SCALE + (1.0 - SCALE) * entered(t), entered(t)),
                };
                part(&line, x, self.below() + y, scale, opacity, window, cx);
            }
        };
        let light = self.light.and_then(|(light, since)| {
            Some((light.tint, (light.place)(gpui::frame_now().saturating_duration_since(since))?))
        });
        window.with_content_mask(Some(mask), |window| match light {
            Some((tint, offset)) => {
                let lit = Bounds::new(bounds.origin, size(px(self.lit_width()), height));
                window.with_glyph_highlight(lit, tint, offset, draw);
            }
            None => draw(window),
        });
    }
}

/// The value of the first number in both texts grows.
fn grows(old: &str, new: &str) -> bool {
    let number = |text: &str| {
        let digits: String = text
            .chars()
            .skip_while(|ch| !ch.is_ascii_digit())
            .take_while(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ','))
            .filter(|ch| *ch != ',')
            .collect();
        digits.trim_end_matches('.').parse::<f64>().ok()
    };
    match (number(old), number(new)) {
        (Some(old), Some(new)) => new >= old,
        _ => true,
    }
}

/// Words, numbers, spaces and signs; text written without spaces falls into
/// its characters.
fn words(text: &str) -> Vec<Range<usize>> {
    let kind = |cluster: &str| match cluster.chars().next() {
        Some(ch) if ch.is_ascii_digit() => 1,
        Some(ch) if ch.is_alphabetic() && u32::from(ch) < 0x2E80 => 2,
        _ => 0,
    };
    let mut out: Vec<(Range<usize>, u8)> = Vec::new();
    for (at, cluster) in text.grapheme_indices(true) {
        let end = at + cluster.len();
        match out.last_mut() {
            Some((range, last)) if *last != 0 && *last == kind(cluster) => range.end = end,
            _ => out.push((at..end, kind(cluster))),
        }
    }
    out.into_iter().map(|(range, _)| range).collect()
}

/// The words of `text` without the spaces between them.
fn spaced(text: &str) -> impl Iterator<Item = Range<usize>> {
    text.split_inclusive(' ').scan(0, |at, word| {
        let start = *at;
        *at += word.len();
        Some(start..start + word.trim_end_matches(' ').len())
    }).filter(|word| !word.is_empty())
}

/// How `old` becomes `new` when whole words slide, come and go.
fn by_words(old: &str, new: &str) -> Change {
    let mut left: Vec<Range<usize>> = spaced(old).collect();
    let mut change = Change::default();
    for word in spaced(new) {
        let source = match left.iter().position(|was| old[was.clone()] == new[word.clone()]) {
            Some(at) => Source::Same(left.remove(at)),
            None => Source::New,
        };
        change.parts.push((word, source));
    }
    change.gone.extend(left.into_iter().map(|word| (word, false)));
    change
}

fn diff(old: &str, new: &str) -> Change {
    let (a, b) = (words(old), words(new));
    // Longest common subsequence of the words, spaces counting little.
    let weight = |range: &Range<usize>| {
        let word = &old[range.clone()];
        if word.trim().is_empty() { 1 } else { 1 + 4 * word.chars().count() }
    };
    let same = |i: usize, j: usize| old[a[i].clone()] == new[b[j].clone()];
    let mut best = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            best[i][j] = best[i + 1][j].max(best[i][j + 1]);
            if same(i, j) {
                best[i][j] = best[i][j].max(best[i + 1][j + 1] + weight(&a[i]));
            }
        }
    }
    let mut change = Change::default();
    let (mut i, mut j) = (0, 0);
    let (mut was, mut is) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && same(i, j) && best[i][j] == best[i + 1][j + 1] + weight(&a[i]) {
            change.replace((old, &a[was..i]), (new, &b[is..j]));
            change.keep(a[i].clone(), b[j].clone());
            i += 1;
            j += 1;
            (was, is) = (i, j);
        } else if j >= b.len() || (i < a.len() && best[i + 1][j] >= best[i][j + 1]) {
            i += 1;
        } else {
            j += 1;
        }
    }
    change.replace((old, &a[was..]), (new, &b[is..]));
    change
}

impl Change {
    /// Share of the letters and digits of the longer text that stay or roll.
    fn alike(&self, old: &str, new: &str) -> f32 {
        let letters = |text: &str| text.chars().filter(|ch| ch.is_alphanumeric()).count();
        let kept: usize = self
            .parts
            .iter()
            .filter(|(_, source)| *source != Source::New)
            .map(|(range, _)| letters(&new[range.clone()]))
            .sum();
        kept as f32 / letters(old).max(letters(new)).max(1) as f32
    }

    /// The same text in both; joined to the kept text right before it.
    fn keep(&mut self, was: Range<usize>, is: Range<usize>) {
        if was.is_empty() {
            return;
        }
        if let Some((range, Source::Same(old))) = self.parts.last_mut()
            && range.end == is.start
            && old.end == was.start
        {
            range.end = is.end;
            old.end = was.end;
        } else {
            self.parts.push((is, Source::Same(was)));
        }
    }

    /// Words that take the place of others.
    fn replace(&mut self, (old, was): (&str, &[Range<usize>]), (new, is): (&str, &[Range<usize>])) {
        if was.len() == is.len() {
            for (was, is) in was.iter().zip(is) {
                self.word(old, was.clone(), new, is.clone());
            }
            return;
        }
        for range in was {
            self.gone.push((range.clone(), false));
        }
        for range in is {
            self.parts.push((range.clone(), Source::New));
        }
    }

    /// One word that takes the place of another.
    fn word(&mut self, old: &str, was: Range<usize>, new: &str, is: Range<usize>) {
        let (a, b) = (&old[was.clone()], &new[is.clone()]);
        let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if digits(a) && digits(b) {
            // The ones stand under the ones.
            let shared = a.len().min(b.len());
            for at in was.start..was.end - shared {
                self.gone.push((at..at + 1, true));
            }
            for at in is.start..is.end - shared {
                self.parts.push((at..at + 1, Source::Roll));
            }
            for (i, j) in (was.end - shared..was.end).zip(is.end - shared..is.end) {
                if old.as_bytes()[i] == new.as_bytes()[j] {
                    self.keep(i..i + 1, j..j + 1);
                } else {
                    self.gone.push((i..i + 1, true));
                    self.parts.push((j..j + 1, Source::Roll));
                }
            }
            return;
        }
        let (x, y): (Vec<&str>, Vec<&str>) = (a.graphemes(true).collect(), b.graphemes(true).collect());
        let head = x.iter().zip(&y).take_while(|(x, y)| x == y).count();
        let rest = x.len().min(y.len()) - head;
        let tail = x.iter().rev().zip(y.iter().rev()).take(rest).take_while(|(x, y)| x == y).count();
        if (head + tail) * 2 < x.len().min(y.len()) || head + tail == 0 {
            self.gone.push((was, false));
            self.parts.push((is, Source::New));
            return;
        }
        let bytes = |parts: &[&str]| parts.iter().map(|part| part.len()).sum::<usize>();
        let (front, back) = (bytes(&x[..head]), bytes(&x[x.len() - tail..]));
        self.keep(was.start..was.start + front, is.start..is.start + front);
        if was.end - back > was.start + front {
            self.gone.push((was.start + front..was.end - back, false));
        }
        if is.end - back > is.start + front {
            self.parts.push((is.start + front..is.end - back, Source::New));
        }
        self.keep(was.end - back..was.end, is.end - back..is.end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext, div, prelude::*};

    fn told(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
        let change = diff(old, new);
        let parts = change
            .parts
            .iter()
            .map(|(range, source)| {
                let mark = match source {
                    Source::Same(was) => {
                        assert_eq!(old[was.clone()], new[range.clone()]);
                        "="
                    }
                    Source::Roll => "^",
                    Source::New => "+",
                };
                format!("{mark}{}", &new[range.clone()])
            })
            .collect();
        let gone = change.gone.iter().map(|(range, _)| old[range.clone()].to_owned()).collect();
        // The parts make up the new text without a gap.
        let mut at = 0;
        for (range, _) in &change.parts {
            assert_eq!(range.start, at, "{old} -> {new}");
            at = range.end;
        }
        assert_eq!(at, new.len());
        (parts, gone)
    }

    #[test]
    fn shared_text_stays_and_the_rest_changes() {
        assert_eq!(told("Copy", "Copied"), (vec!["=Cop".into(), "+ied".into()], vec!["y".into()]));
        assert_eq!(told("Read only", "Read all").0, ["=Read ", "+all"]);
        assert_eq!(told("High", "Medium"), (vec!["+Medium".into()], vec!["High".into()]));
        assert_eq!(told("GPT-6.1 Sol", "GPT-6.3 Astra").0, ["=GPT-6.", "^3", "= ", "+Astra"]);
        assert_eq!(told("", "Hi").0, ["+Hi"]);
        assert_eq!(told("Hi", "").1, ["Hi"]);
        assert_eq!(told("思考中", "思考完").0, ["=思考", "+完"]);
    }

    #[test]
    fn digits_stand_under_the_same_place() {
        assert_eq!(told("9s", "10s"), (vec!["^1".into(), "^0".into(), "=s".into()], vec!["9".into()]));
        assert_eq!(told("199 tokens", "203 tokens").0, ["^2", "^0", "^3", "= tokens"]);
        assert_eq!(told("45%", "44%"), (vec!["=4".into(), "^4".into(), "=%".into()], vec!["5".into()]));
        assert!(grows("9s", "10s"));
        assert!(!grows("45%", "44%"));
    }

    #[test]
    fn whole_words_slide_come_and_go() {
        let told = |old: &str, new: &str| {
            let change = by_words(old, new);
            let parts: Vec<_> = change.parts.iter().map(|(range, source)| {
                let mark = if matches!(source, Source::Same(_)) { "=" } else { "+" };
                format!("{mark}{}", &new[range.clone()])
            }).collect();
            let gone: Vec<_> = change.gone.iter().map(|(range, _)| &old[range.clone()]).collect();
            (parts.join(" "), gone.join(" "))
        };
        let same = |text: &str, gone: &str| (text.to_owned(), gone.to_owned());
        assert_eq!(told("Running commands", "Preparing to run commands"), same("+Preparing +to +run =commands", "Running"));
        assert_eq!(told("Read files, ran commands", "Ran commands"), same("+Ran =commands", "Read files, ran"));
        // A word that is there twice is taken over once.
        assert_eq!(told("a b", "b  a a"), same("=b =a +a", ""));
        assert_eq!(told("运行命令", "读取文件"), same("+读取文件", "运行命令"));
    }

    struct Page(SharedString);
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().flex().child(
                div().debug_selector(|| "label".into()).flex_none().child(morph("label", self.0.clone())),
            )
        }
    }

    #[gpui::test]
    fn a_change_by_words_starts_and_ends_without_a_jump(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Page("".into()));
        cx.update(|window, _| {
            let start = Instant::now();
            let at = |ms: u64| start + Duration::from_millis(ms);
            let (old, new) = ("Running commands", "Preparing to run commands");
            let mut state = State::default();
            let place = |text: &'static str, word: &str| {
                f32::from(shape(text.into(), window).x_for_index(text.find(word).unwrap()))
            };
            let width = |text: &'static str| f32::from(shape(text.into(), window).width);
            state.rest(&old.into(), width(old));
            state.room = width(old);
            gpui::at_test_frame(at(0), || state.change(&new.into(), By::Words, |text| shape(text, window)));
            // Place and opacity of each word on screen, the old ones first.
            let shown = |state: &State, ms: u64| gpui::at_test_frame(at(ms), || {
                let old = state.leaving.iter().map(|old| (old.x, old.opacity * (1.0 - cubic_bezier(EASE_IN, old.gone()))));
                let new = state.parts.iter().map(|part| {
                    let (offset, opacity) = state.word(part);
                    (part.x + offset, opacity)
                });
                old.chain(new).collect::<Vec<_>>()
            });
            assert_eq!(shown(&state, 0), [
                (0.0, 1.0),
                (0.0, 0.0),
                (place(new, "to"), 0.0),
                (place(new, "run"), 0.0),
                (place(old, "commands"), 1.0),
            ]);
            let mut before = shown(&state, 0);
            for ms in (8..=616).step_by(8) {
                let now = shown(&state, ms);
                for (at, (was, is)) in before.iter().zip(&now).enumerate() {
                    if at < 4 {
                        assert_eq!(was.0, is.0, "only the kept word moves");
                    } else {
                        assert!(is.0 >= was.0 && is.0 - was.0 < 8.0, "{ms} ms: {was:?} {is:?}");
                    }
                    assert!((is.1 - was.1).abs() < 0.09, "{ms} ms: {was:?} {is:?}");
                }
                before = now;
            }
            gpui::at_test_frame(at(100), || {
                assert_eq!(state.shown_width(), width(new).ceil(), "what is next to it has its place at once");
                assert!(state.moving() && !state.resizing());
            });
            assert_eq!(shown(&state, 620), [
                (0.0, 0.0),
                (0.0, 1.0),
                (place(new, "to"), 1.0),
                (place(new, "run"), 1.0),
                (place(new, "commands"), 1.0),
            ]);
            gpui::at_test_frame(at(620), || assert!(!state.moving()));
        });
    }

    #[test]
    fn sentences_with_little_in_common_are_unlike() {
        let alike = |old: &str, new: &str| diff(old, new).alike(old, new) >= ALIKE;
        assert!(alike("Three files depend on them.", "Three files depend on the old format."));
        assert!(alike("The first test passes now.", "The second test passes now too."));
        assert!(alike("12 files", "13 files"));
        assert!(!alike("I need to look at the settings first.", "Three files depend on them."));
        assert!(!alike("The second test passes now too.", "So I can write the summary."));
        assert!(!alike("Yes.", "No."));
    }

    #[gpui::test]
    fn an_unlike_line_goes_up_and_the_next_one_follows_without_a_jump(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Page("".into()));
        cx.update(|window, _| {
            let start = Instant::now();
            let at = |ms: u64| start + Duration::from_millis(ms);
            let (old, new) = ("I need to look at the settings first.", "Three files depend on them.");
            let width = |text: &'static str| f32::from(shape(text.into(), window).width);
            let mut state = State::default();
            state.rest(&old.into(), width(old));
            state.room = width(old);
            let change = |state: &mut State, ms: u64, text: &'static str| {
                gpui::at_test_frame(at(ms), || state.change(&text.into(), By::Line, |text| shape(text, window)));
            };
            change(&mut state, 0, new);
            assert_eq!((state.by, state.parts.len(), state.leaving.len()), (By::Line, 1, 1), "whole lines move");
            // Height above the line, and opacity, of the old line and of the new one.
            let shown = |state: &State, ms: u64| gpui::at_test_frame(at(ms), || {
                let gone = cubic_bezier(EASE_IN, state.leaving[0].gone());
                let old = (RISE * gone - state.leaving[0].y, state.leaving[0].opacity * (1.0 - gone));
                [old, (-state.below(), state.risen())]
            });
            assert_eq!(shown(&state, 0), [(0.0, 1.0), (-RISE, 0.0)]);
            let mut before = shown(&state, 0);
            for ms in (8..=576).step_by(8) {
                let now = shown(&state, ms);
                for (was, is) in before.iter().zip(&now) {
                    assert!(is.0 >= was.0 - 0.001 && is.0 - was.0 < 0.07, "{ms} ms: {was:?} {is:?}");
                    assert!((is.1 - was.1).abs() < 0.11, "{ms} ms: {was:?} {is:?}");
                }
                before = now;
            }
            assert_eq!(before, [(RISE, 0.0), (0.0, 1.0)]);
            gpui::at_test_frame(at(100), || {
                assert_eq!(state.shown_width(), width(new).ceil());
                assert!(state.moving() && !state.resizing());
            });
            gpui::at_test_frame(at(576), || assert!(!state.moving()));

            // A line like it takes the letters over, from where they are.
            change(&mut state, 1_000, "It is late.");
            let below = gpui::at_test_frame(at(1_150), || state.below());
            assert!(below > 0.05);
            change(&mut state, 1_150, "It is later.");
            assert_eq!(state.by, By::Letters);
            assert_eq!(gpui::at_test_frame(at(1_150), || state.below()), below);
            assert_eq!(gpui::at_test_frame(at(1_600), || state.below()), 0.0);

            // Letters on their way leave with the line.
            change(&mut state, 2_000, "It is later now.");
            let offsets = gpui::at_test_frame(at(2_050), || {
                state.parts.iter().map(|part| part.x + state.shown(part.range.start).0).collect::<Vec<_>>()
            });
            change(&mut state, 2_050, new);
            assert_eq!(state.by, By::Line);
            let left: Vec<f32> = state.leaving.iter().filter(|old| old.by == By::Line).map(|old| old.x).collect();
            assert!(!left.is_empty() && left.iter().all(|x| offsets.contains(x)), "{left:?} {offsets:?}");
        });
    }

    #[gpui::test]
    fn the_width_follows_and_ends_at_the_plain_text(cx: &mut TestAppContext) {
        let (page, cx) = cx.add_window_view(|_, _| Page("Hi".into()));
        let frame = |cx: &mut gpui::VisualTestContext| {
            std::thread::sleep(Duration::from_millis(16));
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
            f32::from(cx.debug_bounds("label").unwrap().size.width)
        };
        let set = |cx: &mut gpui::VisualTestContext, text: &'static str| {
            page.update(cx, |page, cx| {
                page.0 = text.into();
                cx.notify();
            });
        };
        let short = frame(cx);
        let mut on_the_way = None;
        for _ in 0..50 {
            let started = std::time::Instant::now();
            set(cx, "Hi there everyone");
            let (first, next) = (frame(cx), frame(cx));
            set(cx, "Hi");
            let back = frame(cx);
            // The widths follow the clock: frames that came late say nothing about them.
            if started.elapsed() < Duration::from_millis(100) {
                on_the_way = Some((first, next, back));
                break;
            }
            for _ in 0..40 {
                frame(cx);
            }
        }
        let (first, next, back) = on_the_way.expect("three frames in time");
        assert!(first < short * 4.0, "{short} {first}");
        assert!(next > first);
        assert!(back <= next + 40.0 && back > short, "{short} {next} {back}");
        for _ in 0..40 {
            frame(cx);
        }
        assert_eq!(frame(cx), short);
        set(cx, "Hi there everyone");
        for _ in 0..40 {
            frame(cx);
        }
        assert!(frame(cx) > short * 4.0);
    }
}
