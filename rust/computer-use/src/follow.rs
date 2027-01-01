//! Live correction of the agent's strokes. While they are drawn, a thread of
//! its own looks at the window up to 60 times a second: it follows the canvas
//! when the view moves, and learns from the ink of finished strokes how far
//! the brush trails the pen. The thread that sends the strokes takes its
//! newest result for every point and never waits for a picture. Without
//! pictures, or when they cannot tell, the points go where they were planned.

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use image::ImageEncoder as _;
use platform_macos::input::interactive::{InteractiveInputEvent, PointerPhase};
use serde_json::{Value, json};

use self::ink::{Line, Point, View};
use self::track::Track;

mod ink;
mod track;

/// A window's pictures stop when no stroke asked for them this long.
const UNUSED: Duration = Duration::from_secs(4);
/// How long the first strokes wait for a picture.
const FIRST: Duration = Duration::from_millis(300);
/// The longer side of the pictures, in pixels.
const LONGEST: f64 = 1600.0;
/// How long an application takes from a pen event to the screen, how far
/// ahead a movement is carried on at most, and the slowest one that is, in
/// pixels a second.
const SHOWS: Duration = Duration::from_millis(10);
const AHEAD: Duration = Duration::from_millis(70);
const SLOW: f64 = 30.0;
/// How long the pictures may not tell where the canvas is until DSH looks for
/// it anew before the next stroke.
const UNSURE: Duration = Duration::from_millis(80);
/// A corrected point stays this far from the window's edges, which resize it.
const EDGE: f64 = 8.0;
/// When the ink of a finished stroke is all there, also when no picture came
/// since, and when the stroke is given up.
const DRIED: Duration = Duration::from_millis(50);
const QUIET: Duration = Duration::from_millis(90);
const FORGOTTEN: Duration = Duration::from_millis(500);
/// How far the canvas may move, in pixels, during a stroke that tells about
/// the brush.
const STILL: f64 = 1.0;
/// Strokes the brush is learned from, and the share from which it counts as
/// following at once.
const LEARNED: usize = 5;
const AT_ONCE: f64 = 0.92;
/// How far the pen may lead the brush, in pixels.
const LEAD: f64 = 60.0;
/// Points sent at the end of a stroke for a trailing brush to arrive.
const ARRIVES: usize = 3;
/// The brightness of a window: rows from the top, one byte for each pixel.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
    pub shown: Instant,
}

/// The brightness at `x`, `y`, counted from the corner of the picture.
fn between(data: &[u8], width: usize, height: usize, x: f32, y: f32) -> Option<f32> {
    let (x, y) = (x - 0.5, y - 0.5);
    if !(x >= 0.0 && y >= 0.0 && x < (width - 1) as f32 && y < (height - 1) as f32) {
        return None;
    }
    let (column, row) = (x as usize, y as usize);
    let (right, down) = (x - column as f32, y - row as f32);
    let index = row * width + column;
    let value = |index: usize| f32::from(data[index]);
    let above = value(index) * (1.0 - right) + value(index + 1) * right;
    let below = value(index + width) * (1.0 - right) + value(index + width + 1) * right;
    Some(above * (1.0 - down) + below * down)
}

/// A part of a picture, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Area {
    #[cfg(test)]
    fn around(points: impl IntoIterator<Item = Point>) -> Option<Self> {
        points.into_iter().fold(None, |area: Option<Self>, (x, y)| {
            let area = area.unwrap_or(Self { left: x, top: y, right: x, bottom: y });
            Some(Self {
                left: area.left.min(x),
                top: area.top.min(y),
                right: area.right.max(x),
                bottom: area.bottom.max(y),
            })
        })
    }

    fn grown(&self, by: f64) -> Self {
        Self { left: self.left - by, top: self.top - by, right: self.right + by, bottom: self.bottom + by }
    }

    #[cfg(test)]
    fn has(&self, (x, y): Point) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }
}

/// What a window's stream tells.
pub enum Seen {
    Picture(Picture),
    /// The window still looks the same.
    Same(Instant),
    Ended,
}

type Look = Box<dyn Fn(Seen) + Send + Sync>;
/// Starts the pictures of a window of a process. They come until what it
/// returns is dropped.
type Open = fn(u32, u32, Look) -> Option<Box<dyn Any>>;

fn frames(pid: u32, window: u32, look: Look) -> Option<Box<dyn Any>> {
    use platform_macos::capture::frames::{Seen as Frame, watch};
    static FIRST: std::sync::Once = std::sync::Once::new();
    let frames = watch(pid, window, LONGEST, move |seen| {
        look(match seen {
            Frame::Picture(luma) => {
                FIRST.call_once(|| eprintln!("live correction is on: {} by {}", luma.width, luma.height));
                Seen::Picture(Picture { width: luma.width, height: luma.height, data: luma.data, shown: luma.shown })
            }
            Frame::Same(at) => Seen::Same(at),
            Frame::Ended => Seen::Ended,
        });
    });
    match frames {
        Ok(frames) => Some(Box::new(frames)),
        Err(error) => {
            eprintln!("live correction is off: {error:#}");
            None
        }
    }
}

/// A stroke while it is drawn and until its ink was looked at.
struct Stroke {
    line: Line,
    /// The window before it, and how far the canvas had moved there.
    before: Arc<Picture>,
    moved: Point,
    /// Its points as they were sent, on the canvas where they were planned.
    sent: Mutex<Vec<Point>>,
    ended: Mutex<Option<Instant>>,
    /// The share of the way that its brush was expected to go at each point.
    share: f64,
}

/// How far the canvas has moved.
#[derive(Clone, Copy)]
struct Motion {
    moved: Point,
    /// Pixels a second.
    speed: Point,
    at: Instant,
}

impl Motion {
    fn still(at: Instant) -> Self {
        Self { moved: (0.0, 0.0), speed: (0.0, 0.0), at }
    }

    /// Where the canvas is for a point sent `now`.
    fn ahead(&self, now: Instant) -> Point {
        if self.speed.0.hypot(self.speed.1) < SLOW {
            return self.moved;
        }
        let late = (now.saturating_duration_since(self.at) + SHOWS).min(AHEAD).as_secs_f64();
        (self.moved.0 + self.speed.0 * late, self.moved.1 + self.speed.1 * late)
    }
}

/// What strokes have told about the brush: the share of the way that it goes
/// at each point.
#[derive(Default)]
struct Brush(Vec<f64>);

impl Brush {
    fn learn(&mut self, share: f64) {
        if self.0.len() == LEARNED {
            self.0.remove(0);
        }
        self.0.push(share);
    }

    /// The middle one, or 1 when the brush follows at once.
    fn share(&self) -> f64 {
        let mut shares = self.0.clone();
        shares.sort_by(f64::total_cmp);
        let middle = shares.get(shares.len() / 2).copied().unwrap_or(1.0);
        if middle < AT_ONCE { middle.max(0.1) } else { 1.0 }
    }
}

struct State {
    /// A picture nobody has looked at yet, and the last one that was.
    newest: Option<Arc<Picture>>,
    last: Option<Arc<Picture>>,
    ended: bool,
    used: Instant,
    /// The drawing whose canvas is followed, and where that was planned, as
    /// fractions of the window.
    call: u64,
    area: Option<[f64; 4]>,
    /// The canvas is where it was planned: follow it from here.
    anew: bool,
    motion: Motion,
    /// Since when the pictures cannot tell, and the last one that could.
    unsure: Option<Instant>,
    certain: Option<Arc<Picture>>,
    stroke: Option<Arc<Stroke>>,
    done: Vec<Arc<Stroke>>,
    brush: Brush,
}

/// The one who looks at a window while strokes are drawn in it.
struct Eye {
    state: Mutex<State>,
    news: Condvar,
}

/// The windows looked at, with their process.
static EYES: LazyLock<Mutex<HashMap<u32, (u32, Arc<Eye>)>>> = LazyLock::new(Mutex::default);

/// Start to look at `window` of `pid`, or go on.
fn eye(pid: u32, window: u32, open: Open) -> Arc<Eye> {
    let mut eyes = EYES.lock().unwrap();
    if let Some((_, eye)) = eyes.get(&window).filter(|(owner, eye)| *owner == pid && !eye.state.lock().unwrap().ended) {
        eye.state.lock().unwrap().used = Instant::now();
        return eye.clone();
    }
    let now = Instant::now();
    let eye = Arc::new(Eye {
        state: Mutex::new(State {
            newest: None,
            last: None,
            ended: false,
            used: now,
            call: 0,
            area: None,
            anew: false,
            motion: Motion::still(now),
            unsure: None,
            certain: None,
            stroke: None,
            done: Vec::new(),
            brush: Brush::default(),
        }),
        news: Condvar::new(),
    });
    let looking = eye.clone();
    let thread = std::thread::Builder::new().name(format!("dsh-follow-{window}")).spawn(move || {
        let feed = looking.clone();
        let frames = open(pid, window, Box::new(move |seen| feed.hear(seen)));
        if frames.is_some() {
            looking.run();
        }
        // The pictures end first: this waits until none is on its way.
        drop(frames);
        looking.hear(Seen::Ended);
        let mut eyes = EYES.lock().unwrap();
        if eyes.get(&window).is_some_and(|(_, eye)| Arc::ptr_eq(eye, &looking)) {
            eyes.remove(&window);
        }
    });
    if thread.is_err() {
        eye.hear(Seen::Ended);
    }
    eyes.insert(window, (pid, eye.clone()));
    eye
}

/// Look at the window a request names already, so that its pictures are there
/// when the strokes come.
pub fn prepare(request: &Value) -> Result<Value, String> {
    let id = |name: &str| request[name].as_u64().and_then(|id| u32::try_from(id).ok()).filter(|id| *id > 0);
    let (Some(pid), Some(window)) = (id("pid"), id("window_id")) else { return Err("unknown window".into()) };
    eye(pid, window, OPEN());
    Ok(json!({}))
}

#[cfg(not(test))]
const OPEN: fn() -> Open = || frames;
#[cfg(test)]
const OPEN: fn() -> Open = tests::by_hand::source;

impl Eye {
    fn hear(&self, seen: Seen) {
        let mut state = self.state.lock().unwrap();
        match seen {
            Seen::Picture(picture) => state.newest = Some(Arc::new(picture)),
            Seen::Same(at) => {
                if state.newest.is_none() {
                    state.motion = Motion { speed: (0.0, 0.0), at, ..state.motion };
                }
            }
            Seen::Ended => state.ended = true,
        }
        drop(state);
        self.news.notify_all();
    }

    /// Look at each picture until none is asked for any more.
    fn run(&self) {
        let mut track = None;
        loop {
            let mut state = self.state.lock().unwrap();
            let (picture, new) = loop {
                if let Some(newest) = state.newest.take() {
                    break (newest, true);
                }
                let dry = |stroke: &Arc<Stroke>| stroke.ended.lock().unwrap().is_some_and(|at| at.elapsed() >= QUIET);
                if let Some(last) = state.last.clone().filter(|_| state.anew || state.done.iter().any(dry)) {
                    break (last, false);
                }
                if state.ended || (state.stroke.is_none() && state.used.elapsed() > UNUSED) {
                    state.ended = true;
                    return;
                }
                let wait = if state.done.is_empty() { UNUSED / 4 } else { QUIET / 4 };
                state = self.news.wait_timeout(state, wait).unwrap().0;
            };
            // Without a new one the window still looks like the last.
            let shown = if new { picture.shown } else { Instant::now() };
            let anew = std::mem::take(&mut state.anew);
            let (area, motion, done) = (state.area, state.motion, state.done.clone());
            let before = state.last.clone();
            drop(state);

            let (motion, sure) = if anew {
                track = area.and_then(|[left, top, wide, high]| {
                    let (width, height) = (picture.width as f64, picture.height as f64);
                    let part = Area {
                        left: left * width,
                        top: top * height,
                        right: (left + wide) * width,
                        bottom: (top + high) * height,
                    };
                    Track::new(&picture, part.grown(3.0))
                });
                (Motion::still(shown), true)
            } else if let (Some(track), Some(before), true) = (track.as_mut(), before, new) {
                follow(track, motion, &before, &picture)
            } else {
                let speed = if new { motion.speed } else { (0.0, 0.0) };
                // The same picture tells what it told before.
                (Motion { at: shown, speed, ..motion }, track.as_ref().is_none_or(|track| track.sure))
            };
            let now = View { picture: &picture, moved: motion.moved };
            let learned: Vec<_> = done.iter().filter(|_| sure).filter_map(|stroke| learned(stroke, now, shown)).collect();

            let mut state = self.state.lock().unwrap();
            if sure && !state.anew {
                state.certain = Some(picture.clone());
            }
            state.last = Some(picture);
            // A drawing that began meanwhile starts from a canvas in its place.
            if !state.anew {
                state.motion = motion;
                state.unsure = if sure { None } else { state.unsure.or(Some(Instant::now())) };
            }
            for (stroke, learned) in learned {
                if let Some(share) = learned {
                    state.brush.learn(share);
                }
                state.done.retain(|other| !Arc::ptr_eq(other, &stroke));
            }
            let left = if new { FORGOTTEN } else { QUIET };
            state.done.retain(|stroke| stroke.ended.lock().unwrap().is_none_or(|at| at.elapsed() < left));
            drop(state);
            self.news.notify_all();
        }
    }
}

/// Follow the canvas into `picture`, and how fast it moves.
fn follow(track: &mut Track, motion: Motion, before: &Picture, picture: &Picture) -> (Motion, bool) {
    let took = picture.shown.saturating_duration_since(before.shown).as_secs_f64().max(0.004);
    let (was, speed) = (track.moved, motion.speed);
    track.follow(picture, (speed.0 * took, speed.1 * took));
    let by = (track.moved.0 - was.0, track.moved.1 - was.1);
    let speed = if by == (0.0, 0.0) {
        by
    } else {
        (speed.0 * 0.35 + by.0 / took * 0.65, speed.1 * 0.35 + by.1 / took * 0.65)
    };
    (Motion { moved: track.moved, speed, at: picture.shown }, track.sure)
}

/// A finished stroke once its ink is there, and what it tells about the brush.
/// The window looked like `now` when it was `shown`.
fn learned(stroke: &Arc<Stroke>, now: View, shown: Instant) -> Option<(Arc<Stroke>, Option<f64>)> {
    let ended = (*stroke.ended.lock().unwrap())?;
    if shown < ended + DRIED {
        return None;
    }
    let pen = stroke.sent.lock().unwrap().clone();
    let before = View { picture: &stroke.before, moved: stroke.moved };
    // Points sent while the canvas moved are not exactly where they should be.
    let by = (now.moved.0 - stroke.moved.0).hypot(now.moved.1 - stroke.moved.1);
    let share = if by < STILL { ink::trail(before, now, &stroke.line, &pen, stroke.share) } else { None };
    Some((stroke.clone(), share))
}

/// The hand that draws the strokes of one request.
pub struct Hand {
    eye: Arc<Eye>,
    /// The size of the window's pictures.
    size: (f64, f64),
    /// The strokes that are still to come, the next one last.
    lines: Vec<Line>,
    current: Option<Current>,
}

struct Current {
    stroke: Option<Arc<Stroke>>,
    line: Line,
    next: usize,
    /// Where the brush should be now.
    brush: Point,
    share: f64,
}

impl Hand {
    /// The hand for the `events` of a request with `follow`: the drawing
    /// (`call`) and where its canvas is planned (`area`: left, top, width and
    /// height). Everything is in fractions of the window. `None` without
    /// pictures of the window.
    pub fn new(pid: i32, window: u32, follow: &Value, events: &[Value]) -> Option<Self> {
        let call = follow["call"].as_u64()?;
        let eye = eye(u32::try_from(pid).ok()?, window, OPEN());
        let strokes = strokes(events);
        let area: Vec<f64> = follow["area"].as_array()?.iter().filter_map(Value::as_f64).collect();
        let area = <[f64; 4]>::try_from(area).ok()?;
        let until = Instant::now() + FIRST;
        let mut state = eye.state.lock().unwrap();
        state.used = Instant::now();
        if state.call != call {
            state.call = call;
            state.area = Some(area);
            state.anew = true;
            state.unsure = None;
            state.motion = Motion::still(Instant::now());
            eye.news.notify_all();
        }
        while (state.last.is_none() || state.anew) && !state.ended {
            let left = until.checked_duration_since(Instant::now())?;
            state = eye.news.wait_timeout(state, left).unwrap().0;
        }
        let last = state.last.clone().filter(|_| !state.ended)?;
        drop(state);
        let size = (last.width as f64, last.height as f64);
        let line = |points: Vec<Point>| Line::new(points.iter().map(|at| (at.0 * size.0, at.1 * size.1)).collect());
        let lines = strokes.into_iter().rev().map(line).collect();
        Some(Self { eye, size, lines, current: None })
    }

    /// Whether the canvas has to be found again before the next stroke, or
    /// that stroke went out of the window with it.
    pub fn lost(&self) -> bool {
        let state = self.eye.state.lock().unwrap();
        if state.ended {
            return false;
        }
        let (x, y) = state.motion.moved;
        let left = |at: f64, planned: f64, long: f64| at != self.inside(at, planned, long);
        let gone = self.lines.last().filter(|_| (x, y) != (0.0, 0.0)).is_some_and(|line| {
            let mut points = line.points.iter();
            points.any(|at| left(at.0 + x, at.0, self.size.0) || left(at.1 + y, at.1, self.size.1))
        });
        gone || state.unsure.is_some_and(|since| since.elapsed() >= UNSURE)
    }

    /// How far the canvas moved, as fractions of the window, and whether that
    /// is certain. When it is `lost` and that is not certain, also the last
    /// picture in which it was, to find the canvas with.
    pub fn moved(&self, lost: bool) -> Value {
        let state = self.eye.state.lock().unwrap();
        let ((x, y), sure) = (state.motion.moved, state.unsure.is_none());
        let certain = state.certain.clone().filter(|_| lost && !sure);
        drop(state);
        let mut answer = json!({ "moved": [x / self.size.0, y / self.size.1], "sure": sure });
        if let Some(data) = certain.and_then(|picture| jpeg(&picture)) {
            answer["seen"] = json!(base64::engine::general_purpose::STANDARD.encode(data));
        }
        answer
    }

    /// Another tool or brush may be used from here on.
    pub fn changed_tool(&mut self) {
        let mut state = self.eye.state.lock().unwrap();
        state.brush = Brush::default();
        state.done.clear();
    }

    /// `at` within the window's edges, but as near to them as `planned`.
    fn inside(&self, at: f64, planned: f64, long: f64) -> f64 {
        at.clamp(planned.min(EDGE).max(0.0), planned.max(long - EDGE).min(long))
    }

    /// Correct where an event of a stroke goes. Returns events to send before
    /// it, one after another.
    pub fn guide(&mut self, event: &mut InteractiveInputEvent) -> Vec<InteractiveInputEvent> {
        let InteractiveInputEvent::Pointer { phase, .. } = event else { return Vec::new() };
        match phase {
            PointerPhase::Move if self.current.is_none() => {
                self.begin();
                let start = self.current.as_ref().map(|current| current.brush);
                self.put(event, start);
            }
            PointerPhase::Down => {
                let start = self.current.as_ref().map(|current| current.brush);
                self.note(start);
                self.put(event, start);
            }
            PointerPhase::Move => {
                let pen = self.next();
                self.note(pen);
                self.put(event, pen);
            }
            PointerPhase::Up | PointerPhase::Cancel => return self.end(event),
        }
        Vec::new()
    }

    fn begin(&mut self) {
        let Some(line) = self.lines.pop() else { return };
        let mut state = self.eye.state.lock().unwrap();
        state.used = Instant::now();
        let share = state.brush.share();
        let stroke = state.last.clone().map(|before| {
            Arc::new(Stroke {
                line: line.clone(),
                before,
                moved: state.motion.moved,
                sent: Mutex::default(),
                ended: Mutex::default(),
                share,
            })
        });
        state.stroke = stroke.clone();
        let brush = line.points[0];
        self.current = Some(Current { stroke, line, next: 1, brush, share });
    }

    /// Where the pen goes for the next point of the line.
    fn next(&mut self) -> Option<Point> {
        let current = self.current.as_mut()?;
        let to = current.line.points[current.next.min(current.line.points.len() - 1)];
        current.next += 1;
        // The brush goes a share of the way, so the pen goes further.
        let lead = 1.0 / current.share;
        let (dx, dy) = ((to.0 - current.brush.0) * lead, (to.1 - current.brush.1) * lead);
        let most = (LEAD / dx.hypot(dy).max(1e-9)).min(1.0);
        let pen = (current.brush.0 + dx * most, current.brush.1 + dy * most);
        current.brush = to;
        Some(pen)
    }

    fn end(&mut self, event: &mut InteractiveInputEvent) -> Vec<InteractiveInputEvent> {
        let Some(current) = self.current.take() else { return Vec::new() };
        let mut before = Vec::new();
        if current.share < 1.0
            && let InteractiveInputEvent::Pointer { modifiers, pen, .. } = &*event
        {
            for _ in 0..ARRIVES {
                let mut rest = InteractiveInputEvent::Pointer {
                    phase: PointerPhase::Move,
                    button: None,
                    x_normalized: 0.0,
                    y_normalized: 0.0,
                    modifiers: modifiers.clone(),
                    pen: *pen,
                };
                self.put(&mut rest, Some(current.brush));
                if let Some(stroke) = &current.stroke {
                    stroke.sent.lock().unwrap().push(current.brush);
                }
                before.push(rest);
            }
        }
        self.put(event, Some(current.brush));
        let mut state = self.eye.state.lock().unwrap();
        state.used = Instant::now();
        state.stroke = None;
        if let Some(stroke) = current.stroke {
            *stroke.ended.lock().unwrap() = Some(Instant::now());
            state.done.push(stroke);
        }
        before
    }

    fn note(&self, pen: Option<Point>) {
        let stroke = self.current.as_ref().and_then(|current| current.stroke.as_ref());
        if let (Some(stroke), Some(pen)) = (stroke, pen) {
            stroke.sent.lock().unwrap().push(pen);
        }
    }

    /// Send `event` to `at` on the canvas, wherever that is now.
    fn put(&self, event: &mut InteractiveInputEvent, at: Option<Point>) {
        let (InteractiveInputEvent::Pointer { x_normalized, y_normalized, .. }, Some(at)) = (event, at) else { return };
        let (x, y) = self.eye.state.lock().unwrap().motion.ahead(Instant::now());
        *x_normalized = self.inside(at.0 + x, at.0, self.size.0) / self.size.0;
        *y_normalized = self.inside(at.1 + y, at.1, self.size.1) / self.size.1;
    }
}

impl Drop for Hand {
    /// A stroke that was cut short is not looked at any more.
    fn drop(&mut self) {
        self.eye.state.lock().unwrap().stroke = None;
    }
}

fn jpeg(picture: &Picture) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let (width, height) = (u32::try_from(picture.width).ok()?, u32::try_from(picture.height).ok()?);
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 92);
    encoder.write_image(&picture.data, width, height, image::ExtendedColorType::L8).ok()?;
    Some(data)
}

/// The points of each stroke, as fractions of the window: from where the
/// button goes down until it comes up.
fn strokes(events: &[Value]) -> Vec<Vec<Point>> {
    let mut strokes: Vec<Vec<Point>> = Vec::new();
    let mut down = false;
    for event in events.iter().filter(|event| event["line"] == true) {
        let (Some(x), Some(y)) = (event["x"].as_f64(), event["y"].as_f64()) else { continue };
        match event["t"].as_str() {
            Some("down") => {
                down = true;
                strokes.push(vec![(x, y)]);
            }
            Some("move") if down => strokes.last_mut().expect("a stroke").push((x, y)),
            Some("up") => down = false,
            _ => {}
        }
    }
    strokes
}

#[cfg(test)]
#[path = "follow_tests.rs"]
mod tests;
